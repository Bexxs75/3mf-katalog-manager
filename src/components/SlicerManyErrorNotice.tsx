import { useT } from '../i18n/LanguageContext';
import { ErrorText } from '../diagnostics/ErrorText';
import type { AppError } from '../lib/errors';
import { Icon } from './Icon';

/** Why opening several files in the slicer failed. Nothing was started; it stays until dismissed. */
export function SlicerManyErrorNotice({ error, onClose }: { error: AppError | null; onClose: () => void }) {
  const t = useT();
  if (!error) return null;
  return (
    <div role="alert" className="pointer-events-auto max-w-[min(90vw,480px)] flex items-start gap-2.5 px-3.5 py-2.5 rounded-[4px] border border-red-400 bg-[var(--panel)] shadow-[var(--shadow)] text-[length:var(--font-size-title)] text-red-400">
      <p className="flex-1 min-w-0 break-words"><ErrorText error={error} /></p>
      <button type="button" onClick={onClose} aria-label={t('bulkDeleteFailedDismiss')}
        className="flex-none w-5 h-5 grid place-items-center rounded-full cursor-pointer text-[var(--ink-3)] hover:bg-[var(--panel-2)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}
