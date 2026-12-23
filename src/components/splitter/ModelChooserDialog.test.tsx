import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../../test/renderWithDiagnostics';
import { UiDensityProvider } from '../../hooks/UiDensityContext';
import { de } from '../../i18n/de';
import { makeModelFile } from '../../test/factories';
import { ModelChooserDialog, fitDialog } from './ModelChooserDialog';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('../ModelViewer', () => ({ ModelViewer: () => null }));
vi.mock('../../hooks/useModelImages', () => ({ useModelImages: () => new Map() }));

const onClose = vi.fn();
const show = async () => {
  const view = render(<LanguageProvider><UiDensityProvider><ModelChooserDialog models={[makeModelFile({ id: '1', name: 'Box.stl', fileType: 'stl' })]} folders={[]} onPick={vi.fn()} onClose={onClose} /></UiDensityProvider></LanguageProvider>);
  return { view, dialog: await screen.findByRole('dialog', { name: de.splitterAreaPick }) };
};
beforeEach(() => {
  localStorage.setItem('3mf-katalog-language', 'de');
  onClose.mockReset();
  vi.mocked(invoke).mockReset().mockResolvedValue({ sort: 'size', ascending: false });
  Object.assign(window, { innerWidth: 1400, innerHeight: 900 });
});

it('opens centred with the remembered view and the search focused', async () => {
  const { dialog } = await show();
  expect(dialog).toHaveStyle({ left: '150px', top: '100px', width: '1100px', height: '700px' });
  expect(screen.getByRole('button', { name: de.sortSizeDesc })).toBeInTheDocument();
  expect(screen.getByRole('combobox', { name: de.splitterAreaSearch })).toHaveFocus();
});

it('moves by its header but not by the search field, and never out of reach', async () => {
  const { dialog } = await show();
  const header = screen.getByRole('heading', { name: de.splitterAreaPick });
  fireEvent.pointerDown(header, { button: 0, clientX: 300, clientY: 110 });
  fireEvent.pointerMove(window, { clientX: 350, clientY: 130 });
  expect(dialog).toHaveStyle({ left: '200px', top: '120px' });
  fireEvent.pointerMove(window, { clientX: 9000, clientY: -9000 });
  expect(dialog).toHaveStyle({ left: '1320px', top: '0px' });
  fireEvent.pointerUp(window);
  fireEvent.pointerMove(window, { clientX: 300, clientY: 110 });
  expect(dialog).toHaveStyle({ left: '1320px' });
  fireEvent.pointerDown(screen.getByRole('combobox', { name: de.splitterAreaSearch }), { button: 0, clientX: 0, clientY: 0 });
  fireEvent.pointerMove(window, { clientX: -200, clientY: 0 });
  expect(dialog).toHaveStyle({ left: '1320px' });
});

it('changes its size at the corner and follows a smaller app window', async () => {
  const { dialog } = await show();
  fireEvent.pointerDown(dialog.querySelector('[data-chooser-grip]')!, { button: 0, clientX: 0, clientY: 0 });
  fireEvent.pointerMove(window, { clientX: -200, clientY: -9000 });
  expect(dialog).toHaveStyle({ width: '900px', height: '480px' });
  fireEvent.pointerUp(window);
  Object.assign(window, { innerWidth: 700, innerHeight: 450 });
  fireEvent(window, new Event('resize'));
  expect(dialog).toHaveStyle({ width: '668px', height: '418px' });
});

it('closes with its button and stores a change made just before', async () => {
  const { view } = await show();
  fireEvent.click(screen.getByRole('button', { name: de.sortSizeDesc }));
  fireEvent.click(screen.getByRole('button', { name: de.splitterClose }));
  expect(onClose).toHaveBeenCalledOnce();
  view.unmount();
  expect(invoke).toHaveBeenCalledWith('set_model_picker_prefs', { prefs: expect.objectContaining({ sort: 'size', ascending: true }) });
});

it('keeps a dialog larger than the area inside it', () => {
  expect(fitDialog({ x: -5000, y: 5000, width: 1100, height: 700 }, { width: 800, height: 600 })).toEqual({ x: -688, y: 560, width: 768, height: 568 });
});
