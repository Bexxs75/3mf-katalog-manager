import { fireEvent, render, screen, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LanguageProviderWithDiagnostics as LanguageProvider } from '../../test/renderWithDiagnostics';
import { FigurePicker } from './FigurePicker';
import { de } from '../../i18n/de';
import { en } from '../../i18n/en';
import { es } from '../../i18n/es';
import { fr } from '../../i18n/fr';

vi.mock('@tauri-apps/plugin-log', () => ({ error: vi.fn().mockResolvedValue(undefined), warn: vi.fn().mockResolvedValue(undefined), info: vi.fn().mockResolvedValue(undefined), debug: vi.fn().mockResolvedValue(undefined) }));

const rows = [
  { objectId: 3, label: 'Kopf', plate: 1, triangles: 1200, exact: true },
  { objectId: 4, label: 'Arm', plate: 2, triangles: 0, exact: true },
];

function show(chosen: Set<number> | null, extra: { disabled?: boolean } = {}) {
  const onChosen = vi.fn();
  const onHover = vi.fn();
  render(<LanguageProvider><FigurePicker rows={rows} chosen={chosen} onChosen={onChosen} hovered={null} onHover={onHover} {...extra} /></LanguageProvider>);
  return { onChosen, onHover };
}

beforeEach(() => localStorage.setItem('3mf-katalog-language', 'de'));

describe('FigurePicker', () => {
  it('lists every figure with its plate and says what happens to the others', () => {
    show(null);
    const region = screen.getByRole('region', { name: new RegExp(de.splitFigures) });
    expect(region).toHaveTextContent('2 von 2 gewählt');
    expect(region).toHaveTextContent(de.splitFiguresHint);
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).toBeChecked();
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).toHaveAccessibleName(/Platte 1 · 1.200 Dreiecke/);
    expect(screen.getByRole('checkbox', { name: /Arm/ })).toHaveAccessibleName(/Platte 2$/);
    expect(screen.getByRole('button', { name: de.splitFiguresAll })).toBeDisabled();
  });

  it('ticking reports the new choice, the last chosen figure cannot be taken out', () => {
    const { onChosen } = show(new Set([3]));
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).toBeDisabled();
    expect(screen.getByRole('checkbox', { name: /Arm/ })).not.toBeChecked();
    fireEvent.click(screen.getByRole('checkbox', { name: /Arm/ }));
    expect(onChosen).toHaveBeenLastCalledWith(null);
    fireEvent.click(screen.getByRole('button', { name: de.splitFiguresAll }));
    expect(onChosen).toHaveBeenLastCalledWith(null);
  });

  it('marks counts that only come from the simplified preview', () => {
    render(<LanguageProvider><FigurePicker rows={[{ ...rows[0], triangles: 754_909, exact: false }, rows[1]]} chosen={null} onChosen={vi.fn()} hovered={null} onHover={vi.fn()} /></LanguageProvider>);
    expect(screen.getByRole('checkbox', { name: /Kopf/ })).toHaveAccessibleName(/Platte 1 · ca\. 754\.909 Dreiecke in der Vorschau/);
  });

  it('pointing at a figure reports it for the 3D view', () => {
    const { onHover } = show(null);
    const list = screen.getByRole('list');
    fireEvent.mouseEnter(within(list).getAllByRole('listitem')[1]);
    expect(onHover).toHaveBeenLastCalledWith(4);
    fireEvent.focus(screen.getByRole('checkbox', { name: /Kopf/ }));
    expect(onHover).toHaveBeenLastCalledWith(3);
  });

  it('cannot be changed while a calculation runs', () => {
    show(new Set([3]), { disabled: true });
    expect(screen.getByRole('checkbox', { name: /Arm/ })).toBeDisabled();
    expect(screen.getByRole('button', { name: de.splitFiguresAll })).toBeDisabled();
  });

  it('has its texts in every language', () => {
    for (const dict of [de, en, fr, es]) {
      for (const key of ['splitFigures', 'splitFiguresChosen', 'splitFiguresAll', 'splitFiguresHint', 'splitFiguresPickHint', 'splitFigureUnnamed', 'splitFigurePlate', 'splitFigureLast', 'splitFigureTrianglesPreview'] as const) {
        expect(dict[key], key).toBeTruthy();
      }
      expect(dict.splitFiguresChosen).toContain('{1}');
    }
  });
});
