import { expectLiteralInput } from '../../test/expectLiteralInput';
import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { SplitSaveDialog, shortenTaken } from './SplitSaveDialog';
import { show } from './testSupport';
import { de } from '../../i18n/de';
import * as splitter from '../../lib/api/splitter';
import * as importExport from '../../lib/api/importExport';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));
vi.mock('../../lib/api/splitter');
vi.mock('../../lib/api/importExport');
const slow = vi.hoisted(() => ({ value: false }));
vi.mock('../StorageSlowNotice', () => ({ useStorageSlow: () => slow.value }));

const plan = (over: Partial<splitter.SavePlan> = {}): splitter.SavePlan => ({
  folder: '/models', defaultFolder: '/models', originalFile: 'Vase.3mf', fileNames: ['Vase-geteilt_Teil01.3mf', 'Vase-geteilt_Teil02.3mf'],
  taken: [], suggestion: null, hitsOriginal: false, existingBundle: null, ...over,
});

function open(target: 'catalog' | 'export' = 'catalog') {
  const handlers = { onCancel: vi.fn(), onConfirm: vi.fn() };
  show(<SplitSaveDialog target={target} sessionId="s1" indices={[0, 1]} format="3mf" originalName="Vase.3mf" defaultName="Vase-geteilt" defaultBundleName="Vase" defaultLink busy={false} error={null} {...handlers} />);
  return { ...handlers, dialog: screen.getByRole('dialog') };
}
const confirmButton = (dialog: HTMLElement, label: string) => within(dialog).getByRole('button', { name: label });

beforeEach(() => {
  slow.value = false;
  vi.mocked(splitter.planSplitSave).mockReset().mockResolvedValue(plan());
  vi.mocked(importExport.pickFolderPath).mockReset();
});

it('pre-fills a new name, says the original stays and lists the new files', async () => {
  const { dialog, onConfirm } = open();
  expect(within(dialog).getByRole('heading', { name: de.splitSaveTitleCatalog })).toBeInTheDocument();
  expect(within(dialog).getByLabelText(de.splitSaveFileName)).toHaveValue('Vase-geteilt');
  expectLiteralInput(within(dialog).getByLabelText(de.splitSaveFileName));
  expect(await within(dialog).findByText(de.splitSaveExplainCatalog.replace('{0}', 'Vase.3mf'))).toBeInTheDocument();
  expect(within(dialog).getByText('Vase-geteilt_Teil01.3mf')).toBeInTheDocument();
  expect(within(dialog).getByText(de.splitSaveFolderOriginal)).toBeInTheDocument();
  expect(splitter.planSplitSave).toHaveBeenCalledWith('s1', [0, 1], '3mf', 'Vase-geteilt', null);
  await waitFor(() => expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeEnabled());
  fireEvent.click(confirmButton(dialog, de.splitSaveConfirmCatalog));
  expect(onConfirm).toHaveBeenCalledWith({ name: 'Vase-geteilt', folder: '/models', linkOriginal: true, bundleName: 'Vase' });
});

it('retains the original and the proposed folder on an unavailable drive', async () => {
  vi.mocked(splitter.planSplitSave).mockRejectedValue({ message: 'storageOffline', expected: true, params: ['/nas/parts'] });
  const { dialog } = open();
  expect(await within(dialog).findByRole('alert')).toHaveTextContent(de.errStorageOffline);
  expect(dialog).toHaveTextContent('Vase.3mf');
  expect(screen.getByTestId('split-save-folder')).toHaveTextContent('/nas/parts');
  expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeDisabled();
});

it('refuses a taken name and offers a free one instead of overwriting', async () => {
  vi.mocked(splitter.planSplitSave).mockImplementation((_s, _i, _f, name) => Promise.resolve(name === 'Vase-geteilt'
    ? plan({ taken: ['Vase-geteilt_Teil02.3mf'], suggestion: 'Vase-geteilt-2' })
    : plan({ fileNames: [`${name}_Teil01.3mf`, `${name}_Teil02.3mf`] })));
  const { dialog, onConfirm } = open();
  const alert = await within(dialog).findByRole('alert');
  expect(alert).toHaveTextContent(de.splitSaveTaken.replace('{0}', 'Vase-geteilt_Teil02.3mf'));
  expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeDisabled();
  fireEvent.click(within(alert).getByRole('button', { name: de.splitSaveUseSuggestion.replace('{0}', 'Vase-geteilt-2') }));
  expect(within(dialog).getByLabelText(de.splitSaveFileName)).toHaveValue('Vase-geteilt-2');
  await waitFor(() => expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeEnabled());
  fireEvent.click(confirmButton(dialog, de.splitSaveConfirmCatalog));
  expect(onConfirm).toHaveBeenCalledWith(expect.objectContaining({ name: 'Vase-geteilt-2' }));
});

it('says so when the name is the original itself', async () => {
  vi.mocked(splitter.planSplitSave).mockResolvedValue(plan({ fileNames: ['Vase.3mf'], taken: ['Vase.3mf'], suggestion: 'Vase-2', hitsOriginal: true }));
  const { dialog } = open();
  expect(await within(dialog).findByRole('alert')).toHaveTextContent(de.splitSaveHitsOriginal);
  expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeDisabled();
});

it('takes another folder from the folder dialog and can go back to the original one', async () => {
  vi.mocked(importExport.pickFolderPath).mockResolvedValue('/elsewhere');
  vi.mocked(splitter.planSplitSave).mockImplementation((_s, _i, _f, _n, folder) => Promise.resolve(plan({ folder: folder ?? '/models' })));
  const { dialog, onConfirm } = open('export');
  expect(await within(dialog).findByText(de.splitSaveExplainExport.replace('{0}', 'Vase.3mf'))).toBeInTheDocument();
  // An export makes no bundle.
  expect(within(dialog).queryByRole('checkbox')).toBeNull();
  fireEvent.click(within(dialog).getByRole('button', { name: de.splitSavePickFolder }));
  await waitFor(() => expect(within(dialog).getByTestId('split-save-folder')).toHaveTextContent('/elsewhere'));
  expect(within(dialog).queryByText(de.splitSaveFolderOriginal)).toBeNull();
  await waitFor(() => expect(confirmButton(dialog, de.splitSaveConfirmExport)).toBeEnabled());
  fireEvent.click(confirmButton(dialog, de.splitSaveConfirmExport));
  expect(onConfirm).toHaveBeenCalledWith({ name: 'Vase-geteilt', folder: '/elsewhere', linkOriginal: false, bundleName: 'Vase' });
  fireEvent.click(within(dialog).getByRole('button', { name: de.splitSaveResetFolder }));
  await waitFor(() => expect(within(dialog).getByTestId('split-save-folder')).toHaveTextContent('/models'));
});

it('lets the bundle be switched off or renamed, and names the bundle the original is in', async () => {
  const { dialog, onConfirm } = open();
  const box = within(dialog).getByRole('checkbox', { name: de.splitSaveBundle });
  expect(box).toBeChecked();
  expect(within(dialog).getByText(de.splitSaveBundleHint)).toBeInTheDocument();
  fireEvent.change(within(dialog).getByLabelText(de.splitSaveBundleName), { target: { value: 'Vase komplett' } });
  expectLiteralInput(within(dialog).getByLabelText(de.splitSaveBundleName));
  await waitFor(() => expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeEnabled());
  fireEvent.click(confirmButton(dialog, de.splitSaveConfirmCatalog));
  expect(onConfirm).toHaveBeenLastCalledWith(expect.objectContaining({ linkOriginal: true, bundleName: 'Vase komplett' }));
  fireEvent.click(box);
  expect(within(dialog).getByText(de.splitSaveNoBundle)).toBeInTheDocument();
  expect(within(dialog).queryByLabelText(de.splitSaveBundleName)).toBeNull();
  fireEvent.click(confirmButton(dialog, de.splitSaveConfirmCatalog));
  expect(onConfirm).toHaveBeenLastCalledWith(expect.objectContaining({ linkOriginal: false }));
});

it('names the bundle the original already belongs to', async () => {
  vi.mocked(splitter.planSplitSave).mockResolvedValue(plan({ existingBundle: 'Vasen-Set' }));
  const { dialog } = open();
  expect(await within(dialog).findByText(de.splitSaveBundleExisting.replace('{0}', 'Vasen-Set'))).toBeInTheDocument();
  expect(within(dialog).queryByLabelText(de.splitSaveBundleName)).toBeNull();
});

it('asks for the names of colour parts with their labels and lists them', async () => {
  vi.mocked(splitter.planSplitSave).mockResolvedValue(plan({ fileNames: ['Dorf-geteilt – Farbe 1 (Weiß).3mf', 'Dorf-geteilt – Farbe 3 (Rot).3mf'] }));
  const labels = ['Farbe 1 (Weiß)', 'Farbe 3 (Rot)'];
  show(<SplitSaveDialog target="catalog" sessionId="s1" indices={[0, 1]} format="3mf" defaultName="Dorf-geteilt" defaultBundleName="Dorf" defaultLink busy={false} error={null}
    onCancel={vi.fn()} onConfirm={vi.fn()} labels={labels} />);
  const dialog = screen.getByRole('dialog');
  expect(await within(dialog).findByText('Dorf-geteilt – Farbe 3 (Rot).3mf')).toBeInTheDocument();
  expect(splitter.planSplitSave).toHaveBeenCalledWith('s1', [0, 1], '3mf', 'Dorf-geteilt', null, labels);
});

it('shortens a long collision list and keeps the footer buttons outside the scrolling body', async () => {
  const taken = Array.from({ length: 9 }, (_, i) => `Vase-geteilt_Teil0${i + 1}.3mf`);
  vi.mocked(splitter.planSplitSave).mockResolvedValue(plan({ fileNames: taken, taken, suggestion: 'Vase-geteilt-2' }));
  const { dialog, onCancel } = open();
  const alert = await within(dialog).findByRole('alert');
  expect(alert).toHaveTextContent(taken.slice(0, 4).join(', '));
  expect(alert).toHaveTextContent(de.splitSaveMore.replace('{0}', '5'));
  expect(alert).not.toHaveTextContent(taken[8]);
  const cancel = within(dialog).getByRole('button', { name: de.splitCancel });
  expect(dialog.querySelector('form')).not.toContainElement(cancel);
  expect(dialog.className).toContain('max-h-[90vh]');
  expect(confirmButton(dialog, de.splitSaveConfirmCatalog)).toBeDisabled();
  fireEvent.click(cancel);
  expect(onCancel).toHaveBeenCalled();
});

it('shortenTaken lists up to the limit and counts the rest', () => {
  const more = (n: number) => `+${n}`;
  expect(shortenTaken(['a', 'b'], 4, more)).toBe('a, b');
  expect(shortenTaken(['a', 'b', 'c', 'd'], 4, more)).toBe('a, b, c, d');
  expect(shortenTaken(['a', 'b', 'c', 'd', 'e', 'f'], 4, more)).toBe('a, b, c, d +2');
});

it('can only be closed while saving once the drive turned out to be slow', () => {
  const dialog = (cancel: () => void) => <SplitSaveDialog target="catalog" sessionId="s1" indices={[0]} format="3mf" defaultName="Vase-geteilt" defaultBundleName="Vase" defaultLink busy error={null} onCancel={cancel} onConfirm={vi.fn()} />;
  const cancel = vi.fn();
  const first = show(dialog(cancel));
  expect(screen.getByRole('button', { name: de.diskSyncClose })).toBeDisabled();
  first.unmount();
  slow.value = true;
  show(dialog(cancel));
  fireEvent.click(screen.getByRole('button', { name: de.diskSyncClose }));
  expect(cancel).toHaveBeenCalledOnce();
});
