import { beforeEach, expect, it, vi } from "vitest";
import type { BenchFrames } from "./bench";
import { engine, intake, roof } from "./benchFixture";
import { Session } from "./benchSession";
import type { Command } from "./CadWorkspace";

const wait = (ms = 15) => new Promise((r) => setTimeout(r, ms));
let ops: Record<string, (d: any) => unknown>, log: [string, any][], s: Session;
const command = (async (op: string, data?: unknown) => {
  log.push([op, data]);
  return ops[op](data);
}) as Command;
beforeEach(async () => {
  log = [];
  let at = 0;
  ops = {
    bench_presets: () => engine.presets,
    bench_list: () => [],
    bench_check: () => null,
    bench_start: () => ((at = 0), { shape: engine.shape }),
    bench_frames: (): BenchFrames => (at < engine.frames.length ? { frames: [engine.frames[at++]], done: false } : { frames: [], done: true, trial: engine.trial }),
    bench_stop: () => null,
    bench_save: () => null,
    bench_delete: () => null,
    bench_report: () => null,
    bench_report_status: () => ({ done: 10, total: 10, report: engine.good }),
  };
  s = new Session({ check: 0, frames: 0, report: 0 });
  await s.open(command);
});
const calls = (op: string) => log.filter(([o]) => o === op);

it("reads the examples once and keeps the sketch between visits", async () => {
  s.begin(intake);
  s.edit((b) => ({ ...b, name: "mine" }));
  await s.open(command);
  expect(calls("bench_presets").length).toBe(1);
  expect(s.now!.name).toBe("mine");
  expect(s.dirty).toBe(true);
});
it("says why the examples could not be read, and tries again", async () => {
  s = new Session({ check: 0, frames: 0, report: 0 });
  ops.bench_presets = () => Promise.reject(new Error("no disk"));
  await s.open(command);
  expect(s.state.get().startError).toBe("No disk.");
  ops.bench_presets = () => engine.presets;
  await s.reload();
  expect(s.state.get()).toMatchObject({ startError: "", presets: engine.presets });
});
it("checks after an edit and drops the answer to an older one", async () => {
  s.begin(intake);
  await wait();
  let slow: (e: Error) => void = () => {};
  ops.bench_check = () => new Promise((_, no) => (slow = no));
  s.edit((b) => ({ ...b, width: 0.5 }));
  await wait();
  ops.bench_check = () => null;
  s.edit((b) => ({ ...b, width: 0.3 }));
  await wait();
  slow(new Error("E_BENCH too wide"));
  await wait();
  expect(s.state.get().problem).toBeNull();
  ops.bench_check = () => Promise.reject(new Error("E_BENCH too thin"));
  s.edit((b) => ({ ...b, width: 0.01 }));
  await wait();
  expect(s.state.get().problem).toBe("E_BENCH too thin");
});
it("collects a run's frames and its result", async () => {
  s.begin(roof);
  await s.run(7);
  expect(calls("bench_start")[0][1]).toMatchObject({ seed: 7 });
  expect(s.state.get().run).toMatchObject({ state: "done", trial: engine.trial });
  expect(s.state.get().run!.frames.length).toBe(3);
  s.tick(10);
  expect(s.clock.get()).toMatchObject({ at: 2, playing: false });
  s.play();
  expect(s.clock.get()).toMatchObject({ at: 0, playing: true });
});
it("stops the solver, keeps the frames that came, and clears them on an edit", async () => {
  ops.bench_frames = () => ({ frames: [engine.frames[0]], done: false });
  s.begin(roof);
  const running = s.run();
  await wait();
  await s.stop();
  await running;
  expect(calls("bench_stop").length).toBe(1);
  expect(s.state.get().run!.state).toBe("stopped");
  const n = s.state.get().run!.frames.length;
  await wait();
  expect(s.state.get().run!.frames.length).toBe(n);
  s.edit((b) => ({ ...b, width: 0.5 }));
  expect(s.state.get().run).toBeNull();
});
it("undoes a drag in one step", () => {
  s.begin(intake);
  for (const x of [1, 2, 3]) s.edit((b) => ({ ...b, seconds: x }), "drag");
  s.seal();
  s.undo();
  expect(s.now!.seconds).toBe(intake.seconds);
  s.redo();
  expect(s.now!.seconds).toBe(3);
});
it("saves under the trimmed name and is then clean", async () => {
  s.begin(intake);
  s.edit((b) => ({ ...b, name: " mine " }));
  ops.bench_list = () => [{ name: "mine", bench: intake }];
  expect(await s.save()).toBe(true);
  expect(calls("bench_save")[0][1]).toMatchObject({ name: "mine", replace: true, bench: { name: "mine" } });
  expect(s.dirty).toBe(false);
  expect(s.state.get().file).toBe("mine");
  ops.bench_save = () => Promise.reject(new Error("disk full"));
  s.edit((b) => ({ ...b, width: 0.4 }));
  expect(await s.save()).toBe(false);
  expect(s.state.get().error).toBe("Disk full.");
  expect(s.dirty).toBe(true);
});
it("keeps the last two designs tested, whatever they are called", async () => {
  s.begin(intake);
  s.state.set({ trials: 10 });
  await s.test();
  expect(calls("bench_report")[0][1].seeds).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  s.edit((b) => ({ ...b, name: "new name" }));
  await s.test();
  expect(s.state.get().tests.length).toBe(1);
  for (const width of [0.4, 0.5]) {
    s.edit((b) => ({ ...b, width }));
    await s.test();
  }
  expect(s.state.get().tests.map((t) => t.bench.width)).toEqual([0.4, 0.5]);
});
it("cancels a test and says so", async () => {
  let stopped = false;
  ops.bench_stop = () => ((stopped = true), null);
  ops.bench_report_status = () => (stopped ? { done: 3, total: 20, error: "E_BENCH_CANCELLED stopped" } : { done: 3, total: 20 });
  s.begin(intake);
  const done = s.test();
  await vi.waitFor(() => expect(s.state.get().job?.done).toBe(3));
  await s.cancel();
  await done;
  expect(s.state.get()).toMatchObject({ job: null, tests: [], error: "" });
  expect(s.state.get().jobNote).toContain("Stopped");
});

// D1: a test or sweep run after saving is a change that can be saved.
it("counts a test run after saving as an unsaved change, and saves it with what it ran on", async () => {
  const stamp = { sketch: "abc", piece: "ball", tries: 10 };
  s.begin(intake, { file: "Our intake", report: engine.good });
  expect(s.dirty).toBe(false);
  ops.bench_report_status = () => ({ done: 10, total: 10, report: engine.stall, stamp });
  await s.test();
  expect(s.dirty).toBe(true);
  await s.save();
  expect(calls("bench_save")[0][1]).toMatchObject({ report: engine.stall, stamp });
  expect(s.dirty).toBe(false);
  // Saved first, tested after: the same.
  s.begin(roof, { file: "Roof" });
  expect(s.dirty).toBe(false);
  await s.test();
  expect(s.dirty).toBe(true);
});
it("counts a sweep run after saving as an unsaved change", async () => {
  s.begin(intake, { file: "Our intake" });
  const swept = { sweep: { part: "front", knob: "Volts", values: [4, 8] }, trials: 10, points: [], noise: false, says: [] };
  ops.bench_sweep = () => null;
  ops.bench_sweep_status = () => ({ done: 20, total: 20, swept });
  await s.sweep(swept.sweep as never);
  expect(s.dirty).toBe(true);
  await s.save();
  expect(calls("bench_save")[0][1].sweeps).toEqual([swept]);
  expect(s.dirty).toBe(false);
});
// The engine ties a result to the robot the sketch came from, so the page says which that is.
it("sends where the sketch came from with a test and a sweep", async () => {
  const origin = { cad: "r1", name: "Robot", parts: [1], drawn: intake, notes: [] };
  s.begin(intake, { origin });
  await s.test();
  expect(calls("bench_report")[0][1].origin).toEqual(origin);
});
// D4: what was brought to a new revision is unsaved from the start, so leaving asks.
it("treats a mechanism brought to a new revision as unsaved until it is saved", async () => {
  s.begin(intake, { file: "Our intake", unsaved: true });
  expect(s.dirty).toBe(true);
  s.edit((b) => ({ ...b, width: 0.4 }));
  expect(s.dirty).toBe(true);
  await s.save();
  expect(s.dirty).toBe(false);
});

// From the check of 8de8930: back at the saved sketch after testing two other designs.
it("is not changed, and keeps the file's test, after undoing back to the saved sketch", async () => {
  s.begin(intake, { file: "Our intake", report: engine.good, stamp: { sketch: "on file", piece: "ball", tries: 10 } });
  ops.bench_report_status = () => ({ done: 10, total: 10, report: engine.stall });
  s.edit((b) => ({ ...b, width: 0.4 }));
  s.seal();
  await s.test();
  s.edit((b) => ({ ...b, width: 0.45 }));
  s.seal();
  await s.test();
  s.undo();
  s.undo();
  expect(s.now!.width).toBe(intake.width);
  expect(s.dirty).toBe(false);
  await s.save();
  expect(calls("bench_save")[0][1]).toMatchObject({ report: engine.good, stamp: { sketch: "on file" } });
});

// From the second check: sweeps of the file survive a sweep of an edited design, and a narrower
// sweep does not take the place of one that tried more.
it("keeps the file's sweeps after sweeping an edited design and undoing", async () => {
  const on = (values: number[]) => ({ sweep: { part: "front", knob: "Volts", values }, trials: 10, points: values.map((value) => ({ value, verdict: "Feeds" })), noise: false, says: [] });
  const filed = on([4, 8, 12]);
  s.begin(intake, { file: "Our intake", report: engine.good, sweeps: [filed as never] });
  ops.bench_sweep = () => null;
  ops.bench_sweep_status = () => ({ done: 20, total: 20, swept: on([6, 8]) });
  s.edit((b) => ({ ...b, width: 0.4 }));
  s.seal();
  await s.sweep(filed.sweep as never);
  s.undo();
  expect(s.dirty).toBe(false);
  await s.save();
  expect(calls("bench_save")[0][1]).toMatchObject({ report: engine.good, sweeps: [filed] });
  // A file with sweeps and no test is not changed by being opened.
  s.begin(roof, { file: "Roof", sweeps: [filed as never] });
  expect(s.dirty).toBe(false);
  // On the same design: a narrower sweep is kept beside the wider one, a wider one replaces both.
  await s.sweep(filed.sweep as never);
  expect(s.state.get().sweeps.filter((w) => w.bench === s.now).map((w) => w.swept.points.length)).toEqual([3, 2]);
  ops.bench_sweep_status = () => ({ done: 20, total: 20, swept: on([2, 8, 12, 14]) });
  await s.sweep(filed.sweep as never);
  expect(s.state.get().sweeps.filter((w) => w.bench === s.now).map((w) => w.swept.points.length)).toEqual([4]);
});
