import { describe, expect, it } from "vitest";
import { labelBox, overlaps } from "./labels";

describe("station labels", () => {
  // Charged Up's nodes stand 0.56 m apart across the field and 0.43 m deep: at a plan scale of
  // 40 px/m two 60 px names side by side collide, so only one is drawn.
  it("finds names closer than their width colliding", () => {
    const a = labelBox(60, 100, 50);
    expect(overlaps(a, labelBox(60, 100 + 0.43 * 40, 50))).toBe(true);
    expect(overlaps(a, labelBox(60, 100, 50 + 0.56 * 40))).toBe(false);
    expect(overlaps(a, labelBox(60, 200, 50))).toBe(false);
  });
  it("lets boxes that only touch both stand", () => {
    const a = labelBox(10, 0, 0);
    expect(overlaps(a, labelBox(10, a[2] - a[0], 0))).toBe(false);
  });
});
