import { canEditMetadata, useCanEditMetadata } from '../lib/webSession';
import { Icon } from './Icon';
import type { ReactNode } from 'react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { MouseEvent as ReactMouseEvent } from 'react';
import { useLanguage, useT } from '../i18n/LanguageContext';
import { formatSpoolAmount } from '../i18n/format';
import { filamentStockPercent, filamentStockStatus } from '../lib/filamentStatus';
import { isInStorage, slotKey, spoolFitsUnit, spoolsBySlot } from '../lib/filamentSlots';
import { groupFilaments } from '../lib/filamentGroups';
import { suggestSpool } from '../lib/spoolSuggestion';
import type { SpoolDropTarget } from '../hooks/useSpoolDragAndDrop';
import type { PrinterLinkState } from '../hooks/usePrinterLink';
import type { FilamentSpool, MaterialUnit, Printer, SpoolKind } from '../types';
import { PrinterLinkStatus } from './PrinterLinkStatus';
import { ResinBottleIcon } from './ResinBottleIcon';
import { SpoolColorDot } from './SpoolColorDot';

interface Props {
  /** All printers; only those of the current view (`kind`) are shown. */
  printers: Printer[];
  /** All spools and bottles (storage and slots). */
  spools: FilamentSpool[];
  /** Current view in the filament inventory: filament or resin printers. */
  kind?: SpoolKind;
  draggingSpoolId: string | null;
  dropTarget: SpoolDropTarget | null;
  onSlotMouseDown: (spoolId: string, unitId: string, slotIndex: number, event: ReactMouseEvent) => void;
  onEnterSlot: (unitId: string, slotIndex: number) => void;
  onLeaveSlot: (unitId: string, slotIndex: number) => void;
  onLoad: (spoolId: string, unitId: string, slotIndex: number) => void;
  onUnload: (spoolId: string) => void;
  onEditSpool: (spool: FilamentSpool) => void;
  /** "− Usage" for the bottle in a resin vat (stays on the bottle). */
  onConsume?: (spool: FilamentSpool, anchor: HTMLElement) => void;
  onManage: (printerId?: string) => void;
  focusPrinterId?: string;
  printerLink?: PrinterLinkState;
}

const barClass: Record<string, string> = {
  ok: 'bg-[var(--good)]',
  low: 'bg-[var(--warn)]',
  empty: 'bg-[var(--crit)]',
};

interface OpenMenu {
  unitId: string;
  slotIndex: number;
}

/** Fixed column on the right of the filament inventory: printers, units, slots. */
export function PrinterColumn({
  printers,
  spools,
  kind = 'filament',
  draggingSpoolId,
  dropTarget,
  onSlotMouseDown,
  onEnterSlot,
  onLeaveSlot,
  onLoad,
  onUnload,
  onEditSpool,
  onConsume,
  onManage,
  focusPrinterId,
  printerLink,
}: Props) {
  const t = useT();
  const canEdit = useCanEditMetadata();
  const { language } = useLanguage();
  const [menu, setMenu] = useState<OpenMenu | null>(null);
  const printerCards = useRef(new Map<string, HTMLDivElement>());
  useEffect(() => {
    const card = focusPrinterId ? printerCards.current.get(focusPrinterId) : null;
    card?.scrollIntoView?.({ block: 'nearest' });
    card?.focus();
  }, [focusPrinterId, kind, printers]);
  const slotButtons = useRef(new Map<string, HTMLButtonElement>());
  const bySlot = useMemo(() => spoolsBySlot(spools), [spools]);
  const storage = useMemo(() => spools.filter(isInStorage), [spools]);
  // Filament view shows only filament printers, resin view only resin printers.
  const visiblePrinters = useMemo(() => printers.filter((p) => p.kind === kind), [printers, kind]);
  const draggedSpool = draggingSpoolId ? spools.find((s) => s.id === draggingSpoolId) : undefined;
  /** Does this unit accept the spool/bottle currently being dragged? Without dragging: yes. */
  const acceptsDragged = (unit: MaterialUnit) => !draggedSpool || spoolFitsUnit(draggedSpool, unit);

  const isTarget = (unit: MaterialUnit, slotIndex: number) =>
    draggingSpoolId !== null &&
    acceptsDragged(unit) &&
    dropTarget?.kind === 'slot' &&
    dropTarget.unitId === unit.id &&
    dropTarget.slotIndex === slotIndex;

  const renderUnit = (unit: MaterialUnit) => {
    // Upper bound as in the backend (1..16) so `Array.from` never hangs
    // on a broken value.
    const slotCount = Math.min(unit.slotCount, 16);
    const used = Array.from({ length: slotCount }, (_, i) => bySlot.get(slotKey(unit.id, i))).filter(Boolean).length;
    const isVat = unit.kind === 'resin_vat';
    return (
      <div key={unit.id} className="rounded-md border border-[var(--line)] bg-[var(--panel-2)] p-2">
        <div className="flex items-center justify-between text-caption font-semibold text-[var(--ink-2)] mb-1.5">
          {/* The resin vat can't be renamed - always in the UI language. */}
          <span className="truncate">{isVat ? t('printersKindResinVat') : unit.name}</span>
          <span className="font-medium tabular-nums text-[var(--ink-3)]">
            {used}/{slotCount}
          </span>
        </div>
        <div className="flex flex-col gap-1">
          {Array.from({ length: slotCount }, (_, slotIndex) => {
            const spool = bySlot.get(slotKey(unit.id, slotIndex)) ?? null;
            const target = isTarget(unit, slotIndex);
            const menuOpen = menu?.unitId === unit.id && menu.slotIndex === slotIndex;
            return (
              <div key={slotIndex} className="relative">
                <button
                  type="button"
                  data-testid={`slot-${unit.id}-${slotIndex}`}
                  ref={(el) => {
                    const key = slotKey(unit.id, slotIndex);
                    if (el) slotButtons.current.set(key, el);
                    else slotButtons.current.delete(key);
                  }}
                  onMouseDown={(e) => canEditMetadata() && spool && onSlotMouseDown(spool.id, unit.id, slotIndex, e)}
                  onMouseEnter={() => {
                    // An unsuitable unit (resin <-> filament) never becomes a target.
                    if (acceptsDragged(unit)) onEnterSlot(unit.id, slotIndex);
                  }}
                  onMouseLeave={() => onLeaveSlot(unit.id, slotIndex)}
                  disabled={!canEdit} onClick={() => setMenu(menuOpen ? null : { unitId: unit.id, slotIndex })}
                  className={`w-full flex items-center gap-2 px-2 py-1.5 rounded-[5px] border text-left text-caption cursor-pointer ${
                    target
                      ? 'border-2 border-dashed border-[var(--accent)] bg-[var(--accent-soft)]'
                      : spool
                        ? 'border-[var(--line)] bg-[var(--panel)] hover:border-[var(--line-strong)]'
                        : 'border-dashed border-[var(--line-strong)] text-[var(--ink-3)] hover:border-[var(--accent)]'
                  }`}
                >
                  {!isVat && (
                    <span className="font-medium tabular-nums text-caption text-[var(--ink-3)] w-3 flex-none">{slotIndex + 1}</span>
                  )}
                  {spool ? (
                    <>
                      {isVat ? (
                        <span className="flex-none">
                          <ResinBottleIcon colorHex={spool.colorHex} size={18} />
                        </span>
                      ) : (
                        <SpoolColorDot spool={spool} className="w-3.5 h-3.5" shape="rounded-[3px]" />
                      )}
                      <span className="min-w-0 flex-1">
                        <span className="block truncate font-semibold text-[var(--ink)]">
                          {[spool.material, spool.color].filter(Boolean).join(' · ')}
                        </span>
                        <span className="flex items-center gap-1.5">
                          <span className="font-medium tabular-nums text-caption text-[var(--ink-3)]">
                            {formatSpoolAmount(spool.remainingWeightG, spool.kind, language)}
                          </span>
                          <span className="flex-1 h-1 rounded-full bg-[var(--plate)] overflow-hidden">
                            <span
                              className={`block h-full rounded-full ${barClass[filamentStockStatus(spool)]}`}
                              style={{ width: `${filamentStockPercent(spool)}%` }}
                            />
                          </span>
                        </span>
                      </span>
                    </>
                  ) : (
                    <span className="flex-1">{target ? t('printersDropHere') : t('printersSlotEmpty')}</span>
                  )}
                </button>
                {canEdit && menuOpen && (
                  <SlotMenu
                    spool={spool}
                    storage={storage.filter((s) => spoolFitsUnit(s, unit))}
                    vat={isVat}
                    onClose={() => setMenu(null)}
                    onLoad={(spoolId) => onLoad(spoolId, unit.id, slotIndex)}
                    onUnload={onUnload}
                    onEdit={onEditSpool}
                    onConsume={
                      import.meta.env.VITE_TARGET !== 'web' && isVat && spool && onConsume
                        ? () => {
                            const anchor = slotButtons.current.get(slotKey(unit.id, slotIndex));
                            if (anchor) onConsume(spool, anchor);
                          }
                        : undefined
                    }
                  />
                )}
              </div>
            );
          })}
        </div>
      </div>
    );
  };

  return (
    <aside className="w-full lg:w-[260px] flex-none flex flex-col gap-3 lg:sticky lg:top-4 lg:max-h-[calc(100vh-7rem)] lg:overflow-y-auto" aria-label={t('printersColumnTitle')}>
      <div className="flex items-center justify-between">
        <span className="text-compact-meta ui-label text-[var(--ink-3)]">{t('printersColumnTitle')}</span>
      </div>

      {visiblePrinters.length === 0 ? (
        <div className="rounded-lg border border-dashed border-[var(--line-strong)] p-3 text-small text-[var(--ink-3)] flex flex-col gap-2">
          <span>{t('pmMaterialEmpty')}</span>
          <button
            type="button"
            onClick={() => onManage()}
            className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] self-start h-8 px-3 rounded-md border border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-bold cursor-pointer"
          >
            {t('pmGo')}
          </button>
        </div>
      ) : (
        visiblePrinters.map((printer) => (
          <div key={printer.id} tabIndex={-1} aria-label={printer.name}
            ref={el => { if (el) printerCards.current.set(printer.id, el); else printerCards.current.delete(printer.id); }}
            className="flex flex-col gap-2 focus:outline-2 focus:outline-[var(--accent)]">
            <div className="text-small font-bold">{printer.name}</div>
            <button className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] text-left text-caption text-[var(--accent)] focus-visible:outline-2" onClick={() => onManage(printer.id)}>{t('pmEditLink')}</button>
            {/* Resin printers have no printer connection. */}
            {printerLink && printer.kind !== 'resin' && <PrinterLinkStatus printerId={printer.id} link={printerLink} />}
            {printer.units.map(renderUnit)}
            {printer.units.length === 0 && (
              <button
                type="button"
                onClick={() => onManage(printer.id)}
                className="self-start text-left text-caption text-[var(--ink-3)] hover:text-[var(--accent)] cursor-pointer"
              >
                {t('printersNoUnitsHint')}
              </button>
            )}
          </div>
        ))
      )}
    </aside>
  );
}

interface SlotMenuProps {
  spool: FilamentSpool | null;
  /** Only entries that fit this unit. */
  storage: FilamentSpool[];
  /** Menu of the resin vat: wording bottle instead of spool. */
  vat: boolean;
  onClose: () => void;
  onLoad: (spoolId: string) => void;
  onUnload: (spoolId: string) => void;
  onEdit: (spool: FilamentSpool) => void;
  onConsume?: () => void;
}

function SlotMenu({ spool, storage, vat, onClose, onLoad, onUnload, onEdit, onConsume }: SlotMenuProps) {
  const t = useT();
  const { language } = useLanguage();
  const [query, setQuery] = useState('');
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    // Register only after the current click, otherwise the click that
    // opens the menu would close it right away.
    const timer = setTimeout(() => document.addEventListener('mousedown', handleDown));
    document.addEventListener('keydown', handleKey);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('mousedown', handleDown);
      document.removeEventListener('keydown', handleKey);
    };
  }, [onClose]);

  const needle = query.trim().toLowerCase();
  const candidates = storage.filter(
    (s) => !needle || [s.material, s.manufacturer, s.color, s.location].some((v) => v?.toLowerCase().includes(needle)),
  );

  // Among equal spools the one with the smallest usable rest is marked as the suggestion;
  // it is only a hint, every spool stays selectable.
  const suggestedIds = new Set(
    groupFilaments(candidates)
      .filter((group) => group.spools.length > 1)
      .flatMap((group) => {
        const pick = suggestSpool(group.spools);
        return pick ? [pick.id] : [];
      }),
  );

  const action = (label: ReactNode, run: () => void) => (
    <button
      type="button"
      onClick={() => {
        run();
        onClose();
      }}
      className="w-full text-left px-2.5 py-1.5 text-small hover:bg-[var(--panel-2)] cursor-pointer"
    >
      {label}
    </button>
  );

  return (
    <div
      ref={ref}
      role="group"
      aria-label={vat ? t('printersVatMenuLoad') : t('printersSlotMenuLoad')}
      className="absolute left-0 right-0 top-full mt-1 z-30 rounded-md border border-[var(--line-strong)] bg-[var(--panel)] shadow-[var(--shadow)] py-1"
    >
      {spool && (
        <>
          {action(t('printersSlotMenuUnload'), () => onUnload(spool.id))}
          {onConsume && action(<><Icon name="minus" size={14} /> {t('resinConsumeButton')}</>, onConsume)}
          {action(vat ? t('printersVatMenuEdit') : t('printersSlotMenuEdit'), () => onEdit(spool))}
          <div className="border-t border-[var(--line)] my-1" />
        </>
      )}
      <div className="px-2.5 pt-1 pb-1.5 text-compact-meta ui-label text-[var(--ink-3)]">
        {vat ? t('printersVatMenuLoad') : t('printersSlotMenuLoad')}
      </div>
      <div className="px-2 pb-1.5">
        <input
          spellCheck={false} autoCorrect="off" autoCapitalize="off"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={vat ? t('printersVatMenuSearch') : t('printersSlotMenuSearch')}
          className="w-full h-7 px-2 rounded-[4px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-small outline-none focus:border-[var(--accent)]"
        />
      </div>
      <div className="max-h-48 overflow-y-auto">
        {candidates.length === 0 ? (
          <div className="px-2.5 py-1.5 text-caption text-[var(--ink-3)]">{vat ? t('printersVatMenuNoBottles') : t('printersSlotMenuNoSpools')}</div>
        ) : (
          candidates.map((candidate) => (
            <button
              key={candidate.id}
              type="button"
              onClick={() => {
                onLoad(candidate.id);
                onClose();
              }}
              className="w-full flex items-center gap-2 text-left px-2.5 py-1.5 text-small hover:bg-[var(--panel-2)] cursor-pointer"
            >
              <SpoolColorDot spool={candidate} />
              <span className="flex-1 min-w-0">
                <span className="block truncate">{[candidate.material, candidate.color].filter(Boolean).join(' · ')}</span>
                {suggestedIds.has(candidate.id) && (
                  <span className="block truncate text-caption text-[var(--accent)]">
                    {vat ? t('resinSuggestedBottle') : t('filamentSuggestedSpool')}
                  </span>
                )}
              </span>
              <span className="text-caption text-[var(--ink-3)] truncate max-w-[110px]">
                {[candidate.location, formatSpoolAmount(candidate.remainingWeightG, candidate.kind, language)].filter(Boolean).join(' · ')}
              </span>
            </button>
          ))
        )}
      </div>
    </div>
  );
}
