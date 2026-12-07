import { afterEach, expect, it, vi } from 'vitest';
import { invoke } from '../transport';
import { cutPlane, describeSplitModel, getSplitGeometry, getSplitterModelGeometry, listSplitFigures, runSplitOp } from './splitter';
vi.mock('../transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
afterEach(() => { vi.unstubAllEnvs(); vi.clearAllMocks(); });
it('uses a Tauri progress channel and preserves the file index order', async () => {
  const response = { sessionId: 's', files: ['z.3mf', 'a.3mf'], result: {} };
  vi.mocked(invoke).mockResolvedValue(response);
  const onProgress = vi.fn();
  expect(await runSplitOp('42', 'simplify_mesh', { keepPercent: 30 }, onProgress)).toEqual(response);
  expect(invoke).toHaveBeenCalledWith('splitter_run', { fileId: '42', op: 'simplify_mesh', args: { keepPercent: 30 }, onProgress: expect.objectContaining({ onmessage: onProgress }) });
});
it('does not invoke desktop commands on the web', async () => {
  vi.stubEnv('VITE_TARGET', 'web');
  await expect(runSplitOp('42', 'check_mesh', {}, vi.fn())).rejects.toEqual({ message: 'addonUnavailable', expected: true });
  expect(invoke).not.toHaveBeenCalled();
});

it('loads session geometry via the binary command and rejects it on the web', async () => {
  const buffer = new ArrayBuffer(8);
  vi.mocked(invoke).mockResolvedValue(buffer);
  expect(await getSplitGeometry('session', 'part.3mf')).toBe(buffer);
  expect(invoke).toHaveBeenCalledWith('splitter_session_geometry', { sessionId: 'session', file: 'part.3mf' });
  expect(await getSplitGeometry('session', 'part.3mf', 500_000)).toBe(buffer);
  expect(invoke).toHaveBeenCalledWith('splitter_session_geometry', { sessionId: 'session', file: 'part.3mf', budget: 500_000 });
  vi.clearAllMocks();
  vi.stubEnv('VITE_TARGET', 'web');
  await expect(getSplitGeometry('session', 'part.3mf')).rejects.toEqual({ message: 'addonUnavailable', expected: true });
  expect(invoke).not.toHaveBeenCalled();
});

it('loads the model for the splitter view through its own command, never on the web', async () => {
  const buffer = new ArrayBuffer(8);
  vi.mocked(invoke).mockResolvedValue(buffer);
  expect(await getSplitterModelGeometry('42')).toBe(buffer);
  expect(invoke).toHaveBeenCalledWith('splitter_model_geometry', { fileId: '42' });
  vi.clearAllMocks();
  vi.stubEnv('VITE_TARGET', 'web');
  await expect(getSplitterModelGeometry('42')).rejects.toEqual({ message: 'addonUnavailable', expected: true });
  expect(invoke).not.toHaveBeenCalled();
});

it('limits a cut or an operation to figures only when some are chosen, and lists the figures', async () => {
  vi.mocked(invoke).mockReset().mockResolvedValue([]);
  await cutPlane('7', [], true, () => {}, [4]);
  expect(invoke).toHaveBeenLastCalledWith('splitter_cut_plane', expect.objectContaining({ fileId: '7', objectIds: [4] }));
  await cutPlane('7', [], true, () => {}, []);
  expect(vi.mocked(invoke).mock.lastCall?.[1]).not.toHaveProperty('objectIds');
  await runSplitOp('7', 'check_mesh', {}, () => {}, [3, 6]);
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'check_mesh', objectIds: [3, 6] }));
  await runSplitOp('7', 'check_mesh', {}, () => {});
  expect(vi.mocked(invoke).mock.lastCall?.[1]).not.toHaveProperty('objectIds');
  await listSplitFigures('7');
  expect(invoke).toHaveBeenLastCalledWith('splitter_list_objects', { fileId: '7' });
});

it('describes the model through the typed command and resolves to nothing on the web', async () => {
  const answer = { objectCount: 1, complete: true, objectsSkipped: 0, triangles: 12, sizeMm: [1, 2, 3], bodies: 1, watertight: true, filaments: [], suggestions: [], objects: [] };
  vi.mocked(invoke).mockResolvedValue(answer);
  expect(await describeSplitModel('42', 'p1')).toBe(answer);
  expect(invoke).toHaveBeenCalledWith('splitter_describe_model', { fileId: '42', printerId: 'p1', marginMm: null });
  await describeSplitModel('42');
  expect(invoke).toHaveBeenLastCalledWith('splitter_describe_model', { fileId: '42', printerId: null, marginMm: null });
  vi.clearAllMocks();
  vi.stubEnv('VITE_TARGET', 'web');
  expect(await describeSplitModel('42', 'p1')).toBeNull();
  expect(invoke).not.toHaveBeenCalled();
});
