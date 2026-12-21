import { describe, expect, it, test } from "vitest";
import rangeRaw from "../seasons/range.json?raw";
import casesRaw from "../tests/fixtures/limits.json?raw";
import weights from "./weights.json";
import { passages, suggest } from "./frame";
import { parts, fittable } from "./library";
import { illegal, measure } from "./limits";
import { build, fitPart, flush, fromSpec, merge, presets, presetSpec, savedSpec, toSpec, type Fitted } from "./robots";
import type { Robot, Season } from "./types";
import { estimate } from "./weights";
import { check, emptyForm, rebuild, sources } from "./experiments";

const file = JSON.parse(casesRaw);
const range = JSON.parse(rangeRaw) as Season;
const base: Robot = { ...range.robots[0], equipment: { intake: true, shooter: true, place: false, climb: false, intake_edge: "Front", transfer_ticks: 0, elevation_spread: 0 }, arm: null };
const short = { ...range, robot_limits: file.limits.short } as Season;

describe("robot limits", () => {
  test.each(file.cases as any[])("$name: same answer as the engine", ({ limits, robot: x, over }) => {
    const robot = {
      ...base,
      profile: { ...base.profile, size: x.size, mass: x.mass, intake: x.intake, capacity: x.capacity ?? base.profile.capacity },
      equipment: { ...base.equipment!, place: !!x.arm, intake_height: x.intake_height },
      arm: x.arm ? { ...x.arm, lift: 0, ticks: 100 } : null,
      ...(x.build ? { build: x.build } : {}),
    } as Robot;
    expect(measure(file.limits[limits], robot).filter((m) => m.over).map((m) => m.source)).toEqual(over);
  });
  it("holds a library robot to the season's carry limit", () => {
    const season = { ...range, robot_limits: file.limits.carry } as Season,
      made = presetSpec(base, toSpec(base), presets.find((p) => p.id === "254-2024")!, season, "imperial");
    const robot = merge(base, fromSpec(base, made.spec));
    expect(robot.profile.capacity).toBeLessThanOrEqual(2);
    expect(illegal(season.robot_limits, robot, "imperial")).toEqual([]);
  });
  it("shortens a library intake to the limit and says so, but leaves a typed reach alone", () => {
    const made = fitPart(toSpec(base), "full-width-otb-roller", short.robot_limits, 0.0826, "imperial");
    expect(made.spec.reach).toBeLessThanOrEqual(0.3048 - 0.0826);
    expect(made.notes[0]).toContain("A6");
    const typed = { name: "t", spec: { ...toSpec(base), reach: 0.3 }, parts: { intake: "full-width-otb-roller" } };
    expect(savedSpec(base, typed, short.robot_limits, "imperial").spec.reach).toBe(0.3);
    expect(savedSpec(base, { ...typed, spec: { ...typed.spec, reach: 0.254 } }, short.robot_limits, "imperial").spec.reach).toBeLessThan(0.23);
  });
  it("blocks a robot built for a taller game, and refuses it in an experiment", () => {
    const tall = presets.find((p) => p.id === "254-2025")!,
      made = merge(base, fromSpec(base, presetSpec(base, toSpec(base), tall, short, "imperial").spec));
    expect(illegal(short.robot_limits, made, "imperial").join()).toContain("Height when extended");
    const list = sources([base], [], 0, short, "imperial");
    expect(list.find((s) => s.key === "library:254-2025")!.label).toContain("not legal here (A5)");
    expect(list.find((s) => s.key === "library:4414-2026")!.illegal).toBeUndefined();
    const form = { ...emptyForm(0), kind: "Archetype" as const, source: "library:254-2025" };
    expect(check(form, [base], "imperial", [], undefined, short).errors.join()).toContain("not legal in this game");
    const legal = { ...base, profile: { ...base.profile, intake: 0.2 } };
    expect(check({ ...form, source: "library:4414-2026" }, [legal], "imperial", [], undefined, short).errors).toEqual([]);
  });
  it("a famous robot is legal in the season it played, whatever build block the slot came with", () => {
    // 2024 limits (125 lb, 48 in, 12 in) and a slot whose season declared lighter bumpers than the estimate uses.
    const lim = { weight: { max: 56.926, source: "R103" }, weight_with_bumpers: { max: 63.73, source: "R103+R407" }, height: { max: 1.2192, source: "G413-A" }, extension: { max: 0.3048, source: "R105" } },
      season = { ...range, manual: "2024 game manual", robot_limits: lim } as Season,
      slots = [0.6, 0.95].map((h) => ({ ...base, profile: { ...base.profile, size: [0.852, 0.852, h] }, build: { bumper: 0.083, bumper_mass: 5.4, battery_mass: 5.9 } }) as Robot);
    for (const slot of slots)
      for (const p of presets.filter((x) => x.year === 2024)) {
        const made = presetSpec(slot, toSpec(slot), p, season, "imperial");
        expect(illegal(lim, merge(slot, fromSpec(slot, made.spec)), "imperial"), p.id).toEqual([]);
      }
    // An estimate over the limit is held to it, and says so.
    const tight = { ...season, robot_limits: { ...lim, weight: { max: 40, source: "R103" }, weight_with_bumpers: undefined } } as Season,
      held = presetSpec(slots[0], toSpec(slots[0]), presets.find((x) => x.id === "254-2024")!, tight, "imperial");
    expect(held.notes.join()).toContain("passed inspection");
    expect(illegal(tight.robot_limits, merge(slots[0], fromSpec(slots[0], held.spec)), "imperial")).toEqual([]);
  });
  it("fits a rung climber with a legal hook that can span the bars", () => {
    const { spec } = fitPart(toSpec(base), "tower-rung-climber", short.robot_limits, 0.0826, "imperial");
    expect(spec.stroke).toBe(0.5);
    expect(spec.height / 2 + spec.arm_height).toBeLessThanOrEqual(0.762 + 1e-9);
  });
});

describe("weight estimate", () => {
  const frame = { length: 27 * 0.0254, width: 27 * 0.0254, height: 0.5 };
  it("has an entry for every part, light to heavy", () => {
    // Reference entries are never fitted, so they carry no weight.
    for (const p of parts.filter(fittable)) {
      const kg = (weights.parts as Record<string, { kg: number[] }>)[p.id]?.kg;
      expect(kg, p.id).toBeDefined();
      expect(kg[0] <= kg[1] && kg[1] <= kg[2], p.id).toBe(true);
    }
  });
  it("puts robots that passed a 115 lb inspection at or under 115 lb", () => {
    for (const p of presets.filter((x) => x.year >= 2025)) {
      const lb = estimate(frame, p.parts).likely * 2.20462;
      expect(lb, p.id).toBeGreaterThan(75);
      expect(lb, p.id).toBeLessThan(115.5);
    }
  });
  it("grows with the frame and leaves a robot nobody resized alone", () => {
    const parts = presets[0].parts;
    expect(estimate({ ...frame, width: 0.8 }, parts).likely).toBeGreaterThan(estimate(frame, parts).likely);
    const same = fromSpec(base, toSpec(base));
    expect(same.build).toBeUndefined();
    expect(same.start).toBeUndefined();
    expect(same.profile!.size).toEqual(base.profile.size);
  });
  it("keeps the front bumper in place when the length changes", () => {
    expect(flush([3, 1, 0], [0.8, 0.7], [0.6, 0.7])).toEqual([3.1, 1, 0]);
    expect(flush([3, 1, Math.PI], [0.8, 0.7], [0.6, 0.7])).toEqual([2.9, 1, Math.PI]);
  });
});

describe("frame suggestions", () => {
  const parts: Fitted = presets[0].parts,
    spec = build({ ...toSpec(base), mass_auto: true }, parts);
  it("gives three whole-inch frames inside the limits", () => {
    const list = suggest(short, base, spec, parts, "imperial");
    expect(list.map((s) => s.id)).toEqual(["balanced", "compact", "storage"]);
    for (const s of list) {
      for (const v of [s.length, s.width, s.height]) expect(Math.abs(v / 0.0254 - Math.round(v / 0.0254))).toBeLessThan(1e-6);
      expect(2 * (s.length + s.width)).toBeLessThanOrEqual(short.robot_limits!.perimeter!.max + 1e-6);
      expect(s.height).toBeLessThanOrEqual(short.robot_limits!.start_height!.max + 1e-6);
      expect(s.pounds).toBeLessThanOrEqual(short.robot_limits!.weight!.max);
    }
    expect(list[2].holds).toBeGreaterThanOrEqual(Math.max(list[0].holds, list[1].holds));
  });
  it("keeps a legal climber legal at every suggested size", () => {
    const fitted: Fitted = { ...parts, endgame: "tower-rung-climber" },
      light = { ...short, robot_limits: { ...short.robot_limits!, weight: undefined, weight_with_bumpers: undefined } } as Season,
      climber = fitPart(spec, "tower-rung-climber", light.robot_limits, 0.0826, "imperial").spec,
      made = (s: typeof spec) => illegal(light.robot_limits, merge(base, fromSpec(base, s)), "imperial");
    const start = { ...climber, reach: 0.2 };
    expect(made(start)).toEqual([]);
    const list = suggest(light, base, start, fitted, "imperial");
    expect(new Set(list.map((s) => [s.length, s.width, s.height].join())).size).toBe(3);
    for (const s of list) expect(made(s.spec)).toEqual([]);
  });
  it("has nothing to offer when the parts alone are over the limit", () => {
    const light = { ...short, robot_limits: { weight: { max: 20, source: "X" } } } as Season;
    expect(suggest(light, base, spec, parts, "imperial")).toEqual([]);
  });
  it("finds a gap held off the floor and ignores one with a base under it", () => {
    const beam = { id: "beam", center: [5, 2, 0.8], size: [0.1, 1.2, 0.4], pitch: 0 },
      wall = { id: "wall", center: [5, 2, 0.1], size: [0.4, 1.2, 0.2], pitch: 0 };
    expect(passages({ field: [16, 8], blocks: [beam] } as never).map((p) => +p.clearance.toFixed(2))).toEqual([0.6]);
    expect(passages({ field: [16, 8], blocks: [beam, wall] } as never)).toEqual([]);
  });
});
it("old seasons without limits rebuild robots as before", () => {
  // A library-estimate preset (254-2026 carries owner figures that resize the frame).
  const made = rebuild([base], [], 0, "library:1678-2026", "metric", range)!;
  expect(made.robot.build).toBeUndefined();
  expect(made.robot.profile.intake).toBe(0.254);
});

it("a bigger frame keeps a start moved against a wall on the field", () => {
  const s = JSON.parse(rangeRaw) as Season;
  const r = s.robots[0];
  const half = (size: number[]) => Math.hypot(size[0], size[1]) / 2;
  const moved = { ...r, start: [half(r.profile.size) + 0.002, half(r.profile.size) + 0.002, 0] as typeof r.start };
  const spec = { ...toSpec(moved), length: toSpec(moved).length + 0.2, width: toSpec(moved).width + 0.2 };
  const grown = merge(moved, fromSpec(moved, spec, s.field));
  const reach = half(grown.profile.size);
  expect(grown.start[0]).toBeGreaterThanOrEqual(reach);
  expect(grown.start[1]).toBeGreaterThanOrEqual(reach);
  // Without the field the start is only shifted along the heading, as before.
  expect(merge(moved, fromSpec(moved, spec)).start[1]).toBeLessThan(reach);
});
