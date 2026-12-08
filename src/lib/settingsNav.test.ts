import { describe, expect, it } from 'vitest';
import { SECTIONS_BY_TAB, SETTINGS_HASH_NAMES, SETTINGS_TARGETS, parseSettingsHash, sectionForTab, settingsHash, settingsTabsFor, type SettingsSectionId } from './settingsNav';

const ids = Object.keys(SETTINGS_HASH_NAMES) as SettingsSectionId[];

describe('settings hash names', () => {
  it('are short stable ASCII names, one per section, all different', () => {
    expect(ids).toHaveLength(27);
    for (const name of Object.values(SETTINGS_HASH_NAMES)) expect(name).toMatch(/^[a-z][a-z-]*$/);
    expect(new Set(Object.values(SETTINGS_HASH_NAMES)).size).toBe(ids.length);
  });

  it('are the contract of the address: this table must not change without a reason', () => {
    expect(SETTINGS_HASH_NAMES).toEqual({
      appearance: 'aussehen', language: 'sprache', controls: 'bedienung', printMethod: 'druckverfahren', printers: 'drucker', program: 'programm',
      storage: 'speicherort', sources: 'quellordner', import: 'import', sync: 'abgleich', autoTags: 'tags', printData: 'druckdaten',
      handover: 'weitergabe', slicers: 'slicer', slicerReports: 'slicer-meldungen', thingiverse: 'thingiverse', addons: 'zusatzpakete', aiAccess: 'ki-zugang',
      check: 'pruefen', backup: 'sicherung', webBackup: 'web-sicherung', reset: 'zuruecksetzen',
      version: 'version', preRelease: 'vorabversion', help: 'hilfe', appData: 'appdaten', about: 'ueber',
    });
  });

  it('round-trip through the address', () => {
    for (const id of ids) expect(parseSettingsHash(settingsHash(id))).toEqual({ open: true, section: id });
  });
});

describe('parseSettingsHash', () => {
  it.each([
    ['', false, null], ['#', false, null], ['#katalog', false, null], ['#einstellungenx', false, null], ['#einstellungen/a/b', false, null],
    ['#einstellungen', true, null], ['#einstellungen/', true, null], ['#einstellungen/unbekannt', true, null],
    ['#einstellungen/quellordner', true, 'sources'], ['#einstellungen/QUELLORDNER', true, 'sources'],
  ])('%s -> open %s, section %s', (hash, open, section) => {
    expect(parseSettingsHash(hash)).toEqual({ open, section });
  });
});

describe('sections and tabs', () => {
  it('every section sits in at least one tab, every jump target names a real section of its tab', () => {
    const inTabs = new Set(Object.values(SECTIONS_BY_TAB).flat());
    for (const id of ids) expect(inTabs.has(id)).toBe(true);
    for (const { tab, section } of Object.values(SETTINGS_TARGETS)) expect(SECTIONS_BY_TAB[tab]).toContain(section);
  });

  it('maps an old tab value to the first section of that tab', () => {
    expect(sectionForTab('general')).toBe('appearance');
    expect(sectionForTab('catalog')).toBe('storage');
    expect(sectionForTab('services')).toBe('handover');
    expect(sectionForTab('maintenance')).toBe('check');
    expect(sectionForTab('info')).toBe('version');
  });

  it('the browser has no services tab', () => {
    expect(settingsTabsFor(true)).toEqual(['general', 'catalog', 'maintenance', 'info']);
    expect(settingsTabsFor(false)).toContain('services');
  });
});
