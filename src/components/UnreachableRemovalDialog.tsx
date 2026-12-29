import { useT } from '../i18n/LanguageContext';
import { useUnreachableQuestion } from '../lib/unreachableRemoval';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';

/** The question after a refused delete: remove the entries of an unreachable folder from the catalog only? */
export function UnreachableRemovalDialog() {
  const t = useT();
  const question = useUnreachableQuestion();
  if (!question) return null;
  return <CatalogActionDialog title={t('unreachableRemoveTitle')} onClose={() => question.answer(false)}>
    <p>{question.folder ? t('unreachableRemoveFolder').replace('{folder}', question.folder) : t('unreachableRemoveStorage')}</p>
    <p>{t('unreachableRemoveHint')}</p>
    <div className="flex justify-end gap-2">
      <button data-initial-focus type="button" className={catalogActionButton} onClick={() => question.answer(false)}>{t('cancel')}</button>
      <button type="button" className={catalogActionButton} onClick={() => question.answer(true)}>{t('removeCatalog')}</button>
    </div>
  </CatalogActionDialog>;
}
