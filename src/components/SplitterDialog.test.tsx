import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { SplitterDialog } from './SplitterDialog';
import { de } from '../i18n/de';
import * as api from '../lib/api/addons';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../lib/api/addons');

const info: api.EngineInfo = { engine: 'katalog-splitter', version: '0.20.0', protocol: 1, commands: ['ping'], geometry: null, pingMs: 12 };

function open() {
  const onClose = vi.fn();
  const onOpenAddons = vi.fn();
  render(<LanguageProvider><SplitterDialog modelName="Würfel.3mf" onClose={onClose} onOpenAddons={onOpenAddons} /></LanguageProvider>);
  return { onClose, onOpenAddons };
}

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.mocked(api.getSplitterEngineInfo).mockReset();
});

describe('SplitterDialog', () => {
  it('shows a loading state while the splitter starts, then its details', async () => {
    let answer!: (value: api.EngineInfo) => void;
    vi.mocked(api.getSplitterEngineInfo).mockReturnValue(new Promise(resolve => { answer = resolve; }));
    open();
    const dialog = screen.getByRole('dialog', { name: de.splitterName });
    expect(dialog).toHaveAttribute('aria-modal', 'true');
    expect(screen.getByText('Würfel.3mf')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent(de.splitterStarting);
    answer(info);
    expect(await screen.findByText('katalog-splitter')).toBeInTheDocument();
    expect(screen.getByText('0.20.0')).toBeInTheDocument();
    expect(screen.getByText('1')).toBeInTheDocument();
    expect(screen.getByText(de.splitterInfoGeometryNone)).toBeInTheDocument();
    expect(screen.getByText('12 ms')).toBeInTheDocument();
    expect(screen.getByText(de.splitterToolsLater)).toBeInTheDocument();
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows the geometry module when there is one', async () => {
    vi.mocked(api.getSplitterEngineInfo).mockResolvedValue({ ...info, geometry: 'mesh-1' });
    open();
    expect(await screen.findByText('mesh-1')).toBeInTheDocument();
  });

  it('closes with the button and with Escape; the close button has focus first', async () => {
    vi.mocked(api.getSplitterEngineInfo).mockResolvedValue(info);
    const { onClose } = open();
    await screen.findByText('katalog-splitter');
    expect(screen.getByRole('button', { name: de.splitterClose })).toHaveFocus();
    fireEvent.click(screen.getByRole('button', { name: de.splitterClose }));
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('shows a translated error with "Erneut versuchen", which asks again and keeps focus inside', async () => {
    vi.mocked(api.getSplitterEngineInfo).mockRejectedValueOnce({ message: 'addonEngineFailed', expected: true, params: ['timeout'] });
    vi.mocked(api.getSplitterEngineInfo).mockResolvedValue(info);
    open();
    expect(await screen.findByRole('alert')).toHaveTextContent(de.errAddonEngineFailed);
    fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
    expect(await screen.findByText('katalog-splitter')).toBeInTheDocument();
    expect(api.getSplitterEngineInfo).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('dialog').contains(document.activeElement)).toBe(true);
  });

  it('links to the add-ons settings from an error', async () => {
    vi.mocked(api.getSplitterEngineInfo).mockRejectedValue({ message: 'addonNotInstalled', expected: true });
    const { onOpenAddons } = open();
    expect(await screen.findByRole('alert')).toHaveTextContent(de.errAddonNotInstalled);
    fireEvent.click(screen.getByRole('button', { name: de.splitterGoToAddons }));
    expect(onOpenAddons).toHaveBeenCalledOnce();
  });

  it('offers no add-ons link and no retry while it works', async () => {
    vi.mocked(api.getSplitterEngineInfo).mockResolvedValue(info);
    open();
    await waitFor(() => expect(screen.getByText('katalog-splitter')).toBeInTheDocument());
    expect(screen.queryByRole('button', { name: de.splitterGoToAddons })).toBeNull();
    expect(screen.queryByRole('button', { name: de.splitterRetry })).toBeNull();
  });
});
