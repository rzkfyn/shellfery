import React, { useState } from 'react';
import { Download, Loader2, RotateCw, AlertTriangle } from 'lucide-react';
import { useAppUpdateStore } from '../../stores/appUpdateStore';
import { useSessionStore } from '../../stores/sessionStore';
import { ConfirmModal } from './ConfirmModal';

interface Props {
  /** Fallback when in-app install fails: open the release page. */
  onOpenRelease?: () => void;
  compact?: boolean;
}

/** Install / progress / restart control for an available update. */
export const UpdateInstallButton: React.FC<Props> = ({ onOpenRelease, compact = false }) => {
  const { phase, progress, error, installUpdate, restartApp, reset } = useAppUpdateStore();
  const openSessions = useSessionStore((s) => s.activeSessions.length);
  const [pendingAction, setPendingAction] = useState<'install' | 'restart' | null>(null);

  const runOrConfirm = (action: 'install' | 'restart') => {
    if (openSessions === 0) {
      if (action === 'install') installUpdate();
      else restartApp();
      return;
    }
    setPendingAction(action);
  };

  const base = compact
    ? 'flex items-center gap-1.5 px-2 py-0.5 text-[11px] transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400'
    : 'flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-lg transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400';
  const primary = compact
    ? 'text-indigo-300 hover:text-white hover:bg-surface-hover'
    : 'text-white bg-indigo-600 hover:bg-indigo-500 shadow-sm shadow-indigo-500/20';

  const confirmDialog = (
    <ConfirmModal
      isOpen={pendingAction !== null}
      title={pendingAction === 'restart' ? 'Restart to Update' : 'Install Update'}
      message={`${pendingAction === 'restart' ? 'Restarting' : 'Installing the update'} will close ${openSessions} open session${openSessions === 1 ? '' : 's'}. Continue?`}
      confirmLabel={pendingAction === 'restart' ? 'Restart Now' : 'Install Now'}
      onConfirm={() => {
        const act = pendingAction;
        setPendingAction(null);
        if (act === 'install') installUpdate();
        else if (act === 'restart') restartApp();
      }}
      onClose={() => setPendingAction(null)}
    />
  );

  if (phase === 'checking' || phase === 'downloading') {
    const pct = progress === null ? null : Math.round(progress * 100);
    return (
      <span className={`${base} ${compact ? 'text-slate-300' : 'text-slate-200 bg-white/5'} cursor-default`}>
        <Loader2 className="h-3 w-3 animate-spin" />
        <span>{phase === 'checking' ? 'Preparing…' : pct === null ? 'Downloading…' : `Downloading ${pct}%`}</span>
      </span>
    );
  }

  if (phase === 'ready') {
    return (
      <>
        <button
          type="button"
          onClick={() => runOrConfirm('restart')}
          className={`${base} ${primary}`}
          title="Update installed. Restart to finish."
        >
          <RotateCw className="h-3 w-3" />
          <span>Restart to update</span>
        </button>
        {confirmDialog}
      </>
    );
  }

  if (phase === 'error') {
    return (
      <button
        type="button"
        onClick={() => {
          reset();
          onOpenRelease?.();
        }}
        className={`${base} text-rose-300 hover:text-rose-200 ${compact ? 'hover:bg-surface-hover' : 'bg-rose-500/10'}`}
        title={`Update failed: ${error ?? 'unknown error'}. Click to download manually.`}
      >
        <AlertTriangle className="h-3 w-3" />
        <span>{onOpenRelease ? 'Failed: download manually' : 'Update failed'}</span>
      </button>
    );
  }

  return (
    <>
      <button
        type="button"
        onClick={() => runOrConfirm('install')}
        className={`${base} ${primary}`}
        title="Download and install the update"
      >
        <Download className="h-3 w-3" />
        <span>{compact ? 'Install' : 'Install Update'}</span>
      </button>
      {confirmDialog}
    </>
  );
};
