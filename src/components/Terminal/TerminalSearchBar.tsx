import React, { useState, useEffect, useRef } from 'react';
import { Search, ChevronUp, ChevronDown, X } from 'lucide-react';
import { ISearchOptions } from '@xterm/addon-search';

interface TerminalSearchBarProps {
  isOpen: boolean;
  onClose: () => void;
  onFindNext: (term: string, options: ISearchOptions) => boolean;
  onFindPrevious: (term: string, options: ISearchOptions) => boolean;
  onClear: () => void;
  resultInfo: { resultIndex: number; resultCount: number } | null;
  initialQuery?: string;
  searchNonce?: number;
}

export const TerminalSearchBar: React.FC<TerminalSearchBarProps> = ({
  isOpen,
  onClose,
  onFindNext,
  onFindPrevious,
  onClear,
  resultInfo,
  initialQuery = '',
  searchNonce,
}) => {
  const [query, setQuery] = useState(initialQuery);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [regex, setRegex] = useState(false);

  const inputRef = useRef<HTMLInputElement>(null);

  // Validate regex syntax before running search
  const isRegexValid = React.useMemo(() => {
    if (!regex || !query) return true;
    try {
      new RegExp(query);
      return true;
    } catch {
      return false;
    }
  }, [query, regex]);

  // Focus input and set initial query when opening or when search is re-triggered
  const prevIsOpenRef = useRef(false);
  const prevNonceRef = useRef(searchNonce);
  useEffect(() => {
    if (isOpen) {
      const isOpening = !prevIsOpenRef.current;
      const isRetriggered = searchNonce !== prevNonceRef.current;
      if (isOpening || isRetriggered) {
        if (initialQuery || isOpening) {
          setQuery(initialQuery || '');
        }
        setTimeout(() => {
          inputRef.current?.focus();
          inputRef.current?.select();
        }, 50);
      }
    } else if (prevIsOpenRef.current) {
      onClear();
      setQuery('');
    }
    prevIsOpenRef.current = isOpen;
    prevNonceRef.current = searchNonce;
  }, [isOpen, initialQuery, searchNonce, onClear]);

  const searchOptions: ISearchOptions = {
    caseSensitive,
    wholeWord,
    regex,
    incremental: true,
    decorations: {
      matchBackground: '#3e4451',
      activeMatchBackground: '#f59e0b',
      matchOverviewRuler: '#818cf8',
      activeMatchColorOverviewRuler: '#f59e0b',
    },
  };

  // Live search when query or search options change
  useEffect(() => {
    if (!isOpen) return;
    if (query.length > 0) {
      if (regex && !isRegexValid) {
        return;
      }
      try {
        onFindNext(query, searchOptions);
      } catch (err) {
        console.warn('Live search error:', err);
      }
    } else {
      try {
        onClear();
      } catch {}
    }
  }, [query, caseSensitive, wholeWord, regex, isRegexValid, isOpen]);

  const handleNext = () => {
    if (!query) return;
    if (regex && !isRegexValid) return;
    try {
      onFindNext(query, { ...searchOptions, incremental: false });
    } catch {}
  };

  const handlePrev = () => {
    if (!query) return;
    if (regex && !isRegexValid) return;
    try {
      onFindPrevious(query, { ...searchOptions, incremental: false });
    } catch {}
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (e.shiftKey) {
        handlePrev();
      } else {
        handleNext();
      }
    }
  };

  if (!isOpen) return null;

  return (
    <div className="absolute top-2 right-4 z-40 flex items-center gap-1.5 rounded-lg bg-surface-subtle/95 backdrop-blur-md border border-line px-2.5 py-1.5 shadow-2xl text-xs text-slate-200 select-none">
      {/* Search Input Box */}
      <div className="relative flex items-center">
        <Search className="absolute left-2 h-3.5 w-3.5 text-slate-400 pointer-events-none" aria-hidden="true" />
        <input
          ref={inputRef}
          type="text"
          aria-label="Find in terminal"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={handleKeyDown}
          placeholder="Find in terminal..."
          className={`w-44 sm:w-60 rounded bg-app border pl-7 pr-16 py-1 text-xs text-white placeholder-slate-400 outline-none font-mono focus-visible:ring-2 focus-visible:ring-indigo-500/60 ${
            regex && !isRegexValid
              ? 'border-rose-500/80 focus:border-rose-500'
              : 'border-line focus:border-indigo-500/80'
          }`}
        />

        {/* Result match counter badge */}
        {query && (
          <span
            className={`absolute right-2 text-[11px] font-mono pointer-events-none ${
              regex && !isRegexValid ? 'text-rose-400 font-medium' : 'text-slate-400'
            }`}
          >
            {regex && !isRegexValid
              ? 'Invalid regex'
              : resultInfo && resultInfo.resultCount > 0
              ? `${resultInfo.resultIndex + 1}/${resultInfo.resultCount}`
              : '0/0'}
          </span>
        )}
      </div>

      {/* Prev / Next navigation buttons */}
      <div className="flex items-center gap-0.5">
        <button
          type="button"
          aria-label="Previous match"
          onClick={handlePrev}
          disabled={!query}
          className="p-1 rounded text-slate-300 hover:text-white hover:bg-surface-hover disabled:opacity-30 disabled:cursor-not-allowed transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80"
          title="Previous Match (Shift+Enter)"
        >
          <ChevronUp className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label="Next match"
          onClick={handleNext}
          disabled={!query}
          className="p-1 rounded text-slate-300 hover:text-white hover:bg-surface-hover disabled:opacity-30 disabled:cursor-not-allowed transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80"
          title="Next Match (Enter)"
        >
          <ChevronDown className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="h-3.5 w-px bg-line mx-0.5" />

      {/* Option Toggles: Match Case, Match Whole Word, Regex */}
      <div className="flex items-center gap-0.5 font-mono text-[11px]">
        <button
          type="button"
          aria-pressed={caseSensitive}
          aria-label="Match case"
          onClick={() => setCaseSensitive(!caseSensitive)}
          className={`px-1.5 py-0.5 rounded border transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80 ${
            caseSensitive
              ? 'bg-indigo-600 border-indigo-500 text-white font-semibold'
              : 'border-transparent text-slate-300 hover:text-white hover:bg-surface-hover'
          }`}
          title="Match Case (Aa)"
        >
          Aa
        </button>
        <button
          type="button"
          aria-pressed={wholeWord}
          aria-label="Match whole word"
          onClick={() => setWholeWord(!wholeWord)}
          className={`px-1.5 py-0.5 rounded border transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80 ${
            wholeWord
              ? 'bg-indigo-600 border-indigo-500 text-white font-semibold'
              : 'border-transparent text-slate-300 hover:text-white hover:bg-surface-hover'
          }`}
          title="Match Whole Word (\b)"
        >
          \b
        </button>
        <button
          type="button"
          aria-pressed={regex}
          aria-label="Use regular expression"
          onClick={() => setRegex(!regex)}
          className={`px-1.5 py-0.5 rounded border transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80 ${
            regex
              ? 'bg-indigo-600 border-indigo-500 text-white font-semibold'
              : 'border-transparent text-slate-300 hover:text-white hover:bg-surface-hover'
          }`}
          title="Use Regular Expression (.*)"
        >
          .*
        </button>
      </div>

      <div className="h-3.5 w-px bg-line mx-0.5" />

      {/* Close button */}
      <button
        type="button"
        aria-label="Close search"
        onClick={onClose}
        className="p-1 rounded text-slate-300 hover:text-white hover:bg-surface-hover transition-colors cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/80"
        title="Close Search (Escape)"
      >
        <X className="h-3.5 w-3.5" />
      </button>
    </div>
  );
};
