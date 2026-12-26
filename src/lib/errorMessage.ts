import type { Translations } from '../i18n/types';
import type { AppError } from './errors';
import errorCodes from './errorCodes.json';
import { displayName } from './displayName';

const REGISTERED_CODES: ReadonlySet<string> = new Set(errorCodes.registered);

/** The translate function of `useT`. */
type Translate = <K extends keyof Translations>(key: K) => Translations[K];

/**
 * Codes that predate the registry in `errorCodes.json`; they travel as the bare
 * `message` and keep the dictionary key they always had.
 */
const LEGACY_KEYS = {
  upload_disabled: 'webUploadDisabled',
  folderCreateFailed: 'folderCreateFailed',
  container: 'containerUpdates',
  containerExternalUnavailable: 'containerExternalUnavailable',
  containerSlicerUnavailable: 'containerSlicerUnavailable',
  containerFileManagerUnavailable: 'containerFileManagerUnavailable',
  companionOpenContainer: 'companionOpenContainer',
  linuxMenuForeignFile: 'linuxMenuForeignFile',
  linuxMenuThirdParty: 'linuxMenuThirdParty',
  imageUploadTooLarge: 'imageUploadTooLarge',
  imageUploadUnsupported: 'imageUploadUnsupported',
  imageUploadUnreadable: 'imageUploadUnreadable',
  importActive: 'importActiveError',
  // Answers of the web server's rescan: it never reveals the stored path.
  rescan_file_unavailable: 'rescanFileUnavailable',
  rescan_file_unsupported: 'rescanFileUnsupported',
  rescan_step_unavailable: 'rescanStepUnavailable',
  rescan_file_too_large: 'rescanFileTooLarge',
  rescan_file_invalid: 'rescanFileInvalid',
  rescan_file_changed: 'rescanFileChanged',
  // Server answer to a repeated write whose stored reply was too large to keep.
  request_id_result_unavailable: 'requestResultLost',
  // Answers of the web backup routes that the server sends as bare words, and the
  // client's own wording for a connection or size failure on those routes.
  password_invalid: 'bkrErrPassword',
  session_required: 'bkrErrSession',
  session_expired: 'bkrErrSession',
  backupUploadTooLarge: 'bkrErrTooLarge',
  backupConnectionLost: 'bkrErrConnection',
  backupTokenGone: 'bkrErrTokenGone',
} as const satisfies Record<string, keyof Translations>;

/** Dictionary key of a registered backend code: `folderNameEmpty` becomes `errFolderNameEmpty`. */
export function registeredCodeKey(code: string): keyof Translations {
  return `err${code.charAt(0).toUpperCase()}${code.slice(1)}` as keyof Translations;
}

/** Dictionary key for a legacy code, or null when `code` is not one. */
export function legacyCodeKey(code: string): keyof Translations | null {
  return Object.prototype.hasOwnProperty.call(LEGACY_KEYS, code) ? LEGACY_KEYS[code as keyof typeof LEGACY_KEYS] : null;
}

/** Replaces `{0}`, `{1}`, ... with the params; a placeholder without a value stays visible. */
export function fillParams(text: string, params: readonly string[] = []): string {
  return text.replace(/\{(\d+)\}/g, (match, index: string) => params[Number(index)] ?? match);
}

/**
 * The text shown for an error in the chosen language. Registered and legacy codes
 * are translated (with `params` filled in); anything else is technical text from
 * an unexpected error and is shown as it is.
 */
export function formatAppError(t: Translate, error: Pick<AppError, 'message' | 'params'>): string {
  const legacy = legacyCodeKey(error.message);
  if (legacy) return String(t(legacy));
  if (REGISTERED_CODES.has(error.message)) return fillParams(String(t(registeredCodeKey(error.message))), error.params?.map(displayName));
  return error.message;
}
