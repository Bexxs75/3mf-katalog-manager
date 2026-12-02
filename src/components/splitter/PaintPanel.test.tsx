import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '../../lib/transport';
import { buildPaintMesh } from '../../lib/paintMesh';
import { PaintPanel } from './PaintPanel';
import { PaintStore } from './paintStore';
import { de } from '../../i18n/de';
import { props, show } from './testSupport';
vi.mock('../../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ Channel: class { onmessage = () => {}; } }));
beforeEach(() => vi.mocked(invoke).mockReset());

it('sends the chosen smart angle and retains colour and area details from the applied result', async () => {
  const meshes = [{ position: new Float32Array([0, 0, 0, 10, 0, 0, 0, 20, 0]), normal: null, index: new Uint32Array([0, 1, 2]) }];
  const store = new PaintStore(meshes, [], { min: [0, 0, 0], max: [10, 20, 0] });
  store.mesh = buildPaintMesh(meshes, [], { targetEdgeMm: 100 });
  const p = props();
  show(<PaintPanel {...p} store={store} active simplified={false} sourceTriangles={1} />);
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(de.splitPaintModeSmart) }));
  fireEvent.change(screen.getByRole('spinbutton', { name: de.splitPaintEdgeAngle }), { target: { value: '90' } });
  expect(screen.getByRole('spinbutton', { name: de.splitPaintEdgeAngle })).toHaveAccessibleDescription(de.splitPaintStepsHint);
  act(() => store.fill([2, 2, 0], 0, [0, 0, 1]));
  vi.mocked(invoke).mockResolvedValue({ sessionId: 'paint', files: ['painted.3mf'], result: { warnings: [], objects: [{ objectId: 1, filaments: [{ filament: 2, areaMm2: 20 }] }] } });
  fireEvent.click(screen.getByRole('button', { name: de.splitPaintApply }));
  await waitFor(() => expect(p.onResult).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith('splitter_run', expect.objectContaining({ op: 'paint_apply', args: expect.objectContaining({ strokes: [expect.objectContaining({ mode: 'smart', maxEdgeAngleDeg: 90 })] }) }));
  expect(p.onResult.mock.calls[0][0].paintDifferences).toEqual([{ filament: 2, color: '#2e86de', previewMm2: 100, appliedMm2: 20 }]);
});
