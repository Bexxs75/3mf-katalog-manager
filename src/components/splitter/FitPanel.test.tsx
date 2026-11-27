import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { FitPanel } from './FitPanel';
import { failed, fit, props, show, source } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });
const printer = { id: '91', name: 'Round', bedShape: 'circle', bedXMm: 220, bedYMm: 220, bedZMm: 250, keepOuts: [{}, {}] };
const open = () => { const p = props(); show(<FitPanel {...p} />); return p; };

it('loads catalog printers, displays bed details and plans numbered faces with printerId', async () => {
  vi.mocked(invoke).mockResolvedValueOnce([printer]).mockResolvedValueOnce({ sessionId: null, files: [], result: fit }).mockResolvedValueOnce({ sessionId: 'fit', files: source.files, result: { ...fit, files: source.connectorParts } });
  const p = open();
  await screen.findByText('Round', { selector: 'option' });
  expect(invoke).toHaveBeenCalledWith('list_printers');
  expect(screen.getByText(/Rund Ø 220 mm/)).toHaveTextContent('2 Sperrzonen');
  expect(screen.getByLabelText(de.splitFitMargin)).toHaveValue(2);
  fireEvent.change(screen.getByLabelText(de.splitFitMargin), { target: { value: '7' } });
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  expect(await screen.findByText(/A12 ↔ B12/)).toBeInTheDocument();
  expect(screen.getByText(de.splitAllFit)).toBeInTheDocument();
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'plan_fit', args: { printerId: '91', marginMm: 7, options: { orientation: 'fixed' } } }));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith({ sessionId: 'fit', files: source.files, connectorParts: [], placedOnBed: true }));
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'fit_to_printer', args: { printerId: '91', marginMm: 7, options: { orientation: 'fixed' } } }));
});

it.each([{ printers: [] }, { printers: [{ ...printer, bedXMm: null }] }])('explains missing printers or dimensions', async ({ printers }) => {
  vi.mocked(invoke).mockResolvedValue(printers);
  open();
  expect(await screen.findByText(printers.length ? de.splitPrinterDimensionsMissing : de.splitNoPrinters)).toBeInTheDocument();
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
});

it('shows running/errors, already-fits and clears a stale plan on changed orientation', async () => {
  let reject!: (e: unknown) => void;
  vi.mocked(invoke).mockResolvedValueOnce([printer]).mockImplementationOnce(() => new Promise((_, no) => { reject = no; }))
    .mockResolvedValueOnce({ sessionId: null, files: [], result: { ...fit, alreadyFits: true } });
  const p = open();
  await screen.findByText('Round', { selector: 'option' });
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  expect(screen.getByRole('progressbar')).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitPrinter)).toBeDisabled();
  await act(async () => reject(failed));
  expect(screen.getByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  fireEvent.click(screen.getByRole('button', { name: de.splitShowPlan }));
  await screen.findByText(de.splitAlreadyFits);
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(p.onResult).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText(de.splitFitOrientation), { target: { value: 'fixed' } });
  expect(screen.queryByText(de.splitAlreadyFits)).toBeNull();
});

it('reports printer loading failure and retries', async () => {
  vi.mocked(invoke).mockRejectedValueOnce(failed).mockResolvedValueOnce([printer]);
  open();
  await screen.findByRole('alert');
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await screen.findByText('Round', { selector: 'option' });
});
