import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { buildPaintMesh } from '../../lib/paintMesh';
import { PaintPanel } from './PaintPanel';
import { PaintStore } from './paintStore';
import { de } from '../../i18n/de';
import { props, show } from './testSupport';
vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => vi.mocked(invoke).mockReset());

it('sends the chosen smart angle and retains colour and area details from the applied result', async () => {
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 20, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const store = new PaintStore(meshes, [], { min: [0, 0, 0], max: [10, 20, 0] });
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  const p = props();
  show(<PaintPanel {...p} store={store} active simplified={false} sourceTriangles={1} />);
  fireEvent.click(screen.getByRole('radio', { name: de.splitPaintModeSmart }));
  fireEvent.change(screen.getByRole('textbox', { name: de.splitPaintEdgeAngle }), { target: { value: '90' } });
  expect(screen.getByRole('textbox', { name: de.splitPaintEdgeAngle })).toHaveAccessibleDescription(de.splitPaintStepsHint);
  act(() => store.fill([2, 2, 0], 0, [0, 0, 1]));
  vi.mocked(invoke).mockResolvedValue({ sessionId: 'paint', files: ['painted.3mf'], result: { warnings: [], objects: [{ objectId: 1, filaments: [{ filament: 2, areaMm2: 20 }] }] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitPaintApply }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'paint_apply', args: expect.objectContaining({ strokes: [expect.objectContaining({ mode: 'smart', maxEdgeAngleDeg: 90 })] }) }));
  expect(p.onResult.mock.calls[0][0].paintDifferences).toEqual([{ filament: 2, color: '#2e86de', previewMm2: 100, appliedMm2: 20 }]);
});

// The colours of the printers' loaded spools (Printer and spool manager) as the paint palette.
const unit = (id: string, printerId: string, bambuAmsIndex = 0) => ({ id, printerId, name: `AMS ${id}`, kind: 'bambu_ams' as const, slotCount: 4, bambuAmsIndex });
const printer = (id: string, name: string, units = [unit(`u-${id}`, id)], kind: 'filament' | 'resin' = 'filament') => ({
  id, name, kind, units, manufacturer: null, model: null, nozzleMm: null, bedXMm: 256, bedYMm: 256, bedZMm: 256,
});
const spool = (unitId: string, slotIndex: number, colorHex: string, color: string) => ({
  id: `s-${unitId}-${slotIndex}`, material: 'PLA', manufacturer: null, color, location: null, diameterMm: 1.75, originalWeightG: 1000, remainingWeightG: 900, price: null, imagePng: null,
  colorHex, colorHexes: [colorHex], homeLocation: null, unitId, slotIndex, kind: 'filament' as const, nozzleTempMin: null, nozzleTempMax: null, bedTempMin: null, bedTempMax: null, printSpeedMin: null, printSpeedMax: null,
});
function manager(printers: unknown[], spools: unknown[]) {
  vi.mocked(invoke).mockImplementation(async (command: string) => (command === 'list_printers' ? printers : command === 'list_filament_spools' ? spools : undefined));
}
function paintStore(height = 0) {
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 20, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const store = new PaintStore(meshes, [], { min: [0, 0, 0], max: [10, 20, height] });
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  return store;
}
const slotButton = (n: number) => screen.queryByRole('radio', { name: new RegExp(`^${de.splitPaintSlot.replace('{0}', String(n)).replace(' {1}', '')}`) });
const choice = () => screen.queryByRole('combobox', { name: de.splitPaintPrinter });

it('paint_panel_shows_printer_choice_only_with_several_filament_printers', async () => {
  const spools = [spool('u-a', 0, '#ff0000', 'Rot'), spool('u-b', 1, '#0000ff', 'Blau')];
  manager([printer('a', 'Drucker A'), printer('r', 'Harz', [], 'resin')], spools);
  const store = paintStore();
  const view = show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  // One filament printer (the resin printer does not count): named, no choice.
  await waitFor(() => expect(screen.getByText(/Drucker A/)).toBeInTheDocument());
  expect(choice()).toBeNull();
  view.unmount();
  manager([printer('a', 'Drucker A'), printer('b', 'Drucker B')], spools);
  show(<PaintPanel {...props()} store={paintStore()} active simplified={false} sourceTriangles={1} />);
  const select = await screen.findByRole('combobox', { name: de.splitPaintPrinter });
  expect(within(select).getAllByRole('option').map(o => o.textContent)).toEqual(['Drucker A', 'Drucker B']);
});

it('changing_printer_changes_palette_and_tells_the_app', async () => {
  manager([printer('a', 'Drucker A'), printer('b', 'Drucker B')], [spool('u-a', 0, '#ff0000', 'Rot'), spool('u-b', 2, '#0000ff', 'Blau')]);
  const store = paintStore();
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  const select = await screen.findByRole('combobox', { name: de.splitPaintPrinter });
  await waitFor(() => expect(store.slots.map(s => [s.filament, s.color])).toEqual([[1, '#ff0000'], [2, '#2e86de']]));
  expect(invoke).toHaveBeenCalledWith('splitter_ai_set_palette', { printerId: 'a', slots: [{ filament: 1, color: '#ff0000', name: 'Rot' }] });
  fireEvent.change(select, { target: { value: 'b' } });
  await waitFor(() => expect(store.slots.map(s => s.filament)).toEqual([1, 3]));
  expect(slotButton(3)).toHaveAccessibleName(de.splitPaintSlot.replace('{0}', '3').replace('{1}', 'Blau'));
  expect(invoke).toHaveBeenLastCalledWith('splitter_ai_set_palette', { printerId: 'b', slots: [{ filament: 3, color: '#0000ff', name: 'Blau' }] });
});

it('no_loaded_spool_falls_back_to_model_palette_with_hint', async () => {
  manager([printer('a', 'Drucker A')], []);
  const store = paintStore();
  const before = store.slots.map(s => ({ ...s }));
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  expect(await screen.findByText(de.splitPaintNoSpools)).toBeInTheDocument();
  expect(store.slots).toEqual(before);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_ai_set_palette', { printerId: null, slots: [] }));
  // No printer at all: the same hint, the model's colours.
  manager([], []);
  show(<PaintPanel {...props()} store={paintStore()} active simplified={false} sourceTriangles={1} />);
  await waitFor(() => expect(screen.getAllByText(de.splitPaintNoSpools)).toHaveLength(2));
});

it('shows the files colour on a slot whose colour the printer changed', async () => {
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 20, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const project = [{ name: 'PLA', color: '#00b1b7', filament: 1 }, { name: 'PLA', color: '#6f5034', filament: 2 }];
  const store = new PaintStore(meshes, project, { min: [0, 0, 0], max: [10, 20, 0] }, project);
  manager([printer('a', 'Drucker A')], [spool('u-a', 0, '#ff0000', 'Rot')]);
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  await waitFor(() => expect(store.slots[0].color).toBe('#ff0000'));
  expect(await screen.findByTitle(de.splitPaintFileColor.replace('{0}', '#00B1B7'))).toBeInTheDocument();
});

it('hints that the colour fill took the whole unpainted object and offers the smart fill', () => {
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 20, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const store = new PaintStore(meshes, [], { min: [0, 0, 0], max: [10, 20, 0] });
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  fireEvent.click(screen.getByRole('radio', { name: de.splitPaintModeBucket }));
  expect(screen.queryByText(de.splitPaintWholeObjectNote)).toBeNull();
  act(() => store.fill([2, 2, 0], 0, [0, 0, 1]));
  expect(screen.getByText(de.splitPaintWholeObjectNote)).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: de.splitPaintWholeObjectSwitch }));
  expect(store.settings.mode).toBe('smart');
  expect(screen.queryByText(de.splitPaintWholeObjectNote)).toBeNull();
});

it.each([de.splitPaintBandHeight, de.splitPaintBandThickness])('blocks the band while %s is invalid', label => {
  const store = paintStore();
  store.set({ bandMm: 0.1 });
  const band = vi.spyOn(store, 'band');
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  fireEvent.click(screen.getByRole('radio', { name: de.splitPaintModeHeight }));
  const field = screen.getByRole('textbox', { name: label });
  const button = screen.getByRole('button', { name: de.splitPaintBandApply });
  fireEvent.change(field, { target: { value: 'abc' } });
  fireEvent.blur(field);
  expect(field).toHaveValue('abc');
  expect(field).toBeInvalid();
  expect(button).toBeDisabled();
  fireEvent.click(button);
  expect(band).not.toHaveBeenCalled();
  fireEvent.change(field, { target: { value: label === de.splitPaintBandHeight ? '0' : '0,1' } });
  expect(field).toBeValid();
  expect(button).toBeEnabled();
});

it('does not block the band for a height set by a click that is off the field step', () => {
  const store = paintStore(40.035);
  store.set({ bandMm: 0.1 });
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  fireEvent.click(screen.getByRole('radio', { name: de.splitPaintModeHeight }));
  act(() => store.set({ bandZ: 29.61 }));
  const centre = screen.getByRole('textbox', { name: de.splitPaintBandHeight });
  expect(centre).toHaveValue('29,61');
  expect(centre).toBeValid();
  expect(screen.getByRole('button', { name: de.splitPaintBandApply })).toBeEnabled();
  fireEvent.change(centre, { target: { value: '40,04' } });
  expect(centre).toBeInvalid();
  expect(store.settings.bandZ).toBe(29.61);
});

it('keeps an out-of-range brush draft out of the paint settings', () => {
  const store = paintStore();
  const original = store.settings.brushMm;
  show(<PaintPanel {...props()} store={store} active simplified={false} sourceTriangles={1} />);
  const field = screen.getByRole('textbox', { name: de.splitPaintBrushSize });
  fireEvent.change(field, { target: { value: '99999' } });
  fireEvent.blur(field);
  expect(field).toBeInvalid();
  expect(store.settings.brushMm).toBe(original);
});
