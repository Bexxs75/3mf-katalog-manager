import { uiSettings } from './uiSettings';

export const INCLUDE_SUBFOLDERS_KEY = '3mf-katalog-include-subfolders';

/** Whether a chosen folder also shows the models of its subfolders; on unless the user turned it off. */
export function loadIncludeSubfolders(): boolean {
  try {
    return uiSettings.getItem(INCLUDE_SUBFOLDERS_KEY) !== 'false';
  } catch {
    return true;
  }
}

export function saveIncludeSubfolders(include: boolean): void {
  try {
    uiSettings.setItem(INCLUDE_SUBFOLDERS_KEY, String(include));
  } catch {
    // Storage blocked: the choice only applies to this session.
  }
}
