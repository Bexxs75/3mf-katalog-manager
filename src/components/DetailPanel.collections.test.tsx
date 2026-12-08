import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { DetailPanel } from './DetailPanel';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { makeModelFile } from '../test/factories';
import type { Collection } from '../types';

vi.mock('./ModelPreview', () => ({ ModelPreview: () => <div>Preview</div> }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(() => Promise.resolve([])), convertFileSrc: (s: string) => s }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

beforeEach(() => { localStorage.setItem('3mf-katalog-language', 'de'); });

const members = [{ id: '7', name: 'Garten', modelCount: 3 }, { id: '9', name: 'Winter', modelCount: 1 }];
function answer(list: unknown[]) {
  vi.mocked(invoke).mockImplementation(((command: string) =>
    Promise.resolve(command === 'list_file_collections' ? list : [])) as never);
}

function panel(density: string, extra: Partial<React.ComponentProps<typeof DetailPanel>> = {}) {
  localStorage.setItem('3mf-katalog-density', density);
  const noop = vi.fn();
  const ui = (collections: Collection[]) => (
    <LanguageProvider><UiDensityProvider><DetailPanel model={makeModelFile({ path: '/c/a.3mf' })} allTags={[]} printers={[]}
      onAddTag={noop} onRemoveTag={noop} onDelete={noop} onTogglePrintStatus={noop} onToggleFavorite={noop}
      onToggleQueue={noop} onUploadImage={noop} onSnapshotCaptured={noop} onSetSourceUrl={noop} onOpenInSlicer={noop}
      slicerError={null} collections={collections} {...extra} /></UiDensityProvider></LanguageProvider>);
  const result = render(ui([]));
  return { ...result, rerenderWith: (c: Collection[]) => result.rerender(ui(c)) };
}

it.each(['compact', 'comfort'])('shows the collections as chips that open the collection in the %s panel', async density => {
  answer(members);
  const onOpenCollection = vi.fn();
  panel(density, { onOpenCollection });
  const row = await screen.findByTestId('detail-collections');
  expect(within(row).getByText('Sammlungen')).toBeVisible();
  fireEvent.click(within(row).getByRole('button', { name: 'Sammlung „Winter“ öffnen' }));
  expect(onOpenCollection).toHaveBeenCalledWith('9');
  expect(within(row).getAllByRole('button')).toHaveLength(2);
});

it.each(['compact', 'comfort'])('shows no collections row without a collection in the %s panel', async density => {
  answer([]);
  panel(density, { onOpenCollection: vi.fn() });
  await waitFor(() => expect(vi.mocked(invoke)).toHaveBeenCalledWith('list_file_collections', expect.anything()));
  expect(screen.queryByTestId('detail-collections')).toBeNull();
  expect(screen.queryByText('Sammlungen')).toBeNull();
});

it('reloads the chips when the list of collections changes', async () => {
  answer([members[0]]);
  const { rerenderWith } = panel('compact', { onOpenCollection: vi.fn() });
  const row = await screen.findByTestId('detail-collections');
  expect(within(row).getAllByRole('button')).toHaveLength(1);
  answer(members);
  rerenderWith([{ id: '7', name: 'Garten', modelCount: 4 }]);
  await waitFor(() => expect(within(screen.getByTestId('detail-collections')).getAllByRole('button')).toHaveLength(2));
});

it.each(['compact', 'comfort'])('keeps content scrollable and scopes the action layout to comfort (%s)', async density => {
  answer(members);
  const { container } = panel(density, { onOpenCollection: vi.fn() });
  const collections = await screen.findByTestId('detail-collections');
  if (density === 'comfort') {
    const content = container.querySelector('.model-panel-content')!;
    expect(content).toHaveClass('flex-1', 'min-h-0', 'overflow-y-auto');
    expect(content).toContainElement(collections);
    expect(container.querySelector('.model-panel-actions')).toHaveClass('flex-none');
  } else {
    expect(container.querySelector('.model-panel-actions')).toBeNull();
  }
});
