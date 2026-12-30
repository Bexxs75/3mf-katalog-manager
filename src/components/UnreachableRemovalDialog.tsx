import { useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { useUnreachableQuestion } from '../lib/unreachableRemoval';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';

/** The question after a refused delete: remove the entries of an unreachable folder from the catalog only? */
export function UnreachableRemovalDialog() {
  const t = useT();
  const question = useUnreachableQuestion();
  const [password, setPassword] = useState('');
  if (!question) return null;
  // The password never outlives the answer it was typed for.
  const answer = (remove: boolean) => { const secret = password; setPassword(''); if (remove && question.needsPassword) question.answer(true, secret); else question.answer(remove); };
  return <CatalogActionDialog title={t('unreachableRemoveTitle')} onClose={() => answer(false)}>
    <p>{question.folder ? t('unreachableRemoveFolder').replace('{folder}', question.folder) : t('unreachableRemoveStorage')}</p>
    <p>{t('unreachableRemoveHint')}</p>
    {question.needsPassword && <div><p>{t('diskApplyPasswordHint').replace('{n}', String(question.count))}</p><label className="block">{t('webFilePassword')}<input type="password" autoComplete="new-password" data-1p-ignore data-lpignore="true" className="block w-full border p-2 bg-[var(--panel)]" value={password} onChange={event => setPassword(event.target.value)} /></label></div>}
    {question.error && <p role="alert">{question.error}</p>}
    <div className="flex justify-end gap-2">
      <button data-initial-focus type="button" className={catalogActionButton} onClick={() => answer(false)}>{t('cancel')}</button>
      <button type="button" className={catalogActionButton} disabled={question.needsPassword && !password} onClick={() => answer(true)}>{t('removeCatalog')}</button>
    </div>
  </CatalogActionDialog>;
}
