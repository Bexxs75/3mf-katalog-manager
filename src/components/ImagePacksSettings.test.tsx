import { beforeEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { de } from '../i18n/de';

vi.mock('../lib/api/imagePacks', () => ({
  listImagePacks: vi.fn(), listAvailableImagePacks: vi.fn(), installImagePack: vi.fn(), removeImagePack: vi.fn(), imagePackImage: vi.fn(),
}));

import * as api from '../lib/api/imagePacks';
import { resetPackImages } from '../lib/printerPackImage';
import { ImagePacksSettings } from './ImagePacksSettings';

const pack: api.InstalledPack = {
  packId: 'dummy-pack', version: '1.0.0', vendor: 'Fantasy Test Maker', creditLine: '© Fantasy Test Maker', permissionText: 'Test terms.',
  permissionDate: '2026-12-07', termsUrl: null, sourceUrl: 'https://example.invalid/media', sizeBytes: 2048,
  images: [{ imageId: 'fantasy-1', source: 'https://example.invalid/media/1', width: 160, height: 120, models: ['Fantasy Printer 1'] }],
};
const offer: api.AvailablePack = { packId: 'dummy-pack', version: '1.0.0', vendor: 'Fantasy Test Maker', size: 3000, sha256: 'a'.repeat(64), signature: 'x' };

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  resetPackImages();
  vi.mocked(api.listImagePacks).mockReset().mockResolvedValue([]);
  vi.mocked(api.listAvailableImagePacks).mockReset().mockResolvedValue([offer]);
  vi.mocked(api.installImagePack).mockReset().mockResolvedValue([pack]);
  vi.mocked(api.removeImagePack).mockReset().mockResolvedValue([]);
});

const view = () => render(<LanguageProvider><ImagePacksSettings /></LanguageProvider>);

it('asks the network for nothing until the user clicks, and says no pack is installed', async () => {
  view();
  expect(await screen.findByText(de.imagePacksNone)).toBeInTheDocument();
  expect(api.listAvailableImagePacks).not.toHaveBeenCalled();
  expect(api.installImagePack).not.toHaveBeenCalled();
});

it('looks for packs on click, installs one on click and shows it with vendor, size and credit line', async () => {
  view();
  fireEvent.click(await screen.findByRole('button', { name: de.imagePacksSearch }));
  expect(await screen.findByRole('button', { name: de.imagePacksInstall })).toBeEnabled();
  fireEvent.click(screen.getByRole('button', { name: de.imagePacksInstall }));
  await waitFor(() => expect(api.installImagePack).toHaveBeenCalledWith('dummy-pack'));
  expect(await screen.findByText('Fantasy Test Maker · Version 1.0.0 · 2 KB · Bilder: 1')).toBeInTheDocument();
  expect(screen.getByText('© Fantasy Test Maker')).toBeInTheDocument();
  // Same version is offered but already installed.
  expect(screen.getByRole('button', { name: de.imagePacksInstalledBadge })).toBeDisabled();
});

it('removes an installed pack on click', async () => {
  vi.mocked(api.listImagePacks).mockResolvedValue([pack]);
  view();
  fireEvent.click(await screen.findByRole('button', { name: de.imagePacksRemove }));
  await waitFor(() => expect(api.removeImagePack).toHaveBeenCalledWith('dummy-pack'));
  expect(await screen.findByText(de.imagePacksNone)).toBeInTheDocument();
});

it('shows a coded error in the language and keeps the list as it was', async () => {
  vi.mocked(api.installImagePack).mockRejectedValue({ message: 'imagePackSignatureInvalid', expected: true });
  view();
  fireEvent.click(await screen.findByRole('button', { name: de.imagePacksSearch }));
  fireEvent.click(await screen.findByRole('button', { name: de.imagePacksInstall }));
  expect(await screen.findByText(de.errImagePackSignatureInvalid)).toBeInTheDocument();
  expect(screen.getByText(de.imagePacksNone)).toBeInTheDocument();
});

it('says when the project offers no pack', async () => {
  vi.mocked(api.listAvailableImagePacks).mockResolvedValue([]);
  view();
  fireEvent.click(await screen.findByRole('button', { name: de.imagePacksSearch }));
  expect(await screen.findByText(de.imagePacksNoneOffered)).toBeInTheDocument();
});
