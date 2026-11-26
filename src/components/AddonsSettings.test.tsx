import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { AddonsSettings } from './AddonsSettings';
import { resetAddonStatusForTests } from '../hooks/useAddonStatus';
import { de } from '../i18n/de';
import * as api from '../lib/api/addons';
import type { AddonProgress, AddonStatus } from '../lib/api/addons';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../lib/api/addons', async importOriginal => ({
  ...(await importOriginal<typeof import('../lib/api/addons')>()),
  getAddonStatus: vi.fn(), installAddon: vi.fn(), cancelAddonInstall: vi.fn(), removeAddon: vi.fn(),
}));

const status = (patch: Partial<AddonStatus> = {}): AddonStatus => ({
  available: true, state: 'notInstalled', installedVersion: null, appVersion: '0.20.0', sizeBytes: null, installing: false, ...patch,
});
const installed = status({ state: 'installed', installedVersion: '0.20.0', sizeBytes: 5 * 1024 * 1024 });

function setup(initial: AddonStatus) {
  vi.mocked(api.getAddonStatus).mockResolvedValue(initial);
  return render(<LanguageProvider><AddonsSettings /></LanguageProvider>);
}

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  resetAddonStatusForTests();
  vi.mocked(api.getAddonStatus).mockReset();
  vi.mocked(api.installAddon).mockReset();
  vi.mocked(api.cancelAddonInstall).mockReset().mockResolvedValue(undefined);
  vi.mocked(api.removeAddon).mockReset();
});

describe('AddonsSettings states', () => {
  it('offers "Installieren" when nothing is installed and says the download starts on click', async () => {
    setup(status());
    expect(await screen.findByRole('button', { name: de.addonInstall })).toBeInTheDocument();
    expect(screen.getByText(de.addonStateNotInstalled)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.addonRemove })).toBeNull();
    expect(screen.getByText(de.addonDownloadNote)).toBeInTheDocument();
    expect(api.installAddon).not.toHaveBeenCalled();
  });

  it('shows version and size of an installed package with only "Entfernen"', async () => {
    setup(installed);
    expect(await screen.findByText(de.addonStateInstalled)).toBeInTheDocument();
    expect(screen.getByText('0.20.0')).toBeInTheDocument();
    expect(screen.getByText('5,0 MB')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.addonRemove })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.addonInstall })).toBeNull();
    expect(screen.queryByRole('button', { name: de.addonUpdate })).toBeNull();
  });

  it('names both versions and offers "Aktualisieren" when the package does not match the app', async () => {
    setup(status({ state: 'updateAvailable', installedVersion: '0.19.0', appVersion: '0.20.0', sizeBytes: 1024 }));
    expect(await screen.findByText('Update verfügbar (installiert 0.19.0, passend 0.20.0)')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.addonUpdate })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.addonRemove })).toBeInTheDocument();
  });

  it('offers "Neu installieren" for a damaged package', async () => {
    setup(status({ state: 'broken', installedVersion: '0.20.0' }));
    expect(await screen.findByText(de.addonStateBroken)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.addonReinstall })).toBeInTheDocument();
  });

  it('only says "not available" where add-ons cannot run', async () => {
    setup(status({ available: false }));
    expect(await screen.findByText(de.addonUnavailableHere)).toBeInTheDocument();
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('shows a failed status read with "Erneut laden"', async () => {
    vi.mocked(api.getAddonStatus).mockRejectedValueOnce({ message: 'addonUnavailable', expected: true });
    vi.mocked(api.getAddonStatus).mockResolvedValue(status());
    render(<LanguageProvider><AddonsSettings /></LanguageProvider>);
    expect(await screen.findByRole('alert')).toHaveTextContent(de.errAddonUnavailable);
    fireEvent.click(screen.getByRole('button', { name: de.settingReload }));
    expect(await screen.findByRole('button', { name: de.addonInstall })).toBeInTheDocument();
  });
});

describe('AddonsSettings install', () => {
  it('shows progress per phase as an accessible progress bar and moves focus to the next action afterwards', async () => {
    let report!: (p: AddonProgress) => void;
    let finish!: (s: AddonStatus) => void;
    vi.mocked(api.installAddon).mockImplementation((onProgress) => { report = onProgress; return new Promise(resolve => { finish = resolve; }); });
    setup(status());
    fireEvent.click(await screen.findByRole('button', { name: de.addonInstall }));
    // Before the first message there is already a bar without value.
    expect(screen.getByRole('progressbar', { name: de.addonProgressLabel })).not.toHaveAttribute('aria-valuenow');

    act(() => report({ phase: 'manifest', done: 0, total: null }));
    expect(screen.getByText(de.addonPhaseManifest)).toBeInTheDocument();
    act(() => report({ phase: 'download', done: 1024 * 1024, total: 4 * 1024 * 1024 }));
    const bar = screen.getByRole('progressbar');
    expect(bar).toHaveAttribute('aria-valuenow', String(1024 * 1024));
    expect(bar).toHaveAttribute('aria-valuemax', String(4 * 1024 * 1024));
    expect(bar).toHaveAttribute('aria-valuetext', 'Paket wird heruntergeladen: 1,0 MB von 4,0 MB');
    expect(screen.queryByRole('button', { name: de.addonInstall })).toBeNull();
    act(() => report({ phase: 'verify', done: 0, total: null }));
    expect(screen.getByText(de.addonPhaseVerify)).toBeInTheDocument();
    act(() => report({ phase: 'unpack', done: 0, total: null }));
    expect(screen.getByText(de.addonPhaseUnpack)).toBeInTheDocument();
    act(() => report({ phase: 'check', done: 0, total: null }));
    expect(screen.getByText(de.addonPhaseCheck)).toBeInTheDocument();

    await act(async () => { finish(installed); });
    expect(screen.getByRole('status')).toHaveTextContent(de.addonInstalledDone);
    expect(screen.queryByRole('progressbar')).toBeNull();
    // The pressed button is gone; focus lands on the main action of the new state.
    expect(screen.getByRole('button', { name: de.addonRemove })).toHaveFocus();
  });

  it('cancels through the backend and reports the cancellation, not an error', async () => {
    let fail!: (e: unknown) => void;
    vi.mocked(api.installAddon).mockImplementation(() => new Promise((_, reject) => { fail = reject; }));
    setup(status());
    fireEvent.click(await screen.findByRole('button', { name: de.addonInstall }));
    fireEvent.click(screen.getByRole('button', { name: de.cancel }));
    expect(api.cancelAddonInstall).toHaveBeenCalledOnce();
    await act(async () => { fail({ message: 'cancelled', expected: true }); });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('status')).toHaveTextContent(de.addonCancelled);
    expect(await screen.findByRole('button', { name: de.addonInstall })).toHaveFocus();
  });

  it.each([
    ['addonSignatureInvalid', de.errAddonSignatureInvalid],
    ['addonDiskFull', de.errAddonDiskFull],
    ['addonNotPublished', de.errAddonNotPublished],
  ])('shows the translated text for %s', async (code, text) => {
    vi.mocked(api.installAddon).mockRejectedValue({ message: code, expected: true });
    setup(status());
    fireEvent.click(await screen.findByRole('button', { name: de.addonInstall }));
    expect(await screen.findByRole('alert')).toHaveTextContent(text);
    expect(screen.queryByRole('alert')).not.toHaveTextContent(code);
    expect(screen.getByRole('button', { name: de.addonInstall })).toBeInTheDocument();
  });

  it('shows a running install found on arrival (opened again during the download)', async () => {
    setup(status({ installing: true }));
    expect(await screen.findByRole('progressbar', { name: de.addonProgressLabel })).toBeInTheDocument();
    expect(screen.getByText(de.addonInstalling)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: de.addonInstall })).toBeNull();
  });
});

describe('AddonsSettings remove', () => {
  it('asks first; "Abbrechen" changes nothing', async () => {
    setup(installed);
    const trigger = await screen.findByRole('button', { name: de.addonRemove });
    trigger.focus();
    fireEvent.click(trigger);
    const dialog = screen.getByRole('dialog', { name: de.addonRemoveTitle });
    expect(within(dialog).getByRole('button', { name: de.cancel })).toHaveFocus();
    fireEvent.click(within(dialog).getByRole('button', { name: de.cancel }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(api.removeAddon).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: de.addonRemove })).toHaveFocus();
  });

  it('removes after confirmation, announces it and moves focus to "Installieren"', async () => {
    vi.mocked(api.removeAddon).mockResolvedValue(status());
    setup(installed);
    fireEvent.click(await screen.findByRole('button', { name: de.addonRemove }));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: de.addonRemove }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent(de.addonRemovedDone));
    expect(api.removeAddon).toHaveBeenCalledOnce();
    expect(screen.getByText(de.addonStateNotInstalled)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.addonInstall })).toHaveFocus();
  });

  it('shows the error of a failed removal and keeps the entry', async () => {
    vi.mocked(api.removeAddon).mockRejectedValue({ message: 'addonBusy', expected: true });
    setup(installed);
    fireEvent.click(await screen.findByRole('button', { name: de.addonRemove }));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: de.addonRemove }));
    expect(await screen.findByRole('alert')).toHaveTextContent(de.errAddonBusy);
    expect(screen.getByText(de.addonStateInstalled)).toBeInTheDocument();
  });
});
