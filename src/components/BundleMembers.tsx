import { useId, useMemo, useState, type KeyboardEvent, type MouseEvent } from 'react';
import type { DisplayPreference } from '../hooks/useDisplayPreference';
import { useModelImages } from '../hooks/useModelImages';
import { formatDimensions, formatWeightG } from '../i18n/format';
import { useFormatCount, useLanguage, useT } from '../i18n/LanguageContext';
import type { PanelMember } from '../lib/bundlePanel';
import { memberTitle } from '../lib/bundlePanel';
import { describeMembers, memberImage, type MemberFacts } from '../lib/bundleMembers';
import { displayName } from '../lib/displayName';
import type { Bundle, ModelImages } from '../types';
import { useRuntimeEnvironment } from '../hooks/useRuntimeEnvironment';
import { CatalogSurfaceMenu, isContextMenuKey } from './CatalogSurfaceMenu';
import { Icon } from './Icon';

const HEADING = 'm-0 text-caption font-semibold uppercase tracking-[0.07em] text-[var(--ink-3)]';
const FOCUS = 'focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--accent)]';

interface Props {
  bundle: Bundle;
  members: PanelMember[];
  displayPreference: DisplayPreference;
  onOpenMember: (fileId: string) => void;
  /** The member whose page shows the list: marked, and not a link to itself. */
  currentId?: string;
  /** Parts shown before "Show all"; all when left out. */
  initialParts?: number;
  /** Id of the heading that names the list. */
  labelledBy: string;
  /** Room of a page instead of a side panel: larger cards. */
  wide?: boolean;
  /** Desktop: a right click on a member offers "Open in slicer" for that member. Left out: no menu. */
  onOpenInSlicer?: (fileIds: string[]) => void;
}

/** Short name of a member: its label, else what the splitter named it ("Colour 3 (Red)", "Part 7"), else the file name. */
export function useMemberName() {
  const t = useT();
  return (fact: MemberFacts): string => {
    if (fact.member.label?.trim()) return displayName(fact.member.label);
    if (fact.role !== 'part') return displayName(memberTitle(fact.member));
    if (fact.filament !== null) {
      return fact.colorName
        ? t('splitColorLabelNamed').replace('{0}', String(fact.filament)).replace('{1}', displayName(fact.colorName))
        : t('splitColorLabel').replace('{0}', String(fact.filament));
    }
    if (fact.partNumber !== null) return t('splitSimplePart').replace('{0}', String(fact.partNumber));
    return displayName(memberTitle(fact.member));
  };
}

/** Round swatches of the filament colours a member prints in. */
export function ColorChips({ colors, size = 12 }: { colors: string[]; size?: number }) {
  if (colors.length === 0) return null;
  return (
    <span aria-hidden="true" className="inline-flex flex-none -space-x-1 align-middle">
      {colors.slice(0, 4).map(color => (
        <span key={color} className="rounded-full border border-[var(--line-strong)]" style={{ width: size, height: size, background: color }} />
      ))}
    </span>
  );
}

function Picture({ fact, displayPreference, images, className }: { fact: MemberFacts; displayPreference: DisplayPreference; images: ModelImages | undefined; className: string }) {
  const source = memberImage(fact, displayPreference, images);
  return (
    <span aria-hidden="true" className={`relative block flex-none overflow-hidden rounded-[6px] border border-[var(--line)] bg-[var(--plate)] ${className}`}>
      {source
        ? <img draggable={false} src={source} alt="" className="absolute inset-0 w-full h-full object-contain" />
        : <span className="absolute inset-0 grid place-items-center"><span className="w-5 h-5 border border-dashed border-[var(--line-strong)] rotate-45" /></span>}
    </span>
  );
}

/**
 * The members of a bundle as small picture cards. A split model shows its original apart from
 * the parts, the parts in colour order with colour chip, weight and number of bodies.
 */
export function BundleMembers({ bundle, members, displayPreference, onOpenMember, currentId, initialParts, labelledBy, wide = false, onOpenInSlicer }: Props) {
  const t = useT();
  const { container } = useRuntimeEnvironment();
  const [menu, setMenu] = useState<{ x: number; y: number; fileId: string } | null>(null);
  const slicerMenu = !container && onOpenInSlicer !== undefined;
  const { language } = useLanguage();
  const formatCount = useFormatCount();
  const name = useMemberName();
  const id = useId();
  const [showAll, setShowAll] = useState(false);
  const described = useMemo(() => describeMembers(bundle, members), [bundle, members]);
  const images = useModelImages(useMemo(() => members.map(member => member.model.id), [members]));

  const originals = described.grouped ? described.members.filter(fact => fact.role === 'original') : [];
  const parts = described.grouped ? described.members.filter(fact => fact.role !== 'original') : described.members;
  const limit = initialParts !== undefined && !showAll && parts.length > initialParts + 1 ? initialParts : parts.length;
  const shown = parts.slice(0, limit);

  const facts = (fact: MemberFacts) => {
    const model = fact.member.model;
    const weight = model.estimatedWeightG === null ? null
      : `${model.weightSource === 'slicer' ? '' : '≈ '}${formatWeightG(model.estimatedWeightG, language)}`;
    const bodies = model.objectCount !== null && model.objectCount > 1 ? formatCount(t('bundleMemberBodies'), model.objectCount) : null;
    return [weight, bodies].filter((value): value is string => value !== null);
  };
  const label = (fact: MemberFacts) => {
    const model = fact.member.model;
    return [name(fact), fact.role === 'original' ? t('bundleGroupOriginal') : null, ...facts(fact),
      model.dimensionsMm ? formatDimensions(model.dimensionsMm, language) : null,
      model.printStatus === 'printed' ? t('printStatusPrinted') : t('printStatusNotPrinted')]
      .filter(Boolean).join(', ');
  };
  const current = (fact: MemberFacts) => fact.member.model.id === currentId;
  const buttonProps = (fact: MemberFacts) => ({
    type: 'button' as const,
    'data-open-member': fact.member.model.id,
    'aria-label': current(fact) ? label(fact) : t('bundleSectionOpen').replace('{name}', label(fact)),
    title: displayName(fact.member.model.name),
    ...(current(fact) ? { 'aria-current': 'true' as const, disabled: true } : {}),
    onClick: () => { if (!current(fact)) onOpenMember(fact.member.model.id); },
    ...(slicerMenu ? {
      onContextMenu: (event: MouseEvent) => { event.preventDefault(); setMenu({ x: event.clientX, y: event.clientY, fileId: fact.member.model.id }); },
      onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => {
        if (!isContextMenuKey(event)) return;
        event.preventDefault();
        const box = event.currentTarget.getBoundingClientRect();
        setMenu({ x: box.left, y: box.bottom, fileId: fact.member.model.id });
      },
    } : {}),
  });
  const printed = (fact: MemberFacts) => fact.member.model.printStatus === 'printed' &&
    <span className="inline-flex items-center gap-0.5 text-caption font-semibold text-[var(--good)]"><Icon name="check" size={11} />{t('printStatusPrinted')}</span>;

  return (
    <div className="flex flex-col gap-3" data-bundle-members>
      {originals.length > 0 && (
        <section aria-labelledby={`${id}-original`}>
          <h4 id={`${id}-original`} className={HEADING}>{t('bundleGroupOriginal')}</h4>
          <ul className="list-none m-0 mt-1.5 p-0" aria-labelledby={`${id}-original`}>
            {originals.map(fact => (
              <li key={fact.member.model.id}>
                <button {...buttonProps(fact)}
                  className={`w-full flex items-center gap-3 p-1.5 rounded-[8px] border text-left bg-[var(--panel)] enabled:cursor-pointer enabled:hover:border-[var(--accent)] ${current(fact) ? 'border-[var(--accent)] bg-[var(--accent-soft)]' : 'border-[var(--line)]'} ${FOCUS}`}>
                  <Picture fact={fact} displayPreference={displayPreference} images={images.get(fact.member.model.id)} className="w-16 h-16" />
                  <span className="flex-1 min-w-0">
                    <span className="block text-small font-semibold break-words">{name(fact)}</span>
                    <span className="flex flex-wrap items-center gap-x-1.5 mt-0.5 text-caption text-[var(--ink-3)]">
                      <ColorChips colors={fact.colors} />
                      {facts(fact).join(' · ')}
                      {printed(fact)}
                    </span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      <section aria-labelledby={described.grouped ? `${id}-parts` : labelledBy}>
        {described.grouped && <h4 id={`${id}-parts`} className={HEADING}>{t('bundleGroupParts').replace('{count}', String(parts.length))}</h4>}
        <ul className={`list-none m-0 mt-1.5 p-0 grid gap-2 ${wide ? 'grid-cols-[repeat(auto-fill,minmax(132px,1fr))]' : 'grid-cols-[repeat(auto-fill,minmax(84px,1fr))]'}`} aria-labelledby={described.grouped ? `${id}-parts` : labelledBy}>
          {shown.map(fact => (
            <li key={fact.member.model.id} className="min-w-0">
              <button {...buttonProps(fact)}
                className={`w-full h-full flex flex-col gap-1 p-1 rounded-[8px] border text-left bg-[var(--panel)] enabled:cursor-pointer enabled:hover:border-[var(--accent)] ${current(fact) ? 'border-[var(--accent)] bg-[var(--accent-soft)]' : 'border-[var(--line)]'} ${FOCUS}`}>
                <Picture fact={fact} displayPreference={displayPreference} images={images.get(fact.member.model.id)} className="w-full aspect-square" />
                <span className="flex items-start gap-1 px-0.5 min-w-0">
                  <ColorChips colors={fact.colors} />
                  <span className="min-w-0 text-caption font-semibold leading-tight break-words">{name(fact)}</span>
                </span>
                {!described.grouped && fact.member.isTitle && <span className="self-start mx-0.5 text-caption font-semibold px-1.5 rounded-full border border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]">{t('bundleDlgTitleBadge')}</span>}
                <span className="px-0.5 text-caption leading-tight text-[var(--ink-3)] tabular-nums break-words">{facts(fact).join(' · ')}</span>
                {printed(fact) && <span className="px-0.5">{printed(fact)}</span>}
              </button>
            </li>
          ))}
        </ul>
        {limit < parts.length || showAll ? (
          <button type="button" aria-expanded={showAll} onClick={() => setShowAll(value => !value)}
            className={`mt-2 h-7 px-2.5 rounded-[5px] border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink-2)] text-small font-semibold cursor-pointer hover:border-[var(--accent)] hover:text-[var(--accent)] ${FOCUS}`}>
            {showAll ? t('bundleShowFewer') : t('bundleShowAll').replace('{count}', String(parts.length))}
          </button>
        ) : null}
      </section>
      {menu && onOpenInSlicer && <CatalogSurfaceMenu x={menu.x} y={menu.y} label={t('bundleMemberMenu')} onClose={() => setMenu(null)}
        entries={[{ label: t('viewerOpenSlicer'), action: () => onOpenInSlicer([menu.fileId]) }]} />}
    </div>
  );
}
