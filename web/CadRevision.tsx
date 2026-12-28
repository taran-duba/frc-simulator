/** What became of a setup when a later revision of the robot was imported, and the offer to carry one over. */
import type { Carried, CadOpen, Lines } from "./cad";
import { inCad } from "./cadText";
import type { UnitSystem } from "./units";

const count = (n: number, one: string, many = one + "s") => `${n} ${n === 1 ? one : many}`;
/** "2 moved: Upper roller (12.0 mm), Guard (3.0 mm)" */
function Some({ label, lines, units }: { label: string; lines: Lines; units: UnitSystem }) {
  if (!lines.count) return null;
  return (
    <li>
      <b>
        {lines.count} {label}
      </b>
      : {lines.some.slice(0, 8).map((l) => inCad(l, units)).join(", ")}
      {lines.count > 8 ? ` and ${lines.count - 8} more` : ""}
    </li>
  );
}
function List({ title, lines, units, tone }: { title: string; lines: string[]; units: UnitSystem; tone?: string }) {
  if (!lines.length) return null;
  return (
    <div className={"cad-carried " + (tone ?? "")}>
      <b>{title}</b>
      <ul>
        {lines.map((l) => (
          <li key={l}>{inCad(l, units)}</li>
        ))}
      </ul>
    </div>
  );
}
/** Shown at the top of step 2 for a robot whose setup came from the revision before. */
export function Revision({ carried, number, units }: { carried: Carried; number: number; units: UnitSystem }) {
  const look = carried.check.length + carried.lost.length,
    changed = carried.moved.count + carried.reshaped.count + carried.renamed.count + carried.added.count + carried.removed.count;
  return (
    <div className="card cad-revision" data-testid="cad-revision">
      <div className="card-head">
        <h3>Revision {number}</h3>
      </div>
      <p>
        Your setup was carried over from <b>{carried.from_name}</b>. {count(carried.same, "part")} did not change{changed ? "" : ", and nothing else did either"}.
      </p>
      {look > 0 ? <p className="review">{count(look, "thing")} to look at before you use it. They are listed below.</p> : <p className="note">Nothing needs a second look.</p>}
      <List title="Look at these" lines={carried.check} units={units} tone="check" />
      <List title="Could not be carried over" lines={carried.lost} units={units} tone="lost" />
      <details open={look === 0 && changed > 0 && changed < 12}>
        <summary>
          What changed in the CAD <span className="count">({changed})</span>
        </summary>
        <ul className="cad-changes">
          <Some label="moved" lines={carried.moved} units={units} />
          <Some label="changed shape" lines={carried.reshaped} units={units} />
          <Some label="renamed" lines={carried.renamed} units={units} />
          <Some label="new" lines={carried.added} units={units} />
          <Some label="gone" lines={carried.removed} units={units} />
          {!changed && <li>No part moved, changed or went away.</li>}
        </ul>
      </details>
      <details>
        <summary>
          Kept and followed <span className="count">({carried.kept.length + carried.new.length})</span>
        </summary>
        <List title="Kept as you set it" lines={carried.kept} units={units} />
        <List title="Followed the new CAD" lines={carried.new} units={units} />
      </details>
    </div>
  );
}
/** For a robot nobody has set up yet that looks like the next revision of one that is. */
export function Earlier({ earlier, carry, fresh, busy }: { earlier: NonNullable<CadOpen["earlier"]>; carry: (id: string) => void; fresh: () => void; busy: boolean }) {
  const best = earlier[0];
  return (
    <div className="card cad-revision offer" data-testid="cad-earlier">
      <div className="card-head">
        <h3>Is this a new revision?</h3>
      </div>
      <p>
        {Math.round(best.share * 100)}% of these parts are also in <b>{best.name}</b>, which you set up before. Fieldlab can carry its directions, joints, motors and masses over to this one and tell you what changed.
      </p>
      <div className="action-row">
        <button type="button" className="primary" disabled={busy} onClick={() => carry(best.id)}>
          Carry the setup over
        </button>
        <button type="button" disabled={busy} onClick={fresh}>
          No, start fresh
        </button>
      </div>
      {earlier.slice(1).map((e) => (
        <button key={e.id} type="button" className="quiet" disabled={busy} onClick={() => carry(e.id)}>
          Carry over from {e.name} instead ({Math.round(e.share * 100)}% the same)
        </button>
      ))}
    </div>
  );
}
