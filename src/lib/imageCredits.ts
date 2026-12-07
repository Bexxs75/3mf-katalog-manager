import data from '../data/imageCredits.json';

/** One licensed or released picture that ships with the app (none yet; the list feeds the credits page). */
export interface ImageCredit {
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
