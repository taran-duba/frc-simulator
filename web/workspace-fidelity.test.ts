// Workspace logic for the fidelity parameters, polling, picking up a running job, exporting and
// arm labels. Robots come from the SYNTHETIC Arena season (seasons/arena.json); records are the
// CLI fixtures in web/fixtures (synthetic, see web/fixtures/README.md).
import { describe, expect, it, vi } from "vitest";
import arenaRaw from "../seasons/arena.json?raw";
import inconclusiveRaw from "./fixtures/single-inconclusive.json?raw";
import variantRaw from "./fixtures/single-favors-variant.json?raw";
import type { Robot, Season } from "./types";
import { fidelityParameter, launchSpeed, planFidelity, profileCaveat } from "./parameters";
import {
  POLL_MAX_MS,
  POLL_MS,
  POLL_WARN_AFTER,
  REPLACE_READY,
  anyFailures,
  armLabels,
  baselineOf,
  check,
  emptyForm,
  exportRecord,
  failureRows,
  firstPoll,
  forCore,
  groupOf,
  inputsLabel,
  movedFields,
  nextPoll,
  offered,
  parameterText,
  pickUp,
  setting,
  type ExperimentRecord,
  type Invoke,
  type JobStatus,
  type Poll,
} from "./experiments";

const arena = JSON.parse(arenaRaw) as Season;
const b1 = () => structuredClone(arena.robots[0]);
const ask = (f: Parameters<typeof check>[0], robots: Robot[] = arena.robots) => check(f, robots, "metric");

describe("the workspace offers every fidelity parameter", () => {
  it("lists reliability, driver, drivetrain, peak force and launch speed, grouped, once each", () => {
    const ids = offered().map((p) => p.id);
    for (const id of ["max_force", "brake_decel", "yaw_accel", "response_delay", "spinup", "intake_success", "intake_retry", "jam_chance", "shot_speed_sd", "shot_yaw_sd", "place_success", "climb_success", "recovery_time", "reaction_time", "speed_scale", "steering_noise", "aim_error", "execution", "reconsider_time", "congestion_awareness", "risk", "throttle_variation", "reaction_jitter", "launch_speed"])
      expect(ids, id).toContain(id);
    expect(new Set(ids).size).toBe(ids.length);
    // The builder's intake batch has no core parameter and is not offered.
    expect(ids).not.toContain("pickup_batch");
    expect(groupOf(setting("intake_success")!)).toBe("Mechanism reliability");
    expect(groupOf(setting("spinup")!)).toBe("Mechanism reliability");
    expect(groupOf(setting("risk")!)).toBe("Bot and driver");
    expect(groupOf(setting("brake_decel")!)).toBe("Drivetrain response");
    expect(groupOf(setting("launch_speed")!)).toBe("Robot");
    expect(groupOf(setting("speed")!)).toBe("Robot");
  });
  it("says why a parameter is unavailable on this robot", () => {
    const r = b1();
    expect(setting("max_force")!.available(r)).toEqual({ ok: false, reason: "B1 uses the simple acceleration cap and has no force-limited drivetrain; switch its response model in Robots first" });
    expect(setting("place_success")!.available(r)).toEqual({ ok: false, reason: "B1 has no placement arm" });
    expect(setting("intake_retry")!.available(r).ok).toBe(false);
    const form = ask({ ...emptyForm(0), question: "Q", parameter: "place_success", value: "80" });
    expect(form.errors).toEqual(["B1 has no placement arm."]);
    expect(form.request).toBeNull();
  });
  it("builds a one-setting request with the core id and the base value", () => {
    const made = ask({ ...emptyForm(0), question: "Does a missed pickup matter?", parameter: "intake_success", value: "80" });
    expect(made.errors).toEqual([]);
    expect(made.request).toMatchObject({ kind: "SingleVariable", parameter: "intake_success", value: 0.8, slot: 0, seeds: 10 });
    const launch = ask({ ...emptyForm(0), question: "Q", parameter: "launch_speed", value: "8" });
    expect(launch.request).toMatchObject({ parameter: "launch_speed", value: 8 });
    // Durations are rounded as the core rounds them: 0.235 s is 24 ticks, not 23.
    const timed = ask({ ...emptyForm(0), question: "Q", parameter: "reaction_jitter", value: "0.235" });
    expect(timed.request).toMatchObject({ parameter: "reaction_jitter", value: 0.235 });
    expect(fidelityParameter("reaction_jitter")!.write(b1(), 0.235).driver).toEqual({ reaction_jitter: 24 });
  });
  it("sweeps a fidelity parameter and refuses values the engine stores alike", () => {
    const made = ask({ ...emptyForm(0), kind: "Sensitivity", question: "Q", parameter: "intake_success", values: "100, 90, 80, 60", seeds: 10 });
    expect(made.errors).toEqual([]);
    expect(made.request).toMatchObject({ kind: "Sensitivity", parameter: "intake_success", values: [1, 0.9, 0.8, 0.6] });
    const alike = ask({ ...emptyForm(0), kind: "Sensitivity", question: "Q", parameter: "reaction_jitter", values: "0.1, 0.104", seeds: 10 });
    expect(alike.errors[0]).toMatch(/run as the same 0.10 s; drop one/);
    // A driver sweep on a robot without a profile says the reference runs without one.
    const driven = ask({ ...emptyForm(0), kind: "Sensitivity", question: "Q", parameter: "execution", values: "100, 80", seeds: 10 });
    expect(driven.notes).toContain("A value equal to what B1 runs now leaves it unchanged, without a driver profile, while every other value runs with one.");
  });
  it("gives the absent risk the engine's baseline of 0.5 instead of NaN, and says why", () => {
    const risk = setting("risk")!;
    const r = b1();
    expect(baselineOf(risk, r)).toBe(0.5);
    const now = risk.effective(r);
    expect(now.value).toBe(0.5);
    expect(now.notes[0]).toBe("not set on this robot: the engine then uses its legacy trigger thresholds, which are exactly those of risk 0.5");
    // 0.5 is what A already runs; another value is a change.
    expect(planFidelity(fidelityParameter("risk")!, r, 0.5, "metric")).toMatchObject({ ok: false });
    expect(planFidelity(fidelityParameter("risk")!, r, 0.7, "metric")).toMatchObject({ ok: true, value: 0.7 });
    // Every offered parameter reads a number on every robot that can use it.
    for (const robot of arena.robots) for (const p of offered()) if (p.available(robot).ok) expect(Number.isNaN(baselineOf(p, robot)), `${robot.id} ${p.id}`).toBe(false);
  });
  it("warns that a first driver field also switches the profiled behaviour on", () => {
    const r = b1();
    expect(profileCaveat(r)).toMatch(/^B1 has no driver profile yet, so B also switches on the profiled bot behaviour/);
    expect(profileCaveat({ ...r, driver: { label: "Scouted" } })).not.toBeNull();
    expect(profileCaveat({ ...r, driver: { execution: 0.9 } })).toBeNull();
    // Only the engine's behavioural fields count (src/sim/driver.rs `behavioural`), not unknown keys.
    expect(profileCaveat({ ...r, driver: { label: "Scouted", note: 1 } as unknown as Robot["driver"] })).not.toBeNull();
    expect(profileCaveat({ ...r, driver: { align_delay: 5 } as unknown as Robot["driver"] })).toBeNull();
    // Writing the absent value (risk 0.5) is refused as the core refuses it, and the reason says
    // that it would still switch the profiled behaviour on.
    const same = ask({ ...emptyForm(0), question: "Q", parameter: "risk", value: "0.5" });
    expect(same.request).toBeNull();
    expect(same.errors[0]).toMatch(/which is what A already runs\. Enter a value that changes it\. Writing it would only switch on the profiled bot behaviour/);
    // On a profiled bot the plain refusal stays.
    const profiled = { ...r, driver: { execution: 0.9 } };
    expect(ask({ ...emptyForm(0), question: "Q", parameter: "risk", value: "0.5" }, [profiled]).errors[0]).not.toMatch(/profiled bot behaviour/);
    expect(setting("intake_success")!.available(r).ok && "caveat" in setting("intake_success")! && fidelityParameter("intake_success")!.caveat(r)).toBeNull();
  });
  it("moves only the owned fields and names them by their place in the robot", () => {
    const r = b1();
    expect(movedFields(setting("jam_chance")!, r, 0.05)).toEqual([
      { field: "reliability.jam_chance", a: undefined, b: 0.05 },
      { field: "reliability.jam_ticks", a: undefined, b: { Fixed: { value: 100 } } },
    ]);
    // The workspace's lane count holds the volley interval, as the engine does.
    expect(movedFields(setting("lanes")!, r, 4)).toEqual([{ field: "lanes", a: 3, b: 4 }]);
    expect(movedFields(launchSpeed, r, 8)).toEqual([{ field: "profile.launch", a: 7.2, b: 8 }]);
  });
});

describe("labels and units", () => {
  it("formats a record's arm labels in the viewer's units from the structured parameter", () => {
    const speed = JSON.parse(inconclusiveRaw) as ExperimentRecord;
    expect([speed.spec.baseline.label, speed.spec.variant.label]).toEqual(["A: 3.4 m/s", "B: 3 m/s"]);
    expect(armLabels(speed.spec, "imperial")).toEqual(["A: 11.2 ft/s", "B: 9.8 ft/s"]);
    expect(armLabels(speed.spec, "metric")).toEqual(["A: 3.4 m/s", "B: 3 m/s"]);
    const capacity = JSON.parse(variantRaw) as ExperimentRecord;
    expect(armLabels(capacity.spec, "imperial")).toEqual(["A: 12 pieces", "B: 30 pieces"]);
    // The record is not changed.
    expect(speed.spec.baseline.label).toBe("A: 3.4 m/s");
    // Labels the core did not write from the parameter are kept.
    expect(armLabels({ ...speed.spec, baseline: { ...speed.spec.baseline, label: "Today" } }, "imperial")).toEqual(["Today", "B: 9.8 ft/s"]);
    expect(armLabels({ labels: ["A: current partners", "B: B2 defends"], parameter: null }, "imperial")).toEqual(["A: current partners", "B: B2 defends"]);
    // A running job's plan carries the same fields.
    expect(armLabels({ labels: ["A: 1 probability", "B: 0.8 probability"], parameter: { id: "intake_success", entered: 0.8, baseline_effective: 1, variant_effective: 0.8, unit: "probability" } }, "metric")).toEqual(["A: 100 %", "B: 80 %"]);
  });
  it("shows fidelity values in display units", () => {
    expect(parameterText("intake_success", 0.8, "probability", "metric")).toBe("80 %");
    expect(parameterText("aim_error", 0.05, "rad", "imperial")).toBe("2.9 deg");
    expect(parameterText("launch_speed", 8, "m/s", "imperial")).toBe("26.2 ft/s");
    expect(parameterText("risk", 0.5, "1", "metric")).toBe("0.50");
    expect(forCore("transfer_time")!.id).toBe("handoff");
  });
  it("states what Uncertain inputs mean now that the engine simulates them, and how far to trust them", () => {
    expect(inputsLabel.Uncertain).toContain("at least one robot carries reliability or driver settings");
    expect(inputsLabel.Uncertain).toContain("The engine simulates them as seeded mechanism failures, shot scatter and driver variation");
    expect(inputsLabel.Uncertain).toContain("uncalibrated values are illustrative, not measurements");
  });
});

describe("failure counts", () => {
  it("averages each robot's failures per match in each arm from the stored trial metrics", () => {
    const r = JSON.parse(variantRaw) as ExperimentRecord;
    expect(anyFailures(failureRows(r.trials))).toBe(false);
    // The fixture is nominal (no failures); give B1 some in the variant to check the arithmetic.
    const trials = structuredClone(r.trials);
    trials.forEach((t, i) => {
      if (t.arm === "Variant") t.metrics!.robots[0].failures.intake_miss = i;
    });
    const rows = failureRows(trials),
      b1row = rows.find((x) => x.id === "B1")!;
    const variantMisses = trials.filter((t) => t.arm === "Variant").map((_, k) => 2 * k + 1);
    expect(b1row.a).toEqual({ intake_miss: 0, feed_jam: 0, placement_failed: 0, climb_slip: 0 });
    expect(b1row.b!.intake_miss).toBeCloseTo(variantMisses.reduce((x, y) => x + y, 0) / variantMisses.length, 12);
    expect(anyFailures(rows)).toBe(true);
    expect(rows.map((x) => x.id)).toEqual(r.trials[0].metrics!.robots.map((x) => x.id));
  });
});

describe("following a running job", () => {
  it("backs off on transient errors, shows an error after repeated failures and recovers on success", () => {
    let p: Poll = firstPoll;
    const delays: number[] = [];
    for (let i = 0; i < 6; i++) {
      p = nextPoll(p, { ok: false, error: "Error: E_JOB lost" });
      delays.push(p.delay);
      expect(p.error === null, `after ${i + 1}`).toBe(i + 1 < POLL_WARN_AFTER);
    }
    expect(delays).toEqual([2 * POLL_MS, 4 * POLL_MS, 8 * POLL_MS, POLL_MAX_MS, POLL_MAX_MS, POLL_MAX_MS]);
    expect(p.error).toBe("Lost contact with the running experiment: 6 status checks failed in a row (Lost). The job keeps running in the desktop app; still checking every 5 s.");
    expect(nextPoll(p, { ok: true })).toEqual({ failures: 0, delay: POLL_MS, error: null });
  });
  it("picks up a job that is still running when the page opens, retrying transient errors", async () => {
    const running = { job: "job-3", state: "running" } as JobStatus;
    let calls = 0;
    const flaky: Invoke = async (op, data) => {
      expect([op, data]).toEqual(["experiment_status", null]);
      if (++calls < 3) throw "E_LOCK busy";
      return running;
    };
    const waited: number[] = [];
    expect(await pickUp(flaky, 3, async (ms) => void waited.push(ms))).toEqual({ job: running, error: null });
    expect(waited).toEqual([2 * POLL_MS, 4 * POLL_MS]);
    // A finished or absent job is not picked up.
    expect(await pickUp(async () => ({ ...running, state: "complete" }), 3, async () => {})).toEqual({ job: null, error: null });
    expect(await pickUp(async () => null, 3, async () => {})).toEqual({ job: null, error: null });
    // A desktop that never answers is reported, not hidden.
    const down = await pickUp(async () => Promise.reject("E_LOCK busy"), 3, async () => {});
    expect(down).toEqual({ job: null, error: "Could not check for a running experiment: Busy" });
  });
});

describe("export", () => {
  it("replaces an existing file with one save dialog when the desktop kept the destination", async () => {
    const sent: unknown[] = [];
    const desk: Invoke = vi.fn(async (_op, data) => {
      sent.push(data);
      if ((data as { replace?: boolean }).replace) return { path: "/home/t/exp.json" };
      throw `E_EXISTS /home/t/exp.json already exists and was not replaced. Choose another name, or confirm replacing it [${REPLACE_READY}]`;
    });
    const asked: string[] = [];
    expect(await exportRecord(desk, "id1", (q) => (asked.push(q), true))).toBe("Exported to /home/t/exp.json");
    expect(asked).toEqual(["/home/t/exp.json already exists and was kept. Replace it with this experiment?"]);
    expect(sent).toEqual([{ id: "id1" }, { id: "id1", replace: true }]);
    // Declining keeps the file and sends nothing more.
    sent.length = 0;
    expect(await exportRecord(desk, "id1", () => false)).toBe("Not exported: the existing file was kept.");
    expect(sent).toEqual([{ id: "id1" }]);
  });
});
