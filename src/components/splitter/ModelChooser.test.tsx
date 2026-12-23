import { expectLiteralInput } from '../../test/expectLiteralInput';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../../test/renderWithDiagnostics';
import { UiDensityProvider } from '../../hooks/UiDensityContext';
import { de } from '../../i18n/de';
import { DEFAULT_CHOOSER_PREFS, type ChooserPrefs } from '../../lib/modelChooser';
import { markWebGLUnavailable } from '../../lib/webglAvailability';
import { makeModelFile } from '../../test/factories';
import type { Folder, ModelFile } from '../../types';
import { ModelChooser, ROW_HEIGHT, type ModelChooserProps } from './ModelChooser';
import { VIEW_DELAY_MS } from './ModelChooserPreview';

const viewer = vi.hoisted(() => ({ mounts: 0, props: null as null | { fileId: string; onStatus: (id: string, status: string, error: unknown) => void } }));
vi.mock('../ModelViewer', async () => {
  const { useEffect } = await import('react');
  return { ModelViewer: (props: NonNullable<typeof viewer.props>) => {
    viewer.props = props;
    useEffect(() => { viewer.mounts++; }, []);
    return <div data-testid="viewer" data-file={props.fileId} />;
  } };
});
const requested = vi.hoisted(() => ({ ids: [] as string[] }));
vi.mock('../../hooks/useModelImages', () => ({ useModelImages: (ids: string[]) => { requested.ids = [...requested.ids, ...ids]; return new Map(); } }));

const folder = (id: string, name: string, parentId: string | null = null, extra: Partial<Folder> = {}): Folder => ({ id, name, path: `/${name}`, parentId, count: 0, ...extra });
const folders = [folder('r', 'Katalog'), folder('a', 'Haushalt', 'r'), folder('b', 'Bad', 'a'), folder('g', 'Gcode', 'r'), folder('m', 'Weg', 'r', { missing: true })];
const model = (id: string, name: string, folderId: string, extra: Partial<ModelFile> = {}) => makeModelFile({ id, name, path: `/x/${name}`, folderId, fileType: name.split('.').pop(), ...extra });
const models = [
  model('1', 'Seife.3mf', 'b', { dimensionsMm: [100, 50.5, 20], objectCount: 3, plateCount: 2 }), model('2', 'Box.stl', 'a'), model('3', 'Lose.stl', ''),
  model('4', 'Teil.gcode', 'g'), model('5', 'Seife-geteilt_Teil01.3mf', 'b'),
];

function show(props: Partial<ModelChooserProps> = {}, prefs: Partial<ChooserPrefs> = {}) {
  const spies = { onPick: vi.fn(), onClose: vi.fn(), onPrefsChange: vi.fn() };
  const tree = (more: Partial<ModelChooserProps> = {}) => <LanguageProvider><UiDensityProvider>
    <ModelChooser models={models} folders={folders} prefs={{ ...DEFAULT_CHOOSER_PREFS, ...prefs }} {...spies} {...props} {...more} /></UiDensityProvider></LanguageProvider>;
  const view = render(tree());
  return { ...spies, update: (more: Partial<ModelChooserProps>) => view.rerender(tree(more)) };
}
const names = () => screen.queryAllByRole('option').map(option => option.getAttribute('aria-label'));
const chosen = () => screen.getAllByRole('option').find(option => option.getAttribute('aria-selected') === 'true')?.getAttribute('aria-label');
const search = () => screen.getByRole('combobox', { name: de.splitterAreaSearch });
const row = (name: string) => screen.getByRole('treeitem', { name: new RegExp(name) });
const size = (width: number, height: number) => {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(width);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(height);
};

beforeEach(() => { localStorage.setItem('3mf-katalog-language', 'de'); viewer.mounts = 0; viewer.props = null; requested.ids = []; size(1100, 700); });
afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

describe('list', () => {
  it('offers only 3MF and STL, counted per folder', () => {
    show();
    expect(names()).toEqual(['Box.stl', 'Lose.stl', 'Seife.3mf', 'Seife-geteilt_Teil01.3mf']);
    expect(row('Haushalt')).toHaveTextContent('3');
    expect(row('Gcode')).toHaveTextContent('0');
    expect(row(de.noFolderLabel)).toHaveTextContent('1');
  });
  it('tells the type of a model loaded in full by its name', () => {
    show({ models: [model('9', 'Kugel.3mf', '', { fileType: undefined }), model('8', 'Platte.step', '', { fileType: undefined })] });
    expect(names()).toEqual(['Kugel.3mf']);
    expect(screen.getByText('1 Modell')).toBeInTheDocument();
  });
  it('shows on a click and takes on double click or with the button', () => {
    const { onPick } = show();
    fireEvent.click(screen.getByRole('option', { name: 'Seife.3mf' }));
    expect(onPick).not.toHaveBeenCalled();
    expect(screen.getByRole('heading', { name: 'Seife.3mf' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.mcApply }));
    fireEvent.doubleClick(screen.getByRole('option', { name: 'Box.stl' }));
    expect(onPick.mock.calls).toEqual([[{ id: '1', name: 'Seife.3mf' }], [{ id: '2', name: 'Box.stl' }]]);
  });
  it('moves with the arrow keys and takes with Enter, from field and list', () => {
    const { onPick } = show();
    fireEvent.keyDown(search(), { key: 'ArrowDown' });
    expect(chosen()).toBe('Lose.stl');
    fireEvent.keyDown(screen.getByRole('listbox'), { key: 'End' });
    expect(chosen()).toBe('Seife-geteilt_Teil01.3mf');
    fireEvent.keyDown(search(), { key: 'Home' });
    expect(chosen()).toBe('Seife-geteilt_Teil01.3mf');
    fireEvent.keyDown(search(), { key: 'Home', ctrlKey: true });
    fireEvent.keyDown(search(), { key: 'Enter' });
    expect(onPick).toHaveBeenCalledExactlyOnceWith({ id: '2', name: 'Box.stl' });
  });
  it('keeps the rows and picture requests bounded with thousands of models', () => {
    size(1100, 580);
    show({ models: Array.from({ length: 3000 }, (_, i) => model(`x${i}`, `Modell ${i}.stl`, 'a')) });
    expect(screen.getAllByRole('option').length).toBeLessThan(25);
    expect(new Set(requested.ids).size).toBeLessThan(25);
    fireEvent.keyDown(search(), { key: 'End', ctrlKey: true });
    expect(screen.getByRole('listbox').scrollTop).toBeGreaterThan(2900 * ROW_HEIGHT.compact);
  });
  it('sorts by another value with its own usual direction and remembers it', () => {
    const { onPrefsChange } = show({ models: [model('1', 'A.stl', '', { fileSizeBytes: 1 }), model('2', 'B.stl', '', { fileSizeBytes: 9 })] });
    fireEvent.click(screen.getByRole('combobox', { name: de.sortLabel }));
    fireEvent.click(screen.getByRole('option', { name: de.sortSize }));
    expect(names()).toEqual(['B.stl', 'A.stl']);
    fireEvent.click(screen.getByRole('button', { name: de.sortSizeDesc }));
    expect(names()).toEqual(['A.stl', 'B.stl']);
    expect(onPrefsChange).toHaveBeenLastCalledWith(expect.objectContaining({ sort: 'size', ascending: true }));
  });
});

describe('folders', () => {
  it('narrows the list, with or without subfolders', () => {
    const { onPrefsChange } = show();
    fireEvent.click(row('Haushalt'));
    expect(names()).toEqual(['Box.stl', 'Seife.3mf', 'Seife-geteilt_Teil01.3mf']);
    fireEvent.click(screen.getByRole('checkbox', { name: de.subfoldersToggle }));
    expect(names()).toEqual(['Box.stl']);
    expect(onPrefsChange).toHaveBeenLastCalledWith(expect.objectContaining({ folder: 'a', subfolders: false }));
  });
  it('is a tree for the keyboard with one tab stop', () => {
    const { onPrefsChange } = show();
    expect(screen.getAllByRole('treeitem').filter(item => item.tabIndex === 0)).toHaveLength(1);
    act(() => row('Haushalt').focus());
    fireEvent.keyDown(row('Haushalt'), { key: 'ArrowRight' });
    expect(onPrefsChange).toHaveBeenLastCalledWith(expect.objectContaining({ expanded: ['r', 'a'] }));
    fireEvent.keyDown(row('Haushalt'), { key: 'ArrowRight' });
    expect(row('Bad')).toHaveFocus();
    fireEvent.keyDown(row('Bad'), { key: 'Enter' });
    expect(row('Bad')).toHaveAttribute('aria-selected', 'true');
    fireEvent.keyDown(row('Bad'), { key: 'ArrowLeft' });
    expect(row('Haushalt')).toHaveFocus();
  });
  it('opens in the folder of the current model when the remembered one does not show it', () => {
    show({ currentId: '1' }, { folder: 'g' });
    expect(row('Bad')).toHaveAttribute('aria-selected', 'true');
    expect(chosen()).toBe('Seife.3mf');
  });
  it('falls back to all models when the chosen folder disappears', () => {
    const { update } = show({}, { folder: 'a' });
    update({ folders: folders.filter(entry => entry.id !== 'a') });
    expect(row(de.allModelsLabel)).toHaveAttribute('aria-selected', 'true');
    expect(names()).toHaveLength(4);
  });
});

describe('search', () => {
  it('goes through the whole catalog, names the folder of each hit and puts split parts last', () => {
    const { onPick } = show({}, { folder: 'g' });
    expectLiteralInput(search());
    fireEvent.change(search(), { target: { value: 'SEIFE' } });
    expect(names()).toEqual(['Seife.3mf', 'Seife-geteilt_Teil01.3mf']);
    expect(within(screen.getAllByRole('option')[0]).getByText('Katalog / Haushalt / Bad')).toBeInTheDocument();
    expect(screen.getAllByRole('option')[0].querySelector('mark')).toHaveTextContent('Seife');
    fireEvent.keyDown(search(), { key: 'Enter' });
    expect(onPick).toHaveBeenCalledExactlyOnceWith({ id: '1', name: 'Seife.3mf' });
  });
  it('returns to the choice before the search and leaves it for a folder', () => {
    show({ currentId: '3' });
    fireEvent.change(search(), { target: { value: 'box' } });
    expect(chosen()).toBe('Box.stl');
    fireEvent.change(search(), { target: { value: '' } });
    expect(chosen()).toBe('Lose.stl');
    fireEvent.change(search(), { target: { value: 'box' } });
    fireEvent.click(row('Haushalt'));
    expect(search()).toHaveValue('');
    expect(names()).toHaveLength(3);
  });
  it('says so when nothing matches and offers the way back', () => {
    show();
    fireEvent.change(search(), { target: { value: '$&zzz' } });
    expect(screen.getByText('Im ganzen Katalog passt kein 3MF- oder STL-Modell zu „$&zzz“.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: de.mcApply })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: de.mcClearSearch }));
    expect(search()).toHaveFocus();
    expect(names()).toHaveLength(4);
  });
});

describe('empty places', () => {
  it('explains a folder with other files, a missing folder and an empty catalog', () => {
    const { update } = show({}, { folder: 'g' });
    expect(screen.getByText('1 Datei anderer Art lässt sich nicht teilen.')).toBeInTheDocument();
    fireEvent.click(row('Weg'));
    expect(screen.getByText(de.mcMissingTitle)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: de.mcShowAll }));
    expect(names()).toHaveLength(4);
    update({ models: [] });
    expect(screen.getByText(de.mcCatalogEmptyTitle)).toBeInTheDocument();
    expect(screen.getByText(de.mcNone)).toBeInTheDocument();
  });
});

describe('preview', () => {
  const rest = () => act(() => { vi.advanceTimersByTime(VIEW_DELAY_MS); });
  it('loads the 3D view only after the choice rests, in one viewer for all models', () => {
    vi.useFakeTimers();
    show();
    expect(screen.queryByTestId('viewer')).toBeNull();
    fireEvent.keyDown(search(), { key: 'ArrowDown' });
    fireEvent.keyDown(search(), { key: 'ArrowDown' });
    rest();
    expect(screen.getByTestId('viewer')).toHaveAttribute('data-file', '1');
    expect(screen.getByText(de.viewerLoading)).toBeInTheDocument();
    act(() => viewer.props!.onStatus('1', 'ready', null));
    expect(screen.queryByText(de.viewerLoading)).toBeNull();
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    expect(screen.getByText(de.viewerLoading)).toBeInTheDocument();
    rest();
    expect(screen.getByTestId('viewer')).toHaveAttribute('data-file', '3');
    expect(viewer.mounts).toBe(1);
  });
  it('does not offer a model whose file is gone', () => {
    vi.useFakeTimers();
    const { onPick } = show();
    rest();
    act(() => viewer.props!.onStatus('2', 'error', { code: 'notFound' }));
    expect(screen.getByRole('button', { name: de.mcApply })).toBeDisabled();
    expect(screen.getByText(de.mcFileMissing)).toBeInTheDocument();
    fireEvent.keyDown(search(), { key: 'Enter' });
    fireEvent.doubleClick(screen.getByRole('option', { name: 'Box.stl' }));
    expect(onPick).not.toHaveBeenCalled();
  });
  it('remembers every missing file and offers one again that came back', () => {
    vi.useFakeTimers();
    const { onPick } = show();
    rest();
    act(() => viewer.props!.onStatus('2', 'error', { code: 'notFound' }));
    fireEvent.click(screen.getByRole('option', { name: 'Lose.stl' }));
    rest();
    act(() => viewer.props!.onStatus('3', 'error', { code: 'notFound' }));
    fireEvent.click(screen.getByRole('option', { name: 'Box.stl' }));
    expect(screen.getByRole('button', { name: de.mcApply })).toBeDisabled();
    rest();
    act(() => viewer.props!.onStatus('2', 'ready', null));
    fireEvent.click(screen.getByRole('button', { name: de.mcApply }));
    expect(onPick).toHaveBeenCalledExactlyOnceWith({ id: '2', name: 'Box.stl' });
  });
  it('loads the 3D view again when the file of the shown model changed', () => {
    vi.useFakeTimers();
    const { update } = show();
    rest();
    act(() => viewer.props!.onStatus('2', 'ready', null));
    update({ models: models.map(entry => ({ ...entry })) });
    expect(viewer.mounts).toBe(1);
    update({ models: models.map(entry => entry.id === '2' ? { ...entry, contentHash: 'new' } : entry) });
    expect(viewer.mounts).toBe(2);
    expect(screen.getByText(de.viewerLoading)).toBeInTheDocument();
  });
  it('switches to the picture, remembers it and loads no 3D view then', () => {
    vi.useFakeTimers();
    const { onPrefsChange } = show();
    fireEvent.click(screen.getByRole('button', { name: de.displayPreferenceThumbnail }));
    rest();
    expect(screen.queryByTestId('viewer')).toBeNull();
    expect(screen.getByText(de.mcNoPictureTitle)).toBeInTheDocument();
    expect(onPrefsChange).toHaveBeenLastCalledWith(expect.objectContaining({ view: 'image' }));
  });
  it('lists the known facts and calls the others unknown', () => {
    show({ currentId: '1' });
    expect(screen.getByText(de.metaObjectCount).nextElementSibling).toHaveTextContent('3');
    expect(screen.getByText(de.metaPlateCount).nextElementSibling).toHaveTextContent('2');
    expect(screen.getByText(de.metaVolume).nextElementSibling).toHaveTextContent(de.mcUnknown);
  });
});

describe('small and wide windows', () => {
  it('opens the folder column on demand when narrow and closes it with Escape first', () => {
    size(700, 480);
    const { onClose } = show();
    expect(screen.queryByRole('tree')).toBeNull();
    const button = screen.getByRole('button', { name: de.mcFolderButton.replace('{name}', de.allModelsLabel) });
    fireEvent.click(button);
    expect(row(de.allModelsLabel)).toHaveFocus();
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.queryByRole('tree')).toBeNull();
    expect(button).toHaveFocus();
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(button);
    fireEvent.click(row('Haushalt'));
    expect(screen.queryByRole('tree')).toBeNull();
    expect(names()).toHaveLength(3);
  });
  it('changes the columns with the keyboard within their limits and remembers them', () => {
    size(1100, 700);
    const { onPrefsChange } = show({}, { treeWidth: 180 });
    const handle = screen.getByRole('separator', { name: de.mcTreeWidth });
    fireEvent.keyDown(handle, { key: 'ArrowLeft' });
    expect(onPrefsChange).toHaveBeenLastCalledWith(expect.objectContaining({ treeWidth: 170 }));
    fireEvent.keyDown(handle, { key: 'ArrowRight' });
    expect(onPrefsChange).toHaveBeenLastCalledWith(expect.objectContaining({ treeWidth: 186 }));
  });
});

describe('a window that is still without a size', () => {
  it('brings the chosen model into view once the size is there', () => {
    let resize = () => {};
    vi.stubGlobal('ResizeObserver', class { constructor(callback: () => void) { const before = resize; resize = () => { before(); callback(); }; } observe() {} disconnect() {} });
    size(0, 0);
    show({ models: Array.from({ length: 200 }, (_, i) => model(`x${i}`, `Modell ${String(i).padStart(3, '0')}.stl`, 'a')), currentId: 'x150' });
    const list = screen.getByRole('listbox');
    expect(list.scrollTop).toBe(0);
    size(1100, 700);
    act(() => resize());
    expect(list.scrollTop).toBeGreaterThan(100 * ROW_HEIGHT.compact);
    vi.unstubAllGlobals();
  });
});

describe('without a picture', () => {
  it('promises the 3D view only where there is one', () => {
    show({}, { view: 'image' });
    expect(screen.getByText(de.mcNoPictureText)).toBeInTheDocument();
    markWebGLUnavailable();
    fireEvent.click(screen.getByRole('option', { name: 'Seife.3mf' }));
    expect(screen.getByText(de.mcNoPictureTitle)).toBeInTheDocument();
    expect(screen.queryByText(de.mcNoPictureText)).not.toBeInTheDocument();
  });
});
