import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { authenticationFailed, login } from './lib/webSession';
import App from './App';
import { de } from './i18n/de';
import { RuntimeEnvironmentProvider } from './hooks/useRuntimeEnvironment';
import { LanguageProviderWithDiagnostics } from './test/renderWithDiagnostics';
import { UiDensityProvider } from './hooks/UiDensityContext';
import { makeModelFileSummary } from './test/factories';
vi.mock('three', async importOriginal => ({
  ...await importOriginal<typeof import('three')>(),
  WebGLRenderer: function () {
    return { domElement: document.createElement('canvas'), setPixelRatio() {}, setSize() {}, render() {}, forceContextLoss() {}, dispose() {} };
  },
}));

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('3mf-katalog-base-dir', '/old');
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    const command = url.split('/').slice(-1)[0];
    const value = command === 'login' ? { authenticated: true, writable: true, fileOps: true, csrfToken: 'csrf' }
      : command === 'scan_catalog_issues' ? { orphaned: [], duplicateGroups: [] }
      : command === 'list_file_summaries' ? [makeModelFileSummary({ id: 'a', name: 'Alpha.stl' })]
      : command === 'get_app_version' ? '0.1.0' : ['has_step_preview', 'is_preview_build'].includes(command) ? false : [];
    return Response.json(value);
  }));
});
afterEach(() => { cleanup(); authenticationFailed(401); vi.unstubAllGlobals(); window.history.replaceState(null, '', '/'); });

const start = () => act(async () => { render(<RuntimeEnvironmentProvider><LanguageProviderWithDiagnostics><UiDensityProvider><App /></UiDensityProvider></LanguageProviderWithDiagnostics></RuntimeEnvironmentProvider>); });
const page = () => screen.queryByRole('region', { name: de.settingsTitle });
const item = (id: string) => document.querySelector<HTMLElement>(`[data-settings-nav-item="${id}"]`)!;
const current = () => document.querySelector('[data-settings-nav-item][aria-current="page"]');
const openByGear = () => fireEvent.click(screen.getByRole('button', { name: de.settingsTitle }));
const settle = (ms = 30) => act(async () => { await new Promise(resolve => setTimeout(resolve, ms)); });

describe('the settings page in the browser', () => {
  it.each([
    ['controls', de.keyboardTipsTitle],
    ['version', de.whatsNew],
    ['check', de.catalogCleanupScanButton],
  ])('leaves settings when opening a dialog from %s', async (section, label) => {
    await login('test');
    await start();
    openByGear();
    fireEvent.click(item(section));
    fireEvent.click(within(page()!).getByRole('button', { name: label }));
    expect(await screen.findByRole('dialog')).toBeVisible();
    await waitFor(() => expect(page()).toBeNull());
    await waitFor(() => expect(window.location.hash).toBe(''));
  });

  it('opens as a page (not a dialog) and puts the section into the address', async () => {
    await start();
    expect(page()).toBeNull();
    openByGear();
    expect(page()).toBeVisible();
    expect(page()).not.toHaveAttribute('aria-modal');
    expect(screen.queryByRole('dialog', { name: de.settingsTitle })).toBeNull();
    expect(window.location.hash).toBe('#einstellungen/aussehen');
    fireEvent.click(item('sources'));
    expect(window.location.hash).toBe('#einstellungen/quellordner');
    expect(current()).toBe(item('sources'));
    fireEvent.click(item('autoTags'));
    expect(window.location.hash).toBe('#einstellungen/tags');
  });

  it('opens straight from an address with a section name', async () => {
    window.history.replaceState(null, '', '/#einstellungen/druckdaten');
    await start();
    expect(page()).toBeVisible();
    expect(current()).toBe(item('printData'));
    expect(screen.getByRole('heading', { level: 3, name: de.settingsSecPrintData })).toBeVisible();
  });

  describe('on a narrow screen (under 720 px)', () => {
    const original = window.innerWidth;
    const setWidth = (width: number) => { Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: width }); };
    const content = () => document.querySelector<HTMLElement>('[data-settings-content]')!.parentElement!;
    const nav = () => document.querySelector<HTMLElement>('[data-settings-nav]')!;
    beforeEach(() => setWidth(500));
    afterEach(() => setWidth(original));

    it('a bookmark with a section opens that section itself, not only the overview', async () => {
      window.history.replaceState(null, '', '/#einstellungen/druckdaten');
      await start();
      expect(content()).toBeVisible();
      expect(nav()).not.toBeVisible();
      expect(screen.getByRole('heading', { level: 3, name: de.settingsSecPrintData })).toBeVisible();
    });

    it('opening by the gear shows the overview first, even when a section was used before', async () => {
      await start();
      openByGear();
      expect(nav()).toBeVisible();
      fireEvent.click(item('sources'));
      expect(content()).toBeVisible();
      expect(window.location.hash).toBe('#einstellungen/quellordner');
      fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
      await waitFor(() => expect(page()).toBeNull());
      await waitFor(() => expect(window.location.hash).toBe(''));
      openByGear();
      await waitFor(() => expect(window.location.hash).toBe('#einstellungen/quellordner'));
      expect(nav()).toBeVisible();
      expect(content()).not.toBeVisible();
    });

    it('a section in the address typed while the settings are open opens its content', async () => {
      await start();
      openByGear();
      expect(nav()).toBeVisible();
      act(() => { window.location.hash = '#einstellungen/tags'; });
      await waitFor(() => expect(content()).toBeVisible());
      expect(current()).toBe(item('autoTags'));
    });
  });

  it('opens on the first section for #einstellungen and for an unknown or desktop-only name, and repairs the address', async () => {
    window.history.replaceState(null, '', '/#einstellungen');
    await start();
    expect(current()).toBe(item('appearance'));
    await waitFor(() => expect(window.location.hash).toBe('#einstellungen/aussehen'));
    cleanup();
    window.history.replaceState(null, '', '/#einstellungen/gibt-es-nicht');
    await start();
    await waitFor(() => expect(window.location.hash).toBe('#einstellungen/aussehen'));
    cleanup();
    // "slicer" exists on the desktop only; the browser has no such section.
    window.history.replaceState(null, '', '/#einstellungen/slicer');
    await start();
    expect(item('slicers')).toBeNull();
    await waitFor(() => expect(current()).toBe(item('appearance')));
    await waitFor(() => expect(window.location.hash).toBe('#einstellungen/aussehen'));
  });

  it('"Done" leads back to the catalog and takes the address fragment away, after opening by the gear', async () => {
    await start();
    const before = window.history.length;
    openByGear();
    expect(window.history.length).toBe(before + 1);
    fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
    await waitFor(() => expect(page()).toBeNull());
    await waitFor(() => expect(window.location.hash).toBe(''));
    expect(screen.getByRole('button', { name: de.settingsTitle })).toBeVisible();
  });

  it('"Done" removes the fragment without leaving the app when the page was opened by its address', async () => {
    window.history.replaceState(null, '', '/#einstellungen/tags');
    await start();
    const before = window.history.length;
    fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
    expect(page()).toBeNull();
    expect(window.location.hash).toBe('');
    expect(window.history.length).toBe(before);
  });

  it('browser back closes the settings and forward brings them back to the same section', async () => {
    await start();
    openByGear();
    fireEvent.click(item('printData'));
    expect(page()).toBeVisible();
    await act(async () => { window.history.back(); });
    await settle(50);
    await waitFor(() => expect(page()).toBeNull());
    await act(async () => { window.history.forward(); });
    await settle(50);
    await waitFor(() => expect(page()).toBeVisible());
    expect(current()).toBe(item('printData'));
  });

  it('follows an address change while the page is open', async () => {
    await start();
    openByGear();
    await act(async () => { window.location.hash = '#einstellungen/web-sicherung'; });
    await settle();
    await waitFor(() => expect(current()).toBe(item('webBackup')));
    await act(async () => { window.location.hash = '#einstellungen/version'; });
    await settle();
    await waitFor(() => expect(current()).toBe(item('version')));
    await act(async () => { window.location.hash = ''; });
    await settle();
    await waitFor(() => expect(page()).toBeNull());
  });

  it('has no size question and no overlay scrim', async () => {
    await start();
    openByGear();
    expect(document.querySelector('.settings-panel-scrim')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
    await waitFor(() => expect(page()).toBeNull());
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });
});
