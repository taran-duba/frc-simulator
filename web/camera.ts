import { Quaternion, Vector3 } from "three";
import type { XYZ } from "./geometry";
import type { Frame, Season } from "./types";

type View = { eye: XYZ; target: XYZ; hide?: number };
export function cameraView(
  name: string,
  s: Pick<Season, "field" | "robots" | "driver_station_y">,
  robots: Frame["snap"]["robots"],
): View | undefined {
  if (name === "orbit") return;
  const i = Number(name.replace(/^\D+/, ""));
  const [length, width] = s.field;
  if (name.startsWith("station")) {
    const side = i < 3 ? 0 : 1,
      index = i % 3;
    const y =
      s.driver_station_y?.[side][index] ??
      (width * ((side ? index : 2 - index) + 0.5)) / 3;
    // Sit just inside the wall so opaque tessellated acrylic won't occlude the field.
    return {
      eye: [side ? length - 0.12 : 0.12, y, 1.65],
      target: [length / 2, width / 2, 0.68],
    };
  }
  if (!robots[i]) return;
  const { pose } = robots[i],
    [x, y, z] = pose.pos;
  const [a, , h] = s.robots[i].profile.size;
  if (name.startsWith("first")) {
    const q = new Quaternion(...pose.rotation);
    const eye = new Vector3(a * 0.35, 0, h / 2 + 0.08)
      .applyQuaternion(q)
      .add(new Vector3(...pose.pos));
    const target = new Vector3(1, 0, -0.09).applyQuaternion(q).add(eye);
    return { eye: eye.toArray(), target: target.toArray(), hide: i };
  }
  const dx = Math.cos(pose.heading),
    dy = Math.sin(pose.heading);
  const behind = Math.max(1.8, a * 3);
  const clamp = (n: number, m: number) => Math.max(0.1, Math.min(n, m - 0.1));
  return {
    eye: [
      clamp(x - dx * behind, length),
      clamp(y - dy * behind, width),
      z + h / 2 + 1.45,
    ],
    target: [x + dx * 0.95, y + dy * 0.95, z + h / 2],
  };
}
