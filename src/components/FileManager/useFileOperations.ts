import { useCallback, useState } from 'react';
import { useFileManagerStore } from '../../stores/fileManagerStore';
import { useSessionStore } from '../../stores/sessionStore';
import { useSettingsStore } from '../../stores/settingsStore';
import { tauriApi } from '../../services/tauri';
import { getBasename, joinLocalPath, joinRemotePath } from '../../utils/pathUtils';
import { renderDragLabel } from '../../utils/dragLabel';
import { summarizeNames } from '../../utils/selection';
import { remoteCachePath } from '../../utils/cachePath';
import { FileEntry } from '../../types';

interface PromptState {
  isOpen: boolean;
  title: string;
  message?: string;
  initialValue?: string;
  placeholder?: string;
  confirmLabel?: string;
  isDanger?: boolean;
  isConfirmOnly?: boolean;
  onConfirm: (val: string) => void;
}

/** Delete/rename/create/chmod/bookmark prompts, the editor, and OS clipboard/drag-out. */
export function useFileOperations(
  sessionId: string | null,
  reportError: (isRemote: boolean, message: string) => void
) {
  const { local, remote, loadLocalDir, loadRemoteDir } = useFileManagerStore();
  const addSessionBookmark = useSessionStore((state) => state.addSessionBookmark);
  const fileEditorType = useSettingsStore((state) => state.settings.fileEditorType);
  const customEditorCommand = useSettingsStore((state) => state.settings.customEditorCommand);

  const [promptState, setPromptState] = useState<PromptState>({
    isOpen: false,
    title: '',
    onConfirm: () => {},
  });
  const [chmodState, setChmodState] = useState<{ isOpen: boolean; entry: FileEntry | null }>({
    isOpen: false,
    entry: null,
  });
  const [editorState, setEditorState] = useState<{ isOpen: boolean; filePath: string; isRemote: boolean }>({
    isOpen: false,
    filePath: '',
    isRemote: true,
  });

  const closePrompt = useCallback(() => setPromptState((prev) => ({ ...prev, isOpen: false })), []);

  const handleBookmarkCurrentLocations = (onSaved: () => void) => {
    if (!sessionId) return;
    const defaultName = `${getBasename(local.currentPath) || 'Local'} ↔ ${getBasename(remote.currentPath) || 'Remote'}`;
    setPromptState({
      isOpen: true,
      title: 'Bookmark Current Locations',
      message: 'Enter a display label for this bookmark pair:',
      initialValue: defaultName,
      confirmLabel: 'Save Bookmark',
      onConfirm: (label) => {
        addSessionBookmark(sessionId, {
          id: crypto.randomUUID(),
          name: label.trim() || defaultName,
          localPath: local.currentPath,
          remotePath: remote.currentPath,
        });
        onSaved();
        closePrompt();
      },
    });
  };

  const handleBookmarkFolder = (entry: FileEntry, isRemote: boolean) => {
    if (!sessionId) return;
    setPromptState({
      isOpen: true,
      title: `Bookmark ${isRemote ? 'Remote' : 'Local'} Folder`,
      message: 'Enter a display label for this bookmark:',
      initialValue: entry.name,
      confirmLabel: 'Save Bookmark',
      onConfirm: (label) => {
        addSessionBookmark(sessionId, {
          id: crypto.randomUUID(),
          name: label.trim() || entry.name,
          localPath: isRemote ? undefined : entry.path,
          remotePath: isRemote ? entry.path : undefined,
        });
        closePrompt();
      },
    });
  };

  const refresh = (isRemote: boolean) => {
    const { local: l, remote: r } = useFileManagerStore.getState();
    if (!isRemote) loadLocalDir(l.currentPath);
    else if (sessionId) loadRemoteDir(sessionId, r.currentPath);
  };

  /** Runs one create/rename/chmod call, refreshes the pane, and reports a failure inline. */
  const runOp = async (isRemote: boolean, failure: string, op: () => Promise<void>) => {
    try {
      await op();
      refresh(isRemote);
    } catch (err: any) {
      reportError(isRemote, `${failure}: ${err?.message || err}`);
    } finally {
      closePrompt();
    }
  };

  const handleRename = (entry: FileEntry, isRemote: boolean) => {
    setPromptState({
      isOpen: true,
      title: `Rename ${entry.isDir ? 'Folder' : 'File'}`,
      initialValue: entry.name,
      confirmLabel: 'Rename',
      onConfirm: async (newName: string) => {
        if (!newName || newName === entry.name || (isRemote && !sessionId)) {
          closePrompt();
          return;
        }
        await runOp(isRemote, 'Failed to rename', () =>
          isRemote
            ? tauriApi.sftpRename(sessionId!, entry.path, joinRemotePath(remote.currentPath, newName))
            : tauriApi.localRename(entry.path, joinLocalPath(local.currentPath, newName))
        );
      },
    });
  };

  const handleDelete = (entries: FileEntry[], isRemote: boolean) => {
    if (entries.length === 0 || (isRemote && !sessionId)) return;
    const [first] = entries;
    const many = entries.length > 1;
    setPromptState({
      isOpen: true,
      title: many ? `Delete ${entries.length} Items` : `Delete ${first.isDir ? 'Folder' : 'File'}`,
      message: many
        ? `Are you sure you want to permanently delete ${entries.length} items (${summarizeNames(entries.map((e) => e.name))})?${
            entries.some((e) => e.isDir) ? ' All files inside folders will also be deleted.' : ''
          }`
        : `Are you sure you want to permanently delete "${first.name}"?${
            first.isDir ? ' All files inside will also be deleted.' : ''
          }`,
      confirmLabel: 'Delete',
      isDanger: true,
      isConfirmOnly: true,
      onConfirm: async () => {
        // Close first so a second Enter cannot start the same deletion twice.
        closePrompt();
        const failures: string[] = [];
        for (const entry of entries) {
          try {
            if (isRemote) await tauriApi.sftpRemove(sessionId!, entry.path, entry.isDir);
            else await tauriApi.localRemove(entry.path, entry.isDir);
          } catch (err: any) {
            failures.push(`${entry.name} (${err?.message || err})`);
          }
        }
        refresh(isRemote);
        if (failures.length > 0) {
          reportError(
            isRemote,
            `Failed to delete ${failures.length} of ${entries.length}: ${summarizeNames(failures)}`
          );
        }
      },
    });
  };

  const handleNew = (isRemote: boolean, isFolder: boolean) => {
    setPromptState({
      isOpen: true,
      title: isFolder ? 'Create New Folder' : 'Create New File',
      placeholder: isFolder ? 'new-folder' : 'filename.txt',
      confirmLabel: 'Create',
      onConfirm: async (name: string) => {
        if (!name || (isRemote && !sessionId)) {
          closePrompt();
          return;
        }
        await runOp(isRemote, `Failed to create ${isFolder ? 'folder' : 'file'}`, () => {
          if (isRemote) {
            const path = joinRemotePath(remote.currentPath, name);
            return isFolder ? tauriApi.sftpMkdir(sessionId!, path) : tauriApi.sftpTouch(sessionId!, path);
          }
          const path = joinLocalPath(local.currentPath, name);
          return isFolder ? tauriApi.localMkdir(path) : tauriApi.localTouch(path);
        });
      },
    });
  };

  const handleChmodConfirm = async (mode: number) => {
    const entry = chmodState.entry;
    if (!sessionId || !entry) return;
    await runOp(true, 'Failed to change permissions', () => tauriApi.sftpChmod(sessionId, entry.path, mode));
    setChmodState({ isOpen: false, entry: null });
  };

  const handleOpenExternal = async (entry: FileEntry, isRemote: boolean) => {
    const editorCommand = fileEditorType === 'custom' && customEditorCommand ? customEditorCommand : undefined;
    try {
      if (isRemote) {
        if (!sessionId) return;
        const { dir, file: targetLocal } = remoteCachePath(sessionId, entry.path, 'edit');
        await tauriApi.localMkdir(dir);
        await tauriApi.sftpDownloadSync(sessionId, entry.path, targetLocal);
        await tauriApi.openInExternalEditor(targetLocal, editorCommand);
        // Start background watcher that auto-syncs file changes back to SFTP on save
        await tauriApi.watchAndSyncRemoteFile(sessionId, entry.path, targetLocal);
      } else {
        await tauriApi.openInExternalEditor(entry.path, editorCommand);
      }
    } catch (err: any) {
      reportError(isRemote, `Failed to open ${entry.name} in external editor: ${err?.message || err}`);
    }
  };

  const handleEdit = (entry: FileEntry, isRemote: boolean) => {
    if (fileEditorType !== 'builtin') {
      handleOpenExternal(entry, isRemote);
    } else {
      setEditorState({ isOpen: true, filePath: entry.path, isRemote });
    }
  };

  /** Downloads remote files to the cache so the OS can reference real local files. */
  const cacheRemoteFiles = async (session: string, paths: string[]) => {
    const cached: string[] = [];
    for (const remotePath of paths) {
      const { dir, file } = remoteCachePath(session, remotePath, 'export');
      await tauriApi.localMkdir(dir);
      await tauriApi.sftpDownloadSync(session, remotePath, file);
      cached.push(file);
    }
    return cached;
  };

  const handleCopyFiles = async (entry: FileEntry, isRemote: boolean) => {
    const paths = isRemote ? remote.selectedPaths : local.selectedPaths;
    const list = paths.includes(entry.path) ? paths : [entry.path];

    // Put real files onto system clipboard for OS paste (Explorer / Finder / Desktop)
    try {
      if (!isRemote) {
        await tauriApi.copyFilesToClipboard(list);
      } else if (sessionId) {
        await tauriApi.copyFilesToClipboard(await cacheRemoteFiles(sessionId, list));
      }
    } catch (err: any) {
      reportError(isRemote, `Failed to copy files: ${err?.message || err}`);
    }
  };

  const handleStartNativeDrag = useCallback(
    async (paths: string[], isRemote: boolean) => {
      try {
        const filenames = paths.map((p) => p.split(/[/\\]/).pop() || 'file');
        const icon = renderDragLabel(filenames);

        if (!isRemote) {
          await tauriApi.startNativeDrag(paths, icon);
        } else if (sessionId) {
          await tauriApi.startNativeDrag(await cacheRemoteFiles(sessionId, paths), icon);
        }
      } catch (err: any) {
        // An abandoned drag resolves normally in the backend, so every rejection is a real failure.
        reportError(isRemote, `Failed to drag files out: ${err?.message || err}`);
      }
    },
    [sessionId, reportError]
  );

  return {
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
    handleNewFile: (isRemote: boolean) => handleNew(isRemote, false),
    handleNewFolder: (isRemote: boolean) => handleNew(isRemote, true),
    handleChmodConfirm,
    handleOpenExternal,
    handleEdit,
    handleCopyFiles,
    handleStartNativeDrag,
  };
}
