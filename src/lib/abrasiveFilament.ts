import type { NozzleMaterial, PrinterDetails, SliceInfo } from '../types';

// Filament names are free text, so only clear markers count: carbon and glass fiber
// fills (also as the common "-CF" / "-GF" suffixes) and glow-in-the-dark fills.
// Wood, metal and "marble" fills are left out on purpose. No warning is better than a wrong one.
const WORDS = [
  /carbon/, /kohlenstoff/, /kohlefaser/,
  /glas\s*-?\s*fas/, /glass\s*-?\s*fi/, /fibre\s+de\s+verre/, /fibra\s+de\s+vidrio/,
  /glow/, /leucht/, /luminous/, /phosphor/, /nachleucht/,
];
// "PLA-CF", "PETG-CF15", "PA6 GF30", "CF-PLA"; a lone "cf"/"gf" inside a longer word does not count.
const FIBER_CODE = /(?:^|[^a-z0-9])(?:cf|gf|cfk|gfk)\d{0,3}(?![a-z0-9])/;

/** True when the filament type or name clearly names an abrasive fill. */
export function isAbrasiveFilament(typeOrName: string | null | undefined): boolean {
  const text = (typeOrName ?? '').toLowerCase().normalize('NFKD').replace(/[\u0300-\u036f]/g, '');
  if (!text.trim()) return false;
  return FIBER_CODE.test(text) || WORDS.some(word => word.test(text));
}

/** Nozzle materials that wear out on abrasive filament. Unknown never counts. */
export function isSoftNozzle(material: NozzleMaterial | null | undefined): boolean {
  return material === 'brass';
}

/** Distinct abrasive filament types of the file, in order of first use. */
export function abrasiveFilamentTypes(sliceInfo: Pick<SliceInfo, 'plates'> | null | undefined): string[] {
  const seen = new Map<string, string>();
  for (const plate of sliceInfo?.plates ?? []) {
    for (const filament of plate.filaments) {
      const type = filament.type.trim();
      if (type && isAbrasiveFilament(type) && !seen.has(type.toLowerCase())) seen.set(type.toLowerCase(), type);
    }
  }
  return [...seen.values()];
}

/** Printers with a soft nozzle, paired with the abrasive types of the file; empty when nothing is to warn about. */
export function abrasiveWarnings<P extends Pick<PrinterDetails, 'nozzleMaterial'>>(
  sliceInfo: Pick<SliceInfo, 'plates'> | null | undefined,
  printers: readonly P[],
): { printer: P; types: string[] }[] {
  const types = abrasiveFilamentTypes(sliceInfo);
  if (types.length === 0) return [];
  return printers.filter(p => isSoftNozzle(p.nozzleMaterial)).map(printer => ({ printer, types }));
}
