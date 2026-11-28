import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import type { ReactNode } from 'react';
import { SplitterWorkspace } from './SplitterWorkspace';

// The window around the content is gone; the content is tested in a plain shell.
function SplitterDialog(props: { fileId: string; modelName: string; onClose?: () => void; areaMode?: boolean; onSaved?: (s: splitter.SavedParts) => void }) {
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
  SplitPreview: ({ planes, selected }: { planes: { origin: number[]; normal: number[] }[]; selected: number }) => (
    <div data-testid="preview" data-planes={JSON.stringify(planes)} data-selected={selected} />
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
  const props = { onClose: vi.fn(), onSaved: vi.fn() };
  render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" {...props} /></LanguageProvider>);
  return props;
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
  it('opens with one plane through the middle of the model and the plane tool selected', async () => {
    open();
    expect(screen.getByRole('region', { name: de.splitTitle })).toBeInTheDocument();
    await screen.findByTestId('preview');
    expect(invoke).toHaveBeenCalledWith('get_model_geometry', { fileId: '7' });
    expect(planesOf()).toEqual([{ origin: [10, 5, 20], normal: [0, 0, 1] }]);
    expect(screen.getByText(/20 × 10 × 40 mm/)).toBeInTheDocument();
    const tabs = screen.getAllByRole('tab');
    expect(tabs.map(t => t.textContent)).toEqual([`1${de.splitToolPlane}`, `2${de.splitToolColor}`, `3${de.splitToolFit}`, `4${de.splitToolConnectors}`]);
    expect(tabs[0]).toHaveAttribute('aria-selected', 'true');
    expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
  });

  it('moves, tilts and adds planes, and the preview follows', async () => {
    open();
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

  it('switches tools with the arrow keys and explains connectors without a cut', async () => {
    open();
    await screen.findByTestId('preview');
    const [plane] = screen.getAllByRole('tab');
    plane.focus();
    fireEvent.keyDown(plane, { key: 'ArrowRight' });
    const color = screen.getByRole('tab', { name: new RegExp(de.splitToolColor) });
    expect(color).toHaveAttribute('aria-selected', 'true');
    expect(color).toHaveFocus();
    await screen.findByText(de.splitNoPaint);
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    fireEvent.keyDown(color, { key: 'End' });
    expect(screen.getByRole('tab', { name: new RegExp(de.splitToolConnectors) })).toHaveFocus();
    expect(screen.getByText(de.splitFirstCut)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.splitToolPlane }));
    expect(screen.getAllByRole('tab')[0]).toHaveAttribute('aria-selected', 'true');
  });

  it('cuts with progress, then the result replaces the tabs and parts are saved to the catalog', async () => {
    let finish!: (r: splitter.SplitResult) => void;
    let report!: (p: splitter.SplitProgress) => void;
    vi.mocked(splitter.cutPlane).mockImplementation((_f, _p, _c, onProgress) => { report = onProgress; return new Promise(r => { finish = r; }); });
    const props = open();
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    expect(splitter.cutPlane).toHaveBeenCalledWith('7', [{ origin: [10, 5, 20], normal: [0, 0, 1] }], true, expect.any(Function));
    act(() => report({ stage: 'cut', done: 1, total: 4 }));
    expect(screen.getByText(new RegExp(de.splitStageCut))).toHaveTextContent('25 %');
    expect(screen.getByRole('button', { name: de.splitterClose })).toBeDisabled();
    await act(async () => finish(result));
    expect(screen.queryByRole('tablist')).toBeNull();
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
  });

  it('names the engine reason of a failed cut and offers to try again', async () => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'splitterFailed', expected: true, params: ['splitterErrNothingToCut'] });
    open();
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(de.splitFailedTitle);
    expect(alert).toHaveTextContent(de.splitterErrNothingToCut);
    expect(screen.getByRole('tablist')).toBeInTheDocument();
  });

  it('returns to the settings after a cancel, without an error', async () => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'cancelled', expected: true });
    open();
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await waitFor(() => expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled());
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('exports in the chosen format and deletes the unsaved result on close', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    vi.mocked(splitter.exportSplitParts).mockResolvedValue({ folder: '/out', fileNames: ['a', 'b'], fileIds: [], bundleId: null, imported: null });
    const props = open();
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
    fireEvent.click(screen.getByRole('radio', { name: 'STL' }));
    fireEvent.click(screen.getByRole('button', { name: de.splitExport }));
    expect(splitter.exportSplitParts).toHaveBeenCalledWith('s1', [0, 1], 'stl', '');
    expect(await screen.findByText(de.splitSavedExport.replace('{0}', '2').replace('{1}', '/out'))).toBeInTheDocument();
    expect(props.onSaved).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
    expect(screen.getByRole('tablist')).toBeInTheDocument();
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
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  });
});

it('saves generic output by files index and retains the cut for the connector fallback', async () => {
  vi.mocked(splitter.cutPlane).mockResolvedValue(result);
  const p = open();
  fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  fireEvent.click(screen.getByRole('tab', { name: /Verbinder/ }));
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
  expect(screen.queryByRole('tablist')).toBeNull();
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

it('locks the other tools while a header mesh check is running', async () => {
  let resolve!: (r: splitter.SplitOpResponse<splitter.CheckMeshResult>) => void;
  vi.mocked(splitter.runSplitOp).mockImplementation(() => new Promise(r => { resolve = r; }));
  open();
  await screen.findByTestId('preview');
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitPosition)).toBeDisabled();
  expect(screen.getByRole('tab', { name: /Nach Farbe/ })).toBeDisabled();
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
  fireEvent.change(await screen.findByLabelText(de.splitPosition), { target: { value: '27' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed });
  fireEvent.click(screen.getByRole('tab', { name: new RegExp(de.splitToolColor) }));
  await screen.findByText(de.splitRatingYellow);
  fireEvent.change(screen.getByLabelText(de.splitInlayDepth), { target: { value: '1.7' } });
  fireEvent.change(screen.getByLabelText(de.splitColorSelection), { target: { value: '2' } });
  fireEvent.click(screen.getByLabelText(de.splitMergeInverted));
  vi.mocked(invoke).mockResolvedValueOnce([{ id: 'printer', name: 'Test printer', bedXMm: 200, bedYMm: 200, bedZMm: 200 }]);
  fireEvent.click(screen.getByRole('tab', { name: new RegExp(de.splitToolFit) }));
  await screen.findByText('Test printer');
  fireEvent.change(screen.getByLabelText(de.splitFitMargin), { target: { value: '6' } });
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'fit-session', files: ['fit.3mf'], fileInfo: [{ file: 'fit.3mf', triangles: 456, sizeMm: [12, 13, 14] }], result: fit });
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  expect(await screen.findByRole('checkbox', { name: /fit.3mf/ })).toHaveAccessibleName(/12 × 13 × 14 mm.*456/);
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  expect(screen.getByRole('tab', { name: new RegExp(de.splitToolFit) })).toHaveAttribute('aria-selected', 'true');
  expect(screen.getByLabelText(de.splitFitMargin)).toHaveValue(6);
  expect(screen.getByLabelText(de.splitFitOrientation)).toHaveValue('fixed');
  fireEvent.click(screen.getByRole('tab', { name: new RegExp(de.splitToolPlane) }));
  expect(screen.getByLabelText(de.splitPosition)).toHaveValue(27);
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: de.splitResultTitle.replace('{0}', '2') });
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  fireEvent.click(screen.getByRole('tab', { name: new RegExp(de.splitToolConnectors) }));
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
  expect(screen.getByRole('tab', { name: new RegExp(de.splitToolConnectors) })).toHaveAttribute('aria-selected', 'true');
  expect(screen.getByLabelText(de.splitConnSize)).toHaveValue(3.5);
  expect(screen.getByLabelText(de.splitConnAxialClearance)).toHaveValue(0.45);
  fireEvent.click(screen.getByRole('tab', { name: new RegExp(de.splitToolColor) }));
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
  for (const tab of screen.getAllByRole('tab')) expect(tab).toBeDisabled();
  expect(screen.queryByText(de.splitterGoToAddons)).toBeNull();
  expect(screen.queryByRole('button', { name: de.splitterClose })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await waitFor(() => expect(screen.queryByText(de.splitterAreaUnavailableTitle)).toBeNull());
  expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
});
