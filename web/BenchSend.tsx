/** Puts what the test showed on a robot: pick the robot and stage, then what to change. */
import { useEffect, useState } from "react";
import type { Finding, Stage } from "./bench";
import { useStore, sameDesign, type Session } from "./benchSession";
import { inUnits } from "./engineText";
import { FEWEST, findingName, sentence, setting, settingText, stageDoes, stageName } from "./benchWords";
import type { Command } from "./CadWorkspace";
import { Select } from "./Select";
import type { UnitSystem } from "./parameters";
import type { Info, Robot } from "./types";

type Load = (op: string, data: unknown) => Promise<unknown>;
export function SendPanel({ session, info, slot, units, locked, command, load, toTest }: { session: Session; info: Info; slot: number; units: UnitSystem; locked: boolean; command: Command; load: Load; toTest: () => void }) {
  const s = useStore(session.state),
    robots = info.project.season.robots,
    { stage } = s,
    on = s.robot !== null && robots[s.robot] ? s.robot : slot,
    [found, setFound] = useState<Finding[] | null>(null),
    [error, setError] = useState(""),
    [skip, setSkip] = useState<string[]>([]),
    [busy, setBusy] = useState(false);
  const last = s.tests.at(-1),
    robot = robots[on] ?? robots[0],
    ready = !!last && sameDesign(last.bench, s.doc!.now) && last.report.trials >= FEWEST;
  useEffect(() => {
    if (!ready) return;
    let current = true;
    setFound(null);
    setError("");
    setSkip([]);
    command<Finding[]>("bench_findings", { bench: last.bench, report: last.report, slot: on, stage })
      .then((f) => current && setFound(f))
      .catch((e) => current && setError(sentence(e, units)));
    return () => {
      current = false;
    };
    // `info.epoch` moves when the robot changes, which changes what the findings compare with.
  }, [ready, last, on, stage, info.epoch, command]);
  const apply = async () => {
    setBusy(true);
    setError("");
    try {
      await load("bench_apply", { bench: last!.bench, report: last!.report, slot: on, stage, skip });
      session.state.set({ sent: { test: last!, robot: on, stage, text: `${robot.id} now uses these numbers. The match was reset.` } });
    } catch (e) {
      setError(sentence(e, units));
    }
    setBusy(false);
  };
  const sent = s.sent && s.sent.test === last && s.sent.robot === on && s.sent.stage === stage ? s.sent.text : "";
  if (!ready)
    return (
      <div className="bench-sheet stacked">
        <p className="lead">Uses a test to set the numbers of a robot in your game, so it plays the way the bench says it should.</p>
        <p className="empty">{!last ? "Test the sketch first." : last.report.trials < FEWEST ? `Run at least ${FEWEST} tries first.` : "You changed the sketch after its last test. Test it again first."}</p>
        <button onClick={toTest}>Go to Test it</button>
      </div>
    );
  return (
    <div className="bench-sheet stacked">
      <div className="spec">
        <span className="k">Robot</span>
        <div className="v">
          <Select aria-label="Robot" value={on} onValueChange={(v) => session.state.set({ robot: Number(v) })}>
            {robots.map((r, i) => (
              <option key={r.id} value={i}>
                {r.id}
              </option>
            ))}
          </Select>
        </div>
      </div>
      <div className="spec">
        <span className="k">This sketch is its</span>
        <div className="v">
          <div className="segmented" role="group" aria-label="Stage">
            {(Object.keys(stageName) as Stage[]).map((x) => (
              <button key={x} aria-pressed={stage === x} className={stage === x ? "on" : ""} onClick={() => session.state.set({ stage: x })}>
                {stageName[x]}
              </button>
            ))}
          </div>
          <p className="explain">{stageDoes[stage]}</p>
        </div>
      </div>
      {error && (
        <p className="alert static" role="alert">
          {error}
        </p>
      )}
      {!found && !error && <p className="note">Reading the test…</p>}
      {found && <Findings found={found} robot={robot} units={units} skip={skip} set={setSkip} />}
      {sent && (
        <p className="alert success static" role="status">
          {sent}
        </p>
      )}
      {locked && <p className="review">A match is running. Pause it before you change a robot.</p>}
      {found && (
        <div className="action-row">
          <button className="primary" disabled={locked || busy || skip.length === found.length} onClick={() => void apply()}>
            Put on {robot.id}
          </button>
          <span className="note">This restarts the match.</span>
        </div>
      )}
    </div>
  );
}
export function Findings({ found, robot, units, skip, set }: { found: Finding[]; robot: Robot; units: UnitSystem; skip: string[]; set: (skip: string[]) => void }) {
  return (
    <ul className="bench-findings">
      {found.map((f) => {
        const on = !skip.includes(f.field),
          was = settingText(f.field, setting(robot, f.field), units),
          now = settingText(f.field, f.value, units);
        return (
          <li key={f.field}>
            <label>
              <input type="checkbox" checked={on} onChange={() => set(on ? [...skip, f.field] : skip.filter((x) => x !== f.field))} />
              <span>
                <b>{findingName(f)}</b>
                <span className="m">{was === now ? now : `${was} → ${now}`}</span> <span className={"cad-from" + (f.basis === "Assumed" ? " guess" : "")}>{f.basis === "Assumed" ? "Guess" : "From your test"}</span>
                <small>{inUnits(f.from, units)}</small>
              </span>
            </label>
          </li>
        );
      })}
    </ul>
  );
}
