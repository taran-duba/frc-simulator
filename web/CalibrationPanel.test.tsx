import { describe as group, expect, test } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
// Fixtures written by the real CLI (web/fixtures/calibration/generate.sh). SYNTHETIC: every
// profile and dataset behind them is generated test data applied to the synthetic range
// season; nothing here was measured on a robot or says anything about accuracy.
import importExample from "./fixtures/calibration/import-example.json";
import applyExample from "./fixtures/calibration/apply-example.json";
import applyFitted from "./fixtures/calibration/apply-fitted.json";
import applyNothing from "./fixtures/calibration/apply-nothing.json";
import holdout from "./fixtures/calibration/validate-holdout.json";
import fitCheck from "./fixtures/calibration/validate-calibration.json";
import failing from "./fixtures/calibration/validate-holdout-failing.json";
import modified from "./fixtures/calibration/validate-modified.json";
import { ApplyControls, CalibrationPanel, ImportSummary, PreviewTable, ValidationView, accept, applyBlocked } from "./CalibrationPanel";
import { DriverPanel, Provenance, ReliabilityGroup } from "./FidelityControls";
import { Builder } from "./Builder";
import { TEMPLATE_HELP, comparison, describeKind, errorText, importWarnings, modifiedSince, originFor, previewRows, verdictLine, verdictText, type ApplyResult, type Imported, type ValidationReport } from "./calibration";
import { calibrationText, readDraft, setBot, setField, withPreset } from "./fidelity";
import type { CalibrationRef, Robot, Season } from "./types";

const text = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&amp;/g, "&")
    .replace(/&quot;/g, '"')
    .replace(/\s+/g, " ");
const imported = importExample as unknown as Imported;
const example = applyExample as unknown as ApplyResult;
const fitted = applyFitted as unknown as ApplyResult;
const nothing = applyNothing as unknown as ApplyResult;
const report = (x: unknown) => x as ValidationReport;
const none = () => {};

group("fixtures are the CLI's own output", () => {
  test("they are labeled synthetic and come from the synthetic profiles", () => {
    expect(imported.report.synthetic).toBe(true);
    expect(example.report.synthetic && fitted.report.synthetic).toBe(true);
    for (const r of [holdout, fitCheck, failing, modified]) expect(report(r).synthetic).toBe(true);
    expect(example.project.season.robots[0].calibration?.id).toBe("example-synthetic");
    expect(example.saved).toBe(false);
  });
});

group("imported profile summary", () => {
  const page = text(<ImportSummary imported={imported} />);
  test("identity, sources with kind, date and synthetic flag, counts by provenance", () => {
    expect(page).toContain("SYNTHETIC example profile · example-synthetic");
    expect(page).toContain("Robot SYNTHETIC example, not a real robot");
    expect(page).toContain("Created 2026-12-16");
    expect(page).toContain("Quantities 14: 1 measured, 8 fitted, 4 estimated, 1 default");
    expect(page).toContain("scale-1 measurement not stated – none synthetic");
    expect(page).toContain("log-1 telemetry not stated 1025 recorded synthetic");
    expect(page).toContain("events-1 event log not stated 258 recorded synthetic");
  });
  test("warnings and unit conversions come from the report", () => {
    expect(page).toContain("SYNTHETIC: at least one source of this profile is generated test data");
    expect(page).toContain("mass 121.25 lb = 54.9981 kg");
    expect(page).toContain("intake.success 85 % = 0.85 1");
    expect(page).toContain(imported.report.summary);
  });
  test("an all-Default or empty profile is warned about, each with its own words", () => {
    const counts = (quantities: number, defaults: number) =>
      importWarnings({ ...imported, report: { ...imported.report, quantities, measured: 0, fitted: 0, estimated: 0, defaults } });
    expect(counts(3, 3)).toContain("Every quantity is Default: nothing in this profile was measured, fitted or estimated.");
    expect(counts(0, 0)).toContain("This profile has no quantities: applying it changes nothing.");
    expect(counts(0, 0).join(" ")).not.toContain("Every quantity is Default");
    expect(importWarnings(imported).join(" ")).not.toMatch(/Every quantity is Default|no quantities/);
  });
  test("a file-based source without a hash is warned about", () => {
    const p = JSON.parse(JSON.stringify(imported)) as Imported;
    delete p.profile.sources[1].file_sha256;
    expect(text(<ImportSummary imported={p} />)).toContain("No file hash for log-1");
  });
});

group("apply preview table", () => {
  test("every applied quantity: entered, SI, engine field, effective after rounding, provenance, source, uncertainty", () => {
    const page = text(<PreviewTable result={example} />);
    expect(page).toContain("Quantity Entered SI Engine field Effective Provenance Source Uncertainty");
    expect(page).toContain("mass 121.25 lb 54.9981 kg profile.mass 54.9981 kg rounded Measured scale-1 recorded only: this engine field holds a single value");
    expect(page).toContain("response_delay 63 ms 0.063 s drivetrain.response_ticks 6 ticks (0.06 s) rounded Fitted log-1 none stated");
    expect(page).toContain("shooter.rate 5 pieces/s 5 pieces/s profile.fire_ticks 20 ticks (5 pieces/s)");
    expect(page).toContain("shooter.jam_time 0.5 s 0.5 s reliability.jam_ticks nominal 0.55 s · any time from 0.30 s to 0.80 s, equally likely (0.55 s) rounded Estimated");
    expect(page).toContain("range used as a uniform per-attempt draw between low and high");
    // The note under the row: the engine's mean is the midpoint of the range.
    expect(page).toContain("its mean time is the range midpoint 0.55 s, not the stated value 0.5 s");
    expect(page).toContain("Every quantity in the profile applies.");
    expect(page).toContain("After applying: Partial · 1 measured, 8 fitted, 4 estimated, 1 default · synthetic");
    expect(page).toContain("Engine label: Partial · profile example-synthetic · synthetic data");
    expect(page).toContain("no longer read");
    expect(previewRows(example.report)).toHaveLength(example.report.applied.length);
  });
  test("skipped quantities with their reasons, derived fields and the curve", () => {
    const page = text(<PreviewTable result={fitted} />);
    expect(page).toContain("Not applied (5)");
    for (const s of fitted.report.skipped) expect(page).toContain(`${s.quantity} : ${s.reason}`);
    expect(page).toContain("drivetrain.max_force = 327: required by the force-limited model");
    expect(page).toContain("drivetrain.reference_mass = 55: the profile's mass");
    expect(page).toContain("accel_curve 8 points (m/s, m/s^2) 8 points (m/s, m/s^2) drivetrain.accel_curve 8 points");
    expect(page).not.toContain("Every quantity in the profile applies.");
  });
});

group("applying a preview", () => {
  const controls = (result: ApplyResult, o: { pending?: boolean; locked?: boolean; busy?: boolean } = {}) =>
    renderToStaticMarkup(<ApplyControls result={result} robot="B1" pending={!!o.pending} locked={!!o.locked} busy={!!o.busy} load={none} discard={none} />);
  const applyButton = (html: string) => /<button class="primary"([^>]*)>Apply profile to B1/.exec(html)![1];
  test("only on confirmation, and then the previewed project goes to `apply` unchanged", () => {
    const loaded: unknown[] = [];
    const asked: string[] = [];
    expect(accept(example, "B1", (q) => (asked.push(q), false), (p) => loaded.push(p))).toBe(false);
    expect(loaded).toEqual([]);
    expect(accept(example, "B1", (q) => (asked.push(q), true), (p) => loaded.push(p))).toBe(true);
    expect(loaded).toEqual([example.project]);
    expect(asked[1]).toBe(`Apply example-synthetic to B1? It writes ${example.report.applied.length} quantities as previewed and the match restarts.`);
  });
  test("blocked with the reason when nothing applies, with unapplied edits, or while the match runs", () => {
    expect(applyBlocked(example, { pending: false, locked: false })).toBeNull();
    expect(applyButton(controls(example))).not.toContain("disabled");
    // The real engine's answer for a profile whose quantities all need an arm B1 lacks.
    expect(nothing.report.calibration).toBeNull();
    expect(nothing.report.applied).toEqual([]);
    expect(nothing.report.skipped).toHaveLength(4);
    expect(nothing.label).toBe("Uncalibrated · builder values");
    expect(applyBlocked(nothing, { pending: false, locked: false })).toBe("Nothing in this profile applies to this robot.");
    expect(text(<PreviewTable result={nothing} />)).toContain("After applying: Nothing applies: the robot would stay as it is");
    expect(applyBlocked(example, { pending: true, locked: false })).toMatch(/^Apply or discard the builder edits first/);
    expect(applyBlocked(example, { pending: false, locked: true })).toBe("Pause the match first.");
    for (const html of [controls(nothing), controls(example, { pending: true }), controls(example, { locked: true }), controls(example, { busy: true })])
      expect(applyButton(html)).toContain("disabled");
    expect(controls(example, { busy: true })).not.toContain("apply-blocked");
    expect(controls(example, { pending: true })).toContain("apply-blocked");
  });
});

group("calibration status labels", () => {
  const ref = example.report.calibration as CalibrationRef;
  const band = (c: CalibrationRef | undefined, m?: boolean) => text(<Provenance robot={{}} calibration={c} modified={m} />);
  test("the stored status with counts and the synthetic flag, never upgraded", () => {
    expect(band(ref)).toBe(" NOMINAL PARTIAL · 1 MEASURED, 8 FITTED, 4 ESTIMATED, 1 DEFAULT · SYNTHETIC ");
    expect(band(ref)).not.toMatch(/\bCALIBRATED\b/);
    expect(band({ ...ref, status: "Calibrated", synthetic: undefined })).toContain("CALIBRATED · 1 MEASURED");
    expect(band(undefined, true)).toBe(" NOMINAL UNCALIBRATED · BUILDER VALUES ");
  });
  test("'modified since calibration' comes from the engine's label", () => {
    // The engine label of a calibrated robot whose mass was edited after applying.
    const label = report(modified).calibration;
    expect(label).toBe("Partial · profile example-synthetic · synthetic data · modified since calibration");
    expect(modifiedSince(label)).toBe(true);
    expect(modifiedSince(example.label)).toBe(false);
    expect(modifiedSince(null)).toBe(false);
    expect(band(ref, modifiedSince(label))).toBe(" NOMINAL PARTIAL · 1 MEASURED, 8 FITTED, 4 ESTIMATED, 1 DEFAULT · SYNTHETIC · MODIFIED SINCE CALIBRATION ");
  });
});

group("model validation report", () => {
  test("a holdout validation says validated only because the report does", () => {
    const r = report(holdout);
    expect(r.validated && r.holdout).toBe(true);
    const page = text(<ValidationView report={r} />);
    expect(page).toContain("Holdout validation SYNTHETIC DATA");
    expect(page).toContain(r.conclusion);
    expect(page).toContain("Verdict: validated against holdout data on the simulated metrics");
    expect(page).toContain("Independent data yes: " + r.independence);
    expect(page).toContain("accel-to-2 time from rest to 2 m/s 0.4814 s 0.485841 s +0.92% 10% (acceleration time 10%) within target");
    expect(page).toContain("stop-from-top stopping distance from");
    expect(page).toContain("Scenario: SYNTHETIC empty 50 m × 20 m arena");
  });
  test("a calibration-fit check is never called a holdout validation", () => {
    const r = report(fitCheck);
    expect(r.holdout).toBe(false);
    const page = text(<ValidationView report={r} />);
    expect(comparison(r)).toBe("Calibration-fit check");
    expect(page).toContain("Calibration-fit check against dataset synthetic-calibration, not a holdout validation");
    expect(page).toContain("Verdict: not a holdout validation");
    expect(page).toContain("Independent data no: the dataset's role is calibration");
    expect(page).not.toContain("Verdict: validated");
    expect(page).not.toMatch(/Validated against holdout|Holdout validation/);
  });
  test("an independent comparison with failures is NOT validated; not simulated is never passed", () => {
    const r = report(failing);
    expect(r.holdout && !r.validated).toBe(true);
    const page = text(<ValidationView report={r} />);
    expect(page).toContain("Holdout comparison");
    expect(page).toContain("NOT validated (3 metric(s) outside the outer limit)");
    expect(page).toContain("Verdict: NOT validated");
    expect(page).not.toContain("Verdict: validated");
    expect(page).toContain("Metrics 3 within target, 0 within limit only, 3 outside, 1 not simulated");
    const stop = r.metrics.find((m) => m.verdict === "NotSimulated")!;
    expect(page).toContain(`${stop.id} ${describeKind(stop.kind)} 1.3794 m not simulated none target 10%, limit 15% (stopping distance 10-15%) not simulated`);
    expect(page).toContain(stop.detail);
    expect(page).toContain("outside limit");
    expect(page).not.toMatch(/pass/i);
  });
  test("without a profile the robot is validated as it is and the result is a fit check", () => {
    const r = report(modified);
    const page = text(<ValidationView report={r} />);
    expect(page).toContain("Profile none: the robot as applied");
    expect(page).toContain("no calibration profile was given");
    expect(verdictLine(r)).toBe("Verdict: not a holdout validation");
  });
  test("verdict words", () => {
    expect(verdictText("WithinTarget")).toBe("within target");
    expect(verdictText("WithinLimit")).toBe("within limit, outside target");
    expect(verdictText("Outside")).toBe("outside limit");
    expect(verdictText("NotSimulated")).toBe("not simulated");
    const rate = { ...report(holdout).metrics[0], unit: "1", measured: 0.85, simulated: 0.8, error: -0.05, relative: null, tolerance: { target: 0.1, limit: 0.1, absolute: true, basis: "success rate 10 points" } };
    expect(errorText(rate)).toBe("−5 points");
  });
});

group("the panel", () => {
  const robot = example.project.season.robots[0] as Robot;
  const panel = (r: Robot, label: string | null = null) =>
    text(<CalibrationPanel season="range" robot={r} slot={0} label={label} pending={false} locked={false} command={() => Promise.reject(new Error("not in a test"))} load={none} />);
  test("offers only the existing ops, with the template explained", () => {
    const page = panel(robot);
    expect(page).toContain("Import profile…");
    expect(page).toContain("Export B1 as a profile…");
    expect(page).toContain("Save empty template…");
    expect(page).toContain(TEMPLATE_HELP);
    expect(page).toContain("Choose dataset and validate…");
    // Nothing to apply until a profile is imported and previewed.
    expect(page).not.toContain("Apply profile");
    expect(page).toContain("not how accurate the simulation is");
  });
  test("its summary shows the stored status, and 'modified' only from the engine label", () => {
    expect(panel(robot)).toContain("Calibration and model validation " + calibrationText(robot.calibration));
    expect(panel(robot, report(modified).calibration)).toContain("synthetic · modified since calibration");
    const { calibration: _, ...bare } = robot;
    // A label never adds "modified" to a robot that has no calibration.
    expect(panel(bare as Robot, report(modified).calibration)).toContain("Calibration and model validation Uncalibrated · builder values A calibration");
  });
  test("a failed edit check is said, never shown as an unedited robot", () => {
    const page = text(<CalibrationPanel season="range" robot={robot} slot={0} label={null} labelError="Error: engine busy" pending={false} locked={false} command={() => Promise.reject(new Error("not in a test"))} load={none} />);
    expect(page).toContain(calibrationText(robot.calibration) + " · edits since calibration not checked");
    expect(page).toContain("Could not ask the engine whether B1 was edited after its profile was applied: Error: engine busy");
    // With the label known the error line is not used, and a robot without calibration has nothing to check.
    expect(panel(robot, example.label)).not.toContain("not checked");
    const { calibration: _, ...bare } = robot;
    const uncal = text(<CalibrationPanel season="range" robot={bare as Robot} slot={0} label={null} labelError="Error: x" pending={false} locked={false} command={() => Promise.reject(new Error("x"))} load={none} />);
    expect(uncal).not.toContain("not checked");
    expect(uncal).not.toContain("Could not ask");
  });
  test("export keeps provenance only with the profile the robot was calibrated with", () => {
    expect(originFor(robot.calibration, imported)?.id).toBe("example-synthetic");
    expect(originFor(robot.calibration, { ...imported, report: { ...imported.report, hash: "0".repeat(64) } })).toBeUndefined();
    expect(originFor(undefined, imported)).toBeUndefined();
  });
});

group("the builder", () => {
  const season = example.project.season as Season;
  const builder = (command?: () => Promise<never>) =>
    renderToStaticMarkup(
      <Builder season={season} slot={0} select={none} locked={false} units="metric" setUnits={none} apply={none} dirty={none} command={command} load={command && none} />,
    );
  test("mounts the panel under the band only with the desktop command channel, and keeps the tabs", () => {
    const desktop = builder(() => Promise.reject(new Error("not in a test")));
    expect(desktop).toContain('data-testid="calibration-panel"');
    expect(desktop.match(/role="tab"/g)?.length).toBe(builder().match(/role="tab"/g)?.length);
    expect(builder()).not.toContain('data-testid="calibration-panel"');
    // The band shows the stored, synthetic status of the calibrated fixture robot.
    expect(text(<Builder season={season} slot={0} select={none} locked={false} units="metric" setUnits={none} apply={none} dirty={none} />)).toContain(
      "PARTIAL · 1 MEASURED, 8 FITTED, 4 ESTIMATED, 1 DEFAULT · SYNTHETIC",
    );
  });
});

group("builder copy describes what the engine does now", () => {
  const robot = example.project.season.robots[0] as Robot;
  test("reliability rows name the logged failure and the group says whom it applies to", () => {
    let d = readDraft(robot);
    d = setField(d, "reliability", "intake_success", 0.9);
    const page = text(<ReliabilityGroup area="intake" placing draft={d} base={readDraft(robot)} units="metric" set={none} />);
    expect(page).toContain('a miss leaves the piece loose with a small push away from the intake and logs "Intake miss"');
    expect(page).toContain("The engine applies these whoever drives the robot");
    expect(page).toContain("A value set here is an assumption unless it came from a calibration profile with measured data.");
    expect(page).not.toMatch(/not (yet )?simulated|later stage/);
  });
  test("the driver profile says when the engine uses it", () => {
    const d = withPreset(setBot(readDraft(robot), true), "experienced");
    const page = text(<DriverPanel id="B1" draft={d} base={d} speed={4} units="metric" set={none} />);
    expect(page).toContain("The engine uses this profile only while the bot drives B1: never while a person drives it or in a Coast phase, and in auto only when B1 has no route.");
    expect(text(<DriverPanel id="B1" draft={readDraft(robot)} base={readDraft(robot)} speed={4} units="metric" set={none} />)).not.toContain("The engine uses this profile");
  });
});
