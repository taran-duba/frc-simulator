import type { RobotCad } from "./cad";
import { describe, expect, it, vi } from "vitest";
// Record fixtures written by the real CLI (web/fixtures/generate.sh) on the SYNTHETIC Arena
// season (seasons/arena.json). They are simulated runs, not measurements.
import baselineRaw from "./fixtures/single-favors-baseline.json?raw";
import variantRaw from "./fixtures/single-favors-variant.json?raw";
import inconclusiveRaw from "./fixtures/single-inconclusive.json?raw";
import noDifferenceRaw from "./fixtures/single-no-difference.json?raw";
import archetypeRaw from "./fixtures/archetype.json?raw";
import allianceRaw from "./fixtures/alliance.json?raw";
import legacyRaw from "./fixtures/legacy-open.json?raw";
import arenaRaw from "../seasons/arena.json?raw";
import {
  changeRows,
  check,
  emptyForm,
  exportRecord,
  headline,
  importInto,
  inputsLabel,
  interval,
  loadList,
  metricLabels,
  metricNotes,
  metricUnits,
  metricValue,
  newestFirst,
  num,
  primaryOf,
  rebuild,
  requestPlan,
  seedDifferences,
  signed,
  unitText,
  valuesSource,
  bestOf,
  type ExperimentRecord,
  type SweepRecord,
  type Form,
  type Plan,
  type Row,
} from "./experiments";
import type { Robot, Season } from "./types";
import { fidelityParameters, parameters } from "./parameters";

const load = (raw: string) => JSON.parse(raw) as ExperimentRecord;
const records = {
  FavorsBaseline: load(baselineRaw),
  FavorsVariant: load(variantRaw),
  Inconclusive: load(inconclusiveRaw),
  NoDifference: load(noDifferenceRaw),
};
const archetype = load(archetypeRaw),
  alliance = load(allianceRaw),
  arena = JSON.parse(arenaRaw) as Season;
const complete = (r: ExperimentRecord) => ({ status: r.status, requested: r.summary.requested, pairs: r.summary.pairs });
const head = (r: ExperimentRecord) => headline(primaryOf(r.summary)!, r.summary.verdict, complete(r));

describe("verdict wording", () => {
  it("the fixtures cover all four verdicts, from real engine runs", () => {
    for (const [verdict, r] of Object.entries(records)) {
      expect(r.format).toBe("fieldlab-experiment");
      expect(r.summary.verdict).toBe(verdict);
      expect(r.status).toBe("Complete");
    }
  });
  it("a direction is stated with its interval, its seed count and as provisional", () => {
    const b = head(records.FavorsBaseline);
    expect(b.title).toBe("Direct points: favors A");
    expect(b.conclusive).toBe(true);
    expect(b.body[0]).toBe("B − A averaged −34 points per match, 95% interval −46.3 to −21.7 points, over 5 paired seeds.");
    expect(b.body[1]).toBe("B did better on 0, the same on 0 and worse on 5 of 5 seeds, by this metric's direction (higher is better).");
    expect(b.next).toBe("Provisional: a direction from 5 seeds can reverse with more. Run 30 seeds before acting on it.");
    const v = head(records.FavorsVariant);
    expect(v.title).toBe("Direct points: favors B");
    expect(v.body[0]).toBe("B − A averaged +60 points per match, 95% interval +48 to +72 points, over 5 paired seeds.");
    for (const h of [b, v]) {
      expect(h.title).not.toMatch(/\bwins?\b|\bbetter\b/i);
      expect(h.body.join(" ")).toContain("95% interval");
    }
  });
  it("no difference means every seed was identical", () => {
    const h = head(records.NoDifference);
    expect(h.title).toBe("Direct points: no difference");
    expect(h.body).toEqual(["Every one of the 5 seeds gave exactly the same direct points in A and B. In this model the change does not reach this metric."]);
    expect(h.next).toContain("Check that the change matters");
  });
  it("inconclusive is a valid answer with a plain next step", () => {
    const h = head(records.Inconclusive);
    expect(h.title).toBe("Direct points: inconclusive");
    expect(h.conclusive).toBe(false);
    expect(h.body[0]).toBe("B − A averaged −4.8 points per match, 95% interval −12.6 to +2.97 points, over 5 paired seeds.");
    expect(h.body[1]).toContain("That is a valid answer: inside this model the difference is smaller than the seed-to-seed noise.");
    expect(h.next).toBe("Run 30 seeds to narrow the interval.");
    // With 30 seeds the advice changes: more seeds will not help.
    const m = primaryOf(records.Inconclusive.summary)!;
    const thirty = headline({ ...m, paired: { ...m.paired!, n: 30 } }, "Inconclusive", { status: "Complete", requested: 30, pairs: 30 });
    expect(thirty.next).toContain("Even with 30 seeds the difference is smaller than the noise");
    // One seed has no interval at all.
    const one = headline({ ...m, paired: { ...m.paired!, n: 1, ci95: null } }, "Inconclusive", { status: "Complete", requested: 1, pairs: 1 });
    expect(one.body[0]).toContain("One seed has no spread and no interval");
    expect(one.next).toBe("Run 5 seeds for a quick look, or 10 or 30 for a steadier interval.");
  });
  it("partial, cancelled and running summaries say how much they cover", () => {
    const m = primaryOf(records.FavorsVariant.summary)!;
    const partial = headline(m, "FavorsVariant", { status: "Partial", requested: 10, pairs: 5, failed: 2 });
    expect(partial.title).toBe("Partial · Direct points: favors B");
    expect(partial.body[0]).toBe("Partial result: the statistics cover 5 of 10 requested seeds (2 trials failed). Dropping failed seeds can bias a comparison.");
    expect(partial.next).toContain("Provisional");
    const cancelled = headline(m, "Inconclusive", { status: "Cancelled", requested: 30, pairs: 4 });
    expect(cancelled.title).toBe("Cancelled · Direct points: inconclusive");
    expect(cancelled.body[0]).toBe("Cancelled: the statistics cover 4 of 30 requested seeds. Run it to completion before relying on it.");
    const running = headline(m, "FavorsVariant", { status: "Running", requested: 10, pairs: 3 });
    expect(running.title).toBe("So far · Direct points: favors B");
    expect(running.body[0]).toContain("Still running: 3 of 10 seeds have finished in both arms.");
    // Even 30 complete seeds are called provisional when the record is not complete.
    const p30 = headline({ ...m, paired: { ...m.paired!, n: 30 } }, "FavorsVariant", { status: "Partial", requested: 31, pairs: 30 });
    expect(p30.next).toContain("Provisional");
    expect(headline({ ...m, paired: { ...m.paired!, n: 30 } }, "FavorsVariant", { status: "Complete", requested: 30, pairs: 30 }).next).toBeNull();
  });
});

describe("metric names and units", () => {
  it("match what the core wrote into every fixture record, metric by metric", () => {
    const legacy = (JSON.parse(legacyRaw) as { record: ExperimentRecord }).record;
    for (const r of [...Object.values(records), archetype, alliance, legacy]) {
      // The core summarizes every metric it knows, so each record lists the full set.
      expect(r.summary.metrics.map((m) => m.key).sort()).toEqual(Object.keys(metricUnits).sort());
      for (const m of r.summary.metrics) {
        expect(metricUnits[m.key], m.key).toBe(m.unit);
        expect(metricLabels[m.key], m.key).toBe(m.label);
        expect(metricValue[m.key], m.key).toBeTypeOf("function");
      }
    }
  });
  it("say which entries zero-point entries count, since the match view counts fewer (legacy-3)", () => {
    expect(metricNotes["focus.zero_point_entries"]).toMatch(/either alliance's target/);
    expect(metricNotes["focus.zero_point_entries"]).toMatch(/own-goal/);
    // Metrics a robot can lack say that their mean covers only the seeds that produced them.
    for (const k of ["focus.first_credit_s", "focus.auto_completed_s"]) expect(metricNotes[k], k).toMatch(/only the seeds/);
    for (const k of Object.keys(metricNotes)) expect(metricLabels[k], k).toBeDefined();
  });
  it("a metric no seed produced in both arms says so instead of blaming one seed", () => {
    const m = primaryOf(records.Inconclusive.summary)!;
    const h = headline({ ...m, paired: null }, "Inconclusive", { status: "Complete", requested: 5, pairs: 0 });
    expect(h.body).toEqual(["No seed produced direct points in both A and B, so there is nothing to compare."]);
    expect(h.title).toBe("Direct points: inconclusive");
  });
});

describe("numbers and units", () => {
  it("formats values, signs and intervals with units", () => {
    expect(num(121.6)).toBe("122");
    expect(num(47.96)).toBe("48");
    expect(num(2.974)).toBe("2.97");
    expect(num(0.2)).toBe("0.2");
    expect(num(-0.0001)).toBe("0");
    expect(num(-12.57)).toBe("−12.6");
    expect(signed(5)).toBe("+5");
    expect(signed(-5)).toBe("−5");
    expect(signed(0)).toBe("0");
    expect(interval([-1.5, 2.25], "points")).toBe("−1.5 to +2.25 points");
    expect(interval([0.5, 1], "count")).toBe("+0.5 to +1");
    expect(interval([1, 2], "m/s^2")).toBe("+1 to +2 m/s²");
    expect(interval(null, "points")).toBe("no interval (needs at least 2 seeds)");
    expect(unitText("1")).toBe("");
    expect(unitText("points/min")).toBe("points/min");
  });
  it("per-seed differences read from trials reproduce the engine's paired mean for every metric", () => {
    for (const r of [...Object.values(records), archetype, alliance])
      for (const m of r.summary.metrics) {
        const d = seedDifferences(r.trials, r.spec.slot, m.key);
        if (!m.paired) {
          expect(d.length, m.key).toBeLessThan(2);
          continue;
        }
        expect(d.length, m.key).toBe(m.paired.n);
        expect(d.reduce((s, x) => s + x.d, 0) / d.length, `${r.spec.name} ${m.key}`).toBeCloseTo(m.paired.mean, 9);
      }
  });
});

describe("diff and provenance", () => {
  it("names every changed field by robot", () => {
    expect(changeRows(alliance.changes, alliance.spec.baseline.season)).toEqual([
      { robot: "B2", field: "bot/role", a: "Scorer", b: "Defender" },
      { robot: "B3", field: "profile/speed", a: "3.2", b: "3.8" },
    ]);
    const rows = changeRows(archetype.changes, archetype.spec.baseline.season);
    expect(rows).toHaveLength(archetype.changes.length);
    expect(rows.every((r) => r.robot === "B1")).toBe(true);
    expect(changeRows([{ path: "/surface_grip", baseline: null, variant: 0.8 }], arena)).toEqual([{ robot: null, field: "surface_grip", a: "absent", b: "0.8" }]);
  });
  it("says where each robot's values came from", () => {
    const [b1, b2] = alliance.provenance.baseline;
    expect(valuesSource(b1)).toBe("Default: uncalibrated builder values");
    expect(valuesSource(b2)).toBe("Partial calibration synthetic-b2 (synthetic data): 2 measured, 1 fitted, 1 estimated, 3 default");
    expect(b2.inputs).toBe("Uncertain");
    expect(alliance.provenance.inputs).toBe("Uncertain");
  });
});

describe("form validation", () => {
  const robots = arena.robots;
  const form = (x: Partial<Form>): Form => ({ ...emptyForm(0), question: "Does it help?", ...x });
  it("needs a question and a seed preset", () => {
    expect(check(form({ question: "  ", value: "3" }), robots, "metric").errors).toContain("State the question this experiment answers.");
    expect(check(form({ seeds: 7, value: "3" }), robots, "metric").errors).toContain("Choose 5, 10 or 30 seeds.");
    for (const seeds of [5, 10, 30]) expect(check(form({ seeds, value: "3" }), robots, "metric").errors).toEqual([]);
    expect(check(form({ question: "x".repeat(501), value: "3" }), robots, "metric").errors[0]).toContain("under 500 characters");
  });
  it("one setting sends the core id and the base-unit value", () => {
    const c = check(form({ parameter: "handoff", value: "0.2" }), robots, "metric", [], 7);
    expect(c.request).toEqual({ kind: "SingleVariable", slot: 0, seeds: 10, question: "Does it help?", epoch: 7, parameter: "transfer_time", value: 0.2 });
    // Imperial entry is converted with the shared factor (3.28084 ft per m): 10 ft/s is about 3.048 m/s.
    expect(check(form({ parameter: "speed", value: "10" }), robots, "imperial").request?.value).toBeCloseTo(10 / 3.28084, 12);
    expect(check(form({ parameter: "speed", value: "" }), robots, "metric").errors).toContain("Enter the value B runs.");
    expect(check(form({ parameter: "speed", value: "99" }), robots, "metric").errors[0]).toMatch(/The maximum is/);
  });
  it("sweeps take 2 to 9 distinct values inside the limits", () => {
    expect(check(form({ kind: "Sensitivity", parameter: "speed", values: "3.4" }), robots, "metric").errors).toContain("List 2 to 9 values; the first is the reference.");
    expect(check(form({ kind: "Sensitivity", parameter: "speed", values: "1,2,3,4,5,6,7,8,9,10" }), robots, "metric").errors).toContain("List 2 to 9 values; the first is the reference.");
    expect(check(form({ kind: "Sensitivity", parameter: "speed", values: "3.4, 40" }), robots, "metric").errors[0]).toContain("40 is outside the allowed");
    expect(check(form({ kind: "Sensitivity", parameter: "capacity", values: "12, 9.5" }), robots, "metric").errors).toContain("Capacity is a whole number.");
    // B1 has three lanes: 12.5 and 12.6 pieces/s both store 24 ticks per cycle.
    expect(check(form({ kind: "Sensitivity", parameter: "shot_rate", values: "12.5, 12.6, 6" }), robots, "metric").errors[0]).toBe("12.5 and 12.6 run as the same 12.5 pieces/s; drop one.");
    const ok = check(form({ kind: "Sensitivity", parameter: "speed", values: "11.15, 6.56", seeds: 30 }), robots, "imperial");
    expect(ok.errors).toEqual([]);
    expect(ok.request?.parameter).toBe("speed");
    expect((ok.request?.values as number[])[0]).toBeCloseTo(3.3985, 3);
    expect(ok.request?.metric).toBe("focus.direct_points");
    expect(ok.notes).toEqual(["2 values × 30 seeds = 60 simulated matches."]);
  });
  it("archetype and alliance requests change only what was chosen", () => {
    expect(check(form({ kind: "Archetype" }), robots, "metric").errors).toContain("Choose the build B uses for B1.");
    const a = check(form({ kind: "Archetype", source: "robot:1" }), robots, "metric");
    expect(a.errors).toEqual([]);
    const robot = (a.request?.robots as { slot: number; robot: typeof robots[0] }[])[0];
    expect(robot.slot).toBe(0);
    expect(robot.robot.id).toBe("B1");
    expect(robot.robot.side).toBe(0);
    expect(robot.robot.profile.speed).toBe(robots[1].profile.speed);
    expect(check(form({ kind: "Alliance" }), robots, "metric").errors).toContain("Change at least one robot's build or role for B.");
    const roles = check(form({ kind: "Alliance", slots: { 1: { source: "", role: "Defender" }, 2: { source: "", role: "Scorer" } } }), robots, "metric");
    // B3 is already a scorer: only B2's role is an edit.
    expect(roles.request).toMatchObject({ kind: "Alliance", edits: [{ slot: 1, path: "/bot/role", value: "Defender" }] });
    expect(roles.request?.robots).toBeUndefined();
  });
});

describe("saved experiments", () => {
  const row = (id: string, saved: string, name = id): Row => ({
    id, name, saved, format: "fieldlab-experiment", kind: "SingleVariable", legacy: false, question: "q", created: null, status: "Complete",
    seeds: 5, covered: 5, primary: "focus.direct_points", verdict: "Inconclusive", best: null, inputs: "Nominal", sha256: "x", bytes: 1,
  });
  it("lists newest saved first", async () => {
    const rows = [row("20261216-090000-000-aaaaaaaa", "2026-12-16T09:00:00.000Z"), row("20261216-110000-000-bbbbbbbb", "2026-12-16T11:00:00.000Z"), row("20261215-230000-000-cccccccc", "2026-12-15T23:00:00.000Z")];
    const call = vi.fn(async () => rows);
    expect((await loadList(call)).map((r) => r.id)).toEqual(["20261216-110000-000-bbbbbbbb", "20261216-090000-000-aaaaaaaa", "20261215-230000-000-cccccccc"]);
    expect(call).toHaveBeenCalledWith("experiment_list", null);
    expect(newestFirst([row("b", "t"), row("a", "t")]).map((r) => r.id)).toEqual(["b", "a"]);
  });
  it("import adds a new entry and never replaces a saved one, even an identical copy", async () => {
    const existing = row("20261216-090000-000-aaaaaaaa", "2026-12-16T09:00:00.000Z", "Original");
    const imported = row("20261216-120000-000-dddddddd", "2026-12-16T12:00:00.000Z", "Original");
    const call = vi.fn(async () => ({ entry: imported, duplicate_of: [existing.id] }));
    const out = await importInto(call, [existing]);
    expect(call).toHaveBeenCalledWith("experiment_import", {});
    expect(out.rows.map((r) => r.id)).toEqual([imported.id, existing.id]);
    expect(out.rows[1]).toBe(existing);
    expect(out.notice).toBe("Imported “Original” as a new saved experiment. It is an identical copy of 1 saved experiment; both are kept.");
    const legacy = vi.fn(async () => ({ entry: { ...imported, legacy: true }, duplicate_of: [] }));
    await importInto(legacy, [], true);
    expect(legacy).toHaveBeenCalledWith("experiment_import", { comparison: true });
  });
  it("export asks before replacing a file and treats a dismissed dialog as nothing", async () => {
    const calls: unknown[] = [];
    const exists = async (op: string, data?: unknown) => {
      calls.push(data);
      if (!(data as { overwrite?: boolean }).overwrite) throw "E_EXISTS /tmp/x.json exists";
      return { path: "/tmp/x.json" };
    };
    expect(await exportRecord(exists, "id1", () => false)).toBe("Not exported: the existing file was kept.");
    expect(calls).toEqual([{ id: "id1" }]);
    const asked: string[] = [];
    expect(await exportRecord(exists, "id1", (q) => (asked.push(q), true))).toBe("Exported to /tmp/x.json");
    // The desktop opens its save dialog again for the replacing call, and the question says so.
    expect(asked).toEqual(["A file with that name exists and was kept. Replace it with this experiment? The save dialog opens again; choose the same file to replace it."]);
    expect(calls.slice(1)).toEqual([{ id: "id1" }, { id: "id1", overwrite: true }]);
    expect(await exportRecord(async () => Promise.reject("Cancelled"), "id1", () => true)).toBe("");
    await expect(exportRecord(async () => Promise.reject("E_MISSING no such record"), "id1", () => true)).rejects.toBe("E_MISSING no such record");
  });
});

describe("engine plan preview", () => {
  it("waits for typing to settle and drops a reply for a request that changed meanwhile", async () => {
    vi.useFakeTimers();
    try {
      const replies: ((p: unknown) => void)[] = [];
      const call = vi.fn((_op: string, _data?: unknown) => new Promise<unknown>((resolve) => replies.push(resolve)));
      const shown: { plan?: Plan; error?: string }[] = [];
      const show = (plan: Plan) => shown.push({ plan }),
        fail = (error: string) => shown.push({ error });
      // Typing: a request cancelled before its delay is never sent.
      requestPlan(call, { kind: "SingleVariable", slot: 0, seeds: 5, value: 3 }, show, fail)();
      vi.advanceTimersByTime(1000);
      expect(call).not.toHaveBeenCalled();
      // The first request is sent, then the form changes before the engine answers.
      const first = requestPlan(call, { kind: "SingleVariable", slot: 0, seeds: 5, value: 2 }, show, fail);
      vi.advanceTimersByTime(250);
      expect(call).toHaveBeenCalledWith("experiment_plan", { kind: "SingleVariable", slot: 0, seeds: 5, value: 2 });
      first();
      requestPlan(call, { kind: "SingleVariable", slot: 0, seeds: 5, value: 1 }, show, fail);
      vi.advanceTimersByTime(250);
      expect(call).toHaveBeenCalledTimes(2);
      // The stale reply arrives first and is dropped; the current one is shown.
      replies[0]({ trials: 10, stale: true });
      replies[1]({ trials: 10, stale: false });
      await vi.runAllTimersAsync();
      expect(shown).toEqual([{ plan: { trials: 10, stale: false } }]);
      // An engine refusal is shown without its code.
      const refused = vi.fn(async () => Promise.reject("E_STALE the project changed; set the experiment up again"));
      requestPlan(refused, { kind: "SingleVariable", slot: 0, seeds: 5 }, show, fail);
      await vi.runAllTimersAsync();
      expect(shown.at(-1)).toEqual({ error: "The project changed; set the experiment up again" });
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("final-review fixes (docs/fidelity/final-review-fixes.md, fix-experiments)", () => {
  it("an inconclusive interval is not called equivalence; it says what the interval allows (experiment-4)", () => {
    const m = primaryOf(records.Inconclusive.summary)!;
    const five = head(records.Inconclusive);
    // −12.6 to +2.97 direct points, higher is better: B anywhere from 12.6 worse to 2.97 better.
    expect(five.body[1]).toContain("This does not show that A and B are alike: the data are consistent with B anywhere from 12.6 points worse to 2.97 points better than A per match.");
    const thirty = headline({ ...m, paired: { ...m.paired!, n: 30, ci95: [-36.8, 30.2] } }, "Inconclusive", { status: "Complete", requested: 30, pairs: 30 });
    expect(thirty.body.join(" ")).toContain("anywhere from 36.8 points worse to 30.2 points better");
    expect(thirty.next).not.toMatch(/equivalent/i);
    expect(thirty.next).toContain("Only if a difference as large as 36.8 points either way would not matter to the team");
    // Lower-is-better metrics read the other way round.
    const lower = headline({ label: "Time to first credit", unit: "s", higher_is_better: false, paired: { ...m.paired!, n: 10, ci95: [-1.5, 2] } }, "Inconclusive", { status: "Complete", requested: 10, pairs: 10 });
    expect(lower.body.join(" ")).toContain("anywhere from 2 s worse to 1.5 s better");
  });
  it("nominal inputs do not claim that bot drivers never vary (web-5)", () => {
    expect(inputsLabel.Nominal).not.toContain("drivers do not vary");
    expect(inputsLabel.Nominal).toContain("no mechanism reliability or driver profile");
    expect(inputsLabel.Nominal).toContain("bot steering noise");
  });
  it("a robot edited since calibration says so, so A and B differ (web-1)", () => {
    const b2 = alliance.provenance.baseline[1];
    expect(valuesSource({ ...b2, modified: true })).toBe("Partial calibration synthetic-b2 (synthetic data), modified since calibration: 2 measured, 1 fitted, 1 estimated, 3 default");
    expect(valuesSource({ ...b2, modified: false })).toBe(valuesSource(b2));
  });
  it("a rebuilt robot names the blocks it keeps from the slot (web-2)", () => {
    const robots = structuredClone(arena.robots);
    robots[0] = {
      ...robots[0],
      drivetrain: { max_force: 150 },
      reliability: { intake_success: 0.85, jam_chance: 0.04 },
      driver: { label: "Rookie", aim_error: 0.02 },
      calibration: { id: "example-synthetic", hash: "a".repeat(64), status: "Partial", measured: 1, fitted: 8, estimated: 4, defaults: 1, synthetic: true, fingerprint: "b".repeat(64) },
    };
    const built = rebuild(robots, [], 0, "library:254-2026")!;
    const notices = built.notices.join(" ");
    expect(notices).toContain("keeps its force-limited drivetrain");
    expect(notices).toContain("not by the build's acceleration");
    expect(notices).toContain("keeps its mechanism reliability");
    expect(notices).toContain("keeps its driver profile Rookie");
    expect(notices).toContain("keeps its calibration reference example-synthetic");
    // The same robot without fidelity blocks keeps nothing worth a notice.
    const plain = rebuild(arena.robots, [], 0, "library:254-2026")!;
    expect(plain.notices.join(" ")).not.toMatch(/keeps its/);
    expect(check({ ...emptyForm(0), question: "Q?", kind: "Archetype", source: "library:254-2026" }, robots, "metric").notes.join(" ")).toContain("keeps its force-limited drivetrain");
  });
  it("a CAD shape goes only where its own size goes", () => {
    const robots = structuredClone(arena.robots),
      cad: RobotCad = { id: "0123456789abcdef", name: "Mine", placement: { position: [0, 0, 0], rotation: [0, 0, 0, 1] }, base: 0, solids: [], inertia: [1, 2, 3], joints: [] };
    robots[1] = { ...robots[1], cad, build: { bumper: 0.09, bumper_mass: 7, battery_mass: 6 }, profile: { ...robots[1].profile, size: [0.9, 0.88, 0.7], com: [0, 0, -0.2] } };
    // Another build on the CAD robot's spot has its own size, so the shape and its balance point stay behind.
    for (const key of ["library:254-2026", "robot:0"]) {
      const made = rebuild(robots, [], 1, key)!;
      expect(made.robot.cad).toBeUndefined();
      expect(made.robot.profile.com).toEqual(key === "robot:0" ? robots[0].profile.com : undefined);
      expect(made.notices.join(" ")).toContain("plays as a plain box");
    }
    // The CAD robot's build on another spot brings its shape, size and weight.
    const there = rebuild(robots, [], 0, "robot:1")!.robot;
    expect(there.cad).toEqual(cad);
    expect(there.profile.size).toEqual(robots[1].profile.size);
    expect(there.profile.com).toEqual([0, 0, -0.2]);
    expect(there.start[0]).toBeCloseTo(robots[0].start[0] + (robots[0].profile.size[0] - 0.9) / 2, 3);
    expect([there.id, there.side]).toEqual([robots[0].id, robots[0].side]);
  });
  it("a battery goes with the robot it was set for, and a build that keeps one says so", () => {
    const robots = structuredClone(arena.robots) as Robot[];
    const power = { battery: { charge: "Fresh" }, drive: { motor: "neo", count: 4, ratio: 6, wheel_diameter: 0.1 } } as NonNullable<Robot["power"]>;
    robots[1].power = power;
    expect(rebuild(robots, [], 0, "robot:1")!.robot.power).toEqual(power);
    expect(rebuild(robots, [], 1, "robot:0")!.robot.power).toBeUndefined();
    const kept = rebuild(robots, [], 1, "library:254-2026")!;
    expect(kept.robot.power).toEqual(power);
    expect(kept.notices.join(" ")).toContain("keeps its battery and motors");
    // The settings those motors replace are refused with the reason, as the engine does.
    for (const id of ["accel", "max_force", "spinup"]) {
      const r = id === "spinup" ? { ...robots[1], power: { ...power, shooter: { motor: "neo", count: 1, ratio: 1, wheel_diameter: 0.1, inertia: 0.001 } } } : robots[1];
      const said = [...parameters, ...fidelityParameters].find((p) => p.id === id)!.available(r);
      expect(JSON.stringify(said), id).toMatch(/motors/);
    }
  });
  it("a tie for the best mean names no best value (experiment-7)", () => {
    const point = (effective: number, mean: number) => ({ entered: effective, effective, config: "", trials: [], stats: { n: 5, mean, median: mean, min: mean, max: mean, sd: 0 }, paired: null });
    const sweep = (best: number | null, means: number[]) =>
      ({ analysis: { metric: "focus.direct_points", higher_is_better: true, matched: 5, gains: [], best, diminishing_returns: false, reversal: false, notes: [] }, points: means.map((m, i) => point(i + 1, m)) }) as unknown as SweepRecord;
    expect(bestOf(sweep(1, [3, 3, 3]))).toBeNull();
    expect(bestOf(sweep(2, [3, 3, 2]))).toBeNull();
    expect(bestOf(sweep(3, [1, 2, 3]))).toBe(3);
    expect(bestOf(sweep(null, [1, 2, 3]))).toBeNull();
  });
});
