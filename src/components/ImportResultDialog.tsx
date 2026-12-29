import { displayName } from '../lib/displayName';
import { useId, useMemo, useRef, useState, type RefObject } from 'react';
import { useModalDialog } from '../hooks/useModalDialog';
import { useLanguage, useT, useFormatCount } from '../i18n/LanguageContext';
import type { ImportJobResult } from '../types';
import type { Translations } from '../i18n/types';
import { countsWithArchiveModels } from '../lib/importCounts';
import './import.css';
const reasons: Record<string, keyof Translations> = { emptyFolder: 'impEmptyFolder', storageFull: 'errStorageFull', storageOffline: 'errStorageOffline', empty: 'impEmpty', invalid: 'impInvalid', failed: 'impReadFailed', sourceMissing: 'impSourceMissing', sourceUnreachable: 'impSourceUnreachable', unsupported: 'impUnsupported', notStarted: 'impNotStarted', cancelled: 'impReasonCancelled', targetMissing: 'impTargetMissing', moveFailed: 'impMoveFailed', protected: 'impProtected', jobFailed: 'impJobFailed', unsafe: 'impUnsafe', blocked: 'impBlocked', existing: 'impExisting', path: 'impPath', hash: 'impHash' };
function reasonText(t: ReturnType<typeof useT>, key: string) {
  return Object.prototype.hasOwnProperty.call(reasons, key) ? t(reasons[key]) as string : key;
}

export function firstImportIssue(result: ImportJobResult, t: ReturnType<typeof useT>) {
  for (const archive of result.groups.archive) {
    if (archive.state === 'pending') {
      if (archive.cancelled) return t(archive.noModels ? 'archiveStatusNoModels' : 'impPending');
      continue;
    }
    if (archive.error === 'cancelled') return t('impArchiveCancelled');
    if (archive.error) return reasonText(t, archive.error);
    if (archive.state === 'failed' && !archive.error) return t('impReadFailed');
    if (archive.deleteError) return archive.deleteError;
    const entry = archive.models.skipped[0];
    if (entry) return reasonText(t, entry.reason);
  }
  const entry = result.groups.skipped.find(r => r.reason !== 'notStarted')
    ?? result.groups.importedNotPlaced.find(r => r.reason !== 'cancelled');
  if (!entry) return undefined;
  const message = reasonText(t, entry.reason);
  return ['emptyFolder', 'sourceUnreachable'].includes(entry.reason) ? message + ' · ' + entry.path : message;
}

const tabs = ['impTabSkipped', 'impTabDuplicate', 'impTabNotPlaced', 'impTabArchive'] as const;
interface Row { path: string; reason: string; nested?: boolean; existingFileId?: string | null; existingFileName?: string | null }
interface Props { result: ImportJobResult; onClose: () => void; returnFocus?: RefObject<HTMLElement | null>; onSelectModel?: (id: string) => void;
  // Opens the "recently added" view; offered only when the job added models.
  onShowNew?: () => void }
export function ImportResultDialog({result, onClose, returnFocus, onSelectModel, onShowNew}: Props) {
  const t = useT(); const {language} = useLanguage(); const id = useId();
  const formatCount = useFormatCount();
  const issue = firstImportIssue(result, t);
  const counts = countsWithArchiveModels(result.counts, result.groups);
  const [tab, setTab] = useState(() => Math.max(0, [result.groups.skipped, result.groups.duplicate, result.groups.importedNotPlaced, result.groups.archive].findIndex(group => group.length > 0))); const [copied, setCopied] = useState(false); const [fallback, setFallback] = useState(false);
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const dialog = useModalDialog({open: true, onClose, returnFocus, initialFocus: '[data-close]'});
  const rows = useMemo(() => {
    const reason = (key: string) => reasonText(t, key);
    // Naming the catalog file explains why a file counts as a duplicate (for example a renamed copy "X(2)"); without a name the generic reason stays.
    const duplicate = (r: {path: string; kind: string; existingFileId?: string | null; existingFileName?: string | null}): Row => {
      const named = r.existingFileName && (r.kind === 'hash' || r.kind === 'path') ? t(r.kind === 'hash' ? 'impSameContentAs' : 'impAlreadyInCatalog').replace('{name}', r.existingFileName) : null;
      return {...r, reason: named ?? reason(r.kind) + (r.existingFileId ? ` · ${t('impExistingModel').replace('{name}', r.existingFileId)}` : '')};
    };
    const archive: Row[] = [];
    for (const a of result.groups.archive) {
      archive.push({path: a.path, reason: a.state === 'pending' ? t(a.noModels ? 'archiveStatusNoModels' : 'impPending') : a.error ? (a.error === 'cancelled' ? t('impArchiveCancelled') : reason(a.error)) : a.state === 'failed' ? t('impReadFailed') : t('impExtracted').replace('{path}', a.extractedTo ?? '')});
      if (a.state !== 'pending') {
        const where = a.extractedTo ?? a.path;
        if (a.companionsAssigned > 0) archive.push({path: where, reason: formatCount(t('archiveSummaryCompanionsAssigned'), a.companionsAssigned), nested: true});
        if (a.companionsIgnored > 0) archive.push({path: where, reason: formatCount(t('archiveSummaryCompanionsIgnored'), a.companionsIgnored), nested: true});
        // Ignored files are part of the backend's "other files" count and have their own row.
        const other = a.otherFilesExtracted - a.companionsIgnored;
        if (other > 0) archive.push({path: where, reason: formatCount(t('archiveSummaryOtherFiles'), other), nested: true});
        for (const r of a.models.skipped) archive.push({path: r.entryPath, reason: reason(r.reason), nested: true});
        for (const r of a.models.duplicates) archive.push({path: r.entryPath, reason: reason(r.kind), nested: true});
      }
    }
    return [result.groups.skipped.map(r => ({path: r.path, reason: reason(r.reason)})), result.groups.duplicate.map(duplicate), result.groups.importedNotPlaced.map(r => ({path: r.path, reason: reason(r.reason)})), archive] as Row[][];
  }, [result, t, formatCount]);
  const text = rows.map((group, i) => `${t(tabs[i])}\n${group.map(r => `${r.nested ? '  ' : ''}${r.path}\t${r.reason}`).join('\n')}`).join('\n\n');
  const copy = async () => {
    try { if (!navigator.clipboard?.writeText) throw new Error('clipboard unavailable'); await navigator.clipboard.writeText(text); setCopied(true); setFallback(false); }
    catch { setFallback(true); setCopied(false); }
  };
  const n = (value: number) => new Intl.NumberFormat(language).format(value);
  return <div className="import-backdrop"><div ref={dialog} className="import-result" role="dialog" aria-modal="true" aria-labelledby={`${id}-title`} tabIndex={-1}>
    <h2 id={`${id}-title`}>{t(issue && result.state === 'finished' ? 'impFinishedWithIssues' : 'impResultTitle')}</h2>
    {issue && <p className="mx-4 break-words" role="status">{displayName(issue)}</p>}
    <div className="import-counts">{([[counts.imported + counts.importedNotPlaced,'impImported'],[counts.duplicate,'impDuplicate'],[counts.skipped,'impSkipped'],[counts.importedNotPlaced,'impOfWhichNotPlaced'],[counts.archive,'impTabArchive']] as const).map(([value,key]) => <span key={key}><b>{n(value)}</b> {key === 'impTabArchive' ? formatCount(t('archiveCountNoun'), value) : t(key)}</span>)}</div>
    <div role="tablist" aria-label={t('impResultTitle')} className="import-tabs">{tabs.map((key,i) => <button key={key} ref={el => {buttons.current[i] = el;}} id={`${id}-tab-${i}`} role="tab" aria-selected={tab === i} aria-controls={`${id}-panel`} tabIndex={tab === i ? 0 : -1} onClick={() => setTab(i)} onKeyDown={event => {
      const next = event.key === 'ArrowRight' ? (i+1)%4 : event.key === 'ArrowLeft' ? (i+3)%4 : event.key === 'Home' ? 0 : event.key === 'End' ? 3 : null;
      if (next !== null) { event.preventDefault(); setTab(next); buttons.current[next]?.focus(); }
    }}>{i === 3 ? formatCount(t('archiveCountNoun'), result.groups.archive.length) : t(key)} <span>{n(i === 3 ? result.groups.archive.length : rows[i].length)}</span></button>)}</div>
    <div className="import-table-scroll" role="tabpanel" id={`${id}-panel`} aria-labelledby={`${id}-tab-${tab}`} tabIndex={0}><table><thead><tr><th>{t('impFile')}</th><th>{t('impReason')}</th></tr></thead><tbody>{rows[tab].map((row,i) => <tr key={i} className={row.nested ? 'import-nested' : undefined}><td className="font-code">{row.nested && '↳ '}{displayName(row.path)}</td><td>{displayName(row.reason)}{row.existingFileId && onSelectModel && <button aria-label={t('impExistingModel').replace('{name}', row.existingFileName ?? row.existingFileId)} onClick={() => {onClose(); onSelectModel(row.existingFileId!);}}>{row.existingFileName ? t('impShowExisting') : t('impExistingModel').replace('{name}', row.existingFileId)}</button>}</td></tr>)}</tbody></table></div>
    {fallback && <label>{t('impCopyFallback')}<textarea className="font-code" readOnly value={text} onFocus={e => e.currentTarget.select()} aria-label={t('impCopyFallback')} /></label>}
    <footer>{onShowNew && counts.imported + counts.importedNotPlaced > 0 && <button onClick={() => {onClose(); onShowNew();}}>{t('importShowNew')}</button>}<button onClick={() => void copy()}>{t('impCopy')}</button><span role="status">{copied ? t('impCopied') : ''}</span><button data-close onClick={onClose}>{t('impClose')}</button></footer>
  </div></div>;
}
