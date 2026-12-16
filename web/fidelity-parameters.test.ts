import { describe as group, expect, test } from "vitest";
import { problems, readDraft } from "./fidelity";
import {
  DEFAULT_JAM_TICKS,
  FIDELITY_RANGE,
  curveAt,
  displayBounds,
  driveAccel,
  fidelityParameter,
  fidelityParameters,
  parameter,
  parameters,
  planFidelity,
  settings,
  standstillAccel,
  text,
  timeToSpeed,
  tractionCap,
  type FidelityId,
  type FidelityPlan,
} from "./parameters";
import type { Robot } from "./types";

// Synthetic robots for these tests. They are not taken from any official season or measurement.
const legacy: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 50, speed: 4, accel: 7, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
  },
  equipment: { intake: true, shooter: true, place: true, climb: true, intake_edge: "Front", transfer_ticks: 20, elevation_spread: 0 },
  arm: { reach: 0.8, height: 1, lift: 0.4, ticks: 150 },
  route: [],
  start: [1, 1, 0],
  preload: 8,
};
/** Force-limited, bot controlled, and able to fail, so every parameter is available. */
const full: Robot = {
  ...legacy,
  bot: { role: "Scorer", speed_scale: 0.9, reaction_ticks: 10, steering_noise: 0.05 },
  drivetrain: { max_force: 350 },
  reliability: { intake_success: 0.9 },
};
const the = (id: FidelityId) => fidelityParameter(id)!;
const reason = (p: FidelityPlan) => (p.ok ? "" : p.reason);
const required: FidelityId[] = [
  "max_force", "brake_decel", "yaw_accel", "response_delay", "spinup", "intake_success", "intake_retry", "jam_chance", "shot_speed_sd",
  "shot_yaw_sd", "place_success", "climb_success", "recovery_time", "reaction_time", "speed_scale", "steering_noise", "aim_error",
  "execution", "reconsider_time", "congestion_awareness", "risk", "throttle_variation", "reaction_jitter",
];

group("the fidelity parameters", () => {
  test("every required parameter exists once, and none collides with the engine-field list", () => {
    expect(fidelityParameters.map((p) => p.id).sort()).toEqual([...required].sort());
    expect(new Set(settings.map((p) => p.id)).size).toBe(settings.length);
    expect(settings).toHaveLength(parameters.length + fidelityParameters.length);
    // The first list is unchanged: the comparison form and its backend still see only these.
    expect(parameters.map((p) => p.id)).toEqual(["capacity", "speed", "accel", "yaw_rate", "grip", "mass", "shot_rate", "lanes", "intake_rate", "pickup_batch", "handoff", "arm_time"]);
  });
  // Bounds in the base unit (seconds for tick fields), with the Rust range each comes from.
  const bounds: [FidelityId, number, number, string][] = [
    ["max_force", 10, 5000, "Drivetrain::valid max_force"],
    ["brake_decel", 0.1, 30, "Drivetrain::valid brake_decel"],
    ["yaw_accel", 0.5, 100, "Drivetrain::valid yaw_accel"],
    ["response_delay", 0, 0.5, "Drivetrain::valid response_ticks <= 50"],
    ["spinup", 0, 6, "E_EQUIPMENT spinup_ticks <= 600"],
    ["intake_success", 0, 1, "Reliability::valid"],
    ["intake_retry", 0, 6, "Reliability::valid intake_retry_ticks <= 600"],
    ["jam_chance", 0, 0.5, "Reliability::valid"],
    ["shot_speed_sd", 0, 0.2, "Reliability::valid"],
    ["shot_yaw_sd", 0, 0.2, "Reliability::valid"],
    ["place_success", 0, 1, "Reliability::valid"],
    ["climb_success", 0, 1, "Reliability::valid"],
    ["recovery_time", 0, 10, "Reliability::valid recovery_ticks <= 1000"],
    ["reaction_time", 0.01, 0.5, "E_BOT reaction_ticks 1..=50"],
    ["speed_scale", 0.1, 1, "E_BOT"],
    ["steering_noise", 0, 0.25, "E_BOT"],
    ["aim_error", 0, 0.2, "DriverProfile::valid"],
    ["execution", 0.05, 1, "DriverProfile::valid"],
    ["reconsider_time", 0, 10, "DriverProfile::valid reconsider_ticks <= 1000"],
    ["congestion_awareness", 0, 1, "DriverProfile::valid"],
    ["risk", 0, 1, "DriverProfile::valid"],
    ["throttle_variation", 0, 0.5, "DriverProfile::valid"],
    ["reaction_jitter", 0, 0.5, "DriverProfile::valid reaction_jitter <= 50"],
  ];
  test.each(bounds)("%s is bounded %d to %d (%s)", (id, min, max) => {
    const b = the(id).bounds(full);
    expect(b.min).toBeCloseTo(min, 12);
    expect(b.max).toBeCloseTo(max, 12);
  });
  test("every parameter is in the bounds table", () => {
    expect(bounds.map((b) => b[0]).sort()).toEqual([...required].sort());
  });
  test("probabilities are shown as percentages and times in seconds", () => {
    for (const id of ["intake_success", "jam_chance", "place_success", "climb_success", "execution", "speed_scale", "shot_speed_sd", "throttle_variation"] as const) expect(the(id).kind, id).toBe("percent");
    for (const id of ["response_delay", "spinup", "intake_retry", "recovery_time", "reaction_time", "reconsider_time", "reaction_jitter"] as const) {
      expect(the(id).kind, id).toBe("seconds");
      expect(the(id).whole, id).toBe(true);
    }
    expect(displayBounds(the("jam_chance"), full, "imperial")).toMatchObject({ min: 0, max: 50, unit: "%" });
    expect(displayBounds(the("reaction_time"), full, "metric")).toMatchObject({ min: 0.01, max: 0.5, unit: "s" });
    expect(text(the("intake_success"), 0.9, "metric")).toBe("90 %");
    expect(text(the("spinup"), 0.4, "imperial")).toBe("0.40 s");
    expect(displayBounds(the("shot_yaw_sd"), full, "metric")).toMatchObject({ min: 0, max: 11.45, unit: "deg" });
  });
  test("an absent field reads as what the engine runs without it, and says so", () => {
    expect(the("intake_success").stored(legacy)).toBeUndefined();
    expect(the("intake_success").read(legacy)).toBe(1);
    expect(the("place_success").read(legacy)).toBe(1);
    expect(the("climb_success").read(legacy)).toBe(1);
    for (const id of ["jam_chance", "shot_speed_sd", "shot_yaw_sd", "intake_retry", "recovery_time", "spinup", "aim_error", "reconsider_time", "congestion_awareness", "throttle_variation", "reaction_jitter", "response_delay"] as const)
      expect(the(id).read(full), id).toBe(0);
    expect(the("execution").read(full)).toBe(1);
    expect(the("yaw_accel").read(full)).toBe(12);
    // Braking defaults to the drive acceleration at standstill: 350 N on 50 kg.
    expect(the("brake_decel").read(full)).toBe(7);
    expect(the("intake_success").effective(legacy).notes).toEqual(["not set on this robot, which the engine runs as this value"]);
    expect(the("intake_success").effective(full)).toMatchObject({ value: 0.9, simulated: 0.9, notes: [] });
    // The contract states no value for an absent risk.
    expect(the("risk").read(full)).toBeNaN();
    expect(the("risk").read({ ...full, driver: { risk: 0.4 } })).toBe(0.4);
  });
  test("each write changes exactly the field it owns and stores it as the engine does", () => {
    for (const p of fidelityParameters) {
      const b = p.bounds(full),
        // A value strictly inside the range that is not what the robot already runs.
        x = p.whole ? b.min + 0.07 : b.min + (b.max - b.min) * 0.37,
        next = p.write(full, x),
        changes = p.changes(full, x);
      expect(p.available(full), p.id).toEqual({ ok: true });
      const key = `/${p.block}/${p.key}`;
      expect(Object.keys(changes), p.id).toEqual(p.id === "jam_chance" ? [key, "/reliability/jam_ticks"] : [key]);
      expect(p.owns, p.id).toEqual(Object.keys(changes));
      const stored = (next[p.block] as unknown as Record<string, number>)[p.key];
      expect(changes[key], p.id).toBe(stored);
      if (p.whole) {
        expect(Number.isInteger(stored), p.id).toBe(true);
        expect(stored, p.id).toBe(Math.round(x * 100));
        expect(p.read(next), p.id).toBeCloseTo(stored / 100, 12);
        expect(p.effective(next).detail, p.id).toBe(`${stored} ${stored === 1 ? "tick" : "ticks"}`);
      } else {
        expect(stored, p.id).toBe(x);
        expect(p.read(next), p.id).toBe(x);
      }
      // Nothing else on the robot moves.
      for (const k of Object.keys(full) as (keyof Robot)[]) if (k !== p.block) expect(next[k], `${p.id} ${k}`).toBe(full[k]);
      const [lo, hi] = (FIDELITY_RANGE[p.block] as Record<string, readonly [number, number]>)[p.key];
      expect(stored >= lo && stored <= hi, p.id).toBe(true);
      // What was written is what the builder's own check and the engine accept.
      expect(problems(readDraft(next)), p.id).toEqual([]);
      expect(p.preview(full, x), p.id).toEqual(p.effective(next));
    }
  });
  test("values outside the range are held to it when written and refused when planned", () => {
    for (const p of fidelityParameters) {
      const b = p.bounds(full);
      expect(p.read(p.write(full, b.max + 100)), p.id).toBeCloseTo(b.max, 12);
      expect(p.read(p.write(full, b.min - 100)), p.id).toBeCloseTo(b.min, 12);
      for (const u of ["imperial", "metric"] as const) {
        const shown = displayBounds(p, full, u);
        expect(reason(planFidelity(p, full, shown.max + 1, u)), p.id).toMatch(/^The maximum is /);
        expect(reason(planFidelity(p, full, shown.min - 1, u)), p.id).toMatch(/^The minimum is /);
        // A limit typed as shown is stored inside the range.
        for (const typed of [shown.min, shown.max]) {
          const made = planFidelity(p, full, typed, u);
          if (made.ok) expect(problems(readDraft(made.robot)), `${p.id} ${typed} ${u}`).toEqual([]);
        }
      }
    }
    expect(reason(planFidelity(the("jam_chance"), full, 51, "metric"))).toBe("The maximum is 50 %.");
    expect(reason(planFidelity(the("reaction_time"), full, 0, "metric"))).toBe("The minimum is 0.01 s.");
    expect(reason(planFidelity(the("max_force"), full, NaN, "metric"))).toBe("Enter a number.");
  });
  test("planning goes through display units and whole ticks", () => {
    const success = planFidelity(the("intake_success"), full, 85, "imperial");
    expect(success.ok && success.changes).toEqual({ "/reliability/intake_success": 0.85 });
    const spin = planFidelity(the("spinup"), full, 0.357, "metric");
    expect(spin.ok && spin.changes).toEqual({ "/equipment/spinup_ticks": 36 });
    expect(spin.ok && spin.effective).toMatchObject({ value: 0.36, detail: "36 ticks" });
    const aim = planFidelity(the("aim_error"), full, 2, "metric");
    expect(aim.ok && aim.changes["/driver/aim_error"]).toBeCloseTo((2 * Math.PI) / 180, 12);
    // Creating the driver block makes the robot uncertain; it was not there before.
    expect(aim.ok && aim.robot.driver).toEqual({ aim_error: (2 * Math.PI) / 180 });
    const force = planFidelity(the("max_force"), full, 500, "imperial");
    expect(force.ok && force.changes).toEqual({ "/drivetrain/max_force": 500 });
  });
  test("a value the engine would run exactly as now is refused", () => {
    expect(reason(planFidelity(the("intake_success"), full, 90, "metric"))).toMatch(/which is what A already runs/);
    // 100% on a robot with no success chance is the absent behavior, so nothing would change.
    expect(reason(planFidelity(the("place_success"), full, 100, "metric"))).toMatch(/already runs/);
    expect(reason(planFidelity(the("reaction_time"), full, 0.104, "metric"))).toMatch(/stored as 0.10 s \(10 ticks\), which is what A already runs/);
    expect(reason(planFidelity(the("max_force"), full, 350, "metric"))).toMatch(/already runs/);
  });
});

group("capability", () => {
  const off = (r: Robot) => Object.fromEntries(fidelityParameters.flatMap((p) => { const a = p.available(r); return a.ok ? [] : [[p.id, a.reason]]; }));
  test("a robot with everything can use every parameter", () => {
    expect(off(full)).toEqual({});
  });
  test("acceleration and peak force swap with the response model", () => {
    expect(parameter("accel")!.available(legacy).ok).toBe(true);
    expect(the("max_force").available(legacy)).toEqual({
      ok: false,
      reason: "B1 uses the simple acceleration cap and has no force-limited drivetrain; switch its response model in Robots first",
    });
    expect(parameter("accel")!.available(full)).toEqual({ ok: false, reason: "B1 uses the force-limited drivetrain, which ignores profile acceleration" });
    expect(the("max_force").available(full).ok).toBe(true);
    for (const id of ["brake_decel", "yaw_accel", "response_delay"] as const) expect(the(id).available(legacy).ok, id).toBe(false);
    expect(reason(planFidelity(the("max_force"), legacy, 400, "metric"))).toMatch(/has no force-limited drivetrain.*\.$/);
    // Writing it anyway cannot invent a drivetrain.
    expect(the("max_force").write(legacy, 400)).toBe(legacy);
  });
  test("a fitted curve replaces peak force", () => {
    const fitted: Robot = { ...full, drivetrain: { max_force: 350, accel_curve: [[0, 6], [4, 1]], reference_mass: 50 } };
    expect(the("max_force").available(fitted)).toEqual({ ok: false, reason: "B1's fitted acceleration curve replaces peak force" });
    expect(the("brake_decel").available(fitted).ok).toBe(true);
    expect(the("brake_decel").read(fitted)).toBe(6);
  });
  test("mechanism parameters need the mechanism", () => {
    const equipment = legacy.equipment!;
    expect(off({ ...full, equipment: { ...equipment, shooter: false } })).toEqual({
      spinup: "B1 has no shooter", jam_chance: "B1 has no shooter", shot_speed_sd: "B1 has no shooter", shot_yaw_sd: "B1 has no shooter",
    });
    expect(off({ ...full, equipment: { ...equipment, intake: false } })).toMatchObject({ intake_success: "B1 has no intake", intake_retry: "B1 has no intake" });
    expect(off({ ...full, equipment: { ...equipment, place: false } })).toEqual({ place_success: "B1 has no placement arm" });
    expect(off({ ...full, equipment: { ...equipment, climb: false } })).toEqual({ climb_success: "B1 has no climber" });
    expect(off({ ...full, arm: null })).toEqual({ place_success: "B1 has no placement arm", climb_success: "B1 has no climber" });
    // Spin-up time is stored in the equipment block.
    expect(off({ ...full, equipment: null }).spinup).toBe("B1 has no equipment block yet; apply it once in Robots");
    expect(the("spinup").write({ ...full, equipment: null }, 1).equipment).toBeNull();
  });
  test("settings that could change nothing are switched off with the reason", () => {
    const sure: Robot = { ...full, reliability: undefined };
    expect(off(sure)).toEqual({
      intake_retry: "B1's pickups never miss, so a retry delay would change nothing; set intake success below 100% first",
      recovery_time: "nothing on B1 can fail yet, so a recovery time would change nothing; set a success or jam chance first",
    });
    expect(the("recovery_time").available({ ...sure, reliability: { jam_chance: 0.1, jam_ticks: { Fixed: { value: 100 } } } }).ok).toBe(true);
    expect(the("recovery_time").available({ ...sure, reliability: { climb_success: 0.8 } }).ok).toBe(true);
  });
  test("bot and driver parameters need a bot policy", () => {
    const { bot: _, ...unpiloted } = full;
    const ids = ["reaction_time", "speed_scale", "steering_noise", "aim_error", "execution", "reconsider_time", "congestion_awareness", "risk", "throttle_variation", "reaction_jitter"];
    expect(Object.keys(off(unpiloted as Robot)).sort()).toEqual([...ids].sort());
    expect(off(unpiloted as Robot).aim_error).toBe("B1 has no bot policy, and driver settings only act on a bot-controlled robot");
    expect(the("speed_scale").write(unpiloted as Robot, 0.5)).toBe(unpiloted);
    // Nor does a driver field start a profile the engine would reject (E_DRIVER).
    for (const id of ["aim_error", "execution", "reconsider_time", "congestion_awareness", "risk", "throttle_variation", "reaction_jitter"] as const)
      expect(the(id).write(unpiloted as Robot, the(id).bounds(full).max), id).toBe(unpiloted);
  });
  test("a first jam chance brings the stated default duration, and never replaces one that is set", () => {
    const first = planFidelity(the("jam_chance"), full, 5, "metric");
    expect(first.ok && first.changes).toEqual({ "/reliability/jam_chance": 0.05, "/reliability/jam_ticks": { Fixed: { value: DEFAULT_JAM_TICKS } } });
    expect(first.ok && problems(readDraft(first.robot))).toEqual([]);
    const timed: Robot = { ...full, reliability: { jam_chance: 0.02, jam_ticks: { Uniform: { min: 50, max: 150 } } } };
    expect(the("jam_chance").changes(timed, 0.1)).toEqual({ "/reliability/jam_chance": 0.1 });
    expect(the("jam_chance").write(timed, 0.1).reliability!.jam_ticks).toEqual({ Uniform: { min: 50, max: 150 } });
    // A zero chance needs no duration.
    expect(the("jam_chance").write({ ...full, reliability: { shot_speed_sd: 0.01 } }, 0).reliability).toEqual({ shot_speed_sd: 0.01, jam_chance: 0 });
  });
});

group("force-limited model arithmetic (docs/FIDELITY_SPEC.md 2.1)", () => {
  test("standstill acceleration is the lower of force over mass and traction", () => {
    expect(driveAccel({ max_force: 350 }, 50, 0)).toBe(7);
    expect(standstillAccel({ max_force: 350 }, 50, 1)).toBe(7);
    expect(standstillAccel({ max_force: 700 }, 50, 1)).toBeCloseTo(9.81, 12);
    // Doubling the mass halves it where traction does not bind.
    expect(standstillAccel({ max_force: 350 }, 100, 1)).toBe(3.5);
    // The season's surface grip scales the traction cap.
    expect(tractionCap(1.2, 0.5)).toBeCloseTo(5.886, 12);
    expect(standstillAccel({ max_force: 700 }, 50, 1, 0.5)).toBeCloseTo(4.905, 12);
  });
  test("force falls in a straight line to zero at free speed", () => {
    const d = { max_force: 350, free_speed: 5 };
    expect(driveAccel(d, 50, 0)).toBe(7);
    expect(driveAccel(d, 50, 2.5)).toBe(3.5);
    expect(driveAccel(d, 50, 5)).toBe(0);
    expect(driveAccel(d, 50, 6)).toBe(0);
  });
  test("a fitted curve is interpolated, held at its ends and scaled by reference mass over mass", () => {
    const points: [number, number][] = [[0, 6], [2, 4], [4, 1]];
    expect([curveAt(points, 0), curveAt(points, 1), curveAt(points, 2), curveAt(points, 3), curveAt(points, 9)]).toEqual([6, 5, 4, 2.5, 1]);
    const d = { max_force: 350, accel_curve: points, reference_mass: 50 };
    expect(driveAccel(d, 50, 1)).toBe(5);
    expect(driveAccel(d, 100, 1)).toBe(2.5);
  });
  test("time to top speed", () => {
    // Constant force: v ÷ a.
    expect(timeToSpeed({ max_force: 350 }, 50, 2, 4)).toBeCloseTo(4 / 7, 6);
    // Traction-limited: v ÷ (grip × 9.81).
    expect(timeToSpeed({ max_force: 5000 }, 50, 1, 4)).toBeCloseTo(4 / 9.81, 6);
    // Linear fall-off: (vf ÷ a0) × ln(vf ÷ (vf − v)).
    expect(timeToSpeed({ max_force: 350, free_speed: 8 }, 50, 2, 4)).toBeCloseTo((8 / 7) * Math.log(2), 4);
    // Force is gone at or below the commanded top speed: never.
    expect(timeToSpeed({ max_force: 350, free_speed: 4 }, 50, 2, 4)).toBe(Infinity);
    expect(timeToSpeed({ max_force: 350, free_speed: 3 }, 50, 2, 4)).toBe(Infinity);
  });
});
