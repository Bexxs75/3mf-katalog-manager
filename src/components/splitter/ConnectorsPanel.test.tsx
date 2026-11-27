import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { ConnectorsPanel } from './ConnectorsPanel';
import { failed, props, show, source } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });

it('links to plane cutting when no session exists', () => {
  const onPlane = vi.fn();
  show(<ConnectorsPanel {...props()} source={null} chosen={new Set()} onPlane={onPlane} />);
  expect(screen.getByText(de.splitFirstCut)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: de.splitToolPlane }));
  expect(onPlane).toHaveBeenCalledOnce();
  expect(invoke).not.toHaveBeenCalled();
});

it('does not invent cap IDs or filenames for the old DTO', () => {
  show(<ConnectorsPanel {...props()} source={{ sessionId: 'old', backend: 'kernel', exact: true, capped: true, parts: [0, 1].map(index => ({ index, triangles: 10, volumeMm3: 10, bboxMin: [0, 0, 0], bboxMax: [1, 1, 1], sides: [], watertight: true })) }} chosen={new Set([0, 1])} onPlane={vi.fn()} />);
  expect(screen.getByLabelText(de.splitPartA)).toHaveValue('0');
  expect(screen.getByLabelText(de.splitPartB)).toHaveValue('1');
  expect(screen.getByText(de.splitCapsMissing)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: de.splitSetConnectors })).toBeDisabled();
});

it('sends session paths, actual cap pairs and connector parameters', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: 'connected', files: ['a.3mf', 'b.3mf', 'dowel.3mf'], result: {} });
  const p = props();
  show(<ConnectorsPanel {...p} source={source} chosen={new Set([0, 1])} onPlane={vi.fn()} />);
  expect(screen.queryByText('cap-a ↔ cap-b')).toBeNull();
  expect(screen.getByLabelText(/Schnittfläche 1 · 1 cm² · Teil 2 ↔ Teil 1/)).toBeChecked();
  fireEvent.change(screen.getByLabelText(de.splitConnShape), { target: { value: 'triangular_prism' } });
  fireEvent.change(screen.getByLabelText(de.splitConnPeg), { target: { value: 'body' } });
  fireEvent.change(screen.getByLabelText(de.splitConnClearance), { target: { value: '0.3' } });
  fireEvent.change(screen.getByLabelText(de.splitConnAxialClearance), { target: { value: '0.4' } });
  fireEvent.click(screen.getByLabelText(de.splitConnFixed));
  fireEvent.change(screen.getByRole('spinbutton', { name: de.splitConnCount }), { target: { value: '3' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ files: ['a.3mf', 'b.3mf', 'dowel.3mf'] })));
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ fileId: '7', op: 'add_connectors', args: {
    parts: source.connectorParts.map(part => ({ input: `session:previous/${part.file}`, partId: part.partId, objectId: part.objectId, caps: part.caps })),
    pairs: [{ capA: 'cap-a', capB: 'cap-b' }], spec: { shape: 'triangular_prism', peg: 'body', sizeMm: 5, lengthMm: 5, clearanceMm: 0.3, axialClearanceMm: 0.4 }, count: { kind: 'fixed', count: 3 }, minWallMm: 1.2, minSpacingMm: 2,
  } }));
});

it('blocks duplicate parts and displays running/error states for automatic placement', async () => {
  let reject!: (e: unknown) => void;
  vi.mocked(invoke).mockImplementation(() => new Promise((_, no) => { reject = no; }));
  show(<ConnectorsPanel {...props()} source={source} chosen={new Set([0, 1])} onPlane={vi.fn()} />);
  fireEvent.change(screen.getByLabelText(de.splitPartB), { target: { value: '0' } });
  expect(screen.getByRole('button', { name: de.splitSetConnectors })).toBeDisabled();
  fireEvent.change(screen.getByLabelText(de.splitPartB), { target: { value: '1' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitConnShape)).toBeDisabled();
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ args: expect.objectContaining({ count: { kind: 'area', cm2: 4 } }) }));
  await act(async () => reject(failed));
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  expect(screen.getByRole('button', { name: de.splitSetConnectors })).toBeEnabled();
});

it('selects multiple readable cap pairs by default and sends only checked pairs', async () => {
  const multi = { ...source, connectorParts: source.connectorParts.map((part, index) => ({ ...part, caps: [...part.caps, {
    ...part.caps[0], capId: index ? 'cap-d' : 'cap-c', areaMm2: 3600,
    pair: { partId: index ? 'a' : 'b', capId: index ? 'cap-c' : 'cap-d' },
  }] })), fileInfo: source.files.map(file => ({ file, triangles: 20, sizeMm: [20, 20, 4] as [number, number, number] })) };
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: {} });
  show(<ConnectorsPanel {...props()} source={multi} chosen={new Set([0, 1])} onPlane={vi.fn()} />);
  expect(screen.getByLabelText(/Schnittfläche 2 · 36 cm²/)).toBeChecked();
  expect(screen.getByText(de.splitConnLengthWarning)).toBeVisible();
  fireEvent.change(screen.getByLabelText(de.splitConnSize), { target: { value: '8' } });
  expect(screen.getByText(de.splitConnSizeWarning)).toBeVisible();
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitSetConnectors })).toBeEnabled());
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ args: expect.objectContaining({
    pairs: [{ capA: 'cap-a', capB: 'cap-b' }, { capA: 'cap-c', capB: 'cap-d' }],
    spec: expect.objectContaining({ clearanceMm: 0.2, axialClearanceMm: 0.2 }),
  }) }));
  fireEvent.click(screen.getByLabelText(/Schnittfläche 1/));
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  await waitFor(() => expect(screen.getByRole('button', { name: de.splitSetConnectors })).toBeEnabled());
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ args: expect.objectContaining({ pairs: [{ capA: 'cap-c', capB: 'cap-d' }] }) }));
  fireEvent.click(screen.getByLabelText(/Schnittfläche 2/));
  expect(screen.getByRole('button', { name: de.splitSetConnectors })).toBeDisabled();
});

it('sends a rim without connectors as shape none and hides the connector fields', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: 'rim', files: ['a.3mf', 'b.3mf'], result: {} });
  const p = props();
  show(<ConnectorsPanel {...p} source={source} chosen={new Set([0, 1])} onPlane={vi.fn()} />);
  fireEvent.change(screen.getByLabelText(de.splitJoint), { target: { value: 'rim' } });
  expect(screen.queryByLabelText(de.splitConnShape)).toBeNull();
  fireEvent.change(screen.getByLabelText(de.splitRimEdge), { target: { value: '2' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSetConnectors }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ files: ['a.3mf', 'b.3mf'] })));
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'add_connectors', args: expect.objectContaining({
    spec: expect.objectContaining({ shape: 'none' }),
    rim: { widthMm: 1.6, heightMm: 2, edgeDistanceMm: 2, clearanceMm: 0.2, axialClearanceMm: 0.2 },
  }) }));
});
