import { expect, test } from "vitest";
import { humanPlayerStand } from "./Field";

// The figure is drawn 0.96 m behind the marker origin, along its heading.
const figure = (field: number[], outlet: number[]) => {
  const { at, yaw } = humanPlayerStand(field, outlet);
  return [at[0] - 0.96 * Math.cos(yaw), at[1] - 0.96 * Math.sin(yaw)];
};

test("a human player stands outside the perimeter wherever the source releases", () => {
  const field = [16.541, 8.211];
  // Both ends of a mirrored field, a drop point well inside it, and a side wall.
  for (const outlet of [[15.46, 0.8, 0.2], [1.08, 0.8, 0.2], [0.25, 7.95, 2.3], [8, 7.9, 1], [8, 4, 1]]) {
    const [x, y] = figure(field, outlet);
    expect(x < 0 || x > field[0] || y < 0 || y > field[1], `${outlet} -> ${x},${y}`).toBe(true);
  }
  // Mirrored sources get mirrored figures.
  const [bx, by] = figure(field, [15.46, 0.8, 0.2]);
  const [rx, ry] = figure(field, [1.08, 0.8, 0.2]);
  expect(bx).toBeCloseTo(field[0] - rx);
  expect(by).toBeCloseTo(ry);
});
