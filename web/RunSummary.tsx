// After a practice run: what the driver did, what the battery did, and where the time went.
import { useEffect, useRef, useState } from "react";
import { lessons, mmss, pieceNames, seconds, traceTable } from "./driving";
import { Bars, Stat, Tip } from "./ui";
import { show, type UnitSystem } from "./units";
import type { RunReport, Season } from "./types";
import "./driving.css";

/** Lowest voltage in every quarter second, with the line the motors cut out at. */
function Voltage({ trace, cut, units }: { trace: [number, number, number, number][]; cut: number; units: UnitSystem }) {
  const host = useRef<SVGSVGElement>(null);
  const [at, point] = useState<number | null>(null);
  const [w, h] = [420, 150],
    [left, right, top, bottom] = [30, 8, 10, 20];
  const end = Math.max(1, trace[trace.length - 1][0]);
  const lo = Math.min(cut - 0.75, ...trace.map((t) => t[1])),
    low = Math.floor(lo),
    high = 13;
  const x = (t: number) => left + (t / end) * (w - left - right),
    y = (v: number) => top + ((high - v) / (high - low)) * (h - top - bottom);
  const step = end > 120 ? 30 : end > 40 ? 15 : end > 15 ? 5 : 1;
  const ticks = Array.from({ length: Math.floor(end / step) + 1 }, (_, i) => i * step);
  const lines = Array.from({ length: Math.floor((high - low) / 2) + 1 }, (_, i) => low + ((high - low) % 2) + i * 2).filter((v) => Math.abs(v - cut) > 0.7);
  const seen = at === null ? null : trace[at];
  const seek = (clientX: number) => {
    const box = host.current!.getBoundingClientRect();
    const t = ((((clientX - box.left) / box.width) * w - left) / (w - left - right)) * end;
    point(Math.max(0, Math.min(trace.length - 1, trace.findIndex((p) => p[0] >= t) < 0 ? trace.length - 1 : trace.findIndex((p) => p[0] >= t))));
  };
  return (
    <figure className="volts">
      <figcaption>
        Battery voltage
        <span className="m">{seen ? `${mmss(seen[0] * 100)} · ${seen[1].toFixed(1)} V · ${Math.round(seen[2])} A · ${show(seen[3], "speed", units)}` : ""}</span>
      </figcaption>
      <svg
        ref={host}
        viewBox={`0 0 ${w} ${h}`}
        role="img"
        aria-label={`Battery voltage over ${Math.round(end)} seconds. The table below has the same numbers.`}
        tabIndex={0}
        onPointerMove={(e) => seek(e.clientX)}
        onPointerLeave={() => point(null)}
        onBlur={() => point(null)}
        onKeyDown={(e) => {
          const by = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
          if (!by) return;
          e.preventDefault();
          point(Math.max(0, Math.min(trace.length - 1, (at ?? 0) + by * 4)));
        }}
      >
        {lines.map((v) => (
          <g key={v}>
            <line className="grid" x1={left} x2={w - right} y1={y(v)} y2={y(v)} />
            <text x={left - 5} y={y(v) + 3.5} textAnchor="end">
              {v}
            </text>
          </g>
        ))}
        {ticks.map((t) => (
          <text key={t} x={x(t)} y={h - 5} textAnchor={t === 0 ? "start" : x(t) > w - 24 ? "end" : "middle"}>
            {mmss(t * 100)}
          </text>
        ))}
        <line className="cut" x1={left} x2={w - right} y1={y(cut)} y2={y(cut)} />
        <text className="cut-label" x={w - right} y={y(cut) + 12} textAnchor="end">
          motors cut out below {cut} V
        </text>
        <path className="line" d={trace.map((t, i) => (i ? "L" : "M") + x(t[0]).toFixed(1) + " " + y(Math.min(high, t[1])).toFixed(1)).join("")} />
        {seen && (
          <g>
            <line className="cross" x1={x(seen[0])} x2={x(seen[0])} y1={top} y2={h - bottom} />
            <circle className="dot" cx={x(seen[0])} cy={y(Math.min(high, seen[1]))} r={4} />
          </g>
        )}
      </svg>
      <details>
        <summary>As a table</summary>
        <table>
          <thead>
            <tr>
              <th>From</th>
              <th>Lowest</th>
              <th>Average current</th>
              <th>Average speed</th>
            </tr>
          </thead>
          <tbody>
            {traceTable(trace).map((r) => (
              <tr key={r.from}>
                <th>{mmss(r.from * 100)}</th>
                <td className="m">{r.low.toFixed(1)} V</td>
                <td className="m">{Math.round(r.amps)} A</td>
                <td className="m">{show(r.speed, "speed", units)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </figure>
  );
}

export function SummaryView({ r, s, units, cut }: { r: RunReport; s: Season; units: UnitSystem; cut: number }) {
  const names = pieceNames(s),
    p = r.power;
  const mean = r.cycles.length ? r.cycles.reduce((n, c) => n + c[0], 0) / r.cycles.length : null;
  const facts = lessons(r, units);
  return (
    <div className="run-summary" data-testid="run-summary">
      <div className="stats">
        {r.counts.map((c) => (
          <Stat key={c.kind} value={c.scored} label={(names[c.kind] ?? "Pieces") + " scored"} />
        ))}
        <Stat value={r.cycles.length} label={r.cycles.length === 1 ? "cycle" : "cycles"} />
        {mean !== null && <Stat value={seconds(mean)} label="average cycle" />}
        {mean !== null && r.cycles.length > 1 && <Stat value={seconds(Math.min(...r.cycles.map((c) => c[0])))} label="best cycle" />}
        {p && <Stat value={p.lowest.toFixed(1) + " V"} label={"lowest, at " + mmss(p.lowest_tick)} />}
        {p && <Stat value={p.brownouts} label={p.brownouts === 1 ? "brownout" : "brownouts"} />}
        {p && <Stat value={p.charge.toFixed(1) + " Ah"} label="battery used" />}
      </div>
      {facts.length > 0 && (
        <ul className="facts">
          {facts.map((f) => (
            <li key={f}>{f}</li>
          ))}
        </ul>
      )}
      {p && p.trace.length > 1 && <Voltage trace={p.trace} cut={cut} units={units} />}
      {p && (
        <>
          <p className="actions-head">
            Energy from the battery <Tip label="About the energy">Electronics are the computers, radio and sensors. A braking drive puts nothing back here.</Tip>
          </p>
          <Bars
            title="Energy from the battery"
            unit="kJ"
            rows={p.energy.flatMap((e, i) => (e >= 50 ? [{ label: r.mechanisms?.[i] ?? "", value: e / 1000, shown: (e / 1000).toFixed(1) + " kJ" }] : []))}
          />
        </>
      )}
      {!p && <p className="note">This robot ran without the battery model, so there is no voltage to show. Turn on Battery and motors in Setup to practise with it.</p>}
    </div>
  );
}

/** Fetches the report whenever the run stops, and shows nothing before the first tick. */
export function RunSummary({ s, slot, epoch, tick, running, units, load }: { s: Season; slot: number; epoch: number; tick: number; running: boolean; units: UnitSystem; load: (slot: number) => Promise<RunReport> }) {
  const [r, set] = useState<RunReport | null>(null);
  const [error, fail] = useState("");
  useEffect(() => {
    if (running || !tick) return set(null);
    let live = true;
    load(slot).then(
      (v) => live && (set(v), fail("")),
      (e) => live && fail(String(e)),
    );
    return () => {
      live = false;
    };
  }, [epoch, slot, tick, running]);
  if (error) return <p className="review">{error}</p>;
  if (!r) return null;
  return <SummaryView r={r} s={s} units={units} cut={s.robots[slot].power?.brownout ?? 6.75} />;
}
