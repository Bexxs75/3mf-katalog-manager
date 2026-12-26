import { useId, type ReactNode, type RefObject } from 'react';
import { colorNameKey } from '../../lib/colorNames';
import { FILAMENT_PALETTE } from '../../lib/filamentColors';
import { useFormatCount, useT } from '../../i18n/LanguageContext';
import type { SavedParts, SplitPart, SplitOutput } from '../../lib/api/splitter';
import { catalogActionButton } from '../CatalogActionDialog';
import { partLabel, resultPlaneIndex } from '../../lib/splitPlanes';
import { useNumberFormat } from './useFormat';
import type { TextKey } from './useSplitOperation';
import { PART_DENSITY } from './ColorSplitPanel';
import type { KeepParts } from './PlaneCutPanel';
import { SavedPartsList } from './SavedPartsList';

/** Parts ticked after a cut: all, or only the ones on side A / B of the first plane or the combined bounded cut. */
export function initialSelection(parts: SplitPart[], keep: KeepParts, bounded = false): Set<number> {
  const wanted = keep === 'a' ? 1 : keep === 'b' ? -1 : 0;
  return new Set(parts.filter(p => !wanted || p.sides[resultPlaneIndex(p.sides, bounded)] === wanted).map(p => p.index));
}

const dims = (part: SplitPart) => [0, 1, 2].map(k => Math.round(part.bboxMax[k] - part.bboxMin[k])).join(' × ');

interface Props {
  bounded?: boolean;
  onHighlight?: (index: number | null) => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
  result: SplitOutput;
  chosen: Set<number>;
  onChosen: (next: Set<number>) => void;
  saving: 'catalog' | 'export' | null;
  saved: SavedParts | null;
  error: ReactNode;
  /** After saving to the catalog: show the new models there. */
  onShowInCatalog?: (fileIds: string[]) => void;
  /** Open catalog files together in the slicer; without it (web) the slicer section is left out. */
  onOpenInSlicer?: (fileIds: string[]) => void;
}

/** The result of a cut; it takes the place of the tool tabs until the user goes back. */
export function SplitResultPanel({ bounded = false, headingRef, result, chosen, onHighlight, onChosen, saving, saved, error, onShowInCatalog, onOpenInSlicer }: Props) {
  const t = useT();
  const count = useFormatCount();
  const num = useNumberFormat();
  const id = useId();
  const fileOutput = 'files' in result;
  const total = fileOutput ? result.files.length : result.parts.length;
  // Parts on the same side of a cut share one file: the title and the names hint must not sound like a file per part.
  const fileCount = fileOutput ? total : new Set(result.parts.map(part => part.file ?? part.index)).size;
  const shared = fileCount < total;
  const toggle = (index: number, on: boolean) => {
    const next = new Set(chosen);
    if (on) next.add(index); else next.delete(index);
    onChosen(next);
  };
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-3">
      <h3 ref={headingRef} id={`${id}-title`} tabIndex={-1} className="m-0 text-body font-semibold">
        {shared ? count(t('splitResultTitleFiles'), fileCount).replace('{parts}', num(total)) : count(t('splitResultTitle'), total)}
      </h3>
      {fileOutput && result.ribs && <p role="note" className="text-small">{t('splitRibsResult').replace('{placed}', num(result.ribs.placed)).replace('{without}', num(result.ribs.islandsWithout))}</p>}
      {fileOutput && result.connections && <div role="note" className="text-small">
        <p>{t('splitConnectionResult').replace('{peg}', num(result.connections.filter(c => c.kind === 'peg').length))
          .replace('{rebate}', num(result.connections.filter(c => c.kind === 'rebate').length))
          .replace('{none}', num(result.connections.filter(c => c.kind === 'none').length))}</p>
        <ul>{result.connections.filter(c => c.kind === 'none').map(c => {
          const reasons: Record<string, TextKey> = {
            rib_no_wall: 'splitRibNoWall', rib_hit_angle: 'splitRibHitAngle', rib_normal_deviation: 'splitRibNormalDeviation',
            rib_wall_too_thin: 'splitRibWallTooThin', rib_near_edge: 'splitRibNearEdge', rib_conflict: 'splitRibConflict', rib_count_zero: 'splitConnectionDisabled',
            too_thin: 'splitRebateTooThin', no_access_a: 'splitRebateNoAccessA', no_access_b: 'splitRebateNoAccessB',
            rebate_conflict: 'splitRebateConflict', disabled: 'splitConnectionDisabled',
            too_small: 'splitPegTooSmall', no_floor: 'splitPegNoFloor', base_too_thin: 'splitPegBaseTooThin',
            edge_distance: 'splitPegEdgeDistance', not_flat: 'splitPegNotFlat', hole_collision: 'splitPegHoleCollision',
            resource_limit: 'splitPegResourceLimit', geometry_failed: 'splitPegGeometryFailed', rebate_skipped: 'splitWarnRebateSkipped',
          };
          return <li key={`${c.objectId}-${c.color}-${c.island}`}>
            {t('splitPegIsland').replace('{object}', String(c.objectId)).replace('{color}', String(c.color)).replace('{island}', String(c.island + 1))}: {t(c.reason === 'no_access' ? c.accessCheck === 'a' ? 'splitRebateNoAccessA' : 'splitRebateNoAccessB' : reasons[c.reason ?? ''] ?? 'splitPegGeometryFailed')}
          </li>;
        })}</ul>
      </div>}
      {fileOutput && !result.connections && result.pegs && <p role="note" className="text-small">{t('splitPegsResult').replace('{placed}', num(result.pegs.placed)).replace('{without}', num(result.pegs.islandsWithout))}</p>}
      {fileOutput && !result.connections && !!result.pegs?.diagnostics?.length && <ul className="text-small">
        {result.pegs.diagnostics.map(d => {
          const reasons: Record<string, TextKey> = {
            too_small: 'splitPegTooSmall', edge_distance: 'splitPegEdgeDistance',
            not_flat: 'splitPegNotFlat', base_too_thin: 'splitPegBaseTooThin',
            hole_collision: 'splitPegHoleCollision', no_floor: 'splitPegNoFloor',
            resource_limit: 'splitPegResourceLimit', geometry_failed: 'splitPegGeometryFailed',
          };
          return <li key={`${d.objectId}-${d.color}-${d.island}`}>
            {t('splitPegIsland').replace('{object}', String(d.objectId)).replace('{color}', String(d.color)).replace('{island}', String(d.island + 1))}: {t(reasons[d.reason] ?? 'splitPegGeometryFailed')}
            {d.baseThicknessMm != null && <> · {t('splitPegThickness').replace('{value}', num(d.baseThicknessMm, 2))}</>}
            {d.normalDeviationDeg != null && <> · {t('splitPegDeviation').replace('{value}', num(d.normalDeviationDeg, 1))}</>}
          </li>;
        })}
      </ul>}
      {fileOutput && result.withConnectors && <p className="text-small font-semibold">{t('splitWithConnectors')}</p>}
      {fileOutput && !!result.notes?.length && <div role="note" className="text-small space-y-1"><p className="m-0 font-semibold">{t('splitColorWarnings')}</p>
        <ul className="m-0 pl-4 space-y-1">{result.notes.map(key => <li key={key}>{t(key as TextKey)}</li>)}</ul></div>}
      {fileOutput && !!result.paintDifferences?.length && <div role="note" className="text-small space-y-1">
        <p className="m-0 font-semibold">{t('splitPaintDiffers')}</p>
        <ul className="m-0 pl-4 space-y-1">{result.paintDifferences.map(diff => {
          const colorKey = colorNameKey(diff.color);
          const name = diff.name || (colorKey ? t(colorKey) : diff.color);
          return <li key={diff.filament}>
            <span aria-hidden="true" className="inline-block w-3 h-3 mr-1 rounded-sm border border-[var(--line-strong)]" style={{ backgroundColor: diff.color }} />
            {t('splitPaintDifferenceArea').replace('{color}', `${t('splitFilament').replace('{0}', String(diff.filament))} · ${name}`)
              .replace('{difference}', num(Math.abs(diff.previewMm2 - diff.appliedMm2), 1))
              .replace('{preview}', num(diff.previewMm2, 1)).replace('{applied}', num(diff.appliedMm2, 1))}
          </li>;
        })}</ul>
      </div>}
      {!fileOutput && !result.exact && <p role="note" className="m-0 px-3 py-2 rounded-[3px] border border-[var(--crit)] text-small">{t('splitResultNotExact')}</p>}
      {chosen.size < total && <p role="status" className="m-0 text-caption text-[var(--ink-2)]">{t('splitResultChosen').replace('{0}', num(chosen.size)).replace('{1}', num(total))}</p>}
      <p className="m-0 text-caption text-[var(--ink-2)]">{t('splitResultHint')} {t(fileOutput && result.labels ? 'splitResultNamesColorHint' : shared ? 'splitResultNamesSharedHint' : 'splitResultNamesHint')}</p>
      <ul className="m-0 p-0 list-none space-y-1">
        {fileOutput ? result.files.map((file, index) => { const look = result.partColors?.[file]; const detail = result.partDetails?.[file]; const label = result.labels?.[file];
          // Thin spots of the base are the model's own details; only a colour part that came out thin is flagged.
          const thin = detail?.role === 'color' && detail.minThicknessMm != null && result.minWallMm != null && detail.minThicknessMm < result.minWallMm - 0.01;
          return <li key={index} onMouseEnter={() => onHighlight?.(index)} onMouseLeave={e => { if (!e.currentTarget.contains(document.activeElement)) onHighlight?.(null); }} onFocus={() => onHighlight?.(index)} onBlur={() => onHighlight?.(null)}>
          <label className="flex items-start gap-2 px-2 py-1.5 rounded-[3px] border border-[var(--line)] text-small">
            <input type="checkbox" className="mt-0.5" checked={chosen.has(index)} onChange={e => toggle(index, e.target.checked)} />
            <span aria-hidden="true" className="w-3 h-3 mt-1 shrink-0 border border-[var(--line-strong)]" style={{ background: look?.color || FILAMENT_PALETTE[(index * 5 + 4) % FILAMENT_PALETTE.length] }} />
            <span className="min-w-0 flex-1 break-words"><span className="font-semibold">{label ?? t('splitSimplePart').replace('{0}', String(index + 1))}</span>{label ? `${detail?.role === 'base' ? ` · ${t('splitPartBase')}` : ''}${look?.name ? ` · ${look.name}` : ''}` : look && ` · ${t('splitFilament').replace('{0}', String(look.filament))}${look.name ? ` · ${look.name}` : ''}`}
              {detail && <span className="block text-caption tabular-nums text-[var(--ink-2)]">
                {t('splitPartWeight').replace('{0}', num(detail.volumeMm3 / 1000 * PART_DENSITY, detail.volumeMm3 < 8000 ? 2 : 1))} · {t('splitPartSolids').replace('{0}', String(detail.solids))}
                {detail.minThicknessMm != null && <> · <span className={thin ? 'font-semibold text-[var(--crit)]' : undefined}>{t('splitPartThinnest').replace('{0}', num(detail.minThicknessMm, 1))}{thin && ` (${t('splitPartThinWarn').replace('{0}', num(result.minWallMm!, 1))})`}</span></>}
              </span>}
              {thin && !!detail?.bodies?.length && <span className="block text-caption text-[var(--ink-2)]">
                {t('splitPartThinBodies').replace('{0}', detail.bodies.filter(body => body.minThicknessMm < result.minWallMm! - 0.01)
                  .map(body => `${body.name} ${num(body.minThicknessMm, 1)} mm (${t(body.model ? 'splitPartThinModel' : 'splitPartThinCut')})`).join('; '))}
              </span>}
              {result.fileInfo?.find(info => info.file === file) && <span className="block text-caption tabular-nums text-[var(--ink-2)]">
              {result.fileInfo.find(info => info.file === file)!.sizeMm.map(n => Math.round(n * 10) / 10).join(' × ')} mm · {t('splitTriangles').replace('{0}', num(result.fileInfo.find(info => info.file === file)!.triangles))}
            </span>}</span>
          </label>
        </li>; }) : result.parts.map(part => (
          <li key={part.index} onMouseEnter={() => onHighlight?.(part.index)} onMouseLeave={e => { if (!e.currentTarget.contains(document.activeElement)) onHighlight?.(null); }} onFocus={() => onHighlight?.(part.index)} onBlur={() => onHighlight?.(null)}>
            <label className="flex items-start gap-2 px-2 py-1.5 rounded-[3px] border border-[var(--line)] text-small">
              <input type="checkbox" className="mt-0.5" checked={chosen.has(part.index)} onChange={e => toggle(part.index, e.target.checked)} />
              <span aria-hidden="true" className="w-3 h-3 mt-1 shrink-0 border border-[var(--line-strong)]" style={{ background: FILAMENT_PALETTE[(part.index * 5 + 4) % FILAMENT_PALETTE.length] }} />
              <span className="min-w-0 flex-1">
                <span className="font-semibold">{t('splitPartName').replace('{0}', String(part.index + 1)).replace('{1}', partLabel(part.sides, bounded))}</span>
                <span className="block text-caption text-[var(--ink-2)] tabular-nums">
                  {dims(part)} mm · {t('splitPartVolume').replace('{0}', num(part.volumeMm3 / 1000, 1))} · {t('splitTriangles').replace('{0}', num(part.triangles))}
                </span>
                <span className={`block text-caption ${part.watertight ? 'text-[var(--ink-2)]' : 'text-[var(--crit)]'}`}>
                  {t(part.watertight ? 'splitPartClosed' : 'splitPartOpen')}
                </span>
              </span>
            </label>
          </li>
        ))}
      </ul>
      <div aria-live="polite" className="text-small">
        {saving && <p role="status" className="m-0">{t(saving === 'catalog' ? 'splitSavingCatalog' : 'splitSavingExport')}</p>}
        {saved && !saving && (
          <p role="status" className="m-0">
            {saved.fileIds.length
              ? count(t(saved.bundleId ? 'splitSavedCatalogBundle' : 'splitSavedCatalog'), saved.fileIds.length)
              : t('splitSavedExport').replace('{0}', String(saved.fileNames.length)).replace('{1}', saved.folder)}
          </p>
        )}
        {saved && !saving && saved.fileIds.length > 0 && onShowInCatalog && <button type="button" className={`mt-2 ${catalogActionButton}`} onClick={() => onShowInCatalog(saved.fileIds)}>{t('splitShowInCatalog')}</button>}
        {error && !saving && <p role="alert" className="m-0 text-[var(--crit)]">{error}</p>}
      </div>
      {onOpenInSlicer && (saved?.fileIds.length
        ? <SavedPartsList parts={saved.fileIds.map((fileId, index) => ({ id: fileId, label: saved.fileNames.length === saved.fileIds.length ? saved.fileNames[index] : t('splitSimplePart').replace('{0}', String(index + 1)) }))}
          onOpen={onOpenInSlicer} />
        // Not in the catalog yet (or only exported to a folder): nothing to open. Saving stays the user's own step.
        : <div className="space-y-1">
          <button type="button" disabled aria-describedby={`${id}-needs-save`} className={catalogActionButton}>{t('splitOpenAllInSlicer')}</button>
          <p id={`${id}-needs-save`} className="m-0 text-caption text-[var(--ink-2)]">{t('splitOpenNeedsSave')}</p>
        </div>)}
    </section>
  );
}
