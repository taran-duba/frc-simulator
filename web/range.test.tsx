// The execution range in the Compare workspace. Records are written by the real CLI on the
// SYNTHETIC Arena season (web/fixtures/generate.sh); edited copies of them show the outcomes
// those seeds did not give and are not engine results.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import oneRaw from "./fixtures/range-one.json?raw";
import twoRaw from "./fixtures/range-two.json?raw";
import arenaRaw from "../seasons/arena.json?raw";
import { JobPanel, NewExperiment, PlanPreview, ResultView, SavedList } from "./ExperimentWorkspace";
import { check, emptyForm, runsOf, type Form, type JobStatus, type Opened, type Order, type Plan, type RangeRecord, type Row } from "./experiments";
import { lastLine, results, fresh } from "./start";
import type { Season } from "./types";

const season = JSON.parse(arenaRaw) as Season,
  robots = season.robots;
const words = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");
const one = () => JSON.parse(oneRaw) as RangeRecord,
  two = () => JSON.parse(twoRaw) as RangeRecord;
const open = (record: RangeRecord, more: Partial<Opened> = {}): Opened => ({ id: "x", name: "Our range", format: record.format, kind: "Range", legacy: false, verified: true, record, ...more });
const text = (record: RangeRecord, more?: Partial<Opened>) => words(<ResultView opened={open(record, more)} units="metric" />);
/** The two-design record with another order and matching per-level verdicts. */
function outcome(order: Order, verdicts: ("FavorsBaseline" | "FavorsVariant" | "Inconclusive")[]): RangeRecord {
  const r = two();
  r.order = order;
  r.levels.forEach((l, i) => (l.paired!.verdict = verdicts[i]));
  return r;
}
const plan = (x: Partial<Form>) => check({ ...emptyForm(0), kind: "Range", ...x }, robots, "metric", [], 7, season);

describe("a range result", () => {
  it("says what one robot scores as designed and how low and high the levels go", () => {
    const r = one(),
      t = text(r),
      s = r.range[0];
    expect(t).toContain("Our range");
    expect(t).toContain(`${s.design} scores ${Math.round(s.designed)} points a match as designed`);
    for (const v of [s.low, s.high]) expect(t).toContain(String(Math.round(v)));
    for (const name of ["As designed", "With an elite driver", "With an experienced driver", "With a developing driver"]) expect(t).toContain(name);
    // The two things a reader must not get wrong.
    expect(t).toContain("not measured from real drivers");
    expect(t).toContain("every mechanism works every time");
    for (const l of r.limitations) expect(t).toContain(l.replace(/\s+/g, " "));
    expect(t).not.toMatch(/ahead|scores more/i);
  });
  it("prints each level's mean and interval as the engine wrote them", () => {
    const r = two(),
      html = renderToStaticMarkup(<ResultView opened={open(r)} units="metric" />),
      rows = [...html.matchAll(/<tr data-level="([^"]+)">(.*?)<\/tr>/g)];
    expect(rows.map((x) => x[1])).toEqual(r.levels.map((l) => l.level.id));
    rows.forEach(([, , row], i) => {
      const l = r.levels[i];
      for (const p of [l.baseline, l.variant!]) {
        expect(row).toContain(`>${Math.round(p.stats.mean)}<`);
        expect(row).toContain(`${Math.round(p.ci95![0])} to ${Math.round(p.ci95![1])}`);
      }
    });
  });
  it("puts the engine's order in plain words and never calls a design proven", () => {
    const B = two().robot[1],
      A = two().robot[0];
    expect(text(outcome("Holds", ["FavorsVariant", "FavorsVariant", "FavorsVariant", "FavorsVariant"]))).toContain(`${B} scores more at every level`);
    expect(text(outcome("Holds", ["FavorsBaseline", "FavorsBaseline", "FavorsBaseline", "FavorsBaseline"]))).toContain(`${A} scores more at every level`);
    const some = text(outcome("HoldsWhereClear", ["FavorsVariant", "Inconclusive", "FavorsVariant", "Inconclusive"]));
    expect(some).toContain(`${B} scores more where there is a clear difference`);
    expect(some).toContain("2 of the 4 levels");
    const depends = text(outcome("DependsOnExecution", ["FavorsVariant", "FavorsVariant", "Inconclusive", "FavorsBaseline"]));
    expect(depends).toContain("Which robot scores more depends on the driver");
    expect(depends).toContain("do not say which design is better");
    expect(text(outcome("NoClearDifference", ["Inconclusive", "Inconclusive", "Inconclusive", "Inconclusive"]))).toContain("No clear difference at any level");
    for (const o of ["Holds", "HoldsWhereClear", "DependsOnExecution", "NoClearDifference"] as const)
      expect(text(outcome(o, ["FavorsVariant", "FavorsVariant", "FavorsVariant", "FavorsVariant"]))).not.toMatch(/proven|guarantee|will win/i);
  });
  it("a cancelled range says what it covers, and too few matches give no order", () => {
    const r = outcome("NoClearDifference", ["Inconclusive", "Inconclusive", "Inconclusive", "Inconclusive"]);
    r.status = "Cancelled";
    r.seeds = [1, 2];
    r.spec.seeds = [1, 2, 3, 4, 5];
    const t = text(r);
    expect(t).toContain("Stopped early");
    expect(t).toContain("2 of the 5 matches");
    expect(t).toContain("Too few matches to say");
  });
  it("shows what the matches said about the game, only when the app looked", () => {
    expect(text(one())).not.toContain("about this game");
    const found = [{ code: "D_UNUSED", path: "/stations/0", text: "No bot used station X in 5 matches." }];
    const t = text(one(), { advice: { matches: 5, found } });
    expect(t).toContain("What these matches showed about this game (1)");
    expect(t).toContain("No bot used station X in 5 matches.");
    expect(t).toContain("5 matches");
    expect(text(one(), { advice: { matches: 5, found: [] } })).toContain("Nothing stood out");
  });
});

describe("starting a range", () => {
  it("needs one robot only, and sends it to the engine as it plays", () => {
    const c = plan({});
    expect(c.errors).toEqual([]);
    expect(c.request).toMatchObject({ kind: "Range", slot: 0, seeds: 10, field: "Full", epoch: 7, labels: ["Current B1"] });
    expect(c.request!.robots).toBeUndefined();
    expect(c.request!.question).toContain("Current B1");
    // One job, whatever the two-robot form's pair setting is.
    expect(runsOf(c.request!, "Both")).toHaveLength(1);
    expect(plan({ field: "Solo" }).request!.field).toBe("Solo");
  });
  it("takes a second robot and refuses the same one twice", () => {
    const c = plan({ source: "library:254-2014" });
    const key = c.request ? "library:254-2014" : "robot:3",
      d = plan({ source: key });
    expect(d.errors).toEqual([]);
    expect(d.request!.labels).toHaveLength(2);
    expect(d.request!.robots).toHaveLength(1);
    expect(plan({ source: key, sourceA: key }).errors.join()).toContain("same robot");
  });
  it("a robot nobody drives has no driver to change, and the form says so before the engine does", () => {
    const still = robots.map((r, i) => (i ? r : { ...r, bot: null }));
    const c = check({ ...emptyForm(0), kind: "Range" }, still, "metric", [], 7, season);
    expect(c.request).toBeNull();
    expect(c.errors.join()).toContain("B1 has no bot driving it in this game");
    // Other comparisons are left as they were.
    expect(check({ ...emptyForm(0), kind: "Archetype", source: "robot:3" }, still, "metric", [], 7, season).errors).toEqual([]);
  });
  it("the form offers no second robot by default and explains the levels", () => {
    const html = (f: Form, step?: number) =>
      words(<NewExperiment form={f} set={() => {}} robots={robots} units="metric" saved={[]} plan={null} planError="" running={false} run={() => {}} season={season} step={step} />);
    const f: Form = { ...emptyForm(0), kind: "Range" };
    expect(html(f, 1)).toContain("Driver range");
    expect(html(f, 1)).toContain("not measured");
    const t = html(f, 2);
    // One robot until a second is chosen, and the words follow.
    expect(t).toContain("Plays as");
    expect(t).toContain("Leave Robot B empty");
    expect(t).not.toContain("both builds should start");
    const pair = html({ ...f, source: "robot:3" }, 2);
    expect(pair).toContain("Both play as");
    expect(pair).toContain("both builds should start");
  });
  it("the plan counts matches from the engine's own plan", () => {
    const p: Plan = { kind: "Range", name: "n", question: "q", slot: 0, seeds: [1, 2, 3, 4, 5], trials: 40, labels: ["A", "B"], levels: one().levels.map((l) => ({ id: l.level.id, label: l.level.label, basis: l.level.basis })), primary: "focus.direct_points" };
    const t = words(<PlanPreview plan={p} season={season} />);
    expect(t).toContain("40 simulated matches");
    expect(t).toContain("With a developing driver");
  });
});

describe("a range among other experiments", () => {
  const row: Row = { id: "r1", name: "Our range", format: "fieldlab-range", kind: "Range", legacy: false, question: "Q?", created: null, saved: "2026-12-29T10:00:00.000Z", status: "Complete", seeds: 5, covered: 5, primary: "focus.direct_points", verdict: null, best: null, order: "DependsOnExecution", inputs: null, run: "run-1", sha256: "", bytes: 1 };
  const list = (r: Row) => words(<SavedList rows={[r]} busy={false} open={() => {}} rename={() => {}} remove={() => {}} exportOne={() => {}} importFile={() => {}} />);
  it("the saved list says what it found", () => {
    expect(list(row)).toContain("Driver range");
    expect(list(row)).toContain("depends on the driver");
    expect(list({ ...row, order: "Holds" })).toContain("same robot ahead at every level");
    expect(list(row)).not.toContain("no verdict");
  });
  it("the job panel follows it like any other job", () => {
    const job: JobStatus = { job: "job-1", state: "running", kind: "Range", name: "Our range", completed: 12, total: 40, threads: 3, elapsed_s: 2, cancel_requested: false, failures: [], partial: null, record: null, record_status: null, message: null };
    expect(words(<JobPanel status={job} cancel={() => {}} />)).toContain("12 of 40 trials");
    expect(words(<JobPanel status={{ ...job, state: "failed", message: "E_RANGE seed 3 failed: x" }} cancel={() => {}} />)).toContain("Failed: Our range");
  });
  it("the home page repeats it in one line", () => {
    const setup = { form: emptyForm(0), units: "metric" as const, project: { season } as never };
    const s = results({ ...fresh(), running: { ...setup, run: "run-1", next: false } }, [row]);
    expect(lastLine(s.last!)).toBe("Our range, 5 matches per level. Which robot scores more depends on the driver.");
    expect(lastLine({ ...s.last!, order: "Single" })).toContain("The range is saved.");
  });
});
