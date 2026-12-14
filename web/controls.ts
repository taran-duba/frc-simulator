import { axis } from "./geometry";

export function controls(keys: ReadonlySet<string>, pad?: Gamepad | null) {
  const k = (code: string) => Number(keys.has(code));
  return {
    x: k("KeyD") - k("KeyA") || axis(pad?.axes[0] ?? 0),
    y: k("KeyW") - k("KeyS") || axis(-(pad?.axes[1] ?? 0)),
    turn: k("KeyJ") - k("KeyL") || axis(-(pad?.axes[2] ?? 0)),
    assist: keys.has("KeyR"),
    intake: !!(k("ShiftLeft") || pad?.buttons[0]?.pressed),
    climb: !!(k("KeyC") || pad?.buttons[3]?.pressed),
    place: !!(k("KeyP") || pad?.buttons[2]?.pressed),
    fire: !!(k("KeyK") || k("Space") || pad?.buttons[1]?.pressed),
  };
}
