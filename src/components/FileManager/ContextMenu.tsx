import React, { useEffect, useLayoutEffect, useState, useRef } from 'react';
import { calculateMenuPosition } from '../../utils/menuUtils';
import {
  FileEdit,
  ArrowDownToLine,
  ArrowUpFromLine,
  Pencil,
  ExternalLink,
  Shield,
  Trash2,
  FilePlus,
  FolderPlus,
  RotateCw,
  Copy,
  Bookmark,
} from 'lucide-react';
import { FileEntry } from '../../types';

export interface ContextMenuPosition {
  x: number;
  y: number;
}

interface ContextMenuProps {
  position: ContextMenuPosition;
  targetEntry?: FileEntry | null;
  isRemote: boolean;
  /** Paths the batch actions apply to (the selection, or just the right-clicked row). */
  selectionPaths?: string[];
  onClose: () => void;
  onEdit?: (entry: FileEntry) => void;
  onTransfer?: (entry: FileEntry) => void;
  onRename?: (entry: FileEntry) => void;
  onOpenExternal?: (entry: FileEntry) => void;
  onCopyFiles?: (entry: FileEntry) => void;
  onChmod?: (entry: FileEntry) => void;
  onDelete?: (entry: FileEntry) => void;
  onBookmarkFolder?: (entry: FileEntry) => void;
  onNewFile?: () => void;
  onNewFolder?: () => void;
  onRefresh?: () => void;
}

export const ContextMenu: React.FC<ContextMenuProps> = ({
  position,
  targetEntry,
  isRemote,
  selectionPaths = [],
  onClose,
  onEdit,
  onTransfer,
  onRename,
  onOpenExternal,
  onCopyFiles,
  onChmod,
  onDelete,
  onBookmarkFolder,
  onNewFile,
  onNewFolder,
  onRefresh,
}) => {
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
      }
    };

    window.addEventListener('mousedown', handleClickOutside);
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('mousedown', handleClickOutside);
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [onClose]);

  const [coords, setCoords] = useState(() =>
    calculateMenuPosition(position, { width: 180, height: 280 })
  );

  useLayoutEffect(() => {
    if (menuRef.current) {
      const rect = menuRef.current.getBoundingClientRect();
      setCoords(calculateMenuPosition(position, { width: rect.width, height: rect.height }));
    }
  }, [position]);

  const style: React.CSSProperties = {
    top: `${coords.y}px`,
    left: `${coords.x}px`,
  };

  // Edit, rename and permissions only make sense for one item.
  const isMulti = selectionPaths.length > 1;
  const itemsSuffix = isMulti ? ` ${selectionPaths.length} Items` : '';

  const handleCopyPath = () => {
    if (targetEntry) {
      navigator.clipboard.writeText(isMulti ? selectionPaths.join('\n') : targetEntry.path);
    }
    onClose();
  };

  return (
    <div
      ref={menuRef}
      style={style}
      className="fixed z-50 min-w-[160px] rounded-md bg-surface-subtle border border-line p-1 shadow-2xl text-xs text-slate-300 font-sans select-none animate-in fade-in zoom-in-95 duration-100"
    >
      {targetEntry ? (
        <>
          {/* Target File/Folder Info Header */}
          <div className="px-2 py-1 text-xs text-slate-500 font-mono truncate border-b border-line mb-1">
            {isMulti ? `${selectionPaths.length} items selected` : targetEntry.name}
          </div>

          {!targetEntry.isDir && onEdit && (
            <button
              type="button"
              disabled={isMulti}
              onClick={() => {
                onEdit(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left disabled:opacity-40 disabled:pointer-events-none"
            >
              <FileEdit className="h-3.5 w-3.5" />
              <span>Edit File</span>
            </button>
          )}

          {!targetEntry.isDir && onOpenExternal && (
            <button
              type="button"
              disabled={isMulti}
              onClick={() => {
                onOpenExternal(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left disabled:opacity-40 disabled:pointer-events-none"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              <span>Open in External Editor</span>
            </button>
          )}

          {onTransfer && (
            <button
              type="button"
              onClick={() => {
                onTransfer(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left"
            >
              {isRemote ? (
                <>
                  <ArrowDownToLine className="h-3.5 w-3.5 text-sky-400" />
                  <span>Download{itemsSuffix}</span>
                </>
              ) : (
                <>
                  <ArrowUpFromLine className="h-3.5 w-3.5 text-indigo-400" />
                  <span>Upload{itemsSuffix}</span>
                </>
              )}
            </button>
          )}

          {onRename && (
            <button
              type="button"
              disabled={isMulti}
              onClick={() => {
                onRename(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left disabled:opacity-40 disabled:pointer-events-none"
            >
              <Pencil className="h-3.5 w-3.5" />
              <span>Rename</span>
            </button>
          )}

          {isRemote && onChmod && (
            <button
              type="button"
              disabled={isMulti}
              onClick={() => {
                onChmod(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left disabled:opacity-40 disabled:pointer-events-none"
            >
              <Shield className="h-3.5 w-3.5 text-amber-400" />
              <span>Permissions</span>
            </button>
          )}

          {targetEntry.isDir && onBookmarkFolder && (
            <button
              type="button"
              disabled={isMulti}
              onClick={() => {
                onBookmarkFolder(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-amber-600 hover:text-white transition-colors cursor-pointer text-left disabled:opacity-40 disabled:pointer-events-none"
            >
              <Bookmark className="h-3.5 w-3.5 text-amber-400" />
              <span>Bookmark Folder</span>
            </button>
          )}

          <button
            type="button"
            onClick={handleCopyPath}
            className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left"
          >
            <Copy className="h-3.5 w-3.5 text-slate-400" />
            <span>Copy {isMulti ? 'Paths' : 'Path'}</span>
          </button>

          <button
            type="button"
            onClick={() => {
              if (onCopyFiles) {
                onCopyFiles(targetEntry);
              } else {
                navigator.clipboard.writeText(targetEntry.path);
              }
              onClose();
            }}
            className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left"
          >
            <Copy className="h-3.5 w-3.5 text-slate-400" />
            <span>Copy {isMulti ? 'Files' : 'File'} (Ctrl+C)</span>
          </button>
          <div className="my-1 border-t border-line" />

          {onDelete && (
            <button
              type="button"
              onClick={() => {
                onDelete(targetEntry);
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-rose-600 hover:text-white text-rose-300 transition-colors cursor-pointer text-left"
            >
              <Trash2 className="h-3.5 w-3.5" />
              <span>Delete{itemsSuffix}</span>
            </button>
          )}
        </>
      ) : (
        <>
          {onNewFile && (
            <button
              type="button"
              onClick={() => {
                onNewFile();
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left"
            >
              <FilePlus className="h-3.5 w-3.5 text-indigo-400" />
              <span>New File</span>
            </button>
          )}

          {onNewFolder && (
            <button
              type="button"
              onClick={() => {
                onNewFolder();
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left"
            >
              <FolderPlus className="h-3.5 w-3.5 text-amber-400" />
              <span>New Folder</span>
            </button>
          )}

          {onRefresh && (
            <button
              type="button"
              onClick={() => {
                onRefresh();
                onClose();
              }}
              className="flex w-full items-center gap-2 px-2 py-1.5 rounded hover:bg-indigo-600 hover:text-white transition-colors cursor-pointer text-left"
            >
              <RotateCw className="h-3.5 w-3.5 text-slate-400" />
              <span>Refresh</span>
            </button>
          )}
        </>
      )}
    </div>
  );
};
