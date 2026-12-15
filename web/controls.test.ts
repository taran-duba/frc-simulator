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
  const held = {
    ...centered,
    buttons: Array.from({ length: 8 }, (_, n) => ({ pressed: n === 7 })),
  } as unknown as Gamepad;
  expect(gate(held, b).pad).toBeUndefined();
  expect(padReadout(held, b)).toContain("Buttons down Button 7");
  expect(padReadout(held, b)).toContain("Non-standard layout");
  expect(
    padReadout({ ...held, mapping: "standard" } as unknown as Gamepad, b),
  ).toContain("Buttons down RT / R2");
  expect(padReadout(held, b)).toContain("Unavailable mappings level1");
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

import { levelHeld, buttonLabel } from "./controls";
test("standard layout names and level picks from keys or D-pad", () => {
  expect(buttonLabel(defaultBindings.buttons.fire)).toBe("RT / R2");
  expect(buttonLabel(defaultBindings.buttons.intake)).toBe("LT / L2");
  expect(buttonLabel(40)).toBe("Button 40");
  expect(validBindings(defaultBindings)).toBe(true);
  expect(levelHeld(new Set())).toBeNull();
  expect(levelHeld(new Set(["Digit3"]))).toBe(2);
  const pad = {
    connected: true,
    axes: [0, 0, 0, 0],
    buttons: Array.from({ length: 17 }, (_, n) => ({ pressed: n === 12 })),
  } as unknown as Gamepad;
  expect(levelHeld(new Set(), pad)).toBe(3);
});

import { levelIndex } from "./controls";
test("fifth and higher levels share the fourth binding without changing old maps", () => {
  const bindings = structuredClone(defaultBindings);
  bindings.keys.level4 = "Digit9";
  expect(validBindings(bindings)).toBe(true);
  const pad = { connected: true, mapping: "standard",
    buttons: Array.from({length: 17}, (_, i) => ({pressed: i === 12})) } as unknown as Gamepad;
  for (const key of [levelHeld(new Set(["Digit9"]), null, bindings), levelHeld(new Set(), pad, bindings)]) {
    expect(key).toBe(3);
    expect(levelIndex(key!, 3, 4)).toBe(3);
    expect(levelIndex(key!, 3, 5)).toBe(4);
    expect(levelIndex(key!, 4, 5)).toBe(3);
  }
});
