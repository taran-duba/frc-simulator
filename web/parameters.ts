// The one definition of every comparable robot parameter: its unit, engine bounds, capability
// test, conversion to and from engine fields and the value the engine really runs after tick
// quantization and caps. The robot builder (units.ts, robots.ts) and the comparison form
// (Experiment.tsx) both go through this module, so a rate can never be converted two ways.
//
// Engine facts used here, with their source:
//   - one tick is 0.01 s (DT, src/lib.rs)
//   - a shooter releases `lanes` pieces per `fire_ticks`, one lane at a time (src/sim.rs actuate)
//   - an intake takes up to `pickup_batch` pieces, then waits `pickup_ticks` (src/sim.rs actuate)
//   - the legacy drivetrain caps acceleration at min(accel, grip × 9.81), and that cap is the
//     only place it reads grip (src/physics.rs)
//   - bots scale their drive command by bot.speed_scale (src/sim/bot.rs)
//   - field ranges are the ones Season::validate enforces (src/model.rs)
// tests/fixtures/parameters.json pins the shot and intake conversions for this file and the Rust core.
import type { Drivetrain, Reliability, Robot, Season, Variation } from "./types";

export type UnitSystem = "imperial" | "metric";
export type Unit = { label: string; k: number };
const both = (label: string, k: number) => ({ imperial: { label, k }, metric: { label, k } });
/** Display value = base value × k. Bases are SI, except `time`, whose base is the 0.01 s tick. */
const kinds = {
  speed: { imperial: { label: "ft/s", k: 3.28084 }, metric: { label: "m/s", k: 1 } },
  accel: { imperial: { label: "ft/s²", k: 3.28084 }, metric: { label: "m/s²", k: 1 } },
  length: { imperial: { label: "in", k: 39.3701 }, metric: { label: "cm", k: 100 } },
  distance: { imperial: { label: "ft", k: 3.28084 }, metric: { label: "m", k: 1 } },
  mass: { imperial: { label: "lb", k: 2.20462 }, metric: { label: "kg", k: 1 } },
  angle: both("deg", 180 / Math.PI),
  turn: both("deg/s", 180 / Math.PI),
  /** Engine ticks shown as seconds. */
  time: both("s", 0.01),
  /** Seconds shown as seconds. */
  seconds: both("s", 1),
  rate: both("pieces/s", 1),
  rps: both("rps", 1),
  count: both("", 1),
  ratio: both("", 1),
  percent: both("%", 100),
  force: both("N", 1),
  /** Yaw acceleration. The builder already states the legacy constant in rad/s². */
  spin: both("rad/s²", 1),
} satisfies Record<string, Record<UnitSystem, Unit>>;
export type Kind = keyof typeof kinds;
export const unit = (kind: Kind, u: UnitSystem): Unit => kinds[kind][u];
/** Decimals `num` prints for a value: about three significant figures. */
const places = (v: number) => {
  const a = Math.abs(v);
  return a >= 100 ? 0 : a >= 10 ? 1 : a < 1 && a > 0 ? 2 : 1;
};
const fixed = (v: number, d: number) => (d > 0 ? v.toFixed(d).replace(/\.?0+$/, "") : v.toFixed(0));
export function num(v: number) {
  const a = Math.abs(v);
  return a >= 100 ? v.toFixed(0) : a >= 10 ? v.toFixed(1).replace(/\.0$/, "") : v.toFixed(a < 1 && a > 0 ? 2 : 1).replace(/\.0$/, "");
}
export const show = (base: number, kind: Kind, u: UnitSystem) => {
  const x = unit(kind, u);
  return num(base * x.k) + (x.label ? " " + x.label : "");
};
/** Unit label for a parameter: its unit, or what a plain count counts. */
export const unitLabel = (p: { kind: Kind; noun?: string }, u: UnitSystem) => unit(p.kind, u).label || p.noun || "";
/** A printed number with its label: "3 lanes", "1 lane", "4 m/s", or the bare number when there is no unit. */
const labelled = (printed: string, p: { kind: Kind; noun?: string }, u: UnitSystem) => {
  const x = unit(p.kind, u).label || (printed === "1" ? p.noun?.replace(/s$/, "") : p.noun) || "";
  return printed + (x ? " " + x : "");
};

/** Seconds per engine tick. */
export const TICK = 0.01;
/**
 * Whole ticks for a time in seconds: round(seconds × 100), as the core rounds it
 * (src/experiment/parameters.rs `ticks`). Dividing by 0.01 instead can round the other way
 * at a half tick (0.235 s ÷ 0.01 is 23.4999…), so the preview and the engine would disagree.
 */
export const toTicks = (seconds: number) => Math.round(seconds * 100);
export const G = 9.81;
/** Yaw acceleration of the legacy drivetrain, rad/s² (src/physics.rs). */
export const LEGACY_YAW_ACCEL = 12;
/** Ranges Season::validate enforces, in engine units (SI and ticks). */
export const RANGE = {
  speed: [0.1, 12],
  accel: [0.1, 30],
  yaw_rate: [0.1, 20],
  grip: [0.1, 3],
  mass: [1, 200],
  capacity: [1, 200],
  fire_ticks: [1, 6000],
  lanes: [1, 8],
  pickup_ticks: [1, 6000],
  pickup_batch: [1, 8],
  transfer_ticks: [0, 6000],
  arm_ticks: [1, 6000],
} as const satisfies Record<string, readonly [number, number]>;
/** The engine fields parameters read and write, flat. The builder's Spec has the same names. */
export type Values = { -readonly [K in keyof typeof RANGE]: number };
export type Field = keyof Values;
const whole: Field[] = ["capacity", "fire_ticks", "lanes", "pickup_ticks", "pickup_batch", "transfer_ticks", "arm_ticks"];
const clamp = (v: number, [lo, hi]: readonly [number, number]) => Math.min(hi, Math.max(lo, v));

// --- Conversions -------------------------------------------------------------------------

/** Total pieces per second across all lanes. */
export const shotRate = (fire_ticks: number, lanes: number) => (100 * lanes) / fire_ticks;
/** Ticks per shooter cycle (every lane fires once) closest to `rate` total pieces per second. */
export const shotTicks = (rate: number, lanes: number) =>
  // Anything that is not a positive rate gets the slowest cycle the engine stores, never a fast one.
  rate > 0 ? clamp(Math.round((100 * lanes) / rate), RANGE.fire_ticks) : RANGE.fire_ticks[1];
/** Pieces per second while pieces keep arriving `pickup_batch` at a time. */
export const intakeRate = (pickup_ticks: number, pickup_batch: number) => (100 * pickup_batch) / pickup_ticks;
/** Relative error a batch and interval may have before a larger batch is considered. */
export const INTAKE_TOLERANCE = 0.02;
/**
 * Batch and interval for `rate` pieces per second: the smallest batch within 2% of the rate,
 * else the closest. The engine waits the whole interval after any pickup, so a large batch with
 * a long interval collects single-file pieces far slower than the rate it is labelled with.
 */
export function intakeTiming(rate: number) {
  // Anything that is not a positive rate gets the slowest intake the engine stores, never a fast one.
  if (!(rate > 0)) return { pickup_batch: 1, pickup_ticks: RANGE.pickup_ticks[1] };
  let best = { pickup_batch: 1, pickup_ticks: 1 },
    least = Infinity;
  for (let n = RANGE.pickup_batch[0]; n <= RANGE.pickup_batch[1]; n++) {
    const t = clamp(Math.round((100 * n) / rate), RANGE.pickup_ticks),
      error = Math.abs(intakeRate(t, n) - rate) / rate;
    if (error <= INTAKE_TOLERANCE) return { pickup_batch: n, pickup_ticks: t };
    if (error < least - 1e-9) [best, least] = [{ pickup_batch: n, pickup_ticks: t }, error];
  }
  return best;
}
/** Ticks from the first release to the last when `count` pieces leave back to back. */
export const emptyTicks = (count: number, fire_ticks: number, lanes: number) =>
  count > 0 ? Math.floor(((count - 1) * fire_ticks) / lanes) : 0;
/** Seconds for a half turn from rest, never slower than the yaw acceleration allows. */
export function halfTurn(yaw_rate: number, yaw_accel = LEGACY_YAW_ACCEL) {
  const ramp = (yaw_rate * yaw_rate) / (2 * yaw_accel);
  return ramp >= Math.PI ? Math.sqrt((2 * Math.PI) / yaw_accel) : yaw_rate / yaw_accel + (Math.PI - ramp) / yaw_rate;
}
/** Turn rate above which a half turn from rest gets no shorter, rad/s. */
export const usefulYawRate = (yaw_accel = LEGACY_YAW_ACCEL) => Math.sqrt(2 * yaw_accel * Math.PI);

// --- Robots ------------------------------------------------------------------------------

/**
 * What the engine lets this robot do (Robot::can in src/model.rs). The arm only ever moves to
 * place or to climb, so an arm with both switched off in the equipment block is never used.
 */
export const can = {
  fire: (r: Robot) => r.equipment?.shooter ?? true,
  intake: (r: Robot) => r.equipment?.intake ?? true,
  arm: (r: Robot) => !!r.arm && ((r.equipment?.place ?? true) || (r.equipment?.climb ?? true)),
};
/** The engine fields of a robot. A missing lane or batch count is one; a missing mechanism reads 0. */
export function values(r: Robot): Values {
  const p = r.profile as unknown as Record<string, number | undefined>;
  return {
    speed: p.speed!,
    accel: p.accel!,
    yaw_rate: p.yaw_rate!,
    grip: p.grip!,
    mass: p.mass!,
    capacity: p.capacity!,
    fire_ticks: p.fire_ticks!,
    lanes: p.lanes ?? 1,
    pickup_ticks: p.pickup_ticks!,
    pickup_batch: p.pickup_batch ?? 1,
    transfer_ticks: r.equipment?.transfer_ticks ?? 0,
    arm_ticks: r.arm?.ticks ?? 0,
  };
}
/** Fields held to the validated range, with ticks and counts rounded to whole numbers. */
export const quantize = <T extends Partial<Values>>(v: T): T => {
  const out: Partial<Values> = { ...v };
  for (const k of Object.keys(RANGE) as Field[])
    if (typeof out[k] === "number") out[k] = clamp(whole.includes(k) ? Math.round(out[k]) : out[k], RANGE[k]);
  return out as T;
};
/**
 * A copy of the robot with these engine fields, quantized. Lane and batch counts of one are left
 * absent, which the engine reads as one, so single-lane robots serialize exactly as before.
 * Handoff time and arm travel time are only written when the robot has an equipment block or
 * an arm.
 */
export function withValues(r: Robot, patch: Partial<Values>): Robot {
  const q = quantize(patch),
    profile: Robot["profile"] = { ...r.profile };
  for (const k of ["speed", "accel", "yaw_rate", "grip", "mass", "capacity", "fire_ticks", "pickup_ticks"] as const)
    if (q[k] !== undefined) profile[k] = q[k];
  for (const k of ["lanes", "pickup_batch"] as const)
    if (q[k] !== undefined) {
      if (q[k] > 1) profile[k] = q[k];
      else delete profile[k];
    }
  return {
    ...r,
    profile,
    ...(q.transfer_ticks !== undefined && r.equipment ? { equipment: { ...r.equipment, transfer_ticks: q.transfer_ticks } } : {}),
    ...(q.arm_ticks !== undefined && r.arm ? { arm: { ...r.arm, ticks: q.arm_ticks } } : {}),
  };
}
/** Engine fields whose stored value differs between two robots. */
export function changedFields(a: Robot, b: Robot) {
  const x = values(a),
    y = values(b);
  return (Object.keys(RANGE) as Field[])
    .filter((k) => (whole.includes(k) ? x[k] !== y[k] : Math.fround(x[k]) !== Math.fround(y[k])))
    .map((field) => ({ field, a: x[field], b: y[field] }));
}

// --- Parameters --------------------------------------------------------------------------

export type Availability = { ok: true } | { ok: false; reason: string };
export type Bounds = {
  /** Inclusive limits in the parameter's base unit. */
  min: number;
  max: number;
  /** Why the limit is tighter than the engine range, when a cross-field constraint applies. */
  minReason?: string;
  maxReason?: string;
};
export type Effective = {
  /** The labelled value after tick quantization, in the parameter's base unit. */
  value: number;
  /** What the simulation runs when an engine cap applies; equal to `value` otherwise. */
  simulated: number;
  /** Tick, lane or batch detail. Empty for continuous values. */
  detail: string;
  /** Why the simulated value differs from the labelled one, or what else limits it. */
  notes: string[];
};
type Need = "shooter" | "intake" | "arm" | "equipment" | "legacy drive";
export type ParameterId =
  | "capacity"
  | "speed"
  | "accel"
  | "yaw_rate"
  | "grip"
  | "mass"
  | "shot_rate"
  | "lanes"
  | "intake_rate"
  | "pickup_batch"
  | "handoff"
  | "arm_time";
type Definition = {
  id: ParameterId;
  label: string;
  kind: Kind;
  /** What a plain count counts, for labels. */
  noun?: string;
  /** Engine fields this parameter owns. Writing it never touches another field. */
  fields: Field[];
  needs?: Need[];
  /** Limits in the base unit, given the robot's other fields. */
  range: (v: Values) => readonly [number, number];
  get: (v: Values) => number;
  set: (v: Values, x: number) => Partial<Values>;
  detail?: (v: Values) => string;
  /** Cross-field limits beyond the engine range. */
  limits?: (r: Robot, u: UnitSystem) => Partial<Bounds>;
  /** Engine caps on the labelled value. */
  caps?: (r: Robot, u: UnitSystem) => { simulated?: number; notes: string[] };
  /**
   * Why two robots that differ only in this parameter's fields would still run the same
   * simulation, or null when the difference reaches the engine.
   */
  inert?: (a: Robot, b: Robot, u: UnitSystem) => string | null;
};
export type Parameter = Definition & {
  /** Whether the robot can use this parameter, with the reason when it cannot. */
  available: (r: Robot) => Availability;
  bounds: (r: Robot, u?: UnitSystem) => Bounds;
  /** The robot's current value in the base unit. */
  read: (r: Robot) => number;
  /** A copy of the robot with this parameter set, quantized as the engine stores it. */
  write: (r: Robot, x: number) => Robot;
  /** The owned engine fields that `write` would change, as the engine stores them. */
  changes: (r: Robot, x: number) => Partial<Values>;
  /** The value this robot really runs. */
  effective: (r: Robot, u?: UnitSystem) => Effective;
  /** The value a robot would run after `write(r, x)`. */
  preview: (r: Robot, x: number, u?: UnitSystem) => Effective;
};
/** The battery and motor model works these settings out itself (`unpowered` in src/experiment/parameters.rs). */
export const powered = (r: Robot) => !!r.power && !r.power.off;
const poweredReason = (r: Robot) =>
  powered(r) ? `${r.id} drives on its battery and motors, so a change would not reach the simulation; switch that off first` : null;
const missing: Record<Need, (r: Robot) => string | null> = {
  shooter: (r) => (can.fire(r) ? null : `${r.id} has no shooter`),
  intake: (r) => (can.intake(r) ? null : `${r.id} has no intake`),
  arm: (r) => (can.arm(r) ? null : r.arm ? `${r.id}'s arm is switched off for both placing and climbing` : `${r.id} has no arm`),
  equipment: (r) => (r.equipment ? null : `${r.id} has no equipment block yet; apply it once in Robots`),
  "legacy drive": (r) =>
    poweredReason(r) ?? (r.drivetrain ? `${r.id} uses the force-limited drivetrain, which ignores profile acceleration` : null),
};
const ticks = (n: number) => `${n} ${n === 1 ? "tick" : "ticks"}`;
const seconds = (n: number) => `${fixed(n * TICK, 2)} s`;
const simple = (field: Field) => ({
  fields: [field],
  range: () => RANGE[field],
  get: (v: Values) => v[field],
  set: (_: Values, x: number): Partial<Values> => ({ [field]: x }),
});
const duration = (field: Field) => ({
  fields: [field],
  range: () => [RANGE[field][0] * TICK, RANGE[field][1] * TICK] as const,
  get: (v: Values) => v[field] * TICK,
  set: (_: Values, x: number): Partial<Values> => ({ [field]: toTicks(x) }),
  detail: (v: Values) => ticks(v[field]),
});
const definitions: Definition[] = [
  {
    id: "capacity",
    label: "Capacity",
    kind: "count",
    noun: "pieces",
    ...simple("capacity"),
    limits: (r) =>
      r.preload > RANGE.capacity[0]
        ? { min: r.preload, minReason: `${r.id} starts with ${r.preload} preloaded, and capacity cannot be below the preload` }
        : {},
  },
  {
    id: "speed",
    label: "Top speed",
    kind: "speed",
    ...simple("speed"),
    limits: (r, u) => {
      let fastest = -1;
      r.route.forEach((w, i) => {
        if (fastest < 0 || w.speed > r.route[fastest].speed) fastest = i;
      });
      return fastest >= 0 && r.route[fastest].speed > RANGE.speed[0]
        ? {
            min: r.route[fastest].speed,
            minReason: `waypoint ${fastest + 1} of ${r.id}'s route drives at ${show(r.route[fastest].speed, "speed", u)}, and top speed cannot be below a waypoint speed`,
          }
        : {};
    },
    caps: (r, u) => {
      const v = values(r).speed,
        scale = r.bot?.speed_scale ?? 1,
        notes: string[] = [];
      if (scale < 1) notes.push(`its bot policy drives at ${fixed(scale * 100, 1)}% of top speed, so bot-controlled driving peaks at ${show(v * scale, "speed", u)}`);
      if (r.route.length) notes.push("route legs use their own waypoint speeds, not top speed");
      return { simulated: v * scale, notes };
    },
  },
  {
    id: "accel",
    label: "Acceleration",
    kind: "accel",
    needs: ["legacy drive"],
    ...simple("accel"),
    caps: (r, u) => {
      const v = values(r),
        traction = v.grip * G;
      return v.accel > traction
        ? { simulated: traction, notes: [`traction (${fixed(v.grip, 2)} × ${G} m/s²) limits it to ${show(traction, "accel", u)}`] }
        : { notes: [] };
    },
  },
  {
    id: "yaw_rate",
    label: "Turn rate",
    kind: "turn",
    ...simple("yaw_rate"),
    caps: (r, u) => {
      if (powered(r)) return { notes: ["the drive motors set how fast it reaches this"] };
      const limit = usefulYawRate(r.drivetrain?.yaw_accel ?? LEGACY_YAW_ACCEL);
      return values(r).yaw_rate > limit
        ? { notes: [`yaw acceleration keeps a half turn from rest from reaching more than ${show(limit, "turn", u)}`] }
        : { notes: [] };
    },
  },
  {
    id: "grip",
    label: "Traction",
    kind: "ratio",
    ...simple("grip"),
    // The legacy drivetrain reads traction in one place: the acceleration cap of grip × 9.81.
    caps: (r, u) => {
      if (r.drivetrain || powered(r)) return { notes: [] };
      const v = values(r),
        cap = v.grip * G;
      return {
        notes: [
          v.accel > cap
            ? `traction only acts through the acceleration cap of traction × ${G} m/s², which holds this robot's ${show(v.accel, "accel", u)} to ${show(cap, "accel", u)}`
            : `traction only acts through the acceleration cap of traction × ${G} m/s² (${show(cap, "accel", u)} here), and this robot's acceleration of ${show(v.accel, "accel", u)} is already below it`,
        ],
      };
    },
    inert: (a, b, u) => {
      if (a.drivetrain || b.drivetrain || powered(a) || powered(b)) return null;
      const [x, y] = [values(a), values(b)],
        limit = (v: Values) => Math.fround(Math.min(v.accel, v.grip * G));
      return limit(x) === limit(y)
        ? `traction only acts through the acceleration cap of traction × ${G} m/s², and both caps are above this robot's acceleration of ${show(x.accel, "accel", u)}`
        : null;
    },
  },
  {
    id: "mass",
    label: "Weight",
    kind: "mass",
    ...simple("mass"),
    // The legacy drivetrain applies its acceleration cap as a mass-scaled impulse (src/physics.rs).
    caps: (r) => ({
      notes: r.drivetrain || powered(r) ? [] : ["on the legacy drivetrain weight does not change unobstructed acceleration or top speed; it matters in contact, such as pushing and collisions"],
    }),
  },
  {
    id: "shot_rate",
    label: "Shot rate",
    kind: "rate",
    needs: ["shooter"],
    fields: ["fire_ticks"],
    range: (v) => [shotRate(RANGE.fire_ticks[1], v.lanes), shotRate(RANGE.fire_ticks[0], v.lanes)],
    get: (v) => shotRate(v.fire_ticks, v.lanes),
    set: (v, x) => ({ fire_ticks: shotTicks(x, v.lanes) }),
    detail: (v) => (v.lanes > 1 ? `${ticks(v.fire_ticks)} per cycle across ${v.lanes} lanes` : `one shot every ${ticks(v.fire_ticks)}`),
    caps: (r) => ({
      notes: r.route.some((w) => w.action === "Fire") ? ["a Fire waypoint releases once on arrival, so shot rate only changes bot-controlled shooting"] : [],
    }),
  },
  {
    id: "lanes",
    label: "Shooter lanes",
    kind: "count",
    noun: "lanes",
    needs: ["shooter"],
    fields: ["lanes", "fire_ticks"],
    range: () => RANGE.lanes,
    get: (v) => v.lanes,
    // Keeps total pieces per second when widening: each lane fires less often.
    set: (v, x) => {
      const lanes = clamp(Math.round(x), RANGE.lanes);
      return { lanes, fire_ticks: clamp(Math.round((v.fire_ticks * lanes) / v.lanes), RANGE.fire_ticks) };
    },
    detail: (v) => `${fixed(shotRate(v.fire_ticks, v.lanes), 2)} pieces/s in total, ${ticks(v.fire_ticks)} per cycle`,
  },
  {
    id: "intake_rate",
    label: "Intake rate",
    kind: "rate",
    needs: ["intake"],
    fields: ["pickup_batch", "pickup_ticks"],
    range: () => [intakeRate(RANGE.pickup_ticks[1], RANGE.pickup_batch[0]), intakeRate(RANGE.pickup_ticks[0], RANGE.pickup_batch[1])],
    get: (v) => intakeRate(v.pickup_ticks, v.pickup_batch),
    set: (_, x) => intakeTiming(x),
    detail: (v) => `${v.pickup_batch} at a time every ${ticks(v.pickup_ticks)} (${seconds(v.pickup_ticks)})`,
    caps: (r) => {
      const v = values(r);
      return {
        notes:
          v.pickup_batch > 1
            ? [`the intake waits the whole interval after any pickup, so pieces met one at a time come in at ${fixed(intakeRate(v.pickup_ticks, 1), 2)} pieces/s`]
            : [],
      };
    },
  },
  {
    id: "pickup_batch",
    label: "Intake batch",
    kind: "count",
    noun: "pieces",
    needs: ["intake"],
    ...simple("pickup_batch"),
    detail: (v) => `${fixed(intakeRate(v.pickup_ticks, v.pickup_batch), 2)} pieces/s at most, every ${ticks(v.pickup_ticks)}`,
  },
  { id: "handoff", label: "Handoff time", kind: "seconds", needs: ["intake", "equipment"], ...duration("transfer_ticks") },
  { id: "arm_time", label: "Arm travel time", kind: "seconds", needs: ["arm"], ...duration("arm_ticks") },
];

function define(d: Definition): Parameter {
  const available = (r: Robot): Availability => {
    for (const need of d.needs ?? []) {
      const reason = missing[need](r);
      if (reason) return { ok: false, reason };
    }
    return { ok: true };
  };
  const write = (r: Robot, x: number) => withValues(r, d.set(values(r), x));
  const effective = (r: Robot, u: UnitSystem = "metric"): Effective => {
    const v = values(r),
      value = d.get(v),
      caps = d.caps?.(r, u);
    return { value, simulated: caps?.simulated ?? value, detail: d.detail?.(v) ?? "", notes: caps?.notes ?? [] };
  };
  return {
    ...d,
    available,
    bounds: (r, u = "metric") => {
      const [min, max] = d.range(values(r)),
        tighter = d.limits?.(r, u) ?? {};
      return {
        min: Math.max(min, tighter.min ?? min),
        max: Math.min(max, tighter.max ?? max),
        ...(tighter.min !== undefined && tighter.min > min ? { minReason: tighter.minReason } : {}),
        ...(tighter.max !== undefined && tighter.max < max ? { maxReason: tighter.maxReason } : {}),
      };
    },
    read: (r) => d.get(values(r)),
    write,
    changes: (r, x) => {
      const next = values(write(r, x));
      return Object.fromEntries(changedFields(r, write(r, x)).filter((c) => d.fields.includes(c.field)).map((c) => [c.field, next[c.field]]));
    },
    effective,
    preview: (r, x, u) => effective(write(r, x), u),
  };
}
export const parameters: Parameter[] = definitions.map(define);
/**
 * Shooter lanes as the experiment engine varies them: the volley interval is held, so the total
 * shot rate scales with the lane count (src/experiment/parameters.rs `lanes`). The builder's
 * `lanes` keeps the total rate instead; a comparison uses this one so its preview is what the
 * engine runs.
 */
export const engineLanes: Parameter = define({
  ...definitions.find((d) => d.id === "lanes")!,
  fields: ["lanes"],
  set: (_, x) => ({ lanes: clamp(Math.round(x), RANGE.lanes) }),
});
export const parameter = (id: ParameterId | (string & {})) => parameters.find((p) => p.id === id);
/** Shorthand for the builder: read and write a parameter on any object with the engine field names. */
export const on = <S extends Values>(id: ParameterId) => {
  const p = parameter(id)!;
  return { get: (s: S) => p.get(s), set: (s: S, x: number): S => ({ ...s, ...quantize(p.set(s, x)) }) };
};

// --- Text --------------------------------------------------------------------------------

/** A value in display units with its unit. `digits` overrides the usual three significant figures. */
export function text(p: { kind: Kind; noun?: string }, base: number, u: UnitSystem, digits?: number) {
  const k = unit(p.kind, u).k;
  return labelled(digits === undefined ? num(base * k) : fixed(base * k, digits), p, u);
}
/** A value the engine runs with its tick, lane or batch detail: "25 pieces/s (12 ticks per cycle across 3 lanes)". */
export const phrase = (p: { kind: Kind; noun?: string }, e: Effective, u: UnitSystem, shown = text(p, e.value, u)) =>
  shown + (e.detail ? ` (${e.detail})` : "");
/** Two values printed with just enough digits to tell them apart when they differ. */
export function distinct(p: { kind: Kind; noun?: string }, a: number, b: number, u: UnitSystem): [string, string] {
  const k = unit(p.kind, u).k;
  if (a === b) return [text(p, a, u), text(p, b, u)];
  for (let d = Math.max(places(a * k), places(b * k)); d <= 9; d++) {
    const pair: [string, string] = [text(p, a, u, d), text(p, b, u, d)];
    if (pair[0] !== pair[1]) return pair;
  }
  return [text(p, a, u, 12), text(p, b, u, 12)];
}
/** Limits in display units, rounded inward so a limit typed as shown is always accepted. */
export function displayBounds(p: Pick<Parameter, "bounds" | "kind" | "noun">, r: Robot, u: UnitSystem) {
  const b = p.bounds(r, u),
    // Counts are whole; everything else is shown to two decimals.
    scale = p.kind === "count" ? 1 : unit(p.kind, u).k * 100,
    per = p.kind === "count" ? 1 : 100;
  // "+ 0" turns the -0 that Math.ceil gives just below zero into 0.
  return { ...b, min: Math.ceil(b.min * scale - 1e-9) / per + 0, max: Math.floor(b.max * scale + 1e-9) / per, unit: unitLabel(p, u) };
}

export type Plan =
  | {
      ok: true;
      /** The entered value in the base unit. */
      value: number;
      /** The robot B would be. */
      robot: Robot;
      /** Engine fields that change, as stored. This is what the backend applies. */
      changes: Partial<Values>;
      effective: Effective;
    }
  | { ok: false; reason: string };
/**
 * Checks one entered value (in display units) for a comparison against the robot as it is.
 * Refuses a parameter the robot cannot use, a value outside the validated range or a
 * cross-field limit, and a value that would run the same simulation as the current one.
 */
export function plan(p: Parameter, r: Robot, entered: number, u: UnitSystem): Plan {
  const usable = p.available(r);
  if (!usable.ok) return { ok: false, reason: usable.reason + "." };
  if (!Number.isFinite(entered)) return { ok: false, reason: "Enter a number." };
  if (p.kind === "count" && !Number.isInteger(entered)) return { ok: false, reason: `${p.label} is a whole number.` };
  const k = unit(p.kind, u).k,
    value = entered / k,
    shown = displayBounds(p, r, u),
    b = p.bounds(r, u);
  const amount = (x: number) => labelled(fixed(x, 2), p, u),
    why = (cause?: string) => (cause ? ": " + cause : "");
  // A cross-field limit can leave nothing to choose from, for example a waypoint at the engine's top speed.
  if (shown.min > shown.max) return { ok: false, reason: `No other value is allowed${why(b.minReason ?? b.maxReason)}.` };
  // The limits are checked in display units as shown, then the value is held to the exact range.
  if (entered < shown.min) return { ok: false, reason: `The minimum is ${amount(shown.min)}${why(b.minReason)}.` };
  if (entered > shown.max) return { ok: false, reason: `The maximum is ${amount(shown.max)}${why(b.maxReason)}.` };
  const held = clamp(value, [b.min, b.max]),
    robot = p.write(r, held),
    changes = p.changes(r, held),
    now = p.effective(r, u),
    next = p.effective(robot, u);
  if (!Object.keys(changes).length)
    return {
      ok: false,
      reason:
        `${text(p, held, u)} is stored as ${text(p, next.value, u)}${next.detail ? " (" + next.detail + ")" : ""}, which is what A already uses. Enter a value that changes it.`,
    };
  if (!p.fields.some((f) => whole.includes(f)) && text(p, now.value, u) === text(p, next.value, u))
    return { ok: false, reason: `B would equal A at the shown precision (${text(p, now.value, u)}). Enter a value that differs.` };
  if (now.simulated === next.simulated && next.simulated !== next.value)
    return { ok: false, reason: `A and B would run the same: ${next.notes[0] ?? "an engine cap applies to both"}.` };
  const same = p.inert?.(r, robot, u);
  if (same) return { ok: false, reason: `A and B would run the same: ${same}.` };
  return { ok: true, value: held, robot, changes, effective: next };
}

/** Keys of version 1 comparison records made before parameters had ids. */
const legacyKeys: Record<string, ParameterId> = {
  capacity: "capacity",
  speed: "speed",
  accel: "accel",
  fire_ticks: "shot_rate",
  pickup_ticks: "intake_rate",
};
export type Described = {
  parameter: Parameter | null;
  label: string;
  /** A and B values with units, always distinguishable when the configurations differ. */
  a: string;
  b: string;
  detailA: string;
  detailB: string;
  notesA: string[];
  notesB: string[];
  /** Every engine field that differs between the two stored robots. */
  fields: { field: Field; a: number; b: number }[];
  /** Set when the record predates total shot rates and was entered per lane. */
  legacy: string | null;
};
/**
 * Describes a comparison from the two robots that were actually simulated, never from form
 * state. `hint` carries the saved record's parameter id (new records) or profile key (older ones).
 */
export function describe(a: Robot, b: Robot, u: UnitSystem, hint: { parameter?: string; key?: string } = {}): Described {
  const fields = changedFields(a, b),
    p =
      (hint.parameter !== undefined && parameter(hint.parameter)) ||
      (hint.key !== undefined && legacyKeys[hint.key] && parameter(legacyKeys[hint.key])) ||
      parameters.find((x) => fields.length > 0 && fields.every((f) => x.fields.includes(f.field))) ||
      null;
  const list = (side: "a" | "b") => fields.map((f) => `${f.field} ${f[side]}`).join(", ") || "no change";
  if (!p)
    return { parameter: null, label: hint.parameter ?? hint.key ?? "Setting", a: list("a"), b: list("b"), detailA: "", detailB: "", notesA: [], notesB: [], fields, legacy: null };
  const x = p.effective(a, u),
    y = p.effective(b, u),
    [ta, tb] = distinct(p, x.value, y.value, u),
    lanes = values(a).lanes;
  const perLane = (r: Robot) => text(p, shotRate(values(r).fire_ticks, 1), u);
  return {
    parameter: p,
    label: p.label,
    a: ta,
    b: tb,
    detailA: x.detail,
    detailB: y.detail,
    notesA: x.notes,
    notesB: y.notes,
    fields,
    legacy:
      hint.parameter === undefined && hint.key === "fire_ticks" && lanes > 1
        ? `Legacy record: shot rate was entered per lane when this comparison was made (it showed ${perLane(a)} → ${perLane(b)}). The rates here are the true totals across ${lanes} lanes, computed from the stored configurations.`
        : null,
  };
}

// --- Fidelity parameters -----------------------------------------------------------------
//
// The opt-in fields of docs/FIDELITY_SPEC.md sections 2.1 to 2.3. They live in optional blocks
// of the robot (drivetrain, reliability, driver, bot, equipment), so they are a second list with
// the same methods as `parameters`. The first list keeps the exact shape its tests and the
// current comparison backend rely on (flat engine fields); these report what they change as
// JSON pointers into the robot, the form the experiment engine uses for the same ids.

/** Ranges the Rust validators enforce, in stored units (SI, ticks, fractions), by robot block. */
export const FIDELITY_RANGE = {
  // Drivetrain::valid (src/model.rs)
  drivetrain: {
    max_force: [10, 5000],
    free_speed: [0.1, 20],
    reference_mass: [1, 200],
    brake_decel: [0.1, 30],
    yaw_accel: [0.5, 100],
    response_ticks: [0, 50],
    yaw_response_ticks: [0, 50],
  },
  // Reliability::valid (src/model.rs)
  reliability: {
    intake_success: [0, 1],
    intake_retry_ticks: [0, 600],
    transfer_delay: [0, 600],
    jam_chance: [0, 0.5],
    jam_ticks: [1, 1000],
    shot_speed_sd: [0, 0.2],
    shot_yaw_sd: [0, 0.2],
    place_success: [0, 1],
    arm_delay: [0, 600],
    climb_success: [0, 1],
    recovery_ticks: [0, 1000],
  },
  // DriverProfile::valid (src/model.rs)
  driver: {
    reaction_jitter: [0, 50],
    throttle_variation: [0, 0.5],
    aim_error: [0, 0.2],
    align_delay: [0, 300],
    execution: [0.05, 1],
    reconsider_ticks: [0, 1000],
    abandon_ticks: [50, 3000],
    recovery_ticks: [0, 600],
    congestion_awareness: [0, 1],
    risk: [0, 1],
  },
  // Season::validate, E_BOT (src/model.rs)
  bot: { speed_scale: [0.1, 1], reaction_ticks: [1, 50], steering_noise: [0, 0.25] },
  // Season::validate, E_EQUIPMENT (src/model.rs)
  equipment: { spinup_ticks: [0, 600] },
} as const satisfies Record<string, Record<string, readonly [number, number]>>;
/** Fields stored as whole ticks (u32 in src/model.rs). */
export const FIDELITY_TICKS: Record<string, readonly string[]> = {
  drivetrain: ["response_ticks", "yaw_response_ticks"],
  reliability: ["intake_retry_ticks", "recovery_ticks"],
  driver: ["reaction_jitter", "reconsider_ticks", "abandon_ticks", "recovery_ticks"],
  bot: ["reaction_ticks"],
  equipment: ["spinup_ticks"],
};
/** Jam duration written with a first jam chance on a robot that has none: 1 s. A stated default, not a measurement. */
export const DEFAULT_JAM_TICKS = 100;

/** Traction cap of the force-limited model, m/s²: grip × season surface grip × 9.81 (docs/FIDELITY_SPEC.md 2.1). */
export const tractionCap = (grip: number, surface = 1) => grip * surface * G;
/** A fitted curve at speed v: linear between points, held at the ends. */
export function curveAt(points: readonly (readonly [number, number])[], v: number) {
  if (v <= points[0][0]) return points[0][1];
  for (let i = 1; i < points.length; i++)
    if (v <= points[i][0]) {
      const [v0, a0] = points[i - 1],
        [v1, a1] = points[i];
      return a0 + ((a1 - a0) * (v - v0)) / (v1 - v0);
    }
  return points[points.length - 1][1];
}
/** Acceleration the force-limited model has available at planar speed v, before the traction cap. */
export function driveAccel(d: Drivetrain, mass: number, v: number) {
  if (d.accel_curve && d.reference_mass !== undefined) return (curveAt(d.accel_curve, v) * d.reference_mass) / mass;
  return (d.free_speed === undefined ? d.max_force : d.max_force * Math.max(0, 1 - v / d.free_speed)) / mass;
}
/** Standstill acceleration of the force-limited model: min(F ÷ m, traction). */
export const standstillAccel = (d: Drivetrain, mass: number, grip: number, surface = 1) =>
  Math.min(driveAccel(d, mass, 0), tractionCap(grip, surface));
/**
 * Seconds from rest to `speed` on a flat open floor under the force-limited model, by summing
 * dv ÷ a(v) in small steps. Infinity when the available force runs out at or before that speed.
 */
export function timeToSpeed(d: Drivetrain, mass: number, grip: number, speed: number, surface = 1) {
  const cap = tractionCap(grip, surface),
    steps = 2000,
    dv = speed / steps;
  if (!(driveAccel(d, mass, speed) > 1e-6)) return Infinity;
  let t = 0;
  for (let i = 0; i < steps; i++) t += dv / Math.min(driveAccel(d, mass, (i + 0.5) * dv), cap);
  return t;
}

type Block = keyof typeof FIDELITY_RANGE;
export type FidelityId =
  | "max_force"
  | "brake_decel"
  | "yaw_accel"
  | "response_delay"
  | "spinup"
  | "intake_success"
  | "intake_retry"
  | "jam_chance"
  | "shot_speed_sd"
  | "shot_yaw_sd"
  | "place_success"
  | "climb_success"
  | "recovery_time"
  | "reaction_time"
  | "speed_scale"
  | "steering_noise"
  | "aim_error"
  | "execution"
  | "reconsider_time"
  | "congestion_awareness"
  | "risk"
  | "throttle_variation"
  | "reaction_jitter";
/** Where a fidelity-style parameter is stored: an opt-in block, or the profile (launch speed). */
type Home = Block | "profile";
type FidelityDefinition = {
  id: FidelityId | "launch_speed";
  label: string;
  kind: Kind;
  block: Home;
  key: string;
  /** The unit the core records the value in (src/experiment/parameters.rs `UnitKind::unit`). */
  unit: string;
  /** Validated range for a field outside FIDELITY_RANGE. */
  range?: readonly [number, number];
  /**
   * What the engine runs when the field is absent and the contract states no value for it, with
   * the reason. Only `risk` has one: the legacy thresholds equal risk 0.5.
   */
  engine?: { value: number; note: string };
  /**
   * What the engine runs when the field is absent, in the base unit. Null where the contract
   * states no value for an absent field; such a parameter reads NaN until the field is set.
   */
  absent: ((r: Robot) => number) | number | null;
  /** Why this robot cannot use the parameter, or null. */
  needs: (r: Robot) => string | null;
  notes?: (r: Robot, u: UnitSystem) => string[];
};
/** One change to a robot: a JSON pointer and the stored value. */
export type FidelityChanges = Record<string, number | Variation>;
export type FidelityParameter = Omit<FidelityDefinition, "absent" | "needs" | "notes" | "engine" | "range" | "block" | "id"> & {
  id: FidelityId;
  block: Block;
  /** JSON pointers into the robot this parameter can write. */
  owns: string[];
  /** True when the value is stored as whole ticks, so only multiples of 0.01 s are exact. */
  whole: boolean;
  available: (r: Robot) => Availability;
  bounds: (r: Robot, u?: UnitSystem) => Bounds;
  /** The stored value in the base unit, or undefined when the field is absent. */
  stored: (r: Robot) => number | undefined;
  /** The value the engine runs in the base unit: the stored value, else what an absent field means. */
  read: (r: Robot) => number;
  /**
   * What the engine runs, never NaN for an available parameter: `read`, or for a field the
   * contract leaves undefined when absent, the engine's own default (risk: 0.5). This is what a
   * comparison's A side runs and what the core reports as the baseline.
   */
  baseline: (r: Robot) => number;
  /** What else a change on this robot changes, when something does. */
  caveat: (r: Robot) => string | null;
  /** A copy of the robot with the field set, creating its optional block when needed. */
  write: (r: Robot, x: number) => Robot;
  changes: (r: Robot, x: number) => FidelityChanges;
  effective: (r: Robot, u?: UnitSystem) => Effective;
  preview: (r: Robot, x: number, u?: UnitSystem) => Effective;
};
const block = (r: Robot, b: Home) => r[b] as Record<string, unknown> | null | undefined;
const failures = (x: Reliability | undefined) =>
  !!x && ((x.intake_success ?? 1) < 1 || (x.jam_chance ?? 0) > 0 || (x.place_success ?? 1) < 1 || (x.climb_success ?? 1) < 1);
const need = {
  none: () => null,
  /** The force model's own numbers, which a battery and motors replace. */
  force: (r: Robot) => poweredReason(r) ?? need.drivetrain(r),
  drivetrain: (r: Robot): string | null =>
    r.drivetrain ? null : `${r.id} uses the simple acceleration cap and has no force-limited drivetrain; switch its response model in Robots first`,
  intake: missing.intake,
  shooter: missing.shooter,
  spinup: (r: Robot) =>
    missing.shooter(r) ?? (powered(r) && r.power!.shooter ? `${r.id}'s shooter spins up on its motors, so a change would not reach the simulation` : null),
  bot: (r: Robot) => (r.bot ? null : `${r.id} has no bot policy, and driver settings only act on a bot-controlled robot`),
  place: (r: Robot) => (r.arm && (r.equipment?.place ?? true) ? null : `${r.id} has no placement arm`),
  climb: (r: Robot) => (r.arm && (r.equipment?.climb ?? true) ? null : `${r.id} has no climber`),
};
const first = (...tests: ((r: Robot) => string | null)[]) => (r: Robot) => {
  for (const t of tests) {
    const reason = t(r);
    if (reason) return reason;
  }
  return null;
};
/** The driver fields that change behaviour: every field but `label` (src/sim/driver.rs `behavioural`). */
const DRIVER_KEYS = ["reaction_jitter", "throttle_variation", "aim_error", "align_delay", "execution", "reconsider_ticks", "abandon_ticks", "recovery_ticks", "congestion_awareness", "risk"];
/** The robots as they play: each bot's own driver fields over the season's `bot_driver`
 * (Season::resolved in src/model.rs). Settings read and change this profile, so changing one
 * driver field keeps the rest of the season's. */
export function playedRobots(s: Pick<Season, "robots" | "bot_driver">): Robot[] {
  const base = s.bot_driver;
  return base ? s.robots.map((r) => (r.bot ? { ...r, driver: { ...base, ...r.driver } } : r)) : s.robots;
}
/** A driver profile with a field that changes behaviour (src/sim/driver.rs `behavioural`). */
export const behavioural = (r: Robot) => DRIVER_KEYS.some((k) => (r.driver as Record<string, unknown> | null | undefined)?.[k] != null);
/** The note both implementations give when a driver field would also switch the profiled behaviour on. */
export const profileCaveat = (r: Robot) =>
  r.bot && !behavioural(r)
    ? `${r.id} has no driver profile yet, so B also switches on the profiled bot behaviour (objective choice, abandoning and traffic handling) as well as this setting. Apply a driver preset to both arms first to compare this setting alone`
    : null;
const reliability = (id: FidelityId, label: string, kind: Kind, unit: string, key: keyof Reliability, absent: number, needs: (r: Robot) => string | null) =>
  ({ id, label, kind, unit, block: "reliability", key, absent, needs }) satisfies FidelityDefinition;
const driver = (id: FidelityId, label: string, kind: Kind, unit: string, key: string, absent: number | null) =>
  ({ id, label, kind, unit, block: "driver", key, absent, needs: need.bot }) satisfies FidelityDefinition;
const fidelityDefinitions: FidelityDefinition[] = [
  {
    id: "max_force",
    label: "Peak drive force",
    kind: "force",
    unit: "N",
    block: "drivetrain",
    key: "max_force",
    absent: null,
    needs: first(need.force, (r) => (r.drivetrain?.accel_curve ? `${r.id}'s fitted acceleration curve replaces peak force` : null)),
    notes: (r, u) => {
      const d = r.drivetrain!,
        v = values(r),
        free = d.max_force / v.mass,
        cap = tractionCap(v.grip);
      return [
        free > cap
          ? `standstill acceleration is ${show(cap, "accel", u)}: traction (${fixed(v.grip, 2)} × ${G} m/s², before the season's surface grip) limits the ${show(free, "accel", u)} the force could give`
          : `standstill acceleration is force ÷ weight, ${show(free, "accel", u)}`,
      ];
    },
  },
  {
    id: "brake_decel",
    label: "Braking deceleration",
    kind: "accel",
    unit: "m/s^2",
    block: "drivetrain",
    key: "brake_decel",
    // Absent: the drive acceleration available at standstill.
    absent: (r) => driveAccel(r.drivetrain!, values(r).mass, 0),
    needs: need.force,
    notes: (r, u) => {
      const cap = tractionCap(values(r).grip);
      return [`braking is also held to traction, ${show(cap, "accel", u)} before the season's surface grip`];
    },
  },
  { id: "yaw_accel", label: "Yaw acceleration", kind: "spin", unit: "rad/s^2", block: "drivetrain", key: "yaw_accel", absent: LEGACY_YAW_ACCEL, needs: need.force },
  { id: "response_delay", label: "Drive response delay", kind: "seconds", unit: "s", block: "drivetrain", key: "response_ticks", absent: 0, needs: need.drivetrain },
  {
    id: "spinup",
    label: "Shooter spin-up time",
    kind: "seconds",
    unit: "s",
    block: "equipment",
    key: "spinup_ticks",
    absent: 0,
    needs: first(need.spinup, missing.equipment),
  },
  reliability("intake_success", "Intake success", "percent", "probability", "intake_success", 1, need.intake),
  reliability(
    "intake_retry",
    "Intake retry delay",
    "seconds",
    "s",
    "intake_retry_ticks",
    0,
    first(need.intake, (r) => ((r.reliability?.intake_success ?? 1) < 1 ? null : `${r.id}'s pickups never miss, so a retry delay would change nothing; set intake success below 100% first`)),
  ),
  reliability("jam_chance", "Feed jam chance", "percent", "probability", "jam_chance", 0, need.shooter),
  reliability("shot_speed_sd", "Exit speed scatter", "percent", "fraction", "shot_speed_sd", 0, need.shooter),
  reliability("shot_yaw_sd", "Shot direction scatter", "angle", "rad", "shot_yaw_sd", 0, need.shooter),
  reliability("place_success", "Placement success", "percent", "probability", "place_success", 1, need.place),
  reliability("climb_success", "Climb success", "percent", "probability", "climb_success", 1, need.climb),
  reliability("recovery_time", "Recovery time", "seconds", "s", "recovery_ticks", 0, (r) =>
    failures(r.reliability) ? null : `nothing on ${r.id} can fail yet, so a recovery time would change nothing; set a success or jam chance first`,
  ),
  { id: "reaction_time", label: "Bot reaction time", kind: "seconds", unit: "s", block: "bot", key: "reaction_ticks", absent: null, needs: need.bot },
  { id: "speed_scale", label: "Bot speed scale", kind: "percent", unit: "fraction", block: "bot", key: "speed_scale", absent: null, needs: need.bot },
  { id: "steering_noise", label: "Bot steering noise", kind: "ratio", unit: "1", block: "bot", key: "steering_noise", absent: null, needs: need.bot },
  driver("aim_error", "Driver aim error", "angle", "rad", "aim_error", 0),
  driver("execution", "Driver execution", "percent", "probability", "execution", 1),
  driver("reconsider_time", "Driver commitment time", "seconds", "s", "reconsider_ticks", 0),
  driver("congestion_awareness", "Driver congestion awareness", "ratio", "1", "congestion_awareness", 0),
  // The contract gives no value for an absent risk, so `read` is NaN. The engine then uses its
  // legacy trigger thresholds, which are exactly the tolerances of risk 0.5 (src/sim/driver.rs
  // `tolerance`), so the baseline a comparison runs is 0.5.
  {
    ...driver("risk", "Driver risk", "ratio", "1", "risk", null),
    engine: { value: 0.5, note: "not set on this robot: the engine then uses its legacy trigger thresholds, which are exactly those of risk 0.5" },
  },
  driver("throttle_variation", "Driver throttle variation", "percent", "fraction", "throttle_variation", 0),
  driver("reaction_jitter", "Driver reaction jitter", "seconds", "s", "reaction_jitter", 0),
];
/** A parameter shaped like the fidelity ones but stored in the profile (launch speed). */
export type ProfileParameter = Omit<FidelityParameter, "block" | "id"> & { id: "launch_speed"; block: "profile" };
type AnyFidelity = Omit<FidelityParameter, "block" | "id"> & { id: FidelityId | "launch_speed"; block: Home };
function defineFidelity(d: FidelityDefinition): AnyFidelity {
  const whole = (FIDELITY_TICKS[d.block] ?? []).includes(d.key),
    [lo, hi] = d.range ?? (FIDELITY_RANGE[d.block as Block] as Record<string, readonly [number, number]>)[d.key],
    k = whole ? TICK : 1,
    pointer = `/${d.block}/${d.key}`;
  const raw = (r: Robot) => block(r, d.block)?.[d.key] as number | undefined;
  const stored = (r: Robot) => (raw(r) === undefined ? undefined : raw(r)! * k);
  const read = (r: Robot) => stored(r) ?? (typeof d.absent === "function" ? d.absent(r) : (d.absent ?? NaN));
  const baseline = (r: Robot) => (raw(r) === undefined && d.absent === null && d.engine ? d.engine.value : read(r));
  // Durations round as the core rounds them: round(seconds × 100).
  const hold = (x: number) => clamp(whole ? toTicks(x) : x, [lo, hi]);
  const write = (r: Robot, x: number): Robot => {
    // Reliability and driver blocks are created on first use. A drivetrain, bot policy or
    // equipment block cannot be invented from one number, so without one the robot is unchanged.
    if (!block(r, d.block) && d.block !== "reliability" && d.block !== "driver") return r;
    // A driver profile on a robot without a bot policy is rejected by the engine (E_DRIVER).
    if (d.block === "driver" && !r.bot) return r;
    const next: Record<string, unknown> = { ...block(r, d.block), [d.key]: hold(x) };
    // The engine rejects a jam chance above zero without a duration (Reliability::valid).
    if (d.id === "jam_chance" && hold(x) > 0 && next.jam_ticks === undefined) next.jam_ticks = { Fixed: { value: DEFAULT_JAM_TICKS } };
    return { ...r, [d.block]: next };
  };
  const effective = (r: Robot, u: UnitSystem = "metric"): Effective => {
    const value = baseline(r),
      notes = !d.needs(r) && d.notes ? d.notes(r, u) : [];
    if (raw(r) === undefined && d.absent !== null) notes.unshift("not set on this robot, which the engine runs as this value");
    else if (raw(r) === undefined && d.engine) notes.unshift(d.engine.note);
    return { value, simulated: value, detail: whole && raw(r) !== undefined ? ticks(raw(r)!) : "", notes };
  };
  return {
    id: d.id,
    label: d.label,
    kind: d.kind,
    unit: d.unit,
    block: d.block,
    key: d.key,
    owns: d.id === "jam_chance" ? [pointer, "/reliability/jam_ticks"] : [pointer],
    whole,
    available: (r) => {
      const reason = d.needs(r);
      return reason ? { ok: false, reason } : { ok: true };
    },
    bounds: () => ({ min: lo * k, max: hi * k }),
    stored,
    read,
    baseline,
    caveat: (r) => (d.block === "driver" ? profileCaveat(r) : null),
    write,
    changes: (r, x) => {
      const next = write(r, x),
        out: FidelityChanges = {};
      if (raw(next) !== raw(r)) out[pointer] = raw(next)!;
      if (d.id === "jam_chance" && next.reliability?.jam_ticks && !r.reliability?.jam_ticks) out["/reliability/jam_ticks"] = next.reliability.jam_ticks;
      return out;
    },
    effective,
    preview: (r, x, u) => effective(write(r, x), u),
  };
}
export const fidelityParameters = fidelityDefinitions.map(defineFidelity) as FidelityParameter[];
export const fidelityParameter = (id: FidelityId | (string & {})) => fidelityParameters.find((p) => p.id === id);
/**
 * Launch speed: the full exit speed of a shot, `profile.launch`, 0.1 to 30 m/s
 * (Season::validate). The builder edits it in its own form; the experiment engine and the
 * workspace vary it as `launch_speed`. Kept out of `fidelityParameters`, whose list is the
 * opt-in fields only.
 */
export const launchSpeed = defineFidelity({
  id: "launch_speed",
  label: "Launch speed",
  kind: "speed",
  unit: "m/s",
  block: "profile",
  key: "launch",
  range: [0.1, 30],
  absent: null,
  needs: missing.shooter,
  notes: () => ["aimed shots may leave slower than the full launch speed"],
}) as ProfileParameter;
/** Every comparable setting: the engine fields first, then the opt-in fidelity fields. */
export const settings: (Parameter | FidelityParameter)[] = [...parameters, ...fidelityParameters];

export type FidelityPlan =
  | { ok: true; value: number; robot: Robot; changes: FidelityChanges; effective: Effective }
  | { ok: false; reason: string };
/**
 * Checks one entered value (in display units) for a fidelity parameter against the robot as it
 * is. Refuses a parameter the robot cannot use, a value outside the validated range and a value
 * the engine would run exactly as it runs the robot now.
 */
export function planFidelity(p: FidelityParameter | ProfileParameter, r: Robot, entered: number, u: UnitSystem): FidelityPlan {
  const usable = p.available(r);
  if (!usable.ok) return { ok: false, reason: usable.reason + "." };
  if (!Number.isFinite(entered)) return { ok: false, reason: "Enter a number." };
  const shown = displayBounds(p, r, u),
    b = p.bounds(r, u),
    amount = (x: number) => labelled(fixed(x, 2), p, u);
  if (entered < shown.min) return { ok: false, reason: `The minimum is ${amount(shown.min)}.` };
  if (entered > shown.max) return { ok: false, reason: `The maximum is ${amount(shown.max)}.` };
  const held = clamp(entered / unit(p.kind, u).k, [b.min, b.max]),
    robot = p.write(r, held),
    next = p.effective(robot, u);
  if (p.baseline(robot) === p.baseline(r))
    return {
      ok: false,
      reason: `${text(p, held, u)} is stored as ${text(p, next.value, u)}${next.detail ? " (" + next.detail + ")" : ""}, which is what A already runs. Enter a value that changes it.`,
    };
  return { ok: true, value: held, robot, changes: p.changes(r, held), effective: next };
}
