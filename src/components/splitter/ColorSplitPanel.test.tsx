import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { de } from '../../i18n/de';
import { ColorSplitPanel } from './ColorSplitPanel';
import { analyzed, failed, props, show } from './testSupport';

vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => { vi.mocked(invoke).mockReset(); });
const open = () => { const p = props(); show(<ColorSplitPanel {...p} palette={[{ filament: 1, name: 'Rot', color: '#ff0000' }]} />); return p; };

it('analyzes on open, names suitability and sends camelCase colour arguments', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed }).mockResolvedValueOnce({ sessionId: 'new', files: ['patch.3mf'], result: {} });
  const p = open();
  await screen.findByText(de.splitRatingYellow);
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ fileId: '7', op: 'analyze_colors', args: {} }));
  expect(screen.getByText(de.splitReasonJagged)).toBeInTheDocument();
  expect(screen.getByText(/100 Wechsel · 9,0 min · 10,0 g/)).toBeInTheDocument();
  expect(screen.getByLabelText(de.splitColorMethodInterlock)).toBeDisabled();
  expect(screen.getByLabelText(de.splitInlayDepth)).toHaveValue(0.8);
  expect(screen.getByLabelText(de.splitMergeInverted)).toBeChecked();
  fireEvent.change(screen.getByLabelText(de.splitColorSelection), { target: { value: '2' } });
  fireEvent.change(screen.getByLabelText(de.splitInlayDepth), { target: { value: '1.2' } });
  fireEvent.click(screen.getByLabelText(de.splitMergeInverted));
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalledWith({ sessionId: 'new', files: ['patch.3mf'], connectorParts: [] }));
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'color_split', args: { selection: { kind: 'color', filament: 2 }, method: 'patch', inlayDepthMm: 1.2, mergeInverted: false } }));
});

it('disables splitting and smoothing for an unpainted model', async () => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: { objects: [] } });
  open();
  await screen.findByText(de.splitNoPaint);
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(screen.getByRole('button', { name: de.splitSmooth })).toBeDisabled();
});

it.each(['green', 'red'] as const)('gives %s suitability a text label', async rating => {
  vi.mocked(invoke).mockResolvedValue({ sessionId: null, files: [], result: { objects: [{ ...analyzed.objects[0], rating }] } });
  open();
  expect(await screen.findByText(rating === 'green' ? de.splitRatingGreen : de.splitRatingRed)).toBeInTheDocument();
});

it('shows analysis failure and retries; smoothing has progress and returns its file', async () => {
  let finish!: (value: unknown) => void;
  vi.mocked(invoke).mockRejectedValueOnce(failed).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed })
    .mockImplementationOnce((_cmd, args) => {
      (args?.onProgress as { onmessage: (p: unknown) => void }).onmessage({ stage: 'smooth', done: 1, total: 2 });
      return new Promise(resolve => { finish = resolve; });
    });
  const p = open();
  expect(await screen.findByRole('alert')).toHaveTextContent(de.splitterErrGeometryFailed);
  fireEvent.click(screen.getByRole('button', { name: de.splitterRetry }));
  await screen.findByText(de.splitRatingYellow);
  fireEvent.change(screen.getByRole('slider'), { target: { value: '0.75' } });
  fireEvent.click(screen.getByRole('button', { name: de.splitSmooth }));
  expect(screen.getByRole('progressbar')).toHaveAttribute('value', '50');
  expect(screen.getByRole('button', { name: de.splitRun })).toBeDisabled();
  expect(invoke).toHaveBeenLastCalledWith('splitter_run', expect.objectContaining({ op: 'smooth_paint', args: { strength: 0.75 } }));
  await act(async () => finish({ sessionId: 'smooth', files: ['painted.3mf'], result: {} }));
  expect(p.onResult).toHaveBeenCalledWith(expect.objectContaining({ files: ['painted.3mf'] }));
});

it('picks a colour from its list row (again: all) and reports the hovered colour to the preview', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed });
  const onSelection = vi.fn();
  const onHover = vi.fn();
  show(<ColorSplitPanel {...props()} palette={[{ filament: 1, name: 'Rot', color: '#ff0000' }]} selection="2" onSelection={onSelection} onHover={onHover} />);
  await screen.findByText(de.splitRatingYellow);
  const rows = screen.getAllByRole('button', { name: new RegExp(de.splitFilament.replace('{0}', '\\d')) });
  expect(rows[1]).toHaveAttribute('aria-pressed', 'true');
  fireEvent.click(rows[0]);
  expect(onSelection).toHaveBeenLastCalledWith('1');
  fireEvent.click(rows[1]);
  expect(onSelection).toHaveBeenLastCalledWith('all');
  fireEvent.mouseEnter(rows[0]);
  expect(onHover).toHaveBeenLastCalledWith(1);
  fireEvent.mouseLeave(rows[0]);
  expect(onHover).toHaveBeenLastCalledWith(null);
});

it('names a damaged mesh and how to fix it', async () => {
  vi.mocked(invoke).mockResolvedValueOnce({ sessionId: null, files: [], result: analyzed })
    .mockRejectedValueOnce({ message: 'splitterFailed', expected: true, params: ['splitterErrColorMeshOpen'] });
  show(<ColorSplitPanel {...props()} palette={[]} />);
  await screen.findByText(de.splitRatingYellow);
  fireEvent.click(screen.getByRole('button', { name: de.splitRun }));
  expect(await screen.findByRole('alert')).toHaveTextContent(de.splitterErrColorMeshOpen);
});
