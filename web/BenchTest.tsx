/** Many tries of one design: how often it works, what goes wrong, and how it compares to the last one. */
import type { Report, RollerLoad, Spread } from "./bench";
import { useStore, sameDesign, type Session, type Tested } from "./benchSession";
import { compare, counts, differences, failures, outcomeName, OUTCOMES, sentence, verdict } from "./benchWords";
import { num, show, type Kind, type UnitSystem } from "./parameters";
import { SweepPanel } from "./BenchSweep";
import { Bars, Icon, Tip } from "./ui";

export const TRIALS = [10, 20, 50];
const percent = (x: number) => `${Math.round(x * 100)}%`;

export function TestPanel({ session, units, blocked, reason }: { session: Session; units: UnitSystem; blocked: boolean; reason?: string }) {
  const s = useStore(session.state),
    now = s.doc!.now,
    last = s.tests.at(-1),
    before = s.tests.length > 1 ? s.tests[0] : null,
    stale = !!last && !sameDesign(last.bench, now);
  return (
    <div className="bench-sheet stacked">
      {/* The bar and its count change many times a second, so only the start and the result are read out. */}
      <span className="sr-only" role="status">
        {s.job ? (s.job.stopping ? "Stopping" : `Running ${s.job.total} tries`) : last && !stale ? `${last.report.fed} of ${last.report.pieces} pieces got through in ${last.report.trials} tries` : ""}
      </span>
      <p className="lead">Runs the same sketch many times with a different start each time, and counts how many pieces get through.</p>
      {s.job ? (
        <section className="bench-job">
          <progress value={s.job.done} max={s.job.total} aria-label="Tries finished" />
          <div className="action-row">
            <span className="m">
              {s.job.done} of {s.job.total} tries{s.job.stopping ? ", stopping" : ""}
            </span>
            <span className="grow" />
            <button disabled={s.job.stopping} onClick={() => void session.cancel()}>
              Cancel
            </button>
          </div>
        </section>
      ) : (
        <div className="action-row">
          <div className="segmented" role="group" aria-label="How many tries">
            {TRIALS.map((n) => (
              <button key={n} aria-pressed={s.trials === n} className={s.trials === n ? "on" : ""} onClick={() => session.state.set({ trials: n })}>
                {n} tries
              </button>
            ))}
          </div>
          <button className="primary with-icon" disabled={blocked || !!s.sweepJob} onClick={() => void session.test()}>
            <Icon name="chart" />
            Test it
          </button>
          <Tip label="How many tries">More tries take longer and narrow the range. 10 is enough to see if it works at all. Use 50 to compare two close designs.</Tip>
        </div>
      )}
      {!s.job && reason && <p className="review">{reason}</p>}
      {!s.job && s.jobNote && <p className="note">{s.jobNote}</p>}
      {!last && !s.job && <p className="empty">No results yet. Press Test it to run {s.trials} tries.</p>}
      {last && stale && (
        <div className="review stale">
          You changed the sketch after this test. These results are for the earlier design.
          <button className="quiet" onClick={() => session.edit({ ...last.bench, name: now.name })}>
            Go back to it
          </button>
        </div>
      )}
      {last && <ReportView report={last.report} units={units} replay={(seed) => void session.run(seed, last.bench)} busy={blocked || !!s.job} />}
      {before && last && <CompareView a={before} b={last} units={units} restore={() => session.edit({ ...before.bench, name: now.name })} />}
      <SweepPanel session={session} units={units} blocked={blocked} />
    </div>
  );
}

/** The share that got through on a 0 to 100 % line, with its 95 % range as a band. */
export function RangeBar({ report: r, tone = "" }: { report: Pick<Report, "success" | "low" | "high">; tone?: string }) {
  return (
    <div className={"bench-range " + tone} role="img" aria-label={`${percent(r.success)} got through. 95 percent range ${percent(r.low)} to ${percent(r.high)}.`}>
      <i className="range-band" style={{ left: r.low * 100 + "%", width: Math.max(0.5, (r.high - r.low) * 100) + "%" }} />
      <i className="range-mark" style={{ left: r.success * 100 + "%" }} />
    </div>
  );
}

export function ReportView({ report: r, units, replay, busy }: { report: Report; units: UnitSystem; replay: (seed: number) => void; busy: boolean }) {
  const n = counts(r),
    bad = failures(r);
  const line = (label: string, s: Spread | undefined, kind: Kind) =>
    s && (
      <tr>
        <th>{label}</th>
        <td>{show(s.median, kind, units)}</td>
        <td>
          {show(s.min, kind, units)} to {show(s.max, kind, units)}
        </td>
      </tr>
    );
  return (
    <section className="bench-report" aria-label="Test results">
      <div className="headline">
        <strong>{percent(r.success)}</strong>
        <span>
          {r.fed} of {r.pieces} pieces got through in {r.trials} tries
        </span>
      </div>
      <RangeBar report={r} />
      <div className="scale m">
        <span>0%</span>
        <span>
          95% range {percent(r.low)} to {percent(r.high)}{" "}
          <Tip label="About the 95% range">If you ran this design many more times, the true share would most likely be inside this range. More tries make it narrower. It covers luck only, not wrong numbers for the piece or the wheels.</Tip>
        </span>
        <span>100%</span>
      </div>
      <Bars title="Pieces by how they ended" rows={OUTCOMES.filter((o) => n[o] || o === "Fed").map((o) => ({ label: outcomeName[o], value: n[o], tone: o === "Fed" ? ("ink" as const) : ("muted" as const) }))} max={r.pieces} />
      {r.warnings.map((w) => (
        <p className="review" key={w}>
          {sentence(w, units)}
        </p>
      ))}
      {bad.length > 0 && (
        <>
          <h3>Watch what went wrong</h3>
          <div className="bench-list">
            {bad.slice(0, 24).map((f) => (
              <button key={f.seed} disabled={busy} onClick={() => replay(f.seed)}>
                Try {f.seed} <small>{outcomeName[f.outcome].toLowerCase()}</small>
              </button>
            ))}
          </div>
          {bad.length > 24 && <p className="note">And {bad.length - 24} more.</p>}
        </>
      )}
      {(r.feed || r.speed) && (
        <table>
          <thead>
            <tr>
              <th>Pieces that got through</th>
              <th>Typical</th>
              <th>Range</th>
            </tr>
          </thead>
          <tbody>
            {line("Time to feed", r.feed, "seconds")}
            {line("Exit speed", r.speed, "speed")}
            {line("Exit angle", r.angle, "angle")}
            {r.per_second !== undefined && (
              <tr>
                <th>
                  Pieces per second <Tip label="About pieces per second">Never faster than the pieces were fed in.</Tip>
                </th>
                <td>{num(r.per_second)}</td>
                <td />
              </tr>
            )}
            <tr>
              <th>Most squash</th>
              <td>{percent(r.squash)}</td>
              <td />
            </tr>
          </tbody>
        </table>
      )}
      {r.loads.length > 0 && <Loads loads={r.loads} units={units} />}
    </section>
  );
}
function Loads({ loads, units }: { loads: RollerLoad[]; units: UnitSystem }) {
  return (
    <table>
      <thead>
        <tr>
          <th>Worst case of all tries</th>
          <th>Current</th>
          <th>
            Slows to <Tip label="About slows to">Its slowest speed under a piece, as a share of its speed before the piece arrived.</Tip>
          </th>
          <th>Tread squash</th>
        </tr>
      </thead>
      <tbody>
        {loads.map((l) => (
          <tr key={l.id}>
            <th>{l.id}</th>
            <td>{Math.round(l.amps)} A</td>
            <td className={l.slowest < 0.5 ? "low" : ""}>{percent(Math.max(0, l.slowest))}</td>
            <td>{show(l.tread, "length", units)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** The last two designs side by side. */
export function CompareView({ a, b, units, restore }: { a: Tested; b: Tested; units: UnitSystem; restore: () => void }) {
  const v = verdict(a.report, b.report),
    changed = differences(a.bench, b.bench);
  return (
    <section className="bench-compare" aria-label="Compared with the design before">
      <h3>Compared with the design before</h3>
      <div className="answer" data-better={v.better}>
        <strong>{v.title}</strong>
        <p>{v.body}</p>
      </div>
      <div className="bars">
        {([["A", a], ["B", b]] as const).map(([k, t]) => (
          <div key={k}>
            <b>{k}</b>
            <RangeBar report={t.report} tone={k === "A" ? "blue" : "red"} />
          </div>
        ))}
      </div>
      <p className="note">
        A is the test before, B is the latest. Changed: {changed.length ? changed.join(", ") : "nothing"}.
      </p>
      <table>
        <thead>
          <tr>
            <th />
            <th>Design A</th>
            <th>Design B</th>
          </tr>
        </thead>
        <tbody>
          {compare(a.report, b.report, units).map((r) => (
            <tr key={r.label}>
              <th>
                {r.label}
                <small>{r.says}</small>
              </th>
              <td className={r.better === "A" ? "won" : ""}>{r.a}</td>
              <td className={r.better === "B" ? "won" : ""}>{r.b}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <button onClick={restore}>Go back to design A</button>
    </section>
  );
}
