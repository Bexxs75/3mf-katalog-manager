import { useState, type KeyboardEvent } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { AutocompleteInput } from './AutocompleteInput';
import { expectLiteralInput } from '../test/expectLiteralInput';

// Simulates the situation in RestockPopover/SpoolPopoverShell: a
// surrounding element handles Escape itself (there: closes the whole
// popover and discards the input).
function Wrapper({ onParentKeyDown }: { onParentKeyDown: (e: KeyboardEvent) => void }) {
  const [value, setValue] = useState('');
  return (
    <div onKeyDown={onParentKeyDown}>
      <AutocompleteInput value={value} onChange={setValue} options={['Regal 1', 'Regal 2']} />
    </div>
  );
}

describe('AutocompleteInput', () => {
  it('disables system spelling corrections and capitalization', () => {
    render(<AutocompleteInput value="" onChange={vi.fn()} options={['Regal 1']} />);
    expectLiteralInput(screen.getByRole('textbox'));
  });

  it('closes only the open suggestion list on Escape and does not propagate', () => {
    const onParentKeyDown = vi.fn();
    render(<Wrapper onParentKeyDown={onParentKeyDown} />);
    const input = screen.getByRole('textbox');
    fireEvent.focus(input);
    expect(screen.getByText('Regal 1')).toBeInTheDocument();

    fireEvent.keyDown(input, { key: 'Escape' });

    expect(screen.queryByText('Regal 1')).not.toBeInTheDocument();
    expect(onParentKeyDown).not.toHaveBeenCalled();
  });

  it('propagates Escape to the parent when the list is not open', () => {
    const onParentKeyDown = vi.fn();
    render(<Wrapper onParentKeyDown={onParentKeyDown} />);
    const input = screen.getByRole('textbox');
    expect(screen.queryByText('Regal 1')).not.toBeInTheDocument();

    fireEvent.keyDown(input, { key: 'Escape' });

    expect(onParentKeyDown).toHaveBeenCalledTimes(1);
  });
});

it('honors a custom suggestion limit', () => {
  render(<AutocompleteInput value="" onChange={vi.fn()} options={['a', 'b', 'c']} maxSuggestions={2} />);
  fireEvent.focus(screen.getByRole('textbox'));
  expect(screen.getAllByRole('option')).toHaveLength(2);
});

it('retains initial selection and unlimited lists when requested by existing callers', () => {
  const onChange = vi.fn();
  render(<AutocompleteInput value="" onChange={onChange} options={Array.from({ length: 12 }, (_, i) => `Regal ${i}`)} maxSuggestions={Infinity} />);
  const input = screen.getByRole('textbox');
  fireEvent.focus(input);
  expect(screen.getAllByRole('option')).toHaveLength(12);
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(onChange).toHaveBeenCalledWith('Regal 0');
});

it('scrolls keyboard selections into view in a long suggestion list', () => {
  const scrollIntoView = vi.fn();
  render(<AutocompleteInput value="" onChange={vi.fn()} onSubmit={vi.fn()}
    options={Array.from({ length: 20 }, (_, i) => `Tag ${i}`)} maxSuggestions={20} />);
  const input = screen.getByRole('combobox');
  fireEvent.focus(input);
  const last = screen.getAllByRole('option')[19];
  last.scrollIntoView = scrollIntoView;
  fireEvent.keyDown(input, { key: 'ArrowUp' });
  expect(last).toHaveAttribute('aria-selected', 'true');
  expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest' });
});

it('does not scroll the list when the pointer only hovers an option', () => {
  const scrollIntoView = vi.fn();
  render(<AutocompleteInput value="" onChange={vi.fn()} onSubmit={vi.fn()}
    options={Array.from({ length: 20 }, (_, i) => `Tag ${i}`)} maxSuggestions={20} />);
  fireEvent.focus(screen.getByRole('combobox'));
  const option = screen.getAllByRole('option')[15];
  option.scrollIntoView = scrollIntoView;
  fireEvent.mouseMove(option);
  expect(option).toHaveAttribute('aria-selected', 'true');
  expect(scrollIntoView).not.toHaveBeenCalled();
});

describe('AutocompleteInput list pointer handling', () => {
  it('can place the list in the layout instead of floating over the next field (#187)', () => {
    render(<AutocompleteInput value="" onChange={vi.fn()} listInFlow options={['PLA', 'PETG']} />);
    fireEvent.focus(screen.getByRole('textbox'));
    expect(screen.getByRole('listbox')).not.toHaveClass('absolute');
  });

  it('floats the list by default', () => {
    render(<AutocompleteInput value="" onChange={vi.fn()} options={['PLA', 'PETG']} />);
    fireEvent.focus(screen.getByRole('textbox'));
    expect(screen.getByRole('listbox')).toHaveClass('absolute');
  });

  it('keeps focus in the input when the list itself is pressed, e.g. on its scrollbar', () => {
    render(<AutocompleteInput value="" onChange={vi.fn()} onSubmit={vi.fn()} options={['Tag 1', 'Tag 2']} />);
    const input = screen.getByRole('combobox');
    fireEvent.focus(input);
    const notPrevented = fireEvent.mouseDown(screen.getByRole('listbox'));
    expect(notPrevented).toBe(false);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
  });

  it('still selects an option on press', () => {
    const onSubmit = vi.fn();
    render(<AutocompleteInput value="" onChange={vi.fn()} onSubmit={onSubmit} options={['Tag 1', 'Tag 2']} />);
    fireEvent.focus(screen.getByRole('combobox'));
    fireEvent.mouseDown(screen.getByText('Tag 2'));
    expect(onSubmit).toHaveBeenCalledWith('Tag 2');
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
  });

  it('still closes the list on a press outside', () => {
    render(<div><span>outside</span><AutocompleteInput value="" onChange={vi.fn()} options={['Tag 1']} /></div>);
    fireEvent.focus(screen.getByRole('textbox'));
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    fireEvent.mouseDown(screen.getByText('outside'));
    expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
  });

  it('reopens the controlled list while retaining real focus after repeated Escape and click', () => {
    render(<Wrapper onParentKeyDown={vi.fn()} />);
    const input = screen.getByRole('textbox');
    // userEvent is not installed; focus() performs the native focus transition.
    act(() => input.focus());
    fireEvent.click(input);
    expect(document.activeElement).toBe(input);
    for (let i = 0; i < 2; i++) {
      const list = screen.getByRole('listbox');
      expect(list).toBeVisible();
      expect(input).toHaveAttribute('aria-expanded', 'true');
      expect(input).toHaveAttribute('aria-controls', list.id);
      fireEvent.keyDown(input, { key: 'Escape' });
      expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
      expect(input).toHaveAttribute('aria-expanded', 'false');
      expect(input).not.toHaveAttribute('aria-controls');
      expect(document.activeElement).toBe(input);
      fireEvent.click(input);
      expect(document.activeElement).toBe(input);
      expect(screen.getByRole('listbox')).toBeVisible();
      expect(input).toHaveAttribute('aria-expanded', 'true');
      expect(input).toHaveAttribute('aria-controls', screen.getByRole('listbox').id);
    }
  });

  it('shows the list right away when the field is autofocused', () => {
    render(<AutocompleteInput value="" onChange={() => {}} options={['Regal 1']} autoFocus />);
    expect(screen.getByText('Regal 1')).toBeInTheDocument();
  });

  it('keeps the list closed on mount without autoFocus', () => {
    render(<AutocompleteInput value="" onChange={() => {}} options={['Regal 1']} />);
    expect(screen.queryByText('Regal 1')).not.toBeInTheDocument();
  });
});

it('submits the typed text when the list merely opens under a resting pointer', () => {
  const onSubmit = vi.fn();
  render(<AutocompleteInput value="box" onChange={() => {}} options={['sandbox']} onSubmit={onSubmit} aria-label="resting" />);
  const input = screen.getByRole('combobox', { name: 'resting' });
  fireEvent.focus(input);
  // A list that appears under the pointer gets enter/over events, but no movement.
  fireEvent.mouseOver(screen.getByRole('option', { name: 'sandbox' }));
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(onSubmit).toHaveBeenCalledWith('box');
});
