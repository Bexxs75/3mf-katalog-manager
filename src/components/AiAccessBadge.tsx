import { useT } from '../i18n/LanguageContext';
import { useAiAccess } from '../hooks/AiAccessContext';
import { Icon } from './Icon';

/**
 * "AI access active": always visible while the channel runs (text and symbol, not colour alone). Says how many AI
 * programs are connected and whether they may see the preview picture. A click goes to the settings. Desktop only.
 */
export function AiAccessBadge({ onOpen }: { onOpen: () => void }) {
  const t = useT();
  const { status, active } = useAiAccess();
  if (import.meta.env.VITE_TARGET === 'web' || !active || !status) return null;
  const preview = status.previewMode !== 'off';
  return <button type="button" onClick={onOpen} title={t('aiBadgeTitle')} data-testid="ai-access-badge"
    className="flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-[3px] border border-[var(--accent)] px-2 py-1 text-caption font-semibold text-[var(--accent)] cursor-pointer hover:bg-[var(--accent)] hover:text-[var(--accent-ink)]">
    <Icon name="warning" size={14} />
    <span>{t('aiBadgeActive').replace('{0}', String(status.connections))}{preview ? ` · ${t('aiBadgePreview')}` : ''}</span>
  </button>;
}
