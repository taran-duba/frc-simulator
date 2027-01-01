// The strategic comparison workspace's data: record shapes as the core writes them
// (src/experiment.rs, src/experiment/sweep.rs, src/experiment/legacy.rs), the desktop job and
// library commands (docs/fidelity/experiment-jobs.md), and the pure wording, formatting and
// validation the workspace renders. Nothing here simulates or re-derives statistics: every
// mean, interval and verdict is read from the record the engine wrote.
import type { Advice, Robot, Season } from "./types";
import {
  changedFields,
  displayBounds,
  engineLanes,
  fidelityParameters,
  launchSpeed,
  parameters as webParameters,
  plan,
  planFidelity,
  text,
  unit,
  unitLabel,
  type Effective,
  type FidelityParameter,
  type Parameter,
  type ProfileParameter,
  type UnitSystem,
  powered,
} from "./parameters";
import { flush, fromSpec, merge, onField, presets, presetSpec, review, savedSpec, toSpec, type Archetype } from "./robots";
import { illegal } from "./limits";
import { current } from "./fidelity";

// --- Record shapes -----------------------------------------------------------------------

export type Kind = "SingleVariable" | "Archetype" | "Alliance" | "Sensitivity" | "Range";
/** What the levels say about the order of two designs (src/experiment/range.rs `Order`). */
export type Order = "Single" | "Holds" | "HoldsWhereClear" | "DependsOnExecution" | "NoClearDifference";
export type Verdict = "FavorsBaseline" | "FavorsVariant" | "NoDifference" | "Inconclusive";
export type RecordStatus = "Complete" | "Partial" | "Cancelled";
export type Inputs = "Nominal" | "Uncertain";
export type Describe = { n: number; mean: number; median: number; min: number; max: number; p10: number; p25: number; p75: number; p90: number; sd: number | null };
/** Paired statistics of variant minus baseline. `better`/`equal`/`worse` count seeds where B did better by the metric's direction. */
export type Paired = {
  n: number;
  mean: number;
  median: number;
  min: number;
  max: number;
  sd: number | null;
  t_critical: number | null;
  ci95: [number, number] | null;
  better: number;
  equal: number;
  worse: number;
  verdict: Verdict;
};
export type MetricSummary = { key: string; label: string; unit: string; higher_is_better: boolean; baseline: Describe | null; variant: Describe | null; paired: Paired | null };
export type Results = { wins: number; ties: number; losses: number };
export type Summary = {
  requested: number;
  pairs: number;
  seeds: number[];
  primary: string;
  verdict: Verdict;
  baseline_results: Results;
  variant_results: Results;
  limitations: string[];
  metrics: MetricSummary[];
};
export type RobotMetrics = {
  id: string;
  side: number;
  direct_points: number;
  points_per_minute: number;
  first_credit_s: number | null;
  pickups: number;
  releases: number;
  credited_entries: number;
  zero_point_entries: number;
  placements: number;
  climbs: number;
  failures: { intake_miss: number; feed_jam: number; placement_failed: number; climb_slip: number };
  final_inventory: number;
  auto: { completed_tick: number | null; missed_actions: number; stalled: boolean; timeout: boolean };
  points_by_phase: number[];
};
export type AllianceMetrics = {
  side: number;
  score: number;
  ranking_points: number;
  credited_entries: number;
  direct_points: number;
  debits: number;
  awards_from_opponent: number;
  other_points: number;
  points_by_phase: number[];
};
export type TrialMetrics = {
  ledger: string;
  ticks: number;
  events: number;
  score: [number, number];
  ranking: [number, number];
  robots: RobotMetrics[];
  alliances: AllianceMetrics[];
  margin: number;
  result: "Win" | "Tie" | "Loss";
};
export type Arm = "Baseline" | "Variant";
export type Trial = { seed: number; arm: Arm; config: string; error: string | null; metrics: TrialMetrics | null };
export type Change = { path: string; baseline: unknown; variant: unknown };
export type Constant = { key: string; text: string };
export type CalibrationRef = {
  id: string;
  hash: string;
  status: "Uncalibrated" | "Estimated" | "Partial" | "Calibrated";
  measured: number;
  fitted: number;
  estimated: number;
  defaults: number;
  synthetic?: boolean;
  fingerprint: string;
};
export type RobotProvenance = {
  index: number;
  id: string;
  side: number;
  inputs: Inputs;
  calibration: CalibrationRef | null;
  calibration_label: string;
  /** True when the robot's calibrated fields were edited after its profile was applied. Absent without calibration and in records written before it was recorded. */
  modified?: boolean;
  driver: string | null;
  role: string | null;
  control: string;
};
export type ParameterChange = { id: string; entered: number; baseline_effective: number; variant_effective: number; unit: string };
export type ExperimentRecord = {
  format: "fieldlab-experiment";
  version: number;
  status: RecordStatus;
  created: string | null;
  engine: { version: string; build: string | null };
  spec: {
    version: number;
    kind: PairKind;
    name: string;
    question: string;
    slot: number;
    baseline: { label: string; season: Season };
    variant: { label: string; season: Season };
    seeds: number[];
    parameter: ParameterChange | null;
  };
  changes: Change[];
  held_constant: Constant[];
  provenance: { inputs: Inputs; baseline: RobotProvenance[]; variant: RobotProvenance[] };
  trials: Trial[];
  failures: { seed: number; arm: Arm; error: string }[];
  summary: Summary;
  events?: unknown;
  hashes: { spec: string; baseline: string; variant: string; results: string };
  checksum: string;
};
export type SweepPoint = {
  entered: number;
  effective: number;
  config: string;
  trials: { seed: number; error: string | null; metrics: TrialMetrics | null }[];
  stats: Describe | null;
  paired: Paired | null;
};
export type SweepRecord = {
  format: "fieldlab-sweep";
  version: number;
  kind: "Sensitivity";
  status: RecordStatus;
  created: string | null;
  engine: { version: string; build: string | null };
  spec: { version: number; name: string; question: string; season: Season; slot: number; parameter: string; values: number[]; seeds: number[]; metric: string };
  parameter: { id: string; label: string; kind: string; unit: string; note: string; robot: string; current: number };
  inputs: Inputs;
  provenance: RobotProvenance[];
  points: SweepPoint[];
  analysis: {
    metric: string;
    higher_is_better: boolean;
    matched: number;
    gains: { from: number; to: number; change: number; per_unit: number }[];
    best: number | null;
    diminishing_returns: boolean;
    reversal: boolean;
    notes: string[];
  };
  failures: { entered: number; seed: number; error: string }[];
  limitations: string[];
  hashes: { spec: string; season: string; results: string };
  checksum: string;
};
/** A version 1 single-seed comparison as the core converts it for display (`legacy` is always true). */
export type LegacyRecord = {
  version: 1;
  legacy: true;
  mode: string;
  build: string | null;
  slot: number;
  robot: string;
  seed: number;
  parameter: { key: string; id: string; label: string; unit: string; baseline: number; variant: number; baseline_raw: number; variant_raw: number };
  notes: string[];
  changes: Change[];
  trials: Trial[];
  summary: Summary;
};
export type LevelInfo = { id: string; label: string; basis: string };
export type RangePoints = { stats: Describe; ci95: [number, number] | null; values: number[] };
export type RangeLevel = { level: LevelInfo & { pace: number[] | null; driver: object | null }; baseline: RangePoints; variant: RangePoints | null; paired: Paired | null };
/** One or two designs played as designed and at each driver preset, on the same seeds. */
export type RangeRecord = {
  format: "fieldlab-range";
  version: number;
  status: RecordStatus;
  created: string | null;
  engine: { version: string; build: string | null };
  spec: { name: string; question: string; slot: number; baseline: Season; variant: Season | null; labels: string[]; seeds: number[] };
  /** What each design is called; the second is empty for one design. */
  robot: [string, string];
  /** The seeds finished at every level. */
  seeds: number[];
  metric: string;
  levels: RangeLevel[];
  range: { design: string; low: number; low_level: string; high: number; high_level: string; designed: number }[];
  order: Order;
  statements: string[];
  limitations: string[];
  checksum: string;
};
export type AnyRecord = ExperimentRecord | SweepRecord | RangeRecord | LegacyRecord;
/** `experiment_open` reply. `name` is the display name, which rename may have changed. */
export type Opened = { id: string; name: string; format: string; kind: Kind; legacy: boolean; verified: boolean; record: AnyRecord; original?: unknown; /** What the run's own matches showed about the game. Absent on imports and older records. */ advice?: { matches: number; found: Advice[] } };
export type Row = {
  id: string;
  name: string;
  format: "fieldlab-experiment" | "fieldlab-sweep" | "fieldlab-range" | "comparison-v1";
  kind: Kind;
  legacy: boolean;
  question: string;
  created: string | null;
  saved: string;
  status: RecordStatus;
  seeds: number;
  covered: number;
  primary: string;
  verdict: Verdict | null;
  best: number | null;
  /** Another value shares the best mean, so no value is best (desktop/src/experiment/store.rs). Absent when false. */
  best_shared?: boolean;
  /** Ranges only. */
  order?: Order;
  inputs: Inputs | null;
  /** The run that saved this record. Absent on imports and older records. */
  run?: string;
  sha256: string;
  bytes: number;
};
export type Damaged = { id: string; damaged: true; saved: string; bytes: number; error: string };
export type ListEntry = Row | Damaged;
export type JobState = "queued" | "running" | "complete" | "cancelled" | "failed";
export type JobStatus = {
  /** Names the job in this session only; starts over at the next launch. */
  job: string;
  /** Unique across launches; the saved record's row carries it too. */
  run?: string;
  state: JobState;
  kind: Kind;
  name: string;
  completed: number;
  total: number;
  threads: number;
  elapsed_s: number;
  cancel_requested: boolean;
  failures: { seed: number; arm: Arm | null; error: string }[];
  partial: Summary | null;
  record: Row | null;
  record_status: RecordStatus | null;
  message: string | null;
  plan?: Plan;
};
/** Kinds that compare two arms on one spec. */
export type PairKind = Exclude<Kind, "Sensitivity" | "Range">;
export type Plan =
  | { kind: "Range"; name: string; question: string; slot: number; seeds: number[]; trials: number; labels: string[]; levels: LevelInfo[]; primary: string; threads?: number }
  | {
      kind: PairKind;
      name: string;
      question: string;
      slot: number;
      seeds: number[];
      trials: number;
      labels: [string, string];
      parameter: ParameterChange | null;
      changes: Change[];
      held_constant: Constant[];
      primary: string;
      threads?: number;
    }
  | { kind: "Sensitivity"; name: string; question: string; slot: number; seeds: number[]; trials: number; parameter: string; values: number[]; effective: number[]; primary: string; threads?: number };

export const isSweep = (r: AnyRecord): r is SweepRecord => (r as SweepRecord).format === "fieldlab-sweep";
export const isRange = (r: AnyRecord): r is RangeRecord => (r as RangeRecord).format === "fieldlab-range";
export const isLegacy = (r: AnyRecord): r is LegacyRecord => (r as LegacyRecord).legacy === true;
export const isDamaged = (e: ListEntry): e is Damaged => (e as Damaged).damaged === true;

// --- Words -------------------------------------------------------------------------------

export const kindLabel: Record<Kind, string> = {
  SingleVariable: "One setting",
  Archetype: "Two robots",
  Alliance: "Alliance",
  Sensitivity: "Sensitivity sweep",
  Range: "Driver range",
};
/** What each kind of experiment controls, and what it cannot tell you. One line each. */
export const kindHelp: Record<Kind, string> = {
  SingleVariable:
    "Changes one setting on the focus robot and keeps everything else. It cannot tell you about anything you did not change, or how a real robot built that way would perform.",
  Archetype:
    "Plays two whole builds in the same spot, with the same partners and opponents. Many settings change at once, so it can say which build did better here, not which part made the difference.",
  Alliance:
    "Changes the builds or bot roles of several robots. It shows how the score margin moved, not which single change mattered or how real teams would play.",
  Sensitivity:
    "Runs one setting at several values, each compared with the first. It shows where the result stops responding in this model, not the best value for a real robot.",
  Range:
    "Plays one or two robots as designed, then with an elite, an experienced and a developing driver. It shows how much the points depend on the driver. The driver levels are estimates, not measured from real drivers.",
};
const LEVEL_NAMES: Record<string, string> = {
  designed: "As designed",
  elite: "With an elite driver",
  experienced: "With an experienced driver",
  developing: "With a developing driver",
};
/** An execution level in a sentence. One this version does not know keeps the engine's label. */
export const levelName = (l: Pick<LevelInfo, "id" | "label">) => LEVEL_NAMES[l.id] ?? l.label;
export const orderLabel: Record<Order, string> = {
  Single: "one robot",
  Holds: "same robot ahead at every level",
  HoldsWhereClear: "same robot ahead wherever it is clear",
  DependsOnExecution: "depends on the driver",
  NoClearDifference: "no clear difference",
};
export const SEED_PRESETS = [5, 10, 30] as const;
export const SEED_NOTE =
  "5 seeds is a quick look. A direction from 5 or 10 seeds is provisional; 30 seeds gives a steadier interval. In a full match the other robots add most of the luck: use 30 there, and read the robot's own points before the match score.";
/** Shown wherever a rate, a count of simulated wins or a share of seeds appears. */
export const SIMULATED_NOTE =
  "Simulated outcomes under this model with these inputs, not probabilities of real match outcomes.";
/** Sweeps never take more values than the core allows (src/experiment/sweep.rs). */
export const MAX_SWEEP_VALUES = 9;
export const MIN_SWEEP_VALUES = 2;
/** The verdict rule gives no direction below this many pairs (stats::MIN_DIRECTION_N). */
export const MIN_DIRECTION = 5;
export const MAX_QUESTION = 500;

export const statusLabel: Record<RecordStatus, string> = { Complete: "Complete", Partial: "Partial", Cancelled: "Cancelled" };
export const inputsLabel: Record<Inputs, string> = {
  // Nominal only means no reliability block and no driver profile (src/experiment.rs
  // robot_provenance); a bot's steering noise and the shot spread still differ per seed (web-5).
  Nominal: "Nominal: no mechanism reliability or driver profile is set, so mechanisms never fail; bot steering noise and shot spread still vary from seed to seed",
  // The core labels a robot Uncertain when it carries reliability or driver settings
  // (src/experiment.rs robot_provenance), and the engine simulates them
  // (docs/fidelity/reliability.md, docs/fidelity/driver-bots.md).
  Uncertain:
    "Uncertain: at least one robot carries reliability or driver settings. The engine simulates them as seeded mechanism failures, shot scatter and driver variation, so results vary from seed to seed beyond the nominal model. They are only as good as their source: uncalibrated values are illustrative, not measurements",
};
export const verdictLabel: Record<Verdict, string> = {
  FavorsBaseline: "Favors A",
  FavorsVariant: "Favors B",
  NoDifference: "No difference",
  Inconclusive: "Inconclusive",
};

// --- Numbers -----------------------------------------------------------------------------

const MINUS = "−";
/** About three significant figures, trailing zeros dropped, a true minus sign. */
export function num(v: number): string {
  if (!Number.isFinite(v)) return "—";
  const a = Math.abs(v),
    d = a >= 100 || Number.isInteger(v) ? 0 : a >= 10 ? 1 : a >= 1 ? 2 : 3,
    s = v.toFixed(d).replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
  return s === "-0" ? "0" : s.replace("-", MINUS);
}
/** A difference with its sign: "+60", "−4.8", "0". */
export const signed = (v: number) => (v > 0 && num(v) !== "0" ? "+" : "") + num(v);
/** Display text for a core unit string. Counts and ratios have none. */
export function unitText(u: string): string {
  return ({ count: "", "1": "", probability: "", fraction: "", "m/s^2": "m/s²", "rad/s": "rad/s", "rad/s^2": "rad/s²" } as Record<string, string>)[u] ?? u;
}
export const withUnit = (v: string, u: string) => (unitText(u) ? `${v} ${unitText(u)}` : v);
/** "+48 to +72 points", or the reason there is no interval. */
export function interval(ci: [number, number] | null | undefined, u: string): string {
  if (!ci) return "no interval (needs at least 2 seeds)";
  return withUnit(`${signed(ci[0])} to ${signed(ci[1])}`, u);
}

// --- Metrics -----------------------------------------------------------------------------

const own = (t: TrialMetrics, s: number) => t.alliances[t.robots[s].side];
const other = (t: TrialMetrics, s: number) => t.alliances[1 - t.robots[s].side];
/** The value of a summarized metric in one trial, as src/experiment/metrics.rs reads it. */
export const metricValue: Record<string, (t: TrialMetrics, slot: number) => number | null> = {
  "focus.direct_points": (t, s) => t.robots[s].direct_points,
  "focus.points_per_minute": (t, s) => t.robots[s].points_per_minute,
  "focus.first_credit_s": (t, s) => t.robots[s].first_credit_s,
  "focus.pickups": (t, s) => t.robots[s].pickups,
  "focus.releases": (t, s) => t.robots[s].releases,
  "focus.credited_entries": (t, s) => t.robots[s].credited_entries,
  "focus.zero_point_entries": (t, s) => t.robots[s].zero_point_entries,
  "focus.placements": (t, s) => t.robots[s].placements,
  "focus.climbs": (t, s) => t.robots[s].climbs,
  "focus.failures": (t, s) => {
    const f = t.robots[s].failures;
    return f.intake_miss + f.feed_jam + f.placement_failed + f.climb_slip;
  },
  "focus.final_inventory": (t, s) => t.robots[s].final_inventory,
  "focus.auto_completed_s": (t, s) => (t.robots[s].auto.completed_tick === null ? null : t.robots[s].auto.completed_tick! / 100),
  "focus.auto_missed": (t, s) => t.robots[s].auto.missed_actions,
  "alliance.score": (t, s) => own(t, s).score,
  "alliance.ranking_points": (t, s) => own(t, s).ranking_points,
  "alliance.credited_entries": (t, s) => own(t, s).credited_entries,
  "alliance.debits": (t, s) => own(t, s).debits,
  "alliance.awards_to_opponent": (t, s) => other(t, s).awards_from_opponent,
  "opponent.score": (t, s) => other(t, s).score,
  "match.margin": (t) => t.margin,
};
/** Labels of the summarized metrics, as src/experiment/metrics.rs names them. */
export const metricLabels: Record<string, string> = {
  "focus.direct_points": "Direct points",
  "focus.points_per_minute": "Direct points per minute",
  "focus.first_credit_s": "Time to first credit",
  "focus.pickups": "Pickups",
  "focus.releases": "Releases",
  "focus.credited_entries": "Credited entries",
  "focus.zero_point_entries": "Zero-point entries",
  "focus.placements": "Placements",
  "focus.climbs": "Climbs",
  "focus.failures": "Mechanism failures",
  "focus.final_inventory": "Pieces left in the robot",
  "focus.auto_completed_s": "Autonomous route time",
  "focus.auto_missed": "Missed autonomous actions",
  "alliance.score": "Alliance score",
  "alliance.ranking_points": "Alliance ranking points",
  "alliance.credited_entries": "Alliance credited entries",
  "alliance.debits": "Alliance penalties and debits",
  "alliance.awards_to_opponent": "Points given to the opponent by fouls",
  "opponent.score": "Opponent score",
  "match.margin": "Score margin",
};
/**
 * What a metric counts where its label alone could mislead. Shown with the metric in the
 * experiment views; the record's own label is kept as written.
 */
export const metricNotes: Record<string, string> = {
  // src/experiment/metrics.rs keeps the definition stored records were made with (legacy-3).
  "focus.zero_point_entries":
    "Scoreless entries into either alliance's target. Match Results counts only this alliance's targets as zero-point entries and lists entries into the opponent's target as own-goal entries.",
  "focus.first_credit_s": "Absent in a match where the robot never scored, so the mean covers only the seeds where it scored in both A and B.",
  "focus.auto_completed_s": "Absent in a match where the route did not finish, so the mean covers only the seeds where it finished in both A and B.",
};
/**
 * Units of the summarized metrics, as src/experiment/metrics.rs gives them. Sweep records carry
 * only the metric key, so the sweep table reads the unit here. A test checks every entry
 * against the units the core wrote into the fixture records.
 */
export const metricUnits: Record<string, string> = {
  "focus.direct_points": "points",
  "focus.points_per_minute": "points/min",
  "focus.first_credit_s": "s",
  "focus.pickups": "pieces",
  "focus.releases": "pieces",
  "focus.credited_entries": "pieces",
  "focus.zero_point_entries": "pieces",
  "focus.placements": "pieces",
  "focus.climbs": "count",
  "focus.failures": "events",
  "focus.final_inventory": "pieces",
  "focus.auto_completed_s": "s",
  "focus.auto_missed": "count",
  "alliance.score": "points",
  "alliance.ranking_points": "points",
  "alliance.credited_entries": "pieces",
  "alliance.debits": "points",
  "alliance.awards_to_opponent": "points",
  "opponent.score": "points",
  "match.margin": "points",
};
/** Metrics a sweep can be summarized by, with the labels the core gives them. */
export const sweepMetrics: { key: string; label: string }[] = [
  { key: "focus.direct_points", label: "Focus robot direct points" },
  { key: "focus.credited_entries", label: "Focus robot credited entries" },
  { key: "focus.pickups", label: "Focus robot pickups" },
  { key: "alliance.score", label: "Alliance score" },
  { key: "alliance.ranking_points", label: "Alliance ranking points" },
  { key: "match.margin", label: "Score margin" },
];
/**
 * The sweep's best value when its mean is strictly better than every other value's, as
 * src/experiment/sweep.rs `unique_best` reads it: null on a tie for the best mean (experiment-7).
 */
export function bestOf(r: Pick<SweepRecord, "analysis" | "points">): number | null {
  // The record's field names the first of several tied values by convention (the core keeps
  // that rule so stored records verify); a tie names no value here.
  const best = r.analysis.best;
  if (best === null) return null;
  const sign = r.analysis.higher_is_better ? 1 : -1,
    means = r.points.flatMap((p) => (p.stats ? [{ v: p.effective, m: p.stats.mean }] : [])),
    top = means.find((x) => x.v === best);
  return top && means.every((x) => x.v === best || (top.m - x.m) * sign > 0) ? best : null;
}
export type SeedDifference = { seed: number; a: number; b: number; d: number };
/** Variant minus baseline for each seed where both arms produced the metric. */
export function seedDifferences(trials: Trial[], slot: number, key: string): SeedDifference[] {
  const read = metricValue[key];
  if (!read) return [];
  const bySeed = new Map<number, { a?: number | null; b?: number | null }>();
  for (const t of trials) {
    if (!t.metrics) continue;
    const v = read(t.metrics, slot),
      e = bySeed.get(t.seed) ?? {};
    if (t.arm === "Baseline") e.a = v;
    else e.b = v;
    bySeed.set(t.seed, e);
  }
  return [...bySeed.entries()]
    .filter(([, e]) => typeof e.a === "number" && typeof e.b === "number" && Number.isFinite(e.a) && Number.isFinite(e.b))
    .map(([seed, e]) => ({ seed, a: e.a as number, b: e.b as number, d: (e.b as number) - (e.a as number) }))
    .sort((x, y) => x.seed - y.seed);
}

// --- Verdicts ----------------------------------------------------------------------------

export type Coverage = { status: RecordStatus | "Running"; requested: number; pairs: number; failed?: number };
export type Headline = { verdict: Verdict; conclusive: boolean; title: string; body: string[]; next: string | null };
/**
 * The headline for one metric, worded by its verdict. A direction is always stated with its
 * interval and its seed count; an inconclusive result gets the same weight and a next step.
 */
export function headline(m: Pick<MetricSummary, "label" | "unit" | "higher_is_better" | "paired">, verdict: Verdict, cov: Coverage, labels: [string, string] = ["A", "B"]): Headline {
  const p = m.paired,
    n = p?.n ?? 0,
    what = m.label.toLowerCase(),
    body: string[] = [];
  const prefix = cov.status === "Running" ? "So far · " : cov.status === "Partial" ? "Partial · " : cov.status === "Cancelled" ? "Cancelled · " : "";
  const scope =
    cov.status === "Running"
      ? `Still running: ${cov.pairs} of ${cov.requested} seeds have finished in both arms. These numbers will change.`
      : cov.status === "Partial"
        ? `Partial result: the statistics cover ${cov.pairs} of ${cov.requested} requested seeds${cov.failed ? ` (${cov.failed} ${cov.failed === 1 ? "trial" : "trials"} failed)` : ""}. Dropping failed seeds can bias a comparison.`
        : cov.status === "Cancelled"
          ? `Cancelled: the statistics cover ${cov.pairs} of ${cov.requested} requested seeds. Run it to completion before relying on it.`
          : null;
  if (scope) body.push(scope);
  const diff = p ? `B − A averaged ${withUnit(signed(p.mean), m.unit)} per match, 95% interval ${interval(p.ci95, m.unit)}, over ${n} paired ${n === 1 ? "seed" : "seeds"}.` : "";
  const counts = p ? `B did better on ${p.better}, the same on ${p.equal} and worse on ${p.worse} of ${n} seeds, by this metric's direction (${m.higher_is_better ? "higher" : "lower"} is better).` : "";
  let title: string,
    next: string | null = null;
  switch (verdict) {
    case "FavorsVariant":
    case "FavorsBaseline": {
      const side = verdict === "FavorsVariant" ? labels[1] : labels[0];
      title = `${prefix}${m.label}: favors ${side}`;
      body.push(diff, counts);
      if (n < 30 || cov.status !== "Complete")
        next = `Provisional: a direction from ${n} ${n === 1 ? "seed" : "seeds"} can reverse with more. Run 30 seeds before acting on it.`;
      break;
    }
    case "NoDifference":
      title = `${prefix}${m.label}: no difference`;
      body.push(`Every one of the ${n} seeds gave exactly the same ${what} in A and B. In this model the change does not reach this metric.`);
      next = "Check that the change matters for this robot's job, or read a metric it should move.";
      break;
    default:
      title = `${prefix}${m.label}: inconclusive`;
      if (!p) {
        body.push(`No seed produced ${what} in both A and B, so there is nothing to compare.`);
        next = "Read another metric, or check the failed trials.";
      } else if (!p.ci95) {
        body.push(`One seed has no spread and no interval, so it cannot show a difference in ${what}.`);
        next = "Run 5 seeds for a quick look, or 10 or 30 for a steadier interval.";
      } else if (n < MIN_DIRECTION) {
        body.push(diff, `Fewer than ${MIN_DIRECTION} seeds never give a direction, whatever the interval.`);
        next = "Run 10 or 30 seeds.";
      } else {
        // An interval that includes zero does not show that the arms are alike: it allows every
        // difference inside it. Say how large, in the metric's direction (experiment-4).
        const [low, high] = p.ci95,
          worse = m.higher_is_better ? -low : high,
          better = m.higher_is_better ? high : -low,
          size = (v: number) => withUnit(num(Math.max(0, v)), m.unit),
          allows = `anywhere from ${size(worse)} worse to ${size(better)} better`;
        body.push(
          diff,
          `The interval includes zero, so these ${n} seeds cannot tell A and B apart on ${what}. That is a valid answer: inside this model the difference is smaller than the seed-to-seed noise. This does not show that A and B are alike: the data are consistent with B ${allows} than A per match.`,
        );
        next =
          n < 30
            ? "Run 30 seeds to narrow the interval."
            : `Even with 30 seeds the difference is smaller than the noise, but B could still be ${allows}. Only if a difference as large as ${size(Math.max(worse, better))} either way would not matter to the team can A and B be treated as alike on this metric; otherwise test a larger change.`;
      }
  }
  return { verdict, conclusive: verdict === "FavorsBaseline" || verdict === "FavorsVariant", title, body: body.filter(Boolean), next };
}
/** The headline metric of a record or a running job's partial summary. */
export function primaryOf(s: Summary): MetricSummary | undefined {
  return s.metrics.find((m) => m.key === s.primary);
}
export function coverage(r: ExperimentRecord | LegacyRecord): Coverage {
  const failed = isLegacy(r) ? 0 : r.failures.length;
  return { status: isLegacy(r) ? "Complete" : r.status, requested: r.summary.requested, pairs: r.summary.pairs, failed };
}

// --- Diff, provenance --------------------------------------------------------------------

export type ChangeRow = { robot: string | null; field: string; a: string; b: string };
const show = (v: unknown) => (v === null || v === undefined ? "absent" : typeof v === "string" ? v : JSON.stringify(v));
/** One row per changed field, named by robot id when the path is under a robot. Nothing is dropped. */
export function changeRows(changes: Change[], season: Season): ChangeRow[] {
  return changes.map((c) => {
    const m = /^\/robots\/(\d+)\/(.*)$/.exec(c.path),
      robot = m ? (season.robots[Number(m[1])]?.id ?? `robot ${m[1]}`) : null;
    return { robot, field: m ? m[2] : c.path.replace(/^\//, ""), a: show(c.baseline), b: show(c.variant) };
  });
}
/** Where a robot's numbers came from: measured, fitted, estimated or default. */
export function valuesSource(p: RobotProvenance): string {
  const c = p.calibration;
  if (!c) return "Default: uncalibrated builder values";
  const parts = [`${c.measured} measured`, `${c.fitted} fitted`, `${c.estimated} estimated`, `${c.defaults} default`];
  return `${c.status} calibration ${c.id}${c.synthetic ? " (synthetic data)" : ""}${p.modified ? ", modified since calibration" : ""}: ${parts.join(", ")}`;
}
export const inputsShort = (i: Inputs) => (i === "Nominal" ? "Nominal" : "Uncertain");

// --- Parameters the workspace offers -----------------------------------------------------

/**
 * Web parameters (web/parameters.ts) of the original list and the core parameter id each one is
 * sent as. The units match: both sides use SI, pieces per second and seconds. The intake batch
 * has no core parameter; it is changed through a robot archetype instead. The fidelity
 * parameters and launch speed use the core ids themselves.
 */
export const coreId: Record<string, string> = {
  capacity: "capacity",
  speed: "speed",
  accel: "accel",
  yaw_rate: "yaw_rate",
  grip: "grip",
  mass: "mass",
  shot_rate: "shot_rate",
  lanes: "lanes",
  intake_rate: "intake_rate",
  handoff: "transfer_time",
  arm_time: "arm_time",
};
/** A setting the workspace can vary: an engine-field parameter, a fidelity parameter or launch speed. */
export type Setting = Parameter | FidelityParameter | ProfileParameter;
const isFidelity = (p: Setting): p is FidelityParameter | ProfileParameter => "owns" in p;
/** Groups of the picker, in order. */
export type SettingGroup = "Robot" | "Drivetrain response" | "Mechanism reliability" | "Bot and driver";
export function groupOf(p: Setting): SettingGroup {
  if (!isFidelity(p) || p.block === "profile" || p.block === "equipment") return p.id === "spinup" ? "Mechanism reliability" : "Robot";
  return p.block === "drivetrain" ? "Drivetrain response" : p.block === "reliability" ? "Mechanism reliability" : "Bot and driver";
}
/**
 * Every setting the workspace offers, one per core parameter: the original list (with the lane
 * count as the engine varies it), then every fidelity parameter and launch speed. The vocabulary
 * section of tests/fixtures/parameters.json pins them against the core (web/vocabulary.test.ts).
 */
export const offered = (): Setting[] => [
  ...webParameters.filter((p) => p.id in coreId).map((p) => (p.id === "lanes" ? engineLanes : p)),
  ...fidelityParameters,
  launchSpeed,
];
const GROUPS: SettingGroup[] = ["Robot", "Drivetrain response", "Mechanism reliability", "Bot and driver"];
/**
 * The picker's options for a robot, by group: each setting with its unit in the viewer's units,
 * switched off with the reason when the robot cannot use it.
 */
export function parameterOptions(r: Robot, units: UnitSystem): { group: SettingGroup; options: { id: string; label: string; disabled: boolean }[] }[] {
  return GROUPS.map((group) => ({
    group,
    options: offered()
      .filter((p) => groupOf(p) === group)
      .map((p) => {
        const can = p.available(r),
          u = unitLabel(p, units);
        return { id: p.id, label: p.label + (u ? ` (${u})` : "") + (can.ok ? "" : ` · ${can.reason}`), disabled: !can.ok };
      }),
  }));
}
/** The core parameter id a setting is sent as. */
export const coreIdOf = (p: Setting) => (isFidelity(p) ? p.id : coreId[p.id]);
/** The offered setting with this web id. */
export const setting = (id: string) => offered().find((p) => p.id === id);
/** The web parameter for a core id, for display in the viewer's units. */
export const forCore = (id: string) => offered().find((p) => coreIdOf(p) === id);
/** A stored parameter value in the viewer's units, or the core unit when the web has no definition. */
export function parameterText(id: string, value: number, coreUnit: string, units: UnitSystem): string {
  const p = forCore(id);
  return p ? text(p, value, units) : withUnit(num(value), coreUnit);
}
/** What A runs: the stored value, or what the engine runs when the field is absent (never NaN). */
export const baselineOf = (p: Setting, r: Robot) => (isFidelity(p) ? p.baseline(r) : p.read(r));
/** What else a change of this setting on this robot changes, when something does. */
export const caveatOf = (p: Setting, r: Robot) => (isFidelity(p) ? p.caveat(r) : null);
export type Planned = { ok: true; value: number; robot: Robot; effective: Effective } | { ok: false; reason: string };
/** Checks one value in display units, as the engine will: availability, range, quantization, no-op. */
export function planFor(p: Setting, r: Robot, entered: number, u: UnitSystem): Planned {
  const planned = isFidelity(p) ? planFidelity(p, r, entered, u) : plan(p, r, entered, u);
  // On an unprofiled bot, the absent value of a driver field written explicitly would still
  // switch on the profiled behaviour (as the core's E_NOCHANGE says): name that, not "the same".
  if (!planned.ok && caveatOf(p, r) && /already (runs|uses)/.test(planned.reason))
    return { ok: false, reason: planned.reason + " Writing it would only switch on the profiled bot behaviour, which is not this setting; compare that with a robot build (Archetype) instead." };
  return planned;
}
/** The stored fields a value would move, with A's and B's stored values. Fidelity fields are named by their place in the robot. */
export function movedFields(p: Setting, r: Robot, base: number): { field: string; a: unknown; b: unknown }[] {
  if (!isFidelity(p)) return changedFields(r, p.write(r, base));
  const before = (pointer: string) => pointer.split("/").slice(1).reduce<unknown>((o, k) => (o as Record<string, unknown> | undefined)?.[k], r);
  return Object.entries(p.changes(r, base)).map(([pointer, b]) => ({ field: pointer.slice(1).replace("/", "."), a: before(pointer), b }));
}
/**
 * The arm labels of an experiment in the viewer's units. A single-variable record's labels are
 * written by the core in its own units ("A: 3.4 m/s"), so they are rebuilt from the structured
 * parameter fields; any other label is kept as recorded. The record itself is never changed.
 */
export function armLabels(spec: { baseline?: { label: string }; variant?: { label: string }; labels?: [string, string]; parameter: ParameterChange | null }, units: UnitSystem): [string, string] {
  const recorded: [string, string] = spec.labels ?? [spec.baseline?.label ?? "A", spec.variant?.label ?? "B"];
  const p = spec.parameter;
  if (!p || !forCore(p.id)) return recorded;
  const ours = (side: string, label: string, v: number) => (label.startsWith(side + ": ") ? `${side}: ${parameterText(p.id, v, p.unit, units)}` : label);
  return [ours("A", recorded[0], p.baseline_effective), ours("B", recorded[1], p.variant_effective)];
}

// --- Mechanism failures ----------------------------------------------------------------------

export const FAILURE_KINDS = ["intake_miss", "feed_jam", "placement_failed", "climb_slip"] as const;
export type FailureKind = (typeof FAILURE_KINDS)[number];
export const failureLabels: Record<FailureKind, string> = {
  intake_miss: "Intake misses",
  feed_jam: "Feed jams",
  placement_failed: "Failed placements",
  climb_slip: "Climb slips",
};
export type FailureCounts = Record<FailureKind, number>;
export type FailureRow = { id: string; side: number; a: FailureCounts | null; b: FailureCounts | null };
const noFailures = (): FailureCounts => ({ intake_miss: 0, feed_jam: 0, placement_failed: 0, climb_slip: 0 });
/** Mean failure events per match of each robot in each arm, from the per-trial metrics the core stored. */
export function failureRows(trials: { arm?: Arm; metrics: TrialMetrics | null }[]): FailureRow[] {
  const sums = new Map<string, { side: number; a: FailureCounts; b: FailureCounts }>(),
    n = { a: 0, b: 0 };
  for (const t of trials) {
    if (!t.metrics) continue;
    const arm = t.arm === "Variant" ? "b" : "a";
    n[arm]++;
    for (const robot of t.metrics.robots) {
      const row = sums.get(robot.id) ?? { side: robot.side, a: noFailures(), b: noFailures() };
      for (const k of FAILURE_KINDS) row[arm][k] += robot.failures[k];
      sums.set(robot.id, row);
    }
  }
  const mean = (c: FailureCounts, count: number) => (count ? (Object.fromEntries(FAILURE_KINDS.map((k) => [k, c[k] / count])) as FailureCounts) : null);
  return [...sums.entries()].map(([id, r]) => ({ id, side: r.side, a: mean(r.a, n.a), b: mean(r.b, n.b) }));
}
/** True when any robot failed anything in any trial. */
export const anyFailures = (rows: FailureRow[]) => rows.some((r) => FAILURE_KINDS.some((k) => (r.a?.[k] ?? 0) > 0 || (r.b?.[k] ?? 0) > 0));

// --- Variant robots (archetype and alliance) ---------------------------------------------

export type Source = { key: string; label: string; group: "Famous robots" | "Saved builds" | "Other robots here"; /** The first limit of this game the robot breaks. */ illegal?: string };
/** The parts of a season that decide whether a robot is legal in it. */
export type Rules = Pick<Season, "robot_limits" | "manual"> & Partial<Pick<Season, "field">>;
/** Robots a slot can be rebuilt as: library robots, builds saved in the builder, the project's other robots. */
export function sources(robots: Robot[], saved: Archetype[], slot: number, season?: Rules, units: UnitSystem = "metric"): Source[] {
  const all: Source[] = [
    ...presets.map((p) => ({ key: "library:" + p.id, label: `${p.team} ${p.name} (${p.year}) · library estimates`, group: "Famous robots" as const })),
    ...saved.map((a) => ({ key: "saved:" + a.name, label: a.name, group: "Saved builds" as const })),
    ...robots.flatMap((r, i) => (i === slot ? [] : [{ key: "robot:" + i, label: `${r.id}'s build`, group: "Other robots here" as const }])),
  ];
  if (!season?.robot_limits) return all;
  return all.map((s) => {
    const made = rebuild(robots, saved, slot, s.key, units, season),
      broken = made && illegal(season.robot_limits, made.robot, units)[0];
    return broken ? { ...s, label: `${s.label} · not legal here (${/\(([^()]*)\)\.$/.exec(broken)?.[1]})`, illegal: broken } : s;
  });
}
/** Short name of a source for titles and columns. */
export function sourceName(robots: Robot[], key: string): string {
  const id = key.slice(key.indexOf(":") + 1),
    p = key.startsWith("library:") ? presets.find((x) => x.id === id) : undefined;
  return p ? `${p.team} ${p.name}` : key.startsWith("robot:") ? `${robots[Number(id)]?.id}'s build` : id;
}
const RUNS = { Solo: " · alone", Full: " · full match" } as const;
/** The jobs a checked request starts, in order: a two-robot comparison names its field, and Both is two jobs. */
export function runsOf(request: StartRequest, field: Form["field"]): StartRequest[] {
  if (request.kind !== "Archetype") return [request];
  return (field === "Both" ? (["Solo", "Full"] as const) : [field]).map((x) => ({ ...request, field: x, name: String(request.name).slice(0, 100) + RUNS[x] }));
}
/** The name the other half of a Both run is saved under, and which field this one has. */
export function otherHalf(name: string): { name: string; field: "Solo" | "Full" } | null {
  const field = (["Solo", "Full"] as const).find((x) => name.endsWith(RUNS[x]));
  return field ? { field, name: name.slice(0, -RUNS[field].length) + RUNS[field === "Solo" ? "Full" : "Solo"] } : null;
}
/** The saved other half of `opened`, the one nearest in time when a comparison was repeated. */
export function siblingOf(rows: ListEntry[], opened: { id: string; name: string }): string | null {
  const other = otherHalf(opened.name),
    when = (id: string) => Date.parse(rows.find((r) => r.id === id)?.saved ?? "") || 0,
    far = (r: ListEntry) => Math.abs(when(r.id) - when(opened.id));
  return rows.filter((r) => !isDamaged(r) && r.name === other?.name).sort((a, b) => far(a) - far(b))[0]?.id ?? null;
}
/**
 * What a rebuilt robot keeps from the slot that the build does not describe: its force-limited
 * drivetrain, reliability, driver profile, calibration reference and shooter spin-up. Each is
 * named, since B then runs the build's mechanisms with A's settings for these (web-2).
 */
export function keptBlocks(r: Robot, built: Robot, u: UnitSystem = "metric"): string[] {
  const notes: string[] = [];
  const d = r.drivetrain;
  if (d)
    notes.push(
      `${r.id} keeps its force-limited drivetrain (${d.accel_curve ? "a fitted acceleration curve" : `peak force ${num(d.max_force)} N`} with ${r.id}'s settings), so B accelerates by that model, not by the build's acceleration of ${text({ kind: "accel" }, Number(built.profile.accel), u)}.`,
    );
  if (powered(r) && JSON.stringify(built.power) === JSON.stringify(r.power)) notes.push(`${r.id} keeps its battery and motors, which were not set for this build.`);
  if (r.reliability) notes.push(`${r.id} keeps its mechanism reliability settings, which were not set for the build's mechanisms.`);
  if (r.driver) notes.push(`${r.id} keeps its driver profile${r.driver.label ? " " + r.driver.label : ""}.`);
  if (r.calibration)
    notes.push(`${r.id} keeps its calibration reference ${r.calibration.id}, which describes ${r.id} as calibrated, not this build; the record lists B as modified since calibration if the build changes a calibrated field.`);
  if (r.equipment?.spinup_ticks != null) notes.push(`${r.id} keeps its shooter spin-up time.`);
  return notes;
}
/**
 * The robot in `slot` rebuilt as a source. Its id, alliance, start, route, bot policy and any
 * fidelity blocks stay (see [`keptBlocks`]); mechanisms and their numbers come from the source.
 */
export function rebuild(robots: Robot[], saved: Archetype[], slot: number, key: string, units: UnitSystem = "metric", season?: Rules): { robot: Robot; blocks: string[]; notices: string[] } | null {
  const r = robots[slot];
  if (!r) return null;
  const [kind, id] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
  const p = kind === "library" ? presets.find((x) => x.id === id) : undefined,
    a = kind === "saved" ? saved.find((x) => x.name === id) : undefined,
    other = kind === "robot" ? robots[Number(id)] : undefined;
  const made = p ? presetSpec(r, toSpec(r), p, season, units) : a ? savedSpec(r, a, season?.robot_limits, units) : other ? { spec: toSpec(other), notes: [] } : null;
  if (!made) return null;
  const { blocks, notices } = review(r, made.spec, units);
  const base = framed(r, other, season?.field),
    // Another robot on the field brings its own battery and motors, or its lack of them.
    robot = merge(base, { ...fromSpec(base, made.spec, season?.field), ...(other ? { power: other.power } : {}) });
  if (r.cad && !robot.cad) notices.push(`${r.id} is drawn from CAD. This build has a size of its own, so it plays as a plain box.`);
  return { robot, blocks, notices: [...notices, ...made.notes, ...keptBlocks(other ? { ...r, power: undefined } : r, robot, units)] };
}
/**
 * The slot's robot with the frame a build has to be written on. A CAD shape fits one size only, so
 * a build drawn from CAD brings its frame along and any other build leaves the slot's CAD behind.
 */
function framed(r: Robot, other: Robot | undefined, field?: readonly number[]): Robot {
  if (other?.cad) {
    const start = flush(r.start, r.profile.size, other.profile.size);
    return { ...r, cad: other.cad, build: other.build, profile: other.profile, start: field ? onField(start, field, other.profile.size) : start };
  }
  if (!r.cad) return r;
  const { cad: _, ...plain } = r,
    // The balance point was measured on the CAD.
    { com: __, ...profile } = r.profile;
  return { ...plain, profile: other?.profile.com ? { ...profile, com: other.profile.com } : profile };
}

// --- The new-experiment form -------------------------------------------------------------

export const ROLES = ["Scorer", "Hybrid", "Defender"] as const;
export type SlotChange = { source: string; role: string };
export type Form = {
  kind: Kind;
  question: string;
  name: string;
  slot: number;
  seeds: number;
  /** Web parameter id (One setting, Sensitivity). */
  parameter: string;
  /** One setting: B's value in display units. */
  value: string;
  /** Sensitivity: values in display units, comma separated; the first is the reference. */
  values: string;
  metric: string;
  /** Archetype and Range: B's source key; a range can do without one. */
  source: string;
  /** Archetype and Range: A's source key; "" runs the robot as it is set up now. */
  sourceA: string;
  /** Archetype: the robot alone, a full match, or one run of each. A range plays one: Both means Full. */
  field: "Solo" | "Full" | "Both";
  /** Archetype and Range: the bot role both builds play, whatever role the starting spot has. */
  role: string;
  /** Archetype and Range: where both builds start, [x, y, heading]; null keeps the spot the robot has. */
  start: Robot["start"] | null;
  /** Alliance: per slot, a source key or "" and a bot role or "". */
  slots: Record<number, SlotChange>;
};
export const emptyForm = (slot = 0): Form => ({
  kind: "SingleVariable",
  question: "",
  name: "",
  slot,
  seeds: 10,
  parameter: "speed",
  value: "",
  values: "",
  metric: "focus.direct_points",
  source: "",
  sourceA: "",
  field: "Both",
  role: "Scorer",
  start: null,
  slots: {},
});
export type StartRequest = Record<string, unknown> & { kind: Kind; slot: number; seeds: number };
export type Checked = { errors: string[]; request: StartRequest | null; notes: string[] };
/** Parses a list of numbers typed with commas or spaces. */
export const parseValues = (s: string) =>
  s
    .split(/[,\s]+/)
    .filter(Boolean)
    .map(Number);
/**
 * Validates the form against the current project and builds the `experiment_start` payload.
 * Every rule the core enforces is enforced again there; these checks give the reason in the
 * team's words before anything runs.
 */
export function check(f: Form, robots: Robot[], units: UnitSystem, saved: Archetype[] = [], epoch?: number, season?: Rules): Checked {
  const errors: string[] = [],
    notes: string[] = [],
    r = robots[f.slot];
  const picked = (k: string) => (k ? sourceName(robots, k) : `Current ${r?.id}`);
  // Two robots ask their own question; anything typed replaces it.
  const question = f.question.trim() || (f.kind === "Archetype" && f.source ? `Which scores more, ${picked(f.sourceA)} or ${picked(f.source)}?` : f.kind === "Range" && r ? (f.source ? `Does ${picked(f.sourceA)} or ${picked(f.source)} score more, whoever drives?` : `How much do the points of ${picked(f.sourceA)} depend on the driver?`) : "");
  if (!question) errors.push("State the question this experiment answers.");
  else if (question.length > MAX_QUESTION) errors.push(`Keep the question under ${MAX_QUESTION} characters.`);
  if (!(SEED_PRESETS as readonly number[]).includes(f.seeds)) errors.push("Choose 5, 10 or 30 seeds.");
  if (!r) errors.push("Choose the focus robot.");
  const base: StartRequest = { kind: f.kind, slot: f.slot, seeds: f.seeds, question, ...(f.name.trim() ? { name: f.name.trim() } : {}), ...(epoch === undefined ? {} : { epoch }) };
  let request: StartRequest | null = null;
  if (r && f.kind === "SingleVariable") {
    const p = setting(f.parameter);
    if (!p) errors.push("Choose a setting to change.");
    else if (f.value.trim() === "") errors.push("Enter the value B runs.");
    else {
      const planned = planFor(p, r, Number(f.value), units);
      if (!planned.ok) errors.push(planned.reason);
      else request = { ...base, parameter: coreIdOf(p), value: planned.value };
    }
  } else if (r && f.kind === "Sensitivity") {
    const p = setting(f.parameter),
      typed = parseValues(f.values);
    if (!p) errors.push("Choose a setting to sweep.");
    else if (!p.available(r).ok) errors.push((p.available(r) as { reason: string }).reason + ".");
    else if (typed.length < MIN_SWEEP_VALUES || typed.length > MAX_SWEEP_VALUES)
      errors.push(`List ${MIN_SWEEP_VALUES} to ${MAX_SWEEP_VALUES} values; the first is the reference.`);
    else if (typed.some((v) => !Number.isFinite(v))) errors.push("Every swept value must be a number.");
    else {
      const k = unit(p.kind, units).k,
        b = displayBounds(p, r, units);
      const outside = typed.find((v) => v < b.min || v > b.max);
      const whole = p.kind === "count" ? typed.find((v) => !Number.isInteger(v)) : undefined;
      if (outside !== undefined) errors.push(`${outside} is outside the allowed ${b.min} to ${b.max}${b.unit ? " " + b.unit : ""}.`);
      else if (whole !== undefined) errors.push(`${p.label} is a whole number.`);
      else {
        // Values the engine stores alike would run the same simulation twice.
        const runs = typed.map((v) => p.effective(p.write(r, v / k), units).value),
          seen = new Map<number, number>();
        runs.forEach((x, i) => {
          if (seen.has(x)) errors.push(`${typed[seen.get(x)!]} and ${typed[i]} run as the same ${text(p, x, units)}; drop one.`);
          else seen.set(x, i);
        });
        if (!errors.length) {
          request = { ...base, parameter: coreIdOf(p), values: typed.map((v) => v / k), metric: f.metric };
          notes.push(`${typed.length} values × ${f.seeds} seeds = ${typed.length * f.seeds} simulated matches.`);
          // The form shows the caveat itself; this is what it means for a sweep.
          if (caveatOf(p, r))
            notes.push(`A value equal to what ${r.id} runs now leaves it unchanged, without a driver profile, while every other value runs with one.`);
        }
      }
    }
  } else if (r && (f.kind === "Archetype" || f.kind === "Range")) {
    const range = f.kind === "Range";
    if (range && !r.bot) errors.push(`${r.id} has no bot driving it in this game, so there is no driver to change. Choose another robot, or open a game with bots.`);
    const play = (x: Robot): Robot => ({
      ...x,
      // Both builds keep their front bumper on the chosen spot, whatever their length.
      ...(f.start ? { start: flush(f.start, r.profile.size, x.profile.size) } : {}),
      ...(x.bot ? { bot: { ...x.bot, role: f.role as NonNullable<Robot["bot"]>["role"] } } : {}),
      // A build saved before driver presets paced the match runs as its preset does now.
      ...(x.driver ? { driver: current(x.driver) } : {}),
    });
    const built = f.source ? rebuild(robots, saved, f.slot, f.source, units, season) : null,
      first = f.sourceA ? rebuild(robots, saved, f.slot, f.sourceA, units, season) : { robot: r, blocks: [], notices: [] };
    if (!f.source && !range) errors.push("Choose the build B uses for " + r.id + ".");
    else if ((f.source && !built) || !first) errors.push("That build is no longer available. Choose another.");
    else {
      const designs = [[picked(f.sourceA), first] as const, ...(built ? [[picked(f.source), built] as const] : [])];
      errors.push(...new Set(designs.flatMap(([, x]) => x.blocks)));
      for (const [name, x] of designs)
        errors.push(...illegal(season?.robot_limits, x.robot, units).map((e) => `${name} is not legal in this game. ${e}`));
      notes.push(...new Set(designs.flatMap(([, x]) => x.notices)));
      const same = !!built && JSON.stringify(built.robot) === JSON.stringify(first.robot);
      if (same) errors.push(f.sourceA ? "Those two builds run the same robot. Choose another." : `That build is what ${r.id} already is. Choose another.`);
      if (!errors.length)
        request = {
          ...base,
          name: f.name.trim() || designs.map(([name]) => name).join(" vs ") + (range ? ": driver range" : ""),
          labels: designs.map(([name]) => name),
          baseline: play(first.robot),
          // The full match is the stricter setup, so the plan checks that one.
          field: f.field === "Solo" ? "Solo" : "Full",
          ...(built ? { robots: [{ slot: f.slot, robot: play(built.robot) }] } : {}),
        };
    }
  } else if (r && f.kind === "Alliance") {
    const replaced: { slot: number; robot: Robot }[] = [],
      edits: { slot: number; path: string; value: string }[] = [];
    Object.entries(f.slots).forEach(([k, c]) => {
      const i = Number(k),
        robot = robots[i];
      if (!robot) return;
      if (c.source) {
        const built = rebuild(robots, saved, i, c.source, units, season);
        if (!built) errors.push(`The build chosen for ${robot.id} is no longer available.`);
        else {
          errors.push(...built.blocks, ...illegal(season?.robot_limits, built.robot, units).map((e) => `The build chosen for ${robot.id} is not legal in this game. ${e}`));
          notes.push(...built.notices);
          if (JSON.stringify(built.robot) !== JSON.stringify(robot)) replaced.push({ slot: i, robot: built.robot });
        }
      }
      if (c.role && robot.bot && c.role !== robot.bot.role) edits.push({ slot: i, path: "/bot/role", value: c.role });
    });
    if (!replaced.length && !edits.length) errors.push("Change at least one robot's build or role for B.");
    if (!errors.length) request = { ...base, ...(replaced.length ? { robots: replaced } : {}), ...(edits.length ? { edits } : {}) };
  }
  return { errors, request: errors.length ? null : request, notes };
}

// --- Desktop commands --------------------------------------------------------------------

export type Invoke = (op: string, data?: unknown) => Promise<unknown>;
const message = (e: unknown) => String(e instanceof Error ? e.message : e);
/** Newest saved first. Ids start with the UTC save time, so this is also id order. */
export function newestFirst<T extends { saved: string; id: string }>(rows: T[]): T[] {
  return [...rows].sort((a, b) => (a.saved === b.saved ? (a.id < b.id ? 1 : -1) : a.saved < b.saved ? 1 : -1));
}
export async function loadList(call: Invoke): Promise<ListEntry[]> {
  return newestFirst((await call("experiment_list", null)) as ListEntry[]);
}
/**
 * Imports a record as a new saved experiment. The library gives it a fresh id, so nothing saved
 * is ever replaced; a byte-identical copy is reported, not merged.
 */
export async function importInto(call: Invoke, rows: ListEntry[], comparison = false): Promise<{ rows: ListEntry[]; notice: string }> {
  const reply = (await call("experiment_import", comparison ? { comparison: true } : {})) as { entry: Row; duplicate_of: string[] };
  const kept = rows.filter((r) => r.id !== reply.entry.id);
  const same = reply.duplicate_of.filter((id) => id !== reply.entry.id);
  return {
    rows: newestFirst([reply.entry, ...kept]),
    notice:
      `Imported “${reply.entry.name}” as a new saved experiment.` +
      (same.length ? ` It is an identical copy of ${same.length} saved ${same.length === 1 ? "experiment" : "experiments"}; both are kept.` : ""),
  };
}
/** Marks an `E_EXISTS` export refusal whose destination the desktop kept (desktop/src/experiment/ops.rs). */
export const REPLACE_READY = "E_REPLACE_READY";
/**
 * Exports a saved record to a file the user picks. An existing file is never replaced unless
 * `confirm` agrees; a dismissed dialog is not an error. When the desktop kept the chosen
 * destination (it says `E_REPLACE_READY`), the confirmed replace goes to that file without a
 * second save dialog. Otherwise replacing opens the dialog again, and the question says so.
 */
export async function exportRecord(call: Invoke, id: string, confirm: (q: string) => boolean | Promise<boolean>): Promise<string> {
  try {
    const r = (await call("experiment_export", { id })) as { path: string };
    return "Exported to " + r.path;
  } catch (e) {
    const m = message(e);
    if (/cancelled/i.test(m) && !/E_/.test(m)) return "";
    if (!/E_EXISTS/.test(m)) throw e;
    const ready = m.includes(REPLACE_READY),
      where = /E_EXISTS (.+?) (already exists|appeared during)/.exec(m)?.[1];
    const question = ready
      ? `${where ?? "The file you chose"} already exists and was kept. Replace it with this experiment?`
      : "A file with that name exists and was kept. Replace it with this experiment? The save dialog opens again; choose the same file to replace it.";
    if (!(await confirm(question))) return "Not exported: the existing file was kept.";
    const r = (await call("experiment_export", ready ? { id, replace: true } : { id, overwrite: true })) as { path: string };
    return "Exported to " + r.path;
  }
}

// --- Following a running job ----------------------------------------------------------------

/** Status polling: every 400 ms while it answers, backing off to 5 s while it does not. */
export const POLL_MS = 400;
export const POLL_MAX_MS = 5000;
/** Consecutive failed status checks before the workspace shows an error. */
export const POLL_WARN_AFTER = 3;
export type Poll = { failures: number; delay: number; error: string | null };
export const firstPoll: Poll = { failures: 0, delay: POLL_MS, error: null };
/**
 * The next polling step after one `experiment_status` call. A transient error is retried with a
 * doubling delay (capped); after `POLL_WARN_AFTER` failures in a row a visible error is set, and
 * polling continues so the panel recovers on its own when the desktop answers again. One
 * success resets everything. Pure, so the schedule is tested without timers.
 */
export function nextPoll(p: Poll, outcome: { ok: true } | { ok: false; error: string }): Poll {
  if (outcome.ok) return firstPoll;
  const failures = p.failures + 1,
    delay = Math.min(POLL_MS * 2 ** failures, POLL_MAX_MS);
  return {
    failures,
    delay,
    error:
      failures >= POLL_WARN_AFTER
        ? `Lost contact with the running experiment: ${failures} status checks failed in a row (${errorText(outcome.error)}). The job keeps running in the desktop app; still checking every ${num(delay / 1000)} s.`
        : null,
  };
}
const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
/**
 * The job still queued or running in this session, if any, for a page opened while it runs.
 * Retries transient errors on the polling schedule; after `tries` failures it gives up with the
 * error, so the page can say it could not check.
 */
export async function pickUp(call: Invoke, tries = POLL_WARN_AFTER, wait: (ms: number) => Promise<void> = pause): Promise<{ job: JobStatus | null; error: string | null }> {
  let poll = firstPoll;
  for (;;) {
    try {
      const j = (await call("experiment_status", null)) as JobStatus | null;
      return { job: j && (j.state === "queued" || j.state === "running") ? j : null, error: null };
    } catch (e) {
      poll = nextPoll(poll, { ok: false, error: message(e) });
      if (poll.failures >= tries) return { job: null, error: `Could not check for a running experiment: ${errorText(e)}` };
      await wait(poll.delay);
    }
  }
}
/**
 * Asks the engine for the plan of `request` after `delay` ms (typing settles first). The
 * returned function cancels it: a reply that arrives afterwards is dropped, so the plan of an
 * earlier request can never be shown, or enable Run, for the current one.
 */
export function requestPlan(call: Invoke, request: StartRequest, done: (plan: Plan) => void, fail: (error: string) => void, delay = 250): () => void {
  let current = true;
  const t = setTimeout(() => {
    call("experiment_plan", request).then(
      (p) => current && done(p as Plan),
      (e) => current && fail(errorText(e)),
    );
  }, delay);
  return () => {
    current = false;
    clearTimeout(t);
  };
}
/** Why the engine refused a plan's starting spots, or null when that is not what it refused. */
export const startProblem = (planError: string): string | null =>
  /E_OVERLAP/.test(planError) ? "A robot cannot start there: it overlaps another robot, a game piece or part of the field." : (/E_START \S+ (.+)/.exec(planError)?.[1] ?? null);
/** Readable text for a command error: the code is dropped, the instruction kept. */
export const errorText = (e: unknown) => message(e).replace(/^(Error: )?E_[A-Z_]+ /, "").replace(/^./, (c) => c.toUpperCase());
