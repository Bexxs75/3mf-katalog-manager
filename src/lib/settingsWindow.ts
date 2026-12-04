import { invoke } from './transport';
import { flushUiSettings } from './uiSettings';
import { currentWindowLabel, MAIN_WINDOW_LABEL } from './settingsEvents';

/** The desktop app (and the Docker desktop) can show the settings in a window of their own; the browser cannot. */
export const settingsWindowSupported = () =>
  import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window && currentWindowLabel() === MAIN_WINDOW_LABEL;

/**
 * Opens the settings window, or brings the open one forward and, with `section`, sends it there.
 * `section` is a jump target (`sourceFolders`) or a section id. Rejects when the window could not be opened,
 * so the caller can fall back to the panel inside the main window.
 */
export async function openSettingsWindow(section: string | undefined, title: string): Promise<void> {
  // The new window reads the stored preferences itself: what the main window changed a moment ago must be stored first.
  await flushUiSettings();
  await invoke<boolean>('open_settings_window', { section: section ?? null, title });
}

/** Closes the settings window without the size question. */
export const closeSettingsWindow = () => invoke<void>('close_settings_window');

export interface SettingsWindowPrefs {
  mode: 'ask' | 'always' | 'never';
  width: number | null;
  height: number | null;
}
export const getSettingsWindowPrefs = () => invoke<SettingsWindowPrefs>('get_settings_window_prefs');
export const setSettingsWindowPrefs = (patch: { mode?: SettingsWindowPrefs['mode']; width?: number; height?: number; resetSize?: boolean }) =>
  invoke<SettingsWindowPrefs>('set_settings_window_prefs', patch);

/** The title bar of the settings window follows the chosen language; only the calling (settings) window is touched. */
export const setSettingsWindowTitle = (title: string) => invoke<void>('set_settings_window_title', { title });
