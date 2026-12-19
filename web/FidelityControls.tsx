// Builder controls for the opt-in fidelity fields: the drivetrain response model, the
// reliability group on each mechanism tab, the Driver tab and the provenance lines in the
// bumper band. Every control writes one engine field through fidelity.ts; nothing here converts
// or validates on its own.
import { ask } from "./confirm";
import { Tip } from "./ui";
import { NumberBox } from "./Fields";
import { Select } from "./Select";
import {
  EDITED,
  calibrationText,
  certaintyText,
  countSet,
  describeVariation,
  discarded,
  driverPresets,
  fieldOf,
  fields,
  fromShown,
  migrationEffect,
  presetNote,
  presetProvenance,
  presetState,
  relabel,
  reshape,
  roles,
  rowsOf,
  secondsOf,
  setBot,
  setField,
  shownRange,
  toForceModel,
  toShown,
  variationKind,
  variationKinds,
  variationNumbers,
  variationProblem,
  variations,
  withPreset,
  withSeconds,
  type Area,
  type Draft,
  type FieldDef,
  type VariationDef,
  type VariationKind,
} from "./fidelity";
import { FIDELITY_RANGE, G, TICK, driveAccel, num, show, standstillAccel, timeToSpeed, tractionCap, unit, type UnitSystem } from "./parameters";
import type { Bot, CalibrationRef, Robot, Variation } from "./types";

const get = (d: Draft, block: string, key: string) =>
  block === "equipment" ? d.spinup_ticks : (d[block as "reliability"] as Record<string, unknown> | undefined)?.[key];
const allowed = (f: FieldDef, u: UnitSystem) => {
  const [lo, hi] = shownRange(f, u),
    label = unit(f.kind, u).label;
  return `${lo} to ${hi}${label ? " " + label : ""}`;
};
const differs = (a: unknown, b: unknown) => JSON.stringify(a ?? null) !== JSON.stringify(b ?? null);
/** A stored value as the box shows it, with its unit, for the "was" note. */
const shown = (f: Pick<FieldDef, "kind" | "step">, v: number, u: UnitSystem) => {
  const label = unit(f.kind, u).label;
  return `${toShown(f, v, u)}${label ? " " + label : ""}`;
};

/** A number the engine always needs: label, limits, the box and what the value means. */
function NumberRow({ f, value, was, units, explain, disabled, set }: {
  f: Pick<FieldDef, "block" | "key" | "kind" | "step" | "label" | "hint">;
  value: number;
  was: number | undefined;
  units: UnitSystem;
  explain: string;
  disabled?: boolean;
  set: (v: number) => void;
}) {
  const [lo, hi] = shownRange(f, units),
    changed = was !== value;
  return (
    <div className={"spec" + (changed ? " changed" : "")}>
      <span className="k">
        {f.label}
        <Tip>{f.hint}</Tip>
      </span>
      <div className="v">
        <div className="slide">
          <NumberBox label={f.label} name={f.key} value={value * unit(f.kind, units).k} min={lo} max={hi} step={f.step} suffix={unit(f.kind, units).label} disabled={disabled} changed={changed} onChange={(v) => set(fromShown(f, v, units))} />
        </div>
        <p className="explain m">{(changed && was !== undefined ? `was ${shown(f, was, units)} · ` : "") + explain}</p>
      </div>
    </div>
  );
}

/** An optional number: a checkbox that says what unset means, and the box once it is set. */
export function OptionalRow({ f, value, was, units, start, set }: {
  f: FieldDef;
  value: number | undefined;
  was: number | undefined;
  units: UnitSystem;
  /** Stored value a newly set field starts at, when it depends on the robot. */
  start?: number;
  set: (v: number | undefined) => void;
}) {
  const [lo, hi] = shownRange(f, units),
    changed = was !== value;
  return (
    <div className={"spec" + (changed ? " changed" : "")}>
      <span className="k">
        {f.label}
        <Tip>
          {f.hint} · {allowed(f, units)}
        </Tip>
      </span>
      <div className="v">
        <div className="slide">
          <label className="inline">
            <input type="checkbox" name={f.key + "_unset"} checked={value === undefined} onChange={(e) => set(e.target.checked ? undefined : (start ?? f.start))} />
            {f.off}
          </label>
          {value !== undefined && (
            <NumberBox label={f.label} name={f.key} value={value * unit(f.kind, units).k} min={lo} max={hi} step={f.step} suffix={unit(f.kind, units).label} changed={changed} onChange={(v) => set(fromShown(f, v, units))} />
          )}
        </div>
        {(value !== undefined || changed) && (
          <p className="explain m">
            {(changed ? (was === undefined ? "was not set" : `was ${shown(f, was, units)}`) + (value === undefined ? "" : " · ") : "") + (value === undefined ? "" : f.explain(value, units))}
          </p>
        )}
      </div>
    </div>
  );
}

const kindNames: Record<VariationKind, string> = { Fixed: "Fixed (no variation)", Uniform: "Uniform (anywhere in a range)", Normal: "Normal (bell curve, cut off)" };
const numberNames: Record<string, string> = { value: "value", min: "min", max: "max", mean: "mean", sd: "std dev" };
/** A duration that varies: the distribution kind stated outright, its named numbers in seconds, and the nominal value. */
export function VariationRow({ v, value, was, set }: { v: VariationDef; value: Variation | undefined; was: Variation | undefined; set: (x: Variation | undefined) => void }) {
  const range = (FIDELITY_RANGE[v.block] as Record<string, readonly [number, number]>)[v.key],
    [lo, hi] = [range[0] * TICK, range[1] * TICK],
    changed = differs(value, was),
    problem = value ? variationProblem(value, range) : null;
  return (
    <div className={"spec" + (changed ? " changed" : "")}>
      <span className="k">
        {v.label}
        <Tip>
          {v.hint} · {lo} to {hi} s
        </Tip>
      </span>
      <div className="v">
        <Select
          aria-label={v.label + " distribution"}
          value={value ? variationKind(value) : "none"}
          onValueChange={(k) => set(k === "none" ? undefined : reshape(value ?? { Fixed: { value: v.start } }, k as VariationKind))}
        >
          <option value="none">{v.off}</option>
          {variationKinds.map((k) => (
            <option key={k} value={k}>
              {kindNames[k]}
            </option>
          ))}
        </Select>
        {value && (
          <div className="numbers">
            {Object.entries(variationNumbers(value)).map(([name, ticks]) => (
              <label className="inline" key={name}>
                {numberNames[name]}
                <NumberBox label={`${v.label} ${numberNames[name]}`} name={`${v.key}_${name}`} value={secondsOf(ticks)} min={name === "sd" ? 0 : lo} max={hi} step={0.01} suffix="s" onChange={(s) => set(withSeconds(value, name, s))} />
              </label>
            ))}
          </div>
        )}
        {problem ? (
          <p className="review" role="alert">
            {v.label}: {problem}.
          </p>
        ) : (
          (value || changed) && <p className="explain m">{(changed && !value ? "was set" : "") + (value ? describeVariation(value) + " · stored in 0.01 s ticks" : "")}</p>
        )}
      </div>
    </div>
  );
}

/** The collapsed reliability group of one mechanism tab. It lists only the fields that mechanism owns. */
export function ReliabilityGroup({ area, placing, draft, base, units, locked, set }: {
  area: Area;
  /** False when the Arm tab shows no placing arm (climb-only seasons, or an arm that only climbs); the Endgame tab then carries the arm's rows. */
  placing: boolean;
  draft: Draft;
  base: Draft;
  units: UnitSystem;
  locked?: boolean;
  set: (d: Draft) => void;
}) {
  const rows = rowsOf(area, placing);
  if (!rows.length) return null;
  const n = countSet(draft, area, placing),
    recovery = draft.reliability?.recovery_ticks;
  return (
    <details className="fidelity" data-testid={"reliability-" + area}>
      <summary>
        Reliability and variability <i className="m">{n ? `${n} set` : "none set"}</i>
      </summary>
      <fieldset disabled={locked}>
        <p className="note">
          Optional. An unset row never fails and never varies. A failure leaves the piece and the mechanism where they really are and is logged; it never edits the score.
          The engine applies these whoever drives the robot, drawing each attempt from this robot's own seeded stream, so the same seed repeats the same failures. A value set here is an assumption unless it came from a calibration profile with measured data.
        </p>
        {rows.map((row) =>
          "kind" in row ? (
            <OptionalRow key={row.key} f={row} units={units} value={get(draft, row.block, row.key) as number | undefined} was={get(base, row.block, row.key) as number | undefined} set={(v) => set(setField(draft, row.block, row.key, v))} />
          ) : (
            <VariationRow key={row.key} v={row} value={get(draft, row.block, row.key) as Variation | undefined} was={get(base, row.block, row.key) as Variation | undefined} set={(v) => set(setField(draft, row.block, row.key, v))} />
          ),
        )}
        {area !== "storage" && recovery !== undefined && <p className="note">Recovery after a failure: {num(recovery * TICK)} s, set once on the Storage tab.</p>}
      </fieldset>
    </details>
  );
}

/** The two drivetrain response models, as the Drive tab offers them. */
export const responseModels = [
  { value: "legacy", label: "Simple cap" },
  { value: "force", label: "Force limited" },
] as const;
/**
 * The driver profile picker: no profile, each preset from data/driver-presets.json (marked
 * edited once its values no longer match the file), and a profile that matches no preset.
 */
export function profileChoices(d: Draft): { value: string; options: { value: string; label: string }[] } {
  const { preset, edited } = presetState(d),
    value = !d.driver ? "none" : preset ? preset.id : "custom";
  return {
    value,
    options: [
      { value: "none", label: "No driver profile (nominal)" },
      ...driverPresets.map((p) => ({ value: p.id, label: p.label + (preset === p && edited ? EDITED : "") })),
      ...(value === "custom" ? [{ value: "custom", label: d.driver?.label ?? "Custom profile" }] : []),
    ],
  };
}

const peak = { block: "drivetrain", key: "max_force", kind: "force", step: 1, label: "Peak force", hint: "whole robot, at standstill · 10 to 5000 N" } as const;
/** The Drive tab's response model: the legacy cap or the force-limited model with its own rows. */
export function ResponseModel({ id, draft, base, accel, mass, grip, speed, surface, units, set }: {
  id: string;
  draft: Draft;
  base: Draft;
  /** The spec sheet's acceleration, weight, traction and top speed as edited, SI. */
  accel: number;
  mass: number;
  grip: number;
  speed: number;
  /** The season's surface grip, 1 when it has none. */
  surface: number;
  units: UnitSystem;
  set: (d: Draft) => void;
}) {
  const d = draft.drivetrain,
    was = base.drivetrain,
    fresh = toForceModel(accel, mass),
    row = (key: string) => fieldOf("drivetrain", key);
  const choose = async (model: string) => {
    if (model === "force" && !d) set({ ...draft, drivetrain: fresh.drivetrain });
    if (model === "legacy" && d && (await ask(`Switch ${id} back to the simple cap? This discards ${discarded(d, units).join(", ")}.`, { title: "Use the simple cap?", yes: "Switch back", danger: true }))) {
      const { drivetrain: _, ...rest } = draft;
      set(rest);
    }
  };
  const optional = (key: string, start?: number) => (
    <OptionalRow f={row(key)} units={units} start={start} value={get(draft, "drivetrain", key) as number | undefined} was={get(base, "drivetrain", key) as number | undefined} set={(v) => set(setField(draft, "drivetrain", key, v))} />
  );
  let summary = "";
  if (d) {
    const free = driveAccel(d, mass, 0),
      cap = tractionCap(grip, surface),
      at = standstillAccel(d, mass, grip, surface),
      t = timeToSpeed(d, mass, grip, speed, surface);
    summary =
      `standstill acceleration ${show(at, "accel", units)}, the lower of ${d.accel_curve ? "the curve at this weight" : "force ÷ weight"} (${show(free, "accel", units)}) and traction × ${G} (${show(cap, "accel", units)})` +
      (Number.isFinite(t) ? ` · top speed in ${num(t)} s on open floor` : " · force runs out below top speed, so the robot never reaches it");
  }
  const [brakeLo, brakeHi] = FIDELITY_RANGE.drivetrain.brake_decel;
  return (
    <div data-testid="response-model">
      <div className={"spec" + (!!d !== !!was ? " changed" : "")}>
        <span className="k">
          Response model
          <Tip>how a command becomes motion</Tip>
        </span>
        <div className="v">
          <Select aria-label="Response model" value={d ? "force" : "legacy"} onValueChange={choose}>
            {responseModels.map((m) => (
              <option key={m.value} value={m.value}>
                {m.label}
              </option>
            ))}
          </Select>
          <p className="explain m">
            {d
              ? "accelerates at drive force ÷ weight, up to traction · weight changes acceleration"
              : "accelerates at the Acceleration setting whatever the robot weighs, up to traction"}
          </p>
        </div>
      </div>
      {d && !was && !d.accel_curve && d.max_force === fresh.drivetrain.max_force && (
        <p className="note">
          Peak force is prefilled as acceleration × weight: {num(accel)} m/s² × {num(mass)} kg = {num(accel * mass)} N
          {migrationEffect(accel, mass, grip, surface, units)}.
          From now on a weight change changes acceleration. The simple model also loses about 0.6 m/s² to floor friction on open floor; this model does not.
        </p>
      )}
      {d &&
        (d.accel_curve ? (
          <div className="spec">
            <span className="k">
              Fitted acceleration
              <Tip>from a calibration profile</Tip>
            </span>
            <div className="v">
              <table className="curve m">
                <thead>
                  <tr>
                    <th>Speed, {unit("speed", units).label}</th>
                    <th>Acceleration, {unit("accel", units).label}</th>
                  </tr>
                </thead>
                <tbody>
                  {d.accel_curve.map(([v, a]) => (
                    <tr key={v}>
                      <td>{num(v * unit("speed", units).k)}</td>
                      <td>{num(a * unit("accel", units).k)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="explain m">
                fitted at a reference mass of {show(d.reference_mass ?? 0, "mass", units)} and scaled by reference mass ÷ weight · it came from a calibration profile and cannot be edited by hand · it replaces peak force and free speed · {summary}
              </p>
            </div>
          </div>
        ) : (
          <>
            <NumberRow f={peak} units={units} value={d.max_force} was={was?.max_force} explain={summary} set={(v) => set(setField(draft, "drivetrain", "max_force", v))} />
            {optional("free_speed")}
          </>
        ))}
      {d && optional("brake_decel", Math.min(brakeHi, Math.max(brakeLo, Number(driveAccel(d, mass, 0).toFixed(1)))))}
      {d && optional("yaw_accel")}
      {d && optional("response_ticks")}
      {d && optional("yaw_response_ticks")}
    </div>
  );
}

const botRows = {
  speed_scale: { block: "bot", key: "speed_scale", kind: "percent", step: 0.1, label: "Speed scale", hint: "share of top speed · 10 to 100%" },
  reaction_ticks: { block: "bot", key: "reaction_ticks", kind: "time", step: 0.01, label: "Reaction time", hint: "between decisions · 0.01 to 0.5 s" },
  steering_noise: { block: "bot", key: "steering_noise", kind: "ratio", step: 0.01, label: "Steering noise", hint: "random turn input · 0 to 0.25" },
} as const;
/** The Driver tab: the bot policy and, on top of it, an optional driver profile. */
export function DriverPanel({ id, draft, base, speed, units, locked, set }: {
  id: string;
  draft: Draft;
  base: Draft;
  /** Top speed as edited on the Drive tab, m/s. */
  speed: number;
  units: UnitSystem;
  locked?: boolean;
  set: (d: Draft) => void;
}) {
  const bot = draft.bot,
    was = base.bot,
    { preset, edited } = presetState(draft),
    choice = profileChoices(draft).value;
  const setBotField = <K extends keyof Bot>(key: K, v: Bot[K]) => bot && set(relabel({ ...draft, bot: { ...bot, [key]: v } }));
  const toggle = async (on: boolean) => {
    if (!on && draft.driver && !(await ask(`Switching the bot policy off also removes ${id}'s driver profile${draft.driver.label ? ` (${draft.driver.label})` : ""}.`, { title: "Turn the bot policy off?", yes: "Turn off", danger: true }))) return;
    set(setBot(draft, on));
  };
  const profile = (v: string) => {
    if (v === "none") {
      const { driver: _, ...rest } = draft;
      set(rest);
    } else if (v !== "custom") set(withPreset(draft, v));
  };
  return (
    <fieldset className="sheet" disabled={locked} role="tabpanel" data-testid="driver-panel">
      <p className="note">These settings change how the bot drives and decides. They never change the score directly.</p>
      <div className={"spec" + (!!bot !== !!was ? " changed" : "")}>
        <span className="k">
          Bot policy<Tip>when nobody drives {id}</Tip>
        </span>
        <div className="v">
          <label className="inline">
            <input type="checkbox" name="bot" checked={!!bot} onChange={(e) => toggle(e.target.checked)} />
            Bot controlled in matches
          </label>
          <p className="explain m">
            {bot
              ? "acts in driver-controlled phases, and in auto when the robot has no route · unlike the plain autopilot it prefers pieces no teammate is after, keeps collecting while its goal is inactive and climbs only the station it is assigned"
              : "without a policy the built-in autopilot still drives it: it decides every tick at full speed with no steering noise, and never defends"}
          </p>
        </div>
      </div>
      {bot && (
        <>
          <div className={"spec" + (was && was.role !== bot.role ? " changed" : "")}>
            <span className="k">
              Role<Tip>what it does in driver-controlled phases</Tip>
            </span>
            <div className="v">
              <Select aria-label="Bot role" value={bot.role} onValueChange={(v) => setBotField("role", v as Bot["role"])}>
                {(Object.keys(roles) as Bot["role"][]).map((x) => (
                  <option key={x}>{x}</option>
                ))}
              </Select>
              <p className="explain m">{roles[bot.role]}</p>
            </div>
          </div>
          <NumberRow f={botRows.speed_scale} units={units} value={bot.speed_scale} was={was?.speed_scale} set={(v) => setBotField("speed_scale", v)}
            explain={`drives at up to ${num(bot.speed_scale * 100)}% of top speed, ${show(speed * bot.speed_scale, "speed", units)}`} />
          <NumberRow f={botRows.reaction_ticks} units={units} value={bot.reaction_ticks} was={was?.reaction_ticks} set={(v) => setBotField("reaction_ticks", v)}
            explain={`decides every ${num(bot.reaction_ticks * TICK)} s (${bot.reaction_ticks} ${bot.reaction_ticks === 1 ? "tick" : "ticks"}) and holds its last command in between`} />
          <NumberRow f={botRows.steering_noise} units={units} value={bot.steering_noise} was={was?.steering_noise} set={(v) => setBotField("steering_noise", v)}
            explain={bot.steering_noise ? `adds a random turn of up to ±${num(bot.steering_noise)} of full turn command to each decision while driving, never while firing` : "no random steering"} />
        </>
      )}
      <h3>Driver profile</h3>
      <div className={"spec" + (differs(draft.driver?.label, base.driver?.label) ? " changed" : "")}>
        <span className="k">
          Profile<Tip>skill and consistency</Tip>
        </span>
        <div className="v">
          <Select aria-label="Driver profile" value={choice} disabled={!bot} onValueChange={profile}>
            {profileChoices(draft).options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </Select>
          <p className="explain m">
            {!bot
              ? "a driver profile needs a bot policy: the engine rejects one on a robot without it · switch the bot policy on first"
              : !draft.driver
                ? "the bot acts on every decision exactly as its policy says"
                : preset
                  ? preset.summary + (edited ? " · edited: the values below no longer match the preset" : "") + " · sets the three bot numbers above and every row below"
                  : "values set by hand or by an imported season"}
          </p>
        </div>
      </div>
      <p className="note">
        Presets are {presetProvenance.toLowerCase()}. {presetNote}
      </p>
      {bot && draft.driver && (
        <p className="note">
          The engine uses this profile only while the bot drives {id}: never while a person drives it or in a Coast phase, and in auto only when {id} has no route. A profile with only a label changes nothing. Its random draws are seeded per robot, so the same seed and settings repeat the same match.
        </p>
      )}
      {bot && (
        <div className={"spec" + (draft.driver?.pacing !== base.driver?.pacing ? " changed" : "")}>
          <span className="k">
            Match pacing<Tip>when it shoots and when it leaves to climb</Tip>
          </span>
          <div className="v">
            <label className="inline">
              <input type="checkbox" name="pacing" checked={draft.driver?.pacing !== false} onChange={(e) => set(setField(draft, "driver", "pacing", e.target.checked))} />
              Paces the match
            </label>
            <p className="explain m">
              {draft.driver?.pacing !== false
                ? "fills its hopper before shooting while its goal stays open, empties it once it starts, and leaves for a climb only when the time left requires it"
                : "shoots each piece as it picks it up, and starts its climb as soon as the endgame opens"}
              {draft.driver?.pacing === undefined && " · never set for this robot: comparisons pace it anyway, practice and matches do not until this switch has been set"}
            </p>
          </div>
        </div>
      )}
      {bot &&
        fields
          .filter((f) => f.block === "driver")
          .flatMap((f) => [
            <OptionalRow key={f.key} f={f} units={units} value={get(draft, "driver", f.key) as number | undefined} was={get(base, "driver", f.key) as number | undefined} set={(v) => set(setField(draft, "driver", f.key, v))} />,
            // The dwell sits after aim error, where the driver is lined up and about to act.
            ...(f.key === "aim_error"
              ? variations
                  .filter((v) => v.block === "driver")
                  .map((v) => (
                    <VariationRow key={v.key} v={v} value={draft.driver?.[v.key as "align_delay"]} was={base.driver?.[v.key as "align_delay"]} set={(x) => set(setField(draft, "driver", v.key, x))} />
                  ))
              : []),
          ])}
    </fieldset>
  );
}

/**
 * Two status lines for the bumper band: nominal or uncertain, and where the numbers came from.
 * `modified` is the engine's own finding (its calibration label) that the robot was edited
 * after the profile was applied; the stored status is shown as stored, never upgraded.
 */
export function Provenance({ robot, calibration, modified }: { robot: Pick<Robot, "reliability" | "driver">; calibration: CalibrationRef | null | undefined; modified?: boolean }) {
  return (
    <>
      <small className="m" data-testid="certainty">
        {certaintyText(robot).toUpperCase()}
      </small>
      <small className="m" data-testid="calibration">
        {calibrationText(calibration).toUpperCase()}
        {calibration && modified ? " · MODIFIED SINCE CALIBRATION" : ""}
      </small>
    </>
  );
}
