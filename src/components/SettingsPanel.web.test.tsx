import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { RuntimeEnvironmentProvider } from '../hooks/useRuntimeEnvironment';
import { LanguageProvider } from '../i18n/LanguageContext';
import { SettingsPanel, type SettingsPanelProps } from './SettingsPanel';
import { getSession } from '../lib/webSession';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

vi.mock('../diagnostics/DiagnosticsContext', () => ({ useDiagnostics: () => ({ openBugReport: vi.fn() }) }));

beforeEach(async () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url.startsWith('/api/invoke/')) return Response.json(url.endsWith('list_blocked_auto_tags') ? [] : true);
    return Response.json({ authenticated: true, writable: false, csrfToken: 'token', mustChangePassword: false });
  }));
  await getSession();
});
afterEach(() => { cleanup(); vi.useRealTimers(); vi.unstubAllGlobals(); });

const navItem = (id: string) => document.querySelector<HTMLElement>(`[data-settings-nav-item="${id}"]`)!;
const section = (id: string) => fireEvent.click(navItem(id));
const groupTitles = () => [...document.querySelectorAll('[data-settings-nav] [id^="settings-group-"]')].map(node => node.textContent);
const titlesOf = (key: string) => [...document.getElementById(`settings-group-${key}`)!.parentElement!.querySelectorAll('[data-settings-nav-item]')].map(node => node.textContent);

/** Opens the settings of the browser build on the web backup section (what the Maintenance tab used to show). */
function renderCatalogTab(overlay = false) {
  const props = {
    overlay, onClose: vi.fn(), onOpenPrinters: vi.fn(),
    themeSetting: 'system', onThemeChange: vi.fn(),
    uiDensity: 'compact', onUiDensityChange: vi.fn(),
    displayPreference: 'thumbnail', onDisplayPreferenceChange: vi.fn(),
    slicers: [], primarySlicerId: null, onAddSlicer: vi.fn(), addSlicerError: null,
    onRemoveSlicer: vi.fn(), onSetPrimarySlicer: vi.fn(),
    onScanCatalogIssues: vi.fn(), cleanupScanning: false, cleanupError: null,
    onExportCatalog: vi.fn(async () => true), catalogModelCount: 0, catalogFolderCount: 0,
    onCatalogReset: vi.fn(), onImportCatalog: vi.fn(), onClearCatalogBackupError: vi.fn(), catalogBackupError: null,
    catalogBaseDir: null, onOpenCatalogSetup: vi.fn(),
    update: {} as SettingsPanelProps['update'],
  } as SettingsPanelProps;
  render(<LanguageProvider><RuntimeEnvironmentProvider value={{ container: true }}><SettingsPanel {...props} /></RuntimeEnvironmentProvider></LanguageProvider>);
  section('webBackup');
  return props;
}

it('offers the backup as a plain download link, even for a read-only session, and no desktop import', async () => {
  const props = renderCatalogTab();
  const link = await screen.findByRole('link', { name: de.exportCatalogWebButton });
  expect(link).toHaveAttribute('href', '/api/backup/export');
  expect(link).toHaveAttribute('download');
  expect(screen.getByText(de.catalogBackupWebHint)).toBeInTheDocument();
  // The long background sits in two closed disclosures; the short text stays visible.
  expect(screen.getByText(de.catalogBackupWebHint)).toBeVisible();
  for (const [title, text] of [[de.catalogBackupWebRestoreTitle, de.catalogBackupWebRestoreText], [de.catalogBackupWebFailureTitle, de.catalogBackupWebFailureHint]]) {
    const details = screen.getByText(title).closest('details')!;
    expect(details).not.toHaveAttribute('open');
    fireEvent.click(screen.getByText(title));
    expect(details).toHaveAttribute('open');
    expect(screen.getByText(text)).toBeVisible();
  }
  expect(screen.queryByRole('button', { name: de.importCatalogButton })).toBeNull();
  expect(screen.queryByRole('button', { name: de.exportCatalogButton })).toBeNull();
  // A login that may only look sees the restore in the same place, switched off with its reason.
  expect(screen.getByRole('button', { name: de.bkrOpen })).toHaveAttribute('aria-disabled', 'true');
  link.addEventListener('click', event => event.preventDefault());
  fireEvent.click(link);
  expect(props.onExportCatalog).not.toHaveBeenCalled();
});

it('keeps the same focused link while paused, blocks further clicks and re-enables it afterwards', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
  renderCatalogTab();
  const link = screen.getByRole('link', { name: de.exportCatalogWebButton });
  // jsdom would try to navigate on the first (allowed) click; swallow that one only.
  link.addEventListener('click', event => event.preventDefault(), { once: true });
  link.focus();
  fireEvent.click(link);
  const paused = screen.getByRole('link', { name: de.exportCatalogWebButton });
  expect(paused).toBe(link);
  expect(paused).toHaveFocus();
  expect(paused).toHaveAttribute('aria-disabled', 'true');
  expect(paused).toHaveAttribute('href', '/api/backup/export');
  // The pause is written out and tied to the link, and the click claims no finished backup.
  expect(within(document.querySelector<HTMLElement>('[data-settings-content]')!).getByRole('status')).toHaveTextContent(de.catalogBackupWebPause);
  expect(paused).toHaveAccessibleDescription(de.catalogBackupWebPause);
  expect(screen.queryByText(/Sicherung erstellt/)).toBeNull();
  const second = new MouseEvent('click', { bubbles: true, cancelable: true });
  paused.dispatchEvent(second);
  expect(second.defaultPrevented).toBe(true);
  await act(async () => { vi.advanceTimersByTime(30_100); });
  const again = screen.getByRole('link', { name: de.exportCatalogWebButton });
  expect(again).toBe(link);
  expect(again).not.toHaveAttribute('aria-disabled');
  expect(screen.queryByText(de.catalogBackupWebPause)).toBeNull();
});

it('has the new texts in all four languages', () => {
  for (const texts of [de, en, es, fr]) {
    expect(texts.catalogBackupWebHint.length).toBeGreaterThan(20);
    expect(texts.catalogBackupWebFailureHint.length).toBeGreaterThan(20);
    expect(texts.catalogBackupWebPause).toContain('30');
  }
  expect(new Set([de, en, es, fr].map(t => t.catalogBackupWebHint)).size).toBe(4);
  // The real limits of a desktop restore are named.
  for (const texts of [de, en, es, fr]) expect(texts.catalogBackupWebRestoreText).toContain('256');
  expect(de.catalogBackupWebHint).toContain('Windows');
  expect(de.catalogBackupWebFailureHint).toContain('neu an');
});

it('shows the app version in the Info tab of the web build', async () => {
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url.startsWith('/api/invoke/')) return Response.json(url.endsWith('get_app_version') ? '0.17.0' : []);
    return Response.json({ authenticated: true, writable: false, csrfToken: 'token', mustChangePassword: false });
  }));
  await getSession();
  renderCatalogTab();
  section('version');
  expect(await screen.findByTestId('web-version')).toHaveTextContent('0.17.0');
});

it('says so when the version cannot be read in the web build, and reads again on request', async () => {
  let failVersion = true;
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url.startsWith('/api/invoke/')) {
      if (url.endsWith('get_app_version')) return failVersion ? new Response('no', { status: 500 }) : Response.json('0.17.0');
      return Response.json([]);
    }
    return Response.json({ authenticated: true, writable: false, csrfToken: 'token', mustChangePassword: false });
  }));
  await getSession();
  renderCatalogTab();
  section('version');
  expect(await screen.findByText(new RegExp(de.infoVersionLoadFailed))).toBeInTheDocument();
  failVersion = false;
  fireEvent.click(screen.getByRole('button', { name: de.settingReload }));
  expect(await screen.findByTestId('web-version')).toHaveTextContent('0.17.0');
});

it('offers no close-behavior group in the web build and never asks the backend for it', async () => {
  renderCatalogTab();
  section('language');
  expect(await screen.findByRole('group', { name: de.languageTitle })).toBeInTheDocument();
  expect(screen.queryByRole('group', { name: de.closeActionTitle })).toBeNull();
  const urls = vi.mocked(fetch).mock.calls.map(call => String(call[0]));
  expect(urls.some(url => url.includes('close_behavior') || url.includes('tray_labels'))).toBe(false);
});

it('has four groups without Slicer & Dienste and only the sections the browser can use', async () => {
  renderCatalogTab();
  expect(groupTitles()).toEqual(['Allgemein', 'Katalog', 'Wartung', 'Info']);
  expect(screen.queryByRole('tab')).toBeNull();
  // Opened on the web backup by the helper: only the download, no check, restore or reset.
  expect(titlesOf('maintenance')).toEqual([de.settingsSecWebBackup]);
  expect(navItem('webBackup')).toHaveAttribute('aria-current', 'page');
  expect(screen.getAllByRole('heading', { level: 3 }).map(node => node.textContent)).toEqual([de.settingsSecWebBackup]);
  expect(titlesOf('general')).toEqual([de.settingsSecAppearance, de.settingsSecLanguage, de.settingsSecControls, de.settingsSecPrintMethod, de.settingsSecPrinters]);
  expect(navItem('printers')).not.toBeNull();
  section('controls');
  expect(screen.queryByRole('switch', { name: de.singleKeyShortcutsTitle })).toBeNull();
  expect(titlesOf('catalog')).toEqual([de.settingsSecSources, de.settingsSecAutoTags, de.settingsSecPrintData]);
  expect(titlesOf('info')).toEqual([de.settingsSecVersionWeb, de.settingsSecAbout]);
  expect(document.querySelector('[data-settings-nav-item="addons"]')).toBeNull();
  expect(document.querySelector('[data-settings-nav-item="aiAccess"]')).toBeNull();
});

it('shows the trademark notice and the image credits in the web build too', () => {
  renderCatalogTab();
  section('about');
  expect(screen.getByText(de.infoTrademarkNotice)).toBeInTheDocument();
  expect(screen.getByText(de.infoImageCreditsNone)).toBeInTheDocument();
});

it('shows the print method in the web build as an information line, not as a choice', () => {
  renderCatalogTab();
  section('printMethod');
  expect(screen.getByText(`${de.ptCurrent.replace('{choice}', de.ptBoth)} ${de.ptWebReadOnly}`)).toBeVisible();
  expect(screen.queryByRole('radio', { name: new RegExp(de.ptFilament) })).toBeNull();
});

it('keeps the complete web-maintenance disclosure sequence in the modal Tab cycle', () => {
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: 800 });
  renderCatalogTab(true);
  const link = screen.getByRole('link', { name: de.exportCatalogWebButton });
  const summaries = [...document.querySelector('[data-settings-content] section:not([hidden])')!.querySelectorAll('summary')];
  expect(summaries.length).toBeGreaterThan(1);
  // jsdom has no native Tab action: unprevented events leave the next native stop reachable.
  for (const element of [link, ...summaries.slice(0, -1)]) {
    element.focus();
    expect(fireEvent.keyDown(element, { key: 'Tab' })).toBe(true);
    expect(element).toHaveFocus();
  }
  const last = summaries[summaries.length - 1]; last.focus();
  expect(fireEvent.keyDown(last, { key: 'Tab' })).toBe(false);
  const close = screen.getByRole('button', { name: de.settingsClose });
  expect(close).toHaveFocus();
  fireEvent.keyDown(close, { key: 'Tab', shiftKey: true });
  expect(last).toHaveFocus();
});

it('shows the source folder settings in the web build', async () => {
  renderCatalogTab();
  section('sources');
  expect(await screen.findByRole('heading', { name: de.settingsSecSources })).toBeInTheDocument();
  expect(await screen.findByRole('button', { name: de.sfpOpen })).toBeInTheDocument();
});
