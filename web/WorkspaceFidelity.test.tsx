// Rendering of the fidelity parameters, failure counts, arm labels and polling trouble in the
// workspace. Robots come from the SYNTHETIC Arena season; records are the synthetic CLI fixtures
// in web/fixtures. Where a test needs failures in a record, it says so and adds them to a copy:
// the fixtures were recorded with every robot nominal.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import arenaRaw from "../seasons/arena.json?raw";
import variantRaw from "./fixtures/single-favors-variant.json?raw";
import inconclusiveRaw from "./fixtures/single-inconclusive.json?raw";
import capacityRaw from "./fixtures/sweep-capacity.json?raw";
import { JobPanel, NewExperiment, ResultView } from "./ExperimentWorkspace";
import { emptyForm, parameterOptions, type ExperimentRecord, type Form, type JobStatus, type Opened, type SweepRecord } from "./experiments";
import type { Season } from "./types";

const page = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");
const arena = JSON.parse(arenaRaw) as Season;
const form = (f: Partial<Form>, robots = arena.robots) =>
  page(<NewExperiment form={{ ...emptyForm(0), question: "Q", ...f }} set={() => {}} robots={robots} units="metric" saved={[]} plan={null} planError="" running={false} run={() => {}} season={arena} />);
const open = (record: unknown): Opened => {
  const r = record as ExperimentRecord;
  return { id: "20261216-000000-000-00000000", name: "Fixture", format: r.format, kind: (r.spec as { kind?: string }).kind === undefined ? "Sensitivity" : r.spec.kind, legacy: false, verified: true, record: r } as Opened;
};

describe("the parameter picker", () => {
  it("groups every setting and switches off the ones the robot cannot use, with the reason", () => {
    const groups = parameterOptions(arena.robots[0], "imperial");
    expect(groups.map((g) => g.group)).toEqual(["Robot", "Drivetrain response", "Mechanism reliability", "Bot and driver"]);
    const all = groups.flatMap((g) => g.options);
    const by = (id: string) => all.find((o) => o.id === id)!;
    expect(by("intake_success")).toEqual({ id: "intake_success", label: "Intake success (%)", disabled: false });
    expect(by("launch_speed")).toEqual({ id: "launch_speed", label: "Launch speed (ft/s)", disabled: false });
    expect(by("max_force").disabled).toBe(true);
    expect(by("max_force").label).toBe("Peak drive force (N) · B1 uses the simple acceleration cap and has no force-limited drivetrain; switch its response model in Robots first");
    expect(by("place_success").label).toBe("Placement success (%) · B1 has no placement arm");
    expect(by("risk")).toEqual({ id: "risk", label: "Driver risk", disabled: false });
    // B3 places and climbs, and has no shooter.
    const b3 = parameterOptions(arena.robots[2], "metric").flatMap((g) => g.options);
    expect(b3.find((o) => o.id === "place_success")!.disabled).toBe(false);
    expect(b3.find((o) => o.id === "jam_chance")!.label).toBe("Feed jam chance (%) · B3 has no shooter");
  });
});

describe("one setting with a fidelity parameter", () => {
  it("previews what A runs, including an absent field, and what B will run", () => {
    const text = form({ parameter: "intake_success", value: "80" });
    expect(text).toContain("A runs 100 %. Allowed 0 to 100 %. B will run 80 %.");
    expect(text).toContain("Not set on this robot, which the engine runs as this value.");
    const risk = form({ parameter: "risk", value: "" });
    expect(risk).toContain("A runs 0.50.");
    expect(risk).toContain("Not set on this robot: the engine then uses its legacy trigger thresholds, which are exactly those of risk 0.5.");
    expect(risk).not.toContain("NaN");
  });
  it("names both fields a first jam chance writes", () => {
    const text = form({ parameter: "jam_chance", value: "5" });
    expect(text).toContain('It changes 2 engine settings together: reliability.jam_chance absent → 0.05, reliability.jam_ticks absent → {"Fixed":{"value":100}}.');
  });
  it("warns when a driver field would also switch the profiled behaviour on", () => {
    const text = form({ parameter: "execution", value: "80" });
    expect(text).toContain("B1 has no driver profile yet, so B also switches on the profiled bot behaviour");
    const profiled = arena.robots.map((r, i) => (i === 0 ? { ...r, driver: { execution: 0.9 } } : r));
    expect(form({ parameter: "execution", value: "80" }, profiled)).not.toContain("no driver profile yet");
  });
  it("refuses an unavailable parameter with its reason", () => {
    const text = form({ parameter: "climb_success", value: "80" });
    expect(text).toContain("B1 has no climber. Choose another setting.");
  });
});

describe("results", () => {
  it("shows arm labels in the viewer's units without changing the record", () => {
    const r = JSON.parse(inconclusiveRaw) as ExperimentRecord;
    const imperial = page(<ResultView opened={open(r)} units="imperial" />);
    expect(imperial).toContain("A: 11.2 ft/s");
    expect(imperial).toContain("B: 9.8 ft/s");
    expect(imperial).not.toContain("A: 3.4 m/s");
    expect(r.spec.baseline.label).toBe("A: 3.4 m/s");
  });
  it("says when no robot failed anything, and lists per-robot failure counts when some did", () => {
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    expect(page(<ResultView opened={open(r)} units="metric" />)).toContain("Mechanism failures: none in any trial");
    // Test-only edit of a copy: B1 misses 3 pickups and jams once in every variant trial.
    const failing = structuredClone(r);
    for (const t of failing.trials)
      if (t.arm === "Variant") {
        t.metrics!.robots[0].failures.intake_miss = 3;
        t.metrics!.robots[0].failures.feed_jam = 1;
      }
    const html = renderToStaticMarkup(<ResultView opened={open(failing)} units="metric" />);
    const text = page(<ResultView opened={open(failing)} units="metric" />);
    expect(html).toContain('data-testid="failures"');
    expect(text).toContain("Mechanism failures per match Robot Intake misses Feed jams Failed placements Climb slips A B A B A B A B");
    expect(text).toContain("B1 0 3 0 1 0 0 0 0");
    expect(text).toContain("Mean events per simulated match over the seeds each arm finished");
  });
  it("lists the focus robot's failures per swept value when any trial had one", () => {
    const r = JSON.parse(capacityRaw) as SweepRecord;
    expect(renderToStaticMarkup(<ResultView opened={open(r)} units="metric" />)).not.toContain("sweep-failures");
    // Test-only edit of a copy: B1 misses 2 pickups in every trial of the second value.
    const failing = structuredClone(r);
    for (const t of failing.points[1].trials) t.metrics!.robots[0].failures.intake_miss = 2;
    const text = page(<ResultView opened={open(failing)} units="metric" />);
    expect(text).toContain("Mechanism failures of B1 per match Value Intake misses Feed jams Failed placements Climb slips 12 pieces 0 0 0 0 8 pieces 2 0 0 0");
  });
});

describe("a running job", () => {
  const r = JSON.parse(inconclusiveRaw) as ExperimentRecord;
  const status: JobStatus = {
    job: "job-1", state: "running", kind: "SingleVariable", name: "Speed", completed: 4, total: 10, threads: 3, elapsed_s: 2.5, cancel_requested: false,
    failures: [], partial: { ...r.summary, requested: 5, pairs: 2 }, record: null, record_status: null, message: null,
    plan: { kind: "SingleVariable", name: "Speed", question: "Q", slot: 0, seeds: [1, 2, 3, 4, 5], trials: 10, labels: ["A: 3.4 m/s", "B: 3 m/s"], parameter: r.spec.parameter, changes: r.changes, held_constant: r.held_constant, primary: "focus.direct_points" },
  };
  it("labels the partial table in the viewer's units", () => {
    const text = page(<JobPanel status={status} cancel={() => {}} units="imperial" />);
    expect(text).toContain("A: 11.2 ft/s");
  });
  it("shows a visible error when status checks keep failing", () => {
    const html = renderToStaticMarkup(<JobPanel status={status} cancel={() => {}} trouble="Lost contact with the running experiment: 3 status checks failed in a row (Busy)." />);
    expect(html).toContain('role="alert"');
    expect(html).toContain("Lost contact with the running experiment");
    expect(renderToStaticMarkup(<JobPanel status={status} cancel={() => {}} />)).not.toContain('role="alert"');
  });
});
