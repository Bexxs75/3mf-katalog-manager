import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import type { FileSplitResult } from '../../lib/api/splitter';
import { ConnectorsPanel } from './ConnectorsPanel';
import { failed, props, show, source } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));

type Call = { op: string; args: Record<string, unknown> };
const planned = { pairs: [{ capA: 'cap-a', capB: 'cap-b', points: [[1, 2, 1], [3, 4, 1]], normal: [0, 0, 1] }] };
/** Answers the planning request with two positions and the real run with three files. */
function engine(overrides: Partial<Record<string, () => Promise<unknown>>> = {}) {
  vi.mocked(invoke).mockImplementation(((_: string, { op }: Call) => overrides[op]?.()
    ?? Promise.resolve(op === 'plan_connectors' ? { sessionId: null, files: [], result: planned } : { sessionId: 'connected', files: ['a.3mf', 'b.3mf', 'dowel.3mf'], result: {} })) as unknown as typeof invoke);
}
const calls = (op: string) => vi.mocked(invoke).mock.calls.map(c => c[1] as unknown as Call).filter(c => c.op === op);
const setButton = () => screen.getByRole('button', { name: de.splitSetConnectors });
beforeEach(() => { vi.mocked(invoke).mockReset(); engine(); });

const three: FileSplitResult = { sessionId: 'previous', files: ['part-01.3mf', 'part-02.3mf', 'part-03.3mf'], connectorParts: [
  { file: 'part-01.3mf', partId: 'a', objectId: 1, caps: [{ capId: 'ab', plane: 0, areaMm2: 900, centroid: [15, 15, 10], normal: [0, 0, 1], pair: { partId: 'b', capId: 'ba' } }] },
  { file: 'part-02.3mf', partId: 'b', objectId: 2, caps: [
    { capId: 'ba', plane: 0, areaMm2: 900, centroid: [15, 15, 10], normal: [0, 0, -1], pair: { partId: 'a', capId: 'ab' } },
    { capId: 'bc', plane: 1, areaMm2: 400, centroid: [15, 15, 20], normal: [0, 0, 1], pair: { partId: 'c', capId: 'cb' } },
  ] },
  { file: 'part-03.3mf', partId: 'c', objectId: 3, caps: [{ capId: 'cb', plane: 1, areaMm2: 400, centroid: [15, 15, 20], normal: [0, 0, -1], pair: { partId: 'b', capId: 'bc' } }] },
], fileInfo: ['part-01.3mf', 'part-02.3mf', 'part-03.3mf'].map(file => ({ file, triangles: 12, sizeMm: [30, 30, 10] as [number, number, number] })) };

it('links to plane cutting when no session exists', () => {
  const onPlane = vi.fn();
  show(<ConnectorsPanel {...props()} source={null} onPlane={onPlane} />);
  expect(screen.getByText(de.splitFirstCut)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: de.splitToolPlane }));
  expect(onPlane).toHaveBeenCalledOnce();
  expect(invoke).not.toHaveBeenCalled();
});

it('does not invent cap IDs or filenames for the old DTO', async () => {
  show(<ConnectorsPanel {...props()} source={{ sessionId: 'old', backend: 'kernel', exact: true, capped: true, parts: [0, 1].map(index => ({ index, triangles: 10, volumeMm3: 10, bboxMin: [0, 0, 0], bboxMax: [1, 1, 1], sides: [], watertight: true })) }} onPlane={vi.fn()} />);
  expect(screen.getByText(de.splitCapsMissing)).toBeInTheDocument();
  expect(setButton()).toBeDisabled();
  await new Promise(resolve => setTimeout(resolve, 400));
  expect(invoke).not.toHaveBeenCalled();
});

it('offers three kinds and three fits, with the size set automatically', () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  for (const label of [de.splitConnKindPin, de.splitConnKindDowel, de.splitConnKindRim, de.splitConnFitLoose, de.splitConnFitNormal, de.splitConnFitTight]) {
    expect(screen.getByRole('radio', { name: new RegExp(`^${label}$`) })).toBeInTheDocument();
  }
  expect(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindPin}$`) })).toBeChecked();
  expect(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnFitNormal}$`) })).toBeChecked();
  // The detail fields wait under "Advanced".
  expect(screen.getByText(de.splitConnAdvanced).closest('details')).not.toHaveAttribute('open');
  // An icon instead of the native marker (WebKitGTK draws that as an emoji square).
  const summary = screen.getByText(de.splitConnAdvanced).closest('summary')!;
  expect(summary).toHaveClass('list-none');
  expect(summary.querySelector('svg')).not.toBeNull();
  expect(screen.getByText(/Größe automatisch: 3 mm breit, 3,5 mm tief je Seite/)).toBeInTheDocument();
});

it('plans the positions, hands them to the preview and sends the same request', async () => {
  const onMarkers = vi.fn();
  const p = props();
  show(<ConnectorsPanel {...p} source={source} onPlane={vi.fn()} onMarkers={onMarkers} />);
  await waitFor(() => expect(screen.getByText(/2 Verbinder auf 1 Schnittflächen/)).toBeInTheDocument());
  expect(onMarkers).toHaveBeenLastCalledWith([{ point: [1, 2, 1], normal: [0, 0, 1], radiusMm: 1.5 }, { point: [3, 4, 1], normal: [0, 0, 1], radiusMm: 1.5 }]);
  fireEvent.click(setButton());
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ files: ['a.3mf', 'b.3mf', 'dowel.3mf'], withConnectors: true })));
  const [plan] = calls('plan_connectors');
  const [run] = calls('add_connectors');
  expect(run.args).toEqual(plan.args);
  expect(run.args).toEqual({
    parts: source.connectorParts.map(part => ({ input: `session:previous/${part.file}`, partId: part.partId, objectId: part.objectId, caps: part.caps })),
    pairs: [{ capA: 'cap-a', capB: 'cap-b' }],
    spec: { shape: 'cylinder', peg: 'partial', sizeMm: 3, lengthMm: 3.5, clearanceMm: 0.2, axialClearanceMm: 0.2 },
    count: { kind: 'area', cm2: 4 }, minWallMm: 1.2, minSpacingMm: 2,
  });
});

it('turns kind and fit into the engine settings', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindDowel}$`) }));
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnFitTight}$`) }));
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')).toHaveLength(1));
  expect(calls('add_connectors')[0].args).toMatchObject({ spec: { peg: 'body', clearanceMm: 0.1, axialClearanceMm: 0.1 } });
  expect(calls('add_connectors')[0].args).not.toHaveProperty('rim');
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindRim}$`) }));
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnFitLoose}$`) }));
  expect(screen.queryByLabelText(de.splitConnShape)).toBeNull();
  // Disabled while the first run is still being processed.
  await waitFor(() => expect(setButton()).toBeEnabled());
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')).toHaveLength(2));
  expect(calls('add_connectors')[1].args).toMatchObject({ spec: { shape: 'none' }, rim: { widthMm: 1.5, heightMm: 2, edgeDistanceMm: 1.5, clearanceMm: 0.3, axialClearanceMm: 0.3 } });
});

it('connects all faces of all parts in one run and keeps every part', async () => {
  show(<ConnectorsPanel {...props()} source={three} onPlane={vi.fn()} />);
  // The smallest face (20 × 20 mm) and the 10 mm thick parts set the size.
  expect(screen.getByText(/Größe automatisch: 4 mm breit, 4 mm tief je Seite/)).toBeInTheDocument();
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')).toHaveLength(1));
  const args = calls('add_connectors')[0].args as { parts: { partId: string }[]; pairs: unknown[] };
  expect(args.parts.map(part => part.partId)).toEqual(['a', 'b', 'c']);
  expect(args.pairs).toEqual([{ capA: 'ab', capB: 'ba' }, { capA: 'bc', capB: 'cb' }]);
  fireEvent.click(screen.getByLabelText(/Schnittfläche 1 · 9 cm²/));
  expect(screen.getByText(/1 von 2 Schnittflächen ausgewählt/)).toBeInTheDocument();
  // Disabled while the first run is still being processed.
  await waitFor(() => expect(setButton()).toBeEnabled());
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')).toHaveLength(2));
  const second = calls('add_connectors')[1].args as typeof args;
  expect(second.parts).toHaveLength(3);
  expect(second.pairs).toEqual([{ capA: 'bc', capB: 'cb' }]);
});

it('takes own values only after switching to them', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  expect(screen.getByLabelText(de.splitConnSize)).toBeDisabled();
  fireEvent.click(screen.getByLabelText(de.splitConnSizeCustom));
  fireEvent.change(screen.getByLabelText(de.splitConnSize), { target: { value: '6' } });
  fireEvent.change(screen.getByLabelText(de.splitConnClearance), { target: { value: '0.25' } });
  expect(screen.getByText(/Eigene Größe: 6 mm breit/)).toBeInTheDocument();
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')).toHaveLength(1));
  expect(calls('add_connectors')[0].args).toMatchObject({ spec: { sizeMm: 6, lengthMm: 3.5, clearanceMm: 0.25, axialClearanceMm: 0.25 } });
});

it('shows an engine refusal before calculating and blocks the run', async () => {
  const onMarkers = vi.fn();
  engine({ plan_connectors: () => Promise.reject({ message: 'splitterFailed', expected: true, params: ['splitterErrConnectorFaceTooSmall'] }) });
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} onMarkers={onMarkers} />);
  await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrConnectorFaceTooSmall));
  expect(onMarkers).toHaveBeenLastCalledWith(null);
  expect(setButton()).toBeDisabled();
  expect(calls('add_connectors')).toHaveLength(0);
});

it('does not plan while hidden', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} active={false} />);
  await new Promise(resolve => setTimeout(resolve, 400));
  expect(invoke).not.toHaveBeenCalled();
});

it('displays running and error states of the run', async () => {
  let reject!: (e: unknown) => void;
  engine({ add_connectors: () => new Promise((_, no) => { reject = no; }) });
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  fireEvent.click(setButton());
  await waitFor(() => expect(screen.getByRole('progressbar')).toBeInTheDocument());
  expect(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindDowel}$`) })).toBeDisabled();
  await act(async () => reject(failed));
  expect(screen.getAllByRole('alert')[0]).toHaveTextContent(de.splitterErrGeometryFailed);
  expect(setButton()).toBeEnabled();
});

it('after fitting: sends where every part lies and the printer, and says the parts go back on the bed', async () => {
  const placement = [0, -1, 0, 1, 0, 0, 0, 0, 1, 50, 60, 0];
  const fitted: FileSplitResult = { ...source, placedOnBed: true, connectorParts: source.connectorParts.map(part => ({ ...part, placement })),
    fit: { result: { runId: 'run', alreadyFits: false, parts: 2, plans: [], files: [] }, printerId: '91', marginMm: 3, upright: true, partGapMm: 4 } };
  const p = props();
  show(<ConnectorsPanel {...p} source={fitted} onPlane={vi.fn()} />);
  expect(screen.queryByText(de.splitConnAfterFit)).toBeNull();
  expect(screen.getByText(de.splitConnAfterFitBed)).toBeInTheDocument();
  await waitFor(() => expect(calls('plan_connectors')).toHaveLength(1));
  const [plan] = calls('plan_connectors');
  expect(plan.args).toEqual(expect.objectContaining({ printerId: '91', marginMm: 3, upright: true, partGapMm: 4,
    parts: fitted.connectorParts.map(part => ({ input: `session:previous/${part.file}`, partId: part.partId, objectId: part.objectId, caps: part.caps, placement })) }));
  fireEvent.click(setButton());
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ withConnectors: true })));
});

it('keeps the lock for parts on the bed that came without a fit plan', () => {
  show(<ConnectorsPanel {...props()} source={{ ...source, placedOnBed: true }} onPlane={vi.fn()} />);
  expect(screen.getByText(de.splitConnAfterFit)).toBeInTheDocument();
});

const lastPlan = () => calls('plan_connectors')[calls('plan_connectors').length - 1]?.args;
const axisRadio = (label: string) => screen.getByRole('radio', { name: new RegExp(`^${label}`) });
const tiltedPlan = { pairs: [{ ...planned.pairs[0], axis: [0.6, 0, 0.8], tiltDeg: 37 }] };
const collision = () => Promise.reject({ message: 'splitterFailed', expected: true, params: ['splitterErrConnectorCollision'] });

it('offers the direction only when the engine can tilt and the kind has a peg', () => {
  const { unmount } = show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  expect(screen.queryByText(de.splitConnAxis)).toBeNull();
  unmount();
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} canTilt />);
  expect(axisRadio(de.splitConnAxisNormal)).toBeChecked();
  expect(screen.queryByText(de.splitConnTiltAuto)).toBeNull();
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindDowel}$`) }));
  expect(axisRadio(de.splitConnAxisTilted)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindRim}$`) }));
  expect(screen.queryByText(de.splitConnAxis)).toBeNull();
});

it('sends a tilted axis, with the angle only when it is fixed, and never for the rim', async () => {
  engine({ plan_connectors: () => Promise.resolve({ sessionId: null, files: [], result: tiltedPlan }) });
  const onMarkers = vi.fn();
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} canTilt onMarkers={onMarkers} />);
  fireEvent.click(axisRadio(de.splitConnAxisTilted));
  await waitFor(() => expect(lastPlan()).toMatchObject({ axis: 'tilted' }));
  expect(lastPlan()).not.toHaveProperty('tiltDeg');
  await waitFor(() => expect(screen.getByText('Schräg um 37° – die Achse folgt dem Teil.')).toBeInTheDocument());
  expect(onMarkers).toHaveBeenLastCalledWith([expect.objectContaining({ axis: [0.6, 0, 0.8], lengthMm: 3.5 }), expect.objectContaining({ axis: [0.6, 0, 0.8] })]);
  fireEvent.click(screen.getByRole('radio', { name: de.splitConnTiltFixed }));
  fireEvent.change(screen.getByLabelText(de.splitConnTiltAngle, { selector: 'input[type=text]' }), { target: { value: '25' } });
  await waitFor(() => expect(lastPlan()).toMatchObject({ axis: 'tilted', tiltDeg: 25 }));
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')).toHaveLength(1));
  expect(calls('add_connectors')[0].args).toEqual(lastPlan());
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindRim}$`) }));
  await waitFor(() => expect(lastPlan()).toMatchObject({ spec: { shape: 'none' } }));
  expect(lastPlan()).not.toHaveProperty('axis');
  expect(lastPlan()).not.toHaveProperty('tiltDeg');
});

it('sends neither axis nor angle when the engine cannot tilt or the direction is straight', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  await waitFor(() => expect(calls('plan_connectors')).toHaveLength(1));
  expect(calls('plan_connectors')[0].args).not.toHaveProperty('axis');
  expect(calls('plan_connectors')[0].args).not.toHaveProperty('tiltDeg');
});

it('warns about the printing of steep pegs and of tilted dowels', async () => {
  engine({ plan_connectors: () => Promise.resolve({ sessionId: null, files: [], result: tiltedPlan }) });
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} canTilt />);
  fireEvent.click(axisRadio(de.splitConnAxisTilted));
  await waitFor(() => expect(screen.getByText(de.splitConnTiltPinNote)).toBeInTheDocument());
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(`^${de.splitConnKindDowel}$`) }));
  await waitFor(() => expect(screen.getByText(de.splitConnTiltDowelNote)).toBeInTheDocument());
  expect(screen.queryByText(de.splitConnTiltPinNote)).toBeNull();
});

it('offers "try tilted" after a collision and switches over', async () => {
  engine({ plan_connectors: () => calls('plan_connectors').some(c => c.args.axis === 'tilted') ? Promise.resolve({ sessionId: null, files: [], result: tiltedPlan }) : collision() });
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} canTilt />);
  const button = await screen.findByRole('button', { name: de.splitConnTryTilt });
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrConnectorCollision);
  fireEvent.click(button);
  expect(axisRadio(de.splitConnAxisTilted)).toBeChecked();
  expect(screen.getByRole('radio', { name: de.splitConnTiltAuto })).toBeChecked();
  await waitFor(() => expect(screen.getByText(/Schräg um 37°/)).toBeInTheDocument());
  expect(screen.queryByRole('button', { name: de.splitConnTryTilt })).toBeNull();
});

it('does not offer "try tilted" without the engine ability', async () => {
  engine({ plan_connectors: collision });
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrConnectorCollision));
  expect(screen.queryByRole('button', { name: de.splitConnTryTilt })).toBeNull();
});

it('blocks planning and setting for a bad fixed angle and accepts a comma decimal', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} canTilt />);
  fireEvent.click(axisRadio(de.splitConnAxisTilted));
  fireEvent.click(screen.getByRole('radio', { name: de.splitConnTiltFixed }));
  const angle = screen.getByRole('textbox', { name: de.splitConnTiltAngle });
  fireEvent.change(angle, { target: { value: 'abc' } });
  fireEvent.blur(angle);
  expect(setButton()).toBeDisabled();
  expect(screen.getByRole('status')).toHaveTextContent(de.splitInvalidNumber);
  fireEvent.submit(angle.closest('form')!);
  await new Promise(resolve => setTimeout(resolve, 400));
  expect(calls('plan_connectors')).toHaveLength(0);
  expect(calls('add_connectors')).toHaveLength(0);
  fireEvent.change(angle, { target: { value: '12,5' } });
  await waitFor(() => expect(lastPlan()).toMatchObject({ tiltDeg: 12.5 }));
  fireEvent.click(setButton());
  await waitFor(() => expect(calls('add_connectors')[0]?.args).toMatchObject({ tiltDeg: 12.5 }));
});

it('ignores a hidden invalid peg size for a rim', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  fireEvent.click(screen.getByLabelText(de.splitConnSizeCustom));
  fireEvent.change(screen.getByLabelText(de.splitConnSize), { target: { value: '99' } });
  expect(setButton()).toBeDisabled();
  expect(screen.getByText(de.splitConnAdvanced).closest('details')).toHaveAttribute('open');
  fireEvent.click(screen.getByRole('radio', { name: de.splitConnKindRim }));
  expect(setButton()).toBeEnabled();
  await waitFor(() => expect(lastPlan()).toMatchObject({ spec: { shape: 'none', sizeMm: 3 } }));
});

it('keeps invalid custom sizes local without sending a bad request', async () => {
  show(<ConnectorsPanel {...props()} source={source} onPlane={vi.fn()} />);
  fireEvent.click(screen.getByLabelText(de.splitConnSizeCustom));
  const size = screen.getByLabelText(de.splitConnSize);
  fireEvent.change(size, { target: { value: 'abc' } });
  fireEvent.blur(size);
  fireEvent.submit(size.closest('form')!);
  await act(async () => { await new Promise(resolve => setTimeout(resolve, 400)); });
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitInvalidNumber);
  expect(setButton()).toBeDisabled();
  expect(invoke).not.toHaveBeenCalled();
});
