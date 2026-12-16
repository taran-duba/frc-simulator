import { fit, guess, partById, systems, type Spec, type System } from "./library";
import { can, quantize, show, values, withValues, type UnitSystem } from "./parameters";
import { fidelityPatch, readDraft, setBot, settled, withPreset, type Draft } from "./fidelity";
import type { Drivetrain, Robot } from "./types";

/** Shooter geometry the sim does not store, remembered per robot slot. */
export type Wheel = { wheel_d: number; transfer: number };
export const defaultWheel: Wheel = { wheel_d: 4 * 0.0254, transfer: 0.5 };
/** Length of the chassis edge an intake on that side spans, meters (the limit Season::validate applies). */
export const intakeEdge = (size: readonly number[], edge: Spec["intake_edge"]) => (edge === "Left" || edge === "Right" ? size[0] : size[1]);
/** The spec with its intake no wider than the chassis edge it sits on. */
export function fitWidth(s: Spec, size: readonly number[]): Spec {
  const edge = intakeEdge(size, s.intake_edge);
  return s.intake_width != null && s.intake_width > edge ? { ...s, intake_width: edge } : s;
}
export function toSpec(r: Robot, w: Wheel = defaultWheel): Spec {
  const p = r.profile as unknown as Record<string, number> & { drive: Spec["drive"] },
    e = r.equipment,
    a = r.arm;
  return {
    // speed, accel, yaw_rate, grip, mass, capacity, the shot and intake timings and handoff time.
    ...values(r),
    drive: p.drive,
    intake: e?.intake ?? true,
    intake_edge: e?.intake_edge ?? "Front",
    intake_width: e?.intake_width ?? null,
    intake_height: e?.intake_height ?? null,
    reach: p.intake,
    shooter: e?.shooter ?? true,
    rps: p.launch / (Math.PI * w.wheel_d * w.transfer),
    wheel_d: w.wheel_d,
    transfer: w.transfer,
    elevation: p.elevation,
    shoot_on_move: !!e?.shoot_on_move,
    elevation_spread: e?.elevation_spread ?? 0,
    arm: !!a,
    arm_reach: a?.reach ?? 0.75,
    arm_height: a?.height ?? 1,
    arm_ticks: a?.ticks ?? 150,
    place: !!a && e?.place !== false,
    climb: !!a && e?.climb !== false,
    lift: a?.lift ?? 0.4,
  };
}
/**
 * Auto aim switched off on purpose: an explicit false on a robot that has a shooter. On a robot
 * without one the engine forbids auto aim, so a false there (the builder writes it when the
 * shooter is removed) says nothing about what the user wants once a shooter is fitted again.
 */
export const aimOff = (r: Robot) => r.auto_aim === false && can.fire(r);
/**
 * The two driver assists as the engine reads them. Each is on unless the robot switches it off,
 * and exists only with its mechanism: auto aim with a shooter, auto align with a placing arm.
 */
export const assists = {
  canAim: (r: Robot) => can.fire(r),
  aim: (r: Robot) => can.fire(r) && r.auto_aim !== false,
  canAlign: (r: Robot) => !!r.arm && (r.equipment?.place ?? true),
  align: (r: Robot) => !!r.arm && (r.equipment?.place ?? true) && r.auto_align !== false,
};
/**
 * The robot fields a spec rewrites. Everything else on the robot, including equipment and
 * fidelity fields the builder does not edit, is kept. Auto aim follows the shooter, except that
 * an explicit `auto_aim: false` on a robot that keeps its shooter stays off.
 */
export function fromSpec(r: Robot, s: Spec): Partial<Robot> {
  const q = quantize(fitWidth(s, r.profile.size));
  return {
    profile: {
      ...withValues(r, q).profile,
      drive: q.drive,
      intake: q.reach,
      // Validated range is 0.1-30 m/s.
      launch: Math.min(30, Math.max(0.1, q.rps * Math.PI * q.wheel_d * q.transfer)),
      elevation: q.elevation,
    },
    preload: Math.min(r.preload, q.capacity),
    auto_aim: q.shooter && !aimOff(r),
    // The engine rejects auto align switched on without a placing arm; off or absent is kept.
    auto_align: q.arm && q.place ? r.auto_align : r.auto_align === true ? undefined : r.auto_align,
    equipment: {
      ...r.equipment,
      intake: q.intake,
      shooter: q.shooter,
      place: q.arm && q.place,
      climb: q.arm && q.climb,
      intake_edge: q.intake_edge,
      intake_height: q.intake_height,
      intake_width: q.intake_width,
      transfer_ticks: q.transfer_ticks,
      elevation_spread: q.elevation_spread,
      shoot_on_move: q.shooter && q.shoot_on_move ? true : undefined,
    },
    arm: q.arm ? { reach: q.arm_reach, height: q.arm_height, lift: q.lift, ticks: q.arm_ticks } : null,
  };
}
/**
 * Everything Apply writes for the builder's two halves: the spec sheet and the fidelity draft.
 * An unchanged spec writes none of its fields, so applying only a fidelity change leaves the
 * rest of the robot exactly as stored, and applying nothing leaves the robot byte-identical.
 * Removed fidelity blocks are listed with the value undefined; `merge` drops those keys.
 * Spin-up time lives in the equipment block: a robot without one gets the block the spec
 * sheet would write.
 */
export function applied(r: Robot, s: Spec, specChanged: boolean, d: Draft): Partial<Robot> {
  const spin = settled(d).spinup_ticks,
    spun = spin !== readDraft(r).spinup_ticks,
    out: Partial<Robot> = specChanged || (spun && !r.equipment) ? fromSpec(r, s) : {};
  Object.assign(out, fidelityPatch(r, d));
  if (spun) {
    const equipment = { ...(out.equipment ?? r.equipment)! };
    if (spin === undefined) delete equipment.spinup_ticks;
    else equipment.spinup_ticks = spin;
    out.equipment = equipment;
  }
  return out;
}
/**
 * The robot with a patch applied. A key the patch sets to undefined is removed, at the top level
 * and inside the equipment block, so optional fields are omitted rather than stored as null.
 */
export function merge(r: Robot, patch: Partial<Robot>): Robot {
  const out: Record<string, unknown> = { ...r, ...patch };
  for (const k of Object.keys(out)) if (out[k] === undefined) delete out[k];
  if (patch.equipment) out.equipment = Object.fromEntries(Object.entries(patch.equipment).filter(([, v]) => v !== undefined));
  return out as Robot;
}
const needs: Record<Robot["route"][number]["action"], (s: Spec) => string | null> = {
  Idle: () => null,
  Fire: (s) => (s.shooter ? null : "a shooter"),
  Intake: (s) => (s.intake ? null : "an intake"),
  Place: (s) => (s.arm && s.place ? null : "a placement arm"),
  Climb: (s) => (s.arm && s.climb ? null : "a climber"),
};
/**
 * What Apply would do beyond the edited rows. `blocks` are route waypoints the new build would
 * make invalid (the engine rejects the whole season for them), each named so the route can be
 * fixed first. `notices` are side effects the engine accepts but the user did not ask for.
 */
export function review(r: Robot, s: Spec, u: UnitSystem): { blocks: string[]; notices: string[] } {
  const q = quantize(s),
    blocks: string[] = [],
    notices: string[] = [];
  r.route.forEach((w, i) => {
    const lacks = needs[w.action](q);
    if (lacks) blocks.push(`Waypoint ${i + 1} of ${r.id}'s route uses ${w.action}, which needs ${lacks}. Change that waypoint in Auto path or keep the mechanism.`);
    if (w.speed > q.speed)
      blocks.push(`Waypoint ${i + 1} of ${r.id}'s route drives at ${show(w.speed, "speed", u)}, above the new top speed of ${show(q.speed, "speed", u)}. Slow that waypoint in Auto path or keep top speed at or above it.`);
  });
  if (r.preload > q.capacity)
    notices.push(`Apply lowers ${r.id}'s preload from ${r.preload} to ${q.capacity} to fit the new capacity. Raising capacity later does not bring it back.`);
  if (q.shooter && aimOff(r)) notices.push(`Auto aim is switched off for ${r.id} in this season, and Apply keeps it off.`);
  if (q.shooter && !can.fire(r) && r.auto_aim === false) notices.push(`Apply switches auto aim on for ${r.id}, the default for a robot with a shooter.`);
  if (!q.shooter && r.auto_aim) notices.push(`Apply switches auto aim off for ${r.id} because the build has no shooter.`);
  const edge = intakeEdge(r.profile.size, q.intake_edge);
  if (q.intake && q.intake_width != null && q.intake_width > edge)
    notices.push(`The intake is ${show(q.intake_width, "length", u)} wide but the ${q.intake_edge.toLowerCase()} edge of this chassis is ${show(edge, "length", u)}. Apply uses ${show(edge, "length", u)}.`);
  return { blocks, notices };
}
/** How far past half the chassis length a bot stops from a station it works on, meters (src/sim.rs). */
export const STATION_STANDOFF = 0.14;
/**
 * Which of this alliance's climbing structures the build can latch, by the engine's own tests
 * (src/sim/station.rs): the structure asks for no more lift than the climber gives, its bar is
 * within the hook height of the robot's middle, and a bot's stopping distance is within the
 * hook reach. A person driving can close the distance by hand, so reach is reported as a bot limit.
 */
export function latching(r: Robot, s: Spec, stations: readonly { id: string; kind: string; side: number; center: readonly number[]; lift?: number }[], u: UnitSystem) {
  const stop = r.profile.size[0] / 2 + STATION_STANDOFF,
    middle = r.profile.size[2] / 2;
  return stations
    .filter((t) => t.kind === "Climb" && t.side === r.side)
    .map((t) => {
      const lacks: string[] = [],
        above = Math.abs(t.center[2] - middle);
      if ((t.lift ?? 0) > s.lift) lacks.push(`it asks for a ${show(t.lift ?? 0, "length", u)} lift and this climber gives ${show(s.lift, "length", u)}`);
      if (above > s.arm_height) lacks.push(`its bar is ${show(above, "length", u)} from the robot's middle and the hook height is ${show(s.arm_height, "length", u)}`);
      if (stop > s.arm_reach) lacks.push(`bots stop ${show(stop, "length", u)} from it and the hook reach is ${show(s.arm_reach, "length", u)}`);
      return { id: t.id, lacks };
    });
}

export type Fitted = Partial<Record<System, string>>;
export type Preset = {
  id: string;
  team: number;
  year: number;
  name: string;
  /** Systems the cited source describes; the rest are assumptions. */
  sourced: System[];
  parts: Fitted;
  source: { title: string; url: string };
  note: string;
};
const base: Fitted = {
  drive: "swerve-sds-mk4-family",
  intake: "full-width-otb-roller",
  storage: "single-piece-holder",
  shooter: "no-shooter",
  arm: "no-arm",
  endgame: "no-climb",
};
const preset = (
  team: number,
  year: number,
  name: string,
  parts: Fitted,
  note: string,
  source: Preset["source"],
): Preset => ({
  id: team + "-" + year,
  team,
  year,
  name,
  sourced: Object.keys(parts) as System[],
  parts: { ...base, ...parts },
  note,
  source,
});
const cd = (title: string, url: string) => ({ title, url });
// Mechanism types from the team's own published descriptions, collected in
// frc-meta-lab. Rates and sizes are library estimates, never team figures.
/**
 * Drive motors the library can assume, from the vendors' published specifications (free speed,
 * stall torque, stall current). A famous robot's drivetrain is estimated from one of these, not
 * from team data.
 */
export const motors = {
  "Falcon 500": { rpm: 6380, stallTorque: 4.69, stallCurrent: 257 },
  "Kraken X60": { rpm: 6000, stallTorque: 7.09, stallCurrent: 366 },
} as const;
export type Motor = keyof typeof motors;
/** The library's drivetrain assumption for a famous robot: four motors on the swerve modules. */
export type DriveEstimate = { motor: Motor; count: number; ratio: number; ratioName: string; wheelInches: number; currentLimit: number; efficiency: number };
/** Falcons until the Kraken X60 shipped for 2024; SDS L2 gearing and 4 in wheels throughout. */
export const driveEstimate = (year: number): DriveEstimate => ({
  motor: year >= 2024 ? "Kraken X60" : "Falcon 500",
  count: 4,
  ratio: 6.75,
  ratioName: "L2",
  wheelInches: 4,
  currentLimit: 60,
  efficiency: 0.9,
});
/**
 * The force-limited response model from a motor estimate. Peak force is what four current-limited
 * motors push through the gearing at the wheel; free speed is the motors' free speed at the wheel,
 * where the force line reaches zero (docs/FIDELITY_SPEC.md 2.1).
 */
export function motorDrivetrain(e: DriveEstimate): Drivetrain {
  const m = motors[e.motor],
    r = (e.wheelInches * 0.0254) / 2,
    torque = Math.min(m.stallTorque, (m.stallTorque / m.stallCurrent) * e.currentLimit);
  return {
    max_force: Number(((e.count * torque * e.ratio * e.efficiency) / r).toFixed(2)),
    free_speed: Number((((m.rpm / 60) * 2 * Math.PI * r) / e.ratio).toFixed(2)),
  };
}
/** The driver preset famous robots start with. They are championship teams; the numbers are still uncalibrated. */
export const PRESET_DRIVER = "elite";
/**
 * A famous robot's settings beyond its parts: the force-limited drivetrain from its motors, the bot policy with
 * the elite driver profile, and the assists switched on where the robot can use them.
 */
export function presetDraft(d: Draft, p: Preset): Draft {
  return { ...withPreset(setBot(d, true), PRESET_DRIVER), drivetrain: motorDrivetrain(driveEstimate(p.year)) };
}
export const presets: Preset[] = [
  preset(254, 2026, "Overload", { intake: "full-width-otb-roller", storage: "expanding-net-hopper-2026", shooter: "wide-drum-multilane" }, "Full-width intake, net hopper with a belt floor, full-width drum shooter. The team reports 70+ pieces.", cd("Team 254: Overload", "https://www.team254.com/frc/2026/")),
  preset(1678, 2026, "Limestone", { storage: "expanding-net-hopper-2026", shooter: "wide-drum-multilane" }, "Drum shooter with an expandable hopper that contracts while shooting.", cd("Citrus Circuits 2026 code", "https://github.com/frc1678/C2026-Public")),
  preset(4414, 2026, "Ripcurrent", { intake: "full-width-otb-roller", storage: "spindexer", shooter: "turreted-shooter" }, "Turreted single-stream flywheel fed by a rotor.", cd("HighTide 2026", "https://2026.team4414.com/")),
  preset(3928, 2026, "Halcyon", { intake: "full-width-otb-roller", storage: "large-hopper-roller-floor", shooter: "single-flywheel-adjustable-hood" }, "Over-the-bumper intake, hopper and adjustable-hood shooter. Team reports up to 80 pieces.", cd("Team Neutrino: 2026", "https://www.teamneutrino.org/seasons/rebuilt/")),
  preset(254, 2025, "Undertow", { intake: "narrow-end-effector-intake", arm: "elevator-wrist", endgame: "cage-claw-climber" }, "Ground intake and funnel, two-stage elevator with a wrist end effector, deployable climbing claw.", cd("Team 254: Undertow", "https://www.team254.com/frc/2025/")),
  preset(2910, 2025, "Spectre", { intake: "narrow-end-effector-intake", arm: "pivot-arm", endgame: "cage-claw-climber" }, "Arm and end effector with ground pickup and a deep cage climb.", cd("2910 competition history", "https://frcteam2910.org/competition-history/")),
  preset(1323, 2025, "MadTown", { intake: "narrow-end-effector-intake", arm: "elevator-wrist", endgame: "cage-claw-climber" }, "Separate ground intake, pivoting cascade elevator with a claw handoff. Architecture from scouting notes, unverified.", cd("1323 2025 tech binder", "https://www.chiefdelphi.com/t/1323-2025-tech-binder/500435")),
  preset(9496, 2025, "LYNK", { intake: "station-funnel-chute", arm: "elevator-cascade", endgame: "cage-claw-climber" }, "Funnel-fed elevator with station feed and no floor pickup. From scouting notes, unverified.", cd("LYNK build log", "https://www.chiefdelphi.com/t/frc-9496-lynk-2025-build-log/481015")),
  preset(254, 2024, "Vortex", { intake: "full-width-otb-roller", shooter: "turreted-shooter", arm: "elevator-single-stage", endgame: "chain-hook-climber-trap" }, "Full-width intake, turreted adjustable shooter, elevator-mounted Amp and Trap mechanism, climbing arms.", cd("Team 254: Vortex", "https://www.team254.com/frc/2024/")),
  preset(1678, 2024, "Citrus Circuits", { intake: "full-width-otb-roller", shooter: "single-flywheel-adjustable-hood" }, "Over-the-bumper intake and pivoting shooter, built for simplicity.", cd("Behind the Bumpers 2024", "https://www.chiefdelphi.com/t/behind-the-bumpers-glass-b-roll-bonus-2024-crescendo-season-latest-2659-robowarriors/455335?page=8")),
  preset(2910, 2024, "Typhoon", { shooter: "turreted-shooter" }, "Turret shooter with a feed path that loads at any turret angle.", cd("Behind the Bumpers 2024", "https://www.chiefdelphi.com/t/behind-the-bumpers-glass-b-roll-bonus-2024-crescendo-season-latest-2659-robowarriors/455335?page=8")),
  preset(254, 2023, "Breakdown", { intake: "narrow-end-effector-intake", arm: "elevator-arm" }, "Elevator and laterator with a gripper, ground cube intake. Its forks for lifting partners are not modeled.", cd("Team 254: Breakdown", "https://www.team254.com/frc/2023/")),
  preset(4414, 2023, "Tsunami", { intake: "narrow-end-effector-intake", arm: "elevator-arm" }, "Slanted elevator with a four-bar arm and intake (in-season configuration).", cd("HighTide Tsunami thread", "https://www.chiefdelphi.com/t/team-4414-hightide-2023-robot-tsunami/428584?page=11")),
  preset(5719, 2023, "Pink Titans", { intake: "under-the-bumper", arm: "elevator-cascade" }, "Horizontal wheel intake and cascading elevator.", cd("Pink Titans 2023 build", "https://www.pinktitans.ca/2023-frc-build-season.html")),
  preset(254, 2022, "Sideways", { intake: "dual-intake", shooter: "turreted-shooter", endgame: "traversal-rung-climber" }, "Two deployable intakes, turret with an articulating hood, traversal climb.", cd("Team 254: Sideways", "https://www.team254.com/frc/2022/")),
  preset(1706, 2022, "Blue Widow", { intake: "dual-intake", storage: "two-piece-serializer-2022", shooter: "turreted-shooter", endgame: "telescoping-hook-climber" }, "Two intakes, indexed feed, turret with adjustable hood, pneumatic climber.", cd("Team 1706: 2022", "https://www.team1706.com/history/2022")),
  preset(254, 2020, "Dreadnought", { intake: "full-width-otb-roller", shooter: "turreted-shooter", endgame: "telescoping-hook-climber" }, "Deployable full-width intake, turreted shooter, telescoping hanging hooks.", cd("Team 254: Dreadnought", "https://www.team254.com/frc/2020/")),
];
export function build(spec: Spec, chosen: Fitted): Spec {
  return systems.reduce((acc, { id }) => {
    const p = chosen[id] && partById(chosen[id]!);
    return p ? fit(acc, p) : acc;
  }, spec);
}
/** Fitted parts, falling back to the closest library match per system. */
export const identify = (spec: Spec, known: Fitted = {}): Fitted =>
  Object.fromEntries(systems.map(({ id }) => [id, known[id] ?? guess(spec, id)?.id]));

export type Archetype = { name: string; spec: Spec; parts: Fitted };
const archetypeKey = "fieldlab.archetypes",
  fittedKey = "fieldlab.parts";
function read<T>(key: string, fallback: T): T {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "") ?? fallback;
  } catch {
    return fallback;
  }
}
function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage blocked or full: the robot itself is still applied.
  }
}
export const archetypes = () => read<Archetype[]>(archetypeKey, []);
export function saveArchetype(a: Archetype) {
  write(archetypeKey, [...archetypes().filter((x) => x.name !== a.name), a]);
}
export function deleteArchetype(name: string) {
  write(archetypeKey, archetypes().filter((x) => x.name !== name));
}
const slotKey = (season: string, robot: string) => season + "/" + robot;
export type Fitting = { parts: Fitted; wheel: Wheel; name?: string };
export const fitting = (season: string, robot: string): Fitting => ({
  parts: {},
  wheel: defaultWheel,
  ...read<Record<string, Partial<Fitting>>>(fittedKey, {})[slotKey(season, robot)],
});
export function remember(season: string, robot: string, f: Fitting) {
  write(fittedKey, { ...read<Record<string, Fitting>>(fittedKey, {}), [slotKey(season, robot)]: f });
}
