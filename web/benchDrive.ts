// What turns what, for display: the engine works the real speeds out while it runs.
import type { Belt, Motor, MotorOption, Roller } from "./bench";
import type { Sketch } from "./benchSketch";

type Turning = Roller | Belt;
export const turning = (b: Sketch): Turning[] => [...b.rollers, ...b.belts];
const find = (b: Sketch, id: string) => turning(b).find((x) => x.id === id);
/** The part at the end of a chain of gears, and this part's turns per turn of it. Null for a loop. */
export function root(b: Sketch, id: string): { id: string; gear: number } | null {
  let at = find(b, id),
    gear = 1;
  for (let k = 0; at && k <= turning(b).length; k++) {
    if (!at.follows) return { id: at.id, gear };
    gear *= at.follows[1];
    at = find(b, at.follows[0]);
  }
  return null;
}
/** The motor that turns a part through any gearing, and the part's turns per turn of the motor. */
export function motorOf(b: Sketch, id: string): { motor: Motor; on: string; gear: number } | null {
  const mine = root(b, id);
  if (!mine) return null;
  for (const x of turning(b)) {
    const r = x.drive && root(b, x.id);
    if (x.drive && r && r.id === mine.id) return { motor: x.drive, on: x.id, gear: mine.gear / r.gear / x.drive.ratio };
  }
  return null;
}
/** Motor figures are quoted at 12 V. */
const RATED = 12;
/** Speed with nothing touching it, rad/s, counter-clockwise positive. Null when nothing drives it or the motor is not listed. */
export function freeSpeed(b: Sketch, id: string, motors: MotorOption[]): number | null {
  const m = motorOf(b, id),
    spec = motors.find((x) => x.id === m?.motor.motor);
  return m && spec ? (spec.free_speed * m.motor.volts * m.gear) / RATED : null;
}
/** Speed of the tread, m/s, always positive. */
export function surfaceSpeed(b: Sketch, id: string, motors: MotorOption[]): number | null {
  const w = freeSpeed(b, id, motors),
    r = find(b, id)?.radius;
  return w === null || r === undefined ? null : Math.abs(w) * r;
}
/** Parts this one may be geared to: any whose own gearing does not lead back here. */
export const leaders = (b: Sketch, id: string): Turning[] => turning(b).filter((x) => x.id !== id && root(b, x.id) && !leadsTo(b, x.id, id));
function leadsTo(b: Sketch, from: string, to: string): boolean {
  let at = find(b, from);
  for (let k = 0; at?.follows && k <= turning(b).length; k++) {
    if (at.follows[0] === to) return true;
    at = find(b, at.follows[0]);
  }
  return false;
}
