import type { FilamentSpool, MaterialUnit, Printer } from '../../types';
import { MAX_PAINT_SLOTS } from './paintStore';

/** A colour the paint tool offers because a spool of it sits in the printer. */
export interface PrinterSlot {
  /** The slicer's filament number: the 1-based position of the slot over all units of the printer. */
  filament: number;
  color: string;
  /** The spool's colour name, or its material when it has none. */
  name: string;
  material: string;
  unitName: string;
  /** 0-based place in its unit. */
  slotIndex: number;
}

const HEX = /^#[0-9a-f]{6}$/i;

/** The longest spool name the app takes with the palette; it refuses the whole palette for a longer one. */
const MAX_NAME_CHARS = 40;

/** A spool name the app accepts: no control characters, trimmed, at most {@link MAX_NAME_CHARS} characters (not UTF-16 units). */
const fitName = (name: string): string => Array.from(name.replace(/\p{Cc}/gu, '').trim()).slice(0, MAX_NAME_CHARS).join('').trim();

/** Printers that hold filament and have somewhere to put it (resin printers have no colours to paint with). */
export const filamentPrinters = (printers: Printer[]): Printer[] => printers.filter(p => p.kind === 'filament' && p.units.length > 0);

/** The units in the order the printer counts them: the AMS units by their index, then the others as stored. */
function countedUnits(units: MaterialUnit[]): MaterialUnit[] {
  return units
    .map((unit, order) => ({ unit, order }))
    .sort((a, b) => (a.unit.bambuAmsIndex ?? Infinity) - (b.unit.bambuAmsIndex ?? Infinity) || a.order - b.order)
    .map(entry => entry.unit);
}

/**
 * The colours of the spools loaded in `printer`, numbered like the slicer numbers the filaments:
 * by position over all units. Empty slots (and spools without a colour) keep their number, so
 * the numbers never shift, but they are not offered. A multi-colour spool shows its first colour.
 * At most {@link MAX_PAINT_SLOTS} numbers exist.
 */
export function printerPalette(printer: Printer, spools: FilamentSpool[]): PrinterSlot[] {
  if (printer.kind !== 'filament') return [];
  const out: PrinterSlot[] = [];
  let number = 0;
  for (const unit of countedUnits(printer.units)) {
    for (let slotIndex = 0; slotIndex < unit.slotCount; slotIndex++) {
      number++;
      if (number > MAX_PAINT_SLOTS) return out;
      const spool = spools.find(s => s.kind === 'filament' && s.unitId === unit.id && s.slotIndex === slotIndex);
      const color = spool?.colorHexes?.[0] ?? spool?.colorHex ?? null;
      if (!spool || !color || !HEX.test(color)) continue;
      out.push({ filament: number, color: color.toLowerCase(), name: fitName(spool.color ?? '') || fitName(spool.material), material: spool.material, unitName: unit.name, slotIndex });
    }
  }
  return out;
}
