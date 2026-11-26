import { act, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RuntimeEnvironmentProvider } from './useRuntimeEnvironment';
import { publishAddonStatus, resetAddonStatusForTests, startAddonInstall, useAddonReady, useAddonStatus } from './useAddonStatus';
import * as api from '../lib/api/addons';
import type { AddonStatus } from '../lib/api/addons';

vi.mock('../lib/api/addons', async importOriginal => ({
  ...(await importOriginal<typeof import('../lib/api/addons')>()),
  getAddonStatus: vi.fn(), installAddon: vi.fn(),
}));

const status = (patch: Partial<AddonStatus> = {}): AddonStatus => ({
  available: true, state: 'notInstalled', installedVersion: null, appVersion: '0.20.0', sizeBytes: null, installing: false, ...patch,
});

beforeEach(() => {
  resetAddonStatusForTests();
  vi.mocked(api.getAddonStatus).mockReset().mockResolvedValue(status());
  vi.mocked(api.installAddon).mockReset();
});
afterEach(() => vi.unstubAllEnvs());

describe('useAddonStatus', () => {
  it('does not ask the backend before something uses it', () => {
    expect(api.getAddonStatus).not.toHaveBeenCalled();
  });

  it('loads on first use and shares one answer and one request between users', async () => {
    const first = renderHook(() => useAddonStatus());
    const second = renderHook(() => useAddonStatus());
    expect(first.result.current.status).toBeNull();
    await waitFor(() => expect(first.result.current.status?.state).toBe('notInstalled'));
    expect(second.result.current.status?.state).toBe('notInstalled');
    expect(api.getAddonStatus).toHaveBeenCalledTimes(1);
    renderHook(() => useAddonStatus());
    expect(api.getAddonStatus).toHaveBeenCalledTimes(1);
  });

  it('tells every user when the status changes', async () => {
    const first = renderHook(() => useAddonReady());
    const second = renderHook(() => useAddonStatus());
    await waitFor(() => expect(second.result.current.status).not.toBeNull());
    expect(first.result.current).toBe(false);
    act(() => publishAddonStatus(status({ state: 'installed', installedVersion: '0.20.0' })));
    expect(first.result.current).toBe(true);
    expect(second.result.current.status?.state).toBe('installed');
  });

  it('keeps the error and does not retry on its own', async () => {
    vi.mocked(api.getAddonStatus).mockRejectedValue({ message: 'addonUnavailable', expected: true });
    const { result } = renderHook(() => useAddonStatus());
    await waitFor(() => expect(result.current.error?.message).toBe('addonUnavailable'));
    expect(api.getAddonStatus).toHaveBeenCalledTimes(1);
    vi.mocked(api.getAddonStatus).mockResolvedValue(status({ state: 'installed' }));
    await act(async () => { await result.current.refresh(); });
    expect(result.current.status?.state).toBe('installed');
    expect(result.current.error).toBeNull();
  });

  it('never asks in the web build and reports "unavailable"', () => {
    vi.stubEnv('VITE_TARGET', 'web');
    const { result } = renderHook(() => useAddonStatus());
    expect(result.current.status).toMatchObject({ available: false });
    expect(api.getAddonStatus).not.toHaveBeenCalled();
  });

  it('never asks in a container and reports "unavailable"', () => {
    const wrapper = ({ children }: { children: ReactNode }) => <RuntimeEnvironmentProvider value={{ container: true }}>{children}</RuntimeEnvironmentProvider>;
    const { result } = renderHook(() => useAddonStatus(), { wrapper });
    expect(result.current.status).toMatchObject({ available: false });
    expect(api.getAddonStatus).not.toHaveBeenCalled();
  });
});

describe('startAddonInstall', () => {
  it('publishes progress and the final status to everyone', async () => {
    vi.mocked(api.installAddon).mockImplementation(async onProgress => {
      onProgress({ phase: 'download', done: 5, total: 10 });
      return status({ state: 'installed', installedVersion: '0.20.0' });
    });
    const { result } = renderHook(() => useAddonStatus());
    await waitFor(() => expect(result.current.status).not.toBeNull());
    await act(async () => { await startAddonInstall(); });
    expect(result.current.installing).toBe(false);
    expect(result.current.progress).toBeNull();
    expect(result.current.status?.state).toBe('installed');
  });

  it('shows the running install to a user that appears meanwhile, and refreshes after a failure', async () => {
    let fail!: (error: unknown) => void;
    vi.mocked(api.installAddon).mockImplementation((onProgress) => {
      onProgress({ phase: 'verify', done: 0, total: null });
      return new Promise((_, reject) => { fail = reject; });
    });
    const early = renderHook(() => useAddonStatus());
    await waitFor(() => expect(early.result.current.status).not.toBeNull());
    let done!: Promise<void>;
    act(() => { done = startAddonInstall().catch(() => undefined); });
    const late = renderHook(() => useAddonStatus());
    expect(late.result.current.installing).toBe(true);
    expect(late.result.current.progress?.phase).toBe('verify');
    await act(async () => { fail({ message: 'cancelled', expected: true }); await done; });
    expect(late.result.current.installing).toBe(false);
    await waitFor(() => expect(api.getAddonStatus).toHaveBeenCalledTimes(2));
  });
});
