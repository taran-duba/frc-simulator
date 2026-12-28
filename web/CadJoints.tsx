/** What moves on the robot: each joint in plain words, opened in place to change it. */
import type { MotorOption } from "./bench";
import type { Assembly, JointRole, Setup, SetupJoint } from "./cad";
import { MaybeNumber } from "./CadBoxes";
import { cross, changeJoint, centre, removeJoint, rides, roundAxis, sameDrive, vector } from "./cadSetup";
import { axisWords, jointLine, roleOf, roles } from "./cadText";
import type { XYZ } from "./geometry";
import { Select } from "./Select";
import { Icon, Switch, Tip } from "./ui";
import { unit, type UnitSystem } from "./units";

export const motorName = (motors: MotorOption[]) => (id: string) => motors.find((m) => m.id === id)?.label ?? id;
/** Joints in the order of the roles, each with its index in the setup. */
export const byRole = (s: Setup) =>
  roles.flatMap(({ id }) => {
    const list = s.joints.flatMap((j, i) => (j.role === id ? [{ j, i }] : []));
    return list.length ? [{ role: id, list }] : [];
  });
/** Roles that need their end stops for the match to use them. */
const needsStops = (r: JointRole) => r === "Elevator" || r === "Arm" || r === "Climber";

function Editor({ a, setup, index, selected, motors, units, edit }: {
  a: Assembly;
  setup: Setup;
  index: number;
  selected: ReadonlySet<number>;
  motors: MotorOption[];
  units: UnitSystem;
  edit: (s: Setup) => void;
}) {
  const j = setup.joints[index];
  const change = (c: Partial<SetupJoint>) => edit(changeJoint(setup, index, c));
  const words = axisWords(j.axis, setup.up, setup.front);
  const along: Record<string, XYZ> = { "Left to right": cross(vector(setup.up), vector(setup.front)), "Front to back": vector(setup.front), "Up and down": vector(setup.up) };
  const travel = unit(j.kind === "Slider" ? "length" : "angle", units);
  const alike = setup.joints.filter((x) => x.role === j.role).length;
  const picked = [...selected].find((p) => roundAxis(a, p)) ?? [...selected][0];
  const parents = rides(setup, index);
  const far = j.kind === "Slider" ? 5 : 2 * Math.PI * 10;
  const stop = (k: 0 | 1, v: number | undefined) => {
    if (v === undefined || !j.limits) return;
    const next: [number, number] = [...j.limits];
    next[k] = v / travel.k;
    // The other stop gives way, so the first is never above the second.
    if (next[0] > next[1]) next[1 - k] = next[k];
    change({ limits: next });
  };
  return (
    <div className="cad-edit">
      <label>
        Name
        <input
          key={j.name}
          defaultValue={j.name}
          maxLength={64}
          spellCheck={false}
          onBlur={(e) => {
            const v = e.target.value.trim();
            if (v && v !== j.name) change({ name: v });
            else e.target.value = j.name;
          }}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
      </label>
      <label>
        What it is
        <Select aria-label={"What is " + j.name} value={j.role} onValueChange={(v) => change({ role: v as JointRole })}>
          {roles.map((r) => (
            <option key={r.id} value={r.id}>
              {r.label}
            </option>
          ))}
        </Select>
      </label>
      <label>
        How it moves
        <Select aria-label="How it moves" value={j.kind} onValueChange={(v) => change({ kind: v as SetupJoint["kind"], limits: undefined })}>
          <option value="Revolute">Turns</option>
          <option value="Slider">Slides</option>
        </Select>
      </label>
      <label>
        {j.kind === "Slider" ? "Slides along" : "Axle runs"}
        <Select aria-label="Direction" value={words ?? "slant"} onValueChange={(v) => along[v] && change({ axis: along[v] })}>
          {Object.keys(along).map((k) => (
            <option key={k}>{k}</option>
          ))}
          {!words && <option value="slant">At a slant, from the CAD</option>}
        </Select>
      </label>
      {j.kind === "Revolute" && (
        <div className="cad-axle">
          <button type="button" disabled={picked === undefined} onClick={() => change({ origin: centre(a, [picked]), ...(roundAxis(a, picked) ? { axis: roundAxis(a, picked)! } : {}) })}>
            Put the axle through the picked part
          </button>
          <Tip label="About the axle">Click the shaft, wheel or bearing it turns on, then press this. The yellow arrow shows where the axle is.</Tip>
        </div>
      )}
      <label>
        Motor
        <Select aria-label="Motor" value={j.motor ?? ""} onValueChange={(v) => change(v ? { motor: v, motors: j.motors ?? 1 } : { motor: undefined, motors: undefined, ratio: undefined })}>
          <option value="">Not set</option>
          {motors.map((m) => (
            <option key={m.id} value={m.id}>
              {m.label}
            </option>
          ))}
          {j.motor && !motors.some((m) => m.id === j.motor) && <option value={j.motor}>{j.motor}</option>}
        </Select>
      </label>
      {j.motor && (
        <>
          <label>
            How many motors
            <MaybeNumber label="How many motors" value={j.motors ?? 1} min={1} max={16} digits={0} suffix="" set={(v) => change({ motors: Math.round(v ?? 1) })} />
          </label>
          <div className="cad-line">
            <span>
              Gear ratio <Tip label="About the gear ratio">Motor turns for one turn of this part. An MK4i L2 swerve module is 6.75.</Tip>
            </span>
            <MaybeNumber label="Gear ratio" value={j.ratio} min={0.01} max={10000} digits={3} suffix=": 1" placeholder="?" set={(ratio) => change({ ratio })} />
          </div>
          {alike > 1 && (
            <button type="button" className="quiet" onClick={() => edit(sameDrive(setup, index))}>
              Use this motor and ratio for all {alike} {roleOf(j.role).many.toLowerCase()}
            </button>
          )}
        </>
      )}
      <div className="cad-stops">
        <Switch name="End stops" label={j.limits ? "Has end stops" : "No end stops"} on={!!j.limits} set={(on) => change({ limits: on ? [0, j.kind === "Slider" ? 0.5 : Math.PI / 2] : undefined })} />
        <Tip label="About end stops">How far it can go each way, counted from where the CAD shows it.</Tip>
        {j.limits && (
          <span className="cad-range">
            <MaybeNumber label="Lowest" value={j.limits[0] * travel.k} min={-far * travel.k} max={far * travel.k} digits={1} suffix="" set={(v) => stop(0, v)} />
            to
            <MaybeNumber label="Highest" value={j.limits[1] * travel.k} min={-far * travel.k} max={far * travel.k} digits={1} suffix={travel.label} set={(v) => stop(1, v)} />
          </span>
        )}
      </div>
      {!j.limits && needsStops(j.role) && <p className="note">Set the end stops, or the match cannot tell how far it reaches.</p>}
      <label>
        Mounted on
        <Select aria-label="Mounted on" value={j.parent ?? ""} onValueChange={(v) => change({ parent: v === "" ? undefined : +v })}>
          <option value="">The frame</option>
          {parents.map((g) => (
            <option key={g} value={g}>
              {setup.joints.find((x) => x.group === g)?.name ?? setup.groups[g].name}
            </option>
          ))}
        </Select>
      </label>
      <p className="note">
        Moves {setup.groups[j.group].parts.length} {setup.groups[j.group].parts.length === 1 ? "part" : "parts"}. Click parts in the model, or shift-click them in the list below, to add more or take some off.
      </p>
      <button type="button" className="quiet" onClick={() => edit(removeJoint(setup, index))}>
        Remove this joint. Its parts stay on the robot
      </button>
    </div>
  );
}

export function Joints({ a, setup, active, selected, motors, units, focus, edit }: {
  a: Assembly;
  setup: Setup;
  /** The joint opened for changes. */
  active: number | null;
  selected: ReadonlySet<number>;
  motors: MotorOption[];
  units: UnitSystem;
  focus: (joint: number | null) => void;
  edit: (s: Setup) => void;
}) {
  const name = motorName(motors);
  return (
    <div className="card">
      <div className="card-head">
        <h3>What moves</h3>
        <Tip label="About moving parts">Joints tell the match what the robot can do. A drive wheel with a motor and a ratio gives the top speed; an elevator with end stops gives its reach.</Tip>
      </div>
      {setup.joints.length ? (
        <ul className="cad-joints">
          {byRole(setup).map(({ role, list }) => (
            <li key={role}>
              <p className="cad-role">
                {list.length > 1 ? roleOf(role).many : roleOf(role).label} <small>{roleOf(role).does}</small>
              </p>
              {list.map(({ j, i }) => (
                <div key={i} className={"cad-joint" + (i === active ? " open" : "")}>
                  <button type="button" className="cad-row" aria-expanded={i === active} onClick={() => focus(i === active ? null : i)}>
                    <b>{j.name}</b>
                    <span>{jointLine(j, setup, name)}</span>
                    <Icon name={i === active ? "close" : "build"} />
                  </button>
                  {i === active && <Editor a={a} setup={setup} index={i} selected={selected} motors={motors} units={units} edit={edit} />}
                </div>
              ))}
            </li>
          ))}
        </ul>
      ) : (
        <p className="empty">Nothing moves yet. This kind of file does not say what turns or slides.</p>
      )}
      <p className="note">
        <b>To add one:</b> click its parts in the model or in the list below, shift-click for more than one, then choose what they are in the bar under the model.
      </p>
    </div>
  );
}
