import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { emit, listen } from '../lib/events';
import { MODEL_PICKER_EVENTS, closeModelPickerWindow, modelPickerWindowSupported, openModelPickerWindow } from '../lib/modelPicker';
import { modelFileType } from '../lib/stlExport';
import { isSplittableType } from '../components/SplitModelButton';
import type { Folder, ModelFile } from '../types';

/** Several changes in a row (an import) reach the open window as one. */
const ANNOUNCE_DELAY_MS = 500;

interface Options {
  models: ModelFile[];
  folders: Folder[];
  currentId?: string;
  onPick: (model: { id: string; name: string }) => void;
}

/**
 * Chooses the splitter's model in a window of its own, or in a dialog (`dialogOpen`) where no second window can be
 * opened. The window closes with the caller: without the splitter there is nothing to choose for.
 */
export function useModelPicker(options: Options) {
  const { models, folders } = options;
  const t = useT();
  const latest = useRef(options);
  latest.current = options;
  const [dialogOpen, setDialogOpen] = useState(false);
  const mounted = useRef(false);
  const listening = useRef(false);
  const windowUsed = useRef(false);

  const closeWindow = useCallback(() => {
    if (!windowUsed.current) return;
    windowUsed.current = false;
    closeModelPickerWindow().catch(error => console.warn('[model-picker] closing the window failed:', error));
  }, []);

  useEffect(() => {
    mounted.current = true;
    if (!modelPickerWindowSupported()) return () => { mounted.current = false; };
    let alive = true;
    let stop: (() => void) | undefined;
    Promise.resolve(listen<{ id?: unknown }>(MODEL_PICKER_EVENTS.chosen, event => {
      // Other windows can send events too; a choice only counts while the window for it is open.
      if (!alive || !windowUsed.current) return;
      const model = latest.current.models.find(entry => entry.id === event.payload?.id);
      if (model && isSplittableType(modelFileType(model))) {
        windowUsed.current = false;
        latest.current.onPick({ id: model.id, name: model.name });
      } else console.warn('[model-picker] the chosen model is not in the catalog any more');
    })).then(fn => {
      if (!alive) { fn(); return; }
      stop = fn;
      listening.current = true;
    }).catch(error => console.warn('[model-picker] listening for the choice failed:', error));
    return () => { alive = false; mounted.current = false; listening.current = false; stop?.(); closeWindow(); };
  }, [closeWindow]);

  // The window keeps its own copy of the list.
  const known = useRef({ models, folders });
  useEffect(() => {
    if (known.current.models === models && known.current.folders === folders) return;
    known.current = { models, folders };
    const timer = setTimeout(() => {
      if (windowUsed.current) void emit(MODEL_PICKER_EVENTS.catalogChanged).catch(error => console.warn('[model-picker] announcing the changed catalog failed:', error));
    }, ANNOUNCE_DELAY_MS);
    return () => clearTimeout(timer);
  }, [models, folders]);

  const open = useCallback(() => {
    // Without the listener a choice made in the window would never arrive.
    if (!modelPickerWindowSupported() || !listening.current) { setDialogOpen(true); return; }
    windowUsed.current = true;
    openModelPickerWindow(latest.current.currentId, t('splitterAreaPick')).then(() => {
      // Left the splitter while the window was being created.
      if (!mounted.current) { windowUsed.current = true; closeWindow(); }
    }, error => {
      console.warn('[model-picker] no window of its own, using the dialog:', error);
      windowUsed.current = false;
      if (mounted.current) setDialogOpen(true);
    });
  }, [t, closeWindow]);
  const close = useCallback(() => { setDialogOpen(false); closeWindow(); }, [closeWindow]);

  return { open, close, dialogOpen };
}
