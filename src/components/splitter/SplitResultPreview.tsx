import { useEffect, useMemo, useState, type MutableRefObject } from 'react';
import { useT } from '../../i18n/LanguageContext';
import { getSplitGeometry, SPLIT_VIEW_TRIANGLES, type SplitOutput } from '../../lib/api/splitter';
import { decodeModelGeometry, type GeometryColor, type ParsedMesh } from '../../lib/parseModelGeometry';
import { toAppError, type AppError } from '../../lib/errors';
import { boundsOf, centerOf, normalize, resultPlaneIndex, type CutPlane, type Vec3 } from '../../lib/splitPlanes';
import { catalogActionButton } from '../CatalogActionDialog';
import { SplitErrorText } from './useSplitOperation';
import { SplitPreview } from './SplitPreview';
import type { PreviewCapture } from './previewCapture';
import { besidePlates } from '../../lib/fitPlanView';
import type { ConnectorMarker } from '../../lib/connectorPlan';

export function SplitResultPreview({ result, planes, spread, highlighted, markers, only, onOnly, painted = false, captureRef }: {
  result: SplitOutput; planes: CutPlane[]; spread: number; highlighted: number | null; markers?: ConnectorMarker[];
  only?: 'a' | 'b' | null; onOnly?: (only: 'a' | 'b' | null) => void;
  /** A painted model (one file): shown with its paint colours instead of one colour per part. */
  painted?: boolean;
  captureRef?: MutableRefObject<PreviewCapture | null>;
}) {
  const t = useT();
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<{ result: SplitOutput; parts: ParsedMesh[][]; simplified: boolean; palette: GeometryColor[] } | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [done, setDone] = useState(0);
  const count = 'files' in result ? result.files.length : result.parts.length;
  useEffect(() => {
    let current = true;
    setState(null); setError(null); setDone(0);
    const files = 'files' in result ? result.files : result.parts.map(part => part.file);
    // All parts together share the view's triangles; a larger part comes simplified.
    const budget = Math.floor(SPLIT_VIEW_TRIANGLES / Math.max(1, files.length));
    Promise.all(files.map(async file => {
      if (!file) throw { message: 'splitResultGeometryMissing', expected: true };
      const { meshes, simplified, palette } = decodeModelGeometry(await getSplitGeometry(result.sessionId, file, budget));
      if (!boundsOf(meshes.map(mesh => mesh.position))) throw { message: 'splitResultGeometryMissing', expected: true };
      if (current) setDone(n => n + 1);
      return { meshes, simplified, palette };
    })).then(loaded => { if (current) setState({ result, parts: loaded.map(part => part.meshes), simplified: loaded.some(part => part.simplified), palette: loaded[0]?.palette ?? [] }); }).catch(e => { if (current) setError(toAppError(e)); });
    return () => { current = false; };
  }, [result, attempt]);
  const geometry = useMemo(() => {
    if (!state || state.result !== result) return null;
    // Parts on several build plates: each plate beside the last, as they will be printed.
    const plateMap = 'files' in result ? result.plates : undefined;
    const fileNames = 'files' in result ? result.files : [];
    // Colour layers (partDetails, only the layer method sets them) are few files with independent plate
    // layouts, even when their plate numbers match. Patch/interlock parts also carry partColors but
    // are many (e.g. 95) and sit in place; moving each a plate width right would make them tiny (#63).
    const colourFiles = 'files' in result && !!result.partColors && !!result.partDetails;
    const laid = colourFiles
      ? besidePlates(state.parts, fileNames.map((_, index) => index))
      : plateMap ? besidePlates(state.parts, fileNames.map(file => plateMap[file] ?? 0)) : state.parts;
    const meshes = laid.flat();
    const box = boundsOf(meshes.map(mesh => mesh.position));
    if (!box) return null;
    const center = centerOf(box);
    const bounded = planes.every(p => p.region);
    let firstMesh = 0;
    const parts = laid.map((part, index) => {
      const partCenter = centerOf(boundsOf(part.map(mesh => mesh.position))!);
      let direction: Vec3;
      let side: number | undefined;
      if ('parts' in result && planes.length) {
        const { sides } = result.parts[index];
        const face = resultPlaneIndex(sides, bounded);
        side = sides[face];
        direction = [0, 0, 0];
        sides.forEach((sign, p) => {
          if (!bounded || sign === 1 || (side === -1 && p === 0)) planes[p]?.normal.forEach((value, k) => { direction[k] += sign * value / 2; });
        });
      } else {
        direction = normalize(partCenter.map((value, k) => value - center[k]) as Vec3);
        if (direction.every(value => value === 0)) direction = [Math.cos(index * 2 * Math.PI / count), Math.sin(index * 2 * Math.PI / count), 0];
      }
      // After a colour split every part shows its filament's colour.
      const color = 'files' in result ? result.partColors?.[result.files[index]]?.color : undefined;
      const item = { index: 'parts' in result ? result.parts[index].index : index, firstMesh, meshCount: part.length, direction, side, ...(color ? { color } : {}) };
      firstMesh += part.length;
      return item;
    });
    return { meshes, box, parts };
  }, [state, result, planes, count]);
  if (error) return <div role="alert" className="p-4 text-small text-[var(--crit)]"><SplitErrorText error={error} /><button className={`${catalogActionButton} block mt-2`} onClick={() => setAttempt(n => n + 1)}>{t('splitterRetry')}</button></div>;
  if (!geometry) return <div role="status" className="p-4 text-small"><p>{t('splitLoadingParts')} · {done}/{count}</p><progress aria-label={t('splitLoadingParts')} className="w-full" max={count || 1} value={done} /></div>;
  const showPaint = painted && count === 1 && !!state?.palette.length;
  const view = showPaint
    ? <SplitPreview meshes={geometry.meshes} box={geometry.box} planes={[]} selected={0} spread={0} showCaps={false} paint={{ palette: state!.palette, selected: null, hovered: null }} captureRef={captureRef} />
    : <SplitPreview meshes={geometry.meshes} box={geometry.box} planes={[]} selected={0} spread={spread} showCaps={false} resultParts={geometry.parts} highlighted={highlighted} markers={markers} only={only} onOnly={onOnly} captureRef={captureRef} />;
  if (!state?.simplified) return view;
  return <div className="relative w-full h-full">
    {view}
    <p role="note" className="absolute left-3 bottom-3 z-10 m-0 px-3 py-2 max-w-[calc(100%-24px)] rounded-[4px] border border-[var(--line)] bg-[var(--panel)] text-caption text-[var(--ink-2)] shadow-sm pointer-events-none">{t('splitResultPreviewSimplified')}</p>
  </div>;
}
