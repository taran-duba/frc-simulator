// The battery and motor model of one robot: the switch in Setup and the rows of the builder's Drive
// tab. The numbers are the robot's own `power` block; the engine checks and uses them.
import partsFile from "../data/parts.json";
import { useState, type ReactNode } from "react";
import { controllerLimits, guessText } from "./driving";
import { NumberBox } from "./Fields";
import { Select } from "./Select";
import { Icon, Switch, Tip } from "./ui";
import { show, unit, type UnitSystem } from "./units";
import type { Power, Robot } from "./types";

type Charge = Power["battery"]["charge"];
const charges: { id: Charge; note: string }[] = [
  { id: "Fresh", note: "charged and healthy" },
  { id: "Used", note: "one hard match, not charged" },
  { id: "Tired", note: "old and worn" },
];
const motors = partsFile.motors as { id: string; label: string; free_speed: number; stall_current: number }[];
const inUse = (p?: Power) => !!p && !p.off;

export function BatterySwitch({ r, locked, set }: { r: Robot; locked: boolean; set: (on: boolean, charge?: Charge) => void }) {
  const on = inUse(r.power),
    guess = r.power && guessText(r.power);
  return (
    <>
      <div className="cad-line">
        <span>
          Battery and motors{" "}
          <Tip label="About the battery and motors">
            {r.id} drives on real motor curves and a battery that sags under load and drains over the match. Switching it resets the run. Bots and comparisons use it for this robot too.
          </Tip>
        </span>
        <Switch name="Battery and motors" label={on ? "On" : "Off"} on={on} set={(v) => set(v)} disabled={locked} />
      </div>
      {on && r.power && (
        <>
          <div className="segmented wide" role="group" aria-label="Battery charge">
            {charges.map((c) => (
              <button key={c.id} className={r.power!.battery.charge === c.id ? "on" : ""} aria-pressed={r.power!.battery.charge === c.id} disabled={locked} title={c.id + ": " + c.note} onClick={() => r.power!.battery.charge !== c.id && set(true, c.id)}>
                {c.id}
              </button>
            ))}
          </div>
          {guess && <p className="note">{guess} Set your own under Build, Drive.</p>}
        </>
      )}
    </>
  );
}

const limits = ["stator_limit", "supply_limit", "sustained_limit"] as const;
const Row = ({ title, tip, guessed, changed, children }: { title: string; tip: string; guessed?: boolean; changed?: boolean; children: ReactNode }) => (
  <div className={"spec" + (changed ? " changed" : "")}>
    <span className="k">
      {title} <Tip label={"About " + title.toLowerCase()}>{tip}</Tip>
      {guessed && <small>typical value</small>}
    </span>
    <div className="v power-row">{children}</div>
  </div>
);
type Fitted = { motor: string; count: number };

export function PowerControls({
  power,
  was,
  speed,
  units,
  set,
  typical,
}: {
  power?: Power;
  was?: Power;
  /** The spec sheet's top speed as edited, m/s. */
  speed: number;
  units: UnitSystem;
  set: (p: Power | undefined) => void;
  /** Typical parts for this robot, from the engine. */
  typical?: () => Promise<Power>;
}) {
  const [error, fail] = useState("");
  const on = inUse(power);
  const toggle = async (v: boolean) => {
    fail("");
    if (power) return set({ ...power, off: v ? undefined : true });
    if (!v || !typical) return;
    try {
      set(await typical());
    } catch (e) {
      fail(String(e));
    }
  };
  type Part = "drive" | "shooter" | "intake" | "feeder" | "arm" | "climber";
  // Editing a part makes it the robot's own. The drive's current limits stay a guess of their own.
  const edit = (part: Part, patch: Record<string, unknown>, guess: string = part) => {
    const left = (power!.guessed ?? []).flatMap((g) => (g !== guess ? [g] : g === "drive" ? ["limits"] : []));
    set({ ...power!, [part]: { ...power![part], ...patch }, guessed: left });
  };
  const limit = (key: string, v: number | undefined) => edit("drive", { [key]: v }, "limits");
  const guessed = (part: string) => !!power?.guessed?.includes(part);
  const differs = (part: Part) => JSON.stringify(power?.[part]) !== JSON.stringify(was?.[part]);
  const motor = (part: Part, m: Fitted, per = 1, most = 8) => (
    <>
      <Select aria-label={part + " motor"} value={m.motor} onValueChange={(v) => edit(part, { motor: v })}>
        {motors.map((x) => (
          <option key={x.id} value={x.id}>
            {x.label}
          </option>
        ))}
      </Select>
      <NumberBox label={part + " motor count"} suffix={m.count === 1 ? "motor" : "motors"} value={m.count} min={per} max={most} step={1} onChange={(v) => edit(part, { count: Math.max(per, Math.round(v / per) * per) })} />
    </>
  );
  const length = unit("length", units);
  const size = (part: "drive" | "shooter", v: number) => (
    <NumberBox label={part + " wheel diameter"} suffix={length.label + " wheel"} value={Number((v * length.k).toFixed(2))} min={0.04 * length.k} max={0.4 * length.k} step={0.01} onChange={(x) => edit(part, { wheel_diameter: x / length.k })} />
  );
  // A limit that is not set is no limit, as the engine reads it.
  const amps = (key: (typeof limits)[number], label: string, start: number) => {
    const v = power?.drive[key];
    return v === undefined ? (
      <button type="button" className="quiet" onClick={() => limit(key, start)}>
        {key === "sustained_limit" ? "Limit current after 1 s" : `Limit ${label} current`}
      </button>
    ) : (
      <span className="power-limit">
        <NumberBox label={"drive " + label + " limit"} suffix={"A " + label} value={v} min={5} max={800} step={1} onChange={(x) => limit(key, x)} />
        <button type="button" className="icon-button" aria-label={"No " + label + " limit"} title={"No " + label + " limit"} onClick={() => limit(key, undefined)}>
          <Icon name="close" size={12} />
        </button>
      </span>
    );
  };
  const load = (part: "intake" | "feeder" | "arm", title: string) => {
    const m = power?.[part];
    return (
      m && (
        <Row key={part} title={title} guessed={guessed(part)} changed={differs(part)} tip="The current is what one motor draws while it works. Measure it on the robot if you can.">
          {motor(part, m)}
          <NumberBox label={part + " current"} suffix="A each" value={m.load} min={0.5} max={Math.floor((motors.find((x) => x.id === m.motor)?.stall_current ?? 200) / 2)} step={1} onChange={(v) => edit(part, { load: v })} />
        </Row>
      )
    );
  };
  const drive = power?.drive;
  const free = drive ? (((motors.find((m) => m.id === drive.motor)?.free_speed ?? 0) / drive.ratio) * drive.wheel_diameter) / 2 : 0;
  return (
    <div data-testid="power-controls">
      <div className={"spec" + (inUse(power) !== inUse(was) ? " changed" : "")}>
        <span className="k">
          Battery and motors
          <Tip label="About the battery and motors">Drives on the motors' own curves and current limits, with a battery that sags and drains. It replaces Acceleration and the response model.</Tip>
        </span>
        <div className="v">
          <Switch name="Battery and motors" label={on ? "On" : "Off"} on={on} set={(v) => void toggle(v)} disabled={!power && !typical} />
          <p className="explain m">
            {on ? "speed and acceleration come from the motors, the gearing, the weight and the voltage left" : "every match starts and ends with the same acceleration"}
          </p>
          {error && <p className="review">{error}</p>}
        </div>
      </div>
      {on && power && drive && (
        <>
          <Row title="Battery" guessed={guessed("battery")} changed={JSON.stringify(power.battery) !== JSON.stringify(was?.battery)} tip="Fresh is a healthy, charged battery. Used has played one hard match (5.4 of 18 Ah) and was not charged again. Tired is old, with high resistance.">
            <Select aria-label="Battery" value={power.battery.charge} onValueChange={(v) => set({ ...power, battery: { ...power.battery, charge: v as Charge } })}>
              {charges.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.id} · {c.note}
                </option>
              ))}
            </Select>
          </Row>
          <Row title="Drive motors" guessed={guessed("drive")} changed={(["motor", "count", "ratio", "wheel_diameter", "neutral"] as const).some((k) => drive[k] !== was?.drive[k])} tip="Count only the motors that drive, not the ones that steer.">
            {motor("drive", drive, 2, 16)}
            <NumberBox label="drive gear ratio" suffix="to 1" value={drive.ratio} min={0.5} max={100} step={0.01} onChange={(v) => edit("drive", { ratio: v })} />
            {size("drive", drive.wheel_diameter)}
            <Select aria-label="When the stick is released" value={drive.neutral ?? "Brake"} onValueChange={(v) => edit("drive", { neutral: v })}>
              <option value="Brake">Brake when released</option>
              <option value="Coast">Coast when released</option>
            </Select>
            <p className="explain m">
              free speed {show(free, "speed", units)}
              {free < speed ? `, below the ${show(speed, "speed", units)} top speed, so the robot never reaches it` : ""}
            </p>
          </Row>
          <Row
            title="Drive current limits"
            guessed={guessed("limits") || guessed("drive")}
            changed={limits.some((k) => drive[k] !== was?.drive[k])}
            tip="Per motor, as set in the robot's code. Stator current sets how hard the robot pushes. Supply current is what the battery feels, so a high limit can brown the robot out. If your code sets no limit, the motor controller still has its own: since 2025 a Kraken or Falcon stops at 120 A stator and 70 A supply, and drops to 40 A supply after a second."
          >
            {amps("stator_limit", "stator", 120)}
            {amps("supply_limit", "supply", 40)}
            {amps("sustained_limit", "after 1 s", 40)}
            {(guessed("limits") || guessed("drive") || limits.some((k) => drive[k] !== controllerLimits(drive.motor)[k])) && (
              <button type="button" className="quiet" onClick={() => edit("drive", controllerLimits(drive.motor), "limits")}>
                My code sets no limits
              </button>
            )}
          </Row>
          {power.shooter && (
            <Row title="Shooter motors" guessed={guessed("shooter")} changed={differs("shooter")} tip="A heavier wheel loses less speed with each piece and takes longer to spin up.">
              {motor("shooter", power.shooter)}
              <NumberBox label="shooter gear ratio" suffix="to 1" value={power.shooter.ratio} min={0.1} max={50} step={0.01} onChange={(v) => edit("shooter", { ratio: v })} />
              {size("shooter", power.shooter.wheel_diameter)}
              <NumberBox label="shooter wheel inertia" suffix="g m²" value={Number((power.shooter.inertia * 1000).toFixed(2))} min={0.01} max={500} step={0.01} onChange={(v) => edit("shooter", { inertia: v / 1000 })} />
            </Row>
          )}
          {load("intake", "Intake motors")}
          {load("feeder", "Feeder motors")}
          {load("arm", "Arm motors")}
          {power.climber && (
            <Row title="Climber motors" guessed={guessed("climber")} changed={differs("climber")} tip="A weak battery or a heavy robot climbs slower.">
              {motor("climber", power.climber)}
            </Row>
          )}
          <p className="note">
            {guessText(power) ?? "Every part is set for this robot."} Not modelled: motor heat and tripped breakers.
          </p>
        </>
      )}
    </div>
  );
}
