import { useState } from 'react';
import { useT } from '../i18n/LanguageContext';

const SEEN_KEY = 'testbuild-notice-seen';

// Storage can be unavailable (private mode, blocked site data); the notice then simply shows every start.
function readSeen(): boolean {
  try { return window.localStorage.getItem(SEEN_KEY) === '1'; } catch { return false; }
}
function writeSeen() {
  try { window.localStorage.setItem(SEEN_KEY, '1'); } catch { /* shown again next start */ }
}

/** Set by tools/build-test-bundle.sh. The backend refuses menu entry and updates on its own; this only makes the build recognisable. */
export const isTestBuild = () => import.meta.env.VITE_TESTBUILD === '1';

/** Permanent strip for test builds plus a one-time explanation that the catalog here is separate and empty. */
export function TestBuildBanner({ active = isTestBuild() }: { active?: boolean }) {
  const t = useT();
  const [seen, setSeen] = useState(readSeen);
  if (!active) return null;
  return (
    <>
      <div className="px-3 py-1 text-center text-small font-semibold bg-[var(--accent)] text-[var(--accent-ink)]">
        {t('testBuildBar')}
      </div>
      {!seen && (
        <div role="status" className="flex items-center gap-3 px-3 py-2 text-small border-b border-[var(--line)] bg-[var(--panel-2)]">
          <span className="flex-1">{t('testBuildNotice')}</span>
          <button
            type="button"
            className="px-2.5 py-1 rounded border border-[var(--line)] bg-[var(--panel)] cursor-pointer hover:bg-[var(--panel-2)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
            onClick={() => { writeSeen(); setSeen(true); }}
          >
            {t('testBuildNoticeClose')}
          </button>
        </div>
      )}
    </>
  );
}
