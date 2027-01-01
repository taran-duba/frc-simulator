/** The first things to check about an imported robot: which way it faces, and what it weighs. */
import { useState } from "react";
import type { Assembly, Axis, Setup, TeamStatus } from "./cad";
import { totals, turnUp } from "./cadSetup";
import { axisName, fronts, sideOf, tops } from "./cadText";
import { MaybeNumber } from "./CadBoxes";
import { Tip } from "./ui";
import { NumberBox } from "./Fields";
import { show, unit, type UnitSystem } from "./units";

const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
export function Facing({ setup, edit }: { setup: Setup; edit: (s: Setup) => void }) {
  const button = (a: Axis, now: string, pressed: boolean, press: () => void) => (
    <button key={a} type="button" className={pressed ? "on" : ""} aria-pressed={pressed} title={`${axisName(a)} in the CAD`} onClick={press}>
      {now}
    </button>
  );
  const side = (a: Axis) => cap(sideOf(a, setup.up, setup.front));
  return (
    <div className="card">
      <div className="card-head">
        <h3>Which way round</h3>
        <Tip label="About the directions">The intake is usually on the front. The names say where each side of the robot is now, so press the one that should be the front or the top.</Tip>
      </div>
      <div className="cad-turn">
        <span id="cad-front">The front is its</span>
        <div className="cad-sides" role="group" aria-labelledby="cad-front">
          {fronts(setup.up, setup.front).map((a) => button(a, side(a), a === setup.front, () => edit({ ...setup, front: a })))}
        </div>
      </div>
      <div className="cad-turn">
        <span id="cad-up">The top is its</span>
        <div className="cad-sides" role="group" aria-labelledby="cad-up">
          {tops(setup.up, setup.front).map((a) =>
            button(a, side(a), a === setup.up, () => edit(turnUp(setup, a))),
          )}
        </div>
      </div>
      <p className="note">The white arrow on the floor points where the robot drives forward.</p>
    </div>
  );
}

export function Weight({ a, setup, units, mass, edit, guesses, team, applyTeam, loadTeam, saveUnknown, busy }: {
  /** The loaded team catalog, or null. Undefined hides what goes with it. */
  team?: TeamStatus;
  applyTeam?: () => void;
  loadTeam?: () => void;
  /** Writes the parts without a mass as a list to fill in, and answers the file's name. */
  saveUnknown?: () => Promise<string | null>;
  busy?: boolean;
  a: Assembly;
  setup: Setup;
  units: UnitSystem;
  /** What the match will use, once worked out. */
  mass: number | null;
  edit: (s: Setup) => void;
  /** Goes to the guessed parts. */
  guesses: () => void;
}) {
  const t = totals(a, setup),
    m = unit("mass", units),
    l = unit("length", units);
  const [saved, setSaved] = useState("");
  const share = t.mass > 0 ? t.guess / t.mass : 0;
  const teamed = setup.parts.filter((p) => p.team !== undefined && !p.ignored).length;
  return (
    <div className="card">
      <div className="card-head">
        <h3>Weight and bumpers</h3>
        <Tip label="About the weight">The match uses the robot ready to play, with bumpers and battery on.</Tip>
      </div>
      <p className="cad-weight">
        <b className="m">{show(mass ?? t.mass, "mass", units)}</b>
        <span>
          {setup.weighed !== undefined ? "as you weighed it." : mass === null ? "adding up the parts." : "ready to play, adding up the parts."}{" "}
          {t.guesses > 0 && setup.weighed === undefined && (
            <>
              {show(t.guess, "mass", units)} of it is a guess for {t.guesses} {t.guesses === 1 ? "part" : "parts"}.{" "}
              <button type="button" className="quiet" onClick={guesses}>
                See them
              </button>
            </>
          )}
        </span>
      </p>
      {teamed > 0 && (
        <p className="note" data-testid="cad-teamed">
          {teamed} {teamed === 1 ? "part takes its" : "parts take their"} mass from your team catalog.
        </p>
      )}
      {t.guesses > 0 && setup.weighed === undefined && saveUnknown && (
        <div className={"cad-guess" + (share > 0.1 ? " much" : "")} data-testid="cad-guess">
          <p>
            {share > 0.1 ? <b>{Math.round(share * 100)}% of the weight is a guess. </b> : null}
            Three ways to fix it, fastest first: weigh the robot, name the heaviest guessed parts below, or tell Fieldlab what your team's own parts are.
          </p>
          <div className="action-row">
            {team ? (
              <button type="button" disabled={busy} onClick={applyTeam}>
                Use {team.name} again
              </button>
            ) : (
              <button type="button" disabled={busy} onClick={loadTeam}>
                Load a team catalog
              </button>
            )}
            <button type="button" className="quiet" disabled={busy} onClick={() => void saveUnknown().then((name) => name && setSaved(name))}>
              Save the guessed parts as a list to fill in
            </button>
          </div>
          {saved && (
            <p className="note" role="status">
              Saved {saved}, heaviest first. Fill in a mass or a material for each. {team ? `Then copy the rows into the file of ${team.name} and load that whole file again. Loading the new list alone would replace ${team.name}.` : "Then load it as your team catalog."}
            </p>
          )}
        </div>
      )}
      <div className="cad-line">
        <span>
          Weighed on a scale <Tip label="About weighing">Weigh it with bumpers and battery on. Every part is then scaled by the same amount so the total matches. Leave it empty if you have not.</Tip>
        </span>
        <MaybeNumber label="Weighed mass" value={setup.weighed === undefined ? undefined : setup.weighed * m.k} min={1 * m.k} max={200 * m.k} digits={1} suffix={m.label} placeholder="not yet" set={(v) => edit({ ...setup, weighed: v === undefined ? undefined : v / m.k })} />
      </div>
      <div className="cad-line">
        <span>
          Add bumpers this thick <Tip label="About bumpers">Added on every side of the frame. Set it to 0 if your CAD already has bumpers.</Tip>
        </span>
        <NumberBox label="Bumper thickness" value={setup.bumper * l.k} min={0} max={0.3 * l.k} step={0.1} suffix={l.label} onChange={(v) => edit({ ...setup, bumper: v / l.k })} />
      </div>
    </div>
  );
}
