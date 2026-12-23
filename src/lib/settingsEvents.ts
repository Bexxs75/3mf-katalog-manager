import type { AppError } from './errors';
import type { SortDirection, SortKey } from '../types';
import type { RereadState } from '../hooks/usePrintDataReread';
import type { UpdaterMirror } from '../hooks/useUpdater';

/**
 * The messages the main window and the settings window send each other (Tauri events, desktop only).
 * Nothing in here touches the Tauri API, so the web build can import it.
 */
export const SETTINGS_EVENTS = {
  /** Either window saved a setting; the other one follows. Payload: `SettingsChange`. */
  changed: 'settings-changed',
  /** The settings window asks the main window to do something only it can do. Payload: `SettingsAction`. */
  action: 'settings-action',
  /** The main window wants the open settings window to show a section. Payload: `SettingsGoto`. The name is also in `settings_window.rs`. */
  goto: 'settings-goto',
  /** The main window tells the settings window what lives only in the main window. Payload: `SettingsMainState`. */
  mainState: 'settings-main-state',
  /** The settings window is listening and wants the current `settings-main-state`. No payload. */
  ready: 'settings-ready',
  /** The main window is going away: the settings window stores what still waits, then answers `flushed`. No payload. The names are also in `settings_window.rs`. */
  flush: 'settings-flush',
  flushed: 'settings-flushed',
  /** The backend showed the settings window without waiting for the page (the late-start reserve). No payload. The name is also in `settings_window.rs`. */
  shown: 'settings-shown',
} as const;

export const SETTINGS_WINDOW_LABEL = 'settings';
export const MAIN_WINDOW_LABEL = 'main';
/** The window that chooses the splitter's model. It only reads, so it never is the source of a change. */
export const MODEL_PICKER_WINDOW_LABEL = 'model-picker';
type WritingWindow = typeof MAIN_WINDOW_LABEL | typeof SETTINGS_WINDOW_LABEL;
export type WindowLabel = WritingWindow | typeof MODEL_PICKER_WINDOW_LABEL;

export type SettingsChange =
  /**
   * A stored preference (the key of `uiSettings`); `value` null means it was removed. `rev` is the sender's logical
   * clock for this change (it has seen every change up to it), so two windows that changed the same key at the same
   * time can both tell which change wins; an announcement without it never overrides a change of the receiver.
   */
  | { source: WindowLabel; kind: 'ui'; key: string; value: string | null; rev?: number }
  /** A setting kept by the backend changed; `command` is the command that wrote it. The receiver reads it again. */
  | { source: WindowLabel; kind: 'backend'; command: string };

/** What the settings window asks of the one updater in the main window. */
export type UpdaterAction = 'updater-check' | 'updater-start' | 'updater-install' | 'updater-retry' | 'updater-later'
  | 'updater-dismiss' | 'updater-notes' | 'updater-channel-changed';

export type SettingsAction =
  | { action: UpdaterAction }
  | { action: 'open-printers' | 'open-tips' | 'open-whats-new' | 'open-catalog-setup' | 'open-slicer-inbox'
    | 'scan-catalog-issues' | 'check-source-folders' | 'catalog-reset-done' | 'reload-main'
    | 'print-data-reread-cancel' }
  | { action: 'set-sort'; value: SortKey }
  | { action: 'set-sort-direction'; value: SortDirection }
  | { action: 'print-data-reread-start' }
  | { action: 'print-data-reread-dismiss'; value: 'settings' | 'selection' };

const SORT_KEYS: readonly SortKey[] = ['name', 'imported', 'modified', 'size', 'vol', 'viewed', 'printStatus'];
export const isSortKey = (value: unknown): value is SortKey => SORT_KEYS.includes(value as SortKey);
export const isSortDirection = (value: unknown): value is SortDirection => value === 'asc' || value === 'desc';

export interface SettingsGoto {
  /** A jump target (`sourceFolders`, `slicers`, ...) or a section id (`appearance`, ...). */
  section: string;
}

/** What only the main window knows; the settings window shows it and sends actions back. */
export interface SettingsMainState {
  modelCount: number;
  folderCount: number;
  cleanupScanning: boolean;
  cleanupError: AppError | null;
  sort: SortKey;
  sortDirection: SortDirection;
  /** An import is running: the settings window locks the same buttons the main window locks. */
  importActive: boolean;
  reread: RereadState;
  /** The one updater lives in the main window; this is what it shows, so both windows agree. */
  update: UpdaterMirror;
  /** The values the "changed" marks compare against, frozen at the start of the program: `[id, value]`. */
  baseline: [string, unknown][];
}

export const isSettingsChange = (value: unknown): value is SettingsChange => {
  if (typeof value !== 'object' || value === null) return false;
  const change = value as Record<string, unknown>;
  if (change.source !== MAIN_WINDOW_LABEL && change.source !== SETTINGS_WINDOW_LABEL) return false;
  if (change.kind === 'ui') return typeof change.key === 'string' && (typeof change.value === 'string' || change.value === null) && (change.rev === undefined || (typeof change.rev === 'number' && Number.isFinite(change.rev)));
  return change.kind === 'backend' && typeof change.command === 'string';
};

/** Which window this page is: every window but the main one carries its name in the address (`?window=settings`). */
export function currentWindowLabel(search = typeof window === 'undefined' ? '' : window.location.search): WindowLabel {
  const name = new URLSearchParams(search).get('window');
  return name === SETTINGS_WINDOW_LABEL || name === MODEL_PICKER_WINDOW_LABEL ? name : MAIN_WINDOW_LABEL;
}

/** True for the page of the settings window (never in the browser build). */
export const isSettingsWindowPage = (search?: string) =>
  import.meta.env.VITE_TARGET !== 'web' && currentWindowLabel(search) === SETTINGS_WINDOW_LABEL;

/** True for the page that chooses the splitter's model in a window of its own (never in the browser build). */
export const isModelPickerPage = (search?: string) =>
  import.meta.env.VITE_TARGET !== 'web' && currentWindowLabel(search) === MODEL_PICKER_WINDOW_LABEL;

/**
 * Commands that write a setting (or a list a setting shows): after one of them the other window reads again.
 * An explicit list on purpose: a prefix rule would also fire for every favorite or tag the main window changes.
 */
export const SETTINGS_WRITES: ReadonlySet<string> = new Set([
  'set_print_technology', 'set_slicer_report_enabled', 'set_import_rename_enabled', 'set_source_check_on_start',
  'add_source_folder', 'remove_source_folder', 'reset_rejected_source_files', 'set_sync_on_start', 'set_sync_auto_add',
  'reset_known_copies', 'set_auto_tagging', 'block_auto_tag', 'unblock_auto_tag', 'set_drag_out_enabled',
  'set_close_behavior', 'set_linux_menu_enabled', 'answer_linux_menu_prompt', 'set_thingiverse_enabled',
  'remove_thingiverse_token', 'set_update_channel', 'set_verbose_logging', 'set_printer_link_enabled', 'pick_and_register_slicer',
]);
export const isSettingsWrite = (command: string) => SETTINGS_WRITES.has(command);
