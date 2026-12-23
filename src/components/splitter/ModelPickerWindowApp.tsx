import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { useTheme } from '../../hooks/useTheme';
import { invalidateModelImages } from '../../hooks/useModelImages';
import { listFileSummaries } from '../../lib/api/files';
import { listFolders } from '../../lib/api/folders';
import { toAppError } from '../../lib/errors';
import { listen } from '../../lib/events';
import type { ChooserPrefs } from '../../lib/modelChooser';
import { MODEL_PICKER_EVENTS, chooserPrefsSaver, closeModelPickerWindow, loadChooserPrefs } from '../../lib/modelPicker';
import { showAfterPaint } from '../../lib/startup';
import { summaryToModelFile } from '../../lib/summaryToModelFile';
import { invoke } from '../../lib/transport';
import type { Folder, ModelFile } from '../../types';
import { Icon } from '../Icon';
import { ModelChooser } from './ModelChooser';

/** The window manager places and sizes a new window in its first moments; a later change is the user's. */
export const SETTLE_MS = 1500;
export const SIZE_SAVE_DELAY_MS = 400;

interface Catalog { models: ModelFile[]; folders: Folder[] }
const loadCatalog = async (): Promise<Catalog> => {
  const [summaries, folders] = await Promise.all([listFileSummaries(), listFolders()]);
  return { models: summaries.map(summaryToModelFile), folders };
};

/** The page of the window that chooses the splitter's model. It reads the catalog itself and may not change it. */
export default function ModelPickerWindowApp({ initialSearch = window.location.search }: { initialSearch?: string }) {
  const t = useT();
  useTheme();
  const [currentId] = useState(() => new URLSearchParams(initialSearch).get('current'));
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [prefs, setPrefs] = useState<ChooserPrefs | null>(null);
  const [failed, setFailed] = useState(false);
  const [saver] = useState(chooserPrefsSaver);

  const reload = useRef(() => {});
  // Listens before the first read, so no change can fall between the two.
  const run = useRef(0);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    const load = async () => {
      const mine = ++run.current;
      try {
        const next = await loadCatalog();
        if (!alive || mine !== run.current) return;
        setFailed(false);
        setCatalog(old => {
          const before = new Map(old?.models.map(model => [model.id, model]));
          for (const model of next.models) {
            const known = before.get(model.id);
            if (known && JSON.stringify(known) !== JSON.stringify(model)) invalidateModelImages(model.id);
          }
          return next;
        });
      } catch (error) {
        console.error('[model-picker] loading the catalog failed:', error);
        if (alive && mine === run.current) setFailed(true);
      }
    };
    reload.current = () => { void load(); };
    void loadChooserPrefs().then(loaded => { if (alive) setPrefs(loaded); });
    Promise.resolve(listen(MODEL_PICKER_EVENTS.catalogChanged, () => { void load(); }))
      .then(fn => { if (alive) stop = fn; else fn(); })
      .catch(error => console.warn('[model-picker] listening for a changed catalog failed:', error))
      .finally(() => { if (alive) void load(); });
    return () => { alive = false; stop?.(); };
  }, []);

  const close = useCallback(async () => {
    await saver.flush();
    try { await closeModelPickerWindow(); } catch (error) { console.error('[model-picker] the window could not be closed:', error); }
  }, [saver]);
  const pick = async ({ id }: { id: string }) => {
    await saver.flush();
    try { await invoke<void>('choose_picked_model', { id }); } catch (error) {
      if (toAppError(error).code === 'notFound') return 'missing' as const;
      console.error('[model-picker] handing over the model failed:', error);
    }
  };

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing) return;
      const closes = event.key === 'Escape' || ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'w');
      if (!closes) return;
      event.preventDefault();
      void close();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [close]);

  useEffect(() => {
    let shownAt = Infinity;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onResize = () => {
      if (Date.now() - shownAt < SETTLE_MS || shownAt === Infinity) return;
      clearTimeout(timer);
      timer = setTimeout(() => {
        invoke<void>('set_model_picker_size', { width: Math.round(window.innerWidth), height: Math.round(window.innerHeight) })
          .catch(error => console.warn('[model-picker] storing the size failed:', error));
      }, SIZE_SAVE_DELAY_MS);
    };
    window.addEventListener('resize', onResize);
    const cancel = showAfterPaint('model_picker_ready', () => { shownAt = Date.now(); });
    return () => { cancel(); clearTimeout(timer); window.removeEventListener('resize', onResize); };
  }, []);

  // The title bar belongs to the window: it follows a language change made in the main window.
  useEffect(() => {
    document.title = t('splitterAreaPick');
    invoke<void>('set_model_picker_title', { title: t('splitterAreaPick') }).catch(error => console.warn('[model-picker] setting the window title failed:', error));
  }, [t]);

  // A list that could not be read again may name models that are gone.
  const ready = catalog !== null && prefs !== null && !failed;
  useEffect(() => { if (ready) document.querySelector<HTMLElement>('[data-initial-focus]')?.focus(); }, [ready]);

  return <main className="h-screen overflow-hidden bg-[var(--panel)] text-[var(--ink)]">
    {ready
      ? <ModelChooser models={catalog.models} folders={catalog.folders} currentId={currentId} prefs={prefs} onPrefsChange={next => { setPrefs(next); saver.save(next); }} onPick={pick} onClose={() => void close()} />
      : <div className="mc-note h-full" role={failed ? 'alert' : 'status'}>
        {failed ? <Icon name="warning" size={32} /> : <span className="viewer-spinner" aria-hidden="true" />}
        <b>{t(failed ? 'mcLoadFailed' : 'mcLoading')}</b>
        {failed && <>
          <button type="button" className="mc-button mc-button-main" onClick={() => reload.current()}>{t('splitterRetry')}</button>
          <button type="button" className="mc-button" onClick={() => void close()}>{t('cancel')}</button>
        </>}
      </div>}
  </main>;
}
