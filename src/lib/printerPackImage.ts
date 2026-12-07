import { useEffect, useSyncExternalStore } from 'react';
import { PRINTER_TEMPLATES, templateModel, type PrinterTemplate } from './printerTemplates';
import type { Printer } from '../types';
import { imagePackImage, listImagePacks, type InstalledPack, type PackImage } from './api/imagePacks';

/**
 * Pictures of printer templates come from optional picture packs the user installed (see
 * `crates/image-pack`), never from the installer and never from a manufacturer's server. This
 * module keeps one shared copy of the installed packs and of the pictures read so far.
 */

export interface PackImageCredit {
  pack: InstalledPack;
  image: PackImage;
}

interface Snapshot {
  packs: readonly InstalledPack[];
  /** `data:` URLs of the pictures read so far, by image id. */
  urls: Readonly<Record<string, string>>;
}

let snapshot: Snapshot = { packs: [], urls: {} };
const listeners = new Set<() => void>();
const loading = new Set<string>();
let started = false;

function publish(next: Snapshot) {
  snapshot = next;
  listeners.forEach(listener => listener());
}

/** A non-empty trimmed text. */
const has = (s: string | null | undefined): s is string => !!s && s.trim() !== '';

/**
 * Pictures that may be shown: the pack names its rights holder's credit line and terms, and the
 * picture its own source. Anything less is ignored, whatever the pack contains.
 */
export function creditedImages(packs: readonly InstalledPack[]): Map<string, PackImageCredit> {
  const found = new Map<string, PackImageCredit>();
  for (const pack of packs) {
    if (!has(pack.creditLine) || !has(pack.permissionText) || !has(pack.permissionDate) || !has(pack.sourceUrl)) continue;
    for (const image of pack.images) {
      if (has(image.imageId) && has(image.source) && !found.has(image.imageId)) found.set(image.imageId, { pack, image });
    }
  }
  return found;
}

/** Replaces the shared packs, e.g. with the answer of an install or remove. Pictures of vanished ids are dropped. */
export function setInstalledPacks(packs: readonly InstalledPack[]) {
  const ids = creditedImages(packs);
  const urls = Object.fromEntries(Object.entries(snapshot.urls).filter(([id]) => ids.has(id)));
  publish({ packs, urls });
}

/** Reads the installed packs (local files only). Failures leave the pictures empty: the symbols stay. */
export async function refreshInstalledPacks(): Promise<void> {
  started = true;
  try {
    setInstalledPacks(await listImagePacks());
  } catch {
    setInstalledPacks([]);
  }
}

/** Test seam: forget everything. */
export function resetPackImages() {
  loading.clear();
  started = false;
  publish({ packs: [], urls: {} });
}

function loadPicture(imageId: string) {
  if (loading.has(imageId)) return;
  loading.add(imageId);
  imagePackImage(imageId)
    .then(url => {
      // The pack may have been removed while the picture was read.
      if (creditedImages(snapshot.packs).has(imageId) && url.startsWith('data:image/webp;base64,')) {
        publish({ ...snapshot, urls: { ...snapshot.urls, [imageId]: url } });
      }
    })
    .catch(() => {})
    .finally(() => loading.delete(imageId));
}

/**
 * The shared pack state for a component. Reads the installed packs once (the first user) and
 * re-renders when a pack is installed or removed or a picture arrives.
 */
export function usePackImages(): Snapshot {
  useEffect(() => {
    if (!started) void refreshInstalledPacks();
  }, []);
  return useSyncExternalStore(
    listener => { listeners.add(listener); return () => { listeners.delete(listener); }; },
    () => snapshot,
  );
}

const norm = (s: string | null | undefined) => (s ?? '').trim().toLowerCase();

/**
 * URL of the picture of a template, or null when it has none, its pack is not installed, the pack
 * gives no credit for it, or the picture is not read yet (it is requested and the readers of
 * `usePackImages` render again when it arrives). With an explicit `images` map (tests) nothing is requested.
 */
export function templatePackImage(t: PrinterTemplate, images?: Readonly<Record<string, string>>): string | null {
  if (!t.imageId) return null;
  if (images) return images[t.imageId] ?? null;
  if (!creditedImages(snapshot.packs).has(t.imageId)) return null;
  const url = snapshot.urls[t.imageId];
  if (url) return url;
  loadPicture(t.imageId);
  return null;
}

/**
 * Template a printer came from, found without stored link by kind, manufacturer and model
 * (the printer manager copies manufacturer and the model without variant list from the template).
 */
export function templateOfPrinter(p: Pick<Printer, 'kind' | 'manufacturer' | 'model'>, all: readonly PrinterTemplate[] = PRINTER_TEMPLATES): PrinterTemplate | null {
  if (!p.manufacturer || !p.model) return null;
  return all.find(t => t.kind === p.kind && norm(t.manufacturer) === norm(p.manufacturer) && norm(templateModel(t)) === norm(p.model)) ?? null;
}

/** Picture of a printer: own photo first, then the picture of its template from an installed pack, else null (neutral symbol). */
export function printerImageUrl(p: Pick<Printer, 'kind' | 'manufacturer' | 'model' | 'image'>, all: readonly PrinterTemplate[] = PRINTER_TEMPLATES, images?: Readonly<Record<string, string>>): string | null {
  if (p.image) return p.image;
  const t = templateOfPrinter(p, all);
  return t ? templatePackImage(t, images) : null;
}
