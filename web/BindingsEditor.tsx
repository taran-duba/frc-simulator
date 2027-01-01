import { Select } from "./Select";
import { useEffect, useRef, useState, type RefObject } from "react";
import {
  validBindings,
  defaultBindings,
  keyLabel,
  buttonLabel,
  axisLabel,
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
const names: Record<string, string> = {
  forward: "Drive forward",
  back: "Drive back",
  left: "Strafe left",
  right: "Strafe right",
  turnLeft: "Rotate left",
  turnRight: "Rotate right",
  fire: "Shoot",
  alternate: "Shoot (alternate)",
  intake: "Intake (hold)",
  climb: "Climb (hold)",
  place: "Place game piece (hold)",
  assist: "Assisted positioning",
  dump: "Human player dump",
  slow: "Slow mode (hold)",
  level1: "Score level 1 (lowest)",
  level2: "Score level 2",
  level3: "Score level 3",
  level4: "Score level 4",
  x: "Strafe axis",
  y: "Forward axis",
  turn: "Turn axis",
};
const groups = [
  ["keys", "Keyboard"],
  ["buttons", "Gamepad buttons"],
  ["axes", "Gamepad axes"],
] as const;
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
  const [listening, listen] = useState<string | null>(null);
  const [hint, setHint] = useState("");
  useEffect(() => {
    if (!listening) return;
    // Capture phase keeps the pressed key away from robot driving and the dialog.
    const grab = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape") setHint("Unchanged.");
      else if (choices.includes(e.code)) {
        set((d) => ({ ...d, keys: { ...d.keys, [listening]: e.code } }));
        setHint("");
      } else
        setHint(
          `${e.code} can't be assigned. Use letters, digits, arrows, Shift or Space.`,
        );
      listen(null);
    };
    window.addEventListener("keydown", grab, true);
    return () => window.removeEventListener("keydown", grab, true);
  }, [listening]);
  const changed = JSON.stringify(draft) !== JSON.stringify(value);
  return (
    <fieldset disabled={locked} className="bindings">
      <p>
        {locked
          ? "Pause the simulation to change controls."
          : "Choose a key, then press the new one. Esc keeps the current key. Gamepad names follow the Xbox / PlayStation standard layout; Live gamepad inputs shows what your pad reports. Level controls only matter in games with scoring levels."}
      </p>
      {groups.map(([group, title]) => {
        const entries = Object.entries(draft[group]);
        const counts = new Map<string | number, number>();
        for (const [, v] of entries) counts.set(v, (counts.get(v) ?? 0) + 1);
        return (
          <div key={group}>
            <h3>{title}</h3>
            {entries.map(([action, v]) => {
              const clash = (counts.get(v) ?? 0) > 1;
              return (
                <label key={action} className={clash ? "clash" : ""}>
                  {names[action] ?? action}
                  {clash && <small> · also used</small>}
                  {group === "keys" ? (
                    <button
                      type="button"
                      aria-label={`${names[action]}: ${keyLabel(String(v))}. Press to change`}
                      className={listening === action ? "on" : ""}
                      onClick={() => {
                        setHint("");
                        listen(listening === action ? null : action);
                      }}
                    >
                      {listening === action
                        ? "Press a key…"
                        : keyLabel(String(v))}
                    </button>
                  ) : (
                    <Select release
                      value={v}
                      onValueChange={(v) => {
                        set({
                          ...draft,
                          [group]: {
                            ...draft[group],
                            [action]: Number(v),
                          },
                        });
                      }}
                    >
                      {Array.from(
                        { length: group === "buttons" ? 32 : 16 },
                        (_, i) => (
                          <option key={i} value={i}>
                            {group === "buttons" ? buttonLabel(i) : axisLabel(i)}
                          </option>
                        ),
                      )}
                    </Select>
                  )}
                </label>
              );
            })}
          </div>
        );
      })}
      <label>
        Stick deadzone {Math.round(draft.deadzone * 100)}%
        <input
          type="range"
          min="0"
          max=".5"
          step=".01"
          value={draft.deadzone}
          onChange={(e) => set({ ...draft, deadzone: +e.target.value })}
        />
      </label>
      <label>
        Fine control near the middle {Math.round(draft.feel.curve * 100)}%
        <input type="range" min="0" max="1" step=".05" value={draft.feel.curve} onChange={(e) => set({ ...draft, feel: { ...draft.feel, curve: +e.target.value } })} />
      </label>
      <label>
        Ease in {draft.feel.slew ? draft.feel.slew.toFixed(2) + " s to full" : "off"}
        <input type="range" min="0" max="1" step=".05" value={draft.feel.slew} onChange={(e) => set({ ...draft, feel: { ...draft.feel, slew: +e.target.value } })} />
      </label>
      <label>
        Slow mode {Math.round(draft.feel.slow * 100)}% of full speed
        <input type="range" min=".1" max="1" step=".05" value={draft.feel.slow} onChange={(e) => set({ ...draft, feel: { ...draft.feel, slow: +e.target.value } })} />
      </label>
      <p role="status">
        {hint ||
          (!validBindings(draft)
            ? "Each control can be used once. Resolve the marked conflicts to save."
            : changed
              ? "Unsaved changes."
              : "Saved on this device for every season and project.")}
      </p>
      <div className="row">
        <button
          className="primary"
          disabled={!validBindings(draft) || !changed}
          onClick={() => save(draft)}
        >
          Save controls
        </button>
        <button onClick={() => set(defaultBindings)}>Restore defaults</button>
        <button disabled={!changed} onClick={() => set(value)}>
          Discard changes
        </button>
      </div>
    </fieldset>
  );
}
export function ControlsDialog({
  open,
  close,
  status,
  readout,
  ...props
}: {
  open: boolean;
  close: () => void;
  value: Bindings;
  save: (v: Bindings) => void;
  locked: boolean;
  /** The gamepad line the driving loop keeps current. */
  status?: string;
  /** The driving loop writes live gamepad inputs here while its details are open. */
  readout?: RefObject<HTMLParagraphElement | null>;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (open && d && !d.open) d.showModal();
    if (!open && d?.open) d.close();
  }, [open]);
  return (
    <dialog
      ref={ref}
      className="controls"
      aria-labelledby="controls-title"
      onClose={close}
    >
      <header className="row">
        <h2 id="controls-title">Controls</h2>
        <div className="grow" />
        <button onClick={close}>Close</button>
      </header>
      {status !== undefined && (
        <div className="pad-status">
          <p role="status">{status}</p>
          <details>
            <summary>Live gamepad inputs</summary>
            <p ref={readout} className="m" />
          </details>
        </div>
      )}
      {open && <BindingsEditor {...props} />}
    </dialog>
  );
}
