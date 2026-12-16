import { Select } from "./Select";
import { Experiment } from "./Experiment";
import { Workspace } from "./ExperimentWorkspace";
import { Lesson, progressKey } from "./Lesson";
import { Registration } from "./Registration";
import { NewRevision, ProjectShelf, SeasonShelf } from "./ProjectShelf";
import { FieldEditor } from "./FieldEditor";
import { pieces, position, revise, type Edit } from "./fieldEdit";
import { probe } from "./benchmark";
import { useState, useRef, useEffect } from "react";
import { createRoot } from "react-dom/client";
import type { ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ControlsDialog } from "./BindingsEditor";
import {
  gamepadGate,
  padReadout,
  controls,
  keyLabel,
  buttonLabel,
  levelHeld,
  levelIndex,
  readBindings,
  bindingKey,
} from "./controls";
import { Plan, Perspective, pieceColor } from "./Field";
import { Builder } from "./Builder";
import { assists, merge } from "./robots";
import { Home } from "./Home";
import { Results } from "./Results";
import { Bars, Icon, Keys, Meter, Modal, Stat, Switch, Tip, type IconName } from "./ui";
import { show } from "./units";
import { driverState, mechanismState } from "./fidelity";
import type { UnitSystem } from "./units";
import type { Frame, Info, Entry, Project, Robot, Waypoint } from "./types";
import type { XYZ } from "./geometry";
import "./style.css";
import "./ui.css";
const call = <T,>(op: string, data: unknown = null) =>
  invoke<T>("command", { op, data });
// Three jobs in the top bar; each owns the inspector pages listed with it. `tabs` are the pages
// shown as sub-tabs when that differs (Home is reached from the wordmark, not a tab).
const jobs: { id: string; label: string; icon: IconName; pages: string[]; tabs?: string[] }[] = [
  { id: "drive", label: "Drive", icon: "drive", pages: ["Home", "Simulator", "Results"], tabs: ["Simulator", "Results"] },
  { id: "build", label: "Build", icon: "build", pages: ["Robots", "Autos"] },
  { id: "compare", label: "Compare", icon: "compare", pages: ["Test"] },
  { id: "project", label: "Project", icon: "file", pages: ["Overview", "Library", "Season"] },
];
const labels: Record<string, string> = {
  Home: "Home",
  Simulator: "Setup",
  Results: "Results",
  Robots: "Robot",
  Autos: "Auto path",
  Test: "Compare",
  Overview: "Projects",
  Library: "Seasons",
  Season: "Edit season",
};
const unitKey = "fieldlab.units";
const clock = (ticks: number) => {
  const t = Math.max(0, ticks) / 100;
  return Math.floor(t / 60) + ":" + (t % 60).toFixed(2).padStart(5, "0");
};
const pretty = (v: unknown) => JSON.stringify(v, null, 2);
function App() {
  const [info, setInfo] = useState<Info>(),
    [frame, setFrame] = useState<Frame>(),
    [error, fail] = useState(""),
    [busy, setBusy] = useState(false),
    [drops, setDrops] = useState(false);
  const [page, go] = useState("Home"),
    [slot, select] = useState(0),
    [camera, setCamera] = useState("orbit"),
    [three, setThree] = useState(false),
    [reset, home] = useState(0);
  const [tags, tag] = useState(false),
    [blocks, block] = useState(true),
    [zones, zone] = useState(true),
    [cad, mesh] = useState(false);
  const [draft, setDraft] = useState<Edit>();
  const [raw, edit] = useState(""),
    [route, path] = useState<Waypoint[]>([]),
    [events, log] = useState<Entry[]>([]);
  const [delta, points] = useState(1),
    [reason, note] = useState(""),
    [side, team] = useState(0);
  const [notice, notify] = useState(""),
    [progress, step] = useState(
      () => Number(localStorage.getItem(progressKey)) || 0,
    ),
    [compared, comparedOnce] = useState(false),
    [didReset, markReset] = useState(false);
  const dirty = useRef(false);
  const dropTarget = useRef<(paths: string[]) => void>(() => {});
  function advance(n: number) {
    step(n);
    localStorage.setItem(progressKey, String(n));
  }
  const epoch = useRef(0);
  const [padStatus, showPad] = useState("");
  const readout = useRef<HTMLParagraphElement>(null);
  const placement = useRef<number | null>(null);
  const [level, showLevel] = useState<number | null>(null);
  const pickLevel = useRef<(i: number) => void>(() => {});
  const movement = useRef("Field");
  const [driveFrame, setDriveFrame] = useState("Camera");
  const [startDraft, setStartDraft] = useState<XYZ>();
  useEffect(() => setStartDraft(undefined), [slot, info?.epoch]);
  const [bindings, configure] = useState(readBindings);
  const [controlsOpen, showControls] = useState(false);
  const [toolsOpen, showTools] = useState<"run" | "field" | "fix" | null>(null);
  const [seasonSheet, showSeasonSheet] = useState<"source" | "rules" | null>(null);
  const [units, setUnitState] = useState<UnitSystem>(() => {
    try {
      return localStorage.getItem(unitKey) === "metric" ? "metric" : "imperial";
    } catch {
      return "imperial";
    }
  });
  function setUnits(u: UnitSystem) {
    setUnitState(u);
    try {
      localStorage.setItem(unitKey, u);
    } catch {
      // Blocked storage only loses the preference.
    }
  }
  const bindingRef = useRef(bindings);
  bindingRef.current = bindings;
  const key = (action: keyof typeof bindings.keys) =>
    keyLabel(bindings.keys[action]);
  const dump = useRef<() => void>(() => {});
  dump.current = () => {
    if (!info || !frame || frame.snap.done || info.epoch !== frame.epoch)
      return;
    const { human, season } = info.project;
    const side = season.robots[human ?? slot].side;
    const index =
      season.sources?.findIndex(
        (s, i) => s.side === side && frame.snap.sources[i].mode === "Hold" && frame.snap.sources[i].remaining > 0,
      ) ?? -1;
    if (index >= 0)
      void op("supply", { epoch: info.epoch, index, mode: "Dump" });
  };
  function report(e: unknown) {
    if (/cancelled/i.test(String(e))) {
      fail("");
      notify("Cancelled. No changes applied.");
      return;
    }
    notify("");
    fail(String(e));
  }
  function init(v: Info, preferred?: number) {
    dirty.current = false;
    setDraft(undefined);
    placement.current = null;
    showLevel(null);
    epoch.current = v.epoch;
    setInfo(v);
    setCamera((c) =>
      /^(first|follow)/.test(c) &&
      Number(c.slice(-1)) >= v.project.season.robots.length
        ? "orbit"
        : c,
    );
    const selected =
      preferred !== undefined && v.project.season.robots[preferred]
        ? preferred
        : (v.project.human ?? 0);
    select(selected);
    edit(pretty(v.project.season));
    path(v.project.season.robots[selected].route);
    log([]);
    mesh(false);
  }
  async function op(name: string, data: unknown = null) {
    try {
      fail("");
      notify("");
      const v = await call<Info>(name, data);
      if (name === "reset") markReset(true);
      if (["create_named", "replace_named", "delete_named"].includes(name)) {
        setInfo(v);
        notify(
          name === "delete_named" ? "Project deleted" : "Project saved locally",
        );
      } else if (name === "aim" || name === "align") {
        // Assists change one robot field in place; the run and any unapplied edits stay.
        setInfo(v);
        edit(pretty(v.project.season));
      } else if (v?.project)
        init(
          v,
          ["apply", "read_route", "reset"].includes(name) ? slot : undefined,
        );
      if (name === "save") {
        setInfo(await call<Info>("info"));
        notify("Project saved locally");
      }
      if (name === "export") notify("Results exported");
      if (name === "export_validation") notify("Validation report exported");
      if (name.startsWith("write_")) notify("Saved locally");
    } catch (e) {
      report(e);
    }
  }
  // Files dropped on the window feed the same ingest command as the pickers.
  useEffect(() => {
    const gone = getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "drop") dropTarget.current(e.payload.paths);
    });
    // The drop hint shows only once the listener is really attached.
    gone.then(
      () => setDrops(true),
      () => {},
    );
    return () => void gone.then((off) => off()).catch(() => {});
  }, []);
  useEffect(() => {
    void call<Info>("info")
      .then(async (v) => {
        init(v);
        if (v.startupImport) await ingest(false, true);
        if (v.benchmark) {
          go("Simulator");
          probe.begin();
          await call("run");
        }
      })
      .catch(report);
    let alive = true,
      focused = true;
    const gate = gamepadGate();
    const keys = new Set<string>();
    const down = (e: KeyboardEvent) => {
      if (
        !focused ||
        document.hidden ||
        e.altKey ||
        e.metaKey ||
        e.ctrlKey ||
        (e.target instanceof HTMLButtonElement && e.code === "Space") ||
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        // A focused dropdown or its open menu keeps the keys, as a native select did.
        (e.target instanceof HTMLElement && !!e.target.closest('[role="combobox"], [role="listbox"]'))
      )
        return;
      if (!Object.values(bindingRef.current.keys).includes(e.code)) return;
      e.preventDefault();
      if (e.repeat) return;
      if (e.code === bindingRef.current.keys.dump) dump.current();
      keys.add(e.code);
    };
    const up = (e: KeyboardEvent) => keys.delete(e.code);
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    const blur = () => {
      keys.clear();
      focused = false;
      gate(undefined, bindingRef.current);
    };
    const focus = () => {
      focused = true;
    };
    window.addEventListener("blur", blur);
    window.addEventListener("focus", focus);
    let lastDump = false;
    let lastLevel: number | null = null;
    async function poll() {
      let detected: Gamepad | undefined;
      let unavailable = false;
      if (focused && !document.hidden) {
        try {
          detected = Array.from(navigator.getGamepads?.() ?? []).find(
            (p): p is Gamepad => !!p?.connected,
          );
        } catch {
          unavailable = true;
        }
      } else keys.clear();
      const b = bindingRef.current;
      const { pad, status } = gate(detected, b);
      showPad(
        !focused || document.hidden
          ? "Driver input paused while unfocused"
          : unavailable
            ? "Gamepad access unavailable"
            : status,
      );
      if (readout.current?.parentElement?.hasAttribute("open")) {
        const text = detected ? padReadout(detected, b) : "Connect a gamepad and press a button to see its inputs here.";
        if (readout.current.textContent !== text)
          readout.current.textContent = text;
      }
      const pressed = !!pad?.buttons[b.buttons.dump]?.pressed;
      if (pressed && !lastDump) dump.current();
      lastDump = pressed;
      const held = levelHeld(keys, pad, b);
      if (held !== null && held !== lastLevel) pickLevel.current(held);
      lastLevel = held;
      const input = {
        ...controls(keys, pad, b),
        movement: movement.current,
        placement: placement.current,
      };
      try {
        const start = performance.now();
        const v = await invoke<Frame>("frame", {
          epoch: epoch.current,
          input,
          sample: probe.drain(),
        });
        if (v.benchmarkView != null) probe.latency(performance.now() - start);
        if (
          alive &&
          v.benchmarkView != null &&
          v.epoch !== epoch.current &&
          epoch.current
        ) {
          init(await call<Info>("info"));
          setThree(v.benchmarkView);
          mesh(v.benchmarkView);
          go("Simulator");
          probe.begin();
        }
        if (alive && v.epoch === epoch.current)
          setFrame((old) =>
            old &&
            old.epoch === v.epoch &&
            !v.running &&
            !old.running &&
            old.snap.tick === v.snap.tick &&
            old.speed === v.speed &&
            old.snap.events === v.snap.events
              ? old
              : v,
          );
      } catch (e) {
        report(e);
      }
      if (alive) setTimeout(poll, 38);
    }
    void poll();
    return () => {
      alive = false;
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", blur);
      window.removeEventListener("focus", focus);
    };
  }, []);
  useEffect(() => {
    let current = true;
    if (page === "Results" || info?.lesson)
      call<Entry[]>("events")
        .then((v) => {
          if (current) log(v);
        })
        .catch(report);
    return () => {
      current = false;
    };
  }, [page, frame?.snap.events, info?.epoch]);
  if (!info || !frame || frame.epoch !== info.epoch)
    return <p>{error || "Connecting to simulation…"}</p>;
  const p = info.project,
    s = p.season,
    f = frame.snap,
    r = s.robots[slot],
    body = f.robots[slot],
    locked = frame.running || busy;
  dropTarget.current = (paths) =>
    page !== "Library"
      ? report("Open Project, then Seasons, to drop season files.")
      : locked
        ? report("Pause the match before importing a season.")
        : void ingest(false, false, paths);
  // Stick "up" follows what the driver sees: downfield behind the robot, the robot's nose in first person.
  movement.current =
    driveFrame !== "Camera"
      ? driveFrame
      : !three || camera === "orbit"
        ? "Field"
        : camera.startsWith("first")
          ? "Robot"
          : "Alliance";
  const driver = p.human == null ? undefined : s.robots[p.human];
  type Act = keyof typeof bindings.keys & keyof typeof bindings.buttons;
  const padReady = padStatus.startsWith("Gamepad ready");
  const hold = (a: Act) => (padReady ? buttonLabel(bindings.buttons[a]) : key(a));
  const pilot = p.human == null ? undefined : f.robots[p.human];
  const levels = (s.stations ?? []).flatMap((t, i, all) =>
    t.side === driver?.side &&
    t.socket &&
    (!t.group ||
      !all
        .slice(0, i)
        .some((a) => a.side === t.side && a.socket && a.group === t.group))
      ? [{ t, i }]
      : [],
  ).sort((a, b) => a.t.center[2] - b.t.center[2]);
  pickLevel.current = (k) => {
    const current = levels.findIndex(({ i }) => i === placement.current);
    const chosen = levels[levelIndex(k, current, levels.length)];
    if (!chosen) return;
    placement.current = chosen.i;
    showLevel(chosen.i);
  };
  const selectedLevel =
    placement.current == null ? undefined : s.stations?.[placement.current];
  const ready = (f.ready_stations ?? [])
    .map((i) => s.stations![i])
    .filter(
      (t) =>
        !t.socket ||
        !selectedLevel ||
        t === selectedLevel ||
        (t.group && t.group === selectedLevel.group),
    );
  async function runMatch() {
    if (
      f.tick &&
      !confirm(
        "Restart from the applied setup with all bots? This clears the current run.",
      )
    )
      return;
    try {
      await call("pause");
      const next = await call<Info>("apply", {
        ...p,
        sandbox: false,
        practice_phase: null,
        human: null,
      });
      init(next);
      go("Simulator");
      await call("run");
    } catch (e) {
      report(e);
    }
  }
  async function startLesson(current = false, restart = false) {
    try {
      const next = await call<Info>("lesson", current);
      init(next);
      if (restart) advance(0);
      comparedOnce(false);
      markReset(false);
      go("Simulator");
    } catch (e) {
      report(e);
    }
  }
  function navigate(t: string) {
    if (page === t) return;
    if (dirty.current && !confirm("Discard unapplied robot edits?")) return;
    if (
      t === "Test" &&
      (pretty(route) !== pretty(r.route) ||
        raw !== pretty(s) ||
        (draft &&
          draft.selection.kind !== "tags" &&
          position(draft) &&
          pretty(revise(s, draft)) !== pretty(s)))
    ) {
      report(
        "Apply or revert pending field, definition and route edits before testing.",
      );
      return;
    }
    dirty.current = false;
    go(t);
    if (t === "Autos") setThree(false);
  }
  function apply(changes: Partial<Project>) {
    void op("apply", { ...p, ...changes });
  }
  function changeRobot(patch: Partial<Robot>) {
    apply({
      season: {
        ...s,
        // merge drops keys the patch sets to undefined, so a removed optional block is omitted.
        robots: s.robots.map((a, i) => (i === slot ? merge(a, patch) : a)),
      },
    });
  }
  async function ingest(folder: boolean, startup = false, paths?: string[]) {
    setBusy(true);
    fail("");
    try {
      const name = await invoke<string>("ingest", { folder, startup, paths });
      await op("open", name);
    } catch (e) {
      report(
        String(e).includes("Cancelled")
          ? "Import cancelled. Your setup is unchanged."
          : String(e) +
              " Check the source files, layout variant and revision.",
      );
    } finally {
      setBusy(false);
    }
  }
  const pendingCad =
    raw === pretty(s) && draft?.selection.kind === "cad" ? draft : undefined;
  const fieldEdit =
    page === "Season" && !locked && raw === pretty(s) ? draft : undefined;
  const origin = startDraft ?? r.start;
  const routeEdited = !!startDraft || pretty(route) !== pretty(r.route);
  const deg = 180 / Math.PI;
  // One compact number box; `k` converts stored units to what the box shows.
  const cell = (value: number, set: (v: number) => void, label: string, k = 1) => (
    <input
      type="number"
      step="any"
      aria-label={label}
      value={Math.round(value * k * 1000) / 1000}
      onChange={(e) => {
        if (e.target.value !== "" && Number.isFinite(+e.target.value)) set(+e.target.value / k);
      }}
    />
  );
  const wp = (name: string, unit: string, input: ReactNode) => (
    <label>
      <span>
        {name} <small>{unit}</small>
      </span>
      {input}
    </label>
  );
  const view = {
    marker: fieldEdit && position(fieldEdit),
    info,
    f: frame,
    selected: slot,
    camera,
    tags,
    blocks,
    zones,
    cad,
    route: page === "Autos" ? route : r.route,
    start: page === "Autos" ? origin : undefined,
    level,
    onError: report,
    move:
      page === "Autos" && !locked
        ? (i: number, x: number, y: number) =>
            i < 0
              ? setStartDraft([x, y, origin[2]])
              : path(route.map((w, j) => (j === i ? { ...w, x, y } : w)))
        : undefined,
    add:
      page === "Autos" && !locked
        ? (x: number, y: number) =>
            path([
              ...route,
              {
                x,
                y,
                heading: 0,
                speed: Math.min(2, r.profile.speed),
                action: "Idle",
                wait: 0,
              },
            ])
        : fieldEdit && fieldEdit.selection.kind !== "tags"
          ? (x: number, y: number) =>
              setDraft({
                ...fieldEdit,
                values: [String(x), String(y), ...fieldEdit.values.slice(2)],
              })
          : undefined,
  };
  const job = jobs.find((j) => j.pages.includes(page))!;
  const tabs = job.tabs ?? job.pages;
  const robotSelect = (
    <Select release
      aria-label="Inspected robot"
      value={slot}
      onValueChange={(v) => {
        if (
          (dirty.current || pretty(route) !== pretty(r.route)) &&
          !confirm("Discard unapplied edits for this robot?")
        )
          return;
        dirty.current = false;
        const i = +v;
        select(i);
        path(s.robots[i].route);
      }}
    >
      {s.robots.map((a, i) => (
        <option value={i} key={i}>
          {a.id} · {a.profile.drive}
        </option>
      ))}
    </Select>
  );
  // The assists belong to the robot the human drives; with all bots they change nothing.
  const placing = (s.stations ?? []).some((t) => t.kind !== "Climb");
  const aimable = !!driver && assists.canAim(driver) && s.targets.length > 0,
    alignable = !!driver && assists.canAlign(driver) && placing;
  const assist = (name: "aim" | "align", enabled: boolean) => void op(name, { epoch: info.epoch, slot: p.human, enabled });
  // Only list what this season and the driven robot can actually do.
  const hints = (() => {
    const e = driver?.equipment,
      arm = !!driver?.arm,
      stations = s.stations ?? [];
    const has = {
      fire: (e?.shooter ?? true) && s.targets.length > 0,
      intake: e?.intake ?? true,
      place: arm && (e?.place ?? true) && stations.some((t) => t.kind !== "Climb"),
      climb: arm && (e?.climb ?? true) && stations.some((t) => t.kind === "Climb"),
      dump: f.sources.some((g, i) => s.sources![i].side === driver?.side && g.mode === "Hold" && g.remaining > 0),
    };
    const all: [string[], string][] = [
      [padReady ? ["L"] : ["forward", "left", "back", "right"].map((a) => key(a as Act)), "move"],
      [padReady ? ["R"] : [key("turnLeft"), key("turnRight")], "turn"],
    ];
    if (has.intake) all.push([[hold("intake")], "intake"]);
    if (has.fire) all.push([[hold("fire")], "shoot"], [[hold("assist")], "drive to shoot"]);
    if (has.place && levels.length > 1)
      all.push([padReady ? ["D-pad"] : [key("level1"), key(("level" + Math.min(4, levels.length)) as Act)], "level"]);
    if (has.place) all.push([[hold("place")], "place"]);
    if (has.climb) all.push([[hold("climb")], "climb"]);
    if (has.dump) all.push([[hold("dump")], "human player dump"]);
    return all;
  })();
  const tools = {
    open: toolsOpen,
    set: showTools,
  };
  return (
    <main>
      <header className="top">
        <button className="brand" data-testid="nav-Home" aria-current={page === "Home" ? "page" : undefined} title="Home" disabled={locked && !info.lesson} onClick={() => navigate("Home")}>
          Fieldlab
        </button>
        <nav className="jobs" aria-label="Jobs">
          {jobs.slice(0, 3).map((j) => (
            <button
              key={j.id}
              data-testid={"nav-" + j.id}
              aria-current={j.pages.includes(page) && page !== "Home" ? "page" : undefined}
              onClick={() => navigate(j.pages.includes(page) && page !== "Home" ? page : j.id === "drive" ? "Simulator" : j.pages[0])}
            >
              <Icon name={j.icon} />
              {j.label}
            </button>
          ))}
        </nav>
        <span className="grow" />
        <button data-testid="nav-controls" aria-haspopup="dialog" onClick={() => showControls(true)}>
          <Icon name={padReady ? "gamepad" : "keyboard"} />
          Controls
        </button>
        {info.lesson && (
          <button onClick={() => void op("end_lesson").then(() => go("Home"))}>
            <Icon name="close" />
            Exit lesson
          </button>
        )}
        <button
          className="project"
          data-testid="nav-project"
          title="Projects, seasons and season editing"
          aria-current={jobs[3].pages.includes(page) ? "page" : undefined}
          onClick={() => navigate("Overview")}
        >
          <b>Project</b> {s.id} · {s.revision}
        </button>
      </header>
      <ControlsDialog
        open={controlsOpen}
        close={() => showControls(false)}
        value={bindings}
        locked={frame.running}
        status={padStatus}
        readout={readout}
        save={(next) => {
          try {
            localStorage.setItem(bindingKey, JSON.stringify(next));
            configure(next);
            notify("Controls saved locally");
          } catch (e) {
            report(e);
          }
        }}
      />
      <section className="work">
        <div className="status">
          <span className={"state" + (frame.running ? " live" : f.done ? " done" : "")}>
            <i aria-hidden="true" />
            <strong>{f.done ? "Complete" : frame.running ? "Running" : "Paused"}</strong>
          </span>
          <span className="pill">{p.sandbox ? "Sandbox" : s.robots.length === 6 ? "Match" : "Practice"}</span>
          <span className="pill">{p.human === null ? "All bots" : "Driving " + s.robots[p.human].id}</span>
          <span className="badge">
            {p.package ? "Imported draft" : "Synthetic"}
          </span>
          <Tip label="About this season's status">
            {p.package ? "An imported season draft." : "A made-up practice season, not an official game."} Review status: {info.validation.review_status ?? "review required"}. Rule coverage is under Project, Edit season.
          </Tip>
          {info.benchmark && <span className="badge">Benchmark</span>}
          <span className="grow" />
          <button className="with-icon" disabled={busy || info.lesson} onClick={() => op("save")}>
            <Icon name="save" />
            Save
          </button>
        </div>
        {notice && (
          <div className="alert success" role="status" onClick={() => notify("")}>
            {notice} ×
          </div>
        )}
        {f.fault && <div className="alert">{f.fault}</div>}
        {error && (
          <div className="alert" role="alert" onClick={() => fail("")}>
            {error} ×
          </div>
        )}
        {(raw !== pretty(s) || pretty(route) !== pretty(r.route)) && (
          <p className="review">
            Unapplied {raw !== pretty(s) ? "season" : "auto path"} edits. Apply or discard them before restarting or saving.
          </p>
        )}
        <div className="scoreboard" role="group" aria-label="Score">
          <div className="blue">
            Blue <span className="pts m">{f.score[0]}</span>
            {s.targets.length > 0 && s.targets.some((t,i) => t.side === 0 && (f.target_active?.[i] ?? f.active[0])) && <span className="live m">ACTIVE</span>}
          </div>
          <div className="clock m">
            {(p.sandbox || !f.done ? s.phases[f.phase].id : "final").toUpperCase()} {clock(p.sandbox ? f.tick : f.remaining)}
          </div>
          <div className="red">
            {s.targets.length > 0 && s.targets.some((t,i) => t.side === 1 && (f.target_active?.[i] ?? f.active[1])) && <span className="live m">ACTIVE</span>}
            <span className="pts m">{f.score[1]}</span> Red
          </div>
        </div>
        <div className="toolbar">
          <span className="segmented" role="group" aria-label="View">
            <button className={!three ? "on" : ""} aria-pressed={!three} onClick={() => setThree(false)}>
              2D
            </button>
            <button className={three ? "on" : ""} aria-pressed={three} onClick={() => setThree(true)}>
              3D
            </button>
          </span>
          {three && (
            <Select release
              aria-label="3D camera"
              value={camera}
              onValueChange={(v) => {
                setCamera(v);
              }}
            >
              <option value="orbit">Free orbit</option>
              {["Follow", "First person"].map((title, j) => (
                <optgroup key={title} label={title}>
                  {s.robots.map((bot, i) => (
                    <option key={bot.id} value={(j ? "first" : "follow") + i}>
                      {title} · {bot.id}
                    </option>
                  ))}
                </optgroup>
              ))}
              <optgroup label="Driver stations">
                {Array.from({ length: 6 }, (_, i) => (
                  <option value={"station" + i} key={i}>
                    {i < 3 ? "Blue" : "Red"} station {(i % 3) + 1}
                  </option>
                ))}
              </optgroup>
            </Select>
          )}
          <button
            className="icon-button"
            aria-label="Recenter"
            title="Recenter the view"
            onClick={() => {
              setCamera("orbit");
              home(reset + 1);
            }}
          >
            <Icon name="recenter" />
          </button>
          <div className="layers">
            <label>
              <input type="checkbox" checked={blocks} onChange={() => block(!blocks)} />
              Structures
            </label>
            <label>
              <input type="checkbox" checked={zones} onChange={() => zone(!zones)} />
              Goals
            </label>
            {info.tags && (
              <label>
                <input type="checkbox" checked={tags} onChange={() => tag(!tags)} />
                Tags
              </label>
            )}
            {p.package && three && (
              <label>
                <input type="checkbox" checked={cad} onChange={() => mesh(!cad)} />
                CAD
              </label>
            )}
          </div>
        </div>
        <div className="stage">
          {three ? (
            <Perspective key={info.epoch + "-" + reset} {...view} />
          ) : (
            <Plan key={info.epoch + "-" + reset} {...view} />
          )}
          {driver && (aimable || alignable) && (
            <div className="hud" role="group" aria-label={"Driver assists for " + driver.id}>
              {aimable && (
                <Switch compact icon="target" label="Auto aim" on={assists.aim(driver)} disabled={busy || f.done} title="Turns the robot toward the goal when you shoot" set={(v) => assist("aim", v)} />
              )}
              {alignable && (
                <Switch compact icon="align" label="Auto align" on={assists.align(driver)} disabled={busy || f.done} title="Steers onto the open slot while you hold place" set={(v) => assist("align", v)} />
              )}
            </div>
          )}
        </div>
        <div className="transport">
          <button
            className="primary with-icon"
            disabled={busy || f.done}
            onClick={() => op(frame.running ? "pause" : "run")}
          >
            <Icon name={frame.running ? "pause" : "play"} />
            {frame.running ? "Pause" : p.human === null ? "Run bots" : "Run"}
          </button>
          {page === "Simulator" &&
            !frame.running &&
            f.tick === 0 &&
            s.phases.some((x) => x.control === "Drive") && (
              <button
                className="primary with-icon"
                disabled={busy}
                onClick={() => op("drive", { slot, phase: p.practice_phase })}
              >
                <Icon name="drive" />
                Drive {r.id} now
              </button>
            )}
          <button className="with-icon" disabled={locked || f.done} onClick={() => op("step")} title="Advance one tick (0.01 s)">
            <Icon name="step" />
            Step
          </button>
          <button className="with-icon" disabled={locked} onClick={() => op("reset")} title="Back to the starting positions">
            <Icon name="reset" />
            Reset
          </button>
          <Select release
            aria-label="Speed"
            value={frame.speed}
            onValueChange={(v) => {
              void op("speed", +v);
            }}
          >
            {[0.5, 1, 2].map((x) => (
              <option key={x} value={x}>
                {x}×
              </option>
            ))}
          </Select>
        </div>
        <div className="keys" aria-label="Driving keys">
          {p.human === null ? (
            <span className="keys-who">All bots drive themselves. Pick a driver in Setup to take control.</span>
          ) : (
            <>
              <span className="keys-who">
                <b>{s.robots[p.human].id}</b> {f.robots[p.human].inventory.length} held
              </span>
              {hints.map(([k, does]) => (
                <Keys key={does} keys={k} does={does} />
              ))}
            </>
          )}
        </div>
      </section>
      <aside key={page} className={page === "Test" ? "wide" : ""}>
        {tabs.length > 1 && page !== "Home" ? (
          <nav className="subtabs" aria-label={job.label}>
            {tabs.map((t) => (
              <button key={t} data-testid={"nav-" + t} aria-current={page === t ? "page" : undefined} onClick={() => navigate(t)}>
                {labels[t]}
              </button>
            ))}
          </nav>
        ) : null}
        {info.lesson && (
          <Lesson
            step={progress}
            advance={advance}
            f={f}
            p={p}
            events={events}
            compared={compared}
            reset={didReset}
            page={page}
            match={runMatch}
            exit={() => void op("end_lesson").then(() => go("Home"))}
          />
        )}
        {page === "Home" && (
          <Home
            season={s.id}
            manual={s.manual.split(" SHA256")[0]}
            cad={info.validation.registration?.state ?? "unverified"}
            bots={s.robots.length}
            locked={locked}
            lesson={!!info.lesson}
            progress={progress}
            imported={!!p.package}
            go={navigate}
            learn={(current, restart) => void startLesson(current, restart)}
            match={runMatch}
          />
        )}
        {page === "Test" && !info.lesson && <Workspace info={info} slot={slot} select={(i) => { select(i); path(s.robots[i].route); }} units={units} />}
        {page === "Test" &&
          info.lesson &&
          (frame.running ? (
            <p>Pause the simulation to compare settings.</p>
          ) : (
            <Experiment
              info={info}
              slot={slot}
              select={(i) => {
                select(i);
                path(s.robots[i].route);
              }}
              complete={() => comparedOnce(true)}
              units={units}
            />
          ))}

        {job.id === "project" && frame.running && (
          <p className="review">Pause the match to open, save or edit.</p>
        )}
        {page === "Overview" && (
          <>
            <p className="lead">A project is your robots, auto paths and settings for one season.</p>
            <ProjectShelf info={info} locked={locked} op={op} />
          </>
        )}
        {busy && (
          <>
            <p>Importing local files…</p>
            <progress />
            <button onClick={() => invoke("cancel")}>Cancel conversion</button>
          </>
        )}
        {page === "Library" && (
          <SeasonShelf
            info={info}
            locked={locked}
            op={op}
            drops={drops}
            ingest={(folder) => void ingest(folder)}
            refresh={() =>
              void call<Info>("info")
                .then(({ installed }) => setInfo((old) => old && { ...old, installed }))
                .catch(report)
            }
          />
        )}
        {page === "Season" && (
          <>
            <div className="card-head">
              <h3>
                {s.id} · {s.revision}
              </h3>
              <Tip label="About season edits">Changes stay in your project until you save them as a new season revision.</Tip>
              <span className="grow" />
              <button className="with-icon" onClick={() => showSeasonSheet("source")}>
                <Icon name="file" />
                Source
              </button>
            </div>
            <div className="coverage">
              <p className="actions-head">Rule coverage</p>
              <Bars
                title="Rule coverage"
                rows={[
                  { label: "Covered", value: info.validation.coverage.filter((c) => !c.review).length, tone: "ink" },
                  { label: "Needs review", value: info.validation.coverage.filter((c) => c.review).length, tone: "muted" },
                ]}
              />
              <div className="action-row">
                <button className="with-icon" onClick={() => showSeasonSheet("rules")}>
                  <Icon name="list" />
                  {info.validation.coverage.length} {info.validation.coverage.length === 1 ? "rule" : "rules"}
                </button>
                <button className="with-icon" disabled={busy} onClick={() => op("export_validation")}>
                  <Icon name="download" />
                  Export validation report…
                </button>
              </div>
            </div>
            <FieldEditor
              s={s}
              tags={info.tags?.tags ?? []}
              locked={locked || raw !== pretty(s)}
              draft={draft}
              set={setDraft}
              apply={(season) => apply({ season })}
            />
            {raw !== pretty(s) && (
              <p className="review">Apply or discard JSON edits before editing field objects.</p>
            )}
            <details>
              <summary>Edit as JSON</summary>
              <textarea
                aria-label="Season definition JSON"
                spellCheck={false}
                value={raw}
                disabled={locked}
                onChange={(e) => edit(e.target.value)}
              />
              <div className="action-row">
                <button
                  disabled={locked}
                  onClick={() => {
                    try {
                      apply({ season: JSON.parse(raw) });
                    } catch (e) {
                      report(e);
                    }
                  }}
                >
                  Validate & reset
                </button>
                <button
                  disabled={locked || raw === pretty(s)}
                  onClick={() => edit(pretty(s))}
                >
                  Discard JSON edits
                </button>
              </div>
            </details>
            {p.package && <NewRevision locked={locked} op={op} />}
            {p.package && (
              <Registration
                key={info.epoch}
                raw={pendingCad ? pretty(pendingCad) : raw}
                report={info.validation}
                preview={() =>
                  call(
                    "preview_registration",
                    pendingCad ? revise(s, pendingCad) : JSON.parse(raw),
                  )
                }
              />
            )}
            {info.validation.registration?.state === "aligned" && (
              <details key={"review-" + info.epoch}>
                <summary>Record human review</summary>
                <p>Export a dated review of the applied configuration. This leaves the installed draft unchanged. Repeat after edits.</p>
                <form onSubmit={(e) => {
                  e.preventDefault();
                  const fields = new FormData(e.currentTarget);
                  void op("export_validation", {
                    epoch: info.epoch,
                    reviewer: fields.get("reviewer"),
                    scope: fields.get("scope"),
                    confirmed: fields.has("confirmed"),
                  });
                }}>
                  <fieldset disabled={locked || !!draft || raw !== pretty(s)}>
                    <label>Reviewer<input name="reviewer" required maxLength={64} /></label>
                    <label>Cases checked, results and remaining limitations
                      <textarea name="scope" required maxLength={2048} />
                    </label>
                    <label><input type="checkbox" name="confirmed" required />
                      I checked the manual revision, field alignment and rule coverage for this scope.
                    </label>
                    <button>Export reviewed report…</button>
                  </fieldset>
                </form>
              </details>
            )}
            <Modal open={seasonSheet === "source"} close={() => showSeasonSheet(null)} title="Source and field" icon="file">
              <p>{s.manual}</p>
              <dl className="facts-list">
                <dt>Layout</dt>
                <dd>{s.variant}</dd>
                <dt>AprilTags</dt>
                <dd className="m">{info.tags?.tags.length ?? 0}</dd>
                <dt>Field</dt>
                <dd className="m">{s.field.map((a) => +a.toFixed(3)).join(" × ")} m</dd>
                <dt>Structures</dt>
                <dd className="m">{s.blocks.length}</dd>
                <dt>CAD rotation</dt>
                <dd className="m">{s.cad_rotation.map((a) => a.toFixed(3)).join(" / ")} rad</dd>
                <dt>CAD offset</dt>
                <dd className="m">{s.cad_offset.map((a) => +a.toFixed(3)).join(" / ")} m</dd>
              </dl>
              {p.package && <p className="note">CAD in meters · intrinsic XYZ rotation · Z up. Turn on Tags and CAD over the 3D field to inspect alignment.</p>}
            </Modal>
            <Modal open={seasonSheet === "rules"} close={() => showSeasonSheet(null)} title={`Rule coverage · ${info.validation.coverage.filter((c) => c.review).length} need review`} icon="list" size="large">
              <p>{info.validation.scope}</p>
              {info.validation.coverage.map((c) => (
                <article key={c.path}>
                  <strong>
                    {c.source} · {c.status}
                  </strong>
                  <p className={c.review ? "review" : ""}>
                    {c.severity.toUpperCase()} {c.required ? "· Required" : ""}{" "}
                    {c.review ? "· Review" : ""}
                  </p>
                  {c.builtin && <p>Built in · {c.builtin}</p>}
                  {c.unmapped && (
                    <p className="review">No implementation mapped</p>
                  )}
                  <p>{c.impact}</p>
                  {!!c.rules.length && (
                    <details>
                      <summary>Linked rules ({c.rules.length})</summary>
                      {c.rules.join(", ")}
                    </details>
                  )}
                </article>
              ))}
            </Modal>
          </>
        )}
        {page === "Robots" && (
          <Builder
            key={slot + "-" + info.epoch}
            season={s}
            slot={slot}
            select={(i) => {
              dirty.current = false;
              select(i);
              path(s.robots[i].route);
            }}
            locked={locked}
            units={units}
            setUnits={setUnits}
            apply={changeRobot}
            dirty={(d) => {
              dirty.current = d;
            }}
            command={call}
            load={(project) => void op("apply", project)}
          />
        )}
        {page === "Autos" && (
          <>
            <div className="card-head">
              <h3>Auto path</h3>
              <Tip label="How to draw a path">
                Drag the robot to where it starts. Click the field to add a point, drag points to move them, and pick what the robot does at each one. The path runs during Auto phases only.
              </Tip>
              <span className="grow" />
              <button className="icon-button" aria-label="Import & reset…" title="Import a path file (resets the match)" disabled={locked} onClick={() => op("read_route", { slot })}>
                <Icon name="upload" />
              </button>
              <button className="icon-button" aria-label="Export…" title="Export this path" disabled={locked || !route.length} onClick={() => op("write_route", { slot, route })}>
                <Icon name="download" />
              </button>
            </div>
            {robotSelect}
            <div className="stats">
              <Stat value={route.length} label={route.length === 1 ? "point" : "points"} />
              <Stat
                value={route
                  .reduce((time, w, i) => {
                    const [x, y] = i ? [route[i - 1].x, route[i - 1].y] : origin;
                    return time + Math.hypot(w.x - x, w.y - y) / w.speed + w.wait / 100;
                  }, 0)
                  .toFixed(2) + " s"}
                label="at least"
              />
            </div>
            <p className="note">The time leaves out acceleration and collisions.</p>
            {!s.phases.some((a) => a.control === "Auto") && (
              <button
                disabled={locked}
                onClick={() =>
                  apply({
                    season: {
                      ...s,
                      phases: [
                        {
                          id: "auto",
                          ticks: 1500,
                          control: "Auto",
                          active: "Both",
                          count_entries: true,
                        },
                        ...s.phases,
                      ],
                    },
                  })
                }
              >
                Add 15 s auto phase
              </button>
            )}
            <fieldset disabled={locked} className="route">
              <div className="wp">
                <div className="wp-head">
                  <span className="wp-n start" aria-hidden="true">
                    <Icon name="flag" size={12} />
                  </span>
                  <b>Start</b>
                  <small>or drag the robot on the field</small>
                </div>
                <div className="wp-fields">
                  {wp("x", "m", cell(origin[0], (v) => setStartDraft([v, origin[1], origin[2]]), "Start x"))}
                  {wp("y", "m", cell(origin[1], (v) => setStartDraft([origin[0], v, origin[2]]), "Start y"))}
                  {wp("heading", "°", cell(origin[2], (v) => setStartDraft([origin[0], origin[1], v]), "Start heading", deg))}
                </div>
              </div>
              {route.map((v, i) => {
                const put = (k: keyof Waypoint) => (n: number | string) =>
                  path(route.map((b, j) => (i === j ? { ...b, [k]: n } : b)));
                return (
                  <div className="wp" key={i}>
                    <div className="wp-head">
                      <span className="wp-n" aria-hidden="true">
                        {i + 1}
                      </span>
                      <b>Point {i + 1}</b>
                      <Select aria-label={`Point ${i + 1} action`} value={v.action} onValueChange={put("action")}>
                        <option value="Idle">Drive through</option>
                        <option value="Fire">Shoot</option>
                        <option value="Intake">Intake</option>
                        <option value="Place">Place</option>
                        <option value="Climb">Climb</option>
                      </Select>
                      <span className="grow" />
                      <button
                        className="icon-button"
                        aria-label={`Move point ${i + 1} earlier`}
                        title="Move earlier"
                        disabled={!i}
                        onClick={() => {
                          const a = route.slice();
                          a.splice(i, 1);
                          a.splice(i - 1, 0, v);
                          path(a);
                        }}
                      >
                        <Icon name="upload" />
                      </button>
                      <button
                        className="icon-button"
                        aria-label={`Remove point ${i + 1}`}
                        title="Remove"
                        onClick={() => path(route.filter((_, j) => i !== j))}
                      >
                        <Icon name="close" />
                      </button>
                    </div>
                    <div className="wp-fields">
                      {wp("x", "m", cell(v.x, put("x"), `Point ${i + 1} x`))}
                      {wp("y", "m", cell(v.y, put("y"), `Point ${i + 1} y`))}
                      {wp("heading", "°", cell(v.heading, put("heading"), `Point ${i + 1} heading`, deg))}
                      {wp("speed", "m/s", cell(v.speed, put("speed"), `Point ${i + 1} speed`))}
                      {wp("wait", "s", cell(v.wait, (n) => put("wait")(Math.max(0, Math.round(n))), `Point ${i + 1} wait`, 0.01))}
                    </div>
                  </div>
                );
              })}
              {!route.length && <p className="empty">No points yet. Click the field to add the first one.</p>}
              <div className="action-row sticky-foot">
                <button className="primary" disabled={!routeEdited} onClick={() => changeRobot({ route, start: origin })}>
                  Apply auto & reset
                </button>
                <button
                  disabled={!routeEdited}
                  onClick={() => {
                    path(r.route);
                    setStartDraft(undefined);
                  }}
                >
                  Discard edits
                </button>
              </div>
            </fieldset>
          </>
        )}
        {page === "Simulator" && (
          <>
            <div className="card">
              <div className="card-head">
                <h3>Who drives</h3>
                <Tip label="About drivers">You drive one robot; bots drive the rest. All bots runs the robots on their own. Changing the driver, mode or seed resets the run, and your input starts in Drive phases.</Tip>
              </div>
              <div className="slots" role="group" aria-label="Driver">
                <button className="chip all" aria-pressed={p.human === null} disabled={locked} onClick={() => p.human !== null && apply({ human: null })}>
                  All bots
                </button>
                {s.robots.map((a, i) => (
                  <button key={a.id} className={"chip n " + (a.side ? "red" : "blue")} aria-pressed={p.human === i} aria-label={"Driver " + a.id} disabled={locked} onClick={() => p.human !== i && apply({ human: i })}>
                    {a.id}
                  </button>
                ))}
              </div>
              <div className="segmented wide" role="group" aria-label="Mode">
                <button className={!p.sandbox ? "on" : ""} aria-pressed={!p.sandbox} disabled={locked} onClick={() => p.sandbox && apply({ sandbox: false })}>
                  <Icon name="flag" />
                  {s.robots.length === 6 ? "Match" : "Practice"}
                  <small>clock runs</small>
                </button>
                <button className={p.sandbox ? "on" : ""} aria-pressed={p.sandbox} disabled={locked} onClick={() => !p.sandbox && apply({ sandbox: true })}>
                  <Icon name="drive" />
                  Sandbox
                  <small>no clock</small>
                </button>
              </div>
              {p.sandbox && (
                <label>
                  Practice phase
                  <Select
                    value={p.practice_phase ?? ""}
                    disabled={locked}
                    onValueChange={(v) => apply({ practice_phase: v })}
                  >
                    {s.phases
                      .filter((x) => x.control === "Drive")
                      .map((x) => (
                        <option key={x.id}>{x.id}</option>
                      ))}
                  </Select>
                </label>
              )}
              {p.human !== null && (
                <label>
                  Steering
                  <Select release aria-label="Driving direction" value={driveFrame} onValueChange={setDriveFrame}>
                    <option value="Camera">Follows the camera ({movement.current.toLowerCase()})</option>
                    <option value="Field">Field relative</option>
                    <option value="Alliance">Alliance relative</option>
                    <option value="Robot">Robot relative</option>
                  </Select>
                </label>
              )}
            </div>
            {driver && (aimable || alignable) && (
              <div className="card">
                <div className="card-head">
                  <h3>Assists for {driver.id}</h3>
                  <Tip label="About assists">Auto aim turns the robot toward the goal when you shoot. Auto align steers a placing arm onto the open slot while you hold place. Each robot keeps its own setting; the default for both is on.</Tip>
                </div>
                <div className="action-row">
                  {aimable && <Switch icon="target" label="Auto aim" on={assists.aim(driver)} disabled={busy || f.done} set={(v) => assist("aim", v)} />}
                  {alignable && <Switch icon="align" label="Auto align" on={assists.align(driver)} disabled={busy || f.done} set={(v) => assist("align", v)} />}
                </div>
              </div>
            )}
            <div className="card">
              <div className="card-head">
                <h3>Robot</h3>
                <span className="grow" />
                {robotSelect}
              </div>
              <div className="stats">
                <Stat value={body.inventory.length} label="held" />
                <Stat value={show(Math.hypot(...body.pose.vel), "speed", units)} label="speed" />
                <Stat value={body.controller} label="control" />
              </div>
              {mechanismState(body, r.equipment?.spinup_ticks).length > 0 && (
                <p className="chips-line">{mechanismState(body, r.equipment?.spinup_ticks).join(" · ")}</p>
              )}
            </div>
            {pilot && driver && levels.length > 0 && (
              <div className="card">
                <div className="card-head">
                  <h3>Placing</h3>
                  <span className="m count">
                    {pilot.inventory.map((id) => pieces(s)[f.piece_types?.[id] ?? 0].id).join(", ") || "Empty"}
                  </span>
                </div>
                <label>
                  Placement level
                  <Select release
                    value={level == null ? "" : String(level)}
                    onValueChange={(v) => {
                      placement.current = v === "" ? null : Number(v);
                      showLevel(placement.current);
                    }}
                  >
                    <option value="">Highest available</option>
                    {levels.map(({ t, i }, k) => (
                      <option key={i} value={i}>
                        {hold(("level" + Math.min(k + 1, 4)) as Act)}{k >= 3 && levels.length > 4 ? " cycle" : ""} ·{" "}
                        {t.group ?? t.id} ·{" "}
                        {t.phase_points?.[s.phases[f.phase].id] ?? t.points} pts
                      </option>
                    ))}
                  </Select>
                </label>
                <p className="hint-line">
                  {pilot.station
                    ? "Engaging " + pilot.station
                    : ready.length
                      ? "Ready · " +
                        ready
                          .map((t) => (t.group ?? t.id) + " (" + hold(t.kind === "Climb" ? "climb" : "place") + ")")
                          .join(", ")
                      : f.ready_stations == null
                        ? "Driver control starts in Drive."
                        : pilot.inventory.length
                          ? "Drive near an open slot and hold " + hold("place") + (assists.align(driver) ? ". Auto align lines the robot up." : ". Auto align is off.")
                          : "Hold " + hold("intake") + " to collect a piece."}
                </p>
                {(s.stations ?? [])
                  .filter((t) => t.transfer_to && t.side === driver.side)
                  .map((t) => (
                    <p key={t.id} className="hint-line">
                      {hold("place")} · {t.piece_type} at {t.id} for {t.points} pts
                      {s.targets.some((a) => a.side === driver.side && a.piece_type === t.piece_type) ? " · " + hold("fire") + " to shoot" : ""}
                    </p>
                  ))}
              </div>
            )}
            {f.sources.length > 0 && (
              <div className="card">
                <div className="card-head">
                  <h3>Human players</h3>
                  <Tip label="About human players">
                    {s.sources?.some((x) => x.throw) && "Auto shoot throws during active phases. "}
                    Hold keeps pieces back; Dump releases them. {key("dump")} dumps the {s.robots[p.human ?? slot].side === 0 ? "blue" : "red"} reserve while you drive.
                  </Tip>
                </div>
                {f.sources.map((gate, i) => {
                  const source = s.sources![i];
                  return (
                    <div className="source" key={source.id}>
                      <strong className={source.side === 0 ? "blue-ink" : "red-ink"}>{source.id}</strong>
                      <Meter value={gate.remaining} max={source.stock || gate.remaining} label={source.id + " pieces left"} tone={source.side ? "red" : "blue"} />
                      <span className="m">
                        {gate.remaining}
                        {source.stock ? "/" + source.stock : " returned"}
                      </span>
                      {gate.blocked ? <span className="pill">Blocked</span> : !gate.enabled ? <span className="pill">Idle</span> : null}
                      {gate.remaining ? (
                        <Select release
                          aria-label={source.id + " human player"}
                          value={gate.mode}
                          disabled={busy || f.done}
                          onValueChange={(v) => {
                            void op("supply", {
                              epoch: info.epoch,
                              index: i,
                              mode: v,
                            });
                          }}
                        >
                          {source.throw && <option value="Auto">Auto shoot</option>}
                          <option value="Hold">Hold</option>
                          <option value="Dump">Dump</option>
                        </Select>
                      ) : (
                        <span className="pill">Empty</span>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
            <div className="tool-grid">
              <button className="tool" onClick={() => showControls(true)}>
                <Icon name={padReady ? "gamepad" : "keyboard"} size={20} />
                <b>Controller</b>
                <span>{padStatus}</span>
              </button>
              <button className="tool" onClick={() => tools.set("run")}>
                <Icon name="tools" size={20} />
                <b>Run settings</b>
                <span>Seed {p.seed}</span>
              </button>
              <button className="tool" onClick={() => tools.set("field")}>
                <Icon name="chart" size={20} />
                <b>Field state</b>
                <span>
                  {f.free} free · {f.pieces.length} pieces
                </span>
              </button>
              <button className="tool" onClick={() => tools.set("fix")}>
                <Icon name="build" size={20} />
                <b>Referee tools</b>
                <span>{p.sandbox ? "Spawn, return, correct" : "Return, correct"}</span>
              </button>
            </div>
            <Modal open={tools.open === "run"} close={() => tools.set(null)} title="Run settings" icon="tools" size="small">
              <form
                key={"seed-" + info.epoch}
                onSubmit={(e) => {
                  e.preventDefault();
                  apply({
                    seed: Number(new FormData(e.currentTarget).get("seed")),
                  });
                }}
              >
                <label>
                  <span>
                    Seed
                    <small>the same seed replays the same match</small>
                  </span>
                  <span className="row">
                    <input type="number" name="seed" min="0" max="4294967295" required defaultValue={p.seed} disabled={locked} />
                    <button disabled={locked}>Apply</button>
                  </span>
                </label>
              </form>
              {s.robots.length > 1 && (
                <button
                  disabled={locked}
                  onClick={() => {
                    tools.set(null);
                    apply({ season: { ...s, robots: [r] }, human: 0 });
                  }}
                >
                  Practice with {r.id} only
                </button>
              )}
              <p className="note">Applying either resets the run. Tick {f.tick} · {frame.late} late frames.</p>
            </Modal>
            <Modal open={tools.open === "field"} close={() => tools.set(null)} title="Field state" icon="chart">
              <div className="stats">
                <Stat value={f.free} label="free" />
                <Stat value={f.sources.reduce((n, g) => n + g.remaining, 0)} label="in chutes" />
                <Stat value={f.processing} label="processing" />
                <Stat value={f.queued} label="queued" />
                <Stat value={f.pieces.length} label="total" />
              </div>
              {!!s.extra_pieces?.length &&
                pieces(s).map((kind, i) => (
                  <p key={kind.id}>
                    <i className="swatch" style={{ background: pieceColor(i) }} /> {kind.id} ·{" "}
                    {body.inventory.filter((id) => f.piece_types?.[id] === i).length} held ·{" "}
                    {f.pieces.filter((v, id) => v && f.piece_types?.[id] === i).length} visible
                  </p>
                ))}
              {["Blue", "Red"].map((a, i) => (
                <p key={i}>
                  {a} · phase {f.active[i] ? "active" : "inactive"} · {f.entries[i]} credited entries
                </p>
              ))}
              {s.targets.map((t, i) =>
                f.active[t.side] && f.target_active?.[i] === false ? (
                  <p key={t.id}>{t.id} · disabled by rule</p>
                ) : f.grace_remaining[i] > 0 ? (
                  <p className="review" key={t.id}>
                    {t.id} · {(f.grace_remaining[i] / 100).toFixed(2)} s assessment remaining
                  </p>
                ) : null,
              )}
              <details>
                <summary>Telemetry for {r.id}</summary>
                <p>
                  {body.controller} {body.station} · {body.inventory.length} held
                </p>
                <p>
                  Ticks remaining · transfer {body.transfer_remaining} · intake {body.pickup_remaining} · shot {body.fire_remaining}
                  {[["spin-up wait", body.spinup_remaining], ["jam", body.jam_remaining], ["arm recovery", body.recovery_remaining]]
                    .filter(([, v]) => v != null)
                    .map(([k, v]) => ` · ${k} ${v}`)
                    .join("")}
                </p>
                {body.driver && <p>{driverState(body.driver, f.tick)}</p>}
                <p className="m">XYZ {body.pose.pos.map((n) => n.toFixed(2)).join(" / ")} m</p>
                <p className="m">
                  Speed {Math.hypot(...body.pose.vel).toFixed(2)} m/s · {body.pose.heading.toFixed(2)} rad
                </p>
                <p>
                  Waypoint {body.waypoint} of {r.route.length}
                  {r.route.length > 0 &&
                    " · " +
                      (body.auto.completed !== null ? "Completed in " + body.auto.completed / 100 + " s" : body.auto.timeout ? "Timed out" : "Incomplete") +
                      " · " +
                      body.auto.missed +
                      " missed actions" +
                      (body.auto.stalled ? " · stalled" : "")}
                </p>
              </details>
            </Modal>
            <Modal open={tools.open === "fix"} close={() => tools.set(null)} title="Referee tools" icon="build">
              {p.sandbox && !locked && (
                <details key={"spawn-" + info.epoch}>
                  <summary>Spawn a piece</summary>
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      const form = new FormData(e.currentTarget);
                      op("spawn", {
                        at: ["X", "Y", "Z"].map((k) => Number(form.get(k))),
                        kind: form.get("kind"),
                      });
                    }}
                  >
                    <label>
                      Type
                      <Select name="kind">
                        {pieces(s).map((kind) => (
                          <option key={kind.id}>{kind.id}</option>
                        ))}
                      </Select>
                    </label>
                    {["X", "Y", "Z"].map((key, i) => (
                      <label key={key}>
                        {key} (m)
                        <input name={key} type="number" step="any" required defaultValue={i === 2 ? 0.4 : s.field[i % 2] / 2} />
                      </label>
                    ))}
                    <button disabled={locked}>Spawn at XYZ</button>
                  </form>
                </details>
              )}
              {!!f.removable?.length && !f.done && (
                <details>
                  <summary>Dislodged piece</summary>
                  <p>Pause to return a seated piece to the field. Its score and occupancy will be updated.</p>
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      const station = Number(new FormData(e.currentTarget).get("station"));
                      void op("dislodge", { epoch: info.epoch, station });
                    }}
                  >
                    <label>
                      Occupied slot
                      <Select name="station" disabled={locked}>
                        {f.removable.map((j) => (
                          <option key={j} value={j}>
                            {s.stations![j].id}
                          </option>
                        ))}
                      </Select>
                    </label>
                    <button disabled={locked}>Return piece to field</button>
                  </form>
                </details>
              )}
              <details>
                <summary>Manual correction</summary>
                <p>Log before the final tick. Changes points only.</p>
                <label>
                  Alliance
                  <Select value={side} onValueChange={(v) => team(+v)}>
                    <option value={0}>Blue</option>
                    <option value={1}>Red</option>
                  </Select>
                </label>
                <label>
                  Points to add or remove
                  <input type="number" value={delta} onChange={(e) => points(+e.target.value)} />
                </label>
                <label>
                  Reason
                  <input placeholder="Required" value={reason} onChange={(e) => note(e.target.value)} />
                </label>
                <button
                  disabled={f.done || !reason.trim() || !delta}
                  onClick={() => {
                    op("adjust", { delta, side, reason });
                    note("");
                  }}
                >
                  Log correction
                </button>
              </details>
            </Modal>
          </>
        )}
        {page === "Results" && <Results p={p} f={f} events={events} counters={levels.length > 0 || !!s.stations?.some((t) => t.socket)} exportJson={() => void op("export")} />}
      </aside>
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
