import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, render } from '@testing-library/react';
import { SettingsWindowHost, type SettingsWindowActions } from './SettingsWindowHost';
import { IDLE_REREAD_STATE, PrintDataRereadContext } from '../hooks/usePrintDataReread';
import type { UpdaterView } from '../hooks/useUpdater';
import { resetSettingsBaseline, captureUiSettingsBaseline } from '../lib/settingsSession';

type Handler = (event: { payload: unknown }) => void;
const bus = vi.hoisted(() => ({ handlers: new Map<string, Set<(event: { payload: unknown }) => void>>(), emitted: [] as [string, any][] }));
vi.mock('../lib/events', () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    const set = bus.handlers.get(name) ?? new Set<Handler>();
    bus.handlers.set(name, set);
    set.add(handler);
    return () => { set.delete(handler); };
  }),
  emit: vi.fn(async (name: string, payload?: unknown) => { bus.emitted.push([name, payload]); }),
}));

const fire = (name: string, payload?: unknown) => act(() => { for (const handler of [...(bus.handlers.get(name) ?? [])]) handler({ payload }); });
const states = () => bus.emitted.filter(([name]) => name === 'settings-main-state').map(([, payload]) => payload);
const facts = { modelCount: 5, folderCount: 2, cleanupScanning: false, cleanupError: null, sort: 'name' as const, sortDirection: 'asc' as const, importActive: false };

function actions(): SettingsWindowActions {
  return {
    openPrinters: vi.fn(), openTips: vi.fn(), openWhatsNew: vi.fn(), openCatalogSetup: vi.fn(), openSlicerInbox: vi.fn(),
    scanCatalogIssues: vi.fn(), checkSourceFolders: vi.fn(), catalogResetDone: vi.fn(), reload: vi.fn(), setSort: vi.fn(), setSortDirection: vi.fn(),
  };
}
const updater = (): UpdaterView => ({
  currentVersion: '0.20.0', info: null, phase: 'idle', progress: null, error: null, notesError: null, dismissed: false, preview: false,
  checkNow: vi.fn(), startUpdate: vi.fn(), install: vi.fn(), retry: vi.fn(), later: vi.fn(), dismiss: vi.fn(), openNotes: vi.fn(), channelChanged: vi.fn(),
});
const reread = { state: IDLE_REREAD_STATE, start: vi.fn(() => 'started' as const), cancel: vi.fn(), dismiss: vi.fn() };

async function setup(overrides: { facts?: typeof facts; onBackendChange?: () => void; update?: UpdaterView } = {}) {
  const run = actions();
  const update = overrides.update ?? updater();
  const onBackendChange = overrides.onBackendChange ?? vi.fn();
  const element = (f: typeof facts) => (
    <PrintDataRereadContext.Provider value={reread}><SettingsWindowHost facts={f} actions={run} update={update} onBackendChange={onBackendChange} /></PrintDataRereadContext.Provider>
  );
  const view = render(element(overrides.facts ?? facts));
  await act(async () => {});
  return { run, update, onBackendChange, rerender: (f: typeof facts) => view.rerender(element(f)) };
}

beforeEach(() => {
  bus.handlers.clear(); bus.emitted.length = 0;
  Object.values(reread).forEach(fn => { if (typeof fn === 'function' && 'mockClear' in fn) (fn as ReturnType<typeof vi.fn>).mockClear(); });
  resetSettingsBaseline();
  localStorage.clear();
});

describe('hands the main window\'s facts to the settings window', () => {
  it('says nothing until a settings window reports itself, then answers with the facts and the start baseline', async () => {
    localStorage.setItem('3mf-katalog-theme', 'dark');
    captureUiSettingsBaseline();
    await setup();
    expect(states()).toEqual([]);
    fire('settings-ready');
    expect(states()).toHaveLength(1);
    expect(states()[0]).toMatchObject({ modelCount: 5, folderCount: 2, cleanupScanning: false, sort: 'name', sortDirection: 'asc', importActive: false, reread: IDLE_REREAD_STATE });
    expect(states()[0].baseline).toContainEqual(['theme', 'dark']);
  });

  it('starts every new settings window from the values in effect now, not from those of the app start', async () => {
    localStorage.setItem('3mf-katalog-density', 'compact');
    captureUiSettingsBaseline();
    await setup();
    localStorage.setItem('3mf-katalog-density', 'comfort'); // changed in an earlier settings window
    fire('settings-ready');
    await act(async () => {});
    const all = states();
    const last = all[all.length - 1];
    expect(last.baseline).toContainEqual(['density', 'comfort']);
    expect(last.baseline).not.toContainEqual(['density', 'compact']);
  });

  it('hands over every change of the facts afterwards, and nothing when they stay the same', async () => {
    const view = await setup();
    fire('settings-ready');
    view.rerender({ ...facts });
    expect(states()).toHaveLength(1);
    view.rerender({ ...facts, modelCount: 6 });
    expect(states()).toHaveLength(2);
    expect(states()[1].modelCount).toBe(6);
  });

  it('answers every new "ready" again, because a reopened settings window starts from nothing', async () => {
    await setup();
    fire('settings-ready');
    fire('settings-ready');
    expect(states()).toHaveLength(2);
  });
});

describe('does what the settings window asks', () => {
  it.each([
    ['open-printers', 'openPrinters'], ['open-tips', 'openTips'], ['open-whats-new', 'openWhatsNew'], ['open-catalog-setup', 'openCatalogSetup'],
    ['open-slicer-inbox', 'openSlicerInbox'], ['scan-catalog-issues', 'scanCatalogIssues'], ['check-source-folders', 'checkSourceFolders'],
    ['catalog-reset-done', 'catalogResetDone'], ['reload-main', 'reload'],
  ] as const)('%s runs %s once', async (action, method) => {
    const { run } = await setup();
    fire('settings-action', { action });
    expect(run[method]).toHaveBeenCalledTimes(1);
    for (const other of Object.keys(run) as (keyof SettingsWindowActions)[]) if (other !== method) expect(run[other]).not.toHaveBeenCalled();
  });

  it('sets the sort, but only to values it knows', async () => {
    const { run } = await setup();
    fire('settings-action', { action: 'set-sort', value: 'size' });
    fire('settings-action', { action: 'set-sort-direction', value: 'desc' });
    expect(run.setSort).toHaveBeenCalledWith('size');
    expect(run.setSortDirection).toHaveBeenCalledWith('desc');
    fire('settings-action', { action: 'set-sort', value: 'constructor' });
    fire('settings-action', { action: 'set-sort', value: 5 });
    fire('settings-action', { action: 'set-sort-direction', value: 'sideways' });
    expect(run.setSort).toHaveBeenCalledTimes(1);
    expect(run.setSortDirection).toHaveBeenCalledTimes(1);
  });

  it('starts, cancels and dismisses the bulk print-data read of the settings block', async () => {
    await setup();
    fire('settings-action', { action: 'print-data-reread-start' });
    expect(reread.start).toHaveBeenCalledWith('settings');
    fire('settings-action', { action: 'print-data-reread-cancel' });
    expect(reread.cancel).toHaveBeenCalledTimes(1);
    fire('settings-action', { action: 'print-data-reread-dismiss', value: 'settings' });
    expect(reread.dismiss).toHaveBeenCalledWith('settings');
    fire('settings-action', { action: 'print-data-reread-dismiss', value: 'everything' });
    expect(reread.dismiss).toHaveBeenCalledTimes(1);
  });

  it('ignores messages that are not a known action', async () => {
    const { run } = await setup();
    for (const bad of [null, 'open-tips', 5, {}, { action: 'format-disk' }, { action: 'constructor' }]) fire('settings-action', bad);
    for (const method of Object.values(run)) expect(method).not.toHaveBeenCalled();
  });
});

describe('is the one updater of both windows', () => {
  it('hands its state over and carries out the updater actions of the settings window', async () => {
    const { update } = await setup({ update: { ...updater(), phase: 'downloading', progress: { downloaded: 10, total: 1000 } } });
    fire('settings-ready');
    expect(states()[0].update).toMatchObject({ phase: 'downloading', currentVersion: '0.20.0', preview: false });
    const calls = [
      ['updater-check', 'checkNow'], ['updater-start', 'startUpdate'], ['updater-install', 'install'], ['updater-retry', 'retry'],
      ['updater-later', 'later'], ['updater-dismiss', 'dismiss'], ['updater-notes', 'openNotes'], ['updater-channel-changed', 'channelChanged'],
    ] as const;
    for (const [action, method] of calls) {
      fire('settings-action', { action });
      expect(update[method]).toHaveBeenCalledTimes(1);
    }
  });

  it('shows the settings window a running download, so the channel cannot be switched under it', async () => {
    const { rerender } = await setup({ update: { ...updater(), phase: 'downloading' } });
    fire('settings-ready');
    expect(states()[0].update.phase).toBe('downloading');
    rerender({ ...facts });
    expect(states()).toHaveLength(1);
  });
});

describe('reads again after the settings window changed a backend setting', () => {
  it('for a backend change from the settings window, not for its stored preferences or its own writes', async () => {
    const { onBackendChange } = await setup();
    fire('settings-changed', { source: 'settings', kind: 'backend', command: 'set_thingiverse_enabled' });
    expect(onBackendChange).toHaveBeenCalledTimes(1);
    fire('settings-changed', { source: 'settings', kind: 'ui', key: '3mf-katalog-theme', value: 'dark' });
    fire('settings-changed', { source: 'main', kind: 'backend', command: 'set_thingiverse_enabled' });
    fire('settings-changed', { source: 'settings', kind: 'backend' });
    expect(onBackendChange).toHaveBeenCalledTimes(1);
  });
});

describe('cleans up', () => {
  it('stops listening when it goes away', async () => {
    const view = await setup();
    view.rerender(facts);
    const count = () => [...bus.handlers.values()].reduce((sum, set) => sum + set.size, 0);
    expect(count()).toBeGreaterThan(0);
    // Unmounting removes every listener it added.
    (await import('@testing-library/react')).cleanup();
    expect(count()).toBe(0);
  });
});
