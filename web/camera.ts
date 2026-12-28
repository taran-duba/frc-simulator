import { Quaternion, Vector3 } from "three";
import type { XYZ } from "./geometry";
import type { Frame, Season } from "./types";

type View = {
  eye: XYZ;
  target: XYZ;
  hide?: number;
  fov?: number;
  wall?: number;
};

// Presentation only. Smooth the translation, preserving a constant pitch and yaw.
export class FollowCamera {
  private name = "";
  private last = 0;
  private position = new Vector3();
  moving = false;

  sample(name: string, view: View | undefined, now: number) {
    const reset = this.name !== name || now - this.last > 250;
    const dt = Math.max(0, now - this.last);
    this.name = name;
    this.last = now;
    this.moving = false;
    if (!view || !name.startsWith("follow")) return view;
    const desired = new Vector3(...view.eye);
    if (reset) {
      this.position.copy(desired);
      return view;
    }
    const gap = desired.clone().sub(this.position);
    gap.x *= Math.exp(-dt / 105);
    gap.y *= Math.exp(-dt / 85);
    gap.z *= Math.exp(-dt / 160);
    this.position.copy(desired).sub(gap);
    this.moving = gap.lengthSq() > 1e-6;
    if (!this.moving) {
      this.position.copy(desired);
      return view;
    }
    // Bound visible lag without changing the filter's time response.
    gap.clampLength(0, 0.58);
    return {
      ...view,
      eye: desired.sub(gap).toArray(),
      target: new Vector3(...view.target).sub(gap).toArray(),
    };
  }
}
/** Eye height of a standing driver, m. Estimate: a 1.75 m person in shoes. */
const EYE = 1.65;
/** How far behind the wall a driver stands, m. Estimate: the controls lie on a shelf between them. */
const BACK = 0.6;
/** The station index of a robot: three per alliance, in the order of the season's robots. */
export function stationOf(robots: Pick<Season["robots"][number], "side">[], slot: number) {
  const side = robots[slot]?.side ?? 0;
  const place = robots.slice(0, slot).filter((r) => r.side === side).length;
  return side * 3 + Math.min(2, place);
}
/** The camera that keeps the whole field in view from above, leaning a little toward the driver. */
function above([length, width]: [number, number], aspect: number): View {
  const fov = 40,
    lean = 0.3,
    edge = Math.tan((fov * Math.PI) / 360) * 0.97;
  // Camera axes for a view leaning `lean` rad from straight down, along the field's width.
  const [sin, cos] = [Math.sin(lean), Math.cos(lean)];
  const fits = (d: number) =>
    [-1, 1].every((v) => {
      const y = (v * width) / 2,
        depth = d + y * sin;
      return depth > 0 && Math.abs(y * cos) <= edge * depth && length / 2 <= edge * aspect * depth;
    });
  let d = 2;
  while (!fits(d) && d < 200) d *= 1.02;
  return { eye: [length / 2, width / 2 - d * sin, d * cos], target: [length / 2, width / 2, 0], fov };
}
export function cameraView(
  name: string,
  s: Pick<Season, "field" | "robots" | "driver_station_y">,
  robots: Frame["snap"]["robots"],
  aspect = 16 / 9,
): View | undefined {
  if (name === "orbit") return;
  if (name === "top") return above(s.field, aspect);
  const i = Number(name.replace(/^\D+/, ""));
  const [length, width] = s.field;
  if (name.startsWith("station")) {
    const side = i < 3 ? 0 : 1,
      index = i % 3;
    const y =
      s.driver_station_y?.[side][index] ??
      (width * ((side ? index : 2 - index) + 0.5)) / 3;
    // The driver stands behind the wall and looks through it: the renderer leaves the wall out,
    // since tessellated acrylic is opaque.
    return {
      eye: [side ? length + BACK : -BACK, y, EYE],
      target: [length / 2, width / 2, 0.68],
      wall: side ? length : 0,
    };
  }
  if (!robots[i]) return;
  const { pose } = robots[i],
    [x, y, z] = pose.pos;
  const [a, b, h] = s.robots[i].profile.size;
  if (name.startsWith("first")) {
    const q = new Quaternion(...pose.rotation);
    const eye = new Vector3(a * 0.35, 0, h / 2 + 0.08)
      .applyQuaternion(q)
      .add(new Vector3(...pose.pos));
    const target = new Vector3(1, 0, -0.09).applyQuaternion(q).add(eye);
    return { eye: eye.toArray(), target: target.toArray(), hide: i };
  }
  // Look downfield from the driver's side even while strafing or spinning.
  const side = s.robots[i].side;
  const direction = side === 0 ? 1 : -1;
  const scale = Math.max(1, a / 0.9, b / 0.9, h / 0.8);
  return {
    eye: [x - direction * 3.35 * scale, y, z + 1.94 * scale],
    target: [x + direction * 0.65 * scale, y, z],
    fov: 57,
    wall: side === 0 ? 0 : length,
  };
}
