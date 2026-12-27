import { StrictMode } from 'react';
import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { ColorSplitPanel, layerDefaults } from './ColorSplitPanel';
import { analyzed, failed, props, show } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });
const open = () => { const p = props(); show(<ColorSplitPanel {...p} palette={[{ filament: 1, name: 'Rot', color: '#ff0000' }]} />); return p; };

it('analyzes on open, names suitability and sends camelCase colour arguments', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed }).mockResolvedValueOnce({ sessionId: 'new', files: ['patch.3mf'], result: {} });
  const p = open();
  await screen.findByText(de.splitRatingYellow);
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ fileId: '7', op: 'analyze_colors', args: {} }));
  expect(screen.getByText(de.splitReasonJagged)).toBeInTheDocument();
  expect(screen.getByText(/100 Wechsel · 9,0 min · 10,0 g/)).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitColorMethodInterlock)).toBeDisabled();
  expect(screen.getByLabelText(de.splitInlayDepth)).toHaveValue('0,8');
  expect(screen.getByLabelText(de.splitMergeInverted)).toBeChecked();
  fireEvent.change(screen.getByLabelText(de.splitColorSelection), { target: { value: '2' } });
  fireEvent.change(screen.getByLabelText(de.splitInlayDepth), { target: { value: '1.2' } });
  fireEvent.click(screen.getByLabelText(de.splitMergeInverted));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith({ sessionId: 'new', files: ['patch.3mf'], connectorParts: [] }));
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: { selection: { kind: 'color', filament: 2 }, method: 'patch', inlayDepthMm: 1.2, mergeInverted: false } }));
});

it('disables splitting and smoothing for an unpainted model', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: { objects: [] } });
  open();
  await screen.findByText(de.splitNoPaint);
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitSmooth })).toBeDisabled();
});

it.each(['green', 'red'] as const)('gives %s suitability a text label', async rating => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: { objects: [{ ...analyzed.objects[0], rating }] } });
  open();
  expect(await screen.findByText(rating === 'green' ? de.splitRatingGreen : de.splitRatingRed)).toBeInTheDocument();
});

it('shows analysis failure and retries; smoothing has progress and returns its file', async () => {
  let finish!: (value: unknown) => void;
  vi.mocked(invoke).mockRejectedValueOnce(failed).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed })
    .mockImplementationOnce((_cmd, args) => {
      (args?.onProgress as { onmessage: (p: unknown) => void }).onmessage({ stage: 'smooth', done: 1, total: 2 });
      return new Promise(resolve => { finish = resolve; });
    });
  const p = open();
  expect(await screen.findByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await screen.findByText(de.splitRatingYellow);
  fireEvent.change(screen.getByRole('slider'), { target: { value: '0.75' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSmooth }));
  expect(screen.getByRole('progressbar')).toHaveAttribute('value', '50');
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'smooth_paint', args: { strength: 0.75 } }));
  await act(async () => finish({ sessionId: 'smooth', files: ['painted.3mf'], result: {} }));
  expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ files: ['painted.3mf'] }));
});

it('picks a colour from its list row (again: all) and reports the hovered colour to the preview', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed });
  const onSelection = vi.fn();
  const onHover = vi.fn();
  show(<ColorSplitPanel {...props()} palette={[{ filament: 1, name: 'Rot', color: '#ff0000' }]} selection="2" onSelection={onSelection} onHover={onHover} />);
  await screen.findByText(de.splitRatingYellow);
  const rows = screen.getAllByRole('button', { name: new RegExp(de.splitFilament.replace('{0}', '\\d')) });
  expect(rows[1]).toHaveAttribute('aria-pressed', 'true');
  fireEvent.click(rows[0]);
  expect(onSelection).toHaveBeenLastCalledWith('1');
  fireEvent.click(rows[1]);
  expect(onSelection).toHaveBeenLastCalledWith('all');
  fireEvent.mouseEnter(rows[0]);
  expect(onHover).toHaveBeenLastCalledWith(1);
  fireEvent.mouseLeave(rows[0]);
  expect(onHover).toHaveBeenLastCalledWith(null);
});

const cap = (id: string, other: string, partId: string, z: number) => ({ capId: id, plane: 0, areaMm2: 100, centroid: [0, 0, 5] as [number, number, number], normal: [0, 0, z] as [number, number, number], pair: { partId, capId: other } });
const splitAnswer = (caps: boolean) => ({ sessionId: 'new', files: ['part-01.3mf', 'part-02.3mf'], result: { runId: 'r', cuts: [], warnings: ['flat_parts_dropped', 'nonplanar_cuts'], parts: [
  { file: 'part-01.3mf', partId: 'p0', objectId: 42, filament: 1, color: '#844200', name: 'Bambu PLA Matte', ...(caps ? { caps: [cap('c-a', 'c-b', 'p1', -1)] } : {}) },
  { file: 'part-02.3mf', partId: 'p1', objectId: 42, filament: 2, color: '#000000', name: 'Bambu PLA Basic', ...(caps ? { caps: [cap('c-b', 'c-a', 'p0', 1)] } : {}) },
] } });

it('names filaments with the project colours the engine reports', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: { objects: [{ ...analyzed.objects[0], filaments: [
    { filament: 1, islands: 1, areaMm2: 12, color: '#844200', name: 'Bambu PLA Matte' }, { filament: 2, islands: 4, areaMm2: 24 }] }] } });
  show(<ColorSplitPanel {...props()} palette={[]} />);
  expect(await screen.findByText(/Filament 1 · Bambu PLA Matte/)).toBeInTheDocument();
  // Without a colour from the engine or the view, the row says so.
  expect(screen.getByText(new RegExp(`Filament 2 · ${de.splitColorUnknown}`))).toBeInTheDocument();
});

it.each(['Enter', 'blur'])('analyzes a complete comma decimal once on %s', async commit => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canParts />);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.click(screen.getByLabelText(de.splitMergeSmall));
  const field = screen.getByLabelText(de.splitMergeBelow);
  await waitFor(() => expect(field).not.toHaveProperty('readOnly', true));
  vi.mocked(invoke).mockClear().mockReturnValueOnce(new Promise(() => {}));
  field.focus();
  for (const value of ['1', '12', '12,', '12,5']) {
    fireEvent.change(field, { target: { value } });
    expect(field).toHaveFocus();
    expect(field).toHaveValue(value);
    expect(invoke).not.toHaveBeenCalled();
  }
  if (commit === 'Enter') fireEvent.keyDown(field, { key: commit });
  else fireEvent.blur(field);
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'analyze_colors', args: { mergeBelowMm2: 12.5 } }));
  expect(field).toHaveValue('12,5');
  if (commit === 'Enter') {
    expect(field).toBeEnabled();
    expect(field).toHaveFocus();
  }
});

it('offers interlocking, merging small islands and pins only when the engine can', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canInterlock canParts />);
  await screen.findByText(de.splitRatingYellow);
  expect(screen.queryByLabelText(de.splitKeyDepth)).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText(de.splitColorMethodKeys));
  expect(screen.getByLabelText(de.splitKeyDepth)).toHaveValue('2');
  expect(screen.getByLabelText(de.splitKeyClearance)).toHaveValue('0,15');
  fireEvent.click(screen.getByLabelText(de.splitMergeSmall));
  // Merging changes the islands: the analysis runs again with the limit.
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'analyze_colors', args: { mergeBelowMm2: 2 } })));
  expect(screen.getByLabelText(de.splitConnectPins)).not.toBeChecked();
});

it('sends interlock and merge options and opens the connectors for pins', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed }).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed })
    .mockResolvedValueOnce(splitAnswer(true));
  const p = props();
  const onConnectors = vi.fn();
  show(<ColorSplitPanel {...p} palette={[]} canInterlock canParts onConnectors={onConnectors} />);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.click(screen.getByLabelText(de.splitColorMethodKeys));
  fireEvent.change(screen.getByLabelText(de.splitKeyDepth), { target: { value: '3' } });
  fireEvent.click(screen.getByLabelText(de.splitMergeSmall));
  await waitFor(() => expect(invoke).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled());
  fireEvent.click(screen.getByLabelText(de.splitConnectPins));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(vi.mocked(invoke).mock.calls.map(c => (c[1] as { op: string }).op)).toEqual(['analyze_colors', 'analyze_colors', 'color_split']));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  await waitFor(() => expect(onConnectors).toHaveBeenCalled());
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: {
    selection: { kind: 'all' }, method: 'interlock', inlayDepthMm: 0.8, mergeInverted: true, keyDepthMm: 3, keyClearanceMm: 0.15, mergeBelowMm2: 2 } }));
  const result = p.onResult.mock.calls[0][0];
  expect(result.partColors['part-02.3mf']).toEqual({ filament: 2, color: '#000000', name: 'Bambu PLA Basic' });
  expect(result.connectorParts.map((c: { partId: string; objectId: null }) => [c.partId, c.objectId])).toEqual([['p0', null], ['p1', null]]);
  // Only codes with a text become notes.
  expect(result.notes).toEqual(['splitWarnFlatDropped']);
});

it('says so when pins were asked for but no face fits them', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed }).mockResolvedValueOnce(splitAnswer(false));
  const p = props();
  const onConnectors = vi.fn();
  show(<ColorSplitPanel {...p} palette={[]} canParts onConnectors={onConnectors} />);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.click(screen.getByLabelText(de.splitConnectPins));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  expect(onConnectors).not.toHaveBeenCalled();
  expect(p.onResult.mock.calls[0][0].notes).toEqual(['splitWarnFlatDropped', 'splitConnectNone']);
  expect(p.onResult.mock.calls[0][0].connectorParts).toEqual([]);
});

it('names a damaged mesh and how to fix it', async () => {
  const original = Element.prototype.scrollIntoView;
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  try {
    vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed })
      .mockRejectedValueOnce({ message: 'splitterFailed', expected: true, params: ['splitterErrColorMeshOpen'] });
    show(<ColorSplitPanel {...props()} palette={[]} />);
    await screen.findByText(de.splitRatingYellow);
    fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
    expect(await screen.findByRole('alert')).toHaveTextContent(de.splitterErrColorMeshOpen);
    await waitFor(() => expect(scroll).toHaveBeenCalledWith({ block: 'nearest' }));
  } finally { Element.prototype.scrollIntoView = original; }
});

it('offers printable colour parts first where the engine has them, with depth, wall and the multi-colour alternative', async () => {
  const layers = { runId: 'r', warnings: ['small_parts_merged', 'thin_parts'], cuts: [], mergedSmall: 3, parts: [
    { file: 'part-01.3mf', partId: 'a', objectId: 4, filament: 1, color: '#FFFFFF', name: 'PLA', role: 'base', volumeMm3: 9000, solids: 1, minThicknessMm: 0.6, thinAreaMm2: 500 },
    { file: 'part-02.3mf', partId: 'b', objectId: 4, objectName: 'Kapelle', filament: 3, color: '#C0392B', name: 'PLA', role: 'color', volumeMm3: 7958, solids: 2, minThicknessMm: 1.34, thinAreaMm2: 45, modelThinAreaMm2: 30 },
    { file: 'part-01.3mf', partId: 'c', objectId: 6, filament: 1, color: '#FFFFFF', name: 'PLA', role: 'base', volumeMm3: 11000, solids: 2, minThicknessMm: 0.9, thinAreaMm2: 280 },
    { file: 'part-02.3mf', partId: 'd', objectId: 6, filament: 3, color: '#C0392B', name: 'PLA', role: 'color', volumeMm3: 4839, solids: 2, minThicknessMm: 1.2, thinAreaMm2: 58 },
  ] };
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed }).mockResolvedValueOnce({ sessionId: 'new', files: ['part-01.3mf', 'part-02.3mf'], result: layers });
  const p = props();
  show(<ColorSplitPanel {...p} palette={[]} canLayer canParts canInterlock />);
  await screen.findByText(de.splitRatingYellow);
  // Tiny colour areas go to their neighbour by default, so the analysis counts them that way too.
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'analyze_colors', args: { mergeBelowMm2: 2 } }));
  expect(screen.getByLabelText(de.splitColorMethodLayer)).toBeChecked();
  expect(screen.queryByLabelText(de.splitLayerLateralClearance)).toBeNull();
  expect(screen.getByLabelText(de.splitLayerDepth)).toHaveValue('1,2');
  expect(screen.getByLabelText(de.splitLayerMinWall)).toHaveValue('0,8');
  expect(screen.getByText(de.splitLayerAmsHint)).toBeInTheDocument();
  // The surface-patch options belong to the other methods.
  expect(screen.queryByLabelText(de.splitInlayDepth)).toBeNull();
  expect(screen.queryByLabelText(de.splitConnectPins)).toBeNull();
  fireEvent.change(screen.getByLabelText(de.splitLayerDepth), { target: { value: '2' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: {
    selection: { kind: 'all' }, method: 'layer', layerDepthMm: 2, minWallMm: 0.8, minPartVolumeMm3: 50, grouping: 'color', mergeBelowMm2: 2 } }));
  const result = p.onResult.mock.calls[0][0];
  // One file per colour: named after it, with the sums over the objects and the thinnest spot of all.
  expect(result.labels).toEqual({ 'part-01.3mf': 'Farbe 1 (Weiß)', 'part-02.3mf': 'Farbe 3 (Rot)' });
  // Each object's colour part with its thinnest spot: there the model itself is thin (Kapelle), or the cut made it so.
  expect(result.partDetails['part-02.3mf']).toEqual({ role: 'color', volumeMm3: 12797, solids: 4, minThicknessMm: 1.2, thinAreaMm2: 103,
    bodies: [{ name: 'Kapelle', minThicknessMm: 1.34, model: true }, { name: '#6', minThicknessMm: 1.2, model: false }] });
  expect(result.partDetails['part-01.3mf']).toMatchObject({ role: 'base', solids: 3, minThicknessMm: 0.6 });
  expect(result.minWallMm).toBe(0.8);
  expect(result.notes).toEqual(['splitWarnSmallMerged', 'splitWarnThinParts']);
  // Back to the old way: its options return.
  fireEvent.click(screen.getByLabelText(de.splitColorMethodPatch));
  expect(screen.getByLabelText(de.splitInlayDepth)).toBeInTheDocument();
  expect(screen.queryByLabelText(de.splitLayerDepth)).toBeNull();
});

it('splits the painting of a result file: analysis and split name the session file, every island on request', async () => {
  // Two analyses (the second after the choice about tiny areas changed), then the split.
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed }).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed });
  const p = props();
  show(<ColorSplitPanel {...p} palette={[]} canLayer input="session:s1/painted.3mf" />);
  await screen.findByText(de.splitRatingYellow);
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'analyze_colors', args: { mergeBelowMm2: 2, input: 'session:s1/painted.3mf' } }));
  expect(screen.getByText(de.splitColorsAfterPaintHint)).toBeInTheDocument();
  // Smoothing works on the opened model, not on a result.
  expect(screen.queryByRole('button', { name: de.splitSmooth })).toBeNull();
  fireEvent.click(screen.getByLabelText(de.splitLayerByIsland));
  fireEvent.click(screen.getByLabelText(de.splitLayerSmallIslands));
  await waitFor(() => expect(invoke).toHaveBeenCalledTimes(2));
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: 'new', files: ['part-01.3mf'], result: { runId: 'r', warnings: [], cuts: [], parts: [] } });
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: {
    selection: { kind: 'all' }, method: 'layer', layerDepthMm: 1.2, minWallMm: 0.8, minPartVolumeMm3: 50, grouping: 'island', input: 'session:s1/painted.3mf' } }));
});

describe('layerDefaults', () => {
  it('follows nozzle and layer height of the project, and keeps 1.2 / 0.8 mm without them', () => {
    expect(layerDefaults()).toEqual({ depth: 1.2, wall: 0.8 });
    expect(layerDefaults({ nozzleMm: 0.4, layerHeightMm: 0.2 })).toEqual({ depth: 1.2, wall: 0.8 });
    expect(layerDefaults({ nozzleMm: 0.6, layerHeightMm: 0.3 })).toEqual({ depth: 1.5, wall: 1.2 });
    expect(layerDefaults({ nozzleMm: 0.2, layerHeightMm: 0.08 })).toEqual({ depth: 1.2, wall: 0.4 });
    expect(layerDefaults({ layerHeightMm: 0.28 })).toEqual({ depth: 1.4, wall: 0.8 });
  });
});

it('gates pocket play by capability, validates it and changes the legend with the method', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canLayer canLayerClearance canInterlock />);
  await screen.findByText(de.splitRatingYellow);
  expect(screen.getByRole('group', { name: de.splitColorMethodLayerLegend })).toBeVisible();
  const side = screen.getByLabelText(de.splitLayerLateralClearance);
  const depth = screen.getByLabelText(de.splitLayerDepthClearance);
  expect(side).toHaveValue('0'); expect(depth).toHaveValue('0');
  fireEvent.change(side, { target: { value: '1.1' } });
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  fireEvent.change(side, { target: { value: '' } });
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  fireEvent.change(side, { target: { value: '0.1' } });
  fireEvent.change(depth, { target: { value: '0.2' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({ lateralClearanceMm: 0.1, depthClearanceMm: 0.2 }) })));
  await waitFor(() => expect(screen.getByLabelText(de.splitColorMethodPatch)).toBeEnabled());
  fireEvent.click(screen.getByLabelText(de.splitColorMethodPatch));
  expect(screen.getByRole('group', { name: de.splitColorMethod })).toBeVisible();
  expect(screen.queryByLabelText(de.splitLayerLateralClearance)).toBeNull();
  fireEvent.click(screen.getByLabelText(de.splitColorMethodKeys));
  expect(screen.getByRole('group', { name: de.splitColorMethodKeysLegend })).toBeVisible();
});


it('hides pegs and omits every peg argument without the capability', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canLayer />);
  await screen.findByText(de.splitRatingYellow);
  expect(screen.queryByLabelText(de.splitLayerPegs)).toBeNull();
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split' })));
  const args = vi.mocked(invoke).mock.calls[vi.mocked(invoke).mock.calls.length - 1][1]!.args as Record<string, unknown>;
  expect(Object.keys(args).filter(k => k.startsWith('peg'))).toEqual([]);
});

it('starts with pegs off, validates three fields and sends them only for layers', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canLayer canLayerPegs />);
  await screen.findByText(de.splitRatingYellow);
  expect(screen.getByLabelText(de.splitLayerPegs)).not.toBeChecked();
  expect(screen.queryByLabelText(de.splitPegDiameter)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({ pegs: false }) })));
  await waitFor(() => expect(screen.getByLabelText(de.splitLayerPegs)).toBeEnabled());
  fireEvent.click(screen.getByLabelText(de.splitLayerPegs));
  const diameter = screen.getByLabelText(de.splitPegDiameter);
  const length = screen.getByLabelText(de.splitPegLength);
  const clearance = screen.getByLabelText(de.splitPegClearance);
  expect(diameter).toHaveValue('3'); expect(length).toHaveValue('2'); expect(clearance).toHaveValue('0,15');
  for (const [field, invalid] of [[diameter, '0.4'], [length, '21'], [clearance, '-0.1']] as const) {
    const old = (field as HTMLInputElement).value;
    fireEvent.change(field, { target: { value: invalid } });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    fireEvent.change(field, { target: { value: '' } });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    fireEvent.change(field, { target: { value: old } });
  }
  fireEvent.change(diameter, { target: { value: '4' } });
  fireEvent.change(length, { target: { value: '3' } });
  fireEvent.change(clearance, { target: { value: '0' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({ pegs: true, pegDiameterMm: 4, pegLengthMm: 3, pegClearanceMm: 0, pegSpacingMm: 15 }) })));
  await waitFor(() => expect(screen.getByLabelText(de.splitColorMethodPatch)).toBeEnabled());
  fireEvent.click(screen.getByLabelText(de.splitColorMethodPatch));
  expect(screen.queryByLabelText(de.splitLayerPegs)).toBeNull();
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({ method: 'patch' }) })));
  const args = vi.mocked(invoke).mock.calls[vi.mocked(invoke).mock.calls.length - 1][1]!.args as Record<string, unknown>;
  expect(Object.keys(args).filter(k => k.startsWith('peg'))).toEqual([]);
});

it('preserves peg counts and the fallback warning in the result', async () => {
  const { colorSplitResult } = await import('./ColorSplitPanel');
  const result = colorSplitResult({ sessionId: 's', files: ['part.3mf'], result: {
    runId: 'r', parts: [], cuts: [], warnings: ['pegs_skipped'], pegsPlaced: 3, pegsIslandsWithout: 2,
  } });
  expect(result?.pegs).toEqual({ placed: 3, islandsWithout: 2 });
  expect(result?.notes).toEqual(['splitWarnPegsSkipped']);
});

it('passes per-island peg diagnostics through to the result display', async () => {
  const { colorSplitResult } = await import('./ColorSplitPanel');
  const diagnostics = [{ objectId: 4, color: 3, island: 0, reason: 'base_too_thin', rejectionCounts: { base_too_thin: 3 }, baseThicknessMm: 0.35, normalDeviationDeg: 0 }];
  const result = colorSplitResult({ sessionId: 's', files: ['part.3mf'], result: {
    runId: 'r', parts: [], cuts: [], warnings: [], pegsPlaced: 0, pegsIslandsWithout: 1, pegDiagnostics: diagnostics,
  } });
  expect(result?.pegs?.diagnostics).toEqual(diagnostics);
});

it('gates rebate controls and defaults capable engines to auto with validated fields', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canLayer canLayerClearance canLayerRebate />);
  await screen.findByText(de.splitRatingYellow);
  expect(screen.getByLabelText(de.splitConnection)).toHaveValue('auto');
  expect(screen.getByLabelText(de.splitLayerLateralClearance)).toHaveValue('0,15');
  expect(screen.getByLabelText(de.splitRebateLip)).toHaveValue('0,8');
  for (const [label, invalid] of [[de.splitRebateLip, '0'], [de.splitRebateWidth, '21'], [de.splitRebateClearance, '0.09']]) {
    const field = screen.getByLabelText(label) as HTMLInputElement;
    const old = field.value;
    fireEvent.change(field, { target: { value: invalid } });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    fireEvent.change(field, { target: { value: old } });
  }
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({
    connection: 'auto', lipMm: 0.8, rebateWidthMm: 1.2, rebateClearanceMm: 0.1, lateralClearanceMm: 0.15,
  }) })));
  await waitFor(() => expect(screen.getByLabelText(de.splitConnection)).toBeEnabled());
  fireEvent.change(screen.getByLabelText(de.splitConnection), { target: { value: 'rebate' } });
  expect(screen.getByText(de.splitWarnAccessUnchecked)).toBeInTheDocument();
  expect(screen.queryByLabelText(de.splitPegDiameter)).toBeNull();
  fireEvent.change(screen.getByLabelText(de.splitConnection), { target: { value: 'none' } });
  expect(screen.queryByLabelText(de.splitRebateWidth)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({ connection: 'none' }) })));
  const args = vi.mocked(invoke).mock.calls[vi.mocked(invoke).mock.calls.length - 1][1]!.args as Record<string, unknown>;
  expect(args).not.toHaveProperty('pegs'); expect(args).not.toHaveProperty('rebateWidthMm');
});

it('does not send connection fields to older engines', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canLayer />);
  await screen.findByText(de.splitRatingYellow);
  expect(screen.queryByLabelText(de.splitConnection)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split' })));
  expect(vi.mocked(invoke).mock.calls[vi.mocked(invoke).mock.calls.length - 1][1]!.args).not.toHaveProperty('connection');
});

it('offers ribs only with the capability and sends the explicit selection', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<ColorSplitPanel {...props()} palette={[]} canLayer canLayerClearance canLayerRebate canLayerRibs />);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.change(screen.getByLabelText(de.splitConnection), { target: { value: 'ribs' } });
  expect(screen.queryByLabelText(de.splitPegDiameter)).toBeNull();
  expect(screen.queryByLabelText(de.splitRebateWidth)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({
    op: 'color_split', args: expect.objectContaining({ connection: 'ribs' }),
  })));
});

describe('expected part count for one part per colour island', () => {
  const withIslands = (islandCount: number) => ({ objects: [{ ...analyzed.objects[0], islandCount }] });
  const render = async (islandCount: number, canLayer: boolean) => {
    vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: withIslands(islandCount) });
    show(<ColorSplitPanel {...props()} palette={[]} canLayer={canLayer} canInterlock canParts />);
    await screen.findByText(de.splitRatingYellow);
  };
  const count = (n: number) => de.splitIslandPartCount.replace('{0}', String(n));

  it('patch with 103 islands shows the number and the warning', async () => {
    await render(103, false);
    expect(screen.getByText(count(103))).toBeInTheDocument();
    expect(screen.getByText(de.splitIslandPartCountMany)).toBeInTheDocument();
  });
  it('patch with 12 islands shows the number without the warning', async () => {
    await render(12, false);
    expect(screen.getByText(count(12))).toBeInTheDocument();
    expect(screen.queryByText(de.splitIslandPartCountMany)).toBeNull();
  });
  it('layer (default with canLayer) shows no line', async () => {
    await render(103, true);
    expect(screen.queryByText(count(103))).toBeNull();
    expect(screen.queryByText(de.splitIslandPartCountMany)).toBeNull();
  });
  it('interlock behaves like patch, and switching from layer shows the line', async () => {
    await render(103, true);
    fireEvent.click(screen.getByLabelText(de.splitColorMethodKeys));
    expect(screen.getByText(count(103))).toBeInTheDocument();
    expect(screen.getByText(de.splitIslandPartCountMany)).toBeInTheDocument();
  });
});

it('counts colour areas in the singular and the plural', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: { objects: [{ ...analyzed.objects[0], filaments: [
    { filament: 1, islands: 1, areaMm2: 12 }, { filament: 2, islands: 4, areaMm2: 24 }] }] } });
  show(<ColorSplitPanel {...props()} palette={[]} />);
  await screen.findAllByText(/Filament 1/);
  expect(document.body.textContent).toMatch(/12 mm² · 1 Farbfläche(?!n)/);
  expect(document.body.textContent).toMatch(/24 mm² · 4 Farbflächen/);
});

it('distinguishes extra filament from saved time', async () => {
  const object = analyzed.objects[0];
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: { objects: [
    { ...object, savings: { ...object.savings, savedFilamentGrams: -3 } },
  ] } });
  open();
  expect(await screen.findByText(/9,0 min weniger · 3,0 g Filament mehr/)).toBeInTheDocument();
});

it.each(['painted', 'unpainted', 'failed'])('waits for the committed threshold analysis before splitting (%s)', async outcome => {
  const answer = { sessionId: null, files: [], result: analyzed };
  vi.mocked(invoke).mockResolvedValue(answer);
  show(<ColorSplitPanel {...props()} palette={[]} canParts />);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.click(screen.getByLabelText(de.splitMergeSmall));
  const field = screen.getByLabelText(de.splitMergeBelow);
  await waitFor(() => expect(field).toHaveProperty('readOnly', false));
  let finish!: () => void;
  vi.mocked(invoke).mockClear().mockImplementationOnce(() => new Promise((resolve, reject) => {
    finish = () => outcome === 'failed' ? reject(failed) : resolve(outcome === 'painted' ? answer : { ...answer, result: { objects: [] } });
  })).mockResolvedValueOnce({ sessionId: 'new', files: ['part.3mf'], result: {} });
  fireEvent.change(field, { target: { value: '12,5' } });
  fireEvent.blur(field);
  const split = screen.getByRole('button', { name: de.splitRun });
  expect(split).toBeEnabled();
  fireEvent.click(split);
  expect(invoke).toHaveBeenCalledTimes(1);
  await act(async () => finish());
  if (outcome === 'painted') {
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: expect.objectContaining({ mergeBelowMm2: 12.5 }) }));
  } else {
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(split).toBeDisabled();
    if (outcome === 'failed') expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
    else expect(screen.getByText(de.splitNoPaint)).toBeInTheDocument();
  }
});

it('shares the initial analysis across Strict Mode effect replays', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: analyzed });
  show(<StrictMode><ColorSplitPanel {...props()} palette={[]} /></StrictMode>);
  await screen.findByText(de.splitRatingYellow);
  expect(invoke).toHaveBeenCalledTimes(1);
});
