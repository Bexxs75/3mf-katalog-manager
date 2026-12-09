import { act, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '../lib/transport';
import { listen } from '../lib/events';
import { AiAccessProvider, useAiAccess } from './AiAccessContext';

vi.mock('../lib/transport', () => ({ invoke: vi.fn() }));
vi.mock('../lib/events', () => ({ listen: vi.fn() }));

const status = (over: Record<string, unknown> = {}) => ({
  enabled: true, connections: 1, bridgeDir: '/b', mcpProgram: '/p', modelOffered: false, remembered: true, previewMode: 'off', startError: null, ...over,
});
function Probe() {
  const { active, status: s } = useAiAccess();
  return <p data-testid="probe">{active ? 'active' : 'inactive'}:{s ? s.connections : '-'}</p>;
}
let changed: () => void = () => {};

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(listen).mockReset().mockImplementation(async (_event: unknown, handler: unknown) => { changed = handler as () => void; return () => {}; });
});
afterEach(() => { vi.unstubAllEnvs(); });

describe('AiAccessProvider', () => {
  it('is active while the channel runs', async () => {
    vi.mocked(invoke).mockResolvedValue(status());
    render(<AiAccessProvider><Probe /></AiAccessProvider>);
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('active:1'));
  });

  it('is not active when the access is remembered but the channel does not run', async () => {
    vi.mocked(invoke).mockResolvedValue(status({ enabled: false, startError: 'splitterAiStartFailed' }));
    render(<AiAccessProvider><Probe /></AiAccessProvider>);
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('inactive:1'));
  });

  it('reads the status again when the app reports a change', async () => {
    vi.mocked(invoke).mockResolvedValue(status({ connections: 0 }));
    render(<AiAccessProvider><Probe /></AiAccessProvider>);
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('active:0'));
    vi.mocked(invoke).mockResolvedValue(status({ connections: 2 }));
    await act(async () => { changed(); });
    await waitFor(() => expect(screen.getByTestId('probe')).toHaveTextContent('active:2'));
  });

  it('is never active in the web build and does not ask the backend', async () => {
    vi.stubEnv('VITE_TARGET', 'web');
    render(<AiAccessProvider><Probe /></AiAccessProvider>);
    expect(screen.getByTestId('probe')).toHaveTextContent('inactive');
    expect(invoke).not.toHaveBeenCalled();
  });

  it('is inactive without a provider', () => {
    render(<Probe />);
    expect(screen.getByTestId('probe')).toHaveTextContent('inactive');
  });
});
