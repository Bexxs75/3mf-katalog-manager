import type { Translations } from '../i18n/types';

export type ColorNameKey = Extract<keyof Translations, `colorName${string}`>;

/**
 * The everyday name of a colour (`#rrggbb`), as a text key: enough to tell filaments apart in a
 * file name ("Colour 3 (red)"), not a colour science. `null` for anything that is no hex colour.
 */
export function colorNameKey(hex: string | undefined | null): ColorNameKey | null {
  const match = /^#?([0-9a-f]{6})/i.exec(hex ?? '');
  if (!match) return null;
  const value = parseInt(match[1], 16);
  const r = ((value >> 16) & 255) / 255, g = ((value >> 8) & 255) / 255, b = (value & 255) / 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const light = (max + min) / 2;
  const spread = max - min;
  const saturation = spread === 0 ? 0 : spread / (1 - Math.abs(2 * light - 1));
  if (light >= 0.93 || (saturation < 0.12 && light > 0.9)) return 'colorNameWhite';
  if (light <= 0.1 || (saturation < 0.15 && light < 0.18)) return 'colorNameBlack';
  if (saturation < 0.15) return 'colorNameGrey';
  let hue = max === r ? ((g - b) / spread) % 6 : max === g ? (b - r) / spread + 2 : (r - g) / spread + 4;
  hue = (hue * 60 + 360) % 360;
  if (hue >= 18 && hue < 65 && saturation < 0.55 && light > 0.68) return 'colorNameBeige';
  if (hue >= 8 && hue < 48 && light < 0.4 && saturation < 0.85) return 'colorNameBrown';
  if (hue < 14 || hue >= 345) return 'colorNameRed';
  if (hue < 42) return 'colorNameOrange';
  if (hue < 68) return 'colorNameYellow';
  if (hue < 165) return 'colorNameGreen';
  if (hue < 195) return 'colorNameTurquoise';
  if (hue < 258) return 'colorNameBlue';
  if (hue < 295) return 'colorNamePurple';
  return 'colorNamePink';
}
