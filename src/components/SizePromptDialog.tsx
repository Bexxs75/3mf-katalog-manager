import { useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useT } from '../i18n/LanguageContext';
import { useModalDialog } from '../hooks/useModalDialog';
import type { SizeAnswer, WindowSize } from '../lib/settingsWindowSize';
import { catalogActionBase, catalogActionButton } from './CatalogActionDialog';

/**
 * "Keep the window size?" while the settings window closes. Enter means yes, Esc closes without changing anything
 * (and never sets the tick, even when it is ticked).
 */
export function SizePromptDialog({ size, direction, onAnswer }: {
  size: WindowSize;
  direction: 'larger' | 'smaller';
  onAnswer: (answer: SizeAnswer) => void;
}) {
  const t = useT();
  const [dontAsk, setDontAsk] = useState(false);
  const titleId = useId();
  const textId = useId();
  const helpId = useId();
  const yesRef = useRef<HTMLButtonElement>(null);
  const ref = useModalDialog({ open: true, onClose: () => onAnswer({ choice: 'dismiss', dontAsk: false }), initialFocus: yesRef, restoreFocus: false });
  const text = t(direction === 'larger' ? 'settingsSizePromptLarger' : 'settingsSizePromptSmaller')
    .replace('{width}', String(size.width)).replace('{height}', String(size.height));
  return createPortal(
    <div className="fixed inset-0 z-[100] bg-black/45 flex items-center justify-center p-4">
      <div ref={ref} role="alertdialog" aria-modal="true" aria-labelledby={titleId} aria-describedby={textId} tabIndex={-1}
        onKeyDown={event => {
          // Enter answers yes even from the tick box; on a button it keeps that button's own meaning.
          if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement)) { event.preventDefault(); onAnswer({ choice: 'yes', dontAsk }); }
        }}
        className="w-full max-w-[460px] rounded-lg border border-[var(--line)] bg-[var(--panel)] text-[var(--ink)] p-5 shadow-[var(--shadow)] text-body space-y-4">
        <h2 id={titleId} className="text-title font-semibold">{t('settingsSizePromptTitle')}</h2>
        <p id={textId}>{text}</p>
        <div>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={dontAsk} aria-describedby={helpId} onChange={event => setDontAsk(event.target.checked)} />
            {t('settingsSizePromptDontAsk')}
          </label>
          <p id={helpId} className="mt-1 text-caption text-[var(--ink-3)]">{t('settingsSizePromptDontAskHelp')}</p>
        </div>
        <div className="flex flex-wrap gap-2 justify-end">
          <button type="button" className={catalogActionButton} onClick={() => onAnswer({ choice: 'no', dontAsk })}>{t('settingsSizePromptNo')}</button>
          <button type="button" ref={yesRef} className={`${catalogActionBase} border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]`}
            onClick={() => onAnswer({ choice: 'yes', dontAsk })}>{t('settingsSizePromptYes')}</button>
        </div>
      </div>
    </div>, document.body,
  );
}
