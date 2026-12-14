import { Select } from './Select';
import { useCanEditMetadata } from '../lib/webSession';
import { useState } from 'react';
import { Icon } from './Icon';
import { useT, useFormatCount } from '../i18n/LanguageContext';
import { UNIT_TEMPLATES, isValidColorHex } from '../lib/filamentColors';
import type { FilamentSpool, MaterialUnit, Printer, UnitKind } from '../types';
import type { PrintersState } from '../hooks/usePrinters';
import { usePrinterReorder } from '../hooks/usePrinterReorder';
import { PrinterManagerDialog, pmButton, pmField } from './PrinterManagerDialog';

type KindLabelKey =
  | 'printersKindBambuAms'
  | 'printersKindBambuAmsLite'
  | 'printersKindBambuAms2Pro'
  | 'printersKindBambuAmsHt'
  | 'printersKindBambuAms3h'
  | 'printersKindBambuAms3p'
  | 'printersKindCrealityCfs'
  | 'printersKindPrusaMmu3'
  | 'printersKindAnycubicAce'
  | 'printersKindExternal'
  | 'printersKindCustom'
  | 'printersKindResinVat';

const KIND_LABEL: Record<UnitKind, KindLabelKey> = {
  bambu_ams: 'printersKindBambuAms',
  bambu_ams_lite: 'printersKindBambuAmsLite',
  bambu_ams_2_pro: 'printersKindBambuAms2Pro',
  bambu_ams_ht: 'printersKindBambuAmsHt',
  bambu_ams_3h: 'printersKindBambuAms3h',
  bambu_ams_3p: 'printersKindBambuAms3p',
  creality_cfs: 'printersKindCrealityCfs',
  prusa_mmu3: 'printersKindPrusaMmu3',
  anycubic_ace: 'printersKindAnycubicAce',
  external: 'printersKindExternal',
  custom: 'printersKindCustom',
  resin_vat: 'printersKindResinVat',
};

/** Units that share Bambu's AMS numbering; the type of such a unit can be changed within the family. */
const BAMBU_AMS_FAMILY: readonly UnitKind[] = ['bambu_ams', 'bambu_ams_lite', 'bambu_ams_2_pro'];

/** Follow the existing unit naming scheme and skip occupied names. */
export function suggestUnitName(printer: Printer, kind: UnitKind, defaultName: string): string {
  const units = printer.units.filter(u => u.kind === kind);
  const names = new Set(printer.units.map(u => u.name));
  if (!BAMBU_AMS_FAMILY.includes(kind)) {
    if (!units.length && !names.has(defaultName)) return defaultName;
    let suffix = units.length + 1;
    while (names.has(`${defaultName} ${suffix}`)) suffix++;
    return `${defaultName} ${suffix}`;
  }
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';
  const usesLetters = units.some(u => letters.split('').some(letter => u.name === `${defaultName} ${letter}`));
  const usesNumbers = units.some(u => u.name.startsWith(`${defaultName} `) && /^\d+$/.test(u.name.slice(defaultName.length + 1)));
  if (usesLetters && !usesNumbers) {
    const free = letters.split('').find(letter => !names.has(`${defaultName} ${letter}`));
    if (free) return `${defaultName} ${free}`;
  }
  let number = 1;
  while (names.has(`${defaultName} ${number}`)) number++;
  return `${defaultName} ${number}`;
}


export function PrinterUnitsSection({ printer, spools, actions, onChanged, onMaterial }: {
  printer: Printer; spools: FilamentSpool[]; actions: PrintersState;
  onChanged: () => void; onMaterial: () => void;
}) {
  const t = useT();
  const formatCount = useFormatCount();
  const canEdit = useCanEditMetadata();
  const [editing, setEditing] = useState<MaterialUnit | 'new' | null>(null);
  const [deleting, setDeleting] = useState<MaterialUnit | null>(null);
  const order = usePrinterReorder(printer.units.map(u => u.id), ids => actions.reorderUnits(printer.id, ids));
  const count = deleting ? spools.filter(s => s.unitId === deleting.id).length : 0;
  return <>
    {printer.units.map(unit => <div key={unit.id} onMouseEnter={() => order.enter(unit.id)}
      className={`group/unit flex flex-wrap items-center gap-3 py-2 border-b ${order.over === unit.id ? 'border-[var(--sel-line)]' : 'border-[var(--line)]'}`}>
      <div className="flex flex-wrap items-center gap-3 min-w-0 flex-1">
        <div className="flex items-center gap-2 flex-1">
          {canEdit && unit.kind !== 'resin_vat' && <button type="button" className="text-[var(--ink-3)] cursor-grab opacity-0 group-hover/unit:opacity-80 focus-visible:opacity-100 focus-visible:outline-2"
            aria-label={`${t('printersReorderHint')} ${unit.name}`} onMouseDown={e => { if (e.button === 0) order.begin(e, unit.id); }} onKeyDown={e => order.key(e, unit.id)}>⋮⋮</button>}
          <Icon name={unit.kind === 'external' ? 'spool' : unit.kind === 'resin_vat' ? 'resin' : 'ams'} size={24} className="shrink-0 text-[var(--ink-2)]" />
          <div className="min-w-[8rem] flex-1"><b className="block break-words">{unit.name}</b>
            <small className="block text-[var(--ink-3)]">{t(KIND_LABEL[unit.kind])} · {formatCount(t('printersUnitSlotCount'), unit.slotCount)} · {t('pmOccupied').replace('{count}', String(spools.filter(s => s.unitId === unit.id && s.slotIndex !== null && s.slotIndex >= 0 && s.slotIndex < unit.slotCount).length))}</small>
          </div>
        </div>
        <div className="flex flex-wrap gap-1.5">{Array.from({ length: Math.min(16, unit.slotCount) }, (_, i) => {
          const spool = spools.find(s => s.unitId === unit.id && s.slotIndex === i);
          const label = `${i + 1} · ${spool ? [spool.material, spool.color].filter(Boolean).join(' · ') : t('printersSlotEmpty')}`;
          return <span key={i} title={label} aria-label={label} className="w-6 h-6 rounded-full border border-[var(--line-strong)] shrink-0"
            style={{ background: !spool ? 'repeating-linear-gradient(45deg, transparent 0 3px, var(--line) 3px 4px)' : spool.colorHex && isValidColorHex(spool.colorHex) ? spool.colorHex : 'var(--unk-soft)' }} />;
        })}</div>
      </div>
      {canEdit && unit.kind !== 'resin_vat' && <div className="flex shrink-0 flex-wrap gap-1.5 max-[639px]:w-full">
        <button className={`${pmButton} !border-transparent hover:bg-[var(--panel-2)] max-[639px]:w-full`} onClick={() => setEditing(unit)}>{t('pmEdit')}</button>
        <button className={`${pmButton} !border-transparent hover:bg-[var(--panel-2)] text-[var(--ink-2)] max-[639px]:w-full`} aria-label={`${t('printersDelete')} ${unit.name}`} onClick={() => setDeleting(unit)}>{t('printersDelete')}</button>
      </div>}
    </div>)}
    <div className="flex flex-wrap items-center justify-between gap-3 mt-2">
      <button className="hover:bg-[var(--panel-2)] hover:text-[var(--ink)] text-[var(--accent)] focus-visible:outline-2 max-[639px]:w-full" onClick={onMaterial}>{t('pmLoadSpools')}</button>
      {canEdit && printer.kind !== 'resin' && <button className={`${pmButton} !border-transparent hover:bg-[var(--panel-2)] max-[639px]:w-full`} onClick={() => setEditing('new')}><Icon name="plus" size={14} /> {t('printersAddUnitButton')}</button>}
    </div>
    {printer.kind === 'resin' && <p className="text-[var(--ink-3)] mt-2">{t('printersResinPrinterNote')}</p>}
    {canEdit && editing && <UnitDialog printer={printer} unit={editing === 'new' ? null : editing} actions={actions}
      onClose={() => setEditing(null)} onChanged={onChanged} />}
    {canEdit && deleting && <PrinterManagerDialog title={t('printersDeleteUnitConfirm').replace('{name}', deleting.name)}
      onClose={() => setDeleting(null)} submitLabel={t('printersDelete')}
      onSubmit={async () => { await actions.deleteUnit(deleting.id); onChanged(); }}>
      {import.meta.env.VITE_TARGET === 'web' && <p>{t('webManagerDeleteUnit')}</p>}
      {count > 0 && <p>{formatCount(t('printersDeleteReturnHomeCount'), count)}</p>}
    </PrinterManagerDialog>}
  </>;
}

function UnitDialog({ printer, unit, actions, onClose, onChanged }: {
  printer: Printer; unit: MaterialUnit | null; actions: PrintersState; onClose: () => void; onChanged: () => void;
}) {
  const t = useT();
  const [kind, setKind] = useState<UnitKind>(unit?.kind ?? 'bambu_ams');
  const [name, setName] = useState(unit?.name ?? suggestUnitName(printer, 'bambu_ams', 'AMS'));
  const [slots, setSlots] = useState(unit?.slotCount ?? 4);
  return <PrinterManagerDialog title={unit ? t('pmEdit') : t('printersAddUnitButton')} onClose={onClose}
    submitLabel={unit ? t('printersSave') : t('printersAddUnitButton')} onSubmit={async () => {
      if (unit) await actions.updateUnit(unit.id, name.trim(), kind === 'custom' ? slots : null, unit && kind !== unit.kind ? kind : undefined);
      else await actions.addUnit(printer.id, kind, name.trim(), kind === 'custom' ? slots : null);
      onChanged();
    }}>
    {!unit && <div role="group" aria-label={t('pmKind')} className="flex flex-wrap gap-2">{UNIT_TEMPLATES.map(template =>
      <button type="button" key={template.kind} className={`${pmButton} ${kind === template.kind ? 'border-[var(--accent)] text-[var(--accent)]' : ''}`} aria-pressed={kind === template.kind} onClick={() => {
        setKind(template.kind);
        setName(suggestUnitName(printer, template.kind, template.defaultName || t(KIND_LABEL[template.kind])));
        setSlots(template.slotCount ?? 4);
      }}>{t(KIND_LABEL[template.kind])} · {template.slotCount ?? '1–16'}</button>)}</div>}
    {unit && BAMBU_AMS_FAMILY.includes(unit.kind) && <label>{t('pmKind')}
      <Select className={pmField} value={kind} onValueChange={value => setKind(value as UnitKind)}>
        {BAMBU_AMS_FAMILY.map(k => <option key={k} value={k}>{t(KIND_LABEL[k])}</option>)}
      </Select>
      <small className="block text-[var(--ink-3)]">{t('printersUnitTypeKeepHint')}</small></label>}
    <label>{t('pmName')}<input spellCheck={false} autoCorrect="off" autoCapitalize="off" required maxLength={60} className={pmField} value={name} onChange={e => setName(e.target.value)} /></label>
    {kind === 'custom' && <label>{t('printersSlotsLabel')}<input type="number" required min={1} max={16} step={1}
      className={pmField} value={slots} onChange={e => setSlots(Number(e.target.value))} /></label>}
    {import.meta.env.VITE_TARGET === 'web' && unit && kind === 'custom' && slots < unit.slotCount && <p role="status">{t('webManagerShrinkUnit')}</p>}
    <p className="text-[var(--ink-3)]">{t('pmUnitsHint')}</p>
  </PrinterManagerDialog>;
}
