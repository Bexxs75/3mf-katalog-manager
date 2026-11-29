import { fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { PartCheckPanel } from './PartCheckPanel';
import { props, show } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });
const closed = { sessionId: null, files: [], result: { objects: [{ objectId: 1, report: { holes: [], open_edges: { count: 0 }, parts: [{}], self_intersections: null, watertight: true } }] } };
const open = { sessionId: null, files: [], result: { objects: [{ objectId: 1, report: { holes: [{}], open_edges: { count: 4 }, parts: [{}], self_intersections: null, watertight: false } }] } };

it('checks every part of a result by its session file and repairs one of them', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(closed).mockResolvedValueOnce(open).mockResolvedValueOnce({ sessionId: 'fixed', files: ['b.3mf'], result: {} });
  const p = props();
  show(<PartCheckPanel {...p} sessionId="s1" files={['a.3mf', 'b.3mf']} disabled={false} />);
  fireEvent.click(screen.getByRole('button', { name: de.splitPartsCheck }));
  await screen.findByText('b.3mf');
  expect(invoke).toHaveBeenNthCalledWith(1, 'splitter_run', expect.objectContaining({ op: 'check_mesh', args: { input: 'session:s1/a.3mf' } }));
  expect(invoke).toHaveBeenNthCalledWith(2, 'splitter_run', expect.objectContaining({ op: 'check_mesh', args: { input: 'session:s1/b.3mf' } }));
  expect(screen.getByText(de.splitPartStatusOk)).toBeInTheDocument();
  expect(screen.getAllByRole('button', { name: de.splitRepairPart })).toHaveLength(1);
  fireEvent.click(screen.getByRole('button', { name: de.splitRepairPart }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ sessionId: 'fixed', files: ['b.3mf'] })));
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'repair_mesh', args: { input: 'session:s1/b.3mf', holeFill: 'all', minPartVolume: null } }));
});
