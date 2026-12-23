import { invoke } from './transport';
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
