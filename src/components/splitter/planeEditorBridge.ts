import { useSyncExternalStore } from 'react';
import type { Box, RegionSpec } from '../../lib/splitPlanes';
import type { PlaneCutSettings } from './PlaneCutPanel';

/**
 * The plane form lends the 3D preview its settings and its change handler, so
 * dragging the arrow in the preview edits the same state as the slider. Both
 * sit side by side in the splitter workspace; this keeps the workspace out of
 * the wiring. Only one plane form exists at a time.
 */
export interface PlaneEditor {
  box: Box;
  settings: PlaneCutSettings;
  onChange: (next: PlaneCutSettings) => void;
  /** The form is locked (a cut is running): the preview must not edit either. */
  disabled: boolean;
}

let current: PlaneEditor | null = null;
const listeners = new Set<() => void>();

export function setPlaneEditor(editor: PlaneEditor | null) {
  current = editor;
  listeners.forEach(listener => listener());
}

/** Latest editor, for event handlers that must not act on a stale render. */
export const getPlaneEditor = () => current;

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};

export function usePlaneEditor() {
  return useSyncExternalStore(subscribe, getPlaneEditor, getPlaneEditor);
}

/** Moves the selected plane of the current editor; returns false when there is none or it is locked. */
export function moveSelectedPlane(position: number): boolean {
  const editor = current;
  if (!editor || editor.disabled) return false;
  const { settings } = editor;
  const selected = settings.planes.find(p => p.id === settings.selectedId) ?? settings.planes[0];
  if (!selected || selected.position === position) return !!selected;
  editor.onChange({ ...settings, planes: settings.planes.map(p => (p.id === selected.id ? { ...p, position } : p)) });
  return true;
}

/** Changes the cut face of the selected plane of the current editor (a handle drag in the preview); false when there is none, it is locked or the plane has no face. */
export function patchSelectedRegion(patch: Partial<RegionSpec>): boolean {
  const editor = current;
  if (!editor || editor.disabled) return false;
  const { settings } = editor;
  const selected = settings.planes.find(p => p.id === settings.selectedId) ?? settings.planes[0];
  if (!selected?.region) return false;
  editor.onChange({ ...settings, planes: settings.planes.map(p => (p.id === selected.id ? { ...p, region: { ...selected.region!, ...patch } } : p)) });
  return true;
}
