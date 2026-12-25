import React, { useState } from 'react';
import { Bookmark, Plus, X } from 'lucide-react';
import { useFileManagerStore } from '../../stores/fileManagerStore';
import { useSessionStore } from '../../stores/sessionStore';

interface BookmarkMenuProps {
  sessionId: string | null;
  onBookmarkCurrent: (onSaved: () => void) => void;
}

export const BookmarkMenu: React.FC<BookmarkMenuProps> = ({ sessionId, onBookmarkCurrent }) => {
  const [isOpen, setIsOpen] = useState(false);
  const session = useSessionStore((state) => state.activeSessions.find((s) => s.id === sessionId));
  const removeSessionBookmark = useSessionStore((state) => state.removeSessionBookmark);
  const loadLocalDir = useFileManagerStore((state) => state.loadLocalDir);
  const loadRemoteDir = useFileManagerStore((state) => state.loadRemoteDir);
  const bookmarks = session?.bookmarks || [];

  return (
    <div
      className="relative mt-2 pt-2 border-t border-line"
      onKeyDown={(e) => {
        if (e.key === 'Escape') setIsOpen(false);
      }}
    >
      <button
        type="button"
        onClick={() => setIsOpen(!isOpen)}
        aria-label="SFTP Bookmarks"
        aria-expanded={isOpen}
        className={`flex h-7 w-7 items-center justify-center rounded-md bg-surface border border-line transition-colors cursor-pointer ${
          isOpen
            ? 'text-amber-300 border-amber-500/50 bg-amber-950/20'
            : 'text-amber-400 hover:text-white hover:bg-amber-600 hover:border-amber-600'
        }`}
        title="SFTP Bookmarks"
      >
        <Bookmark className="h-3.5 w-3.5" />
      </button>
      {isOpen && (
        <div className="absolute left-9 top-0 z-50 w-60 rounded-md bg-surface-subtle border border-line shadow-2xl py-1 text-xs">
          <div className="flex items-center justify-between px-2.5 py-1 text-xs font-semibold text-slate-400 uppercase tracking-wider border-b border-line">
            <span>SFTP Bookmarks</span>
            <button
              type="button"
              onClick={() => setIsOpen(false)}
              aria-label="Close bookmarks"
              className="text-slate-500 hover:text-slate-300 cursor-pointer"
            >
              <X className="h-3 w-3" />
            </button>
          </div>

          {/* Bookmark current locations action */}
          <button
            type="button"
            disabled={!sessionId}
            onClick={() => onBookmarkCurrent(() => setIsOpen(false))}
            className="flex w-full items-center gap-2 px-2.5 py-1.5 hover:bg-indigo-600/30 text-indigo-300 border-b border-line/60 cursor-pointer text-left transition-colors disabled:opacity-40 disabled:cursor-not-allowed"
          >
            <Plus className="h-3.5 w-3.5 text-indigo-400" />
            <span className="font-medium text-xs">Bookmark Current Locations</span>
          </button>

          <div className="max-h-56 overflow-y-auto">
            {bookmarks.length === 0 ? (
              <div className="px-3 py-3 text-center text-xs text-slate-500 italic">
                No bookmarks saved for this host yet
              </div>
            ) : (
              bookmarks.map((bm) => (
                <div
                  key={bm.id}
                  className="flex items-center justify-between group px-2 py-1.5 hover:bg-surface-hover text-slate-200 transition-colors"
                >
                  <button
                    type="button"
                    onClick={() => {
                      if (bm.localPath) loadLocalDir(bm.localPath);
                      if (sessionId && bm.remotePath) loadRemoteDir(sessionId, bm.remotePath);
                      setIsOpen(false);
                    }}
                    className="flex-1 text-left min-w-0 pr-1 cursor-pointer"
                    title={`${bm.name}\nLocal: ${bm.localPath || 'N/A'}\nRemote: ${bm.remotePath || 'N/A'}`}
                  >
                    <div className="font-medium text-xs text-white truncate">{bm.name}</div>
                    <div className="text-xs text-slate-400 font-mono truncate">
                      {bm.remotePath && bm.localPath
                        ? `${bm.localPath} ↔ ${bm.remotePath}`
                        : bm.remotePath
                        ? `Remote: ${bm.remotePath}`
                        : `Local: ${bm.localPath}`}
                    </div>
                  </button>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      if (sessionId) removeSessionBookmark(sessionId, bm.id);
                    }}
                    className="opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 p-1 rounded hover:bg-rose-500/20 hover:text-rose-400 text-slate-500 transition-[opacity,color,background-color] cursor-pointer shrink-0"
                    title="Delete bookmark"
                    aria-label={`Delete bookmark ${bm.name}`}
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
};
