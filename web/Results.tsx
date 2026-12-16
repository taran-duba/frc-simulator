// Match results: who won, points by phase as blue-against-red bars, each robot's direct points as
// bars, and the full robot table and event log in sheets of their own.
import { useState, type ReactNode } from "react";
import { metrics, fmt, failures, isFailure } from "./metrics";
import { Bars, Icon, Modal, Stat, Tip, Versus } from "./ui";
import type { Entry, Frame, Project } from "./types";

export function Results({ p, f, events, counters, exportJson }: { p: Project; f: Frame["snap"]; events: Entry[]; counters: boolean; exportJson: () => void }) {
  const s = p.season;
  const [sheet, open] = useState<"robots" | "events" | null>(null);
  const rows = s.robots.map((a, i) => ({ a, m: metrics(events, i, a.side, f.tick), auto: f.robots[i].auto }));
  const phase = (side: number, i: number) => events.filter((e) => e.side === side && e.phase === i).reduce((v, e) => v + e.delta, 0);
  const [blue, red] = f.score;
  const lead = blue === red ? "Tied" : blue > red ? "Blue leads" : "Red leads";
  const line = (label: string, cell: (r: (typeof rows)[number]) => ReactNode) => (
    <tr key={label}>
      <th scope="row">{label}</th>
      {rows.map((r) => (
        <td key={r.a.id} className="num m">
          {cell(r)}
        </td>
      ))}
    </tr>
  );
  return (
    <>
      <div className="card">
        <div className="card-head">
          <h3>
            {f.done ? "Final" : "Live"} · seed {p.seed}
          </h3>
          <span className="grow" />
          <button className="icon-button" aria-label="Export JSON…" title="Export results as JSON" onClick={exportJson}>
            <Icon name="download" />
          </button>
        </div>
        <div className="final">
          <Stat value={blue} label="Blue" tone="blue" />
          <span className={"final-verdict" + (blue === red ? "" : blue > red ? " blue" : " red")}>{f.done ? (blue === red ? "Tie" : blue > red ? "Blue wins" : "Red wins") : lead}</span>
          <Stat value={red} label="Red" tone="red" />
        </div>
        {f.done && s.rules?.length ? <p className="chips-line">Ranking points · blue {f.rules[0]?.ranking ?? 0} · red {f.rules[1]?.ranking ?? 0}</p> : null}
      </div>
      <div className="card">
        <div className="card-head">
          <h3>Points by phase</h3>
          <Tip label="About alliance totals">Alliance totals include rule awards and corrections, so they can be higher than the robots' direct points added up.</Tip>
        </div>
        <Versus title="Points by phase" rows={s.phases.map((a, i) => ({ label: a.id, blue: phase(0, i), red: phase(1, i) }))} />
        {counters &&
          f.rules.map((v, i) => (
            <p key={i} className="chips-line">
              {i ? "Red" : "Blue"} ·{" "}
              {Object.entries(v.counters)
                .map(([k, n]) => k + " " + n)
                .join(" · ") || "No counters yet"}
            </p>
          ))}
      </div>
      <div className="card">
        <div className="card-head">
          <h3>Direct points by robot</h3>
          <Tip label="About direct points">Direct points count only a robot's own positive scores for its side: entries, placements and climbs.</Tip>
          <span className="grow" />
          <button className="with-icon" onClick={() => open("robots")}>
            <Icon name="list" />
            All robot stats
          </button>
        </div>
        <Bars title="Direct points by robot" unit="points" rows={rows.map(({ a, m }) => ({ label: a.id, value: m["Direct points"], tone: a.side ? "red" : "blue" }))} />
      </div>
      <div className="card">
        <div className="card-head">
          <h3>Events</h3>
          <span className="m count">{f.events}</span>
          <span className="grow" />
          <button className="with-icon" onClick={() => open("events")}>
            <Icon name="log" />
            Event log
          </button>
        </div>
        <ol className="events m">
          {events
            .slice(-5)
            .reverse()
            .map((e) => (
              <Event key={e.id} e={e} robot={e.robot != null ? s.robots[e.robot]?.id : ""} />
            ))}
        </ol>
      </div>
      <Modal open={sheet === "robots"} close={() => open(null)} title="All robot stats" icon="list" size="large">
        <div className="results-wrap">
          <table className="results robots">
            <thead>
              <tr>
                <th>Robot</th>
                {rows.map(({ a }) => (
                  <th key={a.id} className={"num " + (a.side === 0 ? "side-blue" : "side-red")}>
                    {a.id}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {line("Direct points", (r) => <b>{r.m["Direct points"]}</b>)}
              {line("Pickups", (r) => r.m.Pickups)}
              {line("Releases", (r) => r.m.Releases)}
              {line("Credited entries", (r) => r.m.Entries)}
              {line("Zero-point entries", (r) => r.m["Zero-point entries"])}
              {line("Placements", (r) => r.m.Placements)}
              {line("Climbs", (r) => r.m.Climbs)}
              {events.some(isFailure) &&
                line("Mechanism failures", ({ a }) => {
                  const n = failures(events, s.robots.indexOf(a));
                  return <span title={`Intake miss ${n["Intake miss"]} · Feed jam ${n["Feed jam"]} · Placement failed ${n["Placement failed"]} · Climb slip ${n["Climb slip"]}`}>{n.total}</span>;
                })}
              {line("First credit (s)", (r) => (r.m["First credit (s)"] === null ? "–" : fmt(r.m["First credit (s)"])))}
              {line("Auto path (s)", ({ a, auto }) => (!a.route.length ? "–" : auto.completed !== null ? auto.completed / 100 : auto.timeout ? "timeout" : "running"))}
              {line("Auto missed", ({ a, auto }) => (!a.route.length ? "–" : auto.missed + (auto.stalled ? " stalled" : "")))}
            </tbody>
          </table>
        </div>
        <p className="note">Zero-point entries went into the robot's own goal but earned nothing, for example while that goal was inactive. Check Edit season for the rules' assumptions and omissions.</p>
      </Modal>
      <Modal open={sheet === "events"} close={() => open(null)} title={`Event log · ${f.events}`} icon="log">
        <p className="note">The latest 50, newest first. Tick 100 is one second.</p>
        <ol className="events m">
          {events
            .slice(-50)
            .reverse()
            .map((e) => (
              <Event key={e.id} e={e} robot={e.robot != null ? s.robots[e.robot]?.id : ""} />
            ))}
        </ol>
      </Modal>
    </>
  );
}
function Event({ e, robot }: { e: Entry; robot?: string }) {
  return (
    <li className={isFailure(e) ? "failure" : undefined}>
      <span>{e.tick}</span>
      <span>{robot}</span>
      <span>{e.kind}</span>
      <span>{e.delta !== 0 ? (e.delta > 0 ? "+" : "") + e.delta : isFailure(e) ? "failed · 0" : ""}</span>
    </li>
  );
}
