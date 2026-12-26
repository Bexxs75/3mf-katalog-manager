import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { listFileImages } from '../lib/api/files';
import { clearModelImages, getModelImages, invalidateModelImages, MAX_ATTEMPTS, requestMissingModelImages, useModelImages } from './useModelImages';
vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn() }));
vi.mock('../lib/api/diagnostics', () => ({ getVerboseLogging: vi.fn(async () => ({ enabled: false })) }));
vi.mock('@tauri-apps/plugin-log', () => ({ debug: vi.fn(async () => {}), error: vi.fn(async () => {}), info: vi.fn(async () => {}) }));
beforeEach(() => {
  clearModelImages();
  vi.mocked(listFileImages).mockReset().mockImplementation(async ids => ids.map(id => ({ id, thumbnailImage: id, renderSnapshotImage: null, customImage: null })));
});
it('loads only requested IDs in batches of 50', async () => {
  const ids = Array.from({ length: 121 }, (_, i) => String(i));
  const { result } = renderHook(() => useModelImages(ids));
  await waitFor(() => expect(result.current.get('120')?.thumbnailImage).toBe('120'));
  expect(vi.mocked(listFileImages).mock.calls.map(([batch]) => batch.length)).toEqual([50, 50, 21]);
});
it('deduplicates consumers and reloads invalidated images', async () => {
  const first = renderHook(() => useModelImages(['a']));
  renderHook(() => useModelImages(['a']));
  await waitFor(() => expect(first.result.current.has('a')).toBe(true));
  expect(listFileImages).toHaveBeenCalledTimes(1);
  vi.mocked(listFileImages).mockResolvedValue([{ id: 'a', thumbnailImage: 'new', renderSnapshotImage: null, customImage: null }]);
  act(() => invalidateModelImages('a'));
  await waitFor(() => expect(first.result.current.get('a')?.thumbnailImage).toBe('new'));
});
it('keeps at most 600 entries, evicting the oldest', async () => {
  const ids = Array.from({ length: 650 }, (_, i) => String(i));
  renderHook(() => useModelImages(ids));
  await waitFor(() => expect(getModelImages('649')).toBeDefined());
  expect(getModelImages('0')).toBeUndefined();
  expect(getModelImages('49')).toBeUndefined();
  expect(getModelImages('50')).toBeDefined();
});
it('discards an invalidated in-flight response and fetches the replacement', async () => {
  let complete!: (value: Awaited<ReturnType<typeof listFileImages>>) => void;
  vi.mocked(listFileImages).mockImplementationOnce(() => new Promise(resolve => { complete = resolve; }));
  const { result } = renderHook(() => useModelImages(['racing']));
  await waitFor(() => expect(complete).toBeDefined());
  act(() => invalidateModelImages('racing'));
  act(() => complete([{ id: 'racing', thumbnailImage: 'old', renderSnapshotImage: null, customImage: null }]));
  await waitFor(() => expect(result.current.get('racing')?.thumbnailImage).toBe('racing'));
  expect(listFileImages).toHaveBeenCalledTimes(2);
});
it('cancels an idle request when its consumer unmounts', async () => {
  let idle!: IdleRequestCallback;
  const cancel = vi.fn();
  vi.stubGlobal('requestIdleCallback', (callback: IdleRequestCallback) => { idle = callback; return 7; });
  vi.stubGlobal('cancelIdleCallback', cancel);
  const { unmount } = renderHook(() => useModelImages(['cancelled']));
  unmount();
  expect(cancel).toHaveBeenCalledWith(7);
  act(() => idle({ didTimeout: false, timeRemaining: () => 20 }));
  expect(listFileImages).not.toHaveBeenCalled();
  vi.unstubAllGlobals();
});
it('asks again for entries the server deferred because of its size budget', async () => {
  vi.mocked(listFileImages)
    .mockResolvedValueOnce([
      { id: 'a', thumbnailImage: 'a', renderSnapshotImage: null, customImage: null },
      { id: 'b', thumbnailImage: null, renderSnapshotImage: null, customImage: null, deferred: true },
    ]);
  const { result } = renderHook(() => useModelImages(['a', 'b']));
  await waitFor(() => expect(result.current.get('b')?.thumbnailImage).toBe('b'));
  expect(result.current.get('a')?.thumbnailImage).toBe('a');
  expect(vi.mocked(listFileImages).mock.calls.map(([batch]) => batch)).toEqual([['a', 'b'], ['b']]);
  expect(result.current.get('b')?.deferred).toBeUndefined();
});

// Issue #103: a card must not stay without its picture when an answer fails or leaves IDs out.
it('asks again after a failed batch instead of leaving the card without picture', async () => {
  vi.mocked(listFileImages).mockRejectedValueOnce(new Error('busy'));
  const { result } = renderHook(() => useModelImages(['a', 'b']));
  await waitFor(() => expect(result.current.get('b')?.thumbnailImage).toBe('b'), { timeout: 2000 });
  expect(listFileImages).toHaveBeenCalledTimes(2);
});
it('asks again for IDs an answer left out', async () => {
  vi.mocked(listFileImages).mockResolvedValueOnce([{ id: 'a', thumbnailImage: 'a', renderSnapshotImage: null, customImage: null }]);
  const { result } = renderHook(() => useModelImages(['a', 'b']));
  await waitFor(() => expect(result.current.get('b')?.thumbnailImage).toBe('b'), { timeout: 2000 });
  expect(vi.mocked(listFileImages).mock.calls.map(([batch]) => batch)).toEqual([['a', 'b'], ['b']]);
});
it('does not lose an ID it skipped because another request carried it, when that request fails', async () => {
  let fail!: (error: Error) => void;
  vi.mocked(listFileImages).mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }));
  const first = renderHook(() => useModelImages(['x']));
  await waitFor(() => expect(fail).toBeDefined());
  first.unmount();
  const second = renderHook(() => useModelImages(['x']));
  // The second consumer starts while the first request is still open and skips 'x'.
  await new Promise(resolve => setTimeout(resolve, 50));
  await act(async () => { fail(new Error('gone')); });
  await waitFor(() => expect(second.result.current.get('x')?.thumbnailImage).toBe('x'), { timeout: 2000 });
});
it('gives up after MAX_ATTEMPTS for a picture that keeps missing', async () => {
  vi.mocked(listFileImages).mockImplementation(async ids => ids.filter(id => id !== 'never').map(id => ({ id, thumbnailImage: id, renderSnapshotImage: null, customImage: null })));
  const { result } = renderHook(() => useModelImages(['ok', 'never']));
  await waitFor(() => expect(result.current.get('ok')).toBeDefined());
  const askedForNever = () => vi.mocked(listFileImages).mock.calls.filter(([batch]) => batch.includes('never')).length;
  // All attempts first (the retry timers run late on a busy machine), then a quiet time in which no further one may follow.
  await waitFor(() => expect(askedForNever()).toBeGreaterThanOrEqual(MAX_ATTEMPTS), { timeout: 5000 });
  await new Promise(resolve => setTimeout(resolve, 2500));
  expect(askedForNever()).toBe(MAX_ATTEMPTS);
  expect(result.current.has('never')).toBe(false);
}, 15000);
it('traces requests, answers and gaps only while the diagnostics switch is on', async () => {
  const spy = vi.spyOn(console, 'debug').mockImplementation(() => {});
  try {
    renderHook(() => useModelImages(['quiet']));
    await waitFor(() => expect(getModelImages('quiet')).toBeDefined());
    expect(spy).not.toHaveBeenCalled();
    localStorage.setItem('katalog.debugImages', '1');
    vi.mocked(listFileImages).mockResolvedValueOnce([]);
    renderHook(() => useModelImages(['loud']));
    await waitFor(() => expect(spy.mock.calls.some(([line]) => String(line).includes('"missing":["loud"]'))).toBe(true));
    const lines = spy.mock.calls.map(([line]) => String(line));
    expect(lines.some(line => /^\[model-images\] \d{4}-\d\d-\d\dT.* request \{"ids":\["loud"\]\}$/.test(line))).toBe(true);
    expect(lines.some(line => line.includes('retry-scheduled'))).toBe(true);
  } finally {
    localStorage.removeItem('katalog.debugImages');
    spy.mockRestore();
  }
});

// Issue #103/#104: after a removal the list is replaced and the cards must get their pictures again, also those given up on.
it('asks again for pictures it gave up on, but not for the ones it already has (requestMissingModelImages)', async () => {
  let failing = false;
  vi.mocked(listFileImages).mockImplementation(async ids => {
    if (failing && ids.includes('late')) throw new Error('busy');
    return ids.map(id => ({ id, thumbnailImage: id, renderSnapshotImage: null, customImage: null }));
  });
  const { result } = renderHook(() => useModelImages(['have', 'late']));
  await waitFor(() => expect(result.current.get('have')).toBeDefined());
  // 'late' failed once the connection broke: clear only that one so it must be asked for again.
  failing = true;
  act(() => invalidateModelImages('late'));
  await waitFor(() => expect(vi.mocked(listFileImages).mock.calls.filter(([batch]) => batch.includes('late')).length).toBeGreaterThanOrEqual(1 + MAX_ATTEMPTS), { timeout: 4000 });
  await new Promise(resolve => setTimeout(resolve, 300));
  const settled = vi.mocked(listFileImages).mock.calls.length;
  expect(result.current.has('late')).toBe(false);
  failing = false;
  act(() => requestMissingModelImages());
  await waitFor(() => expect(result.current.get('late')?.thumbnailImage).toBe('late'));
  const asked = vi.mocked(listFileImages).mock.calls.slice(settled).flatMap(([batch]) => batch);
  expect(asked).toContain('late');
  expect(asked).not.toContain('have');
}, 8000);
