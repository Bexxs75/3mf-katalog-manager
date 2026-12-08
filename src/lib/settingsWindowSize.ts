/** Rules for the size of the settings window when it closes ("Keep the window size?"). Pure, so the dialog and the window share them. */

export type SizeMode = 'ask' | 'always' | 'never';
export interface WindowSize { width: number; height: number }

/** Smaller changes (a few pixels from grabbing the edge) are not worth a question. */
export const SIZE_THRESHOLD = 8;

export const sizeDiffers = (a: WindowSize, b: WindowSize) =>
  Math.abs(a.width - b.width) > SIZE_THRESHOLD || Math.abs(a.height - b.height) > SIZE_THRESHOLD;

export type SizeDecision =
  | { kind: 'none' }
  | { kind: 'save'; size: WindowSize }
  | { kind: 'ask'; size: WindowSize; direction: 'larger' | 'smaller' };

/**
 * What closing has to do about the size. `reference` is the size the window opened with (measured once it settled).
 * Only a change of more than `SIZE_THRESHOLD` pixels counts; `never` stores nothing and never asks,
 * `always` stores without asking, `ask` asks.
 */
export function decideSize(mode: SizeMode, current: WindowSize, reference: WindowSize): SizeDecision {
  if (mode === 'never' || !sizeDiffers(current, reference)) return { kind: 'none' };
  const size = { width: Math.round(current.width), height: Math.round(current.height) };
  if (mode === 'always') return { kind: 'save', size };
  return { kind: 'ask', size, direction: size.width * size.height >= reference.width * reference.height ? 'larger' : 'smaller' };
}

export interface SizeAnswer { choice: 'yes' | 'no' | 'dismiss'; dontAsk: boolean }

/**
 * What the answer changes: yes keeps the size, no forgets it; with "don't ask again" the mode follows
 * (`always` after yes, `never` after no). Esc (`dismiss`) changes nothing and never touches the mode.
 */
export function answerPrefs(answer: SizeAnswer, size: WindowSize):
  | { mode?: Exclude<SizeMode, 'ask'>; width?: number; height?: number; resetSize?: boolean } | null {
  if (answer.choice === 'dismiss') return null;
  const yes = answer.choice === 'yes';
  return {
    ...(yes ? { width: size.width, height: size.height } : { resetSize: true }),
    ...(answer.dontAsk ? { mode: yes ? 'always' as const : 'never' as const } : {}),
  };
}
