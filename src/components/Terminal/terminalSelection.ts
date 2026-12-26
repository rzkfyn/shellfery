import { Terminal } from '@xterm/xterm';

export interface SelectionPosition {
  col: number;
  row: number;
}

export interface SelectionRange {
  startCol: number;
  startRow: number;
  length: number;
}

export interface KeyboardSelectionState {
  anchor: SelectionPosition;
  active: SelectionPosition;
}

export function calculateNewPosition(
  current: SelectionPosition,
  key: string,
  cols: number
): SelectionPosition {
  let { col, row } = current;

  switch (key) {
    case 'ArrowRight':
      col++;
      if (col >= cols) {
        col = 0;
        row++;
      }
      break;
    case 'ArrowLeft':
      if (col > 0) {
        col--;
      } else if (row > 0) {
        col = cols - 1;
        row--;
      }
      break;
    case 'ArrowUp':
      if (row > 0) {
        row--;
      }
      break;
    case 'ArrowDown':
      row++;
      break;
    default:
      break;
  }

  return { col, row };
}

export function calculateSelectionRange(
  anchor: SelectionPosition,
  active: SelectionPosition,
  cols: number
): SelectionRange | null {
  const anchorIndex = anchor.row * cols + anchor.col;
  const activeIndex = active.row * cols + active.col;

  if (anchorIndex === activeIndex) {
    return null;
  }

  const startIndex = Math.min(anchorIndex, activeIndex);
  const endIndex = Math.max(anchorIndex, activeIndex);
  const length = endIndex - startIndex;

  return {
    startCol: startIndex % cols,
    startRow: Math.floor(startIndex / cols),
    length,
  };
}

export type SelectionKey =
  | 'ArrowLeft'
  | 'ArrowRight'
  | 'ArrowUp'
  | 'ArrowDown'
  | 'WordLeft'
  | 'WordRight'
  | 'Home'
  | 'End';

/** What a keydown selects, or null if it is not a selection shortcut. */
export function selectionKey(
  event: Pick<KeyboardEvent, 'key' | 'shiftKey' | 'ctrlKey' | 'altKey' | 'metaKey'>,
  mac: boolean
): SelectionKey | null {
  if (!event.shiftKey) return null;
  const { key } = event;
  if (key === 'Home' || key === 'End') return key;
  if (key === 'ArrowUp' || key === 'ArrowDown') return key;
  if (key !== 'ArrowLeft' && key !== 'ArrowRight') return null;
  const left = key === 'ArrowLeft';
  if (mac && event.metaKey) return left ? 'Home' : 'End';
  if (mac ? event.altKey : event.ctrlKey) return left ? 'WordLeft' : 'WordRight';
  return key;
}

// Positions below are the gap before a cell, counted from the top of the scrollback.

function cellAt(term: Terminal, index: number) {
  return term.buffer.active.getLine(Math.floor(index / term.cols))?.getCell(index % term.cols);
}

function isSeparator(term: Terminal, index: number): boolean {
  const cell = cellAt(term, index);
  // The second half of a wide character belongs to it.
  if (cell && cell.getWidth() === 0) return false;
  const separators = term.options.wordSeparator ?? ' ()[]{}\',"`';
  return separators.includes(cell?.getChars() || ' ');
}

/** A line ends between this cell and the one before it. */
function isLineBreak(term: Terminal, index: number): boolean {
  return index % term.cols === 0 && !term.buffer.active.getLine(index / term.cols)?.isWrapped;
}

/** The end of the next word, or `from` if there is none. */
function wordRight(term: Terminal, from: number): number {
  const end = term.buffer.active.length * term.cols;
  let at = from;
  while (at < end && isSeparator(term, at)) at++;
  if (at >= end) return from;
  at++;
  while (at < end && !isLineBreak(term, at) && !isSeparator(term, at)) at++;
  return at;
}

/** The start of the previous word, or `from` if there is none. */
function wordLeft(term: Terminal, from: number): number {
  let at = from;
  while (at > 0 && isSeparator(term, at - 1)) at--;
  if (at === 0) return from;
  at--;
  while (at > 0 && !isLineBreak(term, at) && !isSeparator(term, at - 1)) at--;
  return at;
}

/** Start of the active row, or the position after its last non-blank cell. */
function rowEdge(term: Terminal, anchor: number, from: number, end: boolean): number {
  const cols = term.cols;
  const buffer = term.buffer.active;
  // Waiting to wrap, the cursor is one past the last column of its row.
  const waiting = buffer.cursorX >= cols && from === (buffer.baseY + buffer.cursorY) * cols + cols;
  // The position after a row's last cell is still that row's when coming from the left.
  const row =
    (from > anchor || waiting) && from % cols === 0 ? from / cols - 1 : Math.floor(from / cols);
  const start = row * cols;
  if (!end) return start;
  for (let index = start + cols - 1; index >= start; index--) {
    if ((cellAt(term, index)?.getChars() || ' ') !== ' ') return index + 1;
  }
  return start;
}

export function applyShiftArrowSelection(
  term: Terminal,
  key: string,
  stateRef: { current: KeyboardSelectionState | null }
): void {
  const cols = term.cols;
  const buffer = term.buffer.active;

  if (!stateRef.current) {
    // If xterm already has a mouse selection, anchor to its start
    const existingRange = term.getSelectionPosition();
    if (existingRange) {
      stateRef.current = {
        anchor: { col: existingRange.start.x, row: existingRange.start.y },
        active: { col: existingRange.end.x, row: existingRange.end.y },
      };
    } else {
      // Anchor to current cursor position in absolute buffer coordinates
      const cursorCol = buffer.cursorX;
      const cursorRow = buffer.baseY + buffer.cursorY;
      stateRef.current = {
        anchor: { col: cursorCol, row: cursorRow },
        active: { col: cursorCol, row: cursorRow },
      };
    }
  }

  const { anchor, active } = stateRef.current;
  const from = active.row * cols + active.col;
  const target =
    key === 'WordLeft'
      ? wordLeft(term, from)
      : key === 'WordRight'
        ? wordRight(term, from)
        : key === 'Home' || key === 'End'
          ? rowEdge(term, anchor.row * cols + anchor.col, from, key === 'End')
          : null;
  const newActive =
    target === null
      ? calculateNewPosition(active, key, cols)
      : { col: target % cols, row: Math.floor(target / cols) };
  stateRef.current.active = newActive;

  const range = calculateSelectionRange(stateRef.current.anchor, newActive, cols);
  if (range && range.length > 0) {
    term.select(range.startCol, range.startRow, range.length);
  } else {
    term.clearSelection();
  }
}

export function clearKeyboardSelection(
  term: Terminal,
  stateRef: { current: KeyboardSelectionState | null }
): void {
  if (stateRef.current) {
    stateRef.current = null;
    term.clearSelection();
  }
}
