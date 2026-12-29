import { useSyncExternalStore } from 'react';
import { FILAMENT_PALETTE } from '../../lib/filamentColors';
import type { GeometryColor, ParsedMesh } from '../../lib/parseModelGeometry';
import {
  buildPaintMesh, extendPath, fillRegion, paintBrush, paintFill, paintHeightBand, redoChange, roundPoint, strokesFit, undoChange,
  type PaintChange, type PaintMesh, type PaintMode, type PaintStroke,
} from '../../lib/paintMesh';
import type { Vec3 } from '../../lib/splitPlanes';
import type { PrinterSlot } from './printerPalette';

/**
 * A filament slot of the palette; `added`/`edited` slots go to the engine with their colour.
 * `printer` marks a colour taken from a spool loaded in the chosen printer; `fileColor` is then
 * the colour the file has for that slot, when it is another one (kept visible, never lost).
 */
export interface PaintSlot { filament: number; color: string; name?: string; added?: boolean; edited?: boolean; printer?: boolean; fileColor?: string; auto?: boolean }
export interface PaintSettings {
  mode: PaintMode;
  filament: number;
  /** Brush diameter, mm. */
  brushMm: number;
  angleDeg: number;
  /** Middle and thickness of the height band, mm. */
  bandZ: number;
  bandMm: number;
}
interface Entry { stroke: PaintStroke; change: PaintChange }
/** What the preview has to redraw: some triangles, or every colour (a slot changed its colour). */
export type PaintRedraw = { triangles: Uint32Array } | { all: true };

/** Most slots the palette offers (the slicers' paint states go up to 16 filaments in practice). */
export const MAX_PAINT_SLOTS = 16;
export const BRUSH_RANGE: [number, number] = [0.2, 40];
export const ANGLE_RANGE: [number, number] = [1, 90];
/** Start value of the smart fill: 20–30° separates roofs, towers and walls; 10° only caught a strip of a roof. */
export const DEFAULT_ANGLE_DEG = 25;
const DEFAULT_BASE = '#d9d9d9';

const clamp = (v: number, [lo, hi]: [number, number]) => Math.min(hi, Math.max(lo, v));

/** The slots the file itself has (its filament list, then the colours the model shows), without gaps or defaults. */
function fileSlots(palette: GeometryColor[], project: GeometryColor[]): Map<number, PaintSlot> {
  const seen = new Map<number, PaintSlot>();
  for (const entry of [...project, ...palette]) {
    if (!entry.filament || seen.has(entry.filament) || entry.filament > MAX_PAINT_SLOTS) continue;
    seen.set(entry.filament, { filament: entry.filament, color: /^#[0-9a-f]{6}/i.test(entry.color) ? entry.color.slice(0, 7) : DEFAULT_BASE, name: entry.name || undefined });
  }
  return seen;
}

/**
 * The palette at the start: the project's filament slots, at least slot 1. `project` lists every
 * slot of the slicer project (also unused ones) and wins over the colours the model shows, so the
 * palette shows the colours the file has.
 */
export function initialSlots(palette: GeometryColor[], project: GeometryColor[] = []): PaintSlot[] {
  const seen = fileSlots(palette, project);
  if (!seen.size) seen.set(1, { filament: 1, color: /^#[0-9a-f]{6}/i.test(palette[0]?.color ?? '') ? palette[0].color.slice(0, 7) : DEFAULT_BASE });
  // Gaps (slot 1 and 3 used, 2 not) get a colour of their own so the numbers stay the slicer's.
  const max = Math.max(...seen.keys());
  for (let n = 1; n <= max; n++) if (!seen.has(n)) seen.set(n, { filament: n, color: FILAMENT_PALETTE[(n - 1) % FILAMENT_PALETTE.length] });
  return [...seen.values()].sort((a, b) => a.filament - b.filament);
}

/** A model with one colour gets a second one to paint with (sent only once it is used). */
function withSecondColour(slots: PaintSlot[]): PaintSlot[] {
  if (slots.length !== 1 || slots[0].filament >= MAX_PAINT_SLOTS) return slots;
  return [...slots, { filament: slots[0].filament + 1, color: slots[0].color.toLowerCase() === '#2e86de' ? '#e67e22' : '#2e86de', added: true, auto: true }];
}

/**
 * The paint session of the splitter: the preview mesh with its colours, the palette, the settings of
 * the tool and the strokes with their undo history. Lives as long as the model is open, so switching
 * tools keeps the painting. The engine gets the strokes (`strokes`) when the painting is applied.
 */
export class PaintStore {
  mesh: PaintMesh | null = null;
  preparing = false;
  slots: PaintSlot[];
  settings: PaintSettings;
  private past: Entry[] = [];
  private future: Entry[] = [];
  private live: Entry | null = null;
  private version = 0;
  /** Set once per model session when the colour fill painted the whole, still unpainted object; the panel shows a note. */
  wholeObjectNote = false;
  private wholeObjectNoted = false;
  private listeners = new Set<() => void>();
  private redraws = new Set<(redraw: PaintRedraw) => void>();

  /** The slot the unpainted model has; it stays in the palette whatever printer is chosen. */
  private readonly baseFilament: number;
  /** The colours of the chosen printer's loaded spools, or null when the model's own palette is used. */
  printerSlots: PrinterSlot[] | null = null;

  /** Whether the file has a filament list of a slicer project; without one the engine writes the whole palette. */
  readonly hasFilamentList: boolean;

  constructor(private readonly meshes: ParsedMesh[], private readonly palette: GeometryColor[], readonly box: { min: Vec3; max: Vec3 }, private readonly project: GeometryColor[] = []) {
    this.hasFilamentList = project.length > 0;
    this.slots = withSecondColour(initialSlots(palette, project));
    this.baseFilament = initialSlots(palette, project)[0].filament;
    const height = box.max[2] - box.min[2];
    this.settings = {
      mode: 'brush', filament: this.slots[1]?.filament ?? this.slots[0].filament, brushMm: 3, angleDeg: DEFAULT_ANGLE_DEG,
      bandZ: clamp(Math.round(((box.min[2] + box.max[2]) / 2) * 10) / 10, [box.min[2], box.max[2]]),
      bandMm: clamp(Math.max(0.2, Math.round((height / 20) * 10) / 10), [0.1, Math.max(0.1, height)]),
    };
  }

  /** Builds the preview mesh after the "preparing" note had a chance to show. */
  prepare() {
    if (this.mesh || this.preparing) return;
    this.preparing = true;
    this.changed();
    setTimeout(() => {
      const slotsBefore = this.slots.length;
      // Colours from the model's colour ranges, by filament number of the palette entries.
      this.mesh = buildPaintMesh(this.meshes, this.palette, { defaultFilament: this.baseFilament });
      for (let t = 0; t < this.mesh.count; t++) {
        const f = this.mesh.colors[t];
        if (f && f <= MAX_PAINT_SLOTS && !this.slots.some(s => s.filament === f)) this.slots = [...this.slots, { filament: f, color: FILAMENT_PALETTE[(f - 1) % FILAMENT_PALETTE.length] }].sort((a, b) => a.filament - b.filament);
      }
      this.preparing = false;
      if (this.slots.length !== slotsBefore) this.emit({ all: true });
      this.changed();
    }, 30);
  }

  subscribe = (listener: () => void) => { this.listeners.add(listener); return () => { this.listeners.delete(listener); }; };
  snapshot = () => this.version;
  onRedraw(listener: (redraw: PaintRedraw) => void) { this.redraws.add(listener); return () => { this.redraws.delete(listener); }; }
  private changed() { this.version++; for (const l of this.listeners) l(); }
  private emit(redraw: PaintRedraw) { for (const l of this.redraws) l(redraw); }

  get canUndo() { return this.past.length > 0; }
  get canRedo() { return this.future.length > 0; }
  get steps() { return this.past.length; }
  /** The strokes in order, as the engine takes them. */
  get strokes(): PaintStroke[] { return this.past.map(e => e.stroke); }
  /**
   * Slots whose colour the project does not have yet (added) or that the user changed. A file
   * without a filament list gets the whole palette up to the highest slot in use, so the new
   * list holds the colours shown here.
   */
  get filamentColors() {
    const used = new Set(this.past.map(e => e.stroke.color));
    const pick = (s: PaintSlot) => ({ filament: s.filament, color: s.color.toUpperCase() });
    if (!this.hasFilamentList) {
      const last = Math.max(0, ...this.slots.filter(s => !s.added || used.has(s.filament)).map(s => s.filament));
      return this.slots.filter(s => s.filament <= last).map(pick);
    }
    return this.slots.filter(s => (s.added && used.has(s.filament)) || (!s.added && s.edited) || (!s.added && !!s.fileColor && used.has(s.filament))).map(pick);
  }
  get dirty() { return this.past.length > 0 || this.slots.some(s => !s.added && s.edited); }
  colorOf(filament: number) { return this.slots.find(s => s.filament === filament)?.color ?? DEFAULT_BASE; }

  set(patch: Partial<PaintSettings>) {
    const next = { ...this.settings, ...patch };
    next.brushMm = Math.round(clamp(next.brushMm, BRUSH_RANGE) * 100) / 100;
    next.angleDeg = Math.round(clamp(next.angleDeg, ANGLE_RANGE) * 10) / 10;
    const height = Math.max(0.1, this.box.max[2] - this.box.min[2]);
    next.bandMm = clamp(Math.round(next.bandMm * 100) / 100, [0.1, height]);
    next.bandZ = clamp(Math.round(next.bandZ * 100) / 100, [this.box.min[2], this.box.max[2]]);
    this.settings = next;
    if (next.mode !== 'bucket') this.wholeObjectNote = false;
    this.changed();
  }

  /** Picks the n-th slot (1-based position in the palette, as the number keys do). */
  pickSlot(position: number) {
    const slot = this.slots[position - 1];
    if (slot) this.set({ filament: slot.filament });
  }

  /** The slots of the strokes and of the model's own colours: they must stay in the palette. */
  private usedNumbers(): Set<number> {
    const used = new Set<number>([this.baseFilament, ...this.past.map(e => e.stroke.color)]);
    if (this.mesh) for (let t = 0; t < this.mesh.count; t++) used.add(this.mesh.colors[t]);
    used.delete(0);
    return used;
  }

  /**
   * Takes the colours of the spools loaded in a printer (`null` or none: the model's own palette
   * again). The printer's colour wins over the file's for the same number; where it differs, the
   * file's colour stays visible on the slot. Numbers the file or a stroke uses and the printer has
   * no spool for stay with their colour, so no stroke ever loses its slot and nothing is renumbered.
   */
  setPrinterSlots(printer: PrinterSlot[] | null) {
    const chosen = printer?.length ? printer : null;
    this.printerSlots = chosen;
    const old = this.slots;
    const out = new Map<number, PaintSlot>();
    if (!chosen) {
      for (const slot of withSecondColour(initialSlots(this.palette, this.project))) out.set(slot.filament, slot);
    } else {
      for (const slot of fileSlots(this.palette, this.project).values()) out.set(slot.filament, slot);
      for (const spool of chosen) {
        const file = out.get(spool.filament);
        if (!file) out.set(spool.filament, { filament: spool.filament, color: spool.color, name: spool.name, added: true, printer: true });
        else out.set(spool.filament, { ...file, color: spool.color, name: spool.name, printer: true, fileColor: file.color.toLowerCase() === spool.color.toLowerCase() ? undefined : file.color });
      }
    }
    const covered = new Set(chosen?.map(s => s.filament));
    // What the user did by hand stays, unless the printer now has that number.
    for (const slot of old) {
      if (slot.printer || covered.has(slot.filament)) continue;
      const here = out.get(slot.filament);
      if (here && slot.edited) out.set(slot.filament, { ...here, color: slot.color, edited: true, name: undefined });
      else if (!here && slot.added && !slot.auto) out.set(slot.filament, slot);
    }
    for (const n of this.usedNumbers()) {
      if (out.has(n) || n > MAX_PAINT_SLOTS) continue;
      const before = old.find(s => s.filament === n);
      out.set(n, before ? { ...before } : { filament: n, color: FILAMENT_PALETTE[(n - 1) % FILAMENT_PALETTE.length] });
    }
    const slots = withSecondColour([...out.values()].sort((a, b) => a.filament - b.filament));
    this.slots = slots;
    if (!slots.some(s => s.filament === this.settings.filament)) this.settings = { ...this.settings, filament: slots[1]?.filament ?? slots[0].filament };
    this.emit({ all: true });
    this.changed();
  }

  addSlot(color: string): number | null {
    if (this.slots.length >= MAX_PAINT_SLOTS) return null;
    const filament = Math.max(0, ...this.slots.map(s => s.filament)) + 1;
    this.slots = [...this.slots, { filament, color, added: true }];
    this.set({ filament });
    return filament;
  }

  editSlot(filament: number, color: string) {
    this.slots = this.slots.map(s => (s.filament === filament ? { ...s, color, edited: !s.added || s.edited, name: undefined } : s));
    this.emit({ all: true });
    this.changed();
  }

  /** Painted area per filament in the preview, mm² (for the comparison with what the engine applied). */
  areas(): Map<number, number> {
    const out = new Map<number, number>();
    const mesh = this.mesh;
    if (!mesh) return out;
    const p = mesh.positions;
    for (let t = 0; t < mesh.count; t++) {
      const o = t * 9;
      const ux = p[o + 3] - p[o], uy = p[o + 4] - p[o + 1], uz = p[o + 5] - p[o + 2];
      const vx = p[o + 6] - p[o], vy = p[o + 7] - p[o + 1], vz = p[o + 8] - p[o + 2];
      const area = 0.5 * Math.hypot(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
      out.set(mesh.colors[t], (out.get(mesh.colors[t]) ?? 0) + area);
    }
    return out;
  }

  /** Room for one more stroke in the request? */
  private fits(extra: PaintStroke) { return strokesFit([...this.strokes, extra]); }

  private push(entry: Entry) {
    this.past.push(entry);
    this.future = [];
    this.emit({ triangles: entry.change.triangles });
    this.changed();
  }

  /** A brush stroke starts under the pointer (`triangle` = the preview triangle hit). */
  beginStroke(point: Vec3, triangle: number, normal: Vec3): boolean {
    if (!this.mesh || this.live) return false;
    const { filament: color, brushMm } = this.settings;
    const stroke: PaintStroke = { mode: 'brush', color, radiusMm: brushMm / 2, path: [roundPoint(point)], normal: roundPoint(normal) };
    if (!this.fits(stroke)) return false;
    const change = paintBrush(this.mesh, [triangle], stroke.path, stroke.radiusMm, color);
    this.live = { stroke, change };
    this.emit({ triangles: change.triangles });
    return true;
  }

  extendStroke(point: Vec3, triangle: number) {
    const entry = this.live;
    if (!entry || !this.mesh || entry.stroke.mode !== 'brush') return;
    const path = entry.stroke.path;
    const last = path[path.length - 1];
    if (!extendPath(path, point, entry.stroke.radiusMm)) return;
    const step = paintBrush(this.mesh, [triangle], [last, path[path.length - 1]], entry.stroke.radiusMm, entry.stroke.color);
    if (!step.triangles.length) return;
    entry.change = {
      triangles: concat(entry.change.triangles, step.triangles), before: concatBytes(entry.change.before, step.before), color: entry.change.color,
    };
    this.emit({ triangles: step.triangles });
  }

  endStroke() {
    const entry = this.live;
    this.live = null;
    if (!entry) return;
    if (entry.change.triangles.length) this.push(entry);
  }

  /** Bucket (same colour) or smart fill (up to sharp edges) from the triangle hit. */
  fill(point: Vec3, triangle: number, normal: Vec3) {
    if (!this.mesh) return;
    const { filament: color, mode, angleDeg } = this.settings;
    const stroke: PaintStroke = mode === 'smart'
      ? { mode: 'smart', color, seed: roundPoint(point), normal: roundPoint(normal), maxEdgeAngleDeg: angleDeg }
      : { mode: 'bucket', color, seed: roundPoint(point), normal: roundPoint(normal) };
    if (!this.fits(stroke)) return;
    const change = paintFill(this.mesh, triangle, color, mode === 'smart' ? { maxEdgeAngleDeg: angleDeg } : { sameColor: true });
    if (change.triangles.length) this.push({ stroke, change });
    if (mode === 'bucket' && !this.wholeObjectNoted && this.past.length === 1 && change.triangles.length > 0 &&
        (change.triangles.length === this.mesh.count || change.triangles.length === fillRegion(this.mesh, triangle, { connected: true }).length)) {
      this.wholeObjectNoted = true;
      this.wholeObjectNote = true;
      this.changed();
    }
  }

  /** Closes the note about the colour fill (also when the user switched to the smart fill). */
  dismissWholeObjectNote() {
    if (!this.wholeObjectNote) return;
    this.wholeObjectNote = false;
    this.changed();
  }

  /** Paints the band of the settings, or one centred on `z` (a click into the model). */
  band(z = this.settings.bandZ) {
    if (!this.mesh) return;
    const half = this.settings.bandMm / 2;
    const stroke: PaintStroke = { mode: 'height_range', color: this.settings.filament, zMinMm: Math.round((z - half) * 1000) / 1000, zMaxMm: Math.round((z + half) * 1000) / 1000 };
    if (!this.fits(stroke)) return;
    if (z !== this.settings.bandZ) this.set({ bandZ: z });
    const change = paintHeightBand(this.mesh, stroke.zMinMm, stroke.zMaxMm, stroke.color);
    if (change.triangles.length) this.push({ stroke, change });
  }

  /** The request would get too large: the panel says to apply first. */
  get full() { return !strokesFit([...this.strokes, { mode: 'bucket', color: 1, seed: [0, 0, 0] }]); }

  undo() {
    const entry = this.past.pop();
    if (!entry || !this.mesh) return;
    undoChange(this.mesh, entry.change);
    this.future.unshift(entry);
    this.emit({ triangles: entry.change.triangles });
    this.changed();
  }

  redo() {
    const entry = this.future.shift();
    if (!entry || !this.mesh) return;
    redoChange(this.mesh, entry.change);
    this.past.push(entry);
    this.emit({ triangles: entry.change.triangles });
    this.changed();
  }

  /** Takes every step back; "Redo" brings them back one by one. */
  reset() {
    while (this.past.length) this.undo();
  }
}

function concat(a: Uint32Array, b: Uint32Array) { const out = new Uint32Array(a.length + b.length); out.set(a); out.set(b, a.length); return out; }
function concatBytes(a: Uint8Array, b: Uint8Array) { const out = new Uint8Array(a.length + b.length); out.set(a); out.set(b, a.length); return out; }

/** Re-renders a component on every change of the store. */
export function usePaintStore(store: PaintStore | null) {
  useSyncExternalStore(store?.subscribe ?? noopSubscribe, store?.snapshot ?? zero, store?.snapshot ?? zero);
}
const noopSubscribe = () => () => {};
const zero = () => 0;

/**
 * Differences between the painting the engine applied (area per filament, mm²) and the preview. Only the
 * colours that were painted with count. Brush rims are cut exactly by the engine and by whole pieces in
 * the preview, so small differences are normal: 5 mm² or 3 % of the smaller area are let through.
 */
export function paintingDifferences(preview: Map<number, number>, applied: Map<number, number>, painted: Iterable<number>): { filament: number; previewMm2: number; appliedMm2: number }[] {
  const differences = [];
  for (const filament of new Set(painted)) {
    const a = preview.get(filament) ?? 0, b = applied.get(filament) ?? 0;
    if (Math.abs(a - b) > Math.max(5, 0.03 * Math.min(a, b))) differences.push({ filament, previewMm2: a, appliedMm2: b });
  }
  return differences;
}
