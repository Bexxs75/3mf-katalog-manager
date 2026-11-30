import { createRef } from 'react';
import { fireEvent, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { SplitResultPanel } from './SplitResultPanel';
import { show } from './testSupport';
import { de } from '../../i18n/de';

it('uses files order for selection and does not fabricate mesh statistics', () => {
  const onChosen = vi.fn();
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['z.3mf', 'a.3mf'], connectorParts: [] }} chosen={new Set([0, 1])} onChosen={onChosen} saving={null} saved={null} error={null} />);
  fireEvent.click(screen.getByRole('checkbox', { name: /^Teil 1/ }));
  expect(onChosen).toHaveBeenCalledWith(new Set([1]));
  // The engine's working names (part-01.3mf, z.3mf) never show: a part is "Teil n", saved as Name_Teil0n.
  expect(screen.queryByText(/z\.3mf/)).toBeNull();
  expect(document.body).toHaveTextContent(de.splitResultNamesHint);
  // Name, folder and bundle are asked in the save dialog, not here.
  expect(screen.queryByRole('textbox')).toBeNull();
  expect(screen.queryByText(de.splitPartOpen)).toBeNull();
  expect(screen.queryByText(de.splitResultNotExact)).toBeNull();
});

it('shows the filament of every colour part and the notes about the result', () => {
  show(<SplitResultPanel headingRef={createRef()} result={{ sessionId: 's', files: ['part-01.3mf', 'part-02.3mf'], connectorParts: [], notes: ['splitWarnFlatDropped'],
    partColors: { 'part-01.3mf': { filament: 1, color: '#844200', name: 'Bambu PLA Matte' }, 'part-02.3mf': { filament: 4 } } }}
  chosen={new Set([0, 1])} onChosen={vi.fn()} saving={null} saved={null} error={null} />);
  expect(screen.getByRole('checkbox', { name: 'Teil 1 · Filament 1 · Bambu PLA Matte' })).toBeInTheDocument();
  expect(screen.getByRole('checkbox', { name: 'Teil 2 · Filament 4' })).toBeInTheDocument();
  expect(screen.queryByText(/part-0/)).toBeNull();
  expect(screen.getByRole('note')).toHaveTextContent(de.splitWarnFlatDropped);
  const swatch = screen.getByRole('checkbox', { name: /^Teil 1/ }).nextElementSibling as HTMLElement;
  expect(swatch.style.background).toBe('rgb(132, 66, 0)');
});
