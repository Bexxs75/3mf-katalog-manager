import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import type { ReactNode } from 'react';
import { SplitterWorkspace } from './SplitterWorkspace';
import type { SplitterControl, SplitterGuardState as GuardState } from '../lib/splitterGuard';

// The window around the content is gone; the content is tested in a plain shell.
function SplitterDialog(props: { fileId: string; modelName: string; onClose?: () => void; areaMode?: boolean; onSaved?: (s: splitter.SavedParts) => void; onShowInCatalog?: (ids: string[]) => void; onGuardChange?: (s: GuardState) => void; controlRef?: React.MutableRefObject<SplitterControl | null> }) {
  return <SplitterWorkspace {...props} shell={({ body, footer }: { body: ReactNode; footer: ReactNode }) => <section aria-label={de.splitTitle}>{body}{footer}</section>} />;
}
import { de } from '../i18n/de';
import * as addons from '../lib/api/addons';
import * as splitter from '../lib/api/splitter';
import { invoke } from '../lib/transport';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../lib/api/addons');
vi.mock('../lib/api/splitter');
vi.mock('../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('../lib/parseModelGeometry', () => ({
  decodeModelGeometry: () => ({
    meshes: [{ position: new Float32Array([0, 0, 0, 20, 0, 0, 20, 10, 40, 0, 10, 40]), normal: null, index: new Uint32Array([0, 1, 2, 0, 2, 3]) }],
    palette: [], plates: [], colorsUnresolved: false, paintSimplified: false,
  }),
}));
// The 3D view is tested through its math; here it only has to receive the planes.
vi.mock('./splitter/SplitPreview', () => ({
  SplitPreview: ({ planes, selected, markers, fitParts }: { planes: { origin: number[]; normal: number[] }[]; selected: number; markers?: unknown[]; fitParts?: unknown[] }) => (
    <div data-testid="preview" data-planes={JSON.stringify(planes)} data-selected={selected} data-markers={JSON.stringify(markers ?? null)} data-fit-parts={fitParts?.length ?? 0} />
  ),
}));

const info: addons.EngineInfo = { engine: 'mf-splitter-engine', version: '0.19.0', protocol: 1, commands: ['ping', 'cut_plane'], geometry: 'splitter-kernel 0.19.0', pingMs: 3 };
const result: splitter.SplitResult = {
  sessionId: 's1', backend: 'splitter-kernel 0.19.0', exact: true, capped: true,
  parts: [
    { index: 0, triangles: 10, volumeMm3: 4000, bboxMin: [0, 0, 20], bboxMax: [20, 10, 40], sides: [1], watertight: true },
    { index: 1, triangles: 12, volumeMm3: 4000, bboxMin: [0, 0, 0], bboxMax: [20, 10, 20], sides: [-1], watertight: true },
  ],
};

function open() {
  const props = { onClose: vi.fn(), onSaved: vi.fn(), onShowInCatalog: vi.fn() };
  render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" {...props} /></LanguageProvider>);
  return props;
}

const taskName = (label: string) => new RegExp(`^${label}`);
/** Starts a task from the tiles, or switches from the task that is open. */
function goTo(label: string) {
  const back = screen.queryByRole('button', { name: de.splitTaskChange });
  if (back) fireEvent.click(back);
  fireEvent.click(screen.getByRole('button', { name: taskName(label) }));
}
const planesOf = () => JSON.parse(screen.getByTestId('preview').dataset.planes!);

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.mocked(addons.getSplitterEngineInfo).mockReset().mockResolvedValue(info);
  vi.mocked(invoke).mockReset().mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(splitter.getSplitGeometry).mockReset().mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(splitter.cutPlane).mockReset();
  vi.mocked(splitter.runSplitOp).mockReset().mockResolvedValue({ sessionId: null, files: [], result: { objects: [] } });
  vi.mocked(splitter.discardSplit).mockReset().mockResolvedValue();
  vi.mocked(splitter.cancelSplit).mockReset().mockResolvedValue();
  vi.mocked(splitter.saveSplitToCatalog).mockReset();
  vi.mocked(splitter.exportSplitParts).mockReset();
});

describe('SplitterWorkspace', () => {
  it('opens with the question what to do, then one plane through the middle of the model', async () => {
    open();
    expect(screen.getByRole('region', { name: de.splitTitle })).toBeInTheDocument();
    await screen.findByTestId('preview');
    expect(invoke).toHaveBeenCalledWith('get_model_geometry', { fileId: '7' });
    expect(screen.getByRole('heading', { name: de.splitTasksTitle })).toBeInTheDocument();
    expect(screen.queryByRole('tablist')).toBeNull();
    expect(planesOf()).toEqual([]);
    expect(screen.getByRole('button', { name: taskName(de.splitToolPlane) })).toHaveTextContent(de.splitTaskPlaneHint);
    const connectors = screen.getByRole('button', { name: taskName(de.splitToolConnectors) });
    expect(connectors).toBeDisabled();
    expect(connectors).toHaveTextContent(de.splitTaskConnectorsLocked);
    expect(screen.queryByRole('button', { name: de.splitRun })).toBeNull();
    goTo(de.splitToolPlane);
    expect(planesOf()).toEqual([{ origin: [10, 5, 20], normal: [0, 0, 1] }]);
    expect(screen.getByText(/20 × 10 × 40 mm/)).toBeInTheDocument();
    expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
    expect(screen.getByRole('button', { name: de.splitCancel })).toBeInTheDocument();
  });

  it('moves, tilts and adds planes, and the preview follows', async () => {
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    const position = await screen.findByLabelText(de.splitPosition);
    fireEvent.change(position, { target: { value: '30' } });
    expect(planesOf()[0].origin).toEqual([10, 5, 30]);
    fireEvent.click(screen.getByLabelText(de.splitAxisX));
    // 75 % of the height becomes 75 % of the width.
    expect(planesOf()[0]).toEqual({ origin: [15, 5, 20], normal: [1, 0, 0] });
    fireEvent.change(screen.getByLabelText(de.splitTilt), { target: { value: '90' } });
    expect((screen.getByLabelText(de.splitTilt) as HTMLInputElement).value).toBe('80');
    fireEvent.click(screen.getByRole('button', { name: de.splitPlaneAdd }));
    expect(planesOf()).toHaveLength(2);
    expect(screen.getByTestId('preview').dataset.selected).toBe('1');
    fireEvent.change(screen.getByLabelText(de.splitPosition), { target: { value: '500' } });
    expect(screen.getByText(de.splitPlaneMisses)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.splitPlaneRemoveLabel.replace('{0}', '2') }));
    expect(planesOf()).toHaveLength(1);
    expect(screen.getByRole('button', { name: de.splitPlaneRemoveLabel.replace('{0}', '1') })).toBeDisabled();
  });

  it('switches tasks through the tiles and explains why connectors are locked without a cut', async () => {
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolColor);
    await screen.findByText(de.splitNoPaint);
    expect(screen.getByRole('heading', { name: de.splitToolColor })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: de.splitTaskChange }));
    expect(screen.getByRole('button', { name: taskName(de.splitToolConnectors) })).toHaveTextContent(de.splitTaskConnectorsLocked);
    goTo(de.splitToolPlane);
    expect(screen.getByRole('heading', { name: de.splitToolPlane })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.splitCancel }));
    expect(screen.getByRole('heading', { name: de.splitTasksTitle })).toBeInTheDocument();
  });

  it('runs the main action with Enter in a field and goes back with Escape', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    const position = await screen.findByLabelText(de.splitPosition);
    fireEvent.keyDown(position, { key: 'Enter' });
    expect(splitter.cutPlane).toHaveBeenCalledOnce();
    await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.getByRole('heading', { name: de.splitTasksTitle })).toBeInTheDocument();
  });

  it('cuts with progress, then the result replaces the tabs and parts are saved to the catalog', async () => {
    let finish!: (r: splitter.SplitResult) => void;
    let report!: (p: splitter.SplitProgress) => void;
    vi.mocked(splitter.cutPlane).mockImplementation((_f, _p, _c, onProgress) => { report = onProgress; return new Promise(r => { finish = r; }); });
    const props = open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    expect(splitter.cutPlane).toHaveBeenCalledWith('7', [{ origin: [10, 5, 20], normal: [0, 0, 1] }], true, expect.any(Function));
    act(() => report({ stage: 'cut', done: 1, total: 4 }));
    expect(screen.getByText(new RegExp(de.splitStageCut))).toHaveTextContent('25 %');
    expect(screen.getByRole('button', { name: de.splitterClose })).toBeDisabled();
    await act(async () => finish(result));
    expect(screen.queryByRole('heading', { name: de.splitTasksTitle })).toBeNull();
    expect(screen.getByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') })).toBeInTheDocument();
    const boxes = screen.getAllByRole('checkbox', { name: /Teil/ });
    expect(boxes.map(b => (b as HTMLInputElement).checked)).toEqual([true, true]);
    fireEvent.click(boxes[1]);
    expect(screen.getByRole('checkbox', { name: de.splitLinkOriginal })).toBeChecked();
    fireEvent.change(screen.getByLabelText(de.splitCatalogName), { target: { value: 'Turm oben' } });
    const saved: splitter.SavedParts = { folder: '/k', fileNames: ['Turm oben_Teil01.3mf'], fileIds: ['9'], bundleId: '3', imported: { imported: [], duplicateCount: 0, pendingArchives: [], skipped: [] } };
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue(saved);
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('s1', [0], '3mf', true, 'Turm oben');
    expect(await screen.findByText(de.splitSavedCatalogBundle.replace('{0}', '1'))).toBeInTheDocument();
    expect(props.onSaved).toHaveBeenCalledWith(saved);
    // The result stays saved: "Show in catalog" hands over the new files.
    expect(screen.getByRole('button', { name: de.splitShowInCatalog })).toBeInTheDocument();
  });

  it('names the engine reason of a failed cut and offers to try again', async () => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'splitterFailed', expected: true, params: ['splitterErrNothingToCut'] });
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(de.splitFailedTitle);
    expect(alert).toHaveTextContent(de.splitterErrNothingToCut);
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
  });

  it('offers a model check after a failed cut and runs it', async () => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'splitterFailed', expected: true, params: ['splitterErrGeometryFailed'] });
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    const alert = await screen.findByRole('alert');
    const check = within(alert).getByRole('button', { name: de.splitCheckModel });
    fireEvent.click(check);
    await waitFor(() => expect(splitter.runSplitOp).toHaveBeenCalledWith('7', 'check_mesh', {}, expect.any(Function)));
  });

  it('returns to the settings after a cancel, without an error', async () => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'cancelled', expected: true });
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await waitFor(() => expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled());
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('exports in the chosen format and deletes the unsaved result on close', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    vi.mocked(splitter.exportSplitParts).mockResolvedValue({ folder: '/out', fileNames: ['a', 'b'], fileIds: [], bundleId: null, imported: null });
    const props = open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
    fireEvent.click(screen.getByRole('radio', { name: 'STL' }));
    fireEvent.click(screen.getByRole('button', { name: de.splitExport }));
    expect(splitter.exportSplitParts).toHaveBeenCalledWith('s1', [0, 1], 'stl', '');
    expect(await screen.findByText(de.splitSavedExport.replace('{0}', '2').replace('{1}', '/out'))).toBeInTheDocument();
    expect(props.onSaved).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
  });

  it('offers retry without an add-on installation prompt when the engine is unavailable', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockRejectedValue({ message: 'addonNotInstalled', expected: true });
    open();
    expect(await screen.findByText(de.splitEngineUnavailable)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.splitterGoToAddons })).toBeNull();
    expect(screen.getByRole('button', { name: de.splitterRetry })).toBeEnabled();
  });

  it('says so when the engine cannot cut yet', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: ['ping'] });
    open();
    expect(await screen.findByText(de.splitNoCutCommand)).toBeInTheDocument();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  });
});

it('saves generic output by files index and retains the cut for the connector fallback', async () => {
  vi.mocked(splitter.cutPlane).mockResolvedValue(result);
  const p = open();
  await screen.findByTestId('preview');
  goTo(de.splitToolPlane);
  fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
  // From the result picture, connectors are one click away.
  fireEvent.click(screen.getByRole('button', { name: de.splitResultAddConnectors }));
  expect(screen.getByText(de.splitCapsMissing)).toBeInTheDocument();
  expect(screen.queryByText(de.splitFirstCut)).toBeNull();
  expect(splitter.discardSplit).not.toHaveBeenCalled();
  // A mesh edit uses the same result panel and save/export paths.
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: null, files: [], result: { objects: [{ objectId: 1, report: { holes: [], open_edges: { count: 0 }, parts: [{}], self_intersections: { count: 0 }, watertight: true } }] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  await screen.findByText(de.splitHoles);
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'edited', files: ['z.3mf', 'a.3mf'], result: { files: ['a.3mf', 'z.3mf'], objects: [] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitRepair }));
  await screen.findByRole('checkbox', { name: /z\.3mf/ });
  fireEvent.click(screen.getByRole('checkbox', { name: /z\.3mf/ }));
  vi.mocked(splitter.exportSplitParts).mockResolvedValue(null);
  fireEvent.click(screen.getByRole('button', { name: de.splitExport }));
  expect(splitter.exportSplitParts).toHaveBeenCalledWith('edited', [1], '3mf', '');
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitSaveToCatalog })).toBeEnabled());
  vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['a.3mf'], fileIds: ['8'], bundleId: 'b', imported: null });
  fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
  expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('edited', [1], '3mf', true, '');
  await waitFor(() => expect(p.onSaved).toHaveBeenCalled());
});

it('shows the planned connector positions on the cut parts before anything is calculated', async () => {
  const { source } = await import('./splitter/testSupport');
  vi.mocked(splitter.cutPlane).mockResolvedValue({ ...result, parts: result.parts.map((part, index) => ({ ...part, ...source.connectorParts[index] })) });
  vi.mocked(splitter.runSplitOp).mockResolvedValue({ sessionId: null, files: [], result: { pairs: [{ capA: 'cap-a', capB: 'cap-b', points: [[5, 5, 20]], normal: [0, 0, 1] }] } });
  open();
  await screen.findByTestId('preview');
  goTo(de.splitToolPlane);
  fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
  fireEvent.click(screen.getByRole('button', { name: de.splitResultAddConnectors }));
  expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
  await waitFor(() => expect(JSON.parse(screen.getByTestId('preview').dataset.markers!)).toEqual([{ point: [5, 5, 20], normal: [0, 0, 1], radiusMm: 1.5 }]));
  expect(splitter.runSplitOp).toHaveBeenCalledWith('7', 'plan_connectors', expect.objectContaining({ pairs: [{ capA: 'cap-a', capB: 'cap-b' }] }), expect.any(Function));
  // Leaving the step takes the markers away again.
  fireEvent.click(screen.getByRole('button', { name: de.splitTaskChange }));
  await waitFor(() => expect(screen.getByTestId('preview').dataset.markers).toBe('null'));
});

it('shows a fit plan on the model and opens the connectors after fitting', async () => {
  const { fit, source } = await import('./splitter/testSupport');
  vi.mocked(invoke).mockImplementation(((command: string) => command === 'list_printers'
    ? Promise.resolve([{ id: '91', name: 'Box', bedShape: 'rect', bedXMm: 200, bedYMm: 200, bedZMm: 200, keepOuts: [] }])
    : Promise.resolve(new ArrayBuffer(0))) as unknown as typeof invoke);
  const placement = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
  vi.mocked(splitter.runSplitOp).mockImplementation(((_: string, op: string) => Promise.resolve(op === 'plan_fit'
    ? { sessionId: null, files: [], result: fit }
    : op === 'fit_to_printer'
      ? { sessionId: 'fit', files: source.files, result: { ...fit, files: source.connectorParts.map(part => ({ ...part, placement, caps: part.caps.map(cap => ({ ...cap, label: 'A12' })) })) } }
      : { sessionId: null, files: [], result: { pairs: [] } })) as unknown as typeof splitter.runSplitOp);
  open();
  await screen.findByTestId('preview');
  goTo(de.splitToolFit);
  await screen.findByText('Box', { selector: 'option' });
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  await waitFor(() => expect(screen.getByTestId('preview').dataset.fitParts).toBe('2'));
  expect(planesOf()).toEqual([{ origin: [0, 0, 1], normal: [0, 0, 1] }]);
  const runs = screen.getAllByRole('button', { name: de.splitRun });
  fireEvent.click(runs[runs.length - 1]);
  await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
  fireEvent.click(screen.getByRole('button', { name: de.splitResultAddConnectors }));
  expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
  expect(screen.getByText(de.splitConnAfterFitBed)).toBeInTheDocument();
  // The connectors are planned on the fit plan's parts in the model.
  expect(screen.getByTestId('preview').dataset.fitParts).toBe('2');
});

it('locks the other tools while a header mesh check is running', async () => {
  let resolve!: (r: splitter.SplitOpResponse<splitter.CheckMeshResult>) => void;
  vi.mocked(splitter.runSplitOp).mockImplementation(() => new Promise(r => { resolve = r; }));
  open();
  await screen.findByTestId('preview');
  goTo(de.splitToolPlane);
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitPosition)).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitTaskChange })).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitterClose })).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitCancelRun })).toBeEnabled();
  await act(async () => resolve({ sessionId: null, files: [], result: { objects: [] } }));
  expect(screen.getByRole('button', { name: de.splitterClose })).toBeEnabled();
});

it('retains every tool’s settings across tabs and results, and restores the cut after connectors', async () => {
  const { analyzed, fit, source } = await import('./splitter/testSupport');
  const cut = { ...result, parts: result.parts.map((part, index) => ({ ...part, ...source.connectorParts[index] })) };
  vi.mocked(splitter.cutPlane).mockResolvedValue(cut);
  const view = render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" onClose={vi.fn()} /></LanguageProvider>);
  await screen.findByTestId('preview');
  goTo(de.splitToolPlane);
  fireEvent.change(await screen.findByLabelText(de.splitPosition), { target: { value: '27' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed });
  goTo(de.splitToolColor);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.change(screen.getByLabelText(de.splitInlayDepth), { target: { value: '1.7' } });
  fireEvent.change(screen.getByLabelText(de.splitColorSelection), { target: { value: '2' } });
  fireEvent.click(screen.getByLabelText(de.splitMergeInverted));
  vi.mocked(invoke).mockResolvedValueOnce([{ id: 'printer', name: 'Test printer', bedXMm: 200, bedYMm: 200, bedZMm: 200 }]);
  goTo(de.splitToolFit);
  await screen.findByText('Test printer');
  fireEvent.change(screen.getByLabelText(de.splitFitMargin), { target: { value: '6' } });
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'fit-session', files: ['fit.3mf'], fileInfo: [{ file: 'fit.3mf', triangles: 456, sizeMm: [12, 13, 14] }], result: fit });
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  expect(await screen.findByRole('checkbox', { name: /fit.3mf/ })).toHaveAccessibleName(/12 × 13 × 14 mm.*456/);
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  expect(screen.getByRole('heading', { name: de.splitToolFit })).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitFitMargin)).toHaveValue(6);
  expect(screen.getByLabelText(de.splitFitOrientation)).toHaveValue('fixed');
  goTo(de.splitToolPlane);
  expect(screen.getByLabelText(de.splitPosition)).toHaveValue(27);
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  goTo(de.splitToolConnectors);
  fireEvent.click(screen.getByLabelText(de.splitConnSizeCustom));
  fireEvent.change(screen.getByLabelText(de.splitConnSize), { target: { value: '3.5' } });
  fireEvent.change(screen.getByLabelText(de.splitConnAxialClearance), { target: { value: '0.45' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'connectors-session', files: ['connected.3mf'], fileInfo: [{ file: 'connected.3mf', triangles: 789, sizeMm: [15, 16, 17] }], result: { parts: [] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  expect(await screen.findByText(de.splitWithConnectors)).toBeVisible();
  expect(screen.getByRole('checkbox', { name: /connected.3mf/ })).toHaveAccessibleName(/15 × 16 × 17 mm.*789/);
  expect(splitter.discardSplit).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToCut }));
  expect(screen.queryByText(de.splitWithConnectors)).toBeNull();
  expect(screen.getAllByRole('checkbox', { name: /Teil/ })).toHaveLength(2);
  expect(screen.queryByRole('checkbox', { name: /connected.3mf/ })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitConnSize)).toHaveValue(3.5);
  expect(screen.getByLabelText(de.splitConnAxialClearance)).toHaveValue(0.45);
  goTo(de.splitToolColor);
  expect(screen.getByLabelText(de.splitInlayDepth)).toHaveValue(1.7);
  expect(screen.getByLabelText(de.splitColorSelection)).toHaveValue('2');
  expect(screen.getByLabelText(de.splitMergeInverted)).not.toBeChecked();
  view.unmount();
  expect(splitter.discardSplit).toHaveBeenCalledWith('s1');
  expect(splitter.discardSplit).toHaveBeenCalledWith('connectors-session');
  expect(splitter.discardSplit).toHaveBeenCalledWith('fit-session');
});

it('in the splitter area a failing engine start shows the message with retry, greys out the tools and offers no add-on link', async () => {
  vi.mocked(addons.getSplitterEngineInfo).mockReset().mockRejectedValueOnce({ message: 'engineStartFailed' }).mockResolvedValue(info);
  render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" areaMode /></LanguageProvider>);
  expect(await screen.findByText(de.splitterAreaUnavailableTitle)).toBeInTheDocument();
  expect(screen.getByText(de.splitterAreaUnavailableText)).toBeInTheDocument();
  for (const tile of within(screen.getByRole('list', { name: de.splitToolsLabel })).getAllByRole('button')) expect(tile).toBeDisabled();
  expect(screen.queryByText(de.splitterGoToAddons)).toBeNull();
  expect(screen.queryByRole('button', { name: de.splitterClose })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await waitFor(() => expect(screen.queryByText(de.splitterAreaUnavailableTitle)).toBeNull());
  await waitFor(() => expect(screen.getByRole('button', { name: taskName(de.splitToolPlane) })).toBeEnabled());
  goTo(de.splitToolPlane);
  expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
});


describe('guard and control for the surrounding area', () => {
  it('reports an unsaved result and a running calculation, and saves on request', async () => {
    let finish!: (r: splitter.SplitResult) => void;
    vi.mocked(splitter.cutPlane).mockImplementation(() => new Promise(r => { finish = r; }));
    const onGuardChange = vi.fn();
    const controlRef = { current: null as SplitterControl | null };
    render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" areaMode onGuardChange={onGuardChange} controlRef={controlRef} /></LanguageProvider>);
    await screen.findByTestId('preview');
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: false, unsaved: false });
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: true, unsaved: false });
    await act(async () => finish(result));
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: false, unsaved: true });
    const saved: splitter.SavedParts = { folder: '/k', fileNames: ['a'], fileIds: ['9'], bundleId: null, imported: null };
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue(saved);
    let ok = false;
    await act(async () => { ok = await controlRef.current!.save(); });
    expect(ok).toBe(true);
    expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('s1', [0, 1], '3mf', true, '');
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: false, unsaved: false });
  });

  it('cancels a running calculation when it is closed', async () => {
    vi.mocked(splitter.cutPlane).mockImplementation(() => new Promise(() => {}));
    const view = render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" areaMode /></LanguageProvider>);
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    view.unmount();
    expect(splitter.cancelSplit).toHaveBeenCalled();
  });

  it('hands the new catalog files over for "Show in catalog"', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    const onShowInCatalog = vi.fn();
    render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" areaMode onShowInCatalog={onShowInCatalog} /></LanguageProvider>);
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['a', 'b'], fileIds: ['9', '10'], bundleId: null, imported: null });
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    fireEvent.click(await screen.findByRole('button', { name: de.splitShowInCatalog }));
    expect(onShowInCatalog).toHaveBeenCalledWith(['9', '10']);
  });
});
