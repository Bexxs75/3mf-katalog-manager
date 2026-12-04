import { describe, expect, it } from 'vitest';
import { de } from './de';
import { en } from './en';
import { es } from './es';
import { fr } from './fr';
import { formatCount } from './types';

const languages = { de, en, es, fr };

describe('subfolder texts', () => {
  it.each(Object.entries(languages))('%s has the switch labels and both count lines with their placeholders', (language, dictionary) => {
    expect(dictionary.subfoldersToggle.length).toBeGreaterThan(3);
    expect(dictionary.subfoldersSetting.length).toBeGreaterThan(3);
    for (const form of ['one', 'other'] as const) {
      expect(dictionary.folderCountWithSub[form]).toMatch(/\{count\}.*\{direct\}.*\{nested\}/);
      expect(dictionary.folderCountWithoutSub[form]).toContain('{count}');
      expect(dictionary.folderCountWithoutSub[form]).not.toMatch(/\{direct\}|\{nested\}/);
    }
    expect(language).toBeTruthy();
  });
  it('writes the numbers into the German lines', () => {
    expect(formatCount(de.folderCountWithSub, 17, 'de').replace('{direct}', '8').replace('{nested}', '9')).toBe('17 Modelle · 8 direkt, 9 aus Unterordnern');
    expect(formatCount(de.folderCountWithoutSub, 8, 'de')).toBe('8 Modelle · Unterordner ausgeblendet');
    expect(formatCount(de.folderCountWithoutSub, 1, 'de')).toBe('1 Modell · Unterordner ausgeblendet');
  });
});
