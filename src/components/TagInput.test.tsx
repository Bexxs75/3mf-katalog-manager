import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LanguageProvider } from '../i18n/LanguageContext';
import { TagInput } from './TagInput';

function setup(allTags = ['Zebra', 'Gehäuse', 'Gehäuse groß', 'bereits'], tags = ['bereits']) {
  const onAddTag = vi.fn();
  const parent = vi.fn();
  render(<LanguageProvider><div onKeyDown={parent}><TagInput allTags={allTags} tags={tags} onAddTag={onAddTag} /></div></LanguageProvider>);
  return { input: screen.getByRole('combobox'), onAddTag, parent };
}

afterEach(() => localStorage.clear());

describe('TagInput', () => {
  it('renders more than 200 tags and allows selecting the last one', () => {
    const available = Array.from({ length: 205 }, (_, i) => `Tag ${String(i).padStart(3, '0')}`);
    const { input, onAddTag } = setup(available, []);
    fireEvent.focus(input);
    expect(screen.getAllByRole('option')).toHaveLength(205);
    fireEvent.keyDown(input, { key: 'ArrowUp' });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onAddTag).toHaveBeenCalledWith('Tag 204');
  });
  it('wraps long options across the full width without horizontal scrolling', () => {
    const { input } = setup(['LongTag'.repeat(50)], []);
    fireEvent.focus(input);
    expect(screen.getByRole('listbox')).toHaveClass('overflow-x-hidden');
    expect(screen.getByRole('option')).toHaveClass('break-words', 'min-w-0', 'w-full');
  });
  it('filters case-insensitively, preserves umlauts, sorts and excludes assigned tags', () => {
    const { input } = setup();
    fireEvent.focus(input);
    expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(['Gehäuse', 'Gehäuse groß', 'Zebra']);
    fireEvent.change(input, { target: { value: 'GEH' } });
    expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(['Gehäuse', 'Gehäuse groß']);
    fireEvent.change(input, { target: { value: 'HÄU' } });
    expect(screen.getAllByRole('option')).toHaveLength(2);
  });
  it('selects with arrows and Enter and clears the draft', () => {
    const { input, onAddTag } = setup();
    fireEvent.change(input, { target: { value: 'geh' } });
    fireEvent.keyDown(input, { key: 'ArrowDown' });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onAddTag).toHaveBeenCalledWith('Gehäuse');
    expect(input).toHaveValue('');
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
  });
  it('submits the typed value without an explicitly highlighted suggestion', () => {
    const { input, onAddTag } = setup();
    fireEvent.change(input, { target: { value: 'geh' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onAddTag).toHaveBeenCalledWith('geh');
  });
  it('selects by mouse', () => {
    const { input, onAddTag } = setup();
    fireEvent.change(input, { target: { value: 'geh' } });
    fireEvent.mouseDown(screen.getByRole('option', { name: 'Gehäuse groß' }));
    expect(onAddTag).toHaveBeenCalledWith('Gehäuse groß');
  });
  it('consumes only the first Escape and keeps the draft; Tab closes without submitting', () => {
    const { input, onAddTag, parent } = setup();
    fireEvent.change(input, { target: { value: 'geh' } });
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(input).toHaveValue('geh');
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
    expect(parent).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(parent).toHaveBeenCalledOnce();
    fireEvent.focus(input);
    fireEvent.keyDown(input, { key: 'Tab' });
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
    expect(onAddTag).not.toHaveBeenCalled();
  });
  it('shows all available tags when empty, lists all typed matches and excludes canonical aliases', () => {
    const available = Array.from({ length: 20 }, (_, i) => `Tag ${String(i).padStart(2, '0')}`);
    const { input, onAddTag } = setup(['Multipart', 'bereits', ...[...available].reverse()], ['mehrteilig', 'bereits']);
    fireEvent.focus(input);
    expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(available);
    expect(screen.queryByRole('option', { name: 'bereits' })).not.toBeInTheDocument();
    fireEvent.change(input, { target: { value: 't' } });
    expect(screen.getAllByRole('option')).toHaveLength(20);
    expect(screen.queryByRole('option', { name: 'Multipart' })).not.toBeInTheDocument();
    fireEvent.change(input, { target: { value: 'Multipart' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onAddTag).not.toHaveBeenCalled();
  });
});

it('sorts by translated labels and submits the stored canonical label', () => {
  localStorage.setItem('3mf-katalog-language', 'en');
  const { input, onAddTag } = setup(['mehrfarbig', 'miniatur', 'mehrteilig'], []);
  fireEvent.focus(input);
  expect(screen.getByRole('listbox', { name: 'Tag suggestions' })).toBeInTheDocument();
  expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(['Mini', 'Multicolor', 'Multipart']);
  fireEvent.keyDown(input, { key: 'ArrowUp' });
  const selected = screen.getByRole('option', { selected: true });
  expect(input).toHaveAttribute('aria-activedescendant', selected.id);
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(onAddTag).toHaveBeenCalledWith('mehrteilig');
});

describe('TagInput order while typing', () => {
  it('puts tags that start with the typed letter first and finds them by their shown name', () => {
    const { input } = setup(['Abbau', 'Zubehör', 'box', 'Bolzen'], []);
    fireEvent.change(input, { target: { value: 'b' } });
    expect(screen.getAllByRole('option').map(o => o.textContent)).toEqual(['Bolzen', 'Box', 'Abbau', 'Zubehör']);
  });
  it('lists every match, not only the first eight', () => {
    const { input } = setup(Array.from({ length: 12 }, (_, i) => `Teil ${i}`), []);
    fireEvent.change(input, { target: { value: 'teil' } });
    expect(screen.getAllByRole('option')).toHaveLength(12);
  });
});
