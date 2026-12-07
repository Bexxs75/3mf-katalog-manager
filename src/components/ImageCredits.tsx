import { useT } from '../i18n/LanguageContext';
import { IMAGE_CREDITS, type ImageCredit } from '../lib/imageCredits';
import { sourceHost } from '../lib/sourceHost';
import { isSafeHttpUrl } from '../lib/safeUrl';
import { ExternalLink } from './ExternalLink';

/** Credits for pictures that ship with the app. Fed by a data list, so a later image pack only adds entries. */
export function ImageCredits({ credits = IMAGE_CREDITS }: { credits?: readonly ImageCredit[] }) {
  const t = useT();
  return <details className="border-t border-[var(--line)] pt-2 text-caption text-[var(--ink-2)]">
    <summary className="cursor-pointer font-semibold">{t('infoImageCreditsTitle')}</summary>
    {credits.length === 0 ? <p className="mt-2">{t('infoImageCreditsNone')}</p> : <ul className="mt-2 flex flex-col gap-2">
      {credits.map(c => <li key={`${c.title}|${c.source}`}>
        <b>{c.title}</b>{c.author ? `, ${c.author}` : ''}
        <div>{isSafeHttpUrl(c.source) ? <ExternalLink url={c.source} label={c.title} title={c.source} className="text-[var(--accent)] hover:underline">{sourceHost(c.source) ?? c.source}</ExternalLink> : c.source}</div>
        <div>{t('infoImageCreditsLicense')}: {c.licenseUrl && isSafeHttpUrl(c.licenseUrl) ? <ExternalLink url={c.licenseUrl} label={c.license} className="text-[var(--accent)] hover:underline">{c.license}</ExternalLink> : c.license}</div>
        {c.terms && <div>{c.terms}</div>}
        <div>{t('infoImageCreditsChange')}: {t('infoImageCreditsResized')}</div>
      </li>)}
    </ul>}
  </details>;
}
