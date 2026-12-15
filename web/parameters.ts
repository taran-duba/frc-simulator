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
import type { Robot } from "./types";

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
const missing: Record<Need, (r: Robot) => string | null> = {
  shooter: (r) => (can.fire(r) ? null : `${r.id} has no shooter`),
  intake: (r) => (can.intake(r) ? null : `${r.id} has no intake`),
  arm: (r) => (can.arm(r) ? null : r.arm ? `${r.id}'s arm is switched off for both placing and climbing` : `${r.id} has no arm`),
  equipment: (r) => (r.equipment ? null : `${r.id} has no equipment block yet; apply it once in Robots`),
  "legacy drive": (r) =>
    r.drivetrain ? `${r.id} uses the force-limited drivetrain, which ignores profile acceleration` : null,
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
  set: (_: Values, x: number): Partial<Values> => ({ [field]: x / TICK }),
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
      if (r.drivetrain) return { notes: [] };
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
      if (a.drivetrain || b.drivetrain) return null;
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
      notes: r.drivetrain ? [] : ["on the legacy drivetrain weight does not change unobstructed acceleration or top speed; it matters in contact, such as pushing and collisions"],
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
export function displayBounds(p: Parameter, r: Robot, u: UnitSystem) {
  const b = p.bounds(r, u),
    // Counts are whole; everything else is shown to two decimals.
    scale = p.kind === "count" ? 1 : unit(p.kind, u).k * 100,
    per = p.kind === "count" ? 1 : 100;
  return { ...b, min: Math.ceil(b.min * scale - 1e-9) / per, max: Math.floor(b.max * scale + 1e-9) / per, unit: unitLabel(p, u) };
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
