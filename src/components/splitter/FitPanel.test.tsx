import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { FitPanel } from './FitPanel';
import type { FitResult } from '../../lib/api/splitter';
import { failed, fit, props, show, source } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });
const printer = { id: '91', name: 'Round', bedShape: 'circle', bedXMm: 220, bedYMm: 220, bedZMm: 250, keepOuts: [{}, {}] };
const open = () => { const p = props(); show(<FitPanel {...p} />); return p; };

it('loads catalog printers, displays bed details and plans numbered faces with printerId', async () => {
  vi.mocked(invoke).mockResolvedValueOnce([{ ...printer, id: '0', name: 'Empty', bedZMm: null }, printer]).mockResolvedValueOnce({ sessionId: null, files: [], result: fit }).mockResolvedValueOnce({ sessionId: 'fit', files: source.files, result: { ...fit, files: source.connectorParts } });
  const p = open();
  await screen.findByText('Round', { selector: 'option' });
  expect(invoke).toHaveBeenCalledWith('list_printers');
  expect(screen.getByText(/Rund Ø 220 mm/)).toHaveTextContent('2 Sperrzonen');
  expect(screen.getByLabelText(de.splitFitMargin)).toHaveValue('2');
  fireEvent.change(screen.getByLabelText(de.splitFitMargin), { target: { value: '7' } });
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  // The part gap is visible, starts at 2 mm and says that 0 mm still keeps 1 mm.
  expect(screen.getByLabelText(de.splitFitPartGap)).toHaveValue('2');
  fireEvent.change(screen.getByLabelText(de.splitFitPartGap), { target: { value: '0' } });
  expect(screen.getByLabelText(de.splitFitPartGap)).toHaveAccessibleDescription(de.splitFitPartGapHint.replace('{0}', '1'));
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  expect(await screen.findByText(/A12 ↔ B12/)).toBeInTheDocument();
  expect(screen.getByText(de.splitAllFit)).toBeInTheDocument();
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'plan_fit', args: { printerId: '91', marginMm: 7, options: { orientation: 'fixed', partGapMm: 0 } } }));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ sessionId: 'fit', files: source.files, placedOnBed: true,
    connectorParts: source.connectorParts.map(part => ({ ...part, placement: undefined })), fit: { result: fit, printerId: '91', marginMm: 7, upright: true } })));
  // This engine answered without plates (an older one): the connectors get no part gap it would refuse.
  expect(p.onResult.mock.calls[0][0].fit).not.toHaveProperty('partGapMm');
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'fit_to_printer', args: { printerId: '91', marginMm: 7, options: { orientation: 'fixed', partGapMm: 0 }, projectParts: true } }));
});

it.each([{ printers: [] }, { printers: [{ ...printer, bedXMm: null }] }])('explains missing printers or dimensions', async ({ printers }) => {
  vi.mocked(invoke).mockResolvedValue(printers);
  open();
  expect(await screen.findByText(printers.length ? de.splitPrinterDimensionsMissing : de.splitNoPrinters)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
});

it('shows running/errors, already-fits and clears a stale plan on changed orientation', async () => {
  let reject!: (e: unknown) => void;
  vi.mocked(invoke).mockResolvedValueOnce([printer]).mockImplementationOnce(() => new Promise((_, no) => { reject = no; }))
    .mockResolvedValueOnce({ sessionId: null, files: [], result: { ...fit, alreadyFits: true } });
  const p = open();
  await screen.findByText('Round', { selector: 'option' });
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitPrinter)).toBeDisabled();
  await act(async () => reject(failed));
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  await screen.findByText(de.splitAlreadyFits);
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(p.onResult).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  expect(screen.queryByText(de.splitAlreadyFits)).toBeNull();
});

it('reports printer loading failure and retries', async () => {
  vi.mocked(invoke).mockRejectedValueOnce(failed).mockResolvedValueOnce([printer]);
  open();
  await screen.findByRole('alert');
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await screen.findByText('Round', { selector: 'option' });
});

type Call = { op: string; args: Record<string, unknown> };
const calls = (op: string) => vi.mocked(invoke).mock.calls.map(c => c[1] as unknown as Call).filter(c => c?.op === op);
const placement = [1, 0, 0, 0, 1, 0, 0, 0, 1, 10, 10, 0];
const fitFiles = source.connectorParts.map(part => ({ ...part, placement, caps: part.caps.map(cap => ({ ...cap, label: 'A12' })) }));
const planned: NonNullable<FitResult['connectors']> = { pairs: [{ capA: 'cap-a', capB: 'cap-b', points: [[1, 1, 1], [-1, -1, 1]], normal: [0, 0, 1] }] };
function engine(connectors: FitResult['connectors']) {
  vi.mocked(invoke).mockImplementation(((command: string, call?: Call) => {
    if (command === 'list_printers') return Promise.resolve([printer]);
    if (call?.op === 'plan_fit') return Promise.resolve({ sessionId: null, files: [], result: call.args.connectors ? { ...fit, connectors } : fit });
    if (call?.op === 'fit_to_printer') return Promise.resolve({ sessionId: 'fit', files: source.files, result: { ...fit, files: fitFiles, plates: 1 } });
    if (call?.op === 'add_connectors') return Promise.resolve({ sessionId: 'joined', files: ['part-01.3mf', 'part-02.3mf'], result: { parts: [] } });
    return Promise.resolve(undefined);
  }) as unknown as typeof invoke);
}

it('plans connectors with the fit, shows the summary and the markers, then fits and connects in one go', async () => {
  engine(planned);
  const p = props();
  const onPreview = vi.fn();
  show(<FitPanel {...p} onPreview={onPreview} />);
  await screen.findByText('Round', { selector: 'option' });
  fireEvent.click(screen.getByRole('checkbox', { name: de.splitFitConnectors }));
  fireEvent.click(screen.getByRole('radio', { name: de.splitConnFitTight }));
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  expect(await screen.findByText('2 Teile, 2 Verbinder')).toBeInTheDocument();
  const [, checked] = calls('plan_fit');
  // The size comes from the plan's smallest face (100 mm²) and its thinnest part (1 mm on the bed).
  expect(checked.args.connectors).toEqual({ spec: { shape: 'cylinder', peg: 'partial', sizeMm: 3, lengthMm: 1.5, clearanceMm: 0.1, axialClearanceMm: 0.1 },
    count: { kind: 'area', cm2: 4 }, minWallMm: 1.2, minSpacingMm: 2 });
  await waitFor(() => expect(onPreview).toHaveBeenLastCalledWith({ result: { ...fit, connectors: planned }, markers: [
    { point: [1, 1, 1], normal: [0, 0, 1], radiusMm: 1.5 }, { point: [-1, -1, 1], normal: [0, 0, 1], radiusMm: 1.5 }], bed: expect.objectContaining({ round: true }) }));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledTimes(2));
  expect(calls('fit_to_printer')[0].args).toEqual({ printerId: '91', marginMm: 2, options: { orientation: 'free', partGapMm: 2 }, projectParts: true });
  expect(calls('add_connectors')[0].args).toEqual(expect.objectContaining({
    printerId: '91', marginMm: 2, upright: false, partGapMm: 2, pairs: [{ capA: 'cap-a', capB: 'cap-b' }],
    parts: source.connectorParts.map(part => ({ input: `session:fit/${part.file}`, partId: part.partId, objectId: part.objectId, caps: part.caps, placement })),
  }));
  expect(p.onResult.mock.calls[0][0]).toEqual(expect.objectContaining({ sessionId: 'fit', placedOnBed: true }));
  expect(p.onResult.mock.calls[1][0]).toEqual(expect.objectContaining({ sessionId: 'joined', withConnectors: true }));
});

it('says early why connectors do not work on a plan and does not cut', async () => {
  engine({ pairs: [], error: 'connector_placement_blocked', errorPart: 1 });
  const p = props();
  show(<FitPanel {...p} />);
  await screen.findByText('Round', { selector: 'option' });
  fireEvent.click(screen.getByRole('checkbox', { name: de.splitFitConnectors }));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  const alert = await screen.findByText(new RegExp(de.splitFitConnectorsBlocked));
  expect(alert).toHaveTextContent(de.splitterErrConnectorPlacement);
  expect(alert).toHaveTextContent('Betrifft Teil 2.');
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(calls('fit_to_printer')).toHaveLength(0);
  expect(p.onResult).not.toHaveBeenCalled();
});

it('names the plates and points out every part that does not lie flat', async () => {
  const plan = fit.plans[0].plan;
  const parts = plan.parts.map((part, i) => ({ ...part, placement: { ...part.placement!, plate: i, tilted: i === 1 } }));
  const laid: FitResult = { ...fit, plates: 2, plans: [{ objectId: 42, plan: { ...plan, parts } }] };
  vi.mocked(invoke).mockResolvedValueOnce([printer]).mockResolvedValueOnce({ sessionId: null, files: [], result: laid })
    .mockResolvedValueOnce({ sessionId: 'fit', files: source.files, result: { ...laid, files: source.connectorParts.map((part, i) => ({ ...part, placement: [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], plate: i })) } });
  const p = open();
  await screen.findByText('Round', { selector: 'option' });
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  expect(await screen.findByText(de.splitFitTiltedNote)).toBeInTheDocument();
  expect(screen.getByText(new RegExp(de.splitFitPlates.replace('{0}', '2')))).toBeInTheDocument();
  const items = screen.getAllByRole('listitem').filter(li => li.textContent?.startsWith(de.splitSimplePart.replace('{0}', '')));
  expect(items[0]).toHaveTextContent(de.splitPlateLabel.replace('{0}', '1'));
  expect(items[0]).not.toHaveTextContent(de.splitFitTilted);
  expect(items[1]).toHaveTextContent(de.splitPlateLabel.replace('{0}', '2'));
  expect(items[1]).toHaveTextContent(de.splitFitTilted);
  // The result knows each file's plate, so its preview sets the plates side by side.
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  expect(p.onResult.mock.calls[0][0].plates).toEqual(Object.fromEntries(source.connectorParts.map((part, i) => [part.file, i])));
});

it('scrolls a new plan into view, since it is written below the settings', async () => {
  const scroll = vi.fn();
  const original = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = scroll;
  try {
    vi.mocked(invoke).mockResolvedValueOnce([printer]).mockResolvedValueOnce({ sessionId: null, files: [], result: fit });
    open();
    await screen.findByText('Round', { selector: 'option' });
    expect(scroll).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
    const plan = await screen.findByRole('region', { name: de.splitShowPlan });
    await waitFor(() => expect(scroll).toHaveBeenCalledWith({ block: 'nearest', behavior: 'smooth' }));
    expect(scroll.mock.contexts[scroll.mock.contexts.length - 1]).toBe(plan);
  } finally {
    Element.prototype.scrollIntoView = original;
  }
});

it('shows bed sizes with the decimal separator of the app language', async () => {
  vi.mocked(invoke).mockResolvedValueOnce([{ ...printer, bedShape: 'rect', bedXMm: 220.5, bedYMm: 200, bedZMm: 250.5 }]);
  open();
  await screen.findByText('Round', { selector: 'option' });
  expect(screen.getByText(/220,5 × 200 mm/)).toHaveTextContent('250,5 mm');
});
