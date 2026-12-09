/** Tabs of the settings panel, in display order. */
export type SettingsTab = 'general' | 'catalog' | 'services' | 'maintenance' | 'info';

/** Every section of the panel; the id names the heading element other parts of the app can jump to. */
export type SettingsSectionId =
  | 'appearance' | 'language' | 'controls' | 'printMethod' | 'printers' | 'program'
  | 'storage' | 'sources' | 'import' | 'sync' | 'autoTags' | 'printData'
  | 'handover' | 'slicers' | 'slicerReports' | 'thingiverse' | 'addons' | 'aiAccess'
  | 'check' | 'backup' | 'webBackup' | 'reset'
  | 'version' | 'preRelease' | 'help' | 'appData' | 'about';

/** What the rest of the app can ask the settings to show. Each target is one section. */
export type SettingsTarget = 'printMethod' | 'sourceFolders' | 'printData' | 'slicers' | 'dragOut' | 'thingiverse' | 'storage' | 'addons' | 'aiAccess';

export interface SettingsRequest {
  target: SettingsTarget;
  /** Changes with every request so asking for the same target twice still moves the panel. */
  nonce: number;
}

export const SETTINGS_TARGETS: Record<SettingsTarget, { tab: SettingsTab; section: SettingsSectionId }> = {
  printMethod: { tab: 'general', section: 'printMethod' },
  sourceFolders: { tab: 'catalog', section: 'sources' },
  printData: { tab: 'catalog', section: 'printData' },
  storage: { tab: 'catalog', section: 'storage' },
  slicers: { tab: 'services', section: 'slicers' },
  dragOut: { tab: 'services', section: 'handover' },
  thingiverse: { tab: 'services', section: 'thingiverse' },
  addons: { tab: 'services', section: 'addons' },
  aiAccess: { tab: 'services', section: 'aiAccess' },
};

export const settingsHeadingId = (section: SettingsSectionId) => `settings-sec-${section}`;

/** Tabs that group the overview, in display order. The web build has no "Slicers & services". */
export const settingsTabsFor = (web: boolean): readonly SettingsTab[] =>
  web ? ['general', 'catalog', 'maintenance', 'info'] : ['general', 'catalog', 'services', 'maintenance', 'info'];

/**
 * Sections of each tab in display order. A section that does not exist on the running platform (or is hidden
 * for it) simply never shows up in the overview; `printers` sits in "General" in the browser, in "Services" on the desktop.
 */
export const SECTIONS_BY_TAB: Record<SettingsTab, readonly SettingsSectionId[]> = {
  general: ['appearance', 'language', 'controls', 'printMethod', 'printers', 'program'],
  catalog: ['storage', 'sources', 'import', 'sync', 'autoTags', 'printData'],
  services: ['handover', 'slicers', 'slicerReports', 'printers', 'addons', 'aiAccess', 'thingiverse'],
  maintenance: ['check', 'backup', 'webBackup', 'reset'],
  info: ['version', 'preRelease', 'help', 'appData', 'about'],
};

/** A saved or remembered tab becomes its first section; the panel falls back to the first one that exists. */
export const sectionForTab = (tab: SettingsTab): SettingsSectionId => SECTIONS_BY_TAB[tab][0];

/** Short stable ASCII names of the sections for the browser address (`#einstellungen/<name>`). Never rename one. */
export const SETTINGS_HASH_NAMES: Record<SettingsSectionId, string> = {
  appearance: 'aussehen', language: 'sprache', controls: 'bedienung', printMethod: 'druckverfahren', printers: 'drucker', program: 'programm',
  storage: 'speicherort', sources: 'quellordner', import: 'import', sync: 'abgleich', autoTags: 'tags', printData: 'druckdaten',
  handover: 'weitergabe', slicers: 'slicer', slicerReports: 'slicer-meldungen', thingiverse: 'thingiverse', addons: 'zusatzpakete', aiAccess: 'ki-zugang',
  check: 'pruefen', backup: 'sicherung', webBackup: 'web-sicherung', reset: 'zuruecksetzen',
  version: 'version', preRelease: 'vorabversion', help: 'hilfe', appData: 'appdaten', about: 'ueber',
};

export const SETTINGS_HASH = '#einstellungen';

/** The address fragment for the settings page, with the section when there is one. */
export const settingsHash = (section?: SettingsSectionId | null) =>
  section ? `${SETTINGS_HASH}/${SETTINGS_HASH_NAMES[section]}` : SETTINGS_HASH;

/** Reads `#einstellungen` and `#einstellungen/<name>`; an unknown name still opens the settings. */
export function parseSettingsHash(hash: string): { open: boolean; section: SettingsSectionId | null } {
  const [head, name, ...rest] = hash.split('/');
  if (head !== SETTINGS_HASH || rest.length) return { open: false, section: null };
  const section = (Object.keys(SETTINGS_HASH_NAMES) as SettingsSectionId[]).find(id => SETTINGS_HASH_NAMES[id] === name?.toLowerCase());
  return { open: true, section: section ?? null };
}

/**
 * What a "go to" message names: a jump target of the app (`sourceFolders`) or a section id (`appearance`).
 * Anything else (the message comes from another window) is ignored.
 */
export function resolveSettingsGoto(name: unknown):
  | { kind: 'target'; target: SettingsTarget } | { kind: 'section'; section: SettingsSectionId } | null {
  if (typeof name !== 'string') return null;
  if (Object.prototype.hasOwnProperty.call(SETTINGS_TARGETS, name)) return { kind: 'target', target: name as SettingsTarget };
  if (Object.prototype.hasOwnProperty.call(SETTINGS_HASH_NAMES, name)) return { kind: 'section', section: name as SettingsSectionId };
  return null;
}
