import { Select } from "./Select";
import { ask } from "./confirm";
import { useEffect, useMemo, useState } from "react";
import { Glyph } from "./Glyph";
import { BuildPicker, PartPicker } from "./Pickers";
import { NumberBox, SpecRow } from "./Fields";
import { owns, partById, systems, type Spec, type System } from "./library";
import { MechanismSearch } from "./MechanismSearch";
import { PowerControls } from "./Battery";
import { DriverPanel, Provenance, ReliabilityGroup, ResponseModel } from "./FidelityControls";
import { CalibrationPanel, type Command } from "./CalibrationPanel";
import { modifiedSince } from "./calibration";
import { armTabCarries, changedPaths, problems, readDraft, touched, type Area } from "./fidelity";
import { automated, automation, applied as patchOf, fitPart, fitting, identify, intakeEdge, keepCad, latching, merge, presetDraft, presetSpec, remember, review, saveArchetype, savedSpec, toSpec, type Fitted } from "./robots";
import { mountParams, params, shooterParams, show, unit, type Context, type UnitSystem } from "./units";
import { LEGACY_YAW_ACCEL } from "./parameters";
import type { Power, Project, Robot, Season } from "./types";
import { FrameTab } from "./FrameTab";
import { illegal, TYPICAL_BUILD } from "./limits";
import { weigh } from "./weights";
import { Icon, Modal, Switch, Tip } from "./ui";
import "./builder.css";
import "./cad.css";

const alliance = (r: Robot) => (r.side ? "red" : "blue");
const equal = (a: Spec, b: Spec) =>
  (Object.keys(a) as (keyof Spec)[]).every((k) =>
    typeof a[k] === "number" && typeof b[k] === "number"
      ? Math.abs((a[k] as number) - (b[k] as number)) <= Math.abs(b[k] as number) * 1e-6
      : a[k] === b[k],
  );
const present: Record<System, (s: Spec) => boolean> = {
  drive: () => true,
  intake: (s) => s.intake,
  storage: () => true,
  shooter: (s) => s.shooter,
  arm: (s) => s.arm && s.place,
  endgame: (s) => s.climb,
};
export function Builder({
  season,
  slot,
  select,
  locked,
  units,
  setUnits,
  apply,
  dirty,
  command,
  load,
  cad,
  saved,
}: {
  season: Season;
  slot: number;
  select: (i: number) => void;
  locked: boolean;
  units: UnitSystem;
  setUnits: (u: UnitSystem) => void;
  apply: (patch: Partial<Robot>) => void;
  dirty: (d: boolean) => void;
  /** The desktop command channel. Without it (tests, a browser) the calibration panel is not shown. */
  command?: Command;
  /** Told when a build is saved. */
  saved?: () => void;
  /** Loads a whole project through the existing `apply` op; used to accept a calibration preview. */
  load?: (project: Project) => void;
  /** Opens the robot's CAD, and takes it off again. */
  cad?: { change: () => void; clear: () => void };
}) {
  const r = season.robots[slot];
  const stored = useMemo(() => fitting(season.id, r.id), [season.id, r.id]);
  const base = useMemo(() => toSpec(r, stored.wheel), [r, stored]);
  const [raw, setSpec] = useState(base);
  const [fitted, setFitted] = useState<Fitted>(() => identify(base, stored.parts));
  // An estimated weight follows the parts and the frame, whichever tab changed them.
  const spec = useMemo(() => weigh(raw, fitted), [raw, fitted]);
  // What fitting a library part changed to meet this game's limits.
  const [trimmed, setTrimmed] = useState<string[]>([]);
  const [name, setName] = useState(stored.name ?? "");
  // The fidelity settings (response model, reliability, bot policy, driver profile) are edited next to the spec sheet.
  const baseDraft = useMemo(() => readDraft(r), [r]);
  const [draft, setDraft] = useState(baseDraft);
  const [step, setStep] = useState<Area>("drive");
  const [browsing, browse] = useState<System | "builds" | null>(null);
  // A part chosen in the mechanism search, opened in its system's picker.
  const [found, setFound] = useState<string>();
  const [saving, setSaving] = useState<string | null>(null);
  const [calibrating, calibrate] = useState(false);
  // One switch for the robot's automation: auto aim (with shooting on the move) and auto align.
  const wasAuto = automated(r);
  const [auto, setAuto] = useState(wasAuto);
  const autoMoved = auto !== wasAuto;
  const moved = changedPaths(r, draft),
    edited = touched(r, draft),
    specChanged = !equal(spec, base);
  const changed = specChanged || moved.length > 0 || name !== (stored.name ?? "") || autoMoved;
  const count = (Object.keys(spec) as (keyof Spec)[]).filter((k) => spec[k] !== base[k]).length + moved.length + (autoMoved ? 1 : 0);
  useEffect(() => dirty(changed), [changed]);
  // The engine's calibration label for the applied robot: it alone can tell, from the stored
  // fingerprint, whether the robot was edited after its profile was applied.
  const [engineLabel, setEngineLabel] = useState<string | null>(null);
  // Set when the engine could not be asked: the panel then says the edit check is missing
  // instead of silently showing the stored status as if the robot were unedited.
  const [labelError, setLabelError] = useState("");
  useEffect(() => {
    setEngineLabel(null);
    setLabelError("");
    if (!command || !r.calibration) return;
    let live = true;
    command<{ label: string }>("calibration_export", { slot })
      .then((x) => live && setEngineLabel(x.label))
      .catch((e) => live && setLabelError(String(e)));
    return () => {
      live = false;
    };
  }, [command, r, slot]);
  const target = season.targets.find((t) => t.side === r.side) ?? season.targets[0];
  const ctx: Context = {
    units,
    field: season.field[0],
    targetZ: target ? target.center[2] : null,
    // The engine measures the outlet from the robot's middle, which rides half the chassis height up.
    outletZ: spec.height + ((r.profile.outlet as number[])[2] ?? 0.4) - r.profile.size[2] / 2,
    outletX: (r.profile.outlet as number[])[0] ?? 0,
    centerZ: spec.height / 2,
    yawAccel: draft.drivetrain?.yaw_accel ?? LEGACY_YAW_ACCEL,
    botScale: draft.bot?.speed_scale ?? 1,
    force: draft.drivetrain ? { drivetrain: draft.drivetrain, surface: season.surface_grip ?? 1 } : null,
    cadIntake: !!r.cad?.moving?.some((m) => m.role === "IntakeDeploy"),
  };
  // Without a saved name, describe the build by its drivetrain and main scorer.
  const scorer = spec.shooter ? fitted.shooter : spec.arm && spec.place ? fitted.arm : fitted.intake;
  const label = name || [fitted.drive, scorer].map((id) => partById(id ?? "")?.short).filter(Boolean).join(" · ");
  function setPart(system: System, id: string) {
    const made = fitPart(spec, id, season.robot_limits, (r.build ?? TYPICAL_BUILD).bumper, units);
    setFitted((f) => ({ ...f, [system]: id }));
    // The game file's weight described other parts, so the estimate takes over; a typed one stays.
    setSpec(keepCad(r, { ...made.spec, mass_auto: made.spec.mass_auto ?? (season.robot_limits ? true : null) }, spec));
    setTrimmed(made.notes);
    browse(null);
  }
  // Climb-only games (REBUILT) have nothing to place, so the arm exists only to climb.
  const placing = (season.stations ?? []).some((t) => t.kind === "Place");
  const tabs: { id: Area; label: string }[] = [
    { id: "frame", label: "Frame" },
    // A robot built for another game can bring a placing arm; show it so it can be taken off.
    ...systems.filter((x) => placing || x.id !== "arm" || (spec.arm && spec.place)),
    { id: "driver", label: "Driver" }];
  // Three tabs a row; four when the Driver tab makes seven, so there are never more than two rows.
  const columns = tabs.length > 6 ? 4 : 3,
    lastRow = Math.floor((tabs.length - 1) / columns) * columns;
  const system = step === "driver" || step === "frame" ? null : step;
  // With the Arm tab hidden, the Endgame tab carries the climbing mount's reach, height and time.
  const rows = !system ? [] : system === "shooter" ? shooterParams : system === "endgame" && !placing ? [...params.endgame, ...mountParams] : params[system].filter((p) => p.id !== "mass");
  // What Apply writes, and what it would do beyond the rows the user edited.
  const applied = placing ? spec : { ...spec, place: false, arm: spec.climb };
  const checked = review(r, applied, units),
    // Judged with everything that is fitted, including an arm this game has no use for.
    built = merge(r, patchOf(r, spec, specChanged, draft, season.field)),
    broken = illegal(season.robot_limits, built, units),
    // The weight a rulebook and a scale mean: the robot without its bumpers and battery.
    carried = built.build ?? TYPICAL_BUILD,
    bare = (built.profile.mass as number) - carried.bumper_mass - carried.battery_mass,
    notices = [...trimmed, ...checked.notices],
    // Anything the engine would reject in the fidelity settings blocks Apply, with the reason.
    blocks = [...broken, ...checked.blocks, ...problems(draft, units).map((x) => x.reason)];
  const edge = intakeEdge(built.profile.size, spec.intake_edge);
  const rungs = spec.climb ? latching(r, spec, season.stations ?? [], units) : [];
  const current = system ? partById(fitted[system] ?? "") : undefined;
  // The extra arm time sits on the Arm tab only when that tab shows a placing arm. In climb-only
  // seasons, and for a robot whose arm only climbs, the Endgame tab carries it instead.
  const armRows = armTabCarries(placing, spec);
  const marked = (id: Area) =>
    (id === "driver" && autoMoved) ||
    (edited.has(id) && (id !== "arm" || armRows)) ||
    // When the Endgame tab carries the arm's rows, their edits mark it.
    (id === "endgame" && !armRows && edited.has("arm")) ||
    (id === "frame" && (["length", "width", "height", "mass", "mass_auto"] as const).some((k) => spec[k] !== base[k])) ||
    (id !== "driver" && id !== "frame" && (id === "endgame" && !placing ? [...owns.endgame, ...owns.arm] : owns[id]).some((k) => spec[k] !== base[k]));
  const { k, label: long } = unit("length", units),
    size = `${Math.round(spec.length * k)}×${Math.round(spec.width * k)} ${long}`;
  const subtitle = (id: Area) =>
    id === "frame" ? (broken.length ? "Over limit" : size) : id === "driver" ? draft.driver?.label ?? (draft.bot ? draft.bot.role + " bot" : "No bot policy") : present[id](spec) ? partById(fitted[id] ?? "")?.short ?? "Custom" : "None";
  return (
    <div className="builder bleed">
      <div className="slots" role="group" aria-label="Robot slot">
        {season.robots.map((a, i) => (
          <button
            key={a.id}
            className={"chip n " + alliance(a)}
            aria-pressed={i === slot}
            aria-label={"Robot " + a.id}
            onClick={async () => {
              if (i === slot) return;
              if (changed && !(await ask(`Switching robots throws away the unapplied changes for ${r.id}.`, { title: "Discard changes?", yes: "Discard changes", no: "Keep editing", danger: true }))) return;
              select(i);
            }}
          >
            {a.id}
          </button>
        ))}
      </div>
      <div className={"band " + alliance(r)}>
        <span className="id n">{r.id}</span>
        <div className="who">
          <p>{label || "Custom build"}</p>
          <small className="m">
            {spec.drive === "Swerve" ? "HOLONOMIC" : "TANK"} · <span title={`Without bumpers and battery. The simulator drives ${show(built.profile.mass as number, "mass", units)} with both on.`}>{show(bare, "mass", units).toUpperCase()}</span> ·{" "}
            {size.toUpperCase()}
          </small>
          <Provenance robot={draft} calibration={r.calibration} modified={modifiedSince(engineLabel)} />
        </div>
        {changed && <span className="tag m">{count || 1} {count === 1 ? "CHANGE" : "CHANGES"}</span>}
      </div>
      <div className="band-actions">
        <div className="segmented" role="group" aria-label="Units">
          {(["imperial", "metric"] as const).map((u) => (
            <button key={u} aria-pressed={units === u} className={units === u ? "on" : ""} onClick={() => setUnits(u)}>
              {u === "imperial" ? "ft · in · lb" : "m · cm · kg"}
            </button>
          ))}
        </div>
        {!browsing && !locked && (
          <MechanismSearch
            placeholder="Find a mechanism…"
            choose={(p) => {
              setFound(p.id);
              browse(p.system);
            }}
          />
        )}
        {!browsing && (
          <button className="quiet" onClick={() => browse("builds")} disabled={locked}>
            Famous robots
          </button>
        )}
        {!browsing && cad && !r.cad && (
          <button className="quiet" onClick={cad.change}>
            Use your own CAD
          </button>
        )}
        {!browsing && command && load && (
          <button className="quiet with-icon" onClick={() => calibrate(true)}>
            <Icon name="chart" />
            Calibrate
          </button>
        )}
      </div>
      {r.cad && cad && !browsing && (
        <div className="cad-block" data-testid="from-cad">
          <p>
            Drawn from CAD: <b>{r.cad.name}</b>
          </p>
          <button className="quiet" onClick={cad.change}>
            Change
          </button>
          <button className="quiet" disabled={locked} onClick={cad.clear}>
            Use the plain box instead
          </button>
        </div>
      )}
      {browsing === "builds" ? (
        <BuildPicker
          units={units}
          broken={(p) => illegal(season.robot_limits, merge(r, patchOf(r, keepCad(r, presetSpec(r, spec, p, season, units).spec, spec), true, draft, season.field)), units)}
          close={() => browse(null)}
          pick={(parts, n, saved, preset) => {
            const made = preset ? presetSpec(r, spec, preset, season, units) : savedSpec(r, saved!, season.robot_limits, units);
            setFitted({ ...fitted, ...parts });
            setSpec(keepCad(r, made.spec, spec));
            setTrimmed(made.notes);
            setName(n);
            if (preset) {
              // A famous robot arrives fully set up: force-limited drivetrain, driver profile and automation.
              setDraft(presetDraft(draft, preset));
              setAuto(true);
            }
            browse(null);
          }}
        />
      ) : browsing ? (
        <PartPicker
          system={browsing}
          current={fitted[browsing]}
          focus={found}
          units={units}
          close={() => {
            browse(null);
            setFound(undefined);
          }}
          pick={(p) => {
            setFound(undefined);
            setPart(p.system, p.id);
          }}
        />
      ) : (
        <>
          {command && load && (
            <Modal open={calibrating} close={() => calibrate(false)} title={"Calibrate " + r.id + " from match logs"} icon="chart" size="large">
              <CalibrationPanel season={season.id} robot={r} slot={slot} label={engineLabel} labelError={labelError} pending={changed} locked={locked} command={command} load={load} />
            </Modal>
          )}
          <div
            className={"steps" + (columns === 4 ? " four" : "")}
            role="tablist"
            aria-label="Robot systems"
            onKeyDown={(e) => {
              // Arrow keys move between tabs, as the tab pattern expects.
              const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
              if (!d) return;
              e.preventDefault();
              const i = (tabs.findIndex((x) => x.id === step) + d + tabs.length) % tabs.length;
              setStep(tabs[i].id);
              (e.currentTarget.children[i] as HTMLElement).focus();
            }}
          >
            {tabs.map(({ id, label }, i) => (
              <button
                key={id}
                role="tab"
                tabIndex={step === id ? 0 : -1}
                aria-selected={step === id}
                className={(i >= lastRow ? "lower" : "upper") + (marked(id) ? " edited" : "")}
                onClick={() => setStep(id)}
              >
                <b>{label}</b>
                <i className="m">{subtitle(id)}</i>
              </button>
            ))}
          </div>
          {step === "frame" ? (
            <FrameTab season={season} robot={r} spec={spec} base={base} fitted={fitted} built={built} ctx={ctx} locked={locked} set={setSpec} />
          ) : !system ? (
            <>
              <fieldset className="sheet" disabled={locked}>
                <div className={"spec" + (autoMoved ? " changed" : "")}>
                  <span className="k">
                    Automation
                    <Tip label="About automation">Software that aims, shoots on the move and lines up stations for the driver.</Tip>
                  </span>
                  <div className="v">
                    <Switch name="Automation" on={auto} set={setAuto} label={auto ? "On" : "Off"} />
                    <p className="explain m">
                      {auto
                        ? "aims by itself, a turret fires on the move, and stations line up automatically"
                        : "the driver stops and faces the goal to shoot, and lines up each station by hand (an uncalibrated delay)"}
                    </p>
                  </div>
                </div>
              </fieldset>
              <DriverPanel id={r.id} draft={draft} base={baseDraft} speed={spec.speed} units={units} locked={locked} set={setDraft} />
            </>
          ) : (
          <fieldset className="sheet" disabled={locked} role="tabpanel">
            <div className="part">
              {current && <Glyph kind={current.glyph} />}
              <div>
                <p>{current?.name ?? "Custom settings"}</p>
                <small>{current ? current.summary : "Hand-tuned values that match no library part."}</small>
              </div>
              <button onClick={() => (setFound(undefined), browse(system))}>Swap part</button>
            </div>
            {current?.limits && <p className="note">{current.limits}</p>}
            {step === "drive" && (
              <div className="spec">
                <span className="k">
                  Drivetrain
                  <Tip label="About the drivetrain">How it steers. Holonomic drives any direction while turning; tank turns to change direction.</Tip>
                </span>
                <div className="v">
                  <Select aria-label="Drivetrain" value={spec.drive} onValueChange={(v) => setSpec({ ...spec, drive: v as Spec["drive"] })}>
                    <option value="Swerve">Swerve or mecanum</option>
                    <option value="Differential">Tank</option>
                  </Select>
                </div>
              </div>
            )}
            {step === "intake" && spec.intake && (
              <>
                <div className="spec">
                  <span className="k">
                    Intake side
                    <Tip label="About the intake side">Where pieces enter the robot.</Tip>
                  </span>
                  <div className="v">
                    <Select aria-label="Intake side" value={spec.intake_edge} onValueChange={(v) => setSpec({ ...spec, intake_edge: v as Spec["intake_edge"] })}>
                      {["Front", "Rear", "Left", "Right"].map((x) => (
                        <option key={x}>{x}</option>
                      ))}
                    </Select>
                  </div>
                </div>
                {(
                  [
                    ["intake_width", "Width", "capture span", "Full width", 0.45],
                    ["intake_height", "Pickup height", "center of the opening", "Floor only", 1],
                  ] as const
                ).map(([key, title, hint, off, fallback]) => (
                  <div className="spec" key={key}>
                    <span className="k">
                      {title}
                      <Tip label={"About " + title.toLowerCase()}>{hint[0].toUpperCase() + hint.slice(1)}.</Tip>
                    </span>
                    <div className="v">
                      <div className="slide">
                        <label className="inline">
                          <input type="checkbox" checked={spec[key] == null} onChange={(e) => setSpec({ ...spec, [key]: e.target.checked ? null : fallback })} />
                          {off}
                        </label>
                        {spec[key] != null && (
                          <NumberBox
                            label={title}
                            name={key}
                            value={spec[key]! * unit("length", units).k}
                            min={0.05 * unit("length", units).k}
                            // An intake cannot be wider than the chassis edge it sits on; the engine rejects it.
                            max={(key === "intake_width" ? edge : 2) * unit("length", units).k}
                            step={0.5}
                            suffix={unit("length", units).label}
                            onChange={(v) => setSpec({ ...spec, [key]: v / unit("length", units).k })}
                          />
                        )}
                      </div>
                      {key === "intake_width" && spec.intake_width != null && (
                        <p className="explain m">
                          {spec.intake_width > edge
                            ? `wider than the ${spec.intake_edge.toLowerCase()} edge of this chassis · Apply uses ${show(edge, "length", units)}`
                            : `at most ${show(edge, "length", units)}, the ${spec.intake_edge.toLowerCase()} edge of this chassis`}
                        </p>
                      )}
                    </div>
                  </div>
                ))}
              </>
            )}
            {step === "shooter" && spec.shooter && (
              <div className="spec">
                <span className="k">
                  Shoot on the move
                  <Tip label="About shooting on the move">An independent turret aims and leads shots while the robot drives.</Tip>
                </span>
                <div className="v">
                  <Switch icon="route" name="Shoot on the move" label={spec.shoot_on_move ? "On" : "Off"} on={spec.shoot_on_move} set={(v) => setSpec({ ...spec, shoot_on_move: v })} />
                </div>
              </div>
            )}
            {step === "drive" && (
              <ResponseModel id={r.id} draft={draft} base={baseDraft} accel={spec.accel} mass={spec.mass} grip={spec.grip} speed={spec.speed} surface={season.surface_grip ?? 1} units={units} set={setDraft} />
            )}
            {step === "drive" && (
              <PowerControls
                power={draft.power}
                was={baseDraft.power}
                speed={spec.speed}
                units={units}
                set={(power) => setDraft((d) => ({ ...d, power }))}
                typical={command && (() => command<Power>("power_typical", r))}
              />
            )}
            {present[system](spec)
              ? // The force-limited model ignores the Acceleration setting, so its row is shown switched off with the reason.
                rows.map((p) => <SpecRow key={p.id} p={p} spec={spec} base={base} ctx={ctx} set={setSpec} disabled={p.id === "accel" && (!!draft.drivetrain || (!!draft.power && !draft.power.off))} />)
              : <p className="empty">No {systems.find((x) => x.id === system)!.label.toLowerCase()} fitted. Swap part to add one.</p>}
            {step === "storage" && (
              <div className="spec">
                <span className="k">
                  Preload
                  <Tip label="About the preload">Pieces on board at the start. The season sets it.</Tip>
                </span>
                <div className="v">
                  <p className="explain m">
                    {r.preload} {r.preload === 1 ? "piece" : "pieces"} · set by the season
                    {r.preload > Math.round(spec.capacity) ? ` · Apply lowers it to ${Math.round(spec.capacity)} to fit the capacity` : ""}
                  </p>
                </div>
              </div>
            )}
            {step === "endgame" &&
              rungs.map((t) => (
                <p className="note" key={t.id}>
                  {t.id} · {t.lacks.length ? "cannot latch: " + t.lacks.join("; ") : "within this climber's lift, hook height and reach"}
                </p>
              ))}
            {present[system](spec) && <ReliabilityGroup area={system} placing={armRows} draft={draft} base={baseDraft} units={units} set={setDraft} />}
          </fieldset>
          )}
        </>
      )}
      {changed && blocks.length + notices.length > 0 && (
        <div className="stacked" data-testid="apply-review">
          {blocks.map((x) => (
            <p className="review" role="alert" key={x}>
              {x}
            </p>
          ))}
          {notices.map((x) => (
            <p className="note" key={x}>
              {x}
            </p>
          ))}
        </div>
      )}
      <div className="foot">
        {changed && saving === null ? <span className="restart">Applying restarts the match.</span> : <span className="grow" />}
        {saving === null ? (
          <button disabled={locked} onClick={() => setSaving(name)}>
            Save as archetype
          </button>
        ) : (
          <form
            className="save"
            onSubmit={(e) => {
              e.preventDefault();
              if (!saving.trim()) return;
              saveArchetype({ name: saving.trim(), spec, parts: fitted });
              saved?.();
              setName(saving.trim());
              setSaving(null);
            }}
          >
            <input autoFocus aria-label="Archetype name" placeholder="Archetype name" value={saving} onChange={(e) => setSaving(e.target.value)} />
            <button className="primary">Save</button>
            <button type="button" className="quiet" onClick={() => setSaving(null)}>
              Cancel
            </button>
          </form>
        )}
        {saving === null && (
          <button
            className="primary"
            disabled={locked || !changed || blocks.length > 0}
            title={blocks.length ? "Fix what is named above first" : "Applying restarts the match"}
            onClick={() => {
              remember(season.id, r.id, { parts: fitted, wheel: { wheel_d: spec.wheel_d, transfer: spec.transfer }, name: name || undefined });
              const patch = patchOf(r, applied, specChanged, draft, season.field);
              if (!auto || autoMoved) Object.assign(patch, automation(auto, applied.shooter));
              apply(patch);
            }}
          >
            Apply to {r.id}
          </button>
        )}
      </div>
    </div>
  );
}
