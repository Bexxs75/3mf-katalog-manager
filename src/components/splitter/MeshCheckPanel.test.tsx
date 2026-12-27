import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { LanguageProviderWithDiagnostics } from '../../test/renderWithDiagnostics';
import { MeshCheckPanel } from './MeshCheckPanel';
import { failed, props, show } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });
const report = { sessionId: null, files: [], result: { objects: [{ objectId: 42, report: { holes: [{}, {}], open_edges: { count: 6 }, parts: [{}, {}], self_intersections: null, watertight: false } }] } };
const open = () => { const p = props(); show(<MeshCheckPanel {...p} disabled={false} />); return p; };

it('renders the native snake_case check report and repairs with camelCase arguments', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(report).mockResolvedValueOnce({ sessionId: 'repair', files: ['repaired.3mf'], result: {} });
  const p = open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  await screen.findByText(de.splitHoles);
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'check_mesh', args: {} }));
  expect(screen.getByText(de.splitOpenEdges).nextSibling).toHaveTextContent('6');
  expect(screen.getByText(de.splitLooseParts).nextSibling).toHaveTextContent('1');
  expect(screen.getByText(de.splitIntersections).nextSibling).toHaveTextContent(de.splitNotChecked);
  expect(screen.getByText(de.splitWatertight).nextSibling).toHaveTextContent(de.splitNo);
  fireEvent.click(screen.getByLabelText(de.splitFillHoles));
  fireEvent.click(screen.getByLabelText(de.splitRemoveSmall));
  fireEvent.change(screen.getByLabelText(de.splitMinVolume), { target: { value: '2.5' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitRepair }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ sessionId: 'repair', files: ['repaired.3mf'] })));
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'repair_mesh', args: { holeFill: 'none', minPartVolume: 2.5 } }));
});

it('simplifies by the percentage of triangles retained', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(report).mockResolvedValueOnce({ sessionId: 'simple', files: ['simple.3mf'], result: {} });
  const p = open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  await screen.findByText(de.splitHoles);
  fireEvent.change(screen.getByLabelText(de.splitKeepTriangles), { target: { value: '25' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSimplify }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledOnce());
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'simplify_mesh', args: { keepPercent: 25 } }));
});

it('shows empty, running and error states and allows retry', async () => {
  let reject!: (e: unknown) => void;
  vi.mocked(invoke).mockImplementationOnce(() => new Promise((_, no) => { reject = no; })).mockResolvedValueOnce({ sessionId: null, files: [], result: { objects: [] } });
  open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: de.splitCheckModel })).toBeDisabled();
  await act(async () => reject(failed));
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(await screen.findByText(de.splitCheckEmpty)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: de.splitRepair })).toBeDisabled();
});

const closed = { sessionId: null, files: [], result: { objects: [{ objectId: 1, report: { holes: [], open_edges: { count: 0 }, parts: [{}], self_intersections: { count: 0 }, watertight: true } }] } };

it('says in one sentence that the model is fine and offers no repair', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(closed);
  open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(await screen.findByText(de.splitCheckGreen)).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: de.splitRepairContinue })).toBeNull();
});

it('says the model is open with the counts and repairs and continues in one click', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(report).mockResolvedValueOnce({ sessionId: 'repair', files: ['repaired.3mf'], result: {} });
  const p = open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(await screen.findByText(de.splitCheckRed.replace('{0}', '2').replace('{1}', '6'))).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: de.splitRepairContinue }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ sessionId: 'repair' })));
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'repair_mesh', args: { holeFill: 'all', minPartVolume: null } }));
});

it('runs a check when asked from outside', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(closed);
  const p = props();
  const view = show(<MeshCheckPanel {...p} disabled={false} runSignal={0} />);
  expect(invoke).not.toHaveBeenCalled();
  view.rerender(<LanguageProviderWithDiagnostics><MeshCheckPanel {...p} disabled={false} runSignal={1} /></LanguageProviderWithDiagnostics>);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'check_mesh' })));
});

it('blocks both repair buttons for invalid volume until corrected or unchecked', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(report);
  open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  fireEvent.click(await screen.findByLabelText(de.splitRemoveSmall));
  const volume = screen.getByLabelText(de.splitMinVolume);
  fireEvent.change(volume, { target: { value: 'abc' } });
  fireEvent.blur(volume);
  expect(screen.getByRole('button', { name: de.splitRepairContinue })).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitRepair })).toBeDisabled();
  fireEvent.submit(volume.closest('form')!);
  expect(invoke).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByLabelText(de.splitRemoveSmall));
  expect(screen.getByRole('button', { name: de.splitRepairContinue })).toBeEnabled();
});

it('explains an unclosed mesh without blaming self-intersections', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ ...closed, result: { objects: [{ objectId: 1, report: { ...closed.result.objects[0].report, watertight: false } }] } });
  open();
  fireEvent.click(screen.getByRole('button', { name: de.splitCheckModel }));
  expect(await screen.findByText(de.splitCheckUnclean)).toHaveTextContent('benachbarte Flächen');
  expect(de.splitCheckUnclean).not.toContain('Selbstüberschneidungen');
});
