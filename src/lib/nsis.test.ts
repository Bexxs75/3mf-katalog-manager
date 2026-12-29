import hooks from '../../src-tauri/windows/installer-hooks.nsh?raw';
import source from '../../src-tauri/windows/German.nsh?raw';
import { expect, it } from 'vitest';
import config from '../../src-tauri/tauri.conf.json';

it('defines the German NSIS upgrade strings under the installer’s identifiers', () => {
  expect(config.bundle.windows.nsis.customLanguageFiles.German).toBe('windows/German.nsh');
  for (const key of ['older', 'unknown', 'olderOrUnknownVersionInstalled']) {
    expect(source).toContain(`LangString ${key} \${LANG_GERMAN} "`);
  }
});

it('checks for a running catalog before the reinstall page can launch the previous uninstaller', () => {
  expect(config.bundle.windows.nsis.installerHooks).toBe('windows/installer-hooks.nsh');
  expect(hooks).toContain('!define MUI_CUSTOMFUNCTION_GUIINIT CheckRunningCatalog');
  expect(source).toContain('!insertmacro DefineCatalogCheck');
  const callback = hooks.split('Function CheckRunningCatalog')[1].split('FunctionEnd')[0];
  expect(callback).toContain('FindProcessCurrentUser "${MAINBINARYNAME}.exe"');
  expect(callback).toMatch(/retry:[\s\S]*FindProcessCurrentUser[\s\S]*IDRETRY retry\s+SetErrorLevel 1\s+Quit/);
  expect(callback).not.toContain('KillProcess');
});
