/** What the splitter would lose if the user switched model or left the area now. */
export interface SplitterGuardState {
  /** A cut or another calculation is running. */
  running: boolean;
  /** A result is shown that was neither saved to the catalog nor exported. */
  unsaved: boolean;
}

export type LeaveKind = 'none' | 'running' | 'unsaved';
export type LeaveChoice = 'save' | 'discard' | 'stay';

/** Which question to ask; a running calculation comes first because a result does not exist yet. */
export function leaveKind(state: SplitterGuardState): LeaveKind {
  return state.running ? 'running' : state.unsaved ? 'unsaved' : 'none';
}

export interface LeavePlan {
  /** Go on with the model switch or the navigation. */
  proceed: boolean;
  /** Save the result first; going on depends on that succeeding. */
  save: boolean;
  /** Stop the running calculation. */
  cancelRun: boolean;
}

/** What to do for the user's answer; "save" is not offered while a calculation runs. */
export function planLeave(kind: LeaveKind, choice: LeaveChoice): LeavePlan {
  if (kind === 'none') return { proceed: true, save: false, cancelRun: false };
  if (choice === 'stay') return { proceed: false, save: false, cancelRun: false };
  if (choice === 'discard') return { proceed: true, save: false, cancelRun: kind === 'running' };
  return kind === 'unsaved' ? { proceed: true, save: true, cancelRun: false } : { proceed: false, save: false, cancelRun: false };
}

/** Handed to the splitter content so the surrounding area can act before it leaves. */
export interface SplitterControl {
  /** Saves the shown result to the catalog; false when nothing was saved. */
  save: () => Promise<boolean>;
  cancelRun: () => void;
}

/** The area registers this; App asks it before it switches away. True means "blocked, will proceed later". */
export type LeaveGuard = (proceed: () => void) => boolean;

let windowGuard: LeaveGuard | undefined;

/** The main window has one splitter. Its existing dialog owns any deferred close. */
export function registerSplitterCloseGuard(guard: LeaveGuard) {
  windowGuard = guard;
  return () => { if (windowGuard === guard) windowGuard = undefined; };
}

/** False leaves the normal window close path in charge. */
export function deferSplitterClose(proceed: () => void): boolean {
  return windowGuard?.(proceed) ?? false;
}
