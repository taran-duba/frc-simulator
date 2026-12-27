/** Around the drawing: the tools above it, playback below it, and how each piece ended. */
import { useEffect, type ReactNode } from "react";
import type { Trial } from "./bench";
import { STEP } from "./benchFrame";
import { useStore, type Run, type Session, type Tool } from "./benchSession";
import { duplicated, removed } from "./benchSketch";
import { grid } from "./benchView";
import { outcomeName, outcomeWhy } from "./benchWords";
import { num, show, type UnitSystem } from "./parameters";
import { Icon, Switch, Tip } from "./ui";

// Drawn like the icons in ui.tsx: 24 units, one stroke weight.
const TOOLS: { id: Tool; label: string; icon: string; tip: string }[] = [
  { id: "select", label: "Select", icon: "M6 3l12 9-6 1.5L9 19z", tip: "Move and change parts" },
  { id: "roller", label: "Roller", icon: "M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM12 12h.01", tip: "Add a roller or a row of wheels" },
  { id: "belt", label: "Belt", icon: "M6 7h12a5 5 0 0 1 0 10H6A5 5 0 0 1 6 7zM6 12h.01M18 12h.01", tip: "Add a belt around two pulleys" },
  { id: "wall", label: "Plate", icon: "M4 19V11L11 5h9", tip: "Add a wall, ramp, hood or bumper" },
  { id: "pivot", label: "Pivot", icon: "M6 18a2 2 0 1 0 0-.01M7.5 16.5L19 5M19 5l-5 .5M19 5l-.5 5", tip: "Add a hinge that parts can swing on" },
  { id: "feed", label: "Piece start", icon: "M8 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM13 12h8M17 8l4 4-4 4", tip: "Set where pieces start and how they move" },
  { id: "goal", label: "Goal line", icon: "M12 3v3M12 9v3M12 15v3M12 21h.01", tip: "Set the line a piece has to cross" },
];

export function Toolbar({ session, units }: { session: Session; units: UnitSystem }) {
  const s = useStore(session.state),
    doc = s.doc!,
    part = s.selected && s.selected.kind !== "feed" && s.selected.kind !== "goal" ? s.selected : null;
  const step = grid(s.view?.scale ?? 600, units).step;
  return (
    <div className="bench-tools" role="toolbar" aria-label="Sketch tools">
      <div className="tools" role="group" aria-label="Add and select">
        {TOOLS.map((t) => (
          <button key={t.id} title={t.tip} disabled={!!s.run} aria-pressed={!s.run && s.tool === t.id} className={!s.run && s.tool === t.id ? "on" : ""} onClick={(e) => {
              session.state.set({ tool: t.id });
              // Chosen with the keyboard: go to the drawing, where Enter places it.
              if (e.detail === 0 && t.id !== "select") document.querySelector<HTMLElement>(".bench-stage")?.focus();
            }}>
            <svg width={16} height={16} viewBox="0 0 24 24" aria-hidden="true">
              <path d={t.icon} />
            </svg>
            {t.label}
          </button>
        ))}
      </div>
      <div className="edits" role="group" aria-label="Change">
        <button disabled={!!s.run || !doc.past.length} title="Undo (Ctrl or Command + Z)" onClick={() => session.undo()}>
          Undo
        </button>
        <button disabled={!!s.run || !doc.future.length} title="Redo (Shift + Ctrl or Command + Z)" onClick={() => session.redo()}>
          Redo
        </button>
        <button
          disabled={!!s.run || !part}
          title="Duplicate the selected part (Ctrl or Command + D)"
          onClick={() => copy(session, step)}
        >
          Duplicate
        </button>
        <button disabled={!!s.run || !part} title="Delete the selected part (Delete)" onClick={() => part && session.edit((b) => removed(b, part))}>
          Delete
        </button>
        <Switch compact name="Snap to grid and parts" label="Snap" on={s.snapping} disabled={!!s.run} set={(snapping) => session.state.set({ snapping })} title="Line up with the grid and with other parts. Hold Alt to turn it off for one drag." />
      </div>
    </div>
  );
}
/** Copies the selected part beside itself and selects the copy. */
export function copy(session: Session, step: number) {
  const { selected } = session.state.get(),
    made = selected && session.now && duplicated(session.now, selected, step);
  if (made) session.edit(made[0], null, made[1]);
}

const RATES: [number, string][] = [[1, "1x"], [0.25, "1/4x"], [0.1, "1/10x"]];
/** Run, stop, and playback of the frames received so far. */
export function Transport({ session, blocked, reason }: { session: Session; blocked: boolean; reason?: ReactNode }) {
  const s = useStore(session.state),
    run = s.run,
    solving = run?.state === "starting" || run?.state === "live";
  const c = useStore(session.clock);
  useEffect(() => {
    if (!c.playing || !run) return;
    let last = performance.now(),
      id = requestAnimationFrame(function step(now) {
        // A tab that was hidden comes back where it was, not far ahead.
        session.tick(Math.min(0.1, (now - last) / 1000));
        last = now;
        id = requestAnimationFrame(step);
      });
    return () => cancelAnimationFrame(id);
  }, [c.playing, !!run, session]);
  const last = Math.max(0, (run?.frames.length ?? 1) - 1),
    over = !!run && !solving && c.at >= last;
  return (
    <div className="bench-transport">
      {solving ? (
        <button className="with-icon" onClick={() => void session.stop()}>
          <Icon name="close" />
          Stop
        </button>
      ) : (
        <button className="primary with-icon" disabled={blocked} title={blocked && typeof reason === "string" ? reason : undefined} onClick={() => void session.run()}>
          <Icon name="play" />
          {run ? "Run again" : "Run"}
        </button>
      )}
      <label className="try">
        Try
        <input className="m" type="number" min={1} max={999999} value={s.seed} disabled={solving} onChange={(e) => e.target.valueAsNumber >= 1 && session.state.set({ seed: Math.min(999999, Math.round(e.target.valueAsNumber)) })} />
      </label>
      <Tip label="About tries">Each try number starts the pieces a little differently. The same number always gives the same run.</Tip>
      {run && (
        <>
          <button className="icon-button" aria-label={c.playing ? "Pause" : over ? "Play again" : "Play"} title={c.playing ? "Pause" : over ? "Play again" : "Play"} onClick={() => (c.playing ? session.clock.set({ playing: false }) : session.play())}>
            <Icon name={c.playing ? "pause" : over ? "reset" : "play"} />
          </button>
          <input
            type="range"
            aria-label="Time"
            aria-valuetext={`${(c.at * STEP).toFixed(2)} seconds`}
            min={0}
            max={Math.max(1, last)}
            step={1}
            value={Math.round(c.at)}
            onChange={(e) => session.seek(e.target.valueAsNumber)}
            style={{ "--at": (last ? (c.at / last) * 100 : 0) + "%" } as React.CSSProperties}
          />
          <output className="m time">
            {(c.at * STEP).toFixed(2)} / {(last * STEP).toFixed(2)} s
          </output>
          <div className="segmented" role="group" aria-label="Playback speed">
            {RATES.map(([rate, label]) => (
              <button key={rate} aria-pressed={c.rate === rate} className={c.rate === rate ? "on" : ""} onClick={() => session.clock.set({ rate })}>
                {label}
              </button>
            ))}
          </div>
          <button className="quiet" onClick={() => session.clear()}>
            Back to sketch
          </button>
        </>
      )}
      {!run && reason && <span className="bench-reason">{reason}</span>}
    </div>
  );
}

/** One card per piece, once the solver is done. */
export function EndCards({ run, units }: { run: Run; units: UnitSystem }) {
  if (run.state === "stopped") return <p className="bench-ended">You stopped this try after {num((run.frames.length - 1) * STEP)} s, so no piece has a result.</p>;
  if (!run.trial) return <p className="bench-ended">How each piece ended shows here when the try is done.</p>;
  return <Ends trial={run.trial} units={units} />;
}
export function Ends({ trial, units }: { trial: Trial; units: UnitSystem }) {
  return (
    <ul className="bench-ends" aria-label={`How try ${trial.seed} ended`}>
      {trial.pieces.map((p, k) => (
        <li key={k} data-outcome={p.outcome}>
          <span>
            <b>{outcomeName[p.outcome]}</b>
            <small>Piece {k + 1}</small>
          </span>
          {p.outcome === "Fed" ? (
            <p className="m">{[p.seconds !== undefined && `${num(p.seconds)} s`, p.exit && `${show(Math.hypot(...p.exit), "speed", units)} out`, `${Math.round(p.squash * 100)}% squash`].filter(Boolean).join(" · ")}</p>
          ) : (
            <p>{outcomeWhy[p.outcome]}</p>
          )}
        </li>
      ))}
    </ul>
  );
}
