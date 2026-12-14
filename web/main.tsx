import { Experiment } from "./Experiment";
import { Lesson, progressKey } from "./Lesson";
import { Registration } from "./Registration";
import { metrics, fmt } from "./metrics";
import { ProjectShelf } from "./ProjectShelf";
import { FieldEditor } from "./FieldEditor";
import { pieces, position, revise, type Edit } from "./fieldEdit";
import { probe } from "./benchmark";
import { useState, useRef, useEffect } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { ControlsDialog } from "./BindingsEditor";
import {
  gamepadGate,
  padReadout,
  controls,
  keyLabel,
  readBindings,
  bindingKey,
} from "./controls";
import { Plan, Perspective, pieceColor } from "./Field";
import type { Frame, Info, Entry, Project, Waypoint } from "./types";
import "./style.css";
const call = <T,>(op: string, data: unknown = null) =>
  invoke<T>("command", { op, data });
const labels: Record<string, string> = {
  Home: "Home",
  Overview: "Projects",
  Season: "Seasons",
  Robots: "Robots",
  Autos: "Autos",
  Simulator: "Simulate",
  Results: "Results",
  Test: "Test a robot",
};
const tabs = Object.keys(labels);
const pretty = (v: unknown) => JSON.stringify(v, null, 2);
function App() {
  const [info, setInfo] = useState<Info>(),
    [frame, setFrame] = useState<Frame>(),
    [error, fail] = useState(""),
    [busy, setBusy] = useState(false);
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
  function advance(n: number) {
    step(n);
    localStorage.setItem(progressKey, String(n));
  }
  const epoch = useRef(0);
  const [padStatus, showPad] = useState("");
  const readout = useRef<HTMLParagraphElement>(null);
  const placement = useRef<number | null>(null);
  const movement = useRef("Field");
  const [bindings, configure] = useState(readBindings);
  const [controlsOpen, showControls] = useState(false);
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
        (s, i) => s.side === side && frame.snap.sources[i].remaining > 0,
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
      } else if (name === "aim") {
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
        e.target instanceof HTMLSelectElement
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
        const text = detected ? padReadout(detected, b) : "";
        if (readout.current.textContent !== text)
          readout.current.textContent = text;
      }
      const pressed = !!pad?.buttons[b.buttons.dump]?.pressed;
      if (pressed && !lastDump) dump.current();
      lastDump = pressed;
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
  const driver = p.human == null ? undefined : s.robots[p.human];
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
  );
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
  function changeRobot(patch: object) {
    apply({
      season: {
        ...s,
        robots: s.robots.map((a, i) => (i === slot ? { ...a, ...patch } : a)),
      },
    });
  }
  async function ingest(folder: boolean, startup = false) {
    setBusy(true);
    fail("");
    try {
      const name = await invoke<string>("ingest", { folder, startup });
      await op("open", name);
    } catch (e) {
      report(
        String(e).includes("Cancelled")
          ? "Import cancelled. Your setup is unchanged."
          : String(e) +
              " Check the source files, layout variant and revision in Seasons.",
      );
    } finally {
      setBusy(false);
    }
  }
  const pendingCad =
    raw === pretty(s) && draft?.selection.kind === "cad" ? draft : undefined;
  const fieldEdit =
    page === "Season" && !locked && raw === pretty(s) ? draft : undefined;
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
    onError: report,
    move:
      page === "Autos" && !locked
        ? (i: number, x: number, y: number) =>
            path(route.map((w, j) => (j === i ? { ...w, x, y } : w)))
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
  const robotSelect = (
    <select
      aria-label="Inspected robot"
      value={slot}
      onChange={(e) => {
        if (
          (dirty.current || pretty(route) !== pretty(r.route)) &&
          !confirm("Discard unapplied edits for this robot?")
        )
          return;
        dirty.current = false;
        const i = +e.target.value;
        select(i);
        e.target.blur();
        path(s.robots[i].route);
      }}
    >
      {s.robots.map((a, i) => (
        <option value={i} key={i}>
          {a.id} · {a.profile.drive}
        </option>
      ))}
    </select>
  );
  return (
    <main>
      <nav>
        <h2>Fieldlab</h2>
        {tabs.map((t) => (
          <button
            key={t}
            data-testid={"nav-" + t}
            aria-current={page === t ? "page" : undefined}
            className={page === t ? "on" : ""}
            onClick={() => navigate(t)}
          >
            {labels[t]}
          </button>
        ))}
        <div className="grow" />
        <button
          data-testid="nav-controls"
          aria-haspopup="dialog"
          onClick={() => showControls(true)}
        >
          Controls
        </button>
        <button
          disabled={locked && !info.lesson}
          onClick={() =>
            info.lesson
              ? void op("end_lesson").then(() => go("Home"))
              : navigate("Home")
          }
        >
          {info.lesson ? "Exit lesson" : "Help / Learn"}
        </button>
      </nav>
      <ControlsDialog
        open={controlsOpen}
        close={() => showControls(false)}
        value={bindings}
        locked={frame.running}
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
      <section>
        <header>
          <h1>
            {s.id} / {s.revision}
          </h1>
          {info.benchmark && <b>Benchmark</b>}
          <span className="badge">
            {p.package ? "Imported draft" : "Synthetic exercise"} ·{" "}
            {info.validation.review_status ?? "Review required"}
          </span>
          <div className="grow" />
          <button disabled={busy || info.lesson} onClick={() => op("save")}>
            Save project
          </button>
        </header>
        {notice && (
          <div
            className="alert success"
            role="status"
            onClick={() => notify("")}
          >
            {notice} ×
          </div>
        )}
        {f.fault && <div className="alert">{f.fault}</div>}
        {error && (
          <div className="alert" role="alert" onClick={() => fail("")}>
            {error} ×
          </div>
        )}
        <div className="row">
          <strong>
            {f.done ? "Complete" : frame.running ? "Running" : "Paused"} ·{" "}
            {p.sandbox
              ? "Sandbox"
              : s.robots.length === 6
                ? "Match"
                : "Practice"}
          </strong>{" "}
          · Inspecting {r.id} ·{" "}
          {p.human === null ? "All bots" : "Driving " + s.robots[p.human].id}
          <div className="grow" />
          {s.targets.length > 0 &&
            "Active goals · " +
              (["Blue", "Red"].filter((_, i) => f.active[i]).join(" + ") ||
                "none")}
        </div>
        {(raw !== pretty(s) || pretty(route) !== pretty(r.route)) && (
          <p className="review">
            Unapplied {raw !== pretty(s) ? "definition" : "route"} edits. Apply
            or discard them before restarting or saving.
          </p>
        )}
        <div className="score">
          <b>BLUE {f.score[0]}</b>
          <div>
            {p.sandbox
              ? s.phases[f.phase].id.toUpperCase()
              : f.done
                ? "FINAL"
                : s.phases[f.phase].id.toUpperCase()}{" "}
            · {((p.sandbox ? f.tick : f.remaining) / 100).toFixed(2)} s
          </div>
          <b>RED {f.score[1]}</b>
        </div>
        <div className="row">
          <button
            className={!three ? "on" : ""}
            onClick={() => setThree(false)}
          >
            2D
          </button>
          <button className={three ? "on" : ""} onClick={() => setThree(true)}>
            3D
          </button>
          {three && (
            <select
              aria-label="3D camera"
              value={camera}
              onChange={(e) => {
                setCamera(e.target.value);
                e.target.blur();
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
            </select>
          )}
          <button
            onClick={() => {
              setCamera("orbit");
              home(reset + 1);
            }}
          >
            Recenter
          </button>
          <div className="grow" />
          <label>
            <input
              type="checkbox"
              checked={blocks}
              onChange={() => block(!blocks)}
            />
            Structures
          </label>
          <label>
            <input
              type="checkbox"
              checked={zones}
              onChange={() => zone(!zones)}
            />
            Goals
          </label>
          {info.tags && (
            <label>
              <input
                type="checkbox"
                checked={tags}
                onChange={() => tag(!tags)}
              />
              Tags
            </label>
          )}
          {p.package && three && (
            <label>
              <input
                type="checkbox"
                checked={cad}
                onChange={() => mesh(!cad)}
              />
              STEP
            </label>
          )}
        </div>
        <div className="stage">
          {three ? (
            <Perspective key={info.epoch + "-" + reset} {...view} />
          ) : (
            <Plan key={info.epoch + "-" + reset} {...view} />
          )}
        </div>
        <div className="row">
          <button
            className="primary"
            disabled={busy || f.done}
            onClick={() => op(frame.running ? "pause" : "run")}
          >
            {frame.running ? "Pause" : p.human === null ? "Run bots" : "Run"}
          </button>
          {page === "Simulator" &&
            !frame.running &&
            f.tick === 0 &&
            s.phases.some((x) => x.control === "Drive") && (
              <button
                className="primary"
                disabled={busy}
                onClick={() => op("drive", { slot, phase: p.practice_phase })}
              >
                Drive {r.id} now
              </button>
            )}
          <button disabled={locked || f.done} onClick={() => op("step")}>
            Step
          </button>
          <button disabled={locked} onClick={() => op("reset")}>
            Reset
          </button>
          <select
            value={frame.speed}
            onChange={(e) => {
              void op("speed", +e.target.value);
              e.target.blur();
            }}
          >
            {[0.5, 1, 2].map((x) => (
              <option key={x} value={x}>
                {x}×
              </option>
            ))}
          </select>
          <div className="grow" />
          Tick {f.tick} · {frame.late} overruns
        </div>
        <p>
          {p.human === null
            ? "All bots"
            : s.robots[p.human].id +
              " · " +
              f.robots[p.human].controller +
              " · " +
              f.robots[p.human].inventory.length +
              " held"}{" "}
          ·{" "}
          {["forward", "left", "back", "right"]
            .map((a) => key(a as keyof typeof bindings.keys))
            .join(" ")}{" "}
          move · {key("turnLeft")}/{key("turnRight")} turn · {key("fire")} or{" "}
          {key("alternate")} shoot · {key("intake")} intake
          <br />
          {key("climb")} climb ·{" "}
          {s.sources?.length ? key("dump") + " dump · " : null}
          {key("place")} place · Hold {key("assist")} for positioning assist
        </p>
      </section>
      <aside key={page} className={page === "Test" ? "wide" : ""}>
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
          <>
            <h2>What do you want to try?</h2>
            {!info.lesson && (
              <>
                <button
                  className="primary"
                  disabled={locked}
                  onClick={() => startLesson()}
                >
                  {progress ? "Resume lesson" : "Learn the simulator"}
                </button>
                <p>
                  Practice on a temporary offline range. Return to this setup at
                  any time.
                </p>
                {progress > 0 && (
                  <button
                    disabled={locked}
                    onClick={() => startLesson(false, true)}
                  >
                    Restart lesson
                  </button>
                )}
                {p.package && (
                  <button disabled={locked} onClick={() => startLesson(true)}>
                    Learn on {s.id}
                  </button>
                )}
              </>
            )}
            <button onClick={() => navigate("Test")}>Test a robot</button>
            <p>
              Change one setting and compare scoring throughput with the same
              seed.
            </p>
            <button disabled={locked} onClick={runMatch}>
              Run a match
            </button>
            <p>
              Start a timed run with {s.robots.length} bots. Inspect scores and
              missed actions in Results.
            </p>
            <h3>Field setup</h3>
            <p>
              {s.manual.split(" SHA256")[0]} · CAD{" "}
              {info.validation.registration?.state ?? "unverified"}
            </p>
            <button disabled={locked} onClick={() => go("Season")}>
              Import season
            </button>
            <button onClick={() => go("Overview")}>
              Open a project or installed season
            </button>
            <p>
              For a new game, give the external agent kit/AGENT_PROMPT.md and
              the official files listed in docs/KICKOFF.md.
            </p>
          </>
        )}
        {page === "Test" &&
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
            />
          ))}

        {page === "Overview" && (
          <>
            <h3>Local projects</h3>
            <ProjectShelf info={info} locked={locked} op={op} />
            <button disabled={locked} onClick={() => op("read_bundle")}>
              Open project folder…
            </button>
            <button disabled={locked} onClick={() => op("write_bundle")}>
              Export portable folder…
            </button>
            <p>
              Portable folders include the installed season's processed mesh and
              tags. Only share assets you have permission to redistribute. JSON
              copies need that season installed separately.
            </p>
            <button disabled={locked} onClick={() => op("read_project")}>
              Open project file…
            </button>
            <button disabled={locked} onClick={() => op("write_project")}>
              Save a copy…
            </button>
            <button
              disabled={locked || !info.hasSave}
              onClick={() => op("load")}
            >
              Load saved project
            </button>
            <p>
              Save project replaces the quick-save slot. Opening a draft
              discards unsaved changes.
            </p>
            <h3>Season library</h3>
            <button
              disabled={locked}
              onClick={async () => {
                try {
                  const { installed } = await call<Info>("info");
                  setInfo((old) => old && { ...old, installed });
                  notify("Season list refreshed");
                } catch (e) {
                  report(e);
                }
              }}
            >
              Refresh seasons
            </button>
            <button disabled={locked} onClick={() => op("range")}>
              Synthetic range
            </button>
            {info.installed.map((name) => (
              <button
                key={name}
                disabled={locked}
                onClick={() => op("open", name)}
              >
                {name}
              </button>
            ))}
            <button disabled={locked} onClick={() => ingest(true)}>
              Install package…
            </button>
          </>
        )}
        {busy && (
          <>
            <p>Importing local files…</p>
            <progress />
            <button onClick={() => invoke("cancel")}>Cancel conversion</button>
          </>
        )}
        {page === "Season" && (
          <>
            <h3>Season import</h3>
            <button disabled={locked} onClick={() => ingest(false)}>
              STEP + definition + tags…
            </button>
            <p>{s.manual}</p>
            <p>
              {s.variant} · {info.tags?.tags.length ?? 0} tags
            </p>
            {p.package && (
              <p>
                CAD in meters · intrinsic XYZ rotation · Z up. Turn on Tags and
                3D STEP above to inspect alignment.
              </p>
            )}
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
            <FieldEditor
              s={s}
              tags={info.tags?.tags ?? []}
              locked={locked || raw !== pretty(s)}
              draft={draft}
              set={setDraft}
              apply={(season) => apply({ season })}
            />
            {raw !== pretty(s) && (
              <p>Apply or discard JSON edits before editing field objects.</p>
            )}
            <details>
              <summary>Definition editor</summary>
              <button
                disabled={locked || raw === pretty(s)}
                onClick={() => edit(pretty(s))}
              >
                Discard JSON edits
              </button>
              <textarea
                spellCheck={false}
                value={raw}
                disabled={locked}
                onChange={(e) => edit(e.target.value)}
              />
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
            </details>
            <p>
              Field {s.field.join(" × ")} m · {s.blocks.length} blocks
            </p>
            <p>
              CAD rotation {s.cad_rotation.map((a) => a.toFixed(3)).join(" / ")}{" "}
              rad · offset {s.cad_offset.join(" / ")} m
            </p>
            <h3>Rule coverage</h3>
            <p>{info.validation.scope}</p>
            <button disabled={busy} onClick={() => op("export_validation")}>
              Export validation report…
            </button>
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
          </>
        )}
        {page === "Robots" && (
          <>
            <h3>Robot setup</h3>
            {robotSelect}
            <p>
              Estimated parameters in m, kg, rad and ticks. Applying resets the
              world. Speed limits travel, acceleration changes how quickly you
              reach it. Intake width sets capture span. Launch speed and angle
              set the arc. Mass and center of mass affect contacts and tipping.
              Each tick is 0.01 s.
            </p>
            <form
              onChange={() => {
                dirty.current = true;
              }}
              key={slot + "-" + info.epoch}
              onSubmit={(e) => {
                e.preventDefault();
                const form = new FormData(e.currentTarget);
                const profile = Object.fromEntries(
                  Object.entries({
                    ...r.profile,
                    com: r.profile.com ?? [0, 0, 0],
                  }).map(([k, v]) => [
                    k,
                    Array.isArray(v)
                      ? v.map((_, i) => Number(form.get(k + i)))
                      : k === "drive"
                        ? form.get(k)
                        : Number(form.get(k)),
                  ]),
                );
                changeRobot({
                  profile,
                  auto_aim: form.has("shooter") ? r.auto_aim : false,
                  equipment: {
                    intake: form.has("collect"),
                    shooter: form.has("shooter"),
                    place: form.has("arm") && form.has("place"),
                    climb: form.has("arm") && form.has("climb"),
                    intake_edge: form.get("intake_edge"),
                    intake_height: form.get("intake_height")
                      ? Number(form.get("intake_height"))
                      : null,
                    intake_width: form.get("intake_width")
                      ? Number(form.get("intake_width"))
                      : null,
                    transfer_ticks: Number(form.get("transfer_ticks")),
                    elevation_spread: Number(form.get("elevation_spread")),
                  },
                  ...(s.extra_pieces?.length
                    ? {
                        allowed_pieces: form.getAll("allowed"),
                        preload_type: form.get("preload_type"),
                      }
                    : {}),
                  bot: form.get("role")
                    ? {
                        role: form.get("role"),
                        speed_scale: Number(form.get("speed_scale")),
                        reaction_ticks: Number(form.get("reaction_ticks")),
                        steering_noise: Number(form.get("steering_noise")),
                      }
                    : null,
                  arm: form.has("arm")
                    ? {
                        reach: Number(form.get("reach")),
                        height: Number(form.get("height")),
                        ticks: Number(form.get("ticks")),
                        lift: Number(form.get("lift")),
                      }
                    : null,
                  start: r.start.map((_, i) => Number(form.get("start" + i))),
                  preload: Number(form.get("preload")),
                });
              }}
            >
              <fieldset disabled={locked}>
                <label>
                  Bot role
                  <select name="role" defaultValue={r.bot?.role ?? ""}>
                    <option value="">Basic collector</option>
                    <option>Scorer</option>
                    <option>Defender</option>
                    <option>Hybrid</option>
                  </select>
                </label>
                {!!s.extra_pieces?.length && (
                  <details open>
                    <summary>Allowed pieces</summary>
                    {pieces(s).map((kind, i) => (
                      <label key={kind.id} style={{ color: pieceColor(i) }}>
                        {kind.id}
                        <input
                          type="checkbox"
                          name="allowed"
                          value={kind.id}
                          defaultChecked={(
                            r.allowed_pieces ?? [s.piece.id]
                          ).includes(kind.id)}
                        />
                      </label>
                    ))}
                    <label>
                      Preload type
                      <select
                        name="preload_type"
                        defaultValue={r.preload_type ?? s.piece.id}
                      >
                        {pieces(s).map((kind) => (
                          <option key={kind.id}>{kind.id}</option>
                        ))}
                      </select>
                    </label>
                  </details>
                )}
                <details open={!!r.bot}>
                  <summary>Role tuning</summary>
                  <p>
                    Hybrid defends while scoring is inactive. Basic collectors
                    ignore these settings.
                  </p>
                  <label>
                    Speed fraction
                    <input
                      type="number"
                      name="speed_scale"
                      step="any"
                      min=".1"
                      max="1"
                      required
                      defaultValue={r.bot?.speed_scale ?? 1}
                    />
                  </label>
                  <label>
                    Reaction ticks
                    <input
                      type="number"
                      name="reaction_ticks"
                      min="1"
                      max="50"
                      required
                      defaultValue={r.bot?.reaction_ticks ?? 5}
                    />
                  </label>
                  <label>
                    Steering error
                    <input
                      type="number"
                      name="steering_noise"
                      min="0"
                      max=".25"
                      step="any"
                      required
                      defaultValue={r.bot?.steering_noise ?? 0}
                    />
                  </label>
                </details>
                <details open>
                  <summary>Mechanisms</summary>
                  <label>
                    Intake enabled
                    <input
                      type="checkbox"
                      name="collect"
                      defaultChecked={r.equipment?.intake ?? true}
                    />
                  </label>
                  <label>
                    Intake edge
                    <select
                      name="intake_edge"
                      defaultValue={r.equipment?.intake_edge ?? "Front"}
                    >
                      <option>Front</option>
                      <option>Rear</option>
                      <option>Left</option>
                      <option>Right</option>
                    </select>
                  </label>
                  <label>
                    Width in m
                    <input
                      type="number"
                      name="intake_width"
                      min="0.001"
                      step="any"
                      placeholder="Full"
                      defaultValue={r.equipment?.intake_width ?? ""}
                    />
                  </label>
                  <label>
                    Pickup center height in m
                    <input
                      name="intake_height"
                      type="number"
                      step="any"
                      min="0.001"
                      defaultValue={r.equipment?.intake_height ?? ""}
                      placeholder="Ground only"
                    />
                  </label>
                  <label>
                    Transfer ticks
                    <input
                      type="number"
                      name="transfer_ticks"
                      min="0"
                      max="6000"
                      required
                      defaultValue={r.equipment?.transfer_ticks ?? 0}
                    />
                  </label>
                  <label>
                    Shooter enabled
                    <input
                      type="checkbox"
                      name="shooter"
                      defaultChecked={r.equipment?.shooter ?? true}
                    />
                  </label>
                  <label>
                    Spread ±rad
                    <input
                      type="number"
                      name="elevation_spread"
                      min="0"
                      max=".25"
                      step="any"
                      required
                      defaultValue={r.equipment?.elevation_spread ?? 0}
                    />
                  </label>
                  <p>
                    Disabling the shooter clears auto aim. Remove incompatible
                    route actions before applying.
                  </p>
                </details>
                <label>
                  Arm installed
                  <input type="checkbox" name="arm" defaultChecked={!!r.arm} />
                </label>
                <p>With arm installed</p>
                <label>
                  Placement
                  <input
                    type="checkbox"
                    name="place"
                    defaultChecked={!r.arm || r.equipment?.place !== false}
                  />
                </label>
                <label>
                  Climb
                  <input
                    type="checkbox"
                    name="climb"
                    defaultChecked={!r.arm || r.equipment?.climb !== false}
                  />
                </label>
                {Object.entries(
                  r.arm ?? { reach: 0.75, height: 1, lift: 0.4, ticks: 150 },
                ).map(([k, v]) => (
                  <label key={k}>
                    {k}
                    <input
                      name={k}
                      defaultValue={v}
                      type="number"
                      step="any"
                      required
                    />
                  </label>
                ))}
                {Object.entries({
                  ...r.profile,
                  com: r.profile.com ?? [0, 0, 0],
                  start: r.start,
                  preload: r.preload,
                }).map(([k, v]) => (
                  <label key={k}>
                    {k}
                    {k === "drive" ? (
                      <select name={k} defaultValue={String(v)}>
                        <option>Swerve</option>
                        <option>Differential</option>
                      </select>
                    ) : Array.isArray(v) ? (
                      v.map((a, i) => (
                        <input
                          key={i}
                          type="number"
                          required
                          step="any"
                          name={k + i}
                          defaultValue={a}
                        />
                      ))
                    ) : (
                      <input
                        type="number"
                        step="any"
                        required
                        name={k}
                        defaultValue={v}
                      />
                    )}
                  </label>
                ))}
                <button className="primary">Apply changes and restart</button>
              </fieldset>
            </form>
          </>
        )}
        {page === "Autos" && (
          <>
            <h3>Waypoint routine</h3>
            {robotSelect}
            <p>
              Click to add a point or drag to move it. Wait in ticks, heading in
              radians. Runs during Auto phases only.
            </p>
            <p>
              Minimum estimate{" "}
              {route
                .reduce((time, w, i) => {
                  const [x, y] = i ? [route[i - 1].x, route[i - 1].y] : r.start;
                  return (
                    time + Math.hypot(w.x - x, w.y - y) / w.speed + w.wait / 100
                  );
                }, 0)
                .toFixed(2)}{" "}
              s · excludes acceleration and collisions
            </p>
            <div>
              <button
                disabled={locked}
                onClick={() => op("read_route", { slot })}
              >
                Import & reset…
              </button>
              <button
                disabled={locked || !route.length}
                onClick={() => op("write_route", { slot, route })}
              >
                Export…
              </button>
            </div>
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
            <fieldset disabled={locked}>
              {route.map((v, i) => (
                <article key={i}>
                  Point {i + 1}
                  {Object.entries(v).map(([k, a]) => (
                    <label key={k}>
                      {k}
                      {k === "action" ? (
                        <select
                          value={a}
                          onChange={(e) =>
                            path(
                              route.map((b, j) =>
                                i === j
                                  ? {
                                      ...b,
                                      action: e.target
                                        .value as Waypoint["action"],
                                    }
                                  : b,
                              ),
                            )
                          }
                        >
                          <option>Idle</option>
                          <option>Fire</option>
                          <option>Intake</option>
                          <option>Place</option>
                          <option>Climb</option>
                        </select>
                      ) : (
                        <input
                          type="number"
                          step="any"
                          value={a}
                          onChange={(e) =>
                            path(
                              route.map((b, j) =>
                                i === j ? { ...b, [k]: +e.target.value } : b,
                              ),
                            )
                          }
                        />
                      )}
                    </label>
                  ))}
                  <button
                    disabled={!i}
                    onClick={() => {
                      const a = route.slice();
                      a.splice(i, 1);
                      a.splice(i - 1, 0, v);
                      path(a);
                    }}
                  >
                    Move up
                  </button>
                  <button onClick={() => path(route.filter((_, j) => i !== j))}>
                    Remove
                  </button>
                </article>
              ))}
              <button onClick={() => changeRobot({ route })}>
                Apply route & reset
              </button>
              <button
                disabled={pretty(route) === pretty(r.route)}
                onClick={() => path(r.route)}
              >
                Discard route edits
              </button>
            </fieldset>
          </>
        )}
        {page === "Simulator" && (
          <>
            <h2>Inspect robot</h2>
            {robotSelect}
            <p>
              {body.controller} · {body.inventory.length} held ·{" "}
              {Math.hypot(...body.pose.vel).toFixed(2)} m/s
            </p>
            <details>
              <summary>Controls and gamepad</summary>
              {f.sources.length > 0 && (
                <>
                  <h3>Human players</h3>
                  {f.sources.map((gate, i) => {
                    const source = s.sources![i];
                    return (
                      <div className="row" key={source.id}>
                        <strong
                          style={{
                            color: source.side === 0 ? "#73b1ff" : "#ff828c",
                          }}
                        >
                          {source.id}
                        </strong>
                        {gate.remaining}
                        {source.stock ? "/" + source.stock : " returned"}
                        <div className="grow" />
                        {gate.blocked ? "Blocked" : !gate.enabled ? "Idle" : ""}
                        {gate.remaining ? (
                          <select
                            aria-label={source.id + " human player"}
                            value={gate.mode}
                            disabled={busy || f.done}
                            onChange={(e) => {
                              void op("supply", {
                                epoch: info.epoch,
                                index: i,
                                mode: e.target.value,
                              });
                              e.target.blur();
                            }}
                          >
                            {source.throw && (
                              <option value="Auto">Auto shoot</option>
                            )}
                            <option value="Hold">Hold</option>
                            <option value="Dump">Dump</option>
                          </select>
                        ) : (
                          "Empty"
                        )}
                      </div>
                    );
                  })}
                  <p>
                    {s.sources?.some((x) => x.throw) &&
                      "Auto shoots during active phases. "}
                    {key("dump")} dumps the{" "}
                    {s.robots[p.human ?? slot].side === 0 ? "blue" : "red"}{" "}
                    reserve.
                  </p>
                </>
              )}
              <h3>Driver station</h3>
              <p role="status">{padStatus}</p>
              <details>
                <summary>Live gamepad inputs</summary>
                <p ref={readout} />
              </details>
              <button onClick={() => showControls(true)}>
                Keyboard & gamepad…
              </button>
              <label>
                Movement
                <select
                  defaultValue={movement.current}
                  onChange={(e) => {
                    movement.current = e.target.value;
                    e.target.blur();
                  }}
                >
                  <option value="Field">Field relative</option>
                  <option value="Alliance">Alliance relative</option>
                  <option value="Robot">Robot relative</option>
                </select>
              </label>
            </details>
            {pilot && driver && levels.length > 0 && (
              <article>
                <strong>
                  {driver.id} ·{" "}
                  {pilot.inventory
                    .map((id) => pieces(s)[f.piece_types?.[id] ?? 0].id)
                    .join(", ") || "Empty"}
                </strong>
                <label>
                  Placement level
                  <select
                    key={info.epoch}
                    defaultValue={placement.current ?? ""}
                    onChange={(e) => {
                      placement.current =
                        e.target.value === "" ? null : Number(e.target.value);
                      e.target.blur();
                    }}
                  >
                    <option value="">Highest available</option>
                    {levels.map(({ t, i }) => (
                      <option key={i} value={i}>
                        {t.group ?? t.id} ·{" "}
                        {t.phase_points?.[s.phases[f.phase].id] ?? t.points} pts
                      </option>
                    ))}
                  </select>
                </label>
                <p>
                  {pilot.station
                    ? "Engaging " + pilot.station
                    : ready.length
                      ? "Ready · " +
                        ready
                          .map(
                            (t) =>
                              (t.group ?? t.id) +
                              " (" +
                              key(t.kind === "Climb" ? "climb" : "place") +
                              ")",
                          )
                          .join(", ")
                      : f.ready_stations == null
                        ? "Driver control starts in Drive."
                        : pilot.inventory.length
                          ? "Face an open slot within reach. Hold " +
                            key("place") +
                            " to place."
                          : "Hold " + key("intake") + " to collect a piece."}
                </p>
                {(s.stations ?? [])
                  .filter((t) => t.transfer_to && t.side === driver.side)
                  .map((t) => (
                    <p key={t.id}>
                      {key("place")} · {t.piece_type} at {t.id} for {t.points}{" "}
                      pts
                      {s.targets.some(
                        (a) =>
                          a.side === driver.side &&
                          a.piece_type === t.piece_type,
                      )
                        ? " · " + key("fire") + " to shoot"
                        : ""}
                    </p>
                  ))}
              </article>
            )}
            <label>
              Auto aim on shoot · {r.id}
              <input
                type="checkbox"
                checked={!!r.auto_aim}
                disabled={
                  busy ||
                  r.equipment?.shooter === false ||
                  !s.targets.some((t) => t.side === r.side)
                }
                onChange={(e) => {
                  void op("aim", {
                    slot,
                    epoch: info.epoch,
                    enabled: e.target.checked,
                  });
                  e.target.blur();
                }}
              />
            </label>
            {f.tick === 0 && !frame.running && (
              <p>
                Drive now starts sandbox with this robot. Run follows the mode
                and driver below.
              </p>
            )}
            {p.sandbox && (
              <label>
                Practice phase
                <select
                  value={p.practice_phase ?? ""}
                  disabled={locked}
                  onChange={(e) => apply({ practice_phase: e.target.value })}
                >
                  {s.phases
                    .filter((x) => x.control === "Drive")
                    .map((x) => (
                      <option key={x.id}>{x.id}</option>
                    ))}
                </select>
              </label>
            )}
            <label>
              Mode
              <select
                value={p.sandbox ? "free" : "clock"}
                disabled={locked}
                onChange={(e) => apply({ sandbox: e.target.value === "free" })}
              >
                <option value="clock">
                  {s.robots.length === 6 ? "Match" : "Practice"}
                </option>
                <option value="free">Sandbox</option>
              </select>
            </label>
            {s.robots.length > 1 && (
              <button
                disabled={locked}
                onClick={() =>
                  apply({ season: { ...s, robots: [r] }, human: 0 })
                }
              >
                Practice with {r.id} only
              </button>
            )}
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
                    <select name="kind">
                      {pieces(s).map((kind) => (
                        <option key={kind.id}>{kind.id}</option>
                      ))}
                    </select>
                  </label>
                  <label>
                    {["X", "Y", "Z"].map((key, i) => (
                      <input
                        key={key}
                        aria-label={key}
                        name={key}
                        type="number"
                        step="any"
                        required
                        defaultValue={i === 2 ? 0.4 : s.field[i % 2] / 2}
                      />
                    ))}
                  </label>
                  <button disabled={locked}>Spawn at XYZ</button>
                </form>
              </details>
            )}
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
                Seed
                <input
                  type="number"
                  name="seed"
                  min="0"
                  max="4294967295"
                  required
                  defaultValue={p.seed}
                  disabled={locked}
                />
                <button disabled={locked}>Apply</button>
              </label>
            </form>
            <label>
              Driver
              <select
                value={p.human ?? -1}
                disabled={locked}
                onChange={(e) =>
                  apply({ human: +e.target.value < 0 ? null : +e.target.value })
                }
              >
                <option value="-1">All bots</option>
                {s.robots.map((a, i) => (
                  <option value={i} key={i}>
                    {a.id}
                  </option>
                ))}
              </select>
            </label>
            <p>
              Changing driver resets the run. Human input starts in Drive
              phases.
            </p>
            <details>
              <summary>Telemetry and field state</summary>
              <article>
                {body.controller} {body.station} · {body.inventory.length} held
                <p>
                  Ticks remaining · transfer {body.transfer_remaining} · intake{" "}
                  {body.pickup_remaining} · shot {body.fire_remaining}
                </p>
                <p>
                  XYZ {body.pose.pos.map((n) => n.toFixed(2)).join(" / ")} m
                </p>
                <p>
                  Speed {Math.hypot(...body.pose.vel).toFixed(2)} m/s ·{" "}
                  {body.pose.heading.toFixed(2)} rad
                </p>
                Waypoint {body.waypoint} of {r.route.length}
                {r.route.length > 0 && (
                  <p>
                    {body.auto.completed !== null
                      ? "Completed in " + body.auto.completed / 100 + " s"
                      : body.auto.timeout
                        ? "Timed out"
                        : "Incomplete"}{" "}
                    · {body.auto.missed} missed actions{" "}
                    {body.auto.stalled ? "· stalled" : ""}
                  </p>
                )}
              </article>
              <h3>Field state</h3>
              {!!s.extra_pieces?.length &&
                pieces(s).map((kind, i) => (
                  <p key={kind.id} style={{ color: pieceColor(i) }}>
                    {kind.id} ·{" "}
                    {
                      body.inventory.filter((id) => f.piece_types?.[id] === i)
                        .length
                    }{" "}
                    held ·{" "}
                    {
                      f.pieces.filter((v, id) => v && f.piece_types?.[id] === i)
                        .length
                    }{" "}
                    visible
                  </p>
                ))}
              <p>
                {f.free} free · {f.sources.reduce((n, g) => n + g.remaining, 0)}{" "}
                in chutes · {f.processing} processing · {f.queued} queued /{" "}
                {f.pieces.length} total
              </p>
              {["Blue", "Red"].map((a, i) => (
                <p key={i}>
                  {a} · {f.active[i] ? "active" : "inactive"} · {f.entries[i]}{" "}
                  credited entries
                </p>
              ))}
              {s.targets.map((t, i) =>
                f.grace_remaining[i] > 0 ? (
                  <p className="review" key={t.id}>
                    {t.id} · {(f.grace_remaining[i] / 100).toFixed(2)} s
                    assessment remaining
                  </p>
                ) : null,
              )}
            </details>
            {!!f.removable?.length && !f.done && (
              <details>
                <summary>Dislodged piece</summary>
                <p>
                  Pause to return a seated piece to the field. Its score and
                  occupancy will be updated.
                </p>
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    const station = Number(
                      new FormData(e.currentTarget).get("station"),
                    );
                    void op("dislodge", { epoch: info.epoch, station });
                  }}
                >
                  <label>
                    Occupied slot
                    <select name="station" disabled={locked}>
                      {f.removable.map((j) => (
                        <option key={j} value={j}>
                          {s.stations![j].id}
                        </option>
                      ))}
                    </select>
                  </label>
                  <button disabled={locked}>Return piece to field</button>
                </form>
              </details>
            )}
            <details>
              <summary>Manual correction</summary>
              <p>Log before the final tick. Changes points only.</p>
              <select value={side} onChange={(e) => team(+e.target.value)}>
                <option value={0}>Blue</option>
                <option value={1}>Red</option>
              </select>
              <input
                type="number"
                aria-label="Delta"
                value={delta}
                onChange={(e) => points(+e.target.value)}
              />
              <input
                aria-label="Reason"
                placeholder="Reason"
                value={reason}
                onChange={(e) => note(e.target.value)}
              />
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
          </>
        )}
        {page === "Results" && (
          <>
            <h3>
              {f.done ? "Final" : "Live"} results · seed {p.seed}
            </h3>
            <button onClick={() => op("export")}>Export JSON…</button>
            {levels.length > 0 || s.stations?.some((t) => t.socket)
              ? f.rules.map((v, i) => (
                  <p key={i}>
                    {i ? "Red" : "Blue"} ·{" "}
                    {Object.entries(v.counters)
                      .map(([k, n]) => k + " " + n)
                      .join(" · ") || "No counters yet"}
                  </p>
                ))
              : null}
            {f.done && s.rules?.length ? (
              <p>
                Ranking points · {f.rules.map((x) => x.ranking).join(" / ")}
              </p>
            ) : null}
            {s.phases.map((a, i) => (
              <p key={i}>
                {a.id} ·{" "}
                {[0, 1]
                  .map((n) =>
                    events
                      .filter((e) => e.side === n && e.phase === i)
                      .reduce((v, e) => v + e.delta, 0),
                  )
                  .join(" / ")}
              </p>
            ))}
            <p>
              Alliance totals include rule awards and corrections. Direct points
              count only positive same-side entries, placements and climbs.
              Check Seasons for assumptions and omissions.
            </p>
            {s.robots.map((a, i) => {
              const m = metrics(events, i, a.side, f.tick),
                auto = f.robots[i].auto;
              return (
                <div key={a.id}>
                  <strong>
                    {a.id} · {m["Direct points"]} direct points
                  </strong>
                  <p>
                    {m.Pickups} pickups · {m.Releases} releases · {m.Entries}{" "}
                    credited entries · {m["Zero-point entries"]} zero-point
                    entries · {m.Placements} placements · {m.Climbs} climbs
                  </p>
                  <p>
                    First credit{" "}
                    {m["First credit (s)"] === null
                      ? "unavailable"
                      : fmt(m["First credit (s)"]) + " s"}
                  </p>
                  {a.route.length > 0 && (
                    <p>
                      {auto.completed !== null
                        ? "Completed in " + auto.completed / 100 + " s"
                        : auto.timeout
                          ? "Timed out"
                          : "Incomplete"}{" "}
                      · {auto.missed} missed {auto.stalled ? "· stalled" : ""}
                    </p>
                  )}
                </div>
              );
            })}
            <h3>Latest events · {f.events}</h3>
            {events
              .slice(-50)
              .reverse()
              .map((e) => (
                <article key={e.id}>
                  {e.tick} · {e.robot != null ? s.robots[e.robot]?.id : ""}{" "}
                  {e.kind} {e.delta !== 0 ? e.delta : ""}
                </article>
              ))}
          </>
        )}
      </aside>
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
