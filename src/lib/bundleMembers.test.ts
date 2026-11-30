import { describe, expect, it } from 'vitest';
import { describeMembers, memberImage, splitPartIds } from './bundleMembers';
import { panelMembers } from './bundlePanel';
import { snapshotQueue } from './snapshotQueue';
import { makeModelFile } from '../test/factories';
import type { Bundle, BundleKind, ModelFile } from '../types';

function bundleOf(models: ModelFile[], kind: BundleKind = 'parts', labels: (string | null)[] = []): Bundle {
  return {
    id: 'b1', name: 'Dorf', kind, createdAt: '2026-11-30T00:00:00Z',
    members: models.map((model, index) => ({ fileId: model.id, position: index, label: labels[index] ?? null, inTrash: false })),
  };
}

const colour = (id: string, name: string, colors: string[] = []) =>
  makeModelFile({ id, name, fileType: '3mf', printFacts: { plateCount: 0, colors } });

describe('describeMembers', () => {
  it('puts the original first and the colour parts in filament order, with their colours', () => {
    const models = [
      colour('o', 'Weihnachtsdorf Lichterhäuser.3mf', ['#ffffff']),
      colour('r', 'Weihnachtsdorf Lichterhäuser-geteilt – Farbe 3 (Rot).3mf', ['#c0392b']),
      colour('w', 'Weihnachtsdorf Lichterhäuser-geteilt – Farbe 1 (Weiß).3mf', ['#ffffff']),
    ];
    const bundle = bundleOf(models);
    const { members, grouped } = describeMembers(bundle, panelMembers(bundle, models));
    expect(grouped).toBe(true);
    expect(members.map(fact => [fact.member.model.id, fact.role, fact.filament, fact.colorName])).toEqual([
      ['o', 'original', null, null],
      ['w', 'part', 1, 'Weiß'],
      ['r', 'part', 3, 'Rot'],
    ]);
    expect(members[2].colors).toEqual(['#c0392b']);
  });

  it('knows numbered parts in every language and sorts them by number, not as text', () => {
    const models = [
      colour('o', 'Haus-bemalt.3mf'),
      colour('p10', 'Haus-bemalt-geteilt_Teil10.3mf'),
      colour('p2', 'Haus-bemalt-geteilt_Teil02.3mf'),
      colour('e', 'Haus – Part 1.stl'),
    ];
    const bundle = bundleOf(models);
    const { members } = describeMembers(bundle, panelMembers(bundle, models));
    expect(members.map(fact => [fact.member.model.id, fact.partNumber])).toEqual([['o', null], ['e', 1], ['p2', 2], ['p10', 10]]);
  });

  it('leaves bundles made by hand and variants in their order, without roles', () => {
    const models = [colour('a', 'Lid.3mf'), colour('b', 'Box.3mf')];
    for (const kind of ['parts', 'variants'] as const) {
      const bundle = bundleOf(models, kind);
      const { members, grouped } = describeMembers(bundle, panelMembers(bundle, models));
      expect(grouped).toBe(false);
      expect(members.map(fact => [fact.member.model.id, fact.role])).toEqual([['a', null], ['b', null]]);
    }
  });

  it('reads the colour from a label the user gave the member', () => {
    const models = [colour('o', 'Vase.3mf'), colour('a', 'Vase_Teil01.3mf'), colour('b', 'Vase_Teil02.3mf')];
    const bundle = bundleOf(models, 'parts', [null, 'Colour 2 (Blue)', null]);
    const { members } = describeMembers(bundle, panelMembers(bundle, models));
    expect(members.map(fact => [fact.member.model.id, fact.filament, fact.partNumber])).toEqual([['o', null, null], ['a', 2, null], ['b', null, 2]]);
  });
});

describe('pictures of split parts', () => {
  const models = [
    makeModelFile({ id: 'o', name: 'Haus.3mf', thumbnailImage: 'cover' }),
    makeModelFile({ id: 'p', name: 'Haus – Farbe 2 (Rot).3mf', thumbnailImage: 'cover', renderSnapshotImage: null }),
  ];
  const bundle = bundleOf(models);

  it('shows the part in its own rendered view instead of the inherited cover', () => {
    const [original, part] = describeMembers(bundle, panelMembers(bundle, models)).members;
    const images = { id: 'p', thumbnailImage: 'cover', renderSnapshotImage: 'own view', customImage: null };
    expect(memberImage(part, 'thumbnail', images)).toBe('own view');
    expect(memberImage(original, 'thumbnail', undefined)).toBe('cover');
    // An uploaded picture still wins.
    expect(memberImage(part, 'thumbnail', { ...images, customImage: 'upload' })).toBe('upload');
  });

  it('queues the parts for the background renderer although they carry a picture', () => {
    const parts = splitPartIds([bundle], models);
    expect([...parts]).toEqual(['p']);
    const withImage = models.map(model => ({ ...model, hasThumbnail: true }));
    expect(snapshotQueue(withImage, ['o', 'p'], 'thumbnail', false)).toEqual([]);
    expect(snapshotQueue(withImage, ['o', 'p'], 'thumbnail', false, parts)).toEqual(['p']);
  });
});
