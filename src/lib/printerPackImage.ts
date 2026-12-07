import { PRINTER_TEMPLATES, templateModel, type PrinterTemplate } from './printerTemplates';
import type { Printer } from '../types';

/** Bundled pictures by file name. A missing folder content simply gives an empty map (no error). */
const files = import.meta.glob('../assets/printer-images/*.webp', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

export const PACK_IMAGES: Record<string, string> = Object.fromEntries(
  Object.entries(files).map(([path, url]) => [path.slice(path.lastIndexOf('/') + 1).replace(/\.webp$/, ''), url]));

const norm = (s: string | null | undefined) => (s ?? '').trim().toLowerCase();

/** URL of the bundled picture of a template, or null when it has none or the file is missing. */
export function templatePackImage(t: PrinterTemplate, images: Record<string, string> = PACK_IMAGES): string | null {
  return (t.imageId && images[t.imageId]) || null;
}

/**
 * Template a printer came from, found without stored link by kind, manufacturer and model
 * (the printer manager copies manufacturer and the model without variant list from the template).
 */
export function templateOfPrinter(p: Pick<Printer, 'kind' | 'manufacturer' | 'model'>, all: readonly PrinterTemplate[] = PRINTER_TEMPLATES): PrinterTemplate | null {
  if (!p.manufacturer || !p.model) return null;
  return all.find(t => t.kind === p.kind && norm(t.manufacturer) === norm(p.manufacturer) && norm(templateModel(t)) === norm(p.model)) ?? null;
}

/** Picture of a printer: own photo first, then the bundled template picture, else null (neutral symbol). */
export function printerImageUrl(p: Pick<Printer, 'kind' | 'manufacturer' | 'model' | 'image'>, all: readonly PrinterTemplate[] = PRINTER_TEMPLATES, images: Record<string, string> = PACK_IMAGES): string | null {
  if (p.image) return p.image;
  const t = templateOfPrinter(p, all);
  return t ? templatePackImage(t, images) : null;
}
