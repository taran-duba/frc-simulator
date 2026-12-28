// The Setup page's tool sheets, drawn as pictures first: where the pieces are, how each
// alliance stands, what the driven robot is doing, and the referee's three corrections.
import { useState } from "react";
import { pieceColor } from "./Field";
import { driverState } from "./fidelity";
import { NumberCell } from "./Fields";
import { pieces } from "./fieldEdit";
import { Select } from "./Select";
import { Icon, Meter, Stat } from "./ui";
import type { Frame, Season } from "./types";

type Snap = Frame["snap"];
type Body = Snap["robots"][number];
const secs = (ticks: number) => (ticks / 100).toFixed(2) + " s";

// --- Field state ----------------------------------------------------------------------------
export function FieldState({ s, f, slot }: { s: Season; f: Snap; slot: number }) {
  const body = f.robots[slot],
    r = s.robots[slot];
  const held = f.robots.reduce((n, b) => n + b.inventory.length, 0),
    chutes = f.sources.reduce((n, g) => n + g.remaining, 0),
    total = f.pieces.length;
  const parts = [
    { label: "on the floor", value: f.free, tone: "ink" },
    { label: "held by robots", value: held, tone: "hl" },
    { label: "in chutes", value: chutes, tone: "edge" },
    { label: "processing", value: f.processing, tone: "blue" },
    { label: "queued", value: f.queued, tone: "red" },
  ].filter((x) => x.value > 0);
  const other = Math.max(0, total - parts.reduce((n, x) => n + x.value, 0));
  const kinds = pieces(s);
  return (
    <div className="sheet-grid">
      <section className="panel">
        <h3 className="panel-title">{total === 1 ? "Where the 1 piece is" : `Where the ${total} pieces are`}</h3>
        <div className="flow" role="img" aria-label={parts.map((x) => `${x.value} ${x.label}`).join(", ") + (other ? `, ${other} elsewhere` : "")}>
          {parts.map((x) => (
            <i key={x.label} className={"flow-seg " + x.tone} style={{ flexGrow: x.value }} />
          ))}
          {other > 0 && <i className="flow-seg rest" style={{ flexGrow: other }} />}
        </div>
        <ul className="flow-key">
          {parts.map((x) => (
            <li key={x.label}>
              <i className={"flow-dot " + x.tone} />
              <b className="m">{x.value}</b> {x.label}
            </li>
          ))}
          {other > 0 && (
            <li>
              <i className="flow-dot rest" />
              <b className="m">{other}</b> elsewhere
            </li>
          )}
        </ul>
        {kinds.length > 1 && (
          <div className="kinds">
            {kinds.map((kind, i) => (
              <div className="kind" key={kind.id}>
                <i className="kind-swatch" style={{ background: pieceColor(i) }} />
                <b>{kind.id}</b>
                <span className="m">{f.pieces.filter((v, id) => v && f.piece_types?.[id] === i).length}</span>
                <small>on field</small>
                <span className="m">{body.inventory.filter((id) => f.piece_types?.[id] === i).length}</span>
                <small>held by {r.id}</small>
              </div>
            ))}
          </div>
        )}
      </section>
      <section className="alliances">
        {(["Blue", "Red"] as const).map((name, side) => {
          const notes = s.targets.flatMap((t, i) =>
            t.side !== side
              ? []
              : f.active[side] && f.target_active?.[i] === false
                ? [{ id: t.id, text: "off by rule", warn: false }]
                : f.grace_remaining[i] > 0
                  ? [{ id: t.id, text: secs(f.grace_remaining[i]) + " to assess", warn: true }]
                  : [],
          );
          return (
            <div className={"alliance " + name.toLowerCase()} key={name}>
              <div className="alliance-head">
                <b>{name}</b>
                <span className={"state-pill" + (f.active[side] ? " on" : "")}>{f.active[side] ? "Active this phase" : "Inactive this phase"}</span>
              </div>
              <div className="alliance-nums">
                <Stat value={f.score[side]} label="points" />
                <Stat value={f.entries[side]} label="credited entries" />
              </div>
              {notes.map((n) => (
                <span key={n.id} className={"pill" + (n.warn ? " warn" : "")}>
                  {n.id} · {n.text}
                </span>
              ))}
            </div>
          );
        })}
      </section>
      <Telemetry s={s} body={body} slot={slot} tick={f.tick} />
    </div>
  );
}

function Telemetry({ s, body, slot, tick }: { s: Season; body: Body; slot: number; tick: number }) {
  const r = s.robots[slot],
    [w, h] = s.field,
    [x, y] = body.pose.pos,
    speed = Math.hypot(...body.pose.vel),
    pad = Math.max(w, h) * 0.04;
  const timers = (
    [
      ["Transfer", body.transfer_remaining],
      ["Intake", body.pickup_remaining],
      ["Shot", body.fire_remaining],
      ["Spin-up", body.spinup_remaining],
      ["Jam", body.jam_remaining],
      ["Arm recovery", body.recovery_remaining],
    ] as const
  ).filter(([, v]) => v != null && v > 0) as [string, number][];
  const route = r.route.length,
    auto = body.auto,
    status = auto.completed !== null ? `Done in ${auto.completed / 100} s` : auto.timeout ? "Timed out" : route ? "Running" : "No path";
  const driver = driverState(body.driver, tick);
  return (
    <section className="panel telemetry">
      <h3 className="panel-title">
        <span className={"chip n " + (r.side ? "red" : "blue")}>{r.id}</span> right now
      </h3>
      <div className="tele-top">
        <svg className="minimap" viewBox={`${-pad} ${-pad} ${w + pad * 2} ${h + pad * 2}`} role="img" aria-label={`${r.id} at x ${x.toFixed(2)} m, y ${y.toFixed(2)} m, heading ${body.pose.heading.toFixed(2)} rad`}>
          <rect x={0} y={0} width={w} height={h} rx={pad / 2} className="mm-field" />
          <line x1={w / 2} y1={0} x2={w / 2} y2={h} className="mm-mid" />
          <g transform={`translate(${x} ${h - y}) rotate(${(-body.pose.heading * 180) / Math.PI})`}>
            <circle r={Math.max(w, h) * 0.035} className={"mm-bot " + (r.side ? "red" : "blue")} />
            <line x1={0} y1={0} x2={Math.max(w, h) * 0.07} y2={0} className="mm-head" />
          </g>
        </svg>
        <div className="tele-stats">
          <Stat value={speed.toFixed(2)} label="m/s" />
          <Stat value={body.inventory.length} label="held" />
          <Stat value={((((body.pose.heading * 180) / Math.PI) % 360) + 360) % 360 | 0} label="heading °" />
          <p className="tele-state">
            <span className="pill">{body.controller}</span>
            {body.station && <span className="pill">{body.station}</span>}
          </p>
          <p className="tele-xyz m">
            {body.pose.pos.map((n) => n.toFixed(2)).join(" · ")} m
          </p>
        </div>
      </div>
      <div className="tele-row">
        <span className="tele-label">Mechanisms</span>
        {timers.length ? (
          <ul className="timers">
            {timers.map(([label, v]) => (
              <li key={label}>
                <span>{label}</span>
                <Meter value={v} max={Math.max(100, v)} label={`${label} busy for ${secs(v)}`} tone="ink" />
                <b className="m">{secs(v)}</b>
              </li>
            ))}
          </ul>
        ) : (
          <span className="ready">
            <Icon name="check" size={14} /> All ready
          </span>
        )}
      </div>
      <div className="tele-row">
        <span className="tele-label">Auto path</span>
        {route ? (
          <span className="path-dots" aria-label={`Point ${body.waypoint} of ${route}`}>
            {r.route.map((_, i) => (
              <i key={i} className={i < body.waypoint ? "done" : i === body.waypoint ? "now" : ""} />
            ))}
          </span>
        ) : null}
        <span className={"pill" + (auto.timeout || auto.stalled ? " warn" : "")}>
          {status}
          {auto.missed ? ` · ${auto.missed} missed` : ""}
          {auto.stalled ? " · stalled" : ""}
        </span>
      </div>
      {driver && <p className="note">{driver}</p>}
    </section>
  );
}

// --- Run settings ---------------------------------------------------------------------------
export function RunSettings({ seed, tick, late, alone, locked, apply, practiceAlone }: {
  seed: number;
  tick: number;
  late: number;
  /** The robot id to practise alone with, when there are other robots. */
  alone: string | null;
  locked: boolean;
  apply: (seed: number) => void;
  practiceAlone: () => void;
}) {
  const [value, setValue] = useState(String(seed));
  return (
    <div className="run-settings">
      <form
        className="seed"
        onSubmit={(e) => {
          e.preventDefault();
          apply(Number(value));
        }}
      >
        <label htmlFor="run-seed">
          <b>Seed</b>
          <small>The same seed replays the exact same match.</small>
        </label>
        <div className="seed-row">
          <input id="run-seed" className="m" type="number" name="seed" min="0" max="4294967295" required value={value} onChange={(e) => setValue(e.target.value)} disabled={locked} />
          <button type="button" className="icon-button" aria-label="Random seed" title="Pick a random seed" disabled={locked} onClick={() => setValue(String(Math.floor(Math.random() * 1e9)))}>
            <Icon name="reset" />
          </button>
          <button className="primary" disabled={locked || Number(value) === seed}>
            Apply
          </button>
        </div>
      </form>
      {alone && (
        <button className="tool wide" disabled={locked} onClick={practiceAlone}>
          <Icon name="drive" size={20} />
          <b>Practice with {alone} only</b>
          <span>Removes the other robots from this run</span>
        </button>
      )}
      <div className="stats">
        <Stat value={tick} label="tick" />
        <Stat value={late} label="late frames" />
      </div>
      <p className="note">Applying either change resets the run.</p>
    </div>
  );
}

// --- Referee tools --------------------------------------------------------------------------
type Tool = "return" | "score" | "spawn";
export function RefereeTools({ s, f, sandbox, locked, epoch, op }: {
  s: Season;
  f: Snap;
  sandbox: boolean;
  locked: boolean;
  epoch: number;
  op: (name: string, data?: unknown) => unknown;
}) {
  const canReturn = !!f.removable?.length && !f.done,
    canSpawn = sandbox && !locked;
  const tools: { id: Tool; label: string; icon: "back" | "flag" | "plus"; show: boolean }[] = [
    { id: "return", label: "Return a piece", icon: "back", show: canReturn },
    { id: "score", label: "Fix the score", icon: "flag", show: true },
    { id: "spawn", label: "Add a piece", icon: "plus", show: canSpawn },
  ];
  const shown = tools.filter((t) => t.show);
  const [pick, setPick] = useState<Tool>(canReturn ? "return" : "score");
  const tool = shown.some((t) => t.id === pick) ? pick : "score";
  const [side, setSide] = useState(0),
    [delta, setDelta] = useState(1),
    [reason, setReason] = useState("");
  return (
    <div className="referee">
      {shown.length > 1 && (
      <div className="segmented wide" role="tablist" aria-label="Referee tool">
        {shown.map((t) => (
          <button key={t.id} role="tab" aria-selected={tool === t.id} className={tool === t.id ? "on" : ""} onClick={() => setPick(t.id)}>
            <Icon name={t.icon} size={14} /> {t.label}
          </button>
        ))}
      </div>
      )}
      {canReturn && (
        <form
          hidden={tool !== "return"}
          data-testid="ref-return"
          className="ref-panel"
          onSubmit={(e) => {
            e.preventDefault();
            const station = Number(new FormData(e.currentTarget).get("station"));
            void op("dislodge", { epoch, station });
          }}
        >
          <p className="lead-sm">Put a seated piece back on the field. The score and the slot update with it. Pause first.</p>
          <label className="ref-field">
            Occupied slot
            <Select name="station" disabled={locked}>
              {f.removable!.map((j) => (
                <option key={j} value={j}>
                  {s.stations![j].id}
                </option>
              ))}
            </Select>
          </label>
          <button className="primary" disabled={locked}>
            Return piece to field
          </button>
        </form>
      )}
      <div hidden={tool !== "score"} className="ref-panel">
        <p className="lead-sm">Add or remove points by hand, with a reason. Only before the final whistle.</p>
        <div className="segmented wide alliance-pick" role="group" aria-label="Alliance">
          {["Blue", "Red"].map((a, i) => (
            <button key={a} aria-pressed={side === i} className={(side === i ? "on " : "") + a.toLowerCase()} onClick={() => setSide(i)}>
              {a}
            </button>
          ))}
        </div>
        <div className="stepper" role="group" aria-label="Points to add or remove">
          <button className="icon-button" aria-label="One point fewer" onClick={() => setDelta(delta - 1)}>
            −
          </button>
          <NumberCell className="m" label="Points" value={delta} onChange={setDelta} />
          <button className="icon-button" aria-label="One point more" onClick={() => setDelta(delta + 1)}>
            +
          </button>
          <span className={"stepper-out " + (side ? "red" : "blue")}>
            {side ? "Red" : "Blue"} {delta > 0 ? "+" : ""}
            {delta}
          </span>
        </div>
        <label className="ref-field">
          Reason
          <input placeholder="Required, e.g. missed entry at 1:42" value={reason} onChange={(e) => setReason(e.target.value)} />
        </label>
        <button
          className="primary"
          disabled={f.done || !reason.trim() || !delta}
          onClick={() => {
            op("adjust", { delta, side, reason });
            setReason("");
          }}
        >
          Log correction
        </button>
      </div>
      {canSpawn && (
        <form
          key={"spawn-" + epoch}
          hidden={tool !== "spawn"}
          className="ref-panel"
          onSubmit={(e) => {
            e.preventDefault();
            const form = new FormData(e.currentTarget);
            op("spawn", { at: ["X", "Y", "Z"].map((k) => Number(form.get(k))), kind: form.get("kind") });
          }}
        >
          <p className="lead-sm">Drop a new piece anywhere. Sandbox only. The field center is filled in.</p>
          <label className="ref-field">
            Type
            <Select name="kind">
              {pieces(s).map((kind) => (
                <option key={kind.id}>{kind.id}</option>
              ))}
            </Select>
          </label>
          <div className="xyz">
            {["X", "Y", "Z"].map((key, i) => (
              <label key={key} className="ref-field">
                {key} <small>m</small>
                <input className="m" name={key} type="number" step="any" required defaultValue={i === 2 ? 0.4 : s.field[i % 2] / 2} />
              </label>
            ))}
          </div>
          <button className="primary">Spawn at XYZ</button>
        </form>
      )}
    </div>
  );
}
