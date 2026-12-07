import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook, waitFor } from '@testing-library/react';
import type { InstalledPack } from './api/imagePacks';
import { PRINTER_TEMPLATES, type PrinterTemplate } from './printerTemplates';
import { creditsOf } from './imageCredits';

vi.mock('./api/imagePacks', () => ({
  listImagePacks: vi.fn(),
  imagePackImage: vi.fn(),
}));

import * as api from './api/imagePacks';
import {
  creditedImages, printerImageUrl, refreshInstalledPacks, resetPackImages, setInstalledPacks, templateOfPrinter, templatePackImage, usePackImages,
} from './printerPackImage';

const tpl = (over: Partial<PrinterTemplate>): PrinterTemplate => ({
  manufacturer: 'Acme', model: 'Z1 / Combo', kind: 'filament', category: 'filament', bedXMm: 1, bedYMm: 1, bedZMm: 1,
  bedShape: null, source: null, note: null, units: [], imageId: null, ...over,
});

const pack = (over: Partial<InstalledPack> = {}): InstalledPack => ({
  packId: 'dummy-pack', version: '1.0.0', vendor: 'Fantasy Test Maker', creditLine: '© Fantasy Test Maker',
  permissionText: 'Test terms.', permissionDate: '2026-12-07', termsUrl: null, sourceUrl: 'https://example.invalid/media', sizeBytes: 100,
  images: [{ imageId: 'acme-z1', source: 'https://example.invalid/media/z1', width: 160, height: 120, models: ['Z1'] }],
  ...over,
});

const URL1 = 'data:image/webp;base64,AAAA';

beforeEach(() => {
  resetPackImages();
  vi.mocked(api.listImagePacks).mockReset().mockResolvedValue([]);
  vi.mocked(api.imagePackImage).mockReset().mockResolvedValue(URL1);
});
afterEach(() => resetPackImages());

describe('picture packs replace the installer folder', () => {
  it('no template ships a picture of its own and every template has an imageId field set to null', () => {
    expect(PRINTER_TEMPLATES.every(t => t.imageId === null)).toBe(true);
  });
});

describe('printer picture priority', () => {
  const t = tpl({ imageId: 'acme-z1' });
  const images = { 'acme-z1': '/pack/acme-z1.webp' };
  const printer = { kind: 'filament' as const, manufacturer: 'acme', model: 'Z1', image: null };
  it('finds the template by kind, manufacturer and model without variant list', () => {
    expect(templateOfPrinter(printer, [t])).toBe(t);
    expect(templateOfPrinter({ ...printer, kind: 'resin' }, [t])).toBeNull();
    expect(templateOfPrinter({ ...printer, model: null }, [t])).toBeNull();
  });
  it('prefers the own photo, then the pack picture, then nothing', () => {
    expect(printerImageUrl({ ...printer, image: 'data:image/webp;base64,AA' }, [t], images)).toBe('data:image/webp;base64,AA');
    expect(printerImageUrl(printer, [t], images)).toBe('/pack/acme-z1.webp');
    expect(printerImageUrl({ ...printer, model: 'Other' }, [t], images)).toBeNull();
  });
  it('gives no picture when the pack has none or the template has no imageId', () => {
    expect(templatePackImage(t, {})).toBeNull();
    expect(templatePackImage(tpl({}), images)).toBeNull();
    expect(printerImageUrl(printer, [t], {})).toBeNull();
  });
});

describe('pictures of installed packs', () => {
  const t = tpl({ imageId: 'acme-z1' });

  it('without an installed pack the template has no picture (symbol) and nothing is requested', () => {
    expect(templatePackImage(t)).toBeNull();
    expect(api.imagePackImage).not.toHaveBeenCalled();
  });

  it('reads the installed packs, requests the picture by id once and renders again when it arrives', async () => {
    vi.mocked(api.listImagePacks).mockResolvedValue([pack()]);
    const { result } = renderHook(() => usePackImages());
    await waitFor(() => expect(result.current.packs).toHaveLength(1));
    expect(templatePackImage(t)).toBeNull(); // not read yet: asks for it
    expect(templatePackImage(t)).toBeNull();
    await waitFor(() => expect(result.current.urls['acme-z1']).toBe(URL1));
    expect(api.imagePackImage).toHaveBeenCalledTimes(1);
    expect(api.imagePackImage).toHaveBeenCalledWith('acme-z1');
    expect(templatePackImage(t)).toBe(URL1);
    expect(printerImageUrl({ kind: 'filament', manufacturer: 'Acme', model: 'Z1', image: null }, [t])).toBe(URL1);
  });

  it('shows a picture only when the manifest gives credit line, terms, date, pack source and the picture source', () => {
    for (const bad of [
      pack({ creditLine: ' ' }), pack({ permissionText: '' }), pack({ permissionDate: '' }), pack({ sourceUrl: '' }),
      pack({ images: [{ imageId: 'acme-z1', source: '', width: 1, height: 1, models: ['Z1'] }] }),
    ]) {
      setInstalledPacks([bad]);
      expect(creditedImages([bad]).size).toBe(0);
      expect(templatePackImage(t)).toBeNull();
      expect(creditsOf([bad])).toEqual([]);
    }
    expect(api.imagePackImage).not.toHaveBeenCalled();
    setInstalledPacks([pack()]);
    expect(creditedImages([pack()]).has('acme-z1')).toBe(true);
  });

  it('a missing or failing picture leaves the symbol and does not break later reads', async () => {
    vi.mocked(api.imagePackImage).mockRejectedValueOnce({ message: 'imagePackCorrupt', expected: true });
    setInstalledPacks([pack()]);
    expect(templatePackImage(t)).toBeNull();
    await waitFor(() => expect(api.imagePackImage).toHaveBeenCalledTimes(1));
    await act(async () => { await Promise.resolve(); });
    expect(templatePackImage(t)).toBeNull(); // failed: tried again, still the symbol
    await waitFor(() => expect(api.imagePackImage).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(templatePackImage(t)).toBe(URL1));
  });

  it('removing the pack drops its pictures; a failing list read means no pictures', async () => {
    setInstalledPacks([pack()]);
    templatePackImage(t);
    await waitFor(() => expect(templatePackImage(t)).toBe(URL1));
    setInstalledPacks([]);
    expect(templatePackImage(t)).toBeNull();
    vi.mocked(api.listImagePacks).mockRejectedValue(new Error('nope'));
    setInstalledPacks([pack()]);
    await refreshInstalledPacks();
    expect(creditedImages([]).size).toBe(0);
    expect(templatePackImage(t)).toBeNull();
  });

  it('ignores an answer that is not a WebP data URL', async () => {
    vi.mocked(api.imagePackImage).mockResolvedValue('https://evil.example/x.png');
    setInstalledPacks([pack()]);
    templatePackImage(t);
    await waitFor(() => expect(api.imagePackImage).toHaveBeenCalled());
    await act(async () => { await Promise.resolve(); });
    expect(templatePackImage(t)).toBeNull();
  });

  it('lists the credits of installed pictures with source and terms, sorted', () => {
    const credits = creditsOf([pack({ packId: 'b-pack', images: [{ imageId: 'b-1', source: 'https://example.invalid/b', width: 1, height: 1, models: ['B'] }] }), pack()]);
    expect(credits.map(c => c.packId)).toEqual(['b-pack', 'dummy-pack'].sort());
    expect(credits[1]).toMatchObject({ manufacturer: 'Fantasy Test Maker', creditLine: '© Fantasy Test Maker', source: 'https://example.invalid/media/z1', permissionDate: '2026-12-07', title: 'Z1' });
  });
});
