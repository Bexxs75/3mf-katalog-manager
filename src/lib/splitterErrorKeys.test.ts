import { describe, expect, it } from 'vitest';
import keys from './splitterErrorKeys.json';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

// The engine names the text of every error it reports; the list is written from
// the Rust error kinds (a Rust test keeps it current).
describe('splitter error texts', () => {
  it.each([['de', de], ['en', en], ['es', es], ['fr', fr]])('exist in %s for every engine error', (_, dictionary) => {
    const texts = dictionary as unknown as Record<string, unknown>;
    const missing = (keys as string[]).filter(key => typeof texts[key] !== 'string' || !(texts[key] as string).trim());
    expect(missing).toEqual([]);
  });
});
