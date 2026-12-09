/** Selection of rows in a list the way file managers do it: click, Ctrl/Cmd+click, Shift+click, select all. */
export interface ListSelection {
  selected: ReadonlySet<number>;
  /** The row a Shift range starts from: the last one clicked without Shift. */
  anchor: number | null;
}

export const emptySelection: ListSelection = { selected: new Set(), anchor: null };

export function clickSelect(state: ListSelection, index: number, mods: { additive: boolean; range: boolean }): ListSelection {
  if (mods.range && state.anchor !== null) {
    const [from, to] = state.anchor < index ? [state.anchor, index] : [index, state.anchor];
    const next = new Set(mods.additive ? state.selected : []);
    for (let i = from; i <= to; i++) next.add(i);
    return { selected: next, anchor: state.anchor };
  }
  if (mods.additive) {
    const next = new Set(state.selected);
    if (next.has(index)) next.delete(index); else next.add(index);
    return { selected: next, anchor: index };
  }
  return { selected: new Set([index]), anchor: index };
}

export function selectAll(count: number): ListSelection {
  return { selected: new Set(Array.from({ length: count }, (_, i) => i)), anchor: count ? 0 : null };
}

export const selectedIndexes = (state: ListSelection): number[] => [...state.selected].sort((a, b) => a - b);
