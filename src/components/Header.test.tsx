import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import type { ComponentProps } from 'react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { Header } from './Header';

beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

function renderHeader(mainView: 'catalog' | 'filament' | 'trash') {
  return render(
    <LanguageProvider>
      <Header
        mainView={mainView} view="grid" sort="name" sortDirection="asc" onSortDirectionChange={vi.fn()} count={0}
        onViewChange={vi.fn()} onSortChange={vi.fn()}
        onImportFiles={vi.fn()} onImportFolder={vi.fn()} onImportFolderContents={vi.fn()} onCheckSourceFolders={vi.fn()}
        allFoldersCollapsed={false} onToggleAllFolders={vi.fn()}
      />
    </LanguageProvider>,
  );
}

describe('Header', () => {
  it.each(['catalog', 'trash'] as const)('omits the manager label in %s', (mainView) => {
    renderHeader(mainView);
    expect(screen.getByText('3MF Katalog')).toBeVisible();
    expect(screen.queryByText(/Manager/i)).not.toBeInTheDocument();
  });

  it('shows the material manager label in the filament view', () => {
    renderHeader('filament');
    expect(screen.getByText('3MF Katalog')).toBeVisible();
    expect(screen.getByText('Material Manager')).toBeVisible();
    expect(screen.getByText('Material Manager')).toHaveClass(
      'ui-label', 'text-[var(--accent)]',
    );
  });
});

it.each(['grid', 'groupedGrid', 'groupedList'] as const)('shows the global toggle only in folder views: %s', (view) => {
  const onToggle = vi.fn();
  const props = { mainView: 'catalog' as const, view, sort: 'name' as const, sortDirection: 'asc' as const, onSortDirectionChange: vi.fn(), count: 0,
    onViewChange: vi.fn(), onSortChange: vi.fn(), onImportFiles: vi.fn(), onImportFolder: vi.fn(), onImportFolderContents: vi.fn(), onCheckSourceFolders: vi.fn(),
    allFoldersCollapsed: false, onToggleAllFolders: onToggle };
  const { rerender } = render(<LanguageProvider><Header {...props} /></LanguageProvider>);
  if (view === 'grid') {
    expect(screen.queryByRole('button', { name: 'Alle Ordner zuklappen' })).toBeNull();
  } else {
    const toggle = screen.getByRole('button', { name: 'Alle Ordner zuklappen' });
    expect(toggle).toHaveAttribute('title', 'Alle Ordner zuklappen');
    expect(screen.getByText('Alle Ordner zuklappen')).toHaveClass('min-w-0', 'truncate');
    fireEvent.click(toggle);
    expect(onToggle).toHaveBeenCalledOnce();
    rerender(<LanguageProvider><Header {...props} allFoldersCollapsed /></LanguageProvider>);
    expect(screen.getByRole('button', { name: 'Alle Ordner aufklappen' })).toBeVisible();
  }
});

it('labels Printer Manager and hides all catalog controls', () => {
  render(<LanguageProvider><Header mainView="printers" allFoldersCollapsed={false} onToggleAllFolders={vi.fn()}
    view="grid" onViewChange={vi.fn()} sort="name" sortDirection="asc" onSortDirectionChange={vi.fn()} onSortChange={vi.fn()} count={0}
    onImportFiles={vi.fn()} onImportFolder={vi.fn()} onImportFolderContents={vi.fn()} onCheckSourceFolders={vi.fn()} /></LanguageProvider>);
  expect(screen.getByText('Printer Manager')).toBeInTheDocument();
  expect(screen.getAllByRole('button')).toHaveLength(2);
  expect(screen.getByRole('button', { name: 'Neuigkeiten' })).toBeVisible();
  expect(screen.getByRole('button', { name: 'Tastenkürzel und Tipps' })).toBeVisible();
});

it.each([undefined, 'Küche'])('explains the target for file and folder actions: %s', target => {
  render(<LanguageProvider><Header mainView="catalog" view="grid" sort="name" sortDirection="asc" onSortDirectionChange={vi.fn()} count={0} onViewChange={vi.fn()} onSortChange={vi.fn()} onImportFiles={vi.fn()} onImportFolder={vi.fn()} onImportFolderContents={vi.fn()} onCheckSourceFolders={vi.fn()} allFoldersCollapsed={false} onToggleAllFolders={vi.fn()} importTargetName={target} /></LanguageProvider>);
  fireEvent.click(screen.getByRole('button', {name: /Importieren/}));
  expect(screen.getAllByText(/Ziel wird beim Start festgehalten/)[0]).toBeVisible();
  if (target) expect(screen.getByText('Küche')).toBeVisible();
  else expect(screen.getByText('Ausgewählte Dateien werden katalogisiert und bleiben an ihrem Ort.')).toBeVisible();
  const folder = screen.getByRole('menuitem', {name: 'Ordner...'});
  fireEvent.focus(folder); expect(screen.getByText('Dateien bleiben an ihrem Ort, Unterordner werden als Katalogordner übernommen.')).toBeVisible();
  fireEvent.mouseEnter(screen.getByRole('menuitem', {name: 'Dateien...'})); expect(screen.getAllByText(/Ziel wird beim Start festgehalten/)[0]).toBeVisible();
});

it('pins details with an accessible toggle and pressed state', () => {
  const change = vi.fn();
  const props = { mainView: 'catalog' as const, view: 'grid' as const, sort: 'name' as const, sortDirection: 'asc' as const,
    onSortDirectionChange: vi.fn(), count: 0, onViewChange: vi.fn(), onSortChange: vi.fn(), onImportFiles: vi.fn(),
    onImportFolder: vi.fn(), onImportFolderContents: vi.fn(), onCheckSourceFolders: vi.fn(), allFoldersCollapsed: false, onToggleAllFolders: vi.fn(), onDetailPanelChange: change };
  const { rerender } = render(<LanguageProvider><Header {...props} detailPanel="auto" /></LanguageProvider>);
  const toggle = screen.getByRole('button', { name: 'Detailbereich festhalten' });
  expect(toggle).toHaveAttribute('aria-pressed', 'false');
  expect(toggle).toHaveAttribute('title', 'Detailbereich festhalten');
  fireEvent.click(toggle);
  expect(change).toHaveBeenCalledWith('pinned');
  rerender(<LanguageProvider><Header {...props} detailPanel="pinned" /></LanguageProvider>);
  expect(toggle).toHaveAttribute('aria-pressed', 'true');
  fireEvent.click(toggle);
  expect(change).toHaveBeenLastCalledWith('auto');
});

it('selects print status with unprinted first and exposes both accessible directions', () => {
  const onSortChange = vi.fn(), onSortDirectionChange = vi.fn();
  const props = { mainView: 'catalog' as const, view: 'grid' as const, sortDirection: 'asc' as const,
    onSortDirectionChange, count: 0, onViewChange: vi.fn(), onSortChange, onImportFiles: vi.fn(),
    onImportFolder: vi.fn(), onImportFolderContents: vi.fn(), onCheckSourceFolders: vi.fn(), allFoldersCollapsed: false, onToggleAllFolders: vi.fn() };
  const { rerender } = render(<LanguageProvider><Header {...props} sort="name" /></LanguageProvider>);
  fireEvent.click(screen.getByRole('button', { name: 'Name' }));
  fireEvent.click(screen.getByRole('menuitemradio', { name: 'Druckstatus' }));
  expect(onSortChange).toHaveBeenCalledWith('printStatus', 'asc');
  rerender(<LanguageProvider><Header {...props} sort="printStatus" /></LanguageProvider>);
  expect(screen.getByRole('menuitemradio', { name: 'Noch nicht gedruckte zuerst' })).toHaveAttribute('aria-checked', 'true');
  fireEvent.click(screen.getByRole('menuitemradio', { name: 'Gedruckte zuerst' }));
  expect(onSortDirectionChange).toHaveBeenCalledWith('desc');
});

it('offers news as a labelled fixed-width icon button without submitting a form', () => {
  renderHeader('catalog');
  const button = screen.getByRole('button', { name: 'Neuigkeiten' });
  expect(button).toHaveAttribute('type', 'button');
  expect(button).toHaveAttribute('title', 'Neuigkeiten');
  expect(button).toHaveClass('shrink-0', 'whitespace-nowrap', 'w-8', 'h-8');
  expect(button.textContent).toBe('');
  expect(button.querySelector('svg')).toHaveAttribute('aria-hidden', 'true');
});

describe('subfolder switch', () => {
  const base = { mainView: 'catalog' as const, view: 'grid' as const, sort: 'name' as const, sortDirection: 'asc' as const, onSortDirectionChange: vi.fn(), count: 17,
    onViewChange: vi.fn(), onSortChange: vi.fn(), onImportFiles: vi.fn(), onImportFolder: vi.fn(), onImportFolderContents: vi.fn(), onCheckSourceFolders: vi.fn(),
    allFoldersCollapsed: false, onToggleAllFolders: vi.fn() };
  const show = (props: Partial<ComponentProps<typeof Header>> = {}) => render(<LanguageProvider><Header {...base} {...props} /></LanguageProvider>);

  it('is absent without a chosen folder and in other main views', () => {
    show();
    expect(screen.queryByRole('switch', { name: 'Unterordner einbeziehen' })).toBeNull();
  });
  it('is a keyboard operable switch that reports and changes its state', () => {
    const onChange = vi.fn();
    show({ folderScope: { includeSubfolders: true, onChange, direct: 8, nested: 9 } });
    const toggle = screen.getByRole('switch', { name: 'Unterordner einbeziehen' });
    expect(toggle).toHaveAttribute('aria-checked', 'true');
    expect(toggle.tagName).toBe('BUTTON');
    fireEvent.click(toggle);
    expect(onChange).toHaveBeenCalledWith(false);
  });
  it('shows off as unchecked and offers to turn it on', () => {
    const onChange = vi.fn();
    show({ count: 8, folderScope: { includeSubfolders: false, onChange, direct: 8, nested: 0 } });
    const toggle = screen.getByRole('switch', { name: 'Unterordner einbeziehen' });
    expect(toggle).toHaveAttribute('aria-checked', 'false');
    fireEvent.click(toggle);
    expect(onChange).toHaveBeenCalledWith(true);
  });
  it('names the split when on and the hidden subfolders when off', () => {
    const { unmount } = show({ folderScope: { includeSubfolders: true, onChange: vi.fn(), direct: 8, nested: 9 } });
    expect(screen.getByText('17 Modelle · 8 direkt, 9 aus Unterordnern')).toBeVisible();
    unmount();
    show({ count: 8, folderScope: { includeSubfolders: false, onChange: vi.fn(), direct: 8, nested: 0 } });
    expect(screen.getByText('8 Modelle · Unterordner ausgeblendet')).toBeVisible();
  });
  it('keeps the plain count when a folder has nothing from subfolders', () => {
    show({ count: 5, folderScope: { includeSubfolders: true, onChange: vi.fn(), direct: 5, nested: 0 } });
    expect(screen.getByText('5 Dateien')).toBeVisible();
  });
});
