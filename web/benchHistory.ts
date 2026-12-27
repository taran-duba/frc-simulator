// Undo and redo for a value that is replaced, never changed in place.
export type History<T> = { past: T[]; now: T; future: T[]; /** What the newest entry was made by; the same tag again extends it. */ tag: string | null };
/** Most steps kept. */
export const KEPT = 200;
export const start = <T>(now: T): History<T> => ({ past: [], now, future: [], tag: null });
/**
 * Records `next`. A drag or a run of keystrokes passes one tag, so all of it is one step to undo.
 * No tag always makes a step of its own.
 */
export function push<T>(h: History<T>, next: T, tag: string | null = null): History<T> {
  if (next === h.now) return h;
  if (tag !== null && tag === h.tag) return { ...h, now: next, future: [] };
  return { past: [...h.past, h.now].slice(-KEPT), now: next, future: [], tag };
}
/** Ends the current step: the next change starts a new one even with the same tag. */
export const seal = <T>(h: History<T>): History<T> => (h.tag === null ? h : { ...h, tag: null });
export function undo<T>(h: History<T>): History<T> {
  if (!h.past.length) return h;
  return { past: h.past.slice(0, -1), now: h.past.at(-1)!, future: [h.now, ...h.future], tag: null };
}
export function redo<T>(h: History<T>): History<T> {
  if (!h.future.length) return h;
  return { past: [...h.past, h.now], now: h.future[0], future: h.future.slice(1), tag: null };
}
