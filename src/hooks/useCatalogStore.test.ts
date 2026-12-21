import { describe, expect, it, vi, beforeEach } from 'vitest';
import { renderHook, act, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { useFileImport } from './useFileImport';
import { importResult } from '../test/importFixtures';
import { useCatalogStore } from './useCatalogStore';
import { makeModelFile, makeModelFileSummary } from '../test/factories';
import * as filesApi from '../lib/api/files';

const events = vi.hoisted(() => ({ handlers: {} as Record<string, (event: {payload: unknown}) => void> }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn((name, cb) => { events.handlers[name] = cb; return Promise.resolve(() => {}); }) }));
vi.mock('@tauri-apps/api/webview', () => ({ getCurrentWebview: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }) }));

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

// Individual filesApi functions are spies that pass through to the real
// implementation by default; tests make them fail on purpose.
vi.mock('../lib/api/files', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/api/files')>();
  return Object.fromEntries(
    Object.entries(actual).map(([key, value]) => [key, typeof value === 'function' ? vi.fn(value) : value]),
  );
});

function createDeferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

// Projects full ModelFile fixtures onto summaries and also serves
// list_files_by_ids for lazy loading.
function mockInitialLoad(models = [makeModelFile({ id: 'm1' })]) {
  vi.mocked(invoke).mockImplementation((cmd: string, args?: unknown) => {
    if (cmd === 'list_file_summaries') return Promise.resolve(models.map((m) => makeModelFileSummary(m)));
    // Tags from the full fixtures so the merged state is correct.
    if (cmd === 'list_all_file_tags') {
      const byFile: Record<string, string[]> = {};
      for (const m of models) if (m.tags.length > 0) byFile[m.id] = m.tags;
      return Promise.resolve(byFile);
    }
    if (cmd === 'list_files_by_ids') {
      const ids = ((args as { ids?: string[] } | undefined)?.ids) ?? [];
      return Promise.resolve(models.filter((m) => ids.includes(m.id)));
    }
    if (cmd === 'list_folders') return Promise.resolve([]);
    if (cmd === 'list_tag_counts') return Promise.resolve([]);
    if (cmd === 'list_trash') return Promise.resolve([]);
    return Promise.resolve(undefined);
  });
}

function callCount(cmd: string) {
  return vi.mocked(invoke).mock.calls.filter(([c]) => c === cmd).length;
}

beforeEach(() => {
  localStorage.clear();
  vi.mocked(invoke).mockReset();
  // Only clear, not reset: the passthrough to the real implementation stays.
  vi.clearAllMocks();
});

describe('useCatalogStore', () => {
  it('marks list summaries as summary-only until the full record is loaded', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', sliceInfo: { totalWeightG: 5, plates: [] } })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    expect(result.current.models[0].summaryOnly).toBe(true);
    expect(result.current.models[0].sliceInfo).toBeNull();
    act(() => result.current.ensureFullModel('m1'));
    await waitFor(() => expect(result.current.models[0].sliceInfo).not.toBeNull());
    expect(result.current.models[0].summaryOnly).toBeFalsy();
  });

  it('does not automatically select or queue an interrupted STEP preview, but permits a click', async () => {
    localStorage.setItem('3mf-katalog-preview-attempt:m1', '1');
    mockInitialLoad([makeModelFile({ id: 'm1', path: '/cat/model.step' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    expect(result.current.selectedId).toBeNull();
    expect(result.current.pendingSnapshotIds).toEqual([]);
    act(() => result.current.selectModel('m1'));
    expect(result.current.selectedId).toBe('m1');
  });

  it('loads models on mount and selects the first one', async () => {
    mockInitialLoad();
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    expect(result.current.selectedId).toBe('m1');
  });

  it('loads models on mount without selecting one when preselection is off', async () => {
    mockInitialLoad();
    const { result } = renderHook(() => useCatalogStore({ preselectFirst: false }));
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    expect(result.current.selectedId).toBeNull();
  });

  it('preserves disk timestamps and nulls when embedding summaries', async () => {
    const fileModifiedAt = '2023-11-14T22:13:20+00:00';
    mockInitialLoad([
      makeModelFile({ id: 'dated', fileModifiedAt }),
      makeModelFile({ id: 'missing', fileModifiedAt: null }),
    ]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    expect(result.current.models.find((m) => m.id === 'dated')?.fileModifiedAt).toBe(fileModifiedAt);
    expect(result.current.models.find((m) => m.id === 'missing')?.fileModifiedAt).toBeNull();
  });

  it('keeps the print facts of the list summary and leaves them out for a file without any', async () => {
    const printFacts = { printerModel: 'Test Printer', layerHeightMm: 0.2, plateCount: 2, colors: ['#ff0000'] };
    mockInitialLoad([makeModelFile({ id: 'with', printFacts }), makeModelFile({ id: 'without' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    expect(result.current.models.find((m) => m.id === 'with')?.printFacts).toEqual(printFacts);
    expect(result.current.models.find((m) => m.id === 'without')?.printFacts).toBeUndefined();
  });

  it('togglePrintStatus flips status and clears queuePosition when marking printed', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', printStatus: 'not_printed', queuePosition: 2 })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    act(() => result.current.togglePrintStatus('m1'));
    expect(result.current.models[0].printStatus).toBe('printed');
    expect(result.current.models[0].queuePosition).toBeNull();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith('set_print_status', { fileId: 'm1', status: 'printed' }),
    );
  });

  it('merges the bulk tags aggregate into summary-derived models so tag filtering works for never-opened models', async () => {
    // Summaries have no tags; without the merge via list_all_file_tags the
    // tag filter would find nothing.
    mockInitialLoad([
      makeModelFile({ id: 'm1', tags: ['vase'] }),
      makeModelFile({ id: 'm2', tags: ['red'] }),
    ]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));

    const m1 = result.current.models.find((m) => m.id === 'm1');
    const m2 = result.current.models.find((m) => m.id === 'm2');
    expect(m1?.tags).toEqual(['vase']);
    expect(m2?.tags).toEqual(['red']);

    const { filterAndSortModels } = await import('../lib/catalogFilters');
    const filtered = filterAndSortModels(result.current.models, [], {
      activeFolderId: 'all', activeTag: 'vase', query: '', sort: 'name',
    });
    expect(filtered.map((m) => m.id)).toEqual(['m1']);
  });

  it('toggleFavorite flips favorite and persists it', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    act(() => result.current.toggleFavorite('m1'));
    expect(result.current.models[0].favorite).toBe(true);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('set_favorite', { fileId: 'm1', favorite: true }));
  });

  it('addTag appends locally then persists', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', tags: [] })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    act(() => result.current.addTag('m1', 'red'));
    expect(result.current.models[0].tags).toEqual(['red']);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_tag', { fileId: 'm1', tag: 'red' }));
  });

  it('addTag stores a translated auto tag name as the canonical tag', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', tags: [] })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    act(() => result.current.addTag('m1', 'Multipart'));
    expect(result.current.models[0].tags).toEqual(['mehrteilig']);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_tag', { fileId: 'm1', tag: 'mehrteilig' }));
  });

  it('an addTag kept from before a removal still re-adds the removed tag', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', tags: ['miniatur'] })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    const keptAddTag = result.current.addTag;
    act(() => result.current.removeTag('m1', 'miniatur'));
    expect(result.current.models[0].tags).toEqual([]);
    act(() => keptAddTag('m1', 'miniatur'));
    expect(result.current.models[0].tags).toEqual(['miniatur']);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('add_tag', { fileId: 'm1', tag: 'miniatur' }));
  });

  it('addTag does nothing if the model already has the canonical tag', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', tags: ['mehrteilig'] })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    act(() => result.current.addTag('m1', 'multipart'));
    expect(result.current.models[0].tags).toEqual(['mehrteilig']);
    expect(invoke).not.toHaveBeenCalledWith('add_tag', expect.anything());
  });

  it('renameFile updates the local name only after the backend call resolves', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', name: 'alt.3mf', path: '/models/Deko/alt.3mf' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));

    let resolveRename: () => void = () => {};
    vi.mocked(invoke).mockImplementationOnce(
      () => new Promise<void>((resolve) => { resolveRename = resolve; }),
    );

    let pending: Promise<void>;
    act(() => {
      pending = result.current.renameFile('m1', 'neu.3mf');
    });
    // Not optimistic: the name must not have changed yet
    // while the backend call is still running.
    expect(result.current.models[0].name).toBe('alt.3mf');

    await act(async () => {
      resolveRename();
      await pending;
    });
    expect(result.current.models[0].name).toBe('neu.3mf');
    // The detail panel reads the path: it must not keep the old file name next to the new title.
    expect(result.current.models[0].path).toBe('/models/Deko/neu.3mf');
    expect(invoke).toHaveBeenCalledWith('rename_file', { fileId: 'm1', name: 'neu.3mf' });
  });

  it('renameFile rejects and leaves the local name unchanged when the backend call fails', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', name: 'alt.3mf' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));

    vi.mocked(invoke).mockRejectedValueOnce(new Error('Zieldatei existiert bereits'));

    await expect(result.current.renameFile('m1', 'neu.3mf')).rejects.toThrow('Zieldatei existiert bereits');
    expect(result.current.models[0].name).toBe('alt.3mf');
  });

  it('deleteModel removes it locally, clears selection, and refreshes side lists', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.selectedId).toBe('m1'));
    await act(async () => result.current.deleteModel('m1'));
    expect(result.current.models).toEqual([]);
    expect(result.current.selectedId).toBeNull();
    expect(invoke).toHaveBeenCalledWith('delete_file', { fileId: 'm1' });
  });

  it('applyLocalDeletion filters models and clears selection when affected', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    act(() => result.current.setSelectedId('m1'));
    act(() => result.current.applyLocalDeletion(['m1']));
    expect(result.current.models.map((m) => m.id)).toEqual(['m2']);
    expect(result.current.selectedId).toBeNull();
  });

  it('reorderQueue only sends updates for models whose position actually changed', async () => {
    mockInitialLoad([
      makeModelFile({ id: 'm1', queuePosition: 1 }),
      makeModelFile({ id: 'm2', queuePosition: 2 }),
      makeModelFile({ id: 'm3', queuePosition: 3 }),
    ]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(3));
    act(() => result.current.reorderQueue(['m1', 'm3', 'm2']));
    expect(result.current.models.map((m) => m.queuePosition)).toEqual([1, 3, 2]);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith('reorder_queue', {
        updates: [
          { fileId: 'm3', position: 2 },
          { fileId: 'm2', position: 3 },
        ],
      }),
    );
  });

  it('reorderQueue sends nothing when the order is unchanged', async () => {
    mockInitialLoad([
      makeModelFile({ id: 'm1', queuePosition: 1 }),
      makeModelFile({ id: 'm2', queuePosition: 2 }),
    ]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    act(() => result.current.reorderQueue(['m1', 'm2']));
    expect(callCount('reorder_queue')).toBe(0);
  });

  it('refetchAfterPartialDelete reloads the list from the backend instead of filtering locally', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    act(() => result.current.setSelectedId('m1'));
    // delete_files may have silently skipped individual IDs - the backend
    // still reports both models here, local filtering would have wrongly
    // removed m1.
    await act(async () => { await result.current.refetchAfterPartialDelete(['m1']); });
    await waitFor(() => expect(callCount('list_file_summaries')).toBe(2));
    expect(result.current.models.map((m) => m.id)).toEqual(['m1', 'm2']);
    expect(result.current.selectedId).toBeNull();
  });

  it('refetchAfterPartialDelete resolves with the reloaded models so callers can see what survived', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    let reloaded: { id: string }[] = [];
    await act(async () => { reloaded = await result.current.refetchAfterPartialDelete(['m1']); });
    expect(reloaded.map((m) => m.id)).toEqual(['m1', 'm2']);
  });

  it('refetchAfterPartialDelete keeps the selection when the selected model was not affected', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    act(() => result.current.setSelectedId('m2'));
    await act(async () => { await result.current.refetchAfterPartialDelete(['m1']); });
    await waitFor(() => expect(callCount('list_file_summaries')).toBe(2));
    expect(result.current.selectedId).toBe('m2');
  });

  it('mergeImported appends the imported models, selects the last one and refreshes side lists', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    const before = {
      folders: callCount('list_folders'),
      tags: callCount('list_tag_counts'),
    };
    act(() =>
      result.current.mergeImported({
        imported: [makeModelFile({ id: 'm2' }), makeModelFile({ id: 'm3' })],
        duplicateCount: 0,
      }),
    );
    expect(result.current.models.map((m) => m.id)).toEqual(['m1', 'm2', 'm3']);
    expect(result.current.selectedId).toBe('m3');
    await waitFor(() => {
      expect(callCount('list_folders')).toBe(before.folders + 1);
      expect(callCount('list_tag_counts')).toBe(before.tags + 1);
    });
  });

  it('mergeImported does not add a model that is already in the list', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(2));
    act(() => result.current.mergeImported({ imported: [makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })], duplicateCount: 0 }));
    expect(result.current.models.map((m) => m.id)).toEqual(['m1', 'm2']);
  });

  it('pendingSnapshotIds lists models without a render snapshot and skipSnapshot removes them', async () => {
    // The summary already carries the snapshot, m2 doesn't need a new one.
    mockInitialLoad([
      makeModelFile({ id: 'm1', renderSnapshotImage: null }),
      makeModelFile({ id: 'm2', renderSnapshotImage: 'data:image/png;base64,xx' }),
      makeModelFile({ id: 'm3', renderSnapshotImage: null }),
    ]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(3));
    expect(result.current.pendingSnapshotIds).toEqual(['m1', 'm3']);

    act(() => result.current.skipSnapshot('m1'));
    expect(result.current.pendingSnapshotIds).toEqual(['m3']);
  });

  it('Finding 1 + Bugfix 2026-09-20: a saved snapshot is reported by the summary without loading its bytes', async () => {
    // Image presence prevents redundant background rendering before lazy image loading.
    mockInitialLoad([makeModelFile({ id: 'm1', renderSnapshotImage: 'data:image/png;base64,yy' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));

    expect(result.current.models[0].renderSnapshotImage).toBeNull();
    expect(result.current.models[0].hasRenderSnapshot).toBe(true);
    expect(result.current.pendingSnapshotIds).toEqual([]);
  });

  it('Bugfix 2026-09-20: creator is populated straight from the summary, not hardcoded to null', async () => {
    // creator must already come from the summary, otherwise searching by creator finds nothing.
    mockInitialLoad([makeModelFile({ id: 'm1', creator: 'CarlFromUp' })]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));

    expect(result.current.models[0].creator).toBe('CarlFromUp');
  });

  it('maps lastViewedAt and contentHash from the catalog summaries', async () => {
    mockInitialLoad([
      makeModelFile({ id: 'm1', lastViewedAt: '2026-09-24T08:00:00+00:00', contentHash: 'abc' }),
    ]);
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    expect(result.current.models[0].lastViewedAt).toBe('2026-09-24T08:00:00+00:00');
    expect(result.current.models[0].contentHash).toBe('abc');
  });

  it('addToQueue stores the returned position', async () => {
    mockInitialLoad([makeModelFile({ id: 'm1', queuePosition: null })]);
    vi.mocked(invoke).mockImplementation((cmd: string) => {
      if (cmd === 'add_to_queue') return Promise.resolve(1);
      return mockInitialLoadResolver(cmd);
    });
    function mockInitialLoadResolver(cmd: string) {
      if (cmd === 'list_file_summaries') {
        return Promise.resolve([makeModelFileSummary({ id: 'm1', queuePosition: null })]);
      }
      return Promise.resolve([]);
    }
    const { result } = renderHook(() => useCatalogStore());
    await waitFor(() => expect(result.current.models).toHaveLength(1));
    await act(async () => result.current.addToQueue('m1'));
    expect(result.current.models[0].queuePosition).toBe(1);
  });

  // Resync after ALL overlapping calls for the same field+ID have settled
  // (see comment in useCatalogStore).
  describe('M-03: mutation resync on settle', () => {
    it('resyncs the favorite flag from the backend if the call fails', async () => {
      vi.mocked(filesApi.setFavorite).mockRejectedValueOnce(new Error('db locked'));
      mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const initialFavorite = result.current.models[0].favorite;
      // The backend keeps the original value - listFilesByIds() returns
      // it unchanged on resync.
      vi.mocked(filesApi.listFilesByIds).mockResolvedValueOnce([
        { ...result.current.models[0], favorite: initialFavorite },
      ]);

      act(() => {
        result.current.toggleFavorite(modelId);
      });
      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(!initialFavorite);

      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(initialFavorite);
      expect(filesApi.listFilesByIds).toHaveBeenCalledWith([modelId]);
    });

    it('resyncs the print status from the backend if the call fails', async () => {
      vi.mocked(filesApi.setPrintStatus).mockRejectedValueOnce(new Error('db locked'));
      mockInitialLoad([makeModelFile({ id: 'm1', printStatus: 'not_printed' })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const initial = result.current.models[0];
      vi.mocked(filesApi.listFilesByIds).mockResolvedValueOnce([{ ...initial, printStatus: 'not_printed' }]);

      act(() => {
        result.current.togglePrintStatus(modelId);
      });
      expect(result.current.models.find((m) => m.id === modelId)?.printStatus).toBe('printed');

      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(result.current.models.find((m) => m.id === modelId)?.printStatus).toBe('not_printed');
      expect(filesApi.listFilesByIds).toHaveBeenCalledWith([modelId]);
    });

    it('resyncs tags from the backend if addTag fails', async () => {
      vi.mocked(filesApi.addTag).mockRejectedValueOnce(new Error('db locked'));
      mockInitialLoad([makeModelFile({ id: 'm1', tags: [] })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const initial = result.current.models[0];
      vi.mocked(filesApi.listFilesByIds).mockResolvedValueOnce([{ ...initial, tags: [] }]);

      act(() => {
        result.current.addTag(modelId, 'red');
      });
      expect(result.current.models.find((m) => m.id === modelId)?.tags).toEqual(['red']);

      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(result.current.models.find((m) => m.id === modelId)?.tags).toEqual([]);
      expect(filesApi.listFilesByIds).toHaveBeenCalledWith([modelId]);
    });

    it('resyncs queue order from the backend when reorderQueue fails', async () => {
      vi.mocked(filesApi.reorderQueue).mockRejectedValueOnce(new Error('db locked'));
      mockInitialLoad([
        makeModelFile({ id: 'm1', queuePosition: 1 }),
        makeModelFile({ id: 'm2', queuePosition: 2 }),
      ]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(2));

      act(() => {
        result.current.reorderQueue(['m2', 'm1']);
      });
      expect(result.current.models.map((m) => m.queuePosition)).toEqual([2, 1]);

      await waitFor(() => {
        // Once on load, once for the resync.
        expect(callCount('list_file_summaries')).toBe(2);
      });
    });

    it('calls the backend in user-triggered order for sequential successful toggles', async () => {
      vi.mocked(filesApi.setFavorite).mockResolvedValue(undefined);
      mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const initial = result.current.models[0];
      // Mock resync values one after another per click: a resync can already
      // settle in the same act(), a constant value would be wrong then.
      vi.mocked(filesApi.listFilesByIds)
        .mockResolvedValueOnce([{ ...initial, favorite: true }]) // after A
        .mockResolvedValueOnce([{ ...initial, favorite: false }]) // after B
        .mockResolvedValueOnce([{ ...initial, favorite: true }]); // after C

      // Each click in its own act() - a real re-render in between,
      // just like three user clicks separated in time.
      await act(async () => {
        result.current.toggleFavorite(modelId); // A
      });
      await act(async () => {
        result.current.toggleFavorite(modelId); // B
      });
      await act(async () => {
        result.current.toggleFavorite(modelId); // C
      });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
        await Promise.resolve();
      });

      const calls = vi.mocked(filesApi.setFavorite).mock.calls;
      expect(calls.map((c) => c[0])).toEqual([modelId, modelId, modelId]);
      expect(calls.map((c) => c[1])).toEqual([true, false, true]); // A, B, C alternieren korrekt
    });

    it('ends up matching the backend when two overlapping calls both fail', async () => {
      const deferredA = createDeferred<void>();
      const deferredB = createDeferred<void>();
      vi.mocked(filesApi.setFavorite)
        .mockReturnValueOnce(deferredA.promise as Promise<void>)
        .mockReturnValueOnce(deferredB.promise as Promise<void>);

      mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const backendValue = result.current.models[0].favorite; // the backend NEVER changes successfully in this test.
      vi.mocked(filesApi.listFilesByIds).mockResolvedValue([{ ...result.current.models[0], favorite: backendValue }]);

      await act(async () => {
        result.current.toggleFavorite(modelId); // A: pending
      });
      await act(async () => {
        result.current.toggleFavorite(modelId); // B: pending, newer generation
      });

      // B (newest call) fails first.
      await act(async () => {
        deferredB.reject(new Error('db locked'));
        await Promise.resolve();
        await Promise.resolve();
      });
      // A (older call) ALSO fails AFTERWARDS - a plain generation counter
      // would ignore this error and wrongly leave the UI in a successful
      // state the backend never had.
      await act(async () => {
        deferredA.reject(new Error('db locked'));
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(backendValue);
    });

    it('keeps the latest successful value when an older overlapping call fails later', async () => {
      const deferredA = createDeferred<void>();
      vi.mocked(filesApi.setFavorite)
        .mockReturnValueOnce(deferredA.promise as Promise<void>) // A: stays pending, fails later
        .mockResolvedValueOnce(undefined); // C: erfolgreich

      mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      vi.mocked(filesApi.listFilesByIds).mockResolvedValue([{ ...result.current.models[0], favorite: true }]);

      await act(async () => {
        result.current.toggleFavorite(modelId); // A: pending (false -> true)
      });
      await act(async () => {
        result.current.toggleFavorite(modelId); // C: succeeds (true -> false -> ... see assignment above, final value determined by resync)
      });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });

      // A now fails late - C has already completed successfully.
      await act(async () => {
        deferredA.reject(new Error('db locked'));
        await Promise.resolve();
        await Promise.resolve();
      });

      // In the end the backend state always determines the UI.
      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(true);
    });

    it('does not let a stale, slow resync overwrite a newer resync that already completed', async () => {
      // Race: resync R1 after A hangs, meanwhile B including resync R2
      // runs to completion. The late R1 must not overwrite R2 (epoch).
      vi.mocked(filesApi.setFavorite).mockResolvedValue(undefined);
      const deferredResyncR1 = createDeferred<import('../types').ModelFile[]>();
      mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const initial = result.current.models[0];

      // R1 (resync after A) hangs for now.
      vi.mocked(filesApi.listFilesByIds).mockReturnValueOnce(deferredResyncR1.promise);

      await act(async () => {
        result.current.toggleFavorite(modelId); // A: triggers setFavorite and then R1 (R1 hangs)
        await Promise.resolve();
        await Promise.resolve();
      });

      // R2 (resync after B) delivers the new, correct state right away.
      vi.mocked(filesApi.listFilesByIds).mockResolvedValueOnce([{ ...initial, favorite: false }]);
      await act(async () => {
        result.current.toggleFavorite(modelId); // B: its own, fully completed mutation incl. R2
        await Promise.resolve();
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(false);

      // R1 finally delivers its LONG OUTDATED state - must NOT overwrite
      // the correct state already set by R2.
      await act(async () => {
        deferredResyncR1.resolve([{ ...initial, favorite: true }]);
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(false);
    });

    it('Finding 3: a stale, slow ensureFullModel fetch does not overwrite a newer mutation resync', async () => {
      // ensureFullModel() hangs, meanwhile a mutation including resync runs
      // through. The late fetch result must not undo it.
      vi.mocked(filesApi.setFavorite).mockResolvedValue(undefined);
      mockInitialLoad([makeModelFile({ id: 'm1', favorite: false })]);
      const { result } = renderHook(() => useCatalogStore());
      await waitFor(() => expect(result.current.models).toHaveLength(1));
      const modelId = result.current.models[0].id;
      const initial = result.current.models[0];

      const deferredFetchA = createDeferred<import('../types').ModelFile[]>();
      // 1st call of listFilesByIds: ensureFullModel's fetch A - hangs.
      vi.mocked(filesApi.listFilesByIds).mockReturnValueOnce(deferredFetchA.promise);

      await act(async () => {
        result.current.ensureFullModel(modelId); // startet Fetch A (haengt)
        await Promise.resolve();
      });

      // 2nd call of listFilesByIds: the M-03 resync of toggleFavorite -
      // delivers the new, correct state right away (favorite: true).
      vi.mocked(filesApi.listFilesByIds).mockResolvedValueOnce([{ ...initial, favorite: true }]);
      await act(async () => {
        result.current.toggleFavorite(modelId); // completes fully including its own resync
        await Promise.resolve();
        await Promise.resolve();
        await Promise.resolve();
      });
      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(true);

      // Fetch A finally delivers its LONG OUTDATED state
      // (favorite: false, as before the mutation) - must NOT overwrite the
      // already correctly resynced state.
      await act(async () => {
        deferredFetchA.resolve([{ ...initial, favorite: false }]);
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(result.current.models.find((m) => m.id === modelId)?.favorite).toBe(true);
    });
  });
});
it('restores snapshot presence after a failed save is reconciled with the database', async () => {
  mockInitialLoad([makeModelFile({ id: 'snapshot-failure' })]);
  vi.mocked(filesApi.setRenderSnapshot).mockRejectedValueOnce(new Error('save failed'));
  const log = vi.spyOn(console, 'error').mockImplementation(() => {});
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  act(() => result.current.captureRenderSnapshot('snapshot-failure', 'test'));
  expect(result.current.models[0].hasRenderSnapshot).toBe(true);
  await waitFor(() => expect(result.current.models[0].hasRenderSnapshot).toBe(false));
  expect(result.current.models[0].renderSnapshotImage).toBeNull();
  log.mockRestore();
});

it('supplies card material and weight on initial load, detail selection, refresh and restore', async () => {
  const model = makeModelFile({ id: 'm1', materials: [{name: 'Kirschrot', displayColor: '#ff0000'}], estimatedWeightG: 30.46, weightSource: 'slicer' });
  mockInitialLoad([model]);
  vi.mocked(filesApi.listFilesByIds).mockResolvedValue([model]);
  const { result } = renderHook(() => useCatalogStore({preselectFirst: false}));
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  const check = () => expect(result.current.models[0]).toMatchObject({materials: model.materials, estimatedWeightG: 30.46, weightSource: 'slicer'});
  check();
  act(() => result.current.selectModel('m1'));
  await waitFor(() => expect(filesApi.listFilesByIds).toHaveBeenCalledWith(['m1']));
  check();
  await act(() => result.current.refreshFiles());
  check();
  await act(() => result.current.restoreModel('m1'));
  await waitFor(check);
});

it('distinguishes the initial load from an actually empty catalog', async () => {
  mockInitialLoad([]);
  const pending = createDeferred<ReturnType<typeof makeModelFileSummary>[]>();
  vi.mocked(filesApi.listFileSummaries).mockReturnValueOnce(pending.promise);
  const {result} = renderHook(() => useCatalogStore());
  expect(result.current.initialLoading).toBe(true);
  expect(result.current.models).toEqual([]);
  await act(async () => pending.resolve([]));
  expect(result.current.initialLoading).toBe(false);
  expect(result.current.initialLoadFailed).toBe(false);
  expect(result.current.models).toEqual([]);
});

it('recovers from a failed initial load after a successful refresh', async () => {
  mockInitialLoad();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  vi.mocked(filesApi.listFileSummaries).mockRejectedValueOnce(new Error('unavailable'));
  const {result} = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.initialLoading).toBe(false));
  expect(result.current.initialLoadFailed).toBe(true);
  await act(async () => { await result.current.refreshFiles(); });
  expect(result.current.initialLoadFailed).toBe(false);
  expect(result.current.models).toHaveLength(1);
});

it('carries platform and IDs from the summaries into the loaded models', async () => {
  mockInitialLoad([
    makeModelFile({ id: 'm1', sourcePlatform: 'makerworld', sourceModelId: 'USfa963547e39de4', sourceProfileId: '1067399466' }),
    makeModelFile({ id: 'm2' }),
  ]);
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(2));
  const [withSource, without] = result.current.models;
  expect([withSource.sourcePlatform, withSource.sourceModelId, withSource.sourceProfileId])
    .toEqual(['makerworld', 'USfa963547e39de4', '1067399466']);
  expect([without.sourcePlatform, without.sourceModelId, without.sourceProfileId]).toEqual([null, null, null]);
});

it('saves a selection in one command and keeps licenses unchanged on failure', async () => {
  const models = [makeModelFile({ id: 'm1', license: 'personal' }), makeModelFile({ id: 'm2', license: null })];
  mockInitialLoad(models);
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  let fail = false;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === 'set_license') {
      if (fail) throw new Error('Disk full');
      const { fileIds, license } = args as { fileIds: string[]; license: string | null };
      models.forEach(model => { if (fileIds.includes(model.id)) model.license = license; });
      return;
    }
    return fallback(command, args);
  });
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(2));
  expect(result.current.models[0].license).toBe('personal');
  await act(async () => result.current.setModelLicenses(['m1', 'm2'], 'cc0'));
  expect(invoke).toHaveBeenCalledWith('set_license', { fileIds: ['m1', 'm2'], license: 'cc0' });
  expect(result.current.models.map(model => model.license)).toEqual(['cc0', 'cc0']);
  expect(callCount('list_file_summaries')).toBe(1);
  fail = true;
  await act(async () => {
    await expect(result.current.setModelLicenses(['m1', 'm2'], 'personal')).rejects.toThrow('Disk full');
  });
  expect(result.current.models.map(model => model.license)).toEqual(['cc0', 'cc0']);
  expect(callCount('list_file_summaries')).toBe(1);
});

it.each([false, true])('reconciles overlapping license writes (newer finishes first: %s)', async newerFirst => {
  const backend = makeModelFile({ id: 'm1', license: 'personal' });
  mockInitialLoad([backend]);
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  const older = createDeferred<void>();
  const newer = createDeferred<void>();
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command === 'set_license') {
      const license = (args as { license: string }).license;
      backend.license = license;
      return license === 'cc0' ? older.promise : newer.promise;
    }
    return fallback(command, args);
  });
  const { result } = renderHook(() => useCatalogStore({ preselectFirst: false }));
  await waitFor(() => expect(result.current.initialLoading).toBe(false));
  let first!: Promise<void>;
  let second!: Promise<void>;
  act(() => {
    first = result.current.setModelLicenses(['m1'], 'cc0');
    second = result.current.setModelLicenses(['m1'], 'own');
  });
  await act(async () => {
    (newerFirst ? newer : older).resolve();
    await (newerFirst ? second : first);
  });
  expect(callCount('list_file_summaries')).toBe(1);
  await act(async () => {
    (newerFirst ? older : newer).resolve();
    await (newerFirst ? first : second);
  });
  expect(result.current.models[0].license).toBe('own');
  expect(callCount('list_file_summaries')).toBe(2);
});

it('keeps disjoint concurrent license saves local', async () => {
  mockInitialLoad([makeModelFile({ id: 'm1' }), makeModelFile({ id: 'm2' })]);
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  const saved = createDeferred<void>();
  vi.mocked(invoke).mockImplementation((command, args) =>
    command === 'set_license' ? saved.promise : fallback(command, args));
  const { result } = renderHook(() => useCatalogStore({ preselectFirst: false }));
  await waitFor(() => expect(result.current.initialLoading).toBe(false));
  let first!: Promise<void>;
  let second!: Promise<void>;
  act(() => {
    first = result.current.setModelLicenses(['m1'], 'cc0');
    second = result.current.setModelLicenses(['m2'], 'personal');
  });
  await act(async () => {
    saved.resolve();
    await Promise.all([first, second]);
  });
  expect(result.current.models.map(model => model.license)).toEqual(['cc0', 'personal']);
  expect(callCount('list_file_summaries')).toBe(1);
});

it('ignores an old license reconciliation when another save starts during its read', async () => {
  mockInitialLoad([makeModelFile({ id: 'm1', license: 'personal' })]);
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  const older = createDeferred<void>();
  const newer = createDeferred<void>();
  const staleRead = createDeferred<ReturnType<typeof makeModelFileSummary>[]>();
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command === 'set_license') {
      const license = (args as { license: string }).license;
      return license === 'cc0' ? older.promise : license === 'own' ? newer.promise : Promise.resolve();
    }
    return fallback(command, args);
  });
  const { result } = renderHook(() => useCatalogStore({ preselectFirst: false }));
  await waitFor(() => expect(result.current.initialLoading).toBe(false));
  let first!: Promise<void>;
  let second!: Promise<void>;
  act(() => {
    first = result.current.setModelLicenses(['m1'], 'cc0');
    second = result.current.setModelLicenses(['m1'], 'own');
  });
  await act(async () => { older.resolve(); await first; });
  vi.mocked(invoke).mockImplementation((command, args) =>
    command === 'list_file_summaries' ? staleRead.promise : command === 'set_license' ? Promise.resolve() : fallback(command, args));
  await act(async () => { newer.resolve(); });
  await act(async () => { await result.current.setModelLicenses(['m1'], 'commercial'); });
  await act(async () => {
    staleRead.resolve([makeModelFileSummary({ id: 'm1', license: 'own' })]);
    await second;
  });
  expect(result.current.models[0].license).toBe('commercial');
  expect(callCount('list_file_summaries')).toBe(2);
});

it('keeps captured bytes out of state and completes without a full-model resync', async () => {
  mockInitialLoad();
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  await act(async () => { result.current.captureRenderSnapshot('m1', 'snapshot'); });
  expect(result.current.pendingSnapshotIds).toEqual([]);
  expect(result.current.models[0].hasRenderSnapshot).toBe(true);
  expect(result.current.models[0].renderSnapshotImage).toBeNull();
  expect(filesApi.listFilesByIds).not.toHaveBeenCalled();
});

it.each(['before', 'during', 'after'])('preserves snapshot presence when a detail fetch starts %s saving', async timing => {
  mockInitialLoad();
  const details = createDeferred<ReturnType<typeof makeModelFile>[]>();
  const save = createDeferred<void>();
  vi.mocked(filesApi.listFilesByIds).mockReturnValueOnce(details.promise);
  vi.mocked(filesApi.setRenderSnapshot).mockReturnValueOnce(save.promise);
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  if (timing === 'before') act(() => result.current.ensureFullModel('m1'));
  act(() => result.current.captureRenderSnapshot('m1', 'snapshot'));
  if (timing === 'during') act(() => result.current.ensureFullModel('m1'));
  await act(async () => { save.resolve(); });
  if (timing === 'after') act(() => result.current.ensureFullModel('m1'));
  await act(async () => { details.resolve([makeModelFile({id: 'm1',
    renderSnapshotImage: timing === 'after' ? 'data:image/png;base64,snapshot' : null })]); });
  expect(result.current.models[0].hasRenderSnapshot).toBe(true);
  expect(result.current.pendingSnapshotIds).toEqual([]);
  if (timing === 'after') expect(result.current.models[0].renderSnapshotImage).toBe('data:image/png;base64,snapshot');
});

it.each([false, true])('keeps the latest successful snapshot save (newer finishes first: %s)', async newerFirst => {
  mockInitialLoad();
  const first = createDeferred<void>();
  const second = createDeferred<void>();
  vi.mocked(filesApi.setRenderSnapshot).mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  act(() => { result.current.captureRenderSnapshot('m1', 'one'); result.current.captureRenderSnapshot('m1', 'two'); });
  const failFirst = () => act(async () => { first.reject(new Error('save failed')); });
  const succeedSecond = () => act(async () => { second.resolve(); });
  if (newerFirst) { await succeedSecond(); await failFirst(); }
  else { await failFirst(); await succeedSecond(); }
  expect(filesApi.listFilesByIds).not.toHaveBeenCalled();
  expect(result.current.models[0].hasRenderSnapshot).toBe(true);
  expect(result.current.skippedSnapshotIds.has('m1')).toBe(false);
  expect(result.current.pendingSnapshotIds).toEqual([]);
});

it.each([false, true])('reconciles the latest failed snapshot save (newer finishes first: %s)', async newerFirst => {
  mockInitialLoad();
  const first = createDeferred<void>();
  const second = createDeferred<void>();
  vi.mocked(filesApi.setRenderSnapshot).mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
  vi.mocked(filesApi.listFilesByIds).mockRejectedValueOnce(new Error('resync failed'));
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  act(() => { result.current.captureRenderSnapshot('m1', 'one'); result.current.captureRenderSnapshot('m1', 'two'); });
  const succeedFirst = () => act(async () => { first.resolve(); });
  const failSecond = () => act(async () => { second.reject(new Error('save failed')); });
  if (newerFirst) await failSecond();
  else await succeedFirst();
  expect(filesApi.listFilesByIds).not.toHaveBeenCalled();
  if (newerFirst) await succeedFirst();
  else await failSecond();
  expect(filesApi.listFilesByIds).toHaveBeenCalledTimes(1);
  expect(result.current.models[0].hasRenderSnapshot).toBe(false);
  expect(result.current.skippedSnapshotIds.has('m1')).toBe(true);
  expect(result.current.pendingSnapshotIds).toEqual([]);
});

it('reloads full detail and a different selection after import completion', async () => {
  vi.mocked(filesApi.listFileSummaries).mockImplementation(() => invoke('list_file_summaries'));
  vi.mocked(filesApi.listFilesByIds).mockImplementation(ids => invoke('list_files_by_ids', {ids}));
  const fields = {sourceUrl: 'https://example.com/model', sliceInfo: {totalWeightG: 12, plates: []}, costEstimate: {totalCost: 3, hasUnpricedFilaments: false}, plateCount: 2};
  mockInitialLoad([makeModelFile({id: 'detail', ...fields}), makeModelFile({id: 'selected', ...fields})]);
  const {result} = renderHook(() => {
    const store = useCatalogStore({preselectFirst: false, detailModelId: 'detail'});
    useFileImport({enabled: true, catalogBaseDir: '/catalog', activeFolderId: 'all', onImported: store.mergeImported,
      refreshFiles: store.refreshFiles, refreshFolders: store.refreshFolders, refreshTags: store.refreshTags});
    return store;
  });
  await waitFor(() => expect(result.current.models).toHaveLength(2));
  await act(async () => { result.current.ensureFullModel('detail'); result.current.selectModel('selected'); });
  await act(async () => events.handlers['import://finished']({payload: {...importResult, groups: {...importResult.groups, archive: []}}}));
  await waitFor(() => {
    for (const model of result.current.models) expect(model).toMatchObject(fields);
  });
});

it('ignores a detail response from before a summary refresh', async () => {
  mockInitialLoad();
  const {result} = renderHook(() => useCatalogStore({preselectFirst: false}));
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  const old = createDeferred<ReturnType<typeof makeModelFile>[]>();
  vi.mocked(filesApi.listFilesByIds).mockImplementationOnce(() => old.promise);
  act(() => result.current.ensureFullModel('m1'));
  await act(async () => { await result.current.refreshFiles(); });
  await act(async () => { result.current.ensureFullModel('m1'); });
  await act(async () => old.resolve([makeModelFile({id: 'm1', sourceUrl: 'stale'})]));
  expect(result.current.models[0].sourceUrl).toBeNull();
});

it('ignores detail reads started during a pending summary refresh', async () => {
  mockInitialLoad();
  const {result} = renderHook(() => useCatalogStore({preselectFirst: false}));
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  const summaries = createDeferred<ReturnType<typeof makeModelFileSummary>[]>();
  const old = createDeferred<ReturnType<typeof makeModelFile>[]>();
  vi.mocked(filesApi.listFileSummaries).mockImplementationOnce(() => summaries.promise);
  vi.mocked(filesApi.listFilesByIds).mockImplementationOnce(() => old.promise);
  let refresh!: Promise<void>;
  act(() => { refresh = result.current.refreshFiles(); result.current.ensureFullModel('m1'); });
  await act(async () => { summaries.resolve([makeModelFileSummary({id: 'm1'})]); await refresh; });
  await act(async () => { result.current.ensureFullModel('m1'); });
  await act(async () => { old.resolve([makeModelFile({id: 'm1', sourceUrl: 'stale-during-refresh'})]); });
  expect(result.current.models[0].sourceUrl).toBeNull();
});

it('deletes a tag from every assignment, including unloaded and trashed models, then refreshes', async () => {
  mockInitialLoad();
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  vi.mocked(filesApi.listAllFileTags).mockResolvedValueOnce({ m1: ['other'], unloaded: ['target'], trash: ['target'] });
  const before = callCount('list_trash');
  await act(() => result.current.deleteTag('target'));
  expect(filesApi.removeTag).toHaveBeenCalledTimes(2);
  expect(filesApi.removeTag).toHaveBeenCalledWith('unloaded', 'target');
  expect(filesApi.removeTag).toHaveBeenCalledWith('trash', 'target');
  expect(callCount('list_trash')).toBe(before + 1);
});

it('settles all tag removals and refreshes partial changes before reporting a failure', async () => {
  mockInitialLoad();
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  vi.mocked(filesApi.listAllFileTags).mockResolvedValueOnce({ first: ['target'], second: ['target'] });
  vi.mocked(filesApi.removeTag).mockRejectedValueOnce(new Error('failed'));
  const before = callCount('list_tag_counts');
  await act(async () => { await expect(result.current.deleteTag('target')).rejects.toThrow('failed'); });
  expect(filesApi.removeTag).toHaveBeenCalledWith('second', 'target');
  expect(callCount('list_tag_counts')).toBe(before + 1);
});

it.each(['renameTag', 'mergeTags'] as const)('%s returns the affected count, refreshes all views and propagates errors', async action => {
  mockInitialLoad();
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  vi.mocked(filesApi[action]).mockResolvedValueOnce(2);
  const before = callCount('list_trash');
  await act(async () => { expect(await result.current[action]('old', 'new')).toBe(2); });
  expect(filesApi[action]).toHaveBeenCalledWith('old', 'new');
  expect(callCount('list_trash')).toBe(before + 1);
  vi.mocked(filesApi[action]).mockRejectedValueOnce(new Error('failed'));
  await act(async () => { await expect(result.current[action]('old', 'new')).rejects.toThrow('failed'); });
});

it('saves the cleaned creator of a selection in one command, clears it and keeps it on failure', async () => {
  const models = [makeModelFile({ id: 'm1', creator: 'Designer' }), makeModelFile({ id: 'm2', creator: null })];
  mockInitialLoad(models);
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  let fail = false;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === 'set_creator') {
      if (fail) throw new Error('Disk full');
      const { fileIds, creator } = args as { fileIds: string[]; creator: string | null };
      models.forEach(model => { if (fileIds.includes(model.id)) model.creator = creator; });
      return;
    }
    return fallback(command, args);
  });
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(2));
  await act(async () => result.current.setModelCreators(['m1', 'm2'], '  Jane\n Doe '));
  expect(invoke).toHaveBeenCalledWith('set_creator', { fileIds: ['m1', 'm2'], creator: 'Jane Doe' });
  expect(result.current.models.map(model => model.creator)).toEqual(['Jane Doe', 'Jane Doe']);
  await act(async () => result.current.setModelCreators(['m1'], '   '));
  expect(invoke).toHaveBeenLastCalledWith('set_creator', { fileIds: ['m1'], creator: null });
  expect(result.current.models.map(model => model.creator)).toEqual([null, 'Jane Doe']);
  fail = true;
  await act(async () => {
    await expect(result.current.setModelCreators(['m1', 'm2'], 'Max')).rejects.toThrow('Disk full');
  });
  expect(result.current.models.map(model => model.creator)).toEqual([null, 'Jane Doe']);
});

it('keeps a saved creator when a full-model read that started before the save arrives late', async () => {
  const models = [makeModelFile({ id: 'm1', creator: 'Old' })];
  mockInitialLoad(models);
  const fallback = vi.mocked(invoke).getMockImplementation()!;
  const details = createDeferred<unknown>();
  let stale = true;
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === 'list_files_by_ids' && stale) { stale = false; return details.promise; }
    if (command === 'set_creator') { models[0].creator = (args as { creator: string | null }).creator; return; }
    return fallback(command, args);
  });
  const { result } = renderHook(() => useCatalogStore());
  await waitFor(() => expect(result.current.models).toHaveLength(1));
  act(() => result.current.ensureFullModel('m1'));
  await act(async () => result.current.setModelCreators(['m1'], 'New'));
  await act(async () => { details.resolve([makeModelFile({ id: 'm1', creator: 'Old' })]); });
  expect(result.current.models[0].creator).toBe('New');
});

// Issue #190: "Teile im Katalog speichern" runs an import job. Its `import://finished` reaches the
// window (useFileImport reloads the list) while the backend has not yet filed the parts into their
// folder (place_in_catalog_folder runs after the job). The list then holds the parts without a
// folder, and the splitter's answer, which has the right folder, must still win.
describe('splitter save (#190)', () => {
  const original = makeModelFile({ id: 'orig', folderId: 'technik', path: '/k/Technik/orig.3mf' });
  const partsIn = (folderId: string | undefined) => ['p1', 'p2'].map(id =>
    makeModelFile({ id, folderId, path: `/k/Technik/${id}.3mf` }));

  function setup() {
    // What the database holds; list_file_summaries reads it when the call is answered.
    const db = { models: [original] as ReturnType<typeof makeModelFile>[] };
    const held: { resolve: () => void }[] = [];
    let holdNextSummaries = false;
    vi.mocked(invoke).mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === 'list_file_summaries') {
        const answer = db.models.map(m => makeModelFileSummary(m));
        if (!holdNextSummaries) return Promise.resolve(answer);
        holdNextSummaries = false;
        return new Promise(resolve => held.push({ resolve: () => resolve(answer) }));
      }
      if (cmd === 'list_all_file_tags') return Promise.resolve({});
      if (cmd === 'list_files_by_ids') {
        const ids = ((args as { ids?: string[] } | undefined)?.ids) ?? [];
        return Promise.resolve(db.models.filter(m => ids.includes(m.id)));
      }
      if (cmd === 'list_folders' || cmd === 'list_tag_counts' || cmd === 'list_trash') return Promise.resolve([]);
      return Promise.resolve(undefined);
    });
    const hook = renderHook(() => {
      const store = useCatalogStore({ preselectFirst: false });
      useFileImport({ enabled: false, catalogBaseDir: '/k', activeFolderId: 'all', onImported: store.mergeImported,
        refreshFiles: store.refreshFiles, refreshFolders: store.refreshFolders, refreshTags: store.refreshTags });
      return store;
    });
    const finishImportJob = () => act(async () => events.handlers['import://finished']({
      payload: { ...importResult, jobId: 'splitter-job', source: 'dropped', groups: { ...importResult.groups, archive: [] } },
    }));
    return { hook, db, held, holdNext: () => { holdNextSummaries = true; }, finishImportJob };
  }
  const folderOf = (models: { id: string; folderId?: string }[], id: string) => models.find(m => m.id === id)?.folderId;

  it('the list read on the import event comes back before the save answer', async () => {
    const { hook, db, finishImportJob } = setup();
    await waitFor(() => expect(hook.result.current.models).toHaveLength(1));
    // Job finished, parts not yet filed: the event's reload sees them without a folder.
    db.models = [original, ...partsIn(undefined)];
    await finishImportJob();
    await waitFor(() => expect(hook.result.current.models).toHaveLength(3));
    // Backend files the parts, then answers with the right folder.
    db.models = [original, ...partsIn('technik')];
    await act(async () => hook.result.current.mergeSavedParts({ imported: partsIn('technik'), duplicateCount: 0 }));
    await waitFor(() => {
      expect(folderOf(hook.result.current.models, 'p1')).toBe('technik');
      expect(folderOf(hook.result.current.models, 'p2')).toBe('technik');
    });
  });

  it('the list read on the import event comes back after the save answer', async () => {
    const { hook, db, held, holdNext, finishImportJob } = setup();
    await waitFor(() => expect(hook.result.current.models).toHaveLength(1));
    db.models = [original, ...partsIn(undefined)];
    holdNext();
    await finishImportJob();
    await waitFor(() => expect(held).toHaveLength(1));
    db.models = [original, ...partsIn('technik')];
    await act(async () => hook.result.current.mergeSavedParts({ imported: partsIn('technik'), duplicateCount: 0 }));
    // The stale read (parts without folder) arrives last.
    await act(async () => held[0].resolve());
    await waitFor(() => expect(hook.result.current.models).toHaveLength(3));
    expect(folderOf(hook.result.current.models, 'p1')).toBe('technik');
    expect(folderOf(hook.result.current.models, 'p2')).toBe('technik');
    expect(hook.result.current.selectedId).toBe('p2');
  });
});
