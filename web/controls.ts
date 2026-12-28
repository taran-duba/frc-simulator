import { axis } from "./geometry";
export const defaultBindings = {
  keys: {
    forward: "KeyW",
    back: "KeyS",
    left: "KeyA",
    right: "KeyD",
    turnLeft: "KeyJ",
    turnRight: "KeyL",
    fire: "KeyK",
    alternate: "Space",
    intake: "ShiftLeft",
    climb: "KeyC",
    place: "KeyP",
    assist: "KeyR",
    dump: "KeyV",
    slow: "KeyX",
    level1: "Digit1",
    level2: "Digit2",
    level3: "Digit3",
    level4: "Digit4",
  },
  // W3C "standard" gamepad indices: the browser maps Xbox and PlayStation pads to the same numbers.
  buttons: {
    intake: 6,
    fire: 7,
    place: 5,
    climb: 3,
    assist: 4,
    dump: 2,
    level1: 13,
    level2: 14,
    level3: 15,
    level4: 12,
    slow: 10,
  },
  axes: { x: 0, y: 1, turn: 2 },
  deadzone: 0.14,
  /** Stick shaping. `curve`: 0 answers in proportion, 1 is all cube, which is finer near the middle.
   * `slew`: seconds from standstill to full stick, 0 for none. `slow`: share of full speed in slow mode. */
  feel: { curve: 0, slew: 0, slow: 0.4 },
};
export type Bindings = typeof defaultBindings;
export function validBindings(value: unknown): value is Bindings {
  const b = value as Bindings;
  if (
    !b ||
    !b.keys ||
    !b.buttons ||
    !b.axes ||
    !Number.isFinite(b.deadzone) ||
    b.deadzone < 0 ||
    b.deadzone > 0.5 ||
    !b.feel ||
    !(b.feel.curve >= 0 && b.feel.curve <= 1) ||
    !(b.feel.slew >= 0 && b.feel.slew <= 1) ||
    !(b.feel.slow >= 0.1 && b.feel.slow <= 1)
  )
    return false;
  for (const k of ["keys", "buttons", "axes"] as const) {
    const values = Object.keys(defaultBindings[k]).map(
      (key) => (b[k] as Record<string, unknown>)[key],
    );
    if (new Set(values).size !== values.length) return false;
    if (k === "keys") {
      if (
        !values.every(
          (v) =>
            typeof v === "string" &&
            /^(Key[A-Z]|Digit[0-9]|Arrow(Up|Right|Left|Down)|Shift(Left|Right)|Space)$/.test(
              v,
            ),
        )
      )
        return false;
    } else if (
      !values.every(
        (v) =>
          typeof v === "number" &&
          Number.isInteger(v) &&
          v >= 0 &&
          v <= (k === "axes" ? 15 : 31),
      )
    )
      return false;
  }
  return true;
}
// v2: buttons became named standard-layout positions; v1 index maps are dropped.
export const bindingKey = "fieldlab.controls.v2";
export const buttonNames = [
  "A / Cross",
  "B / Circle",
  "X / Square",
  "Y / Triangle",
  "LB / L1",
  "RB / R1",
  "LT / L2",
  "RT / R2",
  "View / Share",
  "Menu / Options",
  "Left stick press",
  "Right stick press",
  "D-pad up",
  "D-pad down",
  "D-pad left",
  "D-pad right",
  "Xbox / PS button",
];
export const axisNames = [
  "Left stick ←→",
  "Left stick ↑↓",
  "Right stick ←→",
  "Right stick ↑↓",
];
export const buttonLabel = (n: number) => buttonNames[n] ?? "Button " + n;
export const axisLabel = (n: number) => axisNames[n] ?? "Axis " + n;
/** Index of the first held level control (0 = level 1), or null. */
export function levelHeld(
  keys: ReadonlySet<string>,
  pad?: Gamepad | null,
  b = defaultBindings,
) {
  const i = ([1, 2, 3, 4] as const).findIndex((n) => {
    const action = `level${n}` as const;
    return keys.has(b.keys[action]) || !!pad?.buttons[b.buttons[action]]?.pressed;
  });
  return i < 0 ? null : i;
}
/** Fills in controls that did not exist when a driver saved their map, on a key they do not use. */
export function completed(value: unknown): unknown {
  const old = value as Partial<Bindings> | null;
  if (!old?.keys || !old.buttons) return value;
  const free = <V extends string | number>(want: V, used: V[], spare: V[]) =>
    used.includes(want) ? (spare.find((v) => !used.includes(v)) ?? want) : want;
  const keys = Object.values(old.keys),
    buttons = Object.values(old.buttons);
  return {
    ...old,
    keys: { ...{ slow: free("KeyX", keys, Array.from("ZBNMQEFGHTYUIO", (c) => "Key" + c)) }, ...old.keys },
    buttons: { ...{ slow: free(10, buttons, [11, 8, 9, 1, 0, 16]) }, ...old.buttons },
    feel: { ...defaultBindings.feel, ...old.feel },
  };
}
export function readBindings() {
  try {
    const data = completed(JSON.parse(localStorage.getItem(bindingKey) ?? "null"));
    if (validBindings(data)) return data;
  } catch {
    /* Missing local storage leaves session defaults usable. */
  }
  return defaultBindings;
}
export const keyLabel = (code: string) =>
  code.replace(/^(Key|Digit)/, "").replace(/^Shift(Left|Right)$/, "$1 Shift");
export function controls(
  keys: ReadonlySet<string>,
  pad?: Gamepad | null,
  b = defaultBindings,
) {
  const k = (action: keyof Bindings["keys"]) =>
    Number(keys.has(b.keys[action]));
  const connected = pad?.connected === false ? null : pad;
  const stick = (n: number) => axis(connected?.axes[n] ?? 0, b.deadzone);
  const pressed = (action: keyof Bindings["buttons"]) =>
    !!(k(action) || connected?.buttons[b.buttons[action]]?.pressed);
  return {
    x: k("right") - k("left") || stick(b.axes.x),
    y: k("forward") - k("back") || -stick(b.axes.y) || 0,
    turn: k("turnLeft") - k("turnRight") || -stick(b.axes.turn) || 0,
    assist: pressed("assist"),
    intake: pressed("intake"),
    climb: pressed("climb"),
    place: pressed("place"),
    fire: pressed("fire") || !!k("alternate"),
  };
}

/** The stick's response: gentle near the middle, full at the end. */
export const curved = (v: number, curve: number) => v * (1 - curve + curve * v * v);

/** Shapes one driver's sticks over time. Letting go always acts at once, so slew never delays a stop. */
export class Feel {
  private last = [0, 0, 0];
  shape(input: { x: number; y: number; turn: number }, slow: boolean, feel: Bindings["feel"], dt: number) {
    // The curve works on how far the stick is pushed, so it never bends the direction.
    const size = Math.min(1, Math.hypot(input.x, input.y));
    const k = (slow ? feel.slow : 1) * (size > 0 ? curved(size, feel.curve) / size : 0);
    const want = [input.x * k, input.y * k, curved(input.turn, feel.curve) * (slow ? feel.slow : 1)];
    const step = feel.slew > 0 ? Math.max(0, dt) / feel.slew : Infinity;
    this.last = want.map((w, i) => {
      const from = this.last[i];
      // Reversing passes through zero, and only the growing part is held back.
      const base = from * w > 0 ? from : 0;
      return Math.abs(w) - Math.abs(base) > step ? base + Math.sign(w) * step : w;
    });
    const [x, y, turn] = this.last;
    return { ...input, x, y, turn };
  }
}
export const slowHeld = (keys: ReadonlySet<string>, pad: Gamepad | null | undefined, b: Bindings) =>
  keys.has(b.keys.slow) || !!pad?.buttons[b.buttons.slow]?.pressed;

const touched = (p: Gamepad, dead: number) => p.buttons.some((b) => b.pressed) || p.axes.some((a) => Math.abs(a) > Math.max(dead, 0.3));
/** The pad in use: it stays the same one until another is used while this one rests. */
export function pickPad(pads: readonly (Gamepad | null)[], current: number | null, deadzone: number) {
  const here = pads.filter((p): p is Gamepad => !!p?.connected);
  const mine = here.find((p) => p.index === current);
  if (mine && touched(mine, deadzone)) return mine;
  return here.find((p) => p !== mine && touched(p, deadzone)) ?? mine ?? here[0];
}

// Require centered controls after focus changes or a controller handoff.
// Keep the keyboard independent so a held pad cannot block a keyboard driver.
export function gamepadGate() {
  let current: string | undefined;
  let ready = false;
  return (pad: Gamepad | undefined, b: Bindings) => {
    const identity = pad?.connected
      ? JSON.stringify([pad.index, pad.id])
      : undefined;
    if (identity !== current) {
      current = identity;
      ready = false;
    }
    if (!pad?.connected)
      return {
        pad: undefined,
        status: "No gamepad detected. Press a controller button to connect.",
      };
    if (!ready) {
      ready =
        Object.values(b.axes).every(
          (n) => Math.abs(pad.axes[n] ?? 0) <= b.deadzone,
        ) && Object.values(b.buttons).every((n) => !pad.buttons[n]?.pressed);
    }
    const status = ready
      ? "Gamepad ready"
      : "Center sticks and release buttons to enable gamepad";
    return { pad: ready ? pad : undefined, status: status + " · " + pad.id };
  };
}

export function padReadout(pad: Gamepad, b: Bindings) {
  const standard = pad.mapping === "standard";
  const axes = pad.axes.map(
    (v, i) => (standard ? axisLabel(i) : "Axis " + i) + " " + v.toFixed(2),
  );
  const pressed = pad.buttons.flatMap((button, i) =>
    button.pressed ? [standard ? buttonLabel(i) : "Button " + i] : [],
  );
  const missing = [
    ...Object.entries(b.axes).filter(([, n]) => n >= pad.axes.length),
    ...Object.entries(b.buttons).filter(([, n]) => n >= pad.buttons.length),
  ].map(([name]) => name);
  return (
    "Axes " +
    (axes.join(", ") || "none") +
    " · Buttons down " +
    (pressed.join(", ") || "none") +
    (missing.length ? " · Unavailable mappings " + missing.join(", ") : "") +
    (standard ? "" : " · Non-standard layout: names may not match this pad")
  );
}

// The fourth shortcut cycles the remaining groups on successive press edges.
export function levelIndex(shortcut: number, current: number, count: number) {
  if (shortcut !== 3 || count <= 4 || current < 3) return shortcut;
  return current + 1 < count ? current + 1 : 3;
}
