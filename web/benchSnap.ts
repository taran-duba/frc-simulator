// Lining up while dragging, and the gaps between surfaces: the numbers a designer watches.
import type { P } from "./bench";
import { capsules, dist, nearest, parts, pieceSize, same, type Capsule, type Ref, type Sketch } from "./benchSketch";

/** Lines the dragged part lines up with, for drawing. */
export type Guide = { x?: number; z?: number };
export type Snap = { by: P; guides: Guide[] };
/**
 * The move that lines `from` (the part's own points) up after a drag of `by`: onto a point of
 * another part, else level with or straight above one, else onto the grid. `reach` and `step`
 * are metres; a step of 0 leaves the grid out.
 */
export function snap(from: P[], by: P, targets: P[], reach: number, step: number): Snap {
  if (!from.length) return { by, guides: [] };
  let on: { d: number; by: P; t: P } | null = null;
  const axis: ({ d: number; by: number; t: number } | null)[] = [null, null];
  for (const a of from)
    for (const t of targets) {
      const off: P = [t[0] - a[0] - by[0], t[1] - a[1] - by[1]],
        d = Math.hypot(...off);
      if (d <= reach && d < (on?.d ?? Infinity)) on = { d, t, by: [t[0] - a[0], t[1] - a[1]] };
      for (const k of [0, 1] as const) if (Math.abs(off[k]) <= reach * 0.7 && Math.abs(off[k]) < (axis[k]?.d ?? Infinity)) axis[k] = { d: Math.abs(off[k]), by: t[k] - a[k], t: t[k] };
    }
  if (on) return { by: on.by, guides: [{ x: on.t[0] }, { z: on.t[1] }] };
  const grid = (k: 0 | 1) => (step > 0 ? Math.round((from[0][k] + by[k]) / step) * step - from[0][k] : by[k]);
  return {
    by: [axis[0]?.by ?? grid(0), axis[1]?.by ?? grid(1)],
    guides: [...(axis[0] ? [{ x: axis[0].t }] : []), ...(axis[1] ? [{ z: axis[1].t }] : [])],
  };
}
/** A radius on a round diameter: sixteenths of an inch or whole millimetres. */
export const snapRadius = (r: number, metric: boolean) => {
  const step = metric ? 0.0005 : 0.0254 / 32;
  return Math.max(step, Math.round(r / step) * step);
};

export type Gap = { to: Ref | "floor"; /** Between the surfaces, m. 0 or less: they touch. */ gap: number; a: P; b: P };
/** Closest approach of two thick lines: the distance between their surfaces and where it is. */
export function between(p: Capsule, q: Capsule): { gap: number; a: P; b: P } {
  let best = { d: Infinity, a: p.from, b: q.from };
  const take = (a: P, b: P) => {
    const d = dist(a, b);
    if (d < best.d) best = { d, a, b };
  };
  for (const a of [p.from, p.to]) take(a, nearest(a, q.from, q.to).at);
  for (const b of [q.from, q.to]) take(nearest(b, p.from, p.to).at, b);
  const cross = crossing(p, q);
  if (cross) best = { d: 0, a: cross, b: cross };
  const { d, a, b } = best,
    u: P = d > 1e-9 ? [(b[0] - a[0]) / d, (b[1] - a[1]) / d] : [0, 1];
  return { gap: d - p.r - q.r, a: [a[0] + u[0] * p.r, a[1] + u[1] * p.r], b: [b[0] - u[0] * q.r, b[1] - u[1] * q.r] };
}
function crossing({ from: a, to: b }: Capsule, { from: c, to: d }: Capsule): P | null {
  const r = [b[0] - a[0], b[1] - a[1]],
    s = [d[0] - c[0], d[1] - c[1]],
    w = r[0] * s[1] - r[1] * s[0];
  if (Math.abs(w) < 1e-12) return null;
  const t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / w,
    u = ((c[0] - a[0]) * r[1] - (c[1] - a[1]) * r[0]) / w;
  return t >= 0 && t <= 1 && u >= 0 && u <= 1 ? [a[0] + t * r[0], a[1] + t * r[1]] : null;
}
/** The openings beside a part that a piece could meet, tightest first. */
export function gaps(b: Sketch, r: Ref, most = 3): Gap[] {
  const mine = capsules(b, r),
    size = pieceSize(b.piece),
    out: Gap[] = [];
  if (!mine.length) return out;
  for (const other of parts(b)) {
    if (same(other, r)) continue;
    const near = capsules(b, other)
      .flatMap((q) => mine.map((p) => between(p, q)))
      .sort((x, y) => x.gap - y.gap)[0];
    if (near) out.push({ to: other, ...near });
  }
  if (b.floor) {
    const low = mine.flatMap((c) => [c.from, c.to].map((p) => ({ p, r: c.r }))).sort((x, y) => x.p[1] - x.r - (y.p[1] - y.r))[0];
    out.push({ to: "floor", gap: low.p[1] - low.r, a: [low.p[0], low.p[1] - low.r], b: [low.p[0], 0] });
  }
  // Beside a plate, less than half the piece is a joint or a slot, not a way through. Two rollers
  // that touch are worth saying.
  const turning = (x: Ref | "floor") => x !== "floor" && x.kind !== "wall";
  return out
    .filter((g) => g.gap < 1.6 * size && (g.gap > 0.5 * size || (turning(r) && turning(g.to))))
    .sort((x, y) => x.gap - y.gap)
    .slice(0, most);
}
/** How much of the piece has to give to pass an opening, 0 to 1. Piece and tread share it. */
export const squashAt = (gap: number, size: number) => Math.min(1, Math.max(0, 1 - gap / size));
