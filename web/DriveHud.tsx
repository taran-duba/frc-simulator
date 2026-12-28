// What a driver reads while driving: one strip of numbers, and in the driver view the clock, the
// cameras and the warnings over the field. Every entry comes from the season and the robot; an entry
// they have no use for is left out.
import { useRef, type ReactNode } from "react";
import { goalName, goalText, Linger, mmss, pieceNames, seconds } from "./driving";
import { stationOf } from "./camera";
import { Icon, Meter } from "./ui";
import { show, type UnitSystem } from "./units";
import type { Frame, Season } from "./types";
import "./driving.css";

type Shown = { s: Season; frame: Frame; human: number; units: UnitSystem; device: string; lost: string | null };
const Entry = ({ label, wide, alarm, note, children }: { label: string; wide?: boolean; alarm?: boolean; note?: ReactNode; children: ReactNode }) => (
  <div className={"hud-entry" + (wide ? " long" : "") + (alarm ? " alarm" : "")}>
    <dt>{label}</dt>
    <dd>
      <b className="m">{children}</b>
      {note != null && <small>{note}</small>}
    </dd>
  </div>
);

export function DriveStrip({ s, frame, human, units, device, full }: Shown & {
  /** Every entry, for the driver view, where the clock already tells the goal. Otherwise one short row. */
  full: boolean;
}) {
  const slipping = useRef(new Linger(30)),
    limited = useRef(new Linger(30));
  const v = frame.view;
  const body = frame.snap.robots[human];
  if (!v || !body) return null;
  const { tick } = frame.snap,
    p = body.power,
    names = pieceNames(s),
    robot = s.robots[human],
    cut = robot.power?.brownout ?? 6.75;
  const slip = slipping.current.see(!!p?.slipping, tick),
    held = limited.current.see(!!p?.limited, tick);
  return (
    <dl className="hud-strip" data-testid="drive-strip" aria-label={"Driving " + robot.id}>
      {!full && v.goal && (
        <Entry label={goalName(s, robot.side)} wide alarm={!v.goal.open} note={goalText(v.goal, "").replace(/^ *(open|closed)(, )?/, "")}>
          {v.goal.open ? "Open" : "Closed"}
        </Entry>
      )}
      {v.counts.map((c) => (
        <Entry key={c.kind} label={(names[c.kind] ?? "Pieces") + " scored"}>
          {c.scored}
        </Entry>
      ))}
      {v.capacity > 0 && (
        <Entry label="In the robot" note={"of " + v.capacity}>
          {v.held}
        </Entry>
      )}
      <Entry label="Last cycle" note={v.mean_cycle === undefined ? undefined : "average " + seconds(v.mean_cycle)}>
        {v.last_cycle === undefined ? "none" : seconds(v.last_cycle)}
      </Entry>
      <Entry label="Speed" note={slip ? "wheels slipping" : held ? "at current limit" : ""}>
        {show(Math.hypot(body.pose.vel[0], body.pose.vel[1]), "speed", units)}
      </Entry>
      {p && (
        <Entry label="Battery" alarm={p.volts < cut + 1} note={`lowest ${p.lowest.toFixed(1)} V`}>
          {p.volts.toFixed(1)} V
        </Entry>
      )}
      {full && p && (
        <Entry label="Current" note={<Meter value={p.amps} max={400} label="Current drawn" />}>
          {Math.round(p.amps)} A
        </Entry>
      )}
      {full && p?.shooter !== undefined && (
        <Entry label="Shooter speed">{Math.round(p.shooter * 100)}%</Entry>
      )}
      {full && v.aim && (
        <Entry label="Aim" wide note={v.aim.in_range ? "in range" : v.aim.state === "Out of range" ? undefined : "out of range"}>
          {v.aim.state}
        </Entry>
      )}
      {full && v.sensors.length > 0 && (
        <Entry label="Sensors triggered" wide>
          {v.sensors
            .filter((x) => x.on)
            .map((x) => x.label)
            .join(", ") || "none"}
        </Entry>
      )}
      {full && <Entry label="Driving with">{device}</Entry>}
    </dl>
  );
}

/** Warnings that must not be missed. The brownout sign stays a full second so that it can be read. */
export function DriveSigns({ frame, human, lost }: Pick<Shown, "frame" | "human" | "lost">) {
  const brownout = useRef(new Linger(100));
  const p = frame.snap.robots[human]?.power;
  const out = brownout.current.see(!!p?.brownout, frame.snap.tick);
  return (
    <div className="hud-signs" role="status">
      {out && (
        <p className="hud-sign brownout" data-testid="brownout">
          <b>Brownout</b> Motors cut out. The battery fell to {p?.lowest.toFixed(1)} V.
        </p>
      )}
      {lost && frame.running && <p className="hud-sign">{lost}</p>}
    </div>
  );
}

export const driverCameras = (s: Season, human: number) =>
  [
    ["station" + stationOf(s.robots, human), "Station"],
    ["follow" + human, "Follow"],
    ["top", "Above"],
    ["first" + human, "On robot"],
  ] as const;

export function DriverOverlay({
  s,
  frame,
  human,
  camera,
  setCamera,
  toggle,
  reset,
  leave,
}: Shown & { camera: string; setCamera: (c: string) => void; toggle: () => void; reset: () => void; leave: () => void }) {
  const v = frame.view,
    { score, done } = frame.snap,
    robot = s.robots[human];
  // A focused button would take the space bar from the robot.
  const press = (act: () => void) => () => {
    (document.activeElement as HTMLElement | null)?.blur();
    act();
  };
  return (
    <>
      {v && (
        <div className="hud-pill" data-testid="drive-clock">
          <span className="hud-score blue m" aria-label="Blue score">
            {score[0]}
          </span>
          <div>
            <b className="m">{done ? "0:00" : mmss(v.remaining ?? frame.snap.tick)}</b>
            <span>
              {done ? "Match over" : v.phase}
              {!done && v.goal ? " · " + goalText(v.goal, goalName(s, robot.side)) : ""}
            </span>
          </div>
          <span className="hud-score red m" aria-label="Red score">
            {score[1]}
          </span>
        </div>
      )}
      <div className="hud-tools">
        <span className="segmented" role="group" aria-label="Camera">
          {driverCameras(s, human).map(([id, label]) => (
            <button key={id} className={camera === id ? "on" : ""} aria-pressed={camera === id} onClick={press(() => setCamera(id))}>
              {label}
            </button>
          ))}
        </span>
        <button className="icon-button" aria-label={frame.running ? "Pause" : "Run"} title={frame.running ? "Pause" : "Run"} disabled={done} onClick={press(toggle)}>
          <Icon name={frame.running ? "pause" : "play"} />
        </button>
        <button className="icon-button" aria-label="Reset" title="Back to the starting positions" disabled={frame.running} onClick={press(reset)}>
          <Icon name="reset" />
        </button>
        <button className="icon-button" aria-label="Leave driver view" title="Leave driver view (Esc)" onClick={press(leave)}>
          <Icon name="close" />
        </button>
      </div>
    </>
  );
}
