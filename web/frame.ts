// Frame size suggestions for a robot that does not exist yet. Tries every whole-inch frame the
// season's limits allow with the fitted parts, and returns three that are each best at something.
// The scores are geometry and estimated weight, not simulated matches.
import type { Spec } from "./library";
import { measure } from "./limits";
import { fromSpec, resize, type Fitted } from "./robots";
import { show, type UnitSystem } from "./parameters";
import type { Robot, Season } from "./types";
import { estimate } from "./weights";

const INCH = 0.0254;
/** Smallest side that takes four corner modules, or six wheels, with electronics between them, in. */
const SMALLEST = 22;
/** Deepest frame worth trying when a season sets no perimeter limit, in. */
const LARGEST = 34;
/** Randomly packed pieces fill about this much of a hopper. */
const PACKING = 0.6;
/** Share of the frame's floor plan a hopper can use around the other mechanisms. */
const HOPPER = 0.62;
/** Height taken by wheels, frame and electronics under the hopper, m. */
const DECK = 0.17;
const G = 9.81;

export type Passage = { id: string; clearance: number };
/** Gaps a robot can drive under: structures held off the floor with nothing beneath, away from the end walls. */
export function passages(season: Pick<Season, "blocks" | "field">): Passage[] {
  const [l] = season.field,
    half = (b: Season["blocks"][number]) => {
      const c = Math.abs(Math.cos(b.yaw ?? 0)),
        s = Math.abs(Math.sin(b.yaw ?? 0));
      return [(b.size[0] * c + b.size[1] * s) / 2, (b.size[0] * s + b.size[1] * c) / 2];
    };
  const found = season.blocks.flatMap((b) => {
    const under = b.center[2] - b.size[2] / 2,
      [hx, hy] = half(b);
    if (under < 0.3 || under > 1.3 || Math.max(hx, hy) < 0.4 || b.center[0] < 2 || b.center[0] > l - 2) return [];
    const blocked = season.blocks.some((o) => {
      const [ox, oy] = half(o);
      return o !== b && o.center[2] - o.size[2] / 2 < under - 0.05 && Math.abs(o.center[0] - b.center[0]) < hx + ox - 0.01 && Math.abs(o.center[1] - b.center[1]) < Math.max(hy + oy - 0.15, 0.01);
    });
    return blocked ? [] : [{ id: b.id, clearance: under }];
  });
  // One entry per height: both alliances have the same gap.
  return found.filter((p, i) => found.findIndex((q) => Math.abs(q.clearance - p.clearance) < 0.01) === i).sort((a, b) => a.clearance - b.clearance);
}

export type Candidate = { length: number; width: number; height: number; holds: number; pounds: number; tip: number; legal: boolean };
export type Suggestion = Candidate & { id: "balanced" | "compact" | "storage"; title: string; why: string[]; spec: Spec };

/** Pieces of the season's main kind that fit in this frame. */
export function holds(length: number, width: number, height: number, radius: number, tube?: { length: number }) {
  const one = tube ? Math.PI * radius * radius * tube.length : (4 / 3) * Math.PI * radius ** 3;
  return Math.floor((length * width * HOPPER * Math.max(0, height - DECK) * PACKING) / one);
}
/** Lowest folded height the fitted mechanisms need, m. */
function folded(s: Spec, parts: Fitted) {
  let h = 0.3;
  if (s.shooter) h = Math.max(h, 0.48);
  // An elevator folds to a little over a third of its height; a pivoting arm lies across the robot.
  if (s.arm && s.place) h = Math.max(h, /elevator/.test(parts.arm ?? "") ? Math.min(1.05, 0.15 + s.arm_height * 0.45) : 0.5);
  if (s.climb && s.stroke) h = Math.max(h, s.stroke + 0.12);
  return h;
}

export function suggest(season: Season, r: Robot, spec: Spec, parts: Fitted, u: UnitSystem): Suggestion[] {
  const limits = season.robot_limits,
    piece = season.piece,
    low = passages(season),
    need = folded(spec, parts),
    tallest = Math.min(limits?.start_height?.max ?? 1.2, limits?.height?.max ?? 1.2);
  const all: Candidate[] = [];
  for (let a = SMALLEST; a <= LARGEST; a++)
    for (let b = SMALLEST; b <= LARGEST; b++) {
      const length = a * INCH,
        width = b * INCH;
      if (limits?.perimeter && 2 * (length + width) > limits.perimeter.max + 1e-9) break;
      if (Math.max(a, b) / Math.min(a, b) > 1.35) continue;
      for (let k = Math.ceil(need / INCH); k * INCH <= tallest + 1e-9; k++) {
        const height = k * INCH,
          e = estimate({ length, width, height }, parts),
          robot = { ...r, ...fromSpec(r, { ...resize(spec, { length, width, height }), mass: e.total, mass_auto: true }) } as Robot;
        // Mechanisms set their own reach and height; here only size and weight are judged.
        const fine = !measure(limits, robot).some((m) => m.over && m.key !== "extension" && m.key !== "height");
        // Heavy parts sit in the drive base; a lifted arm or elevator raises the middle of the weight.
        const com = (0.1 + 0.2 * height) * (spec.arm && spec.place ? 1.35 : 1);
        all.push({ length, width, height, holds: holds(length, width, height, piece.radius, piece.tube), pounds: e.likely, tip: (G * (Math.min(length, width) / 2)) / com, legal: fine });
      }
    }
  const legal = all.filter((c) => c.legal);
  if (!legal.length) return [];
  // Estimates drift, so keep some weight in hand: 5 lb, or half of what the lightest frame leaves.
  const heaviest = Math.max(...legal.map((c) => c.pounds)),
    lightest = Math.min(...legal.map((c) => c.pounds)),
    cap = limits?.weight?.max ?? Infinity,
    ok = legal.filter((c) => cap - c.pounds >= Math.min(2.3, (cap - lightest) / 2)),
    hopper = spec.capacity > 8,
    most = Math.max(1, ...ok.map((c) => c.holds)),
    full = (c: Candidate) => (hopper ? Math.min(1, c.holds / Math.min(spec.capacity, most)) : 0);
  const chosen: Candidate[] = [];
  // Each pick has to differ from the earlier ones by at least two inches somewhere.
  const best = (from: Candidate[], score: (c: Candidate) => number) => {
    const fresh = from.filter((c) => chosen.every((o) => Math.abs(c.length - o.length) + Math.abs(c.width - o.width) + Math.abs(c.height - o.height) > 1.5 * INCH)),
      pick = (fresh.length ? fresh : from).reduce((a, b) => (score(b) > score(a) + 1e-9 ? b : a));
    chosen.push(pick);
    return pick;
  };
  const steady = (c: Candidate) => Math.min(1, c.tip / 13),
    // Wider takes in more per pass, with little gained past 30 in.
    front = (c: Candidate) => Math.min(1, (spec.intake_edge === "Front" || spec.intake_edge === "Rear" ? c.width : c.length) / 0.76),
    light = (c: Candidate) => (heaviest - c.pounds) / (heaviest - lightest || 1),
    small = (c: Candidate) => 1 - (c.length + c.width) / (2 * LARGEST * INCH),
    square = (c: Candidate) => Math.min(c.length, c.width) / Math.max(c.length, c.width),
    under = (c: Candidate) => low.filter((p) => c.height < p.clearance - 0.02).length / (low.length || 1),
    lowest = ok.filter((c) => under(c) > 0);
  const storage = best(ok, (c) => (hopper ? c.holds / most : 2 * c.length * c.width) + 0.1 * steady(c) + 0.05 * light(c)),
    compact = best(lowest.length ? lowest : ok, (c) => 1.5 * full(c) + 2 * small(c) + 0.5 * light(c) + 0.4 * square(c)),
    balanced = best(ok, (c) => 2 * steady(c) + 1.6 * front(c) + 0.8 * full(c) + 0.2 * light(c) + 1.2 * small(c) + 0.3 * square(c) + 0.3 * under(c));
  const name = low.length ? "Low and compact" : "Compact";
  return (
    [
      ["balanced", "Balanced", balanced],
      ["compact", name, compact],
      ["storage", hopper ? "Most storage" : "Roomiest", storage],
    ] as const
  ).map(([id, title, c]) => {
    const passed = low.filter((p) => c.height < p.clearance - 0.02),
      why = [
        hopper ? `Room for about ${c.holds} pieces` + (c.holds < spec.capacity ? `, fewer than the ${spec.capacity} this build claims.` : ".") : "",
        low.length ? (passed.length ? `Fits under the ${show(passed[0].clearance, "length", u)} gap on this field.` : `Too tall for the ${show(low[0].clearance, "length", u)} gap on this field.`) : "",
        limits?.weight ? `${show(limits.weight.max - c.pounds, "mass", u)} left under the weight limit, by estimate.` : `About ${show(c.pounds, "mass", u)} before bumpers and battery.`,
        c.tip < 9 ? "Tips easily if it stops hard with the load up high." : c.tip > 13 ? "Hard to tip." : "Steady in normal driving.",
      ].filter(Boolean);
    return { ...c, id, title, why, spec: { ...resize(spec, { length: c.length, width: c.width, height: c.height }), mass_auto: true } };
  });
}
/** How many pieces fit, when that is fewer than the build claims; null when it all fits. */
export const overfilled = (s: Spec, piece: Season["piece"]) => {
  const room = holds(s.length, s.width, s.height, piece.radius, piece.tube);
  return s.capacity > 8 && s.capacity > room ? room : null;
};
