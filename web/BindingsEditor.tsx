import { useState } from "react";
import {
  validBindings,
  defaultBindings,
  keyLabel,
  type Bindings,
} from "./controls";
const choices = [
  ...Array.from("ABCDEFGHIJKLMNOPQRSTUVWXYZ", (c) => "Key" + c),
  ...Array.from("0123456789", (c) => "Digit" + c),
  "Space",
  "ShiftLeft",
  "ShiftRight",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
];
export function BindingsEditor({
  value,
  save,
  locked,
}: {
  value: Bindings;
  save: (v: Bindings) => void;
  locked: boolean;
}) {
  const [draft, set] = useState(value);
  return (
    <details>
      <summary>Keyboard & gamepad</summary>
      <fieldset disabled={locked}>
        <p>
          Each key, button and axis can be assigned once. Gamepad numbering
          starts at zero.
        </p>
        {(["keys", "buttons", "axes"] as const).map((group) => (
          <div key={group}>
            <strong>
              {group === "keys"
                ? "Keyboard"
                : group === "buttons"
                  ? "Gamepad buttons"
                  : "Gamepad axes"}
            </strong>
            {Object.entries(draft[group]).map(([action, v]) => (
              <label key={action}>
                {action === "alternate"
                  ? "Alternate fire"
                  : action.replace(/([A-Z])/g, " $1")}
                <select
                  value={v}
                  onChange={(e) => {
                    const key = e.target.value;
                    set({
                      ...draft,
                      [group]: {
                        ...draft[group],
                        [action]: group === "keys" ? key : Number(key),
                      },
                    });
                    e.currentTarget.blur();
                  }}
                >
                  {group === "keys"
                    ? choices.map((k) => (
                        <option key={k} value={k}>
                          {keyLabel(k)}
                        </option>
                      ))
                    : Array.from(
                        { length: group === "buttons" ? 32 : 16 },
                        (_, i) => <option key={i}>{i}</option>,
                      )}
                </select>
              </label>
            ))}
          </div>
        ))}
        <label>
          Deadzone {Math.round(draft.deadzone * 100)}%
          <input
            type="range"
            min="0"
            max=".5"
            step=".01"
            value={draft.deadzone}
            onChange={(e) => set({ ...draft, deadzone: +e.target.value })}
          />
        </label>
        {!validBindings(draft) && (
          <p role="alert">Resolve duplicate assignments to save.</p>
        )}
        <button disabled={!validBindings(draft)} onClick={() => save(draft)}>
          Save controls
        </button>
        <button onClick={() => set(defaultBindings)}>Load defaults</button>
      </fieldset>
    </details>
  );
}
