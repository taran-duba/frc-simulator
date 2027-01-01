/** Small inputs the From CAD page shares. */
import { useEffect, useState } from "react";

/** A number box that may be empty. Empty means "not known", which is different from zero. */
export function MaybeNumber({ value, min, max, digits = 2, suffix, label, placeholder, disabled, set }: {
  value: number | undefined;
  min: number;
  max: number;
  digits?: number;
  suffix: string;
  label: string;
  placeholder?: string;
  disabled?: boolean;
  set: (v: number | undefined) => void;
}) {
  const shown = value === undefined ? "" : String(+value.toFixed(digits));
  const [text, setText] = useState(shown);
  useEffect(() => setText(shown), [shown]);
  const commit = () => {
    if (text === shown) return;
    const v = readNumber(text, min, max);
    if (v === null) setText(shown);
    else {
      set(v);
      setText(v === undefined ? "" : String(+v.toFixed(digits)));
    }
  };
  return (
    <span className="numbox">
      <input
        className="m"
        inputMode="decimal"
        aria-label={label}
        placeholder={placeholder}
        disabled={disabled}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === "Enter" && commit()}
      />
      {suffix && <span className="m">{suffix}</span>}
    </span>
  );
}
/** Typed text as a number inside the limits, undefined when empty, null when it is not a number. */
export function readNumber(text: string, min: number, max: number): number | undefined | null {
  if (!text.trim()) return undefined;
  const v = Number(text.replace(",", "."));
  return Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : null;
}
