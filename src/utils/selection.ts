export interface Selection {
  selected: string[];
  anchor: string | null;
}

/** Inclusive slice of `order` between anchor and target; just the target if the anchor is gone. */
export function rangePaths(order: string[], anchor: string | null, target: string): string[] {
  const a = anchor === null ? -1 : order.indexOf(anchor);
  const b = order.indexOf(target);
  if (a < 0 || b < 0) return [target];
  return order.slice(Math.min(a, b), Math.max(a, b) + 1);
}

/** Click semantics: plain = one, ctrl = toggle, shift = range from anchor, ctrl+shift = add range. */
export function clickSelect(
  order: string[],
  { selected, anchor }: Selection,
  path: string,
  mods: { ctrl?: boolean; shift?: boolean } = {}
): Selection {
  if (mods.shift) {
    const from = anchor !== null && order.includes(anchor) ? anchor : path;
    const range = rangePaths(order, from, path);
    return { selected: mods.ctrl ? [...new Set([...selected, ...range])] : range, anchor: from };
  }
  if (mods.ctrl) {
    return {
      selected: selected.includes(path) ? selected.filter((p) => p !== path) : [...selected, path],
      anchor: path,
    };
  }
  return { selected: [path], anchor: path };
}

/** Shift+arrow: range from the anchor to `target`, re-anchoring on `from` if the anchor is no longer listed. */
export function extendSelection(order: string[], anchor: string | null, from: string, target: string): Selection {
  const start = anchor !== null && order.includes(anchor) ? anchor : from;
  return { selected: rangePaths(order, start, target), anchor: start };
}

/** Drops selected paths that are no longer listed. Returns the same array if nothing changed. */
export function pruneSelection(selected: string[], entries: { path: string }[]): string[] {
  const present = new Set(entries.map((e) => e.path));
  const next = selected.filter((p) => present.has(p));
  return next.length === selected.length ? selected : next;
}

/** "a, b, c and 4 more" for confirmations and failure summaries. */
export function summarizeNames(names: string[], max = 3): string {
  const shown = names.slice(0, max).join(', ');
  return names.length > max ? `${shown} and ${names.length - max} more` : shown;
}
