// Reads the solver's frames for drawing: the outline of a squashed piece, treads, and playback time.
import type { BenchFrame, BenchShape, P } from "./bench";

/** A received frame with its long lists packed, since a run keeps every one. */
export type Kept = Omit<BenchFrame, "pieces"> & { pieces: Float32Array[] };
export const keep = (f: BenchFrame): Kept => ({ ...f, pieces: f.pieces.map((p) => Float32Array.from(p)) });
/** Seconds between frames. */
export const STEP = 0.01;

export type Outline = { rim: P[]; /** The open middle of a ring seen end on. */ hole: P[] | null; middle: P };
const TURN = 2 * Math.PI;
/**
 * The side view of a piece: how far its skin reaches from its middle at even angles. The skin's
 * triangle edges are followed, not only its points, so a coarse mesh still has straight sides.
 */
export function outline(nodes: ArrayLike<number>, edges: Edges, rays = 72): Outline | null {
  const n = nodes.length / 3;
  if (!n) return null;
  let cx = 0,
    cz = 0;
  for (let i = 0; i < n; i++) (cx += nodes[3 * i]), (cz += nodes[3 * i + 2]);
  (cx /= n), (cz /= n);
  const far = new Float64Array(rays),
    close = new Float64Array(rays).fill(Infinity);
  const angle = new Float64Array(n);
  for (let i = 0; i < n; i++) angle[i] = Math.atan2(nodes[3 * i + 2] - cz, nodes[3 * i] - cx);
  for (let e = 0; e < edges.length; e += 2) {
    const i = edges[e],
      j = edges[e + 1],
      ax = nodes[3 * i] - cx,
      az = nodes[3 * i + 2] - cz,
      bx = nodes[3 * j] - cx,
      bz = nodes[3 * j + 2] - cz;
    // Rays between the two ends, going the short way round.
    let from = angle[i],
      to = angle[j];
    if (((to - from + 3 * Math.PI) % TURN) - Math.PI < 0) [from, to] = [to, from];
    if (to < from) to += TURN;
    const cross = ax * bz - az * bx;
    for (let k = Math.ceil((from / TURN) * rays); k <= (to / TURN) * rays; k++) {
      const a = (k * TURN) / rays,
        c = Math.cos(a),
        s = Math.sin(a),
        across = c * (bz - az) - s * (bx - ax);
      if (Math.abs(across) < 1e-12) continue;
      const d = cross / across,
        at = ((k % rays) + rays) % rays;
      if (d > far[at]) far[at] = d;
      if (d >= 0 && d < close[at]) close[at] = d;
    }
  }
  const ring = (r: Float64Array): P[] => Array.from(r, (d, k): P => [cx + d * Math.cos((k * TURN) / rays), cz + d * Math.sin((k * TURN) / rays)]);
  // A corner between two rays would be cut off, so the node farthest outside there is added.
  const rim = ring(far),
    corner: (P | undefined)[] = [],
    out = new Float64Array(rays);
  for (let i = 0; i < n; i++) {
    const k = Math.floor(((angle[i] + TURN) / TURN) * rays) % rays,
      [p, q] = [rim[k], rim[(k + 1) % rays]],
      at: P = [nodes[3 * i], nodes[3 * i + 2]],
      d = ((at[0] - p[0]) * (q[1] - p[1]) - (at[1] - p[1]) * (q[0] - p[0])) / (Math.hypot(q[0] - p[0], q[1] - p[1]) || 1);
    if (d > out[k] && d > 0.001 * far[k]) (out[k] = d), (corner[k] = at);
  }
  // Only a ring seen along its bore keeps every edge of its skin well away from the middle.
  const hollow = close.every((d, k) => Number.isFinite(d) && d > 0.35 * far[k]);
  return { rim: rim.flatMap((p, k) => (corner[k] ? [p, corner[k]] : [p])), hole: hollow ? ring(close) : null, middle: [cx, cz] };
}
/** Node pairs, one after the other: each side of a triangle once. */
export type Edges = Uint32Array;
export function edgesOf(shape: BenchShape): Edges {
  const seen = new Set<number>(),
    out: number[] = [];
  for (const t of shape.triangles)
    for (const [a, b] of [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]) {
      const key = Math.min(a, b) * shape.nodes + Math.max(a, b);
      if (!seen.has(key)) seen.add(key), out.push(a, b);
    }
  return Uint32Array.from(out);
}
/** The tread's outline about a roller's middle. The engine's radii sit halfway between even angles. */
export const treadRim = (radii: number[], [x, z]: P): P[] =>
  radii.map((r, k): P => {
    const a = ((k + 0.5) / radii.length) * TURN;
    return [x + r * Math.cos(a), z + r * Math.sin(a)];
  });

/** Current per motor in this frame, and whether the roller or belt is stopped. */
export type Load = { amps: number; stopped: boolean };
/** Below this share of its speed before the first piece, a roller counts as stopped (as in the engine). */
export const STOPPED = 0.1;
export function load(first: Kept, now: Kept, kind: "rollers" | "belts", k: number): Load {
  const free = first[kind][k]?.[1] ?? 0,
    [, speed = 0, amps = 0] = now[kind][k] ?? [];
  return { amps: Math.abs(amps), stopped: Math.abs(free) > 0.5 && (speed * Math.sign(free)) / Math.abs(free) < STOPPED };
}

export type Clock = { /** Frame shown, with the part of the way to the next one. */ at: number; playing: boolean; rate: number };
/** Moves the clock on by `dt` real seconds. It waits at the last frame received and stops at the last there is. */
export function tick(c: Clock, dt: number, frames: number, done: boolean): Clock {
  if (!c.playing) return c;
  const last = Math.max(0, frames - 1),
    at = Math.min(last, c.at + (dt * c.rate) / STEP);
  return at >= last && done ? { ...c, at: last, playing: false } : at === c.at ? c : { ...c, at };
}
