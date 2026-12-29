import { displayName } from '../lib/displayName';
import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useT, useLanguage, useFormatCount } from '../i18n/LanguageContext';
import { useImportLock } from '../hooks/ImportLockContext';
import { useModalDialog } from '../hooks/useModalDialog';
import { useStorageSlow } from './StorageSlowNotice';
import { applyCatalogDiskSync, scanCatalogDisk, diskSyncError, onDiskSyncRequest, type DiskSyncError, type DiskScan, type DiskApplied, type DiskEntry, type DiskFolderEntry, type DiskFailedPath, type DiskPicked, type DiskRename, type DiskUnavailableRoot } from '../lib/api/diskSync';
import { Icon } from './Icon';

const button = 'px-3 py-2 rounded border border-[var(--line)] bg-[var(--panel)] text-body cursor-pointer disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-[var(--accent)]';

const folderOf = (relativePath: string) => relativePath.slice(0, Math.max(relativePath.lastIndexOf('/'), relativePath.lastIndexOf('\\'), 0));
const withToggled = (set: ReadonlySet<string>, value: string, on: boolean) => {
  const next = new Set(set);
  if (on) next.add(value); else next.delete(value);
  return next;
};
// New files and renames start ticked; copies of existing models are opt-in.
const initialPaths = (scan: DiskScan | null) => new Set(scan?.newFiles.map(e => e.path));
const initialRenames = (scan: DiskScan | null) => new Set(scan?.renamedFiles.map(r => r.id));
/** Per unavailable root: no entry means skip. A deleted root needs `remove`; one that may only be disconnected needs `confirmed` (after `anyway`). */
type RootChoice = 'remove' | 'anyway' | 'confirmed';
const removedRoots = (roots: DiskUnavailableRoot[], choices: ReadonlyMap<string, RootChoice>) =>
  new Set(roots.filter(r => choices.get(r.path) === (r.kind === 'deleted' ? 'remove' : 'confirmed')).map(r => r.path));
const linkButton = 'underline text-[var(--accent)] text-small cursor-pointer disabled:opacity-50 disabled:cursor-default focus-visible:outline-2 focus-visible:outline-[var(--accent)]';
const tag = 'rounded-full px-2 py-0.5 bg-[var(--accent-soft)] text-[var(--accent)] text-small font-semibold normal-case tracking-normal';
const hintBox = 'rounded bg-[var(--panel-2)] px-2.5 py-1.5 mt-2 text-small text-[var(--ink-2)]';

function SyncDialog({ scan, error, failedPaths, busy, onClose, onRetry, onApply }: {
  scan: DiskScan | null; error: DiskSyncError | null; failedPaths: DiskFailedPath[]; busy: boolean;
  onClose: () => void; onRetry: () => void; onApply: (remove: boolean, picked: DiskPicked) => void;
}) {
  const t = useT();
  const count = useFormatCount();
  const [remove, setRemove] = useState(false);
  const [paths, setPaths] = useState<ReadonlySet<string>>(() => initialPaths(scan));
  const [renameIds, setRenameIds] = useState<ReadonlySet<string>>(() => initialRenames(scan));
  const [rootChoices, setRootChoices] = useState<ReadonlyMap<string, RootChoice>>(() => new Map());
  const [previousScan, setPreviousScan] = useState(scan);
  if (previousScan !== scan) {
    setPreviousScan(scan);
    setPaths(initialPaths(scan));
    setRenameIds(initialRenames(scan));
    setRootChoices(new Map());
  }
  const radioGroup = useId();
  const unavailable = scan?.unavailableRoots ?? [];
  const removeRoots = removedRoots(unavailable, rootChoices);
  const chooseRoot = (path: string, choice?: RootChoice) => setRootChoices(prev => {
    const next = new Map(prev);
    if (choice) next.set(path, choice); else next.delete(path);
    return next;
  });
  const selectable = !!scan && (scan.newFiles.length > 0 || scan.renamedFiles.length > 0 || scan.duplicateFiles.length > 0);
  const hasMissing = !!scan && (scan.missingFiles.length > 0 || scan.missingFolders.length > 0);
  // Copies can be applied with nothing ticked: that is how the user declines them, and the backend remembers them.
  const canApply = (!!scan && (paths.size + renameIds.size > 0 || scan.duplicateFiles.length > 0)) || (remove && hasMissing) || removeRoots.size > 0;
  // The trash notice can be the only finding; then the all-zero counters would only add noise.
  const hasFindings = !!scan && (selectable || hasMissing || scan.newFolders.length > 0 || scan.skippedPaths.length > 0 || unavailable.length > 0);
  // A slow drive must not hold the window; the run goes on and its result still arrives.
  const slow = useStorageSlow();
  const locked = busy && !slow;
  const ref = useModalDialog({ open: true, onClose, busy: locked });
  const rows = (e: DiskEntry, label = t('diskSyncFileLabel')) => <>
    <div className="flex gap-2">
      <span className="w-[100px] shrink-0 text-[var(--ink-3)]">{label}</span>
      <span className="min-w-0 break-all font-code">{displayName(e.relativePath)}</span>
    </div>
    <div className="my-1.5 border-t border-[var(--line)]" />
    <div className="flex gap-2">
      <span className="w-[100px] shrink-0 text-[var(--ink-3)]">{t('diskSyncRootLabel')}</span>
      <span className="min-w-0 break-all font-code">{displayName(e.root)}</span>
    </div>
  </>;
  const group = (entries: DiskEntry[], label?: string) => <ul className="space-y-1">{entries.map(e => (
    <li key={e.path} title={displayName(e.path)} className="rounded bg-[var(--panel-2)] p-2 text-small">{rows(e, label)}</li>
  ))}</ul>;
  // Folders that are gone come first: they explain why many files below are missing.
  const missingFolderRows = (entries: DiskFolderEntry[]) => <ul className="space-y-1 mb-1">{entries.map(e => (
    <li key={e.path} title={displayName(e.path)} className="rounded bg-[var(--panel-2)] p-2 text-small">
      <div className="flex gap-2">
        <span className="w-[100px] shrink-0 text-[var(--ink-3)]">{t('diskSyncFolderLabel')}</span>
        <span className="min-w-0 break-all font-code">{displayName(e.relativePath)} <span className="font-sans text-[var(--ink-2)]">({count(t('diskSyncFolderModels'), e.modelCount)})</span></span>
      </div>
      <div className="my-1.5 border-t border-[var(--line)]" />
      <div className="flex gap-2">
        <span className="w-[100px] shrink-0 text-[var(--ink-3)]">{t('diskSyncRootLabel')}</span>
        <span className="min-w-0 break-all font-code">{displayName(e.root)}</span>
      </div>
    </li>
  ))}</ul>;
  // A real checkbox per file; the label spans the entry so the whole row is a click target.
  const pickable = <T extends DiskEntry,>(entries: T[], note?: (e: T) => string) => <ul className="space-y-1">{entries.map(e => (
    <li key={e.path} title={displayName(e.path)} className="rounded bg-[var(--panel-2)] p-2 text-small">
      <label className="flex gap-2 items-start cursor-pointer">
        <input type="checkbox" className="mt-0.5 shrink-0" aria-label={displayName(e.relativePath)} checked={paths.has(e.path)} disabled={busy} onChange={ev => setPaths(withToggled(paths, e.path, ev.target.checked))} />
        <span className="min-w-0 flex-1">{rows(e)}{note && <span className="block mt-1.5 text-[var(--ink-2)]">{note(e)}</span>}</span>
      </label>
    </li>
  ))}</ul>;
  // Only the entries of one section change, so the other section and the renames keep their ticks.
  const setSection = (entries: DiskEntry[], on: boolean) => setPaths(prev => {
    const next = new Set(prev);
    for (const e of entries) { if (on) next.add(e.path); else next.delete(e.path); }
    return next;
  });
  const sectionButtons = (entries: DiskEntry[], heading: string) => <div className="flex gap-3 mb-2">
    <button type="button" className={linkButton} disabled={busy} aria-label={t('diskSyncSelectAllIn').replace('{section}', heading)} onClick={() => setSection(entries, true)}>{t('diskSyncSelectAll')}</button>
    <button type="button" className={linkButton} disabled={busy} aria-label={t('diskSyncSelectNoneIn').replace('{section}', heading)} onClick={() => setSection(entries, false)}>{t('diskSyncSelectNone')}</button>
  </div>;
  const renameNote = (r: DiskRename) => {
    const [from, to] = [folderOf(r.oldRelativePath), folderOf(r.newRelativePath)];
    const what = from === to ? t('diskSyncRenamedFileSub')
      : t('diskSyncRenamedFolderSub').replace('{from}', displayName(from || t('diskSyncTopLevel'))).replace('{to}', displayName(to || t('diskSyncTopLevel')));
    return `${what} · ${t('diskSyncKeepsData')}`;
  };
  // A folder that was not compared: skipping is the default; removing takes only catalog entries.
  const unavailableRows = (roots: DiskUnavailableRoot[]) => <ul className="space-y-1">{roots.map((r, i) => {
    const choice = rootChoices.get(r.path);
    const name = `${radioGroup}-${i}`;
    const reason = r.kind === 'deleted' ? 'diskSyncUnavailableDeleted' : r.kind === 'empty' ? 'diskSyncUnavailableEmpty' : 'diskSyncUnavailableUnreachable';
    return <li key={r.path} title={displayName(r.path)} className="rounded bg-[var(--panel-2)] p-2 text-small">
      <fieldset aria-describedby={`${name}-why`}>
        <legend className="break-all font-code">{displayName(r.path)}</legend>
        <p id={`${name}-why`} className="mt-1 text-[var(--ink-2)]">{t(reason)}</p>
        <label className="flex gap-2 items-start mt-1.5 cursor-pointer"><input type="radio" className="mt-0.5 shrink-0" name={name} checked={!choice} disabled={busy} onChange={() => chooseRoot(r.path)} />{t('diskSyncRootSkip')}</label>
        <label className="flex gap-2 items-start mt-1 cursor-pointer"><input type="radio" className="mt-0.5 shrink-0" name={name} checked={!!choice} disabled={busy} onChange={() => chooseRoot(r.path, r.kind === 'deleted' ? 'remove' : 'anyway')} />{r.kind === 'deleted' ? count(t('diskSyncRootRemove'), r.modelCount) : t('diskSyncRootRemoveAnyway')}</label>
        {r.kind !== 'deleted' && choice && <label className="flex gap-2 items-start mt-1 ml-6 cursor-pointer"><input type="checkbox" className="mt-0.5 shrink-0" checked={choice === 'confirmed'} disabled={busy} onChange={e => chooseRoot(r.path, e.target.checked ? 'confirmed' : 'anyway')} />{count(t('diskSyncRootConfirm'), r.modelCount)}</label>}
      </fieldset>
    </li>;
  })}</ul>;
  const renamed = (entries: DiskRename[]) => <ul className="space-y-1">{entries.map(r => {
    const [oldName, newName] = [displayName(r.oldRelativePath), displayName(r.newRelativePath)];
    return <li key={r.id} title={`${displayName(r.oldPath)} → ${displayName(r.newPath)}`} className="rounded bg-[var(--panel-2)] p-2 text-small">
      <label className="flex gap-2 items-start cursor-pointer">
        <input type="checkbox" className="mt-0.5 shrink-0" aria-label={`${oldName} → ${newName}`} checked={renameIds.has(r.id)} disabled={busy} onChange={ev => setRenameIds(withToggled(renameIds, r.id, ev.target.checked))} />
        <span className="min-w-0 flex-1">
          <span className="break-all font-code"><s className="text-[var(--ink-3)]">{oldName}</s> <span aria-hidden="true" className="font-bold text-[var(--accent)]">→</span> {newName}</span>
          <span className="block mt-1 text-[var(--ink-2)]">{renameNote(r)}</span>
        </span>
      </label>
    </li>;
  })}</ul>;
  return createPortal(<div className="fixed inset-0 z-50 bg-black/40 flex items-center justify-center p-4">
    <div ref={ref} role="dialog" aria-modal="true" aria-label={t('diskSyncTitle')} tabIndex={-1} className="w-[560px] max-w-full max-h-[85vh] flex flex-col rounded-lg bg-[var(--panel)] border border-[var(--line)] shadow-[var(--shadow)]">
      <h2 className="text-title font-semibold px-4 py-3 border-b border-[var(--line)]">{t('diskSyncTitle')}</h2>
      <div className="overflow-auto p-4 space-y-4 text-body">
        {failedPaths.length > 0 && <section><h3>{count(t('diskSyncUnreadable'), failedPaths.length)}</h3><ul>{failedPaths.map(({ path }) => <li key={path} className="font-code break-all">{displayName(path)}</li>)}</ul></section>}
        {error ? <div role="alert" className="text-[var(--crit)] whitespace-pre-wrap break-words">{error.paths.length > 0 && t('diskSyncError')}<div>{t(error.code)}</div><ul>{error.paths.map(path => <li key={path} className="font-code break-all">{displayName(path)}</li>)}</ul></div> : scan && <>
          {hasFindings && <div className="flex flex-wrap gap-2">{([
            ...(scan.renamedFiles.length > 0 ? [count(t('diskSyncRenamed'), scan.renamedFiles.length)] : []),
            count(t('diskSyncNewFiles'), scan.newFiles.length), count(t('diskSyncNewFolders'), scan.newFolders.length), count(t('diskSyncMissing'), scan.missingFiles.length),
            ...(scan.missingFolders.length > 0 ? [count(t('diskSyncMissingFolders'), scan.missingFolders.length)] : []),
            ...(scan.duplicateFiles.length > 0 ? [count(t('diskSyncDuplicates'), scan.duplicateFiles.length)] : []),
            ...(unavailable.length > 0 ? [count(t('diskSyncUnavailableCount'), unavailable.length)] : []),
          ]).map(text => <span key={text} className="rounded-full px-3 py-1 bg-[var(--panel-2)] text-small">{text}</span>)}</div>}
          {unavailable.length > 0 && <section><h3 className="ui-label mb-2">{t('diskSyncUnavailableHeading')}</h3>{unavailableRows(unavailable)}<p className={hintBox}>{t('diskSyncRootRemoveHint')}</p></section>}
          {scan.skippedPaths.length > 0 && <section><h3 className="ui-label mb-2">{count(t('diskSyncSkipped'), scan.skippedPaths.length)}</h3><ul>{scan.skippedPaths.map(path => <li key={path} className="font-code break-all">{displayName(path)}</li>)}</ul></section>}
          {scan.trashBlockedCount > 0 && <p role="status" className={hintBox}>{count(t('diskSyncTrashBlocked'), scan.trashBlockedCount)}</p>}
          {scan.renamedFiles.length > 0 && <section><h3 className="ui-label mb-2 flex flex-wrap gap-2 items-center">{t('diskSyncRenamedHeading')}<span className={tag}>{t('diskSyncPreselected')}</span></h3>{renamed(scan.renamedFiles)}<p className={hintBox}>{t('diskSyncRenamedHint')}</p></section>}
          {(scan.newFiles.length > 0 || scan.newFolders.length > 0) && <section><h3 className="ui-label mb-2">{t('diskSyncNewHeading')}</h3>
            {scan.newFolders.length > 0 && <div className="mb-1">{group(scan.newFolders, t('diskSyncFolderLabel'))}</div>}
            {scan.newFiles.length > 0 && sectionButtons(scan.newFiles, t('diskSyncNewHeading'))}
            {pickable(scan.newFiles)}</section>}
          {scan.duplicateFiles.length > 0 && <section><h3 className="ui-label mb-2 flex flex-wrap gap-2 items-center">{t('diskSyncDuplicateHeading')}<span className={tag}>{t('diskSyncNotPreselected')}</span></h3>
            {sectionButtons(scan.duplicateFiles, t('diskSyncDuplicateHeading'))}
            {pickable(scan.duplicateFiles, e => t('diskSyncDuplicateOf').replace('{name}', displayName(e.duplicateOfPath)))}
            <p className={hintBox}>{t('diskSyncDuplicateHint')} {t('kcDialogHint')}</p></section>}
          {hasMissing && <section><h3 className="ui-label mb-2">{t('diskSyncMissingHeading')}</h3>{scan.missingFolders.length > 0 && missingFolderRows(scan.missingFolders)}{group(scan.missingFiles)}
            <label className="flex gap-2 mt-4"><input type="checkbox" checked={remove} disabled={busy} onChange={e => setRemove(e.target.checked)} />{t('diskSyncRemove')}</label>
            <p className="text-small text-[var(--ink-2)] mt-2">{t('diskSyncRemoveHint')}</p>
          </section>}
        </>}
      </div>
      <div className="flex justify-end gap-2 p-4 border-t border-[var(--line)]">
        <button className={button} disabled={locked} onClick={onClose}>{t(selectable || canApply ? 'diskSyncLater' : 'diskSyncClose')}</button>
        {(error || selectable || canApply) && <button className={`${button} !bg-[var(--accent)] !text-[var(--accent-ink)]`} disabled={busy || (!error && !canApply)} onClick={() => error ? onRetry() : onApply(remove, { paths, renameIds, removeRoots })}>{t(busy ? 'diskSyncRunning' : error ? 'diskSyncRetry' : selectable ? 'diskSyncApply' : 'diskSyncRemoveAction')}</button>}
      </div>
    </div>
  </div>, document.body);
}

const FRESH_MIN_MS = 6000;
const FRESH_MAX_MS = 120000;

export function CatalogDiskSync({ onApplied, onScanned, active = true }: { onApplied?: (result: DiskApplied) => Promise<unknown>; onScanned?: () => unknown; active?: boolean }) {
  const t = useT(); const count = useFormatCount(); const { language } = useLanguage();
  const { jobActive } = useImportLock();
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const [scan, setScan] = useState<DiskScan | null>(null);
  const [error, setError] = useState<DiskSyncError | null>(null);
  const [failedPaths, setFailedPaths] = useState<DiskFailedPath[]>([]);
  const [lastScan, setLastScan] = useState<Date | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [fresh, setFresh] = useState<DiskApplied | null>(null);
  useEffect(() => { if (toast) { const timer = setTimeout(() => setToast(null), 5000); return () => clearTimeout(timer); } }, [toast]);
  // The highlight stays until the user clicks or presses a key (moving the mouse does not count), but at least FRESH_MIN_MS so it is seen, and at most FRESH_MAX_MS.
  useEffect(() => {
    if (!fresh) return undefined;
    const started = Date.now();
    let minTimer: ReturnType<typeof setTimeout> | undefined;
    const dismiss = () => {
      const wait = FRESH_MIN_MS - (Date.now() - started);
      if (wait <= 0) setFresh(null);
      else if (minTimer === undefined) minTimer = setTimeout(() => setFresh(null), wait);
    };
    const maxTimer = setTimeout(() => setFresh(null), FRESH_MAX_MS);
    document.addEventListener('pointerdown', dismiss, true);
    document.addEventListener('keydown', dismiss, true);
    return () => {
      clearTimeout(maxTimer); clearTimeout(minTimer);
      document.removeEventListener('pointerdown', dismiss, true);
      document.removeEventListener('keydown', dismiss, true);
    };
  }, [fresh]);
  const run = useCallback(async () => {
    if (running.current || jobActive) return;
    running.current = true; setBusy(true); setError(null); setScan(null); setToast(null); setFailedPaths([]);
    try {
      const result = await scanCatalogDisk();
      // A folder that could not be compared no longer stops the rest (issue #99); the dialog names it and offers a way out.
      setLastScan(new Date());
      // The folder tree marks missing folders; it should not wait for the next reload to learn what the scan saw.
      try { void Promise.resolve(onScanned?.()).catch(() => undefined); } catch { /* the scan result matters more */ }
      if (result.newFiles.length || result.newFolders.length || result.renamedFiles.length || result.duplicateFiles.length || result.missingFiles.length || result.missingFolders.length || result.skippedPaths.length || result.trashBlockedCount > 0 || result.unreachableRoots.length || result.unavailableRoots?.length) setScan(result);
      else setToast(t('diskSyncCurrent'));
    } catch (e) { setError(diskSyncError(e)); }
    finally { running.current = false; setBusy(false); }
  }, [t, jobActive, onScanned]);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (!active || event.key !== 'F5' || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
      event.preventDefault();
      if (!document.querySelector('[role="dialog"], [aria-modal="true"]')) void run();
    };
    document.addEventListener('keydown', key);
    return () => document.removeEventListener('keydown', key);
  }, [run, active]);
  // The start notice opens the same scan-and-dialog flow as the button, even from another view.
  useEffect(() => onDiskSyncRequest(() => { if (!document.querySelector('[role="dialog"], [aria-modal="true"]')) void run(); }), [run]);
  const apply = async (remove: boolean, picked: DiskPicked) => {
    if (!scan || running.current) return;
    running.current = true; setBusy(true);
    try {
      const result = await applyCatalogDiskSync(scan, remove, picked);
      setScan(null);
      // The ids are known now; the sheet matches by selector, so cards and folders light up as soon as the refreshed list shows them.
      setFresh(result);
      try { await onApplied?.(result); }
      catch (e) { console.error('Catalog refresh after disk sync failed', e); }
      const failures = result.failedPaths;
      // Folders that were not compared are named in the result, so a skip is never silent.
      const skippedRoots = result.skippedRoots?.length ? `\n${t('diskSyncSkippedRoots')}\n${result.skippedRoots.map(p => displayName(p)).join('\n')}` : '';
      if (failures.length && !result.fileIds.length && !result.folderIds.length && !result.removedCount && !result.renamedCount) {
        setFailedPaths(failures);
        if (skippedRoots) setToast(skippedRoots.trim());
      } else {
        const summary = [...(result.renamedCount > 0 ? [count(t('diskSyncRenamed'), result.renamedCount)] : []), count(t('diskSyncNewFiles'), result.fileIds.length), count(t('diskSyncNewFolders'), result.folderIds.length), count(t('diskSyncRemoved'), result.removedCount), ...(result.notedCopyCount > 0 ? [count(t('kcNoted'), result.notedCopyCount)] : [])].join(' · ');
        setToast((failures.length ? `${summary}\n${count(t('diskSyncUnreadable'), failures.length)}\n${failures.map(f => displayName(f.path)).join('\n')}` : summary) + skippedRoots);
      }
    } catch (e) { setScan(null); setError(diskSyncError(e)); }
    finally { running.current = false; setBusy(false); }
  };
  const selectors = fresh ? [...[...fresh.fileIds, ...(fresh.renamedIds ?? [])].map(id => `[data-model-id="${CSS.escape(id)}"]`), ...fresh.folderIds.map(id => `[data-sync-folder-id="${CSS.escape(id)}"]`)] : [];
  // A constructed stylesheet is not a <style> element, so the strict style-src of the packaged app and the web build lets it through.
  const selectorKey = selectors.join(',');
  useEffect(() => {
    if (!selectorKey || typeof CSSStyleSheet === 'undefined' || !('adoptedStyleSheets' in document)) return undefined;
    let sheet: CSSStyleSheet;
    try {
      sheet = new CSSStyleSheet();
      sheet.replaceSync(`${selectorKey} { outline: 2px solid var(--accent); outline-offset: -2px; background-color: var(--accent-soft); }`);
    } catch { return undefined; }
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    return () => { document.adoptedStyleSheets = document.adoptedStyleSheets.filter(item => item !== sheet); };
  }, [selectorKey]);
  return <>
    {active && <button type="button" className={`${button} shrink-0 flex gap-2 items-center whitespace-nowrap !py-1.5`} disabled={busy || jobActive} onClick={() => void run()} title={`${t('diskSyncLast')}: ${lastScan ? lastScan.toLocaleString(language) : t('diskSyncNever')} (F5)`}>
      <Icon name="restore" size={16} className={busy ? 'motion-safe:animate-spin' : undefined} /><span className="inline-grid max-[1279px]:sr-only" data-disk-sync-label>
        {/* Both labels share one cell, so the button keeps the width of the longer one in every language and the header does not jump. */}
        <span className={`col-start-1 row-start-1 ${busy ? 'invisible' : ''}`} aria-hidden={busy || undefined}>{t('diskSyncRefresh')}</span>
        <span className={`col-start-1 row-start-1 ${busy ? '' : 'invisible'}`} aria-hidden={!busy || undefined}>{t('diskSyncRunning')}</span>
      </span>
    </button>}
    {(scan || error || failedPaths.length > 0) && <SyncDialog scan={scan} error={error} failedPaths={failedPaths} busy={busy} onClose={() => { setScan(null); setError(null); setFailedPaths([]); }} onRetry={() => void run()} onApply={(remove, picked) => void apply(remove, picked)} />}
    {toast && createPortal(<div role="status" className="whitespace-pre-wrap break-all max-w-[90vw] max-h-[50vh] overflow-auto fixed bottom-6 left-1/2 -translate-x-1/2 z-50 rounded-lg bg-[var(--ink)] text-[var(--bg)] px-4 py-3 shadow-lg">{toast}</div>, document.body)}
  </>;
}
