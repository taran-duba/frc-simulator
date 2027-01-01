// The builder's side of the opt-in fidelity fields (docs/FIDELITY_SPEC.md 2.1 to 2.4): the draft
// the builder edits, what Apply writes, client-side validation that mirrors the Rust validators,
// the Variation conversions, driver presets and the nominal / calibration labels.
//
// Rules this file keeps:
//   - a field nobody set is absent from the JSON, never null, so untouched robots serialize as before
//   - a block is only written when it differs from the robot's, and removed when it empties
//   - every range is the one in FIDELITY_RANGE (parameters.ts), copied from src/model.rs
//   - preset numbers are read from data/driver-presets.json at run time, never copied here
import presetFile from "../data/driver-presets.json";
import { DEFAULT_JAM_TICKS, FIDELITY_RANGE, FIDELITY_TICKS, G, LEGACY_YAW_ACCEL, TICK, num, show, standstillAccel, unit, type Kind, type UnitSystem } from "./parameters";
import type { Bot, CalibrationRef, DriverReport, Drivetrain, DriverProfile, Frame, Power, Reliability, Robot, Variation } from "./types";

// --- Variation ---------------------------------------------------------------------------

export type VariationKind = "Fixed" | "Uniform" | "Normal";
export const variationKinds: VariationKind[] = ["Fixed", "Uniform", "Normal"];
export const variationKind = (v: Variation): VariationKind => ("Fixed" in v ? "Fixed" : "Uniform" in v ? "Uniform" : "Normal");
/** The named numbers of a variation, in stored units, in the order they are edited. */
export const variationNumbers = (v: Variation): Record<string, number> =>
  "Fixed" in v ? { ...v.Fixed } : "Uniform" in v ? { ...v.Uniform } : { mean: v.Normal.mean, sd: v.Normal.sd, min: v.Normal.min, max: v.Normal.max };
/** The value with no variability: the fixed value, the midpoint or the mean (Variation::nominal). */
export const nominal = (v: Variation) => ("Fixed" in v ? v.Fixed.value : "Uniform" in v ? (v.Uniform.min + v.Uniform.max) / 2 : v.Normal.mean);
/** Smallest and largest value a draw can return (Variation::bounds). */
export const spread = (v: Variation): [number, number] =>
  "Fixed" in v ? [v.Fixed.value, v.Fixed.value] : "Uniform" in v ? [v.Uniform.min, v.Uniform.max] : [v.Normal.min, v.Normal.max];
/** Whole ticks for a duration typed in seconds, and back. */
export const ticksOf = (seconds: number) => Math.round(seconds / TICK);
export const secondsOf = (ticks: number) => Number((ticks * TICK).toFixed(4));
const sec = (ticks: number) => `${secondsOf(ticks).toFixed(2)} s`;
/**
 * Why a duration variation is not acceptable, or null. Mirrors Variation::within(lo, hi): every
 * draw inside the field's range, min no greater than max, and for the normal shape a spread that
 * is not negative and a mean inside [min, max].
 */
export function variationProblem(v: Variation, [lo, hi]: readonly [number, number]): string | null {
  const n = variationNumbers(v);
  if (Object.values(n).some((x) => typeof x !== "number" || !Number.isFinite(x))) return "every number must be filled in";
  const [min, max] = spread(v);
  if (min > max) return `the minimum (${sec(min)}) is above the maximum (${sec(max)})`;
  if (min < lo || max > hi) return `must stay between ${sec(lo)} and ${sec(hi)}`;
  if ("Normal" in v) {
    if (v.Normal.sd < 0) return "the standard deviation cannot be negative";
    if (v.Normal.mean < min || v.Normal.mean > max) return `the mean (${sec(v.Normal.mean)}) must lie between the minimum and the maximum`;
  }
  return null;
}
/** The same quantity as another distribution kind, keeping its nominal value and limits. */
export function reshape(v: Variation, kind: VariationKind): Variation {
  const [min, max] = spread(v),
    mid = nominal(v);
  if (kind === variationKind(v)) return v;
  if (kind === "Fixed") return { Fixed: { value: mid } };
  if (kind === "Uniform") return { Uniform: { min, max } };
  return { Normal: { mean: mid, sd: 0, min, max } };
}
/** A copy with one named number replaced by a duration typed in seconds, stored as whole ticks. */
export function withSeconds(v: Variation, name: string, seconds: number): Variation {
  const kind = variationKind(v);
  return { [kind]: { ...variationNumbers(v), [name]: ticksOf(seconds) } } as Variation;
}
/** One line that states the distribution outright, in seconds. */
export function describeVariation(v: Variation): string {
  if ("Fixed" in v) return `always ${sec(v.Fixed.value)}, no variation`;
  if ("Uniform" in v) return `nominal ${sec(nominal(v))} · any time from ${sec(v.Uniform.min)} to ${sec(v.Uniform.max)}, equally likely`;
  return `nominal ${sec(v.Normal.mean)} · bell curve with standard deviation ${sec(v.Normal.sd)}, cut off at ${sec(v.Normal.min)} and ${sec(v.Normal.max)}`;
}

// --- Fields ------------------------------------------------------------------------------

export type Area = "frame" | "drive" | "intake" | "storage" | "shooter" | "arm" | "endgame" | "driver";
type Block = keyof typeof FIDELITY_RANGE;
/** One optional number the builder edits: where it lives, how it is shown and what leaving it unset means. */
export type FieldDef = {
  block: Block;
  key: string;
  area: Area;
  label: string;
  hint: string;
  /** Display kind. Tick fields use "time": stored ticks shown as seconds. */
  kind: Kind;
  /** Step of the number box; it also sets how many decimals are kept. */
  step: number;
  /** Checkbox label for the unset state, saying what the engine does then. */
  off: string;
  /** Stored value a newly switched-on field starts at: where one exists, the value that behaves like unset. */
  start: number;
  /** What a set value means, in plain words. */
  explain: (v: number, u: UnitSystem) => string;
};
const pct = (v: number) => `${num(v * 100)}%`;
const secs = (t: number) => `${num(t * TICK)} s`;
/** Ticks after which an unfinished aim attempt redraws its offset: `REAIM` in src/sim/driver.rs. */
export const REAIM_TICKS = 300;
const field = (block: Block, key: string, area: Area, label: string, hint: string, kind: Kind, step: number, off: string, start: number, explain: FieldDef["explain"]): FieldDef => ({
  block, key, area, label, hint, kind, step, off, start, explain,
});
export const fields: FieldDef[] = [
  field("drivetrain", "free_speed", "drive", "Free speed", "where drive force reaches zero", "speed", 0.1, "Constant force at any speed", FIDELITY_RANGE.drivetrain.free_speed[1], (v, u) =>
    `force falls in a straight line from peak at rest to zero at ${show(v, "speed", u)}`),
  field("drivetrain", "brake_decel", "drive", "Braking", "when the command opposes the motion", "accel", 0.1, "Same as standstill acceleration", 0, (v, u) =>
    `slows at up to ${show(v, "accel", u)}, or the traction limit if that is lower`),
  field("drivetrain", "yaw_accel", "drive", "Yaw acceleration", "how fast it spins up", "spin", 0.5, `${LEGACY_YAW_ACCEL} rad/s², as the simple model`, LEGACY_YAW_ACCEL, (v) =>
    `spins up at ${num(v)} rad/s²`),
  field("drivetrain", "response_ticks", "drive", "Response delay", "command to drivetrain acting", "time", 0.01, "No delay", 0, (v) =>
    `drive commands act ${secs(v)} late (${v} ${v === 1 ? "tick" : "ticks"})`),
  field("drivetrain", "yaw_response_ticks", "drive", "Turn response delay", "turn command to acting", "time", 0.01, "No delay", 0, (v) =>
    `turn commands act ${secs(v)} late (${v} ${v === 1 ? "tick" : "ticks"})`),
  field("reliability", "intake_success", "intake", "Pickup success", "chance per attempt", "percent", 0.1, "Every attempt succeeds", 1, (v) =>
    `${pct(v)} of pickup attempts take a piece that is inside the intake; a miss leaves the piece loose with a small push away from the intake and logs "Intake miss"`),
  field("reliability", "intake_retry_ticks", "intake", "Retry delay", "extra wait after a miss", "time", 0.01, "No extra wait", 0, (v) =>
    `waits ${secs(v)} after a miss before trying again`),
  field("reliability", "recovery_ticks", "storage", "Recovery time", "after any failed attempt, any mechanism", "time", 0.01, "No recovery time", 0, (v) =>
    `the mechanism that failed (intake, shooter feed, or the arm for placing and climbing) is unavailable for ${secs(v)} more`),
  field("equipment", "spinup_ticks", "shooter", "Spin-up time", "idle to first shot", "time", 0.01, "Shoots at once", 0, (v) =>
    `the first shot waits ${secs(v)} after fire is commanded from idle · the same every time`),
  field("reliability", "jam_chance", "shooter", "Jam chance", "per shot attempt", "percent", 0.1, "Never jams", 0, (v) =>
    `${pct(v)} of shot attempts jam the feed: nothing is released, the piece stays on board, every lane is blocked for the jam duration and "Feed jam" is logged`),
  field("reliability", "shot_speed_sd", "shooter", "Exit speed scatter", "shot to shot, standard deviation", "percent", 0.1, "No scatter", 0, (v) =>
    `exit speed varies by about ±${pct(v)} of the commanded speed from shot to shot`),
  field("reliability", "shot_yaw_sd", "shooter", "Direction scatter", "side to side, standard deviation", "angle", 0.01, "No scatter", 0, (v, u) =>
    `about ±${show(4.57 * Math.tan(v), "length", u)} side to side at ${show(4.57, "distance", u)}`),
  field("reliability", "place_success", "arm", "Placement success", "chance per placement", "percent", 0.1, "Every placement seats", 1, (v) =>
    `${pct(v)} of placements that reach the seat stay there; a failed one drops the piece loose at the seat, logs "Placement failed" and the placement earns nothing`),
  field("reliability", "climb_success", "endgame", "Climb success", "chance per attempt", "percent", 0.1, "Every attempt latches", 1, (v) =>
    `${pct(v)} of climb attempts latch; after a slip the robot comes back down, earns nothing, logs "Climb slip" and may try again`),
  field("driver", "reaction_jitter", "driver", "Reaction jitter", "extra reaction time, per decision", "time", 0.01, "Not set", 0, (v) =>
    `each decision waits up to ${secs(v)} longer than the reaction time`),
  field("driver", "throttle_variation", "driver", "Throttle variation", "per decision", "percent", 0.1, "Not set", 0, (v) =>
    `each decision drives at between ${pct(1 - v)} and 100% of the speed scale`),
  // The engine draws aim_error × N(0, 1) per attempt (src/sim/driver.rs `aim`): a standard
  // deviation, not a bound. The tail shares are the exact ones of random::normal, the Irwin–Hall
  // sum of six uniforms (32.6% beyond 1 sd, 4.35% beyond 2 sd), checked in fidelity.test.ts.
  field("driver", "aim_error", "driver", "Aim error", "per attempt, standard deviation", "angle", 0.01, "Not set", 0, (v, u) =>
    `heading error is typically within ±${show(v, "angle", u)} (one standard deviation); about 33% of attempts are off by more and about 4% by more than ±${show(2 * v, "angle", u)}. Each attempt holds its error, redrawn every ${secs(REAIM_TICKS)} while the attempt lasts`),
  field("driver", "execution", "driver", "Execution", "chance a ready action is triggered", "percent", 0.1, "Not set", 1, (v) =>
    `${pct(v)} of decisions with a mechanism ready actually trigger it`),
  field("driver", "reconsider_ticks", "driver", "Commitment", "minimum time on one objective", "time", 0.01, "Not set", 0, (v) =>
    `keeps a chosen objective for at least ${secs(v)} unless it becomes unavailable`),
  field("driver", "abandon_ticks", "driver", "Gives up after", "time without progress", "time", 0.01, "Not set", FIDELITY_RANGE.driver.abandon_ticks[1], (v) =>
    `drops an objective after ${secs(v)} without progress and picks another`),
  field("driver", "recovery_ticks", "driver", "Hesitation", "after a missed or failed action", "time", 0.01, "Not set", 0, (v) =>
    `pauses ${secs(v)} after a miss or failure`),
  field("driver", "congestion_awareness", "driver", "Traffic awareness", "0 ignores other robots", "ratio", 0.01, "Not set", 0, (v) =>
    v ? `${num(v)} of 1 · prefers objectives away from other robots and yields earlier as this rises` : "0 of 1 · ignores traffic"),
  field("driver", "risk", "driver", "Risk", "0 cautious, 1 aggressive", "ratio", 0.01, "Not set", 0.5, (v) =>
    `${num(v)} of 1 · how much misalignment and range error is accepted before triggering`),
];
export const fieldOf = (block: Block, key: string) => fields.find((f) => f.block === block && f.key === key)!;
/** Duration variations the builder edits, with the area that owns each. */
export type VariationDef = { block: "reliability" | "driver"; key: "transfer_delay" | "jam_ticks" | "arm_delay" | "align_delay"; area: Area; label: string; hint: string; off: string; start: number };
export const variations: VariationDef[] = [
  { block: "reliability", key: "transfer_delay", area: "storage", label: "Extra handoff time", hint: "per piece, added to handoff time", off: "No extra time", start: 0 },
  { block: "reliability", key: "jam_ticks", area: "shooter", label: "Jam duration", hint: "how long a jam blocks the shooter", off: "Not set", start: DEFAULT_JAM_TICKS },
  { block: "reliability", key: "arm_delay", area: "arm", label: "Extra arm time", hint: "per placement or climb", off: "No extra time", start: 0 },
  { block: "driver", key: "align_delay", area: "driver", label: "Dwell before acting", hint: "aligned to shot or placement", off: "Not set", start: 0 },
];
const decimals = (step: number) => (step >= 1 ? 0 : step >= 0.1 ? 1 : 2);
const rangeOf = (block: Block, key: string) => (FIDELITY_RANGE[block] as Record<string, readonly [number, number]>)[key];
const isTicks = (block: Block, key: string) => FIDELITY_TICKS[block]?.includes(key) ?? false;
/** A stored value as the number box shows it. */
export const toShown = (f: Pick<FieldDef, "kind" | "step">, stored: number, u: UnitSystem) => Number((stored * unit(f.kind, u).k).toFixed(decimals(f.step)));
/** A typed number as it is stored: whole ticks for durations, otherwise exactly the shown precision. */
export function fromShown(f: Pick<FieldDef, "block" | "key" | "kind" | "step">, shown: number, u: UnitSystem) {
  const k = unit(f.kind, u).k;
  return isTicks(f.block, f.key) ? Math.round(shown / k) : Number(shown.toFixed(decimals(f.step))) / k;
}
/** The field's validated range in display units, rounded inward so a limit typed as shown is accepted. */
export function shownRange(f: Pick<FieldDef, "block" | "key" | "kind" | "step">, u: UnitSystem): [number, number] {
  const [lo, hi] = rangeOf(f.block, f.key),
    k = unit(f.kind, u).k,
    p = 10 ** decimals(f.step);
  return [Math.ceil(lo * k * p - 1e-9) / p + 0, Math.floor(hi * k * p + 1e-9) / p];
}

// --- Draft -------------------------------------------------------------------------------

/** The fidelity settings of one robot as the builder edits them. A missing key is an unset block or field. */
export type Draft = {
  bot?: Bot;
  drivetrain?: Drivetrain;
  reliability?: Reliability;
  driver?: DriverProfile;
  /** equipment.spinup_ticks */
  spinup_ticks?: number;
  /** Battery and motors, written whole. The engine checks it. */
  power?: Power;
};
const order: Record<"drivetrain" | "reliability" | "driver" | "bot", string[]> = {
  bot: ["role", "speed_scale", "reaction_ticks", "steering_noise"],
  drivetrain: ["max_force", "free_speed", "accel_curve", "reference_mass", "brake_decel", "yaw_accel", "response_ticks", "yaw_response_ticks"],
  reliability: ["intake_success", "intake_retry_ticks", "transfer_delay", "jam_chance", "jam_ticks", "shot_speed_sd", "shot_yaw_sd", "place_success", "arm_delay", "climb_success", "recovery_ticks"],
  driver: ["label", "reaction_jitter", "throttle_variation", "aim_error", "align_delay", "execution", "reconsider_ticks", "abandon_ticks", "recovery_ticks", "congestion_awareness", "risk", "pacing", "rules"],
};
const blocks = ["bot", "drivetrain", "reliability", "driver"] as const;
/** The block with unset keys dropped and keys in the engine's own order, or undefined when nothing is left. */
function tidy<T extends object>(x: T | null | undefined, keys: string[]): T | undefined {
  if (!x) return undefined;
  const out: Record<string, unknown> = {};
  for (const k of keys) {
    const v = (x as Record<string, unknown>)[k];
    if (v !== undefined && v !== null) out[k] = v;
  }
  return Object.keys(out).length ? (out as T) : undefined;
}
/** The robot's fidelity settings. Blocks are shared with the robot, not copied, until edited. */
export function readDraft(r: Robot): Draft {
  const d: Draft = {};
  if (r.bot) d.bot = r.bot;
  if (r.drivetrain) d.drivetrain = r.drivetrain;
  if (r.reliability) d.reliability = r.reliability;
  if (r.driver) d.driver = current(r.driver);
  if (typeof r.equipment?.spinup_ticks === "number") d.spinup_ticks = r.equipment.spinup_ticks;
  if (r.power) d.power = r.power;
  return d;
}
/** The draft as it would be stored: unset keys dropped, empty blocks removed, keys in the engine's order. */
export function settled(d: Draft): Draft {
  const out: Draft = {};
  for (const b of blocks) {
    const x = tidy(d[b] as object | undefined, order[b]);
    if (x) (out as Record<string, unknown>)[b] = x;
  }
  if (d.spinup_ticks !== undefined) out.spinup_ticks = d.spinup_ticks;
  if (d.power) out.power = d.power;
  return out;
}
/**
 * The draft with one optional field set, or cleared when `v` is undefined. Clearing the last
 * reliability field removes the block. A driver profile left with nothing but its label is
 * removed too, and a preset label is kept in step with whether its values were edited.
 */
export function setField(d: Draft, block: "drivetrain" | "reliability" | "driver" | "bot" | "equipment", key: string, v: number | string | boolean | Variation | undefined): Draft {
  if (block === "equipment") {
    const { spinup_ticks: _, ...rest } = d;
    return v === undefined ? rest : { ...rest, spinup_ticks: v as number };
  }
  // A bot policy or a drivetrain cannot be started from one optional field.
  if ((block === "bot" || block === "drivetrain") && !d[block]) return d;
  const next: Record<string, unknown> = { ...d[block] };
  if (v === undefined) delete next[key];
  else next[key] = v;
  const out: Draft = { ...d, [block]: next };
  if (block === "reliability" && !Object.keys(next).length) delete out.reliability;
  if (block === "driver" && !Object.keys(next).some((k) => k !== "label")) delete out.driver;
  return relabel(out);
}
/** The draft with its bot policy switched on (the plain policy) or off. Off also removes the driver profile, which needs one. */
export function setBot(d: Draft, on: boolean): Draft {
  if (on) return d.bot ? d : { ...d, bot: plainBot };
  const { bot: _, driver: __, ...rest } = d;
  return rest;
}
const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
/**
 * The top-level robot fields Apply must write for this draft: only blocks that differ from the
 * robot's. A removed block is listed with the value undefined, which `merge` in robots.ts turns
 * into an absent key. Spin-up time lives in the equipment block and is handled there.
 */
export function fidelityPatch(r: Robot, d: Draft): Partial<Pick<Robot, (typeof blocks)[number] | "power">> {
  // Both sides are put in the engine's key order first, so a block is never rewritten for its order alone.
  const was = settled(readDraft(r)),
    now = settled(d),
    out: Record<string, unknown> = {};
  for (const b of blocks) if (!same(was[b], now[b])) out[b] = now[b];
  if (!same(was.power, now.power)) out.power = now.power;
  return out;
}
/** JSON pointers of every fidelity field whose stored value the draft changes. */
export function changedPaths(r: Robot, d: Draft): string[] {
  const was = readDraft(r),
    now = settled(d),
    out: string[] = [];
  for (const b of blocks) {
    const x = (was[b] ?? {}) as Record<string, unknown>,
      y = (now[b] ?? {}) as Record<string, unknown>;
    for (const k of order[b]) if (!same(x[k], y[k])) out.push(`/${b}/${k}`);
  }
  if (was.spinup_ticks !== now.spinup_ticks) out.push("/equipment/spinup_ticks");
  if (!same(was.power, now.power)) out.push("/power");
  return out;
}
const areaOf = (path: string): Area => {
  const [, block, key] = path.split("/");
  if (block === "drivetrain" || block === "power") return "drive";
  if (block === "bot" || block === "driver") return "driver";
  return fields.find((f) => f.block === block && f.key === key)?.area ?? variations.find((v) => v.block === block && v.key === key)?.area ?? "storage";
};
/** Builder tabs holding a fidelity change that is not applied yet. */
export const touched = (r: Robot, d: Draft) => new Set(changedPaths(r, d).map(areaOf));
const groups: Record<Area, string[]> = {
  frame: [],
  drive: [],
  driver: [],
  intake: ["intake_success", "intake_retry_ticks"],
  storage: ["transfer_delay", "recovery_ticks"],
  shooter: ["spinup_ticks", "jam_chance", "jam_ticks", "shot_speed_sd", "shot_yaw_sd"],
  arm: ["place_success", "arm_delay"],
  endgame: ["climb_success"],
};
/**
 * The reliability rows a mechanism tab owns, in order. When the Arm tab shows no placing arm (a
 * climb-only season hides it; a robot whose arm only climbs shows it as None) the Endgame tab
 * carries the arm's rows, so it also gets the extra arm time. `placing` is false then.
 */
export function rowsOf(area: Area, placing: boolean): (FieldDef | VariationDef)[] {
  const keys = area === "endgame" && !placing ? [...groups.endgame, "arm_delay"] : groups[area];
  return keys.map((k) => [...fields, ...variations].find((f) => f.key === k && (f.block === "reliability" || f.block === "equipment"))!);
}
/**
 * Whether the Arm tab carries the arm's reliability rows: only in a season with placement
 * stations and for a robot whose arm places. Otherwise they go on the Endgame tab.
 */
export const armTabCarries = (placingSeason: boolean, s: { arm: boolean; place: boolean }) => placingSeason && s.arm && s.place;
/** How many of a tab's reliability rows are set, for the group heading. */
export const countSet = (d: Draft, area: Area, placing: boolean) =>
  rowsOf(area, placing).filter((f) => (f.block === "equipment" ? d.spinup_ticks : (d.reliability as Record<string, unknown> | undefined)?.[f.key]) !== undefined).length;

// --- Validation --------------------------------------------------------------------------

export type Problem = { area: Area; path: string; reason: string };
/** Whether a stored number is inside the range its Rust validator enforces. Tick fields must be whole. */
export function accepts(block: Block, key: string, v: unknown): boolean {
  const [lo, hi] = rangeOf(block, key);
  return typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi && (!isTicks(block, key) || Number.isInteger(v));
}
const limits = (f: FieldDef, u: UnitSystem) => {
  const [lo, hi] = shownRange(f, u),
    label = unit(f.kind, u).label;
  return `${lo} to ${hi}${label ? " " + label : ""}`;
};
const bytes = (s: string) => new TextEncoder().encode(s).length;
/**
 * Everything the engine would reject in this draft, each with the reason. Mirrors, in order:
 * E_BOT, Drivetrain::valid, Reliability::valid, E_DRIVER with DriverProfile::valid, and the
 * spin-up clause of E_EQUIPMENT (all in src/model.rs). An empty list means the engine accepts it.
 */
export function problems(d: Draft, u: UnitSystem = "metric"): Problem[] {
  const out: Problem[] = [];
  const number = (block: Block, key: string, v: unknown, area: Area, label: string, range: string) => {
    if (v !== undefined && !accepts(block, key, v)) out.push({ area, path: `/${block}/${key}`, reason: `${label} must be ${range}.` });
  };
  const listed = (block: Block, source: Record<string, unknown> | undefined) => {
    for (const f of fields) if (f.block === block) number(block, f.key, source?.[f.key], f.area, f.label, limits(f, u));
  };
  const varied = (block: "reliability" | "driver", source: Record<string, unknown> | undefined) => {
    for (const v of variations) {
      const x = source?.[v.key] as Variation | undefined;
      if (v.block !== block || x === undefined) continue;
      const reason = variationProblem(x, rangeOf(block, v.key));
      if (reason) out.push({ area: v.area, path: `/${block}/${v.key}`, reason: `${v.label}: ${reason}.` });
    }
  };
  if (d.bot) {
    if (!["Scorer", "Hybrid", "Defender"].includes(d.bot.role)) out.push({ area: "driver", path: "/bot/role", reason: "Role must be Scorer, Hybrid or Defender." });
    number("bot", "speed_scale", d.bot.speed_scale, "driver", "Speed scale", "10 to 100%");
    number("bot", "reaction_ticks", d.bot.reaction_ticks, "driver", "Reaction time", "0.01 to 0.5 s");
    number("bot", "steering_noise", d.bot.steering_noise, "driver", "Steering noise", "0 to 0.25");
  }
  if (d.drivetrain) {
    const t = d.drivetrain;
    if (!accepts("drivetrain", "max_force", t.max_force)) out.push({ area: "drive", path: "/drivetrain/max_force", reason: "Peak force must be 10 to 5000 N." });
    listed("drivetrain", t);
    if ((t.accel_curve !== undefined) !== (t.reference_mass !== undefined))
      out.push({ area: "drive", path: "/drivetrain/reference_mass", reason: "A fitted acceleration curve and its reference mass go together." });
    number("drivetrain", "reference_mass", t.reference_mass, "drive", "Reference mass", "1 to 200 kg");
    const c = t.accel_curve;
    if (
      c !== undefined &&
      !(
        Array.isArray(c) &&
        c.length >= 2 &&
        c.length <= 16 &&
        c.every((p) => Array.isArray(p) && p.length === 2 && p[0] >= 0 && p[0] <= 20 && p[1] >= 0 && p[1] <= 30) &&
        c[0][0] === 0 &&
        c.every((p, i) => i === 0 || c[i - 1][0] < p[0])
      )
    )
      out.push({ area: "drive", path: "/drivetrain/accel_curve", reason: "The fitted acceleration curve needs 2 to 16 points starting at rest, with rising speeds up to 20 m/s and accelerations of 0 to 30 m/s²." });
  }
  if (d.reliability) {
    listed("reliability", d.reliability);
    varied("reliability", d.reliability);
    if ((d.reliability.jam_chance ?? 0) !== 0 && d.reliability.jam_ticks === undefined)
      out.push({ area: "shooter", path: "/reliability/jam_ticks", reason: "Set a jam duration. The engine needs one when the jam chance is above zero." });
  }
  if (d.driver) {
    if (!d.bot) out.push({ area: "driver", path: "/driver", reason: "A driver profile needs a bot policy. The engine rejects one on a robot without it." });
    const label = d.driver.label;
    if (label !== undefined && (typeof label !== "string" || !label.trim() || bytes(label) > 64))
      out.push({ area: "driver", path: "/driver/label", reason: "The profile label must be 1 to 64 characters." });
    listed("driver", d.driver);
    varied("driver", d.driver);
  }
  const spin = fieldOf("equipment", "spinup_ticks");
  number("equipment", "spinup_ticks", d.spinup_ticks, spin.area, spin.label, limits(spin, u));
  return out;
}

// --- Drivetrain response model -----------------------------------------------------------

const [forceLo, forceHi] = FIDELITY_RANGE.drivetrain.max_force;
/**
 * The explicit move from the simple cap to the force-limited model: peak force = acceleration ×
 * weight, held to the validated range. `held` says when the product did not fit.
 */
export function toForceModel(accel: number, mass: number): { drivetrain: Drivetrain; held: boolean } {
  const exact = Number((accel * mass).toFixed(2)),
    max_force = Math.min(forceHi, Math.max(forceLo, exact));
  return { drivetrain: { max_force }, held: max_force !== exact };
}
/**
 * How the migration changes standstill acceleration, for the note under the response model.
 * Today's value is the legacy cap min(accel, grip × 9.81); the new one is min(F ÷ m, grip ×
 * surface grip × 9.81). They differ when peak force had to be held to its range, or when the
 * season's surface grip moves the traction limit below or above the setting.
 *
 * Each cause is measured on its own: the hold by comparing today's value with the force model on a
 * neutral surface, the surface by comparing that with the season's surface. Peak force is stored
 * to 0.01 N, so F ÷ m can differ from the setting by up to 0.005 N ÷ m without any real change;
 * differences within 0.01 N ÷ m are therefore the same acceleration. A difference too small to
 * show is reported as kept, never as two equal numbers.
 */
export function migrationEffect(accel: number, mass: number, grip: number, surface: number, u: UnitSystem): string {
  const { drivetrain, held } = toForceModel(accel, mass),
    before = Math.min(accel, grip * G),
    neutral = standstillAccel(drivetrain, mass, grip),
    after = standstillAccel(drivetrain, mass, grip, surface),
    near = (a: number, b: number) => Math.abs(a - b) <= 0.01 / mass,
    was = show(before, "accel", u),
    now = show(after, "accel", u),
    byHold = held && !near(neutral, before),
    bySurface = after !== neutral,
    grips = `this season's surface grip (×${factor(surface)}) moves the traction limit`,
    lead = held ? `, held to the ${num(drivetrain.max_force)} N limit` : "";
  if (near(after, before) || now === was) {
    if (held) return `${lead}, so standstill acceleration stays ${was}`;
    if (near(after, before)) return ", which reproduces today's standstill acceleration setting";
    return `, which keeps today's standstill acceleration setting to the precision shown (${grips} very slightly)`;
  }
  const change = `standstill acceleration becomes ${now} instead of today's ${was}`;
  // Not held: a difference beyond rounding can only be the surface's (min is 1-Lipschitz).
  if (!bySurface) return `${lead}, so ${change}`;
  return `${lead}${byHold ? ", and " : ", but "}${grips}, so ${change}`;
}
/** A surface grip factor as shown in the note: never printed as 1 when it is not exactly 1. */
function factor(s: number) {
  const t = num(s);
  return s !== 1 && Number(t) === 1 ? String(s) : t;
}
/** What switching back to the simple cap throws away, named for the confirmation. */
export function discarded(d: Drivetrain, u: UnitSystem): string[] {
  const out = [`peak force ${show(d.max_force, "force", u)}`];
  for (const f of fields) {
    const v = (d as Record<string, unknown>)[f.key];
    if (f.block === "drivetrain" && typeof v === "number") out.push(`${f.label.toLowerCase()} ${show(v, f.kind, u)}`);
  }
  if (d.accel_curve) out.push(`the fitted acceleration curve (${d.accel_curve.length} points) from its calibration profile`);
  return out;
}

// --- Bot policy and driver presets -------------------------------------------------------

export type DriverPreset = {
  id: string;
  label: string;
  summary: string;
  bot: Pick<Bot, "speed_scale" | "reaction_ticks" | "steering_noise">;
  driver: DriverProfile;
};
export const driverPresets = presetFile.presets as unknown as DriverPreset[];
/** The file's own statement about its numbers, and its provenance word. */
export const presetNote: string = presetFile.note;
export const presetProvenance: string = presetFile.provenance;
/** What the engine does for each role (src/sim/bot.rs `shadow`, src/sim.rs `plan`). */
export const roles: Record<Bot["role"], string> = {
  Scorer: "collects and scores for the whole match and never defends",
  Hybrid: "scores while its alliance's goal is active, and shadows an opponent whenever it is not",
  Defender: "in driver-controlled phases shadows the opponent nearest its own end instead of collecting or shooting; it still takes an open climb or placement",
};
/**
 * The policy a robot gets when its bot policy is first switched on: it decides every tick at
 * full speed with no steering noise, the pace of the built-in autopilot. The policy still changes
 * some choices (src/sim.rs `plan`): which pieces it prefers, stockpiling while its goal is inactive
 * and which climb it takes. The Driver tab says so.
 */
export const plainBot: Bot = { role: "Scorer", speed_scale: 1, reaction_ticks: 1, steering_noise: 0 };
/** Mark added to a preset label once its values have been edited. */
export const EDITED = " · edited";
const plain = (label: string | undefined) => (label?.endsWith(EDITED) ? label.slice(0, -EDITED.length) : label);
const behavior = (d: DriverProfile | undefined) => JSON.stringify(tidy({ ...d, label: undefined }, order.driver) ?? {});
/** Which preset the draft's driver profile came from, and whether its bot or driver values still equal the file's. */
export function presetState(d: Draft): { preset: DriverPreset | null; edited: boolean } {
  const preset = driverPresets.find((p) => p.label === plain(d.driver?.label)) ?? null;
  if (!preset || !d.bot) return { preset, edited: false };
  const bot = (["speed_scale", "reaction_ticks", "steering_noise"] as const).every((k) => d.bot![k] === preset.bot[k]);
  return { preset, edited: !bot || behavior(d.driver) !== behavior(preset.driver) };
}
/**
 * A profile saved from a preset before the preset gained `pacing` or `rules` takes the preset's
 * value. One that says either way keeps its own, so the builder stores "off" as false, never as
 * unset. Only the builder does this: a saved match or comparison replays the profile it has.
 */
export function current<T extends DriverProfile | undefined>(p: T): T {
  const preset = p && driverPresets.find((x) => x.label === plain(p.label));
  if (!preset) return p;
  const missing = (["pacing", "rules"] as const).filter((k) => p![k] === undefined && preset.driver[k] !== undefined);
  return missing.length ? { ...p!, ...Object.fromEntries(missing.map((k) => [k, preset.driver[k]])) } : p;
}
/** The draft with its profile label saying whether the preset's values were edited. */
export function relabel(d: Draft): Draft {
  if (!d.driver) return d;
  const { preset, edited } = presetState(d);
  if (!preset) return d;
  const label = preset.label + (edited ? EDITED : "");
  return label === d.driver.label ? d : { ...d, driver: { ...d.driver, label } };
}
/** The draft driven by a preset: the file's bot numbers (the role is kept) and its whole driver profile. */
export function withPreset(d: Draft, id: string): Draft {
  const preset = driverPresets.find((p) => p.id === id);
  if (!preset || !d.bot) return d;
  return { ...d, bot: { ...d.bot, ...preset.bot }, driver: JSON.parse(JSON.stringify(preset.driver)) as DriverProfile };
}

// --- Labels ------------------------------------------------------------------------------

/** Nominal (neither reliability nor a driver profile; one that only sets pacing has no chance in it) or uncertain, with what is switched on (docs/FIDELITY_SPEC.md 2.2). */
export function certainty(r: Pick<Robot, "reliability" | "driver">): { label: "Nominal" | "Uncertain"; on: string[] } {
  const on = [...(r.reliability ? ["mechanism reliability"] : []), ...(r.driver && behavior({ ...r.driver, pacing: undefined, rules: undefined }) !== "{}" || r.driver?.label ? ["driver profile"] : [])];
  return { label: on.length ? "Uncertain" : "Nominal", on };
}
export const certaintyText = (r: Pick<Robot, "reliability" | "driver">) => {
  const c = certainty(r);
  return c.on.length ? `${c.label} · ${c.on.join(", ")}` : c.label;
};
const statuses = ["Uncalibrated", "Estimated", "Partial", "Calibrated"];
/**
 * The stored calibration status with its counts, exactly as recorded. A robot without a
 * calibration reference is "Uncalibrated · builder values". Nothing here upgrades a status.
 */
export function calibrationText(c: CalibrationRef | null | undefined): string {
  if (!c) return "Uncalibrated · builder values";
  const status = statuses.includes(c.status) ? c.status : "Uncalibrated";
  return `${status} · ${c.measured} measured, ${c.fitted} fitted, ${c.estimated} estimated, ${c.defaults} default${c.synthetic ? " · synthetic" : ""}`;
}

// --- Match view --------------------------------------------------------------------------

type RobotState = Frame["snap"]["robots"][number];
/** Whole ticks as seconds, exact to the tick: 80 → "0.8 s", 4 → "0.04 s". */
const s1 = (ticks: number) => `${Number((ticks * TICK).toFixed(2))} s`;
/**
 * What is holding a snapshot robot's mechanisms back right now, from the optional timers the
 * engine sends (src/sim.rs RobotState). An absent field or a timer at zero shows nothing.
 *
 * `spinup_remaining` is the wait a fire command issued now would have, so an idle shooter reports
 * its whole spin-up time (src/sim/drivetrain.rs `Spinup::remaining`). It reads as "Spinning up"
 * only while it is below the robot's configured `spinupTicks`, that is while a spin-up is running.
 */
export function mechanismState(r: Pick<RobotState, "jam_remaining" | "recovery_remaining" | "spinup_remaining">, spinupTicks?: number): string[] {
  const out: string[] = [];
  if (r.jam_remaining) out.push(`Jammed ${s1(r.jam_remaining)}`);
  if (r.recovery_remaining) out.push(`Arm recovering ${s1(r.recovery_remaining)}`);
  if (r.spinup_remaining && spinupTicks !== undefined && r.spinup_remaining < spinupTicks) out.push(`Spinning up ${s1(r.spinup_remaining)}`);
  return out;
}
/** What the driver profile is doing, from the snapshot's DriverReport. */
export function driverState(d: DriverReport | undefined, tick: number): string | null {
  if (!d) return null;
  const parts = [d.objective ? `after ${d.objective}` : "no objective"];
  if (d.dwell_remaining > 0) parts.push(`lining up ${s1(d.dwell_remaining)}`);
  if (d.hesitation_remaining > 0) parts.push(`hesitating ${s1(d.hesitation_remaining)}`);
  if (d.aim_offset !== null && d.aim_offset !== undefined) parts.push(`aim off by ${((d.aim_offset * 180) / Math.PI).toFixed(1)}°`);
  const out = d.abandoned.filter(([, until]) => until > tick).map(([what]) => what);
  if (out.length) parts.push(`gave up on ${out.join(", ")}`);
  return "Driver " + parts.join(" · ");
}
