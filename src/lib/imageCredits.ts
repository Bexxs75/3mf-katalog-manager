import type { InstalledPack } from './api/imagePacks';
import { creditedImages } from './printerPackImage';

/** One picture of an installed pack with the proof of where it comes from and under which terms it may be shown. */
export interface ImageCredit {
  imageId: string;
  packId: string;
  packVersion: string;
  /** Rights holder that granted the permission. */
  manufacturer: string;
  /** What the picture shows: the printer models. */
  title: string;
  /** Credit line the rights holder asked for, e.g. "© Example Corp." */
  creditLine: string;
  /** Where the picture comes from (http/https link). */
  source: string;
  /** Terms of the permission, its date (YYYY-MM-DD) and a link to the terms, if any. */
  permission: string;
  permissionDate: string;
  termsUrl: string | null;
}

/** The credits of the pictures that are shown, taken from the manifests of the installed packs (only credited pictures). */
export function creditsOf(packs: readonly InstalledPack[]): ImageCredit[] {
  return [...creditedImages(packs).values()]
    .map(({ pack, image }) => ({
      imageId: image.imageId, packId: pack.packId, packVersion: pack.version, manufacturer: pack.vendor,
      title: image.models.join(', ') || image.imageId, creditLine: pack.creditLine, source: image.source,
      permission: pack.permissionText, permissionDate: pack.permissionDate, termsUrl: pack.termsUrl,
    }))
    .sort((a, b) => a.packId.localeCompare(b.packId) || a.imageId.localeCompare(b.imageId));
}
