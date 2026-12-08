import { describe, expect, it } from 'vitest';
import { filterAndSortModels, sectionSelectionState, sectionToggleIds, selectAllIds, selectQueuedModels } from './catalogFilters';
import { makeModelFile, makeFolder } from '../test/factories';

describe('filterAndSortModels', () => {
  it('filters by folder including descendants', () => {
    const folders = [makeFolder({ id: 'a', parentId: null }), makeFolder({ id: 'b', parentId: 'a' })];
    const models = [
      makeModelFile({ id: '1', folderId: 'a' }),
      makeModelFile({ id: '2', folderId: 'b' }),
      makeModelFile({ id: '3', folderId: 'unrelated' }),
    ];
    const result = filterAndSortModels(models, folders, {
      activeFolderId: 'a', activeTag: null, query: '', sort: 'name',
    });
    expect(result.map((m) => m.id)).toEqual(['1', '2']);
  });

  it('filters by tag', () => {
    const models = [makeModelFile({ id: '1', tags: ['red'] }), makeModelFile({ id: '2', tags: [] })];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: 'red', query: '', sort: 'name',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('filters by case-insensitive query', () => {
    const models = [makeModelFile({ id: '1', name: 'Benchy' }), makeModelFile({ id: '2', name: 'Vase' })];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: 'BENCH', sort: 'name',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('query also matches a tag, not just the name', () => {
    const models = [
      makeModelFile({ id: '1', name: 'Adapter', tags: ['bambu', 'mount'] }),
      makeModelFile({ id: '2', name: 'Vase', tags: ['decor'] }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: 'bambu', sort: 'name',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('query also matches the creator', () => {
    const models = [
      makeModelFile({ id: '1', name: 'Adapter', creator: 'CarlFromUp' }),
      makeModelFile({ id: '2', name: 'Vase', creator: null }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: 'carlfromup', sort: 'name',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('query also matches the file path', () => {
    const models = [
      makeModelFile({ id: '1', name: 'Adapter', path: '/mnt/Daten2/3D Druck Sammelordner/adapter.3mf' }),
      makeModelFile({ id: '2', name: 'Vase', path: '/mnt/Daten2/vase.3mf' }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: 'sammelordner', sort: 'name',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('query matches the translated label of an auto tag', () => {
    const models = [
      makeModelFile({ id: '1', name: 'Board', tags: ['mehrteilig'] }),
      makeModelFile({ id: '2', name: 'Vase', tags: ['decor'] }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: 'multipart', sort: 'name', language: 'en',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('query still matches the canonical auto tag name', () => {
    const models = [makeModelFile({ id: '1', name: 'Board', tags: ['mehrteilig'] })];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: 'mehrteilig', sort: 'name', language: 'en',
    });
    expect(result.map((m) => m.id)).toEqual(['1']);
  });

  it('sorts by size ascending', () => {
    const models = [
      makeModelFile({ id: '1', fileSizeBytes: 500 }),
      makeModelFile({ id: '2', fileSizeBytes: 100 }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: '', sort: 'size', sortDirection: 'asc',
    });
    expect(result.map((m) => m.id)).toEqual(['2', '1']);
  });

  it('sorts by date descending (most recent first)', () => {
    const models = [
      makeModelFile({ id: '1', importedAt: '2026-01-01' }),
      makeModelFile({ id: '2', importedAt: '2026-06-01' }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: '', sort: 'imported',
    });
    expect(result.map((m) => m.id)).toEqual(['2', '1']);
  });

  it('applies a tool view before the other filters and keeps its order', () => {
    const now = new Date('2026-09-24T12:00:00.000Z');
    const models = [
      makeModelFile({ id: 'a', name: 'A', lastViewedAt: '2026-09-20T00:00:00.000Z', tags: ['deko'] }),
      makeModelFile({ id: 'b', name: 'B', lastViewedAt: '2026-09-23T00:00:00.000Z', tags: ['deko'] }),
      makeModelFile({ id: 'c', name: 'C', lastViewedAt: null, tags: ['deko'] }),
      makeModelFile({ id: 'd', name: 'D', lastViewedAt: '2026-09-24T00:00:00.000Z', tags: [] }),
    ];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: 'deko', query: '', sort: 'name',
      toolView: 'recent', now,
    });
    expect(result.map((m) => m.id)).toEqual(['b', 'a']);
  });

  it('sorts normally when no tool view is active', () => {
    const models = [makeModelFile({ id: '2', name: 'Zebra' }), makeModelFile({ id: '1', name: 'Adler' })];
    const result = filterAndSortModels(models, [], {
      activeFolderId: 'all', activeTag: null, query: '', sort: 'name', toolView: null,
    });
    expect(result.map((m) => m.id)).toEqual(['1', '2']);
  });
});

describe('selectQueuedModels', () => {
  it('returns only queued models, ordered by position', () => {
    const models = [
      makeModelFile({ id: '1', queuePosition: 2 }),
      makeModelFile({ id: '2', queuePosition: null }),
      makeModelFile({ id: '3', queuePosition: 1 }),
    ];
    const result = selectQueuedModels(models);
    expect(result.map((m) => m.id)).toEqual(['3', '1']);
  });
});

describe('sort directions', () => {
  const criteria = { activeFolderId: 'all', activeTag: null, query: '' };
  it.each(['name', 'imported', 'modified', 'size', 'vol', 'viewed'] as const)('sorts %s both ways', sort => {
    const models = [
      makeModelFile({ id: 'high', name: 'Z', importedAt: '2026-02-01', fileModifiedAt: '2026-02-01', lastViewedAt: '2026-02-01', fileSizeBytes: 20, volumeCm3: 20 }),
      makeModelFile({ id: 'low', name: 'A', importedAt: '2026-01-01', fileModifiedAt: '2026-01-01', lastViewedAt: '2026-01-01', fileSizeBytes: 10, volumeCm3: 10 }),
    ];
    expect(filterAndSortModels(models, [], { ...criteria, sort, sortDirection: 'asc' }).map(m => m.id)).toEqual(['low', 'high']);
    expect(filterAndSortModels(models, [], { ...criteria, sort, sortDirection: 'desc' }).map(m => m.id)).toEqual(['high', 'low']);
    expect(models.map(m => m.id)).toEqual(['high', 'low']);
  });
  it.each(['modified', 'viewed', 'vol'] as const)('keeps missing %s last and ties alphabetical both ways', sort => {
    const models = [
      makeModelFile({ id: 'missingZ', name: 'Z' }),
      makeModelFile({ id: 'knownZ', name: 'Z', fileModifiedAt: '2026-01-01', lastViewedAt: '2026-01-01', volumeCm3: 0 }),
      makeModelFile({ id: 'missingA', name: 'A' }),
      makeModelFile({ id: 'knownA', name: 'A', fileModifiedAt: '2026-01-01', lastViewedAt: '2026-01-01', volumeCm3: 0 }),
    ];
    for (const sortDirection of ['asc', 'desc'] as const) {
      expect(filterAndSortModels(models, [], { ...criteria, sort, sortDirection }).map(m => m.id)).toEqual(['knownA', 'knownZ', 'missingA', 'missingZ']);
    }
  });
  it.each(['imported', 'size'] as const)('breaks %s ties by name both ways', sort => {
    const models = [makeModelFile({ name: 'Z' }), makeModelFile({ name: 'A' })];
    for (const sortDirection of ['asc', 'desc'] as const) {
      expect(filterAndSortModels(models, [], { ...criteria, sort, sortDirection }).map(m => m.name)).toEqual(['A', 'Z']);
    }
  });
});

it('sorts modified dates independently of import dates', () => {
  const models = [
    makeModelFile({ id: 'old', importedAt: '2026-02-01', fileModifiedAt: '2026-01-01' }),
    makeModelFile({ id: 'new', importedAt: '2026-01-01', fileModifiedAt: '2026-02-01' }),
  ];
  expect(filterAndSortModels(models, [], { activeFolderId: 'all', activeTag: null, query: '', sort: 'modified', sortDirection: 'desc' }).map(m => m.id)).toEqual(['new', 'old']);
});

it.each(['asc', 'desc'] as const)('ignores the selected sort and %s direction in tool views', sortDirection => {
  const models = [
    makeModelFile({ id: 'old', name: 'A', volumeCm3: 20, lastViewedAt: '2026-01-01' }),
    makeModelFile({ id: 'new', name: 'Z', volumeCm3: 10, lastViewedAt: '2026-02-01' }),
  ];
  expect(filterAndSortModels(models, [], { activeFolderId: 'all', activeTag: null, query: '', sort: 'vol', sortDirection, toolView: 'recent' }).map(m => m.id)).toEqual(['new', 'old']);
});

it('combines usage with folder, tag and search without searching license text', () => {
  const models = [
    makeModelFile({ id: '1', name: 'Vase', folderId: 'a', tags: ['red'], license: 'cc-by' }),
    makeModelFile({ id: '2', name: 'Vase', folderId: 'a', tags: ['red'], license: 'personal' }),
    makeModelFile({ id: '3', name: 'Vase', folderId: 'a', tags: ['red'], license: 'custom agreement' }),
    makeModelFile({ id: '4', name: 'Vase', folderId: 'b', tags: ['red'], license: 'cc-by' }),
    makeModelFile({ id: '5', name: 'Vase', folderId: 'a', tags: [], license: 'cc-by' }),
    makeModelFile({ id: '6', name: 'Other', folderId: 'a', tags: ['red'], license: 'cc-by' }),
  ];
  const criteria = { activeFolderId: 'a', activeTag: 'red', query: 'Vase', sort: 'name' as const };
  for (const [usage, expected] of [['commercial', '1'], ['private', '2'], ['unknown', '3']] as const) {
    expect(filterAndSortModels(models, [], { ...criteria, usage }).map(m => m.id)).toEqual([expected]);
  }
  expect(filterAndSortModels(models, [], { ...criteria, query: 'custom agreement' })).toEqual([]);
  expect(filterAndSortModels(models, [], { ...criteria, usage: null }).map(m => m.id)).toEqual(['1', '2', '3']);
});

describe('print status filtering and sorting', () => {
  const models = [
    makeModelFile({ id: 'pz', name: 'Zebra', printStatus: 'printed', tags: ['red'], license: 'personal' }),
    makeModelFile({ id: 'uz', name: 'Zebra', printStatus: 'not_printed', tags: ['red'], license: 'personal' }),
    makeModelFile({ id: 'pa', name: 'Alpha', printStatus: 'printed', tags: [], license: null }),
    makeModelFile({ id: 'ua', name: 'Alpha', printStatus: 'not_printed', tags: ['red'], license: null }),
  ];
  const criteria = { activeFolderId: 'all', activeTag: null, query: '', sort: 'name' as const };
  it.each([null, 'printed', 'not_printed'] as const)('filters %s', printStatus => {
    const result = filterAndSortModels(models, [], { ...criteria, printStatus });
    expect(result.map(m => m.id).sort()).toEqual(models.filter(m => !printStatus || m.printStatus === printStatus).map(m => m.id).sort());
  });
  it('combines print status, tag and usage', () => {
    expect(filterAndSortModels(models, [], { ...criteria, printStatus: 'not_printed', activeTag: 'red', usage: 'private' }).map(m => m.id)).toEqual(['uz']);
  });
  it.each(['asc', 'desc'] as const)('sorts %s with names ascending within both groups', sortDirection => {
    expect(filterAndSortModels(models, [], { ...criteria, sort: 'printStatus', sortDirection }).map(m => m.id))
      .toEqual(sortDirection === 'asc' ? ['ua', 'uz', 'pa', 'pz'] : ['pa', 'pz', 'ua', 'uz']);
  });
  it('defaults to not printed first', () => {
    expect(filterAndSortModels(models, [], { ...criteria, sort: 'printStatus' }).map(m => m.id)).toEqual(['ua', 'uz', 'pa', 'pz']);
  });
});

it('combines print status with folder, search and a tool view while retaining tool order', () => {
  const models = [
    makeModelFile({ id: 'a', name: 'Cube A', folderId: 'f', printStatus: 'not_printed', lastViewedAt: '2026-01-01' }),
    makeModelFile({ id: 'b', name: 'Cube B', folderId: 'f', printStatus: 'not_printed', lastViewedAt: '2026-01-02' }),
    makeModelFile({ id: 'p', name: 'Cube P', folderId: 'f', printStatus: 'printed', lastViewedAt: '2026-01-03' }),
    makeModelFile({ id: 'folder', name: 'Cube', folderId: 'other', lastViewedAt: '2026-01-04' }),
    makeModelFile({ id: 'search', name: 'Sphere', folderId: 'f', lastViewedAt: '2026-01-04' }),
  ];
  expect(filterAndSortModels(models, [makeFolder({ id: 'f' })], {
    activeFolderId: 'f', activeTag: null, query: 'Cube', printStatus: 'not_printed', sort: 'printStatus', toolView: 'recent',
  }).map(m => m.id)).toEqual(['b', 'a']);
});

describe('print bed filtering', () => {
  const models = [
    makeModelFile({ id: 'small', name: 'Small', dimensionsMm: [50, 50, 50] }),
    makeModelFile({ id: 'wide', name: 'Wide', dimensionsMm: [300, 50, 50] }),
    makeModelFile({ id: 'unknown', name: 'Unknown', dimensionsMm: null }),
    makeModelFile({ id: 'zero', name: 'Zero', dimensionsMm: [0, 0, 0] }),
  ];
  const criteria = { activeFolderId: 'all', activeTag: null, query: '', sort: 'name' as const };

  it('hides models that certainly do not fit but keeps those without known size', () => {
    const result = filterAndSortModels(models, [], { ...criteria, fitBed: [256, 256, 256] });
    expect(result.map(m => m.id)).toEqual(['small', 'unknown', 'zero']);
  });

  it('shows everything without a chosen printer', () => {
    expect(filterAndSortModels(models, [], { ...criteria, fitBed: null })).toHaveLength(4);
    expect(filterAndSortModels(models, [], criteria)).toHaveLength(4);
  });
});

describe('file type filtering', () => {
  const models = [
    makeModelFile({ id: 'm', name: 'Model', path: '/c/m.3mf' }),
    makeModelFile({ id: 'g', name: 'Output', path: '/c/o.gcode' }),
    makeModelFile({ id: 'b', name: 'Binary', path: '/c/b.bgcode', fileType: 'gcode' }),
    makeModelFile({ id: 's', name: 'Solid', path: '/c/s.stl' }),
    makeModelFile({ id: 'r', name: 'Layers', path: '/c/l.ctb', fileType: 'resin' }),
  ];
  const criteria = { activeFolderId: 'all', activeTag: null, query: '', sort: 'name' as const };
  const ids = (fileKind?: 'all' | 'model' | 'gcode' | 'resin') => filterAndSortModels(models, [], { ...criteria, fileKind }).map(m => m.id);

  it('shows everything by default and for "all"', () => {
    expect(ids()).toEqual(['b', 'r', 'm', 'g', 's']);
    expect(ids('all')).toEqual(['b', 'r', 'm', 'g', 's']);
  });
  it('keeps only models, or only G-code of both formats', () => {
    expect(ids('model')).toEqual(['m', 's']);
    expect(ids('gcode')).toEqual(['b', 'g']);
    expect(ids('resin')).toEqual(['r']);
  });
  it('combines with the search', () => {
    expect(filterAndSortModels(models, [], { ...criteria, fileKind: 'gcode', query: 'bin' }).map(m => m.id)).toEqual(['b']);
  });
});

describe('filterAndSortModels with bundle names', () => {
  const models = [
    makeModelFile({ id: '1', name: 'Left half.stl' }),
    makeModelFile({ id: '2', name: 'Right half.stl' }),
    makeModelFile({ id: '3', name: 'Other.stl' }),
  ];
  const criteria = { activeFolderId: 'all', activeTag: null, sort: 'name' as const };

  it('lets the files of a bundle whose name matches pass the search', () => {
    const result = filterAndSortModels(models, [], { ...criteria, query: 'vase', bundleMatchIds: new Set(['1', '2']) });
    expect(result.map(m => m.id)).toEqual(['1', '2']);
  });

  it('finds nothing by a bundle name when no bundle matches', () => {
    expect(filterAndSortModels(models, [], { ...criteria, query: 'vase' })).toEqual([]);
  });

  it('keeps matching by the file name next to the bundle name', () => {
    const result = filterAndSortModels(models, [], { ...criteria, query: 'other', bundleMatchIds: new Set(['1']) });
    expect(result.map(m => m.id)).toEqual(['1', '3']);
  });
});

it('keeps fitting and legacy multi-plate entries but excludes a known oversized plate', () => {
  const multi = makeModelFile({ id: 'multi', name: 'Multi', plateCount: 3, dimensionsMm: [384.5, 445.2, 162], plateDimensions: [
    { number: 1, name: 'lithophane', dimensionsMm: [144, 108, 2.5] },
    { number: 2, name: 'photo frame', dimensionsMm: [28.5, 126, 162] },
    { number: 3, name: 'light guide plate', dimensionsMm: [108, 150, 1.4] },
  ] });
  const old = { ...multi, id: 'old', name: 'Old', plateDimensions: null };
  const large = { ...multi, id: 'large', plateDimensions: [{ number: 1, name: null, dimensionsMm: [300, 300, 20] as [number, number, number] }] };
  expect(filterAndSortModels([multi, old, large], [], {
    activeFolderId: 'all', activeTag: null, query: '', sort: 'name', fitBed: [256, 256, 256],
  }).map(m => m.id)).toEqual(['multi', 'old']);
});

describe('selectAllIds (Strg+A / "Alle auswählen")', () => {
  const folders = [makeFolder({ id: 'a', parentId: null }), makeFolder({ id: 'b', parentId: 'a' })];
  const models = [
    makeModelFile({ id: '1', folderId: 'a' }),
    makeModelFile({ id: '2', folderId: 'b' }),
    makeModelFile({ id: '3', folderId: 'other' }),
  ];
  const none = { activeTag: null, query: '', collectionActive: false, toolViewActive: false };

  it('in an active folder selects only the models directly in it, not those of subfolders', () => {
    const shown = filterAndSortModels(models, folders, { activeFolderId: 'a', activeTag: null, query: '', sort: 'name' });
    expect(shown.map((m) => m.id)).toEqual(['1', '2']);
    expect(selectAllIds(shown, { ...none, activeFolderId: 'a' })).toEqual(['1']);
  });

  it('in "all" selects everything shown', () => {
    expect(selectAllIds(models, { ...none, activeFolderId: 'all' })).toEqual(['1', '2', '3']);
  });

  it('with a tag, search, collection or tool view selects everything shown', () => {
    for (const scope of [{ activeTag: 'red' }, { query: 'x' }, { collectionActive: true }, { toolViewActive: true }]) {
      expect(selectAllIds(models, { ...none, activeFolderId: 'a', ...scope })).toEqual(['1', '2', '3']);
    }
  });
});

describe('folder section selection', () => {
  const ids = ['1', '2', '3'];
  it('reports none, some and all', () => {
    expect(sectionSelectionState(ids, new Set())).toBe('none');
    expect(sectionSelectionState(ids, new Set(['2', 'x']))).toBe('some');
    expect(sectionSelectionState(ids, new Set(ids))).toBe('all');
    expect(sectionSelectionState([], new Set(['x']))).toBe('none');
  });
  it('flips the unmarked ones, or all of them when the section is full, and never a foreign id', () => {
    expect(sectionToggleIds(ids, new Set())).toEqual(['1', '2', '3']);
    expect(sectionToggleIds(ids, new Set(['2', 'x']))).toEqual(['1', '3']);
    expect(sectionToggleIds(ids, new Set([...ids, 'x']))).toEqual(['1', '2', '3']);
    expect(sectionToggleIds([], new Set())).toEqual([]);
  });
});

describe('creator filter', () => {
  const models = [
    makeModelFile({ id: 'a', name: 'a', creator: 'Jane Doe', printStatus: 'printed' }),
    makeModelFile({ id: 'b', name: 'b', creator: 'jane  doe', printStatus: 'not_printed' }),
    makeModelFile({ id: 'c', name: 'c', creator: 'Max' }),
    makeModelFile({ id: 'd', name: 'd', creator: null }),
  ];
  const base = { activeFolderId: 'all', activeTag: null, query: '', sort: 'name' as const };

  it('merges spellings that differ in case or blanks and leaves out models without a creator', () => {
    expect(filterAndSortModels(models, [], { ...base, creator: 'jane doe' }).map(m => m.id)).toEqual(['a', 'b']);
    expect(filterAndSortModels(models, [], { ...base, creator: null }).map(m => m.id)).toEqual(['a', 'b', 'c', 'd']);
  });

  it('combines with the other filters and the text search', () => {
    expect(filterAndSortModels(models, [], { ...base, creator: 'jane doe', printStatus: 'printed' }).map(m => m.id)).toEqual(['a']);
    expect(filterAndSortModels(models, [], { ...base, creator: 'jane doe', query: 'B' }).map(m => m.id)).toEqual(['b']);
    expect(filterAndSortModels(models, [], { ...base, query: 'max' }).map(m => m.id)).toEqual(['c']);
  });
});

describe('filterAndSortModels without subfolders', () => {
  const folders = [
    makeFolder({ id: 'root', parentId: null }), makeFolder({ id: 'a', parentId: 'root' }),
    makeFolder({ id: 'b', parentId: 'a' }), makeFolder({ id: 'c', parentId: 'b' }),
  ];
  const models = [
    makeModelFile({ id: 'r', folderId: 'root' }), makeModelFile({ id: 'a1', folderId: 'a' }),
    makeModelFile({ id: 'a2', folderId: 'a' }), makeModelFile({ id: 'b1', folderId: 'b' }), makeModelFile({ id: 'c1', folderId: 'c' }),
  ];
  const ids = (folder: string, includeSubfolders?: boolean) => filterAndSortModels(models, folders, {
    activeFolderId: folder, includeSubfolders, activeTag: null, query: '', sort: 'name', sortDirection: 'asc',
  }).map(m => m.id).sort();

  it('keeps the whole subtree when on or when not stated', () => {
    expect(ids('a')).toEqual(['a1', 'a2', 'b1', 'c1']);
    expect(ids('a', true)).toEqual(['a1', 'a2', 'b1', 'c1']);
  });
  it('shows only the models directly in the folder when off, at any depth', () => {
    expect(ids('a', false)).toEqual(['a1', 'a2']);
    expect(ids('b', false)).toEqual(['b1']);
    expect(ids('c', false)).toEqual(['c1']);
  });
  it('treats the catalog root folder like any other folder', () => {
    expect(ids('root', false)).toEqual(['r']);
    expect(ids('root', true)).toEqual(['a1', 'a2', 'b1', 'c1', 'r']);
  });
  it('has no effect on "All models"', () => {
    expect(ids('all', false)).toEqual(['a1', 'a2', 'b1', 'c1', 'r']);
  });
  it('still applies the other filters', () => {
    const result = filterAndSortModels(models, folders, { activeFolderId: 'a', includeSubfolders: false, activeTag: null, query: 'zzz', sort: 'name' });
    expect(result).toEqual([]);
  });
  it('keeps "select all" consistent with the shown models', () => {
    const shown = filterAndSortModels(models, folders, { activeFolderId: 'a', includeSubfolders: false, activeTag: null, query: '', sort: 'name' });
    expect(selectAllIds(shown, { activeFolderId: 'a', activeTag: null, query: '', collectionActive: false, toolViewActive: false }).sort()).toEqual(['a1', 'a2']);
  });
});
