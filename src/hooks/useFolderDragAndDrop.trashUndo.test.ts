import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, renderHook } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { useFolderDragAndDrop } from './useFolderDragAndDrop';
import { subscribeFileOpsRefresh } from '../lib/fileOps';
import { makeFolder, makeModelFile } from '../test/factories';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined) }));

const folders = [
  makeFolder({ id: 'a', name: 'A', path: '/c/A' }),
  makeFolder({ id: 'target', name: 'Target', path: '/c/Target' }),
];
const models = [
  makeModelFile({ id: 'm1', name: 'One.3mf', folderId: 'a' }),
  makeModelFile({ id: 'm2', name: 'Two.3mf', folderId: 'a' }),
  makeModelFile({ id: 'm3', name: 'Three.3mf', folderId: 'a' }),
];

type Restore = (ids: string[]) => unknown;
const everythingComesBack: Restore = (ids) => ids.map((id) => ({ id, status: 'restored' }));
function backend(restore: Restore = everythingComesBack) {
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    const { fileIds } = (args ?? {}) as { fileIds: string[] };
    if (cmd === 'restore_files') return restore(fileIds);
    if (cmd === 'move_files_to_folder') return fileIds.map((id) => ({ id, status: 'moved', fromFolderId: 'a', fromPath: '/c/A' }));
    return undefined;
  });
}

function setup() {
  const refreshFolders = vi.fn();
  const refreshFiles = vi.fn();
  const rendered = renderHook(() => useFolderDragAndDrop(models, folders, { refreshFolders, refreshFiles }, undefined, null, new Set<string>()));
  return { ...rendered, refreshFolders, refreshFiles };
}
const calls = (cmd: string) => vi.mocked(invoke).mock.calls.filter(([name]) => name === cmd).map(([, args]) => args);

beforeEach(() => { vi.mocked(invoke).mockReset(); localStorage.clear(); });

describe('undo after moving models to the trash', () => {
  it('shows how many models went to the trash and offers undo', () => {
    backend();
    const { result } = setup();
    act(() => result.current.recordTrashed(['m1', 'm2']));
    expect(result.current.moveToast).toMatchObject({ trashed: { count: 2 }, canUndo: true });
    expect(result.current.undoCount).toBe(1);
    expect(calls('restore_files')).toEqual([]);
  });

  it('brings back exactly the recorded models in one call and reloads every view', async () => {
    backend();
    const reload = vi.fn();
    const off = subscribeFileOpsRefresh(reload);
    const { result } = setup();
    act(() => result.current.recordTrashed(['m1', 'm3']));
    await act(async () => { await result.current.undo(); });
    off();
    expect(calls('restore_files')).toEqual([{ fileIds: ['m1', 'm3'] }]);
    expect(result.current.moveToast).toMatchObject({ undo: { kind: 'restore', ok: true, count: 2, total: 2 }, error: false });
    expect(result.current.moveToast?.canUndo).toBeFalsy();
    expect(reload).toHaveBeenCalledTimes(1);
    expect(result.current.undoCount).toBe(0);
    // The step is used up.
    await act(async () => { await result.current.undo(); });
    expect(calls('restore_files')).toHaveLength(1);
  });

  it('reports a partial result with the first reason, renamed models and companions left behind', async () => {
    backend(() => [
      { id: 'm1', status: 'restored', companionsKeptInTrash: 2 },
      { id: 'm2', status: 'renamed' },
      { id: 'm3', status: 'failed', reason: 'source_missing' },
    ]);
    const { result } = setup();
    act(() => result.current.recordTrashed(['m1', 'm2', 'm3']));
    await act(async () => { await result.current.undo(); });
    expect(result.current.moveToast).toMatchObject({
      undo: { kind: 'restore', ok: false, count: 2, total: 3, renamed: 1, companionsKept: 2, reason: 'source_missing', failed: [{ id: 'm3', reason: 'source_missing' }] },
      error: true,
    });
  });

  it('reports a refused call as a failed undo and reloads nothing', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    vi.mocked(invoke).mockRejectedValue({ message: 'import_running', expected: true });
    const reload = vi.fn();
    const off = subscribeFileOpsRefresh(reload);
    const { result } = setup();
    act(() => result.current.recordTrashed(['m1']));
    await act(async () => { await result.current.undo(); });
    off();
    expect(result.current.moveToast).toMatchObject({ undo: { kind: 'restore', ok: false, count: 0, total: 1 }, error: true });
    expect(result.current.moveToast?.undo?.failure).toBeDefined();
    expect(reload).not.toHaveBeenCalled();
  });

  it('records nothing for an empty list and keeps a silent step without a notice', () => {
    backend();
    const { result } = setup();
    act(() => result.current.recordTrashed([]));
    expect(result.current.undoCount).toBe(0);
    expect(result.current.moveToast).toBeNull();
    act(() => result.current.recordTrashed(['m1'], { silent: true }));
    expect(result.current.undoCount).toBe(1);
    expect(result.current.moveToast).toBeNull();
  });

  it('keeps the move undo intact: steps are taken back newest first, each with its own action', async () => {
    backend();
    const { result, refreshFiles } = setup();
    // Move m1 and m2, then trash m3.
    await act(async () => { await result.current.moveFiles(['m1', 'm2'], 'target'); });
    act(() => result.current.recordTrashed(['m3']));
    expect(result.current.undoCount).toBe(2);

    await act(async () => { await result.current.undo(); });
    expect(calls('restore_files')).toEqual([{ fileIds: ['m3'] }]);
    expect(calls('move_files_to_folder')).toHaveLength(1);

    refreshFiles.mockClear();
    await act(async () => { await result.current.undo(); });
    expect(calls('move_files_to_folder')[1]).toEqual({ fileIds: ['m1', 'm2'], folderId: 'a' });
    expect(result.current.moveToast).toMatchObject({ undo: { kind: 'files', ok: true, count: 2 } });
    expect(refreshFiles).toHaveBeenCalled();
    expect(calls('restore_files')).toHaveLength(1);
  });

  it('keeps the trash undo intact when a move follows it', async () => {
    backend();
    const { result } = setup();
    act(() => result.current.recordTrashed(['m3']));
    act(() => result.current.onDragFileStart('m1'));
    act(() => result.current.handleFolderMouseEnter('target'));
    await act(async () => { fireEvent.mouseUp(document); });
    expect(result.current.moveToast?.trashed).toBeUndefined();

    await act(async () => { await result.current.undo(); });
    expect(calls('move_files_to_folder')[1]).toEqual({ fileIds: ['m1'], folderId: 'a' });
    expect(calls('restore_files')).toEqual([]);
    await act(async () => { await result.current.undo(); });
    expect(calls('restore_files')).toEqual([{ fileIds: ['m3'] }]);
  });
});

describe('"Restore all" in the trash', () => {
  it('restores the given models without touching the undo steps', async () => {
    backend();
    const { result } = setup();
    act(() => result.current.recordTrashed(['m1'], { silent: true }));
    await act(async () => { await result.current.restoreFromTrash(['m2', 'm3']); });
    expect(calls('restore_files')).toEqual([{ fileIds: ['m2', 'm3'] }]);
    expect(result.current.moveToast).toMatchObject({ undo: { kind: 'restore', ok: true, count: 2, total: 2 } });
    expect(result.current.undoCount).toBe(1);
  });

  it('does nothing for an empty trash', async () => {
    backend();
    const { result } = setup();
    await act(async () => { await result.current.restoreFromTrash([]); });
    expect(calls('restore_files')).toEqual([]);
    expect(result.current.moveToast).toBeNull();
  });
});
