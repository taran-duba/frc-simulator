/** Step 3 of From CAD: what the CAD says about the robot, where each number came from, and which robot gets it. */
import type { Derived } from "./cad";
import { basisWords, findingRows, unset, type FindingRow } from "./cadText";
import type { Season } from "./types";
import { Icon, Tip } from "./ui";
import { show, type UnitSystem } from "./units";

type Change = Pick<FindingRow, "field" | "label" | "value" | "was">;
export type Applied = { slot: number; name: string; changes: Change[]; kept: number; /** Where the robot started before. */ start: readonly number[] };
/** The start as a row, when the robot had to move to fit there. */
export function moved(was: readonly number[], now: readonly number[], units: UnitSystem): Change[] {
  const at = ([x, y]: readonly number[]) => `${show(x, "distance", units)}, ${show(y, "distance", units)}`;
  return was[0] === now[0] && was[1] === now[1] ? [] : [{ field: "/start", label: "Starting place", was: at(was), value: at(now) }];
}
/** The changes to name after applying: what was ticked and is really different. */
export const changesOf = (rows: FindingRow[], skip: ReadonlySet<string>) => rows.filter((r) => !skip.has(r.field) && r.was !== null);

export function Findings({ derived, season, slot, skip, units, toggle, choose }: {
  derived: Derived;
  season: Season;
  slot: number;
  skip: ReadonlySet<string>;
  units: UnitSystem;
  toggle: (field: string) => void;
  choose: (slot: number) => void;
}) {
  const robot = season.robots[slot];
  const rows = findingRows(derived.findings, robot, units);
  return (
    <>
      <div className="card">
        <div className="card-head">
          <h3>Which robot gets it</h3>
        </div>
        <div className="slots" role="group" aria-label="Robot to put the CAD on">
          {season.robots.map((r, i) => (
            <button key={r.id} type="button" className={"chip n " + (r.side ? "red" : "blue")} aria-pressed={i === slot} aria-label={"Robot " + r.id} onClick={() => choose(i)}>
              {r.id}
            </button>
          ))}
        </div>
      </div>
      <div className="card">
        <div className="card-head">
          <h3>What the CAD says</h3>
          <Tip label="About this list">Untick anything you know better. The robot then keeps the value it has. Size always comes along, because the shape is built inside it.</Tip>
        </div>
        <ul className="cad-findings">
          {rows.map((r) => {
            const on = !skip.has(r.field);
            return (
              <li key={r.field} className={on ? "" : "off"}>
                <label>
                  <input type="checkbox" checked={on} disabled={r.fixed} aria-label={"Use " + r.label.toLowerCase()} onChange={() => toggle(r.field)} />
                  <span className="cad-label">{r.label}</span>
                  <b className="m">{r.value}</b>
                  <span className={"cad-from" + (r.basis === "Assumed" ? " guess" : "")}>{basisWords[r.basis]}</span>
                </label>
                <p>
                  {r.from}
                  {r.was !== null && (
                    <span className="m">
                      {" "}
                      {r.was === unset ? `Not set on ${robot.id} yet.` : `${robot.id} has ${r.was}.`}
                    </span>
                  )}
                </p>
              </li>
            );
          })}
        </ul>
      </div>
      {derived.notes.length > 0 && (
        <details className="cad-notes">
          <summary>
            Good to know <span className="count">({derived.notes.length})</span>
          </summary>
          <ul>
            {derived.notes.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

export function Done({ applied, now, units, drive, tune, again, busy }: { applied: Applied; /** Where the robot starts now. */ now: readonly number[]; units: UnitSystem; drive: () => void; tune: () => void; again: () => void; busy: boolean }) {
  const changes = [...applied.changes, ...moved(applied.start, now, units)];
  return (
    <div className="card cad-done" role="status">
      <div className="card-head">
        <Icon name="check" />
        <h3>{applied.name} is drawn from the CAD</h3>
      </div>
      {changes.length ? (
        <table>
          <tbody>
            {changes.map((c) => (
              <tr key={c.field}>
                <th>{c.label}</th>
                <td className="m">{c.was}</td>
                <td className="m">
                  <Icon name="arrow" size={12} />
                </td>
                <td className="m">
                  <b>{c.value}</b>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p>Its numbers already matched. Only the shape changed.</p>
      )}
      {applied.kept > 0 && (
        <p className="note">
          You kept the robot's own value for {applied.kept} {applied.kept === 1 ? "other thing" : "other things"}.
        </p>
      )}
      <div className="action-row">
        <button type="button" className="primary with-icon" disabled={busy} onClick={drive}>
          <Icon name="drive" />
          Drive it now
        </button>
        <button type="button" onClick={tune}>
          Fine-tune it on the Robot tab
        </button>
        <button type="button" className="quiet" onClick={again}>
          Put it on another robot
        </button>
      </div>
    </div>
  );
}
