import { expect, test } from "vitest";
import { completed, controls, curved, defaultBindings, Feel, pickPad, slowHeld, validBindings } from "./controls";
import { cameraView, stationOf } from "./camera";
import { goalName, goalText, guessText, lessons, Linger, mmss, traceTable } from "./driving";
import type { Frame, RunReport, Season } from "./types";
import arena from "../seasons/arena.json";
import sorting from "../seasons/sorting.json";

test("goal words come from the season and say when it is only likely", () => {
  const s = arena as unknown as Season;
  const named = { targets: s.targets.map((t) => ({ ...t, label: "Hub" })) };
  expect(goalName(named, 0)).toBe("Hub");
  // Goals with different names are not called by one of them.
  expect(goalName({ targets: [...named.targets, { ...s.targets[0], side: 0, label: "Net" }] }, 0)).toBe("Goal");
  expect(goalText({ open: false, changes_in: 1800 }, "Hub")).toBe("Hub closed, opens in 18 s");
  expect(goalText({ open: true, changes_in: 401, unsure: true }, "Goal")).toBe("Goal open, may close in 5 s");
  expect(goalText({ open: false, grace: 120 }, "Goal")).toBe("Goal closed, pieces still count for 2 s");
  expect(goalText({ open: true }, "Goal")).toBe("Goal open");
  expect(mmss(9801)).toBe("1:39");
});

test("the curve is gentle near the middle, full at the end and keeps the direction", () => {
  expect(curved(1, 1)).toBe(1);
  expect(curved(0.5, 0)).toBe(0.5);
  expect(curved(0.5, 1)).toBeCloseTo(0.125);
  const out = new Feel().shape({ x: 0.3, y: 0.4, turn: -0.5 }, false, { curve: 1, slew: 0, slow: 0.4 }, 0.01);
  expect(out.y / out.x).toBeCloseTo(4 / 3);
  expect(Math.hypot(out.x, out.y)).toBeCloseTo(0.125);
  expect(out.turn).toBeCloseTo(-0.125);
  // A keyboard diagonal stays a full diagonal: the engine limits it to top speed.
  expect(new Feel().shape({ x: 1, y: 1, turn: 0 }, false, defaultBindings.feel, 0.01)).toMatchObject({ x: 1, y: 1 });
});

test("easing in holds back starts and reversals but never a stop", () => {
  const f = new Feel(),
    feel = { curve: 0, slew: 0.5, slow: 0.4 },
    y = (v: number, dt = 0.1) => f.shape({ x: 0, y: v, turn: 0 }, false, feel, dt).y;
  expect(y(1)).toBeCloseTo(0.2);
  expect(y(1)).toBeCloseTo(0.4);
  expect(y(0)).toBe(0);
  expect(y(1, 1)).toBe(1);
  expect(y(-1)).toBeCloseTo(-0.2);
  expect(f.shape({ x: 0, y: 1, turn: 1 }, true, { ...feel, slew: 0 }, 0.1)).toMatchObject({ y: 0.4, turn: 0.4 });
});

test("a saved map from before slow mode keeps every key and gets a free one", () => {
  const { slow: _, ...keys } = defaultBindings.keys;
  const { slow: __, ...buttons } = defaultBindings.buttons;
  const old = { ...defaultBindings, feel: undefined, keys: { ...keys, fire: "KeyX" }, buttons };
  expect(validBindings(old)).toBe(false);
  const now = completed(old) as typeof defaultBindings;
  expect(validBindings(now)).toBe(true);
  expect(now.keys.fire).toBe("KeyX");
  expect(now.keys.slow).toBe("KeyZ");
  expect(slowHeld(new Set(["KeyZ"]), null, now)).toBe(true);
  expect(controls(new Set(["KeyX"]), null, now).fire).toBe(true);
  expect(validBindings({ ...now, feel: { ...now.feel, slow: 0 } })).toBe(false);
});

test("the pad being used is the one that drives", () => {
  const pad = (index: number, axis = 0, pressed = false) => ({ index, connected: true, axes: [axis], buttons: [{ pressed }] }) as unknown as Gamepad;
  expect(pickPad([null, pad(1), pad(2)], null, 0.14)?.index).toBe(1);
  expect(pickPad([pad(1), pad(2, 0, true)], 1, 0.14)?.index).toBe(2);
  // The one in use keeps control while it is held, and drift does not take it over.
  expect(pickPad([pad(1, 0.9), pad(2, 0, true)], 1, 0.14)?.index).toBe(1);
  expect(pickPad([pad(1), pad(2, 0.2)], 1, 0.14)?.index).toBe(1);
  expect(pickPad([{ ...pad(1), connected: false } as Gamepad], 1, 0.14)).toBeUndefined();
});

test("the station camera stands behind the wall at the robot's own station", () => {
  const s = arena as unknown as Season;
  const robots = s.robots;
  const seats = robots.map((_, i) => stationOf(robots, i));
  expect(new Set(seats).size).toBe(robots.length);
  const none = [] as Frame["snap"]["robots"];
  for (const [i, r] of robots.entries()) {
    const view = cameraView("station" + seats[i], s, none)!;
    expect(r.side ? view.eye[0] > s.field[0] : view.eye[0] < 0).toBe(true);
    // The wall between the driver and the field is cut away.
    expect(view.wall).toBe(r.side ? s.field[0] : 0);
  }
});

test.each([
  ["arena", arena],
  ["sorting", sorting],
])("the view from above holds the whole %s field in any window", (_, season) => {
  const s = season as unknown as Season,
    [l, w] = s.field;
  for (const aspect of [0.6, 1, 1.6, 2.4]) {
    const v = cameraView("top", s, [], aspect)!;
    const d = v.target.map((t, i) => t - v.eye[i]),
      len = Math.hypot(...d),
      f = d.map((x) => x / len),
      up = [0, -f[2], f[1]],
      edge = Math.tan((v.fov! * Math.PI) / 360);
    let fill = 0;
    for (const [x, y] of [[0, 0], [l, 0], [0, w], [l, w]]) {
      const p = [x - v.eye[0], y - v.eye[1], -v.eye[2]],
        depth = p[0] * f[0] + p[1] * f[1] + p[2] * f[2],
        across = Math.abs(p[0]) / depth / (edge * aspect),
        along = Math.abs(p[1] * up[1] + p[2] * up[2]) / depth / edge;
      expect(Math.max(across, along)).toBeLessThanOrEqual(1);
      fill = Math.max(fill, across, along);
    }
    // And no further away than it has to be.
    expect(fill).toBeGreaterThan(0.93);
  }
});

const report: RunReport = {
  robot: "B1",
  ticks: 3000,
  counts: [{ kind: 0, scored: 12 }],
  cycles: [[500, 600], [500, 1100], [500, 1600], [600, 2200], [900, 2900], [900, 3000]],
  mechanisms: ["Drive", "Shooter"],
  power: { lowest: 6.6, lowest_tick: 700, brownouts: 2, brownout_ticks: 120, peak: 300, energy: [9000, 200], charge: 1.2, limited_ticks: 600, slip_ticks: 0, ticks: 3000, trace: [[0.25, 12, 20, 1], [9.9, 8, 200, 3], [10, 11, 50, 2]] },
};
test("a run's facts name what happened, and only what happened", () => {
  const all = lessons(report, "metric");
  expect(all[0]).toBe("The motors cut out 2 times, for 1.2 s in all. Drive took the most energy.");
  expect(all[1]).toContain("slowest cycle took 9.0 s and ended at 0:29");
  expect(all[2]).toBe("Cycles got slower: 5.0 s on average at the start, 9.0 s at the end.");
  expect(all[3]).toContain("20% of the time");
  expect(all.join()).not.toContain("slipped");
  expect(lessons({ ...report, cycles: [], power: undefined }, "metric")).toEqual([]);
  expect(traceTable(report.power!.trace)).toEqual([
    { from: 0, low: 8, amps: 110, speed: 2 },
    { from: 10, low: 11, amps: 50, speed: 2 },
  ]);
});
test("guessed parts are named", () => {
  expect(guessText({ guessed: ["battery", "drive", "arm"] })).toBe("Typical values, not measured on this robot: battery, drive motors and arm motors.");
  expect(guessText({})).toBeNull();
});
test("a sign stays long enough to read and goes when the run resets", () => {
  const l = new Linger(100);
  expect([l.see(false, 5), l.see(true, 10), l.see(false, 110), l.see(false, 111)]).toEqual([false, true, true, false]);
  l.see(true, 200);
  expect(l.see(false, 0)).toBe(false);
});
