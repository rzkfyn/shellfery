import { useCallback, useEffect, useRef, useState } from 'react';
import type { DragDropEvent } from '@tauri-apps/api/webview';
import { useFileManagerStore } from '../../stores/fileManagerStore';
import { useTransferStore, QueueItem } from '../../stores/transferStore';
import { tauriApi } from '../../services/tauri';
import { getBasename, joinLocalPath, joinRemotePath } from '../../utils/pathUtils';
import { shouldTransferOnConflict, resolveDestinationPath } from '../../utils/conflictUtils';
import { summarizeNames } from '../../utils/selection';
import { ConflictDetails } from './TransferConflictModal';
import { ConflictAction } from '../../types';

type ConflictDecision = { action: ConflictAction; applyToAll: boolean } | null;

/** Conflict prompts, queueing transfers, and native OS drag-and-drop. */
export function useFileTransfers(
  sessionId: string | null,
  reportError: (isRemote: boolean, message: string) => void
) {
  const enqueueBatch = useTransferStore((state) => state.enqueueBatch);
  const loadLocalDir = useFileManagerStore((state) => state.loadLocalDir);

  const [conflictState, setConflictState] = useState<{
    isOpen: boolean;
    conflict: ConflictDetails | null;
    resolver: ((decision: ConflictDecision) => void) | null;
  }>({ isOpen: false, conflict: null, resolver: null });

  const promptConflict = useCallback(
    (conflict: ConflictDetails): Promise<ConflictDecision> =>
      new Promise((resolve) => setConflictState({ isOpen: true, conflict, resolver: resolve })),
    []
  );

  const resolveConflict = (decision: ConflictDecision) => {
    conflictState.resolver?.(decision);
    setConflictState({ isOpen: false, conflict: null, resolver: null });
  };

  const transfer = useCallback(
    async (isUpload: boolean, sourcePaths: string[], targetFolder?: string) => {
      if (!sessionId || sourcePaths.length === 0) return;

      const { local, remote } = useFileManagerStore.getState();
      const destDir = targetFolder || (isUpload ? remote.currentPath : local.currentPath);
      const sourceEntries = new Map((isUpload ? local : remote).entries.map((e) => [e.path, e]));

      // Resolve every conflict first, then hand the whole batch to the queue.
      let sessionConflictAction: ConflictAction | null = null;
      const items: QueueItem[] = [];
      const failures: { name: string; error: string }[] = [];

      for (const srcPath of sourcePaths) {
        const fileName = getBasename(srcPath) || 'file';
        try {
          let finalDest = isUpload
            ? joinRemotePath(destDir, fileName)
            : joinLocalPath(destDir, fileName);

          // Check if destination exists
          const destStat = isUpload
            ? await tauriApi.sftpStat(sessionId, finalDest)
            : await tauriApi.localStat(finalDest);

          if (destStat.exists) {
            const srcStat = isUpload
              ? await tauriApi.localStat(srcPath)
              : await tauriApi.sftpStat(sessionId, srcPath);

            let actionToUse = sessionConflictAction;

            if (!actionToUse) {
              const decision = await promptConflict({
                fileName,
                sourcePath: srcPath,
                destPath: finalDest,
                isUpload,
                sourceStat: { size: srcStat.size, modified: srcStat.modified },
                destStat,
              });

              // User canceled: drop this and the remaining files.
              if (!decision) break;

              actionToUse = decision.action;
              if (decision.applyToAll) sessionConflictAction = decision.action;
            }

            if (actionToUse === 'skip') continue;

            if (actionToUse === 'overwrite_newer' || actionToUse === 'overwrite_size') {
              if (!shouldTransferOnConflict(actionToUse, srcStat, destStat)) continue;
            } else if (actionToUse === 'rename') {
              const resolved = await resolveDestinationPath(finalDest, 'rename', async (p) => {
                const stat = isUpload
                  ? await tauriApi.sftpStat(sessionId, p)
                  : await tauriApi.localStat(p);
                return stat.exists;
              });
              if (!resolved) continue;
              finalDest = resolved;
            }
          }

          const entry = sourceEntries.get(srcPath);
          items.push({ src: srcPath, dest: finalDest, size: entry?.size, isDir: entry?.isDir });
        } catch (err: any) {
          failures.push({ name: fileName, error: String(err?.message || err) });
        }
      }

      if (items.length > 0) {
        const result = await enqueueBatch(sessionId, isUpload, items);
        failures.push(...result.failed);
      }

      if (failures.length > 0) {
        reportError(
          isUpload,
          `Failed to ${isUpload ? 'upload' : 'download'} ${failures.length} of ${sourcePaths.length}: ${summarizeNames(
            failures.map((f) => `${f.name} (${f.error})`)
          )}`
        );
      }
    },
    [sessionId, promptConflict, enqueueBatch, reportError]
  );

  const handleDropTransfer = useCallback(
    async (
      targetIsRemote: boolean,
      source: 'local' | 'remote',
      paths: string[],
      targetFolder?: string
    ) => {
      if (!sessionId || paths.length === 0) return;

      if (targetIsRemote && source === 'local') {
        await transfer(true, paths, targetFolder);
      } else if (!targetIsRemote && source === 'remote') {
        await transfer(false, paths, targetFolder);
      }
    },
    [sessionId, transfer]
  );

  // Track which pane the native OS drag is hovering over
  const [nativeDragOverPane, setNativeDragOverPane] = useState<'local' | 'remote' | null>(null);

  // Ref-stable callback avoids re-registering the Tauri native listener on
  // every render (which stacks listeners and causes duplicate transfers).
  const dropHandlerRef = useRef((_event: DragDropEvent) => {});
  useEffect(() => {
    dropHandlerRef.current = (event: DragDropEvent) => {
      // Visual feedback for native drag hover
      if (event.type === 'enter' || event.type === 'over') {
        const dpr = window.devicePixelRatio || 1;
        const el =
          document.elementFromPoint(event.position.x / dpr, event.position.y / dpr) ||
          document.elementFromPoint(event.position.x, event.position.y);
        const paneEl = el?.closest('[data-file-pane]');
        if (paneEl) {
          setNativeDragOverPane(paneEl.getAttribute('data-pane-is-remote') === 'true' ? 'remote' : 'local');
        } else {
          setNativeDragOverPane(sessionId && (event.position.x / dpr) > window.innerWidth / 2 ? 'remote' : 'local');
        }
        return;
      }
      if (event.type === 'leave') {
        setNativeDragOverPane(null);
        return;
      }

      // Drop
      setNativeDragOverPane(null);
      const { paths, position } = event;
      if (!paths || paths.length === 0) return;

      const dpr = window.devicePixelRatio || 1;
      const targetEl =
        document.elementFromPoint(position.x / dpr, position.y / dpr) ||
        document.elementFromPoint(position.x, position.y);

      const folderRow = targetEl?.closest('[data-file-row][data-is-dir="true"]');
      const paneEl = targetEl?.closest('[data-file-pane]');

      if (folderRow) {
        const targetFolder = folderRow.getAttribute('data-entry-path');
        const isRemoteFolder = folderRow.getAttribute('data-is-remote') === 'true';
        if (targetFolder) {
          if (isRemoteFolder && sessionId) {
            handleDropTransfer(true, 'local', paths, targetFolder);
          } else if (!isRemoteFolder) {
            if (paths.length === 1 && paths[0]) {
              loadLocalDir(targetFolder);
            }
          }
          return;
        }
      }

      const isRemotePane = paneEl
        ? paneEl.getAttribute('data-pane-is-remote') === 'true'
        : (sessionId ? (position.x / dpr) > window.innerWidth / 2 : false);

      const currentRemote = useFileManagerStore.getState().remote.currentPath;

      if (isRemotePane && sessionId) {
        const targetDir = paneEl?.getAttribute('data-pane-current-path') || currentRemote;
        handleDropTransfer(true, 'local', paths, targetDir);
      } else {
        const currentLocal = useFileManagerStore.getState().local.currentPath;
        const targetDir = paneEl?.getAttribute('data-pane-current-path') || currentLocal;
        if (paths.length === 1 && paths[0]) {
          tauriApi.localStat(paths[0]).then((stat) => {
            if (stat.isDir && paths[0] !== targetDir) {
              const name = paths[0].split(/[/\\]/).pop() || '';
              const dest = joinLocalPath(targetDir, name);
              if (dest !== paths[0]) {
                tauriApi.localCopy(paths[0], dest).then(() => loadLocalDir(targetDir)).catch(() => {});
              } else {
                loadLocalDir(paths[0]);
              }
            } else if (!stat.isDir) {
              const name = paths[0].split(/[/\\]/).pop() || '';
              const dest = joinLocalPath(targetDir, name);
              if (dest !== paths[0]) {
                tauriApi.localCopy(paths[0], dest).then(() => loadLocalDir(targetDir)).catch(() => {});
              }
            }
          }).catch(() => {
            loadLocalDir(targetDir);
          });
        } else if (paths.length > 1) {
          Promise.all(
            paths.map((p) => {
              const name = p.split(/[/\\]/).pop() || '';
              const dest = joinLocalPath(targetDir, name);
              return dest !== p ? tauriApi.localCopy(p, dest) : Promise.resolve();
            })
          ).then(() => loadLocalDir(targetDir)).catch(() => {});
        }
      }
    };
  }, [sessionId, handleDropTransfer, loadLocalDir]);

  // Register the Tauri native drag-drop listener exactly once.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    tauriApi
      .onDragDropEvent((event) => {
        dropHandlerRef.current(event);
      })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch((err) => {
        console.warn('Native drag-drop listener not registered:', err);
      });

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, []);

  return { transfer, handleDropTransfer, nativeDragOverPane, conflictState, resolveConflict };
}
