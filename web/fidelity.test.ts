import { describe as group, expect, test } from "vitest";
import presetFile from "../data/driver-presets.json";
// The Rust validators themselves, so a range edited there fails here instead of drifting.
import model from "../src/model.rs?raw";
import driverSource from "../src/sim/driver.rs?raw";
import randomSource from "../src/sim/random.rs?raw";
import {
  EDITED,
  REAIM_TICKS,
  accepts,
  armTabCarries,
  calibrationText,
  certainty,
  certaintyText,
  changedPaths,
  countSet,
  describeVariation,
  discarded,
  driverPresets,
  fidelityPatch,
  fields,
  fromShown,
  migrationEffect,
  nominal,
  plainBot,
  presetState,
  problems,
  readDraft,
  reshape,
  rowsOf,
  secondsOf,
  setBot,
  setField,
  settled,
  shownRange,
  ticksOf,
  toForceModel,
  toShown,
  touched,
  variationProblem,
  variations,
  withPreset,
  current,
  withSeconds,
  type Area,
  type Draft,
} from "./fidelity";
import { cases, draftWith, ranges } from "./fidelity.cases";
import { FIDELITY_RANGE, FIDELITY_TICKS } from "./parameters";
import { applied, merge, toSpec } from "./robots";
import type { CalibrationRef, DriverProfile, Robot, Season, Variation } from "./types";

const bundled = import.meta.glob<{ default: Season }>("../seasons/*.json", { eager: true });
const seasons = Object.entries(bundled).map(([path, m]) => ({ name: path.split("/").pop()!, season: m.default }));

// Synthetic robots for these tests. They are not taken from any official season or measurement.
const robot: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 54, speed: 4, accel: 7, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
  },
  equipment: { intake: true, shooter: true, place: true, climb: true, intake_edge: "Front", transfer_ticks: 20, elevation_spread: 0.02 },
  arm: { reach: 0.8, height: 1, lift: 0.4, ticks: 150 },
  bot: { role: "Scorer", speed_scale: 0.92, reaction_ticks: 10, steering_noise: 0 },
  route: [],
  start: [1, 1, 0],
  preload: 8,
};
/** Every opt-in block set, with keys deliberately out of the engine's order. Synthetic. */
const loaded: Robot = {
  ...robot,
  equipment: { ...robot.equipment!, spinup_ticks: 40 },
  drivetrain: { yaw_accel: 20, max_force: 400, response_ticks: 3 },
  reliability: { recovery_ticks: 50, intake_success: 0.9, jam_chance: 0.02, jam_ticks: { Uniform: { min: 50, max: 150 } } },
  driver: { risk: 0.4, label: "Scouted", aim_error: 0.03, align_delay: { Normal: { mean: 30, sd: 5, min: 10, max: 60 } } },
  calibration: { id: "synthetic-profile", hash: "a".repeat(64), status: "Partial", measured: 3, fitted: 1, estimated: 2, defaults: 4, synthetic: true, fingerprint: "b".repeat(64) },
};
const roundTrip = (r: Robot) => merge(r, applied(r, toSpec(r), false, readDraft(r)));

group("legacy robots round trip untouched", () => {
  test("the bundled seasons are the ones on disk", () => {
    // arena.json is the synthetic six-robot season (docs/fidelity/arena-season.md); its robots carry bot policies.
    expect(seasons.map((s) => s.name).sort()).toEqual(["arena.json", "range.json", "relay.json", "slots.json", "sorting.json", "stack.json"]);
  });
  test("applying an unchanged spec and draft leaves every bundled robot byte-identical", () => {
    let robots = 0;
    for (const { name, season } of seasons)
      for (const r of season.robots) {
        robots++;
        // The draft holds exactly the opt-in blocks the stored robot already has (only a bot policy in the bundled seasons).
        expect(readDraft(r), name).toEqual(r.bot ? { bot: r.bot } : {});
        expect(applied(r, toSpec(r), false, readDraft(r)), name).toEqual({});
        expect(JSON.stringify(roundTrip(r)), name).toBe(JSON.stringify(r));
        // The whole season serializes the same too, with the robot replaced the way the app does it.
        expect(JSON.stringify({ ...season, robots: season.robots.map(roundTrip) }), name).toBe(JSON.stringify(season));
      }
    expect(robots).toBeGreaterThanOrEqual(5);
  });
  test("a robot as the engine serializes it, with null for unset options, stays identical and gains no keys", () => {
    for (const { name, season } of seasons)
      for (const r of season.robots) {
        const sent = { equipment: null, allowed_pieces: null, preload_type: null, bot: null, auto_aim: null, arm: null, ...r } as Robot;
        expect(JSON.stringify(roundTrip(sent)), name).toBe(JSON.stringify(sent));
        expect(Object.keys(roundTrip(sent)), name).toEqual(Object.keys(sent));
      }
  });
  test("a robot with every opt-in block round trips without being reordered or rewritten", () => {
    expect(JSON.stringify(roundTrip(loaded))).toBe(JSON.stringify(loaded));
    expect(changedPaths(loaded, readDraft(loaded))).toEqual([]);
    expect(touched(loaded, readDraft(loaded)).size).toBe(0);
  });
  test("a changed spec still carries every fidelity block through", () => {
    const next = merge(loaded, applied(loaded, { ...toSpec(loaded), speed: 3 }, true, readDraft(loaded)));
    expect(next.profile.speed).toBe(3);
    for (const k of ["drivetrain", "reliability", "driver", "calibration", "bot"] as const) expect(next[k]).toEqual(loaded[k]);
    expect(next.equipment!.spinup_ticks).toBe(40);
  });
  test("no optional field is ever written as null or as an undefined-valued key", () => {
    let d = readDraft(loaded);
    for (const f of fields) if (f.block !== "bot") d = setField(d, f.block, f.key, undefined);
    for (const v of variations) d = setField(d, v.block, v.key, undefined);
    const next = merge(loaded, applied(loaded, toSpec(loaded), false, d));
    const bad: string[] = [];
    const walk = (x: unknown, path: string) => {
      if (x === undefined) bad.push(path);
      else if (x && typeof x === "object") for (const [k, v] of Object.entries(x)) walk(v, path + "/" + k);
    };
    walk(next, "");
    expect(bad).toEqual([]);
    expect("reliability" in next).toBe(false);
    expect("driver" in next).toBe(false);
    expect("spinup_ticks" in next.equipment!).toBe(false);
    // Only max_force is left of the drivetrain, which is still the force-limited model.
    expect(next.drivetrain).toEqual({ max_force: 400 });
    expect(JSON.stringify(next)).not.toContain("null");
  });
});

group("drivetrain response model", () => {
  test("migrating prefills peak force as acceleration times weight and writes only the drivetrain", () => {
    const { drivetrain, held } = toForceModel(7, 54);
    expect(drivetrain).toEqual({ max_force: 378 });
    expect(held).toBe(false);
    const d: Draft = { ...readDraft(robot), drivetrain };
    expect(problems(d)).toEqual([]);
    expect(applied(robot, toSpec(robot), false, d)).toEqual({ drivetrain: { max_force: 378 } });
    expect(changedPaths(robot, d)).toEqual(["/drivetrain/max_force"]);
    expect([...touched(robot, d)]).toEqual(["drive"]);
  });
  test("a product outside the validated range is held to it and says so", () => {
    expect(toForceModel(30, 200)).toEqual({ drivetrain: { max_force: 5000 }, held: true });
    expect(toForceModel(0.1, 1)).toEqual({ drivetrain: { max_force: 10 }, held: true });
    expect(toForceModel(6.2, 52.3).drivetrain.max_force).toBe(324.26);
  });
  test("the migration note states how standstill acceleration changes, in either direction", () => {
    // Legacy standstill acceleration is min(accel, grip × 9.81); the force model gives
    // min(F ÷ m, grip × surface grip × 9.81) with F = accel × m (docs/FIDELITY_SPEC.md 2.1).
    expect(migrationEffect(7, 54, 1, 1, "metric")).toBe(", which reproduces today's standstill acceleration setting");
    // Traction binds in both models on a neutral surface: still the same.
    expect(migrationEffect(12, 54, 1, 1, "metric")).toBe(", which reproduces today's standstill acceleration setting");
    // 30 × 200 = 6000 N is held to 5000 N: 25 m/s² where the setting gave 30, with grip 4 so traction does not bind.
    expect(migrationEffect(30, 200, 4, 1, "metric")).toBe(", held to the 5000 N limit, so standstill acceleration becomes 25 m/s² instead of today's 30 m/s²");
    // 0.5 × 10 = 5 N is held up to 10 N: the robot gets faster, not slower.
    expect(migrationEffect(0.5, 10, 1, 1, "metric")).toBe(", held to the 10 N limit, so standstill acceleration becomes 1 m/s² instead of today's 0.50 m/s²");
    // Held, but traction binds either way.
    expect(migrationEffect(30, 200, 1, 1, "metric")).toBe(", held to the 5000 N limit, so standstill acceleration stays 9.8 m/s²");
    // A season surface grip below 1 lowers the traction limit the force model uses.
    expect(migrationEffect(12, 54, 1, 0.8, "metric")).toBe(
      ", but this season's surface grip (×0.80) moves the traction limit, so standstill acceleration becomes 7.8 m/s² instead of today's 9.8 m/s²",
    );
    // Where traction does not bind, the surface changes nothing.
    expect(migrationEffect(5, 54, 1, 0.8, "metric")).toBe(", which reproduces today's standstill acceleration setting");
  });
  test("rounding peak force to 0.01 N is not blamed on the season's surface grip (final review web-3)", () => {
    // 120 lb = 54.43 kg: 6 × 54.43… = 326.5866… N is stored as 326.59 N, so F ÷ m differs from
    // the setting by about 6e-5 m/s². That is rounding, not the surface, which is neutral here.
    const reproduces = ", which reproduces today's standstill acceleration setting";
    expect(migrationEffect(6, 120 / 2.20462, 1.1, 1, "imperial")).toBe(reproduces);
    expect(migrationEffect(8.637, 54.998074, 1.1, 1, "imperial")).toBe(reproduces);
    expect(migrationEffect(6, 120 / 2.20462, 1.1, 1, "metric")).toBe(reproduces);
    // An odd mass with traction binding in both models on a neutral surface: still the same.
    expect(migrationEffect(12, 54.987, 1, 1, "metric")).toBe(reproduces);
    // A real surface change on the same odd mass is still named, with two different numbers.
    expect(migrationEffect(12, 120 / 2.20462, 1, 0.8, "metric")).toBe(
      ", but this season's surface grip (×0.80) moves the traction limit, so standstill acceleration becomes 7.8 m/s² instead of today's 9.8 m/s²",
    );
    // A held force on an odd mass: the hold is a real change (5.50 N raised to 10 N) and is named.
    expect(migrationEffect(0.1, 54.987, 1, 1, "metric")).toBe(", held to the 10 N limit, so standstill acceleration becomes 0.18 m/s² instead of today's 0.10 m/s²");
    // A product that rounds to 9.99 N is raised by one rounding step to 10 N: no visible change.
    expect(migrationEffect(9.99 / 54.987, 54.987, 1, 1, "metric")).toBe(", held to the 10 N limit, so standstill acceleration stays 0.18 m/s²");
    // The note never prints the same number twice as a change, whatever the mass and surface.
    for (const mass of [20.003, 54.43108, 61.2345, 77.77777])
      for (const accel of [0.7, 3.3333, 6, 8.637, 11.1])
        for (const surface of [1, 0.9999, 1.0001, 0.8])
          for (const u of ["metric", "imperial"] as const) {
            const m = /becomes (.+) instead of today's (.+)$/.exec(migrationEffect(accel, mass, 1.1, surface, u));
            if (m) expect(m[1], `${accel} ${mass} ${surface} ${u}`).not.toBe(m[2]);
          }
  });
  test("a held force is not blamed for what the season's surface grip does (final review web-3, review)", () => {
    // 30 × 200 = 6000 N is held to 5000 N (25 m/s²), but grip 1 caps both models at traction:
    // holding the force changes nothing, the 0.8 surface grip moves 9.81 to 7.85 m/s².
    expect(migrationEffect(30, 200, 1, 0.8, "metric")).toBe(
      ", held to the 5000 N limit, but this season's surface grip (×0.80) moves the traction limit, so standstill acceleration becomes 7.8 m/s² instead of today's 9.8 m/s²",
    );
    // Grip 3: the hold alone gives min(25, 29.43) = 25, the surface then gives min(25, 23.54).
    // Both causes act and both are named.
    expect(migrationEffect(30, 200, 3, 0.8, "metric")).toBe(
      ", held to the 5000 N limit, and this season's surface grip (×0.80) moves the traction limit, so standstill acceleration becomes 23.5 m/s² instead of today's 29.4 m/s²",
    );
    // Held with traction not binding: only the hold is named (unchanged wording).
    expect(migrationEffect(30, 200, 4, 0.9, "metric")).toBe(", held to the 5000 N limit, so standstill acceleration becomes 25 m/s² instead of today's 30 m/s²");
  });
  test("a surface grip near 1 is never printed as ×1 when the note says it moved something (final review web-3, review)", () => {
    // Traction binds (11.1 > 1.1 × 9.81); 1.0001 moves the cap by about 1e-3 m/s², beyond
    // rounding (0.01 N ÷ 54.4 kg = 2e-4) but below display precision.
    expect(migrationEffect(11.1, 54.43108, 1.1, 1.0001, "metric")).toBe(
      ", which keeps today's standstill acceleration setting to the precision shown (this season's surface grip (×1.0001) moves the traction limit very slightly)",
    );
    expect(migrationEffect(11.1, 54.43108, 1.1, 0.9999, "metric")).toBe(
      ", which keeps today's standstill acceleration setting to the precision shown (this season's surface grip (×0.9999) moves the traction limit very slightly)",
    );
    for (const mass of [20.003, 54.43108, 77.77777, 200])
      for (const accel of [0.1, 3.3333, 11.1, 30])
        for (const grip of [0.1, 1.1, 3])
          for (const surface of [0.2, 0.9999, 1, 1.0001, 1.5]) {
            const note = migrationEffect(accel, mass, grip, surface, "metric");
            expect(note, `${accel} ${mass} ${grip} ${surface}`).not.toMatch(/×1(\.0+)? /);
            // The surface is named only when it is not neutral.
            if (surface === 1) expect(note).not.toMatch(/surface grip/);
          }
  });
  test("switching back removes the drivetrain key and restores the stored robot exactly", () => {
    const forced = merge(robot, applied(robot, toSpec(robot), false, { ...readDraft(robot), drivetrain: toForceModel(7, 54).drivetrain }));
    expect(forced.drivetrain).toEqual({ max_force: 378 });
    const { drivetrain: _, ...legacy } = readDraft(forced);
    const patch = applied(forced, toSpec(forced), false, legacy);
    expect(Object.keys(patch)).toEqual(["drivetrain"]);
    expect(patch.drivetrain).toBeUndefined();
    const back = merge(forced, patch);
    expect("drivetrain" in back).toBe(false);
    expect(JSON.stringify(back)).toBe(JSON.stringify(robot));
  });
  test("the confirmation names everything that would be discarded", () => {
    expect(discarded({ max_force: 378 }, "metric")).toEqual(["peak force 378 N"]);
    expect(
      discarded({ max_force: 400, free_speed: 5, brake_decel: 9, yaw_accel: 20, response_ticks: 4, yaw_response_ticks: 2, accel_curve: [[0, 6], [4, 1]], reference_mass: 50 }, "metric"),
    ).toEqual([
      "peak force 400 N",
      "free speed 5 m/s",
      "braking 9 m/s²",
      "yaw acceleration 20 rad/s²",
      "response delay 0.04 s",
      "turn response delay 0.02 s",
      "the fitted acceleration curve (2 points) from its calibration profile",
    ]);
  });
  test("force-model fields are set and cleared one at a time, and never start a drivetrain", () => {
    expect(setField(readDraft(robot), "drivetrain", "free_speed", 5)).toEqual(readDraft(robot));
    let d: Draft = { ...readDraft(robot), drivetrain: { max_force: 378 } };
    d = setField(d, "drivetrain", "response_ticks", 4);
    d = setField(d, "drivetrain", "free_speed", 5.5);
    expect(d.drivetrain).toEqual({ max_force: 378, response_ticks: 4, free_speed: 5.5 });
    // Stored in the engine's own key order.
    expect(JSON.stringify(applied(robot, toSpec(robot), false, d).drivetrain)).toBe('{"max_force":378,"free_speed":5.5,"response_ticks":4}');
    expect(setField(d, "drivetrain", "free_speed", undefined).drivetrain).toEqual({ max_force: 378, response_ticks: 4 });
  });
});

group("reliability groups", () => {
  const owned: Record<string, string[]> = {
    intake: ["intake_success", "intake_retry_ticks"],
    storage: ["transfer_delay", "recovery_ticks"],
    shooter: ["spinup_ticks", "jam_chance", "jam_ticks", "shot_speed_sd", "shot_yaw_sd"],
    arm: ["place_success", "arm_delay"],
    endgame: ["climb_success"],
  };
  test("each mechanism tab owns exactly its fields, and recovery time appears once", () => {
    for (const [area, keys] of Object.entries(owned)) expect(rowsOf(area as Area, true).map((f) => f.key), area).toEqual(keys);
    expect(rowsOf("drive", true)).toEqual([]);
    expect(rowsOf("driver", true)).toEqual([]);
    // Climb-only seasons hide the Arm tab; the Endgame tab then carries the arm's delay.
    expect(rowsOf("endgame", false).map((f) => f.key)).toEqual(["climb_success", "arm_delay"]);
    const all = Object.values(owned).flat();
    expect(new Set(all).size).toBe(all.length);
    expect(all.filter((k) => k === "recovery_ticks")).toHaveLength(1);
    // Every reliability field of the contract is owned by some tab.
    expect([...all].filter((k) => k !== "spinup_ticks").sort()).toEqual(Object.keys(FIDELITY_RANGE.reliability).sort());
  });
  test("the extra arm time goes on the Arm tab only for a placing arm in a placing season", () => {
    expect(armTabCarries(true, { arm: true, place: true })).toBe(true);
    // An arm that only climbs, in a season that has placement stations: the Arm tab shows None.
    expect(armTabCarries(true, { arm: true, place: false })).toBe(false);
    expect(armTabCarries(false, { arm: true, place: true })).toBe(false);
    expect(rowsOf("endgame", armTabCarries(true, { arm: true, place: false })).map((f) => f.key)).toContain("arm_delay");
  });
  test("an untouched group writes nothing", () => {
    for (const area of Object.keys(owned)) {
      expect(countSet(readDraft(robot), area as Area, true), area).toBe(0);
      expect(applied(robot, toSpec(robot), false, readDraft(robot)), area).toEqual({});
    }
  });
  test("each group writes exactly its own fields", () => {
    for (const [area, keys] of Object.entries(owned)) {
      let d = readDraft(robot);
      for (const row of rowsOf(area as Area, true))
        d = setField(d, row.block, row.key, "kind" in row ? row.start : ({ Fixed: { value: row.start } } satisfies Variation));
      expect(problems(d), area).toEqual([]);
      expect(countSet(d, area as Area, true), area).toBe(keys.length);
      const patch = applied(robot, toSpec(robot), false, d),
        written = [...Object.keys(patch.reliability ?? {}), ...(patch.equipment && "spinup_ticks" in patch.equipment ? ["spinup_ticks"] : [])];
      expect(written.sort(), area).toEqual([...keys].sort());
      expect(Object.keys(patch).sort(), area).toEqual(area === "shooter" ? ["equipment", "reliability"] : ["reliability"]);
      expect([...touched(robot, d)], area).toEqual([area]);
      // The rest of the equipment block is carried through untouched.
      if (patch.equipment) expect({ ...patch.equipment, spinup_ticks: undefined }).toEqual({ ...robot.equipment, spinup_ticks: undefined });
    }
  });
  test("clearing every field removes robot.reliability entirely", () => {
    let d = readDraft(loaded);
    expect(d.reliability).toBeDefined();
    for (const key of Object.keys(FIDELITY_RANGE.reliability)) d = setField(d, "reliability", key, undefined);
    expect("reliability" in d).toBe(false);
    const patch = applied(loaded, toSpec(loaded), false, d);
    expect(Object.keys(patch)).toEqual(["reliability"]);
    expect("reliability" in merge(loaded, patch)).toBe(false);
  });
  test("spin-up time on a robot without an equipment block writes the block the spec sheet would", () => {
    const bare: Robot = { ...robot, equipment: null, arm: null };
    const patch = applied(bare, toSpec(bare), false, setField(readDraft(bare), "equipment", "spinup_ticks", 30));
    expect(patch.equipment).toMatchObject({ shooter: true, intake: true, spinup_ticks: 30, transfer_ticks: 0 });
    // Clearing it again on a robot that has a block removes only that key.
    const set = merge(robot, applied(robot, toSpec(robot), false, setField(readDraft(robot), "equipment", "spinup_ticks", 30)));
    expect(set.equipment).toEqual({ ...robot.equipment, spinup_ticks: 30 });
    const cleared = merge(set, applied(set, toSpec(set), false, setField(readDraft(set), "equipment", "spinup_ticks", undefined)));
    expect(JSON.stringify(cleared)).toBe(JSON.stringify(robot));
  });
  test("a jam chance needs a jam duration, and the reason is given", () => {
    const d = setField(readDraft(robot), "reliability", "jam_chance", 0.05);
    expect(problems(d).map((p) => [p.area, p.path, p.reason])).toEqual([
      ["shooter", "/reliability/jam_ticks", "Set a jam duration. The engine needs one when the jam chance is above zero."],
    ]);
    expect(problems(setField(d, "reliability", "jam_ticks", { Fixed: { value: 100 } }))).toEqual([]);
    // A zero chance needs none.
    expect(problems(setField(readDraft(robot), "reliability", "jam_chance", 0))).toEqual([]);
  });
});

group("variation editor", () => {
  test("seconds become whole ticks and back", () => {
    expect([ticksOf(0), ticksOf(0.07), ticksOf(0.29), ticksOf(1.004), ticksOf(1.006), ticksOf(6)]).toEqual([0, 7, 29, 100, 101, 600]);
    expect([secondsOf(7), secondsOf(29), secondsOf(100), secondsOf(1)]).toEqual([0.07, 0.29, 1, 0.01]);
    for (let t = 0; t <= 1000; t++) expect(ticksOf(secondsOf(t))).toBe(t);
  });
  test("editing one number converts only that number and keeps the shape", () => {
    const fitted: Variation = { Normal: { mean: 30.5, sd: 4.25, min: 10, max: 60 } };
    expect(withSeconds(fitted, "max", 0.9)).toEqual({ Normal: { mean: 30.5, sd: 4.25, min: 10, max: 90 } });
    expect(withSeconds({ Uniform: { min: 40, max: 120 } }, "min", 0.255)).toEqual({ Uniform: { min: 26, max: 120 } });
    expect(withSeconds({ Fixed: { value: 0 } }, "value", 1.5)).toEqual({ Fixed: { value: 150 } });
  });
  test("the nominal value is the fixed value, the midpoint or the mean", () => {
    expect(nominal({ Fixed: { value: 80 } })).toBe(80);
    expect(nominal({ Uniform: { min: 40, max: 120 } })).toBe(80);
    expect(nominal({ Normal: { mean: 30, sd: 5, min: 10, max: 60 } })).toBe(30);
  });
  test("the distribution is stated outright with its numbers and nominal value", () => {
    expect(describeVariation({ Fixed: { value: 80 } })).toBe("always 0.80 s, no variation");
    expect(describeVariation({ Uniform: { min: 40, max: 120 } })).toBe("nominal 0.80 s · any time from 0.40 s to 1.20 s, equally likely");
    expect(describeVariation({ Normal: { mean: 30, sd: 5, min: 10, max: 60 } })).toBe(
      "nominal 0.30 s · bell curve with standard deviation 0.05 s, cut off at 0.10 s and 0.60 s",
    );
  });
  test("changing the kind keeps the nominal value and the limits", () => {
    const u: Variation = { Uniform: { min: 40, max: 120 } };
    expect(reshape(u, "Uniform")).toBe(u);
    expect(reshape(u, "Fixed")).toEqual({ Fixed: { value: 80 } });
    expect(reshape(u, "Normal")).toEqual({ Normal: { mean: 80, sd: 0, min: 40, max: 120 } });
    expect(reshape({ Fixed: { value: 100 } }, "Uniform")).toEqual({ Uniform: { min: 100, max: 100 } });
    expect(reshape({ Normal: { mean: 30, sd: 5, min: 10, max: 60 } }, "Uniform")).toEqual({ Uniform: { min: 10, max: 60 } });
    for (const kind of ["Fixed", "Uniform", "Normal"] as const) expect(variationProblem(reshape(u, kind), [0, 600]), kind).toBeNull();
  });
  // Variation::within(lo, hi) in src/model.rs: min >= lo && max <= hi && min <= max, and for
  // Normal: sd >= 0, sd finite, mean inside [min, max].
  const within: [string, Variation, readonly [number, number], boolean][] = [
    ["fixed at the low end", { Fixed: { value: 0 } }, [0, 600], true],
    ["fixed at the high end", { Fixed: { value: 600 } }, [0, 600], true],
    ["fixed just below", { Fixed: { value: -0.01 } }, [0, 600], false],
    ["fixed just above", { Fixed: { value: 600.01 } }, [0, 600], false],
    ["fixed below a non-zero floor", { Fixed: { value: 0.99 } }, [1, 1000], false],
    ["fixed at a non-zero floor", { Fixed: { value: 1 } }, [1, 1000], true],
    ["fixed not a number", { Fixed: { value: NaN } }, [0, 600], false],
    ["uniform across the whole range", { Uniform: { min: 0, max: 600 } }, [0, 600], true],
    ["uniform with equal ends", { Uniform: { min: 50, max: 50 } }, [0, 600], true],
    ["uniform reversed", { Uniform: { min: 51, max: 50 } }, [0, 600], false],
    ["uniform low end out", { Uniform: { min: -1, max: 50 } }, [0, 600], false],
    ["uniform high end out", { Uniform: { min: 0, max: 601 } }, [0, 600], false],
    ["uniform infinite", { Uniform: { min: 0, max: Infinity } }, [0, 600], false],
    ["normal well formed", { Normal: { mean: 30, sd: 5, min: 10, max: 60 } }, [0, 300], true],
    ["normal mean on the minimum", { Normal: { mean: 10, sd: 5, min: 10, max: 60 } }, [0, 300], true],
    ["normal mean on the maximum", { Normal: { mean: 60, sd: 5, min: 10, max: 60 } }, [0, 300], true],
    ["normal mean below the minimum", { Normal: { mean: 9.9, sd: 5, min: 10, max: 60 } }, [0, 300], false],
    ["normal mean above the maximum", { Normal: { mean: 60.1, sd: 5, min: 10, max: 60 } }, [0, 300], false],
    ["normal zero spread", { Normal: { mean: 30, sd: 0, min: 10, max: 60 } }, [0, 300], true],
    ["normal negative spread", { Normal: { mean: 30, sd: -0.1, min: 10, max: 60 } }, [0, 300], false],
    ["normal infinite spread", { Normal: { mean: 30, sd: Infinity, min: 10, max: 60 } }, [0, 300], false],
    ["normal spread not a number", { Normal: { mean: 30, sd: NaN, min: 10, max: 60 } }, [0, 300], false],
    ["normal limit out of range", { Normal: { mean: 30, sd: 5, min: 10, max: 301 } }, [0, 300], false],
    ["normal reversed limits", { Normal: { mean: 30, sd: 5, min: 60, max: 10 } }, [0, 300], false],
  ];
  test.each(within)("Variation::within: %s", (_, v, range, ok) => {
    expect(variationProblem(v, range) === null).toBe(ok);
  });
  test("a rejected variation says why, in seconds", () => {
    expect(variationProblem({ Uniform: { min: 51, max: 50 } }, [0, 600])).toBe("the minimum (0.51 s) is above the maximum (0.50 s)");
    expect(variationProblem({ Fixed: { value: 700 } }, [0, 600])).toBe("must stay between 0.00 s and 6.00 s");
    expect(variationProblem({ Normal: { mean: 5, sd: 1, min: 10, max: 60 } }, [0, 300])).toBe("the mean (0.05 s) must lie between the minimum and the maximum");
    expect(variationProblem({ Normal: { mean: 30, sd: -1, min: 10, max: 60 } }, [0, 300])).toBe("the standard deviation cannot be negative");
  });
});

group("number boxes store what they show", () => {
  test("percentages, angles and seconds convert both ways at the shown precision", () => {
    const f = (block: string, key: string) => fields.find((x) => x.block === block && x.key === key)!;
    expect(fromShown(f("reliability", "intake_success"), 97.5, "imperial")).toBe(0.975);
    expect(toShown(f("reliability", "intake_success"), 0.975, "imperial")).toBe(97.5);
    expect(fromShown(f("reliability", "intake_retry_ticks"), 0.357, "metric")).toBe(36);
    expect(toShown(f("reliability", "intake_retry_ticks"), 36, "metric")).toBe(0.36);
    const yaw = f("reliability", "shot_yaw_sd");
    expect(toShown(yaw, fromShown(yaw, 3.5, "metric"), "metric")).toBe(3.5);
    expect(fromShown(f("drivetrain", "free_speed"), 16.4, "imperial")).toBeCloseTo(16.4 / 3.28084, 9);
    expect(fromShown(f("drivetrain", "response_ticks"), 0.125, "metric")).toBe(13);
  });
  test("every limit, typed as shown, is stored inside the engine's range in both unit systems", () => {
    for (const f of fields)
      for (const u of ["imperial", "metric"] as const) {
        const [lo, hi] = shownRange(f, u);
        for (const typed of [lo, hi]) expect(accepts(f.block, f.key, fromShown(f, typed, u)), `${f.block}.${f.key} ${typed} ${u}`).toBe(true);
      }
  });
  test("a newly set field starts inside its range, at the value that behaves like unset where one exists", () => {
    for (const f of fields.filter((x) => x.key !== "brake_decel")) expect(accepts(f.block, f.key, f.start), f.key).toBe(true);
    const start = (key: string) => fields.find((x) => x.block === "reliability" && x.key === key)!.start;
    expect([start("intake_success"), start("place_success"), start("climb_success")]).toEqual([1, 1, 1]);
    expect([start("jam_chance"), start("shot_speed_sd"), start("shot_yaw_sd"), start("intake_retry_ticks"), start("recovery_ticks")]).toEqual([0, 0, 0, 0, 0]);
    for (const v of variations) expect(variationProblem({ Fixed: { value: v.start } }, FIDELITY_RANGE[v.block][v.key as never]), v.key).toBeNull();
  });
});

group("bot policy and driver presets", () => {
  test("the presets are the file's, with its uncalibrated labels", () => {
    expect(driverPresets.map((p) => p.label)).toEqual(["Developing (uncalibrated)", "Experienced (uncalibrated)", "Elite (uncalibrated)"]);
    expect(driverPresets).toHaveLength(presetFile.presets.length);
  });
  test("a preset fills the bot and driver values exactly as the file has them", () => {
    for (const filed of presetFile.presets) {
      const d = withPreset(readDraft(robot), filed.id),
        next = merge(robot, applied(robot, toSpec(robot), false, d));
      expect(next.bot, filed.id).toEqual({ role: "Scorer", ...filed.bot });
      expect(next.driver, filed.id).toEqual(filed.driver);
      expect(next.driver!.label, filed.id).toBe(filed.label);
      expect(problems(d), filed.id).toEqual([]);
      expect(presetState(d), filed.id).toMatchObject({ edited: false, preset: { id: filed.id } });
      // The preset object itself is never shared with the draft.
      expect(d.driver).not.toBe(driverPresets.find((p) => p.id === filed.id)!.driver);
    }
  });
  test("aim error is labelled a standard deviation, not a bound (final review web-4)", () => {
    // The engine draws offset = aim_error × N(0, 1) (src/sim/driver.rs `aim`), so about a third
    // of attempts land beyond ±aim_error.
    const aim = fields.find((f) => f.block === "driver" && f.key === "aim_error")!;
    expect(aim.hint).toBe("per attempt, standard deviation");
    const shown = aim.explain((5 * Math.PI) / 180, "imperial");
    expect(shown).not.toMatch(/within about/);
    // The redraw time is the engine's own constant.
    expect(driverSource).toContain(`pub const REAIM: u32 = ${REAIM_TICKS};`);
    expect(shown).toBe(
      "heading error is typically within ±5 deg (one standard deviation); about 33% of attempts are off by more and about 4% by more than ±10 deg. Each attempt holds its error, redrawn every 3 s while the attempt lasts",
    );
  });
  test("the stated aim error tail shares are those of the engine's normal draw (final review web-4, review)", () => {
    // random::normal is (sum of six uniforms − 3) × √2. Its tails, from the Irwin–Hall CDF
    // F(x) = Σ_k (−1)^k C(6, k) (x − k)^6 ÷ 6!, independent of the explanation text.
    expect(randomSource).toMatch(/\(0\.\.6u32\)[\s\S]*\(sum - 3\.\) \* std::f32::consts::SQRT_2/);
    const f = (n: number): number => (n <= 1 ? 1 : n * f(n - 1)),
      c = (n: number, k: number) => f(n) / (f(k) * f(n - k)),
      cdf = (x: number) => {
        let s = 0;
        for (let k = 0; k <= Math.floor(x); k++) s += (-1) ** k * c(6, k) * (x - k) ** 6;
        return s / f(6);
      },
      beyond = (z: number) => 2 * (1 - cdf(3 + z / Math.SQRT2));
    const shown = fields.find((f) => f.block === "driver" && f.key === "aim_error")!.explain(0.1, "metric");
    const [, one, two] = /about (\d+)% of attempts are off by more and about (\d+)% by more/.exec(shown)!;
    // Each stated share is the exact share rounded to a whole percent.
    expect(Number(one)).toBe(Math.round(100 * beyond(1)));
    expect(Number(two)).toBe(Math.round(100 * beyond(2)));
  });
  test("a preset keeps the robot's role", () => {
    const defender = { ...readDraft(robot), bot: { ...robot.bot!, role: "Defender" as const } };
    expect(withPreset(defender, "elite").bot!.role).toBe("Defender");
  });
  test("a profile saved before presets paced the match takes its preset's pacing; one that says either way keeps it", () => {
    const filed = presetFile.presets[2];
    const { pacing: _, ...old } = filed.driver;
    expect(filed.driver.pacing).toBe(true);
    expect(current(old as DriverProfile)).toEqual(filed.driver);
    // Edited numbers still carry the preset's name, so they are brought up to date too.
    expect(current({ ...old, risk: 0.1, label: filed.label + EDITED } as DriverProfile)!.pacing).toBe(true);
    expect(current({ ...old, pacing: false } as DriverProfile)!.pacing).toBe(false);
    expect(current({ risk: 0.4 })).toEqual({ risk: 0.4 });
    expect(current(undefined)).toBeUndefined();
    // The builder's switch stores off as false, so loading does not switch it back on.
    const off = setField({ bot: plainBot, driver: filed.driver as DriverProfile }, "driver", "pacing", false);
    expect(off.driver!.pacing).toBe(false);
    expect(readDraft({ driver: settled(off).driver } as Robot).driver!.pacing).toBe(false);
  });
  test("presets use the corrected driver rules, and a robot saved from one before that takes them without counting as edited", () => {
    for (const p of presetFile.presets) expect(p.driver.rules).toBe(2);
    const filed = presetFile.presets[1];
    const { rules: _, ...old } = filed.driver;
    expect(current(old as DriverProfile)).toEqual(filed.driver);
    expect(current({ ...old, rules: 1 } as DriverProfile)!.rules).toBe(1);
    const saved = readDraft({ ...robot, bot: { ...robot.bot!, ...filed.bot }, driver: old } as Robot);
    expect(saved.driver!.rules).toBe(2);
    expect(presetState(saved)).toMatchObject({ edited: false });
    expect(current<DriverProfile>({ risk: 0.4 }).rules).toBeUndefined();
  });
  test("editing a value marks the label, and restoring it clears the mark", () => {
    const d = withPreset(readDraft(robot), "experienced"),
      filed = presetFile.presets[1];
    const edited = setField(d, "driver", "aim_error", 0.05);
    expect(edited.driver!.label).toBe(filed.label + EDITED);
    expect(presetState(edited)).toMatchObject({ edited: true, preset: { id: "experienced" } });
    expect(setField(edited, "driver", "aim_error", filed.driver.aim_error).driver!.label).toBe(filed.label);
    // A bot number the preset set counts too.
    const slower = setField(d, "bot", "speed_scale", 0.5);
    expect(slower.driver!.label).toBe(filed.label + EDITED);
    // The role is not part of a preset.
    expect(setField(d, "bot", "role", "Defender").driver!.label).toBe(filed.label);
    // Clearing a field is an edit as well.
    expect(setField(d, "driver", "risk", undefined).driver!.label).toBe(filed.label + EDITED);
    expect(problems(edited)).toEqual([]);
  });
  test("no driver profile removes robot.driver and leaves the bot numbers", () => {
    const withProfile = merge(robot, applied(robot, toSpec(robot), false, withPreset(readDraft(robot), "developing")));
    const { driver: _, ...none } = readDraft(withProfile);
    const next = merge(withProfile, applied(withProfile, toSpec(withProfile), false, none));
    expect("driver" in next).toBe(false);
    expect(next.bot).toEqual(withProfile.bot);
  });
  test("a driver profile needs a bot policy", () => {
    const noBot = setBot(readDraft(robot), false);
    expect(withPreset(noBot, "elite")).toEqual(noBot);
    expect(problems({ driver: { risk: 0.5 } }).map((p) => p.reason)).toEqual(["A driver profile needs a bot policy. The engine rejects one on a robot without it."]);
    // Switching the policy off takes the profile with it.
    const off = setBot(withPreset(readDraft(robot), "elite"), false);
    expect(off).toEqual({});
    expect(Object.keys(applied(robot, toSpec(robot), false, off))).toEqual(["bot"]);
    expect("bot" in merge(robot, applied(robot, toSpec(robot), false, off))).toBe(false);
  });
  test("switching a policy on starts from the plain policy and is valid", () => {
    const on = setBot({}, true);
    expect(on.bot).toEqual({ role: "Scorer", speed_scale: 1, reaction_ticks: 1, steering_noise: 0 });
    expect(on.bot).toEqual(plainBot);
    expect(problems(on)).toEqual([]);
    expect(setBot(readDraft(robot), true).bot).toBe(robot.bot);
  });
  test("a driver profile left with only its label is removed", () => {
    let d: Draft = { ...readDraft(robot), driver: { label: "Scouted", risk: 0.4 } };
    d = setField(d, "driver", "risk", undefined);
    expect("driver" in d).toBe(false);
  });
});

group("nominal, uncertain and calibration labels", () => {
  test("nominal without reliability or a driver profile, otherwise uncertain with what is on", () => {
    expect(certainty(robot)).toEqual({ label: "Nominal", on: [] });
    expect(certaintyText(robot)).toBe("Nominal");
    expect(certaintyText({ reliability: { intake_success: 0.9 } })).toBe("Uncertain · mechanism reliability");
    expect(certaintyText({ driver: { risk: 0.5 } })).toBe("Uncertain · driver profile");
    expect(certaintyText(loaded)).toBe("Uncertain · mechanism reliability, driver profile");
    // A force-limited drivetrain, a bot policy and a spin-up time are nominal settings.
    const plainer: Robot = { ...robot, drivetrain: { max_force: 378 }, equipment: { ...robot.equipment!, spinup_ticks: 40 } };
    expect(certaintyText(plainer)).toBe("Nominal");
  });
  const ref = (status: CalibrationRef["status"], counts: [number, number, number, number], synthetic?: boolean): CalibrationRef => ({
    id: "synthetic-profile", hash: "a".repeat(64), fingerprint: "b".repeat(64), status,
    measured: counts[0], fitted: counts[1], estimated: counts[2], defaults: counts[3], ...(synthetic ? { synthetic } : {}),
  });
  test("the four stored statuses and the absent reference", () => {
    expect(calibrationText(undefined)).toBe("Uncalibrated · builder values");
    expect(calibrationText(null)).toBe("Uncalibrated · builder values");
    expect(calibrationText(ref("Uncalibrated", [0, 0, 0, 6]))).toBe("Uncalibrated · 0 measured, 0 fitted, 0 estimated, 6 default");
    expect(calibrationText(ref("Estimated", [0, 0, 4, 2]))).toBe("Estimated · 0 measured, 0 fitted, 4 estimated, 2 default");
    expect(calibrationText(ref("Partial", [3, 1, 2, 4]))).toBe("Partial · 3 measured, 1 fitted, 2 estimated, 4 default");
    expect(calibrationText(ref("Calibrated", [5, 2, 0, 0]))).toBe("Calibrated · 5 measured, 2 fitted, 0 estimated, 0 default");
    expect(calibrationText(ref("Partial", [3, 1, 2, 4], true))).toBe("Partial · 3 measured, 1 fitted, 2 estimated, 4 default · synthetic");
  });
  test("Calibrated is shown only when the stored status says so", () => {
    // All-measured counts with a lower stored status are not upgraded.
    expect(calibrationText(ref("Partial", [9, 0, 0, 0]))).not.toContain("Calibrated");
    expect(calibrationText(ref("Estimated", [9, 9, 0, 0]))).toMatch(/^Estimated/);
    expect(calibrationText({ ...ref("Partial", [1, 0, 0, 0]), status: "Verified" as never })).toMatch(/^Uncalibrated/);
    for (const r of [robot, { ...loaded, calibration: undefined }]) expect(calibrationText(r.calibration)).toBe("Uncalibrated · builder values");
  });
});

// Validation parity. Every range below is listed with the src/model.rs code it comes from; the
// snippet must still be in the Rust source (compared with whitespace removed), and the builder's
// own check must accept both ends and refuse just outside them.
const squeezed = model.replace(/\s+/g, "");
group("validation parity with src/model.rs", () => {
  test("the listed ranges are the ones in the Rust source and in FIDELITY_RANGE", () => {
    expect(squeezed).toContain("letunit=|v:Option<f32>|v.is_none_or(|v|(0.0..=1.).contains(&v));");
    expect(squeezed).toContain("letchance=|p:Option<f32>,hi:f32|p.is_none_or(|p|(0.0..=hi).contains(&p));");
    for (const [block, key, lo, hi, source, snippet] of ranges) {
      expect(squeezed, `${source}: ${snippet}`).toContain(snippet.replace(/\s+/g, ""));
      expect((FIDELITY_RANGE[block] as Record<string, readonly number[]>)[key], `${block}.${key}`).toEqual([lo, hi]);
    }
    // Nothing in FIDELITY_RANGE is left out of the table.
    const listed = ranges.map(([b, k]) => `${b}.${k}`).sort();
    expect(listed).toEqual(Object.entries(FIDELITY_RANGE).flatMap(([b, m]) => Object.keys(m).map((k) => `${b}.${k}`)).sort());
  });
  test("the whole-tick fields are the u32 fields of the Rust records", () => {
    for (const [block, keys] of Object.entries(FIDELITY_TICKS))
      for (const key of keys) expect(squeezed, `${block}.${key}`).toMatch(new RegExp(`${key}:(Option<u32>|u32)`));
  });
  test.each(ranges)("%s.%s accepts %d to %d and refuses just outside (%s)", (...row) => {
    const [block, key] = row;
    for (const [v, ok] of cases(row)) {
      const found = problems(draftWith(block, key, v));
      expect(found.length === 0, `${block}.${key} = ${v}`).toBe(ok);
      if (!ok) {
        // The refusal names the field and gives a reason a person can act on.
        expect(found[0].path, `${block}.${key} = ${v}`).toBe(`/${block}/${key}`);
        expect(found[0].reason.length).toBeGreaterThan(10);
      }
    }
  });
  test("cross-field rules of the Rust validators", () => {
    const curve = (points: [number, number][], reference_mass: number | null = 50): Draft => ({
      drivetrain: { max_force: 400, accel_curve: points, ...(reference_mass === null ? {} : { reference_mass }) },
    });
    const ok = (d: Draft) => problems(d).length === 0;
    // Drivetrain::valid: curve and reference mass together, 2 to 16 points from rest, ascending, in range.
    expect(ok(curve([[0, 6], [4, 1]]))).toBe(true);
    expect(ok(curve([[0, 6], [4, 1]], null))).toBe(false);
    expect(ok({ drivetrain: { max_force: 400, reference_mass: 50 } })).toBe(false);
    expect(ok(curve([[0, 6]]))).toBe(false);
    expect(ok(curve(Array.from({ length: 16 }, (_, i) => [i, 5] as [number, number])))).toBe(true);
    expect(ok(curve(Array.from({ length: 17 }, (_, i) => [i, 5] as [number, number])))).toBe(false);
    expect(ok(curve([[0.5, 6], [4, 1]]))).toBe(false);
    expect(ok(curve([[0, 6], [4, 1], [4, 0.5]]))).toBe(false);
    expect(ok(curve([[0, 6], [20, 0]]))).toBe(true);
    expect(ok(curve([[0, 6], [20.5, 0]]))).toBe(false);
    expect(ok(curve([[0, 30], [4, 0]]))).toBe(true);
    expect(ok(curve([[0, 30.5], [4, 0]]))).toBe(false);
    expect(ok(curve([[0, 6], [4, -0.1]]))).toBe(false);
    // Reliability::valid: jam_chance.unwrap_or(0.) == 0. || jam_ticks.is_some()
    expect(ok({ reliability: { jam_chance: 0.1 } })).toBe(false);
    expect(ok({ reliability: { jam_chance: 0 } })).toBe(true);
    expect(ok({ reliability: { jam_ticks: { Fixed: { value: 100 } } } })).toBe(true);
    // E_DRIVER: a.bot.is_some() && d.valid(); label trimmed non-empty and at most 64 bytes.
    expect(ok({ driver: { risk: 0.5 } })).toBe(false);
    expect(ok({ bot: plainBot, driver: { risk: 0.5 } })).toBe(true);
    expect(ok({ bot: plainBot, driver: { label: "x".repeat(64) } })).toBe(true);
    expect(ok({ bot: plainBot, driver: { label: "x".repeat(65) } })).toBe(false);
    expect(ok({ bot: plainBot, driver: { label: "é".repeat(33) } })).toBe(false);
    expect(ok({ bot: plainBot, driver: { label: "  " } })).toBe(false);
    expect(squeezed).toContain(".is_none_or(|l|!l.trim().is_empty()&&l.len()<=64)");
    expect(squeezed).toContain(".is_none_or(|d|a.bot.is_some()&&d.valid())");
    expect(squeezed).toContain("(self.jam_chance.unwrap_or(0.)==0.||self.jam_ticks.is_some())");
    expect(squeezed).toContain("self.accel_curve.is_some()==self.reference_mass.is_some()");
  });
  test("everything the editing helpers can produce from valid input passes the client check", () => {
    // Every optional field at both shown limits in both unit systems, on top of a full draft.
    let d = withPreset({ ...readDraft(loaded), drivetrain: { max_force: 400 } }, "developing");
    for (const u of ["imperial", "metric"] as const)
      for (const f of fields)
        for (const typed of shownRange(f, u)) {
          const next = setField(d, f.block, f.key, fromShown(f, typed, u));
          const mine = problems(next).filter((p) => p.path === `/${f.block}/${f.key}`);
          expect(mine, `${f.block}.${f.key} ${typed} ${u}`).toEqual([]);
        }
    d = settled(d);
    expect(problems(d)).toEqual([]);
    expect(fidelityPatch(loaded, d).driver).toEqual(presetFile.presets[0].driver);
  });
});
