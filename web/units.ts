import type { Spec } from "./library";
import { G, emptyTicks, halfTurn, intakeRate, num, on, shotRate, show, standstillAccel, timeToSpeed, tractionCap, usefulYawRate, type Kind, type UnitSystem } from "./parameters";
import type { Drivetrain } from "./types";

// Units, number formatting and every rate or tick conversion live in parameters.ts. This file
// holds the builder's rows: the same conversions plus the slider bounds and explanations.
export { intakeTiming, num, show, unit, type Kind, type UnitSystem } from "./parameters";

export type Context = {
  units: UnitSystem;
  /** Field length along x in meters. */
  field: number;
  /** Height of the nearest scoring target above the carpet, meters. */
  targetZ: number | null;
  /** Shooter outlet height above the carpet, meters: half the chassis height plus the outlet offset. */
  outletZ: number;
  /** Shooter outlet ahead of the robot's middle, meters. */
  outletX: number;
  /** Height of the robot's middle above the carpet, meters. */
  centerZ: number;
  /** Yaw acceleration the engine applies, rad/s². 12 unless the robot has a force-limited drivetrain that sets it. */
  yawAccel: number;
  /** Fraction of top speed this robot's bot policy drives at. 1 without a bot. */
  botScale: number;
  /**
   * Set when the robot uses the force-limited drivetrain: the block as edited and the season's
   * surface grip. The drive rows then describe that model instead of the simple cap.
   */
  force?: { drivetrain: Drivetrain; surface: number } | null;
  /** The robot's CAD has an intake that moves in matches: its reach is the part's, not the number here. */
  cadIntake?: boolean;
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
const g = G;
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
/** Total pieces per second across all lanes. */
export const bps = (s: Spec) => shotRate(s.fire_ticks, s.lanes);
export const exitSpeed = (s: Spec) => s.rps * Math.PI * s.wheel_d * s.transfer;
/** Farthest horizontal distance a shot at speed v reaches a target dz above the outlet. */
export function range(v: number, dz: number) {
  const k = v * v * v * v - 2 * g * dz * v * v;
  return k <= 0 ? 0 : Math.sqrt(k) / g;
}
/** Exit speed the engine accepts: its validated launch range is 0.1 to 30 m/s. */
export const launchSpeed = (s: Spec) => Math.min(30, Math.max(0.1, exitSpeed(s)));
/**
 * Where a bot shoots from, as the engine computes it (src/sim.rs): at the fixed hood angle the
 * shot must be able to reach the goal height, and the bot then stands off at the full-speed
 * reach or 2.6 m past the outlet, whichever is closer. Distances are from the robot's middle
 * to the goal's middle. Null when the hood is too flat for the shot to reach the goal height.
 */
export function standoff(s: Spec, c: Pick<Context, "targetZ" | "outletZ" | "outletX">) {
  if (c.targetZ == null) return null;
  const v = launchSpeed(s),
    vz = v * Math.sin(s.elevation),
    disc = vz * vz - 2 * g * (c.targetZ - c.outletZ);
  if (disc < 0) return null;
  const reach = c.outletX + (v * Math.cos(s.elevation) * (vz + Math.sqrt(disc))) / g;
  return { reach, range: Math.min(reach, c.outletX + 2.6) };
}
const emptied = (s: Spec, c: Context) => show(emptyTicks(s.capacity, s.fire_ticks, s.lanes), "time", c.units);
export const shooterParams: Param[] = [
  {
    id: "rate", label: "Shot rate", hint: "sustained, while feeding", kind: "rate", control: "slider",
    // 35 balls/s matches the fastest reported 2026 drum (2910). Ticks are 0.01 s, so rates snap to whole ticks.
    min: 0.2, max: 35, step: 0.1,
    ...on<Spec>("shot_rate"),
    explain: (s, c) =>
      `${s.lanes > 1 ? s.lanes + " lanes, each" : "1"} every ${show(s.fire_ticks, "time", c.units)} · ${s.capacity} out in ${emptied(s, c)}`,
  },
  {
    id: "lanes", label: "Width", hint: "lanes firing side by side", kind: "count", control: "slider",
    min: 1, max: 8, step: 1,
    // Keeps the total rate when widening: each lane fires less often.
    ...on<Spec>("lanes"),
    explain: (s) => (s.lanes > 1 ? `lanes take turns, so pieces stream out one after another at ${num(bps(s))}/s` : "one lane"),
  },
  {
    id: "rps", label: "Flywheel top speed", hint: "the most it can hold, not per shot", kind: "rps", control: "slider",
    min: 5, max: 120, step: 1,
    ...field("rps"),
    explain: (s, c) => {
      const v = exitSpeed(s), at = standoff(s, c);
      const exit = v > 30 ? `≈ ${show(v, "speed", c.units)} exit · the sim caps shots at ${show(30, "speed", c.units)}` : `≈ ${show(v, "speed", c.units)} exit`;
      if (c.targetZ == null) return exit;
      // A turret bot solves its own angle and speed and fires on the way in (src/sim.rs ballistic).
      if (s.shoot_on_move) {
        const far = range(launchSpeed(s), c.targetZ - c.outletZ);
        return exit + (far ? ` · turret bots pick their own angle and fire while driving in, from at most ${show(far, "distance", c.units)}` : " · cannot reach the goal");
      }
      if (!at) return exit + " · at this hood angle shots peak below the goal, so bots do not shoot";
      // Bots dial the speed down for the distance; full speed at this angle would carry to `reach`.
      return exit + ` · bots shoot from ${show(at.range, "distance", c.units)} out` + (at.reach > at.range ? ` (full speed carries ${show(at.reach, "distance", c.units)})` : "");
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
    id: "elevation", label: "Hood angle", hint: "the angle bots shoot at; auto aim picks its own", kind: "angle", control: "number",
    min: 0.05, max: 1.5, step: 1,
    ...field("elevation"),
    explain: (s, c) =>
      `peak ${show(Math.pow(launchSpeed(s) * Math.sin(s.elevation), 2) / (2 * g), "distance", c.units)} above the shooter` +
      (c.targetZ != null && !s.shoot_on_move && !standoff(s, c) ? " · below the goal, so bots do not shoot" : ""),
  },
  {
    id: "elevation_spread", label: "Spread", hint: "shot-to-shot scatter", kind: "angle", control: "number",
    min: 0, max: 0.25, step: 0.1,
    ...field("elevation_spread"),
    explain: (s, c) => `about ±${show(4.57 * Math.tan(s.elevation_spread), "length", c.units)} at ${show(4.57, "distance", c.units)}`,
  },
];
export const params: Record<"drive" | "intake" | "storage" | "arm" | "endgame", Param[]> = {
  drive: [
    {
      id: "speed", label: "Top speed", hint: "loaded, not free speed", kind: "speed", control: "number",
      min: 0.5, max: 7, step: 0.1, ...on<Spec>("speed"),
      explain: (s, c) => {
        const bot = c.botScale < 1 ? ` · its bot drives at ${num(c.botScale * 100)}% of this, ${show(s.speed * c.botScale, "speed", c.units)}` : "";
        if (!c.force) return `crosses the ${show(c.field, "distance", c.units)} field in ${num(travel(c.field, s.speed, accelOf(s)))} s` + bot;
        const t = timeToSpeed(c.force.drivetrain, s.mass, s.grip, s.speed, c.force.surface);
        return (Number.isFinite(t) ? `reaches it from rest in ${num(t)} s on open floor` : "drive force runs out below this speed, so the robot never reaches it") + bot;
      },
    },
    {
      id: "accel", label: "Acceleration", hint: "how hard it launches", kind: "accel", control: "number",
      min: 0.5, max: 30, step: 0.5, ...on<Spec>("accel"),
      explain: (s, c) =>
        c.force
          ? "not used: the force-limited model takes acceleration from peak force and weight"
          : `full speed in ${num(s.speed / accelOf(s))} s` + (s.accel > s.grip * g ? ` · traction limits it to ${show(s.grip * g, "accel", c.units)}` : ""),
    },
    {
      id: "yaw_rate", label: "Turn rate", hint: "top spin speed", kind: "turn", control: "slider",
      min: 0.5, max: 20, step: 5, ...on<Spec>("yaw_rate"),
      // The engine spins up at a fixed yaw acceleration, so a half turn cannot be shorter than that allows.
      explain: (s, c) =>
        `half turn from rest in ${num(halfTurn(s.yaw_rate, c.yawAccel))} s` +
        (s.yaw_rate > usefulYawRate(c.yawAccel)
          ? ` · the sim spins up at ${num(c.yawAccel)} rad/s², so rates above ${show(usefulYawRate(c.yawAccel), "turn", c.units)} do not shorten it`
          : ""),
    },
    {
      id: "grip", label: "Traction", hint: "wheel friction on carpet", kind: "ratio", control: "slider",
      min: 0.3, max: 2, step: 0.05, ...on<Spec>("grip"),
      explain: (s, c) =>
        c.force
          ? `caps acceleration and braking at ${show(tractionCap(s.grip, c.force.surface), "accel", c.units)}` + (c.force.surface !== 1 ? ` (this season's surface grip is ×${num(c.force.surface)})` : "")
          : `caps acceleration at ${show(s.grip * g, "accel", c.units)}`,
    },
    {
      id: "mass", label: "Weight", hint: "with battery and bumpers", kind: "mass", control: "number",
      min: 10, max: 80, step: 1, ...on<Spec>("mass"),
      explain: (s, c) =>
        c.force
          ? `standstill acceleration ${show(standstillAccel(c.force.drivetrain, s.mass, s.grip, c.force.surface), "accel", c.units)} at this weight · weight now changes acceleration`
          : `heavier robots are harder to push and to stop`,
    },
  ],
  intake: [
    {
      id: "reach", label: "Reach", hint: "past the bumper", kind: "length", control: "slider",
      min: 0, max: 1, step: 0.5, ...field("reach"),
      explain: (s, c) =>
        c.cadIntake
          ? "not used in matches: this robot's CAD has an intake that moves, and it takes pieces where its front is. It still counts toward the game's extension limit"
          : s.reach < 0.02
            ? "must touch pieces with the frame"
            : `grabs pieces ${show(s.reach, "length", c.units)} out`,
    },
    {
      id: "pickup", label: "Intake rate", hint: "pieces per second while feeding", kind: "rate", control: "slider",
      min: 0.5, max: 60, step: 0.5,
      ...on<Spec>("intake_rate"),
      // The engine waits the whole interval after any pickup, so a batch only pays off when pieces arrive together.
      explain: (s, c) =>
        (s.pickup_batch > 1 ? `${s.pickup_batch} at a time` : "one") +
        ` every ${show(s.pickup_ticks, "time", c.units)}` +
        (s.pickup_batch > 1 ? ` · pieces met one at a time come in at ${num(intakeRate(s.pickup_ticks, 1))}/s` : ""),
    },
  ],
  storage: [
    {
      id: "capacity", label: "Capacity", hint: "pieces held at once", kind: "count", control: "slider",
      min: 1, max: 200, step: 1, ...on<Spec>("capacity"),
      explain: (s, c) => (s.shooter ? `empties in ${emptied(s, c)}` : `${s.capacity} per trip`),
    },
    {
      id: "transfer_ticks", label: "Handoff time", hint: "intake to ready to score", kind: "seconds", control: "slider",
      min: 0, max: 3, step: 0.01, ...on<Spec>("handoff"),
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
      id: "arm_ticks", label: "Travel time", hint: "stowed to highest", kind: "seconds", control: "slider",
      min: 0.1, max: 6, step: 0.05, ...on<Spec>("arm_time"),
      explain: (s) => `${num(s.arm_ticks / 100)} s to raise, also used to climb`,
    },
  ],
  endgame: [
    {
      id: "lift", label: "Climb height", hint: "robot lifted off the carpet", kind: "length", control: "slider",
      min: 0, max: 2.5, step: 0.5, ...field("lift"),
      // The engine compares this with the lift a structure asks for; how high the structure is depends on the arm's reach.
      explain: (s, c) => (s.lift ? `pulls the robot up to ${show(s.lift, "length", c.units)}; climbs structures that ask for no more` : "stays on the carpet"),
    },
  ],
};
/**
 * The climbing mount, shown on the Endgame tab in seasons with nothing to place, where the Arm
 * tab is hidden. Same engine fields as the arm rows: the sim climbs through the arm.
 */
export const mountParams: Param[] = [
  {
    id: "arm_reach", label: "Hook reach", hint: "from robot center", kind: "length", control: "slider",
    min: 0.1, max: 2, step: 0.5, ...field("arm_reach"),
    explain: (s, c) => `latches structures within ${show(s.arm_reach, "length", c.units)} of the robot's middle`,
  },
  {
    id: "arm_height", label: "Hook height", hint: "above or below the robot's middle", kind: "length", control: "slider",
    min: 0.1, max: 2, step: 0.5, ...field("arm_height"),
    explain: (s, c) => `latches structures up to ${show(s.arm_height + c.centerZ, "length", c.units)} off the carpet`,
  },
  {
    id: "arm_ticks", label: "Climb time", hint: "latch to lifted", kind: "seconds", control: "slider",
    min: 0.1, max: 6, step: 0.05, ...on<Spec>("arm_time"),
    explain: (s) => `${num(s.arm_ticks / 100)} s to pull up`,
  },
];
