import { useEffect, useRef, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { getSettingsWindowPrefs, setSettingsWindowPrefs } from '../lib/settingsWindow';
import { toAppError, type AppError } from '../lib/errors';
import type { SizeMode } from '../lib/settingsWindowSize';
import { RadioSegments } from './RadioSegments';
import { useSectionContent } from './SettingsSection';
import { SettingLoadStatus, SettingSaveStatus, useLoadedSetting } from './SettingState';

/**
 * "Remember the size of the settings window": ask when closing (default), always keep, or never keep.
 * Only the settings window shows it; the panel inside the main window has no size of its own.
 */
export function SettingsWindowSizeSetting() {
  const t = useT();
  const { value: prefs, confirm, state, error: loadError, reload } = useLoadedSetting(getSettingsWindowPrefs);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const mounted = useRef(true);
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);
  useSectionContent(true);

  async function save(patch: Parameters<typeof setSettingsWindowPrefs>[0]) {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const next = await setSettingsWindowPrefs(patch);
      if (mounted.current) confirm(next);
    } catch (e) {
      if (mounted.current) setError(toAppError(e));
    } finally {
      if (mounted.current) setBusy(false);
    }
  }

  if (!prefs) return <SettingLoadStatus state={state} label={t('settingsWindowSizeTitle')} error={loadError} onReload={() => void reload()} className="mt-1" />;
  const options: { value: SizeMode; label: string }[] = [
    { value: 'ask', label: t('settingsWindowSizeAsk') },
    { value: 'always', label: t('settingsWindowSizeAlways') },
    { value: 'never', label: t('settingsWindowSizeNever') },
  ];
  const hint = { ask: t('settingsWindowSizeHintAsk'), always: t('settingsWindowSizeHintAlways'), never: t('settingsWindowSizeHintNever') }[prefs.mode];
  const remembered = prefs.width && prefs.height
    ? t('settingsWindowSizeRemembered').replace('{width}', String(prefs.width)).replace('{height}', String(prefs.height))
    : t('settingsWindowSizeRememberedNone');
  return <div className="mt-3" data-setting-window-size>
    <SettingLoadStatus keptValue state={state} error={loadError} onReload={() => void reload()} />
    <RadioSegments<SizeMode> legend={t('settingsWindowSizeTitle')} options={options} value={prefs.mode} disabled={busy}
      onChange={mode => void save({ mode })} />
    <p className="mt-1 text-caption leading-[1.4] text-[var(--ink-3)]">{hint}</p>
    <div className="mt-1 flex items-center gap-2 text-caption">
      <span>{remembered}</span>
      <button type="button" disabled={busy || !(prefs.width && prefs.height)} onClick={() => void save({ resetSize: true })}
        className="ml-auto underline text-[var(--ink-2)] disabled:opacity-40 focus-visible:outline-2">{t('settingsWindowSizeReset')}</button>
    </div>
    <SettingSaveStatus saving={busy} error={error} keptValue className="mt-1" />
  </div>;
}

