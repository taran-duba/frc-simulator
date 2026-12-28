/** Sketch one mechanism, run it with pieces and wheels that deform, and send the result to a robot. */
import { lazy, Suspense, useEffect, useState } from "react";
import type { Bench } from "./bench";
import { CadImport } from "./BenchCad";
import { copy, EndCards, Toolbar, Transport } from "./BenchControls";
import { HonestLine, SketchPanel } from "./BenchParts";
import { SendPanel } from "./BenchSend";
import { session as shared, useStore, type Session, type Tab } from "./benchSession";
import { exists, removed } from "./benchSketch";
import { BenchStage } from "./BenchStage";
import { StartPanel } from "./BenchStart";
import { TestPanel } from "./BenchTest";
import { grid, zoomAt } from "./benchView";
import { blame, sentence } from "./benchWords";
import type { Command } from "./CadWorkspace";
import { ask } from "./confirm";
import type { Info } from "./types";
import { Icon } from "./ui";
import type { UnitSystem } from "./units";
import "./bench.css";

const Solid = lazy(() => import("./BenchSolid"));
const TABS: [Tab, string][] = [
  ["sketch", "Sketch"],
  ["test", "Test it"],
  ["robot", "Send to robot"],
];
export function Prototype({
  info,
  slot,
  locked,
  units,
  command,
  load,
  toCad,
  session = shared,
}: {
  info: Info;
  slot: number;
  locked: boolean;
  units: UnitSystem;
  command: Command;
  /** Runs an operation that returns a new `info` and restarts the match. Throws the message when refused. */
  load: (op: string, data: unknown) => Promise<unknown>;
  /** Opens the page that imports robot CAD. */
  toCad: () => void;
  /** Tests bring their own. */
  session?: Session;
}) {
  const s = useStore(session.state),
    b = s.doc?.now ?? null,
    [importing, setImporting] = useState(false),
    picking = !b || s.choosing;
  const game = info.project.season.id;
  useEffect(() => {
    void session.open(command, game);
    // Playback waits while the page is away; the sketch and results stay.
    return () => session.clock.set({ playing: false });
  }, [session, command, game]);
  const dirty = session.dirty,
    problem = s.problem && sentence(s.problem, units),
    stop = locked ? "A match is running." : s.problem ? "Fix the sketch first." : "";

  const leave = async (next: string) =>
    !dirty || (await ask(`"${b!.name}" has changes you have not saved. ${next} throws them away.`, { title: "Discard changes?", yes: "Discard changes", no: "Keep editing", danger: true }));
  async function open(bench: Bench | null, file?: string) {
    if (!(await leave("Opening another one"))) return;
    const saved = file ? s.saves.find((x) => x.name === file) : undefined;
    if (bench) session.begin(bench, { file, origin: saved?.origin, report: saved?.report, sweeps: saved?.sweeps });
    else session.beginBlank();
  }
  /** Brings a saved mechanism up to the next revision of its robot. Nothing is saved until the user saves. */
  async function follow(name: string) {
    if (!(await leave("Opening the new revision"))) return;
    const f = await session.follow(name);
    if (!f) return;
    session.begin(f.bench, { file: name, origin: f.origin, report: f.report, sweeps: f.sweeps, notesTitle: `Brought up to ${f.robot}`, notes: [...f.notes, "Save it to keep it for this revision. Until then the saved one is still the old revision's."] });
    // Not saved yet: the old one is still on file until the user saves this one over it.
    session.state.set({ kept: null });
  }
  async function save() {
    const name = b!.name.trim();
    if (!name) return session.state.set({ error: "Give the mechanism a name before you save it.", selected: null, tab: "sketch" });
    if (name !== s.file && s.saves.some((x) => x.name === name) && !(await ask(`There is already a saved mechanism called "${name}". Saving replaces it.`, { title: "Replace it?", yes: "Replace", danger: true }))) return;
    await session.save();
  }
  async function remove(name: string) {
    if (await ask(`Delete "${name}"? This cannot be undone.`, { title: "Delete saved mechanism?", yes: "Delete", danger: true })) await session.remove(name);
  }
  // Shortcuts work anywhere on the page except while typing.
  function keys(e: React.KeyboardEvent) {
    const typing = e.target instanceof HTMLElement && !!e.target.closest("input, textarea, [role=combobox], dialog");
    if (typing || !b || picking) return;
    const mod = e.ctrlKey || e.metaKey,
      k = e.key.toLowerCase();
    const does =
      mod && k === "s" ? () => void save()
      : s.run ? (k === "escape" ? () => session.clear() : null)
      : mod && k === "z" ? () => (e.shiftKey ? session.redo() : session.undo())
      : mod && k === "y" ? () => session.redo()
      : mod && k === "d" ? () => copy(session, grid(s.view?.scale ?? 600, units).step)
      : k === "escape" ? () => session.state.set(s.tool === "select" ? { selected: null } : { tool: "select" })
      : (k === "delete" || k === "backspace") && s.selected ? () => session.edit((x) => removed(x, s.selected!))
      : null;
    if (!does) return;
    e.preventDefault();
    does();
  }
  const zoom = (factor: number) => {
    const el = document.querySelector<HTMLElement>(".bench-stage");
    const size = { w: el?.clientWidth ?? 800, h: el?.clientHeight ?? 500 };
    if (s.view) session.state.set({ view: zoomAt(s.view, size, [size.w / 2, size.h / 2], factor) });
    else if (b) el?.dispatchEvent(new WheelEvent("wheel", { deltaY: -Math.log(factor) / 0.0015, clientX: el.getBoundingClientRect().left + size.w / 2, clientY: el.getBoundingClientRect().top + size.h / 2 }));
  };
  const named = s.problem && b ? blame(s.problem, b).filter((r) => exists(b, r))[0] : undefined;

  return (
    <>
      <section className="work bench-work" onKeyDown={keys}>
        <div className="status">
          <strong>{b ? b.name || "No name" : "Prototype"}</strong>
          {b && <span>{dirty || (s.file && s.kept === null) ? "unsaved changes" : s.file ? "saved" : "not saved"}</span>}
          <span className="grow" />
          {b && (
            <>
              <button className="with-icon" aria-pressed={s.choosing} onClick={() => session.state.set({ choosing: !s.choosing })}>
                <Icon name="file" />
                Open
              </button>
              <button className="with-icon" disabled={!dirty && !!s.file && s.kept !== null} onClick={() => void save()}>
                <Icon name="save" />
                Save
              </button>
            </>
          )}
        </div>
        {b && <Toolbar session={session} units={units} />}
        <div className="bench-view">
          {b && s.solid && s.run?.shape ? (
            <Suspense fallback={<div className="bench-stage"><p className="bench-wait">Loading the 3D view…</p></div>}>
              <Solid session={session} run={s.run} />
            </Suspense>
          ) : (
            <BenchStage session={session} units={units} />
          )}
          {!b && <Empty ready={!!s.presets} />}
          {b && (
            <div className="bench-corner" role="group" aria-label="View">
              {!(s.solid && s.run) && (
                <>
                  <button aria-label="Zoom in" title="Zoom in" onClick={() => zoom(1.3)}>
                    <Icon name="plus" size={14} />
                  </button>
                  <button aria-label="Zoom out" title="Zoom out" onClick={() => zoom(1 / 1.3)}>
                    <svg width={14} height={14} viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14" /></svg>
                  </button>
                  <button title="Show everything" onClick={() => session.state.set({ view: null })}>
                    Fit
                  </button>
                </>
              )}
              {s.run && (
                <button title={s.solid ? "Back to the side view" : "Look at this try in 3D"} onClick={() => session.state.set({ solid: !s.solid })}>
                  {s.solid ? "Side view" : "3D"}
                </button>
              )}
            </div>
          )}
        </div>
        {b && (
          <>
            {s.error && (
              <button className="alert" onClick={() => session.state.set({ error: "" })} title="Dismiss">
                {s.error}
              </button>
            )}
            {problem && !s.run && (
              <p className="review bench-problem" role="alert">
                <span>{problem}</span>
                {named && (
                  <button className="quiet" onClick={() => session.state.set({ selected: named, tab: "sketch" })}>
                    Show it
                  </button>
                )}
              </p>
            )}
            <Transport session={session} blocked={!!stop || !!s.job} reason={locked ? <Running pause={() => void command("pause")} /> : s.job ? "Testing. You can run one try when it is done." : ""} />
            {s.run && <EndCards run={s.run} units={units} />}
          </>
        )}
      </section>
      <aside onKeyDown={keys}>
        {!picking && (
          <nav className="subtabs bleed" aria-label="Prototype">
            {TABS.map(([id, label]) => (
              <button key={id} aria-current={s.tab === id ? "page" : undefined} onClick={() => session.state.set({ tab: id })}>
                {label}
              </button>
            ))}
          </nav>
        )}
        {picking ? (
          <StartPanel session={session} open={(x, file) => void open(x, file)} remove={(n) => void remove(n)} follow={(n) => void follow(n)} fromCad={() => setImporting(true)} />
        ) : s.tab === "sketch" ? (
          <SketchPanel session={session} units={units} />
        ) : s.tab === "test" ? (
          <TestPanel session={session} units={units} blocked={!!stop} reason={locked ? "A match is running. Pause it to test." : problem ? `The sketch cannot run yet. ${problem}` : ""} />
        ) : (
          <SendPanel session={session} info={info} slot={slot} units={units} locked={locked} command={command} load={load} toTest={() => session.state.set({ tab: "test" })} />
        )}
        <HonestLine />
        {s.presets && (
          <CadImport
            open={importing}
            close={() => setImporting(false)}
            pieces={s.presets.pieces}
            // A sketch for another game's piece is not what the open game needs first.
            piece={b && s.presets.game?.length && !s.presets.game.some((g) => g.piece.name === b.piece.name) ? undefined : b?.piece}
            command={command}
            units={units}
            toCad={toCad}
            made={async ({ bench, notes, origin }) => {
              if (await leave("Opening the one from CAD")) session.begin(bench, { notes, origin });
            }}
          />
        )}
      </aside>
    </>
  );
}
const Running = ({ pause }: { pause: () => void }) => (
  <>
    A match is running.{" "}
    <button className="quiet" onClick={pause}>
      Pause it
    </button>
  </>
);
/** Before anything is open. */
const Empty = ({ ready }: { ready: boolean }) => (
  <div className="bench-empty">
    <p hidden={!ready}>Your mechanism shows here from the side. Pick an example on the right to begin.</p>
  </div>
);
