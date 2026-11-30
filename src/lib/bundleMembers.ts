import type { DisplayPreference } from '../hooks/useDisplayPreference';
import type { Bundle, ModelFile, ModelImages } from '../types';
import { memberTitle, panelMembers, type PanelMember } from './bundlePanel';
import { resolveDisplayImage } from './resolveDisplayImage';

/** What a member is in a bundle the splitter made: the model that was split, or one of its parts. */
export type MemberRole = 'original' | 'part';

export interface MemberFacts {
  member: PanelMember;
  role: MemberRole | null;
  /** Filament slot the splitter named the file after ("… – Farbe 3 (Rot)"). */
  filament: number | null;
  /** Colour name of that filament as the file name gives it. */
  colorName: string | null;
  /** Number of a numbered part ("…_Teil07", "… – Teil 7"). */
  partNumber: number | null;
  /** `#rrggbb` the member prints in, from its print data; empty when unknown. */
  colors: string[];
}

export interface DescribedMembers {
  /** Original first, then the parts by colour and number; the bundle order when nothing was split. */
  members: MemberFacts[];
  /** The bundle holds a split model: show "Original" and "Parts" apart. */
  grouped: boolean;
}

// The splitter writes the colour label in the language of the app at the time of the split
// (`splitColorLabel*` in the dictionaries), so every language's word is recognised.
const COLOR_LABEL = /(?:^|[\s_–-])(?:Farbe|Colou?r|Couleur)\s+(\d{1,3})(?:\s*\(([^()]{1,60})\))?\s*$/iu;
const PART_LABEL = /(?:^|[\s_–-])(?:Teil|Part|Pièce|Pieza)\s*0*(\d{1,4})\s*$/iu;

function stem(name: string): string {
  return name.replace(/\.[^./\\\s]{1,8}$/u, '').trim();
}

function suffix(text: string): { filament: number | null; colorName: string | null; partNumber: number | null } {
  const color = COLOR_LABEL.exec(text);
  if (color) return { filament: Number(color[1]), colorName: color[2]?.trim() || null, partNumber: null };
  const part = PART_LABEL.exec(text);
  return { filament: null, colorName: null, partNumber: part ? Number(part[1]) : null };
}

export function memberColors(model: ModelFile): string[] {
  return model.printFacts?.colors ?? model.printInfo?.filamentColors ?? [];
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/**
 * Roles, colours and order of the members. A parts bundle the splitter made holds the original
 * and files named `<original> – Farbe n (Name)` or `<original>_Teilnn`: the member without such a
 * suffix whose name begins the names of the parts is the original. Bundles made by hand keep
 * their order and get no roles.
 */
export function describeMembers(bundle: Bundle, members: PanelMember[]): DescribedMembers {
  const facts: MemberFacts[] = members.map(member => {
    const name = stem(member.model.name);
    const own = member.label?.trim() ? suffix(member.label) : suffix(name);
    return { member, role: null, ...own, colors: memberColors(member.model) };
  });
  if (bundle.kind !== 'parts') return { members: facts, grouped: false };
  const isPart = (fact: MemberFacts) => fact.filament !== null || fact.partNumber !== null;
  const parts = facts.filter(isPart);
  if (parts.length === 0) return { members: facts, grouped: false };
  const candidates = facts.filter(fact => !isPart(fact)).filter(fact => {
    const base = stem(fact.member.model.name);
    return base.length > 0 && parts.some(part => {
      const name = stem(part.member.model.name);
      return name.length > base.length && name.startsWith(base);
    });
  });
  const original = candidates.find(fact => fact.member.isTitle) ?? candidates[0];
  if (!original && parts.length < 2) return { members: facts, grouped: false };
  for (const fact of facts) {
    if (fact === original) fact.role = 'original';
    else if (isPart(fact) || original) fact.role = 'part';
  }
  const rank = (fact: MemberFacts) => (fact.role === 'original' ? 0 : fact.role === 'part' ? 1 : 2);
  const order = new Map(facts.map((fact, index) => [fact, index]));
  const sorted = [...facts].sort((a, b) =>
    rank(a) - rank(b)
    || (a.filament ?? Infinity) - (b.filament ?? Infinity)
    || (a.partNumber ?? Infinity) - (b.partNumber ?? Infinity)
    || collator.compare(memberTitle(a.member), memberTitle(b.member))
    || (order.get(a) ?? 0) - (order.get(b) ?? 0));
  return { members: sorted, grouped: true };
}

/**
 * The picture of a member. A part of a split model may still carry the cover of the whole model
 * (files split before the splitter dropped it): its own rendered view is preferred then.
 */
export function memberImage(fact: MemberFacts, preference: DisplayPreference, images: ModelImages | undefined): string | null {
  const source = images ?? fact.member.model;
  if (fact.role !== 'part') return resolveDisplayImage(fact.member.model, preference, images);
  return source.customImage ?? source.renderSnapshotImage ?? source.thumbnailImage;
}

/** Parts of split models: the background renderer draws their own view even when they carry a picture. */
export function splitPartIds(bundles: Bundle[], models: ModelFile[]): Set<string> {
  const ids = new Set<string>();
  const parts = bundles.filter(bundle => bundle.kind === 'parts');
  if (parts.length === 0) return ids;
  const wanted = new Set(parts.flatMap(bundle => bundle.members.map(member => member.fileId)));
  const members = models.filter(model => wanted.has(model.id));
  for (const bundle of parts) {
    for (const fact of describeMembers(bundle, panelMembers(bundle, members)).members) {
      if (fact.role === 'part') ids.add(fact.member.model.id);
    }
  }
  return ids;
}
