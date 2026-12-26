import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
vi.mock('../lib/transport', () => ({ invoke: vi.fn().mockResolvedValue([]) }));
import { WhatsNewDialog } from './WhatsNewDialog';
import { releaseNotes } from '../lib/releaseNotes';
import { ContextMenu } from './ContextMenu';
import { ViewerErrorCard } from './ViewerErrorCard';
import { KeyboardTipsDialog, EmptyCatalogTips } from './KeyboardTipsDialog';
import { LanguageProviderWithDiagnostics } from '../test/renderWithDiagnostics';
import { makeModelFile } from '../test/factories';
import { de } from '../i18n/de';
import { invoke } from '../lib/transport';
import { login, authenticationFailed } from '../lib/webSession';
beforeEach(() => { vi.stubEnv('VITE_TARGET', 'web'); localStorage.clear(); });
afterEach(() => { cleanup(); authenticationFailed(401); vi.unstubAllGlobals(); vi.clearAllMocks(); vi.unstubAllEnvs(); });
it.each(['model', 'collection'])('does not mount %s mutation context menus even if requested directly', kind => {
  const action = vi.fn();
  const common = { x: 0, y: 0, onClose: action };
  render(<LanguageProviderWithDiagnostics>{kind === 'collection'
    ? <ContextMenu {...common} collectionActions={{ onRename: action, onDelete: action }} />
    : <ContextMenu {...common} fileId="1" currentName="model.stl" inQueue={false} printed={false}
      onOpenInSlicer={action} onDelete={action} onToggleQueue={action} onTogglePrintStatus={action} onRename={action} />}
  </LanguageProviderWithDiagnostics>);
  expect(screen.queryAllByRole('button').map(b => b.textContent)).toEqual(kind === 'model' ? ['Herunterladen'] : []); expect(invoke).not.toHaveBeenCalled(); expect(action).not.toHaveBeenCalled();
});
it.each(['notFound', 'unsupported'] as const)('hides native and removal actions from %s preview errors', code => {
  const action = vi.fn();
  render(<LanguageProviderWithDiagnostics><ViewerErrorCard error={{ message: 'Preview failed', unexpected: false, code }}
    model={makeModelFile()} noWebGL={false} compact={false} onOpenInSlicer={action} onRemoveFromCatalog={action} />
  </LanguageProviderWithDiagnostics>);
  expect(screen.getByRole('alert')).toBeInTheDocument(); expect(screen.queryByRole('button')).toBeNull();
  expect(action).not.toHaveBeenCalled();
});
it('omits write shortcuts and drag/bulk/context tips but retains navigation help', () => {
  render(<LanguageProviderWithDiagnostics><KeyboardTipsDialog onClose={vi.fn()} /></LanguageProviderWithDiagnostics>);
  for (const text of [de.keyboardToggle, de.keyboardSelectAll, de.keyboardDelete]) expect(screen.queryByText(text)).toBeNull();
  expect(screen.getByText(de.keyboardDetailNavigate)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('tab', { name: de.tipsTab }));
  for (const text of [de.tipDragTitle, de.tipBulkTitle, de.tipContextTitle]) expect(screen.queryByText(text)).toBeNull();
  expect(screen.getByText(de.tipSortTitle)).toBeInTheDocument();
});
it('does not suggest importing or editing in an empty web catalog', () => {
  render(<LanguageProviderWithDiagnostics><EmptyCatalogTips onOpenTips={vi.fn()} /></LanguageProviderWithDiagnostics>);
  expect(screen.getByText(de.webReadOnly)).toBeInTheDocument(); expect(screen.queryByText(de.emptyContextTitle)).toBeNull();
});

it('points an empty web catalog at the upload when the server allows it', async () => {
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(Response.json({ authenticated: true, writable: true, uploadable: true, csrfToken: 'csrf' })));
  await login('test');
  render(<LanguageProviderWithDiagnostics><EmptyCatalogTips onOpenTips={vi.fn()} /></LanguageProviderWithDiagnostics>);
  expect(screen.getByText(de.webEmptyCatalogUpload)).toBeInTheDocument(); expect(screen.queryByText(de.webReadOnly)).toBeNull();
});
it('opens confirmed web file actions only with fileOps capability', async () => {
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(Response.json({ authenticated: true, writable: true, fileOps: true, csrfToken: 'csrf' })));
  await login('test');
  const action = vi.fn();
  render(<LanguageProviderWithDiagnostics><ContextMenu x={0} y={0} onClose={action} fileId="1" currentName="model.stl" inQueue={false} printed={false}
    onOpenInSlicer={action} onDelete={action} onToggleQueue={action} onTogglePrintStatus={action} onRename={action} /></LanguageProviderWithDiagnostics>);
  expect(screen.getByRole('button', { name: 'Umbenennen' })).toBeEnabled();
  expect(screen.getByRole('button', { name: 'Verschieben nach …' })).toBeEnabled();
  fireEvent.click(screen.getByRole('button', { name: 'In den Papierkorb' }));
  expect(screen.getByRole('dialog')).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalled(); expect(action).not.toHaveBeenCalled();
});

it('keeps the empty catalog neutral when writing is enabled without uploads', async () => {
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(Response.json({ authenticated: true, writable: true, uploadable: false, csrfToken: 'csrf' })));
  await login('test');
  render(<LanguageProviderWithDiagnostics><EmptyCatalogTips onOpenTips={vi.fn()} /></LanguageProviderWithDiagnostics>);
  expect(screen.getByText(de.webEmptyCatalogWritable)).toBeInTheDocument();
  expect(screen.queryByText(de.webReadOnly)).toBeNull();
  expect(screen.queryByText(de.webEmptyCatalogUpload)).toBeNull();
});

it.each(['de', 'en', 'es', 'fr'] as const)('shows web news without desktop splitter entries in %s', language => {
  localStorage.setItem('3mf-katalog-language', language);
  render(<LanguageProviderWithDiagnostics><WhatsNewDialog versions={['0.21.0']} onClose={vi.fn()} /></LanguageProviderWithDiagnostics>);
  const notes = releaseNotes['0.21.0'].notes[language]!;
  expect(screen.getByText(notes.new[7])).toBeInTheDocument();
  for (const text of [...notes.new.slice(0, 5), notes.improved[0], notes.fixed[2]]) expect(screen.queryByText(text)).toBeNull();
});
