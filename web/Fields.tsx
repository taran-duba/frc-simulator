import { useEffect, useId, useRef, useState } from "react";
import type { Spec } from "./library";
import { num, unit, type Context, type Param } from "./units";
import { Tip } from "./ui";

const decimals = (step: number) => (step >= 1 ? 0 : step >= 0.1 ? 1 : step >= 0.01 ? 2 : step >= 0.001 ? 3 : 4);
const round = (v: number, step: number) => Number(v.toFixed(decimals(step)));
/**
 * What a number box does when it loses focus or Enter is pressed. A box nobody typed in does
 * nothing: its text is only the rounded form of the stored value, and writing it back would
 * change a value the user never touched (and pull a valid value inside the box's limits).
 * An edited box writes the typed number held inside the limits, or restores the shown value
 * when the text is empty or not a number.
 */
export function settle(edited: boolean, text: string, min: number, max: number): { write: number } | "restore" | null {
  if (!edited) return null;
  const v = Number(text);
  return text.trim() === "" || !Number.isFinite(v) ? "restore" : { write: Math.min(max, Math.max(min, v)) };
}

/**
 * What a number box shows after its value or step changed, or null to leave the text alone. While
 * the user types, a value that is the typed number stays as typed: "12.75" in a box that rounds
 * to whole numbers is not rewritten to 13 under the cursor. A value from elsewhere is shown rounded.
 */
export function resync(typing: boolean, text: string, value: number, step: number): string | null {
  const typed = Number(text);
  if (typing && text.trim() !== "" && Math.abs(typed - value) <= 1e-9 * Math.max(1, Math.abs(value))) return null;
  return typed !== round(value, step) ? String(round(value, step)) : null;
}

/** A labeled number box that accepts typing and clamps on commit. See `settle` for what a blur writes. */
export function NumberBox({
  value,
  min,
  max,
  step,
  suffix,
  name,
  label,
  disabled,
  changed,
  onChange,
}: {
  value: number;
  min: number;
  max: number;
  step: number;
  suffix: string;
  name?: string;
  label: string;
  disabled?: boolean;
  changed?: boolean;
  onChange: (v: number) => void;
}) {
  const [text, setText] = useState(String(round(value, step)));
  // True from the first keystroke until the edit is committed or replaced from outside.
  const typing = useRef(false);
  // Resync only when the value changed from outside, so "1." survives typing.
  useEffect(() => {
    const next = resync(typing.current, text, value, step);
    if (next !== null) {
      setText(next);
      typing.current = false;
    }
  }, [value, step]);
  const commit = () => {
    const next = settle(typing.current, text, min, max);
    typing.current = false;
    if (next === "restore") setText(String(round(value, step)));
    else if (next) {
      onChange(next.write);
      // A typed number outside the limits is held to the limit; show what was written, not what was typed.
      if (next.write !== Number(text)) setText(String(round(next.write, step)));
    }
  };
  return (
    <span className={"numbox" + (changed ? " changed" : "")}>
      <input
        className="m"
        name={name}
        aria-label={label}
        inputMode="decimal"
        disabled={disabled}
        value={text}
        onChange={(e) => {
          typing.current = true;
          setText(e.target.value);
          const v = Number(e.target.value);
          if (e.target.value.trim() !== "" && Number.isFinite(v) && v >= min && v <= max) onChange(v);
        }}
        onBlur={commit}
        onKeyDown={(e) => e.key === "Enter" && commit()}
      />
      {suffix && <span className="m">{suffix}</span>}
    </span>
  );
}

/**
 * A plain number input that keeps what is being typed. Writing the value back on each keystroke
 * would turn "-90" into "90": a lone "-" reads as empty and the old number would return.
 */
export function NumberCell({ label, value, className, onChange }: { label: string; value: number; className?: string; onChange: (v: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  return (
    <input
      type="number"
      step="any"
      className={className}
      aria-label={label}
      value={text ?? value}
      onChange={(e) => {
        setText(e.target.value);
        if (e.target.value !== "" && Number.isFinite(+e.target.value)) onChange(+e.target.value);
      }}
      onBlur={() => setText(null)}
    />
  );
}

/** One spec-sheet row: label and hint, the control, its value, and what it means. */
export function SpecRow({
  p,
  spec,
  base,
  ctx,
  disabled,
  set,
}: {
  p: Param;
  spec: Spec;
  base: Spec;
  ctx: Context;
  disabled?: boolean;
  set: (s: Spec) => void;
}) {
  const id = useId();
  const u = unit(p.kind, ctx.units);
  const shown = p.get(spec) * u.k,
    was = p.get(base) * u.k,
    lo = p.min * u.k,
    hi = p.max * u.k;
  const changed = Math.abs(shown - was) > Math.max(p.step / 2, Math.abs(was) * 1e-4);
  const update = (v: number) => set(p.set(spec, v / u.k));
  return (
    <div className={"spec" + (changed ? " changed" : "")}>
      <span className="k">
        <label htmlFor={id}>{p.label}</label>
        <Tip label={"About " + p.label.toLowerCase()}>
          <b>{p.hint[0].toUpperCase() + p.hint.slice(1)}.</b> {p.explain(spec, ctx)}
        </Tip>
      </span>
      <div className="v">
        {p.control === "slider" ? (
          <div className="slide">
            <span className="track">
              <input
                id={id}
                name={p.id}
                type="range"
                min={lo}
                max={hi}
                step={p.step}
                value={shown}
                disabled={disabled}
                aria-valuetext={num(shown) + " " + u.label}
                onChange={(e) => update(Number(e.target.value))}
                style={{ "--at": ((shown - lo) / (hi - lo)) * 100 + "%" } as React.CSSProperties}
              />
              {changed && <i className="mark" style={{ left: `calc(${((was - lo) / (hi - lo)) * 100}% )` }} />}
            </span>
            <output htmlFor={id} className="val m">
              <span className={changed ? "hl" : ""}>{num(shown)}</span>
              {u.label && <em>{u.label}</em>}
            </output>
          </div>
        ) : (
          <div className="slide">
            <NumberBox
              name={p.id}
              label={p.label}
              value={shown}
              min={lo}
              max={hi}
              step={p.step}
              suffix={u.label}
              disabled={disabled}
              changed={changed}
              onChange={update}
            />
          </div>
        )}
        {changed && <p className="explain was m">was {num(was)}</p>}
      </div>
    </div>
  );
}
