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

  it('the project list wins over the colours the model shows, unused slots included', () => {
    // A Bambu file whose triangles all use slot 2: slot 1 is only known from the project list.
    const slots = initialSlots([{ name: 'PLA', color: '#6f5034', filament: 2 }], [{ name: 'PLA', color: '#00b1b7', filament: 1 }, { name: 'PLA', color: '#6f5034', filament: 2 }]);
    expect(slots.map(s => [s.filament, s.color])).toEqual([[1, '#00b1b7'], [2, '#6f5034']]);
  });

  it('a single-colour model gets a second colour, sent only once it is used', async () => {
    const project = [{ name: 'PLA', color: '#ffffff', filament: 1 }];
    const store = new PaintStore([quad], project, box, project);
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

  it('a file without filament list sends the whole palette up to the highest slot in use', async () => {
    const store = new PaintStore([quad], [], box);
    expect(store.hasFilamentList).toBe(false);
    await ready(store);
    store.addSlot('#43a047');
    store.band(5);
    // slot 2 was offered but never used: it still keeps the numbers of the list in order
    expect(store.filamentColors).toEqual([{ filament: 1, color: '#D9D9D9' }, { filament: 2, color: '#2E86DE' }, { filament: 3, color: '#43A047' }]);
    store.undo();
    expect(store.filamentColors).toEqual([{ filament: 1, color: '#D9D9D9' }]);
  });

  it('an edited project colour is sent even without strokes', () => {
    const project = [{ name: 'a', color: '#ffffff', filament: 1 }, { name: 'b', color: '#000000', filament: 2 }];
    const store = new PaintStore([quad], project, box, project);
    store.editSlot(1, '#123456');
    expect(store.dirty).toBe(true);
    expect(store.filamentColors).toEqual([{ filament: 1, color: '#123456' }]);
    expect(store.addSlot('#abcdef')).toBe(3);
    expect(store.settings.filament).toBe(3);
  });
});

describe('paintingDiffers', () => {
  it('lets brush rims through and names a fill the engine stopped earlier', async () => {
    const { paintingDiffers } = await import('./paintStore');
    // The roof: the preview showed 2202 mm² in colour 3, the engine painted 805 mm².
    expect(paintingDiffers(new Map([[1, 20000], [3, 2202.4]]), new Map([[1, 21397], [3, 805.4]]), [3])).toBe(true);
    // The same area within a brush rim's tolerance (5 mm² or 3 %).
    expect(paintingDiffers(new Map([[1, 20000], [3, 100]]), new Map([[1, 19997], [3, 103]]), [3])).toBe(false);
    expect(paintingDiffers(new Map([[3, 2000]]), new Map([[3, 2050]]), [3, 3])).toBe(false);
    expect(paintingDiffers(new Map([[3, 2000]]), new Map([[3, 2070]]), [3])).toBe(true);
    // A colour the engine did not paint at all; colours nobody painted with do not count.
    expect(paintingDiffers(new Map([[2, 40]]), new Map(), [2])).toBe(true);
    expect(paintingDiffers(new Map([[1, 500]]), new Map([[1, 900]]), [2])).toBe(false);
  });
});
