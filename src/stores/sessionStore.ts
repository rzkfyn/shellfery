import { create } from 'zustand';
import { listen } from '@tauri-apps/api/event';
import { useSettingsStore } from './settingsStore';
import { SessionConfig, ViewMode, ConnectionBookmark } from '../types';
import { tauriApi } from '../services/tauri';
import { useFileManagerStore } from './fileManagerStore';
import { useSavedConnectionStore } from './savedConnectionStore';

// Global session stream registry:
// Tauri listener stays alive for the entire duration of the session
// (survives React StrictMode double-mounts, view mode switches, and tab changes).
const sessionListeners = new Map<string, () => void>();
const sessionClosedListeners = new Map<string, () => void>();
const sessionLiveCallbacks = new Map<string, (chunk: string) => void>();
export const sessionOutputHistory = new Map<string, string[]>();
const intentionalDisconnects = new Set<string>();
const reconnectAttemptsMap = new Map<string, number>();
const reconnectTimerMap = new Map<string, any>();
const inFlightConnections = new Map<string, Promise<string>>();
/** When a session last connected. A connection that drops within STABLE_MS keeps the attempt count,
 * or a login shell that exits at once would be retried every second for ever. */
const connectedAtMap = new Map<string, number>();
const STABLE_MS = 30_000;
const inFlightReconnects = new Map<string, Promise<void>>();

const lowMemoryCleanups = new Set<() => void>();

export function registerLowMemoryCleanup(callback: () => void): () => void {
  lowMemoryCleanups.add(callback);
  return () => {
    lowMemoryCleanups.delete(callback);
  };
}

export function trimInactiveSessionHistories(retainChunks = 200): void {
  const currentSessionId = useSessionStore.getState().currentSessionId;
  for (const [sessionId, history] of sessionOutputHistory.entries()) {
    if (sessionId !== currentSessionId && history.length > retainChunks) {
      history.splice(0, history.length - retainChunks);
    }
  }
}

export function handleSystemLowMemory(): void {
  trimInactiveSessionHistories(200);
  for (const cleanup of lowMemoryCleanups) {
    try {
      cleanup();
    } catch (err) {
      console.warn('Low memory cleanup callback error:', err);
    }
  }
  console.warn('[ShellFerry] System low memory pressure detected, caches trimmed');
}

// Global listener for system low memory events
if (typeof window !== 'undefined') {
  listen('system-low-memory', () => {
    handleSystemLowMemory();
  }).catch(() => {
    // Suppressed when running outside Tauri runtime (e.g., test environment)
  });
}

function emitTerminalNotice(sessionId: string, message: string) {
  const history = sessionOutputHistory.get(sessionId);
  if (history) {
    history.push(message);
    if (history.length > 1000) history.shift();
  }
  const liveCb = sessionLiveCallbacks.get(sessionId);
  if (liveCb) {
    liveCb(message);
  }
}

async function attemptAutoReconnect(sessionId: string) {
  const session = useSessionStore.getState().activeSessions.find((s) => s.id === sessionId);
  if (!session || intentionalDisconnects.has(sessionId)) return;

  const connectedAt = connectedAtMap.get(sessionId);
  connectedAtMap.delete(sessionId);
  if (connectedAt !== undefined && Date.now() - connectedAt >= STABLE_MS) {
    reconnectAttemptsMap.delete(sessionId);
  }

  const currentAttempt = (reconnectAttemptsMap.get(sessionId) || 0) + 1;
  const maxAttempts = 5;

  if (currentAttempt > maxAttempts) {
    reconnectAttemptsMap.delete(sessionId);
    useSessionStore.getState().markSessionClosed(sessionId);
    emitTerminalNotice(
      sessionId,
      `\r\n\x1b[31m[ShellFerry: Auto-reconnect failed after ${maxAttempts} attempts. Click Reconnect to retry.]\x1b[0m\r\n`
    );
    return;
  }

  reconnectAttemptsMap.set(sessionId, currentAttempt);
  const delayMs = Math.min(16000, 1000 * Math.pow(2, currentAttempt - 1));

  useSessionStore.setState((state) => ({
    activeSessions: state.activeSessions.map((s) =>
      s.id === sessionId ? { ...s, status: 'reconnecting' } : s
    ),
  }));

  emitTerminalNotice(
    sessionId,
    `\r\n\x1b[33m[ShellFerry: Connection dropped. Auto-reconnecting (attempt ${currentAttempt}/${maxAttempts}) in ${delayMs / 1000}s...]\x1b[0m\r\n`
  );

  const timer = setTimeout(async () => {
    try {
      await performReconnect(sessionId);
    } catch {
      attemptAutoReconnect(sessionId);
    }
  }, delayMs);

  reconnectTimerMap.set(sessionId, timer);
}

function performReconnect(id: string): Promise<void> {
  const existing = inFlightReconnects.get(id);
  if (existing) {
    return existing;
  }

  if (reconnectTimerMap.has(id)) {
    clearTimeout(reconnectTimerMap.get(id));
    reconnectTimerMap.delete(id);
  }

  const session = useSessionStore.getState().activeSessions.find((s) => s.id === id);
  if (!session) return Promise.resolve();

  intentionalDisconnects.delete(id);

  useSessionStore.setState((state) => ({
    activeSessions: state.activeSessions.map((s) =>
      s.id === id ? { ...s, status: 'reconnecting' } : s
    ),
  }));

  const reconnectPromise = (async () => {
    let unlistenData: (() => void) | null = null;
    let unlistenClosed: (() => void) | null = null;

    const cleanupListeners = () => {
      if (unlistenData) {
        unlistenData();
        if (sessionListeners.get(id) === unlistenData) {
          sessionListeners.delete(id);
        }
        unlistenData = null;
      }
      if (unlistenClosed) {
        unlistenClosed();
        if (sessionClosedListeners.get(id) === unlistenClosed) {
          sessionClosedListeners.delete(id);
        }
        unlistenClosed = null;
      }
    };

    try {
      try {
        await tauriApi.sshDisconnect(id);
      } catch {}

      const oldUnlisten = sessionListeners.get(id);
      if (oldUnlisten) {
        oldUnlisten();
        sessionListeners.delete(id);
      }
      const oldClosedUnlisten = sessionClosedListeners.get(id);
      if (oldClosedUnlisten) {
        oldClosedUnlisten();
        sessionClosedListeners.delete(id);
      }

      if (intentionalDisconnects.has(id)) {
        return;
      }

      unlistenData = await tauriApi.onSshData(id, (chunk) => {
        const history = sessionOutputHistory.get(id);
        if (history) {
          history.push(chunk);
          if (history.length > 1000) history.shift();
        }
        const liveCb = sessionLiveCallbacks.get(id);
        if (liveCb) {
          liveCb(chunk);
        }
      });
      sessionListeners.set(id, unlistenData);

      unlistenClosed = await tauriApi.onSshClosed(id, () => {
        attemptAutoReconnect(id);
      });
      sessionClosedListeners.set(id, unlistenClosed);

      if (intentionalDisconnects.has(id)) {
        cleanupListeners();
        return;
      }

      await tauriApi.sshConnect({ ...session, id });

      if (intentionalDisconnects.has(id)) {
        cleanupListeners();
        try {
          await tauriApi.sshDisconnect(id);
        } catch {}
        return;
      }

      connectedAtMap.set(id, Date.now());
      emitTerminalNotice(id, '\r\n\x1b[32m[ShellFerry: Connection restored successfully!]\x1b[0m\r\n');

      // Restore this session's own remote SFTP directory if recorded
      try {
        const fileStore = useFileManagerStore.getState();
        const savedPath = fileStore.remotePathBySession[id];
        if (savedPath) {
          fileStore.loadRemoteDir(id, savedPath).catch(() => {});
        }
      } catch {}

      useSessionStore.setState((state) => ({
        activeSessions: state.activeSessions.map((s) =>
          s.id === id ? { ...s, status: 'connected' } : s
        ),
      }));
    } catch (err: unknown) {
      cleanupListeners();
      if (!intentionalDisconnects.has(id)) {
        const errMsg = err instanceof Error ? err.message : String(err);
        useSessionStore.setState((state) => ({
          error: errMsg,
          activeSessions: state.activeSessions.map((s) =>
            s.id === id ? { ...s, status: 'disconnected' } : s
          ),
        }));
      }
      throw err;
    } finally {
      inFlightReconnects.delete(id);
    }
  })();

  inFlightReconnects.set(id, reconnectPromise);
  return reconnectPromise;
}

/**
 * Attach a terminal view to a session's live data stream.
 * Returns all output buffered since session start so terminal can replay it.
 */
export function attachTerminalSubscriber(
  sessionId: string,
  onData: (chunk: string) => void,
): { buffered: string[] } {
  sessionLiveCallbacks.set(sessionId, onData);
  const history = sessionOutputHistory.get(sessionId) || [];
  return { buffered: [...history] };
}

/**
 * Detach terminal view from live stream (on component unmount).
 * Does NOT kill the Tauri listener — session keeps receiving and buffering data.
 */
export function detachTerminalSubscriber(sessionId: string) {
  sessionLiveCallbacks.delete(sessionId);
}

// Backward-compat export if needed
export function takeoverEarlyBuffer(
  sessionId: string,
  liveCb: (chunk: string) => void,
): { buffered: string[]; unlisten: (() => void) | null } {
  const { buffered } = attachTerminalSubscriber(sessionId, liveCb);
  return { buffered, unlisten: () => detachTerminalSubscriber(sessionId) };
}

interface SessionState {
  activeSessions: SessionConfig[];
  currentSessionId: string | null;
  viewMode: ViewMode;
  isConnecting: boolean;
  error: string | null;
  
  setViewMode: (mode: ViewMode) => void;
  setCurrentSessionId: (id: string | null) => void;
  markSessionClosed: (id: string) => void;
  connectSession: (config: SessionConfig) => Promise<string>;
  reconnectSession: (id: string) => Promise<void>;
  disconnectSession: (id: string) => Promise<void>;
  disconnectOtherSessions: (keepId: string) => Promise<void>;
  disconnectAllSessions: () => Promise<void>;
  addSessionBookmark: (sessionId: string, bookmark: ConnectionBookmark) => Promise<void>;
  removeSessionBookmark: (sessionId: string, bookmarkId: string) => Promise<void>;
  clearError: () => void;
}

export const useSessionStore = create<SessionState>((set) => ({
  activeSessions: [],
  currentSessionId: null,
  viewMode: 'terminal',
  isConnecting: false,
  error: null,

  setViewMode: (mode) => set({ viewMode: mode }),
  setCurrentSessionId: (id) => set({ currentSessionId: id }),
  clearError: () => set({ error: null }),

  markSessionClosed: (id) => {
    set((state) => ({
      activeSessions: state.activeSessions.map((s) =>
        s.id === id ? { ...s, status: 'disconnected' } : s
      ),
    }));
  },

  connectSession: async (config) => {
    const targetKey = config.id || `${config.username}@${config.host}:${config.port}`;
    const existing = inFlightConnections.get(targetKey);
    if (existing) {
      return existing;
    }

    const connectPromise = (async () => {
      set({ isConnecting: true, error: null });
      const sessionId = config.id || crypto.randomUUID();
      let unlisten: (() => void) | null = null;
      let unlistenClosed: (() => void) | null = null;

      const cleanupListeners = () => {
        if (unlisten) {
          unlisten();
          if (sessionListeners.get(sessionId) === unlisten) {
            sessionListeners.delete(sessionId);
          }
          unlisten = null;
        }
        if (unlistenClosed) {
          unlistenClosed();
          if (sessionClosedListeners.get(sessionId) === unlistenClosed) {
            sessionClosedListeners.delete(sessionId);
          }
          unlistenClosed = null;
        }
      };

      try {
        intentionalDisconnects.delete(sessionId);
        reconnectAttemptsMap.delete(sessionId);

        // Initialize buffer for this session
        if (!sessionOutputHistory.has(sessionId)) {
          sessionOutputHistory.set(sessionId, []);
        }

        // Register persistent Tauri listener BEFORE connecting
        unlisten = await tauriApi.onSshData(sessionId, (chunk) => {
          const history = sessionOutputHistory.get(sessionId);
          if (history) {
            history.push(chunk);
            if (history.length > 1000) history.shift();
          }
          const liveCb = sessionLiveCallbacks.get(sessionId);
          if (liveCb) {
            liveCb(chunk);
          }
        });
        sessionListeners.set(sessionId, unlisten);

        unlistenClosed = await tauriApi.onSshClosed(sessionId, () => {
          attemptAutoReconnect(sessionId);
        });
        sessionClosedListeners.set(sessionId, unlistenClosed);

        await tauriApi.sshConnect({ ...config, id: sessionId });

        if (intentionalDisconnects.has(sessionId)) {
          cleanupListeners();
          try {
            await tauriApi.sshDisconnect(sessionId);
          } catch {}
          set({ isConnecting: false });
          return sessionId;
        }

        const sessionWithId: SessionConfig = { ...config, id: sessionId, status: 'connected' };
        const isFreshSession = !useSessionStore.getState().activeSessions.some((s) => s.id === sessionId);
        set((state) => ({
          ...(isFreshSession ? { viewMode: useSettingsStore.getState().settings.defaultViewMode } : {}),
          activeSessions: [...state.activeSessions.filter((s) => s.id !== sessionId), sessionWithId],
          currentSessionId: sessionId,
          isConnecting: false,
        }));
        return sessionId;
      } catch (err: unknown) {
        cleanupListeners();
        const errMsg = err instanceof Error ? err.message : String(err);
        set({ isConnecting: false, error: errMsg });
        throw err;
      } finally {
        inFlightConnections.delete(targetKey);
      }
    })();

    inFlightConnections.set(targetKey, connectPromise);
    return connectPromise;
  },

  reconnectSession: async (id) => {
    reconnectAttemptsMap.delete(id);
    // Automatic attempts that were under way go on if this one fails.
    const waiting = reconnectTimerMap.has(id) && !inFlightReconnects.has(id);
    try {
      await performReconnect(id);
    } catch {
      if (waiting) attemptAutoReconnect(id);
      // Error and disconnected status are already recorded in store state.
      // Manual reconnect callers should not produce unhandled promise rejections.
    }
  },

  disconnectSession: async (id) => {
    intentionalDisconnects.add(id);
    if (reconnectTimerMap.has(id)) {
      clearTimeout(reconnectTimerMap.get(id));
      reconnectTimerMap.delete(id);
    }
    reconnectAttemptsMap.delete(id);
    connectedAtMap.delete(id);

    const unlisten = sessionListeners.get(id);
    if (unlisten) {
      unlisten();
      sessionListeners.delete(id);
    }
    const unlistenClosed = sessionClosedListeners.get(id);
    if (unlistenClosed) {
      unlistenClosed();
      sessionClosedListeners.delete(id);
    }

    sessionLiveCallbacks.delete(id);
    sessionOutputHistory.delete(id);

    useFileManagerStore.getState().clearSessionRemotePath(id);
    try {
      await tauriApi.sshDisconnect(id);
    } catch (e) {
      console.error('Failed to cleanly disconnect session:', e);
    }
    set((state) => {
      const nextSessions = state.activeSessions.filter((s) => s.id !== id);
      const nextCurrentId =
        state.currentSessionId === id
          ? nextSessions.length > 0
            ? nextSessions[0].id ?? null
            : null
          : state.currentSessionId;
      return {
        activeSessions: nextSessions,
        currentSessionId: nextCurrentId,
      };
    });
  },

  disconnectOtherSessions: async (keepId) => {
    const { activeSessions, disconnectSession } = useSessionStore.getState();
    const toDisconnect = activeSessions.filter((s) => s.id !== keepId);
    for (const session of toDisconnect) {
      if (session.id) {
        await disconnectSession(session.id);
      }
    }
  },

  disconnectAllSessions: async () => {
    const { activeSessions, disconnectSession } = useSessionStore.getState();
    for (const session of activeSessions) {
      if (session.id) {
        await disconnectSession(session.id);
      }
    }
  },

  addSessionBookmark: async (sessionId, bookmark) => {
    set((state) => {
      const nextSessions = state.activeSessions.map((s) => {
        if (s.id === sessionId) {
          const currentBookmarks = s.bookmarks || [];
          return { ...s, bookmarks: [...currentBookmarks, bookmark] };
        }
        return s;
      });
      return { activeSessions: nextSessions };
    });

    const session = useSessionStore.getState().activeSessions.find((s) => s.id === sessionId);
    if (session) {
      const { connections, save } = useSavedConnectionStore.getState();
      const matched = connections.find(
        (c) => c.id === session.id || (c.host === session.host && c.username === session.username)
      );
      if (matched) {
        const existing = matched.bookmarks || [];
        await save({ ...matched, bookmarks: [...existing, bookmark] });
      }
    }
  },

  removeSessionBookmark: async (sessionId, bookmarkId) => {
    set((state) => {
      const nextSessions = state.activeSessions.map((s) => {
        if (s.id === sessionId) {
          const currentBookmarks = s.bookmarks || [];
          return { ...s, bookmarks: currentBookmarks.filter((b) => b.id !== bookmarkId) };
        }
        return s;
      });
      return { activeSessions: nextSessions };
    });

    const session = useSessionStore.getState().activeSessions.find((s) => s.id === sessionId);
    if (session) {
      const { connections, save } = useSavedConnectionStore.getState();
      const matched = connections.find(
        (c) => c.id === session.id || (c.host === session.host && c.username === session.username)
      );
      if (matched) {
        const existing = matched.bookmarks || [];
        await save({ ...matched, bookmarks: existing.filter((b) => b.id !== bookmarkId) });
      }
    }
  },
}));
