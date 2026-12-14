import { useEffect, useId, useState } from 'react';
import { useCanEditMetadata } from '../lib/webSession';
import { useT } from '../i18n/LanguageContext';
import { useImportLock } from '../hooks/ImportLockContext';
import { messageOf } from '../lib/errors';
import { cleanCreator, MAX_CREATOR_LENGTH } from '../lib/creators';

const controlClass = 'min-w-0 w-full rounded border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] px-2 py-1.5 text-small';

/**
 * Sets the creator of one model, or of a whole selection (`bulk`). An empty text removes the
 * creator. Renders nothing where nothing can be saved (read-only web, no handler).
 */
export function CreatorEditor({ value, onSave, onDirtyChange, bulk = false }: {
  value: string | null;
  onSave?: (value: string | null) => Promise<void>;
  bulk?: boolean;
  onDirtyChange?: (dirty: boolean) => void;
}) {
  const t = useT();
  const readOnly = !useCanEditMetadata();
  const id = useId();
  const hintId = useId();
  const { lockProps } = useImportLock();
  const [saved, setSaved] = useState(value ?? '');
  const [draft, setDraft] = useState(value ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { setSaved(value ?? ''); setDraft(value ?? ''); }, [value]);
  const dirty = !!onSave && cleanCreator(draft) !== cleanCreator(saved);
  useEffect(() => { onDirtyChange?.(dirty); }, [dirty, onDirtyChange]);
  if (!onSave || readOnly) return null;
  const save = async () => {
    if (busy || (!bulk && !dirty)) return;
    setBusy(true); setError(null);
    try {
      const next = cleanCreator(draft);
      await onSave(next || null);
      setSaved(next); setDraft(next);
    } catch (failure) { setError(messageOf(failure)); }
    finally { setBusy(false); }
  };
  return <form aria-label={t('creatorSet')} className="py-3 space-y-2 min-w-0"
    onSubmit={event => { event.preventDefault(); void save(); }}>
    <label htmlFor={id} className="block text-small font-semibold text-[var(--ink-2)]">{t('metaCreator')}</label>
    <input id={id} data-creator-draft spellCheck={false} autoCorrect="off" autoCapitalize="off" aria-describedby={hintId} className={controlClass} value={draft} maxLength={MAX_CREATOR_LENGTH}
      disabled={busy} {...lockProps} onChange={event => { setDraft(event.target.value); setError(null); }} />
    <p id={hintId} className="m-0 text-caption text-[var(--ink-3)]">{t('creatorHint')}</p>
    <button type="submit" className="rounded border border-[var(--line-strong)] px-3 py-1.5 text-small text-[var(--ink)] hover:bg-[var(--panel-2)] disabled:opacity-50"
      disabled={busy || (!bulk && !dirty)} {...lockProps}>{t('creatorSave')}</button>
    {error && <div role="alert" className="text-small text-[var(--ink)]">{error}</div>}
  </form>;
}
