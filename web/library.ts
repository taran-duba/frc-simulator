import researched from "./mechanisms.json";
import { knownSettings, switchOf, type CatalogFields } from "./mechanism";
// Mechanism knowledge base. Types adapted from frc-meta-lab
// (src/knowledge/mechanisms) and extended. Every number is an estimate in SI
// units (m, kg, rad, 0.01 s ticks) chosen to land inside the sim's validated
// ranges; the sim models outcomes (speed, reach, rate), not the hardware.
export type System = "drive" | "intake" | "storage" | "shooter" | "arm" | "endgame";
export const systems: { id: System; label: string }[] = [
  { id: "drive", label: "Drive" },
  { id: "intake", label: "Intake" },
  { id: "storage", label: "Storage" },
  { id: "shooter", label: "Shooter" },
  { id: "arm", label: "Arm" },
  { id: "endgame", label: "Endgame" },
];
/** Flat, editable view of everything the builder controls on a robot. */
export type Spec = {
  /** Frame without bumpers, m. Length runs front to back. */
  length: number;
  width: number;
  /** Height of the robot from the floor with everything folded, m. */
  height: number;
  /** True: mass follows the parts (weights.ts). False: typed in. Null: the game file's number. */
  mass_auto: boolean | null;
  drive: "Swerve" | "Differential";
  speed: number;
  accel: number;
  yaw_rate: number;
  grip: number;
  mass: number;
  intake: boolean;
  intake_edge: "Front" | "Rear" | "Left" | "Right";
  intake_width: number | null;
  intake_height: number | null;
  reach: number;
  pickup_ticks: number;
  /** Pieces taken in at once each pickup interval (wide rollers). */
  pickup_batch: number;
  capacity: number;
  transfer_ticks: number;
  shooter: boolean;
  /** Flywheel top speed in rotations per second. Exit speed = rps·π·wheel_d·transfer. */
  rps: number;
  /** Flywheel or drum diameter, m. Kept locally; the sim only sees exit speed. */
  wheel_d: number;
  /** Ball exit speed ÷ wheel surface speed. */
  transfer: number;
  elevation: number;
  /** Ticks per shooter cycle. Every lane fires once per cycle, taking turns, so `lanes` pieces leave per cycle. */
  fire_ticks: number;
  /** Lanes side by side (wide drums). Total rate is 100 × lanes ÷ fire_ticks pieces/s. */
  lanes: number;
  elevation_spread: number;
  /** Turret that aims on its own and leads shots while the robot drives. */
  shoot_on_move: boolean;
  arm: boolean;
  arm_reach: number;
  arm_height: number;
  arm_ticks: number;
  place: boolean;
  climb: boolean;
  lift: number;
  /** How far one pull brings the hook down, m. Null climbs in a single lift. */
  stroke: number | null;
};
/** Which Spec keys each system owns; swapping a part only touches these. */
export const owns: Record<System, (keyof Spec)[]> = {
  drive: ["drive", "speed", "accel", "yaw_rate", "grip"],
  intake: ["intake", "intake_edge", "intake_width", "intake_height", "reach", "pickup_ticks", "pickup_batch"],
  storage: ["capacity", "transfer_ticks"],
  shooter: ["shooter", "rps", "wheel_d", "transfer", "elevation", "fire_ticks", "lanes", "elevation_spread", "shoot_on_move"],
  arm: ["arm", "arm_reach", "arm_height", "arm_ticks", "place"],
  endgame: ["climb", "lift", "stroke"],
};
export type Glyph =
  | "swerve" | "tank" | "mecanum" | "omni" | "tread"
  | "roller" | "claw" | "funnel" | "none"
  | "hopper" | "indexer" | "single"
  | "flywheel" | "turret" | "catapult" | "puncher"
  | "elevator" | "pivot" | "telescope" | "fourbar"
  | "hook" | "winch";
export type Part = {
  id: string;
  system: System;
  name: string;
  /** A few words for tabs, the robot band and preset lines. */
  short: string;
  /** First season the design was common in FRC, when a source says so. */
  since: number | null;
  sinceNote?: string | null;
  /** Research caveats: estimates, proxies and derived values. */
  notes?: string | null;
  glyph: Glyph;
  summary: string;
  pros: string[];
  cons: string[];
  /** What the sim cannot show about this part, when that matters. */
  limits?: string | null;
  set: Partial<Spec>;
  /** Researched detail, merged from mechanisms.json when present. */
  detail?: string | null;
  specs?: { label: string; value: string; source?: number }[];
  examples?: { team: number; year: number; game: string; note: string; source?: number }[];
  failureModes?: string[];
  sources?: { id: number; title: string; url: string }[];
  confidence?: "high" | "medium" | "low";
} & CatalogFields;
const none = (system: System, id: string, name: string, summary: string, cons: string, set: Partial<Spec>): Part => ({
  id, system, name, short: name, since: null, glyph: "none", summary, pros: ["Saves weight, space and build time"], cons: [cons], set,
});
/** The plain "none" choice of each system that can be left out. */
const absent: Part[] = [
  none("intake", "no-intake", "No intake", "Starts with its preload only.", "Cannot collect", { intake: false }),
  none("shooter", "no-shooter", "No shooter", "Scores by placing or not at all.", "Cannot score from range", { shooter: false }),
  none("arm", "no-arm", "No arm", "No placement mechanism.", "Cannot place at height", { arm: false, place: false }),
  none("endgame", "no-climb", "No endgame", "Stays on the carpet and keeps scoring.", "No endgame points", { climb: false }),
];
/** Researched mechanisms (web/mechanisms.json, built from cited sources) plus a "none" choice per system. */
export const parts: Part[] = [...withSettings(researched as unknown as Raw[]), ...absent];
type Raw = Omit<Part, "set"> & { set?: Partial<Spec> };
/**
 * Entries researched on the catalog schema carry sourced `sim` values instead of `set`. A reference
 * entry gets no settings and is never fitted; an inheriting one takes its parent's settings with every
 * known value on top, so an unknown number keeps the family's estimate rather than a new guess.
 */
function withSettings(list: Raw[]): Part[] {
  const byId = new Map(list.map((p) => [p.id, p]));
  const settle = (p: Raw, seen = new Set<string>()): Partial<Spec> => {
    if (p.set) return p.set;
    if (p.fit === "reference" || seen.has(p.id)) return {};
    seen.add(p.id);
    const parent = p.parentId ? byId.get(p.parentId) : undefined;
    return { ...switchOf[p.system], ...(parent ? settle(parent, seen) : {}), ...knownSettings(p.sim) };
  };
  return list.map((p) => ({ ...p, set: settle(p) }));
}
/** A part the builder can fit: reference entries are there to read about only. */
export const fittable = (p: Part) => p.fit !== "reference";
export const partById = (id: string) => parts.find((p) => p.id === id);

/** What a part leaves at its default when it does not name the key. */
const defaults: Partial<Record<System, Partial<Spec>>> = {
  // A shooter part that does not name its width is single-lane.
  shooter: { lanes: 1, shoot_on_move: false },
  intake: { pickup_batch: 1 },
  endgame: { stroke: null },
};
/** Overlay a part onto a spec, giving the endgame an arm when it needs one. */
export function fit(spec: Spec, p: Part): Spec {
  const next = { ...spec, ...defaults[p.system], ...p.set };
  if (next.climb && !next.arm)
    // The sim climbs through the arm. A robot that already had one keeps its reach, height and
    // travel time as a climb-only mount; a robot that had none gets a short mount.
    Object.assign(next, { arm: true, place: false }, spec.arm ? {} : { arm_reach: 0.35, arm_height: 0.5, arm_ticks: 250 });
  return next;
}
/** The library part whose settings best match the spec, for robots built by hand. */
export function guess(spec: Spec, system: System): Part | undefined {
  let best: Part | undefined, score = Infinity, compared = 0;
  for (const p of parts.filter((x) => x.system === system && fittable(x))) {
    // A key the part does not name is compared with what fitting the part would leave there.
    const set = { ...defaults[system], ...p.set };
    let d = 0, n = 0;
    for (const k of owns[system]) {
      const a = spec[k], b = set[k];
      if (b === undefined) continue;
      n++;
      d += typeof a === "number" && typeof b === "number" ? Math.abs(a - b) / (Math.abs(b) + 0.1) : a === b ? 0 : 3;
    }
    // On a tie the plain "none" choice wins over a researched part that also switches the system
    // off. Any other tie keeps the earlier part: a researched part can carry the "none" glyph too.
    if (d < score || (d === score && absent.includes(p))) [best, score, compared] = [p, d, n];
  }
  // Only name a part when the settings it actually names are close; otherwise the build is custom.
  return score <= 0.3 * compared ? best : undefined;
}
