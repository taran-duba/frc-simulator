// Everything the Prototype page remembers. It lives outside React, so leaving the page and coming
// back keeps the unsaved sketch, its undo steps, the last run and the last reports.
import { useSyncExternalStore } from "react";
import type { Bench, BenchFrames, BenchPresets, BenchShape, Report, ReportStatus, SavedBench, Stage, Trial } from "./bench";
import { edgesOf, keep, tick, type Clock, type Edges, type Kept } from "./benchFrame";
import { push, redo, seal, start, undo, type History } from "./benchHistory";
import { blank, exists, filled, type Ref, type Sketch } from "./benchSketch";
import type { View } from "./benchView";
import { cancelled, refusal, sentence } from "./benchWords";
import type { Command } from "./CadWorkspace";

export class Store<T> {
  private subs = new Set<() => void>();
  constructor(private value: T) {}
  get = () => this.value;
  set(next: Partial<T>) {
    this.value = { ...this.value, ...next };
    this.subs.forEach((f) => f());
  }
  subscribe = (f: () => void) => {
    this.subs.add(f);
    return () => void this.subs.delete(f);
  };
}
export const useStore = <T>(s: Store<T>): T => useSyncExternalStore(s.subscribe, s.get, s.get);

export type Run = {
  bench: Sketch;
  seed: number;
  shape: BenchShape | null;
  edges: Edges;
  frames: Kept[];
  /** `starting` until the first frame, `live` while the solver is ahead, then how it ended. */
  state: "starting" | "live" | "stopped" | "done";
  trial?: Trial;
};
export type Job = { bench: Sketch; done: number; total: number; stopping: boolean };
export type Tested = { bench: Sketch; report: Report };
export type Tool = "select" | "roller" | "belt" | "wall" | "pivot" | "feed" | "goal";
export type Tab = "sketch" | "test" | "robot";
export type State = {
  presets: BenchPresets | null;
  saves: SavedBench[];
  /** Why the examples or saved benches could not be read. */
  startError: string;
  doc: History<Sketch> | null;
  /** The sketch as it was opened or last saved, and the name it is saved under. */
  kept: Sketch | null;
  file: string | null;
  /** Choosing something to open while a sketch is still open. */
  choosing: boolean;
  /** What an import from CAD could not carry over. */
  notes: string[];
  selected: Ref | null;
  tool: Tool;
  tab: Tab;
  snapping: boolean;
  /** Null: show everything at the next drawing. */
  view: View | null;
  solid: boolean;
  /** Why the sketch cannot run, in the engine's words. */
  problem: string | null;
  /** Something the page could not do. */
  error: string;
  run: Run | null;
  seed: number;
  trials: number;
  job: Job | null;
  /** Said after a test that was stopped. */
  jobNote: string;
  /** The last two different designs tested, oldest first. */
  tests: Tested[];
  /** What the robot tab is set to. A null robot is the one selected in the app. */
  robot: number | null;
  stage: Stage;
  /** The last thing put on a robot. Kept here because that reloads the whole page. */
  sent: { test: Tested; robot: number; stage: Stage; text: string } | null;
};
const empty: State = {
  presets: null,
  saves: [],
  startError: "",
  doc: null,
  kept: null,
  file: null,
  choosing: false,
  notes: [],
  selected: null,
  tool: "select",
  tab: "sketch",
  snapping: true,
  view: null,
  solid: false,
  problem: null,
  error: "",
  run: null,
  seed: 1,
  trials: 20,
  job: null,
  jobNote: "",
  tests: [],
  robot: null,
  stage: "Intake",
  sent: null,
};
/** Frames asked for at once: a quarter second of simulation, a few hundred kB. */
const BATCH = 25;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
export const sameSketch = (a: Bench, b: Bench) => a === b || JSON.stringify(a) === JSON.stringify(b);
/** The same mechanism, whatever it is called: a new name does not make an old test wrong. */
export const sameDesign = (a: Bench, b: Bench) => sameSketch({ ...a, name: "" }, { ...b, name: "" });

export class Session {
  readonly state = new Store<State>(empty);
  /** Playback alone changes 60 times a second, so only the drawing listens to it. */
  readonly clock = new Store<Clock>({ at: 0, playing: false, rate: 0.25 });
  private command: Command = () => Promise.reject(new Error("The app is not ready."));
  /** The newest run and check; answers to older ones are dropped. */
  private turn = 0;
  private asked = 0;
  private timer?: ReturnType<typeof setTimeout>;
  constructor(private pause = { check: 150, frames: 30, report: 200 }) {}

  get now(): Sketch | null {
    return this.state.get().doc?.now ?? null;
  }
  get dirty(): boolean {
    const { doc, kept } = this.state.get();
    return !!doc && !!kept && !sameSketch(doc.now, kept);
  }
  /** Called when the page opens. */
  async open(command: Command) {
    this.command = command;
    if (!this.state.get().presets) await this.reload();
  }
  async reload() {
    this.state.set({ startError: "" });
    try {
      const [presets, saves] = await Promise.all([this.command<BenchPresets>("bench_presets"), this.command<SavedBench[]>("bench_list")]);
      this.state.set({ presets, saves });
    } catch (e) {
      this.state.set({ startError: sentence(e) });
    }
  }

  // --- The sketch ---------------------------------------------------------------------------
  /** Opens another bench. The page has already asked about unsaved changes. */
  begin(bench: Bench, from: { file?: string; notes?: string[] } = {}) {
    this.clear();
    const b = filled(bench);
    this.state.set({ doc: start(b), kept: b, file: from.file ?? null, notes: from.notes ?? [], choosing: false, selected: null, tool: "select", tab: "sketch", view: null, error: "", problem: null });
    this.check();
  }
  beginBlank() {
    const { presets } = this.state.get();
    if (presets) this.begin(blank(presets));
  }
  /** Changes the sketch. One `tag` for a whole drag or a run of typing makes it one step to undo. */
  edit(next: Sketch | ((b: Sketch) => Sketch), tag: string | null = null, selected?: Ref | null) {
    const { doc } = this.state.get();
    if (!doc) return;
    const b = typeof next === "function" ? next(doc.now) : next;
    if (b !== doc.now) this.replace(push(doc, b, tag), selected);
    else if (selected !== undefined) this.state.set({ selected });
  }
  private replace(doc: History<Sketch>, selected = this.state.get().selected) {
    // A run shows the sketch it was made from, so an edit takes it off the screen.
    this.clear();
    this.state.set({ doc, selected: selected && exists(doc.now, selected) ? selected : null, error: "" });
    this.check();
  }
  seal() {
    const { doc } = this.state.get();
    if (doc) this.state.set({ doc: seal(doc) });
  }
  undo() {
    const { doc } = this.state.get();
    if (doc?.past.length) this.replace(undo(doc));
  }
  redo() {
    const { doc } = this.state.get();
    if (doc?.future.length) this.replace(redo(doc));
  }
  private check() {
    clearTimeout(this.timer);
    const id = ++this.asked;
    this.timer = setTimeout(async () => {
      const b = this.now;
      if (!b) return;
      let problem: string | null = null,
        error = "";
      try {
        await this.command("bench_check", b);
      } catch (e) {
        const text = String(e instanceof Error ? e.message : e);
        if (refusal(text)) problem = text;
        else error = sentence(e);
      }
      if (id !== this.asked) return;
      this.state.set(error ? { problem, error } : { problem });
    }, this.pause.check);
  }

  // --- Saved benches ------------------------------------------------------------------------
  /** Saves under the bench's own name. Resolves false when it could not. */
  async save(): Promise<boolean> {
    const { doc } = this.state.get();
    if (!doc) return false;
    const bench = doc.now,
      name = bench.name.trim();
    try {
      await this.command("bench_save", { name, bench: { ...bench, name }, replace: true });
      const saves = await this.command<SavedBench[]>("bench_list");
      this.state.set({ saves, file: name, kept: bench, error: "" });
      return true;
    } catch (e) {
      this.state.set({ error: sentence(e) });
      return false;
    }
  }
  async remove(name: string) {
    try {
      await this.command("bench_delete", { name });
      const saves = await this.command<SavedBench[]>("bench_list");
      this.state.set({ saves, file: this.state.get().file === name ? null : this.state.get().file });
    } catch (e) {
      this.state.set({ error: sentence(e) });
    }
  }

  // --- Watching one try ---------------------------------------------------------------------
  /** Runs one try of a bench, the open one unless another is given, and collects its frames. */
  async run(seed = this.state.get().seed, bench = this.now) {
    if (!bench || this.state.get().job) return;
    const turn = ++this.turn;
    const run: Run = { bench, seed, shape: null, edges: new Uint32Array(), frames: [], state: "starting" };
    const show = (patch: Partial<Run>) => this.state.set({ run: Object.assign(run, patch) && { ...run } });
    this.state.set({ run: { ...run }, seed, error: "", tool: "select" });
    this.clock.set({ at: 0, playing: true });
    try {
      const { shape } = await this.command<{ shape: BenchShape }>("bench_start", { bench, seed });
      if (turn !== this.turn) return;
      show({ shape, edges: edgesOf(shape), state: "live" });
      for (;;) {
        const got = await this.command<BenchFrames>("bench_frames", { max: BATCH });
        if (turn !== this.turn) return;
        run.frames.push(...got.frames.map(keep));
        if (got.done) return show({ state: "done", trial: got.trial });
        if (got.frames.length) show({});
        await wait(got.frames.length === BATCH ? 0 : this.pause.frames);
        if (turn !== this.turn) return;
      }
    } catch (e) {
      if (turn !== this.turn) return;
      const text = String(e instanceof Error ? e.message : e);
      this.clock.set({ playing: false });
      this.state.set(refusal(text) ? { run: null, problem: text } : { run: null, error: sentence(e) });
    }
  }
  /** Stops the solver and keeps the frames that came. */
  async stop() {
    const { run } = this.state.get();
    this.clock.set({ playing: false });
    if (!run || run.state === "done" || run.state === "stopped") return;
    this.turn++;
    this.state.set({ run: run.frames.length ? { ...run, state: "stopped" } : null });
    await this.command("bench_stop").catch((e) => this.state.set({ error: sentence(e) }));
  }
  /** Back to the sketch. */
  clear() {
    const { run } = this.state.get();
    if (!run) return;
    void this.stop();
    this.state.set({ run: null });
    this.clock.set({ at: 0, playing: false });
  }
  play() {
    const { run } = this.state.get(),
      { at } = this.clock.get();
    if (!run) return;
    const over = run.state === "done" || run.state === "stopped";
    this.clock.set({ playing: true, at: over && at >= run.frames.length - 1 ? 0 : at });
  }
  seek(at: number) {
    this.clock.set({ at, playing: false });
  }
  /** Moves playback on by `dt` seconds of real time. */
  tick(dt: number) {
    const { run } = this.state.get(),
      c = this.clock.get();
    if (!run || !run.frames.length) return;
    const next = tick(c, dt, run.frames.length, run.state === "done" || run.state === "stopped");
    if (next !== c) this.clock.set(next);
  }

  // --- Many tries ---------------------------------------------------------------------------
  async test() {
    const { doc, trials, job } = this.state.get();
    if (!doc || job) return;
    if (this.state.get().run?.state === "live" || this.state.get().run?.state === "starting") await this.stop();
    const bench = doc.now,
      seeds = Array.from({ length: trials }, (_, k) => k + 1);
    this.state.set({ job: { bench, done: 0, total: trials, stopping: false }, jobNote: "", error: "" });
    const end = (patch: Partial<State>) => this.state.set({ job: null, ...patch });
    try {
      await this.command("bench_report", { bench, seeds });
      for (;;) {
        const s = await this.command<ReportStatus>("bench_report_status");
        if (s.error) throw new Error(s.error);
        if (s.report) return end({ tests: [...this.state.get().tests.filter((t) => !sameDesign(t.bench, bench)).slice(-1), { bench, report: s.report }] });
        const { job } = this.state.get();
        this.state.set({ job: { ...job!, done: s.done, total: s.total || trials } });
        await wait(this.pause.report);
      }
    } catch (e) {
      const text = String(e instanceof Error ? e.message : e);
      end(cancelled(text) ? { jobNote: "Stopped. Nothing was kept from this test." } : refusal(text) ? { problem: text } : { error: sentence(e) });
    }
  }
  async cancel() {
    const { job } = this.state.get();
    if (!job) return;
    this.state.set({ job: { ...job, stopping: true } });
    await this.command("bench_stop").catch((e) => this.state.set({ error: sentence(e) }));
  }
}
/** The one session of this app window. */
export const session = new Session();
