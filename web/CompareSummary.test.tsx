import { describe, expect, it } from "vitest";
import archetypeRaw from "./fixtures/archetype.json?raw";
import arenaRaw from "../seasons/arena.json?raw";
import { summed } from "./CompareSummary";
import { check, emptyForm, otherHalf, runsOf, siblingOf, type ExperimentRecord, type ListEntry } from "./experiments";
import type { Season } from "./types";

const record = () => JSON.parse(archetypeRaw) as ExperimentRecord;
const metric = (r: ExperimentRecord, key: string) => r.summary.metrics.find((m) => m.key === key)!;

describe("plain summary", () => {
  it("leads with points scored, never the margin, and says why", () => {
    const s = summed(record(), "metric");
    expect(s.title).toBe("rebuilt B1 scores more");
    expect(s.lead).toBe("137 points a match against 114. rebuilt B1 scored more in 5 of 5 matches.");
    expect(s.foul).toBeNull();
    expect(s.why[0]).toBe("rebuilt B1 collected 22% more pieces (61 against 50).");
    expect(s.stats.map((x) => x.label)).toContain("Matches won");
  });
  it("says so when fouls undo the scoring lead (a real record with fouls added for the test)", () => {
    const r = record();
    metric(r, "alliance.awards_to_opponent").variant!.mean = 250;
    const s = summed(r, "metric");
    expect(s.title).toBe("rebuilt B1 scores more, but fouls cancel it out");
    expect(s.foul).toContain("0 points a match with arena B1 and 250 with rebuilt B1");
  });
  it("names no winner when the difference is noise", () => {
    const r = record();
    metric(r, "focus.direct_points").paired!.verdict = "Inconclusive";
    const s = summed(r, "metric");
    expect(s.title).toBe("Too close to call");
    expect(s.why).toEqual([]);
  });
});

describe("two robots", () => {
  const robots = (JSON.parse(arenaRaw) as Season).robots;
  const form = { ...emptyForm(0), kind: "Archetype" as const, source: "robot:1", sourceA: "robot:2" };
  it("sends both builds under their names and asks its own question", () => {
    const { errors, request } = check(form, robots, "metric");
    expect(errors).toEqual([]);
    expect(request).toMatchObject({ labels: ["B3's build", "B2's build"], field: "Full", question: "Which scores more, B3's build or B2's build?" });
    expect((request!.baseline as (typeof robots)[0]).id).toBe("B1");
    expect(check({ ...form, sourceA: "robot:1" }, robots, "metric").errors[0]).toContain("run the same robot");
  });
  it("runs alone first, then the full match, and links the two records", () => {
    const runs = runsOf(check(form, robots, "metric").request!, "Both");
    expect(runs.map((r) => [r.field, r.name])).toEqual([
      ["Solo", "B3's build vs B2's build · alone"],
      ["Full", "B3's build vs B2's build · full match"],
    ]);
    const row = (id: string, name: unknown, saved: string) => ({ id, name, saved }) as ListEntry;
    const rows = [row("old", runs[1].name, "2026-12-01T00:00:00Z"), row("full", runs[1].name, "2026-12-16T10:01:00Z"), row("solo", runs[0].name, "2026-12-16T10:00:00Z")];
    expect(siblingOf(rows, { id: "solo", name: String(runs[0].name) })).toBe("full");
    expect(otherHalf("Speed test")).toBeNull();
    expect(siblingOf(rows, { id: "x", name: "Speed test" })).toBeNull();
  });
});
