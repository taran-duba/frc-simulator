import { expect, test } from "vitest";
import { cadColors } from "./Field";

test("CAD parts tint their own triangles; a mesh with no part colors stays untinted", () => {
  const index = new Uint32Array([0, 1, 2, 3, 4, 5]);
  expect(cadColors(6, index, [[1, null], [1, null]])).toBeNull();
  const c = cadColors(6, index, [[1, "#ff0000"], [1, null]])!;
  expect([...c.slice(0, 3)]).toEqual([1, 0, 0]);
  expect(c[9]).toBeCloseTo(c[12]);
  expect(c[9]).toBeGreaterThan(0);
});
