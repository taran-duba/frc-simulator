import { beforeEach, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CadOpen } from "./cad";
import { groupsOf, PartTree } from "./BenchCad";
import { Findings } from "./BenchSend";
import { CompareView, ReportView } from "./BenchTest";
import { fitted } from "./BenchParts";
import { dims } from "./BenchStage";
import { arm, engine, intake, roof } from "./benchFixture";
import { keep, edgesOf } from "./benchFrame";
import { Session, type Run } from "./benchSession";
import { FEED } from "./benchSketch";
import type { Command } from "./CadWorkspace";
import { Prototype } from "./Prototype";
import type { Info, Robot } from "./types";

const robot = { id: "B1", reliability: {}, profile: { pickup_ticks: 15 } } as unknown as Robot,
  info = { epoch: 1, project: { season: { robots: [robot] } } } as unknown as Info,
  command = (async (op: string) => (op === "bench_presets" ? engine.presets : op === "bench_list" ? [{ name: "Our intake", bench: intake }] : null)) as Command;
let s: Session;
const page = (locked = false) => renderToStaticMarkup(<Prototype info={info} slot={0} locked={locked} units="imperial" command={command} load={async () => {}} toCad={() => {}} session={s} />);
const run = (patch: Partial<Run> = {}): Run => ({ bench: roof, seed: 1, shape: engine.shape, edges: edgesOf(engine.shape), frames: engine.frames.map(keep), state: "done", trial: engine.trial, ...patch });
beforeEach(async () => {
  s = new Session({ check: 0, frames: 0, report: 0 });
  await s.open(command);
});

it("starts from examples and saved mechanisms", () => {
  const html = page();
  expect(html).toContain("Two-roller intake over the bumper");
  expect(html).toContain("Delete Our intake");
  expect(html).toContain("From robot CAD");
  expect(html).toContain("Describe it…");
  expect(html).not.toContain("Run again");
});
it("draws every part and names it in the list", () => {
  s.begin(intake);
  const html = page();
  for (const id of ["front", "top"]) expect(html).toContain(`>${id}</text>`);
  expect(html).toContain("bumper<small> plate</small>");
  expect(html).toContain("Goal line");
  expect(html).toContain("Good for comparing designs");
});
it("shows the selected roller's settings and its computed speed", () => {
  s.begin(intake);
  s.state.set({ selected: { kind: "roller", id: "front" } });
  const html = page();
  expect(html).toContain("Surface speed");
  expect(html).toContain("17.4 ft/s");
  expect(html).toContain("Gear ratio");
  // The gap to the other roller, and how much a piece has to give there.
  expect(html).toMatch(/bench-chip[^>]*>[\d.]+ in<b> squash \d+%/);
});
it("puts a refusal next to the part it names and holds the run back", () => {
  s.begin(intake);
  s.state.set({ problem: "E_BENCH roller front is too large" });
  const html = page();
  expect(html).toMatch(/bench-chip m problem[^>]*>Roller front is too large\./);
  expect(html).toMatch(/b-roller wrong/);
  expect(html).toMatch(/<button class="primary with-icon" disabled=""[^>]*>.*?Run/);
});
it("keeps the sketch open to edits while a match runs, but not the solver", () => {
  s.begin(intake);
  const html = page(true);
  expect(html).toContain("A match is running.");
  expect(html).toContain("Pause it");
  expect(html).toMatch(/class="primary with-icon" disabled=""/);
  expect(html).toMatch(/title="Add a roller or a row of wheels" aria-pressed="false"/);
});
it("plays the solver's own frames", () => {
  s.begin(roof);
  s.state.set({ run: run() });
  s.clock.set({ at: 2 });
  const html = page();
  expect(html).toContain("b-piece");
  expect(html).toContain("<b>stalled </b>");
  expect(html).toContain("Motor stalled");
  expect(html).toContain("35% (its limit)");
  s.state.set({ run: run({ state: "stopped", trial: undefined }) });
  expect(page()).toContain("You stopped this try");
  s.state.set({ run: run({ frames: [], state: "starting", trial: undefined }) });
  expect(page()).toContain("Starting");
});
it("shows a test in progress, then what it found", () => {
  s.begin(roof);
  s.state.set({ tab: "test", job: { bench: roof, done: 4, total: 20, stopping: false } });
  expect(page()).toContain("4 of 20 tries");
  s.state.set({ job: null, tests: [{ bench: roof, report: engine.stall }] });
  let html = page();
  expect(html).toContain("0 of 10 pieces got through in 10 tries");
  expect(html).toContain("95 percent range 0% to 34%");
  expect(html).toContain("Try 1 <small>motor stalled</small>");
  expect(html).not.toContain("You changed the sketch");
  s.edit((b) => ({ ...b, width: 0.5 }));
  html = page();
  expect(html).toContain("You changed the sketch after this test");
});
it("says plainly when two designs cannot be told apart", () => {
  const show = (b: typeof engine.good) => renderToStaticMarkup(<CompareView a={{ bench: intake, report: engine.good }} b={{ bench: { ...intake, width: 0.5 }, report: b }} units="metric" restore={() => {}} />);
  expect(show(engine.good)).toContain("No clear difference");
  expect(show(engine.good)).toContain("Changed: the width");
  expect(show(engine.stall)).toContain("Design A got more pieces through");
});
it("leaves out what a report does not have", () => {
  const html = renderToStaticMarkup(<ReportView report={engine.stall} units="metric" replay={() => {}} busy={false} />);
  expect(html).not.toContain("Exit speed");
  expect(html).toContain("Belt is stopped by a piece");
});
it("sends only a fresh test of enough tries to a robot", () => {
  s.begin(intake);
  s.state.set({ tab: "robot" });
  expect(page()).toContain("Test the sketch first.");
  s.state.set({ tests: [{ bench: intake, report: { ...engine.good, trials: 5 } }] });
  expect(page()).toContain("Run at least 10 tries first.");
  s.state.set({ tests: [{ bench: { ...intake, width: 9 }, report: engine.good }] });
  expect(page()).toContain("Test it again first.");
});
it("shows what a robot setting is now and what it would become", () => {
  const html = renderToStaticMarkup(<Findings found={engine.findings} robot={robot} units="metric" skip={["/profile/pickup_ticks"]} set={() => {}} />);
  expect(html).toContain("not set → 95%");
  expect(html).toContain("0.15 s → 0.31 s");
  expect(html.match(/checked=""/g)?.length).toBe(1);
});
it("says which robot numbers came from the test and which are guesses, in the person's units", () => {
  const speed = { field: "/profile/launch", value: 8.25, basis: "Parts" as const, from: 'Pieces left at 8.25 m/s on average, from 20 pieces in 10 tries of the bench "Gap 40 mm".' },
    jam = { field: "/reliability/jam_ticks", value: { Fixed: { value: 200 } }, basis: "Assumed" as const, from: "Clearing a jam is taken to need 2 s." };
  const html = renderToStaticMarkup(<Findings found={[speed, jam]} robot={robot} units="imperial" skip={[]} set={() => {}} />);
  expect(html).toContain("Pieces left at 27.1 ft/s on average");
  expect(html).toContain("Gap 40 mm");
  expect(html.match(/From your test/g)).toHaveLength(1);
  expect(html).toContain('guess">Guess');
});
it("offers the CAD's groups, and what is in none of them as the frame", () => {
  const part = (id: number, name: string) => ({ id, name });
  const cad = {
    assembly: { parts: [part(0, "Bellypan"), part(1, "Roller"), part(2, "Hub"), part(3, "Screw")] },
    setup: { groups: [{ name: "Intake", parts: [1, 2, 3] }], parts: [{ part: 3, ignored: true }] },
  } as unknown as CadOpen;
  expect(groupsOf(cad)).toEqual([{ name: "Intake", parts: [1, 2] }, { name: "Frame and everything else", parts: [0] }]);
  const html = renderToStaticMarkup(<PartTree cad={cad} find="hub" picked={new Set([2])} set={() => {}} />);
  expect(html).toContain("Hub");
  expect(html).not.toContain("Bellypan");
  expect(html).toContain("1 of 2");
});
it("rests another piece on the floor at its own height", () => {
  const note = engine.presets.pieces.find((p) => p.id === "2024-note")!.piece,
    b = fitted(intake, note),
    clear = intake.feed.at[1] - intake.piece.radius;
  expect(b.feed.at[1] - note.tube!.length / 2).toBeCloseTo(clear, 4);
  expect(fitted(roof, note).feed.at[1]).toBeCloseTo(roof.feed.at[1], 5);
});
it("labels a drag with its size", () => {
  expect(dims(intake, { kind: "roller", id: "front" }, "radius", "metric")[0].text).toBe("diameter 6 cm");
  expect(dims(arm, FEED, undefined, "metric")[0].text).toMatch(/^X [\d.]+, Z [\d.]+ cm$/);
});

// D11: a refusal is shown with no sketch open too.
it("shows why bringing a mechanism to a new revision failed while nothing is open", async () => {
  const refusing = (async (op: string) => {
    if (op === "bench_follow") throw new Error("E_FOLLOW there is no later revision of this robot here. Import one in From CAD and say which robot it replaces");
    return command(op);
  }) as Command;
  s = new Session({ check: 0, frames: 0, report: 0 });
  await s.open(refusing);
  expect(await s.follow("Our intake")).toBe(null);
  expect(page()).toContain("no later revision of this robot here");
});
// D1 on the page: the Save button is live after a retest.
it("enables Save after a test of a saved mechanism", async () => {
  s.begin(intake, { file: "Our intake", report: engine.good });
  const button = () => /<button[^>]*class="with-icon"[^>]*>(?:(?!<\/button>).)*Save<\/button>/.exec(page())![0];
  expect(button()).toContain("disabled");
  expect(page()).toContain(">saved<");
  s.state.set({ tests: [{ bench: s.now!, report: engine.stall }] });
  expect(button()).not.toContain("disabled");
  expect(page()).toContain("unsaved changes");
});
