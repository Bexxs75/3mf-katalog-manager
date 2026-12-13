import { useState } from 'react';
import { useLanguage, useT } from '../i18n/LanguageContext';
import { formatBytes } from '../i18n/format';
import { ErrorText } from '../diagnostics/ErrorText';
import { toAppError, type AppError } from '../lib/errors';
import { installImagePack, installImagePackFile, listAvailableImagePacks, removeImagePack, type AvailablePack, type InstalledPack } from '../lib/api/imagePacks';
import { creditedImages, setInstalledPacks, usePackImages } from '../lib/printerPackImage';

const BUTTON = 'h-7 rounded-[3px] border border-[var(--line-strong)] bg-transparent px-3 text-small text-[var(--ink-2)] cursor-pointer hover:border-[var(--accent)] hover:text-[var(--accent)] disabled:opacity-50 disabled:cursor-not-allowed';

/**
 * Settings block "Zusatzpakete" (desktop only): optional manufacturer picture packs. Looking for
 * packs, installing and removing happen only on a click; nothing is fetched when the page opens.
 */
export function ImagePacksSettings() {
  const t = useT();
  const { language } = useLanguage();
  const { packs } = usePackImages();
  const [offered, setOffered] = useState<AvailablePack[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  // A download that failed without any HTTP answer: no connection. Installed pictures and symbols stay as they are.
  const offline = error?.message === 'imagePackDownloadFailed' && !error.params?.[0];

  const run = async (key: string, action: () => Promise<InstalledPack[] | AvailablePack[] | null>, done: (result: never) => void) => {
    setBusy(key);
    setError(null);
    try { done(await action() as never); } catch (e) { setError(toAppError(e)); } finally { setBusy(null); }
  };
  const search = () => run('search', listAvailableImagePacks, (list: AvailablePack[]) => setOffered(list));
  const install = (id: string) => run(`install:${id}`, () => installImagePack(id), (list: InstalledPack[]) => setInstalledPacks(list));
  const fromFile = () => run('file', installImagePackFile, (list: InstalledPack[] | null) => { if (list) setInstalledPacks(list); });
  const remove = (id: string) => run(`remove:${id}`, () => removeImagePack(id), (list: InstalledPack[]) => setInstalledPacks(list));
  const meta = (p: { vendor: string; version: string; size: number; count: number }) => t('imagePacksMeta')
    .replace('{vendor}', p.vendor).replace('{version}', p.version).replace('{size}', formatBytes(p.size, language)).replace('{count}', String(p.count));

  return <div className="flex flex-col gap-3" data-testid="image-packs">
    <p className="text-small text-[var(--ink-2)]">{t('imagePacksIntro')}</p>
    <section aria-label={t('imagePacksInstalledLabel')} className="flex flex-col gap-2">
      <h4 className="text-small font-semibold">{t('imagePacksInstalledLabel')}</h4>
      {packs.length === 0 && <p className="text-small text-[var(--ink-2)]">{t('imagePacksNone')}</p>}
      {packs.map(p => <div key={p.packId} className="flex items-center justify-between gap-3 rounded-[3px] border border-[var(--line)] px-2 py-1.5">
        <div className="min-w-0 text-small">
          <div className="font-semibold">{p.packId}</div>
          <div className="text-[var(--ink-2)]">{meta({ vendor: p.vendor, version: p.version, size: p.sizeBytes, count: creditedImages([p]).size })}</div>
          <div className="text-[var(--ink-2)]">{p.creditLine}</div>
        </div>
        <button type="button" className={BUTTON} disabled={busy !== null} onClick={() => remove(p.packId)}>
          {t(busy === `remove:${p.packId}` ? 'imagePacksRemoving' : 'imagePacksRemove')}
        </button>
      </div>)}
    </section>
    <section aria-label={t('imagePacksOfferedLabel')} className="flex flex-col gap-2">
      <h4 className="text-small font-semibold">{t('imagePacksOfferedLabel')}</h4>
      <div><button type="button" className={BUTTON} disabled={busy !== null} onClick={search}>{t(busy === 'search' ? 'imagePacksSearching' : 'imagePacksSearch')}</button></div>
      {offered?.length === 0 && <p className="text-small text-[var(--ink-2)]">{t('imagePacksNoneOffered')}</p>}
      {offered?.map(o => {
        const current = packs.find(p => p.packId === o.packId);
        const same = current?.version === o.version;
        return <div key={o.packId} className="flex items-center justify-between gap-3 rounded-[3px] border border-[var(--line)] px-2 py-1.5">
          <div className="min-w-0 text-small">
            <div className="font-semibold">{o.packId}</div>
            <div className="text-[var(--ink-2)]">{o.vendor} · {o.version} · {formatBytes(o.size, language)}</div>
          </div>
          <button type="button" className={BUTTON} disabled={busy !== null || same} onClick={() => install(o.packId)}>
            {same ? t('imagePacksInstalledBadge') : t(busy === `install:${o.packId}` ? 'imagePacksInstalling' : current ? 'imagePacksUpdate' : 'imagePacksInstall')}
          </button>
        </div>;
      })}
    </section>
    <section aria-label={t('imagePacksFromFileLabel')} className="flex flex-col gap-2">
      <h4 className="text-small font-semibold">{t('imagePacksFromFileLabel')}</h4>
      <p className="text-small text-[var(--ink-2)]">{t('imagePacksFromFileHint')}</p>
      <div><button type="button" className={BUTTON} disabled={busy !== null} onClick={fromFile}>{t(busy === 'file' ? 'imagePacksFromFileBusy' : 'imagePacksFromFile')}</button></div>
    </section>
    {offline && <p role="status" className="text-small text-[var(--ink-2)]">{t('imagePacksOffline')}</p>}
    {error && !offline && <div role="alert" className="text-small text-[var(--danger,#b3261e)]"><ErrorText error={error} /></div>}
  </div>;
}
