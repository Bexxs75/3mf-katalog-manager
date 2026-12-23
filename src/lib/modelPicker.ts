import { invoke } from './transport';
import { expectSettingsPeer, flushUiSettings } from './uiSettings';
import { MAIN_WINDOW_LABEL, currentWindowLabel } from './settingsEvents';
import { DEFAULT_CHOOSER_PREFS, parseChooserPrefs, type ChooserPrefs } from './modelChooser';

/** What the chooser remembers lies with the backend, because two windows (or the fallback dialog) use it. */
export async function loadChooserPrefs(): Promise<ChooserPrefs> {
  try { return parseChooserPrefs(await invoke<unknown>('get_model_picker_prefs')); }
  catch (error) {
    console.warn('[model-picker] reading the remembered view failed:', error);
    return DEFAULT_CHOOSER_PREFS;
  }
}

/** Dragging a column changes the width many times a second; only where it comes to rest is stored. */
export const SAVE_DELAY_MS = 300;

/** Stores the latest preferences after a short rest; `flush` stores them at once (closing). */
export function chooserPrefsSaver() {
  let waiting: ChooserPrefs | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = async () => {
    clearTimeout(timer);
    const prefs = waiting;
    waiting = null;
    if (!prefs) return;
    try { await invoke<void>('set_model_picker_prefs', { prefs }); }
    catch (error) { console.warn('[model-picker] storing the view failed:', error); }
  };
  return {
    save: (prefs: ChooserPrefs) => { waiting = prefs; clearTimeout(timer); timer = setTimeout(() => { void flush(); }, SAVE_DELAY_MS); },
    flush,
  };
}

/** The events between the main window and the window that chooses the splitter's model. */
export const MODEL_PICKER_EVENTS = {
  /** The user took a model there. Payload: `{ id }`. Sent by the backend; the name is also in `model_picker_window.rs`. */
  chosen: 'model-picker-chosen',
  /** The main window's list of models or folders changed: the open window reads it again. No payload. */
  catalogChanged: 'model-picker-catalog-changed',
} as const;

/** The desktop app (and the Docker desktop) can open a window of its own for the choice; the browser cannot. */
export const modelPickerWindowSupported = () =>
  import.meta.env.VITE_TARGET !== 'web' && '__TAURI_INTERNALS__' in window && currentWindowLabel() === MAIN_WINDOW_LABEL;

/** Opens the window or brings the open one forward. Rejects when that fails, so the caller can use the dialog instead. */
export async function openModelPickerWindow(current: string | undefined, title: string): Promise<void> {
  // From now on a changed theme or language is announced; what changed a moment ago must be stored before the window reads it.
  expectSettingsPeer();
  await flushUiSettings();
  await invoke<void>('open_model_picker_window', { current: current ?? null, title });
}
export const closeModelPickerWindow = () => invoke<void>('close_model_picker_window');
