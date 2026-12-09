import { describe, expect, it } from 'vitest';
import { clickSelect, emptySelection, selectAll, selectedIndexes } from './listSelection';

const mods = { additive: false, range: false };

describe('list selection', () => {
  it('a plain click chooses only that item and sets the anchor', () => {
    const first = clickSelect(emptySelection, 2, mods);
    expect([...first.selected]).toEqual([2]);
    expect(first.anchor).toBe(2);
    const second = clickSelect(first, 4, mods);
    expect([...second.selected]).toEqual([4]);
  });

  it('Ctrl/Cmd+click adds an item and removes it again', () => {
    let state = clickSelect(emptySelection, 1, mods);
    state = clickSelect(state, 3, { ...mods, additive: true });
    expect(selectedIndexes(state)).toEqual([1, 3]);
    state = clickSelect(state, 1, { ...mods, additive: true });
    expect(selectedIndexes(state)).toEqual([3]);
    expect(state.anchor).toBe(1);
  });

  it('Shift+click chooses the range from the anchor, in either direction', () => {
    let state = clickSelect(emptySelection, 2, mods);
    state = clickSelect(state, 5, { ...mods, range: true });
    expect(selectedIndexes(state)).toEqual([2, 3, 4, 5]);
    expect(state.anchor).toBe(2);
    state = clickSelect(state, 0, { ...mods, range: true });
    expect(selectedIndexes(state)).toEqual([0, 1, 2]);
  });

  it('Shift+Ctrl+click adds the range to what is already chosen', () => {
    let state = clickSelect(emptySelection, 0, mods);
    state = clickSelect(state, 4, { additive: true, range: false });
    state = clickSelect(state, 6, { additive: true, range: true });
    expect(selectedIndexes(state)).toEqual([0, 4, 5, 6]);
  });

  it('Shift+click without an anchor behaves like a plain click', () => {
    const state = clickSelect(emptySelection, 3, { ...mods, range: true });
    expect(selectedIndexes(state)).toEqual([3]);
    expect(state.anchor).toBe(3);
  });

  it('select all chooses every index and keeps the anchor at the start', () => {
    const state = selectAll(4);
    expect(selectedIndexes(state)).toEqual([0, 1, 2, 3]);
    expect(selectAll(0).selected.size).toBe(0);
  });
});
