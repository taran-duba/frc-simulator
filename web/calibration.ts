// Calibration profiles and model validation as the desktop ops return them
// (docs/fidelity/calibration.md section 9). Types mirror src/calibration.rs,
// src/calibration/apply.rs and src/calibration/check.rs. Everything here only formats what the
// engine reported: no status, verdict or conversion is computed in the browser.
import type { CalibrationRef, Project, Variation } from "./types";
import { calibrationText, describeVariation } from "./fidelity";

export type Provenance = "Measured" | "Fitted" | "Estimated" | "Default";
export type Uncertainty = { Range: { low: number; high: number } } | { Sd: { sd: number } };
export type ProfileQuantity = {
  value: number | null;
  unit: string;
  provenance: Provenance;
  source?: string;
  uncertainty?: Uncertainty;
  samples?: number;
  conditions?: string;
  notes?: string;
};
export type ProfileCurve = { points: [number, number][]; unit: [string, string]; provenance: Provenance; source?: string; samples?: number; conditions?: string; notes?: string };
export type SourceKind = "Telemetry" | "EventLog" | "Measurement" | "Video" | "Document" | "Other";
export type Source = {
  id: string;
  kind: SourceKind;
  description?: string;
  conditions?: string;
  date?: string;
  file_sha256?: string;
  samples?: number;
  /** Present only when true. */
  synthetic?: boolean;
};
/** A calibration profile (`fieldlab-calibration` version 1). */
export type Profile = {
  format: string;
  version: number;
  id: string;
  name: string;
  robot?: string;
  created?: string;
  notes?: string;
  sources: Source[];
  drivetrain?: Record<string, ProfileQuantity | ProfileCurve>;
  mechanisms?: Record<string, Record<string, ProfileQuantity>>;
};
export type Conversion = { quantity: string; entered: number; unit: string; si: number; si_unit: string };
/** `calibration::Checked`: the result of validating a profile. */
export type Checked = {
  id: string;
  name: string;
  hash: string;
  synthetic: boolean;
  quantities: number;
  measured: number;
  fitted: number;
  estimated: number;
  defaults: number;
  conversions: Conversion[];
  summary: string;
};
/** What `calibration_import` returns. */
export type Imported = { profile: Profile; report: Checked };

type Json = number | string | boolean | null | Json[] | { [k: string]: Json };
export type Applied = {
  quantity: string;
  entered: Json;
  unit: string;
  si: Json;
  si_unit: string;
  field: string;
  effective: Json;
  effective_si: Json;
  quantized: boolean;
  provenance: Provenance;
  source?: string;
  uncertainty?: string;
  note?: string;
};
export type Skipped = { quantity: string; reason: string };
export type Derived = { field: string; value: Json; reason: string };
export type ApplyReport = {
  profile: string;
  hash: string;
  robot: string;
  synthetic: boolean;
  applied: Applied[];
  skipped: Skipped[];
  derived: Derived[];
  notes: string[];
  calibration: CalibrationRef | null;
  summary: string;
};
/** What `calibration_apply` returns. The session is not changed; `project` is loaded only by an explicit `apply`. */
export type ApplyResult = { project: Project; report: ApplyReport; label: string; saved: boolean };
/** What `calibration_export` returns. */
export type Exported = { profile: Profile; report: Checked; label: string; saved: boolean };

export type MetricKind =
  | { AccelTime: { speed: number } }
  | { StoppingDistance: { speed: number } }
  | { Traversal: { distance: number } }
  | "ShotInterval"
  | "Spinup"
  | "IntakeAcquire"
  | "IntakeSuccess"
  | "PlacementTime"
  | "ClimbTime"
  | "CycleTime"
  | "AutoCompletion"
  | "ScoringSuccess"
  | "RuleOutcome";
export type Verdict = "WithinTarget" | "WithinLimit" | "Outside" | "NotSimulated";
export type MetricResult = {
  id: string;
  kind: MetricKind;
  measured: number;
  unit: string;
  simulated: number | null;
  error: number | null;
  relative: number | null;
  tolerance: { target: number; limit: number; absolute: boolean; basis: string };
  verdict: Verdict;
  trials: number;
  detail: string;
};
/** `check::Report`, what `model_validate` returns. */
export type ValidationReport = {
  dataset: string;
  role: "calibration" | "holdout";
  synthetic: boolean;
  profile: string | null;
  profile_hash: string | null;
  robot: string;
  /** The robot's calibration label as the engine writes it (`apply::label`). */
  calibration: string;
  engine: string;
  /** The dataset is independent of the profile. Says nothing about the errors. */
  holdout: boolean;
  /** The only verdict: holdout, at least one simulated metric and none outside its limit. */
  validated: boolean;
  independence: string;
  conclusion: string;
  counts: { within_target: number; within_limit: number; outside: number; not_simulated: number };
  metrics: MetricResult[];
  scenario: string;
};

// --- Formatting ----------------------------------------------------------------------------

/** A number as the engine reported it, without the f32 noise of its last digits. */
export const fmt = (v: number) => String(Number(v.toPrecision(6)));
const isVariation = (v: Json): v is Variation & Json =>
  !!v && typeof v === "object" && !Array.isArray(v) && Object.keys(v).length === 1 && ["Fixed", "Uniform", "Normal"].includes(Object.keys(v)[0]);
/** An entered, SI or engine value: a number, a curve, a distribution in ticks, or a split. */
export function value(v: Json, unit = ""): string {
  const u = unit && unit !== "1" ? " " + unit : "";
  if (typeof v === "number") return fmt(v) + u;
  if (v === null) return "none";
  if (Array.isArray(v)) return `${v.length} points`;
  if (isVariation(v)) return describeVariation(v as Variation);
  // A split such as transfer.delay: the fixed tick field and the per-attempt extra, unset parts left out.
  if (typeof v === "object")
    return Object.entries(v)
      .filter(([, x]) => x !== null)
      .map(([k, x]) => `${k} ${value(x)}`)
      .join(" + ");
  return String(v);
}
/** Engine fields stored in 0.01 s ticks. */
const tickField = (field: string) => /ticks$|_delay$/.test(field);
/** The engine value after rounding, with ticks named, and the SI value it stands for. */
export function effective(a: Applied): string {
  if (Array.isArray(a.effective)) return value(a.effective);
  const engine = typeof a.effective === "number" && tickField(a.field) ? `${fmt(a.effective)} ${a.effective === 1 ? "tick" : "ticks"}` : value(a.effective);
  const si = value(a.effective_si, a.si_unit);
  return typeof a.effective === "number" && !tickField(a.field) ? si : `${engine} (${si})`;
}
const kinds: Record<SourceKind, string> = { Telemetry: "telemetry", EventLog: "event log", Measurement: "measurement", Video: "video", Document: "document", Other: "other" };
export const sourceKind = (k: SourceKind) => kinds[k] ?? String(k);

/** One row of the preview table. */
export type PreviewRow = {
  quantity: string;
  entered: string;
  si: string;
  field: string;
  effective: string;
  rounded: boolean;
  provenance: Provenance;
  source: string;
  uncertainty: string;
  note?: string;
};
export function previewRows(r: ApplyReport): PreviewRow[] {
  return r.applied.map((a) => ({
    quantity: a.quantity,
    entered: Array.isArray(a.entered) ? `${a.entered.length} points (${a.unit})` : value(a.entered, a.unit),
    si: Array.isArray(a.si) ? `${a.si.length} points (${a.si_unit})` : value(a.si, a.si_unit),
    field: a.field,
    effective: effective(a),
    rounded: a.quantized,
    provenance: a.provenance,
    source: a.source ?? "none",
    uncertainty: a.uncertainty ?? "none stated",
    note: a.note,
  }));
}

/** Facts and warnings about an imported profile, from the profile and its check report only. */
export function importWarnings(x: Imported): string[] {
  const out: string[] = [];
  if (x.report.synthetic)
    out.push("SYNTHETIC: at least one source of this profile is generated test data, not a measurement of a robot.");
  // The holdout rule needs a hash on every file-based source (telemetry, event log, video).
  const unsourced = x.profile.sources.filter((s) => ["Telemetry", "EventLog", "Video"].includes(s.kind) && !s.file_sha256);
  if (unsourced.length)
    out.push(`No file hash for ${unsourced.map((s) => s.id).join(", ")}: a model validation with this profile cannot prove its dataset is independent.`);
  if (!x.report.quantities) out.push("This profile has no quantities: applying it changes nothing.");
  else if (x.report.defaults === x.report.quantities) out.push("Every quantity is Default: nothing in this profile was measured, fitted or estimated.");
  return out;
}

/** The status the preview would store, exactly as `calibrationText` shows a stored one. */
export const previewStatus = (r: ApplyReport) => (r.calibration ? calibrationText(r.calibration) : "Nothing applies: the robot would stay as it is");

/** True when the engine's label says the robot was edited after its calibration was applied. */
export const modifiedSince = (label: string | null | undefined) => !!label && label.includes("modified since calibration");

/** The profile to pass as `origin` for an export: only the one this robot was calibrated with. */
export const originFor = (calibration: CalibrationRef | null | undefined, imported: Imported | null) =>
  calibration && imported && imported.report.hash === calibration.hash ? imported.profile : undefined;

// --- Model validation ------------------------------------------------------------------------

export const verdicts: Record<Verdict, string> = {
  WithinTarget: "within target",
  WithinLimit: "within limit, outside target",
  Outside: "outside limit",
  NotSimulated: "not simulated",
};
export const verdictText = (v: Verdict) => verdicts[v] ?? "not simulated";
export function describeKind(k: MetricKind): string {
  if (typeof k === "string")
    return (
      {
        ShotInterval: "time between shots",
        Spinup: "first fire command to first release",
        IntakeAcquire: "intake time per piece",
        IntakeSuccess: "intake success rate",
        PlacementTime: "placement time",
        ClimbTime: "climb time",
        CycleTime: "cycle time",
        AutoCompletion: "autonomous completion",
        ScoringSuccess: "scoring success rate",
        RuleOutcome: "rule outcome",
      } as Record<string, string>
    )[k] ?? k;
  if ("AccelTime" in k) return `time from rest to ${fmt(k.AccelTime.speed)} m/s`;
  if ("StoppingDistance" in k) return `stopping distance from ${fmt(k.StoppingDistance.speed)} m/s`;
  return `time from rest to cross ${fmt(k.Traversal.distance)} m`;
}
const signed = (v: number, digits: number) => (v > 0 ? "+" : v < 0 ? "−" : "") + String(Number(Math.abs(v).toFixed(digits)));
/** A measured or simulated value in its unit; fractions (unit "1") as percent. */
export const measure = (v: number | null, unit: string) => (v === null ? "not simulated" : unit === "1" ? `${fmt(v * 100)}%` : `${fmt(v)} ${unit}`);
/** Simulated minus measured: relative in percent, or absolute (percentage points for fractions). */
export function errorText(m: MetricResult): string {
  if (m.error === null) return "none";
  if (m.tolerance.absolute) return m.unit === "1" ? `${signed(m.error * 100, 1)} points` : `${signed(m.error, 4)} ${m.unit}`;
  return m.relative === null ? `${signed(m.error, 4)} ${m.unit}` : `${signed(m.relative * 100, 2)}%`;
}
export function toleranceText(m: MetricResult): string {
  const t = m.tolerance,
    one = (x: number) => (t.absolute ? (m.unit === "1" ? `${fmt(x * 100)} points` : `${fmt(x)} ${m.unit}`) : `${fmt(x * 100)}%`);
  return t.target === t.limit ? `${one(t.target)} (${t.basis})` : `target ${one(t.target)}, limit ${one(t.limit)} (${t.basis})`;
}
/** The kind of comparison, in the words the engine's conclusion uses. */
export const comparison = (r: ValidationReport) => (!r.holdout ? "Calibration-fit check" : r.validated ? "Holdout validation" : "Holdout comparison");
/** The verdict line: "validated" only when the report's `validated` field is true. */
export const verdictLine = (r: ValidationReport) =>
  r.validated ? "Verdict: validated against holdout data on the simulated metrics" : r.holdout ? "Verdict: NOT validated" : "Verdict: not a holdout validation";
export const countsText = (r: ValidationReport) =>
  `${r.counts.within_target} within target, ${r.counts.within_limit} within limit only, ${r.counts.outside} outside, ${r.counts.not_simulated} not simulated`;

/** One-line explanation of how to fill in the template. */
export const TEMPLATE_HELP =
  "The template lists every quantity with its engine field and an empty value: fill in the ones you measured, fitted or estimated with a unit and provenance, name a source for each Measured or Fitted value, delete the ones you leave empty, then import it.";
