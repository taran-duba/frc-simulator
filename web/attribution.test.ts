import { describe as group, expect, test } from "vitest";
// The engine source itself: the ledger kinds below are read out of it, so a renamed or
// reworded kind fails here instead of silently dropping out of the comparison table.
import sim from "../src/sim.rs?raw";
import station from "../src/sim/station.rs?raw";
import rules from "../src/rules.rs?raw";
import { attribution, metrics, unattributed } from "./metrics";
import type { Entry } from "./types";

/** The first capture of `pattern` in the engine source, or a failure naming what moved. */
function literal(source: string, pattern: RegExp) {
  const found = pattern.exec(source);
  if (!found) throw new Error("The engine no longer logs a kind matching " + pattern);
  return found[1];
}
/** Kinds as the engine formats them. `{}` and `{id}`-style holes are filled like format! does. */
const kinds = {
  release: literal(sim, /self\.log\("(Release)"\.into\(\), Some\(i\)/),
  pickup: literal(sim, /self\.log\("(Pickup)"\.into\(\), Some\(i\)/),
  entry: (target: string) => literal(sim, /format!\("(Entry \{\})", t\.id\)/).replace("{}", target),
  cross: (target: string) => literal(sim, /format!\("(Cross \{\})", t\.id\)/).replace("{}", target),
  out: literal(sim, /self\.log\("(Out)"\.into\(\)/),
  correction: (why: string) => literal(sim, /format!\("(Correction: \{reason\})"\)/).replace("{reason}", why),
  rule: (id: string, effect: string, versus?: string) =>
    literal(sim, /format!\("(Rule \{id\} \{e:\?\})"\)/).replace("{id}", id).replace("{e:?}", effect) +
    (versus === undefined ? "" : literal(sim, /format!\("( vs \{\})", self\.season\.robots\[other\]\.id\)/).replace("{}", versus)),
  place: (id: string) => literal(station, /format!\("(Place \{\})", st\.id\)/).replace("{}", id),
  climb: (id: string) => literal(station, /format!\("(Climb \{\})", st\.id\)/).replace("{}", id),
  latch: (id: string) => literal(station, /format!\("(Latch \{\})", st\.id\)/).replace("{}", id),
  unqualified: (id: string) => literal(station, /format!\("(Unqualified \{\})", st\.id\)/).replace("{}", id),
  dislodged: (id: string) => literal(station, /format!\("(Dislodged \{\})", st\.id\)/).replace("{}", id),
};
/** Rule effects as Rust's Debug prints them, checked against the enum in src/rules.rs. */
const effect = {
  award: (n: number) => `${literal(rules, /^\s+(Award)\(i32\),$/m)}(${n})`,
  penalty: (n: number) => `${literal(rules, /^\s+(Penalty)\(i32\),$/m)}(${n})`,
  opponentAward: (n: number) => `${literal(rules, /^\s+(OpponentAward)\(i32\),$/m)}(${n})`,
  creditClimb: (name: string) => `${literal(rules, /^\s+(CreditOpponentClimb)\(String\),$/m)}("${name}")`,
};
let next = 0;
const event = (kind: string, robot: number | null, side: number, delta = 0, tick = next * 10): Entry => ({ id: next++, tick, phase: 0, kind, delta, robot, side });

test("the kinds read from the engine source are the ones this table was written for", () => {
  expect([kinds.release, kinds.pickup, kinds.out]).toEqual(["Release", "Pickup", "Out"]);
  expect([kinds.entry("hub"), kinds.place("L2"), kinds.climb("rung"), kinds.cross("hub")]).toEqual(["Entry hub", "Place L2", "Climb rung", "Cross hub"]);
  expect(kinds.rule("G407", effect.opponentAward(15), "R2")).toBe("Rule G407 OpponentAward(15) vs R2");
  expect(kinds.rule("pearl", effect.award(2))).toBe("Rule pearl Award(2)");
  expect(kinds.rule("G1", effect.creditClimb("rung"), "B2")).toBe('Rule G1 CreditOpponentClimb("rung") vs B2');
});

group("a ledger written with real engine kinds", () => {
  // Robot 0 (B1) and robot 1 (B2) are blue (side 0); robot 3 (R1) is red. The match lasts 60 s.
  const ledger: Entry[] = [
    event(kinds.pickup, 0, 0),
    event(kinds.pickup, 0, 0),
    event(kinds.release, 0, 0),
    event(kinds.entry("blue-hub"), 0, 0, 3, 500),
    // A rule pays the blue alliance 2 more for that entry: caused by B1, not a direct credit.
    event(kinds.rule("pearl", effect.award(2)), 0, 0, 2),
    event(kinds.release, 0, 0),
    // Entered an inactive blue target: counted, worth nothing.
    event(kinds.entry("blue-hub"), 0, 0, 0),
    event(kinds.release, 0, 0),
    // Own goal: B1's piece entered the red target, so the entry is on red's side.
    event(kinds.entry("red-hub"), 0, 1, 3),
    event(kinds.release, 0, 0),
    event(kinds.entry("red-hub"), 0, 1, 0),
    event(kinds.cross("blue-hub"), 0, 0),
    event(kinds.out, 0, 0),
    // B1 fouls R1: REBUILT-style fouls are awards to the other alliance.
    event(kinds.rule("G407", effect.opponentAward(15), "R1"), 0, 1, 15),
    // A season that uses a true penalty debits the robot's own alliance.
    event(kinds.rule("G999", effect.penalty(4)), 0, 0, -4),
    event(kinds.place("L2"), 0, 0, 4),
    event(kinds.latch("rung"), 0, 0),
    event(kinds.climb("rung"), 0, 0, 10),
    // Another blue robot scores and a referee correction lands on blue: neither is B1's.
    event(kinds.entry("blue-hub"), 1, 0, 3),
    event(kinds.correction("test"), null, 0, -2),
    event(kinds.dislodged("L2"), null, 0, -4),
    // Red is fouled by R1 against B2, and R1 scores.
    event(kinds.rule("G407", effect.opponentAward(15), "B2"), 3, 0, 15),
    event(kinds.entry("red-hub"), 3, 1, 3),
    event(kinds.unqualified("rung"), 1, 0),
  ];
  test("direct points stay the robot's own entry, placement and climb credits", () => {
    expect(metrics(ledger, 0, 0, 6000)).toEqual({
      "Direct points": 17,
      "Points/min": 17,
      "First credit (s)": 5,
      Pickups: 2,
      Releases: 4,
      Entries: 1,
      "Zero-point entries": 1,
      Placements: 1,
      Climbs: 1,
      "Alliance debits": -10,
    });
  });
  test("rule awards, conceded points and own goals are separate rows", () => {
    expect(attribution(ledger, 0, 0, "B1")).toEqual({
      "Rule awards": 2,
      "Rule penalties": -4,
      "Conceded by rule": 15,
      "Own-goal entries": 2,
      "Own-goal points": 3,
      "Rule-assigned climbs": 0,
    });
  });
  test("zero-point entries count only this alliance's targets (MET-03)", () => {
    // The scoreless entry into the red target is an own goal, not a zero-point entry.
    expect(metrics(ledger, 0, 0, 6000)["Zero-point entries"]).toBe(1);
    expect(attribution(ledger, 0, 0)["Own-goal entries"]).toBe(2);
  });
  test("the offender carries the foul, the fouled alliance only sees its total (MET-01)", () => {
    // R1 conceded 15 to blue; nothing about it appears in R1's own direct points.
    expect(attribution(ledger, 3, 1, "R1")).toMatchObject({ "Conceded by rule": 15, "Rule awards": 0 });
    expect(metrics(ledger, 3, 1, 6000)).toMatchObject({ "Direct points": 3, "Alliance debits": 0 });
    // B2 was fouled: the 15 points belong to no blue robot's rows.
    expect(attribution(ledger, 1, 0, "B2")).toMatchObject({ "Rule awards": 0, "Conceded by rule": 0 });
  });
  test("every scoring event linked to a robot lands in exactly one row", () => {
    for (const [slot, side] of [[0, 0], [1, 0], [3, 1]] as const) {
      expect(unattributed(ledger, slot, side)).toEqual([]);
      const m = metrics(ledger, slot, side, 6000),
        a = attribution(ledger, slot, side);
      const linked = ledger.filter((e) => e.robot === slot).reduce((n, e) => n + e.delta, 0);
      expect(m["Direct points"] + a["Rule awards"] + a["Rule penalties"] + a["Conceded by rule"] + a["Own-goal points"]).toBe(linked);
    }
  });
  test("a scoring kind the table does not know is reported, not dropped", () => {
    const odd = event("Bonus zone", 0, 0, 5);
    expect(unattributed([...ledger, odd], 0, 0)).toEqual([odd]);
    // A renamed credit kind would land here too.
    expect(unattributed([event("Score blue-hub", 0, 0, 3)], 0, 0)).toHaveLength(1);
  });
});

test("a climb a rule assigned for an opponent's foul is flagged (MET-03)", () => {
  // R1 fouls B2 during the endgame; the rule credits B2 with the rung, and the engine later logs it as a climb.
  const ledger = [
    event(kinds.rule("G1", effect.creditClimb("rung"), "B2"), 3, 0, 0),
    event(kinds.climb("rung"), 1, 0, 10),
    event(kinds.climb("rung"), 0, 0, 10),
  ];
  expect(metrics(ledger, 1, 0, 6000)).toMatchObject({ "Direct points": 10, Climbs: 1 });
  expect(attribution(ledger, 1, 0, "B2")["Rule-assigned climbs"]).toBe(1);
  // B1 climbed the same rung itself.
  expect(attribution(ledger, 0, 0, "B1")["Rule-assigned climbs"]).toBe(0);
  // Without the robot's id the two cannot be told apart, so nothing is claimed.
  expect(attribution(ledger, 1, 0)["Rule-assigned climbs"]).toBe(0);
});
