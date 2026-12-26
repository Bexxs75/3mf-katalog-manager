import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { AutoTaggingSetting } from './AutoTaggingSetting';
import { de } from '../i18n/de';
import * as api from '../lib/api/autoTags';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../lib/api/autoTags');


const setup = () => render(<LanguageProvider><AutoTaggingSetting /></LanguageProvider>);

// The switch is disabled until the stored value has been read; a click before that does nothing.
const loadedSwitch = async () => {
  const toggle = await screen.findByRole('switch');
  await waitFor(() => expect(toggle).toBeEnabled());
  return toggle;
};

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  vi.mocked(api.getAutoTagging).mockReset().mockResolvedValue(true);
  vi.mocked(api.listBlockedAutoTags).mockReset().mockResolvedValue(['miniatur']);
  vi.mocked(api.setAutoTagging).mockReset().mockResolvedValue(undefined);
});

describe('AutoTaggingSetting', () => {
  it('is a labelled switch that is on by default and explains the effect', async () => {
    setup();
    const box = await screen.findByRole('switch', { name: de.autoTaggingLabel });
    await waitFor(() => expect(box).toHaveAttribute('aria-checked', 'true'));
    expect(screen.getByText(de.autoTaggingHint)).toBeInTheDocument();
  });

  it('shows the stored off state', async () => {
    vi.mocked(api.getAutoTagging).mockResolvedValue(false);
    setup();
    await waitFor(() => expect(screen.getByRole('switch')).toHaveAttribute('aria-checked', 'false'));
  });

  it('saves the change and keeps the new state', async () => {
    setup();
    fireEvent.click(await loadedSwitch());
    await waitFor(() => expect(api.setAutoTagging).toHaveBeenCalledWith(false));
    await waitFor(() => expect(screen.getByRole('switch')).toHaveAttribute('aria-checked', 'false'));
  });

  it('keeps the old state and reports the problem when saving fails', async () => {
    vi.mocked(api.setAutoTagging).mockRejectedValue(new Error('boom'));
    setup();
    fireEvent.click(await loadedSwitch());
    expect(await screen.findByRole('alert')).toHaveTextContent(de.settingSaveFailedKept);
    expect(screen.getByRole('switch')).toHaveAttribute('aria-checked', 'true');
  });

  it('keeps the blocked-tags section fully readable and usable while off, and says that it can still be edited', async () => {
    vi.mocked(api.getAutoTagging).mockResolvedValue(false);
    setup();
    expect(await screen.findByText(de.autoTaggingBlockedNote)).toBeInTheDocument();
    const unblock = await screen.findByRole('button', { name: 'Sperre für #Miniatur aufheben' });
    expect(unblock).toBeEnabled();
    expect(unblock.closest('[class*="opacity-[0"]')).toBeNull();
  });

  it('does not claim "on" when the stored state cannot be read, and reads again on request', async () => {
    vi.mocked(api.getAutoTagging).mockRejectedValueOnce(new Error('boom')).mockResolvedValue(false);
    setup();
    expect(await screen.findByRole('alert')).toHaveTextContent(de.settingLoadFailed);
    const box = screen.getByRole('switch', { name: de.autoTaggingLabel });
    expect(box).toBeDisabled();
    expect(box).toHaveAttribute('aria-checked', 'false');
    expect(screen.queryByText(de.autoTaggingBlockedNote)).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: de.settingReload }));
    await waitFor(() => expect(screen.getByRole('switch')).toBeEnabled());
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByText(de.autoTaggingBlockedNote)).toBeInTheDocument();
  });
});

it('keeps switch focus during and after a pending save', async () => {
  let finish!: (value: void) => void;
  vi.mocked(api.setAutoTagging).mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
  setup();
  const toggle = await screen.findByRole('switch');
  await waitFor(() => expect(toggle).toBeEnabled());
  toggle.focus();
  fireEvent.keyDown(toggle, { key: ' ' });
  await waitFor(() => expect(toggle).toHaveAttribute('aria-busy', 'true'));
  expect(toggle).toHaveAttribute('aria-disabled', 'true');
  expect(toggle).toBeEnabled();
  expect(document.activeElement).toBe(toggle);
  fireEvent.click(toggle);
  fireEvent.keyDown(toggle, { key: 'Enter' });
  expect(api.setAutoTagging).toHaveBeenCalledTimes(1);
  finish(undefined);
  await waitFor(() => expect(toggle).not.toHaveAttribute('aria-busy'));
  expect(toggle).toHaveAttribute('aria-checked', 'false');
  expect(document.activeElement).toBe(toggle);
});
