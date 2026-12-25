import { fireEvent, screen, within } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { SavedPartsList } from './SavedPartsList';
import { show } from './testSupport';
import { de } from '../../i18n/de';

const parts = ['Haus_Teil01.3mf', 'Haus_Teil02.3mf', 'Haus_Teil03.3mf', 'Haus_Teil04.3mf', 'Haus_Teil05.3mf']
  .map((label, index) => ({ id: String(100 + index), label }));

function setup() {
  const onOpen = vi.fn();
  show(<SavedPartsList parts={parts} onOpen={onOpen} />);
  const option = (index: number) => screen.getByRole('option', { name: new RegExp(`Teil0${index + 1}`) });
  const chosen = () => screen.getAllByRole('option').flatMap((item, index) => item.getAttribute('aria-selected') === 'true' ? [index] : []);
  return { onOpen, option, chosen };
}

it('lists the saved parts as a multi-select list and opens all of them when nothing is chosen', () => {
  const { onOpen } = setup();
  expect(screen.getByRole('listbox')).toHaveAttribute('aria-multiselectable', 'true');
  expect(screen.getAllByRole('option')).toHaveLength(5);
  expect(screen.getByRole('status')).toHaveTextContent(de.splitSavedPartsCount.replace('{0}', '0').replace('{1}', '5'));
  fireEvent.click(screen.getByRole('button', { name: de.splitOpenAllInSlicer }));
  expect(onOpen).toHaveBeenCalledWith(['100', '101', '102', '103', '104']);
});

it('a click chooses one part, Ctrl+click and Cmd+click add or remove, and the state is also a word', () => {
  const { onOpen, option, chosen } = setup();
  fireEvent.click(option(1));
  expect(chosen()).toEqual([1]);
  expect(within(option(1)).getByText(de.splitPartSelectedState)).toBeInTheDocument();
  fireEvent.click(option(3), { ctrlKey: true });
  fireEvent.click(option(4), { metaKey: true });
  expect(chosen()).toEqual([1, 3, 4]);
  fireEvent.click(option(3), { ctrlKey: true });
  expect(chosen()).toEqual([1, 4]);
  fireEvent.click(option(0));
  expect(chosen()).toEqual([0]);
  fireEvent.click(option(2), { ctrlKey: true });
  fireEvent.click(screen.getByRole('button', { name: de.openSelectionInSlicer }));
  expect(onOpen).toHaveBeenCalledWith(['100', '102']);
});

it('Shift+click chooses the range from the last plain click, in file order', () => {
  const { onOpen, option, chosen } = setup();
  fireEvent.click(option(1));
  fireEvent.click(option(3), { shiftKey: true });
  expect(chosen()).toEqual([1, 2, 3]);
  fireEvent.click(screen.getByRole('button', { name: de.openSelectionInSlicer }));
  expect(onOpen).toHaveBeenCalledWith(['101', '102', '103']);
});

it('Ctrl+A and Cmd+A choose all parts, Escape clears the choice', () => {
  const { option, chosen } = setup();
  fireEvent.keyDown(screen.getByRole('listbox'), { key: 'a', ctrlKey: true });
  expect(chosen()).toEqual([0, 1, 2, 3, 4]);
  fireEvent.keyDown(screen.getByRole('listbox'), { key: 'Escape' });
  expect(chosen()).toEqual([]);
  fireEvent.keyDown(option(0), { key: 'A', metaKey: true });
  expect(chosen()).toEqual([0, 1, 2, 3, 4]);
});

it('works from the keyboard: arrows move, Space toggles, Shift+arrow extends', () => {
  const { option, chosen } = setup();
  option(0).focus();
  fireEvent.keyDown(option(0), { key: ' ' });
  expect(chosen()).toEqual([0]);
  fireEvent.keyDown(option(0), { key: 'ArrowDown' });
  expect(option(1)).toHaveFocus();
  expect(chosen()).toEqual([0]);
  fireEvent.keyDown(option(1), { key: 'ArrowDown', shiftKey: true });
  expect(option(2)).toHaveFocus();
  expect(chosen()).toEqual([0, 1, 2]);
  fireEvent.keyDown(option(2), { key: 'End' });
  expect(option(4)).toHaveFocus();
  fireEvent.keyDown(option(4), { key: 'Home' });
  expect(option(0)).toHaveFocus();
  // Only one option is in the tab order at a time.
  expect(screen.getAllByRole('option').filter(item => item.tabIndex === 0)).toHaveLength(1);
});

it('offers the same action in the context menu: for the chosen parts, or for just the one under the pointer', () => {
  const { onOpen, option, chosen } = setup();
  fireEvent.click(option(0));
  fireEvent.click(option(2), { ctrlKey: true });
  fireEvent.contextMenu(option(2));
  fireEvent.click(screen.getByRole('menuitem', { name: de.openSelectionInSlicer }));
  expect(onOpen).toHaveBeenLastCalledWith(['100', '102']);
  fireEvent.contextMenu(option(4));
  expect(chosen()).toEqual([4]);
  fireEvent.click(screen.getByRole('menuitem', { name: de.openSelectionInSlicer }));
  expect(onOpen).toHaveBeenLastCalledWith(['104']);
});

it('closes the menu and accepts a new Ctrl+click in the listbox', () => {
  const { option, chosen } = setup();
  fireEvent.contextMenu(option(2), { ctrlKey: true });
  fireEvent.mouseDown(option(3), { ctrlKey: true });
  fireEvent.click(option(3), { ctrlKey: true });
  expect(chosen()).toEqual([2, 3]);
  expect(screen.queryByRole('menu')).toBeNull();

  fireEvent.contextMenu(option(2), { ctrlKey: true });
  fireEvent.mouseDown(option(2), { ctrlKey: true });
  fireEvent.click(option(2), { ctrlKey: true });
  expect(chosen()).toEqual([3]);
});

it('keeps the context selection when WebKit follows contextmenu with a Ctrl+click', () => {
  const { onOpen, option, chosen } = setup();
  fireEvent.contextMenu(option(2), { ctrlKey: true });
  fireEvent.click(option(2), { ctrlKey: true });
  expect(chosen()).toEqual([2]);
  fireEvent.click(screen.getByRole('menuitem', { name: de.openSelectionInSlicer }));
  expect(onOpen).toHaveBeenCalledWith(['102']);

  fireEvent.click(option(1), { ctrlKey: true });
  fireEvent.contextMenu(option(2), { ctrlKey: true });
  fireEvent.click(option(2), { ctrlKey: true });
  expect(chosen()).toEqual([1, 2]);
});

it('opens the context menu from the keyboard (menu key)', () => {
  const { onOpen, option } = setup();
  option(0).focus();
  fireEvent.keyDown(option(0), { key: 'ContextMenu' });
  fireEvent.click(screen.getByRole('menuitem', { name: de.splitOpenAllInSlicer }));
  expect(onOpen).toHaveBeenCalledWith(['100', '101', '102', '103', '104']);
});
