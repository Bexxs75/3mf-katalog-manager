import { createRenderLoop } from '../lib/renderLoop';
import { displayName } from '../lib/displayName';
import { beginPreviewAttempt } from '../lib/snapshotQueue';
import { isWebGLUnavailable, markWebGLUnavailable } from '../lib/webglAvailability';
import { Icon } from './Icon';
import { PlateSelector } from './PlateSelector';
import { StepPartsPanel } from './StepPartsPanel';
import { StlExportDialog } from './StlExportDialog';
import { stepPartsOf, type StepPart } from '../lib/stepParts';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { invoke } from '../lib/transport';
import { isStepFilePath } from '../lib/stepFile';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { decodeModelGeometry } from '../lib/parseModelGeometry';
import type { ParsedMesh, GeometryColor, GeometryPlate } from '../lib/parseModelGeometry';
import { toAppError, type AppError } from '../lib/errors';
import { hasStepPreview } from '../lib/api/stepPreview';
import { ViewerErrorCard, type ViewerActions } from './ViewerErrorCard';
import { addViewerLights, createViewerFloor, placeViewerFloor, watchViewerFloorTheme } from '../lib/viewerFloor';
import { useViewerColor, viewerSingleColor } from '../hooks/useViewerColor';
import { useNumberFormat } from './splitter/useFormat';

interface Props extends ViewerActions {
  surfaceClassName?: string;
  fileId: string;
  /** A file opened from outside the catalog: the geometry comes from this source id and `fileId` is only the key. */
  externalSourceId?: string;
  needsSnapshot: boolean;
  onSnapshotCaptured: (base64: string) => void;
  onError?: () => void;
  onContextLost?: () => void;
  showRotationControls?: boolean;
  /** Told whenever loading starts, succeeds or fails, for a caller that shows something of its own meanwhile. */
  onStatus?: (fileId: string, status: 'loading' | 'ready' | 'error', error: AppError | null) => void;
}

function visibleBounds(object: THREE.Object3D) {
  object.updateWorldMatrix(true, true);
  const box = new THREE.Box3();
  object.traverseVisible(child => {
    if (child instanceof THREE.Mesh) box.union(new THREE.Box3().setFromObject(child));
  });
  return box;
}

function frameObject(object: THREE.Object3D, camera: THREE.PerspectiveCamera, controls: OrbitControls) {
  const box = visibleBounds(object);
  if (box.isEmpty()) return;
  const size = box.getSize(new THREE.Vector3());
  const center = box.getCenter(new THREE.Vector3());

  object.position.sub(center);

  const radius = Math.max(size.x, size.y, size.z, 1) * 0.65;
  const halfFov = (camera.fov * Math.PI) / 360;
  const distance = radius / Math.sin(Math.min(halfFov, Math.atan(Math.tan(halfFov) * camera.aspect)));

  camera.position.set(distance, distance * 0.8, distance);
  camera.near = distance / 100;
  camera.far = distance * 100;
  camera.updateProjectionMatrix();

  controls.target.set(0, 0, 0);
  controls.update();
}

function disposeObject(object: THREE.Object3D) {
  object.traverse((child) => {
    if (child instanceof THREE.Mesh) {
      child.geometry.dispose();
    }
  });
}

// Builds a flat group from the raw data; the positions come from Rust
// already transformed into world space.
function buildGroup(meshes: ParsedMesh[], material: THREE.MeshStandardMaterial, colors: THREE.MeshStandardMaterial[] = []): THREE.Group {
  const group = new THREE.Group();
  for (const [partIndex, mesh] of meshes.entries()) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.BufferAttribute(mesh.position, 3));
    if (mesh.normal) {
      geometry.setAttribute('normal', new THREE.BufferAttribute(mesh.normal, 3));
    }
    geometry.setIndex(new THREE.BufferAttribute(mesh.index, 1));
    for (const range of mesh.groups ?? []) {
      geometry.addGroup(range.start, range.count, range.colorIndex === null ? 0 : range.colorIndex + 1);
    }
    const fileMaterials = mesh.groups?.length ? [material, ...colors] : material;
    const child = new THREE.Mesh(geometry, fileMaterials);
    child.userData.fileMaterials = fileMaterials;
    child.userData.plate = mesh.plate;
    child.userData.part = partIndex;
    group.add(child);
  }
  return group;
}

interface ViewerContext {
  invalidate: () => void;
  container: HTMLDivElement;
  controlsBar: () => HTMLDivElement | null;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  renderer: THREE.WebGLRenderer;
  controls: OrbitControls;
  material: THREE.MeshStandardMaterial;
  currentObject: THREE.Object3D | null;
  colorMaterials: THREE.MeshStandardMaterial[];
  disposing?: boolean;
  luts: Set<THREE.Texture>;
  floor: ReturnType<typeof createViewerFloor>;
}

function rememberDFGLUTs(ctx: ViewerContext) {
  for (const material of [ctx.material, ...ctx.colorMaterials]) {
    const properties = ctx.renderer.properties?.get(material) as
      { uniforms?: { dfgLUT?: { value?: THREE.Texture } } } | undefined;
    const lut = properties?.uniforms?.dfgLUT?.value;
    if (lut) ctx.luts.add(lut);
  }
}

function updateViewerProjection(ctx: ViewerContext): boolean {
  const { clientWidth: width, clientHeight: height } = ctx.container;
  if (!width || !height) return false;
  const bar = ctx.controlsBar();
  const inset = bar && (height < 420 || width < 520) ? bar.offsetHeight + 12 + 8 : 0;
  const availableHeight = Math.max(1, height - inset);
  const previousInset = ctx.camera.view?.enabled ? ctx.camera.view.height - ctx.camera.view.fullHeight : 0;
  ctx.camera.clearViewOffset();
  ctx.camera.aspect = width / availableHeight;
  if (inset) {
    // Match the aspect to the virtual frame so pixel scales stay equal, then
    // extend the projection downward into the area reserved for the controls.
    ctx.camera.setViewOffset(width, availableHeight, 0, 0, width, height);
  } else {
    ctx.camera.updateProjectionMatrix();
  }
  return previousInset !== height - availableHeight;
}

function fitViewer(ctx: ViewerContext) {
  ctx.invalidate();
  const object = ctx.currentObject;
  if (!object) return;
  updateViewerProjection(ctx);
  frameObject(object, ctx.camera, ctx.controls);
  const box = visibleBounds(object);
  if (box.isEmpty()) { ctx.floor.visible = false; return; }
  placeViewerFloor(ctx.floor, box);
}

export function ModelViewer({ surfaceClassName = 'h-full', fileId, externalSourceId, needsSnapshot, onSnapshotCaptured, onError, onContextLost, showRotationControls, onStatus, model, onOpenInSlicer, onRemoveFromCatalog, inTrash }: Props) {
  const t = useT();
  const num = useNumberFormat();
  const containerRef = useRef<HTMLDivElement>(null);
  const ctxRef = useRef<ViewerContext | null>(null);
  const controlsBarRef = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState<'loading' | 'ready' | 'error'>('loading');
  const [compact, setCompact] = useState(false);
  const [legendOpen, setLegendOpen] = useState(false);
  const [autoRotating, setAutoRotating] = useState(false);
  const [fileColorsChoice, setFileColors] = useState(true);
  const { mode: colorMode, customColor } = useViewerColor();
  const fileColors = colorMode === 'file' && fileColorsChoice;
  const settingColors = colorMode === 'file';
  // Puts the on-screen look back after a preview image was taken (see the capture below); set on every render.
  const restoreLook = useRef<() => void>(() => {});
  const [palette, setPalette] = useState<GeometryColor[]>([]);
  const [colorsUnresolved, setColorsUnresolved] = useState(false);
  const [paintSimplified, setPaintSimplified] = useState(false);
  const [simplification, setSimplification] = useState<{ triangles: number; sourceTriangles?: number } | null>(null);
  const [plates, setPlates] = useState<GeometryPlate[]>([]);
  const [selectedPlate, setSelectedPlate] = useState<number | null>(null);
  const [parts, setParts] = useState<StepPart[]>([]);
  const [hiddenParts, setHiddenParts] = useState<ReadonlySet<number>>(new Set());
  const [selectedPart, setSelectedPart] = useState<number | null>(null);
  const [highlightPart, setHighlightPart] = useState<number | null>(null);
  const [partsExport, setPartsExport] = useState<{ indices: number[]; initial: 'parts' | 'eachPart' } | null>(null);
  const highlightMaterial = useRef<THREE.MeshStandardMaterial | null>(null);
  const hiddenPartsRef = useRef(hiddenParts);
  hiddenPartsRef.current = hiddenParts;
  const [legend, setLegend] = useState<{ colorIndex: number; objectName?: string; plate?: number | null }[]>([]);
  const [error, setError] = useState<AppError | null>(null);
  const [noWebGL, setNoWebGL] = useState(false);
  // Not on a changed `fileId`: in that commit `status` still belongs to the model before it.
  useEffect(() => { onStatus?.(fileId, status, error); }, [status, error]); // eslint-disable-line react-hooks/exhaustive-deps

  // Measuring must also work without a renderer, so recovery cards follow the
  // same breakpoints as the controls when the surface or its layout changes.
  useLayoutEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    const measure = () => {
      const { clientWidth, clientHeight } = container;
      if (!clientWidth || !clientHeight) return;
      setCompact(clientHeight < 420 || clientWidth < 520);
      const ctx = ctxRef.current;
      if (ctx) {
        ctx.renderer.setSize(clientWidth, clientHeight);
        // A normal resize preserves the user's orbit and zoom. Only a changed
        // reserved area requires a new fit to keep the model above the bar.
        if (updateViewerProjection(ctx)) fitViewer(ctx);
        ctx.invalidate();
      }
    };
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
    observer?.observe(container);
    measure();
    return () => observer?.disconnect();
  }, [surfaceClassName]);

  // Set up renderer, scene, camera and light only once: a new
  // WebGL context per model change slowed the app down noticeably.
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    let renderer: THREE.WebGLRenderer;
    try {
      if (isWebGLUnavailable()) throw new Error('WebGL unavailable');
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
    } catch (err) {
      if (!isWebGLUnavailable()) console.error('[ModelViewer] WebGL not available:', err);
      markWebGLUnavailable();
      setStatus('error');
      setNoWebGL(true);
      // A failed background viewer advances the queue. Yield before notifying
      // its parent so a remount cannot extend the current effect/commit chain.
      const timer = setTimeout(() => onError?.(), 0);
      return () => clearTimeout(timer);
    }

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 1000);
    renderer.setPixelRatio(window.devicePixelRatio);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    container.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;

    addViewerLights(scene);

    // Coral close to the app accent, stands out from the background in both themes.
    const material = new THREE.MeshStandardMaterial({
      color: 0xd0603f,
      roughness: 0.55,
      metalness: 0.05,
      flatShading: true,
    });

    const floor = createViewerFloor(container);
    scene.add(floor);

    const { invalidate, stop } = createRenderLoop({
      update: () => controls.update(),
      render: () => renderer.render(scene, camera),
    });
    controls.addEventListener?.('change', invalidate);
    renderer.domElement.addEventListener('webglcontextrestored', invalidate);

    const stopThemeWatch = watchViewerFloorTheme(container, floor, invalidate);

    const resize = () => {
      const { clientWidth, clientHeight } = container;
      if (!clientWidth || !clientHeight) return;
      camera.aspect = clientWidth / clientHeight;
      camera.updateProjectionMatrix();
      renderer.setSize(clientWidth, clientHeight);
      invalidate();
    };

    resize();

    ctxRef.current = { invalidate, container, controlsBar: () => controlsBarRef.current, scene, camera, renderer, controls, material, currentObject: null, colorMaterials: [], floor, luts: new Set() };

    return () => {
      if (ctxRef.current) ctxRef.current.disposing = true;
      stop();
      controls.removeEventListener?.('change', invalidate);
      renderer.domElement.removeEventListener('webglcontextrestored', invalidate);
      stopThemeWatch();
      floor.geometry.dispose();
      floor.material.dispose();
      if (ctxRef.current) rememberDFGLUTs(ctxRef.current);
      ctxRef.current?.colorMaterials.forEach(m => m.dispose());
      controls.dispose();
      if (ctxRef.current?.currentObject) {
        disposeObject(ctxRef.current.currentObject);
      }
      // three.js shares this LUT across renderers but renderer.dispose() leaves
      // their texture listeners attached. Disposing it releases those references.
      material.dispose();
      renderer.forceContextLoss();
      renderer.dispose();
      ctxRef.current?.luts.forEach(lut => lut.dispose());
      container.removeChild(renderer.domElement);
      ctxRef.current = null;
    };
  }, []);

  // OrbitControls removes its document listener through getRootNode(), so it
  // must disconnect before React detaches the container in the mutation phase.
  useLayoutEffect(() => () => { ctxRef.current?.controls.dispose(); }, []);

  // Model change: loads the new geometry and replaces only the object in
  // the existing scene instead of rebuilding the whole viewer.
  useEffect(() => {
    const ctx = ctxRef.current;
    if (!ctx) return;

    let cancelled = false;
    let contextLost = false;
    let captureDelivered = false;
    const handleContextLost = (event: Event) => {
      event.preventDefault();
      if (cancelled || contextLost || captureDelivered || ctx.disposing) return;
      contextLost = true;
      finishAttempt();
      onContextLost?.();
    };
    if (onContextLost) ctx.renderer.domElement.addEventListener('webglcontextlost', handleContextLost);
    let errorTimer: ReturnType<typeof setTimeout> | undefined;
    const reportError = () => {
      errorTimer = setTimeout(() => { if (!cancelled && !contextLost) onError?.(); }, 0);
    };
    setStatus('loading');
    setError(null);
    setFileColors(true);
    setPalette([]);
    setColorsUnresolved(false);
    setPaintSimplified(false);
    setSimplification(null);
    setLegend([]);
    setPlates([]);
    setSelectedPlate(null);
    setParts([]);
    setHiddenParts(new Set());
    setSelectedPart(null);
    setHighlightPart(null);
    setPartsExport(null);
    setLegendOpen(false);
    ctx.floor.visible = false;
    ctx.invalidate();
    if (ctx.currentObject) {
      ctx.scene.remove(ctx.currentObject);
      disposeObject(ctx.currentObject);
      ctx.currentObject = null;
    }
    rememberDFGLUTs(ctx);
    ctx.colorMaterials.forEach(m => m.dispose());
    ctx.colorMaterials = [];

    // The attempt marker belongs to cataloged files (it tells the snapshot queue which previews crashed).
    const finishAttempt = externalSourceId ? () => {} : beginPreviewAttempt(fileId);
    const fetchGeometry = () => externalSourceId ? invoke<ArrayBuffer>('get_external_geometry', { sourceId: externalSourceId }) : invoke<ArrayBuffer>('get_model_geometry', { fileId });
    // A web server renders STEP only when it was built with the preview. Without it the request could
    // only end in an error and a console message, so ask first and show the explanation directly.
    const stepUnavailable = new Error('step preview unavailable');
    const webStepFile = import.meta.env.VITE_TARGET === 'web' && model && isStepFilePath(model.path);
    (webStepFile
      ? hasStepPreview().catch(() => false).then(available => { if (!available) throw stepUnavailable; return fetchGeometry(); })
      : fetchGeometry())
      .then((buffer) => {
        if (cancelled || contextLost) { finishAttempt(); return; }
        const { meshes, palette, plates, colorsUnresolved, paintSimplified, simplified, sourceTriangles } = decodeModelGeometry(buffer);
        setPlates(plates);
        // Only a cataloged STEP file with several bodies gets the parts list (stage A of the STEP parts).
        if (!externalSourceId && model && isStepFilePath(model.path) && meshes.length > 1) setParts(stepPartsOf(meshes));
        setColorsUnresolved(colorsUnresolved);
        setPaintSimplified(paintSimplified);
        if (simplified) setSimplification({ triangles: meshes.reduce((n, mesh) => n + mesh.index.length / 3, 0), sourceTriangles });
        ctx.colorMaterials = palette.map(color => new THREE.MeshStandardMaterial({
          color: color.color, roughness: 0.55, metalness: 0.05, flatShading: true,
        }));
        const object = buildGroup(meshes, ctx.material, ctx.colorMaterials);
        setPalette(palette);
        const entries: { colorIndex: number; objectName?: string; plate?: number | null }[] = [];
        for (const mesh of meshes) for (const range of mesh.groups ?? []) {
          if (range.colorIndex !== null && !entries.some(e => e.colorIndex === range.colorIndex && e.objectName === mesh.objectName && e.plate === mesh.plate)) {
            entries.push({ colorIndex: range.colorIndex, objectName: mesh.objectName, plate: mesh.plate });
          }
        }
        setLegend(entries);
        // 3MF/STL are Z-up, OrbitControls rotate around the world Y axis. The fixed
        // -90 degree rotation on X turns every azimuth rotation into a turntable
        // around the model's upright axis.
        object.rotateX(-Math.PI / 2);

        if (ctx.currentObject) {
          ctx.scene.remove(ctx.currentObject);
          disposeObject(ctx.currentObject);
        }
        ctx.currentObject = object;
        ctx.scene.add(object);

        const container = containerRef.current;
        if (container && container.clientWidth && container.clientHeight) {
          ctx.camera.aspect = container.clientWidth / container.clientHeight;
          ctx.camera.updateProjectionMatrix();
          ctx.renderer.setSize(container.clientWidth, container.clientHeight);
          ctx.invalidate();
        }
        fitViewer(ctx);
        setStatus('ready');

        if (needsSnapshot) {
          requestAnimationFrame(() => {
            requestAnimationFrame(() => {
              if (cancelled || contextLost) { finishAttempt(); return; }
              try {
                // A saved preview always shows the file's own colors, whatever the display setting or an
                // interactive choice is right now (another view of the same model may have changed them).
                ctx.material.color.set(viewerSingleColor('file', ''));
                ctx.currentObject?.traverse(child => {
                  if (child instanceof THREE.Mesh) child.material = child.userData.fileMaterials;
                });
                let dataUrl: string;
                try {
                  ctx.renderer.render(ctx.scene, ctx.camera);
                  dataUrl = ctx.renderer.domElement.toDataURL('image/png');
                } finally { restoreLook.current(); }
                const base64 = dataUrl.split(',')[1];
                if (base64) {
                  captureDelivered = true;
                  onSnapshotCaptured(base64);
                } else reportError();
              } catch (err) {
                console.error('[ModelViewer] snapshot failed:', err);
                reportError();
              } finally {
                finishAttempt();
              }
            });
          });
        } else {
          finishAttempt();
        }
      })
      .catch((err) => {
        finishAttempt();
        if (err !== stepUnavailable) console.error('[ModelViewer] loading failed:', err);
        if (!cancelled && !contextLost) {
          setStatus('error');
          setError(err === stepUnavailable ? { message: 'unsupported', code: 'unsupported', unexpected: false } : toAppError(err));
          reportError();
        }
      });

    return () => {
      cancelled = true;
      finishAttempt();
      ctx.renderer.domElement.removeEventListener('webglcontextlost', handleContextLost);
      clearTimeout(errorTimer);
    };
  }, [fileId, externalSourceId]);

  // The single-color material follows the setting (coral again when the setting is "file colors").
  useEffect(() => {
    const ctx = ctxRef.current;
    if (!ctx) return;
    ctx.material.color.set(viewerSingleColor(colorMode, customColor));
    ctx.invalidate();
  }, [colorMode, customColor]);

  useEffect(() => {
    const ctx = ctxRef.current;
    ctx?.currentObject?.traverse(child => {
      if (child instanceof THREE.Mesh) child.material = fileColors ? child.userData.fileMaterials : ctx.material;
    });
    ctx?.invalidate();
  }, [fileColors, status]);

  useLayoutEffect(() => {
    const ctx = ctxRef.current;
    if (status === 'ready' && ctx) {
      if (updateViewerProjection(ctx)) fitViewer(ctx);
      ctx.invalidate();
    }
  }, [compact, status, showRotationControls, t]);

  const fit = () => {
    const ctx = ctxRef.current;
    if (ctx?.currentObject) fitViewer(ctx);
  };

  useEffect(() => {
    const ctx = ctxRef.current;
    if (!ctx?.currentObject || status !== 'ready') return;
    ctx.currentObject.traverse(child => {
      if (child instanceof THREE.Mesh) child.visible = (selectedPlate === null || child.userData.plate === selectedPlate) && !hiddenPartsRef.current.has(child.userData.part);
    });
    fitViewer(ctx);
  }, [selectedPlate, status]);

  // Hiding a part keeps the camera where it is; only the picture changes.
  useEffect(() => {
    const ctx = ctxRef.current;
    if (!ctx?.currentObject || status !== 'ready') return;
    ctx.currentObject.traverse(child => {
      if (child instanceof THREE.Mesh) child.visible = (selectedPlate === null || child.userData.plate === selectedPlate) && !hiddenParts.has(child.userData.part);
    });
    ctx.invalidate();
  }, [hiddenParts]); // eslint-disable-line react-hooks/exhaustive-deps

  // Hover or focus in the parts list tints that part; every other mesh keeps its own material.
  useEffect(() => {
    const ctx = ctxRef.current;
    if (!ctx?.currentObject || status !== 'ready') return;
    if (highlightPart !== null && !highlightMaterial.current) {
      highlightMaterial.current = new THREE.MeshStandardMaterial({ color: '#e8590c', roughness: 0.55, metalness: 0.05, flatShading: true });
    }
    ctx.currentObject.traverse(child => {
      if (!(child instanceof THREE.Mesh)) return;
      child.material = child.userData.part === highlightPart && highlightMaterial.current ? highlightMaterial.current
        : fileColors ? child.userData.fileMaterials : ctx.material;
    });
    ctx.invalidate();
  }, [highlightPart, status, fileColors]);
  useEffect(() => () => { highlightMaterial.current?.dispose(); highlightMaterial.current = null; }, []);

  restoreLook.current = () => {
    const ctx = ctxRef.current;
    if (!ctx) return;
    ctx.material.color.set(viewerSingleColor(colorMode, customColor));
    ctx.currentObject?.traverse(child => {
      if (!(child instanceof THREE.Mesh)) return;
      child.material = child.userData.part === highlightPart && highlightMaterial.current ? highlightMaterial.current
        : fileColors ? child.userData.fileMaterials : ctx.material;
    });
    ctx.invalidate();
  };

  const savePartsAs = (what: 'selected' | 'visible' | 'each') => {
    const visible = parts.map(part => part.index).filter(index => !hiddenParts.has(index));
    if (what === 'each') setPartsExport({ indices: visible, initial: 'eachPart' });
    else setPartsExport({ indices: what === 'selected' ? (selectedPart === null ? [] : [selectedPart]) : visible, initial: 'parts' });
  };

  // Slicer filaments are named by slot so equal materials stay apart in text.
  const colorName = (color: GeometryColor) => color.filament === undefined ? color.name
    : `${t('viewerFilamentSlot').replace('{n}', String(color.filament))}${color.name ? ` · ${color.name}` : ''}`;
  const legendVisible = palette.length > 0 && fileColors && (!compact || legendOpen);
  const simplifiedText = simplification?.sourceTriangles !== undefined
    ? t('viewerSimplified').replace('{0}', num(simplification.triangles)).replace('{1}', num(simplification.sourceTriangles)) : '';
  // A small preview keeps only the icon and counts; the full sentence would cover the model.
  const simplifiedNote = simplification?.sourceTriangles !== undefined && (compact
    ? <p className="flex items-center gap-1 text-caption text-[var(--ink-3)]" title={simplifiedText} aria-label={simplifiedText}>
      <Icon name="info" size={14} className="shrink-0" />{num(simplification.triangles)} / {num(simplification.sourceTriangles)}</p>
    : <p className="text-caption text-[var(--ink-3)]">{simplifiedText}</p>);
  // Spelled out as text: an uncolored model alone would not tell anyone that colors are missing.
  const unresolvedNote = <p role="note" className="flex items-start gap-1.5 text-caption text-[var(--ink-2)]">
    <Icon name="info" size={14} className="shrink-0 mt-px" />{t('viewerColorsUnresolved')}</p>;

  const visibleLegend = legend.filter(entry => selectedPlate === null || entry.plate === selectedPlate)
    .filter((entry, index, entries) => entries.findIndex(e => e.colorIndex === entry.colorIndex && e.objectName === entry.objectName) === index);

  // OrbitControls pauses autoRotate itself while dragging and resumes afterwards.
  useEffect(() => {
    if (ctxRef.current) {
      ctxRef.current.controls.autoRotate = autoRotating;
      ctxRef.current.invalidate();
    }
  }, [autoRotating]);

  // Rotates the camera by 15 degrees around the vertical axis. Via THREE.Spherical
  // because rotateLeft/rotateRight are private in OrbitControls.
  const rotateStep = (direction: 1 | -1) => {
    const ctx = ctxRef.current;
    if (!ctx) return;
    const offset = ctx.camera.position.clone().sub(ctx.controls.target);
    const spherical = new THREE.Spherical().setFromVector3(offset);
    spherical.theta += direction * (Math.PI / 12);
    const newOffset = new THREE.Vector3().setFromSpherical(spherical);
    ctx.camera.position.copy(ctx.controls.target).add(newOffset);
    ctx.camera.lookAt(ctx.controls.target);
    ctx.controls.update();
    ctx.invalidate();
  };

  return (
    // A surface that grows ("flex-1 ...") fills a box of given height together with the plate bar below it.
    <div className={`w-full flex flex-col ${surfaceClassName === 'h-full' ? 'h-full' : surfaceClassName.startsWith('flex-1') ? 'h-full min-h-0' : ''}`}>
    <div data-viewer-surface data-compact={compact} className={`relative w-full shrink-0 ${surfaceClassName}`}>
      <div ref={containerRef} className="absolute inset-0" style={{ visibility: status === 'error' ? 'hidden' : undefined }} />
      {status === 'loading' && (
        <div className="absolute inset-0 grid place-items-center pointer-events-none">
          <div role="status" className="flex flex-col items-center gap-2 text-body text-[var(--ink-2)]">
            <span className="viewer-spinner" aria-hidden="true" />{t('viewerLoading')}
          </div>
        </div>
      )}
      {status === 'error' && <ViewerErrorCard key={fileId} error={error} noWebGL={noWebGL} compact={compact}
        model={model} onOpenInSlicer={onOpenInSlicer} onRemoveFromCatalog={onRemoveFromCatalog} inTrash={inTrash} />}
      {showRotationControls && status === 'ready' && <>
        <button className={`viewer-pill absolute top-3 left-3 ${compact ? 'viewer-icon' : ''}`} aria-label={t('viewerReset')} title={t('viewerReset')}
          onClick={() => { setAutoRotating(false); fit(); }}>{compact ? <Icon name="reset-view" size={16} /> : t('viewerReset')}</button>
        {palette.length > 0 && settingColors && <>
          <div role="group" aria-label={t('viewerColorsLegend')} className={`viewer-toggle absolute right-3 top-14 ${compact ? 'viewer-toggle-compact' : ''}`}>
            <button aria-pressed={fileColors} onClick={() => setFileColors(true)}>{t('viewerFileColors')}</button>
            <button aria-pressed={!fileColors} onClick={() => setFileColors(false)}>{t('viewerSingleColor')}</button>
          </div>
          {fileColors && compact && <button className="viewer-pill viewer-icon absolute bottom-12 left-3" aria-label={t('viewerLegend')} title={t('viewerLegend')}
            aria-expanded={legendOpen} onClick={() => setLegendOpen(open => !open)}><Icon name="info" size={14} /></button>}
          {legendVisible && <div className={`viewer-legend absolute left-3 ${compact ? 'bottom-20' : 'bottom-14'}`}>
            <div className="ui-label text-[var(--ink-3)]">{t('viewerColorsLegend')}</div>
            {visibleLegend.map(entry => <div className="flex items-center gap-2" key={`${entry.colorIndex}:${entry.objectName}`}>
              <span className="w-3.5 h-3.5 rounded-full border border-[var(--line-strong)] shrink-0" style={{ background: palette[entry.colorIndex].color }} />
              <span>{colorName(palette[entry.colorIndex])}</span><small className="text-caption text-[var(--ink-3)]">{entry.objectName && displayName(entry.objectName)}</small>
            </div>)}
            {paintSimplified && <p className="text-caption text-[var(--ink-3)]">{t('viewerPaintSimplified')}</p>}
            {simplifiedNote}
            {colorsUnresolved && unresolvedNote}
          </div>}
        </>}
        {!legendVisible && (simplifiedNote || (colorsUnresolved && settingColors)) &&
          <div className={`viewer-legend absolute left-3 ${compact ? 'bottom-20' : 'bottom-14'}`}>
            {simplifiedNote}
            {colorsUnresolved && settingColors && unresolvedNote}
          </div>}
      </>}
      {showRotationControls && status === 'ready' && parts.length > 1 && <StepPartsPanel parts={parts} hidden={hiddenParts} selected={selectedPart}
        onToggle={index => setHiddenParts(current => { const next = new Set(current); if (!next.delete(index)) next.add(index); return next; })}
        onSelect={index => setSelectedPart(current => current === index ? null : index)}
        onShowAll={() => setHiddenParts(new Set())} onHighlight={setHighlightPart}
        onSave={savePartsAs} />}
      {showRotationControls && status === 'ready' && (
        <div ref={controlsBarRef} className={`absolute bottom-3 left-1/2 -translate-x-1/2 flex items-center gap-1.5 bg-[var(--panel-2)] border border-[var(--line)] rounded-full p-1 shadow-[var(--shadow)] ${compact ? 'viewer-controls-compact' : ''}`}>
          <button className="viewer-pill" onClick={fit}>{t('viewerFit')}</button>
          <button
            onClick={() => rotateStep(-1)}
            title={t('rotateLeftAria')}
            className="w-7 h-7 grid place-items-center rounded-full cursor-pointer text-[var(--ink-2)] hover:bg-[var(--line)] hover:text-[var(--ink)]"
          >
            <svg viewBox="0 0 24 24" className="w-3.5 h-3.5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M15 18l-6-6 6-6" />
            </svg>
          </button>
          <div className="w-px h-4 bg-[var(--line-strong)]" />
          <button
            onClick={() => setAutoRotating((prev) => !prev)}
            title={autoRotating ? t('pauseRotationAria') : t('playRotationAria')}
            className={`w-7 h-7 grid place-items-center rounded-full cursor-pointer ${
              autoRotating
                ? 'bg-[var(--accent)] text-[var(--accent-ink)]'
                : 'text-[var(--ink-2)] hover:bg-[var(--line)] hover:text-[var(--ink)]'
            }`}
          >
            {autoRotating ? (
              <svg viewBox="0 0 24 24" className="w-3.5 h-3.5" fill="currentColor">
                <rect x="6" y="5" width="4" height="14" />
                <rect x="14" y="5" width="4" height="14" />
              </svg>
            ) : (
              <svg viewBox="0 0 24 24" className="w-3.5 h-3.5" fill="currentColor">
                <path d="M8 5v14l11-7z" />
              </svg>
            )}
          </button>
          <div className="w-px h-4 bg-[var(--line-strong)]" />
          <button
            onClick={() => rotateStep(1)}
            title={t('rotateRightAria')}
            className="w-7 h-7 grid place-items-center rounded-full cursor-pointer text-[var(--ink-2)] hover:bg-[var(--line)] hover:text-[var(--ink)]"
          >
            <svg viewBox="0 0 24 24" className="w-3.5 h-3.5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M9 18l6-6-6-6" />
            </svg>
          </button>
        </div>
      )}
    </div>
    {partsExport && model && <StlExportDialog key={`parts-${fileId}`} model={{ id: fileId, name: model.name, fileType: 'step' }} parts={partsExport} onClose={() => setPartsExport(null)} />}
    {status === 'ready' && <PlateSelector plates={plates} selected={selectedPlate} onSelect={setSelectedPlate} />}
    </div>
  );
}
