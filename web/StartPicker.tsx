// Where both builds of a head-to-head start: drag the robot on a small field, or type the numbers.
import { useRef } from "react";
import type { XYZ } from "./geometry";
import type { Robot, Season } from "./types";

const DEG = 180 / Math.PI;
/** A drag this close to the starting line, in meters, snaps to it. */
const SNAP = 0.2;

/** The nearest start the engine accepts for a robot this size: its whole turning circle on the field. */
export function onField([x, y, h]: XYZ, [l, w]: number[], size: number[]): XYZ {
  const r = Math.hypot(size[0], size[1]) / 2 + 0.001;
  const clamp = (v: number, max: number) => +Math.max(r, Math.min(max - r, v)).toFixed(3);
  return [clamp(x, l), clamp(y, w), h];
}

/**
 * The X that keeps a turned robot's leading edge where it is in the setup, so it stays over the
 * starting line and off whatever is behind it. Without a starting line it is the setup's own X.
 */
export function lineX({ start: [x, , h], profile: { size } }: Pick<Robot, "start" | "profile">, heading: number, zone?: { min: XYZ; max: XYZ }): number {
  if (!zone) return x;
  const reach = (a: number) => (Math.abs(size[0] * Math.cos(a)) + Math.abs(size[1] * Math.sin(a))) / 2;
  return +(x + Math.sign((zone.min[0] + zone.max[0]) / 2 - x) * (reach(h) - reach(heading))).toFixed(3);
}

export function StartPicker({ season, robots, slot, start, set, pick }: { season: Season; robots: Robot[]; slot: number; start: XYZ | null; set: (start: XYZ | null) => void; pick: (slot: number) => void }) {
  const svg = useRef<SVGSVGElement>(null);
  const grab = useRef<[number, number] | null>(null);
  const [l, w] = season.field,
    robot = robots[slot],
    home = robot.start,
    at = start ?? home,
    zones = (season.start_zones ?? []).filter((z) => z.side === robot.side),
    snapX = (h: number) => lineX(robot, h, zones[0]);
  const place = (p: XYZ) => set(onField(p, season.field, robot.profile.size));
  const point = (e: React.PointerEvent) => {
    const box = svg.current!.getBoundingClientRect();
    return [((e.clientX - box.left) / box.width) * l, ((box.bottom - e.clientY) / box.height) * w];
  };
  const box = (name: string, value: number, k: number, change: (v: number) => XYZ) => (
    <label>
      {name}
      <input
        key={value}
        type="number"
        step="any"
        defaultValue={+(value * k).toFixed(2)}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        onBlur={(e) => {
          const v = e.target.valueAsNumber;
          if (Number.isFinite(v) && v !== +(value * k).toFixed(2)) place(change(v / k));
          else e.target.value = String(+(value * k).toFixed(2));
        }}
      />
    </label>
  );
  return (
    <div className="start-picker" data-testid="start-picker">
      <svg
        ref={svg}
        viewBox={`0 0 ${l} ${w}`}
        style={{ aspectRatio: `${l} / ${w}` }}
        role="img"
        aria-label={`Field from above. ${robot.id} starts at X ${at[0].toFixed(2)}, Y ${at[1].toFixed(2)} meters.`}
        onPointerMove={(e) => {
          if (!grab.current) return;
          const [x, y] = point(e),
            to = x - grab.current[0];
          place([Math.abs(to - snapX(at[2])) < SNAP ? snapX(at[2]) : to, y - grab.current[1], at[2]]);
        }}
        onPointerUp={() => (grab.current = null)}
        onPointerCancel={() => (grab.current = null)}
      >
        {season.blocks.map((b, i) => (
          <rect
            key={i}
            className={"block" + (b.side == null ? "" : b.side ? " red" : " blue")}
            x={-b.size[0] / 2}
            y={-b.size[1] / 2}
            width={b.size[0]}
            height={b.size[1]}
            transform={`translate(${b.center[0]} ${w - b.center[1]}) rotate(${-(b.yaw ?? 0) * DEG})`}
          />
        ))}
        {zones.map((z, i) => (
          <rect key={"zone" + i} className={"zone " + (z.side ? "red" : "blue")} x={z.min[0]} y={w - z.max[1]} width={z.max[0] - z.min[0]} height={z.max[1] - z.min[1]} />
        ))}
        {!zones.length && <line className="line" x1={home[0]} x2={home[0]} y1={0} y2={w} />}
        {robots
          .map((r, i) => ({ r, i }))
          // The robot being placed is drawn last, so it stays on top of the others.
          .sort((a, b) => +(a.i === slot) - +(b.i === slot))
          .map(({ r, i }) => {
            const [x, y, h] = i === slot ? at : r.start,
              [a, b] = r.profile.size;
            return (
              <g
                key={r.id + i}
                className={"bot " + (r.side ? "red" : "blue") + (i === slot ? " on" : "")}
                transform={`translate(${x} ${w - y})`}
                onPointerDown={(e) => {
                  if (i !== slot) return pick(i);
                  const [px, py] = point(e);
                  grab.current = [px - x, py - y];
                  svg.current!.setPointerCapture(e.pointerId);
                }}
              >
                <g transform={`rotate(${-h * DEG})`}>
                  <rect x={-a / 2} y={-b / 2} width={a} height={b} rx={0.08} />
                  <rect className="nose" x={a / 2 - 0.08} y={-0.14} width={0.14} height={0.28} />
                </g>
                <text y={0.13}>{r.id}</text>
              </g>
            );
          })}
      </svg>
      <div className="start-numbers">
        {box("X (m)", at[0], 1, (v) => [v, at[1], at[2]])}
        {box("Y (m)", at[1], 1, (v) => [at[0], v, at[2]])}
        {box("Facing (°)", at[2], DEG, (v) => {
          const h = Math.max(-Math.PI, Math.min(Math.PI, v));
          return [Math.abs(at[0] - snapX(at[2])) < 0.002 ? snapX(h) : at[0], at[1], h];
        })}
        <button type="button" disabled={!start} onClick={() => set(null)}>
          Reset spot
        </button>
      </div>
      <p className="note">
        Drag {robot.id} to where both builds should start, or click another robot to use its spot. Your setup does not change.{" "}
        {zones.length
          ? `${robot.id}'s bumpers must overlap the bright starting line (${zones[0].source}); dragging near it snaps them onto it.`
          : `Dragging snaps to the dashed line, which is how far out ${robot.id} starts now. This game file has no starting line rule, so the simulator does not check one.`}
      </p>
    </div>
  );
}
