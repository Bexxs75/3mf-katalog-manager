import { afterEach, expect, it, vi } from 'vitest';
import { invoke } from '../transport';
import { runSplitOp } from './splitter';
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
