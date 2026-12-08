import { beforeEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { useState } from 'react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { UiDensityProvider } from '../hooks/UiDensityContext';
import { useCollapsedFolders } from '../hooks/useCollapsedFolders';
import { makeFolder, makeModelFile } from '../test/factories';
import { GroupedModelList } from './GroupedModelList';

beforeEach(() => { localStorage.clear(); localStorage.setItem('3mf-katalog-language', 'de'); });

const folders = [makeFolder({ id: 'a', name: 'Alpha' }), makeFolder({ id: 'sub', name: 'Sub', parentId: 'a' }), makeFolder({ id: 'b', name: 'Beta' })];
const models = [
  makeModelFile({ id: 'a1', name: 'a1.3mf', folderId: 'a' }), makeModelFile({ id: 'a2', name: 'a2.3mf', folderId: 'a' }),
  makeModelFile({ id: 's1', name: 's1.3mf', folderId: 'sub' }), makeModelFile({ id: 'b1', name: 'b1.3mf', folderId: 'b' }),
];

function Harness({ initial = [] as string[] }: { initial?: string[] }) {
  const collapsedFolders = useCollapsedFolders();
  const [selected, setSelected] = useState(new Set(initial));
  const toggle = (id: string) => setSelected((prev) => { const next = new Set(prev); if (next.has(id)) next.delete(id); else next.add(id); return next; });
  return <>
    <output data-testid="selection">{[...selected].sort().join(',')}</output>
    <GroupedModelList models={models} folders={folders} selectedId={null} onSelect={vi.fn()} onOpenDetail={vi.fn()} onContextMenu={vi.fn()}
      selectedForBulk={selected} onToggleBulkSelect={toggle} draggedFolderId={null} dragOverFolderId={null}
      onDragFolderStart={vi.fn()} onFolderMouseEnter={vi.fn()} onFolderMouseLeave={vi.fn()} collapsedFolders={collapsedFolders} />
  </>;
}
const view = (initial?: string[]) => render(<LanguageProvider><UiDensityProvider><Harness initial={initial} /></UiDensityProvider></LanguageProvider>);
const headerBox = (folder: string) => within(screen.getByRole('grid', { name: folder })).getByRole('checkbox', { name: 'Alle in diesem Ordner markieren' });
const selection = () => screen.getByTestId('selection').textContent;

it('marks only the own models of the section, not subfolders or other folders, and clears them on the second click', () => {
  view();
  fireEvent.click(headerBox('Alpha'));
  expect(selection()).toBe('a1,a2');
  expect(headerBox('Alpha')).toBeChecked();
  expect(headerBox('Beta')).not.toBeChecked();
  fireEvent.click(headerBox('Alpha'));
  expect(selection()).toBe('');
});

it('shows a part-marked section as mixed and completes it with one click, leaving other sections alone', () => {
  view(['a1', 'b1']);
  const box = headerBox('Alpha');
  expect(box).toHaveAttribute('aria-checked', 'mixed');
  expect(box).not.toBeChecked();
  fireEvent.click(box);
  expect(selection()).toBe('a1,a2,b1');
  expect(headerBox('Alpha')).not.toHaveAttribute('aria-checked', 'mixed');
  expect(headerBox('Beta')).toBeChecked();
});

it('follows the single row boxes and can be reached and used with the keyboard', () => {
  view(['a1']);
  const row = screen.getByRole('row', { name: /a2/ });
  fireEvent.click(within(row).getByRole('checkbox'));
  expect(headerBox('Alpha')).toBeChecked();
  headerBox('Alpha').focus();
  expect(headerBox('Alpha')).toHaveFocus();
  fireEvent.click(headerBox('Alpha'));
  expect(selection()).toBe('');
});
