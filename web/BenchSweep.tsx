/** One setting tried at several values: where the mechanism feeds, where it fails, and how much room the sketch has. */
import { useMemo, useState } from "react";
import type { Bench, Knob, Sweep, SweepPoint, Swept, Verdict } from "./bench";
import { sameDesign, useStore, type Session } from "./benchSession";
import { inCad } from "./cadText";
import { NumberBox } from "./Fields";
import type { UnitSystem } from "./parameters";
import { RangeBar } from "./BenchTest";
import { Select } from "./Select";
import { Icon, Tip } from "./ui";

type PartKind = "roller" | "belt" | "wall" | "pivot";
type Choice = { id: string; kind: PartKind; motor: boolean };
/** Everything a sweep can be about, in the order of the sketch. */
export function choices(b: Bench): Choice[] {
  return [
    ...(b.rollers ?? []).map((r) => ({ id: r.id, kind: "roller" as const, motor: !!r.drive })),
    ...(b.belts ?? []).map((r) => ({ id: r.id, kind: "belt" as const, motor: !!r.drive })),
    ...(b.walls ?? []).map((r) => ({ id: r.id, kind: "wall" as const, motor: false })),
    ...(b.pivots ?? []).map((r) => ({ id: r.id, kind: "pivot" as const, motor: false })),
  ];
}
export const knobName: Record<Knob, string> = {
  Up: "Move it up and down",
  Along: "Move it forward and back",
  Radius: "Its size",
  Volts: "Motor voltage",
  Ratio: "Gear ratio",
  CurrentLimit: "Current limit",
};
export const knobsFor = (c: Choice): Knob[] => [...(["Up", "Along"] as Knob[]), ...(c.kind === "roller" || c.kind === "belt" ? (["Radius"] as Knob[]) : []), ...(c.motor ? (["Volts", "Ratio", "CurrentLimit"] as Knob[]) : [])];
const isLength = (k: Knob) => k === "Up" || k === "Along" || k === "Radius";
/** What the sketch has now for a setting, in engine units. Undefined when it has none. */
export function currentOf(b: Bench, part: string, knob: Knob): number | undefined {
  const turning = [...(b.rollers ?? []), ...(b.belts ?? [])].find((r) => r.id === part);
  if (knob === "Up" || knob === "Along") return 0;
  if (knob === "Radius") return turning?.radius;
  const m = turning?.drive;
  // A sweep gives how hard the motor is driven; which way it turns stays as it is.
  return knob === "Volts" ? (m ? Math.abs(m.volts) : undefined) : knob === "Ratio" ? m?.ratio : m?.current_limit;
}
/** A first range to try around what the sketch has: wide enough to find an edge, inside what the engine takes. */
export function firstRange(b: Bench, part: string, knob: Knob): [number, number] {
  const now = currentOf(b, part, knob);
  if (knob === "Up" || knob === "Along") return [-0.015, 0.015];
  if (knob === "Radius") return [Math.max(0.003, (now ?? 0.03) * 0.8), Math.min(0.5, (now ?? 0.03) * 1.2)];
  if (knob === "Volts") return [3, 12];
  if (knob === "Ratio") return [Math.max(0.05, (now ?? 5) / 2), Math.min(1000, (now ?? 5) * 2)];
  return [20, 80];
}
/** Values from first to last, evenly spaced, as the engine wants them: lowest first. */
export function spaced(from: number, to: number, count: number): number[] {
  const [a, b] = from <= to ? [from, to] : [to, from];
  return Array.from({ length: count }, (_, i) => Math.round((a + ((b - a) * i) / (count - 1)) * 1e6) / 1e6);
}
/** A value in the person's own units. Moves say which way; a voltage drops its sign, which is only the direction. */
/** Sweeps of a position or a size are typed and shown as a CAD program has them: millimetres or inches. */
export const cadLength = (units: UnitSystem) => (units === "metric" ? { k: 1000, label: "mm", step: 1, digits: 1 } : { k: 1 / 0.0254, label: "in", step: 0.05, digits: 2 });
/** A value in the person's own units. Moves say which way; a voltage drops its sign, which is only the direction. */
export function valueText(knob: Knob, v: number, units: UnitSystem): string {
  if (isLength(knob)) {
    const u = cadLength(units),
      x = v * u.k,
      text = String(Number(Math.abs(x).toFixed(u.digits)));
    if (knob === "Radius") return `${text} ${u.label}`;
    return v === 0 ? "as drawn" : `${x > 0 ? "+" : "-"}${text} ${u.label}`;
  }
  const n = Math.round(Math.abs(v) * 100) / 100;
  return knob === "Volts" ? `${n} V` : knob === "Ratio" ? `${n} : 1` : `${n} A`;
}
const verdictName: Record<Verdict, string> = { Feeds: "Feeds", Unsure: "Sometimes", Stalls: "Stalls", Jams: "Jams", Loses: "Falls out", Misses: "Never reaches", Invalid: "Cannot be built" };
const STEPS = [5, 7, 9];

/** What a From or To box shows for a value in the sweep's own unit, and the step that decides its decimals. */
export const shownIn = (value: number, scale: number) => Math.round(value * scale * 1e4) / 1e4;
/** Four decimals: an inch fraction such as 0.1875 is typed that way. */
export const BOX_STEP = 0.0001;
export function SweepPanel({ session, units, blocked }: { session: Session; units: UnitSystem; blocked: boolean }) {
  const s = useStore(session.state),
    b = s.doc!.now,
    parts = useMemo(() => choices(b), [b]);
  const [part, setPart] = useState(""),
    [knob, setKnob] = useState<Knob>("Up"),
    [range, setRange] = useState<[number, number] | null>(null),
    [steps, setSteps] = useState(5);
  const chosen = parts.find((p) => p.id === part) ?? parts.find((p) => p.kind === "roller") ?? parts[0];
  if (!chosen) return null;
  const knobs = knobsFor(chosen),
    k = knobs.includes(knob) ? knob : knobs[0],
    [from, to] = range ?? firstRange(b, chosen.id, k);
  // Lengths are typed in millimetres or inches; the rest as they are.
  const scale = isLength(k) ? cadLength(units).k : 1,
    suffix = isLength(k) ? cadLength(units).label : k === "Volts" ? "V" : k === "Ratio" ? ": 1" : "A";
  const sweep: Sweep = { part: chosen.id, knob: k, values: spaced(from, to, steps) };
  const shown = s.sweeps.filter((w) => sameDesign(w.bench, b)),
    stale = s.sweeps.length > 0 && !shown.length;
  const box = (label: string, value: number, set: (v: number) => void) => <NumberBox label={label} value={shownIn(value, scale)} min={-1e6} max={1e6} step={BOX_STEP} suffix={suffix} onChange={(v) => set(v / scale)} />;
  return (
    <section className="bench-sweep" aria-label="Find the range that works">
      <div className="card-head">
        <h3>Find the range that works</h3>
        <Tip label="About a sweep">Changes one thing in steps and tests each step the same way. It shows where the mechanism feeds, where it stalls or jams, and how far your sketch is from the edge.</Tip>
      </div>
      <div className="sweep-form">
        <label>
          <span>Part</span>
          <Select aria-label="Part to change" value={chosen.id} onValueChange={(v) => (setPart(v), setRange(null))}>
            {parts.map((p) => (
              <option key={p.kind + p.id} value={p.id}>
                {p.id}
              </option>
            ))}
          </Select>
        </label>
        <label>
          <span>Change</span>
          <Select aria-label="What to change" value={k} onValueChange={(v) => (setKnob(v as Knob), setRange(null))}>
            {knobs.map((x) => (
              <option key={x} value={x}>
                {knobName[x]}
              </option>
            ))}
          </Select>
        </label>
        <div className="sweep-range">
          <span>From</span>
          {box("Sweep from", from, (v) => setRange([v, to]))}
          <span>to</span>
          {box("Sweep to", to, (v) => setRange([from, v]))}
          <span>in</span>
          <Select aria-label="How many values" value={String(steps)} onValueChange={(v) => setSteps(Number(v))}>
            {STEPS.map((n) => (
              <option key={n} value={n}>
                {n} steps
              </option>
            ))}
          </Select>
        </div>
      </div>
      {s.sweepJob ? (
        <div className="bench-job">
          <progress value={s.sweepJob.done} max={s.sweepJob.total} aria-label="Sweep tries finished" />
          <div className="action-row">
            <span className="m">
              {s.sweepJob.done} of {s.sweepJob.total} tries{s.sweepJob.stopping ? ", stopping" : ""}
            </span>
            <span className="grow" />
            <button disabled={s.sweepJob.stopping} onClick={() => void session.cancelSweep()}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <div className="action-row">
          <button className="with-icon" disabled={blocked || !!s.job || from === to} onClick={() => void session.sweep(sweep)}>
            <Icon name="chart" />
            Sweep it
          </button>
          <span className="note">
            {steps} values, {s.trials} tries each
          </span>
        </div>
      )}
      {stale && !s.sweepJob && <p className="note">You changed the sketch after the last sweep, so it is not shown. Sweep again.</p>}
      {shown
        .slice()
        .reverse()
        .map((w) => (
          <SweepView key={w.swept.sweep.part + w.swept.sweep.knob} swept={w.swept} units={units} use={(v) => void session.use(w.swept.sweep, v)} busy={blocked || !!s.job || !!s.sweepJob} />
        ))}
    </section>
  );
}

function Row({ p, swept, units, use, busy }: { p: SweepPoint; swept: Swept; units: UnitSystem; use: (v: number) => void; busy: boolean }) {
  const k = swept.sweep.knob,
    now = swept.current !== undefined && Math.abs(p.value - swept.current) < 1e-6,
    inside = !!swept.works && p.value >= swept.works.from && p.value <= swept.works.to;
  return (
    <tr className={inside ? "works" : ""} aria-current={now || undefined}>
      <th>
        {valueText(k, p.value, units)}
        {now && <small> now</small>}
      </th>
      <td>
        <span className={"sweep-verdict " + p.verdict.toLowerCase()}>{verdictName[p.verdict]}</span>
      </td>
      <td className="sweep-bar">{p.report ? <RangeBar report={p.report} /> : <small>{inCad((p.problem ?? "").replace(/^E_[A-Z_]+ /, ""), units)}</small>}</td>
      <td className="m">{p.report ? `${Math.round(p.report.squash * 100)}%` : ""}</td>
      <td>
        {p.report && !now && (
          <button className="quiet" disabled={busy} title="Set the sketch to this value" onClick={() => use(p.value)}>
            Use
          </button>
        )}
      </td>
    </tr>
  );
}
export function SweepView({ swept, units, use, busy }: { swept: Swept; units: UnitSystem; use: (v: number) => void; busy: boolean }) {
  const k = swept.sweep.knob,
    [lead, ...rest] = swept.says,
    good = !!swept.works && swept.margin !== undefined && swept.margin >= 0.1;
  return (
    <div className="sweep-result">
      <h4>
        {swept.sweep.part}: {knobName[k].toLowerCase()}
      </h4>
      <div className="answer" data-better={good ? "B" : swept.works ? "same" : "none"}>
        <strong>{inCad(rest[0] ?? lead, units)}</strong>
        {rest.slice(1).map((line) => (
          <p key={line}>{inCad(line, units)}</p>
        ))}
      </div>
      <table>
        <thead>
          <tr>
            <th>{knobName[k]}</th>
            <th>Result</th>
            <th>
              Got through <Tip label="About the bars">The mark is the share of pieces that got through. The band is its 95% range for this many tries.</Tip>
            </th>
            <th>Squash</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {swept.points.map((p) => (
            <Row key={p.value} p={p} swept={swept} units={units} use={use} busy={busy} />
          ))}
        </tbody>
      </table>
      <p className="note">{lead} The shaded rows are the range that feeds.</p>
    </div>
  );
}
