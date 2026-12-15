import { describe as group, expect, test } from "vitest";
// Golden cases shared with the Rust core, which is tested against the same file.
import fixture from "../tests/fixtures/parameters.json";
import {
  RANGE,
  changedFields,
  describe,
  displayBounds,
  distinct,
  emptyTicks,
  halfTurn,
  intakeRate,
  intakeTiming,
  num,
  parameter,
  parameters,
  phrase,
  plan,
  shotRate,
  shotTicks,
  show,
  text,
  unit,
  usefulYawRate,
  values,
  withValues,
  type Parameter,
  type ParameterId,
} from "./parameters";
import type { Robot } from "./types";

// Synthetic robots for these tests. They are not taken from any official season.
const base: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 52, speed: 4, accel: 7, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
  },
  equipment: {
    intake: true, shooter: true, place: false, climb: false, intake_edge: "Front",
    transfer_ticks: 20, elevation_spread: 0,
  },
  route: [],
  start: [1, 1, 0],
  preload: 8,
};
const withProfile = (patch: Robot["profile"] | Record<string, number>, r = base): Robot => ({ ...r, profile: { ...r.profile, ...patch } });
/** The wide-drum shape from the audit: three lanes, 12 ticks per cycle, 25 pieces/s in total. */
const wide = withProfile({ fire_ticks: 12, lanes: 3 });
/** A robot whose arm is in use: the engine moves an arm only to place or to climb. */
const armed: Robot = { ...base, equipment: { ...base.equipment!, climb: true }, arm: { reach: 0.6, height: 1, lift: 0.4, ticks: 150 } };
const the = (id: ParameterId): Parameter => parameter(id)!;
const reason = (p: ReturnType<typeof plan>) => (p.ok ? "accepted" : p.reason);

group("shared fixture (tests/fixtures/parameters.json)", () => {
  test("every shot case converts to the same ticks and effective rate", () => {
    expect(fixture.shot.length).toBeGreaterThan(50);
    for (const c of fixture.shot) {
      const label = `lanes ${c.lanes} rate ${c.rate}`;
      expect(shotTicks(c.rate, c.lanes), label).toBe(c.fire_ticks);
      expect(shotRate(c.fire_ticks, c.lanes), label).toBeCloseTo(c.effective, 9);
      // The same case through the parameter both the builder and the experiment use.
      const r = withProfile({ lanes: c.lanes, fire_ticks: 1 === c.fire_ticks ? 2 : 1 }),
        b = the("shot_rate").write(r, c.rate);
      expect(b.profile.fire_ticks, label).toBe(c.fire_ticks);
      expect(values(b).lanes, label).toBe(c.lanes);
      expect(the("shot_rate").read(b), label).toBeCloseTo(c.effective, 9);
      expect(the("shot_rate").preview(r, c.rate).value, label).toBeCloseTo(c.effective, 9);
    }
  });
  test("every intake case picks the same batch and interval", () => {
    expect(fixture.intake.length).toBeGreaterThan(15);
    for (const c of fixture.intake) {
      const label = `rate ${c.rate}`;
      expect(intakeTiming(c.rate), label).toEqual({ pickup_batch: c.pickup_batch, pickup_ticks: c.pickup_ticks });
      expect(intakeRate(c.pickup_ticks, c.pickup_batch), label).toBeCloseTo(c.effective, 9);
      const b = the("intake_rate").write(withProfile({ pickup_ticks: 6000, pickup_batch: 8 }), c.rate);
      expect(values(b), label).toMatchObject({ pickup_batch: c.pickup_batch, pickup_ticks: c.pickup_ticks });
      expect(the("intake_rate").read(b), label).toBeCloseTo(c.effective, 9);
    }
  });
});

group("shot rate", () => {
  test("single lane round trip", () => {
    const p = the("shot_rate");
    expect(p.read(base)).toBe(4);
    const b = p.write(base, 10);
    expect(b.profile.fire_ticks).toBe(10);
    expect(b.profile.lanes).toBeUndefined();
    expect(p.read(b)).toBe(10);
    expect(p.changes(base, 10)).toEqual({ fire_ticks: 10 });
  });
  test("multi-lane reads and writes the total across lanes", () => {
    const p = the("shot_rate");
    // 100 × 3 lanes ÷ 12 ticks. The old comparison form showed 100 ÷ 12 = 8.3 here.
    expect(p.read(wide)).toBe(25);
    const b = p.write(wide, 75);
    expect(b.profile.fire_ticks).toBe(4);
    expect(b.profile.lanes).toBe(3);
    expect(p.read(b)).toBe(75);
    expect(p.changes(wide, 75)).toEqual({ fire_ticks: 4 });
    // Entering the rate the robot already has is refused; the old form sent 4 ticks (75 pieces/s) for it.
    expect(reason(plan(p, wide, 25, "metric"))).toMatch(/already uses/);
    expect(p.effective(wide).detail).toBe("12 ticks per cycle across 3 lanes");
    expect(p.bounds(wide)).toMatchObject({ min: 300 / 6000, max: 300 });
  });
  test("changing lanes keeps the total rate and owns both fields", () => {
    const p = the("lanes");
    const b = p.write(base, 3);
    expect(values(b)).toMatchObject({ lanes: 3, fire_ticks: 75 });
    expect(the("shot_rate").read(b)).toBe(4);
    expect(p.changes(base, 3)).toEqual({ lanes: 3, fire_ticks: 75 });
    // Back to one lane leaves the field absent, as single-lane seasons are stored.
    expect(p.write(b, 1).profile.lanes).toBeUndefined();
  });
  test("emptying time follows the engine's lane schedule", () => {
    // 25 ticks over 3 lanes fires at 0, 8, 16, 25, 33 …: the fifth piece leaves at tick 33.
    expect(emptyTicks(5, 25, 3)).toBe(33);
    expect(emptyTicks(1, 25, 3)).toBe(0);
    expect(emptyTicks(4, 25, 1)).toBe(75);
    expect(emptyTicks(0, 25, 1)).toBe(0);
  });
});

group("intake rate", () => {
  const batch = withProfile({ pickup_batch: 4, pickup_ticks: 47 });
  test("reads pieces per second with the batch", () => {
    const p = the("intake_rate");
    expect(p.read(base)).toBeCloseTo(100 / 15, 9);
    expect(p.read(batch)).toBeCloseTo(400 / 47, 9);
    expect(p.effective(batch).detail).toBe("4 at a time every 47 ticks (0.47 s)");
    // The single-file rate is stated, because the engine waits the whole interval after any pickup.
    expect(p.effective(batch).notes[0]).toContain("2.13 pieces/s");
    expect(p.effective(base).notes).toEqual([]);
  });
  test("writes batch and interval together", () => {
    const p = the("intake_rate");
    const b = p.write(base, 30);
    expect(values(b)).toMatchObject({ pickup_batch: 3, pickup_ticks: 10 });
    expect(p.changes(base, 30)).toEqual({ pickup_batch: 3, pickup_ticks: 10 });
    expect(p.fields).toEqual(["pickup_batch", "pickup_ticks"]);
    // A rate one piece at a time can meet drops the batch again and removes the stored field.
    const back = p.write(batch, 10);
    expect(values(back)).toMatchObject({ pickup_batch: 1, pickup_ticks: 10 });
    expect(back.profile.pickup_batch).toBeUndefined();
    expect(p.changes(batch, 10)).toEqual({ pickup_batch: 1, pickup_ticks: 10 });
  });
  test("prefers the smallest adequate batch over the closest large one", () => {
    // The old rule chose 7 at a time every 2 s for 3.5 pieces/s.
    expect(intakeTiming(3.5)).toEqual({ pickup_batch: 1, pickup_ticks: 29 });
    expect(intakeTiming(1.5)).toEqual({ pickup_batch: 1, pickup_ticks: 67 });
    for (let rate = 0.5; rate <= 60; rate += 0.5) {
      const t = intakeTiming(rate);
      for (let n = 1; n < t.pickup_batch; n++) {
        const ticks = Math.max(1, Math.round((100 * n) / rate));
        expect(Math.abs(intakeRate(ticks, n) - rate) / rate, `rate ${rate} batch ${n}`).toBeGreaterThan(0.02);
      }
    }
  });
  test("the batch can be compared on its own", () => {
    const p = the("pickup_batch");
    expect(p.changes(base, 3)).toEqual({ pickup_batch: 3 });
    expect(p.preview(base, 3).detail).toBe("20 pieces/s at most, every 15 ticks");
  });
});

group("units", () => {
  test("factors in both systems", () => {
    expect(unit("speed", "imperial")).toEqual({ label: "ft/s", k: 3.28084 });
    expect(unit("speed", "metric")).toEqual({ label: "m/s", k: 1 });
    expect(show(1, "accel", "imperial")).toBe("3.3 ft/s²");
    expect(show(1, "accel", "metric")).toBe("1 m/s²");
    expect(show(0.0254, "length", "imperial")).toBe("1 in");
    expect(show(0.0254, "length", "metric")).toBe("2.5 cm");
    expect(show(0.3048, "distance", "imperial")).toBe("1 ft");
    expect(show(0.3048, "distance", "metric")).toBe("0.30 m");
    expect(show(1, "mass", "imperial")).toBe("2.2 lb");
    expect(show(1, "mass", "metric")).toBe("1 kg");
    expect(show(0.5, "percent", "metric")).toBe("50 %");
  });
  test("ticks, seconds and degrees do not depend on the unit system", () => {
    for (const u of ["imperial", "metric"] as const) {
      // The `time` kind takes engine ticks of 0.01 s; `seconds` takes seconds.
      expect(show(150, "time", u)).toBe("1.5 s");
      expect(show(1, "time", u)).toBe("0.01 s");
      expect(show(1.5, "seconds", u)).toBe("1.5 s");
      expect(show(Math.PI, "angle", u)).toBe("180 deg");
      expect(show(Math.PI / 2, "turn", u)).toBe("90 deg/s");
      expect(show(25, "rate", u)).toBe("25 pieces/s");
      expect(show(3, "count", u)).toBe("3");
    }
  });
  test("parameters read and write through the display unit", () => {
    const speed = plan(the("speed"), base, 9.84, "imperial");
    expect(speed.ok && speed.value).toBeCloseTo(9.84 / 3.28084, 9);
    expect(speed.ok && speed.changes.speed).toBeCloseTo(2.9992, 3);
    const metric = plan(the("speed"), base, 3, "metric");
    expect(metric.ok && metric.changes).toEqual({ speed: 3 });
    // Durations are typed in seconds and stored as whole ticks in either system.
    for (const u of ["imperial", "metric"] as const) {
      const handoff = plan(the("handoff"), base, 0.357, u);
      expect(handoff.ok && handoff.changes).toEqual({ transfer_ticks: 36 });
      expect(handoff.ok && handoff.effective).toMatchObject({ value: 0.36, detail: "36 ticks" });
    }
    expect(text(the("capacity"), 12, "imperial")).toBe("12 pieces");
    expect(text(the("accel"), 7, "imperial")).toBe("23 ft/s²");
  });
  test("num keeps about three significant figures", () => {
    expect([num(123.4), num(12.34), num(12), num(1.234), num(0.1234), num(0)]).toEqual(["123", "12.3", "12", "1.2", "0.12", "0"]);
  });
});

group("quantization preview", () => {
  const robots = [base, wide, withProfile({ pickup_batch: 4, pickup_ticks: 47 }), armed];
  test("the previewed value is exactly what is written and what the engine fields give", () => {
    let accepted = 0;
    const covered = new Set<string>();
    for (const r of robots)
      for (const p of parameters)
        for (const u of ["imperial", "metric"] as const) {
          const b = displayBounds(p, r, u);
          for (let i = 0; i <= 40; i++) {
            const typed = p.kind === "count" ? Math.round(b.min + ((b.max - b.min) * i) / 40) : Number((b.min + ((b.max - b.min) * i * i) / 1600).toFixed(2));
            const made = plan(p, r, typed, u);
            if (!made.ok) continue;
            accepted++;
            covered.add(p.id);
            const label = `${r.id} ${p.id} ${typed} ${u}`;
            // What the form shows for B is the stored robot's own value, not the typed number.
            expect(made.effective, label).toEqual(p.effective(made.robot, u));
            expect(p.read(made.robot), label).toBe(made.effective.value);
            // What is sent to the backend rebuilds exactly that robot, and only owned fields move.
            expect(withValues(r, made.changes), label).toEqual(made.robot);
            expect(Object.keys(made.changes).every((f) => (p.fields as string[]).includes(f)), label).toBe(true);
            expect(changedFields(r, made.robot).map((c) => c.field).sort(), label).toEqual(Object.keys(made.changes).sort());
            // Stored values stay inside the ranges Season::validate enforces.
            for (const [f, x] of Object.entries(made.changes)) {
              const [lo, hi] = RANGE[f as keyof typeof RANGE];
              expect(x >= lo && x <= hi, label + " " + f).toBe(true);
            }
          }
        }
    expect(accepted).toBeGreaterThan(1000);
    // No parameter is skipped by the sweep: each one was planned and checked at least once.
    expect([...covered].sort()).toEqual(parameters.map((p) => p.id).sort());
  });
  test("tick-quantized rates show what will run, not what was typed", () => {
    const p = the("shot_rate");
    // 40 pieces/s is 2.5 ticks, which the engine cannot store: it runs 3 ticks, 33.3 pieces/s.
    const made = plan(p, base, 40, "metric");
    expect(made.ok && made.changes).toEqual({ fire_ticks: 3 });
    expect(made.ok && made.effective.value).toBeCloseTo(100 / 3, 9);
    expect(made.ok && phrase(p, made.effective, "metric")).toBe("33.3 pieces/s (one shot every 3 ticks)");
    expect(plan(p, base, 41, "metric")).toMatchObject({ ok: true, changes: { fire_ticks: 2 } });
  });
  test("two values that round alike are printed apart", () => {
    const p = the("shot_rate");
    // 35 and 34 ticks both print as 2.9 pieces/s at the usual precision.
    expect(text(p, shotRate(35, 1), "metric")).toBe(text(p, shotRate(34, 1), "metric"));
    expect(distinct(p, shotRate(35, 1), shotRate(34, 1), "metric")).toEqual(["2.86 pieces/s", "2.94 pieces/s"]);
    expect(distinct(the("speed"), 4, 4, "metric")).toEqual(["4 m/s", "4 m/s"]);
    const [a, b] = distinct(the("speed"), 4, 3.9929, "imperial");
    expect(a).not.toBe(b);
  });
});

group("no-op and out-of-range detection", () => {
  test("typing the displayed imperial value of A is refused, not run as a near copy", () => {
    // 4 m/s shows as 13.1 ft/s; 13.1 ft/s is 3.9929 m/s, which the old form ran as B.
    expect(text(the("speed"), 4, "imperial")).toBe("13.1 ft/s");
    expect(reason(plan(the("speed"), base, 13.1, "imperial"))).toMatch(/B would equal A at the shown precision \(13\.1 ft\/s\)/);
    expect(reason(plan(the("accel"), base, 23, "imperial"))).toMatch(/shown precision/);
    expect(plan(the("speed"), base, 13.5, "imperial").ok).toBe(true);
  });
  test("a value that quantizes to A's ticks is refused with the stored value", () => {
    // 4.1 pieces/s rounds to 24 ticks, 3.9 to 26, but 4.04 rounds back to A's 25.
    expect(reason(plan(the("shot_rate"), base, 4.04, "metric"))).toMatch(/stored as 4 pieces\/s \(one shot every 25 ticks\), which is what A already uses/);
    expect(reason(plan(the("capacity"), base, 12, "metric"))).toMatch(/already uses/);
    expect(reason(plan(the("handoff"), base, 0.2, "metric"))).toMatch(/already uses/);
  });
  test("values outside the validated range are refused with the limit", () => {
    expect(reason(plan(the("speed"), base, 12.5, "metric"))).toBe("The maximum is 12 m/s.");
    expect(reason(plan(the("speed"), base, 0.05, "metric"))).toBe("The minimum is 0.1 m/s.");
    expect(reason(plan(the("speed"), base, 40, "imperial"))).toBe("The maximum is 39.37 ft/s.");
    expect(reason(plan(the("accel"), base, 31, "metric"))).toBe("The maximum is 30 m/s².");
    expect(reason(plan(the("capacity"), base, 201, "metric"))).toBe("The maximum is 200 pieces.");
    expect(reason(plan(the("shot_rate"), base, 101, "metric"))).toBe("The maximum is 100 pieces/s.");
    expect(reason(plan(the("shot_rate"), wide, 301, "metric"))).toBe("The maximum is 300 pieces/s.");
    expect(reason(plan(the("shot_rate"), base, 0.01, "metric"))).toBe("The minimum is 0.02 pieces/s.");
    expect(reason(plan(the("intake_rate"), base, 801, "metric"))).toBe("The maximum is 800 pieces/s.");
    expect(reason(plan(the("handoff"), base, 61, "metric"))).toBe("The maximum is 60 s.");
    expect(reason(plan(the("capacity"), base, 9.5, "metric"))).toBe("Capacity is a whole number.");
    expect(reason(plan(the("speed"), base, NaN, "metric"))).toBe("Enter a number.");
  });
  test("a limit typed as shown is always accepted or a no-op, never out of range", () => {
    for (const p of parameters)
      for (const u of ["imperial", "metric"] as const) {
        const b = displayBounds(p, base, u);
        for (const edge of [b.min, b.max]) {
          const outcome = reason(plan(p, armed, edge, u));
          expect(outcome, `${p.id} ${edge} ${u}`).not.toMatch(/minimum|maximum/);
          // The parameter is usable on this robot, so the limit itself was what got checked.
          expect(outcome, `${p.id} ${edge} ${u}`).not.toMatch(/has no|switched off/);
        }
      }
  });
  test("a limit without a unit reads cleanly", () => {
    expect(reason(plan(the("grip"), base, 5, "metric"))).toBe("The maximum is 3.");
    expect(reason(plan(the("grip"), base, 0.01, "metric"))).toBe("The minimum is 0.1.");
  });
  test("a waypoint at the engine's top speed leaves no other value, and says why", () => {
    const pinned: Robot = { ...withProfile({ speed: 12 }), route: [{ x: 2, y: 2, heading: 0, speed: 12, wait: 0, action: "Idle" }] };
    // In feet per second the limits round inward past each other: 39.38 above 39.37.
    const b = displayBounds(the("speed"), pinned, "imperial");
    expect(b.min).toBeGreaterThan(b.max);
    for (const typed of [39.37, 39.38, 20])
      expect(reason(plan(the("speed"), pinned, typed, "imperial"))).toBe(
        "No other value is allowed: waypoint 1 of B1's route drives at 39.4 ft/s, and top speed cannot be below a waypoint speed.",
      );
    expect(reason(plan(the("speed"), pinned, 12, "metric"))).toMatch(/already uses/);
  });
  test("a rate that is not a positive number never becomes a fast mechanism", () => {
    for (const bad of [0, -3, NaN]) {
      expect(intakeTiming(bad), String(bad)).toEqual({ pickup_batch: 1, pickup_ticks: 6000 });
      expect(shotTicks(bad, 3), String(bad)).toBe(6000);
    }
    // Rates beyond what ticks can store are held to the fastest and slowest the engine accepts.
    expect(intakeTiming(1e9)).toEqual({ pickup_batch: 8, pickup_ticks: 1 });
    expect(intakeTiming(0.001)).toEqual({ pickup_batch: 1, pickup_ticks: 6000 });
    expect([shotTicks(1e9, 1), shotTicks(0.001, 1)]).toEqual([1, 6000]);
  });
  test("capacity cannot go below the preload, and says so", () => {
    const b = the("capacity").bounds(base);
    expect(b.min).toBe(8);
    expect(reason(plan(the("capacity"), base, 7, "metric"))).toBe(
      "The minimum is 8 pieces: B1 starts with 8 preloaded, and capacity cannot be below the preload.",
    );
    expect(plan(the("capacity"), base, 8, "metric")).toMatchObject({ ok: true, changes: { capacity: 8 } });
    expect(the("capacity").bounds({ ...base, preload: 0 }).minReason).toBeUndefined();
  });
  test("top speed cannot go below the fastest waypoint, and names it", () => {
    const routed: Robot = {
      ...base,
      route: [
        { x: 2, y: 2, heading: 0, speed: 1.5, wait: 0, action: "Idle" },
        { x: 3, y: 2, heading: 0, speed: 2.5, wait: 0, action: "Fire" },
      ],
    };
    expect(the("speed").bounds(routed).min).toBe(2.5);
    expect(reason(plan(the("speed"), routed, 2, "metric"))).toBe(
      "The minimum is 2.5 m/s: waypoint 2 of B1's route drives at 2.5 m/s, and top speed cannot be below a waypoint speed.",
    );
    expect(plan(the("speed"), routed, 2.5, "metric").ok).toBe(true);
    // Imperial limits round inward, so the shown minimum never falls below the waypoint speed.
    expect(displayBounds(the("speed"), routed, "imperial").min).toBe(8.21);
    expect(8.21 / 3.28084).toBeGreaterThanOrEqual(2.5);
  });
  test("two accelerations above the traction cap run the same and are refused", () => {
    // grip 1 caps acceleration at 9.81 m/s²; 12 and 20 would both run at 9.81.
    const fast = withProfile({ accel: 12 });
    expect(reason(plan(the("accel"), fast, 20, "metric"))).toMatch(/A and B would run the same: traction \(1 × 9\.81 m\/s²\) limits it to 9\.8 m\/s²/);
    // From below the cap to above it is a real change, shown with the capped value.
    const made = plan(the("accel"), base, 20, "metric");
    expect(made.ok && made.effective).toMatchObject({ value: 20, simulated: 1 * 9.81 });
    expect(made.ok && made.effective.notes[0]).toContain("limits it to 9.8 m/s²");
  });
});

group("traction on the legacy drivetrain", () => {
  // src/physics.rs reads grip once: dv.cap_magnitude(p.accel.min(p.grip * 9.81) * DT).
  test("two tractions whose caps are both above the acceleration run the same and are refused", () => {
    // accel 7 m/s²: grip 1 caps at 9.81 and grip 2 at 19.62, so both runs accelerate at 7.
    expect(reason(plan(the("grip"), base, 2, "metric"))).toBe(
      "A and B would run the same: traction only acts through the acceleration cap of traction × 9.81 m/s², and both caps are above this robot's acceleration of 7 m/s².",
    );
    expect(reason(plan(the("grip"), base, 0.72, "metric"))).toMatch(/run the same/);
  });
  test("a traction whose cap falls below the acceleration is a real change", () => {
    // 0.5 × 9.81 = 4.905 m/s², below the profile's 7.
    const made = plan(the("grip"), base, 0.5, "metric");
    expect(made.ok && made.changes).toEqual({ grip: 0.5 });
    expect(made.ok && made.effective.notes[0]).toContain("holds this robot's 7 m/s² to 4.9 m/s²");
    // A robot already held by traction (accel 12 against a 9.81 cap) changes with any other traction.
    expect(plan(the("grip"), withProfile({ accel: 12 }), 2, "metric").ok).toBe(true);
    expect(plan(the("grip"), withProfile({ accel: 12 }), 1.1, "metric").ok).toBe(true);
  });
  test("the form says what traction does to this robot", () => {
    expect(the("grip").effective(base, "imperial").notes).toEqual([
      "traction only acts through the acceleration cap of traction × 9.81 m/s² (32.2 ft/s² here), and this robot's acceleration of 23 ft/s² is already below it",
    ]);
  });
  test("nothing is claimed for the force-limited drivetrain, which uses traction differently", () => {
    const forced: Robot = { ...base, drivetrain: { max_force: 400 } };
    expect(the("grip").effective(forced).notes).toEqual([]);
    expect(plan(the("grip"), forced, 2, "metric").ok).toBe(true);
  });
});

group("effective values and engine caps", () => {
  test("weight says where it acts on the legacy drivetrain", () => {
    // src/physics.rs: b.apply_impulse(dv * b.mass()), so the capped acceleration does not depend on mass.
    expect(the("mass").effective(base).notes).toEqual([
      "on the legacy drivetrain weight does not change unobstructed acceleration or top speed; it matters in contact, such as pushing and collisions",
    ]);
    expect(the("mass").effective({ ...base, drivetrain: { max_force: 400 } }).notes).toEqual([]);
    // It is still a real change: contact depends on it.
    expect(plan(the("mass"), base, 60, "metric").ok).toBe(true);
  });
  test("acceleration reports the traction cap", () => {
    expect(the("accel").effective(base)).toMatchObject({ value: 7, simulated: 7, notes: [] });
    expect(the("accel").effective(withProfile({ accel: 12, grip: 0.8 }), "imperial")).toMatchObject({
      value: 12,
      simulated: 0.8 * 9.81,
      notes: ["traction (0.8 × 9.81 m/s²) limits it to 25.7 ft/s²"],
    });
  });
  test("top speed reports the bot's speed scale and route legs", () => {
    const bot: Robot = { ...base, bot: { role: "Scorer", speed_scale: 0.92, reaction_ticks: 10, steering_noise: 0 } };
    const e = the("speed").effective(bot);
    expect(e.value).toBe(4);
    expect(e.simulated).toBeCloseTo(3.68, 9);
    expect(e.notes).toEqual(["its bot policy drives at 92% of top speed, so bot-controlled driving peaks at 3.7 m/s"]);
    expect(the("speed").effective(base)).toMatchObject({ value: 4, simulated: 4, notes: [] });
    const routed: Robot = { ...base, route: [{ x: 2, y: 2, heading: 0, speed: 1.5, wait: 0, action: "Fire" }] };
    expect(the("speed").effective(routed).notes).toEqual(["route legs use their own waypoint speeds, not top speed"]);
    expect(the("shot_rate").effective(routed).notes[0]).toContain("Fire waypoint releases once");
  });
  test("turn time respects the yaw acceleration", () => {
    // At 12 rad/s² a half turn from rest peaks at sqrt(2·12·π) = 8.7 rad/s and takes sqrt(2π/12) = 0.72 s.
    expect(usefulYawRate()).toBeCloseTo(Math.sqrt(24 * Math.PI), 9);
    expect(halfTurn(20)).toBeCloseTo(Math.sqrt((2 * Math.PI) / 12), 9);
    expect(halfTurn(8.7)).toBeCloseTo(halfTurn(20), 2);
    expect(halfTurn(5)).toBeCloseTo(5 / 12 + (Math.PI - 25 / 24) / 5, 9);
    expect(halfTurn(5, 100)).toBeLessThan(halfTurn(5));
    expect(the("yaw_rate").effective(withProfile({ yaw_rate: 15 })).notes[0]).toContain("yaw acceleration");
    expect(the("yaw_rate").effective(base).notes).toEqual([]);
  });
});

group("capability gating", () => {
  const off = (r: Robot) => Object.fromEntries(parameters.flatMap((p) => { const a = p.available(r); return a.ok ? [] : [[p.id, a.reason]]; }));
  const equipment = base.equipment!;
  test("a fully equipped robot without an arm lacks only the arm parameter", () => {
    expect(off(base)).toEqual({ arm_time: "B1 has no arm" });
    expect(off(armed)).toEqual({});
  });
  test("no shooter", () => {
    const r = { ...base, equipment: { ...equipment, shooter: false } };
    expect(off(r)).toMatchObject({ shot_rate: "B1 has no shooter", lanes: "B1 has no shooter" });
    expect(the("intake_rate").available(r).ok).toBe(true);
    expect(reason(plan(the("shot_rate"), r, 10, "metric"))).toBe("B1 has no shooter.");
  });
  test("no intake", () => {
    const r = { ...base, equipment: { ...equipment, intake: false } };
    expect(off(r)).toMatchObject({ intake_rate: "B1 has no intake", pickup_batch: "B1 has no intake", handoff: "B1 has no intake" });
    expect(the("shot_rate").available(r).ok).toBe(true);
    expect(reason(plan(the("intake_rate"), r, 10, "metric"))).toBe("B1 has no intake.");
  });
  test("no arm", () => {
    expect(the("arm_time").available(base)).toEqual({ ok: false, reason: "B1 has no arm" });
    expect(reason(plan(the("arm_time"), base, 2, "metric"))).toBe("B1 has no arm.");
  });
  test("an arm that neither places nor climbs is not offered", () => {
    // The engine moves the arm only for Place and Climb (Robot::can), so its travel time would change nothing.
    const idle: Robot = { ...armed, equipment: { ...equipment, place: false, climb: false } };
    expect(the("arm_time").available(idle)).toEqual({ ok: false, reason: "B1's arm is switched off for both placing and climbing" });
    expect(the("arm_time").available({ ...idle, equipment: { ...equipment, place: true, climb: false } }).ok).toBe(true);
    // Without an equipment block every mechanism the robot has is in use.
    expect(the("arm_time").available({ ...idle, equipment: null }).ok).toBe(true);
  });
  test("a robot without an equipment block can shoot and collect but has no handoff to change", () => {
    const bare: Robot = { ...base, equipment: null };
    expect(off(bare)).toEqual({ arm_time: "B1 has no arm", handoff: "B1 has no equipment block yet; apply it once in Robots" });
    // Writing it anyway leaves the robot untouched, as the engine would read no handoff time.
    expect(the("handoff").write(bare, 1)).toEqual(bare);
  });
  test("legacy and force-limited drivetrains", () => {
    const forced: Robot = { ...base, drivetrain: { max_force: 400 } };
    expect(the("accel").available(base).ok).toBe(true);
    expect(the("accel").available(forced)).toEqual({
      ok: false,
      reason: "B1 uses the force-limited drivetrain, which ignores profile acceleration",
    });
    expect(the("speed").available(forced).ok).toBe(true);
  });
  test("the required parameters exist with engine ranges", () => {
    for (const id of ["capacity", "speed", "accel", "shot_rate", "intake_rate", "handoff"] as const) expect(the(id).label).toBeTruthy();
    expect(the("capacity").bounds({ ...base, preload: 0 })).toEqual({ min: 1, max: 200 });
    expect(the("speed").bounds(base)).toEqual({ min: 0.1, max: 12 });
    expect(the("accel").bounds(base)).toEqual({ min: 0.1, max: 30 });
    expect(the("handoff").bounds(base)).toEqual({ min: 0, max: 60 });
    expect(new Set(parameters.map((p) => p.id)).size).toBe(parameters.length);
  });
});

group("saved comparisons are described from the stored robots", () => {
  test("a version 1 fire_ticks record on a three-lane robot shows true totals and a legacy note", () => {
    // Under the old form "25" meant 100 ÷ 25 per lane: A at 12 ticks showed 8.3, B at 4 ticks showed 25.
    const d = describe(wide, withProfile({ fire_ticks: 4 }, wide), "metric", { key: "fire_ticks" });
    expect(d).toMatchObject({
      label: "Shot rate",
      a: "25 pieces/s",
      b: "75 pieces/s",
      detailA: "12 ticks per cycle across 3 lanes",
      detailB: "4 ticks per cycle across 3 lanes",
      fields: [{ field: "fire_ticks", a: 12, b: 4 }],
    });
    expect(d.legacy).toContain("Legacy record");
    expect(d.legacy).toContain("entered per lane");
    expect(d.legacy).toContain("8.3 pieces/s → 25 pieces/s");
    expect(d.legacy).toContain("3 lanes");
  });
  test("single-lane and current records carry no legacy note", () => {
    expect(describe(base, withProfile({ fire_ticks: 10 }), "metric", { key: "fire_ticks" }).legacy).toBeNull();
    expect(describe(wide, withProfile({ fire_ticks: 4 }, wide), "metric", { parameter: "shot_rate", key: "fire_ticks" }).legacy).toBeNull();
  });
  test("an old pickup_ticks record is shown as a rate with its batch", () => {
    const a = withProfile({ pickup_batch: 4, pickup_ticks: 47 });
    const d = describe(a, withProfile({ pickup_ticks: 20 }, a), "metric", { key: "pickup_ticks" });
    expect(d).toMatchObject({ label: "Intake rate", a: "8.5 pieces/s", b: "20 pieces/s", detailB: "4 at a time every 20 ticks (0.2 s)" });
  });
  test("A and B never print the same when the stored values differ", () => {
    const d = describe(withProfile({ fire_ticks: 35 }), withProfile({ fire_ticks: 34 }), "metric", { key: "fire_ticks" });
    expect([d.a, d.b]).toEqual(["2.86 pieces/s", "2.94 pieces/s"]);
    const near = describe(base, withProfile({ speed: 3.9929 }), "imperial", { key: "speed" });
    expect(near.a).not.toBe(near.b);
  });
  test("without a hint the parameter is found from the fields that differ", () => {
    expect(describe(base, withProfile({ pickup_batch: 3, pickup_ticks: 10 }), "metric").label).toBe("Intake rate");
    expect(describe(base, withProfile({ lanes: 3, fire_ticks: 75 }), "metric").label).toBe("Shooter lanes");
    const odd = describe(base, withProfile({ speed: 3, capacity: 20 }), "metric");
    expect(odd).toMatchObject({ parameter: null, a: "speed 4, capacity 12", b: "speed 3, capacity 20" });
  });
});

test("a count of one is printed in the singular", () => {
  expect(text(the("capacity"), 1, "metric")).toBe("1 piece");
  expect(text(the("lanes"), 1, "metric")).toBe("1 lane");
  expect(text(the("lanes"), 3, "metric")).toBe("3 lanes");
  expect(reason(plan(the("capacity"), { ...base, preload: 0 }, 0, "metric"))).toBe("The minimum is 1 piece.");
  // Units are never altered: 1 m/s stays as it is.
  expect(text(the("speed"), 1, "metric")).toBe("1 m/s");
});
