import { uiSettings } from './uiSettings';
import { invoke } from './transport';
import { INITIAL_SORT } from './catalogFilters';

// Defaults mirror the existing hook initializers and backend getters. Never reset
// resource lists, credentials or paths: these have no universal default.
export const SETTING_DEFAULTS = {
  theme: 'system', density: 'compact', display: 'thumbnail', viewerColor: 'file', language: 'de',
  detail: 'auto', shortcuts: true, view: 'grid', sort: 'name', direction: 'asc', bundles: true, subfolders: true,
  printMethod: 'both', importRename: false, sourceCheck: false, syncStart: false, syncAdd: false,
  autoTags: true, dragOut: false, close: 'exit', reports: false, thingiverse: false,
  channel: 'stable', verbose: false,
} as const;
export type SettingId = keyof typeof SETTING_DEFAULTS | 'linuxMenu' | 'primarySlicer';
export function settingChanged(current: unknown, baseline: unknown): boolean {
  return baseline !== undefined && current !== undefined && !Object.is(current, baseline);
}
export function normalizeSettingsSearch(text: string): string {
  return text.toLowerCase().replace(/ß/g, 'ss').normalize('NFD').replace(/[\u0300-\u036f]/g, '').trim();
}
export function matchesSettingsSearch(query: string, ...texts: string[]): boolean {
  const text = normalizeSettingsSearch(texts.join(' '));
  return normalizeSettingsSearch(query).split(/\s+/).every(word => text.includes(word));
}
const baseline = new Map<SettingId, unknown>();
let version = 0;
const listeners = new Set<() => void>();
const bump = () => { version++; listeners.forEach(l => l()); };
export const subscribeSettingsBaseline = (l: () => void) => { listeners.add(l); return () => { listeners.delete(l); }; };
export const settingsBaselineVersion = () => version;
export const settingBaseline = (id: SettingId) => baseline.get(id);
let startup: Promise<void> | undefined;
// Each capture of the backend values gets a generation; a read that belongs to an older one is dropped when it returns.
let generation = 0;
const uiKeys = {
  theme: 'theme', density: 'density', display: 'display-preference', viewerColor: 'viewer-color-mode', language: 'language',
  detail: 'detail-panel', shortcuts: 'single-key-shortcuts', view: 'view', bundles: 'bundle-collapse', subfolders: 'include-subfolders',
} as const;
/** Freeze before the application mounts, not when the settings dialog opens. */
export function captureUiSettingsBaseline() {
  for (const [id, suffix] of Object.entries(uiKeys)) {
    const key = id as keyof typeof uiKeys;
    if (baseline.has(key)) continue;
    const stored = uiSettings.getItem(`3mf-katalog-${suffix}`);
    const value = key === 'bundles' ? stored !== 'off' : key === 'subfolders' ? stored !== 'false' : key === 'shortcuts' ? stored !== 'false'
      : key === 'theme' ? (['white', 'light', 'slate', 'dark'].includes(stored ?? '') ? stored : 'system')
      : key === 'density' ? (stored === 'comfort' ? stored : 'compact')
      : key === 'display' ? (stored === 'render' ? stored : 'thumbnail')
      : key === 'viewerColor' ? (['gray', 'custom'].includes(stored ?? '') ? stored : 'file')
      : key === 'detail' ? (stored === 'pinned' ? stored : 'auto')
      : key === 'view' ? (['groupedGrid', 'groupedList'].includes(stored ?? '') ? stored : 'grid')
      : (['de', 'en', 'es', 'fr'].includes(stored ?? '') ? stored : 'de');
    baseline.set(key, value);
  }
  // No stored slicer: useSlicers auto-selects one later. Leave the base unknown (= not changed).
  const slicer = uiSettings.getItem('3mf-katalog-primary-slicer-id');
  if (!baseline.has('primarySlicer') && slicer !== null) baseline.set('primarySlicer', slicer);
  // The sort is not stored: every session starts with INITIAL_SORT, so that is the real start value.
  if (!baseline.has('sort')) baseline.set('sort', INITIAL_SORT.sort);
  if (!baseline.has('direction')) baseline.set('direction', INITIAL_SORT.sortDirection);
}
const backendReads: [SettingId, string, string?][] = [
  ['printMethod', 'get_print_technology', 'value'], ['autoTags', 'get_auto_tagging'],
  ['importRename', 'get_import_rename_enabled'], ['sourceCheck', 'get_source_check_on_start'],
  ['syncStart', 'get_sync_on_start'], ['syncAdd', 'get_sync_auto_add'],
  ['dragOut', 'get_drag_out_enabled'], ['close', 'get_close_behavior', 'action'],
  ['linuxMenu', 'get_linux_menu_status', 'installed'], ['reports', 'get_slicer_report_setup', 'enabled'],
  ['thingiverse', 'get_thingiverse_settings', 'enabled'], ['channel', 'get_update_channel'],
  ['verbose', 'get_verbose_logging', 'enabled'],
];
export function captureSettingsBaseline(): Promise<void> {
  if (startup) return startup;
  captureUiSettingsBaseline();
  void readBackendBaseline();
  return startup!;
}
/** Resolves to whether this read is still the current capture (an older one must not publish anything). */
function readBackendBaseline(): Promise<boolean> {
  const mine = ++generation;
  const reads = Promise.all(backendReads.filter(([id]) => import.meta.env.VITE_TARGET !== 'web' || ['printMethod', 'autoTags'].includes(id)).map(async ([id, command, field]) => {
    let timeout: ReturnType<typeof setTimeout> | undefined;
    try {
      const value = await Promise.race([invoke<unknown>(command), new Promise<never>((_, reject) => { timeout = setTimeout(() => reject(), 3000); })]);
      const scalar = field ? (value as Record<string, unknown> | null)?.[field] : value;
      if (mine === generation && (typeof scalar === 'boolean' || typeof scalar === 'string')) baseline.set(id, scalar);
    } catch { /* Unknown startup values must not be presented as unchanged defaults. */ }
    finally { clearTimeout(timeout); }
  })).then(() => { if (mine === generation) bump(); return mine === generation; });
  startup = reads.then(() => undefined);
  return reads;
}
/**
 * Starts a new "since opening" session: forgets the old start values and takes the values that are in effect right now
 * (stored preferences, the sort the main window shows, the backend settings). Without this, a setting changed in an earlier
 * settings window would still count as changed when the next one opens. Resolves when the backend values are in: `true` if this is still the current session (a later restart makes it `false`).
 * `onUiReady` runs as soon as the preference values are frozen, before the (slower) backend reads.
 */
export function restartSettingsBaseline(current: { sort: string; sortDirection: string }, onUiReady?: () => void): Promise<boolean> {
  generation++;
  startup = undefined;
  baseline.clear();
  captureUiSettingsBaseline();
  baseline.set('sort', current.sort);
  baseline.set('direction', current.sortDirection);
  bump();
  onUiReady?.();
  return readBackendBaseline();
}
/** The frozen start values, to hand them to the settings window (its "changed" marks compare against the same ones). */
export function exportSettingsBaseline(): [string, unknown][] { return [...baseline.entries()]; }
/** Adopts the start values of the main window; only the known setting ids are taken. */
export function importSettingsBaseline(entries: readonly [string, unknown][]) {
  const known = new Set<string>([...Object.keys(SETTING_DEFAULTS), 'linuxMenu', 'primarySlicer']);
  for (const [id, value] of entries) if (known.has(id) && (typeof value === 'string' || typeof value === 'boolean')) baseline.set(id as SettingId, value);
  bump();
}
/** Isolate application sessions in tests. */
export function resetSettingsBaseline() { generation++; startup = undefined; baseline.clear(); bump(); }
