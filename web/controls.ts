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
  },
  buttons: { intake: 0, fire: 1, place: 2, climb: 3, assist: 4, dump: 5 },
  axes: { x: 0, y: 1, turn: 2 },
  deadzone: 0.14,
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
    b.deadzone > 0.5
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
export const bindingKey = "fieldlab.controls.v1";
export function readBindings() {
  try {
    const data = JSON.parse(localStorage.getItem(bindingKey) ?? "null");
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
  const axes = pad.axes.map((v, i) => i + " = " + v.toFixed(2));
  const pressed = pad.buttons.flatMap((button, i) =>
    button.pressed ? [i] : [],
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
    (missing.length ? " · Unavailable mappings " + missing.join(", ") : "")
  );
}
