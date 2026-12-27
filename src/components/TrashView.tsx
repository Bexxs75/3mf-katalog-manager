import { moveReasonText } from './MoveToast';
import { WebFileActions } from './WebFileActions';
import { isReadOnly } from '../lib/readOnly';
import { useImportLock } from '../hooks/ImportLockContext';
import { ModelGrid } from './ModelGrid';
import { ModelList } from './ModelList';
import { DetailPanel } from './DetailPanel';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import { useEffect, useMemo, useRef, useState } from 'react';
import { displayName } from '../lib/displayName';
import { BundleCardsContext } from '../hooks/BundleCardsContext';
import { indexBundles } from '../lib/bundles';
import type { Bundle, ModelFile, ViewMode } from '../types';
import type { DisplayPreference } from '../hooks/useDisplayPreference';
import { toAppError, type AppError } from '../lib/errors';
import { ErrorText } from '../diagnostics/ErrorText';

interface TrashViewProps {
  trashModels: ModelFile[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  view: ViewMode;
  confirmEmptyTrash: boolean;
  onConfirmEmptyTrashChange: (value: boolean) => void;
  onEmptyTrash: () => void;
  /** A rejected promise is shown in the trash view (a single restore that cannot be carried out). */
  onRestore: (id: string) => void | Promise<void>;
  /** Desktop: brings every model in the trash back in one go. */
  onRestoreAll?: () => Promise<{ failed?: { id: string; reason?: string }[] } | undefined | void>;
  onDeletePermanently: (id: string) => void;
  displayPreference: DisplayPreference;
  /** Bundles of the catalog: a file in the trash stays a member and says which bundle it was part of. */
  bundles?: Bundle[];
}

export function TrashView({
  trashModels,
  selectedId,
  onSelect,
  view,
  confirmEmptyTrash,
  onConfirmEmptyTrashChange,
  onEmptyTrash,
  onRestore,
  onRestoreAll,
  onDeletePermanently,
  displayPreference,
  bundles,
}: TrashViewProps) {
  const { lockProps } = useImportLock();
  const t = useT();
  const formatCount = useFormatCount();
  // Entries the last "Restore all" left in the trash, bound to the trash incarnation (id + deletedAt):
  // an entry that leaves the trash (restored, removed) or is trashed again drops its notice for good.
  const [failures, setFailures] = useState<{ id: string; reason?: string; deletedAt: string | null }[]>([]);
  const stuck = failures.flatMap(failure => {
    const model = trashModels.find(candidate => candidate.id === failure.id && candidate.deletedAt === failure.deletedAt);
    return model ? [{ ...failure, model }] : [];
  });
  useEffect(() => {
    if (stuck.length !== failures.length) setFailures(stuck.map(({ id, reason, deletedAt }) => ({ id, reason, deletedAt })));
  }, [trashModels, failures]); // eslint-disable-line react-hooks/exhaustive-deps
  // The answer of a single "Restore" that was refused (e.g. the file is gone from the trash folder). The
  // global handler deliberately ignores expected errors, so without this nothing would be shown.
  const [restoreError, setRestoreError] = useState<{ id: string; error: AppError } | null>(null);
  useEffect(() => { setRestoreError(null); }, [selectedId]);
  const restoreSelected = (id: string) => {
    setRestoreError(null);
    void Promise.resolve(onRestore(id)).catch(error => setRestoreError({ id, error: toAppError(error) }));
  };
  const trashRef = useRef(trashModels);
  trashRef.current = trashModels;
  const restoreAll = onRestoreAll && (() => {
    const deletedAtBefore = new Map(trashRef.current.map(model => [model.id, model.deletedAt]));
    void Promise.resolve(onRestoreAll()).then(outcome => {
      if (!outcome) return; // the run was skipped (another one is busy): keep what is shown
      for (const reason of new Set(outcome.failed?.map(f => f.reason))) {
        if (reason) console.warn('Restore failed:', reason);
      }
      setFailures((outcome.failed ?? []).map(failure => ({ ...failure, deletedAt: deletedAtBefore.get(failure.id) ?? null })));
    });
  });
  // The trash doesn't support folder grouping (deleted files no longer
  // "belong" to an active folder context) - falls back to the respective
  // flat display if the shared toggle is set to a grouped option
  // while the trash view is shown.
  const effectiveIsGrid = view === 'grid' || view === 'groupedGrid';
  // Files of a bundle stay single cards here (so each can be restored or deleted on its own) and are marked.
  const bundleCards = useMemo(() => ({ bundles: bundles ?? [], collapse: false, trash: true }), [bundles]);
  const selectedModel = trashModels.find((m) => m.id === selectedId) ?? null;
  const selectedBundle = useMemo(() => {
    if (!selectedModel || !bundles) return null;
    const bundle = indexBundles(bundles).get(selectedModel.id);
    if (!bundle) return null;
    return { name: bundle.name, kind: bundle.kind, label: bundle.members.find(member => member.fileId === selectedModel.id)?.label ?? null };
  }, [bundles, selectedModel]);
  return (
    <BundleCardsContext.Provider value={bundleCards}>
    <div className="flex flex-1 min-h-0">
      <main className="flex-1 min-w-0 flex flex-col">
        <div className="flex-none flex items-center justify-between px-4 py-3 border-b border-[var(--line)]">
          <h1 className="text-title font-semibold">{t('trashHeading')}</h1>
          {import.meta.env.VITE_TARGET === 'web' ? <WebFileActions empty /> : confirmEmptyTrash ? (
            <div className="flex items-center gap-2">
              <span className="text-small font-medium text-[var(--ink)]">
                {t('emptyTrashConfirmQuestion')}
              </span>
              <>{!isReadOnly() && <button
                onClick={() => onConfirmEmptyTrashChange(false)}
                className="h-8 px-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small font-semibold cursor-pointer hover:border-[var(--accent)] hover:text-[var(--accent)]"
              >
                {t('cancel')}
              </button>}</>
              <>{!isReadOnly() && <button {...lockProps}
                onClick={onEmptyTrash}
                className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] h-8 px-3 rounded-[3px] border border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-semibold cursor-pointer"
              >
                {t('emptyTrashButton')}
              </button>}</>
            </div>
          ) : (
            <>{!isReadOnly() && <div className="flex items-center gap-2">
              {onRestoreAll && <button
                onClick={restoreAll}
                disabled={trashModels.length === 0} {...lockProps}
                className="h-8 px-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small font-semibold cursor-pointer disabled:opacity-50 hover:border-[var(--accent)] hover:text-[var(--accent)]"
              >
                {t('trashRestoreAll')}
              </button>}
              <button
              onClick={() => onConfirmEmptyTrashChange(true)}
              disabled={trashModels.length === 0} {...lockProps}
              className="h-8 px-3 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small font-semibold cursor-pointer disabled:opacity-50 hover:border-[var(--accent)] hover:text-[var(--accent)]"
            >
              {t('emptyTrashButton')}
            </button></div>}</>
          )}
        </div>
        <div className="flex-1 overflow-y-auto overscroll-contain p-4">
          {restoreError && trashModels.some(model => model.id === restoreError.id) && <div role="alert"
            className="mb-4 rounded-[3px] border border-[var(--line)] px-3 py-3 text-small text-[var(--ink)]">
            <p className="break-words"><ErrorText error={restoreError.error} /></p>
          </div>}
          {stuck.length > 0 && <div role="region" aria-live="polite" aria-label={formatCount(t('trashRestoreFailedTitle'), stuck.length)}
            className="mb-4 max-h-48 overflow-y-auto overscroll-contain rounded-[3px] border border-[var(--line)] px-3 py-3 text-small text-[var(--ink)]">
            <p className="font-semibold">{formatCount(t('trashRestoreFailedTitle'), stuck.length)}</p>
            <ul className="mt-1 space-y-1">
              {stuck.map(({ id, reason, model }) => <li key={id}>
                <span className="break-words">{displayName(model.name)} – {moveReasonText(t, reason, true)}</span>
              </li>)}
            </ul>
            {/* Said once: the way out is the same for every entry without its file. */}
            {stuck.some(({ reason }) => reason === 'source_missing') && <p className="mt-2 text-[var(--ink-3)]">{t('trashSourceMissingWay')}</p>}
          </div>}
          {trashModels.length === 0 ? (
            <p className="font-medium tabular-nums text-small text-[var(--ink-3)]">{t('trashEmptyState')}</p>
          ) : effectiveIsGrid ? (
            <ModelGrid
              models={trashModels}
              selectedId={selectedId}
              onSelect={onSelect}
              onOpenDetail={() => {}}
              onToggleFavorite={() => {}}
              selectedForBulk={new Set()}
              onToggleBulkSelect={() => {}}
              displayPreference={displayPreference}
              readOnly
            />
          ) : (
            <ModelList
              models={trashModels}
              selectedId={selectedId}
              onSelect={onSelect}
              onOpenDetail={() => {}}
              selectedForBulk={new Set()}
              onToggleBulkSelect={() => {}}
              readOnly
            />
          )}
        </div>
      </main>
      <DetailPanel
        allTags={[]}
        model={selectedModel}
        trashMode
        trashBundle={selectedBundle}
        onRestore={() => selectedId && restoreSelected(selectedId)}
        onDeletePermanently={() => selectedId && onDeletePermanently(selectedId)}
        onAddTag={() => {}}
        onRemoveTag={() => {}}
        onDelete={() => {}}
        onTogglePrintStatus={() => {}}
        onToggleFavorite={() => {}}
        onToggleQueue={() => {}}
        onUploadImage={() => {}}
        onSnapshotCaptured={() => {}}
        onSetSourceUrl={() => {}}
        onOpenInSlicer={() => {}}
        slicerError={null}
      />
    </div>
    </BundleCardsContext.Provider>
  );
}
