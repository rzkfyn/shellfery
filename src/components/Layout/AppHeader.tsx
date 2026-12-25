import React, { useState, useEffect, useRef } from 'react';
import { useSessionStore } from '../../stores/sessionStore';
import {
  Terminal,
  FolderTree,
  Columns,
  Plus,
  X,
  Server,
  RotateCw,
  XCircle,
  Settings,
  Bug,
  Wifi,
  WifiOff,
} from 'lucide-react';
import { SessionConfig } from '../../types';
import { useSettingsStore } from '../../stores/settingsStore';
import { useBugReportStore } from '../../stores/bugReportStore';
import { focusRingCls } from '../Common/ui';

interface AppHeaderProps {
  onOpenNewConnection: () => void;
}

export const AppHeader: React.FC<AppHeaderProps> = ({ onOpenNewConnection }) => {
  const {
    activeSessions,
    currentSessionId,
    setCurrentSessionId,
    disconnectSession,
    disconnectOtherSessions,
    disconnectAllSessions,
    connectSession,
    reconnectSession,
    viewMode,
    setViewMode,
  } = useSessionStore();

  const [tabContextMenu, setTabContextMenu] = useState<{
    x: number;
    y: number;
    session: SessionConfig;
  } | null>(null);

  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleClick = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setTabContextMenu(null);
      }
    };
    window.addEventListener('mousedown', handleClick);
    return () => window.removeEventListener('mousedown', handleClick);
  }, []);

  return (
    <header className="flex h-[38px] items-center justify-between px-3 bg-app border-b border-line select-none shrink-0 z-30 gap-2">
      {/* Left: Brand + Tabs */}
      <div className="flex items-center h-full gap-2 min-w-0 flex-1 overflow-x-auto no-scrollbar">
        {/* Logo / Brand -> Click to open Dashboard */}
        <button
          type="button"
          onClick={() => setCurrentSessionId(null)}
          className={`flex items-center gap-2 px-2 py-1 -ml-1 rounded-md transition-colors cursor-pointer border shrink-0 ${focusRingCls} ${
            currentSessionId === null
              ? 'bg-surface border-line text-white shadow-xs'
              : 'border-transparent text-slate-300 hover:text-white hover:bg-surface/60'
          }`}
          title="Go to Dashboard"
        >
          <img src="/app-icon.png" alt="ShellFerry" className="h-4 w-4 rounded-xs shrink-0" />
          <span className="text-xs font-semibold tracking-tight">ShellFerry</span>
        </button>

        <div className="h-3.5 w-px bg-line mx-0.5 shrink-0" />

        {/* Sessions Tab Bar */}
        <div className="flex items-center h-full gap-1 pt-1">
          {activeSessions.map((session) => {
            const isActive = session.id === currentSessionId;
            const isDead = session.status === 'disconnected';
            const isReconnecting = session.status === 'reconnecting';
            const isConnecting = session.status === 'connecting';
            const statusLabel = isDead
              ? 'Disconnected'
              : isReconnecting
              ? 'Reconnecting'
              : isConnecting
              ? 'Connecting'
              : 'Connected';

            return (
              <div
                key={session.id}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setTabContextMenu({
                    x: e.clientX,
                    y: e.clientY,
                    session,
                  });
                }}
                className={`group relative flex items-center gap-1.5 px-2.5 h-[30px] rounded-t-md text-xs transition-colors border-t border-x shrink-0 ${
                  isActive
                    ? 'bg-surface text-white border-line border-t-indigo-400 font-medium'
                    : 'bg-app text-slate-300 border-transparent hover:bg-surface-subtle hover:text-white'
                }`}
                title={`${session.name} (${statusLabel}) — ${session.username}@${session.host}:${session.port}`}
              >
                <button
                  type="button"
                  onClick={() => setCurrentSessionId(session.id || null)}
                  className={`flex items-center gap-1.5 min-w-0 cursor-pointer rounded ${focusRingCls}`}
                >
                  {isDead ? (
                    <WifiOff className="h-3 w-3 text-rose-400 shrink-0" aria-hidden="true" />
                  ) : isReconnecting || isConnecting ? (
                    <RotateCw className="h-3 w-3 text-amber-400 animate-spin shrink-0" aria-hidden="true" />
                  ) : (
                    <Wifi className="h-3 w-3 text-emerald-400 shrink-0" aria-hidden="true" />
                  )}
                  <Server className={`h-3 w-3 shrink-0 hidden sm:block ${isActive ? 'text-indigo-400' : 'text-slate-400'}`} aria-hidden="true" />
                  <span className={`truncate max-w-[130px] font-mono text-xs ${isDead ? 'line-through text-slate-400' : ''}`}>
                    {session.name}
                  </span>
                  <span className="sr-only">({statusLabel})</span>
                </button>

                {isDead && session.id && (
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      reconnectSession(session.id!);
                    }}
                    aria-label={`Reconnect ${session.name}`}
                    title="Reconnect"
                    className={`rounded p-0.5 text-indigo-300 hover:text-white hover:bg-surface-hover transition-colors cursor-pointer ${focusRingCls}`}
                  >
                    <RotateCw className="h-3 w-3" />
                  </button>
                )}

                <button
                  type="button"
                  aria-label={`Close tab ${session.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    if (session.id) disconnectSession(session.id);
                  }}
                  className={`rounded p-0.5 text-slate-400 hover:text-rose-400 hover:bg-white/10 transition-colors cursor-pointer ${focusRingCls}`}
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            );
          })}

          <button
            type="button"
            onClick={onOpenNewConnection}
            aria-label="New connection"
            className={`flex items-center justify-center h-[28px] px-2 rounded-md text-slate-300 hover:text-white hover:bg-surface transition-colors cursor-pointer shrink-0 ${focusRingCls}`}
            title="New Connection"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Right: View toggles & Settings */}
      <div className="flex items-center gap-1.5 shrink-0">
        {currentSessionId && (
          <div className="flex items-center p-0.5 rounded-md bg-surface border border-line">
            <button
              type="button"
              onClick={() => setViewMode('terminal')}
              aria-label="Terminal view"
              aria-pressed={viewMode === 'terminal'}
              className={`p-1.5 rounded text-xs transition-colors cursor-pointer ${focusRingCls} ${
                viewMode === 'terminal'
                  ? 'bg-surface-hover text-white'
                  : 'text-slate-300 hover:text-white'
              }`}
              title="Terminal"
            >
              <Terminal className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => setViewMode('split')}
              aria-label="Split view (Terminal and SFTP)"
              aria-pressed={viewMode === 'split'}
              className={`p-1.5 rounded text-xs transition-colors cursor-pointer ${focusRingCls} ${
                viewMode === 'split'
                  ? 'bg-surface-hover text-white'
                  : 'text-slate-300 hover:text-white'
              }`}
              title="Split (Terminal + SFTP)"
            >
              <Columns className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => setViewMode('sftp')}
              aria-label="SFTP Explorer view"
              aria-pressed={viewMode === 'sftp'}
              className={`p-1.5 rounded text-xs transition-colors cursor-pointer ${focusRingCls} ${
                viewMode === 'sftp'
                  ? 'bg-surface-hover text-white'
                  : 'text-slate-300 hover:text-white'
              }`}
              title="SFTP Explorer"
            >
              <FolderTree className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        <button
          type="button"
          onClick={() => useBugReportStore.getState().openBugReport()}
          aria-label="Report bug or send feedback"
          className={`flex items-center justify-center h-[28px] w-[28px] rounded-md text-slate-300 hover:text-white hover:bg-surface transition-colors cursor-pointer ${focusRingCls}`}
          title="Report Bug / Send Feedback"
        >
          <Bug className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={() => useSettingsStore.getState().openSettings()}
          aria-label="Settings"
          className={`flex items-center justify-center h-[28px] w-[28px] rounded-md text-slate-300 hover:text-white hover:bg-surface transition-colors cursor-pointer ${focusRingCls}`}
          title="Settings (Cmd+,)"
        >
          <Settings className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Tab Context Menu */}
      {tabContextMenu && (
        <div
          ref={menuRef}
          role="menu"
          style={{ top: tabContextMenu.y + 4, left: tabContextMenu.x }}
          className="fixed z-50 min-w-[160px] rounded-md bg-surface-subtle border border-line p-1 shadow-2xl text-xs text-slate-200 font-sans select-none"
        >
          {(tabContextMenu.session.status === 'disconnected' ||
            tabContextMenu.session.status === 'reconnecting') && (
            <button
              type="button"
              role="menuitem"
              onClick={async () => {
                const s = tabContextMenu.session;
                setTabContextMenu(null);
                if (s.id) {
                  await reconnectSession(s.id);
                } else {
                  try {
                    await connectSession(s);
                  } catch {
                    // error shown in session store
                  }
                }
              }}
              className={`flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left ${focusRingCls}`}
            >
              <RotateCw className="h-3.5 w-3.5 text-emerald-400" />
              <span>Reconnect</span>
            </button>
          )}

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              const id = tabContextMenu.session.id;
              setTabContextMenu(null);
              if (id) disconnectSession(id);
            }}
            className={`flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left ${focusRingCls}`}
          >
            <X className="h-3.5 w-3.5" />
            <span>Close Tab</span>
          </button>

          {activeSessions.length > 1 && (
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                const id = tabContextMenu.session.id;
                setTabContextMenu(null);
                if (id) disconnectOtherSessions(id);
              }}
              className={`flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left ${focusRingCls}`}
            >
              <XCircle className="h-3.5 w-3.5" />
              <span>Close Other Tabs</span>
            </button>
          )}

          <div className="my-1 border-t border-line" />

          <button
            type="button"
            role="menuitem"
            onClick={() => {
              setTabContextMenu(null);
              disconnectAllSessions();
            }}
            className={`flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-rose-600 hover:text-white text-rose-300 transition-colors cursor-pointer text-left ${focusRingCls}`}
          >
            <XCircle className="h-3.5 w-3.5" />
            <span>Close All Tabs</span>
          </button>
        </div>
      )}
    </header>
  );
};
