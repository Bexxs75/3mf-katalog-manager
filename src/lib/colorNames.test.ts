import { describe, expect, it } from 'vitest';
import { colorNameKey } from './colorNames';

describe('colorNameKey', () => {
  it('names filament colours the way people call them', () => {
    const cases: [string, string][] = [
      ['#FFFFFF', 'colorNameWhite'], ['#f5f5f5', 'colorNameWhite'], ['#000000', 'colorNameBlack'], ['#1a1a1a', 'colorNameBlack'],
      ['#808080', 'colorNameGrey'], ['#d9d9d9', 'colorNameGrey'], ['#C0392B', 'colorNameRed'], ['#ff0000', 'colorNameRed'],
      ['#e67e22', 'colorNameOrange'], ['#f1c40f', 'colorNameYellow'], ['#27ae60', 'colorNameGreen'], ['#00B1B7', 'colorNameTurquoise'],
      ['#2e86de', 'colorNameBlue'], ['#1E88E5', 'colorNameBlue'], ['#8e44ad', 'colorNamePurple'], ['#ff69b4', 'colorNamePink'],
      ['#6e4b2a', 'colorNameBrown'], ['#e8dcc0', 'colorNameBeige'],
    ];
    for (const [hex, name] of cases) expect([hex, colorNameKey(hex)]).toEqual([hex, name]);
  });
  it('takes colours with alpha and without #, and refuses anything else', () => {
    expect(colorNameKey('#C0392BFF')).toBe('colorNameRed');
    expect(colorNameKey('2e86de')).toBe('colorNameBlue');
    expect(colorNameKey('')).toBeNull();
    expect(colorNameKey(undefined)).toBeNull();
    expect(colorNameKey('red')).toBeNull();
  });
});
