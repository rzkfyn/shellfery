import { describe, it, expect } from 'vitest';
import { rangePaths, clickSelect, extendSelection, pruneSelection, summarizeNames } from '../selection';

const order = ['a', 'b', 'c', 'd', 'e'];

describe('selection', () => {
  it('builds a range in the displayed order, in either direction', () => {
    expect(rangePaths(order, 'b', 'd')).toEqual(['b', 'c', 'd']);
    expect(rangePaths(order, 'd', 'b')).toEqual(['b', 'c', 'd']);
    expect(rangePaths(['e', 'c', 'a'], 'e', 'c')).toEqual(['e', 'c']);
    expect(rangePaths(order, 'gone', 'c')).toEqual(['c']);
    expect(rangePaths(order, null, 'c')).toEqual(['c']);
  });

  it('handles plain, ctrl, shift and ctrl+shift clicks', () => {
    let s = clickSelect(order, { selected: ['e'], anchor: 'e' }, 'b');
    expect(s).toEqual({ selected: ['b'], anchor: 'b' });
    s = clickSelect(order, s, 'd', { shift: true });
    expect(s).toEqual({ selected: ['b', 'c', 'd'], anchor: 'b' });
    s = clickSelect(order, s, 'c', { shift: true });
    expect(s).toEqual({ selected: ['b', 'c'], anchor: 'b' });
    s = clickSelect(order, s, 'e', { ctrl: true });
    expect(s).toEqual({ selected: ['b', 'c', 'e'], anchor: 'e' });
    s = clickSelect(order, s, 'd', { ctrl: true, shift: true });
    expect(s.selected).toEqual(['b', 'c', 'e', 'd']);
    s = clickSelect(order, s, 'b', { ctrl: true });
    expect(s.selected).toEqual(['c', 'e', 'd']);
  });

  it('keeps extending after the anchor has gone', () => {
    const first = extendSelection(order, 'gone', 'b', 'c');
    expect(first).toEqual({ selected: ['b', 'c'], anchor: 'b' });
    expect(extendSelection(order, first.anchor, 'c', 'd').selected).toEqual(['b', 'c', 'd']);
  });

  it('prunes selections that no longer exist', () => {
    const selected = ['a', 'z', 'c'];
    expect(pruneSelection(selected, [{ path: 'a' }, { path: 'c' }])).toEqual(['a', 'c']);
    expect(pruneSelection(selected, [])).toEqual([]);
    const same = ['a'];
    expect(pruneSelection(same, [{ path: 'a' }])).toBe(same);
  });

  it('summarizes long name lists', () => {
    expect(summarizeNames(['a', 'b'])).toBe('a, b');
    expect(summarizeNames(['a', 'b', 'c', 'd', 'e'])).toBe('a, b, c and 2 more');
  });
});
