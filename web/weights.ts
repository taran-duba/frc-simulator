// Robot weight from its parts, for robots that do not exist yet. The figures and where each comes
// from are in weights.json.
import { partById, systems, type Spec } from "./library";
import type { Fitted } from "./robots";
import data from "./weights.json";

type Range = [number, number, number];
type Entry = { kg: number[]; basis?: string; wide?: boolean };
const table = data.parts as Record<string, Entry>;
export type Item = { label: string; kg: Range; basis: string };
export type Estimate = {
  items: Item[];
  /** Robot without bumpers and battery: what most weight rules limit. */
  low: number;
  likely: number;
  high: number;
  bumpers: number;
  battery: number;
  /** Everything the simulator drives: likely weight, bumpers and battery. */
  total: number;
};
const times = (kg: readonly number[], k: number) => kg.map((v) => v * k) as Range;
const estimateText = "Engineering estimate.";

export const batteryMass = data.battery.kg;
export const bumperMass = (length: number, width: number) => data.bumpers.kg_per_m[1] * (2 * (length + width) + 4 * data.bumpers.depth_m);

export function estimate(s: Pick<Spec, "length" | "width" | "height">, parts: Fitted): Estimate {
  const around = 2 * (s.length + s.width),
    f = data.frame,
    items: Item[] = [
      {
        label: "Frame and belly pan",
        // The outer rails plus one cross member.
        kg: f.rail_kg_per_m.map((r, i) => r * (around + s.width) + f.pan_kg_per_m2[i] * s.length * s.width) as Range,
        basis: f.basis,
      },
      // Superstructure grows with the height above the drive base.
      { label: "Uprights and mounts", kg: times(f.upright_kg_per_m, Math.max(0, s.height - 0.2) * 2), basis: f.basis },
      { label: "Electronics and wiring", kg: data.electronics.kg as Range, basis: data.electronics.basis },
    ];
  for (const { id, label } of systems) {
    const entry = table[parts[id] ?? ""];
    const kg = entry?.kg;
    if (!kg || !kg[2]) continue;
    // Full-width mechanisms get heavier with the frame's width.
    const k = entry.wide ? 0.4 + (0.6 * s.width) / data.wide_reference_m : 1;
    items.push({ label: partById(parts[id]!)?.short ?? label, kg: times(kg, k), basis: entry.basis ?? estimateText });
  }
  const likely = items.reduce((a, x) => a + x.kg[1], 0),
    // Parts are rarely all light or all heavy, so the spread adds as independent errors.
    spread = (i: 0 | 2) => Math.sqrt(items.reduce((a, x) => a + (x.kg[i] - x.kg[1]) ** 2, 0)),
    bumpers = bumperMass(s.length, s.width),
    battery = data.battery.kg;
  return { items, low: likely - spread(0), likely, high: likely + spread(2), bumpers, battery, total: likely + bumpers + battery };
}
/** The spec with its weight following its parts, when it is set to. */
export const weigh = (s: Spec, parts: Fitted): Spec => (s.mass_auto ? { ...s, mass: Math.round(estimate(s, parts).total * 100) / 100 } : s);
export const weightSources = data.sources;
export const weightNote = data.note;
