import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { ModelLayoutProvider } from '../hooks/ModelLayoutContext';
import { TrashView } from './TrashView';
import { ModelGrid } from './ModelGrid';
import { ModelList } from './ModelList';
import { useRef } from 'react';
import { makeModelFile } from '../test/factories';
import type { ModelFile, ViewMode } from '../types';

// A long trash list with entries that lack their file, thumbnail, size, dimensions or other fields must
// render and scroll to its end without throwing (an exception in a render would end in the crash page).
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue(false) }));
vi.mock('./ModelPreview', () => ({ ModelPreview: () => null }));
vi.mock('../lib/api/files', () => ({ listFileImages: vi.fn().mockResolvedValue([]) }));

let scrollTop = 0;
beforeEach(() => {
  localStorage.clear(); localStorage.setItem('3mf-katalog-language', 'de');
  scrollTop = 0;
  // Rows sit at the scroll offset, like in the real layout, so the catalog window can follow the scroll.
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const top = this.dataset.catalogScroller !== undefined ? 0 : -scrollTop;
    return { top, left: 0, width: 800, height: this.dataset.modelId || this.dataset.cardId ? 100 : 600, right: 800, bottom: top + 600 } as DOMRect;
  });
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, 'scrollTop', 'get').mockImplementation(() => scrollTop);
  vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => window.setTimeout(() => callback(0), 0));
  vi.stubGlobal('cancelAnimationFrame', (handle: number) => window.clearTimeout(handle));
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

const T1 = '2026-12-01T10:00:00Z';
/** Fields the server always sends but may fill with null (or the shape allows to be absent: `?:` in the type). */
const NULLABLE = ['dimensionsMm', 'volumeCm3', 'objectCount', 'plateCount', 'fileModifiedAt', 'estimatedWeightG', 'sliceInfo', 'printInfo', 'costEstimate',
  'lastViewedAt', 'contentHash', 'creator', 'license', 'customImage', 'thumbnailImage', 'renderSnapshotImage', 'sourceUrl', 'sourcePlatform',
  'sourceModelId', 'sourceProfileId', 'queuePosition'];
const ABSENT = ['fileType', 'printDataState', 'printFacts', 'hasThumbnail', 'hasRenderSnapshot', 'plateDimensions', 'desktopTrash', 'keptOnDisk', 'summaryOnly'];
function holey(index: number): ModelFile {
  const copy = { ...makeModelFile({ id: `m${index}`, name: `Modell-${index}.3mf`, path: `/weg/Modell-${index}.3mf`, deletedAt: T1, fileSizeBytes: index % 3 === 0 ? 0 : 1024 }) } as Record<string, unknown>;
  // Every row lacks a different slice of the optional fields.
  NULLABLE.forEach((key, position) => { if ((position + index) % 2 === 0) copy[key] = null; });
  ABSENT.forEach((key, position) => { if ((position + index) % 2 === 0) delete copy[key]; });
  if (index % 5 === 0) { copy.materials = []; copy.tags = []; }
  if (index % 7 === 0) copy.name = `Sehr-${'lang-'.repeat(40)}${index}.3mf`;
  return copy as unknown as ModelFile;
}
const models = Array.from({ length: 62 }, (_, index) => holey(index));

function tree(view: ViewMode) {
  return <LanguageProvider><UiDensityProvider><ModelLayoutProvider>
    <TrashView trashModels={models} selectedId={null} onSelect={vi.fn()} view={view} confirmEmptyTrash={false}
      onConfirmEmptyTrashChange={vi.fn()} onEmptyTrash={vi.fn()} onRestore={vi.fn()} onDeletePermanently={vi.fn()} displayPreference="thumbnail" />
  </ModelLayoutProvider></UiDensityProvider></LanguageProvider>;
}

describe.each(['groupedList', 'grid'] as const)('trash with 62 incomplete entries (%s)', view => {
  it('renders and scrolls to the end without the crash page', async () => {
    const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { container } = render(tree(view));
    const scroller = container.querySelector<HTMLElement>('.overflow-y-auto.overscroll-contain')!;
    for (const top of [0, 500, 1500, 2500, 4000, 100000, 0, 100000]) {
      scrollTop = top;
      await act(async () => { fireEvent.scroll(scroller); await new Promise(resolve => setTimeout(resolve, 5)); });
    }
    // The window followed the scroll: the end of the list is on screen.
    expect(container.querySelector('main')!.textContent).toContain('Modell-61');
    expect(errors.mock.calls.filter(call => /error|warning/i.test(String(call[0])))).toEqual([]);
  });
});

const noop = { selectedId: null, onSelect: vi.fn(), onOpenDetail: vi.fn(), onContextMenu: vi.fn(), onToggleFavorite: vi.fn(), selectedForBulk: new Set<string>(), onToggleBulkSelect: vi.fn(), displayPreference: 'thumbnail' as const };
function Catalog({ list }: { list: boolean }) {
  const containerRef = useRef<HTMLDivElement>(null);
  return <LanguageProvider><UiDensityProvider><ModelLayoutProvider>
    <div ref={containerRef} data-catalog-scroller>
      {list ? <ModelList {...noop} models={models} containerRef={containerRef} /> : <ModelGrid {...noop} models={models} containerRef={containerRef} />}
    </div>
  </ModelLayoutProvider></UiDensityProvider></LanguageProvider>;
}
describe.each([true, false])('catalog scroller with 62 incomplete models (list: %s)', list => {
  it('reaches the end of the list and back without an exception', async () => {
    const { container } = render(<Catalog list={list} />);
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 5)); });
    const scroller = container.querySelector<HTMLElement>('[data-catalog-scroller]')!;
    // A browser never scrolls past the end: 62 rows of 100px, or 21 grid rows of 114px, less the 600px viewport.
    const end = list ? 5600 : 1794;
    for (const top of [0, 800, end, end, 0, end]) {
      scrollTop = top;
      await act(async () => { fireEvent.scroll(scroller); await new Promise(resolve => setTimeout(resolve, 5)); });
    }
    expect(scroller.textContent).toContain('Modell-61');
  });
});
