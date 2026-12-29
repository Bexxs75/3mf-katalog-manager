import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { SourceImportProgress } from './SourceImportProgress';

afterEach(() => {
  cleanup();
  localStorage.removeItem('3mf-katalog-language');
});

function show(count: number, kind: string | null = null, params?: string[]) {
  localStorage.setItem('3mf-katalog-language', 'de');
  const files = Array.from({ length: count }, (_, i) => ({
    uploadId: String(i), name: `file-${i}.obj`, state: 'invalid', kind: 'source_changed',
    fileId: null, existingFileId: null,
  }));
  const job = {
    jobId: 'copy', state: kind ? 'failed' : 'completed', current: null,
    total: count, done: count, files, kind, params,
  };
  render(<LanguageProvider>
    <SourceImportProgress job={job} error={null} sourceName="NAS" onCancel={vi.fn()} onClose={vi.fn()} />
  </LanguageProvider>);
}

it('shows five missing files and reveals the other 103 on request', () => {
  show(108);
  expect(screen.getAllByRole('listitem')).toHaveLength(5);
  expect(screen.getByText('… und 103 weitere.')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Alle anzeigen' }));
  expect(screen.getAllByRole('listitem')).toHaveLength(108);
  expect(screen.getByText(/file-107\.obj/)).toBeInTheDocument();
  expect(screen.queryByText(/103 weitere/)).toBeNull();
});

it('has no extra line or button for five files', () => {
  show(5);
  expect(screen.getAllByRole('listitem')).toHaveLength(5);
  expect(screen.queryByText(/weitere\./)).toBeNull();
  expect(screen.queryByRole('button', { name: 'Alle anzeigen' })).toBeNull();
});

it.each(['sourceFolderDisconnected', 'sourceFolderUnreadable', 'sourceFolderMoved'])(
  'names the selected folder and file for %s', kind => {
    show(0, kind, ['NAS/Modelle', 'Rad.obj']);
    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('NAS/Modelle');
    expect(alert).toHaveTextContent('Rad.obj');
    if (kind === 'sourceFolderDisconnected') expect(alert).toHaveTextContent('Netzlaufwerk getrennt?');
  },
);

it('names an unavailable mount even before the first file', () => {
  show(0, 'sourceFolderDisconnected', ['NAS/Modelle']);
  expect(screen.getByRole('alert')).toHaveTextContent('„NAS/Modelle“ ist leer oder nicht erreichbar');
});

it('identifies a destination write failure', () => {
  show(0, 'sourceImportWriteFailed', ['Katalog']);
  expect(screen.getByRole('alert')).toHaveTextContent('Zielordner „Katalog“');
});

it.each(['sourceFolderMoved', 'sourceFolderUnreadable', 'sourceFolderDisconnected'])(
  'names the selected folder before the first file for %s', kind => {
    show(0, kind, ['NAS/Modelle']);
    expect(screen.getByRole('alert')).toHaveTextContent('NAS/Modelle');
  },
);

it('suggests checking the share when the selection has become empty', () => {
  show(0);
  expect(screen.getByRole('status')).toHaveTextContent('Freigabe verbunden?');
});

it('names an empty catalog mount when copying from a source', () => {
  show(0, 'catalogRootNotMounted', ['Drucke']);
  expect(screen.getByRole('alert')).toHaveTextContent('Drucke');
});

it('hints at an empty folder without calling the copy a failure', () => {
  localStorage.setItem('3mf-katalog-language', 'de');
  render(<LanguageProvider>
    <SourceImportProgress job={{ jobId: 'copy', state: 'completed', current: null, total: 0, done: 0, files: [], kind: null, empty: true }}
      error={null} sourceName="NAS" onCancel={vi.fn()} onClose={vi.fn()} />
  </LanguageProvider>);
  expect(screen.queryByRole('alert')).toBeNull();
  expect(screen.getByRole('status')).toHaveTextContent('Ordner leer. Ist das Laufwerk oder die Netzfreigabe eingehängt?');
});
