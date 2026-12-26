import { useEffect, useRef, useState } from 'react';
import { useCanEditMetadata } from '../lib/webSession';
import { useImportLock } from '../hooks/ImportLockContext';
import { useT } from '../i18n/LanguageContext';
import { ContextMenuFrame } from './ContextMenu';
import { WebFileActions } from './WebFileActions';
import { LicenseEditor } from './LicenseEditor';
import { CreatorEditor } from './CreatorEditor';
import { toAppError, type AppError } from '../lib/errors';
import { useFormatError } from '../diagnostics/useFormatError';

interface Props {
  x: number;
  y: number;
  /** Living members of the bundle: the number the entries name. */
  count: number;
  allPrinted: boolean;
  allFavorite: boolean;
  /** Variants are alternatives, so the entry does not queue them all: it opens the question which one. */
  queueChoice: boolean;
  /** Trashing needs the right to manage files, which the web version may lack. */
  canDelete: boolean;
  onClose: () => void;
  onEdit: () => void;
  onTogglePrinted: () => void;
  onQueueAll: () => void;
  onToggleFavorite: () => void;
  onDissolve: () => void;
  /** Desktop: opens all living members together in the slicer. Omitted in the container and the web version. */
  onOpenInSlicer?: () => void;
  onDelete: () => void;
  /** Desktop: opens the "Move to ..." dialog for the living members. Omitted when the caller cannot move files. */
  onMove?: () => void;
  /** Web: the living members, moved through the file operations dialog. */
  moveFileIds?: string[];
  /**
   * "Add to collection", "Set license" and "Set creator". They act on the models the move acts on: the living
   * members, or the whole selection when the card is part of one (`selectionCount`).
   */
  organize?: {
    collections: { id: string; name: string }[];
    onCollection: (collectionId: string) => Promise<void>;
    onLicense: (license: string | null) => Promise<void>;
    onCreator: (creator: string | null) => Promise<void>;
  };
  /** Set when the card is part of a larger selection: move, collection and license then cover all of it. */
  selectionCount?: number;
  name?: string;
  /** F6 on an open bundle card: runs the move entry right away. */
  autoMove?: boolean;
}

const ITEM = 'block w-full text-left px-3 py-2 text-[length:var(--font-size-title)] text-[var(--ink)] cursor-pointer hover:bg-[var(--panel-2)] disabled:opacity-50';

/** Menu of a bundle card: every action works on all living members, and the text says how many. */
export function BundleContextMenu({ x, y, count, allPrinted, allFavorite, queueChoice, canDelete, onClose, onEdit, onTogglePrinted, onQueueAll, onToggleFavorite, onDissolve, onOpenInSlicer, onDelete, onMove, moveFileIds, organize, selectionCount, name, autoMove }: Props) {
  const t = useT();
  const groupRef = useRef<HTMLDivElement>(null);
  useEffect(() => { if (autoMove) groupRef.current?.querySelector<HTMLButtonElement>('[aria-keyshortcuts="F6"]')?.click(); }, []);
  const canEdit = useCanEditMetadata();
  const formatError = useFormatError();
  const [view, setView] = useState<'menu' | 'collection' | 'license' | 'creator'>('menu');
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<AppError | null>(null);
  useEffect(() => { if (view !== 'menu') groupRef.current?.querySelector<HTMLElement>('button:not(:disabled)')?.focus(); }, [view]);
  const run = async (action: () => Promise<void>) => {
    if (busy) return;
    setBusy(true); setFailure(null);
    try { await action(); onClose(); }
    catch (error) { setFailure(toAppError(error)); }
    finally { setBusy(false); }
  };
  const { lockProps } = useImportLock();
  if (!canEdit) return null;
  const entry = (label: string, action: () => void, extra: { critical?: boolean; locked?: boolean } = {}) => (
    <button key={label} {...(extra.locked ? lockProps : {})} className={extra.critical ? ITEM.replace('text-[var(--ink)]', 'text-[var(--crit)]') : ITEM}
      onClick={() => { action(); onClose(); }}>{label}</button>
  );
  const named = (key: 'bundleMarkAllPrinted' | 'bundleMarkAllNotPrinted' | 'bundleQueueAll' | 'bundleFavoriteAll' | 'bundleUnfavoriteAll') =>
    t(key).replace('{count}', String(count));
  return (
    <ContextMenuFrame x={x} y={y} onClose={onClose}>
      <div role="group" ref={groupRef} aria-label={t('bundleMenuLabel')}>
        {view !== 'menu' && organize ? (
          <div className="px-3 py-2 max-w-[320px]">
            <button className={ITEM} disabled={busy} onClick={() => { setView('menu'); setFailure(null); }}>{t('cancel')}</button>
            {view === 'collection' && organize.collections.map(collection => (
              <button key={collection.id} className={ITEM} disabled={busy} onClick={() => void run(() => organize.onCollection(collection.id))}>{collection.name}</button>
            ))}
            {view === 'license' && <LicenseEditor value={null} bulk onSave={async license => { await organize.onLicense(license); onClose(); }} />}
            {view === 'creator' && <CreatorEditor value={null} bulk onSave={async creator => { await organize.onCreator(creator); onClose(); }} />}
            {failure && <div role="alert" className="py-2 font-medium text-compact-meta text-[var(--accent)] break-words">{formatError(failure)}</div>}
          </div>
        ) : <>
        {selectionCount !== undefined && <div className="px-3 py-1.5 text-compact-meta text-[var(--ink-3)]">{t('bundleMenuSelectionNote').replace('{count}', String(selectionCount))}</div>}
        {entry(t('bundleEdit'), onEdit)}
        {entry(named(allPrinted ? 'bundleMarkAllNotPrinted' : 'bundleMarkAllPrinted'), onTogglePrinted)}
        {entry(queueChoice ? t('bundleQueueOpen') : named('bundleQueueAll'), onQueueAll)}
        {entry(named(allFavorite ? 'bundleUnfavoriteAll' : 'bundleFavoriteAll'), onToggleFavorite)}
        {onOpenInSlicer && entry(t('viewerOpenSlicer'), onOpenInSlicer)}
        {moveFileIds ? <WebFileActions fileIds={moveFileIds} name={name} onDone={onClose} menuAction="move" menuLabel={t('moveContextLabel')} menuClassName={ITEM} menuShortcut="F6" />
          : onMove && entry(t('moveContextLabel'), onMove, { locked: true })}
        {organize && organize.collections.length > 0 && <button className={ITEM} onClick={() => setView('collection')}>{t('addToCollectionLabel')}</button>}
        {organize && <button className={ITEM} onClick={() => setView('license')}>{t('licenseSet')}</button>}
        {organize && <button className={ITEM} onClick={() => setView('creator')}>{t('creatorSet')}</button>}
        <div className="border-t border-[var(--line)]" />
        {entry(t('bundleDissolve'), onDissolve)}
        {canDelete && entry(t('bundleDeleteEntry'), onDelete, { critical: true, locked: true })}
        </>}
      </div>
    </ContextMenuFrame>
  );
}
