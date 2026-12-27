import { expect, it } from "vitest";
import { freeSpeed, leaders, motorOf, root, surfaceSpeed } from "./benchDrive";
import { engine, intake, roof } from "./benchFixture";
import { patched, type Sketch } from "./benchSketch";

const { motors } = engine.presets,
  [front, top] = intake.rollers;
it("agrees with the engine about a belt nothing touches", () => {
  // The first frame has every roller at its free speed.
  expect(freeSpeed(roof, roof.belts[0].id, motors)).toBeCloseTo(engine.frames[0].belts[0][1], 2);
  expect(surfaceSpeed(roof, roof.belts[0].id, motors)).toBeCloseTo(Math.abs(engine.frames[0].belts[0][1]) * roof.belts[0].radius, 3);
});
it("follows gears to the motor", () => {
  const geared = patched(intake, { kind: "roller", id: top.id }, { drive: undefined, follows: [front.id, -2] });
  expect(root(geared, top.id)).toEqual({ id: front.id, gear: -2 });
  expect(freeSpeed(geared, top.id, motors)).toBeCloseTo(-2 * freeSpeed(geared, front.id, motors)!);
  expect(motorOf(geared, top.id)?.on).toBe(front.id);
});
it("offers no gearing that would go in a circle", () => {
  const b: Sketch = patched(intake, { kind: "roller", id: top.id }, { drive: undefined, follows: [front.id, 1] });
  expect(leaders(b, front.id).map((x) => x.id)).not.toContain(top.id);
  expect(leaders(b, top.id).map((x) => x.id)).toContain(front.id);
});
it("says nothing about a roller that spins freely", () => {
  const b = patched(roof, { kind: "belt", id: roof.belts[0].id }, { drive: undefined });
  expect(surfaceSpeed(b, roof.belts[0].id, motors)).toBeNull();
});
