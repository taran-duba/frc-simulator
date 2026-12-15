import { fit, guess, partById, systems, type Spec, type System } from "./library";
import type { Robot } from "./types";

/** Shooter geometry the sim does not store, remembered per robot slot. */
export type Wheel = { wheel_d: number; transfer: number };
export const defaultWheel: Wheel = { wheel_d: 4 * 0.0254, transfer: 0.5 };
export function toSpec(r: Robot, w: Wheel = defaultWheel): Spec {
  const p = r.profile as unknown as Record<string, number> & { drive: Spec["drive"] },
    e = r.equipment,
    a = r.arm;
  return {
    drive: p.drive,
    speed: p.speed,
    accel: p.accel,
    yaw_rate: p.yaw_rate,
    grip: p.grip,
    mass: p.mass,
    intake: e?.intake ?? true,
    intake_edge: e?.intake_edge ?? "Front",
    intake_width: e?.intake_width ?? null,
    intake_height: e?.intake_height ?? null,
    reach: p.intake,
    pickup_ticks: p.pickup_ticks,
    pickup_batch: p.pickup_batch ?? 1,
    capacity: p.capacity,
    transfer_ticks: e?.transfer_ticks ?? 0,
    shooter: e?.shooter ?? true,
    rps: p.launch / (Math.PI * w.wheel_d * w.transfer),
    wheel_d: w.wheel_d,
    transfer: w.transfer,
    elevation: p.elevation,
    fire_ticks: p.fire_ticks,
    lanes: p.lanes ?? 1,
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
/** The robot fields a spec rewrites. Auto aim always follows the shooter. */
export function fromSpec(r: Robot, s: Spec): Partial<Robot> {
  return {
    profile: {
      ...r.profile,
      drive: s.drive,
      speed: s.speed,
      accel: s.accel,
      yaw_rate: s.yaw_rate,
      grip: s.grip,
      mass: s.mass,
      intake: s.reach,
      pickup_ticks: Math.round(s.pickup_ticks),
      pickup_batch: s.pickup_batch > 1 ? Math.round(s.pickup_batch) : undefined,
      capacity: Math.round(s.capacity),
      // Validated range is 0.1-30 m/s.
      launch: Math.min(30, Math.max(0.1, s.rps * Math.PI * s.wheel_d * s.transfer)),
      elevation: s.elevation,
      fire_ticks: Math.max(1, Math.round(s.fire_ticks)),
      // Omitted for one lane so single-lane seasons serialize exactly as before.
      lanes: s.lanes > 1 ? Math.round(s.lanes) : undefined,
    },
    preload: Math.min(r.preload, Math.round(s.capacity)),
    auto_aim: s.shooter,
    equipment: {
      intake: s.intake,
      shooter: s.shooter,
      place: s.arm && s.place,
      climb: s.arm && s.climb,
      intake_edge: s.intake_edge,
      intake_height: s.intake_height,
      intake_width: s.intake_width,
      transfer_ticks: Math.round(s.transfer_ticks),
      elevation_spread: s.elevation_spread,
      shoot_on_move: s.shooter && s.shoot_on_move ? true : undefined,
    },
    arm: s.arm
      ? { reach: s.arm_reach, height: s.arm_height, lift: s.lift, ticks: Math.round(s.arm_ticks) }
      : null,
  };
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
