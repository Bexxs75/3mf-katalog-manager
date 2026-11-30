import { describe, expect, it, vi } from 'vitest';
import type { ParsedMesh } from '../../lib/parseModelGeometry';
import { initialSlots, PaintStore } from './paintStore';

const quad: ParsedMesh = { position: new Float32Array([0, 0, 0, 10, 0, 0, 10, 0, 10, 0, 0, 10]), normal: null, index: new Uint32Array([0, 1, 2, 0, 2, 3]) };
const box = { min: [0, 0, 0] as [number, number, number], max: [10, 0, 10] as [number, number, number] };

async function ready(store: PaintStore) {
  vi.useFakeTimers();
  store.prepare();
  vi.runAllTimers();
  vi.useRealTimers();
  expect(store.mesh).not.toBeNull();
}

describe('paint palette', () => {
  it('keeps the project slots and fills gaps', () => {
    const slots = initialSlots([{ name: 'a', color: '#ffffff', filament: 1 }, { name: 'c', color: '#ff0000', filament: 3 }]);
    expect(slots.map(s => s.filament)).toEqual([1, 2, 3]);
    expect(initialSlots([]).map(s => s.filament)).toEqual([1]);
  });

  it('a single-colour model gets a second colour, sent only once it is used', async () => {
    const store = new PaintStore([quad], [], box);
    expect(store.slots).toHaveLength(2);
    expect(store.settings.filament).toBe(2);
    expect(store.filamentColors).toEqual([]);
    expect(store.dirty).toBe(false);
    await ready(store);
    store.band(5);
    expect(store.strokes).toEqual([{ mode: 'height_range', color: 2, zMinMm: 4.75, zMaxMm: 5.25 }]);
    expect(store.filamentColors).toEqual([{ filament: 2, color: '#2E86DE' }]);
    store.undo();
    expect(store.strokes).toEqual([]);
    store.redo();
    expect(store.steps).toBe(1);
    store.reset();
    expect(store.steps).toBe(0);
    expect(store.canRedo).toBe(true);
  });

  it('an edited project colour is sent even without strokes', () => {
    const store = new PaintStore([quad], [{ name: 'a', color: '#ffffff', filament: 1 }, { name: 'b', color: '#000000', filament: 2 }], box);
    store.editSlot(1, '#123456');
    expect(store.dirty).toBe(true);
    expect(store.filamentColors).toEqual([{ filament: 1, color: '#123456' }]);
    expect(store.addSlot('#abcdef')).toBe(3);
    expect(store.settings.filament).toBe(3);
  });
});
