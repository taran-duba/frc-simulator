import { expect, it } from "vitest";
import { fit, grid, lines, pan, ruler, SCALE, toScreen, toWorld, zoomAt } from "./benchView";

const size = { w: 800, h: 500 },
  view = { x: 0.2, z: 0.3, scale: 700 };
it("puts Z up and X to the right, and undoes itself", () => {
  const [x, y] = toScreen(view, size, [0.3, 0.4]);
  expect(x).toBeCloseTo(470);
  expect(y).toBeCloseTo(180);
  const back = toWorld(view, size, [x, y]);
  expect(back[0]).toBeCloseTo(0.3);
  expect(back[1]).toBeCloseTo(0.4);
});
it("pans with the pointer", () => {
  const [x, y] = toScreen(pan(view, 25, -40), size, [0.3, 0.4]);
  expect([x, y].map(Math.round)).toEqual([495, 140]);
});
it("keeps the point under the pointer while zooming, and stops at its limits", () => {
  const at: [number, number] = [120, 430],
    before = toWorld(view, size, at),
    after = toWorld(zoomAt(view, size, at, 2.5), size, at);
  expect(after[0]).toBeCloseTo(before[0]);
  expect(after[1]).toBeCloseTo(before[1]);
  expect(zoomAt(view, size, at, 1e9).scale).toBe(SCALE[1]);
  expect(zoomAt(view, size, at, 1e-9).scale).toBe(SCALE[0]);
});
it("fits everything inside the margin", () => {
  const v = fit({ min: [-1, 0], max: [1, 0.5] }, size, 50);
  expect(toScreen(v, size, [-1, 0])[0]).toBeCloseTo(50);
  expect(toScreen(v, size, [1, 0])[0]).toBeCloseTo(750);
  // A single point still gives a usable view.
  expect(Number.isFinite(fit({ min: [0, 0], max: [0, 0] }, size).scale)).toBe(true);
});
it("draws a grid of round numbers in each unit", () => {
  expect(grid(700, "metric").step).toBe(0.02);
  expect(grid(800, "imperial").step).toBeCloseTo(0.0127);
  expect(grid(5000, "metric").step).toBe(0.005);
  for (const units of ["metric", "imperial"] as const) for (const scale of [60, 300, 3000, 12000]) expect(grid(scale, units).step * scale).toBeGreaterThanOrEqual(9);
  expect(lines(-0.02, 0.11, 0.01, 0.1).filter((l) => l.bold).map((l) => +l.at.toFixed(6))).toEqual([0, 0.1]);
  expect(ruler(0.3048, "imperial")).toBe("12");
  expect(ruler(0.05, "metric")).toBe("5");
});
