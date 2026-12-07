import { describe, expect, it } from 'vitest';
import { abrasiveFilamentTypes, abrasiveWarnings, isAbrasiveFilament, isSoftNozzle } from './abrasiveFilament';

describe('isAbrasiveFilament', () => {
  it.each([
    'PLA-CF', 'PETG-CF', 'PAHT-CF', 'PA6-CF', 'PA12 CF', 'PETG-CF15', 'CF-PLA', 'PA-GF', 'PA6-GF30', 'PPA-GFK', 'pla cf',
    'PLA Carbon', 'Carbon Fiber Nylon', 'Kohlefaser PETG', 'Glasfaser PA', 'Glass Fiber PETG', 'glass-fibre PA', 'Fibre de verre PA', 'Fibra de vidrio PA',
    'PLA Glow', 'Glow in the Dark PLA', 'Nachleuchtendes PLA', 'Leuchtend PLA', 'Luminous PLA', 'PLA Phosphor',
  ])('flags %s', type => expect(isAbrasiveFilament(type)).toBe(true));

  it.each([
    'PLA', 'PETG', 'ABS', 'ASA', 'TPU 95A', 'PA6', 'PC', 'PLA Silk', 'PLA Matte', 'PLA Wood', 'PLA Metal', 'PLA Marble', 'Glass', 'PETG Transparent',
    'PLA Basic', 'PCF', 'Confetti', 'Prusament PETG Carbon Black Edition'.replace('Carbon', 'Anthracite'), '', '   ',
  ])('leaves %s alone', type => expect(isAbrasiveFilament(type)).toBe(false));

  it('copes with missing values', () => {
    expect(isAbrasiveFilament(null)).toBe(false);
    expect(isAbrasiveFilament(undefined)).toBe(false);
  });
});

describe('isSoftNozzle', () => {
  it('only brass is soft; unknown and a missing value never warn', () => {
    expect(isSoftNozzle('brass')).toBe(true);
    for (const m of ['unknown', 'hardened_steel', 'tungsten_carbide', 'ruby', undefined, null] as const) expect(isSoftNozzle(m)).toBe(false);
  });
});

const slice = (...types: string[][]) => ({ plates: types.map((list, i) => ({ plateIndex: i + 1, weightG: 1, filaments: list.map(type => ({ type, color: null, usedG: 1, usedM: 1 })) })) });

describe('abrasiveFilamentTypes', () => {
  it('lists each abrasive type once over all plates and ignores the rest', () => {
    expect(abrasiveFilamentTypes(slice(['PLA', 'PA-CF'], ['pa-cf', 'PLA Glow']))).toEqual(['PA-CF', 'PLA Glow']);
    expect(abrasiveFilamentTypes(null)).toEqual([]);
    expect(abrasiveFilamentTypes(slice(['PLA']))).toEqual([]);
  });
});

describe('abrasiveWarnings', () => {
  const printers = [
    { id: 'a', nozzleMaterial: 'brass' as const }, { id: 'b', nozzleMaterial: 'hardened_steel' as const },
    { id: 'c', nozzleMaterial: 'unknown' as const }, { id: 'd' },
  ];
  it('warns for brass printers only', () => {
    expect(abrasiveWarnings(slice(['PETG-CF']), printers)).toEqual([{ printer: printers[0], types: ['PETG-CF'] }]);
  });
  it('is empty without abrasive filament', () => {
    expect(abrasiveWarnings(slice(['PLA']), printers)).toEqual([]);
  });
});
