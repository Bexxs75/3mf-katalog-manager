import { describe, expect, it } from 'vitest';
import { cleanCreator, creatorFacets, creatorKey, matchesCreator } from './creators';

const m = (creator: string | null) => ({ creator });

describe('creators', () => {
  it('cleans control characters, line breaks and blanks like the backend', () => {
    expect(cleanCreator('  Jane\n Doe\t\u0000Studio  ')).toBe('Jane Doe Studio');
    expect(cleanCreator(null)).toBe('');
    expect(cleanCreator('   ')).toBe('');
  });

  it('treats spellings that differ in case or blanks as one creator', () => {
    expect(creatorKey('Jane  Doe')).toBe(creatorKey(' jane doe '));
    expect(creatorKey('')).toBeNull();
    expect(creatorKey(null)).toBeNull();
    expect(matchesCreator(m('JANE'), 'jane')).toBe(true);
    expect(matchesCreator(m('Max'), 'jane')).toBe(false);
    expect(matchesCreator(m(null), 'jane')).toBe(false);
    expect(matchesCreator(m(null), null)).toBe(true);
  });

  it('counts per creator, shows the most frequent spelling and sorts by count then name', () => {
    const facets = creatorFacets([m('jane'), m('Jane'), m('Jane'), m('MAX'), m(null), m(' '), m('Anna'), m('Max'), m('MAX')]);
    expect(facets).toEqual([
      { key: 'jane', label: 'Jane', count: 3 },
      { key: 'max', label: 'MAX', count: 3 },
      { key: 'anna', label: 'Anna', count: 1 },
    ]);
  });

  it('picks the alphabetically first spelling on a tie and returns nothing without creators', () => {
    expect(creatorFacets([m('b'), m('B')])[0].label).toBe('b');
    expect(creatorFacets([m(null)])).toEqual([]);
  });
});
