import { expectLiteralInput } from '../test/expectLiteralInput';
import { invoke } from '@tauri-apps/api/core';
import { ImportLockContext } from '../hooks/ImportLockContext';
import { describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { ContextMenu, ContextMenuFrame } from './ContextMenu';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

function renderMenu(onRename: (name: string) => Promise<void>, onClose = () => {}) {
  return render(
    <LanguageProvider>
      <ContextMenu
        x={0}
        y={0}
        onClose={onClose}
        onOpenInSlicer={() => {}}
        onDelete={() => {}}
        inQueue={false}
        onToggleQueue={() => {}}
        printed={false}
        onTogglePrintStatus={() => {}}
        fileId="42" currentName="Wuerfel.stl"
        onRename={onRename}
      />
    </LanguageProvider>,
  );
}

describe('ContextMenu rename', () => {
  it.each([
    ['expected', { message: 'fileNameEmpty', expected: true }, 'Umbenennen fehlgeschlagen: Der Dateiname darf nicht leer sein.', false],
    ['unexpected', { message: 'DB-Update fehlgeschlagen', expected: false }, 'Umbenennen fehlgeschlagen: DB-Update fehlgeschlagen', true],
  ])('offers the report link only for an unexpected rename error (%s)', async (_kind, rejection, text, report) => {
    renderMenu(vi.fn(() => Promise.reject(rejection)));
    fireEvent.click(screen.getByText('Umbenennen'));
    const input = screen.getByDisplayValue('Wuerfel');
    fireEvent.change(input, { target: { value: 'neu' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(!!screen.queryByText('Problem melden')).toBe(report);
  });

  it('translates a coded backend error with its params in the chosen language', async () => {
    localStorage.setItem('3mf-katalog-language', 'en');
    try {
      const onRename = vi.fn(() => Promise.reject({ message: 'fileNameForbiddenChar', expected: true, params: [':'] }));
      renderMenu(onRename);
      fireEvent.click(screen.getByText('Rename'));
      const input = screen.getByDisplayValue('Wuerfel');
      fireEvent.change(input, { target: { value: 'a:b' } });
      fireEvent.keyDown(input, { key: 'Enter' });
      expect(await screen.findByText('Rename failed: This character is not allowed in file names: :')).toBeInTheDocument();
    } finally {
      localStorage.removeItem('3mf-katalog-language');
    }
  });

  it('shows the message of a backend error object instead of [object Object]', async () => {
    const onRename = vi.fn(() =>
      Promise.reject({ message: 'Dateiname darf keine Pfad-Trennzeichen enthalten', expected: true }),
    );
    renderMenu(onRename);
    fireEvent.click(screen.getByText('Umbenennen'));
    const input = screen.getByDisplayValue('Wuerfel');
    fireEvent.change(input, { target: { value: 'ab/cd' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    expect(await screen.findByText(/Dateiname darf keine Pfad-Trennzeichen enthalten/)).toBeTruthy();
    expect(screen.queryByText(/object Object/)).toBeNull();
  });
});

it('confirms catalog removal separately from deletion and focuses Cancel', async () => {
  const onRemove = vi.fn().mockResolvedValue(undefined);
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
    onDelete={() => {}} onRemove={onRemove} inQueue={false} onToggleQueue={() => {}}
    printed={false} onTogglePrintStatus={() => {}} fileId="42" currentName="Cube.stl" onRename={async () => {}} /></LanguageProvider>);
  fireEvent.click(screen.getByText('Aus Katalog entfernen'));
  expect(screen.getByText('„Cube.stl“ aus dem Katalog entfernen?')).toBeTruthy();
  expect(screen.getByText(/Auf der Festplatte bleibt alles unverändert/)).toBeTruthy();
  expect(document.activeElement).toBe(screen.getByText('Abbrechen'));
  fireEvent.click(screen.getByText('Entfernen'));
  expect(onRemove).toHaveBeenCalledOnce();
});

it.each([19, 20])('context menu removal of %i models highlights the count and asks for the tick from 20 on (issue #100)', async (n) => {
  const onRemove = vi.fn().mockResolvedValue(undefined);
  const ids = Array.from({ length: n }, (_, i) => String(i + 1));
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
    onDelete={() => {}} onRemove={onRemove} inQueue={false} onToggleQueue={() => {}}
    printed={false} onTogglePrintStatus={() => {}} fileId="1" fileIds={ids} currentName="Cube.stl" onRename={async () => {}} initialView="confirmRemove" /></LanguageProvider>);
  expect(screen.getByTestId('bulk-delete-count')).toHaveTextContent(new RegExp(`^${n}$`));
  const remove = screen.getByRole('button', { name: 'Entfernen' });
  if (n >= 20) {
    expect(remove).toBeDisabled();
    fireEvent.click(remove);
    expect(onRemove).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('checkbox', { name: `Ja, alle ${n} Modelle aus dem Katalog entfernen` }));
  } else expect(screen.queryByRole('checkbox')).toBeNull();
  fireEvent.click(remove);
  await waitFor(() => expect(onRemove).toHaveBeenCalledOnce());
});

it.each([19, 20])('context menu trash of %i models asks for the tick from 20 on, on the button and on the submit (issue #100)', async (n) => {
  const onDelete = vi.fn().mockResolvedValue(undefined);
  const ids = Array.from({ length: n }, (_, i) => String(i + 1));
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
    onDelete={onDelete} onRemove={vi.fn()} inQueue={false} onToggleQueue={() => {}}
    printed={false} onTogglePrintStatus={() => {}} fileId="1" fileIds={ids} currentName="Cube.stl" onRename={async () => {}} initialView="confirmDelete" /></LanguageProvider>);
  const trash = screen.getByRole('button', { name: 'In den Papierkorb' });
  if (n >= 20) {
    expect(trash).toBeDisabled();
    fireEvent.click(trash);
    expect(onDelete).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('checkbox', { name: `Ja, alle ${n} Modelle in den Papierkorb legen` }));
    expect(trash).toBeEnabled();
  } else expect(screen.queryByRole('checkbox')).toBeNull();
  fireEvent.click(trash);
  await waitFor(() => expect(onDelete).toHaveBeenCalledOnce());
});

it.each([[1, '1 Modell in den Papierkorb verschieben?'], [3, '3 Modelle in den Papierkorb verschieben?']])('the trash question uses the singular for one model (%i)', (n, text) => {
  const ids = Array.from({ length: n }, (_, i) => String(i + 1));
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
    onDelete={vi.fn()} onRemove={vi.fn()} inQueue={false} onToggleQueue={() => {}}
    printed={false} onTogglePrintStatus={() => {}} fileId="1" fileIds={ids} currentName="Cube.stl" onRename={async () => {}} initialView="confirmDelete" /></LanguageProvider>);
  expect(screen.getByText(text)).toBeVisible();
});

it.each(['confirmDelete', 'confirmRemove'] as const)('the %s confirmation has its own width and unclippable buttons in every language', (view) => {
  for (const language of ['en', 'es', 'fr'] as const) {
    localStorage.setItem('3mf-katalog-language', language);
    const { unmount } = render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
      onDelete={vi.fn()} onRemove={vi.fn()} inQueue={false} onToggleQueue={() => {}}
      printed={false} onTogglePrintStatus={() => {}} fileId="1" fileIds={['1']} currentName="Cube.stl" onRename={async () => {}} initialView={view} /></LanguageProvider>);
    const buttons = screen.getAllByRole('button');
    const row = buttons[0].parentElement!;
    expect(row.className).toContain('flex-wrap');
    expect(row.parentElement!.className).toMatch(/\bw-\[300px\]/);
    expect(row.parentElement!.className).toContain('max-w-[calc(100vw-32px)]');
    for (const button of buttons.slice(0, 2)) expect(button.className).toContain('whitespace-nowrap');
    unmount();
  }
  localStorage.removeItem('3mf-katalog-language');
});

function renderKeyboardMenu() {
  const onDelete = vi.fn();
  const onRemove = vi.fn().mockResolvedValue(undefined);
  const onRename = vi.fn().mockResolvedValue(undefined);
  const onClose = vi.fn();
  const result = render(<LanguageProvider><ContextMenu x={0} y={0} onClose={onClose}
    onOpenInSlicer={vi.fn()} onDelete={onDelete} onRemove={onRemove}
    inQueue={false} onToggleQueue={vi.fn()} printed={false} onTogglePrintStatus={vi.fn()}
    fileId="42" currentName="Cube.stl" onRename={onRename} /></LanguageProvider>);
  return { ...result, onDelete, onRemove, onRename, onClose };
}

describe('ContextMenu keyboard cancellation', () => {
  it('focuses Cancel when entering the delete confirmation', () => {
    renderKeyboardMenu();
    fireEvent.click(screen.getByRole('button', { name: 'In den Papierkorb' }));
    expect(screen.getByRole('button', { name: 'Abbrechen' })).toHaveFocus();
  });

  it.each(['In den Papierkorb', 'Aus Katalog entfernen', 'Umbenennen'])('cancels %s with Escape and keeps focus in the menu', (label) => {
    const { container, onDelete, onRemove, onRename } = renderKeyboardMenu();
    fireEvent.click(screen.getByRole('button', { name: label }));
    const cancel = screen.getByRole('button', { name: 'Abbrechen' });
    cancel.focus();
    fireEvent.keyDown(cancel, { key: 'Escape' });
    expect(screen.queryByRole('button', { name: 'Abbrechen' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Umbenennen' })).toBeInTheDocument();
    expect(container.contains(document.activeElement)).toBe(true);
    expect(onDelete).not.toHaveBeenCalled();
    expect(onRemove).not.toHaveBeenCalled();
    expect(onRename).not.toHaveBeenCalled();
  });
});

it('disables rename, removal and trash while import is active', () => {
  render(<LanguageProvider><ImportLockContext.Provider value={true}><ContextMenu x={0} y={0} onClose={vi.fn()} onDelete={vi.fn()} onRemove={vi.fn()} onOpenInSlicer={vi.fn()} inQueue={false} onToggleQueue={vi.fn()} printed={false} onTogglePrintStatus={vi.fn()} fileId="42" currentName="a.stl" onRename={vi.fn()} /></ImportLockContext.Provider></LanguageProvider>);
  for (const name of [/Umbenennen/, /Katalog entfernen/, /^In den Papierkorb$/]) {
    const button = screen.getByRole('button',{name}); expect(button).toBeDisabled(); expect(button).toHaveAttribute('title','Während eines Imports gesperrt');
  }
});

it('keeps favorite, queue and printed enabled while import is active', () => {
  render(<LanguageProvider><ImportLockContext.Provider value={true}><ContextMenu x={0} y={0} onClose={vi.fn()} onDelete={vi.fn()} onRemove={vi.fn()} onOpenInSlicer={vi.fn()} inQueue={false} onToggleQueue={vi.fn()} printed={false} onTogglePrintStatus={vi.fn()} onToggleFavorite={vi.fn()} fileId="42" currentName="a.stl" onRename={vi.fn()} onMove={vi.fn()} /></ImportLockContext.Provider></LanguageProvider>);
  for (const action of ['favorite', 'queue', 'printed']) expect(document.querySelector(`[data-model-action="${action}"]`)).toBeEnabled();
  for (const action of ['rename', 'move', 'remove', 'trash']) expect(document.querySelector(`[data-model-action="${action}"]`)).toBeDisabled();
});

it('reveals the card model and closes only after a successful launch', async () => {
  vi.mocked(invoke).mockResolvedValue(undefined);
  const onClose = vi.fn();
  renderMenu(async () => {}, onClose);
  fireEvent.click(screen.getByRole('button', {name: 'Im Dateimanager anzeigen'}));
  expect(invoke).toHaveBeenCalledWith('reveal_in_file_manager', {fileId: '42'});
  await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
});

it('keeps a failed reveal visible in the context menu', async () => {
  vi.mocked(invoke).mockRejectedValue({message: 'Start fehlgeschlagen', expected: true});
  const onClose = vi.fn();
  renderMenu(async () => {}, onClose);
  fireEvent.click(screen.getByRole('button', {name: 'Im Dateimanager anzeigen'}));
  expect(await screen.findByRole('alert')).toHaveTextContent('Start fehlgeschlagen');
  expect(onClose).not.toHaveBeenCalled();
  expect(screen.queryByRole('button', {name: 'Problem melden'})).not.toBeInTheDocument();
});


it.each(['.stl', '.st\u202el'])('preserves bidi controls in the rename input and extension callback (%s)', async extension => {
  const name = `part\u202etxt${extension}`;
  const onRename = vi.fn().mockResolvedValue(undefined);
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
    onDelete={() => {}} inQueue={false} onToggleQueue={() => {}} printed={false}
    onTogglePrintStatus={() => {}} fileId="42" currentName={name} onRename={onRename} /></LanguageProvider>);
  fireEvent.click(screen.getByText('Umbenennen'));
  const input = screen.getByRole('textbox');
  expectLiteralInput(input);
  expect(input).toHaveValue('part\u202etxt');
  fireEvent.change(input, {target: {value: 'renamed\u202etxt'}});
  fireEvent.keyDown(input, {key: 'Enter'});
  await waitFor(() => expect(onRename).toHaveBeenCalledWith(`renamed\u202etxt${extension}`));
});

it('offers "Verschieben nach …" that opens the move dialog and closes the menu', () => {
  const onMove = vi.fn();
  const onClose = vi.fn();
  render(<LanguageProvider><ContextMenu x={0} y={0} onClose={onClose} onOpenInSlicer={() => {}}
    onDelete={() => {}} inQueue={false} onToggleQueue={() => {}} printed={false} onTogglePrintStatus={() => {}}
    fileId="42" currentName="Wuerfel.stl" onRename={vi.fn()} onMove={onMove} /></LanguageProvider>);
  fireEvent.click(screen.getByRole('button', { name: 'Verschieben nach …' }));
  expect(onMove).toHaveBeenCalledTimes(1);
  expect(onClose).toHaveBeenCalledTimes(1);
});

it('has no move entry while an import runs', () => {
  render(<LanguageProvider><ImportLockContext.Provider value={true}><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
    onDelete={() => {}} inQueue={false} onToggleQueue={() => {}} printed={false} onTogglePrintStatus={() => {}}
    fileId="42" currentName="Wuerfel.stl" onRename={vi.fn()} onMove={vi.fn()} /></ImportLockContext.Provider></LanguageProvider>);
  expect(screen.getByRole('button', { name: 'Verschieben nach …' })).toBeDisabled();
});

describe('ContextMenu plate overview', () => {
  it('offers the plate overview only when the caller can open one', () => {
    const base = { x: 0, y: 0, onClose: () => {}, onOpenInSlicer: () => {}, onDelete: () => {}, inQueue: false, onToggleQueue: () => {}, printed: false, onTogglePrintStatus: () => {}, fileId: '42', currentName: 'a.3mf', onRename: () => Promise.resolve() };
    const onOpen = vi.fn();
    const onClose = vi.fn();
    const { unmount } = render(<LanguageProvider><ContextMenu {...base} onClose={onClose} onOpenPlateOverview={onOpen} /></LanguageProvider>);
    fireEvent.click(screen.getByRole('button', { name: 'Plattenübersicht' }));
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalledTimes(1);
    unmount();
    render(<LanguageProvider><ContextMenu {...base} /></LanguageProvider>);
    expect(screen.queryByRole('button', { name: 'Plattenübersicht' })).toBeNull();
  });
});

describe('ContextMenu and G-code', () => {
  const menu = (stlModel: { name: string; path: string }) => render(
    <LanguageProvider>
      <ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}} onDelete={() => {}} inQueue={false}
        onToggleQueue={() => {}} printed={false} onTogglePrintStatus={() => {}} fileId="42" currentName={stlModel.name}
        onRename={async () => {}} stlModel={stlModel} />
    </LanguageProvider>,
  );

  it.each(['a.gcode', 'a.bgcode', 'a.ctb', 'a.GOO'])('does not offer "Open in slicer" for slicer output (%s)', name => {
    menu({ name, path: `/c/${name}` });
    expect(screen.queryByRole('button', { name: 'Im Slicer öffnen' })).toBeNull();
  });

  it('still offers it for a model', () => {
    menu({ name: 'a.3mf', path: '/c/a.3mf' });
    expect(screen.getByRole('button', { name: 'Im Slicer öffnen' })).toBeVisible();
  });
});

describe('model action menu', () => {
  const base = { x: 0, y: 0, onClose: vi.fn(), onOpenInSlicer: vi.fn(), onDelete: vi.fn(), onRemove: vi.fn(),
    favorite: false, onToggleFavorite: vi.fn(), inQueue: false, onToggleQueue: vi.fn(), printed: false,
    onTogglePrintStatus: vi.fn(), fileId: 'a', currentName: 'a.3mf', onRename: vi.fn(), onMove: vi.fn(),
    organize: { tags: ['tag'], collections: [{ id: 'c', name: 'Collection' }], onAddTag: vi.fn(), onRemoveTag: vi.fn(),
      onCollection: vi.fn(), onUncollect: vi.fn(), onLicense: vi.fn(), onCreator: vi.fn() },
    bundleActions: { onCreate: vi.fn(), onAddTo: vi.fn(), onRemove: vi.fn() } };

  it.each([1, 3])('shows selection size %s and hides rename for multiple files', count => {
    render(<LanguageProvider><ContextMenu {...base} fileIds={['a', 'b', 'c'].slice(0, count)} /></LanguageProvider>);
    const suffix = count > 1 ? ' (3 Modelle)' : '';
    expect(screen.getByRole('button', { name: `Als gedruckt markieren${suffix}` })).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByRole('button', { name: `In den Papierkorb${suffix}` })).toHaveAttribute('aria-keyshortcuts', 'Shift+Delete');
    expect(screen.queryByRole('button', { name: 'Umbenennen' }) !== null).toBe(count === 1);
    expect(screen.queryByText('Tag hinzufügen')).toBeNull();
  });

  it('shows mixed and active toggle states with action wording', () => {
    render(<LanguageProvider><ContextMenu {...base} favorite="mixed" inQueue printed /></LanguageProvider>);
    expect(screen.getByRole('button', { name: 'Zu Favoriten hinzufügen' })).toHaveAttribute('aria-pressed', 'mixed');
    expect(screen.getByRole('button', { name: 'Aus Warteschlange entfernen' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'Als nicht gedruckt markieren' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('navigates both submenus and returns focus with Left and Escape before closing', () => {
    const onClose = vi.fn();
    render(<LanguageProvider><ContextMenu {...base} onClose={onClose} /></LanguageProvider>);
    for (const label of ['Organisieren', 'Bündel']) {
      const trigger = screen.getByRole('button', { name: label });
      trigger.focus(); fireEvent.keyDown(trigger, { key: 'ArrowRight' });
      expect(trigger).toHaveAttribute('aria-expanded', 'true');
      const first = document.activeElement;
      fireEvent.keyDown(first!, { key: 'ArrowDown' });
      expect(document.activeElement).not.toBe(first);
      fireEvent.keyDown(document.activeElement!, { key: 'ArrowUp' });
      expect(document.activeElement).toBe(first);
      fireEvent.keyDown(first!, { key: 'ArrowLeft' });
      expect(trigger).toHaveFocus(); expect(trigger).toHaveAttribute('aria-expanded', 'false');
      fireEvent.keyDown(trigger, { key: 'ArrowRight' });
      fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
      expect(trigger).toHaveFocus(); expect(onClose).not.toHaveBeenCalled();
    }
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledOnce();
  });

  it.each([['F2', false, 'textbox'], ['Delete', false, 'Entfernen'], ['Delete', true, 'In den Papierkorb']])('handles %s with shift=%s', (key, shiftKey, target) => {
    render(<LanguageProvider><ContextMenu {...base} /></LanguageProvider>);
    fireEvent.keyDown(document.activeElement!, { key, shiftKey });
    expect(target === 'textbox' ? screen.getByRole('textbox') : screen.getByRole('button', { name: target })).toBeVisible();
  });
});

it.each([['confirmDelete', 'In den Papierkorb', 'in den Papierkorb legen'], ['confirmRemove', 'Entfernen', 'aus dem Katalog entfernen']] as const)(
  'keeps the %s button locked during an import, below 20 models and with the tick set (R192-03)', (view, label, tickText) => {
    for (const n of [19, 20]) {
      const onDelete = vi.fn().mockResolvedValue(undefined); const onRemove = vi.fn().mockResolvedValue(undefined);
      const ids = Array.from({ length: n }, (_, i) => String(i + 1));
      const { unmount } = render(<LanguageProvider><ImportLockContext.Provider value={true}><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}}
        onDelete={onDelete} onRemove={onRemove} inQueue={false} onToggleQueue={() => {}}
        printed={false} onTogglePrintStatus={() => {}} fileId="1" fileIds={ids} currentName="Cube.stl" onRename={async () => {}} initialView={view} /></ImportLockContext.Provider></LanguageProvider>);
      const button = screen.getByRole('button', { name: label });
      if (n >= 20) fireEvent.click(screen.getByRole('checkbox', { name: `Ja, alle ${n} Modelle ${tickText}` }));
      expect(button).toBeDisabled();
      fireEvent.click(button);
      expect(onDelete).not.toHaveBeenCalled(); expect(onRemove).not.toHaveBeenCalled();
      unmount();
    }
  });

describe('creator entry of the model menu', () => {
  const base = { x: 0, y: 0, onClose: vi.fn(), onOpenInSlicer: vi.fn(), onDelete: vi.fn(), onRemove: vi.fn(),
    favorite: false, onToggleFavorite: vi.fn(), inQueue: false, onToggleQueue: vi.fn(), printed: false,
    onTogglePrintStatus: vi.fn(), fileId: 'a', currentName: 'a.3mf', onRename: vi.fn(), onMove: vi.fn() };

  it('opens the creator editor for the selection, saves the text and closes', async () => {
    const onCreator = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();
    render(<LanguageProvider><ContextMenu {...base} onClose={onClose} fileIds={['a', 'b']}
      organize={{ tags: [], collections: [], onAddTag: vi.fn(), onRemoveTag: vi.fn(), onCollection: vi.fn(), onLicense: vi.fn(), onCreator }} /></LanguageProvider>);
    fireEvent.click(screen.getByRole('button', { name: 'Organisieren (2 Modelle)' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Ersteller setzen (2 Modelle)' }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Ersteller' }), { target: { value: ' Jane ' } });
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Ersteller speichern' })); });
    expect(onCreator).toHaveBeenCalledWith('Jane');
    expect(onClose).toHaveBeenCalled();
  });
});

describe('ContextMenu add tag', () => {
  it('offers the existing tags and still accepts a new one', async () => {
    const onAddTag = vi.fn();
    const menu = () => render(<LanguageProvider><ContextMenu x={0} y={0} onClose={() => {}} onOpenInSlicer={() => {}} onDelete={() => {}} inQueue={false} onToggleQueue={() => {}}
      printed={false} onTogglePrintStatus={() => {}} fileId="42" currentName="Wuerfel.stl" onRename={vi.fn()}
      organize={{ tags: [], allTags: ['Halter', 'box'], sharedTags: [], collections: [], onAddTag, onRemoveTag: vi.fn(), onCollection: vi.fn(), onLicense: vi.fn(), onCreator: vi.fn() }} /></LanguageProvider>);
    const open = () => { fireEvent.click(screen.getByText('Organisieren')); fireEvent.click(screen.getByRole('menuitem', { name: 'Tag hinzufügen' })); return screen.getByRole('combobox'); };
    const first = menu();
    fireEvent.focus(open());
    expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(['Box', 'Halter']);
    await act(async () => { fireEvent.mouseDown(screen.getByRole('option', { name: 'Box' })); });
    expect(onAddTag).toHaveBeenLastCalledWith('box');
    first.unmount();
    menu();
    const input = open();
    fireEvent.change(input, { target: { value: 'Neu' } });
    await act(async () => { fireEvent.keyDown(input, { key: 'Enter' }); });
    expect(onAddTag).toHaveBeenLastCalledWith('Neu');
  });
});

describe('ContextMenuFrame placement', () => {
  it('does not move back on a re-render and follows a window that gets smaller', () => {
    let height = 300;
    const rect = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(() => ({ width: 100, height }) as DOMRect);
    const frame = () => <ContextMenuFrame x={10} y={600} onClose={() => {}}><button>x</button></ContextMenuFrame>;
    window.innerHeight = 700; window.innerWidth = 800;
    const view = render(frame());
    const menu = () => document.querySelector<HTMLElement>('[data-navigation-menu]')!;
    expect(menu().style.top).toBe('392px');
    height = 120; view.rerender(frame());
    expect(menu().style.top).toBe('392px');
    window.innerHeight = 400; fireEvent(window, new Event('resize'));
    expect(menu().style.top).toBe('272px');
    rect.mockRestore();
  });
});
