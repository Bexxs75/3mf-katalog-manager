import { useT } from '../i18n/LanguageContext';
import type { SpoolGroup } from '../lib/filamentGroups';
import type { FilamentStockStatus } from '../lib/filamentStatus';
import type { FilamentSpool, SpoolKind } from '../types';

function spoolPlace(spool: FilamentSpool, t: ReturnType<typeof useT>): string {
  if (spool.unitId === null) return spool.location?.trim() || t('noValue');
  const slot = spool.slotIndex === null ? null : t('filamentGroupSlot').replace('{n}', String(spool.slotIndex + 1));
  const home = spool.homeLocation?.trim();
  return [slot, home && `${t('filamentHomeLocationLabel')} ${home}`].filter(Boolean).join(' · ') || t('noValue');
}

export function useSpoolPlaceText(spool: FilamentSpool, group?: SpoolGroup): string {
  const t = useT();
  const unit = group?.place.kind === 'unit' ? group.place.label : null;
  return [unit, spoolPlace(spool, t)].filter(Boolean).join(' · ');
}

/** Keep a place for each member, including repeated or missing shelf locations. */
export function useGroupPlaceText(group: SpoolGroup): { label: string; note: string | null } {
  const t = useT();
  if (group.place.kind === 'storage') {
    return { label: group.spools.map(s => spoolPlace(s, t)).join(', '), note: null };
  }
  const slots = [...group.spools]
    .sort((a, b) => (a.slotIndex ?? 0) - (b.slotIndex ?? 0))
    .map(s => spoolPlace(s, t)).join(', ');
  return { label: group.place.label, note: [slots, t('filamentGroupBooksHere')].join(' · ') };
}

/** Status chip text; a healthy group in a printer reads "Loaded" instead of "In stock". */
export function useGroupStatusLabel(): (status: FilamentStockStatus, loaded: boolean) => string {
  const t = useT();
  return (status, loaded) =>
    status === 'empty' ? t('filamentStatusEmpty') : status === 'low' ? t('filamentStatusLow') : loaded ? t('filamentGroupLoaded') : t('filamentStatusOk');
}

/** Keyed texts of the group header, by kind (spool or bottle wording). */
export function useGroupKindTexts(kind: SpoolKind) {
  const t = useT();
  return {
    count: kind === 'resin' ? t('resinGroupCount') : t('filamentGroupCount'),
    emptyCount: kind === 'resin' ? t('resinGroupEmptyCount') : t('filamentGroupEmptyCount'),
    show: kind === 'resin' ? t('resinGroupShow') : t('filamentGroupShow'),
    hide: kind === 'resin' ? t('resinGroupHide') : t('filamentGroupHide'),
  };
}
