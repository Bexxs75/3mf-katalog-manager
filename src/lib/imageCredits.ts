import data from '../data/imageCredits.json';

/** One licensed or released picture that ships with the app (none yet; the list feeds the credits page). */
export interface ImageCredit {
  /** File name (without .webp) of the bundled picture in src/assets/printer-images this entry belongs to. */
  imageId?: string;
  /** Manufacturer that granted the permission or owns the picture. */
  manufacturer?: string;
  /** What the picture shows. */
  title: string;
  author?: string;
  /** Where the picture comes from (http/https link). */
  source: string;
  license: string;
  licenseUrl?: string;
  /** Terms of the rights holder that apply, if any. */
  terms?: string;
}

export const IMAGE_CREDITS = data as ImageCredit[];
