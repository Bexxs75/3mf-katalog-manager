import { act, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ModelGrid } from '../components/ModelGrid';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from './UiDensityContext';
import { ModelLayoutProvider } from './ModelLayoutContext';
import { useCatalogStore } from './useCatalogStore';
import { clearModelImages } from './useModelImages';
import { makeModelFile, makeModelFileSummary } from '../test/factories';

// Issue #103 (forum #136): after "Remove from catalog" the other cards must keep their previews.
// The real store and the real grid run against a fake backend that serves summaries (without
// pictures) and pictures per ID, like the desktop commands do.
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
vi.mock('@tauri-apps/plugin-log', () => ({ debug: vi.fn(async () => {}), error: vi.fn(async () => {}), info: vi.fn(async () => {}) }));
vi.mock('../lib/api/diagnostics', () => ({ getVerboseLogging: vi.fn(async () => ({ enabled: false })) }));

const COUNT = 130;
let backend: ReturnType<typeof makeModelFile>[] = [];
let imageDelay: () => Promise<void> = async () => {};
let store!: ReturnType<typeof useCatalogStore>;

function mockBackend() {
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd === 'list_file_summaries') return backend.map(model => makeModelFileSummary(model));
    if (cmd === 'list_file_images') {
      const ids = (args as { ids: string[] }).ids;
      await imageDelay();
      return backend.filter(model => ids.includes(model.id)).map(model => ({ id: model.id, thumbnailImage: `img-${model.id}`, renderSnapshotImage: null, customImage: null }));
    }
    if (cmd === 'list_all_file_tags') return {};
    if (cmd === 'list_folders' || cmd === 'list_tag_counts' || cmd === 'list_trash') return [];
    return undefined;
  });
}

function Harness() {
  store = useCatalogStore({ preselectFirst: false });
  const containerRef = useRef<HTMLDivElement>(null);
  return <LanguageProvider><UiDensityProvider><ModelLayoutProvider>
    <div ref={containerRef} data-catalog-scroller>
      <ModelGrid models={store.models} containerRef={containerRef} selectedId={null} onSelect={vi.fn()} onOpenDetail={vi.fn()} onContextMenu={vi.fn()}
        onToggleFavorite={vi.fn()} selectedForBulk={new Set()} onToggleBulkSelect={vi.fn()} displayPreference="thumbnail" />
    </div>
  </ModelLayoutProvider></UiDensityProvider></LanguageProvider>;
}
const shown = (container: HTMLElement) => [...container.querySelectorAll<HTMLElement>('[data-model-id]')]
  .map(card => ({ id: card.dataset.modelId!, hasImage: card.querySelector('img') !== null }));

const resizeCallbacks = new Set<() => void>();
beforeEach(() => {
  localStorage.clear(); clearModelImages(); imageDelay = async () => {};
  // Fixed geometry like ModelWindow.test: 3 columns, 114px rows, a 400px viewport.
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => 800);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const top = this.dataset.catalogScroller !== undefined ? 0 : -(this.closest<HTMLElement>('[data-catalog-scroller]')?.scrollTop ?? 0);
    return { top, left: 0, width: 800, height: this.dataset.modelId ? 100 : 0, right: 800, bottom: 100 } as DOMRect;
  });
  vi.stubGlobal('ResizeObserver', class {
    constructor(private callback: () => void) { resizeCallbacks.add(callback); }
    observe() {} disconnect() { resizeCallbacks.delete(this.callback); }
  });
  backend = Array.from({ length: COUNT }, (_, i) => makeModelFile({ id: `m${i}`, name: `Model ${i}` }));
  mockBackend();
});
afterEach(() => { vi.restoreAllMocks(); vi.unstubAllGlobals(); resizeCallbacks.clear(); });

const withoutImage = (container: HTMLElement) => shown(container).filter(card => !card.hasImage);
async function scrollTo(container: HTMLElement, top: number) {
  const scroller = container.querySelector<HTMLElement>('[data-catalog-scroller]')!;
  await act(async () => { scroller.scrollTop = top; scroller.dispatchEvent(new Event('scroll')); await new Promise(resolve => requestAnimationFrame(resolve)); });
}
// What App.removeCatalogModels does after the backend call: drop the model locally, then reload.
async function removeFromCatalog(id: string) {
  backend = backend.filter(model => model.id !== id);
  act(() => { store.setModels(models => models.filter(model => model.id !== id)); });
  await act(async () => { await store.refreshFiles(); });
}
async function expectAllPreviews(container: HTMLElement, removedId: string) {
  await waitFor(() => expect(shown(container).length).toBeGreaterThan(10));
  await waitFor(() => expect(shown(container).some(card => card.id === removedId)).toBe(false));
  await waitFor(() => expect(withoutImage(container)).toEqual([]), { timeout: 3000 });
}

describe('previews after removing a model from the catalog (#103)', () => {
  it.each([['without delay', 0], ['with slow image answers', 40]])('keeps the previews of the remaining cards (%s)', async (_label, delay) => {
    imageDelay = () => new Promise(resolve => setTimeout(resolve, delay));
    const { container } = render(<Harness />);
    await waitFor(() => expect(shown(container).length).toBeGreaterThan(10));
    await waitFor(() => expect(withoutImage(container)).toEqual([]), { timeout: 3000 });
    await removeFromCatalog('m2');
    await expectAllPreviews(container, 'm2');
  });

  it('keeps the previews in a scrolled list when a visible model is removed', async () => {
    const { container } = render(<Harness />);
    await scrollTo(container, 1140);
    await waitFor(() => expect(withoutImage(container)).toEqual([]), { timeout: 3000 });
    const target = shown(container)[4].id;
    await removeFromCatalog(target);
    await expectAllPreviews(container, target);
  });

  it('keeps the previews when the removal comes while the first pictures are still on their way', async () => {
    let release!: () => void;
    const gate = new Promise<void>(resolve => { release = resolve; });
    imageDelay = () => gate;
    const { container } = render(<Harness />);
    await waitFor(() => expect(shown(container).length).toBeGreaterThan(10));
    await removeFromCatalog('m2');
    imageDelay = async () => {};
    await act(async () => { release(); await Promise.resolve(); });
    await expectAllPreviews(container, 'm2');
  });

  // Other places reload the list after an action (move, restore from the trash, disk sync, date rename):
  // the list is then often unchanged, so nothing but the cleared picture cache tells the cards to ask again.
  it('asks again for the pictures of all visible cards after a reload that leaves the list unchanged', async () => {
    const { container } = render(<Harness />);
    await waitFor(() => expect(shown(container).length).toBeGreaterThan(10));
    await waitFor(() => expect(withoutImage(container)).toEqual([]), { timeout: 3000 });
    await act(async () => { await store.refreshFiles(); });
    await waitFor(() => expect(withoutImage(container)).toEqual([]), { timeout: 3000 });
    expect(shown(container).length).toBeGreaterThan(10);
  });
});
