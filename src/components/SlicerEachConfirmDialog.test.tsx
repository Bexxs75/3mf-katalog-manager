import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../test/renderWithDiagnostics';
import { SlicerEachConfirmDialog } from './SlicerEachConfirmDialog';
import { de } from '../i18n/de';

beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

function setup() {
  const props = { onConfirm: vi.fn(), onCancel: vi.fn() };
  render(<LanguageProvider><SlicerEachConfirmDialog count={7} slicerName="Creality Print" {...props} /></LanguageProvider>);
  return props;
}

describe('SlicerEachConfirmDialog', () => {
  it('names the count and the slicer and starts on the safe button', () => {
    setup();
    const dialog = screen.getByRole('dialog', { name: '7 Dateien im Slicer öffnen?' });
    expect(dialog).toHaveTextContent('Creality Print nimmt nicht mehrere Dateien auf einmal an. Jede der 7 Dateien öffnet deshalb ein eigenes Slicer-Fenster.');
    expect(screen.getByRole('button', { name: de.cancel })).toHaveFocus();
  });

  it('confirms only on the explicit button', () => {
    const props = setup();
    fireEvent.click(screen.getByRole('button', { name: de.slicerEachConfirm }));
    expect(props.onConfirm).toHaveBeenCalledTimes(1);
    expect(props.onCancel).not.toHaveBeenCalled();
  });

  it('cancels with the button and with Escape, without starting anything', () => {
    const props = setup();
    fireEvent.click(screen.getByRole('button', { name: de.cancel }));
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(props.onCancel).toHaveBeenCalled();
    expect(props.onConfirm).not.toHaveBeenCalled();
  });
});
