// The sketch's window onto the side view: X forward to the right, Z up, metres. Pure numbers.
import type { P } from "./bench";
import { unit, type UnitSystem } from "./units";

/** `x`, `z` is the world point in the middle of the window; `scale` is px per metre. */
export type View = { x: number; z: number; scale: number };
export type Size = { w: number; h: number };
export type Bounds = { min: P; max: P };
/** From a whole robot on screen to a single tread. */
export const SCALE = [60, 12000] as const;
const held = (s: number) => Math.min(SCALE[1], Math.max(SCALE[0], s));

export const toScreen = (v: View, s: Size, p: P): P => [s.w / 2 + (p[0] - v.x) * v.scale, s.h / 2 - (p[1] - v.z) * v.scale];
export const toWorld = (v: View, s: Size, p: P): P => [v.x + (p[0] - s.w / 2) / v.scale, v.z - (p[1] - s.h / 2) / v.scale];
export const pan = (v: View, dx: number, dy: number): View => ({ ...v, x: v.x - dx / v.scale, z: v.z + dy / v.scale });
/** Zooms by `factor` and keeps the world point under `at` (px) where it is. */
export function zoomAt(v: View, s: Size, at: P, factor: number): View {
  const scale = held(v.scale * factor),
    [x, z] = toWorld(v, s, at);
  return { scale, x: x - (at[0] - s.w / 2) / scale, z: z + (at[1] - s.h / 2) / scale };
}
/** Shows all of `b` with `margin` px around it. */
export function fit(b: Bounds, s: Size, margin = 48): View {
  const w = Math.max(b.max[0] - b.min[0], 0.05),
    h = Math.max(b.max[1] - b.min[1], 0.05);
  return {
    x: (b.min[0] + b.max[0]) / 2,
    z: (b.min[1] + b.max[1]) / 2,
    scale: held(Math.min(Math.max(40, s.w - 2 * margin) / w, Math.max(40, s.h - 2 * margin) / h)),
  };
}

const INCH = 0.0254;
/** Grid steps in metres that read as round numbers in each unit system, and how many make a bold line. */
const STEPS: Record<UnitSystem, [number, number][]> = {
  metric: [[0.001, 10], [0.005, 10], [0.01, 10], [0.02, 5], [0.05, 10], [0.1, 10], [0.5, 10]],
  imperial: [[INCH / 8, 8], [INCH / 4, 4], [INCH / 2, 12], [INCH, 12], [3 * INCH, 4], [12 * INCH, 5]],
};
/** The finest grid whose lines are at least `gap` px apart. Dragging snaps to this same step. */
export function grid(scale: number, u: UnitSystem, gap = 9): { step: number; major: number } {
  const [step, times] = STEPS[u].find(([s]) => s * scale >= gap) ?? STEPS[u].at(-1)!;
  return { step, major: step * times };
}
/** Positions of the grid lines between two world coordinates, and which are bold. */
export function lines(from: number, to: number, step: number, major: number): { at: number; bold: boolean }[] {
  const every = Math.round(major / step),
    out = [];
  for (let k = Math.ceil(from / step - 1e-6); k * step <= to + 1e-9; k++) out.push({ at: k * step, bold: k % every === 0 });
  return out;
}
/** A length in the unit shown on the ruler, to the nearest hundredth. */
export const ruler = (m: number, u: UnitSystem) => String(+(m * unit("length", u).k).toFixed(2));
