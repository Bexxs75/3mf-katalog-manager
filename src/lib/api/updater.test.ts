import { describe, expect, it, vi, beforeEach } from 'vitest';
import { invoke, Channel } from '@tauri-apps/api/core';
import * as api from './updater';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage: unknown;
  },
}));

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

describe('updater api', () => {
  it('checkAppUpdate calls check_app_update and returns the result', async () => {
    const info = {
      currentVersion: '0.15.0',
      availableVersion: '0.15.1',
      releaseUrl: 'https://github.com/Bexxs75/3mf-katalog-manager/releases/tag/v0.15.1',
      canInstall: true,
      lastUpdate: null,
    };
    vi.mocked(invoke).mockResolvedValue(info);
    const actual = await api.checkAppUpdate();
    expect(invoke).toHaveBeenCalledWith('check_app_update');
    expect(actual).toEqual(info);
  });

  it('downloadAppUpdate calls download_app_update with a channel wired to the callback', async () => {
    vi.mocked(invoke).mockResolvedValue('0.15.1');
    const onProgress = vi.fn();
    const actual = await api.downloadAppUpdate(onProgress);
    expect(actual).toBe('0.15.1');
    expect(invoke).toHaveBeenCalledWith('download_app_update', { onProgress: expect.any(Channel) });
    const [, args] = vi.mocked(invoke).mock.calls[0];
    const channel = (args as { onProgress: InstanceType<typeof Channel> }).onProgress;
    expect(channel.onmessage).toBe(onProgress);
  });

  it('discardAppUpdate calls discard_app_update', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await api.discardAppUpdate();
    expect(invoke).toHaveBeenCalledWith('discard_app_update');
  });

  it('installAppUpdate calls install_app_update', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    await api.installAppUpdate();
    expect(invoke).toHaveBeenCalledWith('install_app_update');
  });
});

it.each([false, true])('flushes pending preferences before install, bounding stalled storage (%s)', async stalled => {
  const { initializeUiSettings, uiSettings } = await import('../uiSettings');
  vi.stubGlobal('__TAURI_INTERNALS__', {});
  vi.doMock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested: async () => () => {} }) }));
  vi.useFakeTimers();
  try {
    let saved!: () => void;
    vi.mocked(invoke).mockImplementation(command => command === 'get_ui_settings'
      ? Promise.resolve({ schema_version: 1, migrated_from_webview: true, values: {} })
      : command === 'set_ui_setting' ? new Promise<void>(resolve => { saved = resolve; }) : Promise.resolve());
    await initializeUiSettings();
    uiSettings.setItem('3mf-katalog-sidebar-width', '310');
    const installing = api.installAppUpdate();
    await vi.advanceTimersByTimeAsync(0);
    expect(invoke).toHaveBeenCalledWith('set_ui_setting', { key: '3mf-katalog-sidebar-width', value: '310', rev: expect.any(Number), source: 'main' });
    expect(invoke).not.toHaveBeenCalledWith('install_app_update');
    if (stalled) await vi.advanceTimersByTimeAsync(1500); else saved();
    await installing;
    expect(invoke).toHaveBeenCalledWith('install_app_update');
  } finally { vi.useRealTimers(); vi.unstubAllGlobals(); vi.doUnmock('@tauri-apps/api/window'); }
});
