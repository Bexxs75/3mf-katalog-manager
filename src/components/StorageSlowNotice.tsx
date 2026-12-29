import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import { useT } from '../i18n/LanguageContext';
import { listen } from '../lib/events';

/** True while the backend waits unusually long for a drive (saving parts, backup, disk sync); desktop only. */
export function useStorageSlow() {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    Promise.resolve(listen<boolean>('storage-slow', event => setSlow(event.payload))).then(stop => { if (gone) stop?.(); else off = stop; })
      .catch(e => console.error('Listening for slow drives failed', e));
    return () => { gone = true; off?.(); };
  }, []);
  return slow;
}

/** Says that a running operation only takes long. Shown above dialogs, because they stay open meanwhile. */
export function StorageSlowNotice() {
  const t = useT();
  if (!useStorageSlow()) return null;
  return createPortal(<div role="status" className="fixed top-4 left-1/2 -translate-x-1/2 z-[110] max-w-[90vw] rounded-lg bg-[var(--ink)] text-[var(--bg)] px-4 py-3 text-small shadow-lg">{t('storageSlow')}</div>, document.body);
}
