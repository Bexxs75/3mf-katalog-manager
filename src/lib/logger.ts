import * as tauriLog from '@tauri-apps/plugin-log';
import { error as tauriError, info as tauriInfo } from '@tauri-apps/plugin-log';
export const error: typeof tauriError = import.meta.env.VITE_TARGET === 'web' ? async () => {} : tauriError;
export const info: typeof tauriInfo = import.meta.env.VITE_TARGET === 'web' ? async () => {} : tauriInfo;
/** Reaches the log file only while the verbose log is on (the backend sets the level).
 *  Looked up on use, so test mocks of the plugin without `debug` keep working. */
export async function debug(message: string): Promise<void> {
  if (import.meta.env.VITE_TARGET === 'web') return;
  await tauriLog.debug(message);
}
