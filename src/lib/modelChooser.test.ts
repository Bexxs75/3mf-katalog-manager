import { describe, expect, it } from 'vitest';
import { makeModelFile } from '../test/factories';
import type { Folder } from '../types';
import {
  ALL_MODELS, DEFAULT_CHOOSER_PREFS, NO_FOLDER, countByFolder, defaultExpanded, filterModels, folderPath, isSplitPart,
  parseChooserPrefs, shortenMiddle, sortModels, startFolder, treeRows, type ChooserPrefs,
} from './modelChooser';

const folder = (id: string, name: string, parentId: string | null = null): Folder => ({ id, name, path: `/${name}`, parentId, count: 99 });
const folders = [folder('r', 'Katalog'), folder('a', 'Haushalt', 'r'), folder('b', 'Bad', 'a'), folder('c', 'Leer', 'r')];
const model = (id: string, name: string, folderId: string, extra = {}) => makeModelFile({ id, name, path: `/${name}`, folderId, fileType: name.split('.').pop(), ...extra });
const models = [model('1', 'Seife.3mf', 'b'), model('2', 'Box.stl', 'a'), model('3', 'Lose.stl', ''), model('4', 'Verwaist.stl', 'gone')];
const names = (list: { name: string }[]) => list.map(m => m.name);

describe('countByFolder', () => {
  it('counts the given models of a folder and everything below it, not the folder\'s own number', () => {
    const counts = countByFolder(models, folders);
    expect([...['r', 'a', 'b', 'c'].map(id => counts.get(id) ?? 0)]).toEqual([2, 2, 1, 0]);
    expect(counts.get(ALL_MODELS)).toBe(4);
  });
  it('puts models without a folder, or with one the catalog no longer has, under "no folder"', () => {
    expect(countByFolder(models, folders).get(NO_FOLDER)).toBe(2);
  });
  it('ends on a damaged parent chain that runs in a circle', () => {
    const circle = [folder('x', 'X', 'y'), folder('y', 'Y', 'x')];
    expect(countByFolder([model('1', 'A.stl', 'x')], circle).get('y')).toBe(1);
  });
});

describe('treeRows', () => {
  it('lists only what is open, with depth and parent', () => {
    expect(treeRows(folders, new Set(['r'])).map(r => [r.folder.id, r.depth, r.expandable, r.open])).toEqual([['r', 0, true, true], ['a', 1, true, false], ['c', 1, false, false]]);
    expect(treeRows(folders, new Set(['r', 'a'])).map(r => r.folder.id)).toEqual(['r', 'a', 'b', 'c']);
  });
  it('shows folders whose parent is missing at the top instead of losing them', () => {
    expect(treeRows([folder('b', 'Bad', 'gone')], new Set()).map(r => r.folder.id)).toEqual(['b']);
  });
  it('opens the roots and the way to the chosen folder by default', () => {
    expect([...defaultExpanded(folders, null, 'b')].sort()).toEqual(['a', 'r']);
    expect([...defaultExpanded(folders, [], 'r')]).toEqual([]);
  });
});

describe('filterModels', () => {
  const at = (folderId: string, options: { subfolders?: boolean; query?: string } = {}) => names(filterModels(models, folders, { folder: folderId, subfolders: true, query: '', ...options }));
  it('shows a folder with or without its subfolders', () => {
    expect(at('a')).toEqual(['Seife.3mf', 'Box.stl']);
    expect(at('a', { subfolders: false })).toEqual(['Box.stl']);
    expect(at(NO_FOLDER)).toEqual(['Lose.stl', 'Verwaist.stl']);
    expect(at(ALL_MODELS)).toHaveLength(4);
  });
  it('searches the whole catalog whatever folder is chosen', () => {
    expect(at('b', { query: '  BOX ' })).toEqual(['Box.stl']);
  });
});

describe('isSplitPart', () => {
  it.each(['Vase-geteilt_Teil01.3mf', 'Vase-split_Teil12.stl', 'Vase-dividido-2_Teil001.3mf', 'Vase-découpé_Teil03.3mf',
    'Dorf-geteilt – Farbe 3 (Rot).3mf', 'Dorf-split – Colour 1 (White).3mf', 'Dorf-dividido – Color 2.3mf', 'Dorf-découpé – Couleur 4 (Bleu).3mf'])('recognises %s', name => {
    expect(isSplitPart(name)).toBe(true);
  });
  it.each(['Regal_Teil01.stl', 'Kleiderhaken Teil 2.stl', 'banana-split.stl', 'Vase-geteilt.3mf', 'Vase – Farbe 3 (Rot).3mf'])('leaves %s alone', name => {
    expect(isSplitPart(name)).toBe(false);
  });
});

describe('sortModels', () => {
  const sort = (list: ReturnType<typeof model>[], key: ChooserPrefs['sort'] = 'name', ascending = true, partsLast = false) => names(sortModels(list, key, ascending, partsLast, 'de'));
  it('sorts names without their ending and by number', () => {
    expect(sort([model('1', 'x-geteilt_Teil01.3mf', ''), model('2', 'x.3mf', ''), model('3', 'Box 10.stl', ''), model('4', 'Box 2.stl', '')]))
      .toEqual(['Box 2.stl', 'Box 10.stl', 'x.3mf', 'x-geteilt_Teil01.3mf']);
  });
  it('puts parts of a split last in both directions when asked', () => {
    const list = [model('1', 'a-geteilt_Teil01.3mf', ''), model('2', 'b.3mf', ''), model('3', 'c.3mf', '')];
    expect(sort(list, 'name', true, true)).toEqual(['b.3mf', 'c.3mf', 'a-geteilt_Teil01.3mf']);
    expect(sort(list, 'name', false, true)).toEqual(['c.3mf', 'b.3mf', 'a-geteilt_Teil01.3mf']);
  });
  it('keeps unknown values at the end in both directions', () => {
    const list = [model('1', 'a.stl', '', { volumeCm3: null }), model('2', 'b.stl', '', { volumeCm3: 5 }), model('3', 'c.stl', '', { volumeCm3: 2 })];
    expect(sort(list, 'vol')).toEqual(['c.stl', 'b.stl', 'a.stl']);
    expect(sort(list, 'vol', false)).toEqual(['b.stl', 'c.stl', 'a.stl']);
  });
});

describe('startFolder', () => {
  it('returns to the remembered folder when it shows the current model or none is open', () => {
    expect(startFolder({ ...DEFAULT_CHOOSER_PREFS, folder: 'a' }, folders, models[0])).toBe('a');
    expect(startFolder({ ...DEFAULT_CHOOSER_PREFS, folder: 'a' }, folders, undefined)).toBe('a');
  });
  it('goes to the folder of the current model when the remembered one does not show it', () => {
    expect(startFolder({ ...DEFAULT_CHOOSER_PREFS, folder: 'c' }, folders, models[0])).toBe('b');
    expect(startFolder({ ...DEFAULT_CHOOSER_PREFS, folder: 'c' }, folders, models[2])).toBe(NO_FOLDER);
  });
  it('falls back to all models when the remembered folder is gone', () => {
    expect(startFolder({ ...DEFAULT_CHOOSER_PREFS, folder: 'gone' }, folders, undefined)).toBe(ALL_MODELS);
  });
});

describe('small helpers', () => {
  it('names the way to a folder without the catalog folder when others follow', () => {
    expect(folderPath('b', folders)).toBe('Katalog / Haushalt / Bad');
    expect(folderPath('', folders)).toBeNull();
  });
  it('shortens in the middle so the end stays readable', () => {
    const short = shortenMiddle('Wandhalterung_für_Akkuschrauber_vier_Schrauben.3mf', 30);
    expect(short).toHaveLength(30);
    expect(short).toMatch(/^Wand.*….*Schrauben\.3mf$/);
    expect(shortenMiddle('kurz.stl', 30)).toBe('kurz.stl');
  });
  it('does not cut a character made of two code units in half', () => {
    expect(shortenMiddle('😀'.repeat(20), 9)).toBe('😀'.repeat(3) + '…' + '😀'.repeat(5));
  });
  it('takes damaged preferences apart field by field', () => {
    expect(parseChooserPrefs(null)).toEqual(DEFAULT_CHOOSER_PREFS);
    expect(parseChooserPrefs({ sort: 'size', ascending: false, treeWidth: 9999, listWidth: 'x', view: 'nope', folder: 7, expanded: ['a', 3] }))
      .toEqual({ ...DEFAULT_CHOOSER_PREFS, sort: 'size', ascending: false, treeWidth: 420, expanded: ['a'] });
  });
});
