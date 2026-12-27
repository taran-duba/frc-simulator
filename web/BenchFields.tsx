// Rows for the bench inspector: a label with its explanation, and a box in the person's own units.
import type { ReactNode } from "react";
import { NumberBox } from "./Fields";
import { Tip } from "./ui";
import { unit, type Kind, type UnitSystem } from "./parameters";

export function Row({ label, tip, note, children }: { label: string; tip?: ReactNode; note?: ReactNode; children: ReactNode }) {
  return (
    <div className="spec">
      <span className="k">
        {label}
        {tip && <Tip label={"About " + label.toLowerCase()}>{tip}</Tip>}
      </span>
      <div className="v">
        {children}
        {note && <p className="explain">{note}</p>}
      </div>
    </div>
  );
}
/** A number stored in SI and typed in display units. `min` and `max` are SI. */
export function Amount({ label, value, kind, units, min, max, step = 0.01, suffix, set }: { label: string; value: number; kind: Kind; units: UnitSystem; min: number; max: number; step?: number; suffix?: string; set: (v: number) => void }) {
  const u = unit(kind, units);
  return <NumberBox label={label} value={value * u.k} min={min * u.k} max={max * u.k} step={step} suffix={suffix ?? u.label} onChange={(v) => set(v / u.k)} />;
}
/** The common case: one number in a row. */
export function NumberRow({ tip, note, ...amount }: Parameters<typeof Amount>[0] & { tip?: ReactNode; note?: ReactNode }) {
  return (
    <Row label={amount.label} tip={tip} note={note}>
      <Amount {...amount} />
    </Row>
  );
}
/** Two numbers that belong together, such as a position. */
export function PairRow({ label, tip, note, names = ["X", "Z"], value, set, ...rest }: { label: string; tip?: ReactNode; note?: ReactNode; names?: [string, string]; value: [number, number]; kind: Kind; units: UnitSystem; min: number; max: number; step?: number; set: (v: [number, number]) => void }) {
  return (
    <Row label={label} tip={tip} note={note}>
      <span className="bench-pair">
        {names.map((n, k) => (
          <span key={n}>
            <small>{n}</small>
            <Amount {...rest} label={`${label} ${n}`} value={value[k]} set={(v) => set(k ? [value[0], v] : [v, value[1]])} />
          </span>
        ))}
      </span>
    </Row>
  );
}
