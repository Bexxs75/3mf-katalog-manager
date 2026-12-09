import { useEffect, useRef, useState, type MutableRefObject } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { useT } from '../../i18n/LanguageContext';
import { createRenderLoop } from '../../lib/renderLoop';
import { addViewerLights, createViewerFloor, placeViewerFloor, watchViewerFloorTheme } from '../../lib/viewerFloor';
import { isWebGLUnavailable, markWebGLUnavailable } from '../../lib/webglAvailability';
import { PAINT_CHUNK, type PaintMesh } from '../../lib/paintMesh';
import { centerOf, sizeOf, type Box, type Vec3 } from '../../lib/splitPlanes';
import { modelToWorld, viewDirection, type PreviewView } from '../../lib/planeDrag';
import { Icon } from '../Icon';
import { usePaintStore, type PaintStore } from './paintStore';
import { useNumberFormat } from './useFormat';
import { capturePng, type PreviewCapture } from './previewCapture';

/** Linear 8-bit colour of a `#RRGGBB` (the vertex colours are linear like the lights). */
function linearBytes(hex: string): [number, number, number] {
  const c = new THREE.Color(hex);
  return [Math.round(c.r * 255), Math.round(c.g * 255), Math.round(c.b * 255)];
}

interface Hit { triangle: number; point: Vec3; normal: Vec3 }

/**
 * The model to paint on. Left button on the model paints (brush: while held; fills and band: on
 * click), next to it the left button turns the view, the right button pans. The wheel over the model
 * changes the size of the active tool (Shift: finer), next to it it zooms.
 */
export function PaintPreview({ store, viewBox, active, captureRef }: { store: PaintStore; viewBox: Box; active: boolean; captureRef?: MutableRefObject<PreviewCapture | null> }) {
  const t = useT();
  const num = useNumberFormat();
  usePaintStore(store);
  const containerRef = useRef<HTMLDivElement>(null);
  const [noWebGL, setNoWebGL] = useState(false);
  const activeRef = useRef(active);
  activeRef.current = active;
  // Cursor and band follow the settings without rebuilding the scene.
  const overlay = useRef<{ update: () => void } | null>(null);
  const viewControl = useRef<((view: PreviewView, reset?: boolean) => void) | null>(null);
  const mesh = store.mesh;

  useEffect(() => { store.prepare(); }, [store]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container || !mesh) return;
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
    renderer.setPixelRatio(window.devicePixelRatio);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    container.appendChild(renderer.domElement);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 1000);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    addViewerLights(scene);
    const root = new THREE.Group();
    root.rotateX(-Math.PI / 2);
    const center = centerOf(viewBox);
    const inner = new THREE.Group();
    inner.position.set(-center[0], -center[1], -center[2]);
    root.add(inner);
    scene.add(root);
    const floor = createViewerFloor(container);
    floor.renderOrder = -1;
    scene.add(floor);

    // The paint mesh in blocks: each block its own geometry, so a stroke re-uploads only its blocks
    // and picking skips blocks whose bounding sphere the ray misses.
    const material = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.75, metalness: 0, side: THREE.DoubleSide });
    const blocks: THREE.Mesh[] = [];
    for (let start = 0; start < mesh.count; start += PAINT_CHUNK) {
      const count = Math.min(PAINT_CHUNK, mesh.count - start);
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute('position', new THREE.BufferAttribute(mesh.positions.subarray(start * 9, (start + count) * 9), 3));
      const normals = new Float32Array(count * 9);
      for (let i = 0; i < count; i++) for (let c = 0; c < 3; c++) normals.set(mesh.normals.subarray((start + i) * 3, (start + i) * 3 + 3), i * 9 + c * 3);
      geometry.setAttribute('normal', new THREE.BufferAttribute(normals, 3));
      geometry.setAttribute('color', new THREE.BufferAttribute(new Uint8Array(count * 9), 3, true));
      geometry.computeBoundingSphere();
      geometry.computeBoundingBox();
      const block = new THREE.Mesh(geometry, material);
      block.userData.start = start;
      blocks.push(block);
      inner.add(block);
    }
    const colourCache = new Map<number, [number, number, number]>();
    const rgb = (filament: number) => {
      let c = colourCache.get(filament);
      if (!c) { c = linearBytes(store.colorOf(filament)); colourCache.set(filament, c); }
      return c;
    };
    const paintTriangle = (m: PaintMesh, tri: number) => {
      const block = blocks[Math.floor(tri / PAINT_CHUNK)];
      const attribute = block.geometry.getAttribute('color') as THREE.BufferAttribute;
      const array = attribute.array as Uint8Array;
      const [r, g, b] = rgb(m.colors[tri]);
      const o = (tri - (block.userData.start as number)) * 9;
      for (let c = 0; c < 3; c++) { array[o + c * 3] = r; array[o + c * 3 + 1] = g; array[o + c * 3 + 2] = b; }
      attribute.needsUpdate = true;
    };
    const paintAll = () => { colourCache.clear(); for (let tri = 0; tri < mesh.count; tri++) paintTriangle(mesh, tri); };
    paintAll();

    const size = sizeOf(viewBox);
    const radius = Math.max(size[0], size[1], size[2], 1) * 0.9;
    const distance = radius / Math.sin((camera.fov * Math.PI) / 360);
    camera.position.set(...modelToWorld(viewDirection('iso'))).multiplyScalar(distance * 1.39);
    camera.near = distance / 100;
    camera.far = distance * 100;
    camera.updateProjectionMatrix();
    root.updateMatrixWorld(true);
    placeViewerFloor(floor, new THREE.Box3().setFromObject(inner));

    // Brush ring (on the surface, along its normal) and the height band (a slab through the model).
    const cursor = new THREE.Mesh(new THREE.RingGeometry(0.86, 1, 48), new THREE.MeshBasicMaterial({ color: 0xffffff, depthTest: false, transparent: true, opacity: 0.95, side: THREE.DoubleSide }));
    const cursorEdge = new THREE.Mesh(new THREE.RingGeometry(1, 1.08, 48), new THREE.MeshBasicMaterial({ color: 0x111111, depthTest: false, transparent: true, opacity: 0.8, side: THREE.DoubleSide }));
    cursor.add(cursorEdge);
    cursor.renderOrder = 5;
    cursorEdge.renderOrder = 5;
    cursor.visible = false;
    inner.add(cursor);
    const band = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.35, depthWrite: false }));
    const bandEdges = new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.BoxGeometry(1, 1, 1)), new THREE.LineBasicMaterial({ color: 0xff7a2f, transparent: true, opacity: 0.95, depthTest: false }));
    band.add(bandEdges);
    band.visible = false;
    inner.add(band);
    let hover: Hit | null = null;
    const diag = Math.hypot(...size) || 1;
    const placeOverlay = () => {
      const { mode, brushMm, bandMm, bandZ } = store.settings;
      const show = activeRef.current;
      if (mode === 'height_range') {
        cursor.visible = false;
        const z = hover ? hover.point[2] : bandZ;
        band.visible = show;
        // The band shows in the colour it will paint.
        (band.material as THREE.MeshBasicMaterial).color.set(store.colorOf(store.settings.filament));
        band.scale.set(size[0] * 1.08 + 0.2, size[1] * 1.08 + 0.2, bandMm);
        band.position.set(center[0], center[1], z);
      } else {
        band.visible = false;
        cursor.visible = show && !!hover;
        if (hover) {
          const r = mode === 'brush' ? brushMm / 2 : diag / 120;
          cursor.scale.setScalar(r);
          const normal = new THREE.Vector3(...hover.normal);
          cursor.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), normal);
          cursor.position.set(...hover.point).addScaledVector(normal, diag * 1e-4);
        }
      }
      invalidate();
    };

    const { invalidate, stop } = createRenderLoop({ update: () => controls.update(), render: () => renderer.render(scene, camera) });
    controls.addEventListener?.('change', invalidate);
    const stopThemeWatch = watchViewerFloorTheme(container, floor, invalidate);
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
    viewControl.current = (view, reset = false) => {
      // Flush pending damping deltas so they cannot move the newly chosen view afterwards.
      controls.enableDamping = false;
      controls.update();
      controls.enableDamping = true;
      const framing = reset ? distance * 1.39 : camera.position.distanceTo(controls.target);
      controls.target.set(0, 0, 0);
      camera.position.set(...modelToWorld(viewDirection(view))).multiplyScalar(framing);
      if (reset) {
        camera.zoom = Math.min(1, camera.aspect);
        camera.updateProjectionMatrix();
      }
      camera.lookAt(controls.target);
      controls.update();
      invalidate();
    };
    overlay.current = { update: placeOverlay };
    const stopRedraw = store.onRedraw(redraw => {
      if ('all' in redraw) paintAll();
      else for (const tri of redraw.triangles) paintTriangle(mesh, tri);
      invalidate();
    });

    const raycaster = new THREE.Raycaster();
    const pick = (event: PointerEvent | WheelEvent): Hit | null => {
      const rect = renderer.domElement.getBoundingClientRect();
      const ndc = new THREE.Vector2(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
      raycaster.setFromCamera(ndc, camera);
      const hit = raycaster.intersectObjects(blocks, false)[0];
      if (!hit || hit.faceIndex == null) return null;
      const triangle = (hit.object.userData.start as number) + hit.faceIndex;
      const local = inner.worldToLocal(hit.point.clone());
      let normal: Vec3 = [mesh.normals[triangle * 3], mesh.normals[triangle * 3 + 1], mesh.normals[triangle * 3 + 2]];
      // Seen from behind (open or inside-out surfaces): the side facing the camera counts.
      const toCamera = inner.worldToLocal(camera.position.clone()).sub(local);
      if (toCamera.dot(new THREE.Vector3(...normal)) < 0) normal = [-normal[0], -normal[1], -normal[2]];
      return { triangle, point: [local.x, local.y, local.z], normal };
    };

    let painting: number | null = null;
    let frame = 0;
    let lastMove: PointerEvent | null = null;
    const onFrame = () => {
      frame = 0;
      const event = lastMove;
      if (!event) return;
      hover = pick(event);
      if (painting !== null && hover && store.settings.mode === 'brush') store.extendStroke(hover.point, hover.triangle);
      container.style.cursor = activeRef.current && hover ? 'crosshair' : '';
      placeOverlay();
    };
    const onPointerDown = (event: PointerEvent) => {
      if (event.button !== 0 || !activeRef.current) return;
      const hit = pick(event);
      if (!hit) return; // next to the model: the controls turn the view
      event.stopPropagation();
      event.preventDefault();
      const { mode } = store.settings;
      if (mode === 'brush') {
        if (store.beginStroke(hit.point, hit.triangle, hit.normal)) {
          painting = event.pointerId;
          container.setPointerCapture?.(event.pointerId);
          controls.enabled = false;
        }
      } else if (mode === 'height_range') store.band(Math.round(hit.point[2] * 100) / 100);
      else store.fill(hit.point, hit.triangle, hit.normal);
      container.focus({ preventScroll: true });
    };
    const onPointerMove = (event: PointerEvent) => {
      if (painting !== null && event.pointerId !== painting) return;
      if (painting === null && event.buttons !== 0) return; // turning the view
      lastMove = event;
      if (!frame) frame = requestAnimationFrame(onFrame);
    };
    const endPaint = (event: PointerEvent) => {
      if (painting === null || event.pointerId !== painting) return;
      if (frame) { cancelAnimationFrame(frame); onFrame(); }
      painting = null;
      container.releasePointerCapture?.(event.pointerId);
      controls.enabled = true;
      store.endStroke();
    };
    const onLeave = () => { if (painting === null) { hover = null; lastMove = null; placeOverlay(); } };
    const onWheel = (event: WheelEvent) => {
      if (!activeRef.current) return;
      const { mode, brushMm, angleDeg, bandMm } = store.settings;
      if (mode === 'bucket' || !pick(event)) return; // zoom
      event.preventDefault();
      event.stopPropagation();
      const delta = event.deltaY || event.deltaX;
      if (!delta) return;
      const up = delta < 0 ? 1 : -1;
      const fine = event.shiftKey;
      if (mode === 'brush') store.set({ brushMm: brushMm + up * (fine ? 0.1 : brushMm >= 10 ? 1 : 0.5) });
      else if (mode === 'smart') store.set({ angleDeg: angleDeg + up * (fine ? 0.5 : 1) });
      else store.set({ bandMm: bandMm + up * (fine ? 0.1 : 0.5) });
    };
    container.addEventListener('pointerdown', onPointerDown, true);
    container.addEventListener('pointermove', onPointerMove, true);
    container.addEventListener('pointerup', endPaint, true);
    container.addEventListener('pointercancel', endPaint, true);
    container.addEventListener('pointerleave', onLeave);
    container.addEventListener('wheel', onWheel, { capture: true, passive: false });
    placeOverlay();
    // Only the 3D surface (the cursor ring is part of the scene and stays); nothing while hidden or without size.
    const capture: PreviewCapture = async () => {
      if (document.visibilityState === 'hidden' || !container.clientWidth || !container.clientHeight) return null;
      renderer.render(scene, camera);
      return capturePng(renderer.domElement, getComputedStyle(container).getPropertyValue('--plate').trim() || '#cccccc');
    };
    if (captureRef) captureRef.current = capture;

    return () => {
      container.removeEventListener('pointerdown', onPointerDown, true);
      container.removeEventListener('pointermove', onPointerMove, true);
      container.removeEventListener('pointerup', endPaint, true);
      container.removeEventListener('pointercancel', endPaint, true);
      container.removeEventListener('pointerleave', onLeave);
      container.removeEventListener('wheel', onWheel, true);
      if (frame) cancelAnimationFrame(frame);
      if (painting !== null) store.endStroke();
      overlay.current = null;
      viewControl.current = null;
      stopRedraw();
      observer?.disconnect();
      stop();
      controls.removeEventListener?.('change', invalidate);
      stopThemeWatch();
      controls.dispose();
      for (const block of blocks) block.geometry.dispose();
      material.dispose();
      for (const object of [cursor, cursorEdge, band]) { object.geometry.dispose(); (object.material as THREE.Material).dispose(); }
      bandEdges.geometry.dispose(); (bandEdges.material as THREE.Material).dispose();
      floor.geometry.dispose();
      floor.material.dispose();
      renderer.forceContextLoss();
      renderer.dispose();
      container.removeChild(renderer.domElement);
      if (captureRef?.current === capture) captureRef.current = null;
    };
  }, [mesh, store, viewBox]);

  // Size, mode and band follow the settings.
  const { mode, brushMm, angleDeg, bandMm, bandZ, filament } = store.settings;
  useEffect(() => { overlay.current?.update(); }, [mode, brushMm, angleDeg, bandMm, bandZ, filament, active]);

  const sizeText = mode === 'brush' ? `${t('splitPaintBrushSize')}: ${num(brushMm, 1, true)} mm`
    : mode === 'smart' ? `${t('splitPaintEdgeAngle')}: ${num(angleDeg, 1, true)}°`
      : mode === 'height_range' ? `${t('splitPaintBandThickness')}: ${num(bandMm, 1, true)} mm` : null;
  return (
    <div className="absolute inset-0">
      <div ref={containerRef} tabIndex={-1} className="absolute inset-0 outline-none" aria-label={t('splitPaintViewLabel')} role="img" />
      {!mesh && <p role="status" className="absolute inset-0 m-0 p-4 pt-24 text-small text-[var(--ink-2)]">{t('splitPaintPreparing')}</p>}
      {noWebGL && <p className="absolute inset-0 m-0 p-4 flex items-center justify-center text-center text-small text-[var(--ink-2)]">{t('splitPreviewNoWebGL')}</p>}
      <div role="toolbar" aria-label={t('splitViewToolbar')} aria-orientation="vertical" className="absolute right-3 bottom-3 z-10 flex flex-col gap-1">
        {([
          ['iso', 'splitView3d', 'view-3d'], ['top', 'splitViewTop', 'view-top'],
          ['front', 'splitViewFront', 'view-front'], ['side', 'splitViewSide', 'view-side'],
          ['reset', 'viewerReset', 'restore'],
        ] as const).map(([view, label, icon]) => <button key={view} type="button" disabled={!mesh || noWebGL}
          className="min-h-7 min-w-7 px-2 rounded-[3px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] text-caption font-semibold cursor-pointer hover:border-[var(--accent)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] disabled:opacity-50 disabled:cursor-default inline-flex items-center gap-1.5"
          onClick={() => viewControl.current?.(view === 'reset' ? 'iso' : view, view === 'reset')}><Icon name={icon} size={16} />{t(label)}</button>)}
      </div>
      {mesh && sizeText && active && <p aria-hidden="true" className="absolute left-3 top-3 m-0 px-2 py-1 rounded-[3px] border border-[var(--line)] bg-[var(--panel)] text-caption text-[var(--ink-2)] tabular-nums shadow-sm pointer-events-none">{sizeText}</p>}
    </div>
  );
}
