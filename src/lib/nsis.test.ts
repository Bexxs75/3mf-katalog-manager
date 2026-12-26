import source from '../../src-tauri/windows/German.nsh?raw';
import { expect, it } from 'vitest';
import config from '../../src-tauri/tauri.conf.json';

it('defines the German NSIS upgrade strings under the installer’s identifiers', () => {
  expect(config.bundle.windows.nsis.customLanguageFiles.German).toBe('windows/German.nsh');
  for (const key of ['older', 'unknown', 'olderOrUnknownVersionInstalled']) {
    expect(source).toContain(`LangString ${key} \${LANG_GERMAN} "`);
  }
});
