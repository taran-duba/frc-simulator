import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
// Record fixtures written by the real CLI (web/fixtures/generate.sh) on the SYNTHETIC Arena
// season (seasons/arena.json). They are simulated runs, not measurements.
import baselineRaw from "./fixtures/single-favors-baseline.json?raw";
import variantRaw from "./fixtures/single-favors-variant.json?raw";
import inconclusiveRaw from "./fixtures/single-inconclusive.json?raw";
import noDifferenceRaw from "./fixtures/single-no-difference.json?raw";
import archetypeRaw from "./fixtures/archetype.json?raw";
import allianceRaw from "./fixtures/alliance.json?raw";
import capacityRaw from "./fixtures/sweep-capacity.json?raw";
import shotRateRaw from "./fixtures/sweep-shot-rate.json?raw";
import legacyRaw from "./fixtures/legacy-open.json?raw";
import arenaRaw from "../seasons/arena.json?raw";
import { DiffStrip, JobPanel, MetricTable, NewExperiment, ResultView, SavedList } from "./ExperimentWorkspace";
import { SIMULATED_NOTE, emptyForm, kindHelp, newestFirst, type ExperimentRecord, type Form, type JobStatus, type ListEntry, type Opened, type Plan, type Row, type SweepRecord } from "./experiments";
import type { Season } from "./types";

const page = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");
const opened = (raw: string, name = "Fixture"): Opened => {
  const record = JSON.parse(raw);
  return { id: "20261216-000000-000-00000000", name, format: record.format, kind: record.spec.kind ?? "Sensitivity", legacy: false, verified: true, record };
};
const view = (o: Opened, units: "metric" | "imperial" = "metric") => renderToStaticMarkup(<ResultView opened={o} units={units} />);
const count = (html: string, needle: string) => html.split(needle).length - 1;

describe("results", () => {
  it("every verdict, inconclusive included, gets the same headline block", () => {
    const blocks = [baselineRaw, variantRaw, inconclusiveRaw, noDifferenceRaw].map((raw) => {
      const html = view(opened(raw));
      // One headline block, same element, same classes, same title size.
      expect(count(html, '<section class="verdict"')).toBe(1);
      expect(count(html, '<strong class="verdict-title">')).toBe(1);
      return page(<ResultView opened={opened(raw)} units="metric" />);
    });
    expect(blocks[0]).toContain("Favors A Direct points: favors A");
    expect(blocks[1]).toContain("Favors B Direct points: favors B");
    expect(blocks[2]).toContain("Inconclusive Direct points: inconclusive");
    expect(blocks[2]).toContain("Next step: Run 30 seeds to narrow the interval.");
    expect(blocks[2]).toContain("the difference is smaller than the seed-to-seed noise");
    expect(blocks[3]).toContain("No difference Direct points: no difference");
    expect(blocks[1]).toContain("Next step: Provisional: a direction from 5 seeds can reverse with more.");
  });
  it("shows the question, what changed, every changed field and what was held constant", () => {
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    const text = page(<ResultView opened={opened(variantRaw, "Capacity check")} units="metric" />);
    expect(text).toContain("Capacity check");
    expect(text).toContain(r.spec.question);
    expect(text).toContain("B1 capacity: A runs 12 pieces, B runs 30 pieces (entered 30 pieces).");
    expect(text).toContain("What changed (1) A B B1 · profile/capacity 12 30");
    for (const c of r.held_constant) expect(text).toContain(c.text);
    expect(text).toContain("One setting · focus B1 · Complete · 5 of 5 seeds (1, 2, 3, 4, 5) × 2 arms · Nominal inputs");
    const arch = JSON.parse(archetypeRaw) as ExperimentRecord;
    const a = page(<ResultView opened={opened(archetypeRaw)} units="metric" />);
    expect(a).toContain(`A robot archetype comparison changes ${arch.changes.length} fields at once.`);
    expect(a).toContain(`What changed (${arch.changes.length})`);
    for (const c of arch.changes) expect(a).toContain(c.path.replace("/robots/0/", ""));
    expect(a).toContain("Score margin: favors B");
  });
  it("labels each robot's inputs and the source of its values", () => {
    const text = page(<ResultView opened={opened(allianceRaw)} units="metric" />);
    // The record says which robots carry reliability or driver settings, not that the engine acts on them.
    expect(text).toContain("Uncertain: at least one robot carries reliability or driver settings.");
    expect(text).toContain("B2 Uncertain Partial calibration synthetic-b2 (synthetic data): 2 measured, 1 fitted, 1 estimated, 3 default Driver profile Experienced (uncalibrated) · Scorer bot · Bot policy");
    expect(text).toContain("B1 Nominal Default: uncalibrated builder values");
    // B2 is a defender in B, so A and B get a table each.
    expect(text).toContain("A Robot Inputs Values");
    expect(text).toContain("B2 Uncertain Partial calibration synthetic-b2 (synthetic data): 2 measured, 1 fitted, 1 estimated, 3 default Driver profile Experienced (uncalibrated) · Defender bot");
    expect(text).toContain("An alliance comparison changes 2 fields at once.");
  });
  it("prints the record's limitations verbatim", () => {
    const r = JSON.parse(allianceRaw) as ExperimentRecord;
    const text = page(<ResultView opened={opened(allianceRaw)} units="metric" />);
    for (const l of r.summary.limitations) expect(text).toContain(l.replace(/\s+/g, " "));
  });
  it("says the results are not real-world probabilities wherever rates or win counts appear", () => {
    const html = view(opened(variantRaw));
    // The headline (better/same/worse seed counts), the metric table (points per minute and the
    // same counts per metric) and the simulated match results each carry the note.
    expect(count(html, SIMULATED_NOTE)).toBe(3);
    expect(page(<ResultView opened={opened(variantRaw)} units="metric" />)).toContain(`Simulated match results over 5 seeds: A won 2, tied 1, lost 2; B won 5, tied 0, lost 0. ${SIMULATED_NOTE}`);
    expect(count(view(opened(capacityRaw)), SIMULATED_NOTE)).toBe(1);
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    expect(count(renderToStaticMarkup(<MetricTable summary={r.summary} labels={["A", "B"]} />), SIMULATED_NOTE)).toBe(1);
    const table = page(<MetricTable summary={r.summary} labels={["A", "B"]} />);
    // Units are named once: not after a label that already says them.
    expect(table).toContain("Time to first credit s");
    expect(table).toContain("Pickups pieces");
    expect(table).toContain("Direct points 114 174 +60 +48 to +72 5/0/0 Favors B");
    expect(table).not.toContain("Direct points points");
  });
  it("keeps every dot inside the drawing when many seeds share one difference", () => {
    // 30 seeds with the same difference (a stack of 30) plus one apart: synthetic differences
    // on a real record's metric description.
    const m = JSON.parse(noDifferenceRaw).summary.metrics.find((x: { key: string }) => x.key === "focus.direct_points");
    const diffs = Array.from({ length: 31 }, (_, i) => ({ seed: i + 1, a: 10, b: i === 30 ? 14 : 10, d: i === 30 ? 4 : 0 }));
    const html = renderToStaticMarkup(<DiffStrip diffs={diffs} metric={{ ...m, paired: { ...m.paired, n: 31, mean: 4 / 31, ci95: [-0.13, 0.39] } }} />);
    const [, , w, h] = /viewBox="([^"]+)"/.exec(html)![1].split(" ").map(Number);
    const dots = [...html.matchAll(/<circle class="dot" cx="([^"]+)" cy="([^"]+)" r="([^"]+)"/g)].map((d) => d.slice(1).map(Number));
    expect(dots).toHaveLength(31);
    for (const [cx, cy, r] of dots) {
      expect(cy - r).toBeGreaterThanOrEqual(0);
      expect(cy + r).toBeLessThanOrEqual(h);
      expect(cx - r).toBeGreaterThanOrEqual(0);
      expect(cx + r).toBeLessThanOrEqual(w);
    }
    // Dots stacked on one value never overlap: 30 distinct heights.
    expect(new Set(dots.filter(([cx]) => cx === dots[0][0]).map(([, cy]) => cy)).size).toBe(30);
    // Every axis label is inside the drawing.
    for (const [, y] of html.matchAll(/<text[^>]* y="([^"]+)"/g)) expect(Number(y)).toBeLessThanOrEqual(h);
  });
  it("shows the changed setting in the viewer's units", () => {
    // Top speed 3.4 to 3.0 m/s; 3.28084 ft per m gives 11.15 and 9.84 ft/s, printed with the
    // shared web formatting (web/parameters.ts num): 11.2 and 9.8.
    const text = page(<ResultView opened={opened(inconclusiveRaw)} units="imperial" />);
    expect(text).toContain("B1 top speed: A runs 11.2 ft/s, B runs 9.8 ft/s (entered 9.8 ft/s).");
  });
  it("draws the paired differences as labelled SVG with a table view", () => {
    const html = view(opened(variantRaw));
    expect(count(html, '<circle class="dot"')).toBe(5);
    expect(html).toContain('role="img"');
    expect(html).toContain("B − A per seed (points)");
    expect(page(<ResultView opened={opened(variantRaw)} units="metric" />)).toContain("Per-seed values of direct points");
  });
  it("a partial or cancelled record says so in its headline (a real record with its status changed for the test)", () => {
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    const cancelled = { ...opened(variantRaw), record: { ...r, status: "Cancelled" as const, summary: { ...r.summary, requested: 10 } } };
    const text = page(<ResultView opened={cancelled} units="metric" />);
    expect(text).toContain("Cancelled · Direct points: favors B");
    expect(text).toContain("Cancelled: the statistics cover 5 of 10 requested seeds.");
  });
});

describe("sweeps", () => {
  it("shows value, mean and interval, and the reversal note only when the core flagged it", () => {
    const cap = JSON.parse(capacityRaw) as SweepRecord;
    expect(cap.analysis.reversal).toBe(true);
    expect(cap.analysis.diminishing_returns).toBe(false);
    const text = page(<ResultView opened={opened(capacityRaw, "Capacity sweep")} units="metric" />);
    // The metric's unit heads the columns; the mean column's label already says points.
    expect(text).toContain("Capacity Mean focus robot direct points Range (points) vs reference (points) 95% interval (points) Verdict");
    expect(text).toContain("12 pieces reference 114 108 to 124");
    expect(text).toContain("8 pieces 96.4 88 to 102 −18 −26.2 to −9.76 Favors A");
    expect(text).toContain("40 pieces 192 132 to 216 +77.2 +24.4 to +130 Favors B");
    expect(text).toContain("Reversal The answer may depend on the value chosen");
    expect(text).toContain(cap.analysis.notes[0]);
    expect(text).not.toContain("Diminishing returns");
    expect(text).toContain("The value with the best mean is 40 pieces; that is not a significance claim");

    const shot = JSON.parse(shotRateRaw) as SweepRecord;
    expect(shot.analysis.reversal).toBe(false);
    const quiet = page(<ResultView opened={opened(shotRateRaw)} units="metric" />);
    expect(quiet).not.toContain("Reversal");
    expect(quiet).not.toContain("Diminishing returns");
    // The core's explanation of why it reports no trend is shown as a plain note.
    expect(quiet).toContain("so no diminishing-returns trend is reported");
    for (const l of shot.limitations) expect(quiet).toContain(l);
  });
  it("converts swept values to the viewer's units", () => {
    expect(page(<ResultView opened={opened(shotRateRaw)} units="imperial" />)).toContain("12.5 pieces/s reference");
  });
});

describe("legacy records", () => {
  it("open read-only, labelled legacy, with the per-lane note", () => {
    const o = JSON.parse(legacyRaw) as Opened;
    const text = page(<ResultView opened={o} units="metric" />);
    expect(text).toContain("Legacy record (version 1): one seed, one simulated match per setting, read-only.");
    expect(text).toContain("Version 1 interpreted shot rate per lane. This robot has 3 lanes: version 1 showed 4 and 2 pieces/s");
    expect(text).toContain("Direct points: inconclusive");
    expect(text).toContain("One seed has no spread and no interval");
    expect(text).toContain("B1 · profile/fire_ticks 25 50");
    expect(renderToStaticMarkup(<ResultView opened={o} units="metric" />)).not.toContain("<button");
  });
});

describe("saved list", () => {
  const row = (id: string, saved: string, x: Partial<Row> = {}): Row => ({
    id, name: "Run " + id, saved, format: "fieldlab-experiment", kind: "SingleVariable", legacy: false, question: "Question " + id, created: null,
    status: "Complete", seeds: 10, covered: 10, primary: "focus.direct_points", verdict: "Inconclusive", best: null, inputs: "Nominal", sha256: "x", bytes: 1, ...x,
  });
  it("renders newest first with kind, seeds, status, verdict and inputs", () => {
    const rows: ListEntry[] = newestFirst([
      row("a", "2026-12-15T10:00:00.000Z", { legacy: true, format: "comparison-v1", seeds: 1, covered: 1, inputs: null }),
      row("b", "2026-12-16T10:00:00.000Z", { kind: "Sensitivity", format: "fieldlab-sweep", verdict: null, best: 20, status: "Cancelled", covered: 3, seeds: 5, inputs: "Uncertain" }),
      { id: "c", damaged: true, saved: "2026-12-14T10:00:00.000Z", bytes: 4, error: "E_VERIFY checksum mismatch" },
    ]);
    const noop = () => {};
    const text = page(<SavedList rows={rows} busy={false} open={noop} rename={noop} remove={noop} exportOne={noop} importFile={noop} />);
    expect(text.indexOf("Run b")).toBeLessThan(text.indexOf("Run a"));
    expect(text.indexOf("Run a")).toBeLessThan(text.indexOf("Unreadable record"));
    expect(text).toContain("Sensitivity sweep · covers 3 of 5 seeds · Cancelled · best mean at 20 (stored engine value; open it for units) · Uncertain");
    expect(text).toContain("One setting · legacy · 1 seed · Complete · Inconclusive · saved 2026-12-15 10:00 UTC");
    expect(text).toContain("Checksum mismatch");
    expect(text).toContain("Importing always adds a new entry; nothing saved is replaced.");
  });
  it("a sweep whose best mean is shared names no best value (experiment-7)", () => {
    const rows: ListEntry[] = [row("t", "2026-12-16T10:00:00.000Z", { kind: "Sensitivity", format: "fieldlab-sweep", verdict: null, best: 2, best_shared: true })];
    const noop = () => {};
    const text = page(<SavedList rows={rows} busy={false} open={noop} rename={noop} remove={noop} exportOne={noop} importFile={noop} />);
    expect(text).toContain("Sensitivity sweep · 10 seeds · Complete · no single best mean · Nominal");
    expect(text).not.toContain("best mean at");
  });
});

describe("new experiment form", () => {
  const arena = JSON.parse(arenaRaw) as Season;
  const form = (f: Partial<Form>, plan: Plan | null = null, planError = "") =>
    renderToStaticMarkup(
      <NewExperiment form={{ ...emptyForm(0), ...f }} set={() => {}} robots={arena.robots} units="metric" saved={[]} plan={plan} planError={planError} running={false} run={() => {}} season={arena} />,
    );
  it("explains every kind and the seed presets, and blocks a run without a question", () => {
    const html = form({ value: "3" });
    const text = html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/\s+/g, " ");
    for (const k of Object.values(kindHelp)) expect(text).toContain(k);
    expect(text).toContain("5 seeds is a quick look. A direction from 5 or 10 seeds is provisional; 30 seeds gives a steadier interval.");
    expect(text).toContain("State the question this experiment answers.");
    expect(html).toMatch(/<button class="primary" disabled="">Run in the background/);
  });
  it("previews what A and B run before the engine's plan arrives", () => {
    const text = page(<NewExperiment form={{ ...emptyForm(0), question: "Q", parameter: "shot_rate", value: "6" }} set={() => {}} robots={arena.robots} units="metric" saved={[]} plan={null} planError="" running={false} run={() => {}} season={arena} />);
    expect(text).toContain("A runs 12.5 pieces/s (24 ticks per cycle across 3 lanes).");
    expect(text).toContain("B will run 6 pieces/s (50 ticks per cycle across 3 lanes).");
    expect(text).toContain("Checking the setup with the engine…");
  });
  it("shows the engine's diff and held-constant list, then allows the run", () => {
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    const plan: Plan = { kind: "SingleVariable", name: r.spec.name, question: r.spec.question, slot: 0, seeds: r.spec.seeds, trials: 10, labels: ["A", "B"], parameter: r.spec.parameter, changes: r.changes, held_constant: r.held_constant, primary: "focus.direct_points" };
    const html = form({ question: "Q", parameter: "capacity", value: "30", seeds: 5 }, plan);
    const text = html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ");
    expect(text).toContain("The engine will run 5 seeds × 2 arms = 10 simulated matches.");
    expect(text).toContain("B1 · profile/capacity 12 30");
    expect(html).not.toMatch(/<button class="primary" disabled="">Run in the background/);
    // An engine refusal blocks the run and is shown.
    const refused = form({ question: "Q", parameter: "capacity", value: "30" }, null, "The project changed after this experiment was set up.");
    expect(refused).toContain("The project changed after this experiment was set up.");
    expect(refused).toMatch(/<button class="primary" disabled="">Run in the background/);
  });
  it("names the alliance slots and their roles", () => {
    const text = page(<NewExperiment form={{ ...emptyForm(0), kind: "Alliance", question: "Q" }} set={() => {}} robots={arena.robots} units="metric" saved={[]} plan={null} planError="" running={false} run={() => {}} season={arena} />);
    expect(text).toContain("Robot Build in B Bot role in B");
    expect(text).toContain("Change at least one robot's build or role for B.");
  });
});

describe("running jobs", () => {
  it("shows progress, cancel and a partial summary labelled as partial", () => {
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    const status: JobStatus = {
      job: "job-1", state: "running", kind: "SingleVariable", name: "Capacity", completed: 4, total: 10, threads: 3, elapsed_s: 2.5, cancel_requested: false,
      failures: [], partial: { ...r.summary, requested: 5, pairs: 2 }, record: null, record_status: null, message: null,
    };
    const html = renderToStaticMarkup(<JobPanel status={status} cancel={() => {}} />);
    const text = page(<JobPanel status={status} cancel={() => {}} />);
    expect(text).toContain("Running: Capacity");
    expect(text).toContain("4 of 10 trials · 3 workers · 2.5 s");
    expect(text).toContain("Cancel");
    expect(text).toContain("So far · Direct points:");
    expect(text).toContain("Still running: 2 of 5 seeds have finished in both arms. These numbers will change.");
    // The partial headline and the partial metric table.
    expect(count(html, SIMULATED_NOTE)).toBe(2);
    const done = page(<JobPanel status={{ ...status, state: "cancelled", partial: null, message: "Cancelled before any seed finished; nothing was saved." }} cancel={() => {}} />);
    expect(done).toContain("Cancelled: Capacity");
    expect(done).not.toContain("Cancel ");
    expect(done).toContain("nothing was saved");
  });
});
