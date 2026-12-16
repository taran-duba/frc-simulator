import type { Entry } from "./types";
// Ledger kinds this file reads, as the engine writes them (src/sim.rs, src/sim/station.rs):
// "Pickup", "Release", "Entry {target}", "Place {station}", "Climb {station}" and
// "Rule {id} {effect}[ vs {robot}]". metrics.test.ts checks them against the engine source.
const credit = /^(Entry|Place|Climb) .+/;
const rule = (e: Entry) => e.kind.startsWith("Rule ");
const entry = (e: Entry) => e.kind.startsWith("Entry ");
const total = (events: Entry[]) => events.reduce((n, e) => n + e.delta, 0);
/** What one robot did directly, plus its alliance's debits. Rule-driven points are in `attribution`. */
export function metrics(
  events: Entry[],
  slot: number,
  side: number,
  tick: number,
) {
  const own = events.filter((e) => e.robot === slot);
  const credits = own.filter(
    (e) => e.side === side && e.delta > 0 && credit.test(e.kind),
  );
  const points = total(credits);
  return {
    "Direct points": points,
    "Points/min": tick ? (points * 6000) / tick : null,
    "First credit (s)": credits.length ? credits[0].tick / 100 : null,
    Pickups: own.filter((e) => e.kind === "Pickup").length,
    Releases: own.filter((e) => e.kind === "Release").length,
    Entries: credits.filter(entry).length,
    // Entries into this alliance's own targets that earned nothing. Entries into an opponent's
    // target are own goals and are counted in `attribution`.
    "Zero-point entries": own.filter(
      (e) => e.side === side && entry(e) && !e.delta,
    ).length,
    Placements: credits.filter((e) => e.kind.startsWith("Place ")).length,
    Climbs: credits.filter((e) => e.kind.startsWith("Climb ")).length,
    // Direct points are gross; removals and penalties land here so net is visible.
    "Alliance debits": total(
      events.filter((e) => e.side === side && e.delta < 0),
    ),
  };
}
/** Station a rule event assigns to the robot named after "vs", when it is that kind of event. */
const assigned = (kind: string, id: string) =>
  kind.endsWith(" vs " + id)
    ? /^Rule .+ CreditOpponentClimb\("(.*)"\) vs /.exec(kind)?.[1]
    : undefined;
/**
 * Points the ledger ties to this robot through season rules and through the other alliance's
 * targets. None of them is part of "Direct points" except rule-assigned climbs, which the
 * engine logs as ordinary climbs and this function only counts.
 *
 * A rule event carries the robot that triggered it and the alliance that received the points.
 * Most fouls are written as an award to the opponent, so they appear here as conceded points
 * and not as a debit on the robot's own alliance. `id` is the robot's season id; with it a climb
 * that a rule assigned to this robot (credit for an opponent's foul) is told apart from one it made.
 */
export function attribution(
  events: Entry[],
  slot: number,
  side: number,
  id?: string,
) {
  const own = events.filter((e) => e.robot === slot);
  const awarded =
    id === undefined
      ? []
      : events.flatMap((e) =>
          e.side === side ? (assigned(e.kind, id) ?? []) : [],
        );
  return {
    "Rule awards": total(
      own.filter((e) => e.side === side && e.delta > 0 && rule(e)),
    ),
    "Rule penalties": total(
      own.filter((e) => e.side === side && e.delta < 0 && rule(e)),
    ),
    // Net rule points the other alliance received because of this robot.
    "Conceded by rule": total(own.filter((e) => e.side !== side && rule(e))),
    "Own-goal entries": own.filter((e) => e.side !== side && entry(e)).length,
    "Own-goal points": total(own.filter((e) => e.side !== side && entry(e))),
    "Rule-assigned climbs": own.filter(
      (e) =>
        e.side === side &&
        e.delta > 0 &&
        e.kind.startsWith("Climb ") &&
        awarded.includes(e.kind.slice(6)),
    ).length,
  };
}
/**
 * Scoring events linked to this robot that neither `metrics` nor `attribution` counts. Empty for
 * every kind the engine writes today; anything listed here means a kind was added or renamed.
 */
export function unattributed(events: Entry[], slot: number, side: number) {
  return events.filter(
    (e) =>
      e.robot === slot &&
      e.delta !== 0 &&
      !rule(e) &&
      !(e.side !== side && entry(e)) &&
      !(e.side === side && e.delta > 0 && credit.test(e.kind)),
  );
}
/**
 * Mechanism failures the engine logs with delta 0 when a robot has `reliability`
 * (src/sim.rs, src/sim/reliability.rs, src/sim/station.rs). They are never credits: every
 * credit above needs a positive delta, and a climb credit is "Climb <station>" with the
 * station's points, so "Climb slip" (always 0) is never counted as a climb.
 */
export const FAILURES = ["Intake miss", "Feed jam", "Placement failed", "Climb slip"] as const;
export const isFailure = (e: Pick<Entry, "kind" | "delta">) => e.delta === 0 && (FAILURES as readonly string[]).includes(e.kind);
/** This robot's mechanism failures by kind, and their total. Zero everywhere for a robot without reliability. */
export function failures(events: Entry[], slot: number) {
  const own = events.filter((e) => e.robot === slot && isFailure(e));
  const by = Object.fromEntries(FAILURES.map((k) => [k, own.filter((e) => e.kind === k).length])) as Record<(typeof FAILURES)[number], number>;
  return { ...by, total: own.length };
}
export const difference = (a: number | null, b: number | null) =>
  a === null || b === null ? null : b - a;
export const fmt = (n: number | null) =>
  n === null ? "—" : String(Number(n.toFixed(2)));
