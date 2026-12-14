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

import { gamepadGate, padReadout } from "./controls";
test("held controls cannot drive on focus return or pad handoff", () => {
  const gate = gamepadGate();
  const b = defaultBindings;
  const pad = {
    id: "test",
    index: 0,
    connected: true,
    axes: [1, 0, 0],
    buttons: [{ pressed: false }],
  } as unknown as Gamepad;
  expect(gate(pad, b).pad).toBeUndefined();
  const centered = { ...pad, axes: [0, 0, 0] };
  expect(gate(centered, b).pad).toBe(centered);
  expect(gate(pad, b).pad).toBe(pad);
  expect(gate({ ...pad, index: 1 }, b).pad).toBeUndefined();
  gate(centered, b);
  gate(undefined, b);
  const held = { ...centered, buttons: [{ pressed: true } as GamepadButton] };
  expect(gate(held, b).pad).toBeUndefined();
  expect(padReadout(held, b)).toContain("Buttons down 0");
  expect(padReadout(held, b)).toContain("Unavailable mappings fire");
  expect(gate(centered, b).pad).toBe(centered);
  expect(gate(held, b).pad).toBe(held);
});

test("keyboard motion, mechanism holds and key release return to neutral", () => {
  const keys = new Set(["KeyW", "KeyA", "KeyJ", "ShiftLeft", "KeyK", "KeyC"]);
  expect(controls(keys)).toMatchObject({
    x: -1,
    y: 1,
    turn: 1,
    intake: true,
    fire: true,
    climb: true,
  });
  keys.clear();
  expect(controls(keys)).toEqual({
    x: 0,
    y: 0,
    turn: 0,
    assist: false,
    intake: false,
    fire: false,
    climb: false,
    place: false,
  });
  expect(controls(new Set(["Space", "KeyD", "KeyS", "KeyL"]))).toMatchObject({
    x: 1,
    y: -1,
    turn: -1,
    fire: true,
  });
});
