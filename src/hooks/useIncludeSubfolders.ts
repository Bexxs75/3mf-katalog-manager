import { useSyncExternalStore } from 'react';
import { subscribeUiSettings } from '../lib/uiSettings';
import { loadIncludeSubfolders, saveIncludeSubfolders } from '../lib/subfolderPreference';

/** Shared UI setting, so the toggle in the header and the one in the settings window stay in step in both windows. */
export function useIncludeSubfolders() {
  return [useSyncExternalStore(subscribeUiSettings, loadIncludeSubfolders), saveIncludeSubfolders] as const;
}
