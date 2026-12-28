/** The inspector for the sketch: the selected part, or the piece and how it arrives. */
import { useState } from "react";
import type { Belt, BenchPiece, BenchPresets, Motor, Pivot, Roller, Tread, Wall } from "./bench";
import { Amount, NumberRow, PairRow, Row } from "./BenchFields";
import { inUnits } from "./engineText";
import { leaders, motorOf, surfaceSpeed } from "./benchDrive";
import { useStore, type Session } from "./benchSession";
import * as K from "./benchSketch";
import { FEED, GOAL, type Ref, type Sketch } from "./benchSketch";
import { Select } from "./Select";
import { show, type UnitSystem } from "./parameters";
import { Icon, Switch, Tip } from "./ui";

type Edit = (f: (b: Sketch) => Sketch, tag: string) => void;
type Common = { b: Sketch; presets: BenchPresets; units: UnitSystem; edit: Edit };

export function SketchPanel({ session, units }: { session: Session; units: UnitSystem }) {
  const s = useStore(session.state),
    b = s.doc!.now,
    presets = s.presets!;
  const edit: Edit = (f, tag) => session.edit(f, tag);
  const common = { b, presets, units, edit };
  const select = (selected: Ref | null) => session.state.set({ selected, tool: "select" });
  const r = s.selected;
  return (
    <div className="bench-sheet stacked">
      {s.notes.length > 0 && !r && (
        <div className="review bench-notes" role="note">
          <b>{s.notesTitle || "What the CAD does not say"}</b>
          <ul>
            {s.notes.map((n) => (
              <li key={n}>{inUnits(n, units)}</li>
            ))}
          </ul>
          <button className="quiet" onClick={() => session.state.set({ notes: [] })}>
            Got it
          </button>
        </div>
      )}
      {r ? (
        <>
          <PartHead key={r.kind + r.id} b={b} r={r} session={session} back={() => select(null)} />
          {r.kind === "roller" && <RollerPanel {...common} r={r} x={K.roller(b, r.id)!} split={(id, spans) => void session.wheels(id, spans)} />}
          {r.kind === "belt" && <BeltPanel {...common} r={r} x={K.belt(b, r.id)!} />}
          {r.kind === "wall" && <WallPanel {...common} r={r} x={b.walls.find((w) => w.id === r.id)!} />}
          {r.kind === "pivot" && <PivotPanel {...common} r={r} x={b.pivots.find((p) => p.id === r.id)!} />}
          {r.kind === "feed" && <FeedPanel {...common} />}
          {r.kind === "goal" && <GoalPanel {...common} />}
        </>
      ) : (
        <WholePanel {...common} select={select} />
      )}
    </div>
  );
}

// --- The whole mechanism -------------------------------------------------------------------

function WholePanel({ b, presets, units, edit, select }: Common & { select: (r: Ref) => void }) {
  return (
    <>
      <label className="bench-name">
        Name
        <input value={b.name} maxLength={100} onChange={(e) => edit((x) => ({ ...x, name: e.target.value }), "name")} />
      </label>
      <h3>Parts</h3>
      <div className="bench-list" role="group" aria-label="Parts of this mechanism">
        {K.parts(b).map((r) => (
          <button key={r.kind + r.id} onClick={() => select(r)}>
            {r.id || K.kindName[r.kind]}
            {r.id && !r.id.toLowerCase().includes(K.kindName[r.kind].toLowerCase()) && <small> {K.kindName[r.kind].toLowerCase()}</small>}
          </button>
        ))}
      </div>
      {!b.rollers.length && !b.belts.length && <p className="note">Nothing moves the piece yet. Add a roller or a belt from the bar above the drawing.</p>}
      <h3>Game piece</h3>
      <PiecePanel b={b} presets={presets} units={units} edit={edit} />
      <h3>How pieces arrive</h3>
      <NumberRow label="Pieces" tip="How many pieces come one after another in each try." value={b.feed.count} kind="count" units={units} min={1} max={12} step={1} set={(v) => edit((x) => K.patched(x, FEED, { count: Math.round(v) }), "count")} />
      {b.feed.count > 1 && <NumberRow label="Time between" tip="From one piece starting to the next. A piece waits if the one before is still in the way." value={b.feed.interval} kind="seconds" units={units} min={0} max={30} set={(v) => edit((x) => K.patched(x, FEED, { interval: v }), "interval")} />}
      <Row label="On the floor" tip="Turn this on for an intake. The floor and the pieces on it come at the mechanism as if the robot drove forward.">
        <div className="slide">
          <Switch name="On the floor" label={b.floor ? "Yes" : "No"} on={!!b.floor} set={(on) => edit((x) => (on ? { ...x, floor: { friction: 0.8, speed: 1 } } : without(x, "floor")), "floor")} />
          {b.floor && (
            <label className="inline">
              driving at
              <Amount label="Driving speed" value={b.floor.speed} kind="speed" units={units} min={-6} max={6} step={0.1} set={(v) => edit((x) => ({ ...x, floor: { ...x.floor!, speed: v } }), "floor speed")} />
            </label>
          )}
        </div>
      </Row>
      <NumberRow label="Inside width" tip="Across the mechanism, between its side plates. This is the direction you cannot see in the side view." value={b.width} kind="length" units={units} min={0.02} max={2} set={(v) => edit((x) => ({ ...x, width: v }), "width")} />
      <details>
        <summary>How much each try varies</summary>
        <p className="note">Real pieces never arrive the same way twice. Each try picks a random start inside these limits.</p>
        <NumberRow label="Side to side" value={b.feed.across ?? 0} kind="length" units={units} min={0} max={1} suffix={"± " + unitOf(units)} set={(v) => edit((x) => K.patched(x, FEED, { across: v }), "across")} />
        <NumberRow label="Along its path" value={b.feed.along ?? 0} kind="length" units={units} min={0} max={1} suffix={"± " + unitOf(units)} set={(v) => edit((x) => K.patched(x, FEED, { along: v }), "along")} />
        <NumberRow label="Tilt" value={b.feed.tilt ?? 0} kind="angle" units={units} min={0} max={3.2} step={1} suffix="± deg" set={(v) => edit((x) => K.patched(x, FEED, { tilt: v }), "tilt")} />
      </details>
      <details>
        <summary>More settings</summary>
        <NumberRow label="Time limit" tip="A try ends here even if a piece is still moving." value={b.seconds} kind="seconds" units={units} min={0.1} max={60} step={0.1} set={(v) => edit((x) => ({ ...x, seconds: v }), "seconds")} />
        <NumberRow label="Side plate grip" tip="Friction against the side plates. Clear plastic is about 0.25." value={b.side_friction ?? 0} kind="ratio" units={units} min={0} max={3} set={(v) => edit((x) => ({ ...x, side_friction: v }), "side friction")} />
        {b.floor && <NumberRow label="Floor grip" tip="Friction of the floor. Carpet is about 0.8." value={b.floor.friction} kind="ratio" units={units} min={0} max={3} set={(v) => edit((x) => ({ ...x, floor: { ...x.floor!, friction: v } }), "floor friction")} />}
      </details>
    </>
  );
}
const unitOf = (u: UnitSystem) => (u === "metric" ? "cm" : "in");
const without = <T extends object>(x: T, key: keyof T): T => {
  const { [key]: _, ...rest } = x;
  return rest as T;
};

export function PiecePanel({ b, presets, units, edit }: Common) {
  const p = b.piece,
    preset = presets.pieces.find((x) => x.piece.name === p.name),
    own = !preset || JSON.stringify(preset.piece) !== JSON.stringify(p);
  const set = (patch: Partial<BenchPiece>, tag: string) => edit((x) => ({ ...x, piece: { ...x.piece, ...patch } }), "piece " + tag);
  const soft = (patch: Partial<BenchPiece["soft"]>, tag: string) => edit((x) => ({ ...x, piece: { ...x.piece, soft: { ...x.piece.soft, ...patch } } }), "piece " + tag);
  const size = p.shape && "Box" in p.shape ? p.shape.Box.size : p.shape && "Ellipsoid" in p.shape ? p.shape.Ellipsoid.size : null;
  return (
    <>
      <Row
        label="Piece"
        note={preset ? (own ? "you changed its numbers" : "squash force and grip are estimates") : "your own numbers"}
        tip={preset && (<><b>Measured.</b> {inUnits(preset.measured, units)} <b>Estimated.</b> {inUnits(preset.estimated, units)}</>)}
      >
        <Select aria-label="Game piece" value={preset?.id ?? "own"} onValueChange={(id) => { const made = presets.pieces.find((x) => x.id === id); if (made) edit((x) => fitted(x, made.piece), "piece"); }}>
          {!preset && <option value="own">{p.name}</option>}
          {presets.pieces.map((x) => (
            <option key={x.id} value={x.id}>
              {x.piece.name}
            </option>
          ))}
        </Select>
      </Row>
      <details>
        <summary>Size, weight and squash</summary>
        {preset && (
          <div className="bench-source">
            <p>
              <b>Measured</b> {inUnits(preset.measured, units)}
            </p>
            <p>
              <b>Estimated</b> {inUnits(preset.estimated, units)}
            </p>
            {own && (
              <button className="quiet" onClick={() => edit((x) => ({ ...x, piece: preset.piece }), "piece reset")}>
                Put the original numbers back
              </button>
            )}
          </div>
        )}
        <NumberRow label="Squash force" tip={MEASURE} value={p.soft.squash} kind="force" units={units} min={0.5} max={20000} step={1} note="to squash it by 10% between two flat boards" set={(v) => soft({ squash: v }, "squash")} />
        {!size && <NumberRow label={p.shape && "Frustum" in p.shape ? "Base diameter" : "Diameter"} value={2 * p.radius} kind="length" units={units} min={0.01} max={1.2} set={(v) => set({ radius: v / 2 }, "radius")} />}
        {p.tube && <PairRow label="Tube" names={["Length", "Bore"]} value={[p.tube.length, 2 * p.tube.bore]} kind="length" units={units} min={0.01} max={2} set={([length, bore]) => set({ tube: { length, bore: bore / 2 } }, "tube")} />}
        {p.shape && "Frustum" in p.shape && (
          <PairRow label="Cone" names={["Height", "Top"]} value={[p.shape.Frustum.height, 2 * p.shape.Frustum.top_radius]} kind="length" units={units} min={0} max={2} set={([height, top]) => set({ shape: { Frustum: { height, top_radius: top / 2 } } }, "cone")} />
        )}
        {size &&
          ["Length", "Width", "Height"].map((label, k) => (
            <NumberRow key={label} label={label} value={size[k]} kind="length" units={units} min={0.01} max={2} set={(v) => {
              const next = size.map((q, i) => (i === k ? v : q)) as typeof size;
              set({ shape: p.shape && "Box" in p.shape ? { Box: { size: next } } : { Ellipsoid: { size: next } } }, label);
            }} />
          ))}
        <NumberRow label="Weight" value={p.mass} kind="mass" units={units} min={0.005} max={20} set={(v) => set({ mass: v }, "mass")} />
        <NumberRow label="Grip" tip="Friction of its surface. What counts is this and the grip of whatever it touches, taken together." value={p.friction} kind="ratio" units={units} min={0} max={3} set={(v) => set({ friction: v }, "friction")} />
        <NumberRow label="Bounce loss" tip="How fast a squashed piece stops wobbling. 0% rings like a bell, 100% never bounces." value={p.soft.damping} kind="percent" units={units} min={0} max={1} step={1} set={(v) => soft({ damping: v }, "damping")} />
        <NumberRow label="Most squash" tip="Beyond this the piece may be damaged. The report warns when a piece gets there." value={p.soft.max_squash ?? 0.4} kind="percent" units={units} min={0.01} max={0.9} step={1} set={(v) => soft({ max_squash: v }, "most")} />
      </details>
    </>
  );
}
export const MEASURE = "Put the piece on a kitchen or bathroom scale and set it to zero. Press a flat board down on it until it is 10% thinner, and read the scale. 1 lb is 4.4 N, 1 kg is 9.8 N.";
/** Another piece at the same start. On the floor it is lifted or lowered to rest there. */
export function fitted(b: Sketch, piece: BenchPiece): Sketch {
  const low = (p: BenchPiece) => -Math.min(...K.outline(p, b.width).map((q) => q[1]));
  const lift = b.floor ? low(piece) - low(b.piece) : 0;
  return { ...b, piece, feed: { ...b.feed, at: [b.feed.at[0], Math.round((b.feed.at[1] + lift) * 1e6) / 1e6] } };
}

// --- One part ------------------------------------------------------------------------------

function PartHead({ b, r, session, back }: { b: Sketch; r: Ref; session: Session; back: () => void }) {
  const [name, setName] = useState(r.id);
  const bad = !!r.id && K.renamed(b, r, name) === null;
  const commit = () => {
    const next = K.renamed(b, r, name);
    if (next && next !== b) session.edit(next, null, { ...r, id: name.trim() });
    else if (!next) setName(r.id);
  };
  return (
    <div className="bench-head">
      <div className="card-head">
        <button className="icon-button" aria-label="Back to the whole mechanism" title="Back to the whole mechanism" onClick={back}>
          <Icon name="back" />
        </button>
        <h3>{K.kindName[r.kind]}</h3>
        <span className="grow" />
        {r.id && (
          <button className="quiet" onClick={() => session.edit((x) => K.removed(x, r))}>
            Delete
          </button>
        )}
      </div>
      {r.id && (
        <label className="bench-name">
          Name
          <input value={name} maxLength={64} aria-invalid={bad} onChange={(e) => setName(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
        </label>
      )}
      {bad && <p className="review">{name.trim() ? "Another part has that name." : "Give it a name."}</p>}
    </div>
  );
}

type Part<T> = Common & { r: Ref; x: T };
/** Fixed to the frame, or carried by a pivot. */
function RidesOn({ b, r, on, edit }: { b: Sketch; r: Ref; on?: string; edit: Edit }) {
  if (!b.pivots.length) return null;
  return (
    <Row label="Fixed to" tip="A part on a pivot swings with it.">
      <Select aria-label="Fixed to" value={on ?? ""} onValueChange={(v) => edit((x) => K.patched(x, r, { on: v || undefined }), "on")}>
        <option value="">The robot frame</option>
        {b.pivots.map((p) => (
          <option key={p.id} value={p.id}>
            {p.id}
          </option>
        ))}
      </Select>
    </Row>
  );
}
function TreadRows({ x, r, presets, units, edit }: Part<Roller | Belt>) {
  const t = x.tread,
    known = presets.treads.find((m) => m.name === t.material);
  const set = (f: (t: Tread, radius: number) => Tread, tag: string) =>
    edit((b) => {
      const now = r.kind === "roller" ? K.roller(b, r.id)! : K.belt(b, r.id)!;
      return K.patched(b, r, { tread: f(now.tread, now.radius) });
    }, r.id + tag);
  return (
    <>
      <Row label="Tread" tip={known && inUnits(known.note, units)} note="grip and softness are estimates">
        <Select aria-label="Tread material" value={known ? known.name : "own"} onValueChange={(v) => { const m = presets.treads.find((q) => q.name === v); if (m) set((_, radius) => K.treadOf(m, radius), "material"); }}>
          {!known && <option value="own">{t.material}</option>}
          {presets.treads.map((m) => (
            <option key={m.name}>{m.name}</option>
          ))}
        </Select>
      </Row>
      <NumberRow label="Tread depth" tip="How thick the soft layer is. It cannot be squashed by more than this. A deeper layer of the same rubber is softer." value={t.depth} kind="length" units={units} min={0} max={x.radius * 0.95} set={(v) => set((q) => K.deep(q, v), "depth")} />
      <NumberRow label="Tread grip" tip="Friction of the tread. Dust and wear lower it." value={t.friction} kind="ratio" units={units} min={0} max={3} set={(v) => set((q) => ({ ...q, friction: v }), "friction")} />
    </>
  );
}
const motorStart = (presets: BenchPresets): Motor => ({ motor: (presets.motors.find((m) => m.id === "kraken-x60") ?? presets.motors[0]).id, count: 1, ratio: 3, volts: -10, current_limit: 40, efficiency: 0.9 });
function DriveRows({ b, r, x, presets, units, edit }: Part<Roller | Belt>) {
  const m = x.drive,
    from = x.follows,
    lead = leaders(b, r.id),
    how = m ? "motor" : from ? from[0] : "";
  const set = (patch: Partial<Motor>, tag: string) =>
    edit((q) => {
      const now = (r.kind === "roller" ? K.roller(q, r.id) : K.belt(q, r.id))!.drive!;
      const drive = { ...now, ...patch };
      if (drive.current_limit === undefined) delete drive.current_limit;
      return K.patched(q, r, { drive });
    }, r.id + tag);
  const speed = surfaceSpeed(b, r.id, presets.motors),
    motor = motorOf(b, r.id),
    spec = presets.motors.find((q) => q.id === m?.motor);
  return (
    <>
      <h3>What turns it</h3>
      <Row label="Turned by" tip="Give it a motor, gear or belt it to another roller, or let it spin freely.">
        <Select
          aria-label="Turned by"
          value={how === "motor" || how === "" ? how : "to:" + how}
          onValueChange={(v) => edit((q) => K.patched(q, r, v === "motor" ? { drive: m ?? motorStart(presets), follows: undefined } : v ? { drive: undefined, follows: [v.slice(3), from?.[1] ?? 1] } : { drive: undefined, follows: undefined }), r.id + "how" + v)}
        >
          <option value="motor">Its own motor</option>
          <option value="">Nothing, it spins freely</option>
          {lead.map((q) => (
            <option key={q.id} value={"to:" + q.id}>
              Geared to {q.id}
            </option>
          ))}
        </Select>
      </Row>
      {from && (
        <>
          <NumberRow label="Turns per turn" tip={`How far this turns for one turn of ${from[0]}.`} value={Math.abs(from[1])} kind="ratio" units={units} min={0.01} max={100} set={(v) => edit((q) => K.patched(q, r, { follows: [from[0], v * Math.sign(from[1])] }), r.id + "ratio")} />
          <Row label="Direction" tip="Two meshed gears turn opposite ways. A belt keeps the same way.">
            <Pick label="Direction" value={from[1] > 0 ? "same" : "opposite"} options={[["same", `Same as ${from[0]}`], ["opposite", "Opposite"]]} set={(v) => edit((q) => K.patched(q, r, { follows: [from[0], Math.abs(from[1]) * (v === "same" ? 1 : -1)] }), r.id + "way")} />
          </Row>
        </>
      )}
      {m && (
        <>
          <Row label="Motor" tip={spec && <>Free speed {Math.round((spec.free_speed * 60) / (2 * Math.PI))} rpm, stall torque {spec.stall_torque.toFixed(1)} N m at {Math.round(spec.stall_current)} A. {spec.basis === "vendor" ? "From the vendor." : "An estimate, not from the vendor."}</>} note={spec?.basis === "estimate" ? "its figures are estimates" : undefined}>
            <span className="bench-motor">
              <Amount label="Motors" value={m.count} kind="count" units={units} min={1} max={8} step={1} suffix="×" set={(v) => set({ count: Math.round(v) }, "count")} />
              <Select aria-label="Motor type" value={m.motor} onValueChange={(v) => set({ motor: v }, "motor")}>
                {!spec && <option value={m.motor}>{m.motor}</option>}
                {presets.motors.map((q) => (
                  <option key={q.id} value={q.id}>
                    {q.label}
                  </option>
                ))}
              </Select>
            </span>
          </Row>
          <NumberRow label="Gear ratio" tip="Motor turns for one turn of the roller. Higher is slower and stronger." value={m.ratio} kind="ratio" units={units} min={0.05} max={1000} suffix=": 1" set={(v) => set({ ratio: v }, "gearing")} />
          <Row label="Direction" tip="A roller above the piece pulls it to the left when it turns clockwise.">
            <Pick label="Direction" value={m.volts > 0 ? "ccw" : "cw"} options={[["cw", "Clockwise"], ["ccw", "Counterclockwise"]]} set={(v) => set({ volts: Math.abs(m.volts) * (v === "ccw" ? 1 : -1) }, "way")} />
          </Row>
          <NumberRow label="Voltage" tip="What the robot code sends the motor. 12 V is full power." value={Math.abs(m.volts)} kind="ratio" units={units} min={0} max={12} step={0.1} suffix="V" set={(v) => set({ volts: v * (m.volts > 0 ? 1 : -1) }, "volts")} />
          <Row label="Current limit" tip="Per motor, stator current. It caps the torque so a stalled motor does not burn out.">
            <div className="slide">
              <Switch compact name="Current limit" label={m.current_limit === undefined ? "Off" : "On"} on={m.current_limit !== undefined} set={(on) => set({ current_limit: on ? 40 : undefined }, "limited")} />
              {m.current_limit !== undefined && <Amount label="Current limit" value={m.current_limit} kind="count" units={units} min={1} max={1000} step={1} suffix="A" set={(v) => set({ current_limit: v }, "limit")} />}
            </div>
          </Row>
        </>
      )}
      <Row label="Surface speed" tip="How fast the tread moves with nothing touching it. It slows down when a piece loads it.">
        <p className="bench-read m">{speed === null ? (motor ? "motor not listed" : "turned only by the piece") : show(speed, "speed", units)}</p>
      </Row>
    </>
  );
}
function Pick<T extends string>({ label, value, options, set }: { label: string; value: T; options: [T, string][]; set: (v: T) => void }) {
  return (
    <div className="segmented" role="group" aria-label={label}>
      {options.map(([id, text]) => (
        <button key={id} aria-pressed={value === id} className={value === id ? "on" : ""} onClick={() => set(id)}>
          {text}
        </button>
      ))}
    </div>
  );
}
function Inertia({ r, value, units, edit }: { r: Ref; value: number; units: UnitSystem; edit: Edit }) {
  // Shown in g m², which keeps a small roller above two decimals.
  return <NumberRow label="Spin inertia" tip="How hard it is to spin up, without the motor. A flywheel has more, and slows down less. Your CAD can tell you." value={value * 1000} kind="ratio" units={units} min={1e-4} max={10000} suffix="g m²" set={(v) => edit((b) => K.patched(b, r, { inertia: v / 1000 }), r.id + "inertia")} />;
}
/** Splits a roller into evenly spaced wheels of one width, edge to edge of what it covers now. */
export function wheelSpans(span: [number, number], count: number, width: number): [number, number][] {
  const [low, high] = span,
    room = high - low,
    w = Math.min(width, room / count),
    gap = count > 1 ? (room - count * w) / (count - 1) : 0;
  return Array.from({ length: count }, (_, k) => {
    const a = low + k * (w + gap);
    return [Math.round(a * 1e5) / 1e5, Math.round((a + w) * 1e5) / 1e5] as [number, number];
  });
}
function Wheels({ b, x, units, split }: { b: Sketch; x: Roller; units: UnitSystem; split: (spans: [number, number][]) => void }) {
  const [count, setCount] = useState(3),
    [width, setWidth] = useState(0.025),
    span = x.span ?? [-b.width / 2, b.width / 2],
    fits = count * width < span[1] - span[0] - 0.002;
  return (
    <Row label="Separate wheels" tip="Wheels on a shaft with gaps between them. A piece that meets a gap touches no wheel, which a full roller hides. Each wheel becomes its own roller on the same shaft.">
      <span className="bench-pair">
        <span>
          <small>Wheels</small>
          <Amount label="Number of wheels" value={count} kind="count" units={units} min={2} max={8} step={1} suffix="×" set={(v) => setCount(Math.round(v))} />
        </span>
        <span>
          <small>Each</small>
          <Amount label="Width of each wheel" value={width} kind="length" units={units} min={0.005} max={1} set={setWidth} />
        </span>
      </span>
      <button disabled={!fits} onClick={() => split(wheelSpans(span, count, width))}>
        Split into {count} wheels
      </button>
      {!fits && <p className="explain">That many wheels of that width leave no gaps. A roller without gaps is what you have now.</p>}
    </Row>
  );
}
function RollerPanel(p: Part<Roller> & { split?: (id: string, spans: [number, number][]) => void }) {
  const { b, r, x, units, edit } = p,
    half = b.width / 2;
  return (
    <>
      <NumberRow label="Diameter" value={2 * x.radius} kind="length" units={units} min={2 * K.RADIUS[0]} max={2 * K.RADIUS[1]} set={(v) => edit((q) => K.resized(q, r.id, v / 2), r.id + "size")} />
      <PairRow label="Middle" value={x.center} kind="length" units={units} min={-10} max={10} set={(center) => edit((q) => K.patched(q, r, { center }), r.id + "at")} />
      <TreadRows {...p} />
      <RidesOn b={b} r={r} on={x.on} edit={edit} />
      <DriveRows {...p} />
      <details>
        <summary>More about this roller</summary>
        <Row label="Across the width" tip="A full-width roller, or wheels that only touch part of it. Measured from the middle.">
          <div className="slide">
            <Switch compact name="Full width" label={x.span ? "Part of it" : "All of it"} on={!x.span} set={(on) => edit((q) => K.patched(q, r, { span: on ? undefined : [-half / 2, half / 2] }), r.id + "span on")} />
          </div>
          {x.span && (
            <span className="bench-pair below">
              {(["From", "To"] as const).map((n, k) => (
                <span key={n}>
                  <small>{n}</small>
                  <Amount label={"Width " + n.toLowerCase()} value={x.span![k]} kind="length" units={units} min={k ? x.span![0] + 0.001 : -half} max={k ? half : x.span![1] - 0.001} set={(v) => edit((q) => K.patched(q, r, { span: k ? [x.span![0], v] : [v, x.span![1]] }), r.id + "span")} />
                </span>
              ))}
            </span>
          )}
        </Row>
        {p.split && !x.follows && <Wheels b={b} x={x} units={units} split={(spans) => p.split!(r.id, spans)} />}
        <Inertia r={r} value={x.inertia} units={units} edit={edit} />
        {x.drive && <Efficiency r={r} drive={x.drive} units={units} edit={edit} />}
        {x.drive && x.on && <OnArm r={r} drive={x.drive} on={x.on} edit={edit} />}
      </details>
    </>
  );
}
/** Whether the motor rides on the arm, which then feels its torque the other way round. */
const OnArm = ({ r, drive, on, edit }: { r: Ref; drive: Motor; on: string; edit: Edit }) => (
  <Row label="Motor sits on" tip={`A motor bolted to ${on} pushes back on it when it turns the roller, so a loaded roller lifts or presses its own arm. A motor on the frame does not.`}>
    <Pick label="Motor sits on" value={drive.on_arm ? "arm" : "frame"} options={[["frame", "The frame"], ["arm", on]]} set={(v) => edit((q) => K.patched(q, r, { drive: { ...drive, on_arm: v === "arm" ? true : undefined } }), r.id + "on arm")} />
  </Row>
);
const Efficiency = ({ r, drive, units, edit }: { r: Ref; drive: Motor; units: UnitSystem; edit: Edit }) => (
  <NumberRow label="Gear efficiency" tip="Share of the motor's power that gets through the gears and belts. 90% is a fair guess." value={drive.efficiency ?? 0.9} kind="percent" units={units} min={0.3} max={1} step={1} set={(v) => edit((q) => K.patched(q, r, { drive: { ...drive, efficiency: v } }), r.id + "efficiency")} />
);
function BeltPanel(p: Part<Belt>) {
  const { b, r, x, units, edit } = p;
  return (
    <>
      <PairRow label="First pulley" value={x.from} kind="length" units={units} min={-10} max={10} set={(from) => edit((q) => K.patched(q, r, { from }), r.id + "from")} />
      <PairRow label="Second pulley" value={x.to} kind="length" units={units} min={-10} max={10} set={(to) => edit((q) => K.patched(q, r, { to }), r.id + "to")} />
      <NumberRow label="Pulley diameter" tip="Measured to the outside of the belt." value={2 * x.radius} kind="length" units={units} min={2 * K.RADIUS[0]} max={2 * K.RADIUS[1]} set={(v) => edit((q) => K.resized(q, r.id, v / 2), r.id + "size")} />
      <TreadRows {...p} />
      <RidesOn b={b} r={r} on={x.on} edit={edit} />
      <DriveRows {...p} />
      <details>
        <summary>More about this belt</summary>
        <Inertia r={r} value={x.inertia} units={units} edit={edit} />
        {x.drive && <Efficiency r={r} drive={x.drive} units={units} edit={edit} />}
        {x.drive && x.on && <OnArm r={r} drive={x.drive} on={x.on} edit={edit} />}
      </details>
    </>
  );
}
function WallPanel({ b, r, x, units, edit }: Part<Wall>) {
  const points = (
    <ol className="bench-points">
      {x.points.map((p, i) => (
        <li key={i}>
          {(["X", "Z"] as const).map((n, k) => (
            <span key={n}>
              <small>{n}</small>
              <Amount label={`Corner ${i + 1} ${n}`} value={p[k]} kind="length" units={units} min={-10} max={10} set={(v) => edit((q) => K.pulled(q, r, "point:" + i, k ? [p[0], v] : [v, p[1]]), r.id + i + n)} />
            </span>
          ))}
          <button className="icon-button" aria-label={`Delete corner ${i + 1}`} disabled={x.points.length <= 2} onClick={() => edit((q) => K.patched(q, r, { points: x.points.filter((_, j) => j !== i) }), r.id + "less" + x.points.length)}>
            <Icon name="close" size={14} />
          </button>
        </li>
      ))}
    </ol>
  );
  return (
    <>
      <NumberRow label="Thickness" value={x.thickness} kind="length" units={units} min={0.0005} max={0.2} set={(v) => edit((q) => K.patched(q, r, { thickness: v }), r.id + "thick")} />
      <NumberRow label="Grip" tip="Friction of its surface. Clear plastic is about 0.25, bumper cloth about 0.5." value={x.friction} kind="ratio" units={units} min={0} max={3} set={(v) => edit((q) => K.patched(q, r, { friction: v }), r.id + "friction")} />
      <Row label="Shape" tip="A closed plate joins its last corner to its first.">
        <Pick label="Shape" value={x.closed ? "closed" : "open"} options={[["open", "Open"], ["closed", "Closed"]]} set={(v) => edit((q) => K.patched(q, r, { closed: v === "closed" }), r.id + "closed")} />
      </Row>
      <RidesOn b={b} r={r} on={x.on} edit={edit} />
      {x.points.length > 5 ? (
        <details>
          <summary>{x.points.length} corners</summary>
          {points}
        </details>
      ) : (
        <>
          <h3>Corners</h3>
          {points}
        </>
      )}
      <p className="note">Pull a small dot in the middle of an edge to add a corner.</p>
    </>
  );
}
function PivotPanel({ b, r, x, units, edit }: Part<Pivot>) {
  const set = (patch: Partial<Pivot>, tag: string) => edit((q) => K.patched(q, r, patch), r.id + tag);
  const torque = (label: string, key: "preload" | "gravity", tip: string) => <NumberRow label={label} tip={tip} value={x[key] ?? 0} kind="ratio" units={units} min={-500} max={500} suffix="N m" set={(v) => set({ [key]: v }, key)} />;
  const could = K.parts(b).filter((q) => q.kind === "roller" || q.kind === "belt" || q.kind === "wall");
  const riding = K.riders(b, r.id);
  return (
    <>
      <Row label="Carries" tip="These swing together around the pivot.">
        {could.length ? (
          <div className="bench-checks">
            {could.map((q) => (
              <label key={q.kind + q.id}>
                <input type="checkbox" checked={riding.some((y) => K.same(y, q))} onChange={(e) => edit((y) => K.patched(y, q, { on: e.target.checked ? r.id : undefined }), r.id + "carries" + q.id)} />
                {q.id}
              </label>
            ))}
          </div>
        ) : (
          <p className="explain">Add a roller, belt or plate first.</p>
        )}
      </Row>
      <PairRow label="Position" value={x.at} kind="length" units={units} min={-10} max={10} note={riding.length ? "hold Shift while dragging to take its parts along" : undefined} set={(at) => set({ at }, "at")} />
      <PairRow label="Can swing" names={["Down to", "Up to"]} tip="How far it turns from where it is drawn. Down is clockwise (0 or less), up is counter-clockwise (0 or more)." value={x.limits} kind="angle" units={units} min={-6.28} max={6.28} step={1} set={([lo, hi]) => set({ limits: [Math.min(0, lo), Math.max(0, hi)] }, "limits")} />
      {torque("Preload", "preload", "Torque that pushes it at the drawn position, from a spring or a piston. Positive turns it counter-clockwise.")}
      <NumberRow label="Spring" tip="Torque that grows as it swings away from where it is drawn, and pushes it back." value={x.spring ?? 0} kind="ratio" units={units} min={0} max={5000} suffix="N m/rad" set={(spring) => set({ spring }, "spring")} />
      {torque("Weight", "gravity", "Weight of the arm times how far out it acts. Negative pulls it clockwise.")}
      <details>
        <summary>More about this pivot</summary>
        <NumberRow label="Arm inertia" tip="How hard it is to swing, with everything on it. Your CAD can tell you." value={x.inertia} kind="ratio" units={units} min={1e-5} max={50} suffix="kg m²" set={(inertia) => set({ inertia }, "inertia")} />
        <NumberRow label="Damping" tip="Slows the swing, like friction in the joint." value={x.damping ?? 0} kind="ratio" units={units} min={0} max={500} suffix="N m s" set={(damping) => set({ damping }, "damping")} />
      </details>
    </>
  );
}
function FeedPanel({ b, units, edit }: Common) {
  const { at, velocity: v } = b.feed,
    speed = Math.hypot(...v),
    angle = speed > 1e-6 ? Math.atan2(v[1], v[0]) : 0;
  const aim = (s: number, a: number) => K.patched(b, FEED, { velocity: [Math.round(s * Math.cos(a) * 1e4) / 1e4, Math.round(s * Math.sin(a) * 1e4) / 1e4] });
  return (
    <>
      <PairRow label="Middle" tip="Where the middle of each piece starts." value={at} kind="length" units={units} min={-10} max={10} set={(p) => edit((x) => K.patched(x, FEED, { at: p }), "feed at")} />
      <NumberRow label="Speed" tip="How fast it is already moving. On the floor, the driving speed is added." value={speed} kind="speed" units={units} min={0} max={30} step={0.1} set={(s) => edit(() => aim(s, angle), "feed speed")} />
      {speed > 1e-6 && <NumberRow label="Direction" tip="0 is forward, 90 is straight up, 180 is back." value={angle} kind="angle" units={units} min={-Math.PI} max={Math.PI} step={1} set={(a) => edit(() => aim(speed, a), "feed angle")} />}
      <p className="note">How many pieces, and how much they vary, is with the whole mechanism.</p>
    </>
  );
}
function GoalPanel({ b, units, edit }: Common) {
  return (
    <>
      <PairRow label="From" value={b.goal.from} kind="length" units={units} min={-10} max={10} set={(from) => edit((x) => K.patched(x, GOAL, { from }), "goal from")} />
      <PairRow label="To" value={b.goal.to} kind="length" units={units} min={-10} max={10} set={(to) => edit((x) => K.patched(x, GOAL, { to }), "goal to")} />
      <p className="note">A piece got through when its middle crosses this line. Exit speed and angle are read there.</p>
    </>
  );
}
export const HonestLine = () => (
  <p className="bench-honest">
    Good for comparing designs. Not for exact numbers until you measure your own pieces and wheels.
    <Tip label="How to measure squash force">{MEASURE} Then type it under Game piece, Size, weight and squash. Press a wheel on the scale the same way to check your tread.</Tip>
  </p>
);
