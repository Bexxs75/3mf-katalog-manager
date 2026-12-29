import { expectLiteralInput } from '../test/expectLiteralInput';
import { chooseSelect, selectOptions } from '../test/select';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));
import { usePrinters } from '../hooks/usePrinters';
import type { PrinterLinkState } from '../hooks/usePrinterLink';
import type { FilamentSpool, Printer, PrinterHistoryJob } from '../types';
import { PrinterManagerView } from './PrinterManagerView';
import { suggestUnitName } from './PrinterUnitsSection';
import { preparePrinterImage } from '../lib/printerImage';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('../lib/printerImage', () => ({ preparePrinterImage: vi.fn().mockResolvedValue('QUJD') }));
const details = { manufacturer: null, model: null, nozzleMm: null, bedXMm: null, bedYMm: null, bedZMm: null };
const a: Printer = { ...details, id: '1', name: 'Qidi', kind: 'filament', units: [
  { id: 'u1', printerId: '1', name: 'AMS A', kind: 'bambu_ams', slotCount: 4, bambuAmsIndex: 0 },
  { id: 'u2', printerId: '1', name: 'Holder', kind: 'external', slotCount: 1, bambuAmsIndex: null },
] };
const b: Printer = { ...details, id: '2', name: 'Saturn', kind: 'resin', units: [
  { id: 'vat', printerId: '2', name: 'Harzwanne', kind: 'resin_vat', slotCount: 1, bambuAmsIndex: null },
] };
const spool: FilamentSpool = {
    nozzleTempMin: null, nozzleTempMax: null, bedTempMin: null, bedTempMax: null, printSpeedMin: null, printSpeedMax: null, id: 's1', material: 'PLA', manufacturer: null, color: 'Rot', location: null,
  diameterMm: 1.75, originalWeightG: 1000, remainingWeightG: 600, price: null, imagePng: null,
  colorHex: '#ff0000', colorHexes: [], homeLocation: 'Regal', unitId: 'u1', slotIndex: 0, kind: 'filament' };
let list: Printer[];
let history: PrinterHistoryJob[];
const link = (): PrinterLinkState => ({ refreshKey: 0, refreshing: false, enabled: false, connections: [], jobs: [], error: null, unavailable: false,
  refresh: vi.fn().mockResolvedValue(undefined), setEnabled: vi.fn().mockResolvedValue(undefined),
  testConnection: vi.fn(), removeConnection: vi.fn(), clearApiKey: vi.fn(), includeOlderHistory: vi.fn(), syncNow: vi.fn(), ignoreJob: vi.fn(), confirmJobs: vi.fn(), previewJob: vi.fn() });

beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  list = [structuredClone(a), structuredClone(b)]; history = [];
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    const p = args as Record<string, unknown>;
    switch (cmd) {
      case 'list_printers': return structuredClone(list);
      case 'list_filament_spools': return [spool];
      case 'list_printer_history': return p.printerId === '1' ? history : [];
      case 'update_printer_details': Object.assign(list.find(x => x.id === p.id)!, p.details); return;
      case 'rename_printer': list.find(x => x.id === p.printerId)!.name = p.name as string; return;
      case 'delete_printer': list = list.filter(x => x.id !== p.printerId); return 1;
      case 'set_printer_image': list.find(x => x.id === p.printerId)!.image = p.imageBase64 ? `data:image/webp;base64,${p.imageBase64}` : null; return;
      case 'add_printer': { const next = { ...b, id: '3', name: p.name as string }; list.push(next); return next; }
      default: return;
    }
  });
});
function setup(printerId?: string, printerLink = link()) {
  const onMaterial = vi.fn();
  function Wrapper() {
    const printers = usePrinters();
    return <PrinterManagerView printers={printers} printerLink={printerLink} printerId={printerId} onMaterial={onMaterial} />;
  }
  render(<LanguageProvider><Wrapper /></LanguageProvider>);
  return { onMaterial, printerLink };
}
const general = () => screen.getByRole('heading', { name: 'Hardware & Bauraum' }).closest('section')!;
const units = () => screen.getByRole('heading', { name: 'Materialzuordnung' }).closest('section')!;

it('shows the empty state and creates a resin printer through the keyboard form', async () => {
  list = []; setup();
  fireEvent.click(await screen.findByRole('button', { name: '+ Ersten Drucker hinzufügen' }));
  const dialog = screen.getByRole('dialog');
  expect(dialog).toHaveAttribute('aria-modal', 'true');
  fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Resin new' } });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Resin' }));
  fireEvent.submit(dialog.querySelector('form')!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_printer', { name: 'Resin new', holderName: 'Harzwanne', kind: 'resin' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(await screen.findByText('Für Resin-Drucker gibt es noch keine Druckeranbindung.')).toBeInTheDocument();
});

it('creates a printer from a template: fills name, details and default units', async () => {
  list = []; setup();
  fireEvent.click(await screen.findByRole('button', { name: '+ Ersten Drucker hinzufügen' }));
  const dialog = screen.getByRole('dialog');
  fireEvent.change(within(dialog).getByRole('searchbox'), { target: { value: 'k2 plus' } });
  expectLiteralInput(within(dialog).getByRole('searchbox'));
  const listbox = within(dialog).getByRole('listbox', { name: 'Vorlage' });
  expect(within(listbox).getByRole('option', { name: 'Eigener Drucker (ohne Vorlage)' })).toBeInTheDocument();
  expect(within(listbox).getByRole('group', { name: 'Filament: Creality' })).toBeInTheDocument();
  fireEvent.change(listbox, { target: { value: within(listbox).getByRole('option', { name: 'K2 Plus' }).getAttribute('value') } });
  expect(within(dialog).getByLabelText('Name')).toHaveValue('Creality K2 Plus');
  expect(dialog).toHaveTextContent('Bauraum 350 × 350 × 350 mm');
  fireEvent.submit(dialog.querySelector('form')!);
  // One backend step: details and units travel with the printer, nothing is added afterwards.
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_printer', {
    name: 'Creality K2 Plus', holderName: 'Spulenhalter', kind: 'filament',
    details: expect.objectContaining({ manufacturer: 'Creality', model: 'K2 Plus', nozzleMm: null }),
    units: [{ kind: 'creality_cfs', name: 'CFS', slotCount: 4 }],
  }));
  expect(invoke).not.toHaveBeenCalledWith('update_printer_details', expect.anything());
  expect(invoke).not.toHaveBeenCalledWith('add_unit', expect.anything());
});

it('keeps a typed name when a template is chosen and shows a hint without matches', async () => {
  list = []; setup();
  fireEvent.click(await screen.findByRole('button', { name: '+ Ersten Drucker hinzufügen' }));
  const dialog = screen.getByRole('dialog');
  fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Mein Drucker' } });
  fireEvent.change(within(dialog).getByRole('searchbox'), { target: { value: 'zzzz-none' } });
  expect(within(dialog).getByRole('status')).toHaveTextContent('Keine Vorlage gefunden');
  fireEvent.change(within(dialog).getByRole('searchbox'), { target: { value: 'mk4s' } });
  const listbox = within(dialog).getByRole('listbox', { name: 'Vorlage' });
  fireEvent.change(listbox, { target: { value: within(listbox).getByRole('option', { name: 'MK4S' }).getAttribute('value') } });
  expect(within(dialog).getByLabelText('Name')).toHaveValue('Mein Drucker');
});

it('shows master, detail cards and read-only slots; selects the other printer', async () => {
  setup();
  await screen.findByTitle('1 · PLA · Rot');
  for (const title of ['Qidi', 'Hardware & Bauraum', 'Anbindung & Netzwerk', 'Materialzuordnung']) expect(screen.getByRole('heading', { name: title })).toBeInTheDocument();
  expect(screen.getByRole('button', { name: /Qidi Inaktiv/ })).toHaveAttribute('aria-current', 'true');
  expect(screen.queryByRole('button', { name: /1 · PLA/ })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: /Saturn Inaktiv/ }));
  expect(within(general()).getByLabelText('Name')).toHaveValue('Saturn');
  expect(screen.queryByLabelText('Düse')).toBeNull();
  expect(screen.getByText('Für Resin-Drucker gibt es noch keine Druckeranbindung.')).toBeInTheDocument();
  expect(screen.queryByRole('heading', { name: 'Letzte Drucke' })).toBeNull();
  expect(within(units()).queryByRole('button', { name: /Einheit hinzufügen/ })).toBeNull();
});

it('selects the navigation context and opens Material Manager with the same ID', async () => {
  const { onMaterial } = setup('2');
  fireEvent.click(await screen.findByRole('button', { name: 'Spulen im Material Manager einlegen →' }));
  expect(onMaterial).toHaveBeenCalledWith({ printerId: '2' });
});

it('replaces the Edit button by a new Save button element so the opening click cannot submit the form', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  const edit = within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' });
  fireEvent.click(edit);
  const save = screen.getByRole('button', { name: 'Speichern' });
  expect(save).not.toBe(edit);
  expect(edit.isConnected).toBe(false);
});

it('saves the nozzle material, leaves it out for unknown and shows a stored one', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  const header = () => within(screen.getByTestId('printer-detail-header'));
  fireEvent.click(header().getByRole('button', { name: 'Bearbeiten' }));
  expect(screen.getByLabelText('Düsenmaterial')).toHaveValue('unknown');
  fireEvent.change(screen.getByLabelText('Düsenmaterial'), { target: { value: 'brass' } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_printer_details', { id: '1', details: { ...details, nozzleMaterial: 'brass' } }));
  await waitFor(() => expect(header().getByRole('button', { name: 'Bearbeiten' })).toBeInTheDocument());
  expect(screen.getByLabelText('Düsenmaterial')).toHaveValue('brass');
  fireEvent.click(header().getByRole('button', { name: 'Bearbeiten' }));
  fireEvent.change(screen.getByLabelText('Düsenmaterial'), { target: { value: 'unknown' } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('update_printer_details', { id: '1', details }));
});

it('validates nozzle and bed limits, saves all fields and renames, then allows clearing', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  const input = (name: string, value: string) => fireEvent.change(screen.getByLabelText(name), { target: { value } });
  input('Düse', '2,1');
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  expect(screen.getByRole('alert')).toHaveTextContent('Düse muss zwischen 0,1 und 2,0 mm liegen.');
  expect(invoke).not.toHaveBeenCalledWith('update_printer_details', expect.anything());
  input('Düse', '0,4'); input('Bauraum X × Y × Z X', '0');
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  expect(screen.getByRole('alert')).toHaveTextContent('Bauraum muss je Achse');
  input('Name', 'Qidi Plus'); input('Hersteller', ' Qidi '); input('Modell', 'Plus4');
  input('Bauraum X × Y × Z X', '305'); input('Bauraum X × Y × Z Y', '305'); input('Bauraum X × Y × Z Z', '280');
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_printer_details', { id: '1', details: { manufacturer: 'Qidi', model: 'Plus4', nozzleMm: 0.4, bedXMm: 305, bedYMm: 305, bedZMm: 280 } }));
  await waitFor(() => expect(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' })).toBeInTheDocument());
  expect(screen.getByLabelText('Name')).toHaveValue('Qidi Plus');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  for (const label of ['Hersteller', 'Modell', 'Düse', 'Bauraum X × Y × Z X', 'Bauraum X × Y × Z Y', 'Bauraum X × Y × Z Z']) input(label, '');
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_printer_details', { id: '1', details }));
});

it('cancels edits and keeps failed edits visible with an error', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  fireEvent.change(screen.getByLabelText('Hersteller'), { target: { value: 'draft' } });
  fireEvent.click(screen.getByRole('button', { name: 'Abbrechen' }));
  expect(screen.getByLabelText('Hersteller')).toHaveValue('');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  vi.mocked(invoke).mockRejectedValueOnce('Cannot save');
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(screen.getAllByRole('alert').some(el => el.textContent?.includes('Cannot save'))).toBe(true));
  expect(screen.getByRole('button', { name: 'Speichern' })).toBeInTheDocument();
});

it('deletes only after confirmation with return-home count and supports Escape, focus return and Tab trap', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  const trigger = screen.getByRole('button', { name: 'Drucker löschen' }); trigger.focus(); fireEvent.click(trigger);
  const dialog = screen.getByRole('dialog');
  expect(dialog).toHaveTextContent('1 Spule');
  expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: 'Abbrechen' }));
  fireEvent.keyDown(document.activeElement!, { key: 'Tab', shiftKey: true });
  expect(within(dialog).getByRole('button', { name: 'Drucker löschen' })).toHaveFocus();
  fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
  expect(screen.queryByRole('dialog')).toBeNull(); expect(trigger).toHaveFocus();
  expect(invoke).not.toHaveBeenCalledWith('delete_printer', expect.anything());
  fireEvent.click(trigger);
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Drucker löschen' }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('delete_printer', { printerId: '1' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(screen.getByLabelText('Name')).toHaveValue('Saturn');
});

it('renders history states and routes open jobs to the review dialog', async () => {
  history = ['open', 'confirmed', 'ignored'].map((state, i) => ({ id: String(i), fileName: `job${i}.gcode`, outcome: 'completed', printDurationS: 120, usedMm: 100, grams: state === 'confirmed' ? 18.4 : null, state, endedAt: 1000 + i, rawStatus: 'completed', failureReason: null, failureNote: null, autoClosed: false } as PrinterHistoryJob));
  const { onMaterial } = setup();
  expect(await screen.findByText('job2.gcode')).toBeInTheDocument();
  expect(screen.getByText('gebucht')).toBeInTheDocument(); expect(screen.getByText('ignoriert')).toBeInTheDocument();
  expect(screen.getByText('18,4 g')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Im Material Manager bestätigen' }));
  expect(onMaterial).toHaveBeenCalledWith({ printerId: '1', reviewJobs: true });
});

it('marks prints the program closed itself and shows no usage as a dash', async () => {
  const base = { outcome: 'partial', printDurationS: 60, grams: null, state: 'ignored', endedAt: 1000, rawStatus: 'klippy_shutdown', failureReason: null, failureNote: null } as const;
  history = [
    { ...base, id: '1', fileName: 'unused.gcode', usedMm: 0, autoClosed: true },
    { ...base, id: '2', fileName: 'older.gcode', outcome: 'completed', rawStatus: 'completed', usedMm: 250, autoClosed: true },
    { ...base, id: '3', fileName: 'decided.gcode', usedMm: 40, autoClosed: false },
  ] as PrinterHistoryJob[];
  setup();
  expect(await screen.findByText('unused.gcode')).toBeInTheDocument();
  expect(screen.getByText('ohne Verbrauch')).toHaveAttribute('title', 'Drucker meldet: klippy_shutdown');
  expect(screen.getByText('älterer Verlauf')).toBeInTheDocument();
  expect(screen.getAllByText('ignoriert')).toHaveLength(1);
  // One dash for the missing usage; the reason column has its own (three rows, no reason).
  expect(screen.getAllByText('–')).toHaveLength(4);
  expect(within(screen.getByText('unused.gcode').closest('tr')!).getAllByText('–')).toHaveLength(2);
  expect(screen.getByText('40 mm')).toBeInTheDocument();
  expect(screen.getByText('250 mm')).toBeInTheDocument();
});

describe('print history: result and reason', () => {
  const base = { outcome: 'partial', printDurationS: 60, usedMm: 40, grams: null, state: 'confirmed', endedAt: 1000, failureReason: null, failureNote: null, autoClosed: false } as const;
  const rowOf = (file: string) => screen.getByText(file).closest('tr')!;

  it('groups the status the printer reported and lets a reason set by the user override it', async () => {
    history = [
      { ...base, id: '1', fileName: 'ok.gcode', outcome: 'completed', rawStatus: 'completed' },
      { ...base, id: '2', fileName: 'cancelled.gcode', rawStatus: 'cancelled' },
      { ...base, id: '3', fileName: 'shutdown.gcode', rawStatus: 'klippy_shutdown' },
      { ...base, id: '4', fileName: 'interrupted.gcode', rawStatus: 'interrupted' },
      { ...base, id: '5', fileName: 'odd.gcode', rawStatus: 'in_progress' },
      { ...base, id: '6', fileName: 'test.gcode', rawStatus: 'cancelled', failureReason: 'intentional' },
      { ...base, id: '7', fileName: 'clog.gcode', rawStatus: 'cancelled', failureReason: 'clog' },
      { ...base, id: '8', fileName: 'note.gcode', rawStatus: 'klippy_shutdown', failureReason: 'other', failureNote: 'Kabel gelöst' },
    ] as PrinterHistoryJob[];
    setup();
    await screen.findByText('ok.gcode');
    const result = (file: string) => within(rowOf(file)).getAllByRole('cell')[3];
    expect(result('ok.gcode')).toHaveTextContent('Gelungen');
    expect(result('cancelled.gcode')).toHaveTextContent('Abgebrochen');
    expect(result('shutdown.gcode')).toHaveTextContent('Fehlgeschlagen · Druckerfehler');
    expect(result('interrupted.gcode')).toHaveTextContent('Fehlgeschlagen · unterbrochen');
    expect(result('odd.gcode')).toHaveTextContent('Fehlgeschlagen · sonstiger Status: in_progress');
    expect(result('test.gcode')).toHaveTextContent('Abgebrochen');
    expect(result('clog.gcode')).toHaveTextContent('Fehlgeschlagen');
    expect(result('clog.gcode')).not.toHaveTextContent('Druckerfehler');
    // The raw status is in the tooltip and for screen readers.
    expect(result('shutdown.gcode')).toHaveAttribute('title', 'Drucker meldet: klippy_shutdown');
    expect(within(result('shutdown.gcode')).getByText('Drucker meldet: klippy_shutdown')).toHaveClass('sr-only');
    // Reason column: label, and the note under "Other".
    expect(within(rowOf('clog.gcode')).getByText('Düse verstopft / Unterextrusion')).toBeInTheDocument();
    expect(within(rowOf('note.gcode')).getByText('Sonstiges')).toBeInTheDocument();
    expect(within(rowOf('note.gcode')).getByText('Kabel gelöst')).toBeInTheDocument();
  });

  it('offers the pencil only for prints that ended early and saves the reason through the command', async () => {
    history = [
      { ...base, id: '1', fileName: 'ok.gcode', outcome: 'completed', rawStatus: 'completed' },
      { ...base, id: '2', fileName: 'cancelled.gcode', rawStatus: 'cancelled' },
    ] as PrinterHistoryJob[];
    setup();
    await screen.findByText('ok.gcode');
    expect(screen.getAllByRole('button', { name: /^Grund bearbeiten/ })).toHaveLength(1);
    const pencil = screen.getByRole('button', { name: 'Grund bearbeiten: cancelled.gcode' });
    pencil.focus(); // a real click focuses the button; fireEvent does not
    fireEvent.click(pencil);
    const dialog = screen.getByRole('dialog', { name: 'Grund bearbeiten: cancelled.gcode' });
    const select = within(dialog).getByRole('combobox', { name: 'Grund (optional)' });
    expect(select).toHaveValue('');
    chooseSelect(select, 'other');
    fireEvent.change(within(dialog).getByLabelText('Kurztext (höchstens 200 Zeichen)'), { target: { value: 'Stromausfall im Haus' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Speichern' }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('set_printer_job_failure', { jobId: '2', reason: 'other', note: 'Stromausfall im Haus' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(pencil).toHaveFocus();
    // The history is read again afterwards.
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'list_printer_history').length).toBeGreaterThan(1);
  });

  it('starts the dialog with the saved reason and clears it with "no reason"', async () => {
    history = [{ ...base, id: '2', fileName: 'clog.gcode', rawStatus: 'cancelled', failureReason: 'clog', failureNote: 'alt' }] as PrinterHistoryJob[];
    setup();
    await screen.findByText('clog.gcode');
    fireEvent.click(screen.getByRole('button', { name: 'Grund bearbeiten: clog.gcode' }));
    const dialog = screen.getByRole('dialog');
    const select = within(dialog).getByRole('combobox', { name: 'Grund (optional)' });
    expect(select).toHaveValue('clog');
    chooseSelect(select, '');
    fireEvent.click(within(dialog).getByRole('button', { name: 'Speichern' }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('set_printer_job_failure', { jobId: '2', reason: null, note: null }));
  });

  it('marks prints the program closed and says they do not count towards the limit of 500', async () => {
    history = [
      { ...base, id: '1', fileName: 'unused.gcode', usedMm: 0, rawStatus: 'cancelled', state: 'ignored', autoClosed: true },
      { ...base, id: '2', fileName: 'decided.gcode', rawStatus: 'cancelled' },
    ] as PrinterHistoryJob[];
    setup();
    await screen.findByText('unused.gcode');
    expect(within(rowOf('unused.gcode')).getByText('ohne Verbrauch')).toBeInTheDocument();
    expect(within(rowOf('decided.gcode')).queryByText('ohne Verbrauch')).toBeNull();
    expect(screen.getByText(/zählen nicht zur Grenze von 500 offenen Drucken/)).toBeInTheDocument();
  });

  it('leaves out the note about closed prints when there are none', async () => {
    history = [{ ...base, id: '1', fileName: 'decided.gcode', rawStatus: 'cancelled' }] as PrinterHistoryJob[];
    setup();
    await screen.findByText('decided.gcode');
    expect(screen.queryByText(/Grenze von 500/)).toBeNull();
  });

  it('draws a long history in pages inside a scrolling region', async () => {
    history = Array.from({ length: 250 }, (_, i) => ({ ...base, id: String(i + 1), fileName: `job${i + 1}.gcode`, endedAt: 5000 - i, rawStatus: 'cancelled' })) as PrinterHistoryJob[];
    setup();
    const region = await screen.findByRole('region', { name: 'Letzte Drucke' });
    expect(region).toHaveClass('overflow-auto');
    expect(region.querySelectorAll('tbody tr')).toHaveLength(100);
    fireEvent.click(screen.getByRole('button', { name: 'Mehr anzeigen (150 weitere)' }));
    expect(region.querySelectorAll('tbody tr')).toHaveLength(200);
    fireEvent.click(screen.getByRole('button', { name: 'Mehr anzeigen (50 weitere)' }));
    expect(region.querySelectorAll('tbody tr')).toHaveLength(250);
    expect(screen.queryByRole('button', { name: /Mehr anzeigen/ })).toBeNull();
  });
});

it('shows connection controls only when enabled and clears them on resin selection', async () => {
  setup(undefined, { ...link(), enabled: true });
  expect(await screen.findByRole('button', { name: 'Verbindung einrichten' })).toBeInTheDocument();
  expect(screen.getByText('Später kommen hier OctoPrint, Bambu und Prusa als weitere Typen dazu.')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: /Saturn Inaktiv/ }));
  expect(screen.queryByRole('button', { name: 'Verbindung einrichten' })).toBeNull();
});

it('reorders printers with mouse threshold and keyboard, and units by dragging', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  const handle = screen.getByRole('button', { name: /Zum Sortieren.*Qidi/ });
  fireEvent.mouseDown(handle, { button: 0, clientX: 0, clientY: 0 });
  fireEvent.mouseMove(document, { clientX: 2, clientY: 0 });
  fireEvent.mouseEnter(screen.getByRole('button', { name: /Saturn Inaktiv/ }).parentElement!.parentElement!);
  fireEvent.mouseUp(document);
  expect(invoke).not.toHaveBeenCalledWith('reorder_printers', expect.anything());
  fireEvent.mouseDown(handle, { button: 0, clientX: 0, clientY: 0 });
  fireEvent.mouseMove(document, { clientX: 20, clientY: 0 });
  fireEvent.mouseEnter(screen.getByRole('button', { name: /Saturn Inaktiv/ }).parentElement!.parentElement!);
  fireEvent.mouseUp(document);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('reorder_printers', { ids: ['2', '1'] }));
  fireEvent.keyDown(handle, { key: 'ArrowDown' });
  const unit = screen.getByRole('button', { name: /Zum Sortieren.*AMS A/ });
  fireEvent.mouseDown(unit, { button: 0, clientX: 0, clientY: 0 });
  fireEvent.mouseMove(document, { clientX: 20, clientY: 0 });
  fireEvent.mouseEnter(screen.getByRole('button', { name: /Zum Sortieren.*Holder/ }).parentElement!.parentElement!);
  fireEvent.mouseUp(document);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('reorder_units', { printerId: '1', unitIds: ['u2', 'u1'] }));
});

describe('unit management replacing PrinterManagePanel', () => {
  it('preserves the naming suggestions for multiple AMS and external holders', () => {
    expect(suggestUnitName(a, 'bambu_ams', 'AMS')).toBe('AMS B');
    expect(suggestUnitName(a, 'external', 'Spulenhalter')).toBe('Spulenhalter 2');
  });
  it('adds custom units with name and slots, and cancels with Escape', async () => {
    setup(); await screen.findByTitle('1 · PLA · Rot');
    fireEvent.click(screen.getByRole('button', { name: 'Einheit hinzufügen' }));
    let dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getByRole('button', { name: /Eigene/ }));
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Qidi Box' } });
    fireEvent.change(within(dialog).getByLabelText('Fächer'), { target: { value: '6' } });
    fireEvent.submit(dialog.querySelector('form')!);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_unit', { printerId: '1', kind: 'custom', name: 'Qidi Box', slotCount: 6 }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Einheit hinzufügen' }));
    dialog = screen.getByRole('dialog'); fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  it('renames units and confirms their deletion with the spool return count', async () => {
    setup(); await screen.findByTitle('1 · PLA · Rot');
    fireEvent.click(within(units()).getAllByRole('button', { name: 'Bearbeiten' })[0]);
    fireEvent.change(within(screen.getByRole('dialog')).getByLabelText('Name'), { target: { value: 'AMS 1' } });
    fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_unit', { unitId: 'u1', name: 'AMS 1', slotCount: null }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Löschen AMS A' }));
    expect(screen.getByRole('dialog')).toHaveTextContent('1 Spule');
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Löschen' }));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('delete_unit', { unitId: 'u1' }));
  });
});

it.each([
  ['Bambu AMS', 'bambu_ams', 'AMS B'],
  ['Bambu AMS 2 Pro', 'bambu_ams_2_pro', 'AMS 2 Pro 1'],
  ['Spulenhalter', 'external', 'Spulenhalter 2'],
])('adds the %s template with its suggested name', async (label, kind, name) => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(screen.getByRole('button', { name: 'Einheit hinzufügen' }));
  const dialog = screen.getByRole('dialog');
  fireEvent.click(within(dialog).getByRole('button', { name: `${label} · ${kind === 'external' ? 1 : 4}` }));
  expect(within(dialog).getByLabelText('Name')).toHaveValue(name);
  fireEvent.submit(dialog.querySelector('form')!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_unit', { printerId: '1', kind, name, slotCount: null }));
});

it('omits the return-home sentence for empty units and keeps Escape non-destructive', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(screen.getByRole('button', { name: 'Löschen Holder' }));
  const dialog = screen.getByRole('dialog');
  expect(dialog.textContent).not.toMatch(/Stammplatz|Spule/);
  fireEvent.keyDown(dialog, { key: 'Escape' });
  expect(invoke).not.toHaveBeenCalledWith('delete_unit', expect.anything());
});

it('edits custom slot counts through the modal and does not allow fixed vat changes', async () => {
  list[0].units[0] = { ...list[0].units[0], kind: 'custom', name: 'Box' };
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(units()).getAllByRole('button', { name: 'Bearbeiten' })[0]);
  fireEvent.change(screen.getByLabelText('Fächer'), { target: { value: '2' } });
  fireEvent.submit(screen.getByRole('dialog').querySelector('form')!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_unit', { unitId: 'u1', name: 'Box', slotCount: 2 }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  fireEvent.click(screen.getByRole('button', { name: /Saturn Inaktiv/ }));
  await waitFor(() => expect(within(units()).getByRole('button', { name: 'Spulen im Material Manager einlegen →' })).toBeInTheDocument());
  expect(within(units()).getAllByRole('button')).toHaveLength(1);
});

it('keeps material and color names in slot titles and deletion in the detail header', async () => {
  setup();
  const slot = await screen.findByTitle('1 · PLA · Rot');
  expect(slot).toHaveClass('w-6', 'h-6');
  expect(within(units()).getByTitle('2 · leer')).toHaveAttribute('title', '2 · leer');
  expect(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Drucker löschen' })).toBeInTheDocument();
});

it('puts the switch in the master footer and keeps the API key field disabled', async () => {
  setup();
  await screen.findByTitle('1 · PLA · Rot');
  const master = screen.getByRole('complementary', { name: 'Drucker' });
  expect(within(master.querySelector('footer')!).getByRole('switch', { name: 'Anbindung' })).toHaveAttribute('aria-checked', 'false');
  expect(screen.getByLabelText('API-Schlüssel')).toBeDisabled();
  expect(screen.getByPlaceholderText('Nur nötig, wenn dein Drucker eine Anmeldung verlangt')).toBeDisabled();
  expect(screen.getByText(/Schalte unten in der Druckerliste/)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Verbindung einrichten' })).toBeDisabled();
  expect(screen.queryByRole('heading', { name: 'Printer Manager' })).toBeNull();
});

it('uses viewport breakpoints for the icon rail and closes the overlay with Escape, backdrop and selection', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  const master = screen.getByRole('complementary');
  const root = master.parentElement!;
  const menu = within(master).getByRole('button', { name: 'Druckerliste ein- oder ausklappen' });
  expect(root).toHaveClass('grid-cols-[var(--pm-master-width)_minmax(0,1fr)]');
  expect(screen.getByRole('main')).toHaveClass('col-start-2', 'overflow-y-scroll');
  fireEvent.click(menu);
  expect(menu).toHaveAttribute('aria-expanded', 'true');
  expect(master).toHaveClass('max-[1023px]:w-[300px]');
  fireEvent.keyDown(document, { key: 'Escape' });
  expect(menu).toHaveAttribute('aria-expanded', 'false');
  expect(menu).toHaveFocus();
  fireEvent.click(menu);
  fireEvent.click(screen.getAllByRole('button', { name: 'Druckerliste ein- oder ausklappen' }).find(b => !master.contains(b))!);
  expect(menu).toHaveAttribute('aria-expanded', 'false');
  fireEvent.click(menu);
  fireEvent.click(screen.getByRole('button', { name: 'Saturn Inaktiv' }));
  expect(menu).toHaveAttribute('aria-expanded', 'false');
  expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Saturn');
});

it('selects printers with arrow keys without reordering them', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.keyDown(screen.getByRole('button', { name: 'Qidi Inaktiv' }), { key: 'ArrowDown' });
  const saturn = screen.getByRole('button', { name: 'Saturn Inaktiv' });
  expect(saturn).toHaveAttribute('aria-current', 'true');
  expect(saturn).toHaveFocus();
  expect(invoke).not.toHaveBeenCalledWith('reorder_printers', expect.anything());
  fireEvent.keyDown(saturn, { key: 'ArrowUp' });
  expect(screen.getByRole('button', { name: 'Qidi Inaktiv' })).toHaveAttribute('aria-current', 'true');
});

it.each([
  [true, false, null, 'Verbunden'],
  [true, true, null, 'Fehler'],
  [true, false, 'unreachable', 'Fehler'],
  [false, false, null, 'Inaktiv'],
] as const)('shows effective connection status enabled=%s paused=%s error=%s', async (enabled, paused, lastError, status) => {
  const printerLink = { ...link(), enabled, connections: [{ printerId: '1', kind: 'moonraker' as const, address: '192.168.1.60', baseUrl: 'http://192.168.1.60:7125', remoteVersion: 'v0.8', connectedSince: 1, lastSyncedAt: 2, lastError, errorSince: null, paused, clockOffsetS: 0 }] };
  setup(undefined, printerLink); await screen.findByTitle('1 · PLA · Rot');
  const entry = screen.getByRole('button', { name: `Qidi ${status}` });
  expect(entry).toHaveAttribute('title', `Qidi · ${status}`);
  expect(entry.parentElement!.parentElement!).toHaveClass('bg-[var(--sel)]', 'border-[var(--sel-line)]');
  expect(entry.parentElement!.parentElement!).not.toHaveClass('bg-[var(--accent-soft)]');
  expect(within(entry).getByText('192.168.1.60')).toBeInTheDocument();
  expect(within(screen.getByTestId('printer-detail-header')).getByText(status)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Saturn Inaktiv' })).toBeInTheDocument();
});

it('rejects invalid spool colors and keeps empty slots hatched', async () => {
  const badSpool = { ...spool, colorHex: 'url(https://invalid.example)' };
  vi.mocked(invoke).mockImplementation(async cmd => {
    if (cmd === 'list_printers') return list;
    if (cmd === 'list_filament_spools') return [badSpool];
    if (cmd === 'list_printer_history') return [];
  });
  setup();
  expect(await screen.findByTitle('1 · PLA · Rot')).toHaveStyle({ background: 'var(--unk-soft)' });
  expect(screen.getByTitle('2 · leer').getAttribute('style')).toContain('repeating-linear-gradient');
  expect(screen.getByText(/4 Fächer · 1 belegt/)).toBeInTheDocument();
});

it('keeps the list open when Escape closes its add-printer dialog', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  const master = screen.getByRole('complementary');
  const menu = within(master).getByRole('button', { name: 'Druckerliste ein- oder ausklappen' });
  fireEvent.click(menu);
  fireEvent.click(within(master).getByRole('button', { name: '+ Drucker hinzufügen' }));
  fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(menu).toHaveAttribute('aria-expanded', 'true');
});

it('reorders units using the keyboard handle', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.keyDown(screen.getByRole('button', { name: /Zum Sortieren.*AMS A/ }), { key: 'ArrowDown' });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('reorder_units', { printerId: '1', unitIds: ['u2', 'u1'] }));
});

it('follows numeric and alphabetic unit naming and skips collisions', () => {
  const numeric = {...a, units: [{...a.units[0], name: 'AMS 1'}]};
  expect(suggestUnitName(numeric, 'bambu_ams', 'AMS')).toBe('AMS 2');
  expect(suggestUnitName({...numeric, units: [...numeric.units, {...a.units[0], name: 'AMS 2'}]}, 'bambu_ams', 'AMS')).toBe('AMS 3');
  expect(suggestUnitName(a, 'bambu_ams', 'AMS')).toBe('AMS B');
  expect(suggestUnitName({...a, units: []}, 'bambu_ams', 'AMS')).toBe('AMS 1');
});
it.each([['de', '0,4', '305,5'], ['fr', '0,4', '305,5'], ['es', '0,4', '305,5'], ['en', '0.4', '305.5']])('formats printer decimals in %s', async (language, nozzle, bed) => {
  localStorage.setItem('3mf-katalog-language', language);
  list[0].nozzleMm = 0.4; list[0].bedXMm = 305.5;
  setup();
  await waitFor(() => expect(document.querySelector('input[value="'+nozzle+'"]')).not.toBeNull());
  expect(document.querySelector('input[value="'+bed+'"]')).not.toBeNull();
});

it.each(['Düse', 'Bauraum X × Y × Z X', 'Bauraum X × Y × Z Y', 'Bauraum X × Y × Z Z'])('marks and focuses invalid %s beside its message', async label => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  const field = screen.getByLabelText(label);
  fireEvent.change(field, { target: { value: 'abc' } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  expect(field).toHaveAttribute('aria-invalid', 'true');
  expect(field).toHaveClass('!border-[var(--crit)]');
  const message = document.getElementById(field.getAttribute('aria-describedby')!);
  expect(message).toHaveAttribute('role', 'alert');
  expect(field.parentElement).toContainElement(message);
  expect(field).toHaveFocus();
  expect(invoke).not.toHaveBeenCalledWith('update_printer_details', expect.anything());
});

it.each(['0.4', '0,4'])('saves nozzle %s without a printer connection', async value => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  fireEvent.change(screen.getByLabelText('Düse'), { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_printer_details', { id: '1', details: { ...details, nozzleMm: 0.4 } }));
});

it('focuses the nozzle before invalid bed axes', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  for (const label of ['Düse', 'Bauraum X × Y × Z X', 'Bauraum X × Y × Z Y']) fireEvent.change(screen.getByLabelText(label), { target: { value: '0' } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  expect(screen.getByLabelText('Düse')).toHaveFocus();
  expect(screen.getAllByRole('alert')).toHaveLength(3);
});

it.each(['1e3', '1e0', '0x1', '12abc', '1,2.3', '+1'])('rejects non-decimal printer input %s in every numeric field', async value => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  const labels = ['Düse', 'Bauraum X × Y × Z X', 'Bauraum X × Y × Z Y', 'Bauraum X × Y × Z Z'];
  for (const label of labels) fireEvent.change(screen.getByLabelText(label), { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  for (const label of labels) expect(screen.getByLabelText(label)).toHaveAttribute('aria-invalid', 'true');
  expect(invoke).not.toHaveBeenCalledWith('update_printer_details', expect.anything());
});

it.each(['1,5', '1.5', ' 1.75 '])('accepts plain printer decimals %s with optional surrounding whitespace', async value => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  for (const label of ['Düse', 'Bauraum X × Y × Z X', 'Bauraum X × Y × Z Y', 'Bauraum X × Y × Z Z']) {
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  }
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  const numeric = Number(value.trim().replace(',', '.'));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_printer_details', { id: '1', details: {
    ...details, nozzleMm: numeric, bedXMm: numeric, bedYMm: numeric, bedZMm: numeric,
  } }));
});

it.each(['.5', ',5'])('accepts a leading decimal separator for nozzle %s', async value => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(screen.getByTestId('printer-detail-header')).getByRole('button', { name: 'Bearbeiten' }));
  fireEvent.change(screen.getByLabelText('Düse'), { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_printer_details', { id: '1', details: { ...details, nozzleMm: 0.5 } }));
});

it('limits manufacturer and model input lengths', async () => {
  setup('1');
  expect(await screen.findByLabelText('Hersteller')).toHaveAttribute('maxlength', '120');
  expect(screen.getByLabelText('Modell')).toHaveAttribute('maxlength', '120');
});

it('changes the type of a Bambu unit inside the family and sends nothing when it is left alone', async () => {
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(units()).getAllByRole('button', { name: 'Bearbeiten' })[0]);
  let dialog = screen.getByRole('dialog');
  const select = within(dialog).getByLabelText(/^Art/);
  expect(selectOptions(select).map(o => o.getAttribute('data-value'))).toEqual(['bambu_ams', 'bambu_ams_lite', 'bambu_ams_2_pro']);
  expect(dialog).toHaveTextContent('Fächer und eingelegte Spulen bleiben unverändert.');
  chooseSelect(select, 'bambu_ams_2_pro');
  fireEvent.submit(dialog.querySelector('form')!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_unit', { unitId: 'u1', name: 'AMS A', slotCount: null, kind: 'bambu_ams_2_pro' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  vi.mocked(invoke).mockClear();
  fireEvent.click(within(units()).getAllByRole('button', { name: 'Bearbeiten' })[0]);
  dialog = screen.getByRole('dialog');
  fireEvent.submit(dialog.querySelector('form')!);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith('update_unit', { unitId: 'u1', name: 'AMS A', slotCount: null }));
  expect(invoke).not.toHaveBeenCalledWith('update_unit', expect.objectContaining({ kind: expect.anything() }));
});

it('offers no type choice for units outside the Bambu family', async () => {
  list[0].units[0] = { ...list[0].units[0], kind: 'custom', name: 'Box' };
  setup(); await screen.findByTitle('1 · PLA · Rot');
  fireEvent.click(within(units()).getAllByRole('button', { name: 'Bearbeiten' })[0]);
  expect(within(screen.getByRole('dialog')).queryByLabelText(/^Art/)).toBeNull();
});

it.each([['de', true], ['en', false]] as const)('shows where the chosen template comes from; the German note only in German (%s)', async (language, withNote) => {
  localStorage.setItem('3mf-katalog-language', language);
  list = []; setup();
  fireEvent.click(await screen.findByRole('button', { name: language === 'de' ? '+ Ersten Drucker hinzufügen' : /Add first printer/ }));
  const dialog = screen.getByRole('dialog');
  expect(within(dialog).queryByTestId('template-info')).toBeNull();
  fireEvent.change(within(dialog).getByRole('searchbox'), { target: { value: 'k2 plus' } });
  const listbox = within(dialog).getByRole('listbox');
  fireEvent.change(listbox, { target: { value: within(listbox).getByRole('option', { name: 'K2 Plus' }).getAttribute('value') } });
  const info = within(dialog).getByTestId('template-info');
  expect(info).toHaveTextContent(language === 'de' ? 'Bauraum 350 × 350 × 350 mm' : 'Build volume 350 × 350 × 350 mm');
  expect(within(info).getByRole('link', { name: 'creality.com' })).toBeInTheDocument();
  expect(info).toHaveTextContent(language === 'de' ? 'Quelle: creality.com' : 'Source: creality.com');
  if (withNote) expect(info).toHaveTextContent('Hinweis: '); else expect(info).not.toHaveTextContent('Note');
});

describe('printer photo', () => {
  const photo = new File([new Uint8Array([1, 2, 3])], 'p.png', { type: 'image/png' });
  it('shows the neutral symbol without a photo and no remove action', async () => {
    setup(); await screen.findByTitle('1 · PLA · Rot');
    expect(document.querySelectorAll('img')).toHaveLength(0);
    expect(screen.getByRole('button', { name: 'Foto wählen…' })).toBeEnabled();
    expect(screen.queryByRole('button', { name: 'Bild entfernen' })).toBeNull();
  });
  it('lets WebKit pass GIF through unchanged and explains why it cannot be saved', async () => {
    const real = await vi.importActual<typeof import('../lib/printerImage')>('../lib/printerImage');
    vi.mocked(preparePrinterImage).mockImplementationOnce(real.preparePrinterImage);
    setup(); await screen.findByTitle('1 · PLA · Rot');
    const input = document.querySelector('input[type="file"]')!;
    expect(input).toHaveAttribute('accept', 'image/*');
    fireEvent.change(input, { target: { files: [new File(['GIF89a'], 'photo.gif', { type: 'image/gif' })] } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Nur PNG-, JPG- oder WebP-Bilder');
    expect(invoke).not.toHaveBeenCalledWith('set_printer_image', expect.anything());
  });
  it('stores the shrunken photo of the chosen file and shows it in the list and the header', async () => {
    setup(); await screen.findByTitle('1 · PLA · Rot');
    fireEvent.change(document.querySelector('input[type="file"]')!, { target: { files: [photo] } });
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('set_printer_image', { printerId: '1', imageBase64: 'QUJD' }));
    expect(preparePrinterImage).toHaveBeenCalledWith(photo);
    await waitFor(() => expect(document.querySelectorAll('img')).toHaveLength(2));
    expect(screen.getByRole('img', { name: 'Foto von Qidi' })).toHaveAttribute('src', 'data:image/webp;base64,QUJD');
    expect(screen.getByRole('button', { name: 'Foto ändern…' })).toBeInTheDocument();
  });
  it('removes the photo in one confirmed step', async () => {
    list[0].image = 'data:image/webp;base64,QUJD';
    setup(); await screen.findByTitle('1 · PLA · Rot');
    fireEvent.click(screen.getByRole('button', { name: 'Bild entfernen' }));
    const dialog = screen.getByRole('dialog', { name: 'Bild von „Qidi“ entfernen?' });
    fireEvent.submit(dialog.querySelector('form')!);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('set_printer_image', { printerId: '1', imageBase64: null }));
    await waitFor(() => expect(document.querySelectorAll('img')).toHaveLength(0));
    expect(screen.queryByRole('button', { name: 'Bild entfernen' })).toBeNull();
  });
  it('keeps the old photo and reports a refused file', async () => {
    list[0].image = 'data:image/webp;base64,QUJD';
    vi.mocked(preparePrinterImage).mockRejectedValueOnce({ message: 'imageUploadTooLarge', expected: true });
    setup(); await screen.findByTitle('1 · PLA · Rot');
    fireEvent.change(document.querySelector('input[type="file"]')!, { target: { files: [photo] } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Maximal 5 MB');
    expect(invoke).not.toHaveBeenCalledWith('set_printer_image', expect.anything());
    expect(document.querySelectorAll('img')).toHaveLength(2);
  });
  it('drops the refused-file message once the photo is removed afterwards', async () => {
    list[0].image = 'data:image/webp;base64,QUJD';
    vi.mocked(preparePrinterImage).mockRejectedValueOnce({ message: 'imageUploadTooLarge', expected: true });
    setup(); await screen.findByTitle('1 · PLA · Rot');
    fireEvent.change(document.querySelector('input[type="file"]')!, { target: { files: [photo] } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Maximal 5 MB');
    fireEvent.click(screen.getByRole('button', { name: 'Bild entfernen' }));
    fireEvent.submit(screen.getByRole('dialog', { name: 'Bild von „Qidi“ entfernen?' }).querySelector('form')!);
    await waitFor(() => expect(document.querySelectorAll('img')).toHaveLength(0));
    expect(screen.queryByText(/Maximal 5 MB/)).toBeNull();
  });
});
