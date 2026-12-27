import { fireEvent, screen } from '@testing-library/react';
import { useMemo, useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { de } from '../../i18n/de';
import { cutPlaneOf, defaultPlane, type Box, type PlaneSpec } from '../../lib/splitPlanes';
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

  it('rolls back a live position preview if later digits exceed the axis bounds', () => {
    show(<Both />);
    const field = screen.getByLabelText<HTMLInputElement>(de.splitPosition);
    const type = (value: string) => fireEvent.change(field, { target: { value } });
    const plane = () => getPlaneEditor()?.settings.planes[0].position;
    type('30');
    fireEvent.keyDown(field, { key: 'Enter' });
    type('9');
    expect(plane()).toBe(9);
    for (const draft of ['99', '999', '9999', '99999']) type(draft);
    expect(plane()).toBe(30);
    fireEvent.blur(field);
    expect(field).toHaveValue('99999');
    expect(field.validationMessage).toBe(de.splitInvalidNumber);
    expect(plane()).toBe(30);
    type('25');
    fireEvent.blur(field);
    type('5');
    type('-');
    expect(plane()).toBe(25);
  });

  it('keeps invalid drafts out of the preview and steps within the axis bounds', () => {
    show(<Both />);
    const field = screen.getByLabelText<HTMLInputElement>(de.splitPosition);
    for (const value of ['abc', '99999', '-5']) {
      fireEvent.change(field, { target: { value } });
      fireEvent.blur(field);
      expect(field).toHaveValue(value);
      expect(field.validationMessage).toBe(de.splitInvalidNumber);
      expect(getPlaneEditor()?.settings.planes[0].position).toBe(20);
    }
    fireEvent.change(field, { target: { value: '39,99' } });
    expect(field).toBeValid();
    fireEvent.keyDown(field, { key: 'ArrowUp' });
    expect(position()).toBe('40');
    fireEvent.keyDown(field, { key: 'ArrowDown' });
    expect(position()).toBe('39');
  });

  it('checks the actual axis extent even when its endpoints round to tenths', () => {
    const bounds: Box = { min: [0, -2.037, 0], max: [20, 10.079, 40] };
    const plane = defaultPlane(bounds, 'y');
    const onChange = vi.fn();
    show(<PlaneCutPanel box={bounds} settings={{ planes: [plane], selectedId: plane.id, cap: true, keep: 'both', spread: 0 }} onChange={onChange} />);
    const field = screen.getByLabelText(de.splitPosition);
    fireEvent.change(field, { target: { value: '10,09' } });
    expect(field).toBeInvalid();
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(field, { target: { value: '-2,03' } });
    expect(field).toBeValid();
    expect(onChange).toHaveBeenCalledWith(expect.objectContaining({ planes: [{ ...plane, position: -2.03 }] }));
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

describe('PlaneCutPanel cut face', () => {
  const latest: { planes: PlaneSpec[] } = { planes: [] };
  function Form({ canRegion = true, initial }: { canRegion?: boolean; initial?: (plane: PlaneSpec) => PlaneSpec[] }) {
    const [settings, setSettings] = useState<PlaneCutSettings>(() => {
      const plane = defaultPlane(box);
      const planes = initial ? initial(plane) : [plane];
      return { planes, selectedId: planes[0].id, cap: true, keep: 'both', spread: 0 };
    });
    latest.planes = settings.planes;
    return <PlaneCutPanel box={box} settings={settings} onChange={setSettings} canRegion={canRegion} />;
  }
  const openBlock = () => fireEvent.click(screen.getByRole('button', { name: new RegExp(de.splitRegionBlock) }));
  const shape = (label: string) => screen.getByRole('radio', { name: label });
  const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;

  it.each([
    [de.splitPosition, 'position'], [de.splitTilt, 'tilt'], [de.splitTiltTurn, 'tiltDirection'],
    [de.splitRegionWidth, 'width'], [de.splitRegionHeight, 'height'], [de.splitRegionRadius, 'radius'],
    [de.splitRegionCenterX, 'centerU'], [de.splitRegionCenterY, 'centerV'], [de.splitRegionRotation, 'rotationDeg'],
  ] as const)('validates %s and steps by one', (label, key) => {
    show(<Form initial={plane => [{ ...plane, tilt: 5 }]} />);
    openBlock();
    fireEvent.click(shape(key === 'radius' ? de.splitRegionCircle : de.splitRegionRect));
    const input = field(label);
    const before = latest.planes[0];
    for (const value of ['abc', key === 'rotationDeg' || key === 'tiltDirection' ? '999' : '100001']) {
      fireEvent.change(input, { target: { value } });
      fireEvent.blur(input);
      expect(input).toHaveValue(value);
      expect(input).toBeInvalid();
      expect(screen.getByRole('alert')).toHaveTextContent(de.splitInvalidNumber);
      expect(latest.planes[0]).toEqual(before);
    }
    const current = () => ({ ...latest.planes[0], ...latest.planes[0].region })[key];
    fireEvent.change(input, { target: { value: '12,5' } });
    expect(input).toBeValid();
    const applied = key === 'tilt' || key === 'tiltDirection' ? 13 : 12.5;
    expect(current()).toBe(applied);
    fireEvent.keyDown(input, { key: 'ArrowUp' });
    expect(current()).toBe(applied + 1);
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(current()).toBe(applied);
  });

  it('anchors every invisible radio at its own label, so focusing it can never scroll the outer window box (#189)', () => {
    // jsdom does not scroll anything, so this only pins the pattern: a `sr-only` input is absolutely positioned and hangs on the nearest
    // positioned ancestor. Without `relative` on the label that is a far-away box, and the focus scrolls the overflow-hidden app frame.
    const { container } = show(<Form />);
    openBlock();
    fireEvent.click(shape(de.splitRegionRect));
    const hidden = Array.from(container.querySelectorAll<HTMLInputElement>('input.sr-only'));
    expect(hidden.length).toBeGreaterThanOrEqual(6); // 3 axes, 3 shapes
    for (const input of hidden) expect(input.closest('label')).toHaveClass('relative');
  });

  it('lets a negative centre be typed and keeps two decimals (#189)', () => {
    show(<Form />);
    openBlock();
    fireEvent.click(shape(de.splitRegionRect));
    const centre = field(de.splitRegionCenterX);
    fireEvent.change(centre, { target: { value: '-' } });
    expect(centre.value).toBe('-');
    fireEvent.change(centre, { target: { value: '-17.9' } });
    expect(centre.value).toBe('-17.9');
    expect(latest.planes[0].region?.centerU).toBe(-17.9);
    fireEvent.change(centre, { target: { value: '39,15' } });
    expect(latest.planes[0].region?.centerU).toBe(39.15);
  });

  it('does not claim that every plane cuts the whole model once a plane has a cut face (#189)', () => {
    const { unmount } = show(<Form initial={first => [first, { ...defaultPlane(box, 'x'), position: 5 }]} />);
    expect(screen.getByText(de.splitPlaneIntroMany)).toBeInTheDocument();
    unmount();
    show(<Form initial={first => [{ ...first, region: { shape: 'rect', width: 4, height: 4, radius: 2, centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: false } }, { ...defaultPlane(box, 'x'), position: 5 }]} />);
    expect(screen.queryByText(de.splitPlaneIntroMany)).toBeNull();
    expect(screen.getByText(de.splitPlaneIntroManyFace)).toBeInTheDocument();
  });

  it('offers the block only with the engine ability', () => {
    const { unmount } = show(<Form canRegion={false} />);
    expect(screen.queryByText(de.splitRegionBlock)).toBeNull();
    unmount();
    show(<Form />);
    openBlock();
    expect(shape(de.splitRegionNone)).toBeChecked();
    expect(latest.planes[0].region).toBeUndefined();
  });

  it('starts a rectangle at half the model, edits it and drops it with "Unlimited"', () => {
    show(<Form />);
    openBlock();
    fireEvent.click(shape(de.splitRegionRect));
    // Box 20 x 10 x 40, z axis: u = +Y (10), v = -X (20).
    expect(latest.planes[0].region).toMatchObject({ shape: 'rect', width: 5, height: 10, centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: false });
    fireEvent.change(field(de.splitRegionWidth), { target: { value: '12.5' } });
    fireEvent.change(field(de.splitRegionCenterX), { target: { value: '-3' } });
    fireEvent.change(field(de.splitRegionRotation), { target: { value: '-90' } });
    expect(latest.planes[0].region).toMatchObject({ width: 12.5, centerU: -3, rotationDeg: 270 });
    // A size can never become 0 or negative, so the engine is never sent an invalid face.
    fireEvent.change(field(de.splitRegionHeight), { target: { value: '0' } });
    expect(latest.planes[0].region?.height).toBe(10);
    fireEvent.change(field(de.splitRegionHeight), { target: { value: '9999999' } });
    expect(latest.planes[0].region?.height).toBe(10);
    fireEvent.click(shape(de.splitRegionCircle));
    expect(latest.planes[0].region).toMatchObject({ shape: 'circle', width: 12.5 });
    expect(screen.queryByLabelText(de.splitRegionWidth)).toBeNull();
    fireEvent.change(field(de.splitRegionRadius), { target: { value: '4' } });
    expect(latest.planes[0].region?.radius).toBe(4);
    fireEvent.click(shape(de.splitRegionNone));
    expect(latest.planes[0].region).toBeUndefined();
    expect(screen.queryByLabelText(de.splitRegionRadius)).toBeNull();
  });

  it('keeps the state per plane and only for that plane', () => {
    show(<Form initial={first => [first, { ...defaultPlane(box, 'x'), position: 5 }]} />);
    openBlock();
    fireEvent.click(shape(de.splitRegionCircle));
    fireEvent.click(screen.getByLabelText(de.splitRegionEnclosed));
    expect(latest.planes[0].region).toMatchObject({ shape: 'circle', onlyEnclosed: true });
    expect(latest.planes[1].region).toBeUndefined();
    fireEvent.click(screen.getAllByRole('radio', { name: /Ebene 2/ })[0]);
    expect(shape(de.splitRegionNone)).toBeChecked();
    fireEvent.click(shape(de.splitRegionRect));
    expect(latest.planes[1].region).toMatchObject({ shape: 'rect', onlyEnclosed: false });
    fireEvent.click(screen.getAllByRole('radio', { name: /Ebene 1/ })[0]);
    expect(shape(de.splitRegionCircle)).toBeChecked();
    expect(screen.getByLabelText(de.splitRegionEnclosed)).toBeChecked();
  });

  it('explains the frame the face is measured in', () => {
    show(<Form />);
    openBlock();
    fireEvent.click(shape(de.splitRegionRect));
    // z axis: u = +Y, v = -X
    expect(screen.getByText(de.splitRegionDirections.replace('{0}', '+Y').replace('{1}', '−X'))).toBeInTheDocument();
  });

  it('draws the plane as the face in the preview', () => {
    const plane = { ...defaultPlane(box), region: { shape: 'rect' as const, width: 4, height: 4, radius: 1, centerU: 0, centerV: 0, rotationDeg: 0, onlyEnclosed: false } };
    show(<SplitPreview meshes={meshes} box={box} planes={[cutPlaneOf(plane, box)]} selected={0} spread={0} showCaps />);
    expect(screen.getByRole('img', { name: de.splitPreviewLabel })).toBeInTheDocument();
  });

  it('shows positions with the decimal comma of the app language', () => {
    localStorage.setItem('3mf-katalog-language', 'de');
    const plane = { ...defaultPlane(box), position: 8.8 };
    show(<PlaneCutPanel box={box} settings={{ planes: [plane], selectedId: plane.id, cap: true, keep: 'both', spread: 0 }} onChange={() => {}} />);
    expect(screen.getByText(/8,8/)).toBeInTheDocument();
    expect(screen.queryByText(/8\.8/)).not.toBeInTheDocument();
    localStorage.clear();
  });
});
