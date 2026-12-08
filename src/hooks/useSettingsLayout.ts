import { useEffect, useState } from 'react';
import { resolveSettingsLayout, resolveSettingsWindow, type SettingsLayout, type SettingsWindowLayout } from '../lib/settingsLayout';

function useWindowWidth() {
  const [windowWidth, setWindowWidth] = useState(() => window.innerWidth);
  useEffect(() => {
    const update = () => setWindowWidth(window.innerWidth);
    update();
    window.addEventListener('resize', update);
    return () => window.removeEventListener('resize', update);
  }, []);
  return windowWidth;
}

/** The settings panel's layout for the current window width; see `resolveSettingsLayout` for the rules. */
export function useSettingsLayout(forceOverlay: boolean): SettingsLayout {
  return resolveSettingsLayout(useWindowWidth(), forceOverlay);
}

/** One or two columns and the window width of the settings panel; see `resolveSettingsWindow`. */
export function useSettingsWindow(): SettingsWindowLayout {
  return resolveSettingsWindow(useWindowWidth());
}
