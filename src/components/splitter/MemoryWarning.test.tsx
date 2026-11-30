import { screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { getSplitterMemoryAvailable } from '../../lib/api/splitter';
import { MemoryWarning } from './MemoryWarning';
import { show } from './testSupport';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../../lib/api/splitter', () => ({ getSplitterMemoryAvailable: vi.fn() }));

beforeEach(() => vi.mocked(getSplitterMemoryAvailable).mockReset());

describe('MemoryWarning', () => {
  it('warns with the need and the free memory when a model would not fit', async () => {
    vi.mocked(getSplitterMemoryAvailable).mockResolvedValue(2e9);
    show(<MemoryWarning triangles={5_700_000} />);
    const note = await screen.findByRole('note');
    expect(note).toHaveTextContent('Für 5.700.000 Dreiecke braucht der Splitter etwa 2,4 GB, frei sind 2 GB');
    expect(note).toHaveTextContent('wähle nur eine Figur');
  });

  it('stays silent with enough memory or where the free memory is unknown', async () => {
    vi.mocked(getSplitterMemoryAvailable).mockResolvedValue(16e9);
    const { unmount } = show(<MemoryWarning triangles={5_700_000} />);
    await waitFor(() => expect(getSplitterMemoryAvailable).toHaveBeenCalled());
    expect(screen.queryByRole('note')).toBeNull();
    unmount();
    vi.mocked(getSplitterMemoryAvailable).mockResolvedValue(null);
    show(<MemoryWarning triangles={50_000_000} />);
    await waitFor(() => expect(getSplitterMemoryAvailable).toHaveBeenCalledTimes(2));
    expect(screen.queryByRole('note')).toBeNull();
  });
});
