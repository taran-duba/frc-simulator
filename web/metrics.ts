import type { Entry } from "./types";
export function metrics(
  events: Entry[],
  slot: number,
  side: number,
  tick: number,
) {
  const own = events.filter((e) => e.robot === slot);
  const credits = own.filter(
    (e) =>
      e.side === side && e.delta > 0 && /^(Entry|Place|Climb) .+/.test(e.kind),
  );
  const points = credits.reduce((n, e) => n + e.delta, 0);
  return {
    "Direct points": points,
    "Points/min": tick ? (points * 6000) / tick : null,
    "First credit (s)": credits.length ? credits[0].tick / 100 : null,
    Pickups: own.filter((e) => e.kind === "Pickup").length,
    Releases: own.filter((e) => e.kind === "Release").length,
    Entries: credits.filter((e) => e.kind.startsWith("Entry ")).length,
    "Zero-point entries": own.filter(
      (e) => e.kind.startsWith("Entry ") && !e.delta,
    ).length,
    Placements: credits.filter((e) => e.kind.startsWith("Place ")).length,
    Climbs: credits.filter((e) => e.kind.startsWith("Climb ")).length,
    // Direct points are gross; removals and penalties land here so net is visible.
    "Alliance debits": events
      .filter((e) => e.side === side && e.delta < 0)
      .reduce((n, e) => n + e.delta, 0),
  };
}
export const difference = (a: number | null, b: number | null) =>
  a === null || b === null ? null : b - a;
export const fmt = (n: number | null) =>
  n === null ? "—" : String(Number(n.toFixed(2)));
