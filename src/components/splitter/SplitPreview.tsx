import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { FILAMENT_PALETTE } from '../../lib/filamentColors';
import { useT } from '../../i18n/LanguageContext';
import { createRenderLoop } from '../../lib/renderLoop';
import { isWebGLUnavailable, markWebGLUnavailable } from '../../lib/webglAvailability';
import type { ParsedMesh } from '../../lib/parseModelGeometry';
import { centerOf, sectionSegments, sideCombinations, sizeOf, type Box, type CutPlane, type Vec3 } from '../../lib/splitPlanes';

/** More planes than this are drawn as widgets only: 2^n clipped copies get too heavy. */
export const MAX_PREVIEW_PLANES = 3;

interface Props {
  resultParts?: { index: number; firstMesh: number; meshCount: number; direction: Vec3 }[];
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
}

interface Scene {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  controls: OrbitControls;
  /** Model space (Z up, centred) inside the Y-up world. */
  root: THREE.Group;
  geometries: THREE.BufferGeometry[];
  dynamic: THREE.Group;
  invalidate: () => void;
  frameScale: number;
}

const colour = (container: HTMLElement, token: string, fallback: string) => {
  const value = getComputedStyle(container).getPropertyValue(token).trim();
  try { return new THREE.Color(value || fallback); } catch { return new THREE.Color(fallback); }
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

/**
 * 3D preview of the plane cut: the model as it will be divided, every part a
 * clipped copy pulled apart along the plane normals, the planes as translucent
 * squares and their section outline as the edge of the cap.
 */
export function SplitPreview({ meshes, box, planes, selected, spread, showCaps, resultParts, highlighted }: Props) {
  const t = useT();
  const containerRef = useRef<HTMLDivElement>(null);
  const sceneRef = useRef<Scene | null>(null);
  const [noWebGL, setNoWebGL] = useState(false);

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
    scene.add(new THREE.HemisphereLight(0xffffff, 0x706458, 1.0));
    const key = new THREE.DirectionalLight(0xffffff, 1.1);
    key.position.set(2, 3, 0.5);
    scene.add(key);

    // Same orientation as the catalog viewer: Z-up model, turntable around its upright axis.
    const root = new THREE.Group();
    root.rotateX(-Math.PI / 2);
    const center = centerOf(box);
    root.position.set(0, 0, 0);
    const inner = new THREE.Group();
    inner.position.set(-center[0], -center[1], -center[2]);
    root.add(inner);
    scene.add(root);
    const dynamic = new THREE.Group();
    inner.add(dynamic);

    const geometries = meshes.map(mesh => {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute('position', new THREE.BufferAttribute(mesh.position, 3));
      if (mesh.normal) geometry.setAttribute('normal', new THREE.BufferAttribute(mesh.normal, 3));
      geometry.setIndex(new THREE.BufferAttribute(mesh.index, 1));
      if (!mesh.normal) geometry.computeVertexNormals();
      return geometry;
    });

    const size = sizeOf(box);
    const radius = Math.max(size[0], size[1], size[2], 1) * 0.9;
    const distance = radius / Math.sin((camera.fov * Math.PI) / 360);
    camera.position.set(distance * 0.8, distance * 0.6, distance * 0.9);
    camera.near = distance / 100;
    camera.far = distance * 100;
    camera.updateProjectionMatrix();
    controls.target.set(0, 0, 0);

    const { invalidate, stop } = createRenderLoop({ update: () => controls.update(), render: () => renderer.render(scene, camera) });
    controls.addEventListener?.('change', invalidate);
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
    sceneRef.current = { renderer, scene, camera, controls, root, geometries, dynamic, invalidate, frameScale: 1 };

    return () => {
      observer?.disconnect();
      stop();
      controls.removeEventListener?.('change', invalidate);
      controls.dispose();
      disposeGroup(dynamic);
      geometries.forEach(g => g.dispose());
      renderer.forceContextLoss();
      renderer.dispose();
      container.removeChild(renderer.domElement);
      sceneRef.current = null;
    };
  }, [meshes, box]);

  // Parts, planes and outlines follow every edit without rebuilding the renderer.
  useEffect(() => {
    const ctx = sceneRef.current;
    const container = containerRef.current;
    if (!ctx || !container) return;
    disposeGroup(ctx.dynamic);
    ctx.root.updateMatrixWorld(true);
    const toWorld = ctx.dynamic.matrixWorld;
    const accent = colour(container, '--accent', '#d0603f');
    const partA = new THREE.Color(0xd0603f);
    const partB = new THREE.Color(0x4f7fa8);
    const capColour = colour(container, '--ink-2', '#777777');
    const size = sizeOf(box);
    const extent = Math.max(size[0], size[1], size[2], 1) * 1.25;

    const previewPlanes = planes.length <= MAX_PREVIEW_PLANES ? planes : [];
    const combos = previewPlanes.length ? sideCombinations(previewPlanes, box) : [[]];
    if (resultParts) {
      for (const part of resultParts) {
        const group = new THREE.Group();
        group.position.set(...part.direction).multiplyScalar(spread);
        const material = new THREE.MeshStandardMaterial({ color: FILAMENT_PALETTE[(part.index * 5 + 4) % FILAMENT_PALETTE.length], roughness: 0.55, metalness: 0.05, flatShading: true, side: THREE.DoubleSide });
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
    }
    for (const sides of resultParts ? [] : combos) {
      const offset = new THREE.Vector3();
      sides.forEach((side, k) => offset.addScaledVector(new THREE.Vector3(...previewPlanes[k].normal), (side * spread) / 2));
      const clipping = sides.map((side, k) => keepPlane(previewPlanes[k], side, new THREE.Matrix4().makeTranslation(offset.x, offset.y, offset.z).premultiply(toWorld)));
      const front = sides.filter(s => s > 0).length >= sides.length / 2;
      const surface = new THREE.MeshStandardMaterial({ color: sides.length ? (front ? partA : partB) : partA, roughness: 0.55, metalness: 0.05, flatShading: true, clippingPlanes: clipping, side: THREE.FrontSide });
      // Back faces seen through an opening stand in for the cap that closes it.
      const inside = new THREE.MeshBasicMaterial({ color: capColour, clippingPlanes: clipping, side: THREE.BackSide });
      const group = new THREE.Group();
      group.position.copy(offset);
      for (const geometry of ctx.geometries) {
        group.add(new THREE.Mesh(geometry, surface));
        if (showCaps && sides.length) group.add(new THREE.Mesh(geometry, inside));
      }
      ctx.dynamic.add(group);
    }

    planes.forEach((plane, k) => {
      const isSelected = k === selected;
      const normal = new THREE.Vector3(...plane.normal);
      const quaternion = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), normal);
      const square = new THREE.Mesh(
        new THREE.PlaneGeometry(extent, extent),
        new THREE.MeshBasicMaterial({ color: accent, transparent: true, opacity: isSelected ? 0.22 : 0.1, side: THREE.DoubleSide, depthWrite: false }),
      );
      square.userData.ownGeometry = true;
      square.quaternion.copy(quaternion);
      square.position.set(...plane.origin);
      const edges = new THREE.LineSegments(
        new THREE.EdgesGeometry(square.geometry),
        new THREE.LineBasicMaterial({ color: accent, transparent: true, opacity: isSelected ? 0.95 : 0.45 }),
      );
      edges.userData.ownGeometry = true;
      edges.quaternion.copy(quaternion);
      edges.position.copy(square.position);
      ctx.dynamic.add(square, edges);
      if (isSelected) {
        const points: number[] = [];
        for (const mesh of meshes) points.push(...sectionSegments(mesh.position, mesh.index, plane));
        if (points.length) {
          const outline = new THREE.BufferGeometry();
          outline.setAttribute('position', new THREE.Float32BufferAttribute(points, 3));
          const line = new THREE.LineSegments(outline, new THREE.LineBasicMaterial({ color: accent }));
          line.userData.ownGeometry = true;
          ctx.dynamic.add(line);
        }
      }
    });
    if (resultParts) {
      const maxDirection = Math.max(0, ...resultParts.map(part => Math.hypot(...part.direction)));
      const frameScale = 1 + 2 * maxDirection * spread / Math.max(...size, 1);
      ctx.camera.position.sub(ctx.controls.target).multiplyScalar(frameScale / ctx.frameScale).add(ctx.controls.target);
      ctx.frameScale = frameScale;
    }
    ctx.invalidate();
  }, [planes, selected, spread, showCaps, meshes, box, resultParts, highlighted]);

  return (
    <div className="relative h-full min-h-[280px] bg-[var(--plate,var(--panel-2))]">
      <div ref={containerRef} className="absolute inset-0" role="img" aria-label={t('splitPreviewLabel')} />
      {noWebGL && <p className="absolute inset-0 m-0 p-4 flex items-center justify-center text-center text-small text-[var(--ink-2)]">{t('splitPreviewNoWebGL')}</p>}
      {planes.length > MAX_PREVIEW_PLANES && <p className="absolute left-2 bottom-2 m-0 px-2 py-1 rounded bg-[var(--panel)] text-caption text-[var(--ink-2)]">{t('splitPreviewTooManyPlanes').replace('{0}', String(MAX_PREVIEW_PLANES))}</p>}
    </div>
  );
}
