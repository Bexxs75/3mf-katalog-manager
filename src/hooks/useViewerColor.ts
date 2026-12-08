import { useSyncExternalStore } from 'react';
import { subscribeUiSettings, uiSettings } from '../lib/uiSettings';

export type ViewerColorMode = 'file' | 'gray' | 'custom';

export const VIEWER_COLOR_MODE_KEY = '3mf-katalog-viewer-color-mode';
export const VIEWER_CUSTOM_COLOR_KEY = '3mf-katalog-viewer-custom-color';
/** The single-color tint the viewer always had; also the starting value of the custom color. */
export const VIEWER_DEFAULT_COLOR = '#d0603f';
/** Mid gray: keeps contrast against both the light and the dark viewer background. */
export const VIEWER_GRAY = '#9a9fa5';

const HEX = /^#[0-9a-f]{6}$/;
export const isViewerColor = (value: string | null | undefined): value is string => !!value && HEX.test(value);

export const readViewerColorMode = (): ViewerColorMode => {
  const stored = uiSettings.getItem(VIEWER_COLOR_MODE_KEY);
  return stored === 'gray' || stored === 'custom' ? stored : 'file';
};
export const readViewerCustomColor = (): string => {
  const stored = uiSettings.getItem(VIEWER_CUSTOM_COLOR_KEY);
  return isViewerColor(stored) ? stored : VIEWER_DEFAULT_COLOR;
};
/** The one color a single-color view uses for the given mode (`file` keeps the app's coral for its own "single color" switch). */
export const viewerSingleColor = (mode: ViewerColorMode, custom: string): string =>
  mode === 'gray' ? VIEWER_GRAY : mode === 'custom' ? custom : VIEWER_DEFAULT_COLOR;

/**
 * How the 3D viewer colors a model, from the "Appearance" settings. Reads the shared UI settings store, so a change in
 * the settings (or in the other window) reaches an open viewer at once. Never affects saved preview images.
 */
export function useViewerColor() {
  const mode = useSyncExternalStore(subscribeUiSettings, readViewerColorMode);
  const customColor = useSyncExternalStore(subscribeUiSettings, readViewerCustomColor);
  return { mode, customColor, setMode: setViewerColorMode, setCustomColor: setViewerCustomColor };
}
export const setViewerColorMode = (mode: ViewerColorMode) => uiSettings.setItem(VIEWER_COLOR_MODE_KEY, mode);
export const setViewerCustomColor = (color: string) => { if (isViewerColor(color)) uiSettings.setItem(VIEWER_CUSTOM_COLOR_KEY, color); };
