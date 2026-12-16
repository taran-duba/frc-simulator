// Test support, not app code: the table of validated ranges with the src/model.rs code each one
// comes from, and the boundary cases built from it. fidelity.test.ts runs them through the
// builder's own check; engine-parity.test.ts runs the same cases through the real validator.
import { plainBot, variations, type Draft } from "./fidelity";
import { FIDELITY_RANGE, FIDELITY_TICKS } from "./parameters";
import type { Variation } from "./types";

export type Row = [block: keyof typeof FIDELITY_RANGE, key: string, lo: number, hi: number, source: string, snippet: string];
export const ranges: Row[] = [
  ["drivetrain", "max_force", 10, 5000, "Drivetrain::valid", "(10.0..=5000.).contains(&self.max_force)"],
  ["drivetrain", "free_speed", 0.1, 20, "Drivetrain::valid", "self.free_speed.is_none_or(|v| (0.1..=20.).contains(&v))"],
  ["drivetrain", "reference_mass", 1, 200, "Drivetrain::valid", ".reference_mass.is_none_or(|m| (1.0..=200.).contains(&m))"],
  ["drivetrain", "brake_decel", 0.1, 30, "Drivetrain::valid", "self.brake_decel.is_none_or(|a| (0.1..=30.).contains(&a))"],
  ["drivetrain", "yaw_accel", 0.5, 100, "Drivetrain::valid", "self.yaw_accel.is_none_or(|a| (0.5..=100.).contains(&a))"],
  ["drivetrain", "response_ticks", 0, 50, "Drivetrain::valid", "self.response_ticks.is_none_or(|n| n <= 50)"],
  ["drivetrain", "yaw_response_ticks", 0, 50, "Drivetrain::valid", "self.yaw_response_ticks.is_none_or(|n| n <= 50)"],
  ["reliability", "intake_success", 0, 1, "Reliability::valid", "chance(self.intake_success, 1.)"],
  ["reliability", "place_success", 0, 1, "Reliability::valid", "chance(self.place_success, 1.)"],
  ["reliability", "climb_success", 0, 1, "Reliability::valid", "chance(self.climb_success, 1.)"],
  ["reliability", "jam_chance", 0, 0.5, "Reliability::valid", "chance(self.jam_chance, 0.5)"],
  ["reliability", "shot_speed_sd", 0, 0.2, "Reliability::valid", "chance(self.shot_speed_sd, 0.2)"],
  ["reliability", "shot_yaw_sd", 0, 0.2, "Reliability::valid", "chance(self.shot_yaw_sd, 0.2)"],
  ["reliability", "intake_retry_ticks", 0, 600, "Reliability::valid", "self.intake_retry_ticks.is_none_or(|n| n <= 600)"],
  ["reliability", "recovery_ticks", 0, 1000, "Reliability::valid", "self.recovery_ticks.is_none_or(|n| n <= 1000)"],
  ["reliability", "transfer_delay", 0, 600, "Reliability::valid", ".transfer_delay.as_ref().is_none_or(|v| v.within(0., 600.))"],
  ["reliability", "arm_delay", 0, 600, "Reliability::valid", "self.arm_delay.as_ref().is_none_or(|v| v.within(0., 600.))"],
  ["reliability", "jam_ticks", 1, 1000, "Reliability::valid", "self.jam_ticks.as_ref().is_none_or(|v| v.within(1., 1000.))"],
  ["driver", "reaction_jitter", 0, 50, "DriverProfile::valid", "self.reaction_jitter.is_none_or(|n| n <= 50)"],
  ["driver", "throttle_variation", 0, 0.5, "DriverProfile::valid", ".throttle_variation.is_none_or(|v| (0.0..=0.5).contains(&v))"],
  ["driver", "aim_error", 0, 0.2, "DriverProfile::valid", "self.aim_error.is_none_or(|v| (0.0..=0.2).contains(&v))"],
  ["driver", "align_delay", 0, 300, "DriverProfile::valid", "self.align_delay.as_ref().is_none_or(|v| v.within(0., 300.))"],
  ["driver", "execution", 0.05, 1, "DriverProfile::valid", "self.execution.is_none_or(|v| (0.05..=1.).contains(&v))"],
  ["driver", "reconsider_ticks", 0, 1000, "DriverProfile::valid", "self.reconsider_ticks.is_none_or(|n| n <= 1000)"],
  ["driver", "abandon_ticks", 50, 3000, "DriverProfile::valid", "self.abandon_ticks.is_none_or(|n| (50..=3000).contains(&n))"],
  ["driver", "recovery_ticks", 0, 600, "DriverProfile::valid", "self.recovery_ticks.is_none_or(|n| n <= 600)"],
  ["driver", "congestion_awareness", 0, 1, "DriverProfile::valid", "unit(self.congestion_awareness)"],
  ["driver", "risk", 0, 1, "DriverProfile::valid", "unit(self.risk)"],
  ["bot", "speed_scale", 0.1, 1, "Season::validate E_BOT", "(0.1..=1.).contains(&bot.speed_scale)"],
  ["bot", "reaction_ticks", 1, 50, "Season::validate E_BOT", "(1..=50).contains(&bot.reaction_ticks)"],
  ["bot", "steering_noise", 0, 0.25, "Season::validate E_BOT", "(0.0..=0.25).contains(&bot.steering_noise)"],
  ["equipment", "spinup_ticks", 0, 600, "Season::validate E_EQUIPMENT", "e.spinup_ticks.is_none_or(|n| n <= 600)"],
];
const isVariation = (key: string) => variations.some((v) => v.key === key);
const whole = (block: string, key: string) => FIDELITY_TICKS[block]?.includes(key) ?? false;
/** A draft that is valid apart from the one field under test, set to `v`. */
export function draftWith(block: Row[0], key: string, v: number): Draft {
  const value = isVariation(key) ? ({ Fixed: { value: v } } satisfies Variation) : v;
  if (block === "equipment") return { spinup_ticks: v };
  if (block === "bot") return { bot: { ...plainBot, [key]: v } };
  if (block === "driver") return { bot: plainBot, driver: { [key]: value } };
  if (block === "drivetrain")
    return { drivetrain: { max_force: 400, ...(key === "reference_mass" ? { accel_curve: [[0, 6], [4, 1]] as [number, number][] } : {}), [key]: v } };
  // A jam chance above zero needs a duration (Reliability::valid).
  return { reliability: { ...(key === "jam_chance" ? { jam_ticks: { Fixed: { value: 100 } } } : {}), [key]: value } };
}
/** Boundary and just-out-of-range values with the decision the Rust range implies. */
export function cases([block, key, lo, hi]: Row): [number, boolean][] {
  const step = whole(block, key) ? 1 : Math.max(Math.abs(hi), 1) * 1e-4;
  const out: [number, boolean][] = [
    [lo, true],
    [hi, true],
    [(lo + hi) / 2 - (whole(block, key) ? ((lo + hi) / 2) % 1 : 0), true],
    [hi + step, false],
  ];
  // Whole-tick fields are unsigned in Rust: below zero cannot be stored at all.
  out.push([lo - step, false]);
  if (whole(block, key)) out.push([lo + 0.5, false]);
  return out;
}
