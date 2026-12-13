import { useT } from '../i18n/LanguageContext';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';

interface Props {
  count: number;
  slicerName: string;
  /** The slicer takes all files in one start (one window set), not one window per file. */
  oneStart: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/** More files than the confirmation threshold: ask first (one start with all of them, or one window per file). */
export function SlicerEachConfirmDialog({ count, slicerName, oneStart, onConfirm, onCancel }: Props) {
  const t = useT();
  return (
    <CatalogActionDialog title={t('slicerEachTitle').replace('{0}', String(count))} onClose={onCancel}>
      <p>{t(oneStart ? 'slicerManyBody' : 'slicerEachBody').replace('{0}', String(count)).replace('{1}', slicerName)}</p>
      <div className="flex justify-end gap-2">
        <button type="button" data-initial-focus className={catalogActionButton} onClick={onCancel}>{t('cancel')}</button>
        <button type="button" className={catalogActionButton} onClick={onConfirm}>{t('slicerEachConfirm')}</button>
      </div>
    </CatalogActionDialog>
  );
}
