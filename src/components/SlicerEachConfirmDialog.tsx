import { useT } from '../i18n/LanguageContext';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';

interface Props {
  count: number;
  slicerName: string;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Several files for a slicer that takes one at a time: every file opens its own window, so ask first. */
export function SlicerEachConfirmDialog({ count, slicerName, onConfirm, onCancel }: Props) {
  const t = useT();
  return (
    <CatalogActionDialog title={t('slicerEachTitle').replace('{0}', String(count))} onClose={onCancel}>
      <p>{t('slicerEachBody').replace('{0}', String(count)).replace('{1}', slicerName)}</p>
      <div className="flex justify-end gap-2">
        <button type="button" data-initial-focus className={catalogActionButton} onClick={onCancel}>{t('cancel')}</button>
        <button type="button" className={catalogActionButton} onClick={onConfirm}>{t('slicerEachConfirm')}</button>
      </div>
    </CatalogActionDialog>
  );
}
