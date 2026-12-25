import React, { useEffect, useCallback, useState, useRef } from 'react';
import { useFileManagerStore } from '../../stores/fileManagerStore';
import { tauriApi } from '../../services/tauri';
import { FilePane } from './FilePane';
import { ResizableSplitter } from '../Common/ResizableSplitter';
import { PromptModal } from '../Modal/PromptModal';
import { ChmodModal } from './ChmodModal';
import { FileEditorModal } from './FileEditorModal';
import { TransferConflictModal } from './TransferConflictModal';
import { ArrowRight, ArrowLeft, CloudOff, FolderTree, Repeat } from 'lucide-react';
import { useSettingsStore } from '../../stores/settingsStore';
import { DirectoryTree } from './DirectoryTree';
import { TransferDrawer } from './TransferDrawer';
import { BookmarkMenu } from './BookmarkMenu';
import { useFileTransfers } from './useFileTransfers';
import { useFileOperations } from './useFileOperations';
import { formatSafeCdCommand, syncCoordinator } from '../../utils/syncUtils';

interface DualPaneExplorerProps {
  sessionId: string | null;
}

export const DualPaneExplorer: React.FC<DualPaneExplorerProps> = ({ sessionId }) => {
  const {
    local,
    remote,
    remotePathBySession,
    setLocalSelected,
    setRemoteSelected,
    loadLocalDir,
    loadRemoteDir,
    goBack,
    goForward,
  } = useFileManagerStore();
  const sftpSyncToTerminal = useSettingsStore((state) => state.settings.sftpSyncToTerminal);
  const updateSetting = useSettingsStore((state) => state.updateSetting);
  const fileDoubleClickAction = useSettingsStore((state) => state.settings.fileDoubleClickAction);

  // Errors from delete/rename/transfer etc., shown inside the affected pane.
  const [opErrors, setOpErrors] = useState<{ local: string | null; remote: string | null }>({
    local: null,
    remote: null,
  });
  const reportError = useCallback((isRemote: boolean, message: string | null) => {
    setOpErrors((prev) => ({ ...prev, [isRemote ? 'remote' : 'local']: message }));
  }, []);

  const { transfer, handleDropTransfer, nativeDragOverPane, conflictState, resolveConflict } =
    useFileTransfers(sessionId, reportError);
  const {
    promptState,
    closePrompt,
    chmodState,
    setChmodState,
    editorState,
    setEditorState,
    handleBookmarkCurrentLocations,
    handleBookmarkFolder,
    handleRename,
    handleDelete,
    handleNewFile,
    handleNewFolder,
    handleChmodConfirm,
    handleOpenExternal,
    handleEdit,
    handleCopyFiles,
    handleStartNativeDrag,
  } = useFileOperations(sessionId, reportError);

  // FileZilla-style directory tree state
  const [localTreeHeightPercent, setLocalTreeHeightPercent] = useState<number>(() => {
    const saved = localStorage.getItem('openterm_local_tree_height');
    return saved ? Math.min(80, Math.max(15, parseInt(saved, 10))) : 35;
  });

  const [remoteTreeHeightPercent, setRemoteTreeHeightPercent] = useState<number>(() => {
    const saved = localStorage.getItem('openterm_remote_tree_height');
    return saved ? Math.min(80, Math.max(15, parseInt(saved, 10))) : 35;
  });

  const [showDirectoryTrees, setShowDirectoryTrees] = useState<boolean>(() => {
    const saved = localStorage.getItem('openterm_show_dir_trees');
    return saved !== null ? saved === 'true' : true;
  });

  const handleLocalTreeResize = useCallback((deltaY: number) => {
    if (!containerRef.current) return;
    const totalHeight = containerRef.current.clientHeight;
    if (totalHeight <= 0) return;
    setLocalTreeHeightPercent((prev) => {
      const deltaPercent = (deltaY / totalHeight) * 100;
      const next = Math.min(80, Math.max(15, prev + deltaPercent));
      localStorage.setItem('openterm_local_tree_height', Math.round(next).toString());
      return next;
    });
  }, []);

  const handleRemoteTreeResize = useCallback((deltaY: number) => {
    if (!containerRef.current) return;
    const totalHeight = containerRef.current.clientHeight;
    if (totalHeight <= 0) return;
    setRemoteTreeHeightPercent((prev) => {
      const deltaPercent = (deltaY / totalHeight) * 100;
      const next = Math.min(80, Math.max(15, prev + deltaPercent));
      localStorage.setItem('openterm_remote_tree_height', Math.round(next).toString());
      return next;
    });
  }, []);

  const toggleDirectoryTrees = () => {
    setShowDirectoryTrees((prev) => {
      const next = !prev;
      localStorage.setItem('openterm_show_dir_trees', String(next));
      return next;
    });
  };

  // Bi-directional SFTP -> Terminal directory synchronization
  const lastSyncedRemotePathRef = useRef<string>('');
  useEffect(() => {
    if (!sessionId || !remote.currentPath || !sftpSyncToTerminal) return;
    if (lastSyncedRemotePathRef.current === remote.currentPath) return;
    lastSyncedRemotePathRef.current = remote.currentPath;

    if (syncCoordinator.shouldSync(remote.currentPath, 'sftp')) {
      const cdCmd = formatSafeCdCommand(remote.currentPath);
      tauriApi.sshWrite(sessionId, cdCmd).catch(() => {});
    }
  }, [sessionId, remote.currentPath, sftpSyncToTerminal]);

  // Auto-sync watcher feedback for external editor
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    tauriApi.onRemoteFileSynced((payload) => {
      if (sessionId && payload.sessionId === sessionId) {
        loadRemoteDir(sessionId, remote.currentPath);
      }
    }).then((fn) => {
      unlisten = fn;
    }).catch(() => {});

    return () => {
      if (unlisten) unlisten();
    };
  }, [sessionId, remote.currentPath, loadRemoteDir]);

  // Dual pane split percentage
  const [localSplitPercent, setLocalSplitPercent] = useState<number>(() => {
    const saved = localStorage.getItem('openterm_sftp_split_percent');
    return saved ? Math.max(20, Math.min(80, parseFloat(saved))) : 50;
  });
  const containerRef = useRef<HTMLDivElement>(null);

  const handleDualPaneResize = (deltaX: number) => {
    if (!containerRef.current) return;
    const totalWidth = containerRef.current.clientWidth;
    if (totalWidth <= 0) return;
    const deltaPercent = (deltaX / totalWidth) * 100;
    setLocalSplitPercent((prev) => {
      const next = Math.max(20, Math.min(80, prev + deltaPercent));
      localStorage.setItem('openterm_sftp_split_percent', next.toFixed(1));
      return next;
    });
  };
  const handleDualPaneReset = useCallback(() => {
    setLocalSplitPercent(50);
    localStorage.setItem('openterm_sftp_split_percent', '50');
  }, []);

  const prevSessionIdRef = useRef<string | null>(null);

  useEffect(() => {
    if (!local.currentPath) {
      loadLocalDir('~');
    }
  }, [local.currentPath, loadLocalDir]);

  useEffect(() => {
    if (!sessionId) {
      prevSessionIdRef.current = null;
      return;
    }
    const cachedPath = remotePathBySession[sessionId];
    if (prevSessionIdRef.current !== sessionId) {
      // A different host: its predecessor's selection and errors do not carry over.
      if (prevSessionIdRef.current) {
        setRemoteSelected([]);
        reportError(true, null);
      }
      prevSessionIdRef.current = sessionId;
      const targetPath = cachedPath || '.';
      // Two hosts can share a path such as /root, so the path alone does not prove whose files these are.
      const shownSessionId = useFileManagerStore.getState().remoteSessionId;
      if (shownSessionId !== sessionId || remote.currentPath !== targetPath || remote.entries.length === 0) {
        loadRemoteDir(sessionId, targetPath);
      }
      return;
    }
    if (!remote.currentPath) {
      loadRemoteDir(sessionId, cachedPath || '.');
    }
  }, [sessionId, remote.currentPath, remote.entries.length, remotePathBySession, loadRemoteDir, setRemoteSelected, reportError]);

  return (
    <div className="flex flex-col h-full w-full overflow-hidden bg-surface relative [&_button:focus-visible]:outline-2 [&_button:focus-visible]:outline-solid [&_button:focus-visible]:-outline-offset-2 [&_button:focus-visible]:outline-indigo-400 [&_input[type=checkbox]:focus-visible]:outline-2 [&_input[type=checkbox]:focus-visible]:outline-solid [&_input[type=checkbox]:focus-visible]:outline-indigo-400">
      <div ref={containerRef} className="flex flex-1 min-h-0 w-full overflow-hidden relative">
        {/* Local Explorer Column */}
        <div style={{ width: `${localSplitPercent}%` }} className="h-full min-w-[min(150px,40%)] overflow-hidden flex flex-col">
          {showDirectoryTrees && (
            <>
              <div style={{ height: `${localTreeHeightPercent}%` }} className="min-h-[90px] overflow-hidden shrink-0">
                <DirectoryTree
                  currentPath={local.currentPath}
                  isRemote={false}
                  onSelectFolder={(p) => loadLocalDir(p)}
                />
              </div>
              <ResizableSplitter direction="vertical" onResize={handleLocalTreeResize} />
            </>
          )}
          <div className="flex-1 min-h-[120px] overflow-hidden flex flex-col">
            <FilePane
              title="Local Machine"
              isRemote={false}
              currentPath={local.currentPath}
              entries={local.entries}
              total={local.total}
              isLoading={local.isLoading}
              error={local.error}
              selectedPaths={local.selectedPaths}
              canGoBack={local.historyIndex > 0}
              fileDoubleClickAction={fileDoubleClickAction}
              canGoForward={local.historyIndex < local.history.length - 1}
              onGoBack={() => goBack(false)}
              onGoForward={() => goForward(false)}
              onSelect={setLocalSelected}
              onNavigate={(p) => loadLocalDir(p)}
              onRefresh={() => loadLocalDir(local.currentPath)}
              onEditFile={(entry) => handleEdit(entry, false)}
              onOpenExternal={(entry) => handleOpenExternal(entry, false)}
              onCopyFiles={(entry) => handleCopyFiles(entry, false)}
              onDropTransfer={(src, paths, target) => handleDropTransfer(false, src, paths, target)}
              onTransferItem={(entry) => transfer(true, [entry.path])}
              onTransferItems={(items) => transfer(true, items.map((e) => e.path))}
              operationError={opErrors.local}
              onDismissError={() => reportError(false, null)}
              onRenameItem={(entry) => handleRename(entry, false)}
              onDeleteItems={(items) => handleDelete(items, false)}
              onBookmarkFolder={(entry) => handleBookmarkFolder(entry, false)}
              onNewFile={() => handleNewFile(false)}
              onNewFolder={() => handleNewFolder(false)}
              onStartNativeDrag={handleStartNativeDrag}
              nativeDragOver={nativeDragOverPane === 'local'}
            />
          </div>
        </div>

        {/* Resizable Separator with Action Buttons */}
        <div className="flex items-center shrink-0">
          <div className="flex flex-col items-center justify-center gap-1.5 px-1.5 shrink-0 bg-app border-x border-line h-full">
            <button
              type="button"
              onClick={() => transfer(true, local.selectedPaths)}
              disabled={!sessionId || local.selectedPaths.length === 0}
              className="flex h-7 w-7 items-center justify-center rounded-md bg-surface border border-line text-slate-300 hover:text-white hover:bg-indigo-600 hover:border-indigo-600 cursor-pointer disabled:opacity-20 disabled:cursor-not-allowed disabled:hover:bg-surface transition-colors"
              title="Upload to Remote Host (Push)"
              aria-label="Upload to Remote Host (Push)"
            >
              <ArrowRight className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => transfer(false, remote.selectedPaths)}
              disabled={!sessionId || remote.selectedPaths.length === 0}
              className="flex h-7 w-7 items-center justify-center rounded-md bg-surface border border-line text-slate-300 hover:text-white hover:bg-indigo-600 hover:border-indigo-600 cursor-pointer disabled:opacity-20 disabled:cursor-not-allowed disabled:hover:bg-surface transition-colors"
              title="Download to Local Machine (Pull)"
              aria-label="Download to Local Machine (Pull)"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
            </button>

            <button
              type="button"
              onClick={toggleDirectoryTrees}
              className={`flex h-7 w-7 items-center justify-center rounded-md bg-surface border border-line transition-colors cursor-pointer ${
                showDirectoryTrees
                  ? 'text-indigo-400 border-indigo-500/50 bg-indigo-950/20'
                  : 'text-slate-400 hover:text-white hover:bg-surface-hover'
              }`}
              title={showDirectoryTrees ? 'Hide Directory Trees' : 'Show Directory Trees'}
              aria-label="Directory trees"
              aria-pressed={showDirectoryTrees}
            >
              <FolderTree className="h-3.5 w-3.5" />
            </button>

            <div className="relative mt-2 pt-2 border-t border-line">
              <button
                type="button"
                onClick={() => updateSetting('sftpSyncToTerminal', !sftpSyncToTerminal)}
                className={`flex h-7 w-7 items-center justify-center rounded-md bg-surface border border-line transition-colors cursor-pointer ${
                  sftpSyncToTerminal
                    ? 'text-emerald-400 border-emerald-500/50 bg-emerald-950/20'
                    : 'text-slate-500 hover:text-slate-300 hover:bg-surface-hover'
                }`}
                aria-label="SFTP to Terminal Auto-CD"
                aria-pressed={sftpSyncToTerminal}
                title={
                  sftpSyncToTerminal
                    ? 'SFTP to Terminal Auto-CD Active (Navigating folders runs cd in terminal)'
                    : 'SFTP to Terminal Auto-CD Paused (Click to enable)'
                }
              >
                <Repeat className="h-3.5 w-3.5" />
              </button>
            </div>

            <BookmarkMenu sessionId={sessionId} onBookmarkCurrent={handleBookmarkCurrentLocations} />
          </div>
          <ResizableSplitter onResize={handleDualPaneResize} onDoubleClick={handleDualPaneReset} />
        </div>

        {/* Remote Explorer Column */}
        <div style={{ width: `${100 - localSplitPercent}%` }} className="h-full min-w-[min(150px,40%)] overflow-hidden flex flex-col">
          {sessionId ? (
            <>
              {showDirectoryTrees && (
                <>
                  <div style={{ height: `${remoteTreeHeightPercent}%` }} className="min-h-[90px] overflow-hidden shrink-0">
                    <DirectoryTree
                      currentPath={remote.currentPath}
                      isRemote={true}
                      sessionId={sessionId}
                      onSelectFolder={(p) => loadRemoteDir(sessionId, p)}
                    />
                  </div>
                  <ResizableSplitter direction="vertical" onResize={handleRemoteTreeResize} />
                </>
              )}
              <div className="flex-1 min-h-[120px] overflow-hidden flex flex-col">
                <FilePane
                  title="Remote SFTP"
                  isRemote={true}
                  currentPath={remote.currentPath}
                  entries={remote.entries}
                  total={remote.total}
                  isLoading={remote.isLoading}
                  error={remote.error}
                  selectedPaths={remote.selectedPaths}
                  canGoBack={remote.historyIndex > 0}
                  canGoForward={remote.historyIndex < remote.history.length - 1}
                  onGoBack={() => sessionId && goBack(true, sessionId)}
                  fileDoubleClickAction={fileDoubleClickAction}
                  onGoForward={() => sessionId && goForward(true, sessionId)}
                  onSelect={setRemoteSelected}
                  onNavigate={(p) => loadRemoteDir(sessionId, p)}
                  onRefresh={() => loadRemoteDir(sessionId, remote.currentPath)}
                  onDropTransfer={(src, paths, target) => handleDropTransfer(true, src, paths, target)}
                  onEditFile={(entry) => handleEdit(entry, true)}
                  onOpenExternal={(entry) => handleOpenExternal(entry, true)}
                  onCopyFiles={(entry) => handleCopyFiles(entry, true)}
                  onTransferItem={(entry) => transfer(false, [entry.path])}
                  onTransferItems={(items) => transfer(false, items.map((e) => e.path))}
                  operationError={opErrors.remote}
                  onDismissError={() => reportError(true, null)}
                  onRenameItem={(entry) => handleRename(entry, true)}
                  onChmodItem={(entry) => setChmodState({ isOpen: true, entry })}
                  onDeleteItems={(items) => handleDelete(items, true)}
                  onBookmarkFolder={(entry) => handleBookmarkFolder(entry, true)}
                  onNewFile={() => handleNewFile(true)}
                  onNewFolder={() => handleNewFolder(true)}
                  onStartNativeDrag={handleStartNativeDrag}
                  nativeDragOver={nativeDragOverPane === 'remote'}
                />
              </div>
            </>
          ) : (
            <div className="flex flex-1 flex-col items-center justify-center bg-surface text-center p-8">
              <div className="mb-2.5 flex h-10 w-10 items-center justify-center rounded-lg bg-app border border-line">
                <CloudOff className="h-5 w-5 text-slate-500" />
              </div>
              <p className="text-xs font-medium text-slate-300">Remote Offline</p>
              <p className="text-xs text-slate-500 mt-1 max-w-xs">
                Connect to an active SSH profile to browse remote filesystem.
              </p>
            </div>
          )}
        </div>
      </div>

      {/* Docked SFTP Transfer Drawer */}
      <TransferDrawer />

      {/* Modals */}
      <PromptModal
        isOpen={promptState.isOpen}
        title={promptState.title}
        message={promptState.message}
        initialValue={promptState.initialValue}
        placeholder={promptState.placeholder}
        confirmLabel={promptState.confirmLabel}
        isDanger={promptState.isDanger}
        isConfirmOnly={promptState.isConfirmOnly}
        onConfirm={promptState.onConfirm}
        onClose={closePrompt}
      />

      <ChmodModal
        isOpen={chmodState.isOpen}
        fileName={chmodState.entry?.name || ''}
        currentMode={chmodState.entry?.permissions}
        onConfirm={handleChmodConfirm}
        onClose={() => setChmodState({ isOpen: false, entry: null })}
      />

      <FileEditorModal
        isOpen={editorState.isOpen}
        filePath={editorState.filePath}
        isRemote={editorState.isRemote}
        sessionId={sessionId || undefined}
        onClose={() => setEditorState({ isOpen: false, filePath: '', isRemote: true })}
        onSaved={() => {
          if (sessionId && editorState.isRemote) {
            loadRemoteDir(sessionId, remote.currentPath);
          } else {
            loadLocalDir(local.currentPath);
          }
        }}
      />

      <TransferConflictModal
        isOpen={conflictState.isOpen}
        conflict={conflictState.conflict}
        onResolve={(action, applyToAll) => resolveConflict({ action, applyToAll })}
        onCancel={() => resolveConflict(null)}
      />
    </div>
  );
};
