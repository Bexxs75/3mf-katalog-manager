import { invoke } from '../transport';
import type { FilamentSpool, MaterialUnit, PrintStatistics, PrinterDetails, PrinterHistoryJob, Printer, PrinterKind, UnitKind } from '../../types';

export function listPrinters() {
  return invoke<Printer[]>('list_printers');
}
/** The spool list of the filament manager (loaded spools carry `unitId` and `slotIndex`). */
export function listFilamentSpools() {
  return invoke<FilamentSpool[]>('list_filament_spools');
}
/**
 * Creates the printer with its first unit: filament printers get a
 * spool holder (1 slot), resin printers their resin vat. `holderName` is the
 * translated name of that unit.
 */
export interface NewPrinterSetup {
  details?: PrinterDetails;
  units?: { kind: UnitKind; name: string; slotCount: number | null }[];
}
/**
 * `setup` (details and further units, e.g. from a template) is created in the same backend
 * transaction as the printer: if any part is refused, nothing is created.
 */
export function addPrinter(name: string, holderName: string, kind: PrinterKind, setup?: NewPrinterSetup) {
  return invoke<Printer>('add_printer', { name, holderName, kind, ...(setup?.details ? { details: setup.details } : {}), ...(setup?.units?.length ? { units: setup.units } : {}) });
}
/** `imageBase64` is a PNG, JPEG or WebP; `null` removes the printer's photo. */
export function setPrinterImage(printerId: string, imageBase64: string | null) {
  return invoke<void>('set_printer_image', { printerId, imageBase64 });
}
export function renamePrinter(printerId: string, name: string) {
  return invoke('rename_printer', { printerId, name });
}
/** Returns the number of spools that returned to their home location. */
export function deletePrinter(printerId: string) {
  return invoke<number>('delete_printer', { printerId });
}
export function addUnit(printerId: string, kind: UnitKind, name: string, slotCount: number | null) {
  return invoke<MaterialUnit>('add_unit', { printerId, kind, name, slotCount });
}
/** `kind` only changes the type inside the Bambu AMS family; left out, the type stays. */
export function updateUnit(unitId: string, name: string, slotCount: number | null, kind?: UnitKind) {
  return invoke<number>('update_unit', kind ? { unitId, name, slotCount, kind } : { unitId, name, slotCount });
}
export function deleteUnit(unitId: string) {
  return invoke<number>('delete_unit', { unitId });
}
export function reorderUnits(printerId: string, unitIds: string[]) {
  return invoke('reorder_units', { printerId, unitIds });
}
export function loadSpool(spoolId: string, unitId: string, slotIndex: number) {
  return invoke<{ displacedSpoolId: string | null }>('load_spool', { spoolId, unitId, slotIndex });
}
/** Returns the new location (home location or `location`). */
export function unloadSpool(spoolId: string, location: string | null) {
  return invoke<string | null>('unload_spool', { spoolId, location });
}

export function updatePrinterDetails(id: string, details: PrinterDetails) {
  return invoke<void>('update_printer_details', { id, details });
}
export function reorderPrinters(ids: string[]) {
  return invoke<void>('reorder_printers', { ids });
}
export function listPrinterHistory(printerId: string) {
  return invoke<PrinterHistoryJob[]>('list_printer_history', { printerId });
}
/** Print rows for the statistics (newest first, at most 5000); all printers when `printerId` is left out. */
export function getPrintStatistics(printerId?: string) {
  return invoke<PrintStatistics>('get_print_statistics', printerId ? { printerId } : {});
}
