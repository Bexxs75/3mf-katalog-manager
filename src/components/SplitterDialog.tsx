import { useCallback, useEffect, useRef, useState } from 'react';
import { useT } from '../i18n/LanguageContext';
import { displayName } from '../lib/displayName';
import { toAppError, type AppError } from '../lib/errors';
import { getSplitterEngineInfo, type EngineInfo } from '../lib/api/addons';
import { ErrorText } from '../diagnostics/ErrorText';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';

type Load = { status: 'loading' } | { status: 'ready'; info: EngineInfo } | { status: 'failed'; error: AppError };

interface Props {
  /** File name of the model the dialog was opened for. */
  modelName: string;
  onClose: () => void;
  /** Jumps to the settings entry where the add-on is installed or repaired. */
  onOpenAddons: () => void;
}

/**
 * Frame of the model splitter. For now it only proves that the installed add-on starts and answers; the
 * splitting tools are added to this window later, so the dialog already owns its focus handling and states.
 */
export function SplitterDialog({ modelName, onClose, onOpenAddons }: Props) {
  const t = useT();
  const [load, setLoad] = useState<Load>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  const closeRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    let current = true;
    setLoad({ status: 'loading' });
    getSplitterEngineInfo().then(
      info => { if (current) setLoad({ status: 'ready', info }); },
      error => { if (current) setLoad({ status: 'failed', error: toAppError(error) }); },
    );
    return () => { current = false; };
  }, [attempt]);

  // The retry button disappears while loading; hand focus to a button that stays instead of dropping it to the page.
  const retry = useCallback(() => { closeRef.current?.focus(); setAttempt(n => n + 1); }, []);

  const row = (label: string, value: string) => (
    <div className="flex gap-3 py-1 border-b border-[var(--line)] last:border-b-0">
      <dt className="w-40 flex-none text-[var(--ink-2)]">{label}</dt>
      <dd className="m-0 min-w-0 break-words tabular-nums">{value}</dd>
    </div>
  );

  return (
    <CatalogActionDialog title={t('splitterName')} onClose={onClose}
      footer={
        <div className="flex flex-wrap justify-end gap-2">
          {load.status === 'failed' && <>
            <button type="button" className={catalogActionButton} onClick={retry}>{t('splitterRetry')}</button>
            <button type="button" className={catalogActionButton} onClick={onOpenAddons}>{t('splitterGoToAddons')}</button>
          </>}
          <button ref={closeRef} type="button" data-initial-focus className={catalogActionButton} onClick={onClose}>{t('splitterClose')}</button>
        </div>
      }>
      <p className="text-small text-[var(--ink-2)] break-words">{displayName(modelName)}</p>
      {load.status === 'loading' && <p role="status">{t('splitterStarting')}</p>}
      {load.status === 'failed' && <p role="alert" className="text-[var(--crit)] break-words"><ErrorText error={load.error} /></p>}
      {load.status === 'ready' && (
        <>
          <dl className="m-0 text-small">
            {row(t('splitterInfoEngine'), load.info.engine)}
            {row(t('splitterInfoVersion'), load.info.version)}
            {row(t('splitterInfoProtocol'), String(load.info.protocol))}
            {row(t('splitterInfoGeometry'), load.info.geometry ?? t('splitterInfoGeometryNone'))}
            {row(t('splitterInfoPing'), t('splitterInfoPingValue').replace('{0}', String(load.info.pingMs)))}
          </dl>
          <p className="text-small text-[var(--ink-2)]">{t('splitterToolsLater')}</p>
        </>
      )}
    </CatalogActionDialog>
  );
}
