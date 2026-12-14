import { chooseSelect, selectOptions } from '../test/select';
import { beforeEach, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { ComponentProps } from 'react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { ImportLockContext } from '../hooks/ImportLockContext';
import { makeModelFile, makePrinter } from '../test/factories';
import { CatalogWorkspace } from './CatalogWorkspace';
import { de } from '../i18n/de';
vi.mock('./ModelDetailPage', () => ({ ModelDetailPage: () => <div data-testid="detail-page" /> }));
vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn().mockResolvedValue([]) }));
vi.mock('./Sidebar', () => ({Sidebar: () => null}));
vi.mock('./DetailPanel', () => ({DetailPanel: () => null}));
vi.mock('../lib/api/filamentCheck', () => ({checkFilament: vi.fn().mockResolvedValue([])}));
beforeEach(() => localStorage.clear());
it.each(['grid','groupedGrid','groupedList'] as const)('blocks file and folder moves in %s while keeping the import row above models', view => {
  const file = makeModelFile({id:'m1', name:'Cube.stl', folderId:'a'});
  const onDragFileStart = vi.fn(), onDragFolderStart = vi.fn();
  // Sidebar and detail have separate tests; this fixture exercises workspace routing to the real model views.
  const props = { slicers:[], queue:[], models:[file], filtered:[file], collectionModels:[], folders:[{id:'a',name:'Folder A',path:'/a',parentId:null,count:1}], selectedForBulk:new Set<string>(), detailModel:null, selected:null, activeCollection:null, activeTag:null, toolView:null, view, tags:[], collections:[], sidebarWidth:{width:242}, collapsedFolders:{isCollapsed:()=>false,toggle:vi.fn()}, displayPreference:'thumbnail', selectModel:vi.fn(), setContextMenu:vi.fn(), toggleFavorite:vi.fn(), onDragFileStart, onDragFolderStart, importRow:<div data-testid="import-row">Import</div> } as unknown as ComponentProps<typeof CatalogWorkspace>;
  const ui = (locked: boolean) => <LanguageProvider><UiDensityProvider><ImportLockContext.Provider value={locked}><CatalogWorkspace {...props} /></ImportLockContext.Provider></UiDensityProvider></LanguageProvider>;
  const {rerender,container}=render(ui(true));
  const cube=screen.getByText('Cube.stl');
  expect(screen.getByTestId('import-row').compareDocumentPosition(cube) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  fireEvent.mouseDown(cube,{clientX:0,clientY:0}); fireEvent.mouseMove(document,{clientX:30,clientY:30}); fireEvent.mouseUp(document);
  expect(onDragFileStart).not.toHaveBeenCalled();
  if (view !== 'grid') {fireEvent.mouseDown(screen.getByText('Folder A'),{clientX:0,clientY:0});fireEvent.mouseMove(document,{clientX:30,clientY:30});fireEvent.mouseUp(document);expect(onDragFolderStart).not.toHaveBeenCalled();}
  rerender(ui(false));
  const tile=container.querySelector('[data-model-id="m1"]') ?? screen.getByText('Cube.stl');
  fireEvent.mouseDown(tile,{clientX:0,clientY:0});fireEvent.mouseMove(document,{clientX:30,clientY:30});fireEvent.mouseUp(document);
  expect(onDragFileStart).toHaveBeenCalledWith('m1');
});

it('restores the window after detail return and resets on view, query and filter changes', async () => {
  const files = Array.from({ length: 200 }, (_, i) => makeModelFile({ id: String(i), name: `Cube ${i}`, folderId: '' }));
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function(this: HTMLElement) {
    const top = this.dataset.catalogScroller !== undefined ? 0 : -(this.closest<HTMLElement>('[data-catalog-scroller]')?.scrollTop ?? 0);
    return { top, left: 0, width: 800, height: this.dataset.modelId ? 100 : 0 } as DOMRect;
  });
  const props = { query: '', activeFolderId: 'all', slicers: [], queue: [], models: files, filtered: files, collectionModels: [], folders: [], selectedForBulk: new Set<string>(), detailModel: null, selected: null, activeCollection: null, activeTag: null, toolView: null, view: 'grid', tags: [], collections: [], sidebarWidth: { width: 242 }, collapsedFolders: { isCollapsed: () => false, toggle: vi.fn() }, displayPreference: 'thumbnail', selectModel: vi.fn(), setContextMenu: vi.fn(), toggleFavorite: vi.fn() } as unknown as ComponentProps<typeof CatalogWorkspace>;
  const ui = (extra: Partial<ComponentProps<typeof CatalogWorkspace>> = {}) => <LanguageProvider><UiDensityProvider><CatalogWorkspace {...props} {...extra} /></UiDensityProvider></LanguageProvider>;
  const { container, rerender } = render(ui());
  await waitFor(() => expect(container.querySelectorAll('[data-model-id]')).toHaveLength(24));
  let scroller = container.querySelector<HTMLElement>('[data-catalog-scroller]')!;
  await act(async () => { scroller.scrollTop = 1140; fireEvent.scroll(scroller); await new Promise(resolve => requestAnimationFrame(resolve)); });
  expect(container.querySelector('[data-model-id="0"]')).toBeNull();
  rerender(ui({ detailModel: files[40] }));
  expect(screen.getByTestId('detail-page')).toBeInTheDocument();
  rerender(ui({ filtered: files.map(file => ({ ...file, lastViewedAt: '2026-10-04' })) }));
  scroller = container.querySelector<HTMLElement>('[data-catalog-scroller]')!;
  expect(scroller.scrollTop).toBe(1140);
  await waitFor(() => expect(container.querySelector('[data-model-id="32"]')).toBeInTheDocument());
  expect(container.querySelector('[data-model-id="0"]')).toBeNull();
  rerender(ui({ query: 'Cube' }));
  expect(scroller.scrollTop).toBe(0);
  scroller.scrollTop = 1000; fireEvent.scroll(scroller);
  rerender(ui({ query: 'Cube', activeFolderId: 'none' }));
  expect(scroller.scrollTop).toBe(0);
  scroller.scrollTop = 1000; fireEvent.scroll(scroller);
  rerender(ui({ query: 'Cube', activeFolderId: 'none', view: 'groupedList' }));
  expect(container.querySelector<HTMLElement>('[data-catalog-scroller]')?.scrollTop).toBe(0);
  vi.restoreAllMocks();
});


function filterWorkspace(extra: Partial<ComponentProps<typeof CatalogWorkspace>> = {}) {
  const files = [makeModelFile({id: 'one'}), makeModelFile({id: 'two'})];
  const props = { query: '', activeFolderId: 'all', slicers: [], queue: [], models: files, filtered: [files[0]],
    collectionModels: [], folders: [{id: 'a', name: 'Folder A', path: '/a', parentId: null, count: 1}],
    selectedForBulk: new Set<string>(), detailModel: null, selected: null, activeCollection: null,
    activeTag: null, toolView: null, view: 'grid', sort: 'modified', tags: [], collections: [{id: 'c', name: 'Kitchen', modelCount: 0}],
    sidebarWidth: {width: 242}, collapsedFolders: {isCollapsed: () => false, toggle: vi.fn()}, displayPreference: 'thumbnail',
    setQuery: vi.fn(), setActiveFolderId: vi.fn(), setActiveCollection: vi.fn(), setActiveTag: vi.fn(), setToolView: vi.fn(),
    onClearFilters: vi.fn(), ...extra } as unknown as ComponentProps<typeof CatalogWorkspace>;
  render(<LanguageProvider><UiDensityProvider><CatalogWorkspace {...props} /></UiDensityProvider></LanguageProvider>);
  return props;
}

it('has no filter bar for All models without filters', () => {
  filterWorkspace();
  expect(screen.queryByRole('region', {name: 'Aktive Filter'})).toBeNull();
});

it('orders folder, tag and search chips and removes only the chosen filter', () => {
  const props = filterWorkspace({activeFolderId: 'a', activeTag: 'test', query: 'cube'});
  const bar = screen.getByRole('region', {name: 'Aktive Filter'});
  expect(Array.from(bar.querySelectorAll('[data-filter-kind]')).map(node => node.textContent)).toEqual(['Ordner', 'Tag', 'Suche']);
  expect(within(bar).getByText('Folder A')).toBeVisible();
  expect(within(bar).getByText('1 von 2')).toHaveAttribute('aria-live', 'polite');
  fireEvent.click(within(bar).getByRole('button', {name: '#test entfernen'}));
  expect(props.setActiveTag).toHaveBeenCalledExactlyOnceWith(null);
  expect(props.setQuery).not.toHaveBeenCalled();
  expect(props.setActiveFolderId).not.toHaveBeenCalled();
  expect(props.setActiveCollection).not.toHaveBeenCalled();
  expect(props.setToolView).not.toHaveBeenCalled();
  fireEvent.click(within(bar).getByRole('button', {name: 'Ordnerfilter Folder A entfernen'}));
  expect(props.setActiveFolderId).toHaveBeenCalledExactlyOnceWith('all');
  fireEvent.click(within(bar).getByRole('button', {name: 'Suchfilter cube entfernen'}));
  expect(props.setQuery).toHaveBeenCalledExactlyOnceWith('');
});

it('orders all five kinds and counts the displayed collection models', () => {
  const props = filterWorkspace({filtered: [], toolView: 'favorites', activeCollection: 'c', activeFolderId: 'a', activeTag: 'test', query: 'cube'});
  const bar = screen.getByRole('region', {name: 'Aktive Filter'});
  expect(Array.from(bar.querySelectorAll('[data-filter-kind]')).map(node => node.textContent)).toEqual(['Ansicht', 'Sammlung', 'Ordner', 'Tag', 'Suche']);
  expect(within(bar).getByText('0 von 2')).toBeVisible();
  fireEvent.click(within(bar).getByRole('button', {name: 'Sammlungsfilter Kitchen entfernen'}));
  expect(props.setActiveCollection).toHaveBeenCalledExactlyOnceWith(null);
  expect(props.setToolView).not.toHaveBeenCalled();
  fireEvent.click(within(bar).getByRole('button', {name: 'Favoriten entfernen'}));
  expect(props.setToolView).toHaveBeenCalledExactlyOnceWith(null);
});

it('uses the same reset callback for the bar and empty card', () => {
  const props = filterWorkspace({query: 'missing', filtered: []});
  expect(screen.getByText('Kein Modell passt zu diesen Filtern')).toBeVisible();
  expect(screen.getByText('Entferne einen Filter oder setze alle zurück, um wieder alle 2 Modelle zu sehen.')).toBeVisible();
  const buttons = screen.getAllByRole('button', {name: de.filterBarClearAll});
  expect(buttons).toHaveLength(2);
  buttons.forEach(button => fireEvent.click(button));
  expect(props.onClearFilters).toHaveBeenCalledTimes(2);
  expect(props.sort).toBe('modified');
  expect(props.view).toBe('grid');
});

it('keeps the tool empty text only for a tool without further filters', () => {
  filterWorkspace({toolView: 'favorites', filtered: []});
  expect(screen.queryByText('Kein Modell passt zu diesen Filtern')).toBeNull();
  expect(screen.getByText(de.toolViewEmpty)).toBeVisible();
  expect(screen.getAllByRole('button', {name: de.filterBarClearAll})).toHaveLength(1);
});


it('uses the filter empty card for a tool combined with search', () => {
  filterWorkspace({toolView: 'favorites', query: 'absent', filtered: []});
  expect(screen.getByText(de.filterBarEmptyTitle)).toBeVisible();
  expect(screen.queryByText(de.toolViewEmpty)).toBeNull();
});

it('shows a search chip for a nonempty whitespace query that still filters the catalog', () => {
  filterWorkspace({query: ' '});
  expect(screen.getByRole('region', {name: de.filterBarAria}).querySelector('[data-filter-kind]')).toHaveTextContent('Suche');
});

it('shows loading instead of empty tips until the initial catalog load completes', () => {
  filterWorkspace({models: [], filtered: [], initialLoading: true, onOpenTips: vi.fn()});
  expect(screen.getByRole('status')).toHaveTextContent('Katalog wird geladen …');
  expect(screen.queryByText('Dein Katalog ist noch leer')).not.toBeInTheDocument();
});

it('does not announce an empty collection while its first members are loading', () => {
  filterWorkspace({activeCollection: 'c', collectionLoading: true});
  expect(screen.queryByText('Kein Modell passt zu diesen Filtern')).not.toBeInTheDocument();
  expect(screen.queryByText('0 von 2')).not.toBeInTheDocument();
  expect(screen.getByRole('status')).toHaveTextContent('Katalog wird geladen');
});

it.each(['mouse', 'keyboard'] as const)('offers usage filtering and an individually removable usage chip (%s)', mode => {
  const setUsage = vi.fn();
  filterWorkspace({ usage: 'private', setUsage });
  chooseSelect(screen.getByRole('combobox', { name: de.licenseUsage }), 'commercial', mode);
  expect(setUsage).toHaveBeenCalledWith('commercial');
  const chip = screen.getByRole('region', { name: de.filterBarAria }).querySelector('[data-filter-kind]')!.parentElement!;
  expect(chip).toHaveTextContent(de.licenseUsagePrivate);
  fireEvent.click(within(chip as HTMLElement).getByRole('button'));
  expect(setUsage).toHaveBeenLastCalledWith(null);
});

it.each(['mouse', 'keyboard'] as const)('offers a creator filter with counts per creator and an individually removable chip (%s)', mode => {
  const setCreatorFilter = vi.fn();
  const models = [makeModelFile({id: 'a', creator: 'Jane'}), makeModelFile({id: 'b', creator: 'JANE'}), makeModelFile({id: 'c', creator: 'Max'}), makeModelFile({id: 'd', creator: null})];
  filterWorkspace({ models, filtered: models, creatorFilter: 'max', setCreatorFilter });
  const trigger = screen.getByRole('combobox', { name: de.creatorFilter });
  fireEvent.click(trigger);
  expect(within(screen.getByRole('listbox')).getAllByRole('option').map(option => option.textContent)).toEqual([de.creatorFilterAll, 'Jane (2)', 'Max (1)']);
  fireEvent.keyDown(trigger, { key: 'Escape' });
  chooseSelect(trigger, 'jane', mode);
  expect(setCreatorFilter).toHaveBeenCalledWith('jane');
  const chip = screen.getByRole('region', { name: de.filterBarAria }).querySelector('[data-filter-kind]')!.parentElement!;
  expect(chip).toHaveTextContent(`${de.creatorFilter}Max`);
  fireEvent.click(within(chip as HTMLElement).getByRole('button', { name: de.chipRemove.replace('{label}', `${de.creatorFilter} Max`) }));
  expect(setCreatorFilter).toHaveBeenLastCalledWith(null);
});

it.each(['licenseUsage', 'printStatusFilter'] as const)('opens the %s list wide enough for its longest entry (#156)', name => {
  filterWorkspace({ setUsage: vi.fn(), setPrintStatus: vi.fn() });
  fireEvent.click(screen.getByRole('combobox', { name: de[name] }));
  expect(Number.parseFloat(screen.getByRole('listbox').style.width)).toBeGreaterThanOrEqual(224);
});

it('shifts the print status list only far enough to fit a narrow viewport', () => {
  vi.stubGlobal('innerWidth', 900);
  try {
    filterWorkspace({ setPrintStatus: vi.fn() });
    const trigger = screen.getByRole('combobox', { name: de.printStatusFilter });
    vi.spyOn(trigger, 'getBoundingClientRect').mockReturnValue({
      left: 720, right: 820, top: 100, bottom: 130,
      width: 100, height: 30, x: 720, y: 100, toJSON() {},
    });
    fireEvent.click(trigger);
    expect(screen.getByRole('listbox')).toHaveStyle({ left: '668px', width: '224px' });
  } finally {
    vi.unstubAllGlobals();
  }
});

it('keeps long creator names on one line with a tooltip and a separate count', () => {
  const creator = 'Studio Nord mit einem sehr langen Erstellernamen';
  const models = [makeModelFile({ id: 'a', creator })];
  const setCreatorFilter = vi.fn();
  filterWorkspace({ models, filtered: models, setCreatorFilter });
  fireEvent.click(screen.getByRole('combobox', { name: de.creatorFilter }));
  expect(screen.getByRole('listbox')).toHaveStyle({ width: '224px' });
  const option = screen.getByRole('option', { name: `${creator} (1)` });
  expect(within(option).getByTitle(creator)).toHaveClass('flex', 'min-w-0');
  expect(within(option).getByText(creator)).toHaveClass('truncate', 'min-w-0', 'flex-1');
  expect(within(option).getByText('(1)')).toHaveClass('flex-none', 'whitespace-nowrap');
  fireEvent.click(option);
  expect(setCreatorFilter).toHaveBeenCalledWith(creator.toLowerCase());
});

it('hides the creator filter while no model has a creator', () => {
  filterWorkspace({ setCreatorFilter: vi.fn() });
  expect(screen.queryByRole('combobox', { name: de.creatorFilter })).toBeNull();
});

it('renders centrally filtered licenses in a collection and includes usage in its count and empty state', () => {
  const model = makeModelFile({ id: 'one', license: null });
  filterWorkspace({ models: [model], filtered: [], activeCollection: 'c', usage: 'private', setUsage: vi.fn() });
  expect(screen.getByText(de.filterBarEmptyTitle)).toBeVisible();
  expect(screen.getByText(de.filterBarCount.replace('{count}', '0').replace('{total}', '1'))).toBeVisible();
});

it.each(['mouse', 'keyboard'] as const)('offers every print status option and an individually removable chip (%s)', mode => {
  const setPrintStatus = vi.fn();
  filterWorkspace({ printStatus: 'not_printed', setPrintStatus });
  const select = screen.getByRole('combobox', { name: de.printStatusFilter });
  expect(selectOptions(select).map(option => option.textContent)).toEqual([de.printStatusAll, de.printStatusPrinted, de.printStatusNotPrinted]);
  for (const value of ['printed', 'not_printed', '']) {
    chooseSelect(select, value, mode);
    expect(setPrintStatus).toHaveBeenLastCalledWith(value || null);
  }
  const region = screen.getByRole('region', { name: de.filterBarAria });
  const chip = region.querySelector('[data-filter-kind]')!.parentElement!;
  expect(chip).toHaveTextContent(de.printStatusNotPrinted);
  fireEvent.click(within(chip).getByRole('button', { name: de.chipRemove.replace('{label}', de.printStatusNotPrinted) }));
  expect(setPrintStatus).toHaveBeenLastCalledWith(null);
});

it('renders centrally filtered print status and usage in a collection, including count and empty state', () => {
  const model = makeModelFile({ id: 'one', printStatus: 'printed', license: 'personal' });
  filterWorkspace({ models: [model], filtered: [], activeCollection: 'c', usage: 'private', printStatus: 'not_printed', setPrintStatus: vi.fn() });
  expect(screen.getByText(de.filterBarEmptyTitle)).toBeVisible();
  expect(screen.getByText(de.filterBarCount.replace('{count}', '0').replace('{total}', '1'))).toBeVisible();
});

it('uses the filter empty state for a tool combined with print status', () => {
  filterWorkspace({ toolView: 'favorites', printStatus: 'printed', filtered: [], setPrintStatus: vi.fn() });
  expect(screen.getByText(de.filterBarEmptyTitle)).toBeVisible();
  expect(screen.queryByText(de.toolViewEmpty)).toBeNull();
});

const fitPrinters = [makePrinter({ id: 'a', name: 'X1C' }), makePrinter({ id: 'b', name: 'NoBed', bedXMm: null }),
  makePrinter({ id: 'c', name: 'Mini', bedXMm: 180, bedYMm: 180, bedZMm: 180 })];

it.each(['mouse', 'keyboard'] as const)('offers a "Fits on" filter with all printers that have a build volume and a removable chip (%s)', mode => {
  const setFitPrinterId = vi.fn();
  filterWorkspace({ printers: fitPrinters, fitPrinterId: 'c', setFitPrinterId });
  const select = screen.getByRole('combobox', { name: de.fitPrinterFilter });
  expect(selectOptions(select).map(option => option.textContent)).toEqual([de.fitPrinterAll, 'X1C', 'Mini']);
  expect(select).toHaveValue('c');
  chooseSelect(select, 'a', mode);
  expect(setFitPrinterId).toHaveBeenLastCalledWith('a');
  chooseSelect(select, '', mode);
  expect(setFitPrinterId).toHaveBeenLastCalledWith(null);
  const region = screen.getByRole('region', { name: de.filterBarAria });
  const chip = region.querySelector('[data-filter-kind]')!.parentElement!;
  expect(chip).toHaveTextContent(`${de.fitPrinterFilter}Mini`);
  fireEvent.click(within(chip).getByRole('button', { name: de.chipRemove.replace('{label}', `${de.fitPrinterFilter} Mini`) }));
  expect(setFitPrinterId).toHaveBeenLastCalledWith(null);
});

it('shows no "Fits on" chip for the default and no filter without printers that have a build volume', () => {
  filterWorkspace({ printers: fitPrinters, fitPrinterId: null, setFitPrinterId: vi.fn() });
  expect(screen.getByRole('combobox', { name: de.fitPrinterFilter })).toHaveValue('');
  expect(screen.getByRole('region', { name: de.filterBarAria }).querySelector('[data-filter-kind]')).toBeNull();
});

it('hides the "Fits on" filter when no printer has a build volume', () => {
  filterWorkspace({ printers: [fitPrinters[1]], setFitPrinterId: vi.fn() });
  expect(screen.queryByRole('combobox', { name: de.fitPrinterFilter })).toBeNull();
});

it('routes empty-grid actions and leaves model context events alone', () => {
  const onImport = vi.fn(), onViewChange = vi.fn(), onSortChange = vi.fn(), selectAllVisible = vi.fn(), setContextMenu = vi.fn();
  filterWorkspace({surfaceActions: {onImport, onViewChange, onSortChange}, selectAllVisible, selectModel: vi.fn(), setContextMenu});
  const scroller = document.querySelector<HTMLElement>('[data-catalog-scroller]')!;
  fireEvent.contextMenu(scroller);
  fireEvent.click(screen.getByRole('menuitem', {name: de.emptyMenuImport})); expect(onImport).toHaveBeenCalledOnce();
  fireEvent.contextMenu(scroller); fireEvent.click(screen.getByRole('menuitem', {name: de.selectAllLabel})); expect(selectAllVisible).toHaveBeenCalledOnce();
  fireEvent.contextMenu(scroller); fireEvent.click(screen.getByRole('menuitem', {name: de.emptyMenuView}));
  fireEvent.click(screen.getByRole('menuitemradio', {name: de.viewFolder})); expect(onViewChange).toHaveBeenCalledWith('groupedGrid');
  fireEvent.contextMenu(scroller); fireEvent.click(screen.getByRole('menuitem', {name: de.sortLabel}));
  fireEvent.click(screen.getByRole('menuitemradio', {name: de.sortName})); expect(onSortChange).toHaveBeenCalledWith('name');
  fireEvent.contextMenu(document.querySelector('[data-model-id]')!); expect(setContextMenu).toHaveBeenCalledOnce(); expect(screen.queryByRole('menu')).toBeNull();
});
