import { useEffect, useId, useState } from "react";
import type { Spec } from "./library";
import { num, unit, type Context, type Param } from "./units";

const decimals = (step: number) => (step >= 1 ? 0 : step >= 0.1 ? 1 : 2);
const round = (v: number, step: number) => Number(v.toFixed(decimals(step)));

/** A labeled number box that accepts typing and clamps on commit. */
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
  // Resync only when the value changed from outside, so "1." survives typing.
  useEffect(() => {
    if (Number(text) !== round(value, step)) setText(String(round(value, step)));
  }, [value, step]);
  const commit = () => {
    const v = Number(text);
    if (text.trim() === "" || !Number.isFinite(v)) setText(String(round(value, step)));
    else onChange(Math.min(max, Math.max(min, v)));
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
  const explain = (changed ? `was ${num(was)} · ` : "") + p.explain(spec, ctx);
  return (
    <div className={"spec" + (changed ? " changed" : "")}>
      <label className="k" htmlFor={id}>
        {p.label}
        <small>{p.hint}</small>
      </label>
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
        <p className="explain m" title={explain}>
          {explain}
        </p>
      </div>
    </div>
  );
}
