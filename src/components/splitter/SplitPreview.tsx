import { useEffect, useId, useRef, useState, type KeyboardEvent, type MutableRefObject } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { FILAMENT_PALETTE } from '../../lib/filamentColors';
import { useT } from '../../i18n/LanguageContext';
import { createRenderLoop } from '../../lib/renderLoop';
import { addViewerLights, createViewerFloor, placeViewerFloor, watchViewerFloorTheme } from '../../lib/viewerFloor';
import { isWebGLUnavailable, markWebGLUnavailable } from '../../lib/webglAvailability';
import type { GeometryColor, ParsedMesh } from '../../lib/parseModelGeometry';
import { centerOf, partLabel, positionRange, regionOutline, sectionSegments, sizeOf, type Box, type CutPlane, type Vec3 } from '../../lib/splitPlanes';
import { dragRegion, handleSpots, rayToPlaneUv, uvToModel, visibleHandles, type HandleId } from '../../lib/regionHandles';
import { sectionBoxes } from '../../lib/regionPreview';
import { MAX_COVERED_BOXES, MAX_REGION_PLANES, MAX_SKIPPED_BOXES, applyRegionClip, type RegionClip } from './regionClip';
import {
  applyKeyMove, axisVector, bedOutline, bedOutlineFits, cellAnchors, closestOnLine, draggedPosition, keyMove, mmPerPixel, modelToWorld,
  previewCells, screenDragPosition, viewDirection, type PreviewCell, type PreviewView,
} from '../../lib/planeDrag';
import { getPlaneEditor, moveSelectedPlane, patchSelectedRegion, usePlaneEditor } from './planeEditorBridge';
import { useDefaultBed } from './useDefaultBed';
import { capturePng, type PreviewCapture } from './previewCapture';
import type { ConnectorMarker } from '../../lib/connectorPlan';
import type { FitPlanPart } from '../../lib/fitPlanView';
import { Icon, type IconName } from '../Icon';
import { useNumberFormat } from './useFormat';

/** More parts than this are not drawn one by one: every part is a full clipped copy of the model. */
export const MAX_PREVIEW_PARTS = 16;

/** Above this many triangles the section outline is left out while dragging, so the plane keeps up with the pointer. */
const OUTLINE_WHILE_DRAGGING_LIMIT = 250_000;

/** Show the painted colours of the model; `selected`/`hovered` are filament numbers, the others are dimmed. */
export interface PaintView {
  palette: GeometryColor[];
  selected: number | null;
  hovered: number | null;
  /** A click on a coloured area of the model (not a drag) reports its filament. */
  onPick?: (filament: number) => void;
}

/** The figures of a file with several: the chosen ones are worked on, the others are drawn faint. */
export interface FigureView {
  /** Figure (object id) of every mesh, in `meshes` order; null for a mesh of no figure. */
  ofMesh: (number | null)[];
  /** The chosen figures; `null` means all. */
  chosen: ReadonlySet<number> | null;
  /** Outlined: the figure under the pointer, here or in the list. */
  hovered: number | null;
  onHover?: (id: number | null) => void;
  /** A click (not a drag) on a figure; `add` with Ctrl, Shift or Cmd held. */
  onPick?: (id: number, add: boolean) => void;
}

/** Up to this many triangles the view finds the figure under the pointer while it moves. */
const HOVER_PICK_TRIANGLES = 300_000;

interface Props {
  printerId?: string | null;
  /** Filled with a function that returns the picture of the 3D view (base64 PNG, at most 512 px) while WebGL runs; `null` otherwise. */
  captureRef?: MutableRefObject<PreviewCapture | null>;
  paint?: PaintView;
  figures?: FigureView;
  /** What the camera frames and the floor covers, when it is more than `box` (the chosen figures). */
  viewBox?: Box;
  /** `side` is the part's side of the first plane (1 = A, -1 = B) when the result came from planes. */
  resultParts?: { index: number; firstMesh: number; meshCount: number; direction: Vec3; side?: number; color?: string }[];
  highlighted?: number | null;
  meshes: ParsedMesh[];
  box: Box;
  planes: CutPlane[];
  /** Index into `planes` of the plane being edited; drawn stronger. */
  selected: number;
  /** Pull the parts apart along the plane normals, mm. */
  spread: number;
  /** Show the inside of every opening in the cap colour (the caps the cut will add). */
  showCaps: boolean;
  /** Planned connectors, drawn over the parts: the cut faces they sit on are hidden inside the model. */
  markers?: ConnectorMarker[];
  /**
   * The parts of a fit plan, each kept by the cuts on its own way through the plan. `planes` then
   * only draws the cut planes; they do not divide the model.
   */
  fitParts?: FitPlanPart[];
  /**
   * With fit parts: switch between the parts in the model and the parts as they lie on the bed
   * (each by its `toBed`). `box` must then be the box of what is shown.
   */
  fitBed?: FitBedView;
  /** Show only the parts on side A or B of the selected plane (a view filter, nothing is cut away). */
  only?: 'a' | 'b' | null;
  /** With it, the A/B legend becomes the switch for `only`. */
  onOnly?: (only: 'a' | 'b' | null) => void;
}

/** The bed view of a fit plan: on or off, and the plates to outline (bed coordinates, mm). */
export interface FitBedView {
  on: boolean;
  onChange: (on: boolean) => void;
  plates: number;
  plateStride: number;
  /** The printer's bed: a rectangle from the origin, or a circle round it. */
  outline?: { width: number; depth: number; round: boolean };
}

interface Label { element: HTMLSpanElement; point: THREE.Vector3 }

interface Scene {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  controls: OrbitControls;
  /** Model space (Z up, centred) inside the Y-up world. */
  root: THREE.Group;
  geometries: THREE.BufferGeometry[];
  dynamic: THREE.Group;
  /** The catalog viewer's grid floor, under every part (and the print bed). */
  floor: ReturnType<typeof createViewerFloor>;
  /** The drag arrow of the selected plane, null when the planes cannot be edited here. */
  handle: THREE.Object3D | null;
  /** The handles of the selected plane's cut face (children carry `userData.handleId`), null without a face or an editor. */
  regionHandles: THREE.Group | null;
  labels: Label[];
  invalidate: () => void;
  frameScale: number;
}

// Side A and side B of the selected plane, as in "Only A" / "Only B".
// Warm orange against cool blue, and different in lightness as well as hue (readable with red-green
// weakness); each theme gets the variant that stands out from its own floor and background.
const SIDE_COLOURS = {
  light: { a: 0xe8601c, b: 0x4a95e8, labelA: '#a8400f', labelB: '#1f4f99' },
  dark: { a: 0xffa040, b: 0x3d8bff, labelA: '#a8400f', labelB: '#1f4f99' },
};
const hex = (value: number) => `#${value.toString(16).padStart(6, '0')}`;

let swatch: CanvasRenderingContext2D | null | undefined;

/**
 * A theme colour as three.js understands it. The themes use oklch(), which
 * THREE.Color cannot parse; a 1×1 canvas converts any CSS colour to sRGB.
 */
const colour = (container: HTMLElement, token: string, fallback: string) => {
  const value = getComputedStyle(container).getPropertyValue(token).trim();
  if (!value) return new THREE.Color(fallback);
  try {
    if (swatch === undefined) swatch = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    if (swatch) {
      swatch.clearRect(0, 0, 1, 1);
      swatch.fillStyle = fallback;
      swatch.fillStyle = value;
      swatch.fillRect(0, 0, 1, 1);
      const [r, g, b] = swatch.getImageData(0, 0, 1, 1).data;
      return new THREE.Color().setRGB(r / 255, g / 255, b / 255, THREE.SRGBColorSpace);
    }
  } catch { /* fall through to the fallback */ }
  return new THREE.Color(fallback);
};

/** A three.js plane (world space) that keeps side `side` of `plane` (model space). */
function keepPlane(plane: CutPlane, side: number, toWorld: THREE.Matrix4) {
  const normal = new THREE.Vector3(...plane.normal).multiplyScalar(side);
  const origin = new THREE.Vector3(...plane.origin);
  return new THREE.Plane().setFromNormalAndCoplanarPoint(normal, origin).applyMatrix4(toWorld);
}

function disposeGroup(group: THREE.Group) {
  for (const child of [...group.children]) {
    group.remove(child);
    child.traverse(node => {
      const object = node as THREE.Mesh;
      if (object.material) (Array.isArray(object.material) ? object.material : [object.material]).forEach(m => m.dispose());
      // Shared model geometries are owned by the scene; only per-update ones are freed here.
      if (object.geometry && object.userData.ownGeometry) object.geometry.dispose();
    });
  }
}

/** Double arrow along `axis`, drawn over the model; a thicker invisible tube makes it easy to hit. */
function dragArrow(length: number, colourValue: THREE.Color) {
  const group = new THREE.Group();
  const material = new THREE.MeshBasicMaterial({ color: colourValue, depthTest: false, transparent: true });
  const shaftRadius = length * 0.035;
  const headLength = length * 0.22;
  const shaft = new THREE.Mesh(new THREE.CylinderGeometry(shaftRadius, shaftRadius, length - 2 * headLength, 12), material);
  const up = new THREE.Mesh(new THREE.ConeGeometry(shaftRadius * 3, headLength, 16), material);
  up.position.y = length / 2 - headLength / 2;
  const down = new THREE.Mesh(new THREE.ConeGeometry(shaftRadius * 3, headLength, 16), material);
  down.position.y = -(length / 2 - headLength / 2);
  down.rotation.x = Math.PI;
  const grip = new THREE.Mesh(new THREE.SphereGeometry(shaftRadius * 2.6, 16, 12), material);
  const hit = new THREE.Mesh(new THREE.CylinderGeometry(shaftRadius * 5, shaftRadius * 5, length, 8), new THREE.MeshBasicMaterial({ visible: false }));
  for (const mesh of [shaft, up, down, grip, hit]) {
    mesh.userData.ownGeometry = true;
    mesh.renderOrder = 3;
    group.add(mesh);
  }
  return group;
}

function vec(v: THREE.Vector3): Vec3 { return [v.x, v.y, v.z]; }

/** Marker size on the screen in px (edge of the square, diameter of the sphere); the group is scaled to it every frame. */
const HANDLE_MARKER_PX = 10;
/** Radius in px of the invisible, easier to hit sphere around a marker. */
const HANDLE_HIT_PX = 11;
/** Handles closer than this on the screen (px) would melt into each other: the less important one is left out. */
const HANDLE_GAP_PX = 18;
/**
 * A grab point on the cut face: a visible marker plus a larger invisible one that is easy to hit. Built for a
 * marker of one unit half-size; `group.scale` turns that into HANDLE_MARKER_PX on the screen (see `updateHandles`).
 */
function grabPoint(id: HandleId, startScale: number, colourValue: THREE.Color, position: THREE.Vector3) {
  const group = new THREE.Group();
  group.userData.handleId = id;
  const material = new THREE.MeshBasicMaterial({ color: colourValue, depthTest: false, transparent: true });
  const shape = id === 'center' || id === 'rotate' || id === 'radius'
    ? new THREE.SphereGeometry(id === 'center' ? 1.15 : 1, 16, 12)
    : new THREE.BoxGeometry(1.6, 1.6, 1.6);
  const visible = new THREE.Mesh(shape, material);
  const hit = new THREE.Mesh(new THREE.SphereGeometry(HANDLE_HIT_PX / (HANDLE_MARKER_PX / 2), 8, 6), new THREE.MeshBasicMaterial({ visible: false }));
  for (const mesh of [visible, hit]) {
    mesh.userData.ownGeometry = true;
    mesh.renderOrder = 4;
    group.add(mesh);
  }
  group.position.copy(position);
  group.scale.setScalar(startScale);
  return group;
}

/** Longest edge of the model, mm: handle sizes and the rotation handle's reach are fractions of it. */
const modelSpan = (box: Box) => Math.max(...sizeOf(box), 1);

/**
 * 3D preview of the plane cut: the model as it will be divided, every part a
 * clipped copy pulled apart along the plane normals and marked A or B, the
 * planes as translucent squares and their section outline as the edge of the
 * cap. While the plane form is open the selected plane carries an arrow that can
 * be dragged along its axis, and the preview itself takes the arrow keys.
 */
export function SplitPreview({ printerId, meshes, box, viewBox, planes, selected, spread, showCaps, resultParts, highlighted, paint, figures, markers, fitParts, fitBed, only = null, onOnly, captureRef }: Props) {
  const num = useNumberFormat();
  const t = useT();
  const id = useId();
  const containerRef = useRef<HTMLDivElement>(null);
  const labelsRef = useRef<HTMLDivElement>(null);
  const sceneRef = useRef<Scene | null>(null);
  const [noWebGL, setNoWebGL] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [partial, setPartial] = useState(false);
  const [split, setSplit] = useState(false);
  const [focused, setFocused] = useState(false);
  const [dark, setDark] = useState(false);
  const sideColours = dark ? SIDE_COLOURS.dark : SIDE_COLOURS.light;
  const editor = usePlaneEditor();
  const bed = useDefaultBed(!resultParts, printerId);

  const fitted = !resultParts && !!fitParts?.length;
  const spec = editor && !resultParts && !fitted && planes.length > 0 && editor.settings.planes.length === planes.length
    ? editor.settings.planes.find(p => p.id === editor.settings.selectedId) ?? null
    : null;
  const editable = !!spec && !editor!.disabled;
  const range = spec ? positionRange(box, spec.axis) : ([0, 0] as [number, number]);
  // Read by the pointer handlers, which live as long as the renderer.
  // Handles of a cut face: only with an editor and a plane that has a face (the planes only carry one when the engine lists `cut_region`).
  const regionEditable = editable && !!planes[selected]?.region;
  const live = useRef({ editable, spec, range, selected, planes, regionEditable });
  live.current = { editable, spec, range, selected, planes, regionEditable };
  const handleTexts = useRef<Record<string, string>>({});
  handleTexts.current = {
    center: t('splitHandleCenter'), e: t('splitHandleEdge'), w: t('splitHandleEdge'), n: t('splitHandleEdge'), s: t('splitHandleEdge'),
    ne: t('splitHandleCorner'), nw: t('splitHandleCorner'), se: t('splitHandleCorner'), sw: t('splitHandleCorner'),
    rotate: t('splitHandleRotate'), radius: t('splitHandleRadius'),
  };
  const [regionLimited, setRegionLimited] = useState(false);
  // The painted colours are only drawn for a model without a cut and with colour ranges.
  const painted = !!paint && !resultParts && planes.length === 0 && paint.palette.length > 0 && meshes.some(m => m.groups?.length);
  const pick = useRef<{ painted: boolean; palette: GeometryColor[]; onPick?: (filament: number) => void }>({ painted: false, palette: [] });
  pick.current = { painted, palette: paint?.palette ?? [], onPick: paint?.onPick };
  const figurePick = useRef<{ onPick?: FigureView['onPick']; onHover?: FigureView['onHover'] }>({});
  figurePick.current = { onPick: figures?.onPick, onHover: figures?.onHover };
  // The camera and floor follow the whole model; `box` may be only the chosen figures.
  const viewFrame = viewBox ?? box;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    let renderer: THREE.WebGLRenderer;
    try {
      if (isWebGLUnavailable()) throw new Error('WebGL unavailable');
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
    } catch {
      markWebGLUnavailable();
      setNoWebGL(true);
      if (captureRef) captureRef.current = null;
      return;
    }
    renderer.localClippingEnabled = true;
    renderer.setPixelRatio(window.devicePixelRatio);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    container.appendChild(renderer.domElement);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 1000);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    addViewerLights(scene);

    // Same orientation as the catalog viewer: Z-up model, turntable around its upright axis.
    const root = new THREE.Group();
    root.rotateX(-Math.PI / 2);
    const center = centerOf(viewFrame);
    root.position.set(0, 0, 0);
    const inner = new THREE.Group();
    inner.position.set(-center[0], -center[1], -center[2]);
    root.add(inner);
    scene.add(root);
    const dynamic = new THREE.Group();
    inner.add(dynamic);
    // The same floor as the catalog viewer; it stays in world space, so it needs no rotation here.
    const floor = createViewerFloor(container);
    // Drawn before the transparent cut plane and markers so those stay readable on top of it.
    floor.renderOrder = -1;
    scene.add(floor);

    const geometries = meshes.map(mesh => {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute('position', new THREE.BufferAttribute(mesh.position, 3));
      if (mesh.normal) geometry.setAttribute('normal', new THREE.BufferAttribute(mesh.normal, 3));
      geometry.setIndex(new THREE.BufferAttribute(mesh.index, 1));
      // Colour ranges as in the catalog viewer: material 0 is the plain surface, then one per palette colour.
      for (const range of mesh.groups ?? []) geometry.addGroup(range.start, range.count, range.colorIndex === null ? 0 : range.colorIndex + 1);
      if (!mesh.normal) geometry.computeVertexNormals();
      return geometry;
    });

    const size = sizeOf(viewFrame);
    const radius = Math.max(size[0], size[1], size[2], 1) * 0.9;
    const distance = radius / Math.sin((camera.fov * Math.PI) / 360);
    camera.position.set(...modelToWorld(viewDirection('iso'))).multiplyScalar(distance * 1.39);
    camera.near = distance / 100;
    camera.far = distance * 100;
    camera.updateProjectionMatrix();
    controls.target.set(0, 0, 0);

    const labels: Label[] = [];
    const projected = new THREE.Vector3();
    // Screen positions (px) of the handles that are shown, so a label never hides one.
    let handleSpotsOnScreen: { x: number; y: number }[] = [];
    // Handles keep their size on the screen (a model-relative size was 6 px on a small window and 20 px on a big one), and those
    // that would sit on top of each other are left out: centre first, then corners, edges and the rotation handle.
    const updateHandles = () => {
      handleSpotsOnScreen = [];
      // createRenderLoop draws once before the scene is published and handles are added.
      const group = sceneRef.current?.regionHandles;
      if (!group) return;
      const { clientWidth: width, clientHeight: height } = container;
      const grabs = group.children.filter(child => child.userData.handleId !== undefined);
      const spots = grabs.map(grab => {
        const world = projected.copy(grab.position).applyMatrix4(dynamic.matrixWorld);
        const distance = camera.position.distanceTo(world);
        const unitsPerPx = (2 * Math.tan((camera.fov * Math.PI) / 360) * distance) / Math.max(height, 1);
        grab.scale.setScalar((HANDLE_MARKER_PX / 2) * unitsPerPx);
        const ndc = world.project(camera);
        return { grab, x: ((ndc.x + 1) / 2) * width, y: ((1 - ndc.y) / 2) * height };
      });
      const keep = visibleHandles(spots.map(spot => ({ id: spot.grab.userData.handleId as HandleId, x: spot.x, y: spot.y })), HANDLE_GAP_PX);
      for (const spot of spots) spot.grab.visible = keep.has(spot.grab.userData.handleId as HandleId);
      // The stalk follows the rotation handle.
      for (const child of group.children) if (child.userData.handleId === undefined) child.visible = spots.some(spot => spot.grab.userData.handleId === 'rotate' && spot.grab.visible);
      handleSpotsOnScreen = spots.filter(spot => spot.grab.visible);
    };
    const placeLabels = () => {
      const { clientWidth: width, clientHeight: height } = container;
      for (const label of labels) {
        projected.copy(label.point).applyMatrix4(dynamic.matrixWorld).project(camera);
        const visible = projected.z < 1 && Math.abs(projected.x) <= 1.05 && Math.abs(projected.y) <= 1.05;
        label.element.style.display = visible ? '' : 'none';
        // Nearer labels on top, so looking down a stack shows the part in front.
        label.element.style.zIndex = String(Math.round((1 - projected.z) * 1e6));
        const [x, y] = [((projected.x + 1) / 2) * width, ((1 - projected.y) / 2) * height];
        label.element.style.transform = `translate(${x}px, ${y}px) translate(-50%, -50%)`;
        // A handle on the cut face stays visible and grabbable: the A/B tag steps back when one sits under it.
        label.element.style.opacity = handleSpotsOnScreen.some(spot => Math.hypot(spot.x - x, spot.y - y) < 22) ? '0.2' : '';
      }
    };
    const { invalidate, stop } = createRenderLoop({
      update: () => controls.update(),
      render: () => { updateHandles(); renderer.render(scene, camera); placeLabels(); },
    });
    controls.addEventListener?.('change', invalidate);
    // The themes decide by the plate behind the canvas: a dark plate gets the lighter part colours.
    const syncTheme = () => setDark(colour(container, '--plate', '#cccccc').getHSL({ h: 0, s: 0, l: 0 }).l < 0.4);
    syncTheme();
    const stopThemeWatch = watchViewerFloorTheme(container, floor, () => { syncTheme(); invalidate(); });
    const resize = () => {
      const { clientWidth: width, clientHeight: height } = container;
      if (!width || !height) return;
      camera.aspect = width / height;
      camera.zoom = Math.min(1, camera.aspect);
      camera.updateProjectionMatrix();
      renderer.setSize(width, height);
      invalidate();
    };
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(resize);
    observer?.observe(container);
    resize();
    const ctx: Scene = { renderer, scene, camera, controls, root, geometries, dynamic, floor, handle: null, regionHandles: null, labels, invalidate, frameScale: 1 };
    sceneRef.current = ctx;
    // Only the 3D surface, no labels or buttons; nothing while the view is hidden or has no size.
    const capture: PreviewCapture = async () => {
      if (document.visibilityState === 'hidden' || !container.clientWidth || !container.clientHeight) return null;
      renderer.render(scene, camera);
      return capturePng(renderer.domElement, colour(container, '--plate', '#cccccc').getStyle());
    };
    if (captureRef) captureRef.current = capture;

    // Dragging the arrow: listened to in the capture phase on the container, so
    // the orbit controls on the canvas never see a press that grabbed the arrow.
    const raycaster = new THREE.Raycaster();
    const ray = (event: PointerEvent) => {
      const rect = renderer.domElement.getBoundingClientRect();
      const ndc = new THREE.Vector2(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
      raycaster.setFromCamera(ndc, camera);
      return raycaster.ray;
    };
    const overHandle = (event: PointerEvent) => {
      if (!ctx.handle || !live.current.editable) return false;
      ray(event);
      return raycaster.intersectObject(ctx.handle, true).length > 0;
    };
    // The grab point of the cut face under the pointer, if any.
    const regionHandleAt = (event: PointerEvent): HandleId | null => {
      const group = ctx.regionHandles;
      if (!group || !live.current.regionEditable) return null;
      ray(event);
      // The ray does not skip hidden objects, so a handle left out for being too close to another one is passed over here.
      for (const hit of raycaster.intersectObject(group, true)) {
        let node: THREE.Object3D | null = hit.object;
        while (node && node.userData.handleId === undefined) node = node.parent;
        if (node && node.visible) return node.userData.handleId as HandleId;
      }
      return null;
    };
    // The pointer ray in model space, as the cut face is measured there.
    const modelRay = (event: PointerEvent): [Vec3, Vec3] => {
      const r = ray(event).clone();
      dynamic.updateMatrixWorld(true);
      r.applyMatrix4(new THREE.Matrix4().copy(dynamic.matrixWorld).invert());
      return [vec(r.origin), vec(r.direction)];
    };
    const uvAt = (event: PointerEvent) => {
      const plane = live.current.planes[live.current.selected];
      if (!plane) return null;
      const [origin, direction] = modelRay(event);
      return rayToPlaneUv(plane, origin, direction);
    };
    // A click (press and release close together, so not an orbit drag) on a painted area picks its colour.
    let press: { x: number; y: number } | null = null;
    const onPressStart = (event: PointerEvent) => { press = event.button === 0 ? { x: event.clientX, y: event.clientY } : null; };
    const onPressEnd = (event: PointerEvent) => {
      const start = press;
      press = null;
      const { painted: active, palette, onPick } = pick.current;
      const { onPick: onFigure } = figurePick.current;
      if (!start || (!(active && onPick) && !onFigure) || Math.hypot(event.clientX - start.x, event.clientY - start.y) > 5) return;
      ray(event);
      dynamic.updateMatrixWorld(true);
      // The nearest model surface: a faint figure in front of a painted one takes the click.
      const hit = raycaster.intersectObjects(dynamic.children, true).find(h => h.faceIndex != null && (h.object.userData.paintMesh || typeof h.object.userData.figure === 'number'));
      if (!hit) return;
      if (active && onPick && hit.object.userData.paintMesh) {
        const first = hit.faceIndex! * 3;
        const range = (hit.object as THREE.Mesh).geometry.groups.find(g => first >= g.start && first < g.start + g.count);
        const filament = range && range.materialIndex ? palette[range.materialIndex - 1]?.filament : undefined;
        if (filament !== undefined) { onPick(filament); return; }
      }
      if (onFigure && typeof hit.object.userData.figure === 'number') onFigure(hit.object.userData.figure, event.ctrlKey || event.shiftKey || event.metaKey);
    };
    // The figure under the pointer, looked up once per frame and only for models small enough.
    const pickable = meshes.reduce((sum, mesh) => sum + mesh.index.length / 3, 0) <= HOVER_PICK_TRIANGLES;
    let hoverFrame = 0;
    let hoverEvent: PointerEvent | null = null;
    let hoverId: number | null = null;
    const setHover = (next: number | null) => {
      if (next === hoverId) return;
      hoverId = next;
      figurePick.current.onHover?.(next);
    };
    const findHover = () => {
      hoverFrame = 0;
      const event = hoverEvent;
      if (!event || !figurePick.current.onHover) return;
      ray(event);
      dynamic.updateMatrixWorld(true);
      const hit = raycaster.intersectObjects(dynamic.children, true).find(h => h.faceIndex != null && typeof h.object.userData.figure === 'number');
      const next = hit ? hit.object.userData.figure as number : null;
      setHover(next);
      container.style.cursor = next !== null && figurePick.current.onPick ? 'pointer' : '';
    };
    const hoverFigure = (event: PointerEvent) => {
      if (!pickable || !figurePick.current.onHover) return false;
      hoverEvent = event;
      if (!hoverFrame) hoverFrame = requestAnimationFrame(findHover);
      return true;
    };
    const onLeave = () => { if (hoverFrame) cancelAnimationFrame(hoverFrame); hoverFrame = 0; hoverEvent = null; setHover(null); };
    container.addEventListener('pointerleave', onLeave);
    renderer.domElement.addEventListener('pointerdown', onPressStart);
    renderer.domElement.addEventListener('pointerup', onPressEnd);

    type Drag = { pointerId: number; start: number; grabT: number | null; startY: number; origin: Vec3; axis: Vec3; perPx: number };
    let drag: Drag | null = null;
    // Dragging a handle of the cut face; the camera stays still meanwhile, like for the plane arrow.
    let regionDrag: { pointerId: number; id: HandleId; grab: [number, number] } | null = null;
    let pendingRegion: ReturnType<typeof dragRegion> | null = null;
    let pending: number | null = null;
    let frame = 0;
    const flush = () => {
      frame = 0;
      if (pending !== null) moveSelectedPlane(pending);
      pending = null;
      if (pendingRegion) patchSelectedRegion(pendingRegion);
      pendingRegion = null;
    };
    const axisParam = (event: PointerEvent, d: Drag) => {
      const r = ray(event);
      return closestOnLine(d.origin, d.axis, vec(r.origin), vec(r.direction));
    };
    const onPointerDown = (event: PointerEvent) => {
      const { editable: canEdit, spec: current, planes: currentPlanes, selected: index } = live.current;
      const handleId = event.button === 0 ? regionHandleAt(event) : null;
      const region = currentPlanes[index]?.region;
      if (handleId && region) {
        event.stopPropagation();
        event.preventDefault();
        const uv = uvAt(event);
        regionDrag = { pointerId: event.pointerId, id: handleId, grab: uv ? [region.centerU - uv[0], region.centerV - uv[1]] : [0, 0] };
        controls.enabled = false;
        container.setPointerCapture?.(event.pointerId);
        container.focus({ preventScroll: true });
        container.style.cursor = 'grabbing';
        setDragging(true);
        return;
      }
      if (event.button !== 0 || !canEdit || !current || !currentPlanes[index] || !overHandle(event)) return;
      event.stopPropagation();
      event.preventDefault();
      dynamic.updateMatrixWorld(true);
      const origin = new THREE.Vector3(...currentPlanes[index].origin).applyMatrix4(dynamic.matrixWorld);
      const axis = new THREE.Vector3(...axisVector(current.axis)).transformDirection(dynamic.matrixWorld);
      const d: Drag = {
        pointerId: event.pointerId, start: current.position, grabT: null, startY: event.clientY, origin: vec(origin), axis: vec(axis),
        perPx: mmPerPixel(camera.position.distanceTo(controls.target), camera.fov, camera.zoom, container.clientHeight),
      };
      d.grabT = axisParam(event, d);
      drag = d;
      controls.enabled = false;
      container.setPointerCapture?.(event.pointerId);
      container.focus({ preventScroll: true });
      container.style.cursor = 'grabbing';
      setDragging(true);
    };
    const onPointerMove = (event: PointerEvent) => {
      if (regionDrag) {
        if (event.pointerId !== regionDrag.pointerId) return;
        event.stopPropagation();
        const region = live.current.planes[live.current.selected]?.region;
        const uv = uvAt(event);
        // A pointer ray that misses the plane (edge-on view) leaves the face where it is.
        if (region && uv) {
          pendingRegion = dragRegion(region, regionDrag.id, uv, regionDrag.grab);
          if (!frame) frame = requestAnimationFrame(flush);
        }
        return;
      }
      if (!drag) {
        if (event.buttons === 0) {
          const over = regionHandleAt(event);
          container.title = over ? handleTexts.current[over] ?? '' : '';
          if (over) container.style.cursor = 'grab';
          else if (overHandle(event)) container.style.cursor = 'grab';
          else if (!hoverFigure(event)) container.style.cursor = '';
        }
        return;
      }
      if (event.pointerId !== drag.pointerId) return;
      event.stopPropagation();
      const { range: limits } = live.current;
      const now = drag.grabT === null ? null : axisParam(event, drag);
      pending = drag.grabT !== null && now !== null
        ? draggedPosition(drag.start, drag.grabT, now, limits)
        : screenDragPosition(drag.start, drag.startY, event.clientY, drag.perPx, limits);
      // One edit per frame: every edit rebuilds the clipped copies.
      if (!frame) frame = requestAnimationFrame(flush);
    };
    const endDrag = (event: PointerEvent) => {
      if (regionDrag && event.pointerId === regionDrag.pointerId) {
        event.stopPropagation();
        container.releasePointerCapture?.(event.pointerId);
        regionDrag = null;
        controls.enabled = true;
        container.style.cursor = '';
        if (frame) { cancelAnimationFrame(frame); flush(); }
        setDragging(false);
        return;
      }
      if (!drag || event.pointerId !== drag.pointerId) return;
      event.stopPropagation();
      container.releasePointerCapture?.(event.pointerId);
      drag = null;
      controls.enabled = true;
      container.style.cursor = '';
      if (frame) { cancelAnimationFrame(frame); flush(); }
      setDragging(false);
    };
    container.addEventListener('pointerdown', onPointerDown, true);
    container.addEventListener('pointermove', onPointerMove, true);
    container.addEventListener('pointerup', endDrag, true);
    container.addEventListener('pointercancel', endDrag, true);

    return () => {
      renderer.domElement.removeEventListener('pointerdown', onPressStart);
      renderer.domElement.removeEventListener('pointerup', onPressEnd);
      container.removeEventListener('pointerdown', onPointerDown, true);
      container.removeEventListener('pointermove', onPointerMove, true);
      container.removeEventListener('pointerup', endDrag, true);
      container.removeEventListener('pointercancel', endDrag, true);
      container.removeEventListener('pointerleave', onLeave);
      if (frame) cancelAnimationFrame(frame);
      if (hoverFrame) cancelAnimationFrame(hoverFrame);
      observer?.disconnect();
      stop();
      controls.removeEventListener?.('change', invalidate);
      stopThemeWatch();
      floor.geometry.dispose();
      floor.material.dispose();
      controls.dispose();
      disposeGroup(dynamic);
      geometries.forEach(g => g.dispose());
      renderer.forceContextLoss();
      renderer.dispose();
      container.removeChild(renderer.domElement);
      if (captureRef?.current === capture) captureRef.current = null;
      sceneRef.current = null;
    };
  }, [meshes, viewFrame]);

  // Parts, planes and outlines follow every edit without rebuilding the renderer.
  useEffect(() => {
    const ctx = sceneRef.current;
    const container = containerRef.current;
    const labelLayer = labelsRef.current;
    if (!ctx || !container) return;
    disposeGroup(ctx.dynamic);
    ctx.handle = null;
    ctx.regionHandles = null;
    ctx.labels.length = 0;
    labelLayer?.replaceChildren();
    ctx.root.updateMatrixWorld(true);
    const toWorld = ctx.dynamic.matrixWorld;
    const accent = colour(container, '--accent', '#d0603f');
    const capColour = colour(container, '--ink-2', '#777777');
    const size = sizeOf(box);
    const extent = Math.max(size[0], size[1], size[2], 1) * 1.25;
    // Only the chosen figures are cut, coloured and planned; the others are drawn faint further down.
    const figureOf = (i: number) => figures?.ofMesh[i] ?? null;
    const isActive = (i: number) => { const f = figureOf(i); return f === null || !figures?.chosen || figures.chosen.has(f); };
    const activeMeshes = meshes.filter((_, i) => isActive(i));
    const hoveredFigure = figures?.hovered ?? null;

    // Every non-empty piece of the box is one part; with too many, only the selected plane divides the preview.
    let previewPlanes = fitted ? [] : planes;
    let cells: PreviewCell[] | null = previewPlanes.length ? previewCells(previewPlanes, box, MAX_PREVIEW_PARTS) : [{ sides: [], center: centerOf(box) }];
    const tooMany = cells === null;
    if (cells === null) {
      previewPlanes = planes[selected] ? [planes[selected]] : [];
      cells = previewCells(previewPlanes, box, MAX_PREVIEW_PARTS) ?? [{ sides: [], center: centerOf(box) }];
    }
    const sideIndex = tooMany ? 0 : selected;
    // Planes with a cut face divide the parts per pixel (part A = above the plane inside the face, B = the rest)
    // instead of by a clipping plane. Beyond MAX_REGION_PLANES of them the preview falls back to the whole plane.
    const regionSlot: number[] = [];
    previewPlanes.forEach((plane, k) => { if (plane.region && regionSlot.length < MAX_REGION_PLANES) regionSlot.push(k); });
    setRegionLimited(previewPlanes.filter(plane => plane.region).length > MAX_REGION_PLANES);
    // "Only fully enclosed sections" in the preview is approximate: sections that touch the face edge keep their
    // bounding box with the rest, except fully enclosed sections inside it (see `sectionBoxes`). Left out while dragging a very large model.
    const heavy = meshes.reduce((sum, mesh) => sum + mesh.index.length / 3, 0) > OUTLINE_WHILE_DRAGGING_LIMIT;
    const skipped = new Map<number, ReturnType<typeof sectionBoxes>>();
    for (const k of regionSlot) {
      const region = previewPlanes[k].region!;
      if (!region.onlyEnclosed || (dragging && heavy)) continue;
      const segments: number[] = [];
      for (const mesh of activeMeshes) segments.push(...sectionSegments(mesh.position, mesh.index, previewPlanes[k]));
      skipped.set(k, sectionBoxes(segments, previewPlanes[k], Math.max(...sizeOf(box)), MAX_SKIPPED_BOXES, MAX_COVERED_BOXES));
    }
    const regionClips = (sides: number[]): RegionClip[] => regionSlot.map(k => ({ plane: previewPlanes[k], side: sides[k] > 0 ? 1 : -1, skipped: skipped.get(k)?.skipped ?? [], covered: skipped.get(k)?.covered ?? [] }));
    // Model-space offsets of every part (shown or not), so the floor does not jump when one side is hidden.
    const offsets: Vec3[] = [];
    setPartial(tooMany && !resultParts);
    setSplit(!resultParts && cells.length > 1);

    if (fitted && fitParts) {
      // Every planned part in its own colour, the same the result shows; its cut faces in the cap colour.
      // On the bed every part moves to its placement; the clip planes move with it.
      const onBed = !!fitBed?.on;
      fitParts.forEach((part, n) => {
        if (onBed && !part.toBed) return;
        const place = onBed && part.toBed ? new THREE.Matrix4().fromArray(part.toBed) : null;
        const partToWorld = place ? toWorld.clone().multiply(place) : toWorld;
        const clipping = part.clips.map(clip => keepPlane(clip.plane, clip.side, partToWorld));
        const surface = new THREE.MeshStandardMaterial({ color: FILAMENT_PALETTE[(n * 5 + 4) % FILAMENT_PALETTE.length], roughness: 0.55, metalness: 0.05, flatShading: true, clippingPlanes: clipping, side: THREE.FrontSide });
        const inside = new THREE.MeshBasicMaterial({ color: capColour, clippingPlanes: clipping, side: THREE.BackSide });
        const group = new THREE.Group();
        if (place) {
          group.matrixAutoUpdate = false;
          group.matrix.copy(place);
        }
        ctx.geometries.forEach((geometry, i) => {
          if (!isActive(i) || (figures && figureOf(i) !== part.objectId)) return;
          group.add(new THREE.Mesh(geometry, surface));
          if (part.clips.length) group.add(new THREE.Mesh(geometry, inside));
        });
        ctx.dynamic.add(group);
        if (labelLayer) {
          const element = document.createElement('span');
          // A part that does not lie flat says so in its label, not only by colour.
          element.textContent = part.tilted ? `${part.label} · ${t('splitFitTilted')}` : part.label;
          element.className = 'absolute left-0 top-0 px-1.5 rounded-[3px] text-small font-bold leading-5 text-white shadow ring-1 ring-white/60';
          element.style.background = !part.fits ? 'var(--crit)' : part.tilted ? 'var(--warn)' : sideColours.labelA;
          labelLayer.appendChild(element);
          const point = new THREE.Vector3(...part.anchor);
          if (place) point.applyMatrix4(place);
          ctx.labels.push({ element, point });
        }
      });
      if (onBed && fitBed?.outline) {
        // Every plate's outline, side by side as the parts lie.
        const { width, depth, round } = fitBed.outline;
        for (let k = 0; k < Math.max(1, fitBed.plates); k++) {
          const dx = k * fitBed.plateStride;
          const points = round
            ? Array.from({ length: 64 }, (_, i) => new THREE.Vector3(dx + Math.cos(i / 32 * Math.PI) * width / 2, Math.sin(i / 32 * Math.PI) * width / 2, 0))
            : [[0, 0], [width, 0], [width, depth], [0, depth]].map(([x, y]) => new THREE.Vector3(dx + x, y, 0));
          const loop = new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(points), new THREE.LineDashedMaterial({ color: colour(container, '--ink-3', '#888888'), dashSize: 4, gapSize: 3 }));
          loop.computeLineDistances();
          loop.userData.ownGeometry = true;
          ctx.dynamic.add(loop);
        }
      }
    } else if (resultParts) {
      for (const part of resultParts) {
        offsets.push(part.direction.map(value => value * spread) as Vec3);
        if (only && part.side && (part.side > 0 ? 'a' : 'b') !== only) continue;
        const group = new THREE.Group();
        group.position.set(...part.direction).multiplyScalar(spread);
        const material = new THREE.MeshStandardMaterial({ color: part.color?.slice(0, 7) || FILAMENT_PALETTE[(part.index * 5 + 4) % FILAMENT_PALETTE.length], roughness: 0.55, metalness: 0.05, flatShading: true, side: THREE.DoubleSide });
        for (const geometry of ctx.geometries.slice(part.firstMesh, part.firstMesh + part.meshCount)) {
          group.add(new THREE.Mesh(geometry, material));
          if (highlighted === part.index) {
            const outline = new THREE.LineSegments(new THREE.EdgesGeometry(geometry), new THREE.LineBasicMaterial({ color: colour(container, '--ink', '#ffffff'), depthTest: false }));
            outline.userData.ownGeometry = true;
            outline.renderOrder = 1;
            group.add(outline);
          }
        }
        ctx.dynamic.add(group);
      }
    } else {
      const anchors = cells.length > 1 ? cellAnchors(cells, previewPlanes, activeMeshes.map(m => m.position)) : [];
      const shade = { a: 0, b: 0 };
      // The model's own colours; the chosen (or hovered) colour stays strong, the others fade.
      const focus = paint?.hovered ?? paint?.selected ?? null;
      const dim = colour(container, '--ink-3', '#888888');
      const paintMaterials = painted && paint ? [
        new THREE.MeshStandardMaterial({ color: 0xbdbdbd, roughness: 0.55, metalness: 0.05, flatShading: true, side: THREE.FrontSide }),
        ...paint.palette.map(entry => {
          const on = focus !== null && entry.filament === focus;
          const base = new THREE.Color(entry.color);
          return new THREE.MeshStandardMaterial({
            color: focus !== null && !on ? base.clone().lerp(dim, 0.65) : base, roughness: 0.55, metalness: 0.05, flatShading: true, side: THREE.FrontSide,
            emissive: on ? base : new THREE.Color(0x000000), emissiveIntensity: on ? 0.35 : 0,
          });
        }),
      ] : null;
      cells.forEach((cell, n) => {
        const { sides } = cell;
        const offset = new THREE.Vector3();
        sides.forEach((side, k) => offset.addScaledVector(new THREE.Vector3(...previewPlanes[k].normal), (side * spread) / 2));
        offsets.push([offset.x, offset.y, offset.z]);
        const clipping = sides.flatMap((side, k) => (regionSlot.includes(k) ? [] : [keepPlane(previewPlanes[k], side, new THREE.Matrix4().makeTranslation(offset.x, offset.y, offset.z).premultiply(toWorld))]));
        const isA = (sides[sideIndex] ?? 1) > 0;
        if (only && cells.length > 1 && (isA ? 'a' : 'b') !== only) return;
        // Further parts on the same side get lighter and darker shades, so neighbours stay apart.
        const step = isA ? shade.a++ : shade.b++;
        const tone = new THREE.Color(isA ? sideColours.a : sideColours.b).offsetHSL(0, 0, step === 0 ? 0 : (step % 2 ? 0.09 : -0.09) * Math.ceil(step / 2));
        const surface = new THREE.MeshStandardMaterial({ color: tone, roughness: 0.55, metalness: 0.05, flatShading: true, clippingPlanes: clipping, side: THREE.FrontSide });
        // Back faces seen through an opening stand in for the cap that closes it.
        const inside = new THREE.MeshBasicMaterial({ color: capColour, clippingPlanes: clipping, side: THREE.BackSide });
        // The figure under the pointer glows in the accent colour.
        const lit = hoveredFigure !== null && !paintMaterials ? surface.clone() : null;
        if (lit) { lit.emissive = accent.clone(); lit.emissiveIntensity = 0.45; }
        const faces = regionClips(sides);
        for (const material of [surface, inside, lit]) if (material) applyRegionClip(material, faces);
        const group = new THREE.Group();
        group.position.copy(offset);
        ctx.geometries.forEach((geometry, i) => {
          if (!isActive(i)) return;
          const mesh = new THREE.Mesh(geometry, paintMaterials ?? (lit && figureOf(i) === hoveredFigure ? lit : surface));
          mesh.userData.paintMesh = !!paintMaterials;
          if (figures) mesh.userData.figure = figureOf(i);
          group.add(mesh);
          if (showCaps && sides.length) group.add(new THREE.Mesh(geometry, inside));
        });
        ctx.dynamic.add(group);
        if (labelLayer && anchors[n]) {
          const element = document.createElement('span');
          element.textContent = tooMany || previewPlanes.length === 1 ? (isA ? 'A' : 'B') : partLabel(sides);
          element.className = 'absolute left-0 top-0 px-1.5 rounded-[3px] text-small font-bold leading-5 text-white shadow ring-1 ring-white/60';
          element.style.background = isA ? sideColours.labelA : sideColours.labelB;
          labelLayer.appendChild(element);
          ctx.labels.push({ element, point: new THREE.Vector3(...anchors[n]).add(offset) });
        }
      });
    }

    planes.forEach((plane, k) => {
      const isSelected = k === selected;
      const normal = new THREE.Vector3(...plane.normal);
      const quaternion = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), normal);
      // A plane with a cut face is drawn as that face only (the corners the engine uses), else as a square.
      const face = regionOutline(plane);
      let faceGeometry: THREE.BufferGeometry;
      let edges: THREE.LineSegments | THREE.LineLoop;
      const edgeMaterial = new THREE.LineBasicMaterial({ color: accent, transparent: true, opacity: isSelected ? 0.95 : 0.45 });
      const square = new THREE.Mesh(
        new THREE.BufferGeometry(),
        new THREE.MeshBasicMaterial({ color: accent, transparent: true, opacity: isSelected ? 0.22 : 0.1, side: THREE.DoubleSide, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -1 }),
      );
      if (face) {
        const flat = face.flat();
        faceGeometry = new THREE.BufferGeometry();
        faceGeometry.setAttribute('position', new THREE.Float32BufferAttribute(flat, 3));
        // The outline is convex (rectangle or circle): a fan from the first corner fills it.
        faceGeometry.setIndex(Array.from({ length: face.length - 2 }, (_, i) => [0, i + 1, i + 2]).flat());
        square.geometry = faceGeometry;
        // The outline gets its own geometry without the fan's index: a line loop over that index drew every fan edge
        // (the diagonal of a rectangle, the rays of a circle).
        const outlineGeometry = new THREE.BufferGeometry();
        outlineGeometry.setAttribute('position', new THREE.Float32BufferAttribute(flat, 3));
        edges = new THREE.LineLoop(outlineGeometry, edgeMaterial);
      } else {
        faceGeometry = new THREE.PlaneGeometry(extent, extent);
        square.geometry = faceGeometry;
        square.quaternion.copy(quaternion);
        square.position.set(...plane.origin);
        edges = new THREE.LineSegments(new THREE.EdgesGeometry(faceGeometry), edgeMaterial);
        edges.quaternion.copy(quaternion);
        edges.position.copy(square.position);
      }
      square.userData.ownGeometry = true;
      edges.userData.ownGeometry = true;
      ctx.dynamic.add(square, edges);
      if (isSelected) {
        const triangles = meshes.reduce((sum, mesh) => sum + mesh.index.length / 3, 0);
        const points: number[] = [];
        if (!dragging || triangles <= OUTLINE_WHILE_DRAGGING_LIMIT) {
          for (const mesh of activeMeshes) points.push(...sectionSegments(mesh.position, mesh.index, plane));
        }
        if (points.length) {
          const outline = new THREE.BufferGeometry();
          outline.setAttribute('position', new THREE.Float32BufferAttribute(points, 3));
          const line = new THREE.LineSegments(outline, new THREE.LineBasicMaterial({ color: accent }));
          line.userData.ownGeometry = true;
          ctx.dynamic.add(line);
        }
        if (regionEditable && plane.region) {
          // Grab points on the cut face: centre, edges and corners (or the radius) and the rotation handle.
          const span = modelSpan(box);
          const handles = new THREE.Group();
          const startScale = span * 0.018;
          for (const spot of handleSpots(plane.region, span * 0.12)) {
            const grab = grabPoint(spot.id, startScale, accent, new THREE.Vector3(...uvToModel(plane, spot.uv)));
            handles.add(grab);
            if (spot.id === 'rotate') {
              // A stalk from the top edge to the rotation handle.
              const top = handleSpots(plane.region, 0).find(h => h.id === 'rotate')!;
              const stalk = new THREE.Line(
                new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(...uvToModel(plane, top.uv)), new THREE.Vector3(...uvToModel(plane, spot.uv))]),
                new THREE.LineBasicMaterial({ color: accent, depthTest: false }));
              stalk.userData.ownGeometry = true;
              stalk.renderOrder = 4;
              handles.add(stalk);
            }
          }
          ctx.dynamic.add(handles);
          ctx.regionHandles = handles;
        }
        if (editable && spec) {
          // The arrow sits at the edge of the square, clear of the model, on the plane itself.
          const axis = new THREE.Vector3(...axisVector(spec.axis));
          const across = new THREE.Vector3(...(spec.axis === 'x' ? [0, -1, 0] : spec.axis === 'y' ? [1, 0, 0] : [1, 0, 0]) as Vec3);
          const at = new THREE.Vector3(...plane.origin).addScaledVector(across, extent * 0.5);
          const along = normal.dot(axis);
          if (Math.abs(along) > 1e-6) at.addScaledVector(axis, -normal.dot(at.clone().sub(new THREE.Vector3(...plane.origin))) / along);
          const arrow = dragArrow(Math.max(size[0], size[1], size[2], 1) * 0.35, accent);
          arrow.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), axis);
          arrow.position.copy(at);
          ctx.dynamic.add(arrow);
          ctx.handle = arrow;
        }
      }
    });

    if (figures && !resultParts && !(fitted && fitBed?.on)) {
      // Figures that are not chosen: faint and uncut, so the chosen ones stand out where they sit.
      const faint = (tint: THREE.Color, opacity: number) => new THREE.MeshStandardMaterial({ color: tint, transparent: true, opacity, depthWrite: false, roughness: 0.7, metalness: 0, flatShading: true, side: THREE.FrontSide });
      const ghost = faint(colour(container, '--ink-2', '#888888'), 0.3);
      const ghostLit = faint(accent, 0.5);
      ctx.geometries.forEach((geometry, i) => {
        if (isActive(i)) return;
        const mesh = new THREE.Mesh(geometry, figureOf(i) === hoveredFigure ? ghostLit : ghost);
        mesh.userData.figure = figureOf(i);
        mesh.renderOrder = 1;
        ctx.dynamic.add(mesh);
      });
    }

    if (markers?.length && !fitBed?.on) {
      // A disc of the connector's real size on the face plus a dot that stays visible edge-on.
      const fill = new THREE.MeshBasicMaterial({ color: colour(container, '--ink', '#222222'), transparent: true, opacity: 0.8, depthTest: false, side: THREE.DoubleSide });
      const ring = new THREE.LineBasicMaterial({ color: colour(container, '--panel', '#ffffff'), depthTest: false });
      const dotRadius = Math.max(size[0], size[1], size[2], 1) * 0.008;
      // A tilted connector also shows its axis: a thin line through the point, about as long as the peg on both sides.
      const axisLine = new THREE.LineBasicMaterial({ color: colour(container, '--accent', '#0a6cff'), depthTest: false });
      const axisCap = new THREE.LineBasicMaterial({ color: colour(container, '--panel', '#ffffff'), depthTest: false });
      for (const marker of markers) {
        if (marker.axis) {
          const axis = new THREE.Vector3(...marker.axis).normalize();
          const cos = Math.max(0.5, Math.abs(axis.dot(new THREE.Vector3(...marker.normal).normalize())));
          const reach = (marker.lengthMm ?? marker.radiusMm * 2) / cos;
          const from = new THREE.Vector3(...marker.point).addScaledVector(axis, -reach);
          const to = new THREE.Vector3(...marker.point).addScaledVector(axis, reach);
          for (const [material, order] of [[axisCap, 3], [axisLine, 4]] as const) {
            const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints([from, to]), material);
            line.userData.ownGeometry = true;
            line.renderOrder = order;
            ctx.dynamic.add(line);
          }
        }
        const quaternion = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), new THREE.Vector3(...marker.normal).normalize());
        const disc = new THREE.Mesh(new THREE.CircleGeometry(marker.radiusMm, 32), fill);
        const edge = new THREE.LineLoop(new THREE.BufferGeometry().setFromPoints(new THREE.EllipseCurve(0, 0, marker.radiusMm, marker.radiusMm).getPoints(32).map(p => new THREE.Vector3(p.x, p.y, 0))), ring);
        const dot = new THREE.Mesh(new THREE.SphereGeometry(Math.min(dotRadius, marker.radiusMm * 0.6), 12, 8), fill);
        for (const item of [disc, edge, dot]) {
          item.userData.ownGeometry = true;
          item.renderOrder = 2;
          item.quaternion.copy(quaternion);
          item.position.set(...marker.point);
          ctx.dynamic.add(item);
        }
      }
    }

    if (bed && !resultParts && !fitted && bedOutlineFits(bed, viewFrame)) {
      const outline = new THREE.BufferGeometry().setFromPoints(bedOutline(bed, viewFrame).map(p => new THREE.Vector3(...p)));
      const loop = new THREE.LineLoop(outline, new THREE.LineDashedMaterial({ color: colour(container, '--ink-3', '#888888'), dashSize: 4, gapSize: 3 }));
      loop.computeLineDistances();
      loop.userData.ownGeometry = true;
      ctx.dynamic.add(loop);
    }

    // Floor on the lowest point of all parts, or on the bed plane; wide enough for the bed outline.
    const lowest = new THREE.Box3();
    // The bed outline sits at the floor's centre; widen the floor so the whole outline lies in the full-strength grid.
    const bedSpan = bed && !resultParts && !fitted && bedOutlineFits(bed, viewFrame) ? Math.max(bed.width, bed.round ? bed.width : bed.depth) * 1.2 : 0;
    for (const [dx, dy, dz] of offsets.length ? offsets : [[0, 0, 0] as Vec3]) {
      lowest.expandByPoint(new THREE.Vector3(box.min[0] + dx, box.min[1] + dy, box.min[2] + dz));
      lowest.expandByPoint(new THREE.Vector3(box.max[0] + dx, box.max[1] + dy, box.max[2] + dz));
    }
    // The faint figures stand on the same floor.
    if (viewFrame !== box && !resultParts && !(fitted && fitBed?.on)) {
      lowest.expandByPoint(new THREE.Vector3(...viewFrame.min));
      lowest.expandByPoint(new THREE.Vector3(...viewFrame.max));
    }
    if (!lowest.isEmpty()) {
      // Model space (Z up) to the Y-up world through the model group's transform.
      const a = lowest.min.clone().applyMatrix4(toWorld);
      const b = lowest.max.clone().applyMatrix4(toWorld);
      placeViewerFloor(ctx.floor, new THREE.Box3(
        new THREE.Vector3(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.min(a.z, b.z)),
        new THREE.Vector3(Math.max(a.x, b.x), Math.max(a.y, b.y), Math.max(a.z, b.z))), bedSpan);
    } else ctx.floor.visible = false;

    if (resultParts) {
      const maxDirection = Math.max(0, ...resultParts.map(part => Math.hypot(...part.direction)));
      const frameScale = 1 + 2 * maxDirection * spread / Math.max(...size, 1);
      ctx.camera.position.sub(ctx.controls.target).multiplyScalar(frameScale / ctx.frameScale).add(ctx.controls.target);
      ctx.frameScale = frameScale;
    }
    ctx.invalidate();
  }, [planes, selected, spread, showCaps, meshes, box, resultParts, highlighted, editable, regionEditable, spec?.axis, dragging, bed, sideColours, painted, paint?.palette, paint?.selected, paint?.hovered, markers, fitted, fitParts, fitBed?.on, fitBed?.plates, fitBed?.plateStride, fitBed?.outline?.width, fitBed?.outline?.depth, fitBed?.outline?.round, only, viewFrame, figures?.ofMesh, figures?.chosen, figures?.hovered]);

  const showView = (view: PreviewView) => {
    const ctx = sceneRef.current;
    if (!ctx) return;
    const distance = ctx.camera.position.distanceTo(ctx.controls.target);
    ctx.controls.target.set(0, 0, 0);
    ctx.camera.position.set(...modelToWorld(viewDirection(view))).multiplyScalar(distance);
    ctx.camera.lookAt(ctx.controls.target);
    ctx.controls.update();
    ctx.invalidate();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!editable || !spec || !getPlaneEditor()) return;
    const move = keyMove(event.key, event.shiftKey);
    if (!move) return;
    event.preventDefault();
    moveSelectedPlane(applyKeyMove(spec.position, move, range));
  };

  const axisName = spec ? t(spec.axis === 'x' ? 'splitAxisX' : spec.axis === 'y' ? 'splitAxisY' : 'splitAxisZ') : '';
  const middle = spec ? Math.round(centerOf(box)[spec.axis === 'x' ? 0 : spec.axis === 'y' ? 1 : 2] * 10) / 10 : 0;
  // The icons light the face the camera looks at: front is the -Y face, side the +X face (see viewDirection).
  const views: [PreviewView, 'splitView3d' | 'splitViewTop' | 'splitViewFront' | 'splitViewSide', IconName][] = [['iso', 'splitView3d', 'view-3d'], ['top', 'splitViewTop', 'view-top'], ['front', 'splitViewFront', 'view-front'], ['side', 'splitViewSide', 'view-side']];
  const toolButton = 'min-h-7 min-w-7 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-caption font-semibold cursor-pointer hover:border-[var(--accent)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] disabled:opacity-50 disabled:cursor-default';
  // A bed far larger than the model is only named: its outline would run out of the picture.
  const bedDrawn = !!bed && bedOutlineFits(bed, viewFrame);
  const bedText = bed && !resultParts && !fitted
    ? (bed.round
      ? t(bedDrawn ? 'splitBedOutlineRound' : 'splitBedLargeRound').replace('{0}', bed.name).replace('{1}', String(Math.round(bed.width)))
      : t(bedDrawn ? 'splitBedOutline' : 'splitBedLarge').replace('{0}', bed.name).replace('{1}', String(Math.round(bed.width))).replace('{2}', String(Math.round(bed.depth))))
    : null;

  return (
    <div className="relative h-full min-h-[280px] bg-[var(--plate,var(--panel-2))]">
      {/* One element either way: the canvas lives inside it for as long as the renderer does. */}
      <div ref={containerRef} className="absolute inset-0 outline-none focus-visible:shadow-[inset_0_0_0_2px_var(--accent)]" {...(editable && spec ? {
        tabIndex: 0, role: 'slider', 'aria-label': t('splitPreviewMoveLabel').replace('{0}', String(selected + 1)), 'aria-describedby': `${id}-hint`,
        'aria-orientation': 'vertical' as const, 'aria-valuemin': range[0], 'aria-valuemax': range[1], 'aria-valuenow': spec.position,
        'aria-valuetext': t('splitPreviewMoveValue').replace('{0}', axisName).replace('{1}', num(spec.position, 2)), onKeyDown,
        onFocus: () => setFocused(true), onBlur: () => setFocused(false),
      } : { role: 'img', 'aria-label': t('splitPreviewLabel') })} />
      <div ref={labelsRef} className="isolate absolute inset-0 pointer-events-none overflow-hidden" aria-hidden="true" />
      {noWebGL && <p className="absolute inset-0 m-0 p-4 flex items-center justify-center text-center text-small text-[var(--ink-2)]">{t('splitPreviewNoWebGL')}</p>}
      {!noWebGL && (
        <div role="toolbar" aria-label={t('splitViewToolbar')} aria-orientation="vertical" className="absolute right-3 bottom-3 z-10 flex flex-col items-stretch gap-1">
          {views.map(([view, label, icon]) => <button key={view} type="button" className={`${toolButton} inline-flex items-center gap-1.5`} onClick={() => showView(view)}><Icon name={icon} size={16} />{t(label)}</button>)}
          {/* Not a view but a move of the plane: set a little apart, aligned like the views. */}
          {spec && <button type="button" className={`${toolButton} mt-1 inline-flex items-center gap-1.5`} title={t('splitPositionMiddleHint')} disabled={!editable || spec.position === middle} onClick={() => moveSelectedPlane(middle)}><Icon name="split-plane" size={16} />{t('splitPositionMiddle')}</button>}
        </div>
      )}
      <div className="absolute left-3 bottom-3 right-20 flex flex-col items-start gap-1 pointer-events-none">
        {/* Read out with the preview; shown while it has the focus, so it does not cover the model all the time. */}
        {regionEditable && !noWebGL && <p className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">{t('splitHandleHint')}</p>}
        {regionLimited && !noWebGL && <p role="status" className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">{t('splitPreviewRegionLimit').replace('{0}', String(MAX_REGION_PLANES))}</p>}
        {editable && <p id={`${id}-hint`} className={focused ? 'm-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]' : 'sr-only'}>{t('splitPreviewMoveHint')}</p>}
        {onOnly && (split || !!resultParts?.some(part => part.side)) && !noWebGL ? (
          <div role="group" aria-label={t('splitShowParts')} className="pointer-events-auto flex flex-wrap rounded-[4px] border border-[var(--line-strong)] bg-[var(--panel)] p-0.5 gap-0.5 shadow-sm">
            {([[null, 'splitShowAll', null], ['a', 'splitLegendA', hex(sideColours.a)], ['b', 'splitLegendB', hex(sideColours.b)]] as const).map(([value, label, swatchColour]) => (
              <button key={label} type="button" aria-pressed={only === value} onClick={() => onOnly(value)}
                className={`min-h-7 px-2 rounded-[3px] text-caption font-semibold cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${only === value ? 'bg-[var(--accent-soft)] text-[var(--ink)] shadow-[inset_0_0_0_1px_var(--accent)]' : 'text-[var(--ink-2)] hover:text-[var(--ink)]'}`}>
                {swatchColour && <span aria-hidden="true" className="inline-block w-2.5 h-2.5 mr-1 rounded-sm align-middle" style={{ background: swatchColour }} />}{t(label)}
              </button>
            ))}
          </div>
        ) : split && !noWebGL && (
          <p className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)] flex flex-wrap gap-x-3">
            <span><span aria-hidden="true" className="inline-block w-2.5 h-2.5 mr-1 rounded-sm align-middle" style={{ background: hex(sideColours.a) }} />{t('splitLegendA')}</span>
            <span><span aria-hidden="true" className="inline-block w-2.5 h-2.5 mr-1 rounded-sm align-middle" style={{ background: hex(sideColours.b) }} />{t('splitLegendB')}</span>
          </p>
        )}
        {fitted && fitBed && !noWebGL && (
          <div role="group" aria-label={t('splitPlanView')} className="pointer-events-auto flex flex-wrap rounded-[4px] border border-[var(--line-strong)] bg-[var(--panel)] p-0.5 gap-0.5 shadow-sm">
            {([[false, 'splitPlanViewModel'], [true, 'splitPlanViewBed']] as const).map(([value, label]) => (
              <button key={label} type="button" aria-pressed={fitBed.on === value} onClick={() => fitBed.onChange(value)}
                className={`min-h-7 px-2 rounded-[3px] text-caption font-semibold cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${fitBed.on === value ? 'bg-[var(--accent-soft)] text-[var(--ink)] shadow-[inset_0_0_0_1px_var(--accent)]' : 'text-[var(--ink-2)] hover:text-[var(--ink)]'}`}>
                {t(label)}
              </button>
            ))}
          </div>
        )}
        {fitted && fitBed?.on && fitBed.plates > 1 && !noWebGL && <p className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">{t('splitFitPlates').replace('{0}', String(fitBed.plates))}</p>}
        {!!markers?.length && !fitBed?.on && !noWebGL && (
          <p className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">
            <span aria-hidden="true" className="inline-block w-2.5 h-2.5 mr-1 rounded-full align-middle bg-[var(--ink)] ring-1 ring-[var(--panel)]" />{t('splitPreviewConnectors')}
            {markers.some(marker => marker.axis) && <><span aria-hidden="true" className="inline-block w-3 h-0.5 mx-1 align-middle bg-[var(--accent)]" />{t('splitPreviewConnectorAxis')}</>}
          </p>
        )}
        {bedText && !noWebGL && <p className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">{bedText}</p>}
        {partial && <p role="status" className="m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">{t('splitPreviewSelectedOnly').replace('{0}', String(MAX_PREVIEW_PARTS))}</p>}
      </div>
    </div>
  );
}
