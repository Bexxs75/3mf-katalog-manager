import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { FILAMENT_PALETTE, isValidColorHex } from '../../lib/filamentColors';
import { hexToRgb, type PaintMode } from '../../lib/paintMesh';
import { listFilamentSpools, listPrinters } from '../../lib/api/printers';
import { setAiPalette } from '../../lib/api/splitter';
import type { FilamentSpool, Printer } from '../../types';
import { catalogActionButton } from '../CatalogActionDialog';
import { Icon, type IconName } from '../Icon';
import { InvalidDecimalCount } from './DecimalField';
import { fieldClass, NumberField } from './ToolFields';
import { useToolAction } from './ToolAction';
import { FigureScopeContext } from './FigureScope';
import { useNumberFormat } from './useFormat';
import { fileResult, OperationStatus, useSplitOperation, type TextKey, type ToolProps } from './useSplitOperation';
import { filamentPrinters, printerPalette } from './printerPalette';
import { ANGLE_RANGE, BRUSH_RANGE, MAX_PAINT_SLOTS, paintingDifferences, usePaintStore, type PaintStore } from './paintStore';

const MODES: { id: PaintMode; label: TextKey; hint: TextKey; icon: IconName; key: string }[] = [
  { id: 'brush', label: 'splitPaintModeBrush', hint: 'splitPaintBrushHint', icon: 'paint-brush', key: 'b' },
  { id: 'bucket', label: 'splitPaintModeBucket', hint: 'splitPaintBucketHint', icon: 'paint-bucket', key: 'f' },
  { id: 'smart', label: 'splitPaintModeSmart', hint: 'splitPaintSmartHint', icon: 'paint-smart', key: 's' },
  { id: 'height_range', label: 'splitPaintModeHeight', hint: 'splitPaintHeightHint', icon: 'paint-height', key: 'h' },
];

const warningTexts: Record<string, TextKey> = { seed_missed: 'splitPaintSeedMissed', filament_colours_not_written: 'splitPaintColorsNotWritten', filament_list_created: 'splitPaintListCreated' };

/** Rough distance of two colours (RGB), so "add" proposes one that is not already there. */
function colorDistance(a: string, b: string) {
  const [x, y] = [hexToRgb(a), hexToRgb(b)];
  return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
}

/** The printer chosen last, for the next time the tool opens in this session. */
let lastPrinterId: string | null = null;

const swatchButton = 'relative w-11 h-11 shrink-0 rounded-[4px] border bg-[var(--panel)] cursor-pointer flex items-center justify-center focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--accent)]';

/** Moves the choice of a radio group with the arrow keys, Home and End. */
function arrowChoice<T>(event: KeyboardEvent, items: T[], current: number, pick: (item: T, index: number) => void) {
  const next = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? current + 1
    : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? current - 1
      : event.key === 'Home' ? 0 : event.key === 'End' ? items.length - 1 : null;
  if (next === null || !items.length) return;
  event.preventDefault();
  const index = (next + items.length) % items.length;
  pick(items[index], index);
  const group = event.currentTarget as HTMLElement;
  requestAnimationFrame(() => (group.querySelectorAll<HTMLElement>('[role="radio"]')[index])?.focus());
}

/** Adds a colour to the palette or changes one: the standard colours or an own one as hex. */
function ColorForm({ initial, editing, onCancel, onConfirm }: { initial: string; editing: boolean; onCancel: () => void; onConfirm: (hex: string) => void }) {
  const t = useT();
  const id = useId();
  const [color, setColor] = useState(initial);
  const [text, setText] = useState(initial.toUpperCase());
  const valid = isValidColorHex(text);
  const choose = (hex: string) => { setColor(hex); setText(hex.toUpperCase()); };
  const formRef = useRef<HTMLFormElement>(null);
  useEffect(() => { formRef.current?.scrollIntoView?.({ block: 'nearest' }); }, []);
  return <form ref={formRef} className="space-y-3 rounded-[4px] border border-[var(--line)] bg-[var(--panel-2)] p-3" aria-labelledby={`${id}-title`}
    onSubmit={e => { e.preventDefault(); if (valid) onConfirm(text.toLowerCase()); }}
    onKeyDown={e => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onCancel(); } }}>
    <p id={`${id}-title`} className="m-0 text-small font-semibold">{t(editing ? 'splitPaintEditColor' : 'splitPaintAddColor')}</p>
    <fieldset className="m-0 p-0 border-0 min-w-0">
      <legend className="sr-only">{t('splitPaintStandardColors')}</legend>
      <div className="grid grid-cols-8 gap-1.5">
        {FILAMENT_PALETTE.map(hex => <button key={hex} type="button" aria-label={hex.toUpperCase()} aria-pressed={color.toLowerCase() === hex.toLowerCase()}
          onClick={() => choose(hex)} title={hex.toUpperCase()}
          className={`aspect-square w-full rounded-full border cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--accent)] ${color.toLowerCase() === hex.toLowerCase() ? 'border-[var(--accent)] shadow-[0_0_0_2px_var(--accent)]' : 'border-[var(--line-strong)]'}`}
          style={{ backgroundColor: hex }} />)}
      </div>
    </fieldset>
    <div className="flex items-center gap-2">
      <span aria-hidden="true" className="w-6 h-6 shrink-0 rounded-full border border-[var(--line-strong)]" style={{ backgroundColor: valid ? text : 'transparent' }} />
      <label htmlFor={`${id}-hex`} className="flex-1 text-small">{t('splitPaintCustomColor')}</label>
      <input id={`${id}-hex`} className={`${fieldClass} w-24 font-mono`} value={text} maxLength={7} spellCheck={false} aria-invalid={!valid}
        aria-describedby={valid ? undefined : `${id}-bad`} onChange={e => { const v = e.target.value.startsWith('#') ? e.target.value : `#${e.target.value}`; setText(v); if (isValidColorHex(v)) setColor(v); }} />
    </div>
    {!valid && <p id={`${id}-bad`} className="m-0 text-caption text-[var(--crit)]">{t('splitPaintHexInvalid')}</p>}
    <div className="flex gap-2">
      <button type="button" className={`${catalogActionButton} flex-1`} onClick={onCancel}>{t('splitPaintCancel')}</button>
      <button type="submit" className={`${catalogActionButton} flex-1 border-[var(--accent)]`} disabled={!valid}>{t(editing ? 'splitPaintEditConfirm' : 'splitPaintAddConfirm')}</button>
    </div>
  </form>;
}

/**
 * The paint tool: palette, mode, its size and the history. Painting happens in the 3D view
 * ({@link PaintPreview}); the main button replays the strokes on the full model in the engine and
 * hands the new 3MF to the result (saved like every other result, the original stays).
 */
export function PaintPanel({ fileId, onResult, onBusy, store, active, simplified, sourceTriangles }: ToolProps & {
  store: PaintStore; active: boolean; simplified: boolean; sourceTriangles: number;
}) {
  return <FigureScopeContext.Provider value={undefined}><PaintPanelBody {...{ fileId, onResult, onBusy, store, active, simplified, sourceTriangles }} /></FigureScopeContext.Provider>;
}

function PaintPanelBody({ fileId, onResult, onBusy, store, active, simplified, sourceTriangles }: ToolProps & {
  store: PaintStore; active: boolean; simplified: boolean; sourceTriangles: number;
}) {
  const t = useT();
  const id = useId();
  usePaintStore(store);
  const operation = useSplitOperation(fileId, onBusy);
  const [form, setForm] = useState<null | 'add' | 'edit'>(null);
  // The colours of the loaded spools of the printer (Printer and filament manager); several printers: the user picks.
  const [printers, setPrinters] = useState<Printer[] | null>(null);
  const [spools, setSpools] = useState<FilamentSpool[]>([]);
  const [printerId, setPrinterId] = useState('');
  useEffect(() => {
    let current = true;
    Promise.all([listPrinters(), listFilamentSpools()]).then(([rows, list]) => {
      if (!current) return;
      const usable = Array.isArray(rows) ? filamentPrinters(rows) : [];
      setPrinters(usable);
      setSpools(Array.isArray(list) ? list : []);
      setPrinterId(usable.find(p => p.id === lastPrinterId)?.id ?? usable[0]?.id ?? '');
    }, () => { if (current) setPrinters([]); });
    return () => { current = false; };
  }, []);
  const printer = printers?.find(p => p.id === printerId);
  const palette = useMemo(() => (printer ? printerPalette(printer, spools) : []), [printer, spools]);
  useEffect(() => {
    if (!printers) return;
    // The same palette again changes nothing (the user's own edits of its colours stay).
    if (JSON.stringify(store.printerSlots) !== JSON.stringify(palette.length ? palette : null)) store.setPrinterSlots(palette.length ? palette : null);
    void (async () => {
      try { await setAiPalette(palette.length && printer ? printer.id : null, palette.map(s => ({ filament: s.filament, color: s.color, name: s.name }))); } catch { /* AI access is optional. */ }
    })();
  }, [store, printers, printer, palette]);
  const { settings, slots, mesh } = store;
  const slotIndex = Math.max(0, slots.findIndex(s => s.filament === settings.filament));
  const modeIndex = Math.max(0, MODES.findIndex(m => m.id === settings.mode));
  const height: [number, number] = [store.box.min[2], store.box.max[2]];
  const [invalidBandFields, setInvalidBandFields] = useState(0);
  const num = useNumberFormat();

  async function apply() {
    const strokes = store.strokes;
    const previewAreas = simplified ? null : store.areas();
    const palette = store.slots;
    const response = await operation.run('paint_apply', { strokes, filaments: store.filamentColors });
    if (!response) return;
    const result = fileResult(response);
    if (!result) return;
    const notes = [...new Set((response.result?.warnings ?? []).map(w => warningTexts[w]).filter((k): k is TextKey => !!k))];
    let paintDifferences;
    // The engine paints the full model; where that came out differently than the preview showed, say so.
    if (previewAreas && response.result?.objects) {
      const applied = new Map<number, number>();
      for (const object of response.result.objects) for (const f of object.filaments) applied.set(f.filament, (applied.get(f.filament) ?? 0) + f.areaMm2);
      paintDifferences = paintingDifferences(previewAreas, applied, strokes.map(stroke => stroke.color))
        .map(diff => {
          const slot = palette.find(slot => slot.filament === diff.filament);
          return { ...diff, color: slot?.color ?? store.colorOf(diff.filament), name: slot?.name };
        });
    }
    onResult({ ...result, notes, paintDifferences });
  }
  const embedded = useToolAction('paint', operation.busy || !store.dirty || !mesh, () => void apply());

  // Keys while the tool is open: 1–9 colour, B/F/S/H mode, Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y.
  const keys = useRef({ active, busy: operation.busy });
  keys.current = { active, busy: operation.busy };
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (!keys.current.active || keys.current.busy || event.defaultPrevented || event.isComposing || event.altKey) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest('[role="dialog"]')) return;
      const typing = target?.tagName === 'TEXTAREA' || (target?.tagName === 'INPUT' && !['range', 'radio', 'checkbox', 'button'].includes((target as HTMLInputElement).type));
      if (typing) return;
      const key = event.key.toLowerCase();
      if (event.ctrlKey || event.metaKey) {
        if (key === 'z' && !event.shiftKey) { event.preventDefault(); store.undo(); }
        else if ((key === 'z' && event.shiftKey) || key === 'y') { event.preventDefault(); store.redo(); }
        return;
      }
      if (/^[1-9]$/.test(event.key)) { event.preventDefault(); store.pickSlot(Number(event.key)); return; }
      const mode = MODES.find(m => m.key === key);
      if (mode && !event.shiftKey) { event.preventDefault(); store.set({ mode: mode.id }); }
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [store]);

  const current = slots[slotIndex];
  return <div className="space-y-4">
    <p className="m-0 text-small text-[var(--ink-2)]">{t('splitPaintIntro')}</p>
    <OperationStatus {...operation} />

    <section className="space-y-2" aria-labelledby={`${id}-colours`}>
      <div className="flex items-center justify-between gap-2">
        <h4 id={`${id}-colours`} className="m-0 text-small font-semibold">{t('splitPaintColor')}</h4>
        <button type="button" className="inline-flex items-center justify-center w-8 h-8 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] cursor-pointer hover:border-[var(--accent)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] disabled:opacity-40 disabled:cursor-default"
          aria-label={t('splitPaintEditColor')} title={t('splitPaintEditColor')} aria-expanded={form === 'edit'} onClick={() => setForm(form === 'edit' ? null : 'edit')}><Icon name="edit" size={16} /></button>
      </div>
      {printers && printers.length > 1 && <div className="space-y-1">
        <label htmlFor={`${id}-printer`} className="block text-small font-semibold">{t('splitPaintPrinter')}</label>
        <select id={`${id}-printer`} className={`${fieldClass} w-full`} value={printerId} onChange={e => { lastPrinterId = e.target.value; setPrinterId(e.target.value); }}>
          {printers.map(p => <option value={p.id} key={p.id}>{p.name}</option>)}
        </select>
      </div>}
      {printers?.length === 1 && <p className="m-0 text-small text-[var(--ink-2)]">{t('splitPaintPrinter')}: {printers[0].name}</p>}
      {printers && !palette.length && <p role="note" className="m-0 text-caption text-[var(--ink-2)]">{t('splitPaintNoSpools')}</p>}
      <div className="flex flex-wrap gap-2">
        <div role="radiogroup" aria-labelledby={`${id}-colours`} className="contents" onKeyDown={e => arrowChoice(e, slots, slotIndex, slot => store.set({ filament: slot.filament }))}>
          {slots.map((slot, index) => {
            const on = slot.filament === settings.filament;
            return <button key={slot.filament} type="button" role="radio" aria-checked={on} tabIndex={on ? 0 : -1}
              aria-label={t('splitPaintSlot').replace('{0}', String(slot.filament)).replace('{1}', slot.name ?? slot.color.toUpperCase())}
              title={`${index < 9 ? `${index + 1} · ` : ''}${slot.name ?? slot.color.toUpperCase()}`}
              onClick={() => store.set({ filament: slot.filament })}
              className={`${swatchButton} ${on ? 'border-[var(--accent)] shadow-[inset_0_0_0_1px_var(--accent)] bg-[var(--accent-soft)]' : 'border-[var(--line-strong)] hover:border-[var(--accent)]'}`}>
              <span aria-hidden="true" className="absolute left-1 top-0.5 text-caption font-semibold leading-none text-[var(--ink-2)] tabular-nums">{slot.filament}</span>
              <span aria-hidden="true" className="w-6 h-6 rounded-full border border-[var(--line-strong)]" style={{ backgroundColor: slot.color }} />
              {slot.fileColor && <span title={t('splitPaintFileColor').replace('{0}', slot.fileColor.toUpperCase())} className="absolute right-1 bottom-1 w-2.5 h-2.5 rounded-full border border-[var(--line-strong)]" style={{ backgroundColor: slot.fileColor }} />}
            </button>;
          })}
        </div>
        <button type="button" className={`${swatchButton} border-dashed border-[var(--line-strong)] text-[var(--ink-2)] hover:border-[var(--accent)] disabled:opacity-40 disabled:cursor-default`}
          aria-label={t('splitPaintAddColor')} title={t('splitPaintAddColor')} aria-expanded={form === 'add'} disabled={slots.length >= MAX_PAINT_SLOTS}
          onClick={() => setForm(form === 'add' ? null : 'add')}><Icon name="plus" size={18} /></button>
      </div>
      {form && <ColorForm key={form + settings.filament} editing={form === 'edit'}
        initial={form === 'edit' ? current?.color ?? '#2e86de' : FILAMENT_PALETTE.find(hex => slots.every(s => colorDistance(s.color, hex) > 80)) ?? '#2e86de'}
        onCancel={() => setForm(null)}
        onConfirm={hex => { if (form === 'edit' && current) store.editSlot(current.filament, hex); else store.addSlot(hex); setForm(null); }} />}
    </section>

    <section className="space-y-2" aria-labelledby={`${id}-mode`}>
      <h4 id={`${id}-mode`} className="m-0 text-small font-semibold">{t('splitPaintMode')}</h4>
      <div role="radiogroup" aria-labelledby={`${id}-mode`} className="grid grid-cols-2 gap-2" onKeyDown={e => arrowChoice(e, MODES, modeIndex, mode => store.set({ mode: mode.id }))}>
        {MODES.map(mode => {
          const on = settings.mode === mode.id;
          return <button key={mode.id} type="button" role="radio" aria-checked={on} tabIndex={on ? 0 : -1} title={`${t(mode.label)} (${mode.key.toUpperCase()})`}
            onClick={() => store.set({ mode: mode.id })}
            className={`min-h-[44px] px-2 py-1.5 flex flex-row items-center justify-start gap-2 rounded-[4px] border text-left text-small font-semibold leading-tight cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--accent)] ${on
              ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--ink)] shadow-[inset_0_0_0_1px_var(--accent)]'
              : 'border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-soft)]'}`}>
            <Icon name={mode.icon} size={24} strokeWidth={1.6} /><span className="min-w-0">{t(mode.label)}</span>
          </button>;
        })}
      </div>
      <p className="m-0 text-caption text-[var(--ink-2)]">{t(MODES[modeIndex].hint)}</p>
      {store.wholeObjectNote && settings.mode === 'bucket' && <div role="status" className="flex items-start gap-2 p-2 rounded-[4px] border border-[var(--line-strong)] bg-[var(--accent-soft)] text-caption text-[var(--ink)]">
        <p className="m-0 flex-1">{t('splitPaintWholeObjectNote')}</p>
        <button type="button" className={`${catalogActionButton} shrink-0`} onClick={() => store.set({ mode: 'smart' })}>{t('splitPaintWholeObjectSwitch')}</button>
        <button type="button" className="shrink-0 px-1 bg-transparent border-0 cursor-pointer text-[var(--ink-2)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]" aria-label={t('splitPaintWholeObjectDismiss')} title={t('splitPaintWholeObjectDismiss')} onClick={() => store.dismissWholeObjectNote()}>×</button>
      </div>}
      {settings.mode === 'brush' && <div className="space-y-1">
        <NumberField label={t('splitPaintBrushSize')} value={settings.brushMm} min={BRUSH_RANGE[0]} max={BRUSH_RANGE[1]} step={0.1} unit="mm" onChange={v => Number.isFinite(v) && store.set({ brushMm: v })} />
        <input type="range" aria-label={t('splitPaintBrushSize')} className="w-full accent-[var(--accent)]" min={BRUSH_RANGE[0]} max={BRUSH_RANGE[1]} step={0.1} value={settings.brushMm} onChange={e => store.set({ brushMm: Number(e.target.value) })} />
      </div>}
      {settings.mode === 'smart' && <div className="space-y-1">
        <NumberField label={t('splitPaintEdgeAngle')} value={settings.angleDeg} min={ANGLE_RANGE[0]} max={ANGLE_RANGE[1]} step={0.5} unit="°" describedBy={`${id}-steps`} onChange={v => Number.isFinite(v) && store.set({ angleDeg: v })} />
        <input type="range" aria-label={t('splitPaintEdgeAngle')} className="w-full accent-[var(--accent)]" min={ANGLE_RANGE[0]} max={ANGLE_RANGE[1]} step={0.5} aria-describedby={`${id}-steps`} value={settings.angleDeg} onChange={e => store.set({ angleDeg: Number(e.target.value) })} />
      </div>}
      {settings.mode === 'smart' && <p id={`${id}-steps`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitPaintStepsHint')}</p>}
      {settings.mode === 'height_range' && <div className="space-y-2">
        <InvalidDecimalCount.Provider value={setInvalidBandFields}>
          <NumberField label={t('splitPaintBandHeight')} value={settings.bandZ} min={Math.floor(height[0] * 10) / 10} max={Math.ceil(height[1] * 10) / 10} step={0.1} unit="mm" onChange={v => Number.isFinite(v) && store.set({ bandZ: v })} />
          <input type="range" aria-label={t('splitPaintBandHeight')} className="w-full accent-[var(--accent)]" min={height[0]} max={height[1]} step={0.1} value={settings.bandZ} onChange={e => store.set({ bandZ: Number(e.target.value) })} />
          <NumberField label={t('splitPaintBandThickness')} value={settings.bandMm} min={0.1} max={Math.max(0.1, Math.ceil((height[1] - height[0]) * 10) / 10)} step={0.1} unit="mm" onChange={v => Number.isFinite(v) && store.set({ bandMm: v })} />
        </InvalidDecimalCount.Provider>
        <button type="button" className={`${catalogActionButton} w-full inline-flex items-center justify-center gap-1.5`} disabled={!mesh || operation.busy || invalidBandFields > 0} onClick={() => store.band()}>
          <Icon name="paint-height" size={16} />{t('splitPaintBandApply')}</button>
      </div>}
    </section>

    <section className="space-y-2" aria-label={t('splitPaintHistory')}>
      <div className="flex items-center gap-2">
        <p className="m-0 flex-1 text-small tabular-nums" aria-live="polite">{store.steps ? t('splitPaintSteps').replace('{0}', String(store.steps)) : t('splitPaintNothing')}</p>
        <button type="button" className="inline-flex items-center justify-center w-8 h-8 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] cursor-pointer disabled:opacity-40 disabled:cursor-default focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
          aria-label={t('splitUndo')} title={`${t('splitUndo')} (Strg+Z)`} disabled={!store.canUndo || operation.busy} onClick={() => store.undo()}><Icon name="restore" size={16} /></button>
        <button type="button" className="inline-flex items-center justify-center w-8 h-8 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] cursor-pointer disabled:opacity-40 disabled:cursor-default focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
          aria-label={t('splitRedo')} title={`${t('splitRedo')} (Strg+Umschalt+Z)`} disabled={!store.canRedo || operation.busy} onClick={() => store.redo()}><Icon name="restore" size={16} className="-scale-x-100" /></button>
      </div>
      <button type="button" className={`${catalogActionButton} w-full`} disabled={!store.canUndo || operation.busy} onClick={() => store.reset()}>{t('splitPaintReset')}</button>
      {store.full && <p role="alert" className="m-0 text-caption text-[var(--crit)]">{t('splitPaintTooMany')}</p>}
    </section>

    <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitPaintKeys')}</p>
    {(simplified || mesh?.coarse) && <p role="note" className="m-0 text-caption text-[var(--ink-2)]">{t('splitPaintPreviewCoarse').replace('{0}', num(sourceTriangles, 0))}</p>}
    {!embedded && <button className={catalogActionButton} type="button" disabled={operation.busy || !store.dirty || !mesh} onClick={() => void apply()}>{t('splitPaintApply')}</button>}
  </div>;
}
