import { usePrintTechnology } from '../hooks/PrintTechnologyContext';
import { lockedKind, showsKind } from '../lib/printTechnology';
import { canEditMetadata, useCanEditMetadata } from '../lib/webSession';
import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from 'react';
import { invoke } from '../lib/transport';
import { useLanguage, useT, useFormatCount } from '../i18n/LanguageContext';
import { toAppError, type AppError } from '../lib/errors';
import { ErrorText } from '../diagnostics/ErrorText';
import { listPrinterHistory, type NewPrinterSetup } from '../lib/api/printers';
import { preparePrinterImage } from '../lib/printerImage';
import { sourceHost } from '../lib/sourceHost';
import { isSafeHttpUrl } from '../lib/safeUrl';
import { ExternalLink } from './ExternalLink';
import { parseDecimalInput } from '../lib/decimalInput';
import type { FilamentSpool, NozzleMaterial, Printer, PrinterDetails, PrinterHistoryJob, PrinterKind, PrinterNavigation } from '../types';
import type { PrintersState } from '../hooks/usePrinters';
import type { PrinterLinkState } from '../hooks/usePrinterLink';
import { usePrinterReorder } from '../hooks/usePrinterReorder';
import { PrinterConnectionSection } from './PrinterConnectionSection';
import { PrinterLinkControl } from './PrinterLinkControl';
import { PrinterUnitsSection } from './PrinterUnitsSection';
import { PrinterHistoryTable } from './PrinterHistoryTable';
import { PrinterStatistics } from './PrinterStatistics';
import { printerImageUrl, templatePackImage, usePackImages } from '../lib/printerPackImage';
import { groupTemplates, templateId, templateModel, templateName, PRINTER_TEMPLATES, type PrinterTemplate } from '../lib/printerTemplates';
import { UNIT_TEMPLATES } from '../lib/filamentColors';
import { PrinterManagerDialog, pmButton, pmField } from './PrinterManagerDialog';
import { SegmentedControl } from './SegmentedControl';
import { Icon } from './Icon';
import { PrinterStatusBadge, printerStatus, printerStatusColors } from './PrinterStatusBadge';

const NOZZLE_MATERIAL_OPTIONS = [
  ['unknown', 'pmNozzleMaterialUnknown'], ['brass', 'pmNozzleMaterialBrass'], ['hardened_steel', 'pmNozzleMaterialHardenedSteel'],
  ['tungsten_carbide', 'pmNozzleMaterialTungstenCarbide'], ['ruby', 'pmNozzleMaterialRuby'],
] as const satisfies readonly (readonly [NozzleMaterial, string])[];

interface Props {
  printers: PrintersState;
  printerLink: PrinterLinkState;
  printerId?: string;
  onMaterial: (context: PrinterNavigation) => void;
}

function Card({ title, aside, children, busy }: {
  title: string; aside?: ReactNode; children: ReactNode; busy?: boolean;
}) {
  return <section aria-busy={busy} className="min-w-0 rounded-lg border border-[var(--line)] bg-[var(--panel)] overflow-hidden">
    <h2 className="px-[18px] pt-3.5 text-title font-bold flex items-center gap-2">
      {title}
      {aside != null && <span aria-hidden="true" className="ml-auto tabular-nums text-[var(--ink-3)] text-caption font-normal">{aside}</span>}
    </h2>
    <div className="p-3.5 flex flex-col gap-2.5">{children}</div>
  </section>;
}

export function PrinterManagerView({ printers: state, printerLink, printerId, onMaterial }: Props) {
  const t = useT();
  const canEdit = useCanEditMetadata();
  const [selected, setSelected] = useState<string | undefined>(printerId);
  const [adding, setAdding] = useState(false);
  useEffect(() => { setSelected(printerId); }, [printerId]);
  // Hidden kinds stay in the catalog and in the saved order; they are only not listed.
  const technology = usePrintTechnology().technology;
  const listed = useMemo(() => state.printers.filter(p => showsKind(technology, p.kind)), [state.printers, technology]);
  const printer = listed.find(p => p.id === selected) ?? listed[0];
  const order = usePrinterReorder(state.printers.map(p => p.id), state.reorderPrinters, listed.map(p => p.id));
  const [open, setOpen] = useState(false);
  const menuRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (event: KeyboardEvent) => {
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      if (event.key === 'Escape' && !event.defaultPrevented) { setOpen(false); menuRef.current?.focus(); }
    };
    document.addEventListener('keydown', close);
    return () => document.removeEventListener('keydown', close);
  }, [open]);
  return <div aria-label={t('railPrinters')} data-list-open={open} className="relative flex-1 min-w-0 min-h-0 grid grid-cols-[var(--pm-master-width)_minmax(0,1fr)] text-body">
    {open && <button aria-label={t('pmToggleList')} className="absolute inset-0 left-[300px] z-20 bg-[var(--scrim)] min-[1024px]:hidden"
      onClick={() => { setOpen(false); menuRef.current?.focus(); }} />}
    <aside aria-label={t('pmPrinters')} data-collapsed={!open}
      className={`group col-start-1 row-start-1 min-h-0 min-w-0 flex flex-col border-r border-[var(--line)] bg-[var(--panel)] ${open ? 'max-[1023px]:absolute max-[1023px]:inset-y-0 max-[1023px]:left-0 max-[1023px]:w-[300px] max-[1023px]:z-30 max-[1023px]:[box-shadow:var(--shadow)]' : ''}`}>
      <div className="flex items-center gap-2 p-3 max-[1023px]:group-data-[collapsed=true]:justify-center">
        <button type="button" ref={menuRef} aria-label={t('pmToggleList')} aria-expanded={open} className={`${pmButton} min-[1024px]:hidden !px-2`} onClick={() => setOpen(!open)}><Icon name={open ? 'collapse-all' : 'expand-all'} /></button>
        <h2 className="flex-1 ui-label text-[var(--ink-3)] max-[1023px]:group-data-[collapsed=true]:hidden">{t('pmPrinters')}</h2>
        <span className="text-[var(--ink-3)] max-[1023px]:group-data-[collapsed=true]:hidden">{listed.length}</span>
        <button type="button" className={`${pmButton} !px-2 max-[1023px]:group-data-[collapsed=true]:hidden`} aria-label={t('pmAddPrinter')} title={t('pmAddPrinter')} disabled={!canEdit} onClick={() => { if (canEditMetadata()) setAdding(true); }}><Icon name="plus" size={14} /></button>
      </div>
      <ul className="flex-1 min-h-0 overflow-auto px-2 space-y-0.5">
        {listed.map((p, index) => {
          const conn = printerLink.connections.find(c => c.printerId === p.id);
          const status = printerStatus(p, printerLink.enabled, conn);
          const active = printer?.id === p.id;
          return <li key={p.id} onMouseEnter={() => order.enter(p.id)}
            className={`group/item rounded-lg border flex items-center ${active ? 'border-[var(--sel-line)] bg-[var(--sel)] hover:bg-[var(--panel-2)]' : order.over === p.id ? 'border-[var(--sel-line)] bg-[var(--panel-2)]' : 'border-transparent hover:bg-[var(--panel-2)]'}`}>
            <div className="flex w-full items-center">
              <button className={`px-1 py-3 cursor-grab text-[var(--ink-3)] focus-visible:outline-2 focus-visible:opacity-100 group-hover/item:opacity-80 max-[1023px]:group-data-[collapsed=true]:hidden ${active ? 'opacity-80' : 'opacity-0'}`}
                disabled={!canEdit} aria-label={`${t('printersReorderHint')} ${p.name}`} onMouseDown={e => { if (e.button === 0) order.begin(e, p.id); }} onKeyDown={e => order.key(e, p.id)}>⋮⋮</button>
              <button aria-current={active ? 'true' : undefined} title={`${p.name} · ${t(status)}`} aria-label={`${p.name} ${t(status)}`}
                className="relative text-left flex flex-1 min-w-0 items-center gap-2.5 p-2 focus-visible:outline-2 focus-visible:outline-[var(--accent)] max-[1023px]:group-data-[collapsed=true]:justify-center"
                onKeyDown={e => {
                  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
                  e.preventDefault();
                  const next = listed[index + (e.key === 'ArrowDown' ? 1 : -1)];
                  if (next) {
                    setSelected(next.id);
                    const entries = e.currentTarget.closest('ul')?.querySelectorAll<HTMLButtonElement>('button[title]');
                    entries?.[index + (e.key === 'ArrowDown' ? 1 : -1)]?.focus();
                  }
                }} onClick={() => { setSelected(p.id); setOpen(false); }}>
                <PrinterThumb printer={p} size={44} />
                <span className="min-w-0 flex-1 max-[1023px]:group-data-[collapsed=true]:hidden">
                  <b className="block truncate">{p.name}</b>
                  <span className="flex flex-col items-start gap-1 mt-1 min-w-0"><PrinterStatusBadge status={status} />
                    <span className="break-words text-caption text-[var(--ink-3)]">{p.kind === 'resin' ? t('spoolKindResin') : conn?.address ? <span className="font-code">{conn.address}</span> : t('pmNoConnection')}</span>
                  </span>
                </span>
                <span aria-hidden="true" className={`hidden max-[1023px]:group-data-[collapsed=true]:block absolute right-1 top-1 rounded-full w-2 h-2 ${printerStatusColors[status]}`}><span className="block w-full h-full rounded-full bg-current" /></span>
              </button>
            </div>
          </li>;
        })}
      </ul>
      <footer className="border-t border-[var(--line)] p-3 max-[1023px]:group-data-[collapsed=true]:px-0"><PrinterLinkControl link={printerLink} /></footer>
    </aside>
    <main className="col-start-2 row-start-1 min-w-0 min-h-0 scrollbar-stable overflow-x-auto overflow-y-scroll p-4 min-[1400px]:px-6">
      {state.error && <div role="alert" className="p-3 text-[var(--crit)]"><ErrorText error={state.error} /></div>}
      {!printer ? <section className="rounded-lg border border-[var(--line)] bg-[var(--panel)] flex flex-col items-center gap-4 px-3.5 py-10 text-center">
        <Icon name="printer" size={24} /><h1 className="font-bold">{t('pmEmptyTitle')}</h1>
        <p className="max-w-lg text-[var(--ink-3)]">{t('pmEmptyBody')}</p>
        <button className={pmButton} disabled={!canEdit} onClick={() => { if (canEditMetadata()) setAdding(true); }} aria-label={t('pmAddFirst')}><Icon name="plus" size={14} /> {t('pmAddFirst').replace(/^\+\s*/, '')}</button>
      </section> : <div className="min-w-0 flex flex-col gap-4 max-w-[1500px]">
        <PrinterDetail key={printer.id} printer={printer} state={state} link={printerLink} onMaterial={onMaterial} />
        <PrinterStatistics printers={listed} printerId={printer.id} refreshKey={printerLink.jobs} />
      </div>}
    </main>
    {canEdit && adding && <AddPrinter state={state} onClose={() => setAdding(false)} onAdded={id => { setSelected(id); setOpen(false); }} />}
  </div>;
}

function AddPrinter({ state, onClose, onAdded }: { state: PrintersState; onClose: () => void; onAdded: (id: string) => void }) {
  const t = useT();
  const [name, setName] = useState('');
  // A printer of a hidden kind would vanish right after it is added.
  const locked = lockedKind(usePrintTechnology().technology);
  const [chosenKind, setKind] = useState<PrinterKind>('filament');
  const [template, setTemplate] = useState<PrinterTemplate | null>(null);
  const [query, setQuery] = useState('');
  const [autoName, setAutoName] = useState('');
  const kind = locked ?? template?.kind ?? chosenKind;
  const groups = useMemo(() => groupTemplates(query, locked), [query, locked]);
  const searchId = useId();
  const pick = (id: string) => {
    const tpl = PRINTER_TEMPLATES.find(x => templateId(x) === id) ?? null;
    setTemplate(tpl);
    if (!tpl) return;
    setKind(tpl.kind);
    // Replace the name only while the user has not typed an own one.
    if (name.trim() === '' || name === autoName) { setName(templateName(tpl)); setAutoName(templateName(tpl)); }
  };
  const kindLabel = (k: PrinterKind) => t(k === 'resin' ? 'pmTemplateCategoryResin' : 'pmTemplateCategoryFilament');
  return <PrinterManagerDialog title={t('pmAddPrinter')} onClose={onClose} submitLabel={t('printersAddPrinterButton')}
    onSubmit={async () => {
      // Printer, details and units go to the backend in one step: a refused part creates nothing.
      const setup: NewPrinterSetup | undefined = template && template.kind === kind ? {
        details: { manufacturer: template.manufacturer, model: templateModel(template), nozzleMm: null,
          bedXMm: template.bedXMm, bedYMm: template.bedYMm, bedZMm: template.bedZMm, ...(template.bedShape ? { bedShape: template.bedShape } : {}) },
        units: template.units.flatMap(unitKind => {
          const unitTemplate = UNIT_TEMPLATES.find(u => u.kind === unitKind);
          return unitTemplate ? [{ kind: unitKind, name: unitTemplate.defaultName, slotCount: unitTemplate.slotCount }] : [];
        }),
      } : undefined;
      const p = await state.addPrinter(name.trim(), t(kind === 'resin' ? 'printersKindResinVat' : 'printersKindExternal'), kind, setup);
      onAdded(p.id);
    }}>
    <div className="flex flex-col gap-1">
      <label htmlFor={searchId}>{t('pmTemplate')}</label>
      <input id={searchId} type="search" spellCheck={false} autoCorrect="off" autoCapitalize="off" className={pmField} value={query} placeholder={t('pmTemplateSearch')} onChange={e => setQuery(e.target.value)} />
      <select size={7} aria-label={t('pmTemplate')} className={pmField} value={template ? templateId(template) : ''} onChange={e => pick(e.target.value)}>
        <option value="">{t('pmTemplateNone')}</option>
        {groups.map(g => <optgroup key={`${g.kind}|${g.manufacturer}`} label={`${kindLabel(g.kind)}: ${g.manufacturer}`}>
          {g.items.map(item => <option key={templateId(item)} value={templateId(item)}>{item.model}</option>)}
        </optgroup>)}
      </select>
      <span role="status" className="text-caption text-[var(--ink-3)]">{groups.length === 0 ? t('pmTemplateNoMatch') : t('pmTemplateHint')}</span>
      {template && <TemplateInfo template={template} />}
    </div>
    <label>{t('pmName')}<input spellCheck={false} autoCorrect="off" autoCapitalize="off" required maxLength={60} pattern=".*\S.*" className={pmField} value={name} onChange={e => setName(e.target.value)} /></label>
    {!locked && <SegmentedControl label={t('pmKind')} value={kind} onChange={k => { setKind(k); if (template && template.kind !== k) setTemplate(null); }} options={[
      { value: 'filament', label: t('spoolKindFilament') }, { value: 'resin', label: t('spoolKindResin') },
    ]} />}
  </PrinterManagerDialog>;
}

/** Where the values of the chosen template come from, and the remark of the check (written in German, so only shown in German). */
function TemplateInfo({ template }: { template: PrinterTemplate }) {
  usePackImages(); // Renders again when an installed pack's picture arrives.
  const preview = templatePackImage(template);
  const t = useT();
  const { language } = useLanguage();
  const host = sourceHost(template.source);
  const note = language === 'de' ? template.note : null;
  const volume = [template.bedXMm, template.bedYMm, template.bedZMm];
  const sized = volume.every(v => v !== null);
  if (!sized && !template.source && !note && !preview) return null;
  return <div data-testid="template-info" className="flex flex-col gap-0.5 text-caption text-[var(--ink-3)]">
    {sized && <span>{t('pmTemplateVolume')} {volume.map(v => v!.toLocaleString(language)).join(' × ')} mm</span>}
    {preview && <img src={preview} alt="" width={64} height={64} style={{ width: 64, height: 64 }} className="rounded-lg border border-[var(--line)] bg-[var(--panel)] object-cover" />}
    {template.source && <span>{t('pmTemplateSource')}: {isSafeHttpUrl(template.source)
      ? <ExternalLink url={template.source} label={host ?? template.source} title={template.source} className="text-[var(--accent)] hover:underline">{host ?? template.source}</ExternalLink>
      : template.source}</span>}
    {note && <span>{t('pmTemplateNote')}: {note}</span>}
  </div>;
}

/** Own photo of a printer, else the bundled picture of its template (if any), else the neutral symbol of its kind. The photo is cropped to a square. */
function PrinterThumb({ printer, size, alt = '' }: { printer: Printer; size: number; alt?: string }) {
  usePackImages();
  const box = 'shrink-0 rounded-lg border border-[var(--line)] bg-[var(--panel)] overflow-hidden';
  const image = printerImageUrl(printer);
  return image
    ? <img src={image} alt={alt} width={size} height={size} style={{ width: size, height: size }} className={`${box} object-cover`} />
    : <span aria-hidden="true" style={{ width: size, height: size }} className={`${box} grid place-items-center text-[var(--ink-2)]`}><Icon name={printer.kind === 'resin' ? 'resin' : 'printer'} size={size >= 64 ? 32 : 24} /></span>;
}

function PrinterDetail({ printer, state, link, onMaterial }: {
  printer: Printer; state: PrintersState; link: PrinterLinkState; onMaterial: Props['onMaterial'];
}) {
  usePackImages();
  const t = useT();
  const canEdit = useCanEditMetadata();
  const formatCount = useFormatCount();
  const [spools, setSpools] = useState<FilamentSpool[]>([]);
  const [jobs, setJobs] = useState<PrinterHistoryJob[]>([]);
  const [spoolsReady, setSpoolsReady] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [revision, setRevision] = useState(0);
  const [deleting, setDeleting] = useState(false);
  useEffect(() => {
    let active = true;
    setError(null);
    Promise.all([invoke<FilamentSpool[]>('list_filament_spools'), listPrinterHistory(printer.id)])
      .then(([s, j]) => { if (active) { setSpools(s); setJobs(j); setSpoolsReady(true); } })
      .catch(e => { if (active) setError(toAppError(e)); });
    return () => { active = false; };
  }, [printer.id, revision, link.jobs]);
  const count = spools.filter(s => printer.units.some(u => u.id === s.unitId)).length;
  const connection = link.connections.find(c => c.printerId === printer.id);
  return <div className="min-w-0 grid grid-cols-1 min-[1320px]:grid-cols-2 gap-4 items-start max-w-[1500px]">
    {error && <div role="alert" className="p-3 text-[var(--crit)] min-[1320px]:col-span-2"><ErrorText error={error} /></div>}
    <General printer={printer} state={state} header={<>
      <PrinterThumb printer={printer} size={printerImageUrl(printer) ? 96 : 48} alt={t('pmImageAlt').replace('{name}', printer.name)} />
      <div className="flex-1 min-w-0"><h1 className="text-heading font-bold break-words">{printer.name}</h1>
        <div className="mt-1.5 flex flex-wrap items-center gap-3 text-[var(--ink-2)]">
          <span>{t(printer.kind === 'resin' ? 'spoolKindResin' : 'spoolKindFilament')}</span>
          {connection && printer.kind !== 'resin' && <><span>{t('printerConnectionTypeMoonraker')}</span><span className="font-code text-small">{connection.address}</span></>}
          <PrinterStatusBadge status={printerStatus(printer, link.enabled, connection)} />
        </div>
        <PrinterPhotoControls printer={printer} state={state} />
      </div>
    </>} deleteAction={<button type="button" className={`${pmButton} !border-transparent hover:bg-[var(--panel-2)] text-[var(--crit)] max-[639px]:w-full`} disabled={!canEdit || !spoolsReady} onClick={() => setDeleting(true)}>{t('pmDeletePrinter')}</button>} />
    <Card title={t('pmConnection')}>
      {printer.kind === 'resin' ? <div className="rounded-lg border border-[var(--line)] bg-[var(--panel-2)] p-3"><b>{t('pmNotLinked')}</b><p>{t('pmResinNoConnection')}</p></div> :
        <PrinterConnectionSection printerId={printer.id} link={link} connection={connection ?? null} />}
      <p className="text-[var(--ink-3)]">{t('pmFutureConnections')}</p>
    </Card>
    <Card title={t('pmUnits')} busy={!spoolsReady} aside={formatCount(t('printersUnitSlotCount'), printer.units.reduce((n, u) => n + u.slotCount, 0))}>
      {spoolsReady && <PrinterUnitsSection printer={printer} spools={spools} actions={state}
        onChanged={() => setRevision(n => n + 1)} onMaterial={() => onMaterial({ printerId: printer.id })} />}
    </Card>
    {jobs.length > 0 && <Card title={t('pmJobs')}>
      <PrinterHistoryTable printerId={printer.id} jobs={jobs} link={link} onMaterial={onMaterial} onChanged={() => setRevision(n => n + 1)} />
    </Card>}
    {canEdit && deleting && <PrinterManagerDialog title={t('printersDeletePrinterConfirm').replace('{name}', printer.name)} onClose={() => setDeleting(false)}
      submitLabel={t('pmDeletePrinter')} onSubmit={async () => { await state.deletePrinter(printer.id); await link.refresh(); }}>
      {import.meta.env.VITE_TARGET === 'web' && <p>{t('webManagerDeletePrinter')}</p>}
      {count > 0 && <p>{formatCount(t('printersDeleteReturnHomeCount'), count)}</p>}
    </PrinterManagerDialog>}
  </div>;
}

function General({ printer, state, header, deleteAction }: { printer: Printer; state: PrintersState; header: ReactNode; deleteAction: ReactNode }) {
  const t = useT();
  const canEdit = useCanEditMetadata();
  const formId = useId();
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState(printer.name);
  const { language } = useLanguage();
  const numberText = (value: number | null) => value === null ? '' : new Intl.NumberFormat(language, { useGrouping: false, maximumFractionDigits: 10 }).format(value);
  const initial = () => ({ manufacturer: printer.manufacturer ?? '', model: printer.model ?? '', nozzleMm: numberText(printer.nozzleMm), nozzleMaterial: printer.nozzleMaterial ?? 'unknown', bedXMm: numberText(printer.bedXMm), bedYMm: numberText(printer.bedYMm), bedZMm: numberText(printer.bedZMm) });
  const [draft, setDraft] = useState(initial);
  type NumericField = 'nozzleMm' | 'bedXMm' | 'bedYMm' | 'bedZMm';
  const [validation, setValidation] = useState<Partial<Record<NumericField, string>>>({});
  const numericRefs = useRef<Partial<Record<NumericField, HTMLInputElement | null>>>({});
  const numericProps = (key: NumericField) => ({
    ref: (node: HTMLInputElement | null) => { numericRefs.current[key] = node; },
    inputMode: 'decimal' as const,
    'aria-invalid': validation[key] ? true : undefined,
    'aria-describedby': validation[key] ? `${formId}-${key}-error` : undefined,
  });
  const fieldError = (key: NumericField) => validation[key]
    ? <span id={`${formId}-${key}-error`} role="alert" className="block max-w-[28ch] mt-1 text-caption text-[var(--crit)]">{validation[key]}</span>
    : null;
  const [error, setError] = useState<AppError | null>(null);
  const reset = () => { setName(printer.name); setDraft(initial()); setValidation({}); setError(null); };
  const displayed = editing ? draft : initial();
  const field = (key: keyof typeof draft, label: string) => <label className="min-w-0">{label}<input spellCheck={false} autoCorrect="off" autoCapitalize="off" maxLength={120} className={pmField} value={displayed[key]} readOnly={!canEdit || !editing} onChange={e => setDraft({ ...draft, [key]: e.target.value })} /></label>;
  return <>
    <header data-testid="printer-detail-header" className="flex flex-wrap items-center gap-4 min-[1320px]:col-span-2">
      {header}
      <div className="ml-auto flex flex-wrap gap-2 max-[639px]:w-full">{editing ? <>
        <button key="save" form={formId} type="submit" className={`${pmButton} max-[639px]:w-full`} disabled={busy || !canEdit}>{t('printersSave')}</button>
        <button key="cancel" type="button" className={`${pmButton} max-[639px]:w-full`} disabled={busy || !canEdit} onClick={() => { reset(); setEditing(false); }}>{t('printersCancel')}</button>
      </> : <>{/* Own key: without it React reuses the same <button> for "Edit" and the submit "Save" at the same position, and the browser then runs the new submit behaviour for the very click that opened the form, which saves and closes it at once. */}<button key="edit" disabled={!canEdit} type="button" className={`${pmButton} max-[639px]:w-full`} onClick={() => { reset(); setEditing(true); }}>{t('pmEdit')}</button>{deleteAction}</>}</div>
    </header>
    <Card title={t('pmHardware')}>
    <form id={formId} onSubmit={async e => {
    e.preventDefault();
    if (!canEditMetadata() || !editing || busy) return;
    const numeric = (s: string) => s.trim() === '' ? null : parseDecimalInput(s);
    const details: PrinterDetails = { manufacturer: draft.manufacturer.trim() || null, model: draft.model.trim() || null,
      nozzleMm: numeric(draft.nozzleMm), bedXMm: numeric(draft.bedXMm), bedYMm: numeric(draft.bedYMm), bedZMm: numeric(draft.bedZMm),
      // Carry the bed shape and keep-out zones through so saving the other fields never resets them.
      // Unknown is the default on the backend, so it is simply left out.
      ...(draft.nozzleMaterial !== 'unknown' ? { nozzleMaterial: draft.nozzleMaterial } : {}),
      ...(printer.bedShape ? { bedShape: printer.bedShape } : {}), ...(printer.keepOuts ? { keepOuts: printer.keepOuts.map(({ name, outline }) => ({ name, outline })) } : {}) };
    const invalid = (n: number | null, min: number, max: number) => n !== null && (!Number.isFinite(n) || n < min || n > max);
    const errors: Partial<Record<NumericField, string>> = {};
    if (printer.kind === 'filament' && invalid(details.nozzleMm, 0.1, 2)) errors.nozzleMm = t('pmInvalidNozzle');
    for (const key of ['bedXMm', 'bedYMm', 'bedZMm'] as const) {
      if (invalid(details[key], 1, 2000)) errors[key] = t('pmInvalidBed');
    }
    setValidation(errors);
    const firstInvalid = (Object.keys(errors) as NumericField[])[0];
    if (firstInvalid) { numericRefs.current[firstInvalid]?.focus(); return; }
    setBusy(true); setValidation({}); setError(null);
    try { await state.updateDetails(printer.id, details); if (name.trim() !== printer.name) await state.renamePrinter(printer.id, name.trim()); setEditing(false); }
    catch (e) { setError(toAppError(e)); } finally { setBusy(false); }
  }}>
    <fieldset disabled={busy || !canEdit} className="grid grid-cols-1 sm:grid-cols-2 gap-3">
      <label>{t('pmName')}<input spellCheck={false} autoCorrect="off" autoCapitalize="off" required maxLength={60} pattern=".*\S.*" className={pmField} value={editing ? name : printer.name} readOnly={!canEdit || !editing} onChange={e => setName(e.target.value)} /></label>
      <div>{t('pmKind')}<div className="mt-1 px-2 py-1.5 rounded border border-[var(--line)] bg-[var(--panel-2)] text-[var(--ink-2)]">{t(printer.kind === 'resin' ? 'spoolKindResin' : 'spoolKindFilament')} {t('pmFixed')}</div></div>
      {field('manufacturer', t('pmManufacturer'))}{field('model', t('pmModel'))}
      <div className="sm:col-span-2 flex flex-wrap items-end gap-5 max-[639px]:flex-col max-[639px]:items-stretch">
        {printer.kind === 'filament' && <label className="min-w-0">{t('pmNozzle')}<div className="flex items-center gap-1.5"><span className="min-w-0 max-[639px]:flex-1"><input {...numericProps('nozzleMm')} aria-label={t('pmNozzle')} className={`${pmField} ${validation.nozzleMm ? '!border-[var(--crit)]' : ''} !w-[9ch] max-[639px]:!w-full text-right font-medium tabular-nums`} value={displayed.nozzleMm} readOnly={!canEdit || !editing} onChange={e => setDraft({ ...draft, nozzleMm: e.target.value })} />{fieldError('nozzleMm')}</span><span className="text-[var(--ink-3)] font-medium tabular-nums text-caption">mm</span></div></label>}
        {printer.kind === 'filament' && <label className="min-w-0">{t('pmNozzleMaterial')}<select aria-label={t('pmNozzleMaterial')} className={pmField} value={displayed.nozzleMaterial} disabled={!canEdit || !editing} onChange={e => setDraft({ ...draft, nozzleMaterial: e.target.value as NozzleMaterial })}>{NOZZLE_MATERIAL_OPTIONS.map(([value, key]) => <option key={value} value={value}>{t(key)}</option>)}</select></label>}
        <fieldset className="min-w-0"><legend>{t('pmBed')}</legend><div className="flex items-center gap-1.5 max-[639px]:flex-col max-[639px]:items-stretch">{(['bedXMm', 'bedYMm', 'bedZMm'] as const).map((key, i) => <span className="flex items-center gap-1.5 min-w-0" key={key}><span className="min-w-0 max-[639px]:flex-1"><input {...numericProps(key)} aria-label={`${t('pmBed')} ${'XYZ'[i]}`} className={`${pmField} ${validation[key] ? '!border-[var(--crit)]' : ''} !w-[9ch] max-[639px]:!w-full text-right font-medium tabular-nums`} value={displayed[key]} readOnly={!canEdit || !editing} onChange={e => setDraft({ ...draft, [key]: e.target.value })} />{fieldError(key)}</span>{i < 2 && <span className="text-[var(--ink-3)] max-[639px]:hidden">×</span>}</span>)}<span className="font-medium tabular-nums text-caption text-[var(--ink-3)]">mm</span></div></fieldset>
      </div>
    </fieldset>
    <p className="text-[var(--ink-3)] mt-3">{t('pmBedHint')}</p>
    {printer.kind === 'filament' && <p className="text-[var(--ink-3)] mt-1.5">{t('pmNozzleMaterialHint')}</p>}
    {error && <div role="alert"><ErrorText error={error} /></div>}
  </form>
  </Card>
  </>;
}

/** Choose or remove the printer photo. Choosing replaces it at once; removing asks first, because the photo cannot be brought back. */
function PrinterPhotoControls({ printer, state }: { printer: Printer; state: PrintersState }) {
  const t = useT();
  const canEdit = useCanEditMetadata();
  const inputId = useId();
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [removing, setRemoving] = useState(false);
  useEffect(() => { setError(null); }, [printer.id]);
  const choose = async (file: File | undefined) => {
    if (!file || !canEditMetadata()) return;
    setBusy(true); setError(null);
    try { await state.setImage(printer.id, await preparePrinterImage(file)); }
    catch (e) { setError(toAppError(e)); } finally { setBusy(false); }
  };
  return <div className="mt-2 flex flex-col items-start gap-1.5">
    <div className="flex flex-wrap gap-2">
      {/* Let WebKit pass through the original format for signature validation instead of converting GIF to PNG. */}
      <input ref={input} id={inputId} type="file" accept="image/*" className="sr-only" tabIndex={-1} aria-hidden="true"
        onChange={e => { const file = e.target.files?.[0]; e.target.value = ''; void choose(file); }} />
      <button type="button" className={pmButton} disabled={!canEdit || busy} aria-describedby={`${inputId}-hint`} onClick={() => input.current?.click()}>{t(printer.image ? 'pmImageChange' : 'pmImageChoose')}</button>
      {printer.image && <button type="button" className={`${pmButton} !border-transparent hover:bg-[var(--panel-2)]`} disabled={!canEdit || busy} onClick={() => setRemoving(true)}>{t('pmImageRemove')}</button>}
    </div>
    <span id={`${inputId}-hint`} className="text-caption text-[var(--ink-3)]">{t('pmImageHint')}</span>
    {error && <div role="alert" className="text-[var(--crit)]"><ErrorText error={error} /></div>}
    {canEdit && removing && <PrinterManagerDialog title={t('pmImageRemoveQuestion').replace('{name}', printer.name)} onClose={() => setRemoving(false)}
      submitLabel={t('pmImageRemove')} onSubmit={async () => { setError(null); await state.setImage(printer.id, null); }}>
      <p>{t('pmImageRemoveBody')}</p>
    </PrinterManagerDialog>}
  </div>;
}
