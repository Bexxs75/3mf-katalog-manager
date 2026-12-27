import { useCallback } from 'react';
import { useLanguage } from '../../i18n/LanguageContext';

/** Number formatting by the app language (not by the system locale). */
export function useNumberFormat() {
  const { language } = useLanguage();
  return useCallback((value: number, fractionDigits = 0, fixed = false) =>
    (Math.abs(value) < 0.5 * 10 ** -fractionDigits ? 0 : value).toLocaleString(language, { maximumFractionDigits: fractionDigits, ...(fixed && { minimumFractionDigits: fractionDigits }) }), [language]);
}
