import { afterEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { makeModelFile } from '../test/factories';
import { TrashView } from './TrashView';

vi.mock('./ModelGrid', () => ({ ModelGrid: () => null }));
vi.mock('./DetailPanel', () => ({ DetailPanel: () => null }));
afterEach(() => vi.restoreAllMocks());

it.each([
  ['source_missing', 'Datei fehlt im Papierkorb'],
  ['target_missing', 'Ordner fehlt'],
  ['folder_not_found', 'Ordner fehlt'],
  ['already_there', 'Datei liegt bereits im Zielordner'],
  ['invalid_id', 'nicht mehr im Katalog'],
  ['not_found', 'nicht mehr im Katalog'],
  ['in_trash', 'nicht mehr im Katalog'],
  ['sensitive_path', 'geschützter Ort'],
  ['name_exists', 'am alten Platz gibt es schon eine Datei mit diesem Namen'],
  ['not_in_trash', 'nicht mehr im Papierkorb'],
  ['error', 'unbekannter Fehler'],
  ['new_code', 'Fehler: new_code'],
])('explains restore failure %s and logs its code once', async (reason, text) => {
  localStorage.setItem('3mf-katalog-language', 'de');
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const trashModels = ['1', '2'].map(id => makeModelFile({ id, deletedAt: '2026-12-01T10:00:00Z' }));
  const onRestoreAll = async () => ({ failed: trashModels.map(({ id }) => ({ id, reason })) });
  render(<LanguageProvider><TrashView trashModels={trashModels} selectedId={null} onSelect={vi.fn()}
    view="grid" confirmEmptyTrash={false} onConfirmEmptyTrashChange={vi.fn()} onEmptyTrash={vi.fn()}
    onRestore={vi.fn()} onRestoreAll={onRestoreAll} onDeletePermanently={vi.fn()} displayPreference="thumbnail" /></LanguageProvider>);
  fireEvent.click(screen.getByRole('button', { name: 'Alle wiederherstellen' }));
  expect(await screen.findByRole('region')).toHaveTextContent(text);
  expect(warn).toHaveBeenCalledExactlyOnceWith('Restore failed:', reason);
});
