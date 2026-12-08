import { useEffect, useId, useRef, useState, type KeyboardEvent } from 'react';
import { SettingRow } from './SettingsTools';
import { RadioSegments } from './RadioSegments';
import { SETTING_DEFAULTS } from '../lib/settingsSession';
import { useT } from '../i18n/LanguageContext';
import { FILAMENT_PALETTE } from '../lib/filamentColors';
import { isViewerColor, useViewerColor, type ViewerColorMode } from '../hooks/useViewerColor';

const MODES: ViewerColorMode[] = ['file', 'gray', 'custom'];

/** How the 3D view colors a model. Saved preview images are not affected. */
export function ViewerColorSettings() {
  const t = useT();
  const { mode, customColor, setMode, setCustomColor } = useViewerColor();
  const [draft, setDraft] = useState(customColor);
  const hintId = useId();
  const swatches = useRef<(HTMLButtonElement | null)[]>([]);
  // One tab stop for the palette; the arrow keys move and select inside it (radio group behavior).
  const selected = FILAMENT_PALETTE.indexOf(customColor);
  const tabStop = selected >= 0 ? selected : 0;
  const onSwatchKey = (e: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const last = FILAMENT_PALETTE.length - 1;
    const next = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? (index + 1) % (last + 1)
      : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? (index + last) % (last + 1)
      : e.key === 'Home' ? 0 : e.key === 'End' ? last : -1;
    if (next < 0) return;
    e.preventDefault();
    setCustomColor(FILAMENT_PALETTE[next]);
    swatches.current[next]?.focus();
  };
  useEffect(() => { setDraft(customColor); }, [customColor]);
  const label: Record<ViewerColorMode, string> = {
    file: t('viewerColorModeFile'), gray: t('viewerColorModeGray'), custom: t('viewerColorModeCustom'),
  };
  const description: Record<ViewerColorMode, string> = {
    file: t('viewerColorModeFileHelp'), gray: t('viewerColorModeGrayHelp'), custom: t('viewerColorModeCustomHelp'),
  };
  const commit = (text: string) => {
    setDraft(text);
    const normalized = text.startsWith('#') ? text : `#${text}`;
    if (isViewerColor(normalized.toLowerCase())) setCustomColor(normalized.toLowerCase());
  };
  const draftInvalid = !isViewerColor((draft.startsWith('#') ? draft : `#${draft}`).toLowerCase());
  return <SettingRow id="viewerColor" value={mode} label={t('viewerColorModeLegend')} keywords="3d viewer model color colour grey gray farbe"
    onReset={() => setMode(SETTING_DEFAULTS.viewerColor)}>
    <RadioSegments className="mt-4" legend={t('viewerColorModeLegend')}
      options={MODES.map(value => ({ value, label: label[value] }))} value={mode} onChange={setMode} />
    <div className="mt-2 font-medium tabular-nums text-caption leading-relaxed text-[var(--ink-3)]">{description[mode]}</div>
    {mode === 'custom' && <div className="mt-2 flex flex-col gap-2">
      <div role="radiogroup" aria-label={t('viewerColorCustomPalette')} className="grid grid-cols-8 gap-1.5 w-fit">
        {FILAMENT_PALETTE.map((hex, index) => <button key={hex} type="button" role="radio" aria-checked={customColor === hex} aria-label={hex}
          ref={node => { swatches.current[index] = node; }} tabIndex={index === tabStop ? 0 : -1}
          onClick={() => setCustomColor(hex)} onKeyDown={e => onSwatchKey(e, index)} style={{ backgroundColor: hex }}
          className={`hover:border-[var(--accent)] w-6 h-6 rounded-[4px] border border-[var(--line-strong)] cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${customColor === hex ? 'outline outline-2 outline-offset-1 outline-[var(--accent)]' : ''}`} />)}
      </div>
      <div className="flex items-center gap-2">
        <span aria-hidden className="w-7 h-7 rounded-[4px] border border-[var(--line-strong)] flex-none" style={{ backgroundColor: customColor }} />
        <input value={draft} onChange={e => commit(e.target.value)} maxLength={7}
          // Leaving the field settles it on the color in effect: unfinished text does not stay behind (the swatch and the 3D view show that color).
          onBlur={() => setDraft(customColor)} placeholder="#d0603f"
          aria-label={t('viewerColorCustomHex')} aria-invalid={draftInvalid} aria-describedby={draftInvalid ? hintId : undefined}
          className="w-28 h-8 px-2 rounded-md border border-[var(--line-strong)] bg-[var(--panel)] text-[var(--ink)] font-medium tabular-nums text-small focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]" />
      </div>
      {draftInvalid && <p id={hintId} role="status" className="text-caption text-[var(--ink-2)]">{t('viewerColorCustomInvalid')}</p>}
    </div>}
  </SettingRow>;
}
