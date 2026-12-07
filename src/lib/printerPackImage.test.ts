import { describe, expect, it } from 'vitest';
import { PACK_IMAGES, printerImageUrl, templateOfPrinter, templatePackImage } from './printerPackImage';
import { PRINTER_TEMPLATES, type PrinterTemplate } from './printerTemplates';
import { IMAGE_CREDITS } from './imageCredits';

const tpl = (over: Partial<PrinterTemplate>): PrinterTemplate => ({
  manufacturer: 'Acme', model: 'Z1 / Combo', kind: 'filament', category: 'filament', bedXMm: 1, bedYMm: 1, bedZMm: 1,
  bedShape: null, source: null, note: null, units: [], imageId: null, ...over,
});
// Every file in the folder except the README, found by the bundler (keys only, nothing is loaded).
const shipped = Object.keys(import.meta.glob('../assets/printer-images/*', { query: '?url' }))
  .map(p => p.slice(p.lastIndexOf('/') + 1)).filter(f => f !== 'README.md');

describe('bundled printer pictures', () => {
  it('ship none today and every template has an imageId field set to null', () => {
    expect(shipped).toEqual([]);
    expect(Object.keys(PACK_IMAGES)).toEqual([]);
    expect(PRINTER_TEMPLATES.every(t => t.imageId === null)).toBe(true);
  });
  it('only ships .webp files, each with a credit entry (manufacturer, source, license), and no orphan entries', () => {
    expect(shipped.every(f => f.endsWith('.webp'))).toBe(true);
    const ids = shipped.map(f => f.replace(/\.webp$/, ''));
    for (const id of ids) {
      const c = IMAGE_CREDITS.find(x => x.imageId === id);
      expect(c, `credit for ${id}`).toBeTruthy();
      expect(c!.manufacturer, id).toBeTruthy();
      expect(c!.source, id).toBeTruthy();
      expect(c!.license, id).toBeTruthy();
    }
    expect(IMAGE_CREDITS.filter(c => c.imageId).map(c => c.imageId!).sort()).toEqual([...ids].sort());
    for (const t of PRINTER_TEMPLATES) if (t.imageId) expect(ids, `file for ${t.imageId}`).toContain(t.imageId);
  });
  it('image ids are unique in the credit list', () => {
    const ids = IMAGE_CREDITS.map(c => c.imageId).filter(Boolean);
    expect(new Set(ids).size).toBe(ids.length);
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
  it('prefers the own photo, then the bundled picture, then nothing', () => {
    expect(printerImageUrl({ ...printer, image: 'data:image/webp;base64,AA' }, [t], images)).toBe('data:image/webp;base64,AA');
    expect(printerImageUrl(printer, [t], images)).toBe('/pack/acme-z1.webp');
    expect(printerImageUrl({ ...printer, model: 'Other' }, [t], images)).toBeNull();
  });
  it('gives no picture when the file is missing or the template has no imageId', () => {
    expect(templatePackImage(t, {})).toBeNull();
    expect(templatePackImage(tpl({}), images)).toBeNull();
    expect(printerImageUrl(printer, [t], {})).toBeNull();
  });
});
