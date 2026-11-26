import { useEffect, useId, useRef, useState } from 'react';
import { useLanguage, useT } from '../i18n/LanguageContext';
import { formatBytes } from '../i18n/format';
import { ErrorText } from '../diagnostics/ErrorText';
import { toAppError, type AppError } from '../lib/errors';
import { cancelAddonInstall, removeAddon, type AddonProgress, type AddonStatus } from '../lib/api/addons';
import { publishAddonStatus, startAddonInstall, useAddonStatus } from '../hooks/useAddonStatus';
import { CatalogActionDialog, catalogActionButton } from './CatalogActionDialog';

const primaryButton = 'h-8 px-3 rounded-[3px] border border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)] text-small font-semibold cursor-pointer disabled:opacity-50 disabled:cursor-default focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]';
const plainButton = `${catalogActionButton} focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]`;
const dangerButton = `${plainButton} !border-[var(--crit)] !text-[var(--crit)]`;

// Alternative names people may search for; only the settings search reads them, they are never shown.
const KEYWORDS = 'Splitter Teilen Aufteilen Zerlegen Split Divide Découper Plugin Erweiterung Extension Addon Add-on Complemento';

/** Settings block "Add-ons" (desktop only, not in a container): one entry per optional package. */
export function AddonsSettings() {
  return <div data-setting-keywords={KEYWORDS}><AddonsEntries /></div>;
}

function AddonsEntries() {
  const t = useT();
  const { language } = useLanguage();
  const { status, loading, error: loadError, installing, progress, refresh } = useAddonStatus();
  const [removing, setRemoving] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [actionError, setActionError] = useState<AppError | null>(null);
  const [message, setMessage] = useState('');
  const region = useRef<HTMLDivElement>(null);
  const focusAfter = useRef(false);
  const mounted = useRef(true);
  const nameId = useId();
  useEffect(() => { mounted.current = true; return () => { mounted.current = false; }; }, []);

  const busy = installing || removing;
  // After an action the button that was pressed has turned into another one or vanished; put focus on the main action of the new state.
  useEffect(() => {
    if (busy || !focusAfter.current) return;
    focusAfter.current = false;
    region.current?.querySelector<HTMLElement>('[data-addon-focus]')?.focus();
  }, [busy, status]);

  const install = async () => {
    setActionError(null); setMessage('');
    focusAfter.current = true;
    try {
      await startAddonInstall();
      if (mounted.current) setMessage(t('addonInstalledDone'));
    } catch (e) {
      const appError = toAppError(e);
      if (!mounted.current) return;
      if (appError.message === 'cancelled') setMessage(t('addonCancelled')); else setActionError(appError);
    }
  };

  const remove = async () => {
    setConfirmRemove(false); setRemoving(true); setActionError(null); setMessage('');
    focusAfter.current = true;
    try {
      const next = await removeAddon();
      publishAddonStatus(next);
      if (mounted.current) setMessage(t('addonRemovedDone'));
    } catch (e) {
      if (mounted.current) setActionError(toAppError(e));
    } finally {
      if (mounted.current) setRemoving(false);
    }
  };

  if (!status) {
    if (loadError) {
      return (
        <div className="text-small">
          <p role="alert" className="text-[var(--crit)] break-words"><ErrorText error={loadError} /></p>
          <button type="button" className={`mt-2 ${plainButton}`} onClick={() => void refresh()}>{t('settingReload')}</button>
        </div>
      );
    }
    return <p role="status" className="text-small text-[var(--ink-2)]">{loading ? t('addonChecking') : ''}</p>;
  }
  if (!status.available) return <p className="text-small text-[var(--ink-2)]">{t('addonUnavailableHere')}</p>;

  const stateText = stateLabel(status, t);
  const installLabel = status.state === 'updateAvailable' ? t('addonUpdate') : status.state === 'broken' ? t('addonReinstall') : t('addonInstall');
  const canInstall = status.state !== 'installed';
  const canRemove = status.state !== 'notInstalled';

  return (
    <div ref={region} className="text-small">
      <div className="rounded border border-[var(--line)] bg-[var(--panel)] p-3" role="group" aria-labelledby={nameId}>
        <h4 id={nameId} className="m-0 font-semibold">{t('splitterName')}</h4>
        <p className="mt-1 text-[var(--ink-2)]">{t('addonSplitterDesc')}</p>
        <dl className="m-0 mt-2 grid grid-cols-[auto_1fr] gap-x-4 gap-y-0.5">
          <dt className="text-[var(--ink-2)]">{t('addonStatusLabel')}</dt><dd className="m-0">{stateText}</dd>
          {status.installedVersion && <><dt className="text-[var(--ink-2)]">{t('addonVersionLabel')}</dt><dd className="m-0 tabular-nums">{status.installedVersion}</dd></>}
          {status.sizeBytes !== null && status.state !== 'notInstalled' && <><dt className="text-[var(--ink-2)]">{t('addonSizeLabel')}</dt><dd className="m-0 tabular-nums">{formatBytes(status.sizeBytes, language)}</dd></>}
        </dl>
        {installing ? (
          <InstallProgress progress={progress} onCancel={() => void cancelAddonInstall().catch(() => undefined)} />
        ) : (
          <div className="mt-3 flex flex-wrap gap-2">
            {canInstall && <button type="button" data-addon-focus className={primaryButton} disabled={busy} onClick={() => void install()}>{installLabel}</button>}
            {canRemove && <button type="button" data-addon-focus={canInstall ? undefined : ''} className={dangerButton} disabled={busy} onClick={() => setConfirmRemove(true)}>{t('addonRemove')}</button>}
          </div>
        )}
        {actionError && <p role="alert" className="mt-2 text-[var(--crit)] break-words"><ErrorText error={actionError} /></p>}
        <p role="status" className="mt-2 text-[var(--good)]">{message}</p>
      </div>
      <p className="mt-2 text-caption text-[var(--ink-3)]">{t('addonDownloadNote')}</p>
      {confirmRemove && (
        <CatalogActionDialog title={t('addonRemoveTitle')} onClose={() => setConfirmRemove(false)}>
          <p>{t('addonRemoveText')}</p>
          <div className="flex justify-end gap-2">
            <button type="button" className={plainButton} data-initial-focus onClick={() => setConfirmRemove(false)}>{t('cancel')}</button>
            <button type="button" className={dangerButton} onClick={() => void remove()}>{t('addonRemove')}</button>
          </div>
        </CatalogActionDialog>
      )}
    </div>
  );
}

function stateLabel(status: AddonStatus, t: ReturnType<typeof useT>): string {
  switch (status.state) {
    case 'installed': return t('addonStateInstalled');
    case 'updateAvailable': return t('addonStateUpdate').replace('{0}', status.installedVersion ?? '?').replace('{1}', status.appVersion);
    case 'broken': return t('addonStateBroken');
    default: return t('addonStateNotInstalled');
  }
}

function InstallProgress({ progress, onCancel }: { progress: AddonProgress | null; onCancel: () => void }) {
  const t = useT();
  const { language } = useLanguage();
  const known = progress?.phase === 'download' && progress.total !== null && progress.total > 0;
  const text = !progress ? t('addonInstalling')
    : progress.phase === 'manifest' ? t('addonPhaseManifest')
    : progress.phase === 'verify' ? t('addonPhaseVerify')
    : progress.phase === 'unpack' ? t('addonPhaseUnpack')
    : progress.phase === 'check' ? t('addonPhaseCheck')
    : known ? t('addonPhaseDownload').replace('{0}', formatBytes(progress.done, language)).replace('{1}', formatBytes(progress.total as number, language))
    : t('addonPhaseDownloadUnknown').replace('{0}', formatBytes(progress.done, language));
  const percent = known ? Math.min(100, Math.round((progress.done / (progress.total as number)) * 100)) : null;
  return (
    <div className="mt-3">
      {/* Without a known total the bar has no value attributes, which is how an indeterminate bar is announced. */}
      <div role="progressbar" aria-label={t('addonProgressLabel')} aria-valuetext={text}
        aria-valuemin={known ? 0 : undefined} aria-valuemax={known ? progress.total as number : undefined} aria-valuenow={known ? progress.done : undefined}
        className="h-2 w-full overflow-hidden rounded-full bg-[var(--panel-2)] border border-[var(--line)]">
        <div className={`h-full bg-[var(--accent)] ${percent === null ? 'w-full opacity-40' : ''}`} style={percent === null ? undefined : { width: `${percent}%` }} />
      </div>
      <div className="mt-1 flex flex-wrap items-center gap-3">
        <span className="tabular-nums">{text}</span>
        <button type="button" data-addon-focus className={plainButton} onClick={onCancel}>{t('cancel')}</button>
      </div>
    </div>
  );
}
