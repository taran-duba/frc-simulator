// The strategic comparison workspace: a new-experiment form, background jobs with progress,
// the results view of a saved record and the saved-experiments library. Every number shown
// comes from a record or a status the desktop app returned (docs/fidelity/experiment-jobs.md).
import { ask } from "./confirm";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Select } from "./Select";
import type { Info, Robot, Season } from "./types";
import { archetypes, type Archetype } from "./robots";
import { changedFields, displayBounds, distinct, phrase, playedRobots, text, unit, type UnitSystem } from "./parameters";
import {
  ROLES,
  SEED_NOTE,
  SEED_PRESETS,
  SIMULATED_NOTE,
  MAX_SWEEP_VALUES,
  FAILURE_KINDS,
  anyFailures,
  armLabels,
  caveatOf,
  changeRows,
  failureLabels,
  failureRows,
  firstPoll,
  movedFields,
  parameterOptions,
  nextPoll,
  pickUp,
  setting,
  type FailureRow,
  type Poll,
  check,
  coverage,
  emptyForm,
  errorText,
  exportRecord,
  forCore,
  headline,
  importInto,
  inputsLabel,
  inputsShort,
  interval,
  isDamaged,
  isLegacy,
  isRange,
  isSweep,
  kindHelp,
  kindLabel,
  levelName,
  orderLabel,
  loadList,
  metricLabels,
  metricNotes,
  bestOf,
  startProblem,
  metricUnits,
  num,
  parameterText,
  parseValues,
  primaryOf,
  rebuild,
  requestPlan,
  runsOf,
  otherHalf,
  siblingOf,
  seedDifferences,
  signed,
  sources,
  statusLabel,
  sweepMetrics,
  unitText,
  valuesSource,
  verdictLabel,
  withUnit,
  type Change,
  type Constant,
  type Coverage,
  type ExperimentRecord,
  type Form,
  type Invoke,
  type JobStatus,
  type Kind,
  type LegacyRecord,
  type ListEntry,
  type MetricSummary,
  type Opened,
  type Plan,
  type RobotProvenance,
  type Row,
  type SeedDifference,
  type StartRequest,
  type Summary,
  type SweepRecord,
  type Verdict,
} from "./experiments";
import { Bars, Icon, Modal, Stat, Tip } from "./ui";
import { CompareSummary } from "./CompareSummary";
import { AdviceGroups } from "./GameAdvice";
import { RangeResult } from "./RangeResult";
import { StartPicker } from "./StartPicker";
import "./experiment.css";

const desktop: Invoke = (op, data = null) => invoke("command", { op, data });

// --- Results ------------------------------------------------------------------------------

/** The verdict for one metric. Every verdict uses the same block, so an inconclusive answer is as visible as a decisive one. */
export function VerdictBlock({ metric, verdict, cov }: { metric: MetricSummary; verdict: Verdict; cov: Coverage }) {
  const h = headline(metric, verdict, cov);
  return (
    <section className="verdict" data-verdict={verdict} aria-label="Headline result">
      <span className="tag">{verdictLabel[verdict]}</span>
      <strong className="verdict-title">{h.title}</strong>
      {h.body.map((b) => (
        <p key={b}>{b}</p>
      ))}
      {h.next && (
        <p className="next">
          <b>Next step:</b> {h.next}
        </p>
      )}
      <p className="note">{SIMULATED_NOTE}</p>
    </section>
  );
}

/** Paired differences per seed as a dot strip with the mean and its 95% interval. SVG, one series, ink. */
export function DiffStrip({ diffs, metric }: { diffs: SeedDifference[]; metric: MetricSummary }) {
  const p = metric.paired;
  if (!diffs.length || !p) return null;
  // Seeds with the same difference stack upward; the drawing grows so none leaves it.
  const counts = new Map<number, number>();
  for (const d of diffs) counts.set(d.d, (counts.get(d.d) ?? 0) + 1);
  const tallest = Math.max(...counts.values()),
    step = tallest > 8 ? 5 : 9,
    top = 8 + (tallest - 1) * step;
  const base = top + 28,
    W = 560,
    H = base + 56,
    L = 16,
    R = 16,
    values = [0, ...diffs.map((d) => d.d), ...(p.ci95 ?? [])];
  let lo = Math.min(...values),
    hi = Math.max(...values);
  if (lo === hi) [lo, hi] = [lo - 1, hi + 1];
  const pad = (hi - lo) * 0.06;
  [lo, hi] = [lo - pad, hi + pad];
  const x = (v: number) => L + ((v - lo) / (hi - lo)) * (W - L - R);
  const stack = new Map<number, number>();
  // Axis labels: the smallest value, zero and the largest, dropping any too close to zero to read.
  const ticks = [lo + pad, hi - pad].filter((v) => Math.abs(x(v) - x(0)) > 36);
  const u = unitText(metric.unit);
  return (
    <figure className="strip">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`B minus A in ${metric.label.toLowerCase()} for each of ${diffs.length} seeds, with the mean and its 95% interval`}>
        <line className="zero" x1={x(0)} x2={x(0)} y1={4} y2={base + 22} />
        {p.ci95 && <rect className="ci" x={x(p.ci95[0])} width={Math.max(1, x(p.ci95[1]) - x(p.ci95[0]))} y={base + 14} height={6} rx={3} />}
        <line className="mean" x1={x(p.mean)} x2={x(p.mean)} y1={base + 8} y2={base + 26} />
        {diffs.map((d) => {
          const k = stack.get(d.d) ?? 0;
          stack.set(d.d, k + 1);
          return (
            <circle key={d.seed} className="dot" cx={x(d.d)} cy={base - k * step} r={step > 5 ? 4 : 2.5}>
              <title>{`Seed ${d.seed}: A ${num(d.a)}, B ${num(d.b)}, B − A ${withUnit(signed(d.d), metric.unit)}`}</title>
            </circle>
          );
        })}
        <line className="axis" x1={L} x2={W - R} y1={base + 30} y2={base + 30} />
        {[0, ...ticks].map((v) => (
          <text key={v} x={x(v)} y={base + 44} textAnchor="middle">
            {signed(v)}
          </text>
        ))}
      </svg>
      <figcaption>
        B − A per seed{u ? ` (${u})` : ""}: one dot per seed, the tall tick is the mean, the bar its 95% interval. Right of 0 means B was higher.
      </figcaption>
    </figure>
  );
}

const stat = (d: { mean: number } | null) => (d ? num(d.mean) : "—");
/** True when the label already says the unit ("Direct points" in points), so it is not repeated. */
const named = (label: string, u: string) => new RegExp(`\\b${unitText(u).split("/")[0]}\\b`, "i").test(label);
export function MetricTable({ summary, labels }: { summary: Summary; labels: [string, string] }) {
  return (
    <div className="stacked">
      <table className="metrics">
        <thead>
          <tr>
            <th>Metric (mean per match)</th>
            <th>A</th>
            <th>B</th>
            <th>B − A</th>
            <th>95% interval</th>
            <th title="Seeds where B did better, the same, worse">Better / same / worse</th>
            <th>Verdict</th>
          </tr>
        </thead>
        <tbody>
          {summary.metrics.map((m) => (
            <tr key={m.key} className={m.key === summary.primary ? "primary-row" : undefined}>
              <th>
                {m.label}
                {unitText(m.unit) && !named(m.label, m.unit) && <small> {unitText(m.unit)}</small>}
                {metricNotes[m.key] && <small className="metric-note"> {metricNotes[m.key]}</small>}
              </th>
              <td>{stat(m.baseline)}</td>
              <td>{stat(m.variant)}</td>
              <td>{m.paired ? signed(m.paired.mean) : "—"}</td>
              <td>{m.paired?.ci95 ? `${signed(m.paired.ci95[0])} to ${signed(m.paired.ci95[1])}` : "—"}</td>
              <td>{m.paired ? `${m.paired.better}/${m.paired.equal}/${m.paired.worse}` : "—"}</td>
              <td>{m.paired ? verdictLabel[m.paired.verdict] : "—"}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="note">
        A is “{labels[0]}”, B is “{labels[1]}”. Each verdict is that metric's own; only the headline metric answers the question, and the other rows are not corrected for being read
        together. {SIMULATED_NOTE} A dash means the metric was not produced.
      </p>
    </div>
  );
}

export function MatchResults({ summary }: { summary: Summary }) {
  const line = (r: Summary["baseline_results"]) => `won ${r.wins}, tied ${r.ties}, lost ${r.losses}`;
  return (
    <p>
      Simulated match results over {summary.pairs} {summary.pairs === 1 ? "seed" : "seeds"}: A {line(summary.baseline_results)}; B {line(summary.variant_results)}. {SIMULATED_NOTE}
    </p>
  );
}

export function Changes({ changes, season }: { changes: Change[]; season: Season }) {
  const rows = changeRows(changes, season);
  return (
    <table className="changes">
      <thead>
        <tr>
          <th>What changed ({rows.length})</th>
          <th>A</th>
          <th>B</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r, i) => (
          <tr key={i}>
            <th>
              {r.robot && <b>{r.robot} · </b>}
              <span className="m">{r.field}</span>
            </th>
            <td className="m">{r.a}</td>
            <td className="m">{r.b}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function HeldConstant({ items }: { items: Constant[] }) {
  return (
    <ul className="held">
      {items.map((c) => (
        <li key={c.key}>{c.text}</li>
      ))}
    </ul>
  );
}

/** Per robot: nominal or uncertain inputs, and where its values came from. */
export function Provenance({ robots, variant }: { robots: RobotProvenance[]; variant?: RobotProvenance[] }) {
  const same = !variant || JSON.stringify(variant) === JSON.stringify(robots);
  const table = (list: RobotProvenance[], caption?: string) => (
    <table className="provenance">
      {caption && <caption>{caption}</caption>}
      <thead>
        <tr>
          <th>Robot</th>
          <th>Inputs</th>
          <th>Values</th>
          <th>Driver and control</th>
        </tr>
      </thead>
      <tbody>
        {list.map((r) => (
          <tr key={r.index}>
            <th>
              <span className={"chip " + (r.side ? "red" : "blue")}>{r.id}</span>
            </th>
            <td>{inputsShort(r.inputs)}</td>
            <td>{valuesSource(r)}</td>
            <td>
              {[r.driver ? `Driver profile ${r.driver}` : null, r.role ? `${r.role} bot` : null, r.control].filter(Boolean).join(" · ")}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
  return same ? table(robots, variant ? "Same in A and B" : undefined) : (
    <>
      {table(robots, "A")}
      {table(variant!, "B")}
    </>
  );
}

export function Limitations({ items }: { items: string[] }) {
  return (
    <ul className="limits">
      {items.map((l) => (
        <li key={l}>{l}</li>
      ))}
    </ul>
  );
}

function Facts({ children }: { children: ReactNode }) {
  return <p className="facts m">{children}</p>;
}
const seedList = (s: number[]) => (s.length > 12 ? `${s.slice(0, 12).join(", ")}, …` : s.join(", "));

/**
 * Mechanism failures per match for every robot in each arm, from the per-trial counts the core
 * stored (failures.intake_miss and the rest). Shown whenever any trial had one.
 */
export function FailureTable({ rows, labels }: { rows: FailureRow[]; labels: [string, string] }) {
  if (!anyFailures(rows)) return <p className="note">Mechanism failures: none in any trial (intake misses, feed jams, failed placements, climb slips).</p>;
  const cell = (c: FailureRow["a"], k: (typeof FAILURE_KINDS)[number]) => (c ? num(c[k]) : "—");
  return (
    <>
      <h4>Mechanism failures per match</h4>
      <table className="failures" data-testid="failures">
        <thead>
          <tr>
            <th>Robot</th>
            {FAILURE_KINDS.map((k) => (
              <th key={k} colSpan={2}>
                {failureLabels[k]}
              </th>
            ))}
          </tr>
          <tr>
            <th />
            {FAILURE_KINDS.map((k) => [
              <th key={k + "a"} title={labels[0]}>
                A
              </th>,
              <th key={k + "b"} title={labels[1]}>
                B
              </th>,
            ])}
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.id}>
              <th>
                <span className={"chip " + (r.side ? "red" : "blue")}>{r.id}</span>
              </th>
              {FAILURE_KINDS.map((k) => [<td key={k + "a"}>{cell(r.a, k)}</td>, <td key={k + "b"}>{cell(r.b, k)}</td>])}
            </tr>
          ))}
        </tbody>
      </table>
      <p className="note">Mean events per simulated match over the seeds each arm finished, as the engine logged them. {SIMULATED_NOTE}</p>
    </>
  );
}

export function ExperimentResult({ record: r, name, units }: { record: ExperimentRecord; name: string; units: UnitSystem }) {
  const m = primaryOf(r.summary),
    s = r.spec,
    labels = armLabels(s, units),
    diffs = m ? seedDifferences(r.trials, s.slot, m.key) : [];
  return (
    <article className="result" data-testid="result">
      <h3>{name}</h3>
      {!s.question.startsWith("Which scores more, ") && <p className="question">{s.question}</p>}
      <CompareSummary record={r} units={units} />
      <details className="section">
      <summary>Statistics</summary>
      {m ? <VerdictBlock metric={m} verdict={r.summary.verdict} cov={coverage(r)} /> : <p className="review">The headline metric is missing from this record.</p>}
      {m && m.baseline && m.variant && (
        <Bars
          title={`Mean ${m.label.toLowerCase()} per match`}
          unit={unitText(m.unit)}
          rows={[
            { label: labels[0], value: m.baseline.mean, shown: num(m.baseline.mean), tone: "muted" },
            { label: labels[1], value: m.variant.mean, shown: num(m.variant.mean), tone: "ink" },
          ]}
        />
      )}
      {m && <DiffStrip diffs={diffs} metric={m} />}
      {m && diffs.length > 0 && (
        <details>
          <summary>Per-seed values of {m.label.toLowerCase()}</summary>
          <table>
            <thead>
              <tr>
                <th>Seed</th>
                <th>A</th>
                <th>B</th>
                <th>B − A</th>
              </tr>
            </thead>
            <tbody>
              {diffs.map((d) => (
                <tr key={d.seed}>
                  <th>{d.seed}</th>
                  <td>{num(d.a)}</td>
                  <td>{num(d.b)}</td>
                  <td>{signed(d.d)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </details>
      )}
      <h4>All metrics</h4>
      <MetricTable summary={r.summary} labels={labels} />
      <FailureTable rows={failureRows(r.trials)} labels={labels} />
      <MatchResults summary={r.summary} />
      </details>
      <details className="section">
      <summary>Build differences</summary>
      {s.parameter && (
        <p>
          {s.baseline.season.robots[s.slot]?.id} {forParameter(s.parameter.id)}: A runs {parameterText(s.parameter.id, s.parameter.baseline_effective, s.parameter.unit, units)}, B runs{" "}
          {parameterText(s.parameter.id, s.parameter.variant_effective, s.parameter.unit, units)} (entered {parameterText(s.parameter.id, s.parameter.entered, s.parameter.unit, units)}).
        </p>
      )}
      {s.kind !== "SingleVariable" && (
        <p className="review">
          {s.kind === "Archetype" ? "A two-robot" : "An alliance"} comparison changes {r.changes.length} {r.changes.length === 1 ? "field" : "fields"} at once. The result says which
          configuration did better here, not which change caused it.
        </p>
      )}
      <Changes changes={r.changes} season={s.baseline.season} />
      <p className="note">Stored engine values: SI units and 0.01 s ticks.</p>
      <h4>Held constant</h4>
      <HeldConstant items={r.held_constant} />
      </details>
      <details className="section">
      <summary>Where the numbers come from</summary>
      <Facts>
        {kindLabel[s.kind]} · focus {s.baseline.season.robots[s.slot]?.id} · {statusLabel[r.status]} · {r.summary.pairs} of {r.summary.requested} seeds ({seedList(s.seeds)}) ×
        2 arms · {inputsShort(r.provenance.inputs)} inputs · engine {r.engine.version}
        {r.created ? ` · run ${r.created}` : ""}
      </Facts>
      <p className="note">{inputsLabel[r.provenance.inputs]}.</p>
      <Provenance robots={r.provenance.baseline} variant={r.provenance.variant} />
      {r.failures.length > 0 && (
        <>
          <h4>Failed trials ({r.failures.length})</h4>
          <ul className="limits">
            {r.failures.map((f) => (
              <li key={f.seed + f.arm}>
                Seed {f.seed}, {f.arm === "Baseline" ? "A" : "B"}: {f.error}
              </li>
            ))}
          </ul>
        </>
      )}
      </details>
      <details className="section">
      <summary>Model limitations (from the record)</summary>
      <Limitations items={r.summary.limitations} />
      </details>
    </article>
  );
}
const forParameter = (id: string) => forCore(id)?.label.toLowerCase() ?? id;

export function SweepResult({ record: r, name, units }: { record: SweepRecord; name: string; units: UnitSystem }) {
  const a = r.analysis,
    label = sweepMetrics.find((m) => m.key === a.metric)?.label ?? metricLabels[a.metric] ?? a.metric,
    mu = unitText(metricUnits[a.metric] ?? ""),
    per = mu ? ` (${mu})` : "",
    ref = r.points[0],
    // No value is best when another shares its mean, also in records written before ties were recognised.
    best = bestOf(r),
    v = (x: number) => parameterText(r.parameter.id, x, r.parameter.unit, units);
  const diminishing = a.notes.filter((n) => n.startsWith("Diminishing returns")),
    reversal = a.notes.filter((n) => n.startsWith("The mean difference from the reference") || n.startsWith("Some values differ from the reference")),
    other = a.notes.filter((n) => !diminishing.includes(n) && !reversal.includes(n));
  return (
    <article className="result" data-testid="result">
      <h3>{name}</h3>
      <p className="question">{r.spec.question}</p>
      {r.status !== "Complete" && (
        <p className="review">
          {r.status}: the statistics cover {a.matched} of {r.spec.seeds.length} requested seeds. Run it to completion before relying on it.
        </p>
      )}
      <Bars
        title={`Mean ${label.toLowerCase()} at each value`}
        unit={mu}
        rows={r.points.map((p, i) => ({ label: v(p.effective), value: p.stats?.mean ?? 0, shown: p.stats ? num(p.stats.mean) : "—", tone: best !== null && p.effective === best ? "ink" : "muted", note: i === 0 ? "reference" : undefined }))}
      />
      <table className="sweep">
        <thead>
          <tr>
            <th>{r.parameter.label}</th>
            <th>
              Mean {label.toLowerCase()}
              {named(label, metricUnits[a.metric] ?? "") ? "" : per}
            </th>
            <th>Range{per}</th>
            <th>vs reference{per}</th>
            <th>95% interval{per}</th>
            <th>Verdict</th>
          </tr>
        </thead>
        <tbody>
          {r.points.map((p, i) => (
            <tr key={i} className={i === 0 ? "primary-row" : undefined}>
              <th>
                {v(p.effective)}
                {p.effective !== p.entered && <small> entered {v(p.entered)}</small>}
                {i === 0 && <small> reference</small>}
              </th>
              <td>{p.stats ? num(p.stats.mean) : "—"}</td>
              <td>{p.stats ? `${num(p.stats.min)} to ${num(p.stats.max)}` : "—"}</td>
              <td>{p.paired ? signed(p.paired.mean) : "—"}</td>
              <td>{p.paired ? interval(p.paired.ci95, "") : "—"}</td>
              <td>{p.paired ? verdictLabel[p.paired.verdict] : "—"}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="note">
        Each value is compared with the reference ({ref ? v(ref.effective) : "the first value"}) on the same seeds. {SIMULATED_NOTE}
        {best !== null && ` The value with the best mean is ${v(best)}; that is not a significance claim, read it with the verdicts.`}
      </p>
      {a.reversal && (
        <section className="verdict" data-verdict="Reversal" aria-label="Reversal">
          <span className="tag">Reversal</span>
          <strong className="verdict-title">The answer may depend on the value chosen</strong>
          {reversal.map((n) => (
            <p key={n}>{n}</p>
          ))}
        </section>
      )}
      {a.diminishing_returns && (
        <section className="verdict" data-verdict="Diminishing" aria-label="Diminishing returns">
          <span className="tag">Diminishing returns</span>
          <strong className="verdict-title">Later steps gain less</strong>
          {diminishing.map((n) => (
            <p key={n}>{n}</p>
          ))}
        </section>
      )}
      {other.map((n) => (
        <p key={n} className="note">
          {n}
        </p>
      ))}
      <SweepFailures points={r.points} slot={r.spec.slot} robot={r.parameter.robot} value={v} />
      <details className="section">
      <summary>Where the numbers come from</summary>
      <Facts>
        {kindLabel.Sensitivity} · {r.parameter.label} on {r.parameter.robot} · {statusLabel[r.status]} · {a.matched} of {r.spec.seeds.length} seeds matched across {r.points.length} values ·{" "}
        {inputsShort(r.inputs)} inputs · engine {r.engine.version}
        {r.created ? ` · run ${r.created}` : ""}
      </Facts>
      <p className="note">{inputsLabel[r.inputs]}. Held constant: everything except {r.parameter.label.toLowerCase()} on {r.parameter.robot}; every value runs the same seeds.</p>
      <Provenance robots={r.provenance} />
      {r.failures.length > 0 && (
        <>
          <h4>Failed trials ({r.failures.length})</h4>
          <ul className="limits">
            {r.failures.map((f) => (
              <li key={f.entered + "/" + f.seed}>
                {v(f.entered)}, seed {f.seed}: {f.error}
              </li>
            ))}
          </ul>
        </>
      )}
      </details>
      <details className="section">
      <summary>Model limitations (from the record)</summary>
      <Limitations items={r.limitations} />
      </details>
    </article>
  );
}

/** The focus robot's mechanism failures per match at each swept value, when any trial had one. */
export function SweepFailures({ points, slot, robot, value }: { points: SweepRecord["points"]; slot: number; robot: string; value: (x: number) => string }) {
  const rows = points.map((p) => ({ p, row: failureRows(p.trials.map((t) => ({ metrics: t.metrics }))).find((x) => x.id === robot) }));
  if (!rows.some(({ row }) => row && anyFailures([row]))) return null;
  return (
    <>
      <h4>Mechanism failures of {robot} per match</h4>
      <table className="failures" data-testid="sweep-failures" data-slot={slot}>
        <thead>
          <tr>
            <th>Value</th>
            {FAILURE_KINDS.map((k) => (
              <th key={k}>{failureLabels[k]}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(({ p, row }, i) => (
            <tr key={i}>
              <th>{value(p.effective)}</th>
              {FAILURE_KINDS.map((k) => (
                <td key={k}>{row?.a ? num(row.a[k]) : "—"}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** A version 1 record: one seed, read-only, labelled legacy. */
export function LegacyResult({ record: r, name }: { record: LegacyRecord; name: string }) {
  const m = primaryOf(r.summary);
  return (
    <article className="result" data-testid="result">
      <h3>{name}</h3>
      <p className="review">
        Legacy record (version 1): one seed, one simulated match per setting, read-only. It cannot show a reliable difference; run a new experiment with at least 5 seeds.
      </p>
      <Facts>
        {r.parameter.label} on {r.robot} · seed {r.seed} · {r.mode}
      </Facts>
      {r.notes.map((n) => (
        <p key={n}>{n}</p>
      ))}
      {m && <VerdictBlock metric={m} verdict={r.summary.verdict} cov={coverage(r)} />}
      <h4>What changed between A and B</h4>
      <Changes changes={r.changes} season={{ robots: Array.from({ length: r.slot + 1 }, (_, i) => ({ id: i === r.slot ? r.robot : `robot ${i}` })) } as unknown as Season} />
      <MetricTable summary={r.summary} labels={["A: as saved", "B: changed setting"]} />
      <h4>Model limitations (from the record)</h4>
      <Limitations items={r.summary.limitations} />
    </article>
  );
}

export function ResultView({ opened, units }: { opened: Opened; units: UnitSystem }) {
  const r = opened.record,
    advice = opened.advice;
  return (
    <>
      {isLegacy(r) ? (
        <LegacyResult record={r} name={opened.name} />
      ) : isSweep(r) ? (
        <SweepResult record={r} name={opened.name} units={units} />
      ) : isRange(r) ? (
        <RangeResult record={r} name={opened.name} />
      ) : (
        <ExperimentResult record={r} name={opened.name} units={units} />
      )}
      {advice && (
        <details className="section" data-testid="match-advice">
          <summary>What these matches showed about this game ({advice.found.length})</summary>
          <p className="note">
            Read from the {advice.matches} {advice.matches === 1 ? "match" : "matches"} robot A played here as it was set up. It is about the game and its bots, not about which robot is better.
          </p>
          {advice.found.length ? <AdviceGroups items={advice.found} /> : <p>Nothing stood out: bots used every scoring place they could, and no foul kept repeating.</p>}
        </details>
      )}
    </>
  );
}

// --- Jobs ---------------------------------------------------------------------------------

export function JobPanel({ status: j, cancel, units = "metric", trouble = null }: { status: JobStatus; cancel: () => void; units?: UnitSystem; trouble?: string | null }) {
  const live = j.state === "queued" || j.state === "running";
  const m = j.partial ? primaryOf(j.partial) : undefined;
  return (
    <section className="job" aria-live="polite" data-testid="job">
      <h3>
        {live ? "Running" : j.state === "complete" ? "Finished" : j.state === "cancelled" ? "Cancelled" : "Failed"}: {j.name}
      </h3>
      <progress value={j.completed} max={j.total || 1} />
      <p className="m">
        {j.completed} of {j.total} trials · {j.threads} {j.threads === 1 ? "worker" : "workers"} · {num(j.elapsed_s)} s{j.cancel_requested && live ? " · stopping after the current trials" : ""}
      </p>
      {live && (
        <button disabled={j.cancel_requested} onClick={cancel}>
          Cancel
        </button>
      )}
      {j.failures.length > 0 && (
        <p className="review">
          {j.failures.length} {j.failures.length === 1 ? "trial" : "trials"} failed:{" "}
          {j.failures.map((f) => `seed ${f.seed}${f.arm ? (f.arm === "Baseline" ? " A" : " B") : ""} (${f.error})`).join("; ")}
        </p>
      )}
      {j.message && <p>{j.message}</p>}
      {trouble && (
        <p className="alert" role="alert">
          {trouble}
        </p>
      )}
      {live && j.partial && m && (
        <details className="section">
          <summary>Results so far</summary>
          <VerdictBlock metric={m} verdict={m.paired?.verdict ?? "Inconclusive"} cov={{ status: "Running", requested: j.partial.requested, pairs: j.partial.pairs }} />
          <MetricTable summary={j.partial} labels={j.plan && "changes" in j.plan ? armLabels(j.plan, units) : ["A", "B"]} />
        </details>
      )}
    </section>
  );
}

// --- Saved experiments --------------------------------------------------------------------

export function SavedList({
  rows,
  busy,
  open,
  rename,
  remove,
  exportOne,
  importFile,
}: {
  rows: ListEntry[];
  busy: boolean;
  open: (id: string) => void;
  rename: (id: string, name: string) => void;
  remove: (id: string) => void;
  exportOne: (id: string) => void;
  importFile: (comparison: boolean) => void;
}) {
  const [editing, edit] = useState<string | null>(null),
    [draft, setDraft] = useState("");
  return (
    <section className="saved" data-testid="saved">
      <h3>Saved experiments ({rows.length})</h3>
      <div className="action-row">
        <button disabled={busy} onClick={() => importFile(false)}>
          Import…
        </button>
        <button className="quiet" disabled={busy} onClick={() => importFile(true)}>
          Import the version 1 comparison
        </button>
      </div>
      <p className="note">Newest first. Importing always adds a new entry; nothing saved is replaced. Version 1 comparisons open read-only as legacy records.</p>
      {!rows.length && <p>No saved experiments yet. Finished runs are saved here automatically.</p>}
      <ul className="rows">
        {rows.map((r) =>
          isDamaged(r) ? (
            <li key={r.id} className="row-damaged">
              <b>Unreadable record</b> <span className="m">{r.saved}</span>
              <p className="review">{errorText(r.error)}</p>
              <button disabled={busy} onClick={() => remove(r.id)}>
                Delete…
              </button>
            </li>
          ) : (
            <li key={r.id}>
              {editing === r.id ? (
                <form
                  className="name-form"
                  onSubmit={(e) => {
                    e.preventDefault();
                    rename(r.id, draft);
                    edit(null);
                  }}
                >
                  <label>
                    Name
                    <input aria-label="New name" value={draft} maxLength={120} onChange={(e) => setDraft(e.target.value)} />
                  </label>
                  <div className="action-row">
                    <button className="primary" disabled={!draft.trim()}>
                      Save name
                    </button>
                    <button type="button" onClick={() => edit(null)}>
                      Keep name
                    </button>
                  </div>
                </form>
              ) : (
                <b>{r.name}</b>
              )}
              <p className="m facts">
                {kindLabel[r.kind]}
                {r.legacy ? " · legacy" : ""} · {r.seeds === r.covered ? `${r.seeds} ${r.seeds === 1 ? "seed" : "seeds"}` : `covers ${r.covered} of ${r.seeds} seeds`} ·{" "}
                {statusLabel[r.status]} · {r.order ? orderLabel[r.order] : r.verdict ? (r.primary && r.primary !== "focus.direct_points" ? `${(metricLabels[r.primary] ?? r.primary).toLowerCase()}: ` : "") + verdictLabel[r.verdict] : r.best_shared ? "no single best mean" : r.best !== null ? `best mean at ${num(r.best)} (stored engine value; open it for units)` : "no verdict"}
                {r.inputs ? ` · ${inputsShort(r.inputs)}` : ""} · saved {r.saved.slice(0, 16).replace("T", " ")} UTC
              </p>
              <p>{r.question}</p>
              <div className="action-row">
                <button disabled={busy} onClick={() => open(r.id)}>
                  Open
                </button>
                <button
                  disabled={busy}
                  onClick={() => {
                    setDraft(r.name);
                    edit(r.id);
                  }}
                >
                  Rename
                </button>
                <button disabled={busy} onClick={() => exportOne(r.id)}>
                  Export…
                </button>
                <button disabled={busy} onClick={() => remove(r.id)}>
                  Delete…
                </button>
              </div>
            </li>
          ),
        )}
      </ul>
    </section>
  );
}

// --- The new-experiment form --------------------------------------------------------------

export function PlanPreview({ plan, season }: { plan: Plan; season: Season }) {
  if (plan.kind === "Sensitivity")
    return (
      <div className="stacked" data-testid="plan">
        <p>
          The engine will run {plan.effective.length} values × {plan.seeds.length} seeds = {plan.trials} simulated matches. Headline metric: {metricLabels[plan.primary] ?? plan.primary}.
        </p>
        <p className="note">Everything except this setting on the focus robot is held constant, and every value runs the same seeds.</p>
      </div>
    );
  if (plan.kind === "Range") {
    const robots = plan.trials / plan.seeds.length / plan.levels.length;
    return (
      <div className="stacked" data-testid="plan">
        <p>
          The engine will run {plan.trials} simulated matches: {robots === 1 ? "one robot" : `${robots} robots`}, {plan.levels.length} levels, {plan.seeds.length} matches each. It reads the points the robot scores itself.
        </p>
        <ul className="limits">
          {plan.levels.map((l) => (
            <li key={l.id}>{levelName(l)}</li>
          ))}
        </ul>
        <p className="note">Only this robot's driver changes between levels. Every level plays the same seeds, with the same partners and opponents.</p>
      </div>
    );
  }
  return (
    <div className="stacked" data-testid="plan">
      <p>
        The engine will run {plan.seeds.length} seeds × 2 arms = {plan.trials} simulated matches. Headline metric: {metricLabels[plan.primary] ?? plan.primary}.
      </p>
      <Changes changes={plan.changes} season={season} />
      <h4>Held constant</h4>
      <HeldConstant items={plan.held_constant} />
    </div>
  );
}

const KINDS: Kind[] = ["Archetype", "Range", "SingleVariable", "Alliance", "Sensitivity"];
/** Jobs waiting for the running one, kept here with their form so leaving the page does not drop them. */
let waiting: { request: StartRequest; form: Form; saved: boolean }[] = [];

/** The form, rendered from its state. `plan` is the engine's preview of the current request. */
export function NewExperiment({
  form: f,
  set,
  robots,
  units,
  saved,
  plan,
  planError,
  running,
  run,
  season,
  step,
}: {
  form: Form;
  set: (f: Form) => void;
  robots: Robot[];
  units: UnitSystem;
  saved: Archetype[];
  plan: Plan | null;
  planError: string;
  running: boolean;
  run: () => void;
  season: Season;
  /** In the wizard, the one step to show (see WIZARD_STEPS); without it the whole form shows. */
  step?: number;
}) {
  const on = (n: number) => step === undefined || step === n;
  const r = robots[f.slot],
    checked = check(f, robots, units, saved, undefined, season),
    p = setting(f.parameter),
    usable = r && p ? p.available(r) : { ok: false as const, reason: "" },
    caveat = r && p && usable.ok ? caveatOf(p, r) : null;
  const patch = (x: Partial<Form>) => set({ ...f, ...x });
  // "robot:n" builds are listed relative to the slot, so they do not carry over to another one.
  const choose = (slot: number) => patch({ slot, value: "", values: "", source: keep(f.source), sourceA: keep(f.sourceA), start: null });
  const keep = (key: string) => (key.startsWith("robot:") ? "" : key);
  const options = r ? sources(robots, saved, f.slot, season, units) : [];
  const group = (list: typeof options) =>
    (["Famous robots", "Saved builds", "Other robots here"] as const).map((g) =>
      list.some((o) => o.group === g) ? (
        <optgroup key={g} label={g}>
          {list
            .filter((o) => o.group === g)
            .map((o) => (
              <option key={o.key} value={o.key} disabled={!!o.illegal}>
                {o.label}
              </option>
            ))}
        </optgroup>
      ) : null,
    );
  // One setting: what A runs and what B would run, live, from the shared parameter definitions.
  let preview: ReactNode = null;
  if (r && p && usable.ok && (f.kind === "SingleVariable" || f.kind === "Sensitivity")) {
    const now = p.effective(r, units),
      limits = displayBounds(p, r, units);
    if (f.kind === "SingleVariable") {
      const typed = f.value.trim() === "" ? null : Number(f.value),
        next = typed !== null && Number.isFinite(typed) ? p.preview(r, typed / unit(p.kind, units).k, units) : null,
        [ta, tb] = next ? distinct(p, now.value, next.value, units) : [text(p, now.value, units), ""],
        moved = next ? movedFields(p, r, typed! / unit(p.kind, units).k) : [];
      preview = (
        <p className="m explain" data-testid="variant-effect">
          A runs {phrase(p, now, units, ta)}. Allowed {limits.min} to {limits.max}
          {limits.unit ? " " + limits.unit : ""}
          {limits.minReason ? ` (minimum: ${limits.minReason})` : ""}.{next && !stepErrors(checked.errors).setup.length ? ` B will run ${phrase(p, next, units, tb)}.` : ""}
          {next && moved.length > 1 && !stepErrors(checked.errors).setup.length
            ? ` It changes ${moved.length} engine settings together: ${moved.map((x) => `${x.field} ${show(x.a)} → ${show(x.b)}`).join(", ")}.`
            : ""}
          {now.notes.map((n) => ` ${n[0].toUpperCase() + n.slice(1)}.`).join("")}
        </p>
      );
    } else {
      const typed = parseValues(f.values).filter(Number.isFinite);
      preview = (
        <p className="m explain">
          Currently {phrase(p, now, units)}. Allowed {limits.min} to {limits.max}
          {limits.unit ? " " + limits.unit : ""}.
          {typed.length > 0 && ` Runs as: ${typed.map((v) => text(p, p.effective(p.write(r, v / unit(p.kind, units).k), units).value, units)).join(", ")}.`}
        </p>
      );
    }
  }
  const whole = f.kind === "Archetype" || f.kind === "Range";
  const built = r && f.kind === "Archetype" && f.source ? rebuild(robots, saved, f.slot, f.source, units, season) : null;
  const late = stepErrors(checked.errors);
  return (
    <section className="new-experiment" data-testid="form">
      {step === undefined && <h3>New experiment</h3>}
      {on(1) && (
        <fieldset className="kinds">
          <legend>Kind</legend>
          {KINDS.map((k) => (
            <label key={k} className={"kind" + (f.kind === k ? " on" : "")}>
              <input type="radio" name="kind" checked={f.kind === k} onChange={() => patch({ kind: k })} />
              <KindArt kind={k} />
              <span>
                <b>{kindLabel[k]}</b>
                <small>{step === undefined ? kindHelp[k] : kindShort[k]}</small>
              </span>
            </label>
          ))}
          {step !== undefined && <p className="note kind-note">{kindHelp[f.kind]}</p>}
        </fieldset>
      )}
      {on(2) && (
        <>
          <label>
            {f.kind === "Alliance" ? "Focus robot (margin is read from its alliance)" : whole ? "Starting spot" : "Focus robot"}
            <Select value={f.slot} onValueChange={(v) => choose(+v)}>
              {robots.map((x, i) => (
                <option key={x.id + i} value={i}>
                  {x.id}
                </option>
              ))}
            </Select>
          </label>
          {whole && r && (
            <>
              <StartPicker season={season} robots={robots} slot={f.slot} start={f.start} set={(start) => patch({ start })} pick={choose} both={f.kind === "Archetype" || !!f.source} />
              {step === 2 && startProblem(planError) && (
                <p className="alert" role="alert">
                  {startProblem(planError)!.replace(/\.$/, "")}. Move {r.id}.
                </p>
              )}
            </>
          )}
          {(f.kind === "SingleVariable" || f.kind === "Sensitivity") && r && (
            <>
              <label>
                {f.kind === "SingleVariable" ? "Change" : "Sweep"}
                <Select value={f.parameter} onValueChange={(v) => patch({ parameter: v, value: "", values: "" })}>
                  {parameterOptions(r, units).map(({ group, options }) => (
                    <optgroup key={group} label={group}>
                      {options.map((o) => (
                        <option key={o.id} value={o.id} disabled={o.disabled}>
                          {o.label}
                        </option>
                      ))}
                    </optgroup>
                  ))}
                </Select>
              </label>
              {!usable.ok && <p className="review">{usable.reason}. Choose another setting.</p>}
              {caveat && (
                <p className="review" data-testid="caveat">
                  {caveat}.
                </p>
              )}
              {f.kind === "SingleVariable" ? (
                <label>
                  New value for B
                  <input aria-label="Variant value" type="number" disabled={!usable.ok} value={f.value} onChange={(e) => patch({ value: e.target.value })} />
                </label>
              ) : (
                <>
                  <label>
                    Values <small>first is the reference, at most {MAX_SWEEP_VALUES}</small>
                    <input aria-label="Swept values" disabled={!usable.ok} value={f.values} placeholder={p && r && usable.ok ? num(p.effective(r, units).value * unit(p.kind, units).k) + ", …" : ""} onChange={(e) => patch({ values: e.target.value })} />
                  </label>
                  <label>
                    Read
                    <Select value={f.metric} onValueChange={(v) => patch({ metric: v })}>
                      {sweepMetrics.map((m) => (
                        <option key={m.key} value={m.key}>
                          {m.label}
                        </option>
                      ))}
                    </Select>
                  </label>
                </>
              )}
              {preview}
            </>
          )}
          {whole && r && (
            <>
              <label>
                Robot A
                <Select value={f.sourceA} onValueChange={(v) => patch({ sourceA: v })}>
                  <option value="">{r.id} as it is set up now</option>
                  {group(options)}
                </Select>
              </label>
              <label>
                Robot B
                <Select value={f.source} onValueChange={(v) => patch({ source: v })}>
                  <option value="">{f.kind === "Range" ? "No second robot" : "Choose a build"}</option>
                  {group(options)}
                </Select>
              </label>
              <label>
                Play
                <Select value={f.kind === "Range" && f.field === "Both" ? "Full" : f.field} onValueChange={(v) => patch({ field: v as Form["field"] })}>
                  {f.kind === "Archetype" && <option value="Both">Alone, then a full 3v3 match</option>}
                  <option value="Solo">Alone on the field</option>
                  <option value="Full">Full 3v3 match</option>
                </Select>
              </label>
              {r.bot && (
                <label>
                  {f.kind === "Range" && !f.source ? "Plays as" : "Both play as"}
                  <Select value={f.role} onValueChange={(v) => patch({ role: v })}>
                    {ROLES.map((role) => (
                      <option key={role} value={role}>
                        {role}
                      </option>
                    ))}
                  </Select>
                </label>
              )}
              {f.kind === "Range" && <p className="note">Leave Robot B empty to see one robot's range. With two, the result also says whether the better one stays better with every driver.</p>}
              <p className="note">
                A Hybrid defends while its goal is inactive, so it scores less in a full match. A full match fills empty places with the game's own robots, the same ones for A and B. {r.id} keeps its id, alliance, start, route and other bot settings, and any force-limited drivetrain, reliability settings, driver profile, calibration reference and shooter spin-up it has; mechanisms and their numbers
                come from the build. Library robots use library estimates, never team figures.
              </p>
              {built && (
                <p className="m explain">
                  Builder fields that differ:{" "}
                  {changedFields(r, built.robot)
                    .map((x) => `${x.field} ${x.a} → ${x.b}`)
                    .join(", ") || "none of the rate fields (other parts differ; see the engine's list below)"}
                  .
                </p>
              )}
            </>
          )}
          {f.kind === "Alliance" && (
            <table className="slots">
              <thead>
                <tr>
                  <th>Robot</th>
                  <th>Build in B</th>
                  <th>Bot role in B</th>
                </tr>
              </thead>
              <tbody>
                {robots.map((x, i) => {
                  const c = f.slots[i] ?? { source: "", role: "" };
                  const put = (y: Partial<typeof c>) => patch({ slots: { ...f.slots, [i]: { ...c, ...y } } });
                  return (
                    <tr key={x.id + i}>
                      <th>
                        <span className={"chip " + (x.side ? "red" : "blue")}>{x.id}</span>
                        {i === f.slot && <small> focus</small>}
                      </th>
                      <td>
                        <Select value={c.source} onValueChange={(v) => put({ source: v })}>
                          <option value="">Unchanged</option>
                          {group(sources(robots, saved, i, season, units))}
                        </Select>
                      </td>
                      <td>
                        {x.bot ? (
                          <Select value={c.role || x.bot.role} onValueChange={(v) => put({ role: v })}>
                            {ROLES.map((role) => (
                              <option key={role} value={role}>
                                {role}
                                {role === x.bot!.role ? " (as now)" : ""}
                              </option>
                            ))}
                          </Select>
                        ) : (
                          <small>no bot policy</small>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
          {step === 2 && late.setup.length > 0 && (
            <ul className="errors quiet" data-testid="step-errors">
              {late.setup.map((e) => (
                <li key={e}>{e}</li>
              ))}
            </ul>
          )}
        </>
      )}
      {on(3) && (
        <>
          <fieldset className="seeds">
            <legend>Matches per robot</legend>
            <div className="seed-picks">
              {SEED_PRESETS.map((n) => (
                <button key={n} type="button" aria-pressed={f.seeds === n} className={"seed-pick" + (f.seeds === n ? " on" : "")} onClick={() => patch({ seeds: n })}>
                  <SeedDots n={n} />
                  <b>{n}</b>
                  <small>{n === 5 ? "quick look" : n === 10 ? "firmer" : "steadiest"}</small>
                </button>
              ))}
            </div>
            <small>{SEED_NOTE}</small>
          </fieldset>
          <label className="column">
            Question
            <textarea aria-label="Question" placeholder="What do you want to find out? For example: does a faster intake raise B1's direct points?" value={f.question} onChange={(e) => patch({ question: e.target.value })} />
          </label>
          <label>
            Name <small>optional; the engine names it otherwise</small>
            <input aria-label="Name" value={f.name} maxLength={120} onChange={(e) => patch({ name: e.target.value })} />
          </label>
          {step === 3 && late.question.length > 0 && (
            <ul className="errors quiet" data-testid="step-errors">
              {late.question.map((e) => (
                <li key={e}>{e}</li>
              ))}
            </ul>
          )}
        </>
      )}
      {on(4) && (
        <>
          {checked.notes.map((n) => (
            <p key={n} className="note">
              {n}
            </p>
          ))}
          {checked.errors.length > 0 ? (
            <ul className="errors" data-testid="form-errors">
              {checked.errors.map((e) => (
                <li key={e}>{e}</li>
              ))}
            </ul>
          ) : planError ? (
            <p className="alert" role="alert">
              {planError}
            </p>
          ) : plan ? (
            <>
              {step === 4 && (
                <div className="stats">
                  <Stat value={plan.trials * (f.kind === "Archetype" && f.field === "Both" ? 2 : 1)} label="simulated matches" />
                  <Stat value={plan.seeds.length} label={plan.seeds.length === 1 ? "seed" : "seeds"} />
                  {plan.kind === "Range" ? (
                    <Stat value={plan.levels.length} label="levels" />
                  ) : (
                    <Stat value={plan.kind === "Sensitivity" ? plan.effective.length : 2} label={plan.kind === "Sensitivity" ? "values" : "versions, A and B"} />
                  )}
                </div>
              )}
              <PlanPreview plan={plan} season={season} />
            </>
          ) : (
            <p className="note">Checking the setup with the engine…</p>
          )}
          {step === undefined && (
            <button className="primary" disabled={!checked.request || !plan || !!planError || running} onClick={run}>
              Run in the background
            </button>
          )}
          {running && <p className="note">One experiment runs at a time. Wait for it or cancel it to start another.</p>}
        </>
      )}
    </section>
  );
}

/** One short line per kind for the wizard's picture cards; the full caveat shows for the chosen one. */
const kindShort: Record<Kind, string> = {
  SingleVariable: "Change one number on one robot",
  Archetype: "Put two builds head to head",
  Alliance: "Change builds or roles across robots",
  Sensitivity: "Try one setting at several values",
  Range: "See what better and worse drivers score",
};
/** The wizard's steps, in order. */
export const WIZARD_STEPS = ["Kind", "What changes", "Matches and question", "Check and run"] as const;
/** The form's problems by the wizard step that fixes them: the question and seed count, or the setup. */
export function stepErrors(errors: string[]) {
  const late = (e: string) => /question|seeds\./i.test(e);
  return { setup: errors.filter((e) => !late(e)), question: errors.filter(late) };
}

/** A small drawing for each kind of experiment: one slider, a swapped robot, an alliance, a sweep. */
function KindArt({ kind }: { kind: Kind }) {
  const ink = { fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  return (
    <svg className="kind-art" viewBox="0 0 48 32" aria-hidden="true">
      {kind === "SingleVariable" && (
        <>
          <path d="M6 16h36" {...ink} />
          <circle cx="30" cy="16" r="5" fill="var(--hl)" stroke="currentColor" strokeWidth="2" />
        </>
      )}
      {kind === "Archetype" && (
        <>
          <rect x="4" y="8" width="16" height="16" rx="2" {...ink} />
          <rect x="28" y="8" width="16" height="16" rx="2" fill="var(--hl)" stroke="currentColor" strokeWidth="2" />
          <path d="M21 16h6M24 13l3 3-3 3" {...ink} />
        </>
      )}
      {kind === "Alliance" && (
        <>
          {[4, 18, 32].map((x, i) => (
            <rect key={x} x={x} y="10" width="12" height="12" rx="2" fill={i === 1 ? "var(--hl)" : "var(--blue-tint)"} stroke="currentColor" strokeWidth="2" />
          ))}
        </>
      )}
      {kind === "Range" && (
        <>
          <path d="M6 9h36M12 16h24M20 23h10" {...ink} />
          <circle cx="42" cy="9" r="3" fill="var(--hl)" stroke="currentColor" strokeWidth="2" />
          <circle cx="36" cy="16" r="3" fill="var(--hl)" stroke="currentColor" strokeWidth="2" />
          <circle cx="30" cy="23" r="3" fill="var(--hl)" stroke="currentColor" strokeWidth="2" />
        </>
      )}
      {kind === "Sensitivity" && (
        <>
          <path d="M4 28h40" {...ink} />
          <path d="M6 24l10-6 10-8 16-4" {...ink} />
          {[
            [6, 24],
            [16, 18],
            [26, 10],
            [42, 6],
          ].map(([x, y]) => (
            <circle key={x} cx={x} cy={y} r="2.5" fill="var(--hl)" stroke="currentColor" strokeWidth="1.5" />
          ))}
        </>
      )}
    </svg>
  );
}
/** Seeds as dots: more dots, more simulated matches behind the answer. */
function SeedDots({ n }: { n: number }) {
  const cols = 10,
    rows = Math.ceil(n / cols);
  return (
    <svg className="seed-dots" viewBox={`0 0 ${cols * 6} 18`} aria-hidden="true">
      {Array.from({ length: n }, (_, i) => (
        <circle key={i} cx={3 + (i % cols) * 6} cy={3 + Math.floor(i / cols) * 6 + (3 - rows) * 3} r="2" />
      ))}
    </svg>
  );
}

/** A stored value in a sentence: numbers as written, a variation as its JSON, absent as "absent". */
const show = (v: unknown) => (v === undefined || v === null ? "absent" : typeof v === "object" ? JSON.stringify(v) : String(v));

// --- The workspace ------------------------------------------------------------------------

export function Workspace({
  info,
  slot,
  select,
  units,
  call = desktop,
  begin,
  started,
  settled,
  onward,
}: {
  info: Info;
  slot: number;
  select: (i: number) => void;
  units: UnitSystem;
  call?: Invoke;
  /** Opens the wizard on this form at this step; `saved` when it is the question kept for next time. */
  begin?: { form: Form; at: number; saved: boolean } | null;
  /** Told the engine's id of each run that starts, and the form it came from. */
  started?: (run: string | undefined, form: Form, saved: boolean) => void;
  /** Told the saved experiments whenever the list loads, which includes each finished run. */
  settled?: (rows: ListEntry[]) => void;
  /** Goes on to picking the next question; absent when there is nothing to pick. */
  onward?: () => void;
}) {
  // Settings read and change the driver profile each bot plays with, the season's included.
  const robots = useMemo(() => playedRobots(info.project.season), [info.project.season]);
  const [form, setForm] = useState<Form>(() => ({
      ...(begin?.form ?? { ...emptyForm(slot), kind: "Archetype" }),
      // A game with one alliance has no full match to play.
      ...(new Set(info.project.season.robots.map((r) => r.side)).size > 1 ? {} : { field: "Solo" }),
    })),
    [saved] = useState<Archetype[]>(archetypes),
    [plan, setPlan] = useState<Plan | null>(null),
    [planError, setPlanError] = useState(""),
    [job, setJob] = useState<JobStatus | null>(null),
    [rows, setRows] = useState<ListEntry[]>([]),
    [opened, setOpened] = useState<Opened | null>(null),
    [busy, setBusy] = useState(false),
    [notice, setNotice] = useState(""),
    [error, setError] = useState(""),
    [poll, setPoll] = useState<Poll>(firstPoll);
  const live = job?.state === "queued" || job?.state === "running";
  const request = check(form, robots, units, saved, info.epoch, info.project.season).request;
  const key = JSON.stringify(request);
  const timer = useRef<number>(undefined),
    reading = useRef<Opened | null>(null),
    // Closing the wizard lets go of the saved question: what is run after that is something else.
    fromSaved = useRef(!!begin?.saved);
  reading.current = opened;

  function change(f: Form) {
    if (f.slot !== form.slot) select(f.slot);
    setForm(f);
  }
  async function attempt<T>(work: () => Promise<T>) {
    setBusy(true);
    setError("");
    try {
      return await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  const refresh = () =>
    attempt(async () => {
      const list = await loadList(call);
      setRows(list);
      settled?.(list);
    });
  async function show(id: string) {
    await attempt(async () => setOpened((await call("experiment_open", { id })) as Opened));
  }
  useEffect(() => {
    void refresh();
    // A job started earlier in this session may still be running: follow it. Transient errors
    // are retried; if the desktop never answers, say so instead of showing no job.
    void pickUp(call).then(({ job: running, error: trouble }) => {
      if (running) setJob(running);
      else if (!trouble) void next();
      if (trouble) setError(trouble);
    });
  }, []);
  // The engine's own preview (diff and held-constant list) of the current request.
  useEffect(() => {
    setPlan(null);
    setPlanError("");
    if (!request) return;
    return requestPlan(call, request, setPlan, setPlanError);
  }, [key]);
  // Poll a running job on the `nextPoll` schedule (backing off on errors, with a visible error
  // after repeated failures); open its record when it is saved.
  useEffect(() => {
    if (!live || !job) return;
    timer.current = window.setTimeout(async () => {
      let s: JobStatus;
      try {
        s = (await call("experiment_status", { job: job.job })) as JobStatus;
      } catch (e) {
        setPoll((p) => nextPoll(p, { ok: false, error: String(e instanceof Error ? e.message : e) }));
        return;
      }
      setPoll(firstPoll);
      setJob({ ...s, plan: job.plan });
      if (s.state !== "queued" && s.state !== "running") {
        await refresh();
        // The second half of a pair finishes behind the first one's open result, which links to it.
        if (s.record && !(reading.current && otherHalf(reading.current.name)?.name === s.record.name)) await show(s.record.id);
        if (s.state === "complete") await next();
        else waiting = [];
      }
    }, poll.delay);
    return () => window.clearTimeout(timer.current);
  }, [job, poll]);
  /** Starts the next waiting job, if any. */
  async function next() {
    const job = waiting.shift();
    if (!job) return;
    await attempt(async () => {
      setPoll(firstPoll);
      try {
        const status = (await call("experiment_start", job.request)) as JobStatus;
        started?.(status.run, job.form, job.saved);
        setJob(status);
      } catch (e) {
        // One job at a time: a job started elsewhere (another window, before a reload) is
        // followed here instead of leaving the page without it.
        if (!/E_BUSY/.test(String(e instanceof Error ? e.message : e))) throw e;
        const { job: running } = await pickUp(call);
        waiting = [];
        if (!running) throw e;
        setJob(running);
        setNotice(`Another experiment (${running.name}) is still running, so yours was not started. It is shown below; start yours when it finishes or after cancelling it.`);
      }
    });
  }
  async function run() {
    if (!request) return;
    setOpened(null);
    // The first result answers the saved question; the other half of a pair must not clear a newer one.
    waiting = runsOf(request, form.field).map((x, i) => ({ request: x, form, saved: i === 0 && fromSaved.current }));
    fromSaved.current = false;
    await next();
  }
  const pair = opened ? siblingOf(rows, opened) : null,
    field = opened ? otherHalf(opened.name)?.field : undefined;
  const [wizard, showWizard] = useState(!!begin),
    [step, setStep] = useState(begin?.at ?? 1),
    [history, showHistory] = useState(false);
  const checked = check(form, robots, units, saved, info.epoch, info.project.season),
    late = stepErrors(checked.errors);
  const blocked = step === 2 ? late.setup.length > 0 || ((form.kind === "Archetype" || form.kind === "Range") && !!startProblem(planError)) : step === 3 ? late.question.length > 0 : false;
  const canRun = !!checked.request && !!plan && !planError && !live;
  return (
    <div className={"experiment workspace" + (opened ? " full" : "")}>
      {opened && (
        <div className="result-bar">
          <button className="with-icon" onClick={() => setOpened(null)}>
            <Icon name="back" />
            Back to field
          </button>
          {pair && (
            <span className="segmented" role="group" aria-label="Match setup">
              {(["Solo", "Full"] as const).map((x) => (
                <button key={x} className={field === x ? "on" : ""} aria-pressed={field === x} disabled={busy} onClick={() => field !== x && void show(pair)}>
                  {x === "Solo" ? "Alone" : "Full match"}
                </button>
              ))}
            </span>
          )}
          <span className="grow" />
          {onward && (
            <button className="with-icon" data-testid="onward" onClick={onward}>
              <Icon name="flag" />
              Pick your next question
            </button>
          )}
          <button className="with-icon" onClick={() => showHistory(true)}>
            <Icon name="history" />
            History
          </button>
          <button
            className="primary with-icon"
            disabled={live}
            onClick={() => {
              setStep(1);
              showWizard(true);
            }}
          >
            <Icon name="plus" />
            New experiment
          </button>
        </div>
      )}
      {!opened && <div className="compare-hero">
        <svg viewBox="0 0 120 72" aria-hidden="true" className="compare-art">
          <path d="M14 62H106" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          <rect x="30" y="30" width="22" height="32" fill="var(--edge)" />
          <rect x="68" y="14" width="22" height="48" fill="currentColor" />
          <rect x="68" y="14" width="22" height="16" fill="var(--hl)" />
        </svg>
        <div>
          <h2>
            Compare robots{" "}
            <Tip label="How to read a comparison">
              Every result is a simulated outcome under this model, never a prediction of a real match. A and B play the same seeds, so each seed gives one paired difference; the interval says how sure that difference is.
            </Tip>
          </h2>
          <p className="lead">Pick two robots or change one setting, and let the engine play both many times.</p>
          <div className="action-row">
            <button
              className="primary with-icon"
              data-testid="new-experiment"
              disabled={live}
              onClick={() => {
                setStep(1);
                showWizard(true);
              }}
            >
              <Icon name="plus" />
              New experiment
            </button>
            <button className="with-icon" data-testid="history" onClick={() => showHistory(true)}>
              <Icon name="history" />
              History{rows.length ? ` (${rows.length})` : ""}
            </button>
          </div>
        </div>
      </div>}
      {error && (
        <p className="alert" role="alert" onClick={() => setError("")}>
          {error}
        </p>
      )}
      {notice && (
        <p className="alert success" role="status" onClick={() => setNotice("")}>
          {notice}
        </p>
      )}
      {job && (live || !opened || opened.id !== job.record?.id) && (
        <JobPanel
          status={job}
          units={units}
          trouble={live ? poll.error : null}
          cancel={() => void attempt(async () => setJob({ ...((await call("experiment_cancel", { job: job.job })) as JobStatus), plan: job.plan }))}
        />
      )}
      {opened ? (
        <ResultView opened={opened} units={units} />
      ) : (
        !job && (
          <div className="empty-state">
            <ol className="how">
              {["Pick what to compare", "Choose A and B", "Play many matches", "See who scored more"].map((t, i) => (
                <li key={t}>
                  <span className="wp-n">{i + 1}</span>
                  {t}
                </li>
              ))}
            </ol>
            {rows.length > 0 && (
              <button className="quiet" onClick={() => showHistory(true)}>
                Open a saved experiment
              </button>
            )}
          </div>
        )
      )}
      <Modal
        open={wizard}
        close={() => {
          showWizard(false);
          fromSaved.current = false;
        }}
        title="New experiment"
        icon="compare"
        testId="wizard"
        footer={
          <>
            <span className="m step-count">
              Step {step} of {WIZARD_STEPS.length}
            </span>
            <span className="grow" />
            {step > 1 && (
              <button className="with-icon" onClick={() => setStep(step - 1)}>
                <Icon name="back" />
                Back
              </button>
            )}
            {step < WIZARD_STEPS.length ? (
              <button className="primary with-icon" disabled={blocked} onClick={() => setStep(step + 1)}>
                Next
                <Icon name="arrow" className="after" />
              </button>
            ) : (
              <button
                className="primary with-icon"
                disabled={!canRun}
                onClick={() => {
                  // Before the sheet closes, which lets go of the saved question.
                  void run();
                  showWizard(false);
                }}
              >
                <Icon name="play" />
                Run in the background
              </button>
            )}
          </>
        }
      >
        <ol className="stepper" aria-label="Steps">
          {WIZARD_STEPS.map((t, i) => (
            <li key={t} aria-current={i + 1 === step ? "step" : undefined} className={i + 1 < step ? "done" : undefined}>
              <span>{i + 1 < step ? <Icon name="check" size={12} /> : i + 1}</span>
              {t}
            </li>
          ))}
        </ol>
        <NewExperiment form={form} set={change} robots={robots} units={units} saved={saved} plan={plan} planError={planError} running={live} run={() => void run()} season={info.project.season} step={step} />
      </Modal>
      <Modal open={history} close={() => showHistory(false)} title="Saved experiments" icon="history" size="large" testId="history-sheet">
        <SavedList
          rows={rows}
          busy={busy}
          open={(id) => {
            showHistory(false);
            void show(id);
          }}
          rename={(id, name) =>
            void attempt(async () => {
              const row = (await call("experiment_rename", { id, name })) as Row;
              setRows((old) => old.map((r) => (r.id === id ? row : r)));
              if (opened?.id === id) setOpened({ ...opened, name: row.name });
            })
          }
          remove={async (id) => {
            if (!(await ask("This cannot be undone. Export it first to keep a copy.", { title: "Delete this experiment?", yes: "Delete", danger: true }))) return;
            void attempt(async () => {
              await call("experiment_delete", { id, confirmed: true });
              setRows((old) => old.filter((r) => r.id !== id));
              if (opened?.id === id) setOpened(null);
            });
          }}
          exportOne={(id) => void attempt(async () => setNotice(await exportRecord(call, id, (q) => ask(q, { title: "Replace the file?", yes: "Replace", danger: true }))))}
          importFile={(comparison) =>
            void attempt(async () => {
              try {
                const { rows: next, notice } = await importInto(call, rows, comparison);
                setRows(next);
                setNotice(notice);
              } catch (e) {
                // A dismissed file dialog changes nothing.
                if (!/^(Error: )?Cancelled/i.test(String(e))) throw e;
              }
            })
          }
        />
      </Modal>
    </div>
  );
}
