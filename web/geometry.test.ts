import { test, expect } from "vitest";
import { scene, field, project, inverse, axis } from "./geometry";
test("east north up", () => {
  expect(scene([2, 3, 4])).toEqual([2, 4, -3]);
  expect(field(scene([2, 3, 4]))).toEqual([2, 3, 4]);
});
test("canvas round trip", () =>
  expect(inverse(project([3, 4], 8, 15), 8, 15)).toEqual([3, 4]));
test("deadzone", () =>
  expect([0, 0.13, -1, 1].map(axis)).toEqual([0, 0, -1, 1]));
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

import { controls } from "./controls";
import { cameraView } from "./camera";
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
    robots: Array(6).fill({ profile: { size: [0.75, 0.7, 0.5] } }),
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
    expect(follow.eye[1]).toBeLessThan(3);
    expect(follow.eye[0]).toBeCloseTo(5 + i);
  }
});
