import { uiSettings } from './uiSettings';
const STORAGE_KEY = '3mf-katalog-split-where-open';

/** The panel's own choice, or null while the user never opened or closed it (the panel then decides by what it found). */
export function loadWhereOpen(): boolean | null {
  try {
    const value = uiSettings.getItem(STORAGE_KEY);
    return value === 'open' ? true : value === 'closed' ? false : null;
  } catch {
    return null;
  }
}

export function saveWhereOpen(open: boolean): void {
  try {
    uiSettings.setItem(STORAGE_KEY, open ? 'open' : 'closed');
  } catch {
    // Storage blocked: the choice only applies to this session.
  }
}
