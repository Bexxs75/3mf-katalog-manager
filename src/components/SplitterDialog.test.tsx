import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { SplitterDialog } from './SplitterDialog';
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
  const props = { onClose: vi.fn(), onOpenAddons: vi.fn(), onSaved: vi.fn() };
  render(<LanguageProvider><SplitterDialog fileId="7" modelName="Turm.3mf" {...props} /></LanguageProvider>);
  return props;
}

const planesOf = () => JSON.parse(screen.getByTestId('preview').dataset.planes!);

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.mocked(addons.getSplitterEngineInfo).mockReset().mockResolvedValue(info);
  vi.mocked(invoke).mockReset().mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(splitter.cutPlane).mockReset();
  vi.mocked(splitter.discardSplit).mockReset().mockResolvedValue();
  vi.mocked(splitter.cancelSplit).mockReset().mockResolvedValue();
  vi.mocked(splitter.saveSplitToCatalog).mockReset();
  vi.mocked(splitter.exportSplitParts).mockReset();
});

describe('SplitterDialog', () => {
  it('opens with one plane through the middle of the model and the plane tool selected', async () => {
    open();
    expect(screen.getByRole('dialog', { name: de.splitTitle })).toHaveAttribute('aria-modal', 'true');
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

  it('switches tools with the arrow keys; the later tools cannot run yet', async () => {
    open();
    await screen.findByTestId('preview');
    const [plane] = screen.getAllByRole('tab');
    plane.focus();
    fireEvent.keyDown(plane, { key: 'ArrowRight' });
    const color = screen.getByRole('tab', { name: new RegExp(de.splitToolColor) });
    expect(color).toHaveAttribute('aria-selected', 'true');
    expect(color).toHaveFocus();
    expect(screen.getByRole('tabpanel')).toHaveTextContent(de.splitToolLater);
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    fireEvent.keyDown(color, { key: 'End' });
    expect(screen.getByRole('tab', { name: new RegExp(de.splitToolConnectors) })).toHaveFocus();
    expect(screen.getByLabelText(de.splitConnClearance)).toHaveValue(0.2);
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

  it('points to the add-ons when the splitter is not installed', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockRejectedValue({ message: 'addonNotInstalled', expected: true });
    const props = open();
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText(de.splitNotInstalledTitle)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.splitterGoToAddons }));
    expect(props.onOpenAddons).toHaveBeenCalled();
  });

  it('says so when the engine cannot cut yet', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: ['ping'] });
    open();
    expect(await screen.findByText(de.splitNoCutCommand)).toBeInTheDocument();
    await screen.findByTestId('preview');
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  });
});
