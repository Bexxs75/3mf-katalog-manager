import { useCallback, useEffect, useState } from 'react';
import * as printersApi from '../lib/api/printers';
import { toAppError, type AppError } from '../lib/errors';
import { reportMetadataError } from '../lib/metadataErrors';
import type { PrinterDetails, Printer, PrinterKind, UnitKind } from '../types';

/**
 * Printers and their multi-color units. Every change reloads the list;
 * errors end up in `error` and are also passed on so the caller can,
 * for example, keep an input open.
 */
export function usePrinters() {
  const [printers, setPrinters] = useState<Printer[]>([]);
  const [error, setError] = useState<AppError | null>(null);

  const refresh = useCallback(
    () =>
      printersApi
        .listPrinters()
        .then((result) => {
          setPrinters(result);
          setError(null);
        })
        .catch((e) => { setError(toAppError(e)); reportMetadataError(e); }),
    [],
  );

  useEffect(() => {
    refresh();
  }, [refresh]);

  const run = useCallback(
    <T,>(operation: Promise<T>): Promise<T> =>
      operation
        .then((result) => {
          if (import.meta.env.VITE_TARGET === 'web') return refresh().then(() => result);
          refresh();
          return result;
        })
        .catch((e) => {
          setError(toAppError(e));
          throw e;
        }),
    [refresh],
  );

  return {
    printers,
    error,
    refresh,
    addPrinter: (name: string, holderName: string, kind: PrinterKind, setup?: printersApi.NewPrinterSetup) =>
      run(printersApi.addPrinter(name, holderName, kind, setup)),
    setImage: (printerId: string, imageBase64: string | null) => run(printersApi.setPrinterImage(printerId, imageBase64)),
    renamePrinter: (printerId: string, name: string) => run(printersApi.renamePrinter(printerId, name)),
    updateDetails: (id: string, details: PrinterDetails) => run(printersApi.updatePrinterDetails(id, details)),
    reorderPrinters: (ids: string[]) => run(printersApi.reorderPrinters(ids)),
    deletePrinter: (printerId: string) => run(printersApi.deletePrinter(printerId)),
    addUnit: (printerId: string, kind: UnitKind, name: string, slotCount: number | null) =>
      run(printersApi.addUnit(printerId, kind, name, slotCount)),
    updateUnit: (unitId: string, name: string, slotCount: number | null, kind?: UnitKind) =>
      run(printersApi.updateUnit(unitId, name, slotCount, kind)),
    deleteUnit: (unitId: string) => run(printersApi.deleteUnit(unitId)),
    reorderUnits: (printerId: string, unitIds: string[]) => run(printersApi.reorderUnits(printerId, unitIds)),
  };
}

/**
 * A single instance in App.tsx, passed to PrinterManagerView and FilamentView so both
 * see the same state.
 */
export type PrintersState = ReturnType<typeof usePrinters>;
