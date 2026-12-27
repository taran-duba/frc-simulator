// The engine writes its sentences in kg, m, cm and mm. The app shows the person's own units.
import { num, show, unit, type Kind, type UnitSystem } from "./parameters";

const kinds: Record<string, [Kind, number]> = { "m/s": ["speed", 1], kg: ["mass", 1], mm: ["length", 1e-3], cm: ["length", 1e-2], m: ["length", 1] };
// No lookbehind: the web view of older macOS versions cannot read one.
const measure = /(^|[^\w.-])(-?\d+(?:\.\d+)?)(?:( to | and | by )(-?\d+(?:\.\d+)?))? (m\/s|kg|mm|cm|m)(?![\w/²³])/g;
/**
 * An engine sentence with its measurements in `units` and its percentages as the app writes them. Text in quotes and the names in `keep` are
 * the person's own words, so "Spacer 5 mm" stays as it is written in the CAD.
 */
export function inUnits(text: string, units: UnitSystem, keep: readonly string[] = []): string {
  const own = keep.filter((n) => /\d (m\/s|kg|mm|cm|m)\b/.test(n) && text.includes(n)).sort((a, b) => b.length - a.length);
  const names = [...own.map((n) => n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")), '"[^"]*"'].join("|");
  return text
    .split(new RegExp(`(${names})`))
    .map((part, i) =>
      i % 2
        ? part
        : part.replace(measure, (_, before: string, a: string, join: string | undefined, b: string | undefined, name: string) => {
            const [kind, k] = kinds[name];
            return before + (b === undefined ? show(Number(a) * k, kind, units) : num(Number(a) * k * unit(kind, units).k) + join + show(Number(b) * k, kind, units));
          }),
    )
    .join("")
    // The app writes 95%, without the space.
    .replace(/(\d) %/g, "$1%");
}
