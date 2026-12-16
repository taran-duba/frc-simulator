// The robot builder's calibration panel: import a calibration profile, preview exactly what it
// would change, apply it only on confirmation, export the robot as a profile, write the empty
// template, and run a model validation against a dataset. Every number and verdict shown here
// comes from the desktop ops in desktop/src/calibration.rs (docs/fidelity/calibration.md
// section 9); this file formats them and never computes a status or a verdict of its own.
import { useState } from "react";
import {
  TEMPLATE_HELP,
  comparison,
  countsText,
  describeKind,
  errorText,
  fmt,
  importWarnings,
  measure,
  originFor,
  previewRows,
  previewStatus,
  sourceKind,
  toleranceText,
  value,
  verdictLine,
  verdictText,
  type ApplyResult,
  type Exported,
  type Imported,
  type ValidationReport,
} from "./calibration";
import { calibrationText } from "./fidelity";
import { Select } from "./Select";
import type { Project, Robot } from "./types";

export type Command = <T>(op: string, data?: unknown) => Promise<T>;

/** What an imported profile is: identity, sources, counts by provenance, conversions and warnings. */
export function ImportSummary({ imported }: { imported: Imported }) {
  const { profile: p, report: c } = imported;
  return (
    <div className="calib-block" data-testid="calibration-import">
      <p>
        <b>{p.name}</b> <span className="m">· {p.id}</span>
      </p>
      <dl className="calib-facts">
        <dt>Robot</dt>
        <dd>{p.robot ?? "not stated"}</dd>
        <dt>Created</dt>
        <dd>{p.created ?? "not stated"}</dd>
        <dt>Quantities</dt>
        <dd>
          {c.quantities}: {c.measured} measured, {c.fitted} fitted, {c.estimated} estimated, {c.defaults} default
        </dd>
        <dt>Hash</dt>
        <dd className="m">{c.hash.slice(0, 16)}…</dd>
      </dl>
      {p.notes && <p className="note">{p.notes}</p>}
      {importWarnings(imported).map((w) => (
        <p className="review" role="alert" key={w}>
          {w}
        </p>
      ))}
      <div className="results-wrap">
        <table className="results calib">
          <thead>
            <tr>
              <th>Source</th>
              <th>Kind</th>
              <th>Date</th>
              <th>Samples</th>
              <th>File hash</th>
              <th>Data</th>
            </tr>
          </thead>
          <tbody>
            {p.sources.map((s) => (
              <tr key={s.id}>
                <td className="m" title={s.description}>
                  {s.id}
                </td>
                <td>{sourceKind(s.kind)}</td>
                <td>{s.date ?? "not stated"}</td>
                <td className="num">{s.samples ?? "–"}</td>
                <td>{s.file_sha256 ? "recorded" : "none"}</td>
                <td>{s.synthetic ? "synthetic" : "as recorded"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {c.conversions.length > 0 && (
        <p className="explain m">
          Converted to SI: {c.conversions.map((x) => `${x.quantity} ${fmt(x.entered)} ${x.unit} = ${fmt(x.si)} ${x.si_unit}`).join(" · ")}
        </p>
      )}
      <p className="note">{c.summary}</p>
    </div>
  );
}

/** The preview of `calibration_apply`: every applied quantity, every skipped one with its reason, derived fields and notes. */
export function PreviewTable({ result }: { result: ApplyResult }) {
  const r = result.report;
  return (
    <div className="calib-block" data-testid="calibration-preview">
      <p className="note">{r.summary}</p>
      <p>
        After applying: <b>{previewStatus(r)}</b>
      </p>
      <p className="explain m">Engine label: {result.label}</p>
      <div className="results-wrap">
        <table className="results calib">
          <thead>
            <tr>
              <th>Quantity</th>
              <th>Entered</th>
              <th>SI</th>
              <th>Engine field</th>
              <th>Effective</th>
              <th>Provenance</th>
              <th>Source</th>
              <th>Uncertainty</th>
            </tr>
          </thead>
          <tbody>
            {previewRows(r).flatMap((row) => [
              <tr key={row.quantity}>
                <th scope="row" className="m">
                  {row.quantity}
                </th>
                <td className="num">{row.entered}</td>
                <td className="num">{row.si}</td>
                <td className="m">{row.field}</td>
                <td className="num">
                  {row.effective}
                  {row.rounded && <small> rounded</small>}
                </td>
                <td>{row.provenance}</td>
                <td className="m">{row.source}</td>
                <td>{row.uncertainty}</td>
              </tr>,
              ...(row.note
                ? [
                    <tr key={row.quantity + "-note"} className="calib-note">
                      <td colSpan={8}>{row.note}</td>
                    </tr>,
                  ]
                : []),
            ])}
          </tbody>
        </table>
      </div>
      {r.skipped.length ? (
        <>
          <h4>Not applied ({r.skipped.length})</h4>
          <ul className="calib-list">
            {r.skipped.map((s) => (
              <li key={s.quantity}>
                <span className="m">{s.quantity}</span>: {s.reason}
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p className="explain m">Every quantity in the profile applies.</p>
      )}
      {r.derived.length > 0 && (
        <>
          <h4>Written because the engine needs them</h4>
          <ul className="calib-list">
            {r.derived.map((d) => (
              <li key={d.field}>
                <span className="m">{d.field}</span> = {value(d.value)}: {d.reason}
              </li>
            ))}
          </ul>
        </>
      )}
      {r.notes.map((n) => (
        <p className="note" key={n}>
          {n}
        </p>
      ))}
    </div>
  );
}

/** A model validation report, worded exactly as its `conclusion`, `holdout`, `validated` and `independence` fields say. */
export function ValidationView({ report: r }: { report: ValidationReport }) {
  return (
    <div className="calib-block" data-testid="validation-report">
      <p>
        <b>{comparison(r)}</b>
        {r.synthetic && <span className="tag m">SYNTHETIC DATA</span>}
      </p>
      <p>{r.conclusion}</p>
      <p className="m">{verdictLine(r)}</p>
      <dl className="calib-facts">
        <dt>Dataset</dt>
        <dd>
          {r.dataset} · role {r.role}
        </dd>
        <dt>Independent data</dt>
        <dd>
          {r.holdout ? "yes" : "no"}: {r.independence}
        </dd>
        <dt>Profile</dt>
        <dd>{r.profile ?? "none: the robot as applied"}</dd>
        <dt>Robot</dt>
        <dd>
          {r.robot} · {r.calibration}
        </dd>
        <dt>Engine</dt>
        <dd>{r.engine}</dd>
        <dt>Metrics</dt>
        <dd>{countsText(r)}</dd>
      </dl>
      <p className="note">Scenario: {r.scenario}</p>
      <div className="results-wrap">
        <table className="results calib">
          <thead>
            <tr>
              <th>Metric</th>
              <th>Measured</th>
              <th>Simulated</th>
              <th>Error</th>
              <th>Tolerance</th>
              <th>Verdict</th>
            </tr>
          </thead>
          <tbody>
            {r.metrics.flatMap((m) => [
              <tr key={m.id} className={"verdict-" + m.verdict}>
                <th scope="row">
                  <span className="m">{m.id}</span>
                  <small> {describeKind(m.kind)}</small>
                </th>
                <td className="num">{measure(m.measured, m.unit)}</td>
                <td className="num">{measure(m.simulated, m.unit)}</td>
                <td className="num">{errorText(m)}</td>
                <td>{toleranceText(m)}</td>
                <td>
                  <b>{verdictText(m.verdict)}</b>
                </td>
              </tr>,
              <tr key={m.id + "-detail"} className="calib-note">
                <td colSpan={6}>
                  {m.detail}
                  {m.trials > 0 ? ` · ${m.trials} ${m.trials === 1 ? "run" : "runs"}` : ""}
                </td>
              </tr>,
            ])}
          </tbody>
        </table>
      </div>
    </div>
  );
}

// The imported profile per robot survives the builder remounting after an apply, so it can
// still be passed as the export origin and the validation profile. Session memory only.
const kept = new Map<string, Imported>();
const quiet = (e: unknown) => /cancelled/i.test(String(e));

/** The collapsed calibration panel under the bumper band. */
export function CalibrationPanel({ season, robot, slot, label, pending, locked, command, load }: {
  season: string;
  robot: Robot;
  slot: number;
  /** The engine's calibration label for the applied robot, when known. */
  label: string | null;
  /** The builder holds edits that are not applied yet. */
  pending: boolean;
  locked: boolean;
  command: Command;
  /** Loads a project through the existing `apply` op (restarts the match). */
  load: (project: Project) => void;
}) {
  const key = season + "/" + robot.id;
  const [imported, setImported] = useState<Imported | null>(() => kept.get(key) ?? null);
  const [preview, setPreview] = useState<ApplyResult | null>(null);
  const [report, setReport] = useState<ValidationReport | null>(null);
  const [withProfile, setWithProfile] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const origin = originFor(robot.calibration, imported);
  async function run<T>(op: string, data: unknown, done: (v: T) => void) {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      done(await command<T>(op, data));
    } catch (e) {
      if (quiet(e)) setMessage("Cancelled. Nothing changed.");
      else setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  const status = calibrationText(robot.calibration) + (robot.calibration && label?.includes("modified since calibration") ? " · modified since calibration" : "");
  const useProfile = !!imported && withProfile;
  return (
    <details className="fidelity calibration" data-testid="calibration-panel">
      <summary>
        Calibration and model validation <i className="m">{status}</i>
      </summary>
      <p className="note">A calibration status says where {robot.id}'s numbers came from, not how accurate the simulation is.</p>
      <div className="calib-actions">
        <button
          disabled={busy}
          onClick={() =>
            run<Imported>("calibration_import", {}, (v) => {
              kept.set(key, v);
              setImported(v);
              setPreview(null);
            })
          }
        >
          Import profile…
        </button>
        <button disabled={busy} onClick={() => run<Exported>("calibration_export", { slot, origin: origin ?? null, save: true }, (v) => setMessage(v.saved ? `Saved profile ${v.profile.id}. ${v.report.summary}` : "Not saved."))}>
          Export {robot.id} as a profile…
        </button>
        <button disabled={busy} onClick={() => run<{ saved: boolean }>("calibration_template", { save: true }, (v) => setMessage(v.saved ? "Template saved." : "Not saved."))}>
          Save empty template…
        </button>
      </div>
      <p className="explain m">{TEMPLATE_HELP}</p>
      <p className="explain m">
        {origin
          ? `Export keeps the provenance of ${origin.id} for the values it wrote, as long as ${robot.id} has not been edited since; everything else exports as Default.`
          : `Export writes ${robot.id}'s current values as Default. Import the profile ${robot.id} was calibrated with first to keep its provenance.`}
      </p>
      {error && (
        <p className="review" role="alert">
          {error}
        </p>
      )}
      {message && (
        <p className="note" role="status">
          {message}
        </p>
      )}
      {imported && (
        <>
          <ImportSummary imported={imported} />
          <div className="calib-actions">
            <button disabled={busy} onClick={() => run<ApplyResult>("calibration_apply", { slot, profile: imported.profile }, setPreview)}>
              Preview on {robot.id}
            </button>
          </div>
        </>
      )}
      {preview && (
        <>
          <PreviewTable result={preview} />
          {pending && <p className="review">Apply or discard the builder edits first: this preview was computed for {robot.id} as last applied.</p>}
          <div className="calib-actions">
            <button
              className="primary"
              disabled={busy || locked || pending || !preview.report.calibration}
              title="Applying restarts the match"
              onClick={() => {
                if (confirm(`Apply ${preview.report.profile} to ${robot.id}? ${preview.report.applied.length} quantities change and the match restarts.`)) load(preview.project);
              }}
            >
              Apply profile to {robot.id}
            </button>
            <button className="quiet" onClick={() => setPreview(null)}>
              Discard preview
            </button>
          </div>
        </>
      )}
      <h4>Model validation</h4>
      <p className="explain m">
        Runs {robot.id} through the engine in a synthetic empty arena and compares with a dataset's measured outcomes. Only a holdout dataset that is independent of the profile can validate; metrics the engine cannot simulate are listed as not simulated, never passed.
      </p>
      {imported && (
        <Select aria-label="Simulate with" value={withProfile ? "profile" : "robot"} onValueChange={(v) => setWithProfile(v === "profile")}>
          <option value="profile">{`${robot.id} with ${imported.profile.id} applied first`}</option>
          <option value="robot">{`${robot.id} as applied, no profile (never a holdout validation)`}</option>
        </Select>
      )}
      <div className="calib-actions">
        <button disabled={busy} onClick={() => run<ValidationReport>("model_validate", { slot, ...(useProfile ? { profile: imported!.profile } : {}) }, setReport)}>
          Choose dataset and validate…
        </button>
      </div>
      {report && <ValidationView report={report} />}
    </details>
  );
}
