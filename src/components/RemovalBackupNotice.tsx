import { useT } from '../i18n/LanguageContext';
import { dismissRemovalBackup, useRemovalBackup } from '../lib/removalBackup';
import { displayName } from '../lib/displayName';
import { Icon } from './Icon';

/**
 * Says that the catalog was backed up before a large removal, where the archive is and where it
 * can be restored. Stays until dismissed: it is the way back after removing too much.
 */
export function RemovalBackupNotice() {
  const t = useT();
  const path = useRemovalBackup();
  if (!path) return null;
  return (
    <div role="status"
      className="pointer-events-auto max-w-[min(90vw,480px)] flex items-start gap-2.5 px-3.5 py-2.5 rounded-[4px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] shadow-[var(--shadow)] text-[length:var(--font-size-title)]">
      <div className="flex-1 min-w-0 break-words">
        <p className="m-0 font-semibold">{t('removalBackupDone')}</p>
        <p className="m-0 select-text break-all">{displayName(path)}</p>
        <p className="m-0 text-[var(--ink-3)]">{t('removalBackupRestoreHint')}</p>
      </div>
      <button type="button" onClick={dismissRemovalBackup} aria-label={t('dateRenameNoticeDismiss')}
        className="flex-none w-5 h-5 grid place-items-center rounded-full cursor-pointer text-[var(--ink-3)] hover:bg-[var(--panel-2)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]">
        <Icon name="close" size={14} />
      </button>
    </div>
  );
}
