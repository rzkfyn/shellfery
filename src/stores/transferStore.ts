import { create } from 'zustand';
import { TransferProgress, TransferStatus } from '../types';
import { tauriApi } from '../services/tauri';
import { getBasename } from '../utils/pathUtils';
import { useFileManagerStore } from './fileManagerStore';
import { useSessionStore } from './sessionStore';

export interface QueueItem {
  src: string;
  dest: string;
  /** Source size when already known from the listing. */
  size?: number;
  isDir?: boolean;
}

export type Transfer = TransferProgress & { batchId?: string; isDir?: boolean };

export interface BatchResult {
  failed: { name: string; error: string }[];
}

interface TransferState {
  transfers: Record<string, Transfer>;

  /** Runs the items one at a time; resolves once every item has reached a terminal state. */
  enqueueBatch: (sessionId: string, isUpload: boolean, items: QueueItem[]) => Promise<BatchResult>;
  cancelTransfer: (transferId: string) => Promise<void>;
  cancelAll: () => void;
  updateTransferProgress: (progress: TransferProgress) => void;
  clearCompleted: () => void;
}

export const isFinished = (status: TransferStatus) =>
  status === 'completed' || status === 'failed' || status === 'cancelled';

// Transfers currently handed to the backend (as opposed to still waiting in a queue).
const running = new Set<string>();
const cancelRequested = new Set<string>();

const errorText = (err: unknown) => (err instanceof Error ? err.message : String(err));
const newId = (prefix: string) => `${prefix}-${Date.now()}-${Math.random().toString(36).substring(2, 7)}`;

const isSessionAlive = (sessionId: string) => {
  const session = useSessionStore.getState().activeSessions.find((s) => s.id === sessionId);
  return !!session && session.status !== 'disconnected' && session.status !== 'reconnecting';
};

export const useTransferStore = create<TransferState>((set, get) => {
  const settle = (transferId: string, status: TransferStatus, error?: string) => {
    const prev = get().transfers[transferId];
    if (prev) get().updateTransferProgress({ ...prev, status, error });
  };

  /** Starts one transfer and waits for its terminal state. Never rejects, never hangs on a lost session. */
  const runOne = async (sessionId: string, isUpload: boolean, transferId: string, item: QueueItem) => {
    let finish!: (status: TransferStatus, error?: string) => void;
    const done = new Promise<{ status: TransferStatus; error?: string }>((resolve) => {
      finish = (status, error) => {
        // The backend reports a cancel as "cancelled" and/or "failed"; trust what the user asked for.
        const outcome =
          status === 'failed' && cancelRequested.has(transferId)
            ? { status: 'cancelled' as const }
            : { status, error };
        settle(transferId, outcome.status, outcome.error);
        resolve(outcome);
      };
    });
    let unlisten: (() => void) | undefined;
    let unsubscribe: (() => void) | undefined;
    const checkSession = () => {
      if (!isSessionAlive(sessionId)) finish('failed', 'Session disconnected');
    };

    running.add(transferId);
    try {
      unlisten = await tauriApi.onTransferProgress(transferId, (p) => {
        if (isFinished(p.status)) finish(p.status, p.error);
        else get().updateTransferProgress(p);
      });
      unsubscribe = useSessionStore.subscribe(checkSession);
      checkSession();

      const rec = get().transfers[transferId];
      if (rec && !isFinished(rec.status)) {
        if (cancelRequested.has(transferId)) {
          finish('cancelled');
        } else {
          const start = isUpload
            ? tauriApi.sftpUpload(sessionId, item.src, item.dest, transferId)
            : tauriApi.sftpDownload(sessionId, item.src, item.dest, transferId);
          await Promise.race([start, done]);
          // A cancel that arrived before the backend registered the id was lost; send it again.
          if (cancelRequested.has(transferId)) {
            tauriApi.sftpCancelTransfer(transferId).catch(() => {});
          }
        }
      }
    } catch (err) {
      finish('failed', errorText(err));
    }
    const outcome = await done;
    unlisten?.();
    unsubscribe?.();
    running.delete(transferId);
    cancelRequested.delete(transferId);
    return outcome;
  };

  return {
    transfers: {},

    updateTransferProgress: (progress) => {
      set((state) => {
        const prev = state.transfers[progress.transferId];
        if (prev && isFinished(prev.status)) return state;
        // Terminal events carry zero bytes (and failures a full path), so keep what is already known.
        const totalBytes = progress.totalBytes || prev?.totalBytes || 0;
        const completed = progress.status === 'completed';
        return {
          transfers: {
            ...state.transfers,
            [progress.transferId]: {
              ...prev,
              ...progress,
              fileName: prev?.fileName ?? progress.fileName,
              totalBytes,
              bytesTransferred: completed ? totalBytes : progress.bytesTransferred || prev?.bytesTransferred || 0,
              percentage: completed ? 100 : progress.percentage || prev?.percentage || 0,
            },
          },
        };
      });
    },

    enqueueBatch: async (sessionId, isUpload, items) => {
      const batchId = newId('batch');
      const queued = items.map((item) => ({ item, id: newId(isUpload ? 'up' : 'dl') }));

      set((state) => {
        const transfers = { ...state.transfers };
        for (const { id, item } of queued) {
          transfers[id] = {
            transferId: id,
            batchId,
            isDir: item.isDir,
            fileName: getBasename(item.src) || item.src,
            bytesTransferred: 0,
            totalBytes: item.isDir ? 0 : item.size ?? 0,
            percentage: 0,
            status: 'pending',
          };
        }
        return { transfers };
      });

      const failed: BatchResult['failed'] = [];
      let attempted = false;
      for (const { id, item } of queued) {
        // Cancelled while queued (and possibly already cleared from the list).
        if (get().transfers[id]?.status !== 'pending') continue;
        attempted = true;
        const outcome = await runOne(sessionId, isUpload, id, item);
        if (outcome.status === 'failed') {
          failed.push({ name: getBasename(item.src) || item.src, error: outcome.error || 'Transfer failed' });
        }
      }

      // Refresh the destination once, not after every file.
      if (attempted) {
        const fileStore = useFileManagerStore.getState();
        if (!isUpload) {
          if (fileStore.local.currentPath) await fileStore.loadLocalDir(fileStore.local.currentPath);
        } else if (
          // All sessions share one remote pane: don't overwrite another session's listing.
          useSessionStore.getState().currentSessionId === sessionId &&
          isSessionAlive(sessionId) &&
          fileStore.remote.currentPath
        ) {
          await fileStore.loadRemoteDir(sessionId, fileStore.remote.currentPath);
        }
      }

      return { failed };
    },

    cancelTransfer: async (transferId) => {
      const rec = get().transfers[transferId];
      if (!rec || isFinished(rec.status)) return;
      if (!running.has(transferId)) {
        settle(transferId, 'cancelled');
        return;
      }
      cancelRequested.add(transferId);
      try {
        await tauriApi.sftpCancelTransfer(transferId);
      } catch (e) {
        console.error('Failed to cancel transfer:', e);
      }
    },

    cancelAll: () => {
      for (const id of Object.keys(get().transfers)) void get().cancelTransfer(id);
    },

    clearCompleted: () => {
      set((state) => {
        const active: Record<string, Transfer> = {};
        for (const [id, t] of Object.entries(state.transfers)) {
          if (!isFinished(t.status)) active[id] = t;
        }
        return { transfers: active };
      });
    },
  };
});
