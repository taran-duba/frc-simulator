// Getting started: four first steps, the question saved for next time, and local usage counts.
// Pure state changes over one record in this app's local storage. Nothing here is ever sent
// anywhere (PRD: no telemetry); a person shares their counts by copying them.
import { archetypes } from "./robots";
import { emptyForm, isDamaged, type Form, type ListEntry, type Order, type Row, type Verdict } from "./experiments";
import type { UnitSystem } from "./parameters";
import type { Project } from "./types";

export const startKey = "fieldlab-start-v1";
export const STEPS = ["score", "build", "compare", "next"] as const;
export type Step = (typeof STEPS)[number];
/** A step done before this record began, so its day is unknown. */
export const EARLIER = "earlier";
/** A form with what it needs to mean the same thing later: its units and the whole setup it ran on. */
export type Setup = { form: Form; units: UnitSystem; project: Project };
export type Running = Setup & { /** The id `experiment_start` gave this run; its saved record carries it. */ run: string; /** Started from the saved question. */ next: boolean };
export type Last = Pick<Row, "id" | "name" | "kind" | "seeds" | "verdict" | "order"> & { setup: Setup };
/** The wizard step a saved question opens on. */
export type At = 1 | 2 | 3 | 4;
export type Next = { label: string; day: string; at: At; setup: Setup };
export type Usage = {
  /** Local calendar days the app was used, first to last. */
  days: string[];
  results: number;
  picks: number;
  /** Saved questions that were run to a result. */
  ran: number;
  /** First day a question saved on an earlier day got its result. */
  returned: string | null;
};
export type Start = { version: 1; done: Partial<Record<Step, string>>; hidden: boolean; running: Running | null; last: Last | null; next: Next | null; usage: Usage };

const noUsage = (): Usage => ({ days: [], results: 0, picks: 0, ran: 0, returned: null });
export const fresh = (built = false): Start => ({ version: 1, done: built ? { build: EARLIER } : {}, hidden: false, running: null, last: null, next: null, usage: noUsage() });
/** The local calendar day, YYYY-MM-DD. */
export const dayOf = (d = new Date()) => [d.getFullYear(), String(d.getMonth() + 1).padStart(2, "0"), String(d.getDate()).padStart(2, "0")].join("-");

export function readStart(): Start {
  try {
    const s = JSON.parse(localStorage.getItem(startKey) ?? "null") as Start | null;
    if (s?.version === 1 && s.done && Array.isArray(s.usage?.days)) return s;
  } catch {
    // Unreadable or blocked storage starts over; no experiment or build lives here.
  }
  return fresh(archetypes().length > 0);
}
export function writeStart(s: Start) {
  try {
    localStorage.setItem(startKey, JSON.stringify(s));
  } catch {
    // Storage blocked or full: the steps still work until the app closes.
  }
}

export const visit = (s: Start, day = dayOf()): Start => (s.usage.days.includes(day) ? s : { ...s, usage: { ...s.usage, days: [...s.usage.days, day] } });
export const finish = (s: Start, step: Step, day = dayOf()): Start => (s.done[step] ? s : { ...s, done: { ...s.done, [step]: day } });
export const finished = (s: Start) => STEPS.every((x) => s.done[x]);

export const began = (s: Start, run: string | undefined, setup: Setup, next: boolean): Start => (run ? { ...s, running: { ...setup, run, next } } : s);
/**
 * Takes in saved experiments. The result is the record saved by the run started here, never one
 * that only looks the same: an older or imported comparison can ask the same question.
 */
export function results(s: Start, rows: ListEntry[], day = dayOf()): Start {
  const wanted = s.running?.run;
  const row = wanted ? rows.find((r): r is Row => !isDamaged(r) && r.run === wanted) : undefined;
  if (!s.running || !row) return s;
  // Cancelled and partial runs are over, but they are not an answer.
  if (row.status !== "Complete") return { ...s, running: null };
  const { form, units, project, next } = s.running,
    { id, name, kind, seeds, verdict, order } = row,
    late = next && !!s.next && s.next.day < day;
  return {
    ...finish(s, "compare", day),
    last: { id, name, kind, seeds, verdict, ...(order ? { order } : {}), setup: { form, units, project } },
    running: null,
    next: next ? null : s.next,
    usage: { ...s.usage, results: s.usage.results + 1, ran: s.usage.ran + (next ? 1 : 0), returned: s.usage.returned ?? (late ? day : null) },
  };
}
export const pick = (s: Start, q: Pick<Next, "label" | "at" | "setup">, day = dayOf()): Start => ({
  ...finish(s, "next", day),
  next: { label: q.label, at: q.at, setup: q.setup, day },
  usage: { ...s.usage, picks: s.usage.picks + 1 },
});
/** Clears the counts and their days. Finished steps stay finished. */
export const forget = (s: Start, day = dayOf()): Start => ({
  ...s,
  done: Object.fromEntries(STEPS.filter((x) => s.done[x]).map((x) => [x, EARLIER])),
  usage: { ...noUsage(), days: [day] },
});

/** What the last result said, in one line. */
const orders: Record<Order, string> = {
  Single: "The range is saved.",
  Holds: "The same robot is ahead at every level.",
  HoldsWhereClear: "The same robot is ahead wherever it is clear.",
  DependsOnExecution: "Which robot scores more depends on the driver.",
  NoClearDifference: "Too close to call at every level.",
};
export function outcome(verdict: Verdict | null, order?: Order): string {
  if (order) return orders[order];
  if (verdict === "FavorsVariant") return "B came out ahead.";
  if (verdict === "FavorsBaseline") return "A came out ahead.";
  if (verdict === "NoDifference") return "No difference at all.";
  return verdict === "Inconclusive" ? "Too close to call." : "The sweep finished.";
}
export const lastLine = (l: Pick<Last, "name" | "seeds" | "kind" | "verdict" | "order">) => `${l.name}, ${l.seeds} matches ${l.kind === "Sensitivity" ? "per value" : l.kind === "Range" ? "per level" : "each"}. ${outcome(l.verdict, l.order)}`;

/** Questions worth asking next, from the last result. `here` is the setup now open. */
export function suggestions(last: Last | null, here: Setup): Pick<Next, "label" | "at" | "setup">[] {
  const out: Pick<Next, "label" | "at" | "setup">[] = [];
  const base = last?.setup ?? here,
    form = base.form;
  if (last && last.seeds < 30 && last.verdict !== "NoDifference")
    out.push({
      label:
        last.verdict === "Inconclusive"
          ? "Too close to call. Do 30 matches settle it?"
          : last.verdict
            ? `${last.verdict === "FavorsVariant" ? "B" : "A"} is ahead early. Does it hold up over 30 matches?`
            : "Does the pattern hold up over 30 matches?",
      at: 4,
      setup: { ...base, form: { ...form, seeds: 30 } },
    });
  if (last && last.seeds >= 30 && last.verdict === "Inconclusive" && last.kind === "SingleVariable")
    out.push({ label: "Still too close. What does a bigger change do?", at: 2, setup: { ...base, form: { ...form, value: "" } } });
  const speed = !(last?.kind === "SingleVariable" && form.parameter === "speed"),
    question = speed ? "Does a higher top speed score more?" : "Does holding more pieces score more?";
  out.push({ label: question, at: 2, setup: { ...base, form: { ...emptyForm(form.slot), parameter: speed ? "speed" : "capacity", question } } });
  return out;
}
/** The first comparison: one setting, five matches, only B's value left to type. */
export const firstForm = (slot: number): Form => ({ ...emptyForm(slot), parameter: "intake_rate", seeds: 5, question: "Does a faster intake score more?" });
export const ownQuestion = (question: string, here: Setup): Pick<Next, "label" | "at" | "setup"> => ({ label: question, at: 1, setup: { ...here, form: { ...emptyForm(here.form.slot), question } } });
/** Typed values are in display units, so after a unit switch they are asked for again. */
export function reopened(q: Pick<Next, "at" | "setup">, units: UnitSystem): { form: Form; at: At } {
  const { form } = q.setup;
  if (q.setup.units === units || (!form.value && !form.values)) return { form, at: q.at };
  return { form: { ...form, value: "", values: "" }, at: Math.min(q.at, 2) as At };
}
/** The question and the last result, ready to paste to teammates. */
export const teamText = (s: Pick<Start, "next" | "last">) =>
  [`Our next Fieldlab test: ${s.next?.label}`, ...(s.last ? [`Last result: ${lastLine(s.last)}`] : []), "Simulated matches, not a prediction of a real one."].join("\n");

const stepNames: Record<Step, string> = { score: "Scored once", build: "Saved a build", compare: "Finished a comparison", next: "Picked a next question" };
/** 1 for the first day counted, 2 for the day after it, and so on. */
export function dayNumber(day: string, first: string): number {
  const at = (d: string) => Date.UTC(+d.slice(0, 4), +d.slice(5, 7) - 1, +d.slice(8, 10));
  return Math.round((at(day) - at(first)) / 86_400_000) + 1;
}
/** The usage summary as label and value rows. It holds days and counts only: no names, questions or results. */
export function usageRows(s: Start): [string, string][] {
  const first = s.usage.days[0] ?? dayOf(),
    on = (d: string | null | undefined) => (!d ? "Not yet" : d === EARLIER ? "Before counting began" : `Day ${dayNumber(d, first)}`);
  return [
    ["Counting since", first],
    ["Days used", String(s.usage.days.length)],
    ...STEPS.map((x): [string, string] => [stepNames[x], on(s.done[x])]),
    ["Came back and ran a saved question", on(s.usage.returned)],
    ["Comparisons finished", String(s.usage.results)],
    ["Questions saved", String(s.usage.picks)],
    ["Saved questions run", String(s.usage.ran)],
  ];
}
export const usageText = (s: Start) => ["Fieldlab FRC usage", ...usageRows(s).map(([k, v]) => `${k}: ${v}`)].join("\n");
/** The values alone, tab separated, to paste as one spreadsheet row per person. */
export const usageLine = (s: Start) =>
  usageRows(s)
    .map(([, v]) => v)
    .join("\t");
