import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Entry, Frame, Project, Info } from "./types";
import { metrics, difference, fmt } from "./metrics";
type Trial = {
  project: Project;
  snapshot: Frame["snap"];
  events: Entry[];
  config: string;
};
type Pair = {
  slot: number;
  key: string;
  baseline: Trial;
  variant: Trial;
  build: string;
};
const options = {
  capacity: "Capacity (pieces)",
  speed: "Top speed (m/s)",
  accel: "Acceleration (m/s²)",
  fire_ticks: "Shot interval (10 ms ticks)",
  pickup_ticks: "Intake interval (10 ms ticks)",
};
const command = (name: string, data: unknown = null) =>
  invoke<Pair | null>("command", { op: "experiment_" + name, data });
function summary(t: Trial, i: number) {
  const r = t.project.season.robots[i],
    b = t.snapshot.robots[i];
  return {
    ...metrics(t.events, i, r.side, t.snapshot.tick),
    "Final inventory": b.inventory.length,
    "Route time (s)": b.auto.completed === null ? null : b.auto.completed / 100,
    "Missed actions": b.auto.missed,
    "Blue total": t.snapshot.score[0],
    "Red total": t.snapshot.score[1],
  };
}
function Outcome({ pair }: { pair: Pair }) {
  const { baseline: a, variant: b, key, slot: i } = pair;
  const s = a.project.season,
    r = s.robots[i],
    A = summary(a, i),
    B = summary(b, i);
  const delta = B["Direct points"] - A["Direct points"];
  return (
    <div data-testid="comparison">
      <h2>Saved comparison</h2>
      <p>
        {s.id} / {s.revision} · seed {a.project.seed} · {a.snapshot.tick / 100}{" "}
        s · timed bots
      </p>
      <h3>
        {r.id} · {options[key as keyof typeof options]} ·{" "}
        {String(r.profile[key])} →{" "}
        {String(b.project.season.robots[i].profile[key])}
      </h3>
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
        Only positive entry, placement and climb points for this robot’s
        alliance count toward throughput over the whole clock. Releases are
        attempts. Totals include all awards. A dash means unavailable.
      </p>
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
            <p>{t.config}</p>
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
}: {
  info: Info;
  slot: number;
  select: (i: number) => void;
  complete: () => void;
}) {
  const [key, set] = useState("speed"),
    [value, change] = useState(""),
    [saved, show] = useState<Pair | null>(null),
    [busy, wait] = useState(true),
    [message, say] = useState(""),
    [damaged, mark] = useState(false);
  const s = info.project.season,
    r = s.robots[slot];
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
      say(String(e));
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
          <select
            value={slot}
            onChange={(e) => {
              select(+e.target.value);
              change("");
            }}
          >
            {s.robots.map((r, i) => (
              <option key={r.id} value={i}>
                {r.id}
              </option>
            ))}
          </select>
        </label>
        <label>
          Change
          <select
            value={key}
            onChange={(e) => {
              set(e.target.value);
              change("");
            }}
          >
            {Object.entries(options).map(([k, v]) => (
              <option key={k} value={k}>
                {v}
              </option>
            ))}
          </select>
        </label>
        <label>
          A · {String(r.profile[key])} → B
          <input
            aria-label="Variant value"
            type="number"
            value={value}
            onChange={(e) => change(e.target.value)}
          />
        </label>
        <button
          className="primary"
          disabled={!value || +value === r.profile[key]}
          onClick={() => {
            if (
              !saved ||
              confirm("Replace the saved comparison? Export first to keep it.")
            )
              void execute("run", {
                epoch: info.epoch,
                slot,
                key,
                value: +value,
                replace: !!saved,
              });
          }}
        >
          Run and save both
        </button>
      </fieldset>
      {busy && <p role="status">Working on comparison…</p>}
      {message && <p role="alert">{message}</p>}
      {damaged && (
        <button
          disabled={busy}
          onClick={() =>
            confirm("Delete the unreadable saved comparison?") &&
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
          <Outcome pair={saved} />
          <button disabled={busy} onClick={() => execute("export")}>
            Export both…
          </button>
          <button
            disabled={busy}
            onClick={() =>
              confirm("Delete both saved runs?") && execute("delete", true)
            }
          >
            Delete comparison
          </button>
        </>
      )}
    </div>
  );
}
