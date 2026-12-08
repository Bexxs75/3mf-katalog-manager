import { useT } from '../i18n/LanguageContext';
import type { Collection } from '../types';

interface Props {
  collections: Collection[];
  onOpen: (collectionId: string) => void;
  /** page: detail page, compact/comfort: side panel in the two densities. */
  variant: 'page' | 'compact' | 'comfort';
}

const ROW_CLASS: Record<Props['variant'], string> = {
  page: 'flex justify-between items-baseline gap-4 py-2 border-b border-[var(--line)] text-body',
  compact: 'flex items-baseline gap-3 py-1.5 border-b border-[var(--line)] text-small',
  comfort: 'flex justify-between gap-2 py-2 border-b border-[var(--line)]',
};

/** The "Collections" row of the file details: one chip per collection, a click opens it. Nothing when empty. */
export function CollectionChipsRow({ collections, onOpen, variant }: Props) {
  const t = useT();
  if (collections.length === 0) return null;
  const label = variant === 'page' ? 'text-[var(--ink-3)]' : variant === 'compact' ? 'flex-none w-[108px] text-[var(--ink-2)]' : 'text-[var(--ink-2)] flex-none';
  return (
    <div
      data-testid="detail-collections"
      className={ROW_CLASS[variant]}
      style={variant === 'comfort' ? { fontSize: 'var(--font-size-body)' } : undefined}
    >
      <span className={label}>{t('metaCollections')}</span>
      <span className="flex flex-wrap justify-end gap-1.5 min-w-0 flex-1">
        {collections.map((c) => (
          <button
            key={c.id}
            type="button"
            title={c.name}
            aria-label={t('openCollectionAria').replace('{name}', c.name)}
            onClick={() => onOpen(c.id)}
            className="max-w-[220px] truncate px-2.5 py-1 rounded-full border border-[var(--line)] bg-[var(--panel-2)] text-small font-medium text-[var(--ink-2)] hover:border-[var(--accent)] hover:text-[var(--accent)]"
          >
            {c.name}
          </button>
        ))}
      </span>
    </div>
  );
}
