import { SettingRow } from './SettingsTools';
import { SETTING_DEFAULTS } from '../lib/settingsSession';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useOnSettingsRefresh } from '../hooks/SettingsRefreshContext';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import { useImportLock } from '../hooks/ImportLockContext';
import { ErrorText } from '../diagnostics/ErrorText';
import { toAppError, type AppError } from '../lib/errors';
import { displayName } from '../lib/displayName';
import { pickFolderPath } from '../lib/api/importExport';
import * as api from '../lib/api/sourceFolders';
import type { SourceFolder } from '../types';
import { ToggleSwitch } from './ToggleSwitch';
import { ServerFolderPicker } from './ServerFolderPicker';
import { useCanEditMetadata } from '../lib/webSession';

const button = 'px-2 py-1 rounded border border-[var(--line)] bg-[var(--panel)] text-small cursor-pointer disabled:opacity-50 disabled:cursor-default hover:border-[var(--accent)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]';

/** Settings section: remembered folders that are checked for new model files. */
export function SourceFoldersSettings({ onCheck, onImported }: {
  /** Web: starts the check for new files; the desktop has it in the import menu. */ onCheck?: () => void;
  /** Web: reloads the catalog after a folder was copied into it. */ onImported?: () => void | Promise<unknown>;
} = {}) {
  const t = useT();
  const count = useFormatCount();
  const web = import.meta.env.VITE_TARGET === 'web';
  // A read-only web session may look at the list but every change would be refused by the server.
  const canEdit = useCanEditMetadata();
  const [pickerOpen, setPickerOpen] = useState(false);
  const [resetNote, setResetNote] = useState<number | null>(null);
  const { jobActive, lockProps } = useImportLock();
  const [loaded, setLoaded] = useState(false);
  const [folders, setFolders] = useState<SourceFolder[]>([]);
  const [checkOnStart, setCheckOnStart] = useState(false);
  const [rejected, setRejected] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);
  const refocus = useRef(false);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);

  // The add button is disabled while an action runs, and a disabled button cannot take focus: wait for the re-enable.
  useEffect(() => {
    if (!busy && refocus.current) { refocus.current = false; addRef.current?.focus(); }
  }, [busy]);

  const load = useCallback(async () => {
    // The server has no count of declined files; the web list simply omits it.
    const [list, start, declined] = await Promise.all([api.listSourceFolders(), api.getSourceCheckOnStart(), web ? Promise.resolve(0) : api.listRejectedCount()]);
    if (!mounted.current) return;
    setLoaded(true); setFolders(Array.isArray(list) ? list : []); setCheckOnStart(start === true); setRejected(declined);
  }, [web]);
  useEffect(() => { load().catch(e => { if (mounted.current) setError(toAppError(e)); }); }, [load]);
  // The other window changed the folders or the check: read them again in place.
  useOnSettingsRefresh(() => { load().catch(() => { /* the list on screen stays */ }); });

  // One place for the busy flag and error handling; the backend text is shown as is.
  const run = async (action: () => Promise<unknown>, focusAfter = false) => {
    setBusy(true); setError(null);
    try { await action(); refocus.current = focusAfter; }
    catch (e) { if (mounted.current) setError(toAppError(e)); }
    finally { if (mounted.current) setBusy(false); }
  };
  const add = () => run(async () => {
    const path = await pickFolderPath();
    if (!path) return;
    await api.addSourceFolder(path);
    await load();
  });
  const remove = (folder: SourceFolder) => run(async () => {
    await api.removeSourceFolder(folder.id);
    await load();
  // The removed row takes its button along; park focus on the add button instead of losing it.
  }, true);
  const changeCheckOnStart = (enabled: boolean) => run(async () => {
    await api.setSourceCheckOnStart(enabled);
    setCheckOnStart(enabled);
  });
  // The reset button turns disabled at zero; keep focus on a control that stays usable.
  const reset = () => run(async () => {
    const cleared = await api.resetRejectedSourceFiles();
    if (web) setResetNote(cleared);
    await load();
  }, true);

  return (
    <div>
      <p className="text-small text-[var(--ink-2)] mb-2">{t(web ? 'sfpDescription' : 'sfDescription')}</p>
      {web && !canEdit && <p className="text-small text-[var(--ink-2)] mb-2">{t('webReadOnly')}</p>}
      {folders.length === 0
        ? <p className="text-small text-[var(--ink-2)] mb-2">{t('sfNone')}</p>
        : <ul className="mb-2">{folders.map(folder => (
          <li key={folder.id} className="flex items-start gap-2 py-1.5 border-t border-[var(--line)] first:border-t-0">
            <span className="min-w-0 flex-1 text-small font-code [overflow-wrap:anywhere]">
              {displayName(folder.path)}
              {!folder.reachable && <span className="ml-2 font-sans text-[var(--crit)]">({t('sfUnreachable')})</span>}
            </span>
            <button type="button" className={`${button} shrink-0`} disabled={busy || jobActive || (web && !canEdit)} {...lockProps}
              aria-label={t('sfRemoveLabel').replace('{path}', displayName(folder.path))} onClick={() => void remove(folder)}>
              {t('sfRemove')}
            </button>
          </li>))}</ul>}
      <div className="flex flex-wrap gap-2">
        <button ref={addRef} type="button" className={button} disabled={busy || jobActive || (web && !canEdit)} {...lockProps}
          {...(web && !canEdit ? { title: t('webReadOnly') } : {})} onClick={() => web ? setPickerOpen(true) : void add()}>{t(web ? 'sfpOpen' : 'sfAdd')}</button>
        {web && onCheck && <button type="button" className={button} disabled={busy || jobActive} {...lockProps} onClick={onCheck}>{t('sfpCheckNow')}</button>}
      </div>
      {pickerOpen && <ServerFolderPicker returnFocus={addRef} onClose={() => setPickerOpen(false)}
        onRemember={async (rootIdx, rel) => { await api.addServerSourceFolder(rootIdx, rel); await load(); }}
        copyImport={{ allowed: canEdit, onFinished: onImported }} />}
      {jobActive && <p className="mt-1 text-small text-[var(--ink-2)]">{t('sfLockedNote')}</p>}
      <SettingRow id="sourceCheck" value={loaded ? checkOnStart : undefined} label={t('sfCheckOnStart')} onReset={() => changeCheckOnStart(SETTING_DEFAULTS.sourceCheck)} disabled={!loaded || busy || jobActive || (web && !canEdit)}>
        <div className="flex items-center justify-between gap-2 mt-3 text-small">
          <span className="font-semibold">{t('sfCheckOnStart')}</span>
          <ToggleSwitch checked={checkOnStart} label={t('sfCheckOnStart')} busy={busy || (web && !canEdit)} aria-describedby="source-check-start-hint"
            onChange={enabled => void changeCheckOnStart(enabled)} />
        </div>
        <p id="source-check-start-hint" className="mt-1 text-small text-[var(--ink-2)]">{t('sfCheckOnStartHint')}</p>

      </SettingRow>
      <div className="flex flex-wrap min-w-0 items-center gap-2 mt-3 text-small">
        {!web && <span id="source-rejected-count" className="flex-auto min-w-0 whitespace-nowrap">{t('sfRejected').replace('{count}', String(rejected))}</span>}
        <button type="button" className={`${button} min-w-0 [overflow-wrap:anywhere]`} disabled={busy || jobActive || (web ? !canEdit : rejected === 0)} aria-describedby="source-rejected-count source-rejected-note" {...lockProps} onClick={() => void reset()}>{t('sfResetRejected')}</button>
      </div>
      <p id="source-rejected-note" className="mt-1 text-small text-[var(--ink-2)]">{t('sfResetRejectedNote')}</p>
      <p role="status" className="mt-1 text-small text-[var(--ink-2)] empty:hidden">{resetNote !== null && count(t('sfpResetDone'), resetNote)}</p>
      <p className="mt-2 rounded bg-[var(--panel-2)] px-2.5 py-1.5 text-small text-[var(--ink-2)]">{t('sfRules')}</p>
      {error && <p role="alert" className="mt-2 text-small text-[var(--crit)] whitespace-pre-wrap [overflow-wrap:anywhere]"><ErrorText error={error} /></p>}
    </div>
  );
}
