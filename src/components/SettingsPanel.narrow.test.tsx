import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { RuntimeEnvironmentProvider } from '../hooks/useRuntimeEnvironment';
import { SettingsPanel, type SettingsPanelProps } from './SettingsPanel';
import { de } from '../i18n/de';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async (command: string) => command === 'list_source_folders' || command === 'list_blocked_auto_tags' ? [] : command === 'get_data_paths' ? { data: '/d', logs: '/l' } : { enabled: false, untilMs: null }) }));
vi.mock('../diagnostics/DiagnosticsContext', () => ({ useDiagnostics: () => ({ openBugReport: vi.fn() }) }));

const original = window.innerWidth;
const setWidth = (width: number) => { Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: width }); };
beforeEach(() => { localStorage.setItem('3mf-katalog-language', 'de'); setWidth(500); });
afterEach(() => { cleanup(); setWidth(original); });

function renderPanel(overrides: Partial<SettingsPanelProps> = {}) {
  const props: SettingsPanelProps = {
    overlay: true, onClose: vi.fn(), onOpenPrinters: vi.fn(),
    themeSetting: 'system', onThemeChange: vi.fn(), uiDensity: 'compact', onUiDensityChange: vi.fn(),
    displayPreference: 'thumbnail', onDisplayPreferenceChange: vi.fn(),
    slicers: [], primarySlicerId: null, onAddSlicer: vi.fn(), addSlicerError: null, onRemoveSlicer: vi.fn(), onSetPrimarySlicer: vi.fn(),
    onScanCatalogIssues: vi.fn(), cleanupScanning: false, cleanupError: null,
    onExportCatalog: vi.fn(async () => true), catalogModelCount: 0, catalogFolderCount: 0,
    onCatalogReset: vi.fn(), onImportCatalog: vi.fn(), onClearCatalogBackupError: vi.fn(), catalogBackupError: null,
    catalogBaseDir: null, onOpenCatalogSetup: vi.fn(),
    update: { currentVersion: '0.20.0', info: null, phase: 'idle', progress: null, error: null, notesError: null, dismissed: false, preview: false,
      checkNow: vi.fn(), startUpdate: vi.fn(), install: vi.fn(), retry: vi.fn(), later: vi.fn(), dismiss: vi.fn(), openNotes: vi.fn(), channelChanged: vi.fn() },
    ...overrides,
  };
  render(<LanguageProvider><RuntimeEnvironmentProvider value={{ container: false }}><SettingsPanel {...props} /></RuntimeEnvironmentProvider></LanguageProvider>);
  return props;
}
const nav = () => document.querySelector<HTMLElement>('[data-settings-nav]')!;
const content = () => document.querySelector<HTMLElement>('[data-settings-content]')!.parentElement!;
const item = (id: string) => document.querySelector<HTMLElement>(`[data-settings-nav-item="${id}"]`)!;
const back = () => screen.queryByRole('button', { name: new RegExp(de.settingsBackToOverview) });

describe('narrow window (under 720 px)', () => {
  it('starts with the overview only, opens one section on its own view and goes back to its entry', () => {
    const props = renderPanel();
    expect(nav()).toBeVisible();
    expect(content()).not.toBeVisible();
    expect(back()).toBeNull();
    fireEvent.click(item('language'));
    expect(props.onClose).not.toHaveBeenCalled();
    expect(nav()).not.toBeVisible();
    expect(content()).toBeVisible();
    expect(screen.getByRole('heading', { level: 3, name: de.settingsSecLanguage })).toHaveFocus();
    fireEvent.click(back()!);
    expect(nav()).toBeVisible();
    expect(content()).not.toBeVisible();
    expect(item('language')).toHaveFocus();
    expect(item('language')).toHaveAttribute('aria-current', 'page');
  });

  it('takes the content out of the layout in the overview (a flex class must not undo [hidden])', () => {
    renderPanel();
    expect(content()).toHaveAttribute('hidden');
    expect(content().classList.contains('hidden')).toBe(true);
    expect(content().classList.contains('flex')).toBe(false);
    fireEvent.click(item('language'));
    expect(content().classList.contains('hidden')).toBe(false);
    expect(content().classList.contains('flex')).toBe(true);
    fireEvent.click(back()!);
    expect(content().classList.contains('hidden')).toBe(true);
    expect(content().classList.contains('flex')).toBe(false);
  });

  it('opens the content of an explicit entry section at once, but only the overview for a merely remembered one', () => {
    renderPanel({ section: 'printData', entrySection: 'printData' });
    expect(content()).toBeVisible();
    expect(nav()).not.toBeVisible();
    expect(screen.getByRole('heading', { level: 3, name: de.settingsSecPrintData })).toHaveFocus();
    cleanup();
    renderPanel({ section: 'printData' });
    expect(nav()).toBeVisible();
    expect(content()).not.toBeVisible();
    expect(item('printData')).toHaveAttribute('aria-current', 'page');
  });

  it('opens straight on the section of a jump request', () => {
    renderPanel({ request: { target: 'slicers', nonce: 1 } });
    expect(content()).toBeVisible();
    expect(screen.getByRole('heading', { level: 3, name: de.settingsSecSlicers })).toHaveFocus();
  });

  it('shows both columns from 720 px on and then needs no back button', () => {
    setWidth(720);
    renderPanel();
    expect(nav()).toBeVisible();
    expect(content()).toBeVisible();
    expect(back()).toBeNull();
  });

  it('search narrows the list; no match shows the notice', () => {
    renderPanel();
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'zzzqqq' } });
    expect(screen.getByText(de.settingsNoResults)).toHaveAttribute('role', 'status');
    expect(document.querySelectorAll('[data-settings-nav-item]')).toHaveLength(0);
  });
});

describe('older tab value', () => {
  it.each([['general', 'appearance'], ['catalog', 'storage'], ['services', 'handover'], ['maintenance', 'check'], ['info', 'version']] as const)(
    'initialTab %s opens on section %s', (tab, id) => {
      setWidth(1024);
      renderPanel({ initialTab: tab });
      act(() => {});
      expect(item(id)).toHaveAttribute('aria-current', 'page');
    });
});
