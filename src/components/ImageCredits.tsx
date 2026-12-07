import { useT } from '../i18n/LanguageContext';
import { creditsOf, type ImageCredit } from '../lib/imageCredits';
import { usePackImages } from '../lib/printerPackImage';
import { sourceHost } from '../lib/sourceHost';
import { isSafeHttpUrl } from '../lib/safeUrl';
import { ExternalLink } from './ExternalLink';

/** Credits for the pictures of installed picture packs, read from their manifests (source, terms, "resized"). */
export function ImageCredits({ credits }: { credits?: readonly ImageCredit[] }) {
  const t = useT();
  const { packs } = usePackImages();
  const list = credits ?? creditsOf(packs);
  return <details className="border-t border-[var(--line)] pt-2 text-caption text-[var(--ink-2)]">
    <summary className="cursor-pointer font-semibold">{t('infoImageCreditsTitle')}</summary>
    {list.length === 0 ? <p className="mt-2">{t('infoImageCreditsNone')}</p> : <ul className="mt-2 flex flex-col gap-2">
      {list.map(c => <li key={`${c.packId}|${c.imageId}`}>
        <b>{c.title}</b>, {c.creditLine}
        <div>{isSafeHttpUrl(c.source) ? <ExternalLink url={c.source} label={c.title} title={c.source} className="text-[var(--accent)] hover:underline">{sourceHost(c.source) ?? c.source}</ExternalLink> : c.source}</div>
        <div>{t('infoImageCreditsPermission')}: {c.permission} ({c.permissionDate}){c.termsUrl && isSafeHttpUrl(c.termsUrl) ? <> <ExternalLink url={c.termsUrl} label={c.manufacturer} className="text-[var(--accent)] hover:underline">{sourceHost(c.termsUrl) ?? c.termsUrl}</ExternalLink></> : null}</div>
        <div>{t('infoImageCreditsPack')}: {c.manufacturer}, {c.packId} {c.packVersion}</div>
        <div>{t('infoImageCreditsChange')}: {t('infoImageCreditsResized')}</div>
      </li>)}
    </ul>}
  </details>;
}
