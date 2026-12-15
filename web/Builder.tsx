import { Select } from "./Select";
import { useEffect, useMemo, useState } from "react";
import { Glyph } from "./Glyph";
import { BuildPicker, PartPicker } from "./Pickers";
import { NumberBox, SpecRow } from "./Fields";
import { fit, owns, partById, systems, type Spec, type System } from "./library";
import { build, fitting, fromSpec, identify, intakeEdge, latching, remember, review, saveArchetype, toSpec, type Fitted } from "./robots";
import { mountParams, params, shooterParams, show, unit, type Context, type UnitSystem } from "./units";
import { LEGACY_YAW_ACCEL } from "./parameters";
import type { Robot, Season } from "./types";
import "./builder.css";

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
}: {
  season: Season;
  slot: number;
  select: (i: number) => void;
  locked: boolean;
  units: UnitSystem;
  setUnits: (u: UnitSystem) => void;
  apply: (patch: Partial<Robot>) => void;
  dirty: (d: boolean) => void;
}) {
  const r = season.robots[slot];
  const stored = useMemo(() => fitting(season.id, r.id), [season.id, r.id]);
  const base = useMemo(() => toSpec(r, stored.wheel), [r, stored]);
  const [spec, setSpec] = useState(base);
  const [fitted, setFitted] = useState<Fitted>(() => identify(base, stored.parts));
  const [name, setName] = useState(stored.name ?? "");
  const [step, setStep] = useState<System>("drive");
  const [browsing, browse] = useState<System | "builds" | null>(null);
  const [saving, setSaving] = useState<string | null>(null);
  const changed = !equal(spec, base) || name !== (stored.name ?? "");
  const count = (Object.keys(spec) as (keyof Spec)[]).filter((k) => spec[k] !== base[k]).length;
  useEffect(() => dirty(changed), [changed]);
  const target = season.targets.find((t) => t.side === r.side) ?? season.targets[0];
  const ctx: Context = {
    units,
    field: season.field[0],
    targetZ: target ? target.center[2] : null,
    // The engine measures the outlet from the robot's middle, which rides half the chassis height up.
    outletZ: r.profile.size[2] / 2 + ((r.profile.outlet as number[])[2] ?? 0.4),
    outletX: (r.profile.outlet as number[])[0] ?? 0,
    centerZ: r.profile.size[2] / 2,
    yawAccel: r.drivetrain?.yaw_accel ?? LEGACY_YAW_ACCEL,
    botScale: r.bot?.speed_scale ?? 1,
  };
  const size = r.profile.size;
  // Without a saved name, describe the build by its drivetrain and main scorer.
  const scorer = spec.shooter ? fitted.shooter : spec.arm && spec.place ? fitted.arm : fitted.intake;
  const label = name || [fitted.drive, scorer].map((id) => partById(id ?? "")?.short).filter(Boolean).join(" · ");
  function setPart(system: System, id: string) {
    setFitted((f) => ({ ...f, [system]: id }));
    setSpec((s) => fit(s, partById(id)!));
    browse(null);
  }
  // Climb-only games (REBUILT) have nothing to place, so the arm exists only to climb.
  const placing = (season.stations ?? []).some((t) => t.kind !== "Climb");
  const tabs = systems.filter((x) => placing || x.id !== "arm");
  // With the Arm tab hidden, the Endgame tab carries the climbing mount's reach, height and time.
  const rows = step === "shooter" ? shooterParams : step === "endgame" && !placing ? [...params.endgame, ...mountParams] : params[step];
  // What Apply writes, and what it would do beyond the rows the user edited.
  const applied = placing ? spec : { ...spec, place: false, arm: spec.climb };
  const { blocks, notices } = review(r, applied, units);
  const edge = intakeEdge(size, spec.intake_edge);
  const rungs = spec.climb ? latching(r, spec, season.stations ?? [], units) : [];
  const current = partById(fitted[step] ?? "");
  return (
    <div className="builder bleed">
      <div className="slots" role="group" aria-label="Robot slot">
        {season.robots.map((a, i) => (
          <button
            key={a.id}
            className={"chip n " + alliance(a)}
            aria-pressed={i === slot}
            aria-label={"Robot " + a.id}
            onClick={() => {
              if (i === slot || (changed && !confirm("Discard unapplied edits for " + r.id + "?"))) return;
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
            {spec.drive === "Swerve" ? "HOLONOMIC" : "TANK"} · {show(spec.mass, "mass", units).toUpperCase()} ·{" "}
            {Math.round(size[0] * unit("length", units).k)}×{Math.round(size[1] * unit("length", units).k)} {unit("length", units).label.toUpperCase()}
          </small>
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
        {!browsing && (
          <button className="quiet" onClick={() => browse("builds")} disabled={locked}>
            Start from a famous robot
          </button>
        )}
      </div>
      {browsing === "builds" ? (
        <BuildPicker
          units={units}
          close={() => browse(null)}
          pick={(parts, n, saved) => {
            setFitted({ ...fitted, ...parts });
            setSpec(saved ?? build(spec, parts));
            setName(n);
            browse(null);
          }}
        />
      ) : browsing ? (
        <PartPicker system={browsing} current={fitted[browsing]} units={units} close={() => browse(null)} pick={(p) => setPart(p.system, p.id)} />
      ) : (
        <>
          <div
            className="steps"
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
            {tabs.map(({ id, label }) => (
              <button
                key={id}
                role="tab"
                tabIndex={step === id ? 0 : -1}
                aria-selected={step === id}
                className={(id === "endgame" && !placing ? [...owns.endgame, ...owns.arm] : owns[id]).some((k) => spec[k] !== base[k]) ? "edited" : ""}
                onClick={() => setStep(id)}
              >
                <b>{label}</b>
                <i className="m">{present[id](spec) ? partById(fitted[id] ?? "")?.short ?? "Custom" : "None"}</i>
              </button>
            ))}
          </div>
          <fieldset className="sheet" disabled={locked} role="tabpanel">
            <div className="part">
              {current && <Glyph kind={current.glyph} />}
              <div>
                <p>{current?.name ?? "Custom settings"}</p>
                <small>{current ? current.summary : "Hand-tuned values that match no library part."}</small>
              </div>
              <button onClick={() => browse(step)}>Swap part</button>
            </div>
            {current?.limits && <p className="note">{current.limits}</p>}
            {step === "drive" && (
              <div className="spec">
                <label className="k">
                  Drivetrain
                  <small>how it steers</small>
                </label>
                <div className="v">
                  <Select aria-label="Drivetrain" value={spec.drive} onValueChange={(v) => setSpec({ ...spec, drive: v as Spec["drive"] })}>
                    <option value="Swerve">Holonomic (swerve, mecanum)</option>
                    <option value="Differential">Tank (differential)</option>
                  </Select>
                  <p className="explain m">{spec.drive === "Swerve" ? "drives any direction while turning" : "turns to change direction"}</p>
                </div>
              </div>
            )}
            {step === "intake" && spec.intake && (
              <>
                <div className="spec">
                  <label className="k">
                    Side<small>where pieces enter</small>
                  </label>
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
                    <label className="k">
                      {title}
                      <small>{hint}</small>
                    </label>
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
                <label className="k">
                  Shoot on the move<small>independent turret</small>
                </label>
                <div className="v">
                  <label className="inline">
                    <input type="checkbox" checked={spec.shoot_on_move} onChange={(e) => setSpec({ ...spec, shoot_on_move: e.target.checked })} />
                    Turret aims and leads shots while the robot drives
                  </label>
                </div>
              </div>
            )}
            {step === "shooter" && spec.shooter && r.auto_aim === false && (
              <p className="note">Auto aim is switched off for {r.id} in this season. The builder keeps it off.</p>
            )}
            {present[step](spec)
              ? rows.map((p) => <SpecRow key={p.id} p={p} spec={spec} base={base} ctx={ctx} set={setSpec} />)
              : <p className="empty">No {systems.find((x) => x.id === step)!.label.toLowerCase()} fitted. Swap part to add one.</p>}
            {step === "storage" && (
              <div className="spec">
                <span className="k">
                  Preload<small>on board at the start</small>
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
          </fieldset>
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
            title={blocks.length ? "Fix the route waypoints named above first" : "Applying restarts the match"}
            onClick={() => {
              remember(season.id, r.id, { parts: fitted, wheel: { wheel_d: spec.wheel_d, transfer: spec.transfer }, name: name || undefined });
              apply(fromSpec(r, applied));
            }}
          >
            Apply to {r.id}
          </button>
        )}
      </div>
    </div>
  );
}
