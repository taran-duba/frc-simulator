import { expect, test } from "vitest";
import { fit, fittable, guess, partById, parts } from "./library";
import { build, fromSpec, presets, toSpec } from "./robots";
import { range, travel, exitSpeed, intakeTiming } from "./units";
import type { Robot } from "./types";

const robot: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 52, speed: 3.5, accel: 6, yaw_rate: 5, grip: 1,
    capacity: 4, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
  },
  route: [],
  start: [1, 1, 0],
  preload: 3,
};

test("robot survives a round trip through the builder spec", () => {
  const back = fromSpec(robot, toSpec(robot));
  expect(back.profile).toMatchObject({ ...robot.profile, launch: expect.closeTo(6.4, 5) });
  expect(back.arm).toBeNull();
  expect(back.auto_aim).toBe(true);
});

test("a climber without a placement arm gets a climb-only mount", () => {
  const s = fit(toSpec(robot), partById("cage-claw-climber")!);
  expect(s).toMatchObject({ arm: true, place: false, climb: true });
  const r = fromSpec(robot, s);
  expect(r.equipment).toMatchObject({ place: false, climb: true });
});

test("removing the shooter turns auto aim off and shrinking storage clamps the preload", () => {
  const s = fit(fit(toSpec(robot), partById("no-shooter")!), partById("single-piece-holder")!);
  const r = fromSpec(robot, s);
  expect(r.auto_aim).toBe(false);
  expect(r.preload).toBe(1);
});

test("exit speed stays inside the sim's launch range", () => {
  const s = { ...toSpec(robot), rps: 120, wheel_d: 0.2, transfer: 1 };
  expect(exitSpeed(s)).toBeGreaterThan(30);
  expect((fromSpec(robot, s).profile as unknown as { launch: number }).launch).toBe(30);
});

test("every preset and part id resolves", () => {
  for (const p of presets)
    for (const id of Object.values(p.parts)) expect(partById(id!), p.id + " " + id).toBeDefined();
  expect(new Set(parts.map((p) => p.id)).size).toBe(parts.length);
});

test("a library part is recognised from its own settings", () => {
  // Reference entries have no settings and cannot be fitted.
  for (const p of parts.filter((x) => x.system === "drive" && fittable(x)))
    expect(guess(fit(toSpec(robot), p), "drive")?.set).toEqual(p.set);
});

test("presets build valid specs", () => {
  const s = build(toSpec(robot), presets[0].parts);
  expect(s.capacity).toBeLessThanOrEqual(64);
  expect(s.fire_ticks).toBeGreaterThanOrEqual(1);
});

test("travel and range physics", () => {
  expect(travel(16, 4, 8)).toBeCloseTo(0.5 + 15 / 4);
  expect(travel(1, 4, 8)).toBeCloseTo(2 * Math.sqrt(1 / 8));
  expect(range(10, 0)).toBeCloseTo(100 / 9.81);
  expect(range(3, 2)).toBe(0);
});

test("intake rate picks an exact batch and interval", () => {
  expect(intakeTiming(60)).toEqual({ pickup_batch: 3, pickup_ticks: 5 });
  expect(intakeTiming(10)).toEqual({ pickup_batch: 1, pickup_ticks: 10 });
  // Smallest batch within 2% (tests/fixtures/parameters.json); the closest-batch rule gave 7 every 20 ticks.
  expect(intakeTiming(35)).toEqual({ pickup_batch: 6, pickup_ticks: 17 });
});

test("custom shooter parameters produce the same robot as a fitted turret", () => {
  const part = partById("turreted-shooter")!;
  const base = toSpec(robot);
  const fitted = build(base, { shooter: part.id });
  const custom = { ...base, ...part.set, shoot_on_move: true, lanes: 1 };
  expect(fromSpec(robot, custom)).toEqual(fromSpec(robot, fitted));
});
