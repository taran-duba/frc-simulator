import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import arenaRaw from "../seasons/arena.json?raw";
import { emptyForm, type Form, type ListEntry, type Row, type Verdict } from "./experiments";
import { EARLIER, began, dayNumber, dayOf, finish, finished, firstForm, forget, fresh, ownQuestion, pick, readStart, reopened, results, startKey, suggestions, teamText, usageLine, usageRows, usageText, visit, type Setup, type Start as State } from "./start";
import { Start } from "./StartPanel";
import type { Project, Season } from "./types";

// Synthetic season and hand-written list rows; nothing here is a measurement.
const project: Project = { season: JSON.parse(arenaRaw) as Season, sandbox: false, practice_phase: null, human: null, seed: 42, package: null };
const setup = (form: Partial<Form> = {}): Setup => ({ form: { ...emptyForm(0), parameter: "intake_rate", value: "5", seeds: 5, question: "Q?", ...form }, units: "metric", project });
const row = (x: Partial<Row> = {}): Row => ({ id: "a", name: "Intake test", format: "fieldlab-experiment", kind: "SingleVariable", legacy: false, question: "Q?", created: null, saved: "2026-12-27T10:00:00.000Z", status: "Complete", seeds: 5, covered: 5, primary: "focus.direct_points", verdict: "Inconclusive", best: null, inputs: null, run: "run-1", sha256: "", bytes: 1, ...x });
const ran = (verdict: Verdict = "Inconclusive", seeds = 5) => results(began(fresh(), "run-1", setup({ seeds }), false), [row({ verdict, seeds })], "2026-12-27");
const usage = (s: State) => Object.fromEntries(usageRows(s));

describe("first steps", () => {
  it("counts only a complete result of the comparison started here", () => {
    const s = began(fresh(), "run-1", setup(), false);
    const no: ListEntry[] = [row({ run: "run-2" }), row({ run: undefined }), { id: "x", damaged: true, saved: "2026", bytes: 1, error: "" }];
    expect(results(s, no)).toBe(s);
    for (const status of ["Cancelled", "Partial"] as const) expect(results(s, [row({ status })])).toEqual(fresh());
    // An imported file, with nothing started here.
    expect(results(fresh(), [row()])).toEqual(fresh());
    for (const verdict of ["Inconclusive", "NoDifference", "FavorsBaseline", "FavorsVariant"] as const) expect(ran(verdict).done.compare).toBe("2026-12-27");
  });
  it("waits for its own run when an older comparison asked the same thing", () => {
    // Everything but the run is the same, and there is no earlier onboarding result to compare with.
    const older = row({ id: "old", run: "run-0", verdict: "FavorsVariant" }),
      unlabelled = row({ id: "older", run: undefined, verdict: "FavorsVariant" });
    let s = began(fresh(), "run-1", setup(), false);
    expect(s.last).toBeNull();
    expect(results(s, [older, unlabelled])).toBe(s);
    // Still waiting after a relaunch reads the state back.
    s = JSON.parse(JSON.stringify(s)) as State;
    expect(results(s, [older, unlabelled])).toBe(s);
    const done = results(s, [row({ id: "new", verdict: "Inconclusive" }), older, unlabelled], "2026-12-28");
    expect(done.last).toMatchObject({ id: "new", verdict: "Inconclusive" });
    expect(done.done.compare).toBe("2026-12-28");
  });
  it("ignores a run the engine gave no id", () => {
    expect(results(began(fresh(), undefined, setup(), false), [row({ run: undefined })])).toEqual(fresh());
  });
  it("counts one result once, however often the list is read", () => {
    const s = ran();
    expect(results(s, [row()])).toBe(s);
    expect(s.usage.results).toBe(1);
  });
  it("keeps the first day a step was finished", () => {
    const s = finish(finish(fresh(), "score", "2026-12-27"), "score", "2026-12-28");
    expect(s.done.score).toBe("2026-12-27");
  });
});

describe("the saved question", () => {
  it("follows from the verdict", () => {
    const labels = (s: State) => suggestions(s.last, setup()).map((q) => q.label);
    expect(labels(ran())[0]).toBe("Too close to call. Do 30 matches settle it?");
    expect(labels(ran("FavorsVariant"))[0]).toContain("B is ahead early");
    expect(labels(ran("FavorsBaseline"))[0]).toContain("A is ahead early");
    expect(labels(ran("NoDifference"))).toEqual(["Does a higher top speed score more?"]);
    expect(labels(ran("Inconclusive", 30))[0]).toContain("bigger change");
    expect(labels(fresh())).toHaveLength(1);
  });
  it("repeats the same test on the same setup with 30 matches", () => {
    const [q] = suggestions(ran().last, setup());
    expect(q.at).toBe(4);
    expect(q.setup.form).toEqual({ ...setup().form, seeds: 30 });
    expect(q.setup.project).toBe(project);
  });
  it("is cleared and counted as a return when it is run on a later day", () => {
    let s = ran();
    s = pick(s, suggestions(s.last, setup())[0], "2026-12-27");
    s = began(s, "run-2", s.next!.setup, true);
    const done = results(s, [row({ id: "b", run: "run-2", seeds: 30 }), row()], "2026-12-28");
    expect(done.next).toBeNull();
    expect(done.usage).toMatchObject({ ran: 1, returned: "2026-12-28", results: 2 });
    // The same day is not a return.
    expect(results(s, [row({ id: "b", run: "run-2", seeds: 30 })], "2026-12-27").usage).toMatchObject({ ran: 1, returned: null });
  });
  it("survives the second result of a run and an unrelated comparison", () => {
    let s = pick(ran(), ownQuestion("Mine?", setup()), "2026-12-27");
    s = results(began(s, "run-2", setup(), false), [row({ id: "b", run: "run-2" })]);
    expect(s.last?.id).toBe("b");
    expect(s.next?.label).toBe("Mine?");
  });
  it("asks again for a value typed in other units", () => {
    const q = { at: 4 as const, setup: setup() };
    expect(reopened(q, "metric")).toEqual({ form: q.setup.form, at: 4 });
    expect(reopened(q, "imperial")).toMatchObject({ form: { value: "" }, at: 2 });
  });
  it("reads as a message to teammates", () => {
    const s = pick(ran(), ownQuestion("Mine?", setup()));
    expect(teamText(s)).toBe("Our next Fieldlab test: Mine?\nLast result: Intake test, 5 matches each. Too close to call.\nSimulated matches, not a prediction of a real one.");
  });
});

describe("usage counts", () => {
  it("number days from the first one, across a year end", () => {
    expect(dayNumber("2027-01-01", "2026-12-31")).toBe(2);
    expect(dayOf(new Date(2026, 0, 5, 23, 59))).toBe("2026-01-05");
  });
  it("hold days and counts, never names or questions", () => {
    let s = visit(visit(visit(fresh(true), "2026-12-26"), "2026-12-27"), "2026-12-27");
    s = pick(results(began(s, "run-1", setup(), false), [row()], "2026-12-27"), ownQuestion("Secret?", setup()), "2026-12-27");
    expect(usage(s)).toMatchObject({ "Counting since": "2026-12-26", "Days used": "2", "Scored once": "Not yet", "Saved a build": "Before counting began", "Finished a comparison": "Day 2", "Questions saved": "1" });
    expect(usageText(s)).not.toMatch(/Secret|Intake|Q\?/);
    expect(usageLine(s).split("\t")).toHaveLength(usageRows(s).length);
  });
  it("clear without undoing the steps", () => {
    const s = forget(visit(ran(), "2026-12-20"), "2026-12-27");
    expect(s.done.compare).toBe(EARLIER);
    expect(s.usage).toEqual({ days: ["2026-12-27"], results: 0, picks: 0, ran: 0, returned: null });
  });
});

describe("storage", () => {
  afterEach(() => vi.unstubAllGlobals());
  it("starts over on unreadable data and marks a build saved before", () => {
    const store: Record<string, string> = { [startKey]: "{broken" };
    vi.stubGlobal("localStorage", { getItem: (k: string) => store[k] ?? null });
    expect(readStart()).toEqual(fresh());
    store["fieldlab.archetypes"] = JSON.stringify([{ name: "Ours", spec: {}, parts: {} }]);
    expect(readStart().done).toEqual({ build: EARLIER });
    store[startKey] = JSON.stringify(ran());
    expect(readStart()).toEqual(ran());
  });
});

describe("Home", () => {
  const view = (state: State) => renderToStaticMarkup(<Start state={state} here={setup()} robot="B1" locked={false} open={() => {}} pick={() => {}} resume={() => {}} hide={() => {}} />);
  const all = (s: State) => finish(finish(s, "score"), "build");
  it("shows the four steps, then the saved question, then nothing once hidden", () => {
    expect(view(fresh())).toContain("0 of 4 done");
    expect(view(fresh())).not.toContain("start-picker");
    // With three done, the last step shows its choices.
    expect(view(all(ran()))).toContain("Do 30 matches settle it?");
    const today = pick(all(ran()), ownQuestion("Mine?", setup()));
    expect(finished(today)).toBe(true);
    expect(view(today)).toContain("Saved for next time");
    expect(view({ ...today, next: { ...today.next!, day: "2020-01-01" } })).toContain("Pick up where you left off");
    expect(view({ ...today, next: null })).toContain("What do you want to test next?");
    expect(view({ ...today, hidden: true })).toBe("");
  });
  it("prefills a first comparison that only needs B's value", () => {
    expect(firstForm(2)).toMatchObject({ slot: 2, seeds: 5, parameter: "intake_rate", value: "" });
  });
});
