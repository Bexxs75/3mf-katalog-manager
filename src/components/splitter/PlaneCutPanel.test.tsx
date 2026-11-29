import { fireEvent, screen } from '@testing-library/react';
import { useMemo, useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { de } from '../../i18n/de';
import { cutPlaneOf, defaultPlane, type Box } from '../../lib/splitPlanes';
import { PlaneCutPanel, type PlaneCutSettings } from './PlaneCutPanel';
import { SplitPreview } from './SplitPreview';
import { getPlaneEditor } from './planeEditorBridge';
import { show } from './testSupport';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
// The bed outline is covered by the planeDrag tests; here the printer list just never answers.
vi.mock('../../lib/api/printers', () => ({ listPrinters: vi.fn(() => new Promise(() => {})) }));

const box: Box = { min: [0, 0, 0], max: [20, 10, 40] };
const meshes = [{ position: new Float32Array([0, 0, 0, 20, 0, 0, 20, 10, 40, 0, 10, 40]), normal: null, index: new Uint32Array([0, 1, 2, 0, 2, 3]) }];

/** Form and preview side by side, as the workspace shows them. */
function Both({ locked = false, tilt = 0 }: { locked?: boolean; tilt?: number }) {
  const [settings, setSettings] = useState<PlaneCutSettings>(() => {
    const plane = { ...defaultPlane(box), tilt };
    return { planes: [plane], selectedId: plane.id, cap: true, keep: 'both', spread: 0 };
  });
  const planes = useMemo(() => settings.planes.map(p => cutPlaneOf(p, box)), [settings]);
  return (
    <>
      <SplitPreview meshes={meshes} box={box} planes={planes} selected={0} spread={0} showCaps />
      <fieldset disabled={locked}><PlaneCutPanel box={box} settings={settings} onChange={setSettings} /></fieldset>
    </>
  );
}

const position = () => (screen.getByLabelText(de.splitPosition) as HTMLInputElement).value;

describe('PlaneCutPanel with the preview', () => {
  it('moves the plane with the arrow keys on the preview: 1 mm, Shift 10 mm, Home/End to the ends', () => {
    show(<Both />);
    const preview = screen.getByRole('slider', { name: de.splitPreviewMoveLabel.replace('{0}', '1') });
    expect(preview).toHaveAttribute('tabindex', '0');
    expect(preview).toHaveAttribute('aria-valuetext', de.splitPreviewMoveValue.replace('{0}', de.splitAxisZ).replace('{1}', '20'));
    fireEvent.keyDown(preview, { key: 'ArrowUp' });
    expect(position()).toBe('21');
    fireEvent.keyDown(preview, { key: 'ArrowDown', shiftKey: true });
    expect(position()).toBe('11');
    fireEvent.keyDown(preview, { key: 'End' });
    expect(position()).toBe('40');
    expect(preview).toHaveAttribute('aria-valuenow', '40');
  });

  it('gives the position slider the same steps', () => {
    show(<Both />);
    const slider = screen.getByRole('slider', { name: de.splitPositionSlider });
    fireEvent.keyDown(slider, { key: 'ArrowRight', shiftKey: true });
    expect(position()).toBe('30');
    fireEvent.keyDown(slider, { key: 'ArrowLeft' });
    expect(position()).toBe('29');
  });

  it('centres the plane from the preview', () => {
    show(<Both />);
    fireEvent.change(screen.getByLabelText(de.splitPosition), { target: { value: '5' } });
    // Without WebGL the view buttons are gone; the form keeps its own "Middle" button.
    fireEvent.click(screen.getByRole('button', { name: de.splitPositionMiddle }));
    expect(position()).toBe('20');
  });

  it('a locked form locks the preview too', () => {
    show(<Both locked />);
    expect(getPlaneEditor()?.disabled).toBe(true);
    expect(screen.queryByRole('slider', { name: de.splitPreviewMoveLabel.replace('{0}', '1') })).toBeNull();
    expect(screen.getByRole('img', { name: de.splitPreviewLabel })).toBeInTheDocument();
  });

  it('keeps the tilt in a collapsed "Angled cut" block that explains the direction', () => {
    show(<Both />);
    // Tilt, caps, kept parts and spread wait under "Advanced", closed for a plain plane.
    const advanced = screen.getByText(de.splitAdvanced).closest('details')!;
    expect(advanced).not.toHaveAttribute('open');
    advanced.open = true;
    const toggle = screen.getByRole('button', { name: de.splitTiltBlock });
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    expect(screen.getByLabelText(de.splitTilt)).not.toBeVisible();
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByLabelText(de.splitTilt)).toBeVisible();
    expect(screen.getByLabelText(de.splitTiltTurn)).toBeDisabled();
    fireEvent.change(screen.getByLabelText(de.splitTilt), { target: { value: '15' } });
    expect(screen.getByLabelText(de.splitTiltTurn)).toBeEnabled();
    expect(screen.getByLabelText(de.splitTiltTurn)).toHaveAccessibleDescription(de.splitTiltTurnHint.replace('{0}', '+X').replace('{1}', '+Y').replace('{2}', '−X'));
    fireEvent.click(screen.getByRole('button', { name: de.splitTiltReset }));
    expect((screen.getByLabelText(de.splitTilt) as HTMLInputElement).value).toBe('0');
  });

  it('opens the block for a tilted plane and names the tilt while closed', () => {
    show(<Both tilt={20} />);
    expect(screen.getByText(de.splitAdvanced).closest('details')).toHaveAttribute('open');
    const toggle = screen.getByRole('button', { name: new RegExp(de.splitTiltBlock) });
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
    fireEvent.click(toggle);
    expect(toggle).toHaveTextContent(de.splitTiltBlockActive.replace('{0}', '20'));
  });

  it('withdraws from the preview when it closes', () => {
    const { unmount } = show(<Both />);
    expect(getPlaneEditor()).not.toBeNull();
    unmount();
    expect(getPlaneEditor()).toBeNull();
  });
});
