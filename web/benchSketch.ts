// The parts of a bench sketch and every way to change them. Each edit returns a new bench, so
// undo can keep the old one. Geometry only: nothing here moves by itself.
import type { Belt, Bench, BenchPiece, BenchPresets, Motor, P, Pivot, Roller, Tread, TreadMaterial, Wall } from "./bench";
import type { Bounds } from "./benchView";
import { shapePoints } from "./pieceShape";

export type Kind = "roller" | "belt" | "wall" | "pivot" | "feed" | "goal";
/** `id` is empty for the feed point and the goal line: a bench has one of each. */
export type Ref = { kind: Kind; id: string };
export type Handle = string;
/** A bench with its lists filled in, so nothing has to ask whether they exist. */
export type Sketch = Bench & Required<Pick<Bench, "rollers" | "belts" | "walls" | "pivots">>;
export const FEED: Ref = { kind: "feed", id: "" };
export const GOAL: Ref = { kind: "goal", id: "" };
export const filled = (b: Bench): Sketch => ({ ...b, rollers: b.rollers ?? [], belts: b.belts ?? [], walls: b.walls ?? [], pivots: b.pivots ?? [] });
export const same = (a: Ref | null, b: Ref | null) => a?.kind === b?.kind && a?.id === b?.id;
export const kindName: Record<Kind, string> = { roller: "Roller", belt: "Belt", wall: "Plate", pivot: "Pivot", feed: "Piece start", goal: "Goal line" };
const listOf = { roller: "rollers", belt: "belts", wall: "walls", pivot: "pivots" } as const;
type Listed = keyof typeof listOf;
const listed = (k: Kind): k is Listed => k in listOf;

export const sub = (a: P, b: P): P => [a[0] - b[0], a[1] - b[1]];
export const add = (a: P, b: P): P => [a[0] + b[0], a[1] + b[1]];
export const dist = (a: P, b: P) => Math.hypot(a[0] - b[0], a[1] - b[1]);
/** Turns `p` about `at`, counter-clockwise. */
export const swung = (p: P, at: P, angle: number): P => {
  const [x, z] = sub(p, at),
    c = Math.cos(angle),
    s = Math.sin(angle);
  return [at[0] + c * x - s * z, at[1] + s * x + c * z];
};

export const parts = (b: Sketch): Ref[] => [
  ...(Object.keys(listOf) as Listed[]).flatMap((kind) => b[listOf[kind]].map((x) => ({ kind, id: x.id }))),
  FEED,
  GOAL,
];
export const exists = (b: Sketch, r: Ref) => !listed(r.kind) || b[listOf[r.kind]].some((x) => x.id === r.id);
export const roller = (b: Sketch, id: string) => b.rollers.find((r) => r.id === id);
export const belt = (b: Sketch, id: string) => b.belts.find((r) => r.id === id);

// --- Shapes -------------------------------------------------------------------------------

/** A line with a thickness: a roller has both ends in one place. */
export type Capsule = { from: P; to: P; r: number };
export function capsules(b: Sketch, r: Ref): Capsule[] {
  if (r.kind === "roller") return b.rollers.filter((x) => x.id === r.id).map((x) => ({ from: x.center, to: x.center, r: x.radius }));
  if (r.kind === "belt") return b.belts.filter((x) => x.id === r.id).map((x) => ({ from: x.from, to: x.to, r: x.radius }));
  if (r.kind === "wall") return b.walls.filter((x) => x.id === r.id).flatMap((w) => edges(w).map(([from, to]) => ({ from, to, r: w.thickness / 2 })));
  return [];
}
/** The straight pieces of a plate, with the one that closes it. */
export const edges = (w: Pick<Wall, "points" | "closed">): [P, P][] => {
  const out: [P, P][] = w.points.slice(1).map((p, i) => [w.points[i], p]);
  if (w.closed && w.points.length > 2) out.push([w.points.at(-1)!, w.points[0]]);
  return out;
};
export function nearest(p: P, a: P, b: P): { at: P; t: number; d: number } {
  const ab = sub(b, a),
    ap = sub(p, a),
    t = Math.min(1, Math.max(0, (ap[0] * ab[0] + ap[1] * ab[1]) / Math.max(1e-18, ab[0] ** 2 + ab[1] ** 2))),
    at: P = [a[0] + ab[0] * t, a[1] + ab[1] * t];
  return { at, t, d: dist(p, at) };
}

/** How the piece lies at the start, as the engine puts it (src/bench/solve.rs `resting`), before any random tilt. */
export function outline(piece: BenchPiece, width: number): P[] {
  const { radius: r, tube, shape } = piece;
  const box = (x: number, z: number): P[] => [[-x, -z], [x, -z], [x, z], [-x, z]];
  if (shape) return hull(shapePoints(shape, r).map(([x, , z]): P => [x, z]));
  if (tube && tube.length <= 2 * r) return box(r, tube.length / 2);
  if (tube && tube.length > width) return box(tube.length / 2, r);
  return Array.from({ length: 48 }, (_, k): P => [r * Math.cos((k * Math.PI) / 24), r * Math.sin((k * Math.PI) / 24)]);
}
/** The bore, when the sketch looks along it. */
export const boreShown = (p: BenchPiece, width: number) => (p.tube && p.tube.length > 2 * p.radius && p.tube.length <= width ? p.tube.bore : null);
/** Smallest size of the piece, m: what a gap has to be compared with. */
export function pieceSize({ radius: r, tube, shape }: BenchPiece): number {
  if (tube) return Math.min(2 * r, tube.length);
  if (!shape) return 2 * r;
  const p = shapePoints(shape, r);
  return Math.min(...[0, 1, 2].map((k) => Math.max(...p.map((v) => v[k])) - Math.min(...p.map((v) => v[k]))));
}
/** Convex outline, counter-clockwise. */
export function hull(points: P[]): P[] {
  const p = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const turn = (o: P, a: P, b: P) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const half = (list: P[]) => {
    const out: P[] = [];
    for (const q of list) {
      while (out.length > 1 && turn(out.at(-2)!, out.at(-1)!, q) <= 0) out.pop();
      out.push(q);
    }
    return out.slice(0, -1);
  };
  return p.length < 3 ? p : [...half(p), ...half(p.reverse())];
}
/** Everything drawn, with the piece at its start. */
export function bounds(b: Sketch): Bounds {
  const min: P = [Infinity, Infinity],
    max: P = [-Infinity, -Infinity];
  const take = (p: P, r = 0) => {
    for (const k of [0, 1] as const) {
      min[k] = Math.min(min[k], p[k] - r);
      max[k] = Math.max(max[k], p[k] + r);
    }
  };
  for (const r of parts(b)) for (const c of capsules(b, r)) take(c.from, c.r), take(c.to, c.r);
  b.pivots.forEach((p) => take(p.at));
  outline(b.piece, b.width).forEach((p) => take(add(p, b.feed.at)));
  take(b.goal.from);
  take(b.goal.to);
  if (b.floor) take([b.feed.at[0], 0]);
  return { min, max };
}

// --- Picking and dragging ------------------------------------------------------------------

/** Length of the drawn feed arrow per m/s, m. The arrow's tip sets the speed. */
export const ARROW = 0.05;
export const tip = (b: Sketch): P => add(b.feed.at, [b.feed.velocity[0] * ARROW, b.feed.velocity[1] * ARROW]);
/** Grab points of the selected part, in the order they are tried. */
export function handles(b: Sketch, r: Ref): { id: Handle; at: P }[] {
  if (r.kind === "roller") {
    const x = roller(b, r.id);
    return x ? [{ id: "radius", at: add(x.center, [x.radius * Math.SQRT1_2, x.radius * Math.SQRT1_2]) }] : [];
  }
  if (r.kind === "belt") {
    const x = belt(b, r.id);
    return x ? [{ id: "from", at: x.from }, { id: "to", at: x.to }] : [];
  }
  if (r.kind === "wall") {
    const w = b.walls.find((x) => x.id === r.id);
    if (!w) return [];
    return [
      ...w.points.map((at, i) => ({ id: "point:" + i, at })),
      // The middle of each edge: pulling it out bends the plate there.
      ...(w.points.length < 64 ? edges(w).map(([a, c], i) => ({ id: "mid:" + i, at: [(a[0] + c[0]) / 2, (a[1] + c[1]) / 2] as P })) : []),
    ];
  }
  if (r.kind === "feed") return Math.hypot(...b.feed.velocity) > 0.01 ? [{ id: "tip", at: tip(b) }] : [];
  if (r.kind === "goal") return [{ id: "from", at: b.goal.from }, { id: "to", at: b.goal.to }];
  return [];
}
/** What is under a point. Handles of the selection win, then small things, then big ones. */
export function pick(b: Sketch, p: P, reach: number, selected: Ref | null): { ref: Ref; handle?: Handle } | null {
  if (selected) {
    const h = handles(b, selected).find((h) => dist(h.at, p) <= reach);
    if (h) return { ref: selected, handle: h.id };
  }
  const pivot = b.pivots.find((x) => dist(x.at, p) <= reach * 1.3);
  if (pivot) return { ref: { kind: "pivot", id: pivot.id } };
  const over = (kind: Kind) => (r: Ref) => r.kind === kind && capsules(b, r).some((c) => nearest(p, c.from, c.to).d <= c.r + reach * 0.6);
  // The newest part is drawn on top, so it is found first.
  const all = parts(b).reverse();
  const hit = (["roller", "belt", "wall"] as const).map((k) => all.find(over(k))).find(Boolean);
  if (hit) return { ref: hit };
  if (nearest(p, b.goal.from, b.goal.to).d <= reach) return { ref: GOAL };
  if (dist(p, b.feed.at) <= Math.max(reach, pieceSize(b.piece) / 2)) return { ref: FEED };
  return null;
}
/** The points of a part that line up with other parts. */
export function anchors(b: Sketch, r: Ref): P[] {
  if (r.kind === "roller") return b.rollers.filter((x) => x.id === r.id).map((x) => x.center);
  if (r.kind === "belt") return b.belts.filter((x) => x.id === r.id).flatMap((x) => [x.from, x.to]);
  if (r.kind === "wall") return b.walls.find((x) => x.id === r.id)?.points ?? [];
  if (r.kind === "pivot") return b.pivots.filter((x) => x.id === r.id).map((x) => x.at);
  return r.kind === "feed" ? [b.feed.at] : [b.goal.from, b.goal.to];
}
const change = <T extends { id: string }>(list: T[], id: string, f: (x: T) => T) => list.map((x) => (x.id === id ? f(x) : x));
const round = (v: number) => Math.round(v * 1e6) / 1e6;
const at = (p: P, d: P): P => [round(p[0] + d[0]), round(p[1] + d[1])];
/** Every part that rides on a pivot. */
export const riders = (b: Sketch, pivot: string): Ref[] =>
  parts(b).filter((r) => r.kind !== "pivot" && listed(r.kind) && b[listOf[r.kind]].some((x) => x.id === r.id && "on" in x && x.on === pivot));

/** Moves a whole part. A pivot takes what rides on it along when `whole` is set. */
export function moved(b: Sketch, r: Ref, d: P, whole = false): Sketch {
  if (r.kind === "roller") return { ...b, rollers: change(b.rollers, r.id, (x) => ({ ...x, center: at(x.center, d) })) };
  if (r.kind === "belt") return { ...b, belts: change(b.belts, r.id, (x) => ({ ...x, from: at(x.from, d), to: at(x.to, d) })) };
  if (r.kind === "wall") return { ...b, walls: change(b.walls, r.id, (x) => ({ ...x, points: x.points.map((p) => at(p, d)) })) };
  if (r.kind === "feed") return { ...b, feed: { ...b.feed, at: at(b.feed.at, d) } };
  if (r.kind === "goal") return { ...b, goal: { from: at(b.goal.from, d), to: at(b.goal.to, d) } };
  const next = { ...b, pivots: change(b.pivots, r.id, (x) => ({ ...x, at: at(x.at, d) })) };
  return whole ? riders(b, r.id).reduce((n, x) => moved(n, x, d), next) : next;
}
/** Pulls one grab point to `to`. */
export function pulled(b: Sketch, r: Ref, handle: Handle, to: P): Sketch {
  const p: P = [round(to[0]), round(to[1])];
  if (r.kind === "roller") return resized(b, r.id, dist(roller(b, r.id)!.center, to));
  if (r.kind === "belt") return { ...b, belts: change(b.belts, r.id, (x) => ({ ...x, [handle]: p })) };
  if (r.kind === "goal") return { ...b, goal: { ...b.goal, [handle]: p } };
  if (r.kind === "feed") {
    const v = sub(to, b.feed.at);
    return { ...b, feed: { ...b.feed, velocity: [round(v[0] / ARROW), round(v[1] / ARROW)] } };
  }
  if (r.kind !== "wall") return b;
  const [what, n] = handle.split(":"),
    i = Number(n);
  return {
    ...b,
    walls: change(b.walls, r.id, (w) => ({
      ...w,
      points: what === "mid" ? [...w.points.slice(0, i + 1), p, ...w.points.slice(i + 1)] : w.points.map((q, k) => (k === i ? p : q)),
    })),
  };
}
/** Smallest and largest roller the bench takes, m (src/bench/solve/check.rs). */
export const RADIUS = [0.003, 0.5] as const;
/** A new radius for the same mass, so the inertia goes with its square. The tread stays inside. */
export function resized(b: Sketch, id: string, radius: number): Sketch {
  const r = round(Math.min(RADIUS[1], Math.max(RADIUS[0], radius)));
  const size = <T extends Roller | Belt>(x: T): T => ({ ...x, radius: r, inertia: Math.max(1e-7, x.inertia * (r / x.radius) ** 2), tread: deep(x.tread, Math.min(x.tread.depth, r * 0.9)) });
  return { ...b, rollers: change(b.rollers, id, size), belts: change(b.belts, id, size) };
}
/** The same tread at another depth. A layer twice as deep is half as stiff (docs/BENCH_MODEL.md). */
export const deep = (t: Tread, depth: number): Tread =>
  depth === t.depth ? t : { ...t, depth, stiffness: depth > 0 && t.depth > 0 ? (t.stiffness * t.depth) / depth : t.stiffness };
/** A listed material at the depth the part already has room for. */
export const treadOf = (m: TreadMaterial, radius: number): Tread =>
  deep({ material: m.name, depth: m.depth, stiffness: m.stiffness, friction: m.friction }, Math.min(m.depth, radius * 0.9));

// --- Adding, naming and removing -----------------------------------------------------------

/** A name no part has: "roller 2". */
export function fresh(b: Sketch, word: string): string {
  const taken = new Set(parts(b).map((r) => r.id));
  for (let k = 1; ; k++) if (!taken.has(`${word} ${k}`)) return `${word} ${k}`;
}
const MOTOR: Omit<Motor, "motor"> = { count: 1, ratio: 3, volts: -10, current_limit: 40, efficiency: 0.9 };
/** What a new roller or belt starts with: a copy of the last one's drive and tread, else a plain motor. */
function driven(b: Sketch, presets: BenchPresets, radius: number, wanted: string) {
  const last = [...b.rollers, ...b.belts].filter((x) => x.drive).at(-1);
  const material = presets.treads.find((t) => t.name.startsWith(wanted)) ?? presets.treads[0];
  const motor = presets.motors.find((m) => m.id === "kraken-x60") ?? presets.motors[0];
  return { tread: treadOf(material, radius), drive: last?.drive ?? (motor && { motor: motor.id, ...MOTOR }) };
}
export function addRoller(b: Sketch, center: P, presets: BenchPresets): [Sketch, Ref] {
  const id = fresh(b, "roller"),
    radius = b.rollers.at(-1)?.radius ?? 0.0508;
  // About 0.3 kg at two thirds of the radius, as in the examples.
  const made: Roller = { id, center: at(center, [0, 0]), radius, inertia: 0.3 * (radius * 0.67) ** 2, ...driven(b, presets, radius, "Compliant") };
  return [{ ...b, rollers: [...b.rollers, made] }, { kind: "roller", id }];
}
export function addBelt(b: Sketch, from: P, to: P, presets: BenchPresets): [Sketch, Ref] {
  const id = fresh(b, "belt");
  const made: Belt = { id, from: at(from, [0, 0]), to: at(to, [0, 0]), radius: 0.02, inertia: 2e-4, ...driven(b, presets, 0.02, "Soft-topped") };
  return [{ ...b, belts: [...b.belts, made] }, { kind: "belt", id }];
}
export function addWall(b: Sketch, points: P[], closed: boolean): [Sketch, Ref] {
  const id = fresh(b, "plate");
  return [{ ...b, walls: [...b.walls, { id, points: points.map((p) => at(p, [0, 0])), thickness: 0.006, friction: 0.25, closed }] }, { kind: "wall", id }];
}
export function addPivot(b: Sketch, p: P): [Sketch, Ref] {
  const id = fresh(b, "pivot");
  const made: Pivot = { id, at: at(p, [0, 0]), limits: [-0.5, 0.5], inertia: 0.05, gravity: 0, spring: 10, preload: 0, damping: 0.3 };
  return [{ ...b, pivots: [...b.pivots, made] }, { kind: "pivot", id }];
}
/** What a tool makes without a pointer: a part of a usual size with its middle at `p`. */
export function placed(tool: "roller" | "belt" | "wall" | "pivot" | "feed" | "goal", b: Sketch, p: P, presets: BenchPresets): [Sketch, Ref] {
  const off = (x: number, z: number): P => [p[0] + x, p[1] + z];
  if (tool === "roller") return addRoller(b, p, presets);
  if (tool === "belt") return addBelt(b, off(-0.15, 0), off(0.15, 0), presets);
  if (tool === "wall") return addWall(b, [off(-0.15, 0), off(0.15, 0)], false);
  if (tool === "pivot") return addPivot(b, p);
  if (tool === "goal") return [{ ...b, goal: { from: off(0, -0.15), to: off(0, 0.15) } }, GOAL];
  return [moved(b, FEED, sub(p, b.feed.at)), FEED];
}
/** Takes a part away. What rode on it is fixed to the frame, and what was geared to it turns freely. */
export function removed(b: Sketch, r: Ref): Sketch {
  if (!listed(r.kind)) return b;
  const off = <T extends { on?: string; follows?: [string, number] }>(x: T): T => {
    const { on, follows, ...rest } = x;
    return { ...rest, ...(on && !(r.kind === "pivot" && on === r.id) ? { on } : {}), ...(follows && follows[0] !== r.id ? { follows } : {}) } as T;
  };
  const kept = { ...b, [listOf[r.kind]]: (b[listOf[r.kind]] as { id: string }[]).filter((x) => x.id !== r.id) } as Sketch;
  return { ...kept, rollers: kept.rollers.map(off), belts: kept.belts.map(off), walls: kept.walls.map(off) };
}
/** A copy beside the original. */
export function duplicated(b: Sketch, r: Ref, step: number): [Sketch, Ref] | null {
  if (!listed(r.kind)) return null;
  const from = (b[listOf[r.kind]] as { id: string }[]).find((x) => x.id === r.id);
  if (!from) return null;
  const id = fresh(b, r.id.replace(/ \d+$/, "") || kindName[r.kind].toLowerCase()),
    copy = { ...b, [listOf[r.kind]]: [...b[listOf[r.kind]], { ...from, id }] } as Sketch,
    ref = { kind: r.kind, id };
  const size = r.kind === "roller" ? 2 * roller(b, r.id)!.radius : 0;
  return [moved(copy, ref, [size + step, 0]), ref];
}
/** Renames a part and everything that names it. Null when the name is empty, too long or taken. */
export function renamed(b: Sketch, r: Ref, name: string): Sketch | null {
  const id = name.trim();
  if (id === r.id) return b;
  if (!listed(r.kind) || !id || id.length > 64 || parts(b).some((x) => x.id === id)) return null;
  const own = <T extends { id: string; on?: string; follows?: [string, number] }>(kind: Listed) => (x: T): T => ({
    ...x,
    id: kind === r.kind && x.id === r.id ? id : x.id,
    ...(r.kind === "pivot" && x.on === r.id ? { on: id } : {}),
    ...(r.kind !== "pivot" && x.follows?.[0] === r.id ? { follows: [id, x.follows[1]] } : {}),
  });
  return { ...b, rollers: b.rollers.map(own("roller")), belts: b.belts.map(own("belt")), walls: b.walls.map(own("wall")), pivots: b.pivots.map(own("pivot")) };
}
/** Merges `patch` into one part. A key set to undefined is dropped. */
export function patched(b: Sketch, r: Ref, patch: object): Sketch {
  const merge = <T extends object>(x: T): T => Object.fromEntries(Object.entries({ ...x, ...patch }).filter(([, v]) => v !== undefined)) as T;
  if (r.kind === "feed") return { ...b, feed: merge(b.feed) };
  if (r.kind === "goal") return { ...b, goal: merge(b.goal) };
  if (!listed(r.kind)) return b;
  return { ...b, [listOf[r.kind]]: (b[listOf[r.kind]] as { id: string }[]).map((x) => (x.id === r.id ? merge(x) : x)) } as Sketch;
}

/** An empty page around a piece: something to feed and a line to cross. */
export function blank(presets: BenchPresets): Sketch {
  const piece = presets.pieces[0].piece;
  return {
    version: 1,
    name: "My mechanism",
    width: 0.3,
    side_friction: 0.25,
    piece,
    rollers: [],
    belts: [],
    walls: [],
    pivots: [],
    floor: { friction: 0.8, speed: 1 },
    feed: { at: [0.4, piece.radius + 0.005], velocity: [0, 0], count: 2, interval: 0.4, across: 0.05, along: 0.01, tilt: 0.5 },
    goal: { from: [-0.4, 0], to: [-0.4, 0.4] },
    seconds: 3,
  };
}
/** Where the parts are once each pivot has turned by its angle. */
export function posed(b: Sketch, angles: number[]): Sketch {
  if (!b.pivots.length) return b;
  const turn = (on: string | undefined, p: P): P => {
    const k = on === undefined ? -1 : b.pivots.findIndex((x) => x.id === on);
    return k < 0 ? p : swung(p, b.pivots[k].at, angles[k] ?? 0);
  };
  return {
    ...b,
    rollers: b.rollers.map((r) => (r.on ? { ...r, center: turn(r.on, r.center) } : r)),
    belts: b.belts.map((r) => (r.on ? { ...r, from: turn(r.on, r.from), to: turn(r.on, r.to) } : r)),
    walls: b.walls.map((w) => (w.on ? { ...w, points: w.points.map((p) => turn(w.on, p)) } : w)),
  };
}
