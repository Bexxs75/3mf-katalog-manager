import { useEffect, useId, useState, type FormEvent, type ReactNode } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { pickFolderPath } from '../../lib/api/importExport';
import { planSplitSave, type PartFormat, type SavePlan } from '../../lib/api/splitter';
import { toAppError } from '../../lib/errors';
import { ErrorText } from '../../diagnostics/ErrorText';
import { catalogActionBase, catalogActionButton, CatalogActionDialog } from '../CatalogActionDialog';
import { Icon } from '../Icon';
import { useStorageSlow } from '../StorageSlowNotice';

const primaryButton = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)] hover:brightness-110`;
const field = 'w-full h-8 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small';
/** Names shown before the list says "and n more". */
const LISTED = 4;
/** Typing pauses this long before the names are checked again. */
export const PLAN_DELAY_MS = 200;

/** Collision list for the message: at most `limit` names, then "and n more" (so nine names never make the dialog taller than the window). */
export function shortenTaken(taken: string[], limit: number, more: (n: number) => string): string {
  if (taken.length <= limit) return taken.join(', ');
  return `${taken.slice(0, limit).join(', ')} ${more(taken.length - limit)}`;
}

export interface SaveChoice {
  name: string;
  folder: string;
  /** Catalog only: group the original and the parts as a bundle. */
  linkOriginal: boolean;
  bundleName: string;
}

interface Props {
  target: 'catalog' | 'export';
  sessionId: string;
  indices: number[];
  format: PartFormat;
  originalName?: string;
  /** Pre-filled file name, for example `Vase-geteilt`. */
  defaultName: string;
  /** Pre-filled name of a new bundle: the original's name. */
  defaultBundleName: string;
  defaultLink: boolean;
  busy: boolean;
  error: ReactNode;
  onCancel: () => void;
  onConfirm: (choice: SaveChoice) => void;
  /** Set when the parts have no connectors yet but could take them: the dialog asks first and leads there. */
  onSetConnectors?: () => void;
  /** What each chosen part is (one per index, e.g. "Colour 3 (red)"): it becomes part of the file names. */
  labels?: string[];
}

/**
 * "Save as new file": the parts are always written as new files. The dialog names them, shows the
 * folder (the original's by default), says plainly that the original stays as it is, and refuses a
 * name that exists (offering a free one) before anything is written. For the catalog it also says
 * that the original and the parts become a bundle, which can be switched off or named.
 */
export function SplitSaveDialog({ target, sessionId, indices, format, originalName, defaultName, defaultBundleName, defaultLink, busy, error, onCancel, onConfirm, onSetConnectors, labels }: Props) {
  const t = useT();
  const id = useId();
  const [name, setName] = useState(defaultName);
  const [folder, setFolder] = useState<string | null>(null);
  const [link, setLink] = useState(defaultLink);
  const [bundleName, setBundleName] = useState(defaultBundleName);
  const [plan, setPlan] = useState<SavePlan | null>(null);
  const [failedFolder, setFailedFolder] = useState<string>();
  const [planError, setPlanError] = useState<ReactNode>(null);
  const [checking, setChecking] = useState(true);
  const catalog = target === 'catalog';
  // A slow drive must not hold the window: the save goes on and its result still arrives.
  const slow = useStorageSlow();
  const locked = busy && !slow;
  const indexKey = indices.join(',');

  useEffect(() => {
    let live = true;
    setChecking(true);
    const timer = setTimeout(() => {
      (labels?.length ? planSplitSave(sessionId, indices, format, name.trim(), folder, labels) : planSplitSave(sessionId, indices, format, name.trim(), folder)).then(next => {
        if (!live) return;
        setPlan(next); setPlanError(null); setChecking(false);
      }, reason => {
        if (!live) return;
        const failure = toAppError(reason);
        setFailedFolder(failure.params?.[failure.params.length - 1]);
        setPlan(null); setPlanError(<ErrorText error={failure} />); setChecking(false);
      });
    }, PLAN_DELAY_MS);
    return () => { live = false; clearTimeout(timer); };
    // indices are compared by value.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId, indexKey, format, name, folder]);

  const pick = () => {
    void pickFolderPath().then(path => { if (path) setFolder(path); }, reason => setPlanError(<ErrorText error={toAppError(reason)} />));
  };

  const atOriginal = !plan || plan.folder === plan.defaultFolder;
  const taken = plan?.taken ?? [];
  const ready = !!plan && !checking && !taken.length && !!name.trim() && !busy;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!ready || !plan) return;
    onConfirm({ name: name.trim(), folder: plan.folder, linkOriginal: catalog && link, bundleName: bundleName.trim() });
  };
  const original = plan?.originalFile ?? (checking ? '…' : originalName ?? defaultBundleName);

  const footer = (
  <div className="flex flex-wrap justify-end gap-2 pt-1">
    <button type="button" className={catalogActionButton} disabled={locked} onClick={onCancel}>{t(busy ? 'diskSyncClose' : 'splitCancel')}</button>
    <button type="submit" form={`${id}-form`} className={`${primaryButton} inline-flex items-center gap-1.5`} disabled={!ready}>{catalog && <Icon name="save-parts" size={18} mono />}{t(onSetConnectors ? 'splitSaveAnyway' : catalog ? 'splitSaveConfirmCatalog' : 'splitSaveConfirmExport')}</button>
  </div>
  );

  return (
    <CatalogActionDialog title={t(catalog ? 'splitSaveTitleCatalog' : 'splitSaveTitleExport')} busy={locked} onClose={onCancel} footer={footer}>
      <form id={`${id}-form`} className="space-y-4" onSubmit={submit} aria-describedby={`${id}-explain`}>
        {onSetConnectors && <div role="note" aria-labelledby={`${id}-conn`} className="space-y-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel-2)] px-3 py-2 text-small">
          <p id={`${id}-conn`} className="m-0 font-semibold">{t('splitSaveNoConnectors')}</p>
          <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitSaveNoConnectorsHint')}</p>
          <button type="button" className={`${catalogActionButton} inline-flex items-center gap-1.5`} disabled={busy} onClick={onSetConnectors}>
            <Icon name="split-connectors" size={16} />{t('splitSaveSetConnectors')}</button>
        </div>}
        <p id={`${id}-explain`} className="m-0 text-small">{t(catalog ? 'splitSaveExplainCatalog' : 'splitSaveExplainExport').replace('{0}', original)}</p>

        <div>
          <label htmlFor={`${id}-name`} className="block text-small font-semibold mb-1">{t('splitSaveFileName')}</label>
          <input id={`${id}-name`} data-initial-focus type="text" spellCheck={false} autoCorrect="off" autoCapitalize="off" value={name} maxLength={120} onChange={e => setName(e.target.value)}
            aria-describedby={`${id}-name-hint`} aria-invalid={taken.length > 0 || undefined} className={field} />
          <p id={`${id}-name-hint`} className="m-0 mt-1 text-caption text-[var(--ink-2)]">{t(labels?.length ? 'splitResultNamesColorHint' : 'splitSaveFileNameHint')}</p>
        </div>

        <div>
          <p className="m-0 mb-1 text-small font-semibold">{t('splitSaveFolder')}</p>
          <p className="m-0 text-small break-all" data-testid="split-save-folder">{plan?.folder ?? (checking ? '…' : folder ?? failedFolder ?? '…')}</p>
          {atOriginal && <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitSaveFolderOriginal')}</p>}
          <div className="mt-2 flex flex-wrap gap-2">
            <button type="button" className={catalogActionButton} disabled={busy} onClick={pick}>{t('splitSavePickFolder')}</button>
            {!atOriginal && <button type="button" className={catalogActionButton} disabled={busy} onClick={() => setFolder(null)}>{t('splitSaveResetFolder')}</button>}
          </div>
        </div>

        <div aria-live="polite" className="text-small space-y-2">
          {checking && <p role="status" className="m-0 text-[var(--ink-2)]">{t('splitSaveChecking')}</p>}
          {!checking && plan && !taken.length && <div>
            <p className="m-0 font-semibold">{t('splitSaveWillCreate')}</p>
            <ul className="m-0 pl-5 break-all">
              {plan.fileNames.slice(0, LISTED).map(file => <li key={file}>{file}</li>)}
              {plan.fileNames.length > LISTED && <li>{t('splitSaveMore').replace('{0}', String(plan.fileNames.length - LISTED))}</li>}
            </ul>
          </div>}
          {!checking && plan && taken.length > 0 && <div role="alert" className="space-y-2 rounded-[3px] border border-[var(--crit)] px-3 py-2">
            <p className="m-0">{plan.hitsOriginal ? t('splitSaveHitsOriginal') : t('splitSaveTaken').replace('{0}', shortenTaken(taken, LISTED, n => t('splitSaveMore').replace('{0}', String(n))))}</p>
            {plan.suggestion && <button type="button" className={catalogActionButton} onClick={() => setName(plan.suggestion!)}>
              {t('splitSaveUseSuggestion').replace('{0}', plan.suggestion)}</button>}
          </div>}
          {planError && <p role="alert" className="m-0 text-[var(--crit)]">{planError}</p>}
        </div>

        {catalog && <fieldset className="m-0 p-0 border-0 min-w-0 space-y-2">
          <label className="flex items-start gap-2 text-small">
            <input type="checkbox" className="mt-0.5" checked={link} onChange={e => setLink(e.target.checked)} aria-describedby={`${id}-bundle-hint`} />
            <span className="font-semibold">{t('splitSaveBundle')}</span>
          </label>
          <p id={`${id}-bundle-hint`} className="m-0 ml-6 text-caption text-[var(--ink-2)]">{t(link ? 'splitSaveBundleHint' : 'splitSaveNoBundle')}</p>
          {link && (plan?.existingBundle
            ? <p className="m-0 ml-6 text-caption">{t('splitSaveBundleExisting').replace('{0}', plan.existingBundle)}</p>
            : <div className="ml-6">
              <label htmlFor={`${id}-bundle`} className="block text-small font-semibold mb-1">{t('splitSaveBundleName')}</label>
              <input id={`${id}-bundle`} type="text" spellCheck={false} autoCorrect="off" autoCapitalize="off" value={bundleName} maxLength={120} placeholder={defaultBundleName} onChange={e => setBundleName(e.target.value)} className={field} />
            </div>)}
        </fieldset>}

        {error && !busy && <p role="alert" className="m-0 text-small text-[var(--crit)]">{error}</p>}
        {busy && <p role="status" className="m-0 text-small">{t(catalog ? 'splitSavingCatalog' : 'splitSavingExport')}</p>}

      </form>
    </CatalogActionDialog>
  );
}
