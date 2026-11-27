import { act, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RuntimeEnvironmentProvider } from './useRuntimeEnvironment';
import { publishAddonStatus, resetAddonStatusForTests, useAddonReady, useAddonStatus } from './useAddonStatus';
import * as api from '../lib/api/addons';
import type { AddonStatus } from '../lib/api/addons';

vi.mock('../lib/api/addons', async importOriginal => ({
  ...(await importOriginal<typeof import('../lib/api/addons')>()),
  getAddonStatus: vi.fn(),
}));

const status = (patch: Partial<AddonStatus> = {}): AddonStatus => ({
  available: true, state: 'notInstalled', installedVersion: null, appVersion: '0.20.0', sizeBytes: null, installing: false, ...patch,
});

beforeEach(() => {
  resetAddonStatusForTests();
  vi.mocked(api.getAddonStatus).mockReset().mockResolvedValue(status());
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

  it('asks the backend in a container like on the desktop', async () => {
    vi.mocked(api.getAddonStatus).mockResolvedValue(status({ available: true, state: 'installed' }));
    const wrapper = ({ children }: { children: ReactNode }) => <RuntimeEnvironmentProvider value={{ container: true }}>{children}</RuntimeEnvironmentProvider>;
    const { result } = renderHook(() => useAddonStatus(), { wrapper });
    await waitFor(() => expect(result.current.status).toMatchObject({ available: true, state: 'installed' }));
    expect(api.getAddonStatus).toHaveBeenCalledTimes(1);
  });
});
