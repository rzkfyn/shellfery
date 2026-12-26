import { describe, it, expect } from 'vitest';
import {
  calculateSelectionRange,
  calculateNewPosition,
  SelectionPosition,
  applyShiftArrowSelection,
  selectionKey,
  KeyboardSelectionState,
  SelectionKey,
} from '../terminalSelection';
import type { Terminal } from '@xterm/xterm';

describe('Terminal keyboard selection', () => {
  const cols = 80;

  describe('calculateNewPosition', () => {
    it('moves right with ArrowRight', () => {
      const pos: SelectionPosition = { col: 10, row: 5 };
      expect(calculateNewPosition(pos, 'ArrowRight', cols)).toEqual({ col: 11, row: 5 });
    });

    it('wraps to next line when moving right at line end', () => {
      const pos: SelectionPosition = { col: 79, row: 5 };
      expect(calculateNewPosition(pos, 'ArrowRight', cols)).toEqual({ col: 0, row: 6 });
    });

    it('moves left with ArrowLeft', () => {
      const pos: SelectionPosition = { col: 10, row: 5 };
      expect(calculateNewPosition(pos, 'ArrowLeft', cols)).toEqual({ col: 9, row: 5 });
    });

    it('wraps to previous line when moving left at column 0', () => {
      const pos: SelectionPosition = { col: 0, row: 5 };
      expect(calculateNewPosition(pos, 'ArrowLeft', cols)).toEqual({ col: 79, row: 4 });
    });

    it('does not go negative row when moving left at 0, 0', () => {
      const pos: SelectionPosition = { col: 0, row: 0 };
      expect(calculateNewPosition(pos, 'ArrowLeft', cols)).toEqual({ col: 0, row: 0 });
    });

    it('moves up with ArrowUp', () => {
      const pos: SelectionPosition = { col: 10, row: 5 };
      expect(calculateNewPosition(pos, 'ArrowUp', cols)).toEqual({ col: 10, row: 4 });
    });

    it('does not move past row 0 with ArrowUp', () => {
      const pos: SelectionPosition = { col: 10, row: 0 };
      expect(calculateNewPosition(pos, 'ArrowUp', cols)).toEqual({ col: 10, row: 0 });
    });

    it('moves down with ArrowDown', () => {
      const pos: SelectionPosition = { col: 10, row: 5 };
      expect(calculateNewPosition(pos, 'ArrowDown', cols)).toEqual({ col: 10, row: 6 });
    });
  });

  describe('calculateSelectionRange', () => {
    it('returns null if anchor and active positions are identical', () => {
      const pos: SelectionPosition = { col: 10, row: 5 };
      expect(calculateSelectionRange(pos, pos, cols)).toBeNull();
    });

    it('returns forward selection on same line', () => {
      const anchor: SelectionPosition = { col: 10, row: 5 };
      const active: SelectionPosition = { col: 15, row: 5 };
      expect(calculateSelectionRange(anchor, active, cols)).toEqual({
        startCol: 10,
        startRow: 5,
        length: 5,
      });
    });

    it('returns backward selection on same line correctly normalized', () => {
      const anchor: SelectionPosition = { col: 15, row: 5 };
      const active: SelectionPosition = { col: 10, row: 5 };
      expect(calculateSelectionRange(anchor, active, cols)).toEqual({
        startCol: 10,
        startRow: 5,
        length: 5,
      });
    });

    it('returns multi-line selection spanning across rows', () => {
      const anchor: SelectionPosition = { col: 10, row: 5 };
      const active: SelectionPosition = { col: 10, row: 6 };
      // From (5*80 + 10 = 410) to (6*80 + 10 = 490) -> length 80
      expect(calculateSelectionRange(anchor, active, cols)).toEqual({
        startCol: 10,
        startRow: 5,
        length: 80,
      });
    });
  });
});

/** Just enough of xterm: rows of text, `true` marking a continuation of the row above. */
function fakeTerm(rows: [string, boolean?][], cursor: SelectionPosition, cols = 8) {
  let selected = '';
  const text = rows.map(([line]) => line.padEnd(cols)).join('');
  const term = {
    cols,
    options: {},
    buffer: {
      active: {
        cursorX: cursor.col,
        cursorY: cursor.row,
        baseY: 0,
        length: rows.length,
        getLine: (row: number) =>
          rows[row] && {
            isWrapped: Boolean(rows[row][1]),
            getCell: (col: number) => ({
              getChars: () => rows[row][0][col] ?? '',
              getWidth: () => 1,
            }),
          },
      },
    },
    getSelectionPosition: () => undefined,
    select: (col: number, row: number, length: number) => {
      selected = text.substr(row * cols + col, length);
    },
    clearSelection: () => {
      selected = '';
    },
  };
  const state = { current: null as KeyboardSelectionState | null };
  return (key: SelectionKey) => {
    applyShiftArrowSelection(term as unknown as Terminal, key, state);
    return selected;
  };
}

describe('word and row selection', () => {
  const wrapped: [string, boolean?][] = [['aa bbbbb'], ['bbbbb', true]];

  it('selects words across a wrapped row', () => {
    const left = fakeTerm(wrapped, { col: 5, row: 1 });
    expect(left('WordLeft')).toBe('bbbbbbbbbb');
    expect(left('WordLeft')).toBe('aa bbbbbbbbbb');
    const right = fakeTerm(wrapped, { col: 0, row: 0 });
    expect(right('WordRight')).toBe('aa');
    expect(right('WordRight')).toBe('aa bbbbbbbbbb');
  });

  it('stops words at a real line break and at separators', () => {
    const press = fakeTerm([['cd'], ['ef(gh']], { col: 5, row: 1 });
    expect(press('WordLeft')).toBe('gh');
    expect(press('WordLeft')).toBe('ef(gh');
  });

  it('selects to the row start and to the last non-blank cell', () => {
    const press = fakeTerm([['ab cd']], { col: 0, row: 0 });
    expect(press('End')).toBe('ab cd');
    expect(press('Home')).toBe('');
    const home = fakeTerm([['ab cd']], { col: 5, row: 0 });
    expect(home('Home')).toBe('ab cd');
  });

  it('selects a full row from a cursor waiting to wrap', () => {
    expect(fakeTerm([['12345678']], { col: 8, row: 0 })('Home')).toBe('12345678');
  });

  it('maps the shortcuts per platform', () => {
    const event = (key: string, mods: Partial<KeyboardEvent> = {}) => ({
      key,
      shiftKey: true,
      ctrlKey: false,
      altKey: false,
      metaKey: false,
      ...mods,
    });
    expect(selectionKey(event('ArrowLeft', { ctrlKey: true }), false)).toBe('WordLeft');
    expect(selectionKey(event('ArrowRight', { altKey: true }), true)).toBe('WordRight');
    expect(selectionKey(event('ArrowLeft', { metaKey: true }), true)).toBe('Home');
    expect(selectionKey(event('End'), false)).toBe('End');
    expect(selectionKey(event('ArrowUp', { ctrlKey: true }), false)).toBe('ArrowUp');
    expect(selectionKey(event('ArrowLeft', { shiftKey: false }), false)).toBeNull();
  });
});
