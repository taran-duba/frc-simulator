import { expect, test } from "vitest";
import { controls, validBindings, defaultBindings } from "./controls";
test("custom input maps, deadzone, disconnect and corrupt settings", () => {
  const map = structuredClone(defaultBindings);
  map.keys.forward = "ArrowUp";
  map.buttons.fire = 8;
  map.axes.x = 4;
  map.deadzone = 0.25;
  expect(validBindings(map)).toBe(true);
  const pad = {
    connected: true,
    axes: [0.9, 0.1, 0.1, 0, -0.625],
    buttons: Array.from({ length: 9 }, (_, n) => ({ pressed: n === 8 })),
  } as unknown as Gamepad;
  expect(controls(new Set(["KeyW"]), pad, map)).toMatchObject({
    x: -0.5,
    y: 0,
    fire: true,
  });
  expect(controls(new Set(["ArrowUp"]), pad, map).y).toBe(1);
  expect(controls(new Set(), { ...pad, connected: false }, map)).toEqual(
    controls(new Set()),
  );
  map.keys.left = map.keys.forward;
  expect(validBindings(map)).toBe(false);
  expect(validBindings({})).toBe(false);
  expect(validBindings({ ...defaultBindings, deadzone: 1 })).toBe(false);
});
