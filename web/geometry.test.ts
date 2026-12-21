import type { XYZ } from "./geometry";
import { test, expect } from "vitest";
import { scene, field, project, inverse, axis } from "./geometry";
test("east north up", () => {
  expect(scene([2, 3, 4])).toEqual([2, 4, -3]);
  expect(field(scene([2, 3, 4]))).toEqual([2, 3, 4]);
});
test("canvas round trip", () =>
  expect(inverse(project([3, 4], 8, 15), 8, 15)).toEqual([3, 4]));
test("deadzone", () =>
  expect([0, 0.13, -1, 1].map((v) => axis(v))).toEqual([0, 0, -1, 1]));
import { DisplayFrames } from "./interpolate";
import type { Frame } from "./types";
test("display interpolates only continuous poses in one epoch", () => {
  const frames = new DisplayFrames();
  function sample(epoch: number, tick: number) {
    return {
      epoch,
      running: true,
      speed: 1,
      snap: {
        tick,
        score: [tick, 0],
        robots: [],
        pieces: [[tick / 10, 2, 0], null],
      },
    } as unknown as Frame;
  }
  frames.push(sample(1, 0), 0);
  frames.push(sample(1, 4), 40);
  expect(frames.sample(60).pieces).toEqual([[0.2, 2, 0], null]);
  expect(frames.sample(60).score).toEqual([4, 0]);
  frames.push(sample(2, 5), 70);
  expect(frames.sample(71).pieces[0]).toEqual([0.5, 2, 0]);
});
test("display blends a tipping deck's pose between snapshots", () => {
  const frames = new DisplayFrames();
  const tilt = (a: number) => [0, Math.sin(a / 2), 0, Math.cos(a / 2)] as [number, number, number, number];
  const sample = (tick: number, z: number, a: number) =>
    ({
      epoch: 1,
      running: true,
      speed: 1,
      snap: { tick, robots: [], pieces: [], blocks: [{ index: 3, position: [5, 2, z], rotation: tilt(a) }] },
    }) as unknown as Frame;
  frames.push(sample(0, 0.2, 0), 0);
  frames.push(sample(4, 0.4, 0.2), 40);
  const [m] = frames.sample(60).blocks!;
  expect(m.index).toBe(3);
  expect(m.position[2]).toBeCloseTo(0.3);
  expect(2 * Math.asin(m.rotation[1])).toBeCloseTo(0.1);
});

import { controls } from "./controls";
import { cameraView, FollowCamera } from "./camera";
import type { Season } from "./types";
test("driver keys and neutral release", () => {
  const key = (...names: string[]) => controls(new Set(names));
  expect(
    key("KeyW", "KeyA", "KeyJ", "ShiftLeft", "KeyK", "KeyC"),
  ).toMatchObject({
    x: -1,
    y: 1,
    turn: 1,
    intake: true,
    fire: true,
    climb: true,
  });
  expect(key("KeyS", "KeyD", "KeyL", "Space", "ShiftRight")).toMatchObject({
    x: 1,
    y: -1,
    turn: -1,
    intake: false,
    fire: true,
  });
  expect(key("KeyI", "KeyF", "KeyE")).toMatchObject({
    turn: 0,
    intake: false,
    fire: false,
  });
});
test("six inward-facing stations and independent robot cameras", () => {
  const s = {
    field: [16, 8],
    driver_station_y: [
      [7, 5, 2],
      [1, 3, 6],
    ],
    robots: Array.from({ length: 6 }, (_, i) => ({
      side: i < 3 ? 0 : 1,
      profile: { size: [0.75, 0.7, 0.5] },
    })),
  } as unknown as Season;
  const robots = Array.from({ length: 6 }, (_, i) => ({
    pose: {
      pos: [5 + i, 3, 0.25],
      heading: Math.PI / 2,
      rotation: [0, 0, Math.SQRT1_2, Math.SQRT1_2],
    },
  })) as Frame["snap"]["robots"];
  expect(cameraView("orbit", s, robots)).toBeUndefined();
  for (let i = 0; i < 6; ++i) {
    const station = cameraView("station" + i, s, robots)!;
    expect(station.eye[1]).toBe(s.driver_station_y![i < 3 ? 0 : 1][i % 3]);
    expect(station.eye[0] < station.target[0]).toBe(i < 3);
    const first = cameraView("first" + i, s, robots)!;
    expect(first.hide).toBe(i);
    expect(first.eye[0]).toBeCloseTo(5 + i);
    expect(first.target[1]).toBeGreaterThan(first.eye[1]);
    const follow = cameraView("follow" + i, s, robots)!;
    expect(follow.eye[1]).toBeCloseTo(3);
    expect(follow.eye[0] < 5 + i).toBe(i < 3);
    expect(follow.target[0] > 5 + i).toBe(i < 3);
    robots[i].pose.heading += Math.PI;
    expect(cameraView("follow" + i, s, robots)).toEqual(follow);
    const pitch = Math.atan2(
      follow.eye[2] - follow.target[2],
      Math.abs(follow.eye[0] - follow.target[0]),
    );
    const center = Math.atan2(
      follow.eye[2] - 0.25,
      Math.abs(follow.eye[0] - (5 + i)),
    );
    const vertical =
      0.5 +
      (0.5 * Math.tan(center - pitch)) /
        Math.tan((follow.fov! * Math.PI) / 360);
    expect(vertical).toBeGreaterThan(0.55);
    expect(vertical).toBeLessThan(0.62);
  }
});

test("follow lag preserves pitch, settles at rest and resets on switching robots", () => {
  const view = (x: number) => ({
    eye: [x, 3, 2] as XYZ,
    target: [x + 4, 3, 0.1] as XYZ,
  });
  const follow = new FollowCamera();
  expect(follow.sample("follow0", view(1), 0)).toEqual(view(1));
  const after = follow.sample("follow0", view(2), 100)!;
  expect(after.eye[0]).toBeGreaterThan(1.5);
  expect(after.eye[0]).toBeLessThan(2);
  expect(after.target[0] - after.eye[0]).toBeCloseTo(4);
  expect(follow.moving).toBe(true);
  const half = new FollowCamera();
  half.sample("follow0", view(1), 0);
  half.sample("follow0", view(2), 50);
  expect(half.sample("follow0", view(2), 100)!.eye[0]).toBeCloseTo(
    after.eye[0],
    6,
  );
  for (let t = 200; t < 1100; t += 100) follow.sample("follow0", view(2), t);
  expect(follow.moving).toBe(false);
  expect(follow.sample("follow1", view(12), 1010)).toEqual(view(12));
  expect(follow.sample("orbit", undefined, 1020)).toBeUndefined();
  expect(follow.sample("follow1", view(4), 1030)).toEqual(view(4));
});
