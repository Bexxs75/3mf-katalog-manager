import { useEffect, useState } from 'react';
import { listPrinters } from '../../lib/api/printers';
import { defaultBed, type DefaultBed } from '../../lib/planeDrag';

/**
 * Bed of the selected printer or the first sized printer, as a size reference in the cut
 * preview. Without printers, without a bed size or when the list cannot be read
 * the preview simply draws no bed: it is a hint, not something to report.
 */
export function useDefaultBed(enabled: boolean, printerId?: string | null): DefaultBed | null {
  const [bed, setBed] = useState<DefaultBed | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let current = true;
    listPrinters().then(rows => { if (current) setBed(defaultBed(Array.isArray(rows) ? rows : [], printerId)); }, () => {});
    return () => { current = false; };
  }, [enabled, printerId]);
  return enabled ? bed : null;
}
