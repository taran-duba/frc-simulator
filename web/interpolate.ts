import { Quaternion } from "three";
import type { Frame } from "./types";
import type { XYZ } from "./geometry";

export function blend(a: XYZ, b: XYZ, t: number): XYZ {
  return [
    a[0] + (b[0] - a[0]) * t,
    a[1] + (b[1] - a[1]) * t,
    a[2] + (b[2] - a[2]) * t,
  ];
}
// Positions and rotations alone are blended. Discrete state always comes from Rust, and so do piece
// rotations and squashed shapes: those two come from one snapshot, so they always match.
export class DisplayFrames {
  private previous?: Frame;
  private current?: Frame;
  private received = 0;
  push(frame: Frame, now = performance.now()) {
    if (frame === this.current) return;
    this.previous = this.current;
    this.current = frame;
    this.received = now;
  }
  sample(now = performance.now()) {
    const frame = this.current!,
      a = this.previous,
      b = frame.snap;
    if (
      !frame.running ||
      !a ||
      a.epoch !== frame.epoch ||
      a.snap.tick >= b.tick
    )
      return b;
    const t = Math.max(
      0,
      (now - this.received) /
        Math.min(100, ((b.tick - a.snap.tick) * 10) / frame.speed),
    );
    if (t >= 1) return b;
    return {
      ...b,
      robots: b.robots.map((r, i) => {
        const from = a.snap.robots[i].pose,
          to = r.pose;
        const rotation = new Quaternion(...from.rotation).slerp(
          new Quaternion(...to.rotation),
          t,
        );
        const diff = to.heading - from.heading;
        return {
          ...r,
          pose: {
            ...to,
            pos: blend(from.pos, to.pos, t),
            rotation: rotation.toArray(),
            heading:
              from.heading + Math.atan2(Math.sin(diff), Math.cos(diff)) * t,
          },
        };
      }),
      pieces: b.pieces.map((p, i) => {
        const q = a.snap.pieces[i];
        return q && p && Math.hypot(q[0] - p[0], q[1] - p[1], q[2] - p[2]) < 2
          ? blend(q, p, t)
          : p;
      }),
      blocks: b.blocks?.map((m) => {
        const from = a.snap.blocks?.find((x) => x.index === m.index);
        return from
          ? {
              ...m,
              position: blend(from.position, m.position, t),
              rotation: new Quaternion(...from.rotation)
                .slerp(new Quaternion(...m.rotation), t)
                .toArray() as [number, number, number, number],
            }
          : m;
      }),
    };
  }
}
