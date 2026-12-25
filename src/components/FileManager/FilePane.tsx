import React, { useRef, useState, useMemo, useEffect, useId } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { FileEntry } from '../../types';
import { FileItemRow } from './FileItemRow';
import { PathBreadcrumb } from './PathBreadcrumb';
import { ContextMenu, ContextMenuPosition } from './ContextMenu';
import { Loader2, ChevronUp, ChevronDown, ArrowDownToLine, Search, X, Check, RotateCcw, Trash2 } from 'lucide-react';
import { useColumnConfigStore } from '../../stores/columnConfigStore';
import { clickSelect, pruneSelection, extendSelection } from '../../utils/selection';

type SortKey = 'name' | 'size' | 'modified';
type SortDir = 'asc' | 'desc';

const filterByName = (entries: FileEntry[], query: string) => {
  if (!query.trim()) return entries;
  const tokens = query.toLowerCase().trim().split(/\s+/);
  return entries.filter((e) => {
    const name = e.name.toLowerCase();
    return tokens.every((t) => name.includes(t));
  });
};

interface FilePaneProps {
  title: string;
  isRemote?: boolean;
  currentPath: string;
  entries: FileEntry[];
  total: number;
  isLoading: boolean;
  error: string | null;
  selectedPaths: string[];
  canGoBack?: boolean;
  canGoForward?: boolean;
  fileDoubleClickAction?: 'transfer' | 'edit';
  onGoBack?: () => void;
  onGoForward?: () => void;
  onSelect: (paths: string[]) => void;
  onNavigate: (path: string) => void;
  onRefresh: () => void;
  onDropTransfer?: (source: 'local' | 'remote', paths: string[], targetFolder?: string) => void;
  onEditFile?: (entry: FileEntry) => void;
  onOpenExternal?: (entry: FileEntry) => void;
  onCopyFiles?: (entry: FileEntry) => void;
  onTransferItem?: (entry: FileEntry) => void;
  onTransferItems?: (entries: FileEntry[]) => void;
  onRenameItem?: (entry: FileEntry) => void;
  onChmodItem?: (entry: FileEntry) => void;
  onDeleteItems?: (entries: FileEntry[]) => void;
  operationError?: string | null;
  onDismissError?: () => void;
  onBookmarkFolder?: (entry: FileEntry) => void;
  onNewFile?: () => void;
  onNewFolder?: () => void;
  onStartNativeDrag?: (paths: string[], isRemote: boolean) => void;
  nativeDragOver?: boolean;
}

export const FilePane: React.FC<FilePaneProps> = ({
  title,
  isRemote = false,
  currentPath,
  entries,
  total,
  onOpenExternal,
  onCopyFiles,
  fileDoubleClickAction = 'transfer',
  isLoading,
  error,
  selectedPaths,
  canGoBack = false,
  canGoForward = false,
  onGoBack,
  onGoForward,
  onSelect,
  onNavigate,
  onRefresh,
  onDropTransfer,
  onEditFile,
  onTransferItem,
  onTransferItems,
  onRenameItem,
  onChmodItem,
  onDeleteItems,
  operationError,
  onDismissError,
  onBookmarkFolder,
  onNewFile,
  onNewFolder,
  onStartNativeDrag,
  nativeDragOver = false,
}) => {
  const [sortKey, setSortKey] = useState<SortKey>('name');
  const [sortDir, setSortDir] = useState<SortDir>('asc');
  const [isPaneDragOver, setIsPaneDragOver] = useState(false);
  const [searchFilter, setSearchFilter] = useState('');
  const [isSearchVisible, setIsSearchVisible] = useState(false);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const paneContainerRef = useRef<HTMLDivElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const gridId = useId();
  // Range selection starts at the anchor; the cursor is the row the arrow keys move.
  const anchorRef = useRef<string | null>(null);
  const [cursor, setCursor] = useState<string | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    position: ContextMenuPosition;
    targetEntry?: FileEntry | null;
  } | null>(null);
  const {
    sizeWidth,
    modifiedWidth,
    showSize,
    showModified,
    setSizeWidth,
    setModifiedWidth,
    toggleShowSize,
    toggleShowModified,
    resetColumns,
  } = useColumnConfigStore();
  const [headerMenuPos, setHeaderMenuPos] = useState<{ x: number; y: number } | null>(null);
  const headerMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleHeaderClickOutside = (e: MouseEvent) => {
      if (headerMenuRef.current && !headerMenuRef.current.contains(e.target as Node)) {
        setHeaderMenuPos(null);
      }
    };
    if (headerMenuPos) {
      window.addEventListener('mousedown', handleHeaderClickOutside);
      return () => window.removeEventListener('mousedown', handleHeaderClickOutside);
    }
  }, [headerMenuPos]);

  const handleResizeColumnStart = (col: 'size' | 'modified', e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    const initialWidth = col === 'size' ? sizeWidth : modifiedWidth;

    const onMouseMove = (moveEvent: MouseEvent) => {
      const delta = moveEvent.clientX - startX;
      if (col === 'size') {
        setSizeWidth(initialWidth - delta);
      } else {
        setModifiedWidth(initialWidth - delta);
      }
    };

    const onMouseUp = () => {
      window.removeEventListener('mousemove', onMouseMove);
      window.removeEventListener('mouseup', onMouseUp);
    };

    window.addEventListener('mousemove', onMouseMove);
    window.addEventListener('mouseup', onMouseUp);
  };

  const toggleSort = (key: SortKey) => {
    if (sortKey === key) {
      setSortDir(sortDir === 'asc' ? 'desc' : 'asc');
    } else {
      setSortKey(key);
      setSortDir('asc');
    }
  };

  useEffect(() => {
    setSearchFilter('');
    setIsSearchVisible(false);
  }, [currentPath]);

  const filteredEntries = useMemo(() => filterByName(entries, searchFilter), [entries, searchFilter]);

  const sortedEntries = useMemo(() => {
    const sorted = [...filteredEntries].sort((a, b) => {
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      let cmp = 0;
      switch (sortKey) {
        case 'name':
          cmp = a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
          break;
        case 'size':
          cmp = a.size - b.size;
          break;
        case 'modified':
          cmp = (a.modified ?? 0) - (b.modified ?? 0);
          break;
      }
      return sortDir === 'asc' ? cmp : -cmp;
    });
    return sorted;
  }, [filteredEntries, sortKey, sortDir]);

  const parentRef = useRef<HTMLDivElement>(null);

  const rowVirtualizer = useVirtualizer({
    count: sortedEntries.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 24,
    overscan: 16,
  });

  const order = useMemo(() => sortedEntries.map((e) => e.path), [sortedEntries]);
  const selectedSet = useMemo(() => new Set(selectedPaths), [selectedPaths]);
  const selectedEntries = useMemo(
    () => sortedEntries.filter((e) => selectedSet.has(e.path)),
    [sortedEntries, selectedSet]
  );
  const cursorIndex =
    cursor !== null && order.includes(cursor)
      ? order.indexOf(cursor)
      : order.findIndex((path) => selectedSet.has(path));
  const allSelected = order.length > 0 && selectedEntries.length === order.length;
  /** A row inside the selection acts on all of it; any other row acts alone. */
  const targetsFor = (entry: FileEntry) => (selectedSet.has(entry.path) ? selectedEntries : [entry]);

  const selectOnly = (path: string) => {
    anchorRef.current = path;
    setCursor(path);
    onSelect([path]);
  };

  // Rows hidden by the filter leave the selection, so batch actions never touch unseen files.
  const changeSearchFilter = (query: string) => {
    setSearchFilter(query);
    const next = pruneSelection(selectedPaths, filterByName(entries, query));
    if (next !== selectedPaths) onSelect(next);
  };

  const closeSearch = () => {
    setIsSearchVisible(false);
    setSearchFilter('');
    gridRef.current?.focus();
  };

  const handleParent = () => {
    if (!currentPath || currentPath === '/' || currentPath === '\\') return;
    const norm = currentPath.replace(/\\/g, '/');
    if (/^[A-Za-z]:\/?$/.test(norm)) return;
    const parentPath = norm.substring(0, norm.lastIndexOf('/')) || '/';
    onNavigate(parentPath);
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    // Intercept Ctrl+F / Cmd+F anywhere inside pane (including inside input) to suppress browser/OS search
    if ((e.ctrlKey || e.metaKey) && (e.key === 'f' || e.key === 'F')) {
      e.preventDefault();
      setIsSearchVisible(true);
      setTimeout(() => {
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      }, 30);
      return;
    }

    // If typing inside an input or editor, allow normal typing unless Esc closes the search
    const target = e.target as HTMLElement;
    const tag = target.tagName?.toLowerCase();
    const isCheckbox = tag === 'input' && (target as HTMLInputElement).type === 'checkbox';
    const isTextEntry =
      !isCheckbox &&
      (tag === 'input' || tag === 'textarea' || target.isContentEditable || !!target.closest('.cm-editor'));

    // Esc does one thing per press: menus, then search, then selection.
    if (e.key === 'Escape') {
      if (contextMenu || headerMenuPos) {
        setContextMenu(null);
        setHeaderMenuPos(null);
      } else if (isSearchVisible) {
        closeSearch();
      } else if (!isTextEntry && selectedPaths.length > 0) {
        onSelect([]);
      }
      return;
    }

    if (isTextEntry) return;
    // Let focused buttons and checkboxes activate themselves.
    if ((tag === 'button' || isCheckbox) && (e.key === 'Enter' || e.key === ' ')) return;

    if ((e.ctrlKey || e.metaKey) && (e.key === 'a' || e.key === 'A')) {
      e.preventDefault();
      onSelect(order);
      return;
    }

    // Refresh (F5 or Ctrl+R)
    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && (e.key === 'r' || e.key === 'R'))) {
      e.preventDefault();
      onRefresh();
      return;
    }

    // New File / Folder (Ctrl+N / Ctrl+Shift+N)
    if ((e.ctrlKey || e.metaKey) && (e.key === 'n' || e.key === 'N')) {
      e.preventDefault();
      if (e.shiftKey) {
        onNewFolder?.();
      } else {
        onNewFile?.();
      }
      return;
    }

    // Single-item actions need exactly one selected entry
    const selectedEntry = selectedEntries.length === 1 ? selectedEntries[0] : undefined;

    // Rename (F2)
    if (e.key === 'F2') {
      e.preventDefault();
      if (selectedEntry) onRenameItem?.(selectedEntry);
      return;
    }

    // Delete (Delete)
    if (e.key === 'Delete') {
      e.preventDefault();
      if (selectedEntries.length > 0) onDeleteItems?.(selectedEntries);
      return;
    }

    // Arrow Navigation
    if (e.altKey && e.key === 'ArrowLeft') {
      e.preventDefault();
      if (canGoBack) onGoBack?.();
      return;
    }

    if (e.altKey && e.key === 'ArrowRight') {
      e.preventDefault();
      if (canGoForward) onGoForward?.();
      return;
    }

    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (order.length === 0) return;
      const step = e.key === 'ArrowDown' ? 1 : -1;
      const nextIndex = cursorIndex < 0 ? 0 : Math.max(0, Math.min(order.length - 1, cursorIndex + step));
      const next = order[nextIndex];
      if (e.shiftKey) {
        const range = extendSelection(order, anchorRef.current, order[Math.max(0, cursorIndex)], next);
        anchorRef.current = range.anchor;
        setCursor(next);
        onSelect(range.selected);
      } else {
        selectOnly(next);
      }
      rowVirtualizer.scrollToIndex(nextIndex);
      return;
    }

    // Space toggles the cursor row
    if (e.key === ' ') {
      e.preventDefault();
      if (cursorIndex >= 0) handleRowSelect(sortedEntries[cursorIndex], { ctrlKey: true });
      return;
    }

    // Ctrl+C to Copy Files
    if ((e.ctrlKey || e.metaKey) && (e.key === 'c' || e.key === 'C')) {
      e.preventDefault();
      if (selectedEntries.length > 0 && onCopyFiles) {
        onCopyFiles(selectedEntries[0]);
      } else if (selectedPaths.length > 0) {
        navigator.clipboard.writeText(selectedPaths.join('\n'));
      }
      return;
    }
    // Enter to Open / Edit
    if (e.key === 'Enter') {
      e.preventDefault();
      if (selectedEntry) {
        if (selectedEntry.isDir) {
          onNavigate(selectedEntry.path);
        } else if (onEditFile) {
          onEditFile(selectedEntry);
        }
      }
      return;
    }

    // Backspace to Parent Directory
    if (e.key === 'Backspace') {
      e.preventDefault();
      handleParent();
      return;
    }
  };

  const handleRowSelect = (
    entry: FileEntry,
    e: { ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean }
  ) => {
    const next = clickSelect(order, { selected: selectedPaths, anchor: anchorRef.current }, entry.path, {
      ctrl: e.ctrlKey || e.metaKey,
      shift: e.shiftKey,
    });
    anchorRef.current = next.anchor;
    setCursor(entry.path);
    onSelect(next.selected);
    gridRef.current?.focus({ preventScroll: true });
  };

  const handleDoubleClick = (entry: FileEntry) => {
    if (entry.isDir) {
      onNavigate(entry.path);
    } else if (fileDoubleClickAction === 'edit') {
      if (onEditFile) onEditFile(entry);
    } else if (onTransferItem) {
      onTransferItem(entry);
    } else if (onEditFile) {
      onEditFile(entry);
    }
  };

  const handleRowContextMenu = (entry: FileEntry, e: React.MouseEvent) => {
    if (!selectedSet.has(entry.path)) {
      selectOnly(entry.path);
    }
    setContextMenu({
      position: { x: e.clientX, y: e.clientY },
      targetEntry: entry,
    });
  };

  const handlePaneContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    setContextMenu({
      position: { x: e.clientX, y: e.clientY },
      targetEntry: null,
    });
  };

  const handlePaneDragOver = (e: React.DragEvent) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    if (!isPaneDragOver) setIsPaneDragOver(true);
  };

  const handlePaneDragLeave = (e: React.DragEvent) => {
    // Only deactivate if leaving the container boundaries
    if (e.currentTarget.contains(e.relatedTarget as Node)) return;
    setIsPaneDragOver(false);
  };

  const handlePaneDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsPaneDragOver(false);

    if (!onDropTransfer) return;

    // 1. Internal transfer payload
    try {
      const raw = e.dataTransfer.getData('application/x-openterm-transfer');
      if (raw) {
        const { source, paths } = JSON.parse(raw);
        onDropTransfer(source, paths, currentPath);
        return;
      }
    } catch (err) {
      console.error('Failed to parse drag-and-drop payload:', err);
    }
      // External OS drops (Finder/Explorer) are handled by Tauri's native
      // onDragDropEvent in DualPaneExplorer — HTML5 dataTransfer.files
      // does not carry file paths in Tauri's webview.
  };

  const handlePaneMouseDown = (e: React.MouseEvent) => {
    if (e.button === 3) {
      // Mouse 4: Back
      e.preventDefault();
      if (canGoBack) onGoBack?.();
    } else if (e.button === 4) {
      // Mouse 5: Forward
      e.preventDefault();
      if (canGoForward) onGoForward?.();
    }
  };

  return (
    <div
      ref={paneContainerRef}
      tabIndex={-1}
      data-file-pane="true"
      data-pane-is-remote={isRemote ? 'true' : 'false'}
      data-pane-current-path={currentPath}
      onKeyDown={handleKeyDown}
      onMouseDown={handlePaneMouseDown}
      className={`relative flex flex-1 flex-col h-full bg-surface overflow-hidden select-none outline-none transition-colors ${
        isPaneDragOver || nativeDragOver ? 'ring-2 ring-indigo-500/80 bg-surface-hover' : ''
      }`}
      onDragOver={handlePaneDragOver}
      onDragLeave={handlePaneDragLeave}
      onDrop={handlePaneDrop}
    >
      {/* Visual Dropzone Overlay Banner when dragging */}
      {(isPaneDragOver || nativeDragOver) && (
        <div className="absolute inset-0 z-30 pointer-events-none flex flex-col items-center justify-center bg-indigo-950/40 backdrop-blur-xs border-2 border-dashed border-indigo-400">
          <div className="flex items-center gap-2 px-3 py-1.5 rounded-md bg-app border border-indigo-500 text-indigo-300 text-xs font-medium shadow-lg">
            <ArrowDownToLine className="h-4 w-4 animate-bounce" />
            <span>Drop to {isRemote ? 'Upload to Remote' : 'Download to Local'}</span>
          </div>
        </div>
      )}

      {/* Pane Section Header */}
      <div className="@container shrink-0">
      <div className="flex h-[28px] items-center justify-between gap-2 bg-app px-3 border-b border-line text-xs font-medium text-slate-300">
        <div className="flex min-w-0 items-center gap-2">
          <div className={`h-1.5 w-1.5 shrink-0 rounded-full ${isRemote ? 'bg-sky-400' : 'bg-indigo-400'}`} />
          <span className="truncate">{title}</span>
        </div>
        <div className="flex shrink-0 items-center gap-2 @max-[220px]:gap-1">
          {selectedEntries.length > 0 && (
            <>
              <span className="text-xs text-indigo-300" role="status">
                {selectedEntries.length}<span className="@max-[220px]:sr-only"> selected</span>
              </span>
              <button
                type="button"
                onClick={() => onDeleteItems?.(selectedEntries)}
                className="p-1 rounded text-slate-400 hover:text-rose-300 hover:bg-surface-hover transition-colors"
                title="Delete selected (Del)"
                aria-label="Delete selected items"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            </>
          )}
          <button
            type="button"
            onClick={() => {
              setIsSearchVisible((prev) => {
                const next = !prev;
                if (next) setTimeout(() => searchInputRef.current?.focus(), 50);
                else setSearchFilter('');
                return next;
              });
            }}
            className={`p-1 rounded transition-colors ${
              isSearchVisible || searchFilter
                ? 'bg-indigo-600/30 text-indigo-300'
                : 'text-slate-400 hover:text-white hover:bg-surface-hover'
            }`}
            title="Search & Filter Files (Ctrl+F)"
            aria-label="Search and filter files"
            aria-expanded={isSearchVisible}
          >
            <Search className="h-3 w-3" />
          </button>
          <span className="text-xs font-mono text-slate-500 @max-[220px]:hidden">
            {searchFilter ? `${filteredEntries.length}/` : ''}
            {entries.length}/{total}
          </span>
        </div>
      </div>
      </div>

      {/* Quick Search & Filter Bar */}
      {isSearchVisible && (
        <div className="flex items-center gap-2 px-2.5 py-1.5 bg-surface-subtle border-b border-line text-xs">
          <Search className="h-3.5 w-3.5 text-indigo-400 shrink-0" />
          <input
            ref={searchInputRef}
            type="text"
            value={searchFilter}
            onChange={(e) => changeSearchFilter(e.target.value)}
            aria-label="Filter files by name"
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && (e.key === 'f' || e.key === 'F')) {
                e.preventDefault();
                searchInputRef.current?.select();
                return;
              }
              if (e.key === 'ArrowDown' || e.key === 'Enter') {
                e.preventDefault();
                if (sortedEntries.length > 0) {
                  selectOnly(sortedEntries[0].path);
                  if (e.key === 'Enter') {
                    if (sortedEntries[0].isDir) {
                      onNavigate(sortedEntries[0].path);
                    } else if (onEditFile) {
                      onEditFile(sortedEntries[0]);
                    }
                  } else {
                    gridRef.current?.focus();
                  }
                }
              }
            }}
            placeholder="Filter files by name... (Esc to dismiss)"
            className="min-w-0 flex-1 bg-transparent text-xs text-white placeholder-slate-500 outline-none rounded focus-visible:ring-1 focus-visible:ring-indigo-400 font-mono"
          />
          {searchFilter && (
            <span className="text-[11px] font-mono text-indigo-400 px-1.5 py-0.5 rounded bg-indigo-950/40 border border-indigo-800/40 shrink-0">
              {filteredEntries.length} found
            </span>
          )}
          <button
            type="button"
            onClick={closeSearch}
            aria-label="Close search"
            className="p-0.5 text-slate-400 hover:text-white rounded hover:bg-surface-hover transition-colors"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      <PathBreadcrumb
        path={currentPath}
        onNavigate={onNavigate}
        onRefresh={onRefresh}
        isRemote={isRemote}
        canGoBack={canGoBack}
        canGoForward={canGoForward}
        onGoBack={onGoBack}
        onGoForward={onGoForward}
      />

      {operationError && (
        <div role="alert" className="flex items-start gap-2 px-2.5 py-1.5 text-xs text-rose-300 bg-rose-950/40 border-b border-rose-800">
          <span className="flex-1 break-words select-text max-h-20 overflow-y-auto">{operationError}</span>
          <button
            type="button"
            onClick={onDismissError}
            aria-label="Dismiss error"
            className="p-0.5 rounded text-rose-300 hover:text-white shrink-0"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      <div
        ref={gridRef}
        role="grid"
        tabIndex={0}
        aria-label={`${title} files`}
        aria-multiselectable="true"
        aria-rowcount={sortedEntries.length + 1}
        aria-activedescendant={cursorIndex >= 0 ? `${gridId}-${cursorIndex}` : undefined}
        className="@container group/grid flex flex-1 flex-col min-h-0 outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-indigo-400/60"
      >
      {/* Column Headers */}
      <div
        role="row"
        aria-rowindex={1}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          setHeaderMenuPos({ x: e.clientX, y: e.clientY });
        }}
        className="relative flex h-[22px] items-center gap-0 pl-3 pr-3 border-l-2 border-l-transparent bg-surface-subtle border-b border-line text-xs font-mono text-slate-400 select-none"
      >
        <span role="columnheader" className="flex w-6 shrink-0 items-center">
          <input
            type="checkbox"
            aria-label="Select all visible files"
            checked={allSelected}
            ref={(el) => {
              if (el) el.indeterminate = !allSelected && selectedEntries.length > 0;
            }}
            disabled={order.length === 0}
            onChange={() => onSelect(allSelected ? [] : order)}
            className="accent-indigo-500 cursor-pointer"
          />
        </span>
        <button
          type="button"
          role="columnheader"
          aria-sort={sortKey === 'name' ? (sortDir === 'asc' ? 'ascending' : 'descending') : 'none'}
          onClick={() => toggleSort('name')}
          className="flex flex-1 items-center gap-1 hover:text-slate-200 cursor-pointer transition-colors truncate"
        >
          <span>Name</span>
          {sortKey === 'name' && (sortDir === 'asc' ? <ChevronUp className="h-2.5 w-2.5" /> : <ChevronDown className="h-2.5 w-2.5" />)}
        </button>

        {showSize && (
          <div className="flex items-center h-full shrink-0 @max-[250px]:hidden">
            <div
              onMouseDown={(e) => handleResizeColumnStart('size', e)}
              className="relative w-2 h-full cursor-col-resize flex items-center justify-center group/col shrink-0"
              title="Drag to resize column"
            >
              <div className="w-[1px] h-3.5 bg-line group-hover/col:bg-indigo-400 group-hover/col:w-[2px] transition-[width,background-color]" />
            </div>
            <button
              type="button"
              role="columnheader"
              aria-sort={sortKey === 'size' ? (sortDir === 'asc' ? 'ascending' : 'descending') : 'none'}
              style={{ width: `min(${sizeWidth}px, 22cqw)` }}
              onClick={() => toggleSort('size')}
              className="flex items-center justify-end gap-1 px-1 hover:text-slate-200 cursor-pointer transition-colors shrink-0 truncate"
            >
              <span>Size</span>
              {sortKey === 'size' && (sortDir === 'asc' ? <ChevronUp className="h-2.5 w-2.5" /> : <ChevronDown className="h-2.5 w-2.5" />)}
            </button>
          </div>
        )}

        {showModified && (
          <div className="flex items-center h-full shrink-0 @max-[360px]:hidden">
            <div
              onMouseDown={(e) => handleResizeColumnStart('modified', e)}
              className="relative w-2 h-full cursor-col-resize flex items-center justify-center group/col shrink-0"
              title="Drag to resize column"
            >
              <div className="w-[1px] h-3.5 bg-line group-hover/col:bg-indigo-400 group-hover/col:w-[2px] transition-[width,background-color]" />
            </div>
            <button
              type="button"
              role="columnheader"
              aria-sort={sortKey === 'modified' ? (sortDir === 'asc' ? 'ascending' : 'descending') : 'none'}
              style={{ width: `min(${modifiedWidth}px, 30cqw)` }}
              onClick={() => toggleSort('modified')}
              className="flex items-center justify-end gap-1 pr-1 pl-1 hover:text-slate-200 cursor-pointer transition-colors shrink-0 truncate"
            >
              <span>Modified</span>
              {sortKey === 'modified' && (sortDir === 'asc' ? <ChevronUp className="h-2.5 w-2.5" /> : <ChevronDown className="h-2.5 w-2.5" />)}
            </button>
          </div>
        )}
      </div>

      {/* File Tree List */}
      <div
        ref={parentRef}
        onContextMenu={handlePaneContextMenu}
        className="flex-1 overflow-y-auto relative w-full bg-surface"
      >
        {isLoading && entries.length === 0 ? (
          <div role="status" className="flex h-full items-center justify-center text-slate-400 text-xs gap-2">
            <Loader2 className="h-3.5 w-3.5 animate-spin text-indigo-400" />
            <span className="font-mono text-xs">Loading...</span>
          </div>
        ) : error ? (
          <div role="alert" className="p-2.5 m-2 text-xs font-mono text-rose-300 bg-rose-950/40 border border-rose-800 rounded-md">
            <div className="break-words">{error}</div>
            <button
              type="button"
              onClick={onRefresh}
              className="mt-2 px-2 py-0.5 rounded border border-rose-800 hover:bg-rose-900/40"
            >
              Retry
            </button>
          </div>
        ) : entries.length === 0 ? (
          <div className="flex h-full items-center justify-center text-slate-500 text-xs font-mono">
            Empty folder
          </div>
        ) : sortedEntries.length === 0 ? (
          <div role="status" className="flex h-full items-center justify-center text-slate-500 text-xs font-mono">
            No files match the filter
          </div>
        ) : (
          <div
            role="rowgroup"
            style={{
              height: `${rowVirtualizer.getTotalSize()}px`,
              width: '100%',
              position: 'relative',
            }}
          >
            {rowVirtualizer.getVirtualItems().map((virtualRow) => {
              const entry = sortedEntries[virtualRow.index];
              return (
                <div
                  key={entry.path}
                  role="presentation"
                  style={{
                    position: 'absolute',
                    top: 0,
                    left: 0,
                    width: '100%',
                    height: `${virtualRow.size}px`,
                    transform: `translateY(${virtualRow.start}px)`,
                  }}
                >
                  <FileItemRow
                    entry={entry}
                    rowId={`${gridId}-${virtualRow.index}`}
                    rowIndex={virtualRow.index + 2}
                    isCursor={virtualRow.index === cursorIndex}
                    isSelected={selectedSet.has(entry.path)}
                    isRemote={isRemote}
                    selectedPaths={selectedPaths}
                    onSelect={handleRowSelect}
                    onDoubleClick={handleDoubleClick}
                    onContextMenu={handleRowContextMenu}
                    onDropOnFolder={(folderPath, src, paths) => {
                      if (onDropTransfer) {
                        onDropTransfer(src, paths, folderPath);
                      }
                    }}
                    onStartNativeDrag={onStartNativeDrag}
                  />
                </div>
              );
            })}
          </div>
        )}
      </div>

      </div>

      {/* Column Visibility / Reset Header Menu */}
      {headerMenuPos && (
        <div
          ref={headerMenuRef}
          style={{ top: `${headerMenuPos.y}px`, left: `${headerMenuPos.x}px` }}
          className="fixed z-50 min-w-[140px] rounded-md bg-surface-subtle border border-line p-1 shadow-2xl text-xs text-slate-300 font-sans select-none animate-in fade-in zoom-in-95 duration-100"
        >
          <div className="px-2 py-1 text-xs text-slate-500 font-mono uppercase tracking-wider border-b border-line mb-1">
            Columns
          </div>
          <button
            type="button"
            onClick={toggleShowSize}
            className="flex w-full items-center justify-between px-2 py-1 rounded hover:bg-surface-hover hover:text-white transition-colors cursor-pointer text-left text-xs"
          >
            <span>Size</span>
            {showSize && <Check className="h-3 w-3 text-indigo-400" />}
          </button>
          <button
            type="button"
            onClick={toggleShowModified}
            className="flex w-full items-center justify-between px-2 py-1 rounded hover:bg-surface-hover hover:text-white transition-colors cursor-pointer text-left text-xs"
          >
            <span>Modified</span>
            {showModified && <Check className="h-3 w-3 text-indigo-400" />}
          </button>
          <div className="my-1 border-t border-line" />
          <button
            type="button"
            onClick={() => {
              resetColumns();
              setHeaderMenuPos(null);
            }}
            className="flex w-full items-center gap-1.5 px-2 py-1 rounded hover:bg-surface-hover hover:text-white transition-colors cursor-pointer text-left text-xs text-slate-400"
          >
            <RotateCcw className="h-3 w-3 text-slate-400" />
            <span>Reset Columns</span>
          </button>
        </div>
      )}

      {/* Context Menu */}
      {contextMenu && (
        <ContextMenu
          position={contextMenu.position}
          targetEntry={contextMenu.targetEntry}
          isRemote={isRemote}
          onClose={() => setContextMenu(null)}
          onOpenExternal={onOpenExternal}
          selectionPaths={
            contextMenu.targetEntry ? targetsFor(contextMenu.targetEntry).map((e) => e.path) : []
          }
          onCopyFiles={onCopyFiles}
          onEdit={onEditFile}
          onTransfer={onTransferItems && ((entry) => onTransferItems(targetsFor(entry)))}
          onRename={onRenameItem}
          onChmod={onChmodItem}
          onDelete={onDeleteItems && ((entry) => onDeleteItems(targetsFor(entry)))}
          onBookmarkFolder={onBookmarkFolder}
          onNewFile={onNewFile}
          onNewFolder={onNewFolder}
          onRefresh={onRefresh}
        />
      )}
    </div>
  );
};
