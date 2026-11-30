import { useT } from '../../i18n/LanguageContext';
import { catalogActionBase, catalogActionButton, CatalogActionDialog } from '../CatalogActionDialog';
import type { LeaveChoice, LeaveKind } from '../../lib/splitterGuard';

const primaryButton = `${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink,white)]`;

/** Asked when a model switch or leaving the area would lose a running calculation or an unsaved result. */
export function SplitterLeaveDialog({ kind, busy, onChoose }: { kind: Exclude<LeaveKind, 'none'>; busy: boolean; onChoose: (choice: LeaveChoice) => void }) {
  const t = useT();
  const unsaved = kind === 'unsaved';
  return (
    <CatalogActionDialog title={t(unsaved ? 'splitLeaveTitleUnsaved' : 'splitLeaveTitleRunning')} busy={busy} onClose={() => onChoose('stay')}>
      <p className="m-0">{t(unsaved ? 'splitLeaveTextUnsaved' : 'splitLeaveTextRunning')}</p>
      <div className="flex flex-wrap justify-end gap-2">
        <button type="button" className={catalogActionButton} disabled={busy} data-initial-focus onClick={() => onChoose('stay')}>{t('splitLeaveStay')}</button>
        <button type="button" className={catalogActionButton} disabled={busy} onClick={() => onChoose('discard')}>{t(unsaved ? 'splitLeaveDiscard' : 'splitLeaveStopRun')}</button>
        {unsaved && <button type="button" className={primaryButton} disabled={busy} onClick={() => onChoose('save')}>{t('splitLeaveSave')}</button>}
      </div>
    </CatalogActionDialog>
  );
}
