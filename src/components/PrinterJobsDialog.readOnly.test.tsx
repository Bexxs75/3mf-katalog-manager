import { render } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { PrinterJobsDialog } from './PrinterJobsDialog';
import { getPrinterJobThumbnail } from '../lib/api/printerLink';
import type { PrinterLinkState } from '../hooks/usePrinterLink';
import type { PrinterJob } from '../types';

const session = vi.hoisted(() => ({ writable: false }));
vi.mock('../lib/api/printerLink', () => ({ getPrinterJobThumbnail: vi.fn().mockResolvedValue('AAAA'), setPrinterJobFailure: vi.fn() }));
vi.mock('../lib/webSession', () => ({ useCanEditMetadata: () => session.writable }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

const job = {
  id: '1', printerId: '1', printerName: 'Printer', fileName: 'a.gcode', outcome: 'completed', rawStatus: 'completed', endedAt: 1789042135,
  printDurationS: 395, usedMm: 303.3, partialPercent: null, material: 'PLA', hasThumbnail: true, suggestedSpoolId: null, grams: 0.9,
  materialMismatch: false, modelMatch: null,
} as PrinterJob;
const link = { refreshKey: 0, enabled: true, connections: [], jobs: [job], error: null, unavailable: false, refresh: vi.fn() } as unknown as PrinterLinkState;

const show = () => render(
  <LanguageProvider>
    <PrinterJobsDialog open jobs={[job]} spools={[]} models={[]} link={link} onClose={vi.fn()} onBooked={vi.fn()} />
  </LanguageProvider>,
);

it('does not ask for thumbnails in a read-only session', () => {
  session.writable = false;
  show();
  expect(getPrinterJobThumbnail).not.toHaveBeenCalled();
});

it('asks for thumbnails when the session may change the catalog', () => {
  session.writable = true;
  show();
  expect(getPrinterJobThumbnail).toHaveBeenCalledWith('1');
});
