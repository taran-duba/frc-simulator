/** Import a robot from CAD, say what moves, and put it on a robot. */
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode, type RefObject } from "react";
import type { MotorOption } from "./bench";
import type { CadEntry, CadOpen, CadSaved, CatalogPart, Derived, ExporterInfo, JointRole, OnshapeStatus, RobotSource, Setup, TeamApplied, TeamStatus } from "./cad";
import { CutList } from "./CadCut";
import { Earlier, Revision } from "./CadRevision";
import { ask } from "./confirm";
import { changesOf, Done, Findings, type Applied } from "./CadApply";
import { Facing, Weight } from "./CadCheck";
import { GetRobot, Problem } from "./CadGet";
import { dropped, importing, lastOpen } from "./cadImport";
import { bring, session as bench } from "./benchSession";
import { Joints } from "./CadJoints";
import { Parts } from "./CadParts";
import { addJoint, carried, groupOf, jointOf, override, toFrame, toggled, toJoint } from "./cadSetup";
import { inUnits } from "./engineText";
import { afterCad, fitting, remember } from "./robots";
import { findingRows, roleOf, roles, sources, trouble, type Trouble } from "./cadText";
import { CadView, type Layers, type Side } from "./CadView";
import { Select } from "./Select";
import type { Info } from "./types";
import { Icon } from "./ui";
import { show, type UnitSystem } from "./units";
import "./cad.css";

export type Command = <T>(op: string, data?: unknown) => Promise<T>;
type Step = "get" | "check" | "put" | "cut";
const steps: { id: Step; label: string; says: string }[] = [
  { id: "get", label: "1. Get it", says: "Import or open" },
  { id: "check", label: "2. Check it", says: "Front, joints, mass" },
  { id: "put", label: "3. Put it on", says: "Review, apply" },
  { id: "cut", label: "4. Cut list", says: "What was tested" },
];
/** What the team catalog did to the open robot, in one or two sentences. */
export function appliedText(a: TeamApplied, units: UnitSystem): string {
  const parts = `${a.parts} ${a.parts === 1 ? "part follows" : "parts follow"} your team catalog`;
  const less = a.guessed_before - a.guessed_after;
  // Said both ways: a catalog with fewer rows than the one before takes figures away.
  const guess = less > 0.005 ? ` ${show(less, "mass", units)} less is a guess now.` : less < -0.005 ? ` ${show(-less, "mass", units)} more is a guess now than before, because this catalog has no row for parts the one before had.` : "";
  const kept = a.kept ? ` ${a.kept} kept the value you set by hand.` : "";
  const unclear = a.unclear.length ? ` Left alone because two rows claim them: ${a.unclear.slice(0, 4).map((u) => `${u.part} (${u.rows.join(" and ")})`).join(", ")}.` : "";
  const hollow = a.hollow.length ? ` No mass from a material for parts without a solid: ${a.hollow.slice(0, 4).join(", ")}.` : "";
  const back = a.put_back?.length ? ` Kept in the robot because you put ${a.put_back.length === 1 ? "it" : "them"} back, though a row leaves ${a.put_back.length === 1 ? "it" : "them"} out: ${a.put_back.slice(0, 4).join(", ")}.` : "";
  const set = a.joints_set?.length ? ` ${a.joints_set.length === 1 ? "1 joint" : `${a.joints_set.length} joints`} had no motor and got the one your catalog names: ${a.joints_set.slice(0, 4).join(", ")}.` : "";
  const differ = a.joints_differ?.length ? ` Not changed, check in step 2: ${a.joints_differ.slice(0, 3).join("; ")}.` : "";
  return a.parts ? `${parts}.${guess}${kept}${unclear}${hollow}${back}${set}${differ}` : `No part of this robot is in your team catalog.${unclear}`;
}
/** Every note of the exporter starts with this (src/cad/import.rs FROM_EXPORTER). */
const FROM_EXPORTER = "The exporter says: ";
/**
 * What came with the import. What the exporter was unsure of is shown open: a guessed direction
 * of travel or a joint it gave up on looks like ordinary data everywhere else on the page.
 */
export function ImportNotes({ notes, show }: { notes: string[]; show: (note: string) => ReactNode }) {
  const said = notes.filter((n) => n.startsWith(FROM_EXPORTER)),
    rest = notes.filter((n) => !n.startsWith(FROM_EXPORTER));
  return (
    <>
      {said.length > 0 && (
        <div className="card" data-testid="cad-exporter-notes">
          <div className="card-head">
            <h3>
              What the exporter was unsure of <span className="count">({said.length})</span>
            </h3>
          </div>
          <ul className="cad-said">
            {said.map((n) => (
              <li key={n}>{show(n.slice(FROM_EXPORTER.length))}</li>
            ))}
          </ul>
        </div>
      )}
      {rest.length > 0 && (
        <details className="cad-notes">
          <summary>
            What the import left out <span className="count">({rest.length})</span>
          </summary>
          <ul>
            {rest.map((n) => (
              <li key={n}>{show(n)}</li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}
/** What a dropped file is imported as. The choice "this is a new revision of X" goes with it, as with the button. */
export const droppedSource = (f: { source: "step" | "solidworks"; path: string }, revises: string): RobotSource => ({ source: f.source, paths: [f.path], ...(revises ? { revises } : {}) });
const none: ReadonlySet<number> = new Set();
const saveAfter = 500;

/** What is selected in the model, and what can be done with it. It keeps its height, so the model never jumps. */
export function Selection({ open, setup, selected, joint, units, edit, clear, focus }: {
  open: CadOpen;
  setup: Setup;
  selected: ReadonlySet<number>;
  joint: number | null;
  units: UnitSystem;
  edit: (s: Setup) => void;
  clear: () => void;
  focus: (joint: number | null) => void;
}) {
  const ids = [...selected],
    parts = open.assembly.parts;
  if (!ids.length) return <div className="cad-bar">{joint !== null && setup.joints[joint] ? `Showing ${setup.joints[joint].name}. Click more parts to add them to it.` : "Click a part to select it. Shift-click for more than one."}</div>;
  const said = new Map(setup.parts.map((p) => [p.part, p]));
  const mass = ids.reduce((n, i) => n + (said.get(i)?.ignored ? 0 : (said.get(i)?.mass ?? parts[i].mass)), 0);
  const active = joint === null ? undefined : setup.joints[joint];
  const owner = jointOf(setup, ids[0]);
  const inActive = active ? ids.filter((i) => groupOf(setup, i) === active.group).length : 0;
  const moving = ids.some((i) => groupOf(setup, i) >= 0);
  return (
    <div className="cad-bar">
      <span className="cad-picked">
        <b>{ids.length === 1 ? parts[ids[0]].name : `${ids.length} parts`}</b> {show(mass, "mass", units)}
        {ids.length === 1 && owner >= 0 && owner !== joint && (
          <>
            , moves with{" "}
            <button type="button" className="quiet" onClick={() => focus(owner)}>
              {setup.joints[owner].name}
            </button>
          </>
        )}
      </span>
      <span className="grow" />
      {active && inActive < ids.length && (
        <button type="button" onClick={() => edit(toJoint(setup, joint!, ids))}>
          Add to {active.name}
        </button>
      )}
      {!active && (
        <Select
          release
          aria-label="Make the selected parts move"
          value="make"
          onValueChange={(v) => {
            const role = v as JointRole;
            edit(addJoint(open.assembly, setup, ids, role, ids.length === 1 ? parts[ids[0]].name.slice(0, 60) : roleOf(role).label));
          }}
        >
          <option value="make" disabled>
            Make it move
          </option>
          {roles.map((r) => (
            <option key={r.id} value={r.id}>
              {r.label}
            </option>
          ))}
        </Select>
      )}
      {moving && (
        <button type="button" onClick={() => edit(toFrame(setup, ids))}>
          Fix to the frame
        </button>
      )}
      <button
        type="button"
        onClick={() => {
          edit(override(setup, ids, { ignored: !ids.every((i) => said.get(i)?.ignored) }));
          clear();
        }}
      >
        {ids.every((i) => said.get(i)?.ignored) ? "Bring back" : "Leave out"}
      </button>
      <button type="button" className="icon-button" aria-label="Clear the selection" title="Clear the selection" onClick={clear}>
        <Icon name="close" />
      </button>
    </div>
  );
}

export function CadWorkspace({ info, slot, locked, units, tabs, command, load, leave, drive, tune, drop, toPrototype }: {
  /** Opens the Prototype page, where mechanisms are tested. */
  toPrototype?: () => void;
  info: Info;
  slot: number;
  locked: boolean;
  units: UnitSystem;
  /** The Build sub-tabs, to draw at the top of the inspector. */
  tabs: ReactNode;
  command: Command;
  /** Runs an operation that returns a new `info` and restarts the match. Throws the message when refused. */
  load: (op: string, data: unknown) => Promise<unknown>;
  /** Asks before unapplied robot edits are lost; false means stay. */
  leave: () => Promise<boolean>;
  /** Starts practice with this robot, on the field in 3D. */
  drive: (slot: number) => void;
  /** Opens the Robot tab for this robot. */
  tune: (slot: number) => void;
  /** Set while this page is open, to receive files dropped on the window. */
  drop: RefObject<((paths: string[]) => void) | null>;
}) {
  const season = info.project.season;
  const [step, go] = useState<Step>("get");
  const [entries, setEntries] = useState<CadEntry[] | null>(null);
  const [keys, setKeys] = useState<OnshapeStatus | null>(null);
  const [open, setOpen] = useState<CadOpen | null>(null);
  const [opening, setOpening] = useState(false);
  const [setup, setSetup] = useState<Setup | null>(null);
  const [derived, setDerived] = useState<Derived | null>(null);
  const [refused, refuse] = useState<Trouble | null>(null);
  const [problem, setProblem] = useState<Trouble | null>(null);
  const [saving, setSaving] = useState(false);
  const [motors, setMotors] = useState<MotorOption[]>([]);
  const [materials, setMaterials] = useState<{ label: string; density: number }[]>([]);
  const [selected, setSelected] = useState<ReadonlySet<number>>(none);
  const [joint, setJoint] = useState<number | null>(null);
  const [guesses, showGuesses] = useState(0);
  const [side, setSide] = useState<Side>("corner");
  const [fit, refit] = useState(0);
  const [layers, setLayers] = useState<Layers>({ simple: false, footprint: true, joints: false, leftOut: false });
  const [target, setTarget] = useState(slot);
  const [skip, setSkip] = useState<ReadonlySet<string>>(new Set());
  const [applied, setApplied] = useState<Applied | null>(null);
  const [applying, setApplying] = useState(false);
  const [zip, setZip] = useState<string | null>(null);
  const [exporter, setExporter] = useState<ExporterInfo | null>(null);
  const [team, setTeam] = useState<TeamStatus | undefined>(undefined);
  const [teamSaid, sayTeam] = useState("");
  const [working, setWorking] = useState(false);
  /** True while an operation that replaces the saved setup runs. A ref, so an edit in the same tick sees it. */
  const reworking = useRef(false);
  // Which robot the next import is a later revision of. Kept here so a dropped file gets it too.
  const [revises, setRevises] = useState("");
  const revisesNow = useRef("");
  revisesNow.current = revises;
  const [version, bump] = useState(0);
  const run = useSyncExternalStore(importing.subscribe, importing.get, importing.get);
  const live = useRef(true);
  const partsCard = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLElement>(null);
  // Each step opens at its top. The button that led here is gone, so the keyboard goes on from the step's tab.
  const shown = useRef(step);
  useEffect(() => {
    if (shown.current === step) return;
    shown.current = step;
    void panel.current?.scrollTo?.({ top: 0 });
    if (document.activeElement === document.body || !document.activeElement) document.getElementById("cad-tab-" + step)?.focus({ preventScroll: true });
  }, [step]);

  // --- Saving. Edits are written half a second after the last one; `flush` writes them now.
  const pending = useRef<{ id: string; setup: Setup } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const turn = useRef(0);
  const flush = useCallback(async () => {
    clearTimeout(timer.current);
    const job = pending.current;
    if (!job) return;
    pending.current = null;
    const mine = ++turn.current;
    try {
      const saved = await command<CadSaved>("cad_setup", job);
      // A newer edit has its own answer coming.
      if (!live.current || mine !== turn.current || pending.current) return;
      setDerived(saved.derived);
      refuse(saved.error ? trouble(saved.error) : null);
      bump((n) => n + 1);
    } catch (e) {
      if (live.current && mine === turn.current) refuse(trouble(e));
    } finally {
      if (live.current && mine === turn.current && !pending.current) setSaving(false);
    }
  }, [command]);
  const edit = useCallback(
    (next: Setup) => {
      // While the setup is being carried over or a catalog applied, the one on the page is about
      // to be replaced. An edit built on it would be written over the result.
      if (!open || reworking.current) return;
      setSetup(next);
      setSaving(true);
      setApplied(null);
      pending.current = { id: open.assembly.id, setup: next };
      // The first save answers the question whether this is a revision: no.
      if (open.earlier?.length) setOpen({ ...open, earlier: [] });
      clearTimeout(timer.current);
      timer.current = setTimeout(() => void flush(), saveAfter);
      // Joints and parts can have changed places; drop a focus that no longer exists.
      setJoint((j) => (j !== null && j < next.joints.length ? j : null));
    },
    [open, flush],
  );
  const refresh = useCallback(async () => {
    try {
      const list = await command<CadEntry[]>("cad_list");
      if (live.current) setEntries(list);
      return list;
    } catch (e) {
      if (live.current) {
        setEntries([]);
        setProblem(trouble(e));
      }
      return [];
    }
  }, [command]);
  /** Puts a freshly read robot on the page. */
  const show1 = useCallback((v: CadOpen) => {
    // Nothing older may be saved over what was just read.
    clearTimeout(timer.current);
    pending.current = null;
    turn.current++;
    setOpen(v);
    setSetup(v.setup);
    setDerived(v.derived);
    refuse(v.error ? trouble(v.error) : null);
    setSaving(false);
    setSelected(none);
    setJoint(null);
    setSkip(new Set());
    setApplied(null);
    sayTeam(v.applied ? appliedText(v.applied, units) : "");
    bump((n) => n + 1);
  }, [units]);
  const openRobot = useCallback(
    async (id: string, then: Step) => {
      await flush();
      setOpening(true);
      setProblem(null);
      try {
        const v = await command<CadOpen>("cad_open", { id });
        if (!live.current) return;
        show1(v);
        lastOpen.set(id);
        go(then);
      } catch (e) {
        if (live.current) {
          setProblem(trouble(e));
          lastOpen.set(null);
        }
      } finally {
        if (live.current) setOpening(false);
      }
    },
    [command, flush, show1],
  );
  /** An operation that changes the saved setup of the open robot and returns it whole. */
  const rework = useCallback(
    async (op: string, data: Record<string, unknown> = {}) => {
      if (!open || reworking.current) return;
      reworking.current = true;
      setWorking(true);
      setProblem(null);
      try {
        await flush();
        const v = await command<CadOpen>(op, { id: open.assembly.id, ...data });
        if (live.current) show1(v);
      } catch (e) {
        if (live.current) setProblem(trouble(e));
      } finally {
        reworking.current = false;
        if (live.current) setWorking(false);
      }
    },
    [open, command, flush, show1],
  );
  /** Runs a file operation and answers the name it wrote; a closed file dialog is not a problem. */
  const file = useCallback(
    async (op: string, data?: unknown): Promise<string | null> => {
      try {
        const v = await command<string | { saved: string }>(op, data);
        return typeof v === "string" ? v : v.saved;
      } catch (e) {
        if (!/Cancelled/.test(String(e)) && live.current) setProblem(trouble(e));
        return null;
      }
    },
    [command],
  );
  const loadTeam = useCallback(async () => {
    try {
      const t = await command<TeamStatus>("cad_team_load", {});
      if (!live.current) return;
      setTeam(t);
      setProblem(null);
      // The open robot follows the new file at once.
      if (open) await rework("cad_team_apply");
    } catch (e) {
      if (!/Cancelled/.test(String(e)) && live.current) setProblem(trouble(e));
    }
  }, [command, open, rework]);
  useEffect(() => {
    live.current = true;
    void command<ExporterInfo>("cad_exporter").then((x) => live.current && setExporter(x), () => {});
    void command<TeamStatus>("cad_team").then((t) => live.current && setTeam(t), (e) => live.current && (setTeam(null), setProblem(trouble(e))));
    void command<OnshapeStatus>("onshape_status").then((k) => live.current && setKeys(k), () => {});
    void command<{ label: string; density: number }[]>("cad_materials").then((m) => live.current && setMaterials(m), () => {});
    // Without the motor list a joint keeps the motor it has; nothing else depends on it.
    void command<{ motors: MotorOption[] }>("bench_presets").then((p) => live.current && setMotors(p.motors), () => {});
    void refresh().then((list) => {
      if (!live.current || importing.get().busy || importing.get().done) return;
      const wanted = lastOpen.get() ?? season.robots[slot]?.cad?.id;
      if (!wanted) return;
      if (list.some((e) => e.id === wanted)) void openRobot(wanted, "check");
      else if (season.robots.some((r) => r.cad?.id === wanted)) setProblem({ code: "", text: `The CAD for ${season.robots.find((r) => r.cad?.id === wanted)!.cad!.name} is not on this computer.`, next: "Import the same file again to change it. The robot still works in matches with its simple shape." });
    });
    return () => {
      live.current = false;
      void flush();
    };
  }, []);
  // An import that finished, here or while another page was open.
  useEffect(() => {
    if (!run.done) return;
    const id = run.done;
    importing.clear();
    setZip(null);
    void refresh().then(() => openRobot(id, "check"));
  }, [run.done]);
  useEffect(() => {
    drop.current = (paths) => {
      const f = dropped(paths);
      go("get");
      if (importing.get().busy) return setProblem({ code: "", text: "One robot is being imported already. Wait for it, or cancel it." });
      if (typeof f === "string") return setProblem({ code: "", text: f });
      setProblem(null);
      importing.clear();
      const { source, path } = f;
      if (source === "pack") setZip(path);
      else {
        void importing.start(droppedSource({ source, path }, revisesNow.current));
        setRevises("");
      }
    };
    return () => {
      drop.current = null;
    };
  }, [drop]);

  const find = useCallback((query: string) => command<CatalogPart[]>("cad_parts", { query, limit: 12 }), [command]);
  const lit = useMemo(() => (selected.size ? selected : joint !== null && setup ? new Set(carried(setup, joint)) : none), [selected, joint, setup]);
  const focus = (j: number | null) => {
    setSelected(none);
    setJoint(j);
  };
  const pick = (part: number | null, add: boolean) => {
    if (part === null) return add ? undefined : setSelected(none);
    setSelected((old) => {
      const next = new Set(add ? old : []);
      if (old.has(part) && (add || old.size === 1)) next.delete(part);
      else next.add(part);
      return next;
    });
  };
  /** From the parts list: one row, or with Shift one more row, which also works for adding to the open joint. */
  const choose = (parts: number[], add = false) => {
    if (!add) {
      setJoint(null);
      return setSelected(new Set(parts));
    }
    setSelected((old) => toggled(old, parts));
  };
  const names = useMemo(() => (open ? [...new Set(open.assembly.parts.map((p) => p.name)), ...(setup?.joints.map((j) => j.name) ?? [])] : []), [open, setup]);
  const name = open?.assembly.source.name ?? "";
  const mass = derived?.findings.find((f) => f.field === "/profile/mass")?.value as number | undefined;
  const robot = season.robots[target] ? target : 0;

  async function remove(e: CadEntry) {
    const used = season.robots.filter((r) => r.cad?.id === e.id).map((r) => r.id);
    const yes = await ask(
      `Delete ${e.name} and its joints from this computer?` + (used.length ? ` ${used.join(" and ")} will still work, but drawn as simple shapes.` : ""),
      { title: "Remove this robot?", yes: "Remove", danger: true },
    );
    if (!yes) return;
    try {
      if (open?.assembly.id === e.id) {
        clearTimeout(timer.current);
        pending.current = null;
        setOpen(null);
        setSetup(null);
        setDerived(null);
        refuse(null);
      }
      await command("cad_remove", { id: e.id });
      if (lastOpen.get() === e.id) lastOpen.set(null);
    } catch (x) {
      setProblem(trouble(x));
    }
    await refresh();
  }
  async function again() {
    if (!open || !(await ask("This throws away your changes to the directions, joints and masses and works them out again from the CAD.", { title: "Start over?", yes: "Start over", danger: true }))) return;
    try {
      edit(await command<Setup>("cad_suggest", { id: open.assembly.id }));
      focus(null);
    } catch (e) {
      setProblem(trouble(e));
    }
  }
  async function apply() {
    if (!open || !derived || !(await leave())) return;
    setApplying(true);
    setProblem(null);
    try {
      await flush();
      const before = findingRows(derived.findings, season.robots[robot], units, setup?.weighed !== undefined);
      const { moved } = (await load("cad_apply", { id: open.assembly.id, slot: robot, skip: [...skip] })) as { moved?: string | null };
      const known = fitting(season.id, season.robots[robot].id),
        drive = skip.has("/profile/drive") ? undefined : derived.findings.find((x) => x.field === "/profile/drive")?.value;
      remember(season.id, season.robots[robot].id, { ...known, parts: afterCad(known.parts, drive) });
      setApplied({ slot: robot, moved: moved && inUnits(moved, units, [season.robots[robot].id]), name: season.robots[robot].id, changes: changesOf(before, skip), kept: before.filter((r) => skip.has(r.field)).length });
    } catch (e) {
      setProblem(trouble(e));
    } finally {
      setApplying(false);
    }
  }
  const layer = (k: keyof Layers, label: string) => (
    <label>
      <input type="checkbox" checked={layers[k]} onChange={() => setLayers({ ...layers, [k]: !layers[k] })} />
      {label}
    </label>
  );
  const left = setup?.parts.filter((p) => p.ignored).length ?? 0;
  return (
    <>
      <section className="work">
        <div className="status">
          <strong className="cad-title">{open ? name : "No robot open"}</strong>
          {open && (
            <>
              <span className="pill">{sources[open.assembly.source.kind]}</span>
              <span className="pill">{open.assembly.parts.length} parts</span>
              {mass !== undefined && <span className="pill">{show(mass, "mass", units)} ready to play</span>}
              <span className="grow" />
              <span role="status">{saving ? "Saving" : refused ? "" : "Saved"}</span>
            </>
          )}
        </div>
        {open && setup && (
          <div className="toolbar">
            <span className="segmented" role="group" aria-label="What to draw">
              <button type="button" className={layers.simple ? "" : "on"} aria-pressed={!layers.simple} onClick={() => setLayers({ ...layers, simple: false })}>
                Model
              </button>
              <button type="button" className={layers.simple ? "on" : ""} aria-pressed={layers.simple} disabled={!derived} title="The shapes a match collides with" onClick={() => setLayers({ ...layers, simple: true })}>
                What it hits with
              </button>
            </span>
            <Select release aria-label="Look from" value={side} onValueChange={(v) => setSide(v as Side)}>
              <option value="corner">From the corner</option>
              <option value="front">From the front</option>
              <option value="left">From the left</option>
              <option value="top">From above</option>
            </Select>
            <button type="button" className="icon-button" aria-label="Fit the robot in view" title="Fit the robot in view" onClick={() => refit(fit + 1)}>
              <Icon name="recenter" />
            </button>
            <div className="layers">
              {layer("footprint", "Size and front")}
              {layer("joints", "All joints")}
              {left > 0 && layer("leftOut", `Left out (${left})`)}
            </div>
          </div>
        )}
        <div className="stage">
          {open && setup ? (
            <CadView assembly={open.assembly} setup={setup} derived={derived} selected={lit} joint={joint} layers={layers} side={side} fit={fit} pick={pick} />
          ) : (
            <div className="cad-cover">
              {opening ? (
                <>
                  <b>Opening the robot</b>
                  <progress aria-label="Opening the robot" />
                </>
              ) : (
                <>
                  <b>See your own robot here</b>
                  <span>Bring it in from Onshape, SolidWorks or a STEP file, check it, then drive it.</span>
                </>
              )}
            </div>
          )}
        </div>
        {open && setup && <Selection open={open} setup={setup} selected={selected} joint={joint} units={units} edit={edit} clear={() => setSelected(none)} focus={focus} />}
      </section>
      <aside ref={panel}>
        {tabs}
        <div
          className="steps four cad-steps"
          role="tablist"
          aria-label="Steps"
          onKeyDown={(e) => {
            const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
            if (!d || !open) return;
            e.preventDefault();
            const i = (steps.findIndex((s) => s.id === step) + d + steps.length) % steps.length;
            go(steps[i].id);
            (e.currentTarget.children[i] as HTMLElement).focus();
          }}
        >
          {steps.map((s) => (
            <button key={s.id} id={"cad-tab-" + s.id} type="button" role="tab" className="lower" tabIndex={step === s.id ? 0 : -1} aria-selected={step === s.id} disabled={s.id !== "get" && !open} onClick={() => go(s.id)}>
              <b>{s.label}</b>
              <i>{s.says}</i>
            </button>
          ))}
        </div>
        <div role="tabpanel" className="cad-step" aria-labelledby={"cad-tab-" + step}>
        {problem && <Problem t={problem} units={units} close={() => setProblem(null)} />}
        {step !== "get" && refused && <Problem t={refused} units={units} />}
        {run.busy && step !== "get" && (
          <p className="note">
            Importing another robot. {run.progress}{" "}
            <button type="button" className="quiet" onClick={() => go("get")}>
              Show it
            </button>
          </p>
        )}
        {step === "get" && (
          <GetRobot
            entries={entries}
            open={open?.assembly.id ?? null}
            keys={keys}
            importing={run}
            units={units}
            zip={zip}
            revises={revises}
            setRevises={setRevises}
            exporter={exporter}
            saveExporter={() => file("cad_exporter_save")}
            saveNumbers={(numbers) =>
              command<ExporterInfo>("cad_exporter_numbers", { numbers }).then(
                (x) => (live.current && setExporter(x), null),
                (e) => trouble(e).text,
              )
            }
            team={team}
            loadTeam={() => void loadTeam()}
            forgetTeam={() => void command("cad_team_forget").then(() => live.current && setTeam(null), (e) => setProblem(trouble(e)))}
            teamTemplate={() => file("cad_team_template")}
            choose={(id) => (id === open?.assembly.id ? go("check") : void openRobot(id, "check"))}
            remove={(e) => void remove(e)}
            start={(s) => {
              setProblem(null);
              void importing.start(s);
              // The choice is for this one import. The next robot is a new robot until said otherwise.
              setRevises("");
            }}
            cancel={importing.cancel}
            dismiss={importing.clear}
            saveKeys={async (k) => {
              try {
                await command("onshape_keys", k);
                setKeys(await command<OnshapeStatus>("onshape_status"));
                setProblem(null);
                return true;
              } catch (e) {
                setProblem(trouble(e));
                return false;
              }
            }}
            forgetKeys={() =>
              void command("onshape_forget").then(
                () => setKeys((k) => k && { ...k, saved: false }),
                (e) => setProblem(trouble(e)),
              )
            }
          />
        )}
        {step === "check" && open && setup && (
          <>
            {!!open.earlier?.length && <Earlier earlier={open.earlier} busy={working} carry={(from) => void rework("cad_revise", { from })} fresh={() => edit(setup)} />}
            {open.revision && <Revision carried={open.revision} number={setup.revises?.number ?? 2} units={units} />}
            {teamSaid && (
              <p className="note cad-team-said" role="status">
                {teamSaid}
              </p>
            )}
            <Facing
              setup={setup}
              edit={(s) => {
                edit(s);
                // Tipped over, the robot fills a different space.
                if (s.up !== setup.up) refit(fit + 1);
              }}
            />
            <Weight
              a={open.assembly}
              setup={setup}
              units={units}
              mass={mass ?? null}
              edit={edit}
              guesses={() => {
                showGuesses((n) => n + 1);
                partsCard.current?.scrollIntoView({ block: "start" });
              }}
              team={team ?? null}
              applyTeam={() => void rework("cad_team_apply")}
              loadTeam={() => void loadTeam()}
              saveUnknown={() => file("cad_unknown", { id: open.assembly.id, save: true })}
              busy={working}
            />
            <Joints a={open.assembly} setup={setup} active={joint} selected={selected} motors={motors} units={units} focus={focus} edit={edit} />
            <div ref={partsCard}>
              <Parts key={guesses} onlyGuesses={guesses > 0} a={open.assembly} setup={setup} selected={selected} units={units} find={find} select={choose} edit={edit} materials={materials} />
            </div>
            <ImportNotes notes={open.assembly.notes} show={(n) => inUnits(n, units, names)} />
            <div className="foot">
              <button type="button" className="quiet" onClick={() => void again()}>
                Start over
              </button>
              <span className="grow" />
              <button type="button" className="primary" onClick={() => go("put")}>
                Next: put it on a robot
              </button>
            </div>
          </>
        )}
        {step === "cut" && open && (
          <CutList
            id={open.assembly.id}
            version={version}
            units={units}
            command={command}
            toPrototype={toPrototype}
            bring={async (name, to) => {
              // The Prototype page has one sketch open at a time, and this would take its place.
              if (bench.dirty) return "The sketch that is open in Prototype has changes you have not saved. Save it or close it there first.";
              await bench.open(command, season.id);
              if (!(await bring(bench, name, to))) return bench.state.get().error || "It could not be brought to this revision.";
              toPrototype?.();
              return null;
            }}
          />
        )}
        {step === "put" && open && (
          <>
            {applied ? (
              <Done applied={applied} busy={locked} drive={() => drive(applied.slot)} tune={() => tune(applied.slot)} again={() => setApplied(null)} />
            ) : derived ? (
              <>
                <Findings
                  derived={derived}
                  season={season}
                  slot={robot}
                  skip={skip}
                  units={units}
                  names={names}
                  weighed={setup?.weighed !== undefined}
                  choose={setTarget}
                  toggle={(f) => {
                    const next = new Set(skip);
                    if (!next.delete(f)) next.add(f);
                    setSkip(next);
                  }}
                />
                <div className="foot">
                  {locked ? (
                    <>
                      <span className="restart">A match is running. Pause it to change a robot.</span>
                      <button type="button" className="with-icon" onClick={() => void command("pause").catch((e) => setProblem(trouble(e)))}>
                        <Icon name="pause" />
                        Pause
                      </button>
                    </>
                  ) : (
                    <span className="restart">This restarts the match.</span>
                  )}
                  <button type="button" className="primary" disabled={locked || applying || saving} onClick={() => void apply()}>
                    {applying ? "Applying" : `Put it on ${season.robots[robot].id}`}
                  </button>
                </div>
              </>
            ) : (
              <p className="review">{saving ? "Working it out" : "Fix what is named above first, in step 2."}</p>
            )}
          </>
        )}
        </div>
      </aside>
    </>
  );
}
