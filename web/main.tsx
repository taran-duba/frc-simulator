import { controlNames } from "./controlNames";
import { Select } from "./Select";
import { Experiment } from "./Experiment";
import { Workspace } from "./ExperimentWorkspace";
import { Lesson, progressKey } from "./Lesson";
import { Registration } from "./Registration";
import { GameAdvice } from "./GameAdvice";
import { GameLibrary, gameName, gameOf, NewRevision } from "./GameLibrary";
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
  Feel,
  gamepadGate,
  pickPad,
  slowHeld,
  padReadout,
  controls,
  keyLabel,
  buttonLabel,
  levelHeld,
  levelIndex,
  readBindings,
  bindingKey,
} from "./controls";
import { Plan, Perspective } from "./Field";
import { Builder } from "./Builder";
import { CadWorkspace } from "./CadWorkspace";
import { lastOpen } from "./cadImport";
import { SoftPieces } from "./CadSoft";
import { Prototype } from "./Prototype";
import { Research } from "./Research";
import { session as benchSession } from "./benchSession";
import { BatterySwitch } from "./Battery";
import { DriverOverlay, DriveSigns, DriveStrip, driverCameras } from "./DriveHud";
import { RunSummary } from "./RunSummary";
import { merge } from "./robots";
import { Home } from "./Home";
import { Start, UsageSummary } from "./StartPanel";
import { began, finish, finished, firstForm, forget, pick, readStart, reopened, results, visit, writeStart } from "./start";
import { emptyForm, loadList, type Form } from "./experiments";
import { metrics } from "./metrics";
import { Results } from "./Results";
import { Bars, Icon, Keys, Meter, Modal, Stat, Switch, Tip, type IconName } from "./ui";
import { show } from "./units";
import { mechanismState } from "./fidelity";
import type { UnitSystem } from "./units";
import type { Frame, Info, Entry, Project, Robot, RunReport, Waypoint } from "./types";
import type { XYZ } from "./geometry";
import { openInstalled } from "./imported";
import { ask, ConfirmHost } from "./confirm";
import { FieldState, RefereeTools, RunSettings } from "./Sheets";
import { NumberCell } from "./Fields";
import { Crash } from "./Crash";
import "./style.css";
import "./ui.css";
import "./sheets.css";
const call = <T,>(op: string, data: unknown = null) =>
  invoke<T>("command", { op, data });
// Four jobs in the top bar; each owns the inspector pages listed with it. `tabs` are the pages
// shown as sub-tabs when that differs (Home is reached from the wordmark, not a tab).
const building = (page: string) => page === "Robots" || page === "Autos" || page === "Cad";
// These bring their own view and inspector in place of the field.
const standalone = (page: string) => page === "Cad" || page === "Prototype" || page === "Research";
const jobs: { id: string; label: string; icon: IconName; pages: string[]; tabs?: string[] }[] = [
  { id: "drive", label: "Drive", icon: "drive", pages: ["Home", "Simulator", "Results"], tabs: ["Simulator", "Results"] },
  { id: "build", label: "Build", icon: "build", pages: ["Robots", "Cad", "Autos"] },
  { id: "research", label: "Research", icon: "search", pages: ["Research"] },
  { id: "prototype", label: "Prototype", icon: "tools", pages: ["Prototype"] },
  { id: "compare", label: "Compare", icon: "compare", pages: ["Test"] },
  { id: "project", label: "Library", icon: "file", pages: ["Overview", "Season"] },
];
const labels: Record<string, string> = {
  Home: "Home",
  Simulator: "Setup",
  Results: "Results",
  Robots: "Robot",
  Cad: "From CAD",
  Research: "Research",
  Prototype: "Prototype",
  Autos: "Auto path",
  Test: "Compare",
  Overview: "Games & saves",
  Season: "Game rules",
};
type Edits = "robot" | "auto path" | "season" | "field";
/** Ops that load a fresh project over the page, with how the question about unapplied edits starts. */
const replacing: Record<string, string> = {
  reset: "Resetting",
  drive: "Starting to drive",
  open: "Opening this game",
  range: "Opening this game",
  load: "Opening this save",
  load_named: "Opening this save",
  read_project: "Opening a project",
  read_bundle: "Opening a project",
  read_route: "Importing a path resets the match and",
  new_revision: "Saving a new version",
};
const saving = ["save", "create_named", "replace_named", "write_project", "write_bundle"];
const unitKey = "fieldlab.units";
const themeKey = "fieldlab.theme";
const clock = (ticks: number) => {
  const t = Math.max(0, ticks) / 100;
  return Math.floor(t / 60) + ":" + (t % 60).toFixed(2).padStart(5, "0");
};
const pretty = (v: unknown) => JSON.stringify(v, null, 2);
function App() {
  const [info, setInfo] = useState<Info>(),
    [soft, softNotes] = useState<string[]>([]),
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
  const [notice, notify] = useState(""),
    [progress, step] = useState(
      () => Number(localStorage.getItem(progressKey)) || 0,
    ),
    [compared, comparedOnce] = useState(false),
    [didReset, markReset] = useState(false);
  const [start, track] = useState(readStart),
    [begin, setBegin] = useState<{ form: Form; at: number; saved: boolean } | null>(null);
  useEffect(() => writeStart(start), [start]);
  // Each page change counts the day, so an app left open overnight still counts the next one.
  useEffect(() => {
    track((s) => visit(s));
    // A comparison can finish while Compare is closed; Home then catches up from the saved list.
    if (page === "Home" && start.running)
      loadList((op, data = null) => call(op, data)).then(
        (rows) => track((s) => results(s, rows)),
        () => {},
      );
  }, [page]);
  // Setup changes since the last save or load; the saved question asks before replacing them.
  const unsaved = useRef(false);
  const dirty = useRef(false);
  const [saveName, setSaveName] = useState<string | null>(null);
  const panel = useRef<HTMLElement>(null);
  // Each page opens scrolled to the top, Build tabs included.
  // Braces matter: Chromium 150+ returns a promise from scrollTo, and React would call it as the cleanup.
  useEffect(() => {
    void panel.current?.scrollTo?.({ top: 0 });
  }, [page]);
  // Mirrors `dirty` for rendering: the Robot tab shows a dot while its edits are pending.
  const [robotDraft, setRobotDraft] = useState(false);
  const dropTarget = useRef<(paths: string[]) => void>(() => {});
  const cadDrop = useRef<((paths: string[]) => void) | null>(null);
  /** Names what has been edited but not applied yet. Set on every render once a project is open. */
  const pending = useRef<() => Edits[]>(() => []);
  function advance(n: number) {
    step(n);
    localStorage.setItem(progressKey, String(n));
  }
  const epoch = useRef(0);
  const [padStatus, showPad] = useState("");
  // Frames reach the 3D view through this, without a React update for each one.
  const live = useRef<Frame | undefined>(undefined);
  const driving = useRef(false);
  const [device, showDevice] = useState<"Keyboard" | "Gamepad">("Keyboard");
  const [lost, showLost] = useState<string | null>(null);
  const [driverView, setDriverView] = useState(false);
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
  const [theme, setTheme] = useState<"light" | "dark" | "system">(() => {
    try {
      const t = localStorage.getItem(themeKey);
      return t === "light" || t === "dark" ? t : "system";
    } catch {
      return "system";
    }
  });
  useEffect(() => {
    const q = matchMedia("(prefers-color-scheme: dark)");
    const apply = () => (document.documentElement.dataset.theme = theme === "system" ? (q.matches ? "dark" : "light") : theme);
    apply();
    try {
      if (theme === "system") localStorage.removeItem(themeKey);
      else localStorage.setItem(themeKey, theme);
    } catch {
      // Blocked storage only loses the preference.
    }
    if (theme !== "system") return;
    q.addEventListener("change", apply);
    return () => q.removeEventListener("change", apply);
  }, [theme]);
  function setUnits(u: UnitSystem) {
    setUnitState(u);
    try {
      localStorage.setItem(unitKey, u);
    } catch {
      // Blocked storage only loses the preference.
    }
  }
  useEffect(() => {
    if (!driverView) return;
    const leave = (e: KeyboardEvent) => e.key === "Escape" && setDriverView(false);
    window.addEventListener("keydown", leave);
    return () => window.removeEventListener("keydown", leave);
  }, [driverView]);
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
    markDirty(false);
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
    // An imported field opens as the real thing; the collision blocks fade behind it.
    mesh(!!v.project.package);
  }
  /** Asks before `what` drops unapplied edits; `own` names the edits it is applying. */
  async function dropsEdits(what: string, own?: Edits) {
    const lost = pending.current().filter((e) => e !== own);
    return (
      !lost.length ||
      ask(`${what} throws away the ${lost.join(" and ")} changes you haven't applied yet.`, {
        title: "Discard unapplied changes?",
        yes: "Discard changes",
        no: "Keep editing",
        danger: true,
      })
    );
  }
  /** `asked`: the person already agreed to lose unapplied edits. */
  async function op(name: string, data: unknown = null, asked = false) {
    if (!asked && name in replacing && !(await dropsEdits(replacing[name]))) return;
    if (saving.includes(name)) {
      const left = pending.current();
      if (
        left.length &&
        !(await ask(`The ${left.join(" and ")} changes you haven't applied yet won't be in it.`, {
          title: "Save without unapplied changes?",
          yes: "Save anyway",
          no: "Keep editing",
        }))
      )
        return;
    }
    try {
      fail("");
      notify("");
      const v = await call<Info>(name, data);
      if (name === "reset") markReset(true);
      if (name === "apply") unsaved.current = true;
      else if (["save", "create_named", "replace_named", "load_named", "load", "open", "range", "read_project", "read_bundle"].includes(name)) unsaved.current = false;
      const named = (data as { name?: string } | null)?.name;
      if (["create_named", "replace_named", "delete_named"].includes(name)) {
        setInfo(v);
        notify(name === "delete_named" ? `Deleted ${named}` : `Saved as ${named}`);
        if (name === "delete_named") setSaveName((old) => (old === named ? null : old));
        else setSaveName(named ?? null);
      } else if (name === "aim" || name === "align") {
        // Assists change one robot field in place; the run and any unapplied edits stay.
        setInfo(v);
        edit(pretty(v.project.season));
      } else if (v?.project) {
        init(
          v,
          ["apply", "read_route", "reset", "soft", "power"].includes(name) ? slot : undefined,
        );
        if (name === "soft") softNotes(v.soft_notes ?? []);
        // Another game has other pieces.
        else if (!["apply", "read_route", "reset", "power"].includes(name)) softNotes([]);
        // The top bar names the open save; loading anything else starts unnamed.
        if (name === "load_named") setSaveName(String(data));
        else if (name === "load") setSaveName("Quick save");
        else if (["open", "range", "read_project", "read_bundle", "ingest"].includes(name)) setSaveName(null);
      }
      if (name === "save") {
        setInfo(await call<Info>("info"));
        notify("Quick saved");
      }
      if (name === "export") notify("Results exported");
      if (name === "export_validation") notify("Validation report exported");
      // A project folder says so when a robot's CAD could not go along.
      if (name.startsWith("write_")) notify(typeof v === "string" ? v : "Saved locally");
    } catch (e) {
      report(e);
    }
  }
  /** An operation from a page with its own view: that page shows the error, so this one throws. */
  async function load(name: string, data: unknown) {
    const v = await call<Info>(name, data);
    // Take the new match's first frame along with it. Info without its frame shows the connecting
    // screen, which would close the page that asked and lose what it was doing.
    const input = { ...controls(new Set(), null, bindingRef.current), movement: movement.current, placement: null };
    const first = await invoke<Frame>("frame", { epoch: v.epoch, input, sample: null }).catch(() => undefined);
    if (first?.epoch === v.epoch) setFrame(first);
    init(v, slot);
    return v;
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
      // macOS sends no keyup for a key released while Command is held, which would leave it stuck down.
      if (e.metaKey) keys.clear();
      if (
        !focused ||
        document.hidden ||
        e.altKey ||
        e.metaKey ||
        e.ctrlKey ||
        (e.target instanceof HTMLButtonElement && e.code === "Space") ||
        (e.target instanceof HTMLInputElement && (e.target.type !== "checkbox" || e.code === "Space")) ||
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
    // A mouse click leaves focus on the button, where Space would press it again instead of shooting.
    const click = (e: MouseEvent) => {
      const at = e.detail && e.target instanceof Element ? e.target.closest("button:not([role=combobox]), input[type=checkbox]") : null;
      if (at instanceof HTMLElement && at.closest(".work")) at.blur();
    };
    window.addEventListener("click", click);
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
    let padIndex: number | null = null;
    let hadPad = false;
    let lastRead = performance.now();
    const feel = new Feel();
    let input: Record<string, unknown> = { ...controls(new Set(), null, bindingRef.current), movement: "Field", placement: null };
    /** Reads the controls and shapes them; the result goes with the next message to the engine. */
    function read() {
      let detected: Gamepad | undefined;
      let unavailable = false;
      const away = !focused || document.hidden;
      if (!away) {
        try {
          detected = pickPad(navigator.getGamepads?.() ?? [], padIndex, bindingRef.current.deadzone);
          padIndex = detected?.index ?? null;
        } catch {
          unavailable = true;
        }
      } else keys.clear();
      const b = bindingRef.current;
      const { pad, status } = gate(detected, b);
      showPad(away ? "Driver input paused while unfocused" : unavailable ? "Gamepad access unavailable" : status);
      if (pad) hadPad = true;
      showLost(
        away
          ? "Click the window to drive. Nothing is sent to the robot."
          : hadPad && !detected
            ? "Gamepad disconnected. Plug it back in, or drive with the keyboard."
            : hadPad && !pad
              ? "Let go of the sticks and buttons to use the gamepad."
              : null,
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
      if (keys.size) {
        showDevice("Keyboard");
        // Taking over on the keyboard answers the disconnect notice.
        if (!detected) hadPad = false;
      } else if (pad && Object.values(controls(keys, pad, b)).some(Boolean)) showDevice("Gamepad");
      const now = performance.now();
      const raw = controls(keys, pad, b);
      input = {
        ...feel.shape(raw, slowHeld(keys, pad, b), b.feel, (now - lastRead) / 1000),
        movement: movement.current,
        placement: placement.current,
      };
      lastRead = now;
    }
    let sent = "",
      sentAt = 0,
      sending = false;
    // While someone drives, the controls go to the engine by themselves as soon as they change,
    // and the frames below only have to be drawn.
    function send() {
      if (!alive) return;
      const quick = driving.current && !probe.active;
      if (quick) {
        read();
        const text = JSON.stringify(input),
          now = performance.now();
        if (!sending && (text !== sent || now - sentAt > 50)) {
          sent = text;
          sentAt = now;
          sending = true;
          invoke("drive_input", { input, epoch: epoch.current })
            .catch(report)
            .finally(() => (sending = false));
        }
      }
      setTimeout(send, quick ? 8 : 40);
    }
    let shownAt = 0;
    async function poll() {
      const quick = driving.current && !probe.active;
      if (!quick) read();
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
        if (alive && v.epoch === epoch.current) {
          live.current = v;
          const now = performance.now();
          if (!quick || !v.running || now - shownAt > 38) {
            shownAt = now;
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
          }
        }
      } catch (e) {
        report(e);
      }
      if (alive) setTimeout(poll, quick ? 12 : 38);
    }
    void poll();
    send();
    return () => {
      alive = false;
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("click", click);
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
  // The first score by a person driving. The ledger is read only until it happens.
  const driven = !start.done.score && !info?.lesson ? info?.project.human : null;
  useEffect(() => {
    if (driven == null || !frame?.snap.events || frame.epoch !== info?.epoch) return;
    let current = true;
    const { side } = info.project.season.robots[driven],
      { tick } = frame.snap;
    call<Entry[]>("events").then(
      (v) => current && metrics(v, driven, side, tick)["Direct points"] > 0 && track((s) => finish(s, "score")),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [driven, frame?.snap.events, info?.epoch]);
  if (!info || !frame || frame.epoch !== info.epoch)
    return <p>{error || "Connecting to simulation…"}</p>;
  const p = info.project,
    s = p.season,
    f = frame.snap,
    r = s.robots[slot],
    body = f.robots[slot],
    locked = frame.running || busy;
  dropTarget.current = (paths) =>
    page === "Cad"
      ? cadDrop.current?.(paths)
      : page !== "Overview"
      ? report("Open Library to drop a game, or From CAD under Build to drop a robot.")
      : locked
        ? report("Pause the match before importing a game.")
        : void ingest(false, false, paths);
  // Stick "up" follows what the driver sees: downfield behind the robot, the robot's nose in first person.
  movement.current =
    driveFrame !== "Camera"
      ? driveFrame
      : !three || camera === "orbit" || camera === "top"
        ? "Field"
        : camera.startsWith("first")
          ? "Robot"
          : "Alliance";
  const driver = p.human == null ? undefined : s.robots[p.human];
  driving.current = !!driver && frame.running;
  type Act = keyof typeof bindings.keys & keyof typeof bindings.buttons;
  const padReady = padStatus.startsWith("Gamepad ready");
  const hold = (a: Act) => (padReady ? buttonLabel(bindings.buttons[a]) : key(a));
  const hud = p.human == null ? null : { s, frame, human: p.human, units, device, lost };
  const summary = p.human !== null && (
    <RunSummary s={s} slot={p.human} epoch={info.epoch} tick={f.tick} running={frame.running} units={units} load={(slot) => call<RunReport>("run_report", { slot })} />
  );
  /** The whole window for driving, from the camera the driver used last. */
  function enterDriverView() {
    if (p.human === null) return;
    const [station] = driverCameras(s, p.human);
    if (!driverCameras(s, p.human).some(([id]) => id === camera)) setCamera(station[0]);
    setThree(true);
    setDriverView(true);
    (document.activeElement as HTMLElement | null)?.blur();
  }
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
    if (!(await dropsEdits("Starting a full match"))) return;
    if (
      f.tick &&
      !(await ask("Restart from the applied setup with all bots? This clears the current run.", {
        title: "Start a full match?",
        yes: "Restart with bots",
      }))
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
  /** Reports edits Compare would not see, and says whether there are any. Robot edits are asked about on leaving Build. */
  function pendingEdits() {
    const left = pending.current().some((e) => e !== "robot");
    if (left) report("Apply or revert pending field, definition and route edits before testing.");
    return left;
  }
  /** Opens Compare with a filled-in form. */
  function compare(form: Form, at: number, saved: boolean) {
    setBegin({ form, at, saved });
    go("Test");
  }
  /** Brings back the setup the saved question was asked about, then opens it. */
  async function resume() {
    const q = start.next;
    if (!q || pendingEdits()) return;
    const { project } = q.setup,
      { form, at } = reopened(q, units);
    try {
      if (pretty(project) !== pretty(p)) {
        if (
          unsaved.current &&
          !(await ask("This loads the robots and game the question was asked about. Changes you have not saved are lost.", {
            title: "Replace your current setup?",
            yes: "Load that setup",
            danger: true,
          }))
        )
          return;
        fail("");
        init(await call<Info>("apply", project), form.slot);
        setSaveName(null);
        unsaved.current = false;
      }
      select(form.slot);
      compare(form, at, true);
    } catch (e) {
      report(e);
    }
  }
  async function navigate(t: string) {
    if (page === t) return;
    // Robot edits stay pending while you move between the Build tabs; leaving Build asks.
    const withinBuild = building(page) && building(t);
    if (dirty.current && !withinBuild && !(await discardRobotEdits())) return;
    if (t === "Test" && pendingEdits()) return;
    if (!withinBuild) markDirty(false);
    setBegin(null);
    go(t);
    if (t === "Autos") setThree(false);
  }
  /** Asks before something throws away the Robot tab's unapplied edits. */
  function discardRobotEdits(what = "Leaving Build") {
    return ask(`${what} throws away the robot changes you haven't applied yet.`, {
      title: "Discard robot changes?",
      yes: "Discard changes",
      no: "Keep editing",
      danger: true,
    });
  }
  function markDirty(d: boolean) {
    dirty.current = d;
    setRobotDraft(d);
  }
  /** Applies a project change, asking first when edits other than `own` are pending. */
  async function apply(changes: Partial<Project>, own?: Edits) {
    if (!(await dropsEdits("Applying this restarts the match and", own))) return;
    void op("apply", { ...p, ...changes });
  }
  function changeRobot(patch: Partial<Robot>, own: Edits = "robot") {
    void apply({
      season: {
        ...s,
        // merge drops keys the patch sets to undefined, so a removed optional block is omitted.
        robots: s.robots.map((a, i) => (i === slot ? merge(a, patch) : a)),
      },
    }, own);
  }
  /** Rereads what the library lists; the setup being edited stays. */
  const refreshLibrary = () =>
    call<Info>("info")
      .then(({ installed, saves, quick }) => setInfo((old) => old && { ...old, installed, saves, quick }))
      .catch(report);
  async function ingest(folder: boolean, startup = false, paths?: string[], zip = false, sample = false) {
    setBusy(true);
    fail("");
    try {
      const name = await invoke<string>("ingest", { folder, zip, startup, paths, sample });
      setBusy(false);
      await openInstalled(name, { refresh: refreshLibrary, agrees: dropsEdits, open: (n) => op("open", n, true), notify });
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
  pending.current = () => [
    ...(dirty.current ? (["robot"] as const) : []),
    ...(routeEdited ? (["auto path"] as const) : []),
    ...(raw !== pretty(s) ? (["season"] as const) : []),
    ...(draft && draft.selection.kind !== "tags" && position(draft) && pretty(revise(s, draft)) !== pretty(s) ? (["field"] as const) : []),
  ];
  // One compact number box; `k` converts stored units to what the box shows.
  const cell = (value: number, set: (v: number) => void, label: string, k = 1) => (
    <NumberCell label={label} value={Math.round(value * k * 1000) / 1000} onChange={(v) => set(v / k)} />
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
    live: driver ? live : undefined,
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
    no3d: () => setThree(false),
    move:
      page === "Autos" && !locked
        ? (i: number, x: number, y: number) =>
            i < 0
              ? setStartDraft([x, y, origin[2]])
              : path(route.map((w, j) => (j === i ? { ...w, x, y } : w)))
        : undefined,
    turn:
      page === "Autos" && !locked
        ? (i: number, heading: number) =>
            i < 0
              ? setStartDraft([origin[0], origin[1], heading])
              : path(route.map((w, j) => (j === i ? { ...w, heading } : w)))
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
      onValueChange={async (v) => {
        if (
          (dirty.current || pretty(route) !== pretty(r.route)) &&
          !(await ask(`Switching robots throws away the unapplied changes for ${r.id}.`, {
            title: "Discard changes?",
            yes: "Discard changes",
            no: "Keep editing",
            danger: true,
          }))
        )
          return;
        markDirty(false);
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
  // Only list what this season and the driven robot can actually do.
  const hints = (() => {
    const e = driver?.equipment,
      arm = !!driver?.arm,
      stations = s.stations ?? [];
    const has = {
      fire: (e?.shooter ?? true) && s.targets.length > 0,
      intake: e?.intake ?? true,
      place: arm && (e?.place ?? true) && stations.some((t) => t.kind === "Place"),
      climb: arm && (e?.climb ?? true) && stations.some((t) => t.kind === "Climb"),
      dump: f.sources.some((g, i) => s.sources![i].side === driver?.side && g.mode === "Hold" && g.remaining > 0),
    };
    const all: [string[], string][] = [
      [padReady ? ["L"] : ["forward", "left", "back", "right"].map((a) => key(a as Act)), "move"],
      [padReady ? ["R"] : [key("turnLeft"), key("turnRight")], "turn"],
    ];
    const named = controlNames(s, driver);
    if (has.intake) all.push([[hold("intake")], named.intake]);
    if (has.fire) all.push([[hold("fire")], named.fire], [[hold("assist")], named.assist]);
    if (has.place && levels.length > 1)
      all.push([padReady ? ["D-pad"] : [key("level1"), key(("level" + Math.min(4, levels.length)) as Act)], "level"]);
    if (has.place) all.push([[hold("place")], named.place]);
    if (has.climb) all.push([[hold("climb")], named.climb]);
    if (has.dump) all.push([[hold("dump")], named.dump]);
    all.push([[hold("slow")], "slow"]);
    return all;
  })();
  const subtabs =
    tabs.length > 1 && page !== "Home" ? (
      <nav className="subtabs" aria-label={job.label}>
        {tabs.map((t) => (
          <button key={t} data-testid={"nav-" + t} aria-current={page === t ? "page" : undefined} onClick={() => navigate(t)}>
            {labels[t]}
            {t === "Robots" && robotDraft && (
              <i className="tab-dot" title="Unapplied robot changes" aria-label="(unapplied changes)" />
            )}
          </button>
        ))}
      </nav>
    ) : null;
  const tools = {
    open: toolsOpen,
    set: showTools,
  };
  const overlay = driverView && hud && page === "Simulator" ? hud : null;
  return (
    <main className={overlay ? "driving" : undefined}>
      <header className="top">
        <button className="brand" data-testid="nav-Home" aria-current={page === "Home" ? "page" : undefined} title="Home" disabled={locked && !info.lesson} onClick={() => navigate("Home")}>
          Fieldlab
        </button>
        <nav className="jobs" aria-label="Jobs">
          {jobs.slice(0, -1).map((j) => (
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
        <span className="theme" role="group" aria-label="Theme">
          {(["light", "dark", "system"] as const).map((t) => (
            <button key={t} data-testid={"theme-" + t} aria-pressed={theme === t} aria-label={t === "system" ? "Match system" : t[0].toUpperCase() + t.slice(1)} title={t === "system" ? "Match system" : t[0].toUpperCase() + t.slice(1)} onClick={() => setTheme(t)}>
              <Icon name={t === "light" ? "sun" : t === "dark" ? "moon" : "desktop"} />
            </button>
          ))}
        </span>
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
          title="Games and saves"
          aria-current={jobs[jobs.length - 1].pages.includes(page) ? "page" : undefined}
          onClick={() => navigate("Overview")}
        >
          <Icon name="flag" size={14} />
          <b>{gameName(p.package ? gameOf(p.package) : s.id)}</b>
          {saveName && <span className="m">{saveName}</span>}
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
      <section className="work" hidden={standalone(page)}>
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
            {p.package ? "An imported game draft." : "A made-up practice field, not an official game."} Review status: {info.validation.review_status ?? "review required"}. Rule coverage is under Library, Game rules.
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
            {(p.sandbox || !f.done ? (s.phases[f.phase].label ?? s.phases[f.phase].id) : "final").toUpperCase()} {clock(p.sandbox ? f.tick : f.remaining)}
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
              <option value="top">Whole field from above</option>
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
          {overlay && (
            <DriverOverlay
              {...overlay}
              camera={camera}
              setCamera={(c) => {
                setThree(true);
                setCamera(c);
              }}
              toggle={() => void op(frame.running ? "pause" : "run")}
              reset={() => void op("reset")}
              leave={() => setDriverView(false)}
            />
          )}
          {hud && <DriveSigns {...hud} />}
          {overlay && !frame.running && f.tick > 0 && <div className="hud-summary">{summary}</div>}
        </div>
        {hud && page === "Simulator" && <DriveStrip {...hud} full={!!overlay} />}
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
          {p.human !== null && page === "Simulator" && (
            <button className="with-icon" onClick={enterDriverView} title="Only the field and what a driver needs">
              <Icon name="desktop" />
              Driver view
            </button>
          )}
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
      {/* One panel per page, except the Build tabs share one so the robot draft survives a switch. */}
      <aside key={building(page) ? "build" : page} hidden={standalone(page)} ref={panel} className={page === "Test" ? "wide" : ""}>
        {subtabs}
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
            game={gameName(p.package ? gameOf(p.package) : s.id)}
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
            top={
              !info.lesson && (
                <Start
                  state={start}
                  here={{ form: emptyForm(slot), units, project: p }}
                  robot={r.id}
                  locked={locked}
                  open={(step) => (step === "compare" ? !pendingEdits() && compare(firstForm(slot), 2, false) : void navigate(step === "score" ? "Simulator" : "Robots"))}
                  pick={(q) => track((old) => pick(old, q))}
                  resume={() => void resume()}
                  hide={() => track((old) => ({ ...old, hidden: true }))}
                />
              )
            }
            foot={
              <>
                {start.hidden && !info.lesson && (
                  <button className="quiet" onClick={() => track((old) => ({ ...old, hidden: false }))}>
                    {finished(start) ? "Next question" : "Getting started"}
                  </button>
                )}
                <UsageSummary state={start} forget={() => track((old) => forget(old))} />
              </>
            }
          />
        )}
        {page === "Test" && !info.lesson && (
          <Workspace
            info={info}
            slot={slot}
            select={(i) => {
              select(i);
              path(s.robots[i].route);
            }}
            units={units}
            begin={begin}
            started={(run, form, saved) => track((old) => began(old, run, { form, units, project: p }, saved))}
            settled={(rows) => track((old) => results(old, rows))}
            onward={start.last && !start.next && !start.hidden ? () => void navigate("Home") : undefined}
          />
        )}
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
        {busy && (
          <>
            <p>Importing local files…</p>
            <progress />
            <button onClick={() => invoke("cancel")}>Cancel conversion</button>
          </>
        )}
        {page === "Overview" && (
          <GameLibrary
            info={info}
            locked={locked}
            busy={busy}
            op={op}
            drops={drops}
            ingest={(kind) => void ingest(kind === "folder", false, undefined, kind === "zip", kind === "rebuilt")}
            refresh={() => void refreshLibrary()}
          />
        )}
        {page === "Season" && (
          <>
            <div className="card-head">
              <h3>
                {gameName(p.package ? gameOf(p.package) : s.id)} <span className="m count">{s.revision}</span>
              </h3>
              <Tip label="About rule edits">Changes stay in your current setup until you save them as a new version of this game.</Tip>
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
            {info.validation.advice && (
              <div className="coverage">
                <p className="actions-head">
                  Advice{" "}
                  <Tip label="About advice">
                    Fieldlab reads the game's data and names things that load fine but often go wrong, such as a foul zone the bots were never told about. It cannot check the data against the manual.
                  </Tip>
                </p>
                <GameAdvice state={info.validation} />
              </div>
            )}
            <FieldEditor
              s={s}
              tags={info.tags?.tags ?? []}
              locked={locked || raw !== pretty(s)}
              draft={draft}
              set={setDraft}
              apply={(season) => apply({ season }, "field")}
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
                      void apply({ season: JSON.parse(raw) }, "season");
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
        {building(page) && (
          // Stays mounted on the Auto path tab so unapplied robot edits survive the switch.
          <div hidden={page !== "Robots"} className="builder-host">
          <Builder
            key={slot + "-" + info.epoch}
            season={s}
            slot={slot}
            select={(i) => {
              markDirty(false);
              select(i);
              path(s.robots[i].route);
            }}
            locked={locked}
            units={units}
            setUnits={setUnits}
            apply={(patch) => changeRobot(patch)}
            dirty={markDirty}
            command={call}
            saved={() => track((old) => finish(old, "build"))}
            load={(project) => void apply(project, "robot")}
            cad={{
              change: () => {
                if (r.cad) lastOpen.set(r.cad.id);
                void navigate("Cad");
              },
              clear: async () => {
                if (!dirty.current || (await discardRobotEdits("Taking the CAD off"))) await load("cad_clear", { slot }).catch(report);
              },
            }}
          />
          </div>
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
                value={route.some((w) => !(w.speed > 0)) ? "–" : route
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
                <button className="primary" disabled={!routeEdited} onClick={() => changeRobot({ route, start: origin }, "auto path")}>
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
              <SoftPieces on={!!s.soft_pieces} locked={locked} pieces={[s.piece, ...(s.extra_pieces ?? [])]} notes={soft} set={(enabled) => void op("soft", { enabled })} />
              {driver && <BatterySwitch r={driver} locked={locked} set={(on, charge) => void op("power", { slot: p.human, on, charge })} />}
            </div>
            {p.human !== null && !frame.running && f.tick > 0 && (
              <div className="card">
                <div className="card-head">
                  <h3>This run</h3>
                </div>
                {!overlay && summary}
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
                        {t.label ?? t.group ?? t.id} ·{" "}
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
                          .map((t) => (t.label ?? t.group ?? t.id) + " (" + hold(t.kind === "Climb" ? "climb" : "place") + ")")
                          .join(", ")
                      : f.ready_stations == null
                        ? "Driver control starts in Drive."
                        : pilot.inventory.length
                          ? "Drive near an open slot and hold " + hold("place") + ". Auto align lines the robot up."
                          : "Hold " + hold("intake") + " to collect a piece."}
                </p>
                {(s.stations ?? [])
                  .filter((t) => t.transfer_to && t.side === driver.side)
                  .map((t) => (
                    <p key={t.id} className="hint-line">
                      {hold("place")} · {t.piece_type} at {t.label ?? t.id} for {t.points} pts
                      {s.targets.some((a) => a.side === driver.side && a.piece_type === t.piece_type) ? " · " + hold("fire") + " to shoot" : ""}
                    </p>
                  ))}
              </div>
            )}
            {(f.sources.length > 0 || (s.buttons?.length ?? 0) > 0) && (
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
                      <strong className={source.side === 0 ? "blue-ink" : "red-ink"}>{source.label ?? source.id}</strong>
                      <Meter value={gate.remaining} max={source.stock || gate.remaining} label={(source.label ?? source.id) + " pieces left"} tone={source.side ? "red" : "blue"} />
                      <span className="m">
                        {gate.remaining}
                        {source.stock ? "/" + source.stock : " returned"}
                      </span>
                      {gate.blocked ? <span className="pill">Blocked</span> : !gate.enabled ? <span className="pill">Idle</span> : null}
                      {gate.remaining ? (
                        <Select release
                          aria-label={(source.label ?? source.id) + " human player"}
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
                {(s.buttons ?? []).map((button, i) => {
                  const state = f.buttons?.[i];
                  const name = button.label ?? button.id;
                  return (
                    <div className="source" key={button.id}>
                      <strong className={button.side === 0 ? "blue-ink" : "red-ink"}>{name}</strong>
                      <button
                        className="primary"
                        disabled={busy || f.done || !state?.ready}
                        title={state?.ready ? "Press " + name : name + " does nothing right now"}
                        onClick={() => void op("press", { epoch: info.epoch, index: i })}
                      >
                        Press
                      </button>
                      <Select
                        release
                        aria-label={name + " button"}
                        value={state?.auto === false ? "Manual" : "Auto"}
                        disabled={busy || f.done}
                        onValueChange={(v) => void op("button_mode", { epoch: info.epoch, index: i, auto: v === "Auto" })}
                      >
                        <option value="Auto">Auto press</option>
                        <option value="Manual">I press it</option>
                      </Select>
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
              <RunSettings
                key={"seed-" + info.epoch}
                seed={p.seed}
                tick={f.tick}
                late={frame.late}
                alone={s.robots.length > 1 ? r.id : null}
                locked={locked}
                apply={(seed) => void apply({ seed })}
                practiceAlone={() => {
                  tools.set(null);
                  void apply({ season: { ...s, robots: [r] }, human: 0 });
                }}
              />
            </Modal>
            <Modal open={tools.open === "field"} close={() => tools.set(null)} title="Field state" icon="chart" size="large">
              <FieldState s={s} f={f} slot={slot} />
            </Modal>
            <Modal open={tools.open === "fix"} close={() => tools.set(null)} title="Referee tools" icon="build">
              <RefereeTools s={s} f={f} sandbox={p.sandbox} locked={locked} epoch={info.epoch} op={op} />
            </Modal>
          </>
        )}
        {page === "Results" && <Results p={p} f={f} events={events} counters={levels.length > 0 || !!s.stations?.some((t) => t.socket)} exportJson={() => void op("export")} />}
      </aside>
      {page === "Cad" && (
        <CadWorkspace
          info={info}
          slot={slot}
          locked={locked}
          units={units}
          tabs={subtabs}
          command={call}
          load={load}
          leave={() => (dirty.current ? discardRobotEdits("Applying the CAD") : Promise.resolve(true))}
          drop={cadDrop}
          toPrototype={() => go("Prototype")}
          drive={(k) => {
            setThree(true);
            go("Simulator");
            void op("drive", { slot: k, phase: p.practice_phase });
          }}
          tune={(k) => {
            select(k);
            path(s.robots[k].route);
            go("Robots");
          }}
        />
      )}
      {page === "Research" && (
        <Research
          season={s}
          tryIt={async (bench) => {
            if (benchSession.unsaved && !(await ask("Opening this mechanism throws away the sketch on the Prototype page.", { title: "Discard changes?", yes: "Discard changes", no: "Keep editing", danger: true }))) return;
            await benchSession.open(call, s.id);
            benchSession.begin(bench);
            go("Prototype");
          }}
        />
      )}
      {page === "Prototype" && (
        <Prototype info={info} slot={slot} locked={locked} units={units} command={call} load={load} toCad={() => go("Cad")} />
      )}
    </main>
  );
}
createRoot(document.getElementById("root")!).render(
  <Crash>
    <App />
    <ConfirmHost />
  </Crash>,
);
