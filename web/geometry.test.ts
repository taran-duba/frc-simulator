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
