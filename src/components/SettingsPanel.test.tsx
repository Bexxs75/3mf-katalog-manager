import { expectLiteralInput } from '../test/expectLiteralInput';
import { chooseSelect } from '../test/select';
import { captureSettingsBaseline, captureUiSettingsBaseline, resetSettingsBaseline } from '../lib/settingsSession';
import { en } from '../i18n/en';
import { RuntimeEnvironmentProvider } from '../hooks/useRuntimeEnvironment';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { SettingsPanel, type SettingsPanelProps } from './SettingsPanel';
import { invoke } from '@tauri-apps/api/core';
import { de } from '../i18n/de';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async (command: string) => command === 'list_source_folders' || command === 'list_blocked_auto_tags' ? [] : command === 'get_data_paths' ? { data: '/config/data', logs: '/config/logs' } : { enabled: false, untilMs: null }) }));
vi.mock('../diagnostics/DiagnosticsContext', () => ({ useDiagnostics: () => ({ openBugReport: vi.fn() }) }));

beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

function renderPanel(overrides: Partial<SettingsPanelProps> = {}, container = false) {
  const props: SettingsPanelProps = {
    overlay: false, onClose: vi.fn(), onOpenPrinters: vi.fn(),
    themeSetting: 'system', onThemeChange: vi.fn(),
    uiDensity: 'compact', onUiDensityChange: vi.fn(),
    displayPreference: 'thumbnail', onDisplayPreferenceChange: vi.fn(),
    slicers: [], primarySlicerId: null, onAddSlicer: vi.fn(), addSlicerError: null,
    onRemoveSlicer: vi.fn(), onSetPrimarySlicer: vi.fn(),
    onScanCatalogIssues: vi.fn(), cleanupScanning: false, cleanupError: null,
    onExportCatalog: vi.fn(async () => true), catalogModelCount: 0, catalogFolderCount: 0,
    onCatalogReset: vi.fn(), onImportCatalog: vi.fn(), onClearCatalogBackupError: vi.fn(), catalogBackupError: null,
    catalogBaseDir: null, onOpenCatalogSetup: vi.fn(),
    update: {
      currentVersion: '0.15.0', info: null, phase: 'idle', progress: null,
      error: null, notesError: null, dismissed: false, preview: false,
      checkNow: vi.fn(), startUpdate: vi.fn(), install: vi.fn(), retry: vi.fn(),
      later: vi.fn(), dismiss: vi.fn(), openNotes: vi.fn(), channelChanged: vi.fn(),
    },
    ...overrides,
  };
  const ui = (p: SettingsPanelProps) => <LanguageProvider><RuntimeEnvironmentProvider value={{ container }}><SettingsPanel {...p} /></RuntimeEnvironmentProvider></LanguageProvider>;
  const result = render(ui(props));
  return { props, unmountAll: () => result.unmount(), rerender: (next: Partial<SettingsPanelProps>) => result.rerender(ui({ ...props, ...next })) };
}

function openAdvanced(id: string) { const details = document.getElementById(`settings-sec-${id}`)!.closest('section')!.querySelector('details')!; if (!details.open) fireEvent.click(details.querySelector('summary')!); }

// The overview on the left: tabs are its groups, each section is one entry; the content shows only the chosen section.
const TAB_KEYS: Record<string, string> = { Allgemein: 'general', Katalog: 'catalog', 'Slicer & Dienste': 'services', Wartung: 'maintenance', Info: 'info' };
const navItem = (id: string) => document.querySelector<HTMLElement>(`[data-settings-nav-item="${id}"]`)!;
const section = (id: string) => fireEvent.click(navItem(id));
const groupItems = (key: string) => [...document.getElementById(`settings-group-${key}`)!.parentElement!.querySelectorAll<HTMLElement>('[data-settings-nav-item]')];
const groupTitles = () => [...document.querySelectorAll('[data-settings-nav] [id^="settings-group-"]')].map(node => node.textContent);
const titlesOf = (name: string) => groupItems(TAB_KEYS[name]).map(node => node.textContent);
/** The first entry of a group, as the old tab button was the way into a tab. */
const tab = (name: string) => groupItems(TAB_KEYS[name])[0];
const allItems = () => [...document.querySelectorAll<HTMLElement>('[data-settings-nav-item]')];
const content = () => document.querySelector<HTMLElement>('[data-settings-content]')!;

describe('SettingsPanel structure and keyboard', () => {
  it('is a named complementary region with an overview of grouped sections, and focuses the selected entry on open', () => {
    renderPanel();
    const region = screen.getByRole('complementary', { name: 'Einstellungen' });
    const nav = within(region).getByRole('navigation', { name: 'Bereiche der Einstellungen' });
    expect(nav).toHaveAttribute('data-settings-nav');
    expect(within(nav).getAllByRole('group').map(group => group.firstElementChild?.textContent)).toEqual(['Allgemein', 'Katalog', 'Slicer & Dienste', 'Wartung', 'Info']);
    expect(groupTitles()).toEqual(['Allgemein', 'Katalog', 'Slicer & Dienste', 'Wartung', 'Info']);
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.queryByRole('tablist')).toBeNull();
    expect(screen.queryByRole('tabpanel')).toBeNull();
    expect(navItem('appearance')).toHaveAttribute('aria-current', 'page');
    expect(allItems().filter(node => node.hasAttribute('aria-current'))).toHaveLength(1);
    expect(navItem('appearance')).toHaveFocus();
    expect(content()).toHaveAttribute('id', 'settings-content');
  });

  it('moves the focus through the overview with the arrow keys, Home and End using a roving tab stop, and selects only by click', () => {
    const onSectionChange = vi.fn();
    renderPanel({ onSectionChange });
    // The section shown first is reported once (the browser address names it); moving the focus reports nothing more.
    expect(onSectionChange).toHaveBeenCalledWith('appearance');
    onSectionChange.mockClear();
    const items = allItems();
    expect(items.length).toBeGreaterThan(10);
    const [first, second] = items; const last = items[items.length - 1];
    expect(first).toBe(navItem('appearance'));
    fireEvent.keyDown(first, { key: 'ArrowDown' });
    expect(second).toHaveFocus();
    // The arrows only move the focus: the chosen section stays, and so does the tab stop.
    expect(first).toHaveAttribute('aria-current', 'page');
    expect(second).not.toHaveAttribute('aria-current');
    expect(first).toHaveAttribute('tabindex', '0');
    expect(second).toHaveAttribute('tabindex', '-1');
    expect(screen.getByRole('heading', { level: 3, name: 'Darstellung' })).toBeVisible();
    expect(onSectionChange).not.toHaveBeenCalled();
    fireEvent.keyDown(second, { key: 'End' });
    expect(last).toHaveFocus();
    fireEvent.keyDown(last, { key: 'ArrowDown' });
    expect(first).toHaveFocus();
    fireEvent.keyDown(first, { key: 'ArrowUp' });
    expect(last).toHaveFocus();
    fireEvent.keyDown(last, { key: 'Home' });
    expect(first).toHaveFocus();
    expect(onSectionChange).not.toHaveBeenCalled();
    // A click chooses: the entry becomes the current one and only its section shows.
    fireEvent.click(second);
    expect(second).toHaveAttribute('aria-current', 'page');
    expect(second).toHaveAttribute('tabindex', '0');
    expect(first).not.toHaveAttribute('aria-current');
    expect(first).toHaveAttribute('tabindex', '-1');
    expect(onSectionChange).toHaveBeenLastCalledWith('language');
    expect(screen.getAllByRole('heading', { level: 3 }).map(h => h.textContent)).toEqual(['Sprache']);
  });

  it('shows the sections of the General group in the agreed order and one section at a time', () => {
    renderPanel({ onDetailPanelChange: vi.fn() });
    expect(screen.getByRole('heading', { level: 2, name: 'Einstellungen' })).toBeVisible();
    // Program behavior comes last and only shows where the platform has something to offer.
    expect(titlesOf('Allgemein').slice(0, 4)).toEqual(['Darstellung', 'Sprache', 'Bedienung', 'Druckverfahren']);
    expect(screen.getAllByRole('heading', { level: 3 }).map(h => h.textContent)).toEqual(['Darstellung']);
    expect(screen.getByRole('radio', { name: 'Immer sichtbar' })).toBeVisible();
    expect(screen.queryByRole('switch', { name: 'Einzeltasten-Kürzel' })).toBeNull();
    section('controls');
    expect(screen.getByRole('switch', { name: 'Einzeltasten-Kürzel' })).toBeVisible();
    expect(screen.queryByRole('radio', { name: 'Immer sichtbar' })).toBeNull();
  });

  it('puts storage, source folders, import, sync, tags and print data in the Catalog group', () => {
    renderPanel();
    expect(titlesOf('Katalog')).toEqual([
      'Speicherort', 'Quellordner', 'Beim Import', 'Katalogordner abgleichen', 'Automatische Tags', 'Druckdaten',
    ]);
  });

  it('lists the sections of the Services, Maintenance and Info groups in the agreed order', () => {
    renderPanel();
    expect(titlesOf('Slicer & Dienste')).toEqual(['Dateien weitergeben', 'Installierte Slicer', 'Meldungen vom Slicer', 'Drucker', 'Zusatzpakete', 'KI-Zugang (MCP)', 'Thingiverse']);
    expect(titlesOf('Wartung')).toEqual(['Katalog prüfen', 'Sichern und wiederherstellen', 'Katalog zurücksetzen']);
    expect(titlesOf('Info')).toEqual(['Version und Updates', 'Vorab-Versionen', 'Hilfe und Fehlersuche', 'App-Daten und Protokolle', 'Über die App']);
  });

  it('shows the trademark notice and the image credits under About the app', () => {
    renderPanel();
    section('about');
    const about = screen.getByRole('heading', { level: 3, name: 'Über die App' }).closest('section')!;
    expect(within(about).getByText('Hersteller- und Produktnamen sind Marken ihrer jeweiligen Inhaber. Abgebildete Produktbilder (falls vorhanden) gehören den jeweiligen Rechteinhabern.')).toBeInTheDocument();
    expect(within(about).getByText('Bildnachweis')).toBeInTheDocument();
    expect(within(about).getByText('Keine Herstellerbilder installiert.')).toBeInTheDocument();
  });

  it('marks drag-out and Thingiverse as experimental and nothing else', () => {
    renderPanel();
    const experimental: (string | null)[] = [];
    for (const item of groupItems('services')) {
      fireEvent.click(item);
      const heading = screen.getByRole('heading', { level: 3 });
      if (heading.textContent?.includes(de.tvExperimental)) experimental.push(heading.textContent.replace(de.tvExperimental, '').trim());
    }
    expect(experimental).toEqual(['Dateien weitergeben', 'Thingiverse']);
  });

  it('keeps the reset action visibly set apart in the Maintenance group', () => {
    renderPanel();
    section('reset');
    const heading = screen.getByRole('heading', { level: 3, name: 'Katalog zurücksetzen' });
    expect(heading).toHaveClass('text-[var(--crit)]');
    expect(screen.getByRole('button', { name: 'Katalog zurücksetzen …' })).toBeVisible();
  });

  it('hides the preview-version section in a preview build', () => {
    const view = { currentVersion: '0.15.0', info: null, phase: 'idle', progress: null, error: null, notesError: null, dismissed: false, preview: true,
      checkNow: vi.fn(), startUpdate: vi.fn(), install: vi.fn(), retry: vi.fn(), later: vi.fn(), dismiss: vi.fn(), openNotes: vi.fn(), channelChanged: vi.fn() } as unknown as SettingsPanelProps['update'];
    renderPanel({ update: view });
    expect(navItem('preRelease')).toBeNull();
    expect(titlesOf('Info')).not.toContain('Vorab-Versionen');
    section('version');
    expect(screen.queryByRole('heading', { name: 'Vorab-Versionen' })).toBeNull();
    expect(screen.queryByRole('switch', { name: de.updateChannelLabel })).toBeNull();
  });

  it('puts the preview-version switch under Info in its own section', () => {
    renderPanel();
    section('preRelease');
    const block = screen.getByRole('heading', { level: 3, name: 'Vorab-Versionen' }).closest('section')!;
    openAdvanced('preRelease');
    expect(within(block).getByRole('switch', { name: de.updateChannelLabel })).toBeVisible();
  });

  it('closes with the cross', () => {
    const { props } = renderPanel();
    fireEvent.click(screen.getByRole('button', { name: 'Einstellungen schließen' }));
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it('closes with Escape from inside the panel and when nothing holds focus', () => {
    const { props } = renderPanel();
    fireEvent.keyDown(tab('Allgemein'), { key: 'Escape' });
    expect(props.onClose).toHaveBeenCalledTimes(1);
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(props.onClose).toHaveBeenCalledTimes(2);
  });

  it('keeps Escape for a control outside the panel that holds focus', () => {
    const { props } = renderPanel();
    const outside = document.createElement('button');
    document.body.append(outside);
    outside.focus();
    fireEvent.keyDown(outside, { key: 'Escape' });
    expect(props.onClose).not.toHaveBeenCalled();
    outside.remove();
  });

  it('leaves Escape to an open menu', () => {
    const { props } = renderPanel();
    const menu = document.createElement('div');
    menu.setAttribute('role', 'menu');
    document.body.append(menu);
    fireEvent.keyDown(tab('Allgemein'), { key: 'Escape' });
    expect(props.onClose).not.toHaveBeenCalled();
    menu.remove();
  });

  it('Escape in a portalled catalog confirmation closes only that dialog', () => {
    const { props } = renderPanel();
    section('reset');
    const trigger = screen.getByRole('button', { name: 'Katalog zurücksetzen …' });
    trigger.focus(); fireEvent.click(trigger);
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(props.onClose).not.toHaveBeenCalled();
    expect(trigger).toHaveFocus();
  });
});

function setWindowWidth(width: number) {
  Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: width });
}

describe('SettingsPanel layout', () => {
  const originalWidth = window.innerWidth;
  afterEach(() => setWindowWidth(originalWidth));

  it('does not dock any more: the panel keeps the detail-panel shell but takes the full width of its place', () => {
    setWindowWidth(1440);
    renderPanel();
    const region = screen.getByRole('complementary', { name: 'Einstellungen' });
    expect(region).toHaveClass('detail-panel-shell', 'settings-panel');
    expect(region).not.toHaveClass('settings-panel-overlay');
    expect(region).not.toHaveClass('detail-panel-overlay');
    expect(region.style.getPropertyValue('--settings-panel-width')).toBe('100%');
    expect(region.style.getPropertyValue('--settings-pad')).toBe('20px');
    expect(region.querySelector('aside')).toHaveClass('settings-panel-aside', 'min-h-0');
  });

  it('stays a complementary region without the overlay class in a medium and in a narrower window', () => {
    for (const width of [1100, 999]) {
      setWindowWidth(width);
      const { unmountAll } = renderPanel();
      const region = screen.getByRole('complementary', { name: 'Einstellungen' });
      expect(region).not.toHaveClass('settings-panel-overlay');
      expect(screen.queryByRole('dialog')).toBeNull();
      unmountAll();
    }
  });

  it('becomes a modal overlay window of at most 960 px when the view asks for an overlay', () => {
    setWindowWidth(1440);
    const first = renderPanel({ overlay: true });
    const dialog = screen.getByRole('dialog', { name: 'Einstellungen' });
    expect(dialog).toHaveClass('settings-panel-overlay');
    expect(dialog).not.toHaveClass('detail-panel-overlay');
    expect(dialog.style.getPropertyValue('--settings-panel-width')).toBe('960px');
    first.unmountAll();
    setWindowWidth(1000);
    renderPanel({ overlay: true });
    expect(screen.getByRole('dialog', { name: 'Einstellungen' }).style.getPropertyValue('--settings-panel-width')).toBe('952px');
  });

  it('is a page region without the overlay class and without a modal limit, with a labelled Done button', () => {
    const { props } = renderPanel({ page: true });
    const region = screen.getByRole('region', { name: 'Einstellungen' });
    expect(region).toHaveClass('settings-panel-page');
    expect(region).not.toHaveClass('settings-panel-overlay');
    expect(region).not.toHaveAttribute('aria-modal');
    expect(screen.queryByRole('button', { name: 'Einstellungen schließen' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.settingsDone }));
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it('covers the full width with 16 px padding below 600 px and follows window resizes', () => {
    setWindowWidth(1440);
    renderPanel({ overlay: true });
    expect(screen.getByRole('dialog', { name: 'Einstellungen' }).style.getPropertyValue('--settings-panel-width')).toBe('960px');
    act(() => { setWindowWidth(500); window.dispatchEvent(new Event('resize')); });
    const dialog = screen.getByRole('dialog', { name: 'Einstellungen' });
    expect(dialog.style.getPropertyValue('--settings-panel-width')).toBe('100%');
    expect(dialog.style.getPropertyValue('--settings-pad')).toBe('16px');
  });

  it('shows the catalog path wrapped and selectable instead of cut off', () => {
    renderPanel({ catalogBaseDir: '/home/user/a/very/long/path/to/the/catalog/folder' });
    fireEvent.click(tab('Katalog'));
    const path = screen.getByText(/very\/long\/path/);
    expect(path).toHaveClass('settings-path');
    expect(path).not.toHaveClass('truncate');
  });

  it('keeps every section reachable: the overview scrolls on its own and its entries use the full width', () => {
    renderPanel();
    const nav = screen.getByRole('navigation', { name: 'Bereiche der Einstellungen' });
    const list = nav.querySelector('.overflow-y-auto');
    expect(list).toHaveClass('scrollbar-stable');
    expect(list).toContainElement(navItem('appearance'));
    expect(list).not.toContainElement(within(nav).getByRole('searchbox'));
    for (const node of allItems()) expect(node).toHaveClass('w-full', 'text-left');
  });

  it('scrolls its content without a second floating scroller', () => {
    renderPanel();
    expect(content()).toHaveClass('overflow-y-auto', 'scrollbar-stable');
    expect(content().querySelectorAll('.overflow-y-auto')).toHaveLength(0);
  });
});

describe('SettingsPanel content', () => {
  it.each([
    ['printMethod', 'printMethod', 'Druckverfahren'],
    ['sourceFolders', 'sources', 'Quellordner'],
    ['printData', 'printData', 'Druckdaten'],
    ['storage', 'storage', 'Speicherort'],
    ['dragOut', 'handover', /Dateien weitergeben/],
    ['slicers', 'slicers', 'Installierte Slicer'],
    ['thingiverse', 'thingiverse', /Thingiverse/],
  ] as const)('opens the %s target on its section and puts the focus on the section heading', (target, sectionId, heading) => {
    renderPanel({ request: { target, nonce: 1 } });
    expect(navItem(sectionId)).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('heading', { level: 3, name: heading })).toHaveFocus();
  });

  it('moves to the requested section again for a new request, also from another tab', () => {
    const { rerender } = renderPanel({ request: { target: 'sourceFolders', nonce: 1 } });
    fireEvent.click(tab('Info'));
    expect(navItem('sources')).not.toHaveAttribute('aria-current');
    rerender({ request: { target: 'sourceFolders', nonce: 2 } });
    expect(navItem('sources')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('heading', { name: 'Quellordner' })).toHaveFocus();
    rerender({ request: { target: 'slicers', nonce: 3 } });
    expect(navItem('slicers')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('heading', { name: 'Installierte Slicer' })).toHaveFocus();
  });

  it('scrolls the requested section into view', () => {
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    try {
      renderPanel({ request: { target: 'printData', nonce: 1 } });
      expect(scrollIntoView).toHaveBeenCalled();
      expect(scrollIntoView.mock.contexts[0]).toBe(screen.getByRole('heading', { name: 'Druckdaten' }));
    } finally {
      delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    }
  });

  it('uses the same navigation for the link under the storage location', () => {
    renderPanel();
    fireEvent.click(tab('Katalog'));
    fireEvent.click(screen.getByRole('button', { name: de.settingsGoToHandover }));
    expect(navItem('handover')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('heading', { name: /Dateien weitergeben/ })).toHaveFocus();
    openAdvanced('handover');
    expect(screen.getAllByRole('switch', { name: de.dgSwitchLabel })).toHaveLength(1);
  });

  it('offers no hand-over link in the container, where drag-out does not exist', () => {
    renderPanel({}, true);
    fireEvent.click(tab('Katalog'));
    expect(screen.queryByRole('button', { name: de.settingsGoToHandover })).toBeNull();
  });

  it('does not offer the web backup restore on the desktop, which has its own import', () => {
    renderPanel({ initialTab: 'maintenance' });
    expect(screen.queryByRole('button', { name: de.bkrOpen })).toBeNull();
  });

  it('starts on the first section of the tab given by the app and reports every change of section', () => {
    const onSectionChange = vi.fn();
    renderPanel({ initialTab: 'maintenance', onSectionChange });
    expect(navItem('check')).toHaveAttribute('aria-current', 'page');
    expect(navItem('check')).toHaveFocus();
    expect(onSectionChange).toHaveBeenCalledWith('check');
    onSectionChange.mockClear();
    fireEvent.keyDown(navItem('check'), { key: 'ArrowDown' });
    expect(navItem('backup')).toHaveFocus();
    expect(onSectionChange).not.toHaveBeenCalled();
    fireEvent.click(navItem('backup'));
    expect(onSectionChange).toHaveBeenLastCalledWith('backup');
    fireEvent.click(tab('Katalog'));
    expect(onSectionChange).toHaveBeenLastCalledWith('storage');
  });

  it('starts on the section given by the app, and follows a new one from outside', () => {
    const { rerender, props } = renderPanel({ section: 'thingiverse' });
    expect(navItem('thingiverse')).toHaveAttribute('aria-current', 'page');
    rerender({ section: 'about' });
    expect(navItem('about')).toHaveAttribute('aria-current', 'page');
    expect(navItem('thingiverse')).not.toHaveAttribute('aria-current');
    expect(props.onClose).not.toHaveBeenCalled();
  });

  it('starts every section at the top instead of keeping the scroll position of the last one', () => {
    renderPanel();
    const body = content();
    body.scrollTop = 240;
    fireEvent.click(tab('Katalog'));
    expect(body.scrollTop).toBe(0);
  });

  it('is not a modal window while docked: no focus limit, no dialog role', () => {
    renderPanel();
    const region = screen.getByRole('complementary', { name: 'Einstellungen' });
    expect(region).not.toHaveAttribute('aria-modal');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('shows the printer pointer under Slicer & Dienste and opens Printer Manager', () => {
    const { props } = renderPanel();
    expect(titlesOf('Allgemein')).not.toContain('Drucker');
    section('printers');
    expect(screen.getByText(de.settingsPrintersMovedHint)).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: 'Printer Manager öffnen' }));
    expect(props.onOpenPrinters).toHaveBeenCalledTimes(1);
  });

  it('clears backup feedback when opening the import confirmation', () => {
    const { props } = renderPanel();
    section('backup');
    fireEvent.click(screen.getByRole('button', { name: de.importCatalogButton }));
    expect(props.onClearCatalogBackupError).toHaveBeenCalledTimes(1);
    expect(screen.getByText('Ersetzt den kompletten aktuellen Katalog. Fortfahren?')).toBeVisible();
    expect(screen.getByText('Dein Thingiverse-Schlüssel bleibt auf diesem Rechner erhalten und ist in keiner Sicherung enthalten.')).toBeVisible();
    expect(props.onImportCatalog).not.toHaveBeenCalled();
  });

  it('replaces container slicer settings with a translated explanation', () => {
    renderPanel({}, true);
    expect(screen.getByRole('group', { name: 'Slicer & Dienste' })).toBeInTheDocument();
    // What the container can do stays in the group: printers, picture packs, AI access and Thingiverse.
    expect(titlesOf('Slicer & Dienste')).toEqual(['Drucker', 'Zusatzpakete', 'KI-Zugang (MCP)', 'Thingiverse']);
    fireEvent.click(tab('Slicer & Dienste'));
    expect(screen.getByText('Lokale Slicer und Dateiübergabe sind im Container nicht verfügbar.')).toBeVisible();
    expect(screen.queryByText('Slicer hinzufügen')).not.toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: /Dateien weitergeben|Installierte Slicer|Meldungen vom Slicer/ })).toBeNull();
    expect(screen.getByRole('heading', { name: 'Drucker' })).toBeVisible();
    section('thingiverse');
    expect(screen.getByRole('heading', { name: /Thingiverse/ })).toBeVisible();
  });

  it.each([false, true])('keeps Info links usable with container=%s', async container => {
    renderPanel({}, container);
    section('about');
    for (const [label, url] of [
      ['GitHub', 'https://github.com/Bexxs75/3mf-katalog-manager/'],
      ['Discord', 'https://discord.gg/abfVNfFqu3'],
      ['UnRAR', 'https://github.com/Bexxs75/3mf-katalog-manager/blob/master/THIRD-PARTY-LICENSES.md#unrar'],
    ]) {
      if (container) {
        expect(screen.getByText(url)).toBeVisible();
        expect(screen.getByRole('button', { name: `Link kopieren: ${label}` })).toBeVisible();
        expect(screen.queryByRole('button', { name: label })).not.toBeInTheDocument();
      } else {
        fireEvent.click(screen.getByRole('button', { name: label }));
        if (label === 'Discord') expect(invoke).toHaveBeenCalledWith('open_discord_invite');
        else expect(invoke).toHaveBeenCalledWith('open_release_url', { url });
      }
    }
    if (container) { section('appData'); openAdvanced('appData'); }
    if (container) expect(await screen.findByText(/Daten unter \/config\/data/)).toBeVisible();
  });
});

describe('SettingsPanel blocked automatic tags', () => {
  it('shows the blocked-tags list in the catalog tab', async () => {
    vi.mocked(invoke).mockImplementation((async (command: string) => command === 'list_blocked_auto_tags' ? ['miniatur'] : command === 'list_source_folders' ? [] : { enabled: false, untilMs: null }) as typeof invoke);
    renderPanel();
    expect(screen.getByText('Gesperrte automatische Tags')).not.toBeVisible();
    section('autoTags');
    expect(screen.getByText('Gesperrte automatische Tags')).toBeVisible();
    expect(await screen.findByRole('button', { name: 'Sperre für #Miniatur aufheben' })).toBeInTheDocument();
  });
});

describe('SettingsPanel catalog backup on the desktop', () => {
  it('keeps the export button that calls the backend and shows no web download link', () => {
    const { props } = renderPanel();
    section('backup');
    fireEvent.click(screen.getByRole('button', { name: de.exportCatalogButton }));
    expect(props.onExportCatalog).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('link', { name: de.exportCatalogButton })).toBeNull();
  });
});

describe('SettingsPanel selection groups', () => {
  it('offers appearance and language choices as named radio groups', () => {
    const onThemeChange = vi.fn();
    renderPanel({ onDetailPanelChange: vi.fn(), onThemeChange });
    for (const [legend, options] of [
      ['Farbschema', ['System', 'Weiß', 'Sand', 'Schiefer', 'Dunkel']],
      ['Darstellungsdichte', ['Kompakt', 'Komfort']],
      ['Modellvorschau', [de.displayPreferenceThumbnail, de.displayPreferenceRender]],
      [de.settingsDetailDefault, [de.detailPanelAuto, de.detailPanelPinned]],
    ] as const) {
      const group = screen.getByRole('group', { name: legend });
      expect(within(group).getAllByRole('radio').map(r => r.closest('label')?.textContent)).toEqual(options);
    }
    fireEvent.click(within(screen.getByRole('group', { name: 'Farbschema' })).getByRole('radio', { name: 'Dunkel' }));
    expect(onThemeChange).toHaveBeenCalledWith('dark');
    fireEvent.click(screen.getByRole('radio', { name: 'Weiß' }));
    expect(onThemeChange).toHaveBeenCalledWith('white');
    section('language');
    const language = screen.getByRole('group', { name: 'Sprache' });
    expect(within(language).getAllByRole('radio').map(r => r.closest('label')?.textContent)).toEqual(['Deutsch', 'English', 'Español', 'Français']);
    expect(within(language).getByRole('radio', { name: 'Deutsch' })).toBeChecked();
  });

  it('switches the language through the radio group', () => {
    renderPanel();
    section('language');
    fireEvent.click(screen.getByRole('radio', { name: 'English' }));
    expect(screen.getByRole('group', { name: 'Language' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'English' })).toBeChecked();
  });
});

describe('SettingsPanel slicer list', () => {
  const slicers = [
    { id: 'a', name: 'Bambu Studio', path: '/opt/bambu' },
    { id: 'b', name: 'OrcaSlicer', path: '/opt/orca' },
    { id: 'c', name: 'PrusaSlicer', path: '/opt/prusa' },
  ];

  it('puts the drag-out section above the slicer list', async () => {
    renderPanel({ slicers, primarySlicerId: 'a' });
    section('handover');
    const heading = await screen.findByRole('heading', { level: 3, name: new RegExp(de.settingsSecHandover) });
    openAdvanced('handover');
    expect(screen.getAllByRole('switch', { name: de.dgSwitchLabel })).toHaveLength(1);
    // The slicer list is the next entry of the overview, and its section follows the drag-out section in the page.
    expect(titlesOf('Slicer & Dienste').slice(0, 2)).toEqual([de.settingsSecHandover, 'Installierte Slicer']);
    const slicerSection = document.getElementById('settings-sec-slicers')!.closest('section')!;
    expect(heading.compareDocumentPosition(slicerSection) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    section('slicers');
    const firstRemove = screen.getAllByRole('button', { name: /aus der Slicer-Liste entfernen/ })[0];
    expect(heading.compareDocumentPosition(firstRemove) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('removes with a real, individually named button', () => {
    const { props } = renderPanel({ slicers, primarySlicerId: 'a' });
    section('slicers');
    const button = screen.getByRole('button', { name: 'OrcaSlicer aus der Slicer-Liste entfernen' });
    expect(button.tagName).toBe('BUTTON');
    expect(button).toHaveAttribute('type', 'button');
    expect(screen.getAllByRole('button', { name: /aus der Slicer-Liste entfernen/ })).toHaveLength(3);
    fireEvent.click(button);
    expect(props.onRemoveSlicer).toHaveBeenCalledWith('b');
  });

  it('offers the default slicer as a radio group with one named option per slicer', () => {
    const { props } = renderPanel({ slicers, primarySlicerId: 'b' });
    section('slicers');
    const group = screen.getByRole('group', { name: de.slicerDefaultLegend });
    expect(within(group).getAllByRole('radio').map(r => r.getAttribute('aria-label'))).toEqual(['Bambu Studio', 'OrcaSlicer', 'PrusaSlicer']);
    expect(within(group).getByRole('radio', { name: 'OrcaSlicer' })).toBeChecked();
    expect(within(group).getByRole('radio', { name: 'Bambu Studio' })).not.toBeChecked();
    fireEvent.click(within(group).getByRole('radio', { name: 'PrusaSlicer' }));
    expect(props.onSetPrimarySlicer).toHaveBeenCalledWith('c');
  });

  it('moves the focus to the next entry after a removal, and to the add button after the last one', () => {
    const { rerender } = renderPanel({ slicers, primarySlicerId: 'a' });
    section('slicers');
    fireEvent.click(screen.getByRole('button', { name: 'OrcaSlicer aus der Slicer-Liste entfernen' }));
    rerender({ slicers: [slicers[0], slicers[2]] });
    expect(screen.getByRole('radio', { name: 'PrusaSlicer' })).toHaveFocus();
    fireEvent.click(screen.getByRole('button', { name: 'PrusaSlicer aus der Slicer-Liste entfernen' }));
    rerender({ slicers: [slicers[0]] });
    expect(screen.getByRole('button', { name: de.addSlicer })).toHaveFocus();
  });

  it('keeps the focus where it is while the removal has not happened', () => {
    const { rerender } = renderPanel({ slicers, primarySlicerId: 'a' });
    section('slicers');
    const button = screen.getByRole('button', { name: 'Bambu Studio aus der Slicer-Liste entfernen' });
    button.focus();
    fireEvent.click(button);
    rerender({ slicers: [...slicers] });
    expect(button).toHaveFocus();
  });
});

describe('SettingsPanel focus handling', () => {
  function withTrigger() {
    const trigger = document.createElement('button');
    trigger.textContent = 'Auslöser';
    document.body.append(trigger);
    trigger.focus();
    return trigger;
  }

  it('gives the focus back to the opener when a docked panel closes', () => {
    const trigger = withTrigger();
    const { unmount } = render(<span />);
    unmount();
    const panel = renderPanel();
    expect(tab('Allgemein')).toHaveFocus();
    panel.unmountAll();
    expect(trigger).toHaveFocus();
    trigger.remove();
  });

  it('as an overlay it is a modal dialog that keeps Tab inside and returns the focus when it closes', () => {
    const trigger = withTrigger();
    const outside = document.createElement('button');
    outside.textContent = 'Hintergrund';
    document.body.append(outside);
    const panel = renderPanel({ overlay: true });
    const dialog = screen.getByRole('dialog', { name: 'Einstellungen' });
    expect(dialog).toHaveAttribute('aria-modal', 'true');
    expect(tab('Allgemein')).toHaveFocus();
    outside.focus();
    expect(dialog.contains(document.activeElement)).toBe(true);
    // Shift+Tab from the first control wraps to the last one inside the dialog.
    const close = screen.getByRole('button', { name: 'Einstellungen schließen' });
    close.focus();
    fireEvent.keyDown(close, { key: 'Tab', shiftKey: true });
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(close);
    panel.unmountAll();
    expect(trigger).toHaveFocus();
    trigger.remove(); outside.remove();
  });

  it('as an overlay Escape closes the topmost layer first: a confirmation, then the panel', () => {
    const { props } = renderPanel({ overlay: true });
    section('reset');
    fireEvent.click(screen.getByRole('button', { name: 'Katalog zurücksetzen …' }));
    expect(screen.getAllByRole('dialog')).toHaveLength(2);
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.getAllByRole('dialog')).toHaveLength(1);
    expect(props.onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(props.onClose).toHaveBeenCalledTimes(1);
  });

  it('as an overlay the background cannot be clicked', () => {
    renderPanel({ overlay: true });
    const outside = document.createElement('button');
    const onClick = vi.fn();
    outside.addEventListener('click', onClick);
    document.body.append(outside);
    fireEvent.click(outside);
    expect(onClick).not.toHaveBeenCalled();
    outside.remove();
  });
});

describe('SettingsPanel program behavior section', () => {
  const answer = (closeBehavior: unknown) => vi.mocked(invoke).mockImplementation((async (command: string) =>
    command === 'get_close_behavior' ? closeBehavior : command === 'get_linux_menu_status' ? null : { enabled: false, untilMs: null }) as typeof invoke);

  it('drops its title once both controls report that the system offers nothing', async () => {
    answer(null);
    renderPanel();
    section('controls');
    expect(await screen.findByRole('switch', { name: de.singleKeyShortcutsTitle })).toBeVisible();
    await waitFor(() => expect(navItem('program')).toBeNull());
    expect(titlesOf('Allgemein')).not.toContain(de.settingsSecProgram);
    expect(screen.queryByRole('heading', { level: 3, name: de.settingsSecProgram })).toBeNull();
    expect(screen.queryByRole('radio', { name: de.closeActionExit })).toBeNull();
  });

  it('shows the section while a control has something to offer', async () => {
    answer({ action: 'exit', trayAvailable: true, supported: true, platform: 'windows' });
    renderPanel();
    await waitFor(() => expect(navItem('program')).not.toBeNull());
    section('program');
    openAdvanced('program');
    expect(await screen.findByRole('radio', { name: de.closeActionExit })).toBeVisible();
    expect(screen.getByRole('heading', { level: 3, name: de.settingsSecProgram })).toBeVisible();
  });

  it('finds the close behavior through its keyword "Tray"', async () => {
    answer({ action: 'exit', trayAvailable: true, supported: true, platform: 'windows' });
    renderPanel();
    fireEvent.change(screen.getByRole('searchbox', { name: de.settingsSearch }), { target: { value: 'Tray' } });
    expect(await screen.findByRole('radio', { name: de.closeActionExit })).toBeVisible();
    expect(screen.queryByText(de.settingsNoResults)).toBeNull();
  });
});

describe('SettingsPanel switches and container paths', () => {
  it('turns the single-key shortcuts on and off with a switch that is tied to its explanation', () => {
    const onSingleKeyShortcutsChange = vi.fn();
    renderPanel({ singleKeyShortcuts: true, onSingleKeyShortcutsChange });
    section('controls');
    const toggle = screen.getByRole('switch', { name: de.singleKeyShortcutsTitle });
    expect(toggle).toHaveAttribute('aria-checked', 'true');
    expect(toggle).toHaveAccessibleDescription(de.singleKeyShortcutsDescription);
    fireEvent.click(toggle);
    expect(onSingleKeyShortcutsChange).toHaveBeenCalledWith(false);
  });

  it('marks the catalog path in the container as a container path', () => {
    renderPanel({ catalogBaseDir: '/config/catalog' }, true);
    fireEvent.click(tab('Katalog'));
    expect(screen.getByText(de.containerCatalogPath.replace('{path}', '/config/catalog'))).toBeVisible();
  });
});

it.each([[1440, 800], [800, 1440]])('returns focus to the original opener after resize %i → %i', (start, end) => {
  const original = window.innerWidth;
  const opener = document.createElement('button'); document.body.append(opener); opener.focus();
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: start });
  const { unmountAll } = renderPanel();
  const selected = tab('Allgemein'); selected.focus();
  act(() => { Object.defineProperty(window, 'innerWidth', { configurable: true, value: end }); window.dispatchEvent(new Event('resize')); });
  expect(selected).toHaveFocus();
  unmountAll(); expect(opener).toHaveFocus();
  opener.remove(); Object.defineProperty(window, 'innerWidth', { configurable: true, value: original });
});

it('keeps an open reset confirmation above the panel when resizing to an overlay', async () => {
  const original = window.innerWidth;
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1440 });
  const { props } = renderPanel({ section: 'reset' });
  const reset = screen.getByRole('button', { name: `${de.resetCatalog} …` });
  reset.focus(); fireEvent.click(reset);
  const confirmation = screen.getByRole('dialog', { name: de.resetCatalogQuestion });
  const cancel = within(confirmation).getByRole('button', { name: de.cancel });
  expect(cancel).toHaveFocus();
  act(() => { Object.defineProperty(window, 'innerWidth', { configurable: true, value: 800 }); window.dispatchEvent(new Event('resize')); });
  expect(screen.getByRole('dialog', { name: de.resetCatalogQuestion })).toBe(confirmation);
  expect(cancel).toHaveFocus();
  fireEvent.click(screen.getByRole('button', { name: de.settingsClose }));
  expect(props.onClose).not.toHaveBeenCalled();
  fireEvent.click(within(confirmation).getByRole('button', { name: de.resetBackupFirst }));
  await waitFor(() => expect(props.onExportCatalog).toHaveBeenCalledOnce());
  await within(confirmation).findByRole('button', { name: de.resetBackupDone });
  fireEvent.keyDown(cancel, { key: 'Escape' });
  expect(screen.queryByRole('dialog', { name: de.resetCatalogQuestion })).toBeNull();
  expect(props.onClose).not.toHaveBeenCalled();
  fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
  expect(props.onClose).toHaveBeenCalledOnce();
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: original });
});

it('preserves token drafts only for the open panel and never duplicates section IDs', async () => {
  const previous = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (command, args) => command === 'get_thingiverse_settings'
    ? { enabled: true, hasToken: false, tokenMask: null, usageToday: 0, dailyLimit: 1000 } : previous(command, args));
  try {
    const { unmountAll } = renderPanel({ section: 'thingiverse', overlay: true });
    openAdvanced('thingiverse');
    const field = await screen.findByLabelText(de.tvTokenLabel);
    expect(field).toBeVisible();
    fireEvent.change(field, { target: { value: 'unsaved-secret' } });
    fireEvent.click(tab('Allgemein'));
    expect(field).not.toBeVisible();
    const close = screen.getByRole('button', { name: de.settingsClose });
    close.focus();
    fireEvent.keyDown(close, { key: 'Tab', shiftKey: true });
    expect(document.activeElement?.closest('[hidden]')).toBeNull();
    expect(field).not.toHaveFocus();
    section('thingiverse');
    expect(screen.getByLabelText(de.tvTokenLabel)).toBe(field);
    expect(field).toHaveValue('unsaved-secret');
    const ids = [...document.querySelectorAll('[id]')].map(node => node.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'test_thingiverse_token')).toHaveLength(0);
    unmountAll();
    renderPanel({ section: 'thingiverse' });
    openAdvanced('thingiverse');
    expect(await screen.findByLabelText(de.tvTokenLabel)).toHaveValue('');
  } finally { vi.mocked(invoke).mockImplementation(previous); }
});

it('does not skip the Windows disclosure while tabbing through Services', async () => {
  const platform = vi.spyOn(navigator, 'platform', 'get').mockReturnValue('Win32');
  try {
    // A changed theme enables "Reset all" in the footer, so a control follows the disclosure and the dialog does not wrap there.
    renderPanel({ initialTab: 'services', overlay: true, themeSetting: 'dark' });
    openAdvanced('handover');
    const summary = await screen.findByText(de.dgWinSummary);
    summary.focus();
    expect(fireEvent.keyDown(summary, { key: 'Tab' })).toBe(true);
    expect(summary).toHaveFocus();
    expect(fireEvent.keyDown(summary, { key: 'Tab', shiftKey: true })).toBe(true);
    expect(summary).toHaveFocus();
  } finally { platform.mockRestore(); }
});

it('renders an inert scrim beside the scrollable overlay content', () => {
  renderPanel({ overlay: true });
  const dialog = screen.getByRole('dialog', { name: de.settingsTitle });
  const scrim = dialog.querySelector('.settings-panel-scrim');
  expect(scrim).toHaveAttribute('aria-hidden', 'true');
  expect(scrim?.nextElementSibling).toHaveClass('settings-panel-aside');
  expect(dialog.querySelector('.overflow-y-auto')).not.toBeNull();
});
it('aligns the version block with the other settings content', () => {
  renderPanel({ section: 'about' });
  expect(screen.getByText('3MF Katalog Manager').parentElement).toHaveClass('text-left');
});

function mouseClick(target: Element) {
  fireEvent.mouseDown(target, { button: 0 });
  fireEvent.mouseUp(target, { button: 0 });
  fireEvent.click(target);
}

it('closes on a complete scrim click and restores the opener on unmount', () => {
  const opener = document.createElement('button');
  document.body.append(opener); opener.focus();
  const { props, unmountAll } = renderPanel({ overlay: true });
  mouseClick(document.querySelector('.settings-panel-scrim')!);
  expect(props.onClose).toHaveBeenCalledTimes(1);
  unmountAll();
  expect(opener).toHaveFocus();
  opener.remove();
});

it('ignores panel clicks, incomplete clicks, right clicks and drags out of the panel', () => {
  const { props } = renderPanel({ overlay: true });
  const scrim = document.querySelector('.settings-panel-scrim')!;
  const panel = document.querySelector('.settings-panel-aside')!;
  mouseClick(panel);
  fireEvent.mouseUp(scrim, { button: 0 });
  fireEvent.mouseDown(panel, { button: 0 });
  fireEvent.mouseUp(scrim, { button: 0 });
  fireEvent.click(scrim);
  fireEvent.mouseDown(scrim, { button: 2 });
  fireEvent.mouseUp(scrim, { button: 2 });
  expect(props.onClose).not.toHaveBeenCalled();
});

it('ignores the scrim while a reset confirmation is above the settings', () => {
  const { props } = renderPanel({ overlay: true });
  section('reset');
  fireEvent.click(screen.getByRole('button', { name: 'Katalog zurücksetzen …' }));
  mouseClick(document.querySelector('.settings-panel-scrim')!);
  expect(screen.getAllByRole('dialog')).toHaveLength(2);
  expect(props.onClose).not.toHaveBeenCalled();
  fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
  mouseClick(document.querySelector('.settings-panel-scrim')!);
  expect(props.onClose).toHaveBeenCalledTimes(1);
});


describe('settings search, session changes and defaults', () => {
  beforeEach(() => { resetSettingsBaseline(); captureUiSettingsBaseline(); });
  it('filters the overview by help, section and tab names, jumps to the next match and reports no results', async () => {
    renderPanel();
    const search = screen.getByRole('searchbox', { name: de.settingsSearch });
    expectLiteralInput(search);
    fireEvent.change(search, { target: { value: 'neu importierter' } });
    expect(navItem('import')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('heading', { name: de.settingsSecImport })).toBeVisible();
    expect(navItem('appearance')).toBeNull();
    expect(screen.queryByRole('heading', { name: de.settingsSecAppearance })).toBeNull();
    fireEvent.change(search, { target: { value: 'Darstellung' } });
    expect(navItem('appearance')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('group', { name: de.themeLegend })).toBeVisible();
    // The name of a tab finds all of its sections.
    fireEvent.change(search, { target: { value: 'Allgemein' } });
    expect(titlesOf('Allgemein').slice(0, 2)).toEqual(['Darstellung', 'Sprache']);
    expect(groupTitles()).toEqual(['Allgemein']);
    section('language');
    expect(screen.getByRole('group', { name: de.languageTitle })).toBeVisible();
    fireEvent.change(search, { target: { value: 'zzzzzzzz' } });
    expect(screen.getByText(de.settingsNoResults)).toBeVisible();
    expect(allItems()).toHaveLength(0);
    expect(groupTitles()).toHaveLength(0);
    fireEvent.change(search, { target: { value: '' } });
    expect(groupTitles()).toHaveLength(5);
    await act(async () => {});
  });
  it('only shows another section while searching: the chosen one is kept and comes back', async () => {
    const onSectionChange = vi.fn();
    renderPanel({ onSectionChange });
    section('language');
    onSectionChange.mockClear();
    const search = screen.getByRole('searchbox', { name: de.settingsSearch });
    fireEvent.change(search, { target: { value: 'neu importierter' } });
    expect(navItem('import')).toHaveAttribute('aria-current', 'page');
    fireEvent.change(search, { target: { value: 'Tray' } });
    fireEvent.change(search, { target: { value: '' } });
    expect(onSectionChange).not.toHaveBeenCalled();
    expect(navItem('language')).toHaveAttribute('aria-current', 'page');
    // Cleared straight from a search that matched another section, without a step in between.
    fireEvent.change(search, { target: { value: 'neu importierter' } });
    fireEvent.change(search, { target: { value: '' } });
    await act(async () => {});
    expect(onSectionChange).not.toHaveBeenCalled();
    expect(navItem('language')).toHaveAttribute('aria-current', 'page');
    await act(async () => {});
  });
  it('opens advanced search results and keeps the matching control keyboard reachable', async () => {
    renderPanel();
    const section = document.getElementById('settings-sec-handover')!.closest('section')!;
    expect(section.querySelector('details')).not.toHaveAttribute('open');
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'Dateien in andere Programme' } });
    expect(section.querySelector('details')).toHaveAttribute('open');
    fireEvent.click(tab('Slicer & Dienste'));
    await act(async () => {});
    expect(navItem('handover')).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('switch', { name: de.dgSwitchLabel })).toBeVisible();
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: de.settingsAdvanced } });
    expect(screen.getByRole('switch', { name: de.dgSwitchLabel })).toBeVisible();
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: '' } });
    expect(section.querySelector('details')).not.toHaveAttribute('open');
  });
  it('uses startup values across dialog lifetimes, labels the dot and counts changes', async () => {
    const panel = renderPanel({ onSingleKeyShortcutsChange: vi.fn() });
    panel.rerender({ themeSetting: 'dark', singleKeyShortcuts: false });
    expect(screen.getByRole('img', { name: `${de.themeLegend}: ${de.settingsChanged}` })).toBeVisible();
    // Each changed section gets a dot in the overview that names it; an untouched one gets none.
    expect(within(navItem('appearance')).getByRole('img', { name: `${de.settingsSecAppearance}: ${de.settingsChanged}` })).toBeVisible();
    expect(within(navItem('controls')).getByRole('img', { name: `${de.settingsSecControls}: ${de.settingsChanged}` })).toBeVisible();
    expect(within(navItem('language')).queryByRole('img')).toBeNull();
    expect(screen.getByText('2 seit dem Öffnen geändert')).toBeVisible();
    panel.unmountAll();
    const reopened = renderPanel({ themeSetting: 'dark' });
    expect(screen.getByText('1 seit dem Öffnen geändert')).toBeVisible();
    reopened.rerender({ themeSetting: 'system' });
    expect(screen.getByText('0 seit dem Öffnen geändert')).toBeVisible();
    await act(async () => {});
  });
  it('resets a row to its default even when the startup value differs', async () => {
    resetSettingsBaseline();
    localStorage.setItem('3mf-katalog-theme', 'dark');
    captureUiSettingsBaseline();
    const panel = renderPanel({ themeSetting: 'dark' });
    expect(screen.getByText('0 seit dem Öffnen geändert')).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: `${de.settingsReset}: ${de.themeLegend}` }));
    expect(panel.props.onThemeChange).toHaveBeenCalledWith('system');
    panel.rerender({ themeSetting: 'system' });
    expect(screen.getByText('1 seit dem Öffnen geändert')).toBeVisible();
    await act(async () => {});
  });
  it('resets all tabs only after confirmation, even while searching', async () => {
    const panel = renderPanel({ themeSetting: 'dark', uiDensity: 'comfort' });
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'Farbschema' } });
    expect(screen.queryByRole('group', { name: de.densityLegend })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.settingsResetAll }));
    const dialog = screen.getByRole('dialog', { name: de.settingsResetAll });
    expect(panel.props.onThemeChange).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole('button', { name: de.cancel }));
    expect(panel.props.onThemeChange).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: de.settingsResetAll }));
    fireEvent.click(within(screen.getByRole('dialog', { name: de.settingsResetAll })).getByRole('button', { name: de.settingsResetAll }));
    await waitFor(() => expect(panel.props.onUiDensityChange).toHaveBeenCalledWith('compact'));
    expect(panel.props.onThemeChange).toHaveBeenCalledWith('system');
  });
  it('counts and resets a change in a tab that was never opened', async () => {
    resetSettingsBaseline();
    localStorage.removeItem('3mf-katalog-theme');
    captureUiSettingsBaseline();
    const panel = renderPanel({ initialTab: 'info' });
    await act(async () => {});
    panel.rerender({ themeSetting: 'dark' });
    expect(await screen.findByText('1 seit dem Öffnen geändert')).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: de.settingsResetAll }));
    fireEvent.click(within(screen.getByRole('dialog', { name: de.settingsResetAll })).getByRole('button', { name: de.settingsResetAll }));
    await waitFor(() => expect(panel.props.onThemeChange).toHaveBeenCalledWith('system'));
    await act(async () => {});
  });
  it('does not count guessed values or offer reset after a preference read fails', async () => {
    const previous = vi.mocked(invoke).getMockImplementation()!;
    const commands = ['get_import_rename_enabled', 'get_sync_on_start', 'get_sync_auto_add'];
    vi.mocked(invoke).mockImplementation(async (command, args) => commands.includes(command) ? true : previous(command, args));
    await captureSettingsBaseline();
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (commands.includes(command)) throw new Error('read failed');
      return previous(command, args);
    });
    try {
      renderPanel({ section: 'import' });
      await waitFor(() => expect(screen.getAllByRole('alert').length).toBeGreaterThan(0));
      for (const [label, id] of [[de.importRenameTitle, 'import'], [de.syncOnStartLabel, 'sync'], [de.syncAutoAddLabel, 'sync']]) {
        section(id);
        expect(screen.queryByRole('img', { name: `${label}: ${de.settingsChanged}` })).toBeNull();
        expect(screen.getByRole('button', { name: `${de.settingsReset}: ${label}` })).toBeDisabled();
      }
      expect(document.querySelectorAll('[data-settings-nav-item] [role="img"]')).toHaveLength(0);
    } finally { vi.mocked(invoke).mockImplementation(previous); }
  });
  it('provides the search and reset labels in German and English', async () => {
    renderPanel();
    expect(screen.getByRole('searchbox', { name: de.settingsSearch })).toBeVisible();
    section('language');
    fireEvent.click(screen.getByRole('radio', { name: 'English' }));
    expect(screen.getByRole('searchbox', { name: en.settingsSearch })).toBeVisible();
    expect(screen.getByRole('button', { name: en.settingsResetAll })).toBeVisible();
    await act(async () => {});
  });
});


it('wires catalog view, all sort keys, direction and bundles through existing handlers', async () => {
  const onViewChange = vi.fn(), onSortChange = vi.fn(), onSortDirectionChange = vi.fn(), onCollapseBundlesChange = vi.fn();
  renderPanel({ onViewChange, onSortChange, onSortDirectionChange, onCollapseBundlesChange });
  chooseSelect(screen.getByRole('combobox', { name: de.settingsView }), 'groupedList', 'keyboard');
  expect(onViewChange).toHaveBeenCalledWith('groupedList');
  for (const key of ['name', 'imported', 'modified', 'size', 'vol', 'printStatus', 'viewed']) {
    chooseSelect(screen.getByRole('combobox', { name: de.settingsSort }), key);
    expect(onSortChange).toHaveBeenLastCalledWith(key);
  }
  chooseSelect(screen.getByRole('combobox', { name: de.settingsDirection }), 'desc');
  expect(onSortDirectionChange).toHaveBeenCalledWith('desc');
  fireEvent.click(screen.getByRole('switch', { name: de.bundleCollapseToggle }));
  expect(onCollapseBundlesChange).toHaveBeenCalledWith(false);
  await act(async () => {});
});

it('offers the subfolder scope as a switch with reset and a changed mark', async () => {
  const onIncludeSubfoldersChange = vi.fn();
  const panel = renderPanel({ includeSubfolders: true, onIncludeSubfoldersChange });
  section('controls');
  fireEvent.click(screen.getByRole('switch', { name: de.subfoldersSetting }));
  expect(onIncludeSubfoldersChange).toHaveBeenCalledWith(false);
  panel.rerender({ includeSubfolders: false });
  expect(screen.getByRole('switch', { name: de.subfoldersSetting })).toHaveAttribute('aria-checked', 'false');
  expect(screen.getByRole('img', { name: `${de.subfoldersSetting}: ${de.settingsChanged}` })).toBeVisible();
  fireEvent.click(screen.getByRole('button', { name: new RegExp(de.settingsReset) }));
  expect(onIncludeSubfoldersChange).toHaveBeenLastCalledWith(true);
  await act(async () => {});
});
