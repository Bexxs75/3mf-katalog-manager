import { useEffect, useMemo, useRef } from 'react';
import { emit, listen } from '../lib/events';
import { exportSettingsBaseline, restartSettingsBaseline } from '../lib/settingsSession';
import { expectSettingsPeer } from '../lib/uiSettings';
import { SETTINGS_EVENTS, isSortDirection, isSortKey, type SettingsAction, type SettingsMainState } from '../lib/settingsEvents';
import { usePrintDataReread } from '../hooks/usePrintDataReread';
import { useSettingsChanged } from '../hooks/useSettingsSync';

type MainFacts = Omit<SettingsMainState, 'reread' | 'baseline'>;

export interface SettingsWindowActions {
  openPrinters: () => void;
  openTips: () => void;
  openWhatsNew: () => void;
  openCatalogSetup: () => void;
  openSlicerInbox: () => void;
  scanCatalogIssues: () => void;
  checkSourceFolders: () => void;
  catalogResetDone: () => void;
  reload: () => void;
  setSort: (sort: SettingsMainState['sort']) => void;
  setSortDirection: (direction: SettingsMainState['sortDirection']) => void;
}

/**
 * The main window's side of the settings window (renders nothing): hands over the facts only the main window
 * knows, carries out what the settings window asks for, and reads settings again that the settings window wrote.
 * It sits inside the print-data provider, because the bulk read of print data lives there.
 */
export function SettingsWindowHost({ facts, actions, onBackendChange }: {
  facts: MainFacts;
  actions: SettingsWindowActions;
  /** The settings window wrote a setting that the backend keeps; read what the main window shows of it again. */
  onBackendChange: () => void;
}) {
  const reread = usePrintDataReread();
  const latest = useRef({ actions, reread, onBackendChange });
  latest.current = { actions, reread, onBackendChange };
  const state = useMemo<Omit<SettingsMainState, 'baseline'>>(() => ({ ...facts, reread: reread.state }), [facts, reread.state]);
  const listening = useRef(false);
  const stateRef = useRef(state);
  stateRef.current = state;

  // The last facts handed over, so an unchanged state is not sent again.
  const lastSent = useRef('');
  const publish = useRef((force: boolean) => {
    const text = JSON.stringify(stateRef.current);
    if (!force && text === lastSent.current) return;
    lastSent.current = text;
    void emit(SETTINGS_EVENTS.mainState, { ...stateRef.current, baseline: exportSettingsBaseline() })
      .catch(error => console.warn('[settings] handing the state to the settings window failed:', error));
  }).current;

  // After the first "ready", every change of these facts is handed over; before, nobody is listening.
  useEffect(() => { if (listening.current) publish(false); }, [state, publish]);

  useSettingsChanged(change => { if (change.kind === 'backend') latest.current.onBackendChange(); });

  useEffect(() => {
    let alive = true;
    const stops: (() => void)[] = [];
    const keep = (pending: Promise<() => void> | void) => {
      Promise.resolve(pending).then(stop => { if (!stop) return; if (alive) stops.push(stop); else stop(); })
        .catch(error => console.warn('[settings] listening for the settings window failed:', error));
    };
    keep(listen(SETTINGS_EVENTS.ready, () => {
      listening.current = true;
      expectSettingsPeer();
      // A new settings window starts counting from the values in effect now, not from those of the app start.
      const { sort, sortDirection } = stateRef.current;
      void restartSettingsBaseline({ sort, sortDirection }, () => publish(true)).then(current => { if (current) publish(true); });
    }));
    keep(listen<SettingsAction>(SETTINGS_EVENTS.action, event => {
      const request = event.payload;
      if (typeof request !== 'object' || request === null) return;
      const { actions: run, reread: job } = latest.current;
      switch (request.action) {
        case 'open-printers': run.openPrinters(); break;
        case 'open-tips': run.openTips(); break;
        case 'open-whats-new': run.openWhatsNew(); break;
        case 'open-catalog-setup': run.openCatalogSetup(); break;
        case 'open-slicer-inbox': run.openSlicerInbox(); break;
        case 'scan-catalog-issues': run.scanCatalogIssues(); break;
        case 'check-source-folders': run.checkSourceFolders(); break;
        case 'catalog-reset-done': run.catalogResetDone(); break;
        case 'reload-main': run.reload(); break;
        case 'set-sort': if (isSortKey(request.value)) run.setSort(request.value); break;
        case 'set-sort-direction': if (isSortDirection(request.value)) run.setSortDirection(request.value); break;
        case 'print-data-reread-start': job.start('settings'); break;
        case 'print-data-reread-cancel': job.cancel(); break;
        case 'print-data-reread-dismiss': if (request.value === 'settings' || request.value === 'selection') job.dismiss(request.value); break;
      }
    }));
    return () => { alive = false; stops.forEach(stop => stop()); };
  }, [publish]);
  return null;
}
