// Match results: who won, points by phase as blue-against-red bars, each robot's direct points as
// bars, and the full robot table and event log in sheets of their own.
import { useState } from "react";
import { metrics, fmt, failures, isFailure } from "./metrics";
import { Bars, Icon, Meter, Modal, Stat, Tip, Versus } from "./ui";
import type { Entry, Frame, Project } from "./types";

export function Results({ p, f, events, counters, exportJson }: { p: Project; f: Frame["snap"]; events: Entry[]; counters: boolean; exportJson: () => void }) {
  const s = p.season;
  const [sheet, open] = useState<"robots" | "events" | null>(null);
  const rows = s.robots.map((a, i) => ({ a, m: metrics(events, i, a.side, f.tick), auto: f.robots[i].auto }));
  const phase = (side: number, i: number) => events.filter((e) => e.side === side && e.phase === i).reduce((v, e) => v + e.delta, 0);
  const [blue, red] = f.score;
  // Each metric's highest value across robots, so the small bars compare robots to each other.
  const top = Object.fromEntries(
    (["Pickups", "Releases", "Entries", "Zero-point entries", "Placements", "Climbs"] as const).map((k) => [k, Math.max(1, ...rows.map((r) => Number(r.m[k]) || 0))]),
  ) as Record<"Pickups" | "Releases" | "Entries" | "Zero-point entries" | "Placements" | "Climbs", number>;
  const lead = blue === red ? "Tied" : blue > red ? "Blue leads" : "Red leads";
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
        <Versus title="Points by phase" rows={s.phases.map((a, i) => ({ label: a.label ?? a.id, blue: phase(0, i), red: phase(1, i) }))} />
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
        <div className="robot-cards">
          {rows.map(({ a, m, auto }, i) => {
            const fail = failures(events, i);
            const metric = (label: string, value: number | null, key: keyof typeof top, bad = false) => (
              <div className={"metric" + (bad && value ? " bad" : "")} key={label}>
                <span>{label}</span>
                <b>{value ?? "–"}</b>
                <Meter value={value ?? 0} max={top[key]} label={`${a.id} ${label} ${value ?? 0}`} tone={bad ? "red" : a.side ? "red" : "blue"} />
              </div>
            );
            return (
              <article className={"robot-card " + (a.side ? "red" : "blue")} key={a.id}>
                <div className="robot-card-head">
                  <b>{a.id}</b>
                  <span>
                    {m["Direct points"]}
                    <small>direct pts</small>
                  </span>
                </div>
                {metric("Pickups", m.Pickups, "Pickups")}
                {metric("Releases", m.Releases, "Releases")}
                {metric("Credited entries", m.Entries, "Entries")}
                {metric("Zero-point entries", m["Zero-point entries"], "Zero-point entries", true)}
                {metric("Placements", m.Placements, "Placements")}
                {metric("Climbs", m.Climbs, "Climbs")}
                {events.some(isFailure) && (
                  <div className={"metric" + (fail.total ? " bad" : "")} title={`Intake miss ${fail["Intake miss"]} · Feed jam ${fail["Feed jam"]} · Placement failed ${fail["Placement failed"]} · Climb slip ${fail["Climb slip"]}`}>
                    <span>Mechanism failures</span>
                    <b>{fail.total}</b>
                  </div>
                )}
                <div className="metric">
                  <span>First credit</span>
                  <b>{m["First credit (s)"] === null ? "–" : fmt(m["First credit (s)"]) + " s"}</b>
                </div>
                <div className="metric">
                  <span>Auto path</span>
                  <b>{!a.route.length ? "–" : auto.completed !== null ? auto.completed / 100 + " s" : auto.timeout ? "timeout" : "running"}{a.route.length && auto.missed ? ` · ${auto.missed} missed` : ""}{auto.stalled ? " · stalled" : ""}</b>
                </div>
              </article>
            );
          })}
        </div>
      </Modal>
      <Modal open={sheet === "events"} close={() => open(null)} title={`Event log · ${f.events}`} icon="log" size="large">
        <ScoreOverTime events={events} end={Math.max(f.tick, s.phases.reduce((n, a) => n + a.ticks, 0))} />
        <p className="note">The latest 50, newest first.</p>
        <ol className="events-list">
          {events
            .slice(-50)
            .reverse()
            .map((e) => (
              <li key={e.id} className={isFailure(e) ? "failure" : undefined}>
                <time>{clock(e.tick)}</time>
                <span className={"who " + (e.side ? "red" : "blue")}>{e.robot != null ? s.robots[e.robot]?.id : e.side ? "Red" : "Blue"}</span>
                <span>{e.kind}</span>
                {e.delta !== 0 ? <span className={"delta " + (e.delta > 0 ? "up" : "down")}>{(e.delta > 0 ? "+" : "") + e.delta}</span> : isFailure(e) ? <span className="delta">failed</span> : <span />}
              </li>
            ))}
        </ol>
      </Modal>
    </>
  );
}
/** Match clock time of a tick, m:ss.s from the start. */
const clock = (tick: number) => {
  const t = tick / 100;
  return `${Math.floor(t / 60)}:${(t % 60).toFixed(1).padStart(4, "0")}`;
};
/** Each alliance's running total across the match, drawn as two step lines. */
function ScoreOverTime({ events, end }: { events: Entry[]; end: number }) {
  const W = 600,
    H = 150,
    pad = 24;
  const runs = [0, 1].map((side) => {
    let total = 0;
    const pts: [number, number][] = [[0, 0]];
    for (const e of events)
      if (e.side === side && e.delta) {
        pts.push([e.tick, total]);
        total += e.delta;
        pts.push([e.tick, total]);
      }
    pts.push([end, total]);
    return { pts, total };
  });
  const lo = Math.min(0, ...runs.flatMap((r) => r.pts.map((p) => p[1]))),
    hi = Math.max(1, ...runs.flatMap((r) => r.pts.map((p) => p[1])));
  const x = (t: number) => pad + (t / Math.max(1, end)) * (W - pad * 2),
    y = (v: number) => H - pad - ((v - lo) / (hi - lo)) * (H - pad * 2);
  const path = (pts: [number, number][]) => pts.map(([t, v], i) => (i ? "L" : "M") + x(t).toFixed(1) + " " + y(v).toFixed(1)).join(" ");
  return (
    <svg className="timeline-chart" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`Score over time: blue ${runs[0].total}, red ${runs[1].total}`}>
      <line className="tl-axis" x1={pad} x2={W - pad} y1={y(0)} y2={y(0)} />
      <path className="tl-blue" d={path(runs[0].pts)} />
      <path className="tl-red" d={path(runs[1].pts)} />
      <text className="tl-label" x={W - pad + 4} y={y(runs[0].total) + 4}>
        {runs[0].total}
      </text>
      <text className="tl-label" x={W - pad + 4} y={y(runs[1].total) + 4}>
        {runs[1].total}
      </text>
      <text className="tl-label" x={pad} y={H - 6}>
        0:00
      </text>
      <text className="tl-label" x={W - pad} y={H - 6} textAnchor="end">
        {clock(end)}
      </text>
    </svg>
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
