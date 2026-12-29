import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { LOAD_TIMEOUT_MS, SLOW_LOAD_MS, SplitterWorkspace } from './SplitterWorkspace';
import type { SplitterControl } from '../lib/splitterGuard';
import { de } from '../i18n/de';
import { formatCount } from '../i18n/types';
import * as addons from '../lib/api/addons';
import * as splitter from '../lib/api/splitter';
import { invoke } from '../lib/transport';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../lib/api/addons');
vi.mock('../lib/api/splitter');
vi.mock('../lib/transport', () => ({ invoke: vi.fn() }));
// What the backend says about simplifying the view (the header fields), per test.
const decoded = vi.hoisted(() => ({ extra: {} as { sourceTriangles?: number; simplified?: boolean; meshes?: unknown[] } }));
vi.mock('../lib/parseModelGeometry', () => ({
  decodeModelGeometry: () => ({
    meshes: [{ position: new Float32Array([0, 0, 0, 20, 0, 0, 20, 10, 40, 0, 10, 40]), normal: null, index: new Uint32Array([0, 1, 2, 0, 2, 3]) }],
    palette: [], plates: [], colorsUnresolved: false, paintSimplified: false, simplified: false, ...decoded.extra,
  }),
}));
// What the 3D view would capture of itself; a test sets it, `null` is a view without WebGL.
const capture = vi.hoisted(() => ({ current: null as null | (() => Promise<string | null>) }));
// The 3D view is tested through its math; here it only has to receive the planes.
vi.mock('./splitter/SplitPreview', () => ({
  SplitPreview: ({ planes, selected, markers, fitParts, only, onOnly, figures, captureRef }: { captureRef?: { current: (() => Promise<string | null>) | null }; planes: { origin: number[]; normal: number[] }[]; selected: number; markers?: unknown[]; fitParts?: unknown[]; only?: string | null; onOnly?: (v: 'a' | 'b' | null) => void;
    figures?: { ofMesh: (number | null)[]; chosen: Set<number> | null; hovered: number | null; onPick?: (id: number, add: boolean) => void } }) => {
    if (captureRef) captureRef.current = capture.current ? () => capture.current!() : null;
    return (
    <div data-testid="preview" data-planes={JSON.stringify(planes)} data-selected={selected} data-markers={JSON.stringify(markers ?? null)} data-fit-parts={fitParts?.length ?? 0} data-only={String(only ?? null)}
      data-figures={figures ? JSON.stringify({ ofMesh: figures.ofMesh, chosen: figures.chosen && [...figures.chosen], hovered: figures.hovered }) : 'none'}>
      {onOnly && <button type="button" onClick={() => onOnly('b')}>only-b</button>}
      {figures?.onPick && <button type="button" onClick={() => figures.onPick!(4, false)}>pick-4</button>}
    </div>
    );
  },
}));

const info: addons.EngineInfo = { engine: 'mf-splitter-engine', version: '0.19.0', protocol: 1, commands: ['ping', 'cut_plane'], geometry: 'splitter-kernel 0.19.0', pingMs: 3 };
const result: splitter.SplitResult = {
  sessionId: 's1', backend: 'splitter-kernel 0.19.0', exact: true, capped: true,
  parts: [
    { index: 0, triangles: 10, volumeMm3: 4000, bboxMin: [0, 0, 20], bboxMax: [20, 10, 40], sides: [1], watertight: true },
    { index: 1, triangles: 12, volumeMm3: 4000, bboxMin: [0, 0, 0], bboxMax: [20, 10, 20], sides: [-1], watertight: true },
  ],
};

function open(extra: { onOpenInSlicer?: (fileIds: string[]) => void } = {}) {
  const props = { onChangeModel: vi.fn(), onSaved: vi.fn(), onShowInCatalog: vi.fn(), ...extra };
  render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" {...props} /></LanguageProvider>);
  return props;
}

const tile = (label: string) => within(screen.getByRole('list', { name: de.splitToolsLabel })).getByRole('button', { name: label });
/** Picks a tool from the tile row, which is always there. */
function goTo(label: string) {
  fireEvent.click(tile(label));
}
/** The save dialog's answer: names from the typed name, nothing taken, the original's folder. */
function planFor(name: string, files = 2): splitter.SavePlan {
  return { folder: '/models', defaultFolder: '/models', originalFile: 'Turm.3mf', fileNames: files === 1 ? [`${name}.3mf`] : [`${name}_Teil01.3mf`, `${name}_Teil02.3mf`], taken: [], suggestion: null, hitsOriginal: false, existingBundle: null };
}
/** Waits for the "save as new file" dialog and confirms it with its button. */
async function confirmSave(label: string) {
  const dialog = await screen.findByRole('dialog');
  await waitFor(() => expect(within(dialog).getByRole('button', { name: label })).toBeEnabled());
  fireEvent.click(within(dialog).getByRole('button', { name: label }));
}
const planesOf = () => JSON.parse(screen.getByTestId('preview').dataset.planes!);

/** The handler the workspace registered for the app's request for a picture of the 3D view. */
let askForPicture: ((request: { requestId: string; fileId: string }) => void) | null = null;

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  capture.current = null;
  askForPicture = null;
  vi.mocked(splitter.onAiPreviewRequest).mockReset().mockImplementation(async handler => { askForPicture = handler; return () => { askForPicture = null; }; });
  vi.mocked(splitter.replyAiPreview).mockReset().mockResolvedValue();
  vi.mocked(addons.getSplitterEngineInfo).mockReset().mockResolvedValue(info);
  vi.mocked(invoke).mockReset().mockResolvedValue(new ArrayBuffer(8));
  decoded.extra = {};
  vi.mocked(splitter.getSplitterModelGeometry).mockReset().mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(splitter.getSplitterMemoryAvailable).mockReset().mockResolvedValue(null);
  vi.mocked(splitter.getSplitGeometry).mockReset().mockResolvedValue(new ArrayBuffer(8));
  vi.mocked(splitter.cutPlane).mockReset();
  vi.mocked(splitter.runSplitOp).mockReset().mockResolvedValue({ sessionId: null, files: [], result: { objects: [] } });
  vi.mocked(splitter.discardSplit).mockReset().mockResolvedValue();
  vi.mocked(splitter.keepSplitSessions).mockReset().mockResolvedValue();
  vi.mocked(splitter.cancelSplit).mockReset().mockResolvedValue();
  vi.mocked(splitter.saveSplitToCatalog).mockReset();
  vi.mocked(splitter.exportSplitParts).mockReset();
  vi.mocked(splitter.planSplitSave).mockReset().mockImplementation((_s, indices, _f, name) => Promise.resolve(planFor(name, indices.length)));
});

describe('SplitterWorkspace', () => {
  it('workspace_answers_preview_request_with_null_when_webgl_unavailable', async () => {
    open();
    await screen.findByTestId('preview');
    await waitFor(() => expect(askForPicture).not.toBeNull());
    askForPicture!({ requestId: 'r1', fileId: '7' });
    await waitFor(() => expect(splitter.replyAiPreview).toHaveBeenCalledWith('r1', null));
    expect(splitter.replyAiPreview).toHaveBeenCalledTimes(1);
  });

  it('answers a request for the picture with the 3D view\'s capture, once and only for the model it shows', async () => {
    capture.current = vi.fn(async () => 'QUJD');
    open();
    await screen.findByTestId('preview');
    await waitFor(() => expect(askForPicture).not.toBeNull());
    askForPicture!({ requestId: 'r1', fileId: '7' });
    await waitFor(() => expect(splitter.replyAiPreview).toHaveBeenCalledWith('r1', 'QUJD'));
    // Another model than the one shown: no picture, whatever the view could capture.
    askForPicture!({ requestId: 'r2', fileId: '8' });
    await waitFor(() => expect(splitter.replyAiPreview).toHaveBeenCalledWith('r2', null));
    expect(capture.current).toHaveBeenCalledTimes(1);
    // A capture that fails is the same as none.
    capture.current = vi.fn(async () => { throw new Error('lost context'); });
    askForPicture!({ requestId: 'r3', fileId: '7' });
    await waitFor(() => expect(splitter.replyAiPreview).toHaveBeenCalledWith('r3', null));
  });

  it('gives no picture while the window is hidden or minimised, whatever the view could capture', async () => {
    capture.current = vi.fn(async () => 'QUJD');
    open();
    await screen.findByTestId('preview');
    await waitFor(() => expect(askForPicture).not.toBeNull());
    // Hidden: the page says so.
    const hidden = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    askForPicture!({ requestId: 'r1', fileId: '7' });
    await waitFor(() => expect(splitter.replyAiPreview).toHaveBeenCalledWith('r1', null));
    hidden.mockRestore();
    // Minimised without the page knowing: no frame is drawn.
    const frame = vi.spyOn(window, 'requestAnimationFrame').mockImplementation(() => 0);
    vi.useFakeTimers({ shouldAdvanceTime: true });
    askForPicture!({ requestId: 'r2', fileId: '7' });
    await vi.advanceTimersByTimeAsync(1000);
    vi.useRealTimers();
    await waitFor(() => expect(splitter.replyAiPreview).toHaveBeenCalledWith('r2', null));
    frame.mockRestore();
    expect(capture.current).not.toHaveBeenCalled();
  });

  it('stops listening for picture requests when the window closes', async () => {
    const view = render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" onChangeModel={vi.fn()} onSaved={vi.fn()} onShowInCatalog={vi.fn()} /></LanguageProvider>);
    await screen.findByTestId('preview');
    await waitFor(() => expect(askForPicture).not.toBeNull());
    view.unmount();
    await waitFor(() => expect(askForPicture).toBeNull());
  });

  it('opens with the straight cut ready, every tool as a tile and connectors locked with the reason', async () => {
    const props = open();
    await screen.findByTestId('preview');
    expect(splitter.getSplitterModelGeometry).toHaveBeenCalledWith('7');
    expect(screen.queryByRole('note')).toBeNull();
    expect(within(screen.getByRole('list', { name: de.splitToolsLabel })).getAllByRole('button').map(b => b.textContent))
      .toEqual([de.splitToolPlane, de.splitToolColor, de.splitToolPaint, de.splitToolFit, de.splitToolConnectors, de.splitToolCheck]);
    // An engine without `paint_apply` keeps the paint tile locked and says why.
    await waitFor(() => expect(tile(de.splitToolPaint)).toHaveAttribute('aria-disabled', 'true'));
    expect(tile(de.splitToolPaint)).toHaveAccessibleDescription(de.splitPaintNeedsEngine);
    expect(tile(de.splitToolPlane)).toHaveAttribute('aria-pressed', 'true');
    expect(tile(de.splitToolPlane)).toHaveAccessibleDescription(de.splitTaskPlaneHint);
    await waitFor(() => expect(planesOf()).toEqual([{ origin: [10, 5, 20], normal: [0, 0, 1] }]));
    const model = screen.getByRole('region', { name: de.splitModelChip });
    expect(model).toHaveTextContent('Turm.3mf');
    expect(model).toHaveTextContent('20 × 10 × 40 mm');
    fireEvent.click(within(model).getByRole('button', { name: de.splitModelChange }));
    expect(props.onChangeModel).toHaveBeenCalledOnce();
    const connectors = tile(de.splitToolConnectors);
    expect(connectors).toHaveAttribute('aria-disabled', 'true');
    expect(connectors).toHaveAccessibleDescription(de.splitTaskConnectorsLocked);
    fireEvent.click(connectors);
    expect(screen.getByRole('heading', { name: de.splitToolPlane })).toBeInTheDocument();
    expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
    expect(screen.getByText(de.splitHintPlane)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.splitCancel })).toBeNull();
  });

  it('"Where to split?" measures with the first sized printer, takes the suggestion over into the straight cut', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, features: ['cut_region'], commands: ['ping', 'cut_plane', 'describe_model'] });
    vi.mocked(invoke).mockImplementation(async command => (command === 'list_printers'
      ? [{ id: 'empty', name: 'Unsized' }, { id: 'p1', name: 'Kobra S1', bedXMm: 256, bedYMm: 256, bedZMm: 256 }] : new ArrayBuffer(8)));
    const object = { objectId: 1, triangles: 6, bboxMin: [0, 0, 0] as [number, number, number], bboxMax: [20, 10, 40] as [number, number, number], sizeMm: [20, 10, 40] as [number, number, number], bodies: 1, watertight: true, filaments: [], fit: { fits: false, overshootMm: 4, bestUp: 'z' as const } };
    vi.mocked(splitter.describeSplitModel).mockReset().mockResolvedValue({
      objectCount: 1, complete: true, objectsSkipped: 0, triangles: 6, sizeMm: [20, 10, 40], bodies: 1, watertight: true, filaments: [],
      fit: { fitsAsIs: false, usableMm: [10, 10, 30], notFitting: [1] }, objects: [object],
      suggestions: [{ objectId: 1, axis: 'x', extentMm: 20, limitMm: 10, planes: [{ origin: [10, 5, 20], normal: [1, 0, 0] }], complete: true }],
    });
    open();
    const card = await screen.findByRole('region', { name: de.splitWhereTitle });
    await waitFor(() => expect(splitter.describeSplitModel).toHaveBeenCalledWith('7', 'p1'));
    await waitFor(() => expect(within(card).getByRole('button', { name: new RegExp(de.splitWhereTitle) })).toHaveAttribute('aria-expanded', 'true'));
    // Suggested, not yet taken over: the preview keeps showing what "Split" would cut.
    await waitFor(() => expect(within(card).getByRole('button', { name: de.splitWhereApply.replace('{0}', '1') })).toBeEnabled());
    expect(planesOf()).not.toEqual([{ origin: [10, 5, 20], normal: [1, 0, 0] }]);
    goTo(de.splitToolPlane);
    fireEvent.change(screen.getByLabelText(de.splitPosition), { target: { value: '30' } });
    expect(planesOf()).toEqual([{ origin: [10, 5, 30], normal: [0, 0, 1] }]);
    expect(screen.getByTestId('preview').dataset.selected).toBe('0');
    fireEvent.click(screen.getByRole('button', { name: 'only-b' }));
    fireEvent.click(screen.getByRole('button', { name: new RegExp(de.splitRegionBlock) }));
    fireEvent.click(screen.getByRole('radio', { name: de.splitRegionCircle }));
    expect(planesOf()[0].region.shape).toBe('circle');
    expect(screen.getByTestId('preview').dataset.only).toBe('b');
    fireEvent.click(within(card).getByRole('button', { name: de.splitWhereApply.replace('{0}', '1') }));
    expect(within(card).getByText(formatCount(de.splitWhereApplied, 1, 'de'))).toBeInTheDocument();
    expect(planesOf()).toEqual([{ origin: [10, 5, 20], normal: [1, 0, 0] }]);
    expect(screen.getByLabelText(de.splitAxisX)).toBeChecked();
    // Taking over cuts nothing.
    expect(splitter.cutPlane).not.toHaveBeenCalled();
  });

  it('undoes and redoes changes of the plane from the 3D view', async () => {
    open();
    await screen.findByTestId('preview');
    const undo = screen.getByRole('button', { name: de.splitUndo });
    expect(undo).toBeDisabled();
    const now = vi.spyOn(Date, 'now').mockReturnValue(1_000);
    fireEvent.change(await screen.findByLabelText(de.splitPosition), { target: { value: '30' } });
    now.mockReturnValue(5_000);
    fireEvent.click(screen.getByLabelText(de.splitAxisX));
    now.mockRestore();
    expect(planesOf()[0].normal).toEqual([1, 0, 0]);
    fireEvent.click(undo);
    expect(planesOf()[0]).toEqual({ origin: [10, 5, 30], normal: [0, 0, 1] });
    fireEvent.click(undo);
    expect(planesOf()[0].origin).toEqual([10, 5, 20]);
    expect(undo).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: de.splitRedo }));
    expect(planesOf()[0].origin).toEqual([10, 5, 30]);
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
    fireEvent.blur(screen.getByLabelText(de.splitTilt));
    expect(screen.getByLabelText(de.splitTilt)).toHaveValue('90');
    expect(screen.getByLabelText(de.splitTilt)).toBeInvalid();
    fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
    expect(splitter.cutPlane).not.toHaveBeenCalled();
    fireEvent.change(screen.getByLabelText(de.splitTilt), { target: { value: '80' } });
    fireEvent.click(screen.getByRole('button', { name: de.splitPlaneAdd }));
    expect(planesOf()).toHaveLength(2);
    // X is taken, so the new plane quarters the model along Y.
    expect(planesOf()[1]).toEqual({ origin: [10, 5, 20], normal: [0, 1, 0] });
    expect(screen.getByTestId('preview').dataset.selected).toBe('1');
    fireEvent.change(screen.getByLabelText(de.splitPosition), { target: { value: '500' } });
    expect(screen.getByLabelText(de.splitPosition)).toBeInvalid();
    expect(planesOf()[1].origin).toEqual([10, 5, 20]);
    fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
    expect(splitter.cutPlane).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.splitPlaneRemoveLabel.replace('{0}', '2') }));
    expect(planesOf()).toHaveLength(1);
    expect(screen.getByRole('button', { name: de.splitPlaneRemoveLabel.replace('{0}', '1') })).toBeDisabled();
  });

  it('switches tools through the tiles, each with its own hint in the 3D view', async () => {
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolColor);
    await screen.findByText(de.splitNoPaint);
    expect(screen.getByRole('heading', { name: de.splitToolColor })).toBeInTheDocument();
    expect(tile(de.splitToolColor)).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText(de.splitHintColor)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    goTo(de.splitToolCheck);
    expect(screen.getByRole('button', { name: de.splitCheckModel })).toBeEnabled();
    goTo(de.splitToolPlane);
    expect(screen.getByRole('heading', { name: de.splitToolPlane })).toBeInTheDocument();
  });

  it('runs the main action with Enter outside a number field, leaves it in a number field, and goes back with Escape', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    const position = await screen.findByLabelText(de.splitPosition);
    // Enter in a number field only takes the value over (#189); it must not start the cut.
    fireEvent.keyDown(position, { key: 'Enter' });
    expect(splitter.cutPlane).not.toHaveBeenCalled();
    fireEvent.keyDown(document.body, { key: 'Enter' });
    expect(splitter.cutPlane).toHaveBeenCalledOnce();
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.getByRole('heading', { name: de.splitToolPlane })).toBeInTheDocument();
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
    expect(tile(de.splitToolColor)).toBeDisabled();
    expect(screen.getByRole('button', { name: de.splitModelChange })).toBeDisabled();
    expect(screen.getByText(de.splitHintRunning)).toBeInTheDocument();
    await act(async () => finish(result));
    expect(screen.getByRole('heading', { name: de.splitToolPlane, hidden: true })).not.toBeVisible();
    expect(screen.getByRole('heading', { name: formatCount(de.splitResultTitle, 2) })).toBeInTheDocument();
    // A result belongs to no tool: no tile stays marked (a tile that merely lies under the pointer is only hovered).
    for (const b of within(screen.getByRole('list', { name: de.splitToolsLabel })).getAllByRole('button')) expect(b).toHaveAttribute('aria-pressed', 'false');
    const boxes = screen.getAllByRole('checkbox', { name: /Teil/ });
    expect(boxes.map(b => (b as HTMLInputElement).checked)).toEqual([true, true]);
    fireEvent.click(boxes[1]);
    const saved: splitter.SavedParts = { folder: '/k', fileNames: ['Turm oben.3mf'], fileIds: ['9'], bundleId: '3', imported: { imported: [], duplicateCount: 0, pendingArchives: [], skipped: [] } };
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue(saved);
    // Saving asks first: a new file name (pre-filled), the folder, the bundle.
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    expect(splitter.saveSplitToCatalog).not.toHaveBeenCalled();
    const dialog = await screen.findByRole('dialog', { name: de.splitSaveTitleCatalog });
    expect(within(dialog).getByLabelText(de.splitSaveFileName)).toHaveValue(`Turm-${de.splitSuffixSplit}`);
    expect(await within(dialog).findByText(de.splitSaveExplainCatalog.replace('{0}', 'Turm.3mf'))).toBeInTheDocument();
    expect(within(dialog).getByRole('checkbox', { name: de.splitSaveBundle })).toBeChecked();
    expect(within(dialog).getByLabelText(de.splitSaveBundleName)).toHaveValue('Turm');
    fireEvent.change(within(dialog).getByLabelText(de.splitSaveFileName), { target: { value: 'Turm oben' } });
    fireEvent.change(within(dialog).getByLabelText(de.splitSaveBundleName), { target: { value: 'Turm-Set' } });
    expect(await within(dialog).findByText('Turm oben.3mf')).toBeInTheDocument();
    await confirmSave(de.splitSaveConfirmCatalog);
    expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('s1', [0], '3mf', { name: 'Turm oben', folder: '/models', linkOriginal: true, bundleName: 'Turm-Set' });
    expect(await screen.findByText(formatCount(de.splitSavedCatalogBundle, 1))).toBeInTheDocument();
    expect(props.onSaved).toHaveBeenCalledWith(saved);
    // The result stays saved: "Show in catalog" hands over the new files.
    expect(screen.getByRole('button', { name: de.splitShowInCatalog })).toBeInTheDocument();
    // Saved once: the main button says so and cannot save the same parts a second time.
    expect(screen.queryByRole('button', { name: de.splitSaveToCatalog })).toBeNull();
    expect(screen.getByRole('button', { name: de.splitSavedToCatalogButton })).toBeDisabled();
  });

  it('stores 3MF in the catalog even when STL is chosen for the export', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['a', 'b'], fileIds: ['9', '10'], bundleId: null, imported: null });
    open();
    await screen.findByTestId('preview');
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.click(screen.getByRole('radio', { name: 'STL' }));
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    await confirmSave(de.splitSaveConfirmCatalog);
    expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('s1', [0, 1], '3mf', expect.anything());
    expect(vi.mocked(splitter.planSplitSave).mock.calls.every(call => call[2] === '3mf')).toBe(true);
    expect(screen.getByRole('radio', { name: 'STL' })).toBeChecked();
  });

  it('opens the saved parts together in the slicer, only after they are in the catalog', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['Turm_Teil01.3mf', 'Turm_Teil02.3mf'], fileIds: ['9', '10'], bundleId: null, imported: null });
    const onOpenInSlicer = vi.fn();
    open({ onOpenInSlicer });
    await screen.findByTestId('preview');
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    // Not saved yet: nothing to open, and the panel says why. Saving stays the user's step.
    expect(screen.getByRole('button', { name: de.splitOpenAllInSlicer })).toBeDisabled();
    expect(screen.getByText(de.splitOpenNeedsSave)).toBeInTheDocument();
    expect(onOpenInSlicer).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    await confirmSave(de.splitSaveConfirmCatalog);
    fireEvent.click(await screen.findByRole('option', { name: /Turm_Teil01/ }));
    fireEvent.click(screen.getByRole('option', { name: /Turm_Teil02/ }), { ctrlKey: true });
    fireEvent.click(screen.getByRole('button', { name: de.openSelectionInSlicer }));
    expect(onOpenInSlicer).toHaveBeenCalledWith(['9', '10']);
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

  it('scrolls the failure notice into view, as it sits at the top of a side panel that may be scrolled down (#189)', async () => {
    const scrolled: Element[] = [];
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = function scrollIntoView(this: Element) { scrolled.push(this); };
    try {
      vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'splitterFailed', expected: true, params: ['splitterErrNothingToCut'] });
      open();
      await screen.findByTestId('preview');
      goTo(de.splitToolPlane);
      fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
      const alert = await screen.findByRole('alert');
      await waitFor(() => expect(scrolled).toContain(alert));
    } finally { Element.prototype.scrollIntoView = original; }
  });

  it('sends the cut face only to an engine that can serve it, and not for "Unlimited"', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, features: ['cut_region'] });
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    // Unlimited (the default): the request is the one of old, without a region key.
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await waitFor(() => expect(splitter.cutPlane).toHaveBeenCalledTimes(1));
    expect(vi.mocked(splitter.cutPlane).mock.calls[0][1]).toStrictEqual([{ origin: [10, 5, 20], normal: [0, 0, 1] }]);
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
    fireEvent.click(await screen.findByRole('button', { name: new RegExp(de.splitRegionBlock) }));
    fireEvent.click(screen.getByRole('radio', { name: de.splitRegionCircle }));
    fireEvent.change(screen.getByLabelText(de.splitRegionRadius), { target: { value: '4' } });
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await waitFor(() => expect(splitter.cutPlane).toHaveBeenCalledTimes(2));
    expect(vi.mocked(splitter.cutPlane).mock.calls[1][1]).toStrictEqual([{ origin: [10, 5, 20], normal: [0, 0, 1], region: { shape: 'circle', radius: 4, centerU: 0, centerV: 0 } }]);
  });

  it('offers no cut face and sends none when the engine lacks cut_region', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    await screen.findByRole('button', { name: de.splitRun });
    expect(screen.queryByText(de.splitRegionBlock)).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
    await waitFor(() => expect(splitter.cutPlane).toHaveBeenCalledTimes(1));
    expect(vi.mocked(splitter.cutPlane).mock.calls[0][1]).toStrictEqual([{ origin: [10, 5, 20], normal: [0, 0, 1] }]);
  });

  it('warns in yellow when sections reach over the edge of an enclosed cut face', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue({ ...result, skippedSections: 2 });
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    const warning = await screen.findByText(de.splitRegionSkipped.replace('{0}', '2'));
    expect(warning).toHaveAttribute('role', 'status');
    expect(warning).toHaveClass('status-warn');
  });

  it.each([
    ['splitterErrNoEnclosedSection', '1', de.splitterErrNoEnclosedSection, de.splitRegionSkippedOne],
    ['splitterErrNothingToCut', '3', de.splitterErrNothingToCut, de.splitRegionSkipped.replace('{0}', '3')],
  ])('keeps the engine message %s and separates its skipped count', async (key, count, message, detail) => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'splitterFailed', expected: true, params: [key, count] });
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(message);
    expect(within(alert).getByText(detail)).toHaveClass('block', 'mt-2');
    if (key === 'splitterErrNoEnclosedSection') {
      expect(alert).not.toHaveTextContent(de.splitterErrNothingToCut);
    }
  });

  it('gives an engine that cannot serve the cut face its own text', async () => {
    vi.mocked(splitter.cutPlane).mockRejectedValue({ message: 'splitterFailed', expected: true, params: ['splitterErrRegionUnsupported'] });
    open();
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    expect(await screen.findByRole('alert')).toHaveTextContent(de.splitterErrRegionUnsupported);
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
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.click(screen.getByRole('radio', { name: 'STL' }));
    fireEvent.click(screen.getByRole('button', { name: de.splitExport }));
    await confirmSave(de.splitSaveConfirmExport);
    expect(splitter.exportSplitParts).toHaveBeenCalledWith('s1', [0, 1], 'stl', { name: `Turm-${de.splitSuffixSplit}`, folder: '/models' });
    expect(await screen.findByText(de.splitSavedExport.replace('{0}', '2').replace('{1}', '/out'))).toBeInTheDocument();
    expect(props.onSaved).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
  });

  it('offers retry without an add-on installation prompt when the engine is unavailable', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockRejectedValue({ message: 'addonNotInstalled', expected: true });
    open();
    expect(await screen.findByText(de.splitterAreaUnavailableTitle)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.splitterGoToAddons })).toBeNull();
    expect(screen.getByRole('button', { name: de.splitterRetry })).toBeEnabled();
  });

  it('says so when the engine cannot cut yet', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: ['ping'] });
    open();
    await waitFor(() => expect(tile(de.splitToolPlane)).toHaveAccessibleDescription(de.splitNoCutCommand));
    expect(tile(de.splitToolPlane)).toHaveAttribute('aria-disabled', 'true');
    await screen.findByTestId('preview');
    expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
    expect(screen.getByRole('button', { name: de.splitRun })).toHaveAttribute('title', de.splitNoCutCommand);
  });
});

describe('SplitterWorkspace with large models', () => {
  const de0 = (value: number) => value.toLocaleString('de');

  it('says that the view is simplified and counts the triangles of the file', async () => {
    decoded.extra = { sourceTriangles: 5_673_026, simplified: true };
    open();
    await screen.findByTestId('preview');
    expect(screen.getByRole('note')).toHaveTextContent(de.splitPreviewSimplified.replace('{0}', '2').replace('{1}', de0(5_673_026)));
    expect(screen.getByRole('region', { name: de.splitModelChip })).toHaveTextContent(de.splitTriangles.replace('{0}', de0(5_673_026)));
    expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
  });

  it('warns before the cut when the file would most likely not fit in the free memory', async () => {
    decoded.extra = { sourceTriangles: 5_673_026, simplified: true };
    vi.mocked(splitter.getSplitterMemoryAvailable).mockResolvedValue(1.5e9);
    open();
    const warning = await screen.findByText(/Wenig freier Arbeitsspeicher/);
    expect(warning).toHaveTextContent(`Für ${de0(5_673_026)} Dreiecke braucht der Splitter etwa 2,4 GB, frei sind 1,5 GB`);
    expect(warning).toHaveAttribute('role', 'note');
  });

  it('explains a model that is too large even for the splitter, without loading on or a retry', async () => {
    vi.mocked(splitter.getSplitterModelGeometry).mockRejectedValue({ message: 'previewTooLarge', code: 'too_large', expected: true });
    open();
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(de.splitModelTooLargeTitle);
    expect(alert).toHaveTextContent(de.splitModelTooLargeText.replace('{0}', de0(10_000_000)));
    expect(screen.queryByText(de.splitLoadingModel)).toBeNull();
    expect(screen.getByText(de.splitRunModelFailed)).toBeInTheDocument();
    const run = screen.getByRole('button', { name: de.splitRun });
    expect(run).toBeDisabled();
    expect(run).toHaveAttribute('title', de.splitRunModelFailed);
    expect(screen.queryByRole('button', { name: de.splitterRetry })).toBeNull();
  });

  it('offers a retry when the model could not be read for another reason', async () => {
    vi.mocked(splitter.getSplitterModelGeometry).mockRejectedValueOnce({ message: 'fileNotFound', expected: true });
    open();
    expect(await screen.findByRole('alert')).toHaveTextContent(de.splitLoadFailedTitle);
    fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
    await screen.findByTestId('preview');
    expect(splitter.getSplitterModelGeometry).toHaveBeenCalledTimes(2);
  });

  it('notes a slow load and stops waiting after the timeout, with a retry', async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(splitter.getSplitterModelGeometry).mockReturnValue(new Promise(() => {}));
      open();
      await act(async () => { await Promise.resolve(); });
      expect(screen.getAllByText(de.splitLoadingModel).length).toBeGreaterThan(0);
      expect(screen.getByRole('button', { name: de.splitRun })).toHaveAttribute('title', de.splitRunWaitModel);
      await act(async () => { vi.advanceTimersByTime(SLOW_LOAD_MS); });
      expect(screen.getAllByText(de.splitLoadingLarge).length).toBeGreaterThan(0);
      await act(async () => { vi.advanceTimersByTime(LOAD_TIMEOUT_MS); });
      expect(screen.getByRole('alert')).toHaveTextContent(de.splitLoadTimeout.replace('{0}', '3'));
      expect(screen.getByRole('button', { name: de.splitterRetry })).toBeEnabled();
      expect(screen.getByRole('button', { name: de.splitRun })).toHaveAttribute('title', de.splitRunModelFailed);
    } finally {
      vi.useRealTimers();
    }
  });
});

it('saves generic output by files index and retains the cut for the connector fallback', async () => {
  vi.mocked(splitter.cutPlane).mockResolvedValue(result);
  const p = open();
  await screen.findByTestId('preview');
  goTo(de.splitToolPlane);
  fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
  // Parts without shared cut faces cannot take connectors: no button for it on the result, the tool says why.
  expect(screen.queryByRole('button', { name: de.splitResultAddConnectors })).toBeNull();
  goTo(de.splitToolConnectors);
  expect(screen.getByText(de.splitCapsMissing)).toBeInTheDocument();
  expect(screen.queryByText(de.splitFirstCut)).toBeNull();
  expect(splitter.discardSplit).not.toHaveBeenCalled();
  // A mesh edit uses the same result panel and save/export paths.
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: null, files: [], result: { objects: [{ objectId: 1, report: { holes: [], open_edges: { count: 0 }, parts: [{}], self_intersections: { count: 0 }, watertight: true } }] } });
  goTo(de.splitToolCheck);
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  await screen.findByText(de.splitHoles);
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'edited', files: ['z.3mf', 'a.3mf'], result: { files: ['a.3mf', 'z.3mf'], objects: [] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitRepair }));
  await screen.findByRole('checkbox', { name: /^Teil 1/ });
  fireEvent.click(screen.getByRole('checkbox', { name: /^Teil 1/ }));
  vi.mocked(splitter.exportSplitParts).mockResolvedValue(null);
  fireEvent.click(screen.getByRole('button', { name: de.splitExport }));
  await confirmSave(de.splitSaveConfirmExport);
  expect(splitter.exportSplitParts).toHaveBeenCalledWith('edited', [1], '3mf', { name: `Turm-${de.splitSuffixSplit}`, folder: '/models' });
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitSaveToCatalog })).toBeEnabled());
  vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['a.3mf'], fileIds: ['8'], bundleId: 'b', imported: null });
  fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
  await confirmSave(de.splitSaveConfirmCatalog);
  expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('edited', [1], '3mf', { name: `Turm-${de.splitSuffixSplit}`, folder: '/models', linkOriginal: true, bundleName: 'Turm' });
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
  await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
  fireEvent.click(screen.getByRole('button', { name: de.splitResultAddConnectors }));
  expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
  await waitFor(() => expect(JSON.parse(screen.getByTestId('preview').dataset.markers!)).toEqual([{ point: [5, 5, 20], normal: [0, 0, 1], radiusMm: 1.5 }]));
  expect(splitter.runSplitOp).toHaveBeenCalledWith('7', 'plan_connectors', expect.objectContaining({ pairs: [{ capA: 'cap-a', capB: 'cap-b' }] }), expect.any(Function));
  // Leaving the step takes the markers away again.
  goTo(de.splitToolPlane);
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
  await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
  fireEvent.click(screen.getByRole('button', { name: de.splitResultAddConnectors }));
  expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
  expect(screen.getByText(de.splitConnAfterFitBed)).toBeInTheDocument();
  // The connectors are planned on the fit plan's parts in the model.
  expect(screen.getByTestId('preview').dataset.fitParts).toBe('2');
});

it('locks the other tools while a mesh check is running', async () => {
  let resolve!: (r: splitter.SplitOpResponse<splitter.CheckMeshResult>) => void;
  vi.mocked(splitter.runSplitOp).mockImplementation(() => new Promise(r => { resolve = r; }));
  open();
  await screen.findByTestId('preview');
  goTo(de.splitToolCheck);
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitPosition)).toBeDisabled();
  expect(tile(de.splitToolPlane)).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitModelChange })).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitCancelRun })).toBeEnabled();
  await act(async () => resolve({ sessionId: null, files: [], result: { objects: [] } }));
  expect(tile(de.splitToolPlane)).toBeEnabled();
  expect(screen.getByRole('button', { name: de.splitModelChange })).toBeEnabled();
});

it('retains every tool’s settings across tabs and results, and restores the cut after connectors', async () => {
  const { analyzed, fit, source } = await import('./splitter/testSupport');
  const cut = { ...result, parts: result.parts.map((part, index) => ({ ...part, ...source.connectorParts[index] })) };
  vi.mocked(splitter.cutPlane).mockResolvedValue(cut);
  const view = render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" /></LanguageProvider>);
  await screen.findByTestId('preview');
  goTo(de.splitToolPlane);
  fireEvent.change(await screen.findByLabelText(de.splitPosition), { target: { value: '27' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed });
  goTo(de.splitToolColor);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.change(screen.getByLabelText(de.splitInlayDepth), { target: { value: '1.7' } });
  fireEvent.blur(screen.getByLabelText(de.splitInlayDepth));
  fireEvent.change(screen.getByLabelText(de.splitColorSelection), { target: { value: '2' } });
  fireEvent.click(screen.getByLabelText(de.splitMergeInverted));
  vi.mocked(invoke).mockResolvedValueOnce([{ id: 'printer', name: 'Test printer', bedXMm: 200, bedYMm: 200, bedZMm: 200 }]);
  goTo(de.splitToolFit);
  await screen.findByText('Test printer');
  fireEvent.change(screen.getByLabelText(de.splitFitMargin), { target: { value: '6' } });
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'fit-session', files: ['fit.3mf'], fileInfo: [{ file: 'fit.3mf', triangles: 456, sizeMm: [12, 13, 14] }], result: fit });
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  expect(await screen.findByRole('checkbox', { name: /^Teil 1.*12 × 13 × 14 mm.*456/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  expect(screen.getByRole('heading', { name: de.splitToolFit })).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitFitMargin)).toHaveValue('6');
  expect(screen.getByLabelText(de.splitFitOrientation)).toHaveValue('fixed');
  goTo(de.splitToolPlane);
  expect(screen.getByLabelText(de.splitPosition)).toHaveValue('27');
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  goTo(de.splitToolConnectors);
  fireEvent.click(screen.getByLabelText(de.splitConnSizeCustom));
  fireEvent.change(screen.getByLabelText(de.splitConnSize), { target: { value: '3.5' } });
  fireEvent.blur(screen.getByLabelText(de.splitConnSize));
  fireEvent.change(screen.getByLabelText(de.splitConnAxialClearance), { target: { value: '0.45' } });
  fireEvent.blur(screen.getByLabelText(de.splitConnAxialClearance));
  vi.mocked(splitter.runSplitOp).mockResolvedValueOnce({ sessionId: 'connectors-session', files: ['connected.3mf'], fileInfo: [{ file: 'connected.3mf', triangles: 789, sizeMm: [15, 16, 17] }], result: { parts: [] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  expect(await screen.findByText(de.splitWithConnectors)).toBeVisible();
  expect(screen.getByRole('checkbox', { name: /^Teil 1.*15 × 16 × 17 mm.*789/ })).toBeInTheDocument();
  expect(splitter.discardSplit).not.toHaveBeenCalled();
  // The app keeps both: the variant with connectors on show and the cut it came from (its source).
  await waitFor(() => expect(splitter.keepSplitSessions).toHaveBeenLastCalledWith(['connectors-session', 's1']));
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToCut }));
  expect(screen.queryByText(de.splitWithConnectors)).toBeNull();
  expect(splitter.keepSplitSessions).toHaveBeenLastCalledWith(['s1']);
  expect(screen.getAllByRole('checkbox', { name: /Teil/ })).toHaveLength(2);
  expect(screen.queryByRole('checkbox', { name: /789/ })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
  expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitConnSize)).toHaveValue('3,5');
  expect(screen.getByLabelText(de.splitConnAxialClearance)).toHaveValue('0,45');
  goTo(de.splitToolColor);
  expect(screen.getByLabelText(de.splitInlayDepth)).toHaveValue('1,7');
  expect(screen.getByLabelText(de.splitColorSelection)).toHaveValue('2');
  expect(screen.getByLabelText(de.splitMergeInverted)).not.toBeChecked();
  view.unmount();
  expect(splitter.keepSplitSessions).toHaveBeenLastCalledWith([]);
  expect(splitter.discardSplit).toHaveBeenCalledWith('s1');
  expect(splitter.discardSplit).toHaveBeenCalledWith('connectors-session');
  expect(splitter.discardSplit).toHaveBeenCalledWith('fit-session');
});

it('a failing engine start shows the message with retry, greys out the tools with the reason and offers no add-on link', async () => {
  vi.mocked(addons.getSplitterEngineInfo).mockReset().mockRejectedValueOnce({ message: 'engineStartFailed' }).mockResolvedValue(info);
  render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" /></LanguageProvider>);
  expect(await screen.findByText(de.splitterAreaUnavailableTitle)).toBeInTheDocument();
  expect(screen.getByText(de.splitterAreaUnavailableText)).toBeInTheDocument();
  for (const button of within(screen.getByRole('list', { name: de.splitToolsLabel })).getAllByRole('button')) {
    expect(button).toHaveAttribute('aria-disabled', 'true');
    expect(button).toHaveAccessibleDescription(de.splitToolUnavailable);
  }
  expect(screen.queryByText(de.splitterGoToAddons)).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await waitFor(() => expect(screen.queryByText(de.splitterAreaUnavailableTitle)).toBeNull());
  await waitFor(() => expect(tile(de.splitToolPlane)).not.toHaveAttribute('aria-disabled'));
  expect(await screen.findByRole('button', { name: de.splitRun })).toBeEnabled();
});

it('shows only side A or B of the plane through the legend switch', async () => {
  open();
  await screen.findByTestId('preview');
  expect(screen.getByTestId('preview').dataset.only).toBe('null');
  fireEvent.click(screen.getByRole('button', { name: 'only-b' }));
  expect(screen.getByTestId('preview').dataset.only).toBe('b');
  // The colour tool has no planes, so nothing is hidden there.
  goTo(de.splitToolColor);
  expect(screen.getByTestId('preview').dataset.only).toBe('null');
});


describe('way back from an unsaved result', () => {
  async function cutWith(onLeaveRequest: (proceed: () => void) => boolean) {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" onLeaveRequest={onLeaveRequest} /></LanguageProvider>);
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
  }

  it('asks for Esc, the back button and the tool tiles, and stays in the result until the answer', async () => {
    const ask = vi.fn(() => true);
    await cutWith(ask);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
    goTo(de.splitToolCheck);
    expect(ask).toHaveBeenCalledTimes(3);
    expect(screen.getByRole('heading', { name: formatCount(de.splitResultTitle, 2) })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.splitRun })).toBeNull();
  });

  it('goes back to the settings once the question lets it proceed', async () => {
    await cutWith(proceed => { proceed(); return false; });
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
  });

  it('is silent after saving', async () => {
    const ask = vi.fn(() => true);
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['a'], fileIds: ['9'], bundleId: null, imported: null });
    await cutWith(ask);
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    await confirmSave(de.splitSaveConfirmCatalog);
    await screen.findByText(de.splitSavedToCatalogButton);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(screen.getByRole('button', { name: de.splitRun })).toBeEnabled();
    expect(ask).not.toHaveBeenCalled();
  });
});

describe('guard and control for the surrounding area', () => {
  it('reports an unsaved result and a running calculation, and saves on request', async () => {
    let finish!: (r: splitter.SplitResult) => void;
    vi.mocked(splitter.cutPlane).mockImplementation(() => new Promise(r => { finish = r; }));
    const onGuardChange = vi.fn();
    const controlRef = { current: null as SplitterControl | null };
    render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" onGuardChange={onGuardChange} controlRef={controlRef} /></LanguageProvider>);
    await screen.findByTestId('preview');
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: false, unsaved: false });
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: true, unsaved: false });
    await act(async () => finish(result));
    expect(onGuardChange).toHaveBeenLastCalledWith({ running: false, unsaved: true });
    const saved: splitter.SavedParts = { folder: '/k', fileNames: ['a'], fileIds: ['9'], bundleId: null, imported: null };
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue(saved);
    // The area's "save" (leave question) goes through the same dialog and answers once it is confirmed.
    let ok: boolean | null = null;
    let pending!: Promise<boolean>;
    act(() => { pending = controlRef.current!.save(); });
    void pending.then(value => { ok = value; });
    await confirmSave(de.splitSaveConfirmCatalog);
    await waitFor(() => expect(ok).toBe(true));
    expect(splitter.saveSplitToCatalog).toHaveBeenCalledWith('s1', [0, 1], '3mf', { name: `Turm-${de.splitSuffixSplit}`, folder: '/models', linkOriginal: true, bundleName: 'Turm' });
    await waitFor(() => expect(onGuardChange).toHaveBeenLastCalledWith({ running: false, unsaved: false }));
  });

  it('cancels a running calculation when it is closed', async () => {
    vi.mocked(splitter.cutPlane).mockImplementation(() => new Promise(() => {}));
    const view = render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" /></LanguageProvider>);
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    view.unmount();
    expect(splitter.cancelSplit).toHaveBeenCalled();
  });

  it('hands the new catalog files over for "Show in catalog"', async () => {
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    const onShowInCatalog = vi.fn();
    render(<LanguageProvider><SplitterWorkspace fileId="7" modelName="Turm.3mf" onShowInCatalog={onShowInCatalog} /></LanguageProvider>);
    await screen.findByTestId('preview');
    goTo(de.splitToolPlane);
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    vi.mocked(splitter.saveSplitToCatalog).mockResolvedValue({ folder: '/k', fileNames: ['a', 'b'], fileIds: ['9', '10'], bundleId: null, imported: null });
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    await confirmSave(de.splitSaveConfirmCatalog);
    fireEvent.click(await screen.findByRole('button', { name: de.splitShowInCatalog }));
    expect(onShowInCatalog).toHaveBeenCalledWith(['9', '10']);
  });
});

describe('SplitterWorkspace with several figures in the file', () => {
  const figureInfo: addons.EngineInfo = { ...info, commands: ['ping', 'cut_plane', 'list_objects', 'select_objects'] };
  // Figure 3 from x 0 to 20, figure 4 from x 100 to 120; both 40 mm high.
  const twoFigures = [
    { position: new Float32Array([0, 0, 0, 20, 0, 0, 20, 10, 40]), normal: null, index: new Uint32Array([0, 1, 2]), objectId: 3 },
    { position: new Float32Array([100, 0, 0, 120, 0, 0, 120, 10, 40]), normal: null, index: new Uint32Array([0, 1, 2]), objectId: 4 },
  ];
  beforeEach(() => {
    decoded.extra = { meshes: twoFigures };
    vi.mocked(splitter.listSplitFigures).mockReset().mockResolvedValue([{ objectId: 3, name: 'Kopf', plate: 1 }, { objectId: 4, name: 'Sockel', plate: 1 }]);
  });

  it('lists the figures, and a cut of one figure sends only that one', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue(figureInfo);
    vi.mocked(splitter.cutPlane).mockResolvedValue(result);
    open();
    const kopf = await screen.findByRole('checkbox', { name: /Kopf/ });
    expect(splitter.listSplitFigures).toHaveBeenCalledWith('7');
    expect(kopf).toBeChecked();
    expect(screen.getByTestId('preview').dataset.figures).toBe(JSON.stringify({ ofMesh: [3, 4], chosen: null, hovered: null }));
    // The whole model: the plane in the middle of everything.
    await waitFor(() => expect(planesOf()[0].origin).toEqual([60, 5, 20]));
    fireEvent.click(kopf);
    // Only the base is left: the plane moves into it, the view shows the head faint.
    await waitFor(() => expect(planesOf()[0].origin).toEqual([110, 5, 20]));
    expect(JSON.parse(screen.getByTestId('preview').dataset.figures!).chosen).toEqual([4]);
    expect(screen.getByRole('checkbox', { name: /Sockel/ })).toBeDisabled();
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    expect(splitter.cutPlane).toHaveBeenCalledWith('7', [{ origin: [110, 5, 20], normal: [0, 0, 1] }], true, expect.any(Function), [4]);
  });

  it('says that modifiers are left out and negative volumes taken away', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue(figureInfo);
    vi.mocked(splitter.listSplitFigures).mockResolvedValue([{ objectId: 3, name: 'Kopf', plate: 1, triangles: 12, negativeVolumes: 2 }, { objectId: 4, name: 'Sockel', plate: 1, modifierVolumes: 1 }]);
    open();
    expect(await screen.findByText(de.splitNegativeVolumesApplied.replace('{0}', '2'))).toBeInTheDocument();
    expect(screen.getByText(de.splitModifiersLeftOut.replace('{0}', '1'))).toBeInTheDocument();
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).toHaveAccessibleName(/12 Dreiecke/);
  });

  it('a click on a figure in the view chooses it, and the tools work on it', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue(figureInfo);
    open();
    await screen.findByRole('checkbox', { name: /Kopf/ });
    fireEvent.click(await screen.findByRole('button', { name: 'pick-4' }));
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).not.toBeChecked();
    goTo(de.splitToolCheck);
    fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
    await waitFor(() => expect(splitter.runSplitOp).toHaveBeenCalledWith('7', 'check_mesh', {}, expect.any(Function), [4]));
    // Back to all figures: the tools get the whole file again.
    const all = screen.getByRole('button', { name: de.splitFiguresAll });
    await waitFor(() => expect(all).toBeEnabled());
    fireEvent.click(all);
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).toBeChecked();
  });

  it('an older engine without the figure commands offers no choice', async () => {
    open();
    await screen.findByTestId('preview');
    await waitFor(() => expect(planesOf()[0].origin).toEqual([60, 5, 20]));
    expect(splitter.listSplitFigures).not.toHaveBeenCalled();
    expect(screen.queryByRole('checkbox', { name: /Kopf/ })).toBeNull();
    expect(screen.getByTestId('preview').dataset.figures).toBe('none');
  });
});

describe('connectors before saving', () => {
  const withCaps = async () => {
    const { source } = await import('./splitter/testSupport');
    return { ...result, parts: result.parts.map((part, index) => ({ ...part, ...source.connectorParts[index] })) };
  };
  async function cutAndSave(engineCommands: string[]) {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: engineCommands });
    vi.mocked(splitter.cutPlane).mockResolvedValue(await withCaps());
    vi.mocked(splitter.runSplitOp).mockResolvedValue({ sessionId: null, files: [], result: { pairs: [] } });
    open();
    await screen.findByTestId('preview');
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    return screen.findByRole('dialog', { name: de.splitSaveTitleCatalog });
  }

  it('asks once per result whether connectors should go on first, and leads to them', async () => {
    let dialog = await cutAndSave(['ping', 'cut_plane', 'add_connectors', 'plan_connectors']);
    expect(within(dialog).getByRole('note', { name: de.splitSaveNoConnectors })).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole('button', { name: de.splitSaveAnyway })).toBeEnabled());
    // Cancelled once, the next save of the same result does not ask again.
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitCancel }));
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    dialog = await screen.findByRole('dialog', { name: de.splitSaveTitleCatalog });
    expect(within(dialog).queryByRole('note', { name: de.splitSaveNoConnectors })).toBeNull();
    expect(within(dialog).getByRole('button', { name: de.splitSaveConfirmCatalog })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitCancel }));
    // A new cut is a new result and asks again; "Verbinder setzen" opens the connector tool.
    fireEvent.click(screen.getByRole('button', { name: de.splitBackToSettings }));
    vi.mocked(splitter.cutPlane).mockResolvedValue({ ...(await withCaps()), sessionId: 's2' });
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    dialog = await screen.findByRole('dialog', { name: de.splitSaveTitleCatalog });
    fireEvent.click(within(dialog).getByRole('button', { name: de.splitSaveSetConnectors }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('heading', { name: de.splitToolConnectors })).toBeInTheDocument();
    expect(splitter.saveSplitToCatalog).not.toHaveBeenCalled();
  });

  it('does not ask when the engine cannot set connectors', async () => {
    const dialog = await cutAndSave(['ping', 'cut_plane']);
    await waitFor(() => expect(within(dialog).getByRole('button', { name: de.splitSaveConfirmCatalog })).toBeEnabled());
    expect(within(dialog).queryByRole('note')).toBeNull();
  });

  it('does not ask when only one part is saved', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: ['ping', 'cut_plane', 'add_connectors'] });
    vi.mocked(splitter.cutPlane).mockResolvedValue(await withCaps());
    open();
    await screen.findByTestId('preview');
    fireEvent.click(await screen.findByRole('button', { name: de.splitRun }));
    await screen.findByRole('heading', { name: formatCount(de.splitResultTitle, 2) });
    fireEvent.click(screen.getAllByRole('checkbox', { name: /Teil/ })[1]);
    fireEvent.click(screen.getByRole('button', { name: de.splitSaveToCatalog }));
    const dialog = await screen.findByRole('dialog', { name: de.splitSaveTitleCatalog });
    expect(within(dialog).queryByRole('note')).toBeNull();
  });
});

describe('SplitterWorkspace – painting', () => {
  it('paints a height band without the mouse and applies it as a new file', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: [...info.commands, 'paint_apply'] });
    vi.mocked(splitter.runSplitOp).mockResolvedValue({ sessionId: 'p1', files: ['Turm-bemalt.3mf'], result: { runId: 'r', file: 'Turm-bemalt.3mf', objects: [], filaments: [], warnings: ['filament_list_created'] } });
    open();
    await screen.findByTestId('preview');
    await waitFor(() => expect(tile(de.splitToolPaint)).not.toHaveAttribute('aria-disabled'));
    goTo(de.splitToolPaint);
    expect(screen.getByRole('heading', { name: de.splitToolPaint })).toBeInTheDocument();
    // A single-colour model gets a second colour to paint with, already chosen.
    const palette = screen.getByRole('radiogroup', { name: de.splitPaintColor });
    expect(within(palette).getAllByRole('radio')).toHaveLength(2);
    expect(within(palette).getAllByRole('radio')[1]).toHaveAttribute('aria-checked', 'true');
    fireEvent.click(within(screen.getByRole('radiogroup', { name: de.splitPaintMode })).getByRole('radio', { name: new RegExp(de.splitPaintModeHeight) }));
    const paint = screen.getByRole('button', { name: de.splitPaintBandApply });
    await waitFor(() => expect(paint).toBeEnabled());
    const apply = screen.getByRole('button', { name: de.splitPaintApply });
    expect(apply).toBeDisabled();
    fireEvent.click(paint);
    expect(screen.getByText(de.splitPaintSteps.replace('{0}', '1'))).toBeInTheDocument();
    // Undo and redo with the keys.
    fireEvent.keyDown(document.body, { key: 'z', ctrlKey: true });
    expect(screen.getByText(de.splitPaintNothing)).toBeInTheDocument();
    fireEvent.keyDown(document.body, { key: 'y', ctrlKey: true });
    await waitFor(() => expect(apply).toBeEnabled());
    fireEvent.click(apply);
    await waitFor(() => expect(splitter.runSplitOp).toHaveBeenCalled());
    const [, op, args] = vi.mocked(splitter.runSplitOp).mock.calls[0];
    expect(op).toBe('paint_apply');
    // The file has no filament list: the whole palette goes along, so the new list matches it.
    expect(args).toEqual({ strokes: [{ mode: 'height_range', color: 2, zMinMm: 19, zMaxMm: 21 }],
      filaments: [{ filament: 1, color: expect.stringMatching(/^#[0-9A-F]{6}$/) }, { filament: 2, color: '#2E86DE' }] });
    expect(await screen.findByText(de.splitPaintListCreated)).toBeInTheDocument();
  });

  it('keeps the tile locked for an STL model', async () => {
    vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: [...info.commands, 'paint_apply'] });
    render(<LanguageProvider><SplitterWorkspace fileId="8" modelName="Turm.stl" /></LanguageProvider>);
    await screen.findByTestId('preview');
    await waitFor(() => expect(tile(de.splitToolPaint)).toHaveAccessibleDescription(de.splitPaintNeeds3mf));
  });
});


it.each([false, true])('passes the layer peg capability to the colour tool: %s', async supported => {
  vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: [...info.commands, 'color_split', 'color_split.layer', ...(supported ? ['color_split.layer_pegs'] : [])] });
  open();
  await screen.findByTestId('preview');
  goTo(de.splitToolColor);
  await screen.findByLabelText(de.splitColorMethodLayer);
  expect(!!screen.queryByLabelText(de.splitLayerPegs)).toBe(supported);
});

it.each([true, false])('keeps the color action clickable during threshold analysis (success %s)', async success => {
  const { analyzed, failed } = await import('./splitter/testSupport');
  vi.mocked(addons.getSplitterEngineInfo).mockResolvedValue({ ...info, commands: [...info.commands, 'color_split', 'color_split.parts'] });
  const answer = { sessionId: null, files: [], result: analyzed };
  const run = vi.mocked(splitter.runSplitOp).mockResolvedValueOnce(answer).mockResolvedValueOnce(answer);
  open();
  await screen.findByTestId('preview');
  goTo(de.splitToolColor);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.click(screen.getByLabelText(de.splitMergeSmall));
  const field = screen.getByLabelText(de.splitMergeBelow);
  await waitFor(() => expect(field).toHaveProperty('readOnly', false));
  let finish!: () => void;
  run.mockImplementationOnce(() => new Promise((resolve, reject) => {
    finish = () => success ? resolve(answer) : reject(failed);
  }));
  fireEvent.change(field, { target: { value: '12,5' } });
  fireEvent.blur(field);
  const button = screen.getByRole('button', { name: de.splitRun });
  expect(button).toBeEnabled();
  // Cancel appears between mouse down and up; sharing the row would move the action away from the pointer.
  expect(button.previousElementSibling).toHaveTextContent(de.splitCancelRun);
  expect(button.previousElementSibling).toHaveClass('basis-full');
  expect(button.parentElement).toHaveClass('flex-wrap');
  fireEvent.click(button);
  const splits = () => run.mock.calls.filter(call => call[1] === 'color_split');
  expect(splits()).toHaveLength(0);
  await act(async () => finish());
  expect(splits()).toHaveLength(success ? 1 : 0);
  if (success) expect(splits()[0][2]).toMatchObject({ mergeBelowMm2: 12.5 });
  else expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
});
