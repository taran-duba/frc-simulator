// What the bench page says: outcomes, refusals, comparisons and robot settings in plain words.
import type { Finding, Outcome, Report, Spread, Stage } from "./bench";
import { FEED, GOAL, parts, type Ref, type Sketch } from "./benchSketch";
import { inUnits } from "./engineText";
import { num, show, type Kind, type UnitSystem } from "./parameters";
import type { Robot } from "./types";

export const OUTCOMES: Outcome[] = ["Fed", "Stalled", "Jammed", "Lost", "Missed"];
export const outcomeName: Record<Outcome, string> = { Fed: "Got through", Stalled: "Motor stalled", Jammed: "Jammed", Lost: "Fell out", Missed: "Never reached" };
export const outcomeWhy: Record<Outcome, string> = {
  Fed: "It crossed the goal line.",
  Stalled: "The piece stopped a powered roller. Squeeze it less, gear the motor down, or add a motor.",
  Jammed: "The piece stuck while the rollers kept turning. Try more grip, a smoother path, or a little more squash.",
  Lost: "It touched a roller, then left without crossing the goal line. Check where it slips out.",
  Missed: "It never touched a roller or belt. Move the rollers closer to its path.",
};
export const counts = (r: Report): Record<Outcome, number> => ({ Fed: r.fed, Stalled: r.stalled, Jammed: r.jammed, Lost: r.lost, Missed: r.missed });
/** Trials in which a piece did not get through, with what went wrong first. */
export const failures = (r: Report): { seed: number; outcome: Outcome; count: number }[] =>
  r.runs.flatMap((t) => {
    const bad = t.pieces.filter((p) => p.outcome !== "Fed");
    return bad.length ? [{ seed: t.seed, outcome: bad[0].outcome, count: bad.length }] : [];
  });

// --- Refusals ----------------------------------------------------------------------------

/** True for a refusal of the sketch itself, as opposed to something that went wrong in the app. */
export const refusal = (error: string) => /^(Error: )?E_BENCH /.test(error);
export const cancelled = (error: string) => error.includes("E_BENCH_CANCELLED");
/** The engine's sentence without its code, as a sentence, with its measurements in `units`. */
export function sentence(error: unknown, units?: UnitSystem): string {
  const plain = String(error instanceof Error ? error.message : error)
      .replace(/^(Error: )?(E_[A-Z_]+:? )?/, "")
      .replace(/^a trial stopped early because of a fault$/, "one try stopped because of a fault in the app. Test it again, or change the sketch a little first"),
    text = units ? inUnits(plain, units) : plain;
  return text ? text[0].toUpperCase() + text.slice(1) + (/[.!?]$/.test(text) ? "" : ".") : "Something went wrong.";
}
/** The parts a refusal names, so it can be shown next to them. */
export function blame(error: string, b: Sketch): Ref[] {
  const named = parts(b)
    .filter((r) => r.id)
    // "roller 1" must not match inside "roller 12", and the longest name wins.
    .filter((r) => new RegExp(`(^|[^\\w])${r.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\w])`).test(error));
  const longest = named.filter((r) => !named.some((o) => o.id.length > r.id.length && o.id.includes(r.id)));
  if (/feed|the piece|between pieces/i.test(error)) longest.unshift(FEED);
  if (/goal line/.test(error)) longest.unshift(GOAL);
  return longest;
}

// --- Comparing two reports ----------------------------------------------------------------

export type Better = "A" | "B" | "same" | "none";
export type Compared = { label: string; a: string; b: string; says: string; better: Better };
const share = (x: number) => `${Math.round(x * 100)}%`;
/** True when two ranges share any value. */
export const overlaps = (a: [number, number], b: [number, number]) => a[0] <= b[1] && b[0] <= a[1];
/**
 * The answer to "which got more pieces through". Two 95% ranges that overlap are no answer, and
 * it says so.
 */
export function verdict(a: Report, b: Report): { better: Better; title: string; body: string } {
  if (overlaps([a.low, a.high], [b.low, b.high]))
    return {
      better: "same",
      title: "No clear difference",
      body: `Design A got ${share(a.success)} through and design B ${share(b.success)}, but their 95% ranges overlap. This could be luck. Run more tries or make a bigger change.`,
    };
  const best = a.success > b.success ? "A" : "B";
  return { better: best, title: `Design ${best} got more pieces through`, body: `${share(a.success)} against ${share(b.success)}, and their 95% ranges do not overlap.` };
}
export function compare(a: Report, b: Report, units: UnitSystem): Compared[] {
  const row = (label: string, of: (r: Report) => Spread | undefined, kind: Kind, more: "faster" | "steeper", less = false): Compared[] => {
    const x = of(a),
      y = of(b);
    if (!x && !y) return [];
    const text = (s?: Spread) => (s ? show(s.median, kind, units) : "none");
    if (!x || !y) return [{ label, a: text(x), b: text(y), says: "nothing to compare", better: "none" }];
    if (overlaps([x.min, x.max], [y.min, y.max])) return [{ label, a: text(x), b: text(y), says: "overlap, no clear difference", better: "same" }];
    const first = x.median > y.median !== less ? "A" : "B";
    return [{ label, a: text(x), b: text(y), says: `${first} is ${more}`, better: more === "faster" ? first : "none" }];
  };
  const v = verdict(a, b);
  const amps = (r: Report) => Math.max(0, ...r.loads.map((l) => l.amps));
  return [
    { label: "Got through", a: share(a.success), b: share(b.success), says: v.better === "same" ? "ranges overlap, no clear difference" : `${v.better} got more through`, better: v.better },
    ...row("Time to feed", (r) => r.feed, "seconds", "faster", true),
    ...row("Exit speed", (r) => r.speed, "speed", "faster"),
    ...row("Exit angle", (r) => r.angle, "angle", "steeper"),
    { label: "Most squash", a: share(a.squash), b: share(b.squash), says: "worst case of each", better: "none" },
    { label: "Highest current", a: `${num(amps(a))} A`, b: `${num(amps(b))} A`, says: "worst case of each", better: "none" },
  ];
}
/** The parts that differ between two sketches, by name. */
export function differences(a: Sketch, b: Sketch): string[] {
  const text = (x: unknown) => JSON.stringify(x);
  const lists = ["rollers", "belts", "walls", "pivots"] as const;
  const out = lists.flatMap((k) => {
    const ids = [...new Set([...a[k], ...b[k]].map((x) => x.id))];
    return ids.flatMap((id) => {
      const [x, y] = [a[k].find((p) => p.id === id), b[k].find((p) => p.id === id)];
      return !x ? [`${id} added`] : !y ? [`${id} removed`] : text(x) === text(y) ? [] : [id];
    });
  });
  if (text(a.piece) !== text(b.piece)) out.push("the piece");
  if (text(a.feed) !== text(b.feed)) out.push("how pieces arrive");
  if (text(a.floor) !== text(b.floor)) out.push("the floor");
  if (a.width !== b.width) out.push("the width");
  if (text(a.goal) !== text(b.goal)) out.push("the goal line");
  if (a.side_friction !== b.side_friction || a.seconds !== b.seconds) out.push("the try settings");
  return out;
}

// --- Robot settings ------------------------------------------------------------------------

export const stageName: Record<Stage, string> = { Intake: "Intake", Feed: "Feeder", Shooter: "Shooter" };
export const stageDoes: Record<Stage, string> = {
  Intake: "Sets how often the robot picks a piece up, and how long that takes.",
  Feed: "Sets how long a piece takes from the intake to ready, and how often it jams.",
  Shooter: "Sets the exit speed and angle, and how much the speed varies.",
};
/** Fewest trials a robot setting may rest on (src/bench/report.rs FEWEST). */
export const FEWEST = 10;
const fields: Record<string, [string, Kind]> = {
  "/reliability/intake_success": ["Pieces the intake gets", "percent"],
  "/profile/pickup_ticks": ["Pickup time", "time"],
  "/equipment/transfer_ticks": ["Handoff time", "time"],
  "/reliability/transfer_delay": ["Extra handoff time", "time"],
  "/reliability/jam_chance": ["Chance of a jam", "percent"],
  "/reliability/jam_ticks": ["Time to clear a jam", "time"],
  "/profile/launch": ["Exit speed", "speed"],
  "/profile/elevation": ["Shot angle", "angle"],
  "/reliability/shot_speed_sd": ["Shot speed variation", "percent"],
};
export const findingName = (f: Pick<Finding, "field">) => fields[f.field]?.[0] ?? f.field.split("/").at(-1)!.replaceAll("_", " ");
/** A setting's value with its unit. Spreads are given as their middle and range. */
export function settingText(field: string, value: unknown, units: UnitSystem): string {
  if (value === undefined || value === null) return "not set";
  const kind = fields[field]?.[1] ?? "count";
  if (typeof value === "number") return show(value, kind, units).replace(" %", "%");
  const v = value as { Normal?: { mean: number; sd: number; min: number; max: number }; Fixed?: { value: number }; Uniform?: { min: number; max: number } };
  if (v.Fixed) return show(v.Fixed.value, kind, units);
  if (v.Uniform) return `${show(v.Uniform.min, kind, units)} to ${show(v.Uniform.max, kind, units)}`;
  if (v.Normal) return `${show(v.Normal.mean, kind, units)} on average, ${show(v.Normal.min, kind, units)} to ${show(v.Normal.max, kind, units)}`;
  return typeof value === "object" ? "a spread of values" : String(value);
}
/** What the robot has at a finding's field now. */
export const setting = (robot: Robot, field: string): unknown =>
  field.split("/").slice(1).reduce<unknown>((at, key) => (at && typeof at === "object" ? (at as Record<string, unknown>)[key] : undefined), robot);
