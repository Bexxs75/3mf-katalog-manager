import { describe, expect, it, vi, beforeEach } from 'vitest';
import { renderHook, act, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { useSlicerLauncher } from './useSlicerLauncher';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
// No expression body: vi.fn().mockReset() returns the mock function
// itself, and Vitest treats a function value returned from a hook as
// automatic teardown that is called again after the test - with a mock
// set up with mockRejectedValue this leads to a seemingly unhandled
// rejection that is blamed on the test.
beforeEach(() => {
  vi.mocked(invoke).mockReset();
});

describe('useSlicerLauncher', () => {
  it('calls onNeedsSetup when there are no slicers configured', () => {
    const onNeedsSetup = vi.fn();
    const { result } = renderHook(() => useSlicerLauncher([], null, onNeedsSetup));
    act(() => result.current.openInSlicer('m1'));
    expect(onNeedsSetup).toHaveBeenCalled();
    expect(invoke).not.toHaveBeenCalled();
  });

  it('opens the primary slicer for the given model id, resolving both server-side by id', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined);
    const slicers = [{ id: 's1', name: 'Orca', path: '/usr/bin/orca' }];
    const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
    act(() => result.current.openInSlicer('m1'));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith('open_in_slicer', { fileId: 'm1', slicerId: 's1' }),
    );
  });

  it('sets slicerError when opening fails', async () => {
    vi.mocked(invoke).mockRejectedValue('not found');
    const slicers = [{ id: 's1', name: 'Orca', path: '/usr/bin/orca' }];
    const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
    act(() => result.current.openInSlicer('m1'));
    await waitFor(() => expect(result.current.slicerError).toEqual({ message: 'not found', unexpected: true }));
  });

  describe('openManyInSlicer', () => {
    const slicers = [{ id: 's1', name: 'Orca', path: '/usr/bin/orca' }];

    it('calls onNeedsSetup when there is no slicer', () => {
      const onNeedsSetup = vi.fn();
      const { result } = renderHook(() => useSlicerLauncher([], null, onNeedsSetup));
      act(() => result.current.openManyInSlicer(['a', 'b']));
      expect(onNeedsSetup).toHaveBeenCalled();
      expect(invoke).not.toHaveBeenCalled();
    });

    it('sends all ids in one call to the primary slicer', async () => {
      vi.mocked(invoke).mockResolvedValue({ started: 1, needsConfirmation: false, oneStart: true });
      const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
      act(() => result.current.openManyInSlicer(['a', 'b', 'c']));
      await waitFor(() => expect(invoke).toHaveBeenCalledWith('open_in_slicer_many', { fileIds: ['a', 'b', 'c'], slicerId: 's1', confirmed: false }));
      expect(result.current.slicerConfirm).toBeNull();
    });

    it('does nothing for an empty list and uses the single start for one file', async () => {
      vi.mocked(invoke).mockResolvedValue(undefined);
      const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
      act(() => result.current.openManyInSlicer([]));
      expect(invoke).not.toHaveBeenCalled();
      act(() => result.current.openManyInSlicer(['a']));
      await waitFor(() => expect(invoke).toHaveBeenCalledWith('open_in_slicer', { fileId: 'a', slicerId: 's1' }));
    });

    it('asks first when the backend says many windows would open, and starts only after the confirmation', async () => {
      vi.mocked(invoke).mockResolvedValueOnce({ started: 0, needsConfirmation: true, oneStart: false });
      const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
      act(() => result.current.openManyInSlicer(['a', 'b', 'c', 'd', 'e', 'f']));
      await waitFor(() => expect(result.current.slicerConfirm).toEqual({ count: 6, slicerName: 'Orca', oneStart: false }));
      expect(invoke).toHaveBeenCalledTimes(1);
      vi.mocked(invoke).mockResolvedValueOnce({ started: 6, needsConfirmation: false, oneStart: false });
      act(() => result.current.confirmMany());
      await waitFor(() => expect(invoke).toHaveBeenLastCalledWith('open_in_slicer_many', { fileIds: ['a', 'b', 'c', 'd', 'e', 'f'], slicerId: 's1', confirmed: true }));
      expect(result.current.slicerConfirm).toBeNull();
    });

    it('cancelling the question starts nothing', async () => {
      vi.mocked(invoke).mockResolvedValueOnce({ started: 0, needsConfirmation: true, oneStart: false });
      const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
      act(() => result.current.openManyInSlicer(['a', 'b', 'c', 'd', 'e', 'f']));
      await waitFor(() => expect(result.current.slicerConfirm).not.toBeNull());
      act(() => result.current.cancelMany());
      expect(result.current.slicerConfirm).toBeNull();
      expect(invoke).toHaveBeenCalledTimes(1);
    });

    it('reports a failure as manyError until it is dismissed', async () => {
      vi.mocked(invoke).mockRejectedValue({ message: 'modelFileNotFound', expected: true });
      const { result } = renderHook(() => useSlicerLauncher(slicers, 's1', vi.fn()));
      act(() => result.current.openManyInSlicer(['a', 'b']));
      await waitFor(() => expect(result.current.manyError).toMatchObject({ message: 'modelFileNotFound' }));
      act(() => result.current.dismissManyError());
      expect(result.current.manyError).toBeNull();
    });
  });
});
