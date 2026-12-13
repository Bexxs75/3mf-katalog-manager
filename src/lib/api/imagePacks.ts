import { invoke } from '../transport';

/** One picture of an installed pack, as its manifest describes it. There is no path: pictures are read by id only. */
export interface PackImage {
  imageId: string;
  /** Page of this picture at the rights holder. */
  source: string;
  width: number;
  height: number;
  /** Printer models the picture shows. */
  models: string[];
}

export interface InstalledPack {
  packId: string;
  version: string;
  vendor: string;
  /** Credit line shown with the pictures, e.g. "© Example Corp." */
  creditLine: string;
  /** Terms under which the rights holder allows the pictures, and the date of that permission (YYYY-MM-DD). */
  permissionText: string;
  permissionDate: string;
  termsUrl: string | null;
  sourceUrl: string;
  sizeBytes: number;
  images: PackImage[];
}

/** A pack the project offers for download. */
export interface AvailablePack {
  packId: string;
  version: string;
  vendor: string;
  size: number;
  sha256: string;
  signature: string;
}

const isWeb = () => import.meta.env.VITE_TARGET === 'web';

const unavailable = () => Promise.reject({ message: 'imagePackUnavailable', expected: true });

/** Installed packs; local files only, never the network. The web build has none. */
export const listImagePacks = (): Promise<InstalledPack[]> =>
  isWeb() ? Promise.resolve([]) : invoke<InstalledPack[]>('list_image_packs');

/** What the project offers. A network request: call it only on a user action. */
export const listAvailableImagePacks = (): Promise<AvailablePack[]> =>
  isWeb() ? unavailable() : invoke<AvailablePack[]>('list_available_image_packs');

/** Downloads, checks and installs a pack; answers with the installed packs. Only on a user action. */
export const installImagePack = (packId: string): Promise<InstalledPack[]> =>
  isWeb() ? unavailable() : invoke<InstalledPack[]>('install_image_pack', { packId });

/**
 * "Aus Datei installieren": the backend opens the file dialog (the path never comes from here) and installs the
 * chosen pack with its signature from `<file>.sig`. Answers with the installed packs, or `null` when the dialog was closed.
 */
export const installImagePackFile = (): Promise<InstalledPack[] | null> =>
  isWeb() ? unavailable() : invoke<InstalledPack[] | null>('install_image_pack_file');

export const removeImagePack = (packId: string): Promise<InstalledPack[]> =>
  isWeb() ? unavailable() : invoke<InstalledPack[]>('remove_image_pack', { packId });

/** One installed picture as a `data:` URL. Rejects when it is not installed or no longer matches its manifest. */
export const imagePackImage = (imageId: string): Promise<string> =>
  isWeb() ? unavailable() : invoke<string>('image_pack_image', { imageId });
