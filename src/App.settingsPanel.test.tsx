import { currentVersion as bundledVersion } from './lib/releaseNotes';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, within, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { de } from './i18n/de';
import { makeModelFileSummary } from './test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), convertFileSrc: (path: string) => path }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
vi.mock('./components/BackgroundSnapshotRenderer', () => ({ BackgroundSnapshotRenderer: () => null }));
vi.mock('./components/ModelViewer', () => ({ ModelViewer: () => null }));

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('3mf-katalog-last-seen-version', bundledVersion);
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  localStorage.setItem('3mf-katalog-setup-seen', '1');
  localStorage.setItem('3mf-katalog-view', 'grid');
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd) => {
    if (cmd === 'get_app_version') return '0.15.0';
    if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
    if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
    if (cmd === 'list_file_summaries') return [makeModelFileSummary({ id: 'a', name: 'Alpha.stl' }), makeModelFileSummary({ id: 'b', name: 'Beta.stl' })];
    return [];
  });
});

async function setup() {
  return await act(async () => render(<LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics>));
}
const gear = () => screen.getByRole('button', { name: de.settingsTitle });
// The overview beside the content needs room, so the settings are always a modal window over the app.
const settings = () => screen.queryByRole('dialog', { name: de.settingsTitle });
const navItem = (id: string) => document.querySelector<HTMLElement>(`[data-settings-nav-item="${id}"]`)!;
const currentItem = () => document.querySelector('[data-settings-nav-item][aria-current="page"]');
const details = () => screen.queryByRole('complementary', { name: de.detailPanelTitle });
const tile = (id: string) => document.querySelector<HTMLElement>(`[data-model-id="${id}"]`)!;

describe('settings in the right-hand panel', () => {
  it('opens over the catalog, hides the details; the gear closes it again with the same model', async () => {
    await setup();
    fireEvent.click(tile('a'));
    expect(details()).toBeVisible();
    fireEvent.click(gear());
    expect(settings()).toBeVisible();
    expect(details()).toBeNull();
    // The overview needs room: the settings lie over the catalog as a window.
    expect(settings()).toHaveClass('settings-panel-overlay');
    expect(document.querySelector('[data-catalog-main]')).toHaveClass('isolate', 'overflow-hidden', 'min-w-0');
    expect(tile('a')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    expect(settings()).toBeNull();
    expect(within(details()!).getByText('Alpha.stl')).toBeVisible();
  });

  it('closes with the cross and with Escape, and returns focus to the gear', async () => {
    await setup();
    fireEvent.click(tile('a'));
    fireEvent.click(gear());
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    expect(settings()).toBeNull();
    expect(gear()).toHaveFocus();
    expect(within(details()!).getByText('Alpha.stl')).toBeVisible();

    fireEvent.click(gear());
    expect(navItem('appearance')).toHaveFocus();
    fireEvent.keyDown(navItem('appearance'), { key: 'Escape' });
    expect(settings()).toBeNull();
    expect(gear()).toHaveFocus();
    expect(within(details()!).getByText('Alpha.stl')).toBeVisible();
  });

  it('keeps the selection when Escape closes the settings', async () => {
    await setup();
    fireEvent.click(tile('a'));
    fireEvent.click(gear());
    await act(async () => { fireEvent.keyDown(navItem('appearance'), { key: 'Escape' }); });
    expect(settings()).toBeNull();
    // The catalog's own Escape must not also clear the selection.
    expect(within(details()!).getByText('Alpha.stl')).toBeVisible();
  });

  it('opens only the settings when the detail panel is off and leaves it off afterwards', async () => {
    await setup();
    expect(details()).toBeNull();
    fireEvent.click(gear());
    expect(settings()).toBeVisible();
    expect(details()).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    expect(settings()).toBeNull();
    expect(details()).toBeNull();
  });

  it('replaces a pinned detail panel and brings it back on close', async () => {
    localStorage.setItem('3mf-katalog-detail-panel', 'pinned');
    await setup();
    expect(details()).toBeVisible();
    fireEvent.click(gear());
    expect(details()).toBeNull();
    expect(settings()).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    expect(details()).toBeVisible();
  });

  it('switches sections inside the panel and shows one section at a time', async () => {
    await setup();
    fireEvent.click(gear());
    expect(screen.getByRole('heading', { name: de.settingsSecAppearance })).toBeVisible();
    expect(screen.queryByRole('heading', { name: de.settingsSecControls })).toBeNull();
    fireEvent.click(navItem('controls'));
    expect(navItem('controls')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('heading', { name: de.settingsSecControls })).toBeVisible();
    expect(screen.queryByRole('heading', { name: de.settingsSecAppearance })).toBeNull();
    fireEvent.click(navItem('sources'));
    expect(screen.getByRole('heading', { name: de.settingsSecSources })).toBeVisible();
    fireEvent.click(navItem('sync'));
    expect(screen.getByRole('heading', { name: de.settingsSecSync })).toBeVisible();
    expect(currentItem()).toBe(navItem('sync'));
  });

  it('Escape in an open dialog closes only the dialog', async () => {
    await setup();
    fireEvent.click(gear());
    fireEvent.click(navItem('controls'));
    const tips = within(settings()!).getByRole('button', { name: de.keyboardTipsTitle });
    tips.focus(); fireEvent.click(tips);
    const dialog = screen.getByRole('dialog', { name: de.keyboardTipsTitle });
    fireEvent.keyDown(within(dialog).getByRole('tab', { name: de.keyboardTab }), { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: de.keyboardTipsTitle })).toBeNull();
    expect(settings()).toBeVisible();
  });

  it('lies over the Printer Manager as an overlay with the same panel', async () => {
    await setup();
    fireEvent.click(screen.getByRole('button', { name: de.railPrinters }));
    fireEvent.click(gear());
    expect(settings()).toBeVisible();
    expect(settings()).toHaveClass('settings-panel-overlay');
    expect(screen.getByRole('dialog', { name: de.settingsTitle })).toHaveAttribute('aria-modal', 'true');
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    expect(settings()).toBeNull();
    expect(gear()).toHaveFocus();
  });

  it('keeps the panel open across views and offers the Printer Manager shortcut', async () => {
    await setup();
    fireEvent.click(gear());
    fireEvent.click(screen.getByRole('button', { name: de.railPrinters }));
    expect(settings()).toHaveClass('settings-panel-overlay');
    // As a modal window the overlay keeps the rail out of reach.
    fireEvent.click(screen.getByRole('button', { name: de.railCatalog }));
    expect(settings()).toHaveClass('settings-panel-overlay');
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    fireEvent.click(screen.getByRole('button', { name: de.railCatalog }));
    fireEvent.click(gear());
    expect(settings()).toHaveClass('settings-panel-overlay');
    fireEvent.click(navItem('printers'));
    fireEvent.click(screen.getByRole('button', { name: de.pmOpen }));
    expect(settings()).toBeNull();
  });

  it('closes only the settings with Escape when the detail view is open underneath', async () => {
    await setup();
    await act(async () => { fireEvent.doubleClick(tile('a')); });
    const previous = () => screen.queryByRole('button', { name: de.detailPrevious });
    expect(previous()).toBeInTheDocument();
    fireEvent.click(gear());
    expect(settings()).toBeVisible();
    fireEvent.keyDown(navItem('appearance'), { key: 'Escape' });
    expect(settings()).toBeNull();
    expect(previous()).toBeInTheDocument();
    // With the settings gone, Escape closes the detail view as before.
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(previous()).toBeNull();
  });

  it('opens on the section used last in this session, and on the first one the first time', async () => {
    await setup();
    fireEvent.click(gear());
    expect(currentItem()).toBe(navItem('appearance'));
    fireEvent.click(navItem('backup'));
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    fireEvent.click(gear());
    expect(navItem('backup')).toHaveAttribute('aria-current', 'page');
    expect(navItem('backup')).toHaveFocus();
  });

  it('returns the focus to the gear that opened the docked panel', async () => {
    await setup();
    gear().focus();
    fireEvent.click(gear());
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    expect(gear()).toHaveFocus();
  });
});

describe('direct entries into the settings', () => {
  it('leads the source-folder check without folders to the source folders section', async () => {
    await setup();
    fireEvent.click(screen.getByRole('button', { name: de.import }));
    await act(async () => { fireEvent.click(screen.getByRole('menuitem', { name: de.sfMenuCheck })); });
    await waitFor(() => expect(navItem('sources')).toHaveAttribute('aria-current', 'page'));
    expect(screen.getByRole('heading', { level: 3, name: de.settingsSecSources })).toHaveFocus();
  });

  it('leads "open in slicer" without a configured slicer to the installed slicers', async () => {
    await setup();
    fireEvent.contextMenu(tile('a'));
    fireEvent.click((await screen.findAllByRole('button', { name: de.openInSlicer })).slice(-1)[0]);
    await waitFor(() => expect(navItem('slicers')).toHaveAttribute('aria-current', 'page'));
    await waitFor(() => expect(screen.getByRole('heading', { level: 3, name: de.settingsSecSlicers })).toHaveFocus());
  });

  it('does not move the panel again when it is opened later without a request', async () => {
    await setup();
    fireEvent.contextMenu(tile('a'));
    fireEvent.click((await screen.findAllByRole('button', { name: de.openInSlicer })).slice(-1)[0]);
    await screen.findByRole('heading', { level: 3, name: de.settingsSecSlicers });
    fireEvent.click(navItem('about'));
    fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
    fireEvent.click(gear());
    expect(navItem('about')).toHaveAttribute('aria-current', 'page');
    expect(navItem('about')).toHaveFocus();
  });

  it('leads the Thingiverse area to the Thingiverse section', async () => {
    localStorage.setItem('3mf-katalog-view', 'grid');
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === 'get_thingiverse_settings') return { enabled: true, hasToken: false, tokenMask: null, usageToday: 0, dailyLimit: 1000 };
      if (cmd === 'get_app_version') return '0.15.0';
      if (cmd === 'has_step_preview' || cmd === 'is_preview_build' || cmd === 'get_printer_link_enabled') return false;
      if (cmd === 'register_existing_catalog_base_dir' || cmd === 'check_app_update' || cmd === 'get_last_printer_for_file') return null;
      return [];
    });
    await setup();
    fireEvent.click(await screen.findByRole('button', { name: de.tvRail }));
    fireEvent.click(await screen.findByRole('button', { name: de.tvOpenSettings }));
    await waitFor(() => expect(navItem('thingiverse')).toHaveAttribute('aria-current', 'page'));
    expect(screen.getByRole('heading', { level: 3, name: new RegExp(de.settingsSecThingiverse) })).toHaveFocus();
  });
});
