import { describe, expect, it, vi } from 'vitest';
import type { ParsedMesh } from '../../lib/parseModelGeometry';
import { buildPaintMesh } from '../../lib/paintMesh';
import { DEFAULT_ANGLE_DEG, initialSlots, PaintStore } from './paintStore';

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

describe('paintingDifferences', () => {
  it('lets brush rims through and names a fill the engine stopped earlier', async () => {
    const { paintingDifferences } = await import('./paintStore');
    // The roof: the preview showed 2202 mm² in colour 3, the engine painted 805 mm².
    expect(paintingDifferences(new Map([[1, 20000], [3, 2202.4]]), new Map([[1, 21397], [3, 805.4]]), [3])).toHaveLength(1);
    // The same area within a brush rim's tolerance (5 mm² or 3 %).
    expect(paintingDifferences(new Map([[1, 20000], [3, 100]]), new Map([[1, 19997], [3, 103]]), [3])).toHaveLength(0);
    expect(paintingDifferences(new Map([[3, 2000]]), new Map([[3, 2050]]), [3, 3])).toHaveLength(0);
    expect(paintingDifferences(new Map([[3, 2000]]), new Map([[3, 2070]]), [3])).toHaveLength(1);
    // A colour the engine did not paint at all; colours nobody painted with do not count.
    expect(paintingDifferences(new Map([[2, 40]]), new Map(), [2])).toHaveLength(1);
    expect(paintingDifferences(new Map([[1, 500]]), new Map([[1, 900]]), [2])).toHaveLength(0);
  });
});

it('smart fill crosses three bands over small ramps only at the chosen edge angle', () => {
  const rise = Math.tan(20 * Math.PI / 180);
  const points = [[0, 0], [5, 0], [6, rise], [11, rise], [12, 2 * rise], [17, 2 * rise]];
  const positions = points.flatMap(([x, z]) => [x, 0, z, x, 10, z]);
  const triangles = points.slice(1).flatMap((_, i) => { const a = i * 2; return [a, a + 2, a + 3, a, a + 3, a + 1]; });
  const meshes = [{ position: new Float32Array(positions), normal: null, index: new Uint32Array(triangles) }];
  const store = new PaintStore(meshes, [], { min: [0, 0, 0], max: [17, 10, 2 * rise] });
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  store.set({ mode: 'smart', angleDeg: 10 });
  store.fill([2, 2, 0], 0, [0, 0, 1]);
  expect(store.areas().get(2)).toBeCloseTo(50);
  store.undo();
  store.set({ angleDeg: 25 });
  store.fill([2, 2, 0], 0, [0, 0, 1]);
  expect(Array.from(store.mesh.colors).every(c => c === 2)).toBe(true);
  expect(store.areas().get(2)).toBeCloseTo(150 + 20 / Math.cos(20 * Math.PI / 180), 4);
  expect(store.strokes).toEqual([{ mode: 'smart', color: 2, seed: [2, 2, 0], normal: [0, 0, 1], maxEdgeAngleDeg: 25 }]);
});

it('offers the engine\'s full 90 degree range for right-angled small steps and starts the smart fill at 25 degrees', () => {
  const points = [[0, 0], [5, 0], [5, 0.5], [10, 0.5], [10, 1], [15, 1]];
  const meshes = [{
    position: new Float32Array(points.flatMap(([x, z]) => [x, 0, z, x, 10, z])), normal: null,
    index: new Uint32Array(points.slice(1).flatMap((_, i) => { const a = i * 2; return [a, a + 2, a + 3, a, a + 3, a + 1]; })),
  }];
  const store = new PaintStore(meshes, [], { min: [0, 0, 0], max: [15, 10, 1] });
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  expect(store.settings.angleDeg).toBe(DEFAULT_ANGLE_DEG);
  expect(DEFAULT_ANGLE_DEG).toBe(25);
  store.set({ mode: 'smart', angleDeg: 60 });
  store.fill([2, 2, 0], 0, [0, 0, 1]);
  expect(store.areas().get(2)).toBeCloseTo(50);
  store.undo();
  store.set({ angleDeg: 90 });
  store.fill([2, 2, 0], 0, [0, 0, 1]);
  expect(store.areas().get(2)).toBeCloseTo(160);
  expect(store.strokes[0]).toMatchObject({ maxEdgeAngleDeg: 90 });
});

describe('note when the colour fill paints the whole object', () => {
  const quadStore = () => {
    const store = new PaintStore([quad], [], box);
    store.mesh = buildPaintMesh([quad], [], { targetEdgeMm: 100 });
    return store;
  };

  it('shows once per model for the first whole-object fill and closes on switching to the smart fill', () => {
    const store = quadStore();
    store.set({ mode: 'bucket' });
    store.fill([2, 0, 2], 0, [0, -1, 0]);
    expect(store.wholeObjectNote).toBe(true);
    store.set({ mode: 'smart' });
    expect(store.wholeObjectNote).toBe(false);
    store.undo();
    store.set({ mode: 'bucket' });
    store.fill([2, 0, 2], 0, [0, -1, 0]);
    expect(store.wholeObjectNote).toBe(false);
  });

  it('recognises a whole body in a mesh with two disconnected bodies', () => {
    const store = quadStore();
    store.mesh = buildPaintMesh([quad, { ...quad, position: quad.position.map(v => v + 20) }], [], { targetEdgeMm: 100 });
    store.set({ mode: 'bucket' });
    store.fill([2, 0, 2], 0, [0, -1, 0]);
    expect(store.wholeObjectNote).toBe(true);
  });

  it('stays quiet when the fill only covers part of the model', () => {
    const store = quadStore();
    store.mesh!.colors[1] = 3; // the second triangle already has another colour
    store.set({ mode: 'bucket' });
    store.fill([2, 0, 2], 0, [0, -1, 0]);
    expect(store.wholeObjectNote).toBe(false);
  });
});

describe('printer palette', () => {
  const slot = (filament: number, color: string, name = 'Spool') => ({ filament, color, name, material: 'PLA', unitName: 'AMS', slotIndex: filament - 1 });
  const project = [{ name: 'PLA', color: '#00b1b7', filament: 1 }, { name: 'PLA', color: '#6f5034', filament: 2 }];

  it('printer_colours_win_over_the_files_but_the_files_colour_stays_visible', async () => {
    const store = new PaintStore([quad], project, box, project);
    store.setPrinterSlots([slot(1, '#ff0000', 'Red'), slot(2, '#6f5034'), slot(4, '#00ff00', 'Green')]);
    expect(store.slots.map(s => [s.filament, s.color])).toEqual([[1, '#ff0000'], [2, '#6f5034'], [4, '#00ff00']]);
    // Slot 1 differs from the file and says so; slot 2 is the same colour, slot 4 is new to the file.
    expect(store.slots.map(s => s.fileColor)).toEqual(['#00b1b7', undefined, undefined]);
    expect(store.slots.map(s => s.name)).toEqual(['Red', 'Spool', 'Green']);
    // Choosing a printer alone changes nothing to apply; once a slot is painted with, the engine gets its colour.
    expect(store.filamentColors).toEqual([]);
    expect(store.dirty).toBe(false);
    await ready(store);
    store.set({ filament: 4 });
    store.band(5);
    expect(store.filamentColors).toEqual([{ filament: 4, color: '#00FF00' }]);
    store.set({ filament: 1 });
    store.band(5);
    expect(store.filamentColors).toEqual([{ filament: 1, color: '#FF0000' }, { filament: 4, color: '#00FF00' }]);
  });

  it('changing_printer_changes_palette_and_keeps_unused_strokes_valid', async () => {
    const store = new PaintStore([quad], project, box, project);
    store.setPrinterSlots([slot(1, '#ff0000'), slot(2, '#00ff00'), slot(3, '#0000ff'), slot(4, '#ffff00')]);
    await ready(store);
    store.set({ filament: 3 });
    store.band(5);
    expect(store.strokes.map(s => s.color)).toEqual([3]);
    // The other printer has no spool for slot 3: the stroke keeps its slot, nothing is renumbered.
    store.setPrinterSlots([slot(1, '#111111'), slot(2, '#222222')]);
    expect(store.slots.map(s => [s.filament, s.color])).toEqual([[1, '#111111'], [2, '#222222'], [3, '#0000ff']]);
    expect(store.strokes.map(s => s.color)).toEqual([3]);
    // Slot 4 was nobody's: gone with the old printer. The file's own slot 2 is back with the file's colour.
    expect(store.slots.map(s => s.filament)).toEqual([1, 2, 3]);
    store.setPrinterSlots([slot(1, '#333333')]);
    expect(store.slots.map(s => [s.filament, s.color])).toEqual([[1, '#333333'], [2, '#6f5034'], [3, '#0000ff']]);
    expect(store.settings.filament).toBe(3);
  });

  it('no_loaded_spool_falls_back_to_the_models_palette', () => {
    const store = new PaintStore([quad], project, box, project);
    const before = store.slots.map(s => ({ ...s }));
    store.setPrinterSlots([slot(1, '#ff0000')]);
    expect(store.slots[0].color).toBe('#ff0000');
    store.setPrinterSlots(null);
    expect(store.slots).toEqual(before);
    store.setPrinterSlots([]);
    expect(store.slots).toEqual(before);
    expect(store.printerSlots).toBeNull();
  });

  it('a colour the user chose for a slot survives another printer unless that printer has the slot', () => {
    const store = new PaintStore([quad], project, box, project);
    store.setPrinterSlots([slot(1, '#ff0000')]);
    store.editSlot(2, '#abcdef');
    store.setPrinterSlots([slot(1, '#00ff00')]);
    expect(store.slots.find(s => s.filament === 2)?.color).toBe('#abcdef');
    expect(store.slots.find(s => s.filament === 1)?.color).toBe('#00ff00');
  });
});

it('keeps the initial and picked band within fractional model bounds', () => {
  const thin = new PaintStore([], [], { min: [0, 0, 1.032], max: [1, 1, 1.038] });
  expect(thin.settings.bandZ).toBeGreaterThanOrEqual(1.032);
  expect(thin.settings.bandMm).toBe(0.1);
  const store = new PaintStore([], [], { min: [0, 0, 0], max: [1, 1, 29.619] });
  store.set({ bandZ: 29.619, bandMm: 29.619 });
  expect(store.settings.bandZ).toBe(29.619);
  expect(store.settings.bandMm).toBe(29.619);
});
