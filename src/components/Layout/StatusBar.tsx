import React from 'react';
import { useSessionStore } from '../../stores/sessionStore';
import { useUpdateStore } from '../../stores/updateStore';
import { tauriApi } from '../../services/tauri';
import { Terminal, Columns, FolderTree, Wifi, WifiOff, RotateCw, ArrowUpCircle, X, Palette } from 'lucide-react';
import { useThemeStore, THEME_PRESETS } from '../../stores/themeStore';
import { UpdateInstallButton } from '../Common/UpdateInstallButton';
import { focusRingCls } from '../Common/ui';

const REPO_URL = 'https://github.com/rzkfyn/openterm';

const GithubIcon: React.FC<{ className?: string }> = ({ className = 'h-3.5 w-3.5' }) => (
  <svg
    viewBox="0 0 24 24"
    fill="currentColor"
    className={className}
    aria-hidden="true"
  >
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0112 6.844c.85.004 1.705.115 2.504.337 1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.019 10.019 0 0022 12.017C22 6.484 17.522 2 12 2z"
    />
  </svg>
);

export const StatusBar: React.FC = () => {
  const { currentSessionId, activeSessions, viewMode, setViewMode, reconnectSession } = useSessionStore();
  const { currentThemeId, setTheme } = useThemeStore();
  const {
    currentVersion,
    latestVersion,
    hasUpdate,
    isChecking,
    dismissed,
    checkStatus,
    dismissUpdate,
    openChangelog,
    releaseUrl,
  } = useUpdateStore();
  const currentSession = activeSessions.find((s) => s.id === currentSessionId);
  const isDisconnected = currentSession?.status === 'disconnected';
  const isReconnecting = currentSession?.status === 'reconnecting';

  const handleOpenGithub = () => {
    tauriApi.openUrl(REPO_URL).catch(() => {
      window.open(REPO_URL, '_blank');
    });
  };

  return (
    <footer className="flex h-[26px] items-center justify-between px-2.5 bg-app border-t border-line text-slate-300 text-[11px] select-none shrink-0 z-20 gap-2 overflow-hidden">
      {/* Left: GitHub link + Version + Active Session Info */}
      <div className="flex items-center gap-2 min-w-0">
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={handleOpenGithub}
            aria-label="Open repository on GitHub"
            className={`flex items-center gap-1 px-1.5 py-0.5 rounded text-slate-300 hover:text-white hover:bg-surface transition-colors cursor-pointer ${focusRingCls}`}
            title="Open repository on GitHub (rzkfyn/openterm)"
          >
            <GithubIcon className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => openChangelog()}
            onContextMenu={(e) => {
              e.preventDefault();
              openChangelog();
            }}
            className={`flex items-center gap-1 font-mono text-[11px] transition-colors cursor-pointer px-1 py-0.5 rounded hover:bg-surface ${focusRingCls} ${
              isChecking
                ? 'text-indigo-400 animate-pulse'
                : checkStatus === 'up-to-date'
                ? 'text-emerald-400 font-medium'
                : checkStatus === 'error'
                ? 'text-rose-400'
                : 'text-slate-300 hover:text-white'
            }`}
            title={
              isChecking
                ? 'Checking for updates...'
                : checkStatus === 'up-to-date'
                ? 'ShellFerry is up to date!'
                : checkStatus === 'error'
                ? 'Failed to check updates'
                : `v${currentVersion} (Click to view changelog)`
            }
          >
            <span>v{currentVersion}</span>
            {checkStatus === 'up-to-date' && <span className="text-[11px] text-emerald-400 hidden sm:inline">✓ Up to date</span>}
            {checkStatus === 'error' && <span className="text-[11px] text-rose-400 hidden sm:inline">✗ Check failed</span>}
          </button>
        </div>

        {hasUpdate && !dismissed && latestVersion && (
          <div className="inline-flex items-center rounded bg-surface border border-line hover:border-indigo-500/40 divide-x divide-line text-[11px] overflow-hidden transition-colors shrink-0">
            <button
              type="button"
              onClick={() => openChangelog(latestVersion)}
              className={`flex items-center gap-1.5 px-2 py-0.5 text-slate-200 hover:text-white hover:bg-surface-hover transition-colors cursor-pointer ${focusRingCls}`}
              title={`New version v${latestVersion} available! Click to view release notes.`}
            >
              <ArrowUpCircle className="h-3 w-3 text-indigo-400 shrink-0" />
              <span className="text-slate-300 hidden md:inline">Update</span>
              <span className="font-mono text-indigo-300 font-medium">v{latestVersion}</span>
            </button>
            <UpdateInstallButton
              compact
              onOpenRelease={() => tauriApi.openUrl(releaseUrl || `${REPO_URL}/releases`).catch(() => {})}
            />
            <button
              type="button"
              onClick={dismissUpdate}
              aria-label="Dismiss update notification"
              className={`px-1.5 py-0.5 text-slate-400 hover:text-white hover:bg-surface-hover transition-colors cursor-pointer flex items-center justify-center ${focusRingCls}`}
              title="Dismiss update notification"
            >
              <X className="h-3 w-3" />
            </button>
          </div>
        )}

        {currentSession && (
          <>
            <span className="text-line shrink-0">|</span>
            <div className="flex items-center gap-1.5 font-mono text-[11px] min-w-0">
              {isDisconnected ? (
                <>
                  <span className="flex items-center gap-1 text-rose-400 shrink-0">
                    <WifiOff className="h-3 w-3" aria-hidden="true" />
                    <span>Disconnected</span>
                  </span>
                  {currentSession.id && (
                    <button
                      type="button"
                      onClick={() => reconnectSession(currentSession.id!)}
                      className={`inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-indigo-600 hover:bg-indigo-500 text-white font-sans text-[11px] font-medium cursor-pointer shrink-0 ${focusRingCls}`}
                    >
                      <RotateCw className="h-2.5 w-2.5" />
                      <span>Reconnect</span>
                    </button>
                  )}
                </>
              ) : isReconnecting ? (
                <span className="flex items-center gap-1 text-amber-400 shrink-0">
                  <RotateCw className="h-3 w-3 animate-spin" aria-hidden="true" />
                  <span>Reconnecting…</span>
                </span>
              ) : (
                <span className="flex items-center gap-1 text-emerald-400 min-w-0">
                  <Wifi className="h-3 w-3 shrink-0" aria-hidden="true" />
                  <span className="truncate">
                    {currentSession.username}@{currentSession.host}:{currentSession.port}
                  </span>
                </span>
              )}
            </div>
          </>
        )}
      </div>

      {/* Right: View Toggles & Encoding */}
      <div className="flex items-center gap-1 shrink-0">
        {currentSessionId && (
          <div className="hidden sm:flex items-center rounded bg-surface border border-line p-0.5 text-[11px]">
            <button
              type="button"
              onClick={() => setViewMode('terminal')}
              aria-pressed={viewMode === 'terminal'}
              className={`flex items-center gap-1 px-2 py-0.5 rounded-xs transition-colors cursor-pointer ${focusRingCls} ${
                viewMode === 'terminal'
                  ? 'bg-surface-hover text-white font-medium'
                  : 'text-slate-300 hover:text-white'
              }`}
            >
              <Terminal className="h-3 w-3" />
              <span>Terminal</span>
            </button>
            <button
              type="button"
              onClick={() => setViewMode('split')}
              aria-pressed={viewMode === 'split'}
              className={`flex items-center gap-1 px-2 py-0.5 rounded-xs transition-colors cursor-pointer ${focusRingCls} ${
                viewMode === 'split'
                  ? 'bg-surface-hover text-white font-medium'
                  : 'text-slate-300 hover:text-white'
              }`}
            >
              <Columns className="h-3 w-3" />
              <span>Split</span>
            </button>
            <button
              type="button"
              onClick={() => setViewMode('sftp')}
              aria-pressed={viewMode === 'sftp'}
              className={`flex items-center gap-1 px-2 py-0.5 rounded-xs transition-colors cursor-pointer ${focusRingCls} ${
                viewMode === 'sftp'
                  ? 'bg-surface-hover text-white font-medium'
                  : 'text-slate-300 hover:text-white'
              }`}
            >
              <FolderTree className="h-3 w-3" />
              <span>SFTP</span>
            </button>
          </div>
        )}

        <span className="ml-2 font-mono text-[11px] text-slate-400 hidden md:inline">UTF-8</span>

        {/* Color Theme Picker */}
        <div className="flex items-center gap-1 ml-2 pl-2 border-l border-line">
          <Palette className="h-3 w-3 text-slate-400 shrink-0" aria-hidden="true" />
          <select
            aria-label="Color theme preset"
            value={currentThemeId}
            onChange={(e) => setTheme(e.target.value)}
            className={`bg-transparent text-[11px] text-slate-300 hover:text-white border-none cursor-pointer pr-1 rounded ${focusRingCls}`}
            title="Color theme preset"
          >
            {THEME_PRESETS.map((preset) => (
              <option key={preset.id} value={preset.id} className="bg-surface-subtle text-slate-100">
                {preset.name}
              </option>
            ))}
          </select>
        </div>
      </div>
    </footer>
  );
};
