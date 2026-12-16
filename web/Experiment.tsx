import { useState, useEffect } from "react";
import { ask } from "./confirm";
import { invoke } from "@tauri-apps/api/core";
import { Select } from "./Select";
import type { Entry, Frame, Project, Info } from "./types";
import { attribution, metrics, unattributed, difference, fmt } from "./metrics";
// Every unit, bound, conversion and capability test comes from parameters.ts, the same
// definitions the robot builder uses. This file holds no conversion of its own.
import {
  changedFields,
  describe,
  displayBounds,
  distinct,
  parameter,
  parameters,
  phrase,
  plan,
  text,
  unitLabel,
  type UnitSystem,
} from "./parameters";
type Trial = {
  project: Project;
  snapshot: Frame["snap"];
  events: Entry[];
  config: string;
  ledger?: string;
};
/** A saved comparison, version 1. Records made before parameters were shared have only `key`. */
export type Pair = {
  mode?: string;
  slot: number;
  /** Profile key of the original single-key request. */
  key?: string;
  /** Parameter id from parameters.ts. Absent on older records. */
  parameter?: string;
  /** Engine fields the backend applied to B. Absent on older records. */
  changes?: Record<string, number>;
  baseline: Trial;
  variant: Trial;
  build: string;
};
const command = (name: string, data: unknown = null) =>
  invoke<Pair | null>("command", { op: "experiment_" + name, data });
function summary(t: Trial, i: number) {
  const r = t.project.season.robots[i],
    b = t.snapshot.robots[i];
  return {
    ...metrics(t.events, i, r.side, t.snapshot.tick),
    ...attribution(t.events, i, r.side, r.id),
    "Final inventory": b.inventory.length,
    "Route time (s)": b.auto.completed === null ? null : b.auto.completed / 100,
    "Missed actions": b.auto.missed,
    "Blue total": t.snapshot.score[0],
    "Red total": t.snapshot.score[1],
  };
}
/** The saved pair, described only from the two configurations the engine actually ran. */
export function Outcome({ pair, units }: { pair: Pair; units: UnitSystem }) {
  const { baseline: a, variant: b, slot: i } = pair;
  const s = a.project.season,
    r = s.robots[i],
    d = describe(r, b.project.season.robots[i], units, pair),
    A = summary(a, i),
    B = summary(b, i);
  const delta = B["Direct points"] - A["Direct points"];
  const stray = [a, b].flatMap((t) => unattributed(t.events, i, r.side));
  // A note that holds for both settings is printed once.
  const notes = [
    ...d.notesA.map((n) => (d.notesB.includes(n) ? "A and B: " : "A: ") + n),
    ...d.notesB.filter((n) => !d.notesA.includes(n)).map((n) => "B: " + n),
  ];
  return (
    <div className="stacked" data-testid="comparison">
      <h2>Saved comparison</h2>
      <p>
        {s.id} / {s.revision} · seed {a.project.seed} · {a.snapshot.tick / 100}{" "}
        s · {pair.mode ?? "timed bots"}
      </p>
      <h3>
        {r.id} · {d.label} · {d.a} → {d.b}
      </h3>
      {(d.detailA || d.detailB) && (
        <p>
          A ran {d.detailA}. B ran {d.detailB}.
        </p>
      )}
      <p>
        Stored engine settings that differ:{" "}
        {d.fields.length
          ? d.fields.map((f) => `${f.field} ${f.a} → ${f.b}`).join(", ")
          : "none"}
        .
      </p>
      {d.legacy && <p className="review">{d.legacy}</p>}
      {notes.map((n) => (
        <p key={n}>{n}.</p>
      ))}
      <p>
        With the same seed and routes, {r.id} earned{" "}
        {delta
          ? Math.abs(delta) +
            (delta > 0 ? " more" : " fewer") +
            " direct points"
          : "the same direct points"}{" "}
        in B.{" "}
        {A["Direct points"] === 0 && B["Direct points"] === 0
          ? "Neither run earned a credit. Check the pickup and release counts before drawing a conclusion."
          : "This measures one simulated run per setting."}
      </p>
      <p>
        Simulated throughput was {fmt(A["Points/min"])} points/min in A and{" "}
        {fmt(B["Points/min"])} in B. Check model limitations before using this
        result.
      </p>
      <table>
        <thead>
          <tr>
            <th>Metric</th>
            <th>A</th>
            <th>B</th>
            <th>B − A</th>
          </tr>
        </thead>
        <tbody>
          {(Object.keys(A) as (keyof typeof A)[]).map((k) => (
            <tr key={k}>
              <th>{k}</th>
              <td>{fmt(A[k])}</td>
              <td>{fmt(B[k])}</td>
              <td>{fmt(difference(A[k], B[k]))}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p>
        Direct points are this robot’s own positive entry, placement and climb
        points for its alliance. Throughput is those points over the whole
        clock, so both are gross. An entry is credited to the robot that last
        released the piece, even when it went in after a bounce. Rule awards are
        points a season rule gave the alliance for something this robot did, and
        rule penalties are points a rule took from it; neither is in direct
        points. Conceded by rule is what rules gave the other alliance because
        of this robot, which is how most fouls are scored. Own-goal entries went
        into the other alliance’s target. Rule-assigned climbs are climb credits
        a rule granted this robot for an opponent’s foul; the engine logs them
        as climbs, so they are also in direct points. Alliance debits are
        removed pieces, penalties and negative corrections for the whole
        alliance, whichever robot caused them. Releases are attempts. Blue and
        red totals include everything. A dash means unavailable.
      </p>
      {stray.length > 0 && (
        <p className="review">
          {stray.length} scoring {stray.length === 1 ? "event" : "events"}{" "}
          linked to {r.id} fit none of the rows above:{" "}
          {[...new Set(stray.map((e) => e.kind))].join(", ")}.
        </p>
      )}
      <details>
        <summary>Direct points by phase</summary>
        {s.phases.map((phase, k) => (
          <p key={phase.id}>
            {phase.id} ·{" "}
            {[a, b]
              .map(
                (t) =>
                  metrics(
                    t.events.filter((e) => e.phase === k),
                    i,
                    r.side,
                    phase.ticks,
                  )["Direct points"],
              )
              .join(" → ")}
          </p>
        ))}
      </details>
      <details>
        <summary>Model limitations and evidence</summary>
        {s.coverage
          .filter((c) => c.status !== "Automatic")
          .map((c) => (
            <p key={c.source}>
              {c.source} · {c.impact}
            </p>
          ))}
        <p>Build {pair.build}</p>
        {[a, b].map((t, j) => (
          <details key={j}>
            <summary>
              {j ? "B" : "A"} · {t.events.length} events
            </summary>
            <p>Configuration {t.config}</p>
            {t.ledger && <p>Ledger {t.ledger}</p>}
            <pre>{JSON.stringify(t.events, null, 2)}</pre>
          </details>
        ))}
      </details>
    </div>
  );
}
export function Experiment({
  info,
  slot,
  select,
  complete,
  units,
  start,
}: {
  units: UnitSystem;
  info: Info;
  slot: number;
  select: (i: number) => void;
  complete: () => void;
  /** Setting and typed value the form opens with. The app opens it on top speed, empty. */
  start?: { parameter: string; value: string };
}) {
  const [id, set] = useState(
      start && parameter(start.parameter) ? start.parameter : "speed",
    ),
    [value, change] = useState(start?.value ?? ""),
    [saved, show] = useState<Pair | null>(null),
    [busy, wait] = useState(true),
    [message, say] = useState(""),
    [damaged, mark] = useState(false);
  const s = info.project.season,
    r = s.robots[slot];
  // What A runs, the limits for B and what the typed value would really run, all live.
  const p = parameter(id)!,
    usable = p.available(r),
    now = p.effective(r, units),
    limits = displayBounds(p, r, units),
    planned =
      usable.ok && value.trim() !== ""
        ? plan(p, r, Number(value), units)
        : null,
    [ta, tb] = planned?.ok
      ? distinct(p, now.value, planned.effective.value, units)
      : [text(p, now.value, units), ""];
  // One setting can own two engine fields (batch and interval, lanes and cycle): name both.
  const moved = planned?.ok ? changedFields(r, planned.robot) : [];
  // Why Run is disabled, or empty when it can run.
  const blocked = !usable.ok
    ? usable.reason + ". Choose another setting."
    : !planned
      ? "Enter a value for B."
      : planned.ok
        ? ""
        : planned.reason;
  async function execute(name: string, data: unknown = null) {
    wait(true);
    say("");
    try {
      const pair = await command(name, data);
      if (name === "export") say("Comparison exported");
      else {
        if (pair) {
          summary(pair.baseline, pair.slot);
          summary(pair.variant, pair.slot);
        }
        mark(false);
        show(pair);
        if (name === "run") complete();
      }
    } catch (e) {
      if (name === "load") mark(true);
      // A cancelled save dialog is not an error: nothing was written, nothing changed.
      say(name === "export" && /cancelled/i.test(String(e)) ? "" : String(e));
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    void execute("load");
  }, []);
  return (
    <div className="experiment">
      <h2>Scoring throughput</h2>
      <p>
        A uses the applied setup. B changes one setting. Both replay the full
        clock with bots from the same start, seed {info.project.seed} and
        routes. Your project stays unchanged.
      </p>
      <fieldset disabled={busy}>
        <label>
          Robot
          <Select
            value={slot}
            onValueChange={(v) => {
              select(+v);
              change("");
            }}
          >
            {s.robots.map((r, i) => (
              <option key={r.id} value={i}>
                {r.id}
              </option>
            ))}
          </Select>
        </label>
        <label>
          Change
          <Select
            value={id}
            onValueChange={(v) => {
              set(v);
              change("");
            }}
          >
            {parameters.map((x) => {
              const can = x.available(r);
              // A setting this robot cannot use stays listed, switched off, with the reason.
              return (
                <option key={x.id} value={x.id} disabled={!can.ok}>
                  {x.label +
                    (unitLabel(x, units) ? ` (${unitLabel(x, units)})` : "") +
                    (can.ok ? "" : ` · ${can.reason}`)}
                </option>
              );
            })}
          </Select>
        </label>
        <label>
          <span>
            New value for B
            {usable.ok && <small>A uses {phrase(p, now, units, ta)}</small>}
          </span>
          <input
            aria-label="Variant value"
            aria-describedby="variant-limits variant-effect"
            type="number"
            min={limits.min}
            max={limits.max}
            step={p.kind === "count" ? 1 : "any"}
            disabled={!usable.ok}
            value={value}
            onChange={(e) => change(e.target.value)}
          />
        </label>
        <div className="stacked">
          {usable.ok && (
            <>
              {now.notes.map((n) => (
                <p key={n}>
                  <small>A: {n}.</small>
                </p>
              ))}
              <p id="variant-limits">
                <small>
                  {limits.min > limits.max
                    ? "No other value is allowed"
                    : `Allowed: ${limits.min} to ${limits.max}` +
                      (limits.unit ? " " + limits.unit : "")}
                  {limits.minReason
                    ? `. The minimum is set because ${limits.minReason}`
                    : ""}
                  {limits.maxReason
                    ? `. The maximum is set because ${limits.maxReason}`
                    : ""}
                  .
                </small>
              </p>
            </>
          )}
          <p id="variant-effect" role="status" data-testid="variant-effect">
            {planned?.ok ? (
              <>
                B will run {phrase(p, planned.effective, units, tb)}.
                {moved.length > 1 && (
                  <small>
                    {" "}
                    It changes {moved.length} engine settings together:{" "}
                    {moved.map((f) => `${f.field} ${f.a} → ${f.b}`).join(", ")}.
                  </small>
                )}
                {planned.effective.notes
                  .filter((n) => !now.notes.includes(n))
                  .map((n) => (
                    <small key={n}> B: {n}.</small>
                  ))}
              </>
            ) : (
              blocked
            )}
          </p>
          <button
            className="primary"
            disabled={!planned?.ok}
            aria-describedby="variant-effect"
            onClick={async () => {
              if (
                planned?.ok &&
                (!saved ||
                  (await ask("Replace the saved comparison? Export first to keep it.", { title: "Replace saved runs?", yes: "Replace", danger: true })))
              )
                void execute("run", {
                  epoch: info.epoch,
                  slot,
                  parameter: p.id,
                  // Every engine field this parameter owns that changes, already quantized.
                  changes: planned.changes,
                  replace: !!saved,
                });
            }}
          >
            Run and save both
          </button>
        </div>
      </fieldset>
      {busy && <p role="status">Working on comparison…</p>}
      {message && <p role="alert">{message}</p>}
      {damaged && (
        <button
          disabled={busy}
          onClick={async () =>
            (await ask("Delete the unreadable saved comparison?", { title: "Delete record?", yes: "Delete", danger: true })) &&
            execute("delete", true)
          }
        >
          Delete unreadable record
        </button>
      )}
      {saved &&
        JSON.stringify(saved.baseline.project.season) !== JSON.stringify(s) && (
          <p className="review">
            The saved pair used a different setup. Its results refer to the
            settings shown below.
          </p>
        )}
      {saved && (
        <>
          <Outcome pair={saved} units={units} />
          <div className="action-row">
            <button disabled={busy} onClick={() => execute("export")}>
              Export both…
            </button>
            <button
              disabled={busy}
              onClick={async () =>
                (await ask("Delete both saved runs?", { title: "Delete comparison?", yes: "Delete", danger: true })) && execute("delete", true)
              }
            >
              Delete comparison
            </button>
          </div>
        </>
      )}
    </div>
  );
}
