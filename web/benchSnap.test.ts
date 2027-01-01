import { expect, it } from "vitest";
import { arm, engine, intake } from "./benchFixture";
import { addRoller, pieceSize, type Ref } from "./benchSketch";
import { between, gaps, snap, snapRadius, squashAt } from "./benchSnap";

it("snaps onto a point, else into line with one, else to the grid", () => {
  expect(snap([[0, 0]], [0.099, 0.101], [[0.1, 0.1]], 0.01, 0.05)).toEqual({ by: [0.1, 0.1], guides: [{ x: 0.1 }, { z: 0.1 }] });
  const line = snap([[0, 0]], [0.101, 0.31], [[0.1, 0.9]], 0.01, 0.05);
  expect(line.guides).toEqual([{ x: 0.1 }]);
  expect(line.by[0]).toBeCloseTo(0.1);
  expect(line.by[1]).toBeCloseTo(0.3);
  expect(snap([[0.013, 0]], [0.1, 0], [], 0.01, 0.05).by[0] + 0.013).toBeCloseTo(0.1);
  expect(snap([[0, 0]], [0.013, 0.027], [], 0.01, 0).by).toEqual([0.013, 0.027]);
});
it("rounds a roller to a size you can buy", () => {
  expect(2 * snapRadius(0.0507, false)).toBeCloseTo(0.1016);
  expect(2 * snapRadius(0.05013, true)).toBeCloseTo(0.1);
});
it("measures between surfaces", () => {
  const g = between({ from: [0, 0], to: [0, 0], r: 0.05 }, { from: [0.3, 0], to: [0.3, 0], r: 0.1 });
  expect(g.gap).toBeCloseTo(0.15);
  expect(g.a[0]).toBeCloseTo(0.05);
  expect(g.b[0]).toBeCloseTo(0.2);
  // Two lines that cross have no gap at all.
  expect(between({ from: [-1, 0], to: [1, 0], r: 0.01 }, { from: [0, -1], to: [0, 1], r: 0.01 }).gap).toBeCloseTo(-0.02);
});
it("shows the openings a piece has to pass, tightest first", () => {
  const size = pieceSize(intake.piece),
    r: Ref = { kind: "roller", id: intake.rollers[1].id },
    list = gaps(intake, r);
  expect(list.length).toBeGreaterThan(0);
  expect(list.every((g, i) => !i || g.gap >= list[i - 1].gap)).toBe(true);
  expect(list.every((g) => g.gap < 1.6 * size)).toBe(true);
  // A plate that nearly touches is a joint; two rollers that touch are a mistake worth showing.
  const c = arm.rollers[0].center,
    [close, at] = addRoller(arm, [c[0] + 0.05, c[1]], engine.presets);
  expect(gaps(close, at)[0].gap).toBeLessThan(0);
  expect(gaps(arm, { kind: "pivot", id: arm.pivots[0].id })).toEqual([]);
});
it("says how much the piece has to give", () => {
  expect(squashAt(0.12, 0.15)).toBeCloseTo(0.2);
  expect(squashAt(0.2, 0.15)).toBe(0);
  expect(squashAt(-0.1, 0.15)).toBe(1);
});
