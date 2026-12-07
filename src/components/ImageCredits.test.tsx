import { beforeEach, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { de } from '../i18n/de';

vi.mock('../lib/api/imagePacks', () => ({ listImagePacks: vi.fn(), imagePackImage: vi.fn() }));

import * as api from '../lib/api/imagePacks';
import { resetPackImages } from '../lib/printerPackImage';
import { ImageCredits } from './ImageCredits';

const pack: api.InstalledPack = {
  packId: 'dummy-pack', version: '1.0.0', vendor: 'Fantasy Test Maker', creditLine: '© Fantasy Test Maker', permissionText: 'Test terms.',
  permissionDate: '2026-12-07', termsUrl: 'https://example.invalid/terms', sourceUrl: 'https://example.invalid/media', sizeBytes: 5,
  images: [
    { imageId: 'fantasy-1', source: 'https://example.invalid/media/1', width: 160, height: 120, models: ['Fantasy Printer 1'] },
    { imageId: 'fantasy-2', source: 'javascript:alert(1)', width: 160, height: 120, models: ['Unsafe'] },
  ],
};

beforeEach(() => {
  resetPackImages();
  vi.mocked(api.listImagePacks).mockReset().mockResolvedValue([]);
});

it('says so when no picture pack is installed', async () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  render(<LanguageProvider><ImageCredits /></LanguageProvider>);
  expect(screen.getByText(de.infoImageCreditsTitle)).toBeInTheDocument();
  expect(screen.getByText(de.infoImageCreditsNone)).toBeInTheDocument();
});

it('lists credit line, source, terms with date, pack and the resize note of each installed picture from its manifest', async () => {
  localStorage.setItem('3mf-katalog-language', 'en');
  vi.mocked(api.listImagePacks).mockResolvedValue([pack]);
  render(<LanguageProvider><ImageCredits /></LanguageProvider>);
  await waitFor(() => expect(screen.getByText('Fantasy Printer 1')).toBeInTheDocument());
  expect(screen.queryByText('No manufacturer pictures installed.')).toBeNull();
  expect(screen.getAllByText(/© Fantasy Test Maker/).length).toBeGreaterThan(0);
  expect(screen.getAllByRole('link', { name: 'example.invalid' })[0]).toHaveAttribute('href', 'https://example.invalid/media/1');
  expect(screen.getAllByText(/Test terms\. \(2026-12-07\)/)).toHaveLength(2);
  expect(screen.getAllByText('Change: resized')).toHaveLength(2);
  expect(screen.getAllByText(/Picture pack: Fantasy Test Maker, dummy-pack 1\.0\.0/)).toHaveLength(2);
  expect(screen.getByText('javascript:alert(1)').tagName).not.toBe('A');
});
