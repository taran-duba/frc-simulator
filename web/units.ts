import type { Spec } from "./library";

export type UnitSystem = "imperial" | "metric";
type Unit = { label: string; k: number };
const both = (label: string, k: number) => ({ imperial: { label, k }, metric: { label, k } });
/** Display value = SI value × k. Ticks are 0.01 s. */
const kinds = {
  speed: { imperial: { label: "ft/s", k: 3.28084 }, metric: { label: "m/s", k: 1 } },
  accel: { imperial: { label: "ft/s²", k: 3.28084 }, metric: { label: "m/s²", k: 1 } },
  length: { imperial: { label: "in", k: 39.3701 }, metric: { label: "cm", k: 100 } },
  distance: { imperial: { label: "ft", k: 3.28084 }, metric: { label: "m", k: 1 } },
  mass: { imperial: { label: "lb", k: 2.20462 }, metric: { label: "kg", k: 1 } },
  angle: both("deg", 180 / Math.PI),
  turn: both("deg/s", 180 / Math.PI),
  time: both("s", 0.01),
  rate: both("balls/s", 1),
  rps: both("rps", 1),
  count: both("", 1),
  ratio: both("", 1),
  percent: both("%", 100),
} satisfies Record<string, Record<UnitSystem, Unit>>;
export type Kind = keyof typeof kinds;
export const unit = (kind: Kind, u: UnitSystem): Unit => kinds[kind][u];
export function num(v: number) {
  const a = Math.abs(v);
  return a >= 100 ? v.toFixed(0) : a >= 10 ? v.toFixed(1).replace(/\.0$/, "") : v.toFixed(a < 1 && a > 0 ? 2 : 1).replace(/\.0$/, "");
}
export const show = (si: number, kind: Kind, u: UnitSystem) => {
  const x = unit(kind, u);
  return num(si * x.k) + (x.label ? " " + x.label : "");
};

export type Context = {
  units: UnitSystem;
  /** Field length along x in meters. */
  field: number;
  /** Height of the nearest scoring target above the carpet, meters. */
  targetZ: number | null;
  /** Shooter outlet height above the carpet, meters. */
  outletZ: number;
  /** Height of the robot's middle above the carpet, meters. */
  centerZ: number;
};
export type Param = {
  id: string;
  label: string;
  hint: string;
  kind: Kind;
  control: "slider" | "number";
  /** Bounds in display base units (what get returns), inside the sim's validated ranges. */
  min: number;
  max: number;
  step: number;
  get: (s: Spec) => number;
  set: (s: Spec, v: number) => Spec;
  explain: (s: Spec, c: Context) => string;
  show?: (s: Spec) => boolean;
};
const g = 9.81;
const field = <K extends keyof Spec>(key: K) => ({
  get: (s: Spec) => s[key] as number,
  set: (s: Spec, v: number) => ({ ...s, [key]: v }),
});
const accelOf = (s: Spec) => Math.min(s.accel, s.grip * g);
/** Time to cover d meters from rest with a trapezoid profile. */
export function travel(d: number, v: number, a: number) {
  const ramp = (v * v) / a;
  return ramp >= d ? 2 * Math.sqrt(d / a) : v / a + (d - ramp / 2) / v;
}
/**
 * Batch and interval (0.01 s ticks) closest to `rate` pieces/s. Whole ticks alone only give
 * 100, 50, 33.3…; a batch reaches rates like 60 exactly (3 every 5 ticks).
 */
export function intakeTiming(rate: number) {
  let best = { pickup_batch: 1, pickup_ticks: Math.max(1, Math.round(100 / rate)) };
  for (let n = 2; n <= 8; n++) {
    const t = Math.max(1, Math.round((100 * n) / rate));
    const err = (b: typeof best) => Math.abs((100 * b.pickup_batch) / b.pickup_ticks - rate);
    if (err({ pickup_batch: n, pickup_ticks: t }) < err(best) - 1e-9) best = { pickup_batch: n, pickup_ticks: t };
  }
  return best;
}
/** Total balls per second across all lanes. */
export const bps = (s: Spec) => (100 * s.lanes) / s.fire_ticks;
export const exitSpeed = (s: Spec) => s.rps * Math.PI * s.wheel_d * s.transfer;
/** Farthest horizontal distance a shot at speed v reaches a target dz above the outlet. */
export function range(v: number, dz: number) {
  const k = v * v * v * v - 2 * g * dz * v * v;
  return k <= 0 ? 0 : Math.sqrt(k) / g;
}
export const shooterParams: Param[] = [
  {
    id: "rate", label: "Shot rate", hint: "sustained, while feeding", kind: "rate", control: "slider",
    // 35 balls/s matches the fastest reported 2026 drum (2910). Ticks are 0.01 s, so rates snap to whole ticks.
    min: 0.2, max: 35, step: 0.1,
    get: bps, set: (s, v) => ({ ...s, fire_ticks: Math.max(1, Math.round((100 * s.lanes) / v)) }),
    explain: (s, c) =>
      `${s.lanes > 1 ? s.lanes + "-ball volley" : "1"} every ${show(s.fire_ticks, "time", c.units)} · ${s.capacity} in ${show(Math.ceil(s.capacity / s.lanes) * s.fire_ticks, "time", c.units)}`,
  },
  {
    id: "lanes", label: "Width", hint: "balls fired side by side", kind: "count", control: "slider",
    min: 1, max: 8, step: 1,
    get: (s) => s.lanes,
    // Keep total balls/s when widening: each volley carries more balls.
    set: (s, v) => {
      const lanes = Math.round(v);
      return { ...s, lanes, fire_ticks: Math.max(1, Math.round((s.fire_ticks * lanes) / s.lanes)) };
    },
    explain: (s) => (s.lanes > 1 ? `${s.lanes} balls leave together each volley` : "one ball at a time"),
  },
  {
    id: "rps", label: "Flywheel top speed", hint: "the most it can hold, not per shot", kind: "rps", control: "slider",
    min: 5, max: 120, step: 1,
    ...field("rps"),
    explain: (s, c) => {
      const v = exitSpeed(s), capped = v > 30, r = c.targetZ == null ? 0 : range(v, c.targetZ - c.outletZ);
      if (capped) return `≈ ${show(v, "speed", c.units)} exit · the sim caps shots at ${show(30, "speed", c.units)}`;
      return `≈ ${show(v, "speed", c.units)} exit` + (c.targetZ == null ? "" : r ? ` · scores from up to ${show(r, "distance", c.units)}` : " · cannot reach the goal");
    },
  },
  {
    id: "wheel_d", label: "Wheel diameter", hint: "flywheel or drum", kind: "length", control: "number",
    min: 0.0508, max: 0.2032, step: 0.25,
    ...field("wheel_d"),
    explain: (s, c) => `surface speed ${show(s.rps * Math.PI * s.wheel_d, "speed", c.units)}`,
  },
  {
    id: "transfer", label: "Speed transfer", hint: "exit speed ÷ wheel surface speed", kind: "percent", control: "number",
    min: 0.2, max: 1, step: 1,
    ...field("transfer"),
    // Measured: ~0.40 single wheel on a hood, ~0.65 matched dual wheels (Chief Delphi, Team 4926).
    explain: () => `measured ≈ 40% one wheel on a hood · 65% dual wheels`,
  },
  {
    id: "elevation", label: "Hood angle", hint: "what bots shoot at; you auto-aim", kind: "angle", control: "number",
    min: 0.05, max: 1.5, step: 1,
    ...field("elevation"),
    explain: (s, c) => `peak ${show(Math.pow(exitSpeed(s) * Math.sin(s.elevation), 2) / (2 * g), "distance", c.units)} above the shooter`,
  },
  {
    id: "elevation_spread", label: "Spread", hint: "shot-to-shot scatter", kind: "angle", control: "number",
    min: 0, max: 0.25, step: 0.1,
    ...field("elevation_spread"),
    explain: (s, c) => `about ±${show(4.57 * Math.tan(s.elevation_spread), "length", c.units)} at 15 ft`,
  },
];
export const params: Record<"drive" | "intake" | "storage" | "arm" | "endgame", Param[]> = {
  drive: [
    {
      id: "speed", label: "Top speed", hint: "loaded, not free speed", kind: "speed", control: "number",
      min: 0.5, max: 7, step: 0.1, ...field("speed"),
      explain: (s, c) => `crosses the ${show(c.field, "distance", c.units)} field in ${num(travel(c.field, s.speed, accelOf(s)))} s`,
    },
    {
      id: "accel", label: "Acceleration", hint: "how hard it launches", kind: "accel", control: "number",
      min: 0.5, max: 30, step: 0.5, ...field("accel"),
      explain: (s, c) => `full speed in ${num(s.speed / accelOf(s))} s` + (s.accel > s.grip * g ? ` · traction limits it to ${show(s.grip * g, "accel", c.units)}` : ""),
    },
    {
      id: "yaw_rate", label: "Turn rate", hint: "top spin speed", kind: "turn", control: "slider",
      min: 0.5, max: 20, step: 5, ...field("yaw_rate"),
      explain: (s) => `turns around in ${num(Math.PI / s.yaw_rate)} s`,
    },
    {
      id: "grip", label: "Traction", hint: "wheel friction on carpet", kind: "ratio", control: "slider",
      min: 0.3, max: 2, step: 0.05, ...field("grip"),
      explain: (s, c) => `caps acceleration at ${show(s.grip * g, "accel", c.units)}`,
    },
    {
      id: "mass", label: "Weight", hint: "with battery and bumpers", kind: "mass", control: "number",
      min: 10, max: 80, step: 1, ...field("mass"),
      explain: () => `heavier robots are harder to push and to stop`,
    },
  ],
  intake: [
    {
      id: "reach", label: "Reach", hint: "past the bumper", kind: "length", control: "slider",
      min: 0, max: 1, step: 0.5, ...field("reach"),
      explain: (s, c) => (s.reach < 0.02 ? "must touch pieces with the frame" : `grabs pieces ${show(s.reach, "length", c.units)} out`),
    },
    {
      id: "pickup", label: "Intake rate", hint: "pieces per second while feeding", kind: "rate", control: "slider",
      min: 0.5, max: 60, step: 0.5,
      get: (s) => (100 * s.pickup_batch) / s.pickup_ticks,
      set: (s, v) => ({ ...s, ...intakeTiming(v) }),
      explain: (s, c) =>
        (s.pickup_batch > 1 ? `${s.pickup_batch} at a time` : "one") + ` every ${show(s.pickup_ticks, "time", c.units)}`,
    },
  ],
  storage: [
    {
      id: "capacity", label: "Capacity", hint: "pieces held at once", kind: "count", control: "slider",
      min: 1, max: 200, step: 1, ...field("capacity"),
      set: (s, v) => ({ ...s, capacity: Math.round(v) }),
      explain: (s, c) => (s.shooter ? `empties in ${show(Math.ceil(s.capacity / s.lanes) * s.fire_ticks, "time", c.units)}` : `${s.capacity} per trip`),
    },
    {
      id: "transfer_ticks", label: "Handoff time", hint: "intake to ready to score", kind: "time", control: "slider",
      min: 0, max: 300, step: 0.01, ...field("transfer_ticks"),
      explain: (s) => (s.transfer_ticks ? `ready ${num(s.transfer_ticks / 100)} s after pickup` : "ready the moment it is held"),
    },
  ],
  arm: [
    {
      id: "arm_reach", label: "Reach", hint: "from robot center", kind: "length", control: "slider",
      min: 0.1, max: 2, step: 0.5, ...field("arm_reach"),
      explain: (s, c) => `places up to ${show(s.arm_reach, "length", c.units)} out`,
    },
    {
      id: "arm_height", label: "Vertical reach", hint: "above or below the robot's middle", kind: "length", control: "slider",
      min: 0.1, max: 2, step: 0.5, ...field("arm_height"),
      explain: (s, c) => `scores targets up to ${show(s.arm_height + c.centerZ, "length", c.units)} off the carpet`,
    },
    {
      id: "arm_ticks", label: "Travel time", hint: "stowed to highest", kind: "time", control: "slider",
      min: 10, max: 600, step: 0.05, ...field("arm_ticks"),
      explain: (s) => `${num(s.arm_ticks / 100)} s to raise, also used to climb`,
    },
  ],
  endgame: [
    {
      id: "lift", label: "Climb height", hint: "robot lifted off the carpet", kind: "length", control: "slider",
      min: 0, max: 2.5, step: 0.5, ...field("lift"),
      explain: (s, c) => (s.lift ? `reaches structures up to ${show(s.lift, "length", c.units)} high` : "stays on the carpet"),
    },
  ],
};
