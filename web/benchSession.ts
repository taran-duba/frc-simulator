// Everything the Prototype page remembers. It lives outside React, so leaving the page and coming
// back keeps the unsaved sketch, its undo steps, the last run and the last reports.
import { useSyncExternalStore } from "react";
import type { Bench, BenchFrames, BenchPresets, BenchShape, Followed, Origin, Report, ReportStatus, SavedBench, Stage, Stamp, Sweep, SweepStatus, Swept, Trial } from "./bench";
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
export type Tested = { bench: Sketch; report: Report; /** What the engine says it ran on. */ stamp?: Stamp };
/** A sweep and the design it was run on. */
export type SweptOn = { bench: Sketch; swept: Swept };
export type Tool = "select" | "roller" | "belt" | "wall" | "pivot" | "feed" | "goal";
export type Tab = "sketch" | "test" | "robot";
export type State = {
  presets: BenchPresets | null;
  saves: SavedBench[];
  /** Why the examples or saved benches could not be read. */
  startError: string;
  doc: History<Sketch> | null;
  /** The sketch as it was opened or last saved, and the name it is saved under. Null with a file: what is open was never saved in this form. */
  kept: Sketch | null;
  file: string | null;
  /** The test and sweeps that are in the saved file. */
  onFile: { report?: Report; stamp?: Stamp; sweeps: Swept[] };
  /** Choosing something to open while a sketch is still open. */
  choosing: boolean;
  /** What an import from CAD could not carry over, or what following a revision did. */
  notes: string[];
  notesTitle: string;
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
  /** Where the open bench came from, when it was made from a robot's CAD. */
  origin: Origin | null;
  /** Sweeps of the open design, newest last, one for each setting. */
  sweeps: SweptOn[];
  sweepJob: { done: number; total: number; stopping: boolean } | null;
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
  onFile: { sweeps: [] },
  choosing: false,
  notes: [],
  notesTitle: "",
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
  origin: null,
  sweeps: [],
  sweepJob: null,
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
  /** The newest test of a design and its sweeps: what a save would put in the file. */
  private results(bench: Sketch): { test?: Tested; swept: Swept[] } {
    const { tests, sweeps, kept, file, onFile } = this.state.get();
    const run = [...tests].reverse().find((t) => sameDesign(t.bench, bench));
    // Only the last two designs tested are remembered. Back at the sketch that is on file, its
    // own test is the one on file.
    const filed = !run && file && kept && onFile.report && sameDesign(kept, bench) ? { bench: kept, report: onFile.report, stamp: onFile.stamp } : undefined;
    // Sweeps of every design stay in memory, the file's own among them, so back at a design its
    // sweeps are still there.
    return { test: run ?? filed, swept: sweeps.filter((w) => sameDesign(w.bench, bench)).map((w) => w.swept) };
  }
  /** Whether saving would change the file: the sketch, or a test or sweep run since. */
  get dirty(): boolean {
    const { doc, kept, file, onFile } = this.state.get();
    if (!doc) return false;
    if (!kept) return !!file;
    if (!sameSketch(doc.now, kept)) return true;
    if (!file) return false;
    const { test, swept } = this.results(doc.now);
    return test?.report !== onFile.report || swept.length !== onFile.sweeps.length || swept.some((w, k) => w !== onFile.sweeps[k]);
  }
  /**
   * Whether opening something else would lose work: a change to a saved sketch, or a sketch that
   * was never saved and has been edited, tested or swept.
   */
  get unsaved(): boolean {
    const { doc, file } = this.state.get();
    if (!doc) return false;
    if (file) return this.dirty;
    const { test, swept } = this.results(doc.now);
    return doc.past.length > 0 || !!test || swept.length > 0;
  }
  /** Called when the page opens. */
  async open(command: Command, game?: string) {
    this.command = command;
    // The pieces of the open game come with the presets, so another game means asking again.
    const { presets } = this.state.get();
    if (!presets || (game !== undefined && presets.game_name !== game)) await this.reload();
  }
  async reload() {
    this.state.set({ startError: "" });
    try {
      const [got, saves] = await Promise.all([this.command<BenchPresets>("bench_presets"), this.command<SavedBench[]>("bench_list")]);
      // The open game's own pieces first: that is what a mechanism is for.
      const presets = { ...got, pieces: [...(got.game ?? []), ...got.pieces] };
      this.state.set({ presets, saves });
    } catch (e) {
      this.state.set({ startError: sentence(e) });
    }
  }

  // --- The sketch ---------------------------------------------------------------------------
  /** Opens another bench. The page has already asked about unsaved changes. */
  begin(bench: Bench, from: { file?: string; notes?: string[]; notesTitle?: string; origin?: Origin; report?: Report; stamp?: Stamp; sweeps?: Swept[]; /** What is opened differs from the file: it has to be saved to be kept. */ unsaved?: boolean } = {}) {
    this.clear();
    const b = filled(bench);
    // A saved test and its sweeps are of exactly this design, so they open with it.
    const tests = from.report ? [...this.state.get().tests.filter((t) => !sameDesign(t.bench, b)).slice(-1), { bench: b, report: from.report, stamp: from.stamp }] : this.state.get().tests;
    const onFile = from.file && !from.unsaved ? { report: from.report, stamp: from.stamp, sweeps: from.sweeps ?? [] } : { sweeps: [] };
    this.state.set({ doc: start(b), kept: from.unsaved ? null : b, onFile, file: from.file ?? null, notes: from.notes ?? [], notesTitle: from.notesTitle ?? "", origin: from.origin ?? null, tests, sweeps: (from.sweeps ?? []).map((swept) => ({ bench: b, swept })), choosing: false, selected: null, tool: "select", tab: "sketch", view: null, error: "", problem: null });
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
    // The test and the sweeps go along when they are of this very design: the cut list reads them.
    const { origin } = this.state.get();
    const { test, swept } = this.results(bench);
    try {
      await this.command("bench_save", { name, bench: { ...bench, name }, replace: true, origin: origin ?? undefined, report: test?.report, stamp: test?.stamp, sweeps: swept.length ? swept : undefined });
      const saves = await this.command<SavedBench[]>("bench_list");
      this.state.set({ saves, file: name, kept: bench, onFile: { report: test?.report, stamp: test?.stamp, sweeps: swept }, error: "" });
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
      await this.command("bench_report", { bench, seeds, origin: this.state.get().origin ?? undefined });
      for (;;) {
        const s = await this.command<ReportStatus>("bench_report_status");
        if (s.error) throw new Error(s.error);
        if (s.report) return end({ tests: [...this.state.get().tests.filter((t) => !sameDesign(t.bench, bench)).slice(-1), { bench, report: s.report, stamp: s.stamp }] });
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

  // --- One setting at several values --------------------------------------------------------
  /** Tries `sweep` on the open design, with as many tries for each value as a test has. */
  async sweep(sweep: Sweep) {
    const { doc, trials, job, sweepJob } = this.state.get();
    if (!doc || job || sweepJob) return;
    const bench = doc.now;
    this.state.set({ sweepJob: { done: 0, total: trials * sweep.values.length, stopping: false }, jobNote: "", error: "" });
    const end = (patch: Partial<State>) => this.state.set({ sweepJob: null, ...patch });
    try {
      await this.command("bench_sweep", { bench, sweep, seeds: Array.from({ length: trials }, (_, k) => k + 1), origin: this.state.get().origin ?? undefined });
      for (;;) {
        const s = await this.command<SweepStatus>("bench_sweep_status");
        if (s.error) throw new Error(s.error);
        if (s.swept) {
          // A new sweep takes the place of an earlier one of the same setting only when it covers
          // the values that one tried: a narrower one must not wipe out an edge that was found
          // (src/bench/cut.rs keep_sweep).
          const ends = (w: Swept) => [w.points[0]?.value ?? 0, w.points[w.points.length - 1]?.value ?? 0];
          const [first, last] = ends(s.swept);
          const replaced = (w: SweptOn) => w.swept.sweep.part === sweep.part && w.swept.sweep.knob === sweep.knob && first <= ends(w.swept)[0] && last >= ends(w.swept)[1];
          return end({ sweeps: [...this.state.get().sweeps.filter((w) => !(sameDesign(w.bench, bench) && replaced(w))), { bench, swept: s.swept }] });
        }
        this.state.set({ sweepJob: { ...this.state.get().sweepJob!, done: s.done, total: s.total || 1 } });
        await wait(this.pause.report);
      }
    } catch (e) {
      const text = String(e instanceof Error ? e.message : e);
      end(cancelled(text) ? { jobNote: "Stopped. Nothing was kept from this sweep." } : { error: sentence(e) });
    }
  }
  async cancelSweep() {
    const { sweepJob } = this.state.get();
    if (!sweepJob) return;
    this.state.set({ sweepJob: { ...sweepJob, stopping: true } });
    await this.command("bench_sweep_stop").catch((e) => this.state.set({ error: sentence(e) }));
  }
  /** Sets the sketch to one value of a sweep. The engine makes the change, so it is the one that was tried. */
  async use(sweep: Sweep, value: number) {
    const bench = this.now;
    if (!bench) return;
    try {
      const next = await this.command<Bench>("bench_sweep_set", { bench, sweep, value });
      this.edit(filled({ ...next, name: bench.name }));
    } catch (e) {
      this.state.set({ error: sentence(e) });
    }
  }
  /** Splits a roller into separate wheels across the width. */
  async wheels(id: string, spans: [number, number][]) {
    const bench = this.now;
    if (!bench) return;
    try {
      this.edit(filled(await this.command<Bench>("bench_wheels", { bench, id, spans })));
    } catch (e) {
      this.state.set({ error: sentence(e) });
    }
  }
  /** Brings a saved bench up to a later revision of its robot: the one named, or the newest. */
  async follow(name: string, to?: string): Promise<Followed | null> {
    try {
      return await this.command<Followed>("bench_follow", { name, ...(to ? { to } : {}) });
    } catch (e) {
      this.state.set({ startError: "", error: sentence(e) });
      return null;
    }
  }
}
/** Brings a saved mechanism to a later revision and opens it, unsaved: the old one stays on file until the user saves this one over it. */
export async function bring(s: Session, name: string, to?: string): Promise<boolean> {
  const f = await s.follow(name, to);
  if (!f) return false;
  s.begin(f.bench, { file: name, unsaved: true, origin: f.origin, report: f.report, stamp: f.stamp, sweeps: f.sweeps, notesTitle: `Brought up to ${f.robot}`, notes: [...f.notes, "Save it to keep it for this revision. Until then the saved one is still the old revision's."] });
  return true;
}
/** Why the cut list may not put another sketch in Prototype's place right now, or nothing. */
export const bringGuard = (s: Session): string | null => (s.unsaved ? "The sketch that is open in Prototype has work you have not saved. Save it or close it there first." : null);
/** The cut list's own way to bring a mechanism to the revision `to`. Resolves to why it did not, or nothing. */
export async function bringTo(s: Session, command: Command, game: string, name: string, to: string): Promise<string | null> {
  const held = bringGuard(s);
  if (held) return held;
  await s.open(command, game);
  return (await bring(s, name, to)) ? null : s.state.get().error || "It could not be brought to this revision.";
}
/** The one session of this app window. */
export const session = new Session();
