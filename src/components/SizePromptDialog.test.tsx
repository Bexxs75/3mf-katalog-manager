import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { LanguageProvider } from '../i18n/LanguageContext';
import { de } from '../i18n/de';
import { en } from '../i18n/en';
import { es } from '../i18n/es';
import { fr } from '../i18n/fr';
import { SizePromptDialog } from './SizePromptDialog';

const dictionaries = { de, en, es, fr };

function setup(language: keyof typeof dictionaries = 'de', direction: 'larger' | 'smaller' = 'larger') {
  localStorage.setItem('3mf-katalog-language', language);
  const onAnswer = vi.fn();
  render(<LanguageProvider><SizePromptDialog size={{ width: 1000, height: 700 }} direction={direction} onAnswer={onAnswer} /></LanguageProvider>);
  return { onAnswer, dict: dictionaries[language] };
}

describe.each(Object.keys(dictionaries) as (keyof typeof dictionaries)[])('size prompt in %s', language => {
  it('is an alert dialog with the title, the size in the text and the three controls', () => {
    const { dict } = setup(language);
    const dialog = screen.getByRole('alertdialog', { name: dict.settingsSizePromptTitle });
    expect(dialog).toHaveAttribute('aria-modal', 'true');
    expect(dialog).toHaveTextContent('1000 × 700');
    expect(dialog).toHaveAccessibleDescription(dict.settingsSizePromptLarger.replace('{width}', '1000').replace('{height}', '700'));
    expect(screen.getByRole('checkbox', { name: dict.settingsSizePromptDontAsk })).toHaveAccessibleDescription(dict.settingsSizePromptDontAskHelp);
    expect(screen.getByRole('button', { name: dict.settingsSizePromptYes })).toHaveFocus();
    expect(screen.getByRole('button', { name: dict.settingsSizePromptNo })).toBeVisible();
  });

  it('names a smaller window as smaller', () => {
    const { dict } = setup(language, 'smaller');
    expect(screen.getByRole('alertdialog')).toHaveTextContent(dict.settingsSizePromptSmaller.replace('{width}', '1000').replace('{height}', '700'));
  });
});

describe('size prompt answers', () => {
  it('answers with the buttons and the tick', () => {
    const { onAnswer } = setup();
    fireEvent.click(screen.getByRole('button', { name: de.settingsSizePromptYes }));
    expect(onAnswer).toHaveBeenLastCalledWith({ choice: 'yes', dontAsk: false });
    fireEvent.click(screen.getByRole('checkbox', { name: de.settingsSizePromptDontAsk }));
    fireEvent.click(screen.getByRole('button', { name: de.settingsSizePromptNo }));
    expect(onAnswer).toHaveBeenLastCalledWith({ choice: 'no', dontAsk: true });
  });

  it('Enter is yes (also from the tick box), but not when a button has the focus', () => {
    const { onAnswer } = setup();
    const box = screen.getByRole('checkbox', { name: de.settingsSizePromptDontAsk });
    fireEvent.click(box);
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onAnswer).toHaveBeenCalledWith({ choice: 'yes', dontAsk: true });
    onAnswer.mockClear();
    fireEvent.keyDown(screen.getByRole('button', { name: de.settingsSizePromptNo }), { key: 'Enter' });
    expect(onAnswer).not.toHaveBeenCalled();
  });

  it('Esc dismisses and never reports the tick', () => {
    const { onAnswer } = setup();
    fireEvent.click(screen.getByRole('checkbox', { name: de.settingsSizePromptDontAsk }));
    fireEvent.keyDown(screen.getByRole('alertdialog'), { key: 'Escape' });
    expect(onAnswer).toHaveBeenCalledWith({ choice: 'dismiss', dontAsk: false });
  });

  it('keeps the focus inside while it is open', () => {
    setup();
    const outside = document.createElement('button');
    document.body.appendChild(outside);
    outside.focus();
    expect(screen.getByRole('alertdialog').contains(document.activeElement)).toBe(true);
    outside.remove();
  });
});
