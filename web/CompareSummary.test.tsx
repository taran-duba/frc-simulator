import { describe, expect, it } from "vitest";
import archetypeRaw from "./fixtures/archetype.json?raw";
import arenaRaw from "../seasons/arena.json?raw";
import { build, consistent, identify, presets, toSpec } from "./robots";
import { summed } from "./CompareSummary";
import { lineX, onField } from "./StartPicker";
import {
  startProblem,
  check,
  emptyForm,
  otherHalf,
  runsOf,
  siblingOf,
  type ExperimentRecord,
  type ListEntry,
} from "./experiments";
import type { Season } from "./types";

const record = () => JSON.parse(archetypeRaw) as ExperimentRecord;
const metric = (r: ExperimentRecord, key: string) =>
  r.summary.metrics.find((m) => m.key === key)!;

describe("plain summary", () => {
  it("leads with points scored, never the margin, and says why", () => {
    const s = summed(record(), "metric");
    expect(s.title).toBe("rebuilt B1 scores more itself");
    expect(s.lead).toBe(
      "137 points a match scored by the robot against 114. rebuilt B1 scored more in 5 of 5 matches.",
    );
    expect(s.foul).toBeNull();
    expect(s.why[0]).toBe(
      "rebuilt B1 collected 22% more pieces (61 against 50).",
    );
    expect(s.stats.map((x) => x.label)).toContain("Matches won");
  });
  it("says so when fouls undo the scoring lead (a real record with fouls added for the test)", () => {
    const r = record();
    metric(r, "alliance.awards_to_opponent").variant!.mean = 250;
    const s = summed(r, "metric");
    expect(s.title).toBe(
      "rebuilt B1 scores more itself, but its alliance's fouls cost as much",
    );
    expect(s.foul).toContain(
      "0 points a match with arena B1 and 250 with rebuilt B1",
    );
  });
  it("names no winner when the difference is noise", () => {
    const r = record();
    metric(r, "focus.direct_points").paired!.verdict = "Inconclusive";
    const s = summed(r, "metric");
    expect(s.title).toBe("Too close to call");
    expect(s.why).toEqual([]);
    // It says how big a gap this many matches could have shown.
    metric(r, "focus.direct_points").paired!.ci95 = [-6, 10];
    expect(summed(r, "metric").lead).toMatch(/a gap under about 8 points cannot be told from luck/);
  });
});

describe("two robots", () => {
  const robots = (JSON.parse(arenaRaw) as Season).robots;
  const form = {
    ...emptyForm(0),
    kind: "Archetype" as const,
    source: "robot:1",
    sourceA: "robot:2",
  };
  it("sends both builds under their names and asks its own question", () => {
    const { errors, request } = check(form, robots, "metric");
    expect(errors).toEqual([]);
    expect(request).toMatchObject({
      labels: ["B3's build", "B2's build"],
      field: "Full",
      question: "Which scores more, B3's build or B2's build?",
    });
    expect((request!.baseline as (typeof robots)[0]).id).toBe("B1");
    // Both builds play the chosen role, not the one the starting spot has.
    const hybrid = robots.map((x, i) =>
      i ? x : { ...x, bot: { ...x.bot!, role: "Hybrid" as const } },
    );
    const played = check(form, hybrid, "metric").request!;
    expect((played.baseline as (typeof robots)[0]).bot!.role).toBe("Scorer");
    expect(
      (played.robots as { robot: (typeof robots)[0] }[])[0].robot.bot!.role,
    ).toBe("Scorer");
    expect(
      check({ ...form, sourceA: "robot:1" }, robots, "metric").errors[0],
    ).toContain("run the same robot");
  });
  it("starts both builds where the robot was dragged", () => {
    const start: [number, number, number] = [2, 3, 0.5];
    const made = check({ ...form, start }, robots, "metric").request!;
    // The builds differ in length, so their middles differ; their front bumpers do not.
    const front = (r: (typeof robots)[0]) =>
      r.start[0] + (Math.cos(r.start[2]) * r.profile.size[0]) / 2;
    const want =
      start[0] + (Math.cos(start[2]) * robots[0].profile.size[0]) / 2;
    expect(front(made.baseline as (typeof robots)[0])).toBeCloseTo(want, 3);
    expect(
      front((made.robots as { robot: (typeof robots)[0] }[])[0].robot),
    ).toBeCloseTo(want, 3);
    expect(
      (
        check({ ...form, sourceA: "" }, robots, "metric").request!
          .baseline as (typeof robots)[0]
      ).start,
    ).toEqual(robots[0].start);
    // Dragged off the edge, it stops where its turning circle still fits.
    const [x, y] = onField([-5, 99, 0], [16, 8], [0.6, 0.8]);
    expect([x, y]).toEqual([0.501, 7.499]);
  });
  it("keeps a turned robot's bumpers on the starting line", () => {
    const robot = {
      start: [3.63, 2, 0] as [number, number, number],
      profile: {
        ...robots[0].profile,
        size: [0.8, 0.6, 0.4] as [number, number, number],
      },
    };
    const zone = {
      min: [3.98, 0, 0] as [number, number, number],
      max: [4.03, 8, 2] as [number, number, number],
    };
    expect(lineX(robot, 0, zone)).toBe(3.63);
    expect(lineX(robot, Math.PI / 2, zone)).toBe(3.73);
    expect(lineX(robot, Math.PI / 2)).toBe(3.63);
  });
  it("names the rule a starting spot breaks", () => {
    expect(
      startProblem(
        "The variant is not valid: E_START /robots/0 B1 must start over the line (G303)",
      ),
    ).toBe("B1 must start over the line (G303)");
    expect(
      startProblem("The variant is not valid: E_OVERLAP /robots/0"),
    ).toContain("overlaps");
    expect(startProblem("Choose a preset")).toBeNull();
  });
  it("runs alone first, then the full match, and links the two records", () => {
    const runs = runsOf(check(form, robots, "metric").request!, "Both");
    expect(runs.map((r) => [r.field, r.name])).toEqual([
      ["Solo", "B3's build vs B2's build · alone"],
      ["Full", "B3's build vs B2's build · full match"],
    ]);
    const row = (id: string, name: unknown, saved: string) =>
      ({ id, name, saved }) as ListEntry;
    const rows = [
      row("old", runs[1].name, "2026-12-01T00:00:00Z"),
      row("full", runs[1].name, "2026-12-16T10:01:00Z"),
      row("solo", runs[0].name, "2026-12-16T10:00:00Z"),
    ];
    expect(siblingOf(rows, { id: "solo", name: String(runs[0].name) })).toBe(
      "full",
    );
    expect(otherHalf("Speed test")).toBeNull();
    expect(siblingOf(rows, { id: "x", name: "Speed test" })).toBeNull();
  });
});

describe("saved builds run the parts they list", () => {
  const robot = (JSON.parse(arenaRaw) as Season).robots[0];
  const hightide = presets.find((p) => p.id === "4414-2026")!;
  const spec = build(toSpec(robot), hightide.parts);
  const stale = { ...spec, arm: true, climb: true };
  it("switches off a climber the build lists as left out", () => {
    const fixed = consistent({
      name: "Hightide 2026",
      spec: stale,
      parts: hightide.parts,
    });
    expect([fixed.spec.climb, fixed.spec.arm]).toEqual([false, false]);
    expect(fixed.spec.shooter).toBe(true);
  });
  it("leaves a build that does climb alone", () => {
    const parts = { ...hightide.parts, endgame: "telescoping-hook-climber" };
    const climber = { name: "c", spec: build(toSpec(robot), parts), parts };
    expect(climber.spec.climb).toBe(true);
    expect(consistent(climber)).toEqual(climber);
  });
  it("the builder names the climber a robot really has, not the remembered part", () => {
    expect(identify(stale, hightide.parts).endgame).not.toBe("no-climb");
    expect(identify(spec, hightide.parts)).toEqual(hightide.parts);
  });
});
