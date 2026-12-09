import { describe, expect, it } from 'vitest';
import type { FilamentSpool, MaterialUnit, Printer } from '../../types';
import { filamentPrinters, printerPalette } from './printerPalette';

const unit = (id: string, slotCount: number, bambuAmsIndex: number | null, kind: MaterialUnit['kind'] = 'bambu_ams'): MaterialUnit => ({ id, printerId: 'p1', name: `Unit ${id}`, kind, slotCount, bambuAmsIndex });
const printer = (units: MaterialUnit[], kind: Printer['kind'] = 'filament'): Printer => ({
  id: 'p1', name: 'X1C', kind, units, manufacturer: null, model: null, nozzleMm: null, bedXMm: 256, bedYMm: 256, bedZMm: 256,
});
const spool = (unitId: string | null, slotIndex: number | null, colorHex: string | null, extra: Partial<FilamentSpool> = {}): FilamentSpool => ({
  id: `s-${unitId}-${slotIndex}`, material: 'PLA', manufacturer: null, color: null, location: null, diameterMm: 1.75, originalWeightG: 1000, remainingWeightG: 800, price: null, imagePng: null,
  colorHex, colorHexes: colorHex ? [colorHex] : [], homeLocation: null, unitId, slotIndex, kind: 'filament',
  nozzleTempMin: null, nozzleTempMax: null, bedTempMin: null, bedTempMax: null, printSpeedMin: null, printSpeedMax: null, ...extra,
});

describe('printerPalette', () => {
  it('printer_palette_numbers_slots_across_units_in_order', () => {
    // The units are stored in another order than the printer counts them: AMS 0 first, the external spool last.
    const p = printer([unit('ext', 1, null, 'external'), unit('b', 4, 1), unit('a', 4, 0)]);
    const slots = printerPalette(p, [
      spool('a', 0, '#ff0000'), spool('a', 2, '#00ff00'), spool('b', 1, '#0000ff'), spool('ext', 0, '#ffffff'),
    ]);
    expect(slots.map(s => [s.filament, s.color, s.unitName, s.slotIndex])).toEqual([
      [1, '#ff0000', 'Unit a', 0], [3, '#00ff00', 'Unit a', 2], [6, '#0000ff', 'Unit b', 1], [9, '#ffffff', 'Unit ext', 0],
    ]);
  });

  it('empty_slots_keep_their_number_but_are_not_offered', () => {
    const p = printer([unit('a', 4, 0)]);
    const slots = printerPalette(p, [spool('a', 3, '#123456')]);
    expect(slots.map(s => s.filament)).toEqual([4]);
    expect(printerPalette(p, [])).toEqual([]);
    // Spools in the shelf (no slot), in another unit or without a colour are not part of it.
    expect(printerPalette(p, [spool(null, null, '#111111'), spool('zzz', 0, '#222222'), spool('a', 0, null)])).toEqual([]);
  });

  it('multicolour_spool_uses_first_colour', () => {
    const p = printer([unit('a', 4, 0)]);
    const multi = spool('a', 0, '#aa0000', { colorHexes: ['#aa0000', '#00aa00', '#0000aa'], color: 'Rainbow' });
    const [slot] = printerPalette(p, [multi]);
    expect(slot.color).toBe('#aa0000');
    expect(slot.name).toBe('Rainbow');
    expect(slot.material).toBe('PLA');
  });

  it('palette_with_long_spool_name_still_reaches_the_app', () => {
    // The app refuses a name over 40 characters or with control characters, and then the whole palette: the name is made fit here.
    const p = printer([unit('a', 4, 0)]);
    const long = spool('a', 0, '#aa0000', { color: `${'Wunderschönes Rot '.repeat(6)}` });
    const odd = spool('a', 1, '#00aa00', { color: ' Gr\u0000ün\n ', material: 'PETG' });
    const emoji = spool('a', 2, '#0000aa', { color: '\u{1F308}'.repeat(60) });
    const [a, b, c] = printerPalette(p, [long, odd, emoji]);
    expect(Array.from(a.name).length).toBeLessThanOrEqual(40);
    expect(a.name.startsWith('Wunderschönes Rot')).toBe(true);
    expect(b.name).toBe('Grün');
    expect(Array.from(c.name)).toHaveLength(40);
    for (const slot of [a, b, c]) expect(/\p{Cc}/u.test(slot.name)).toBe(false);
  });

  it('keeps to the colours the paint tool can take and ignores resin', () => {
    const big = printer([unit('a', 4, 0), unit('b', 4, 1), unit('c', 4, 2), unit('d', 4, 3), unit('e', 4, 4)]);
    const spools = ['a', 'b', 'c', 'd', 'e'].flatMap(u => [0, 1, 2, 3].map(i => spool(u, i, '#abcdef')));
    expect(printerPalette(big, spools).map(s => s.filament)).toEqual(Array.from({ length: 16 }, (_, i) => i + 1));
    expect(printerPalette(printer([unit('v', 1, null, 'resin_vat')], 'resin'), [spool('v', 0, '#abcdef', { kind: 'resin' })])).toEqual([]);
    expect(printerPalette(printer([unit('a', 4, 0)]), [spool('a', 0, '#abcdef', { kind: 'resin' })])).toEqual([]);
    expect(printerPalette(printer([unit('a', 4, 0)]), [spool('a', 0, 'red')])).toEqual([]);
  });

  it('lists only filament printers with a unit', () => {
    const resin = { ...printer([unit('v', 1, null, 'resin_vat')], 'resin'), id: 'r' };
    const bare = { ...printer([]), id: 'bare' };
    const fdm = { ...printer([unit('a', 4, 0)]), id: 'f' };
    expect(filamentPrinters([resin, bare, fdm]).map(p => p.id)).toEqual(['f']);
  });
});
