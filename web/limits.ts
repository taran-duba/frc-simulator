// What the season's construction limits say about a robot. Mirrors src/limits.rs; both run the
// cases in tests/fixtures/limits.json. Nothing here names a game.
import type { Spec } from "./library";
import { can, show, type UnitSystem } from "./parameters";
import type { Robot, RobotLimits } from "./types";

export const TYPICAL_BUILD = { bumper: 0.0826, bumper_mass: 6.8, battery_mass: 5.85 };
export type Measure = { key: keyof RobotLimits; what: string; value: number; max: number; source: string; mass: boolean; count: boolean; over: boolean };

/** Every limit the season declares, measured on this robot. */
export function measure(limits: RobotLimits | undefined | null, r: Robot): Measure[] {
  if (!limits) return [];
  const b = r.build ?? TYPICAL_BUILD,
    [l, w, h] = r.profile.size,
    bare = (r.profile.mass as number) - b.battery_mass,
    intake = can.intake(r),
    out = Math.max(intake ? (r.profile.intake as number) : 0, r.arm ? r.arm.reach - l / 2 : 0),
    top = Math.max(h, r.arm ? h / 2 + r.arm.height : 0, intake ? (r.equipment?.intake_height ?? 0) : 0);
  const rows: [Exclude<keyof RobotLimits, "one_side">, string, number][] = [
    ["weight", "Weight without bumpers and battery", bare - b.bumper_mass],
    ["weight_with_bumpers", "Weight with bumpers, without battery", bare],
    ["perimeter", "Frame perimeter", 2 * (l + w) - 8 * b.bumper],
    ["start_height", "Starting height", h],
    ["height", "Height when extended", top],
    // A mechanism behind the bumper face leaves only the bumper, which is exempt.
    ["extension", "Reach past the frame", out > 0 ? out + b.bumper : 0],
    ["bumper", "Bumper thickness", b.bumper],
    ["pieces", "Pieces held", r.profile.capacity as number],
  ];
  return rows.flatMap(([key, what, value]) => {
    const limit = limits[key],
      mass = key.startsWith("weight"),
      count = key === "pieces";
    return limit ? [{ key, what, value, max: limit.max, source: limit.source, mass, count, over: value > limit.max + (count ? 0 : mass ? 0.005 : 0.0005) }] : [];
  });
}
/** A measured value or its limit in the units shown; pieces are a plain count. */
export const text = (v: number, m: Pick<Measure, "mass" | "count">, u: UnitSystem) => (m.count ? String(v) : show(v, m.mass ? "mass" : "length", u));
/** "Starting height: 34 in, limit 30 in (R104)." */
export const sentence = (m: Measure, u: UnitSystem) => `${m.what}: ${text(m.value, m, u)}, limit ${text(m.max, m, u)} (${m.source}).`;
/** The limits a robot breaks, as sentences. */
export const illegal = (limits: RobotLimits | undefined | null, r: Robot, u: UnitSystem) => measure(limits, r).filter((m) => m.over).map((m) => sentence(m, u));

/**
 * The spec with library estimates shortened to what the season allows, and a note per change.
 * `arm` false leaves a scoring arm alone, so a robot built for another game still shows as illegal.
 */
export function trim(s: Spec, limits: RobotLimits | undefined | null, bumper: number, u: UnitSystem, arm = true): { spec: Spec; notes: string[] } {
  const spec = { ...s },
    notes: string[] = [];
  const down = (key: "reach" | "arm_reach" | "arm_height" | "intake_height", max: number, name: string, source: string) => {
    const now = spec[key];
    // Whole millimetres, rounded down, so the stored number is never a hair over.
    const to = Math.max(0, Math.floor(max * 1000) / 1000);
    if (now == null || now <= to) return;
    spec[key] = to;
    notes.push(`${name} shortened from ${show(now, "length", u)} to ${show(to, "length", u)} to meet ${source}.`);
  };
  if (limits?.extension) {
    const out = limits.extension.max - bumper;
    if (s.intake) down("reach", out, "Intake reach", limits.extension.source);
    if (s.arm && (arm || !s.place)) down("arm_reach", s.length / 2 + bumper + out, s.place ? "Arm reach" : "Hook reach", limits.extension.source);
  }
  if (limits?.height) {
    if (s.arm && (arm || !s.place)) down("arm_height", limits.height.max - s.height / 2, s.place ? "Arm height" : "Hook height", limits.height.source);
    if (s.intake && arm) down("intake_height", limits.height.max, "Pickup height", limits.height.source);
  }
  if (limits?.pieces && spec.capacity > Math.floor(limits.pieces.max)) {
    notes.push(`Capacity lowered from ${spec.capacity} to ${Math.floor(limits.pieces.max)} to meet ${limits.pieces.source}.`);
    spec.capacity = Math.floor(limits.pieces.max);
  }
  return { spec, notes };
}

/** A climber's hook set to reach as far as the rules allow: what a team would build. */
export function climberMount(s: Spec, limits: RobotLimits | undefined | null, bumper: number): Spec {
  if (!limits || !s.climb || s.place) return s;
  const half = s.length / 2 + bumper;
  return {
    ...s,
    arm_reach: Math.floor((half + Math.min(0.25, (limits?.extension?.max ?? 1) - bumper)) * 1000) / 1000,
    arm_height: limits?.height ? Math.floor((limits.height.max - s.height / 2) * 1000) / 1000 : Math.max(s.arm_height, 0.5),
  };
}
