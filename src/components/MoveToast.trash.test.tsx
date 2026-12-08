import { describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { MoveToast } from './MoveToast';
import { FolderTrashToast } from './FolderTrashToast';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn(() => Promise.resolve()), info: vi.fn(() => Promise.resolve()) }));

function renderToast(props: Partial<Parameters<typeof MoveToast>[0]> = {}) {
  const onDone = vi.fn();
  const view = render(<LanguageProvider><MoveToast from="" to="" onDone={onDone} {...props} /></LanguageProvider>);
  return { onDone, ...view };
}

describe('notice after moving models to the trash', () => {
  it('says how many models went to the trash and offers undo with its shortcut', () => {
    const onUndo = vi.fn();
    renderToast({ trashed: { count: 3 }, onUndo });
    const toast = screen.getByRole('status');
    expect(toast).toHaveTextContent('3 Modelle in den Papierkorb gelegt.');
    expect(toast).toHaveTextContent('Strg+Z');
    const button = screen.getByRole('button', { name: 'Rückgängig' });
    expect(button).toHaveAttribute('aria-keyshortcuts', 'Control+Z');
    fireEvent.click(button);
    expect(onUndo).toHaveBeenCalledTimes(1);
  });

  it('uses the singular for one model', () => {
    renderToast({ trashed: { count: 1 }, onUndo: vi.fn() });
    expect(screen.getByRole('status')).toHaveTextContent('1 Modell in den Papierkorb gelegt.');
  });

  it('stays for fifteen seconds while undo is offered', () => {
    vi.useFakeTimers();
    try {
      const { onDone } = renderToast({ trashed: { count: 2 }, onUndo: vi.fn() });
      act(() => { vi.advanceTimersByTime(14000); });
      expect(onDone).not.toHaveBeenCalled();
      act(() => { vi.advanceTimersByTime(1000); });
      expect(onDone).toHaveBeenCalledTimes(1);
    } finally { vi.useRealTimers(); }
  });
});

describe('result of bringing models back from the trash', () => {
  it('confirms a complete restore', () => {
    renderToast({ undo: { kind: 'restore', ok: true, count: 2, total: 2 } });
    expect(screen.getByRole('status')).toHaveTextContent('2 Modelle aus dem Papierkorb zurückgeholt.');
  });

  it('reports a partial result as an alert with the reason in words', () => {
    renderToast({ error: true, undo: { kind: 'restore', ok: false, count: 1, total: 3, reason: 'source_missing' } });
    expect(screen.getByRole('alert')).toHaveTextContent('Rückgängig: 1 von 3 wiederhergestellt, der Rest nicht möglich: Datei fehlt im Papierkorb');
  });

  it('does not call "Restore all" an undo', () => {
    renderToast({ error: true, undo: { kind: 'restore', ok: false, count: 1, total: 3, reason: 'source_missing', fromTrashView: true } });
    expect(screen.getByRole('alert')).toHaveTextContent('Wiederhergestellt: 1 von 3, der Rest nicht möglich: Datei fehlt im Papierkorb');
    expect(screen.getByRole('alert')).not.toHaveTextContent('Rückgängig');
    expect(screen.getByRole('alert')).not.toHaveTextContent('zurückgelegt');
  });

  it('says without "Undo" that "Restore all" brought nothing back', () => {
    renderToast({ error: true, undo: { kind: 'restore', ok: false, count: 0, total: 2, reason: 'not_in_trash', fromTrashView: true } });
    expect(screen.getByRole('alert')).toHaveTextContent('Wiederherstellen nicht möglich: nicht mehr im Papierkorb');
  });

  it('says when nothing could be brought back', () => {
    renderToast({ error: true, undo: { kind: 'restore', ok: false, count: 0, total: 2, reason: 'not_in_trash' } });
    expect(screen.getByRole('alert')).toHaveTextContent('Rückgängig nicht möglich: nicht mehr im Papierkorb');
  });

  it('mentions models that came back under a new name and companions left in the trash', () => {
    renderToast({ undo: { kind: 'restore', ok: true, count: 3, total: 3, renamed: 1, companionsKept: 2 } });
    const toast = screen.getByRole('status');
    expect(toast).toHaveTextContent('3 Modelle aus dem Papierkorb zurückgeholt. 1 davon unter neuem Namen, weil der alte inzwischen vergeben ist. 2 Begleitdateien blieben im Papierkorb.');
  });

  it('shows a web refusal text as it comes', () => {
    renderToast({ error: true, undo: { kind: 'restore', ok: false, count: 0, total: 1, reason: 'Der Server hat die Aktion abgelehnt.' } });
    expect(screen.getByRole('alert')).toHaveTextContent('Rückgängig nicht möglich: Der Server hat die Aktion abgelehnt.');
  });
});

describe('folder trash notice', () => {
  const result = { trashedModelCount: 2, trashedFileIds: ['1', '2'], failed: [], removedFolderCount: 1, keptOnDisk: [] };

  it('offers undo next to the outcome and stays fifteen seconds', () => {
    vi.useFakeTimers();
    try {
      const onUndo = vi.fn(); const onDone = vi.fn();
      render(<LanguageProvider><FolderTrashToast result={result} onUndo={onUndo} onDone={onDone} /></LanguageProvider>);
      expect(screen.getByRole('status')).toHaveTextContent('2 Modelle in den Papierkorb gelegt.');
      fireEvent.click(screen.getByRole('button', { name: 'Rückgängig' }));
      expect(onUndo).toHaveBeenCalledTimes(1);
      act(() => { vi.advanceTimersByTime(14000); });
      expect(onDone).not.toHaveBeenCalled();
      act(() => { vi.advanceTimersByTime(1000); });
      expect(onDone).toHaveBeenCalledTimes(1);
    } finally { vi.useRealTimers(); }
  });

  it('has no undo button without a handler and keeps its eight seconds', () => {
    vi.useFakeTimers();
    try {
      const onDone = vi.fn();
      render(<LanguageProvider><FolderTrashToast result={result} onDone={onDone} /></LanguageProvider>);
      expect(screen.queryByRole('button', { name: 'Rückgängig' })).toBeNull();
      act(() => { vi.advanceTimersByTime(8000); });
      expect(onDone).toHaveBeenCalledTimes(1);
    } finally { vi.useRealTimers(); }
  });
});

it('has the new texts in every language, with a count where one is shown', () => {
  for (const language of [de, en, es, fr]) {
    for (const key of ['undoDoneRestore', 'undoRestoreRenamed', 'undoRestoreCompanionsKept'] as const) {
      expect(language[key].one).toContain('{count}');
      expect(language[key].other).toContain('{count}');
    }
    expect(language.undoReasonNotInTrash).not.toBe('');
    expect(language.trashRestoreAll).not.toBe('');
  }
});
