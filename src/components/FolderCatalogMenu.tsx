import { noteRemovalBackup } from '../lib/removalBackup';
import { Select } from './Select';
import { canManageFiles, useCanManageFiles } from '../lib/webSession';
import { fileOp } from '../lib/fileOps';
import { fileOpsError } from '../lib/fileOpsErrors';
import { isFolderSelfOrDescendant } from '../lib/folderTree';
import * as foldersApi from '../lib/api/folders';
import type { Folder } from '../types';
import { isReadOnly } from '../lib/readOnly';
import { displayName } from '../lib/displayName';
import { useImportLock } from '../hooks/ImportLockContext';
import { useEffect, useRef, useState, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { invoke } from '../lib/transport';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import { toAppError, type AppError } from '../lib/errors';
import { ErrorText } from '../diagnostics/ErrorText';
import { CatalogActionDialog, catalogActionBase, catalogActionButton } from './CatalogActionDialog';
import { FolderTrashDialog } from './FolderTrashDialog';
import { BulkDeleteTick, HighlightedCount, useBulkDeleteTick } from './BulkDeleteSafeguard';
import type { FolderTrashResult } from '../types';

type MenuProps = { folderId: string; name: string; x: number; y: number; onClose: () => void; onRemoved: (fileIds?: string[]) => void; onTrashed?: (result: FolderTrashResult) => void; onRename?: () => void; returnFocus: RefObject<HTMLElement | null>; folders?: Folder[] };
export function FolderCatalogMenu(props: MenuProps) {
  return isReadOnly() ? <WebFolderCatalogMenu {...props} /> : <DesktopFolderCatalogMenu {...props} />;
}
interface Summary { name: string; subfolderCount: number; modelCount: number }
function DesktopFolderCatalogMenu({ folderId, name, x, y, onClose, onRemoved, onTrashed, onRename, returnFocus }: MenuProps) {
  const { lockProps } = useImportLock();
  const t = useT();
  const formatCount = useFormatCount();
  const [dialog, setDialog] = useState(false);
  const [trashDialog, setTrashDialog] = useState(false);
  const [summary, setSummary] = useState<Summary | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);
  const menu = useRef<HTMLDivElement>(null);
  // Removing from the catalog is final; from 20 models on it needs the extra tick (issue #100).
  const removeTick = useBulkDeleteTick(summary?.modelCount ?? 0, dialog);
  const closeRef = useRef(onClose); closeRef.current = onClose;
  useEffect(() => {
    if (dialog || trashDialog) return;
    menu.current?.querySelector('button')?.focus();
    const outside = (e: MouseEvent) => { if (!menu.current?.contains(e.target as Node)) closeRef.current(); };
    const escape = (e: KeyboardEvent) => {
      if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); closeRef.current(); returnFocus.current?.focus(); }
    };
    document.addEventListener('mousedown', outside);
    document.addEventListener('keydown', escape);
    return () => { document.removeEventListener('mousedown', outside); document.removeEventListener('keydown', escape); };
  }, [dialog, trashDialog, returnFocus]);
  useEffect(() => {
    if (!dialog) return;
    let cancelled = false;
    invoke<Summary>('folder_removal_summary', { folderId }).then((value) => {
      if (!cancelled) setSummary(value);
    }).catch((e) => { if (!cancelled) setError(toAppError(e)); });
    return () => { cancelled = true; };
  }, [dialog, folderId]);
  if (isReadOnly()) return null;
  if (trashDialog) return <FolderTrashDialog folderId={folderId} name={name} onClose={onClose} onTrashed={onTrashed ?? (() => {})} returnFocus={returnFocus} />;
  if (!dialog) return createPortal(
    <div ref={menu} role="menu" className="fixed z-50 min-w-[200px] overflow-hidden rounded-[4px] border border-[var(--line-strong)] bg-[var(--panel)] shadow-lg"
      style={{ left: Math.max(0, Math.min(x, window.innerWidth - 260)), top: Math.max(0, Math.min(y, window.innerHeight - 50)) }}>
      <button {...lockProps} role="menuitem" aria-keyshortcuts="F2" className="flex w-full items-center justify-between gap-6 text-left px-3 py-2 text-[length:var(--font-size-title)] text-[var(--ink)] cursor-pointer hover:bg-[var(--panel-2)] focus-visible:bg-[var(--panel-2)] outline-none disabled:cursor-not-allowed disabled:opacity-50" onClick={onRename}>
        {t('renameFolder')}<span aria-hidden="true" className="text-caption text-[var(--ink-3)]">F2</span>
      </button>
      <button {...lockProps} role="menuitem" className="w-full text-left px-3 py-2 text-[length:var(--font-size-title)] text-[var(--ink)] cursor-pointer hover:bg-[var(--panel-2)] focus-visible:bg-[var(--panel-2)] outline-none" onClick={() => setDialog(true)}>{t('removeCatalog')}</button>
      <button {...lockProps} role="menuitem" className="w-full text-left px-3 py-2 text-[length:var(--font-size-title)] font-semibold text-red-400 cursor-pointer hover:bg-[var(--panel-2)] focus-visible:bg-[var(--panel-2)] outline-none disabled:cursor-not-allowed disabled:opacity-50" onClick={() => setTrashDialog(true)}>{t('trashFolder')}</button>
    </div>, document.body,
  );
  return <CatalogActionDialog title={t('removeFolderQuestion').replace('{name}', displayName(summary?.name ?? name))} onClose={() => { if (!busy) onClose(); }} returnFocus={returnFocus}>
    {summary && <ul className="list-disc pl-5 space-y-1">
      <li>{formatCount(t('removeFolderList'), summary.subfolderCount).replace('{name}', displayName(summary.name))}</li>
      <li data-testid="folder-remove-models"><HighlightedCount sentence={formatCount(t('removeFolderModels'), summary.modelCount)} count={summary.modelCount} /></li>
    </ul>}
    <p className="font-semibold">{t('removeModelHint')}</p>
    <p>{t('removeFolderReimport')}</p>
    {summary && <BulkDeleteTick count={summary.modelCount} ticked={removeTick.ticked} onChange={removeTick.setTicked} disabled={busy} label="removeCatalogTickLabel" />}
    {error && <div role="alert"><ErrorText error={error} /></div>}
    <div className="flex gap-2 justify-end">
      <button data-initial-focus className={catalogActionButton} disabled={busy} onClick={onClose}>{t('cancel')}</button>
      <button className={`${catalogActionBase} hover:bg-[var(--panel-2)] hover:text-[var(--ink)] border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]`} disabled={busy || !summary || removeTick.blocked} {...lockProps} onClick={async () => {
        if (removeTick.blocked) return;
        setBusy(true); setError(null);
        try { const answer = await invoke<{ fileIds?: string[] }>('remove_folder_from_catalog', { folderId }); noteRemovalBackup(answer); onRemoved(answer?.fileIds); onClose(); }
        catch (e) { setError(toAppError(e)); setBusy(false); }
      }}>{t('removeCatalog')}</button>
    </div>
  </CatalogActionDialog>;
}

function WebFolderCatalogMenu({ folderId, name, x, y, onClose, onRemoved, onTrashed, returnFocus, folders = [] }: MenuProps) {
  const canManage = useCanManageFiles();
  const { jobActive } = useImportLock();
  const t = useT();
  const formatCount = useFormatCount();
  const [action, setAction] = useState<'create' | 'rename' | 'move' | 'remove' | null>(null);
  const [trashDialog, setTrashDialog] = useState(false);
  const [draft, setDraft] = useState(name);
  const [target, setTarget] = useState('');
  const [summary, setSummary] = useState<Summary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [password, setPassword] = useState('');
  const removeTick = useBulkDeleteTick(summary?.modelCount ?? 0, action);
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (action || trashDialog || !canManage) return;
    menu.current?.querySelector('button')?.focus();
    const outside = (e: MouseEvent) => { if (!menu.current?.contains(e.target as Node)) onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape' || e.key === 'Tab') { onClose(); returnFocus.current?.focus(); } };
    document.addEventListener('mousedown', outside); document.addEventListener('keydown', key);
    return () => { document.removeEventListener('mousedown', outside); document.removeEventListener('keydown', key); };
  }, [action, trashDialog, canManage, onClose, returnFocus]);
  useEffect(() => {
    if (action !== 'remove' || !canManageFiles()) return;
    let cancelled = false;
    invoke<Summary>('folder_removal_summary', { folderId }).then(value => {
      if (!cancelled) setSummary(value);
    }).catch(reason => { if (!cancelled) setError(fileOpsError(reason).message); });
    return () => { cancelled = true; };
  }, [action, folderId]);
  if (!canManage) return null;
  const titles = { create: t('folderOpCreate'), rename: t('folderOpRename'), move: t('folderOpMove'), remove: t('removeCatalog') };
  if (trashDialog) return <FolderTrashDialog folderId={folderId} name={name} onClose={onClose} onTrashed={onTrashed ?? (() => {})} returnFocus={returnFocus} />;
  if (!action) return createPortal(<div ref={menu} role="menu" className="fixed z-50 rounded border bg-[var(--panel)] p-2 shadow-lg" style={{ left: Math.max(0, Math.min(x, window.innerWidth - 260)), top: Math.max(0, Math.min(y, window.innerHeight - 200)) }}>
    {(['create', 'rename', 'move', 'remove'] as const).map(item => <button key={item} role="menuitem" disabled={jobActive} className="block w-full p-2 text-left hover:bg-[var(--panel-2)]" onClick={() => { setDraft(item === 'create' ? '' : name); setAction(item); setPassword(''); }}>{titles[item]}</button>)}
    <button role="menuitem" disabled={jobActive} className="block w-full p-2 text-left font-semibold text-red-400 hover:bg-[var(--panel-2)]" onClick={() => setTrashDialog(true)}>{t('trashFolder')}</button>
  </div>, document.body);
  const parentId = folders.find(folder => folder.id === folderId)?.parentId;
  const targets = folders.filter(folder => folder.id !== parentId && !isFolderSelfOrDescendant(folder.id, folderId, folders));
  // The server asks for the password as soon as the folder holds catalog entries.
  const needsPassword = action === 'remove' && !!summary && summary.modelCount > 0;
  const submit = async () => {
    if (busy || jobActive || !canManageFiles()) return;
    if (action === 'remove' && (!summary || removeTick.blocked)) return;
    if (needsPassword && !password) return;
    if (action === 'move' && !targets.some(folder => folder.id === target)) return;
    setBusy(true); setError(null);
    try {
      if (action === 'create') await foldersApi.createFolder(folderId, draft);
      if (action === 'rename') await foldersApi.renameFolder(folderId, draft);
      if (action === 'move') await foldersApi.moveFolder(folderId, target);
      if (action === 'remove') { const secret = password; setPassword(''); const answer = await fileOp<{ fileIds?: string[] }>('remove_folder_from_catalog', { folderId, ...(needsPassword ? { password: secret } : {}) }); onRemoved(answer?.fileIds); }
      onClose();
    } catch (reason) { setError(toAppError(reason).message); }
    finally { setBusy(false); }
  };
  return <CatalogActionDialog title={titles[action]} returnFocus={returnFocus} onClose={() => { if (!busy) onClose(); }}>
    <p>{displayName(name)}</p>
    {(action === 'create' || action === 'rename') && <label>{t('folderOpName')}<input data-initial-focus spellCheck={false} autoCorrect="off" autoCapitalize="off" value={draft} disabled={busy} onChange={event => setDraft(event.target.value)} className="block w-full border p-2 bg-[var(--panel)]" /></label>}
    {action === 'move' && <label>{t('webFileTarget')}<Select data-initial-focus value={target} disabled={busy} onValueChange={value => setTarget(value)} className="block w-full border p-2 bg-[var(--panel)]"><option value="">—</option>{targets.map(folder => <option key={folder.id} value={folder.id}>{displayName(folder.name)}</option>)}</Select></label>}
    {(action === 'move' || action === 'rename') && <p>{t('folderOpContents')}</p>}
    {action === 'remove' && <>
      {summary ? <ul><li>{formatCount(t('removeFolderList'), summary.subfolderCount).replace('{name}', displayName(summary.name))}</li><li data-testid="folder-remove-models"><HighlightedCount sentence={formatCount(t('removeFolderModels'), summary.modelCount)} count={summary.modelCount} /></li></ul> : <p>{t('folderOpLoading')}</p>}
      <p className="font-semibold">{t('webRemoveFolderHint')}</p><p>{t('removeFolderReimport')}</p>
      {summary && <BulkDeleteTick count={summary.modelCount} ticked={removeTick.ticked} onChange={removeTick.setTicked} disabled={busy} label="removeCatalogTickLabelFinal" />}
      {needsPassword && <div><p>{t('removeFolderPasswordHint')}</p><label className="block">{t('webFilePassword')}<input type="password" autoComplete="new-password" data-1p-ignore data-lpignore="true" value={password} disabled={busy} onChange={event => setPassword(event.target.value)} className="block w-full border p-2 bg-[var(--panel)]" /></label></div>}
    </>}
    {error && <p role="alert">{error}</p>}
    <div className="flex justify-end gap-2"><button className={catalogActionButton} disabled={busy} onClick={onClose}>{t('cancel')}</button><button className={catalogActionButton} disabled={busy || jobActive || (action === 'remove' && (!summary || removeTick.blocked)) || (needsPassword && !password) || (action === 'move' && !target) || ((action === 'create' || action === 'rename') && !draft.trim())} onClick={() => void submit()}>{t('folderOpConfirm')}</button></div>
  </CatalogActionDialog>;
}
