import { describe as group, expect, test } from "vitest";
// The engine source: the failure kinds are read out of it, so a renamed kind fails here.
import sim from "../src/sim.rs?raw";
import station from "../src/sim/station.rs?raw";
import reliability from "../src/sim/reliability.rs?raw";
import driver from "../src/sim/driver.rs?raw";
import { FAILURES, attribution, failures, isFailure, metrics, unattributed } from "./metrics";
import { driverState, mechanismState } from "./fidelity";
import type { Entry, Frame } from "./types";

/** The first capture of `pattern` in the engine source, or a failure naming what moved. */
function literal(source: string, pattern: RegExp) {
  const found = pattern.exec(source);
  if (!found) throw new Error("The engine no longer logs a kind matching " + pattern);
  return found[1];
}
// Each failure is logged with delta 0 (the last argument of `log`).
const kinds = {
  miss: literal(sim, /self\.log\("(Intake miss)"\.into\(\), Some\(i\), Some\(id\), side, 0\)/),
  jam: literal(sim, /self\.log\("(Feed jam)"\.into\(\), Some\(i\), piece, side, 0\)/),
  placement: literal(reliability, /self\.log\("(Placement failed)"\.into\(\), Some\(i\), Some\(id\), side, 0\)/),
  slip: literal(station, /self\.log\("(Climb slip)"\.into\(\), Some\(i\), None, side, 0\)/),
  climb: (id: string) => literal(station, /format!\("(Climb \{\})", st\.id\)/).replace("{}", id),
  place: (id: string) => literal(station, /format!\("(Place \{\})", st\.id\)/).replace("{}", id),
  pickup: literal(sim, /self\.log\("(Pickup)"\.into\(\), Some\(i\)/),
};
let next = 0;
const event = (kind: string, robot: number | null, side: number, delta = 0): Entry => ({ id: next++, tick: next * 10, phase: 0, kind, delta, robot, side });

group("mechanism failure events", () => {
  test("the list matches the kinds the engine logs and the driver profile reacts to", () => {
    expect([kinds.miss, kinds.jam, kinds.placement, kinds.slip]).toEqual([...FAILURES]);
    expect(driver).toMatch(/"Intake miss" \| "Feed jam" \| "Placement failed" \| "Climb slip"/);
  });
  // B1 (robot 0) is blue. A synthetic ledger with real engine kinds.
  const ledger = [
    event(kinds.pickup, 0, 0),
    event(kinds.miss, 0, 0),
    event(kinds.jam, 0, 0),
    event(kinds.jam, 0, 0),
    event(kinds.placement, 0, 0),
    event(kinds.place("peg"), 0, 0, 4),
    event(kinds.slip, 0, 0),
    event(kinds.slip, 0, 0),
    event(kinds.climb("rung"), 0, 0, 10),
    event(kinds.miss, 1, 0),
  ];
  test("failures are never counted as credit, and 'Climb slip' is never a climb", () => {
    const m = metrics(ledger, 0, 0, 6000);
    expect(m).toMatchObject({ "Direct points": 14, Placements: 1, Climbs: 1, Pickups: 1 });
    const without = ledger.filter((e) => !isFailure(e));
    expect(m).toEqual(metrics(without, 0, 0, 6000));
    expect(attribution(ledger, 0, 0, "B1")).toEqual(attribution(without, 0, 0, "B1"));
    expect(unattributed(ledger, 0, 0)).toEqual([]);
  });
  test("they are counted per robot and kind", () => {
    expect(failures(ledger, 0)).toEqual({ "Intake miss": 1, "Feed jam": 2, "Placement failed": 1, "Climb slip": 2, total: 6 });
    expect(failures(ledger, 1).total).toBe(1);
    expect(failures(ledger, 2).total).toBe(0);
  });
  test("only the zero-delta failure kinds are failures", () => {
    expect(isFailure(event(kinds.climb("rung"), 0, 0, 10))).toBe(false);
    expect(isFailure(event(kinds.climb("slip"), 0, 0, 10))).toBe(false);
    expect(isFailure(event(kinds.place("peg"), 0, 0, 4))).toBe(false);
    expect(isFailure(event(kinds.slip, 0, 0))).toBe(true);
  });
});

group("snapshot fields", () => {
  type State = Frame["snap"]["robots"][number];
  const legacy = { transfer_remaining: 0, fire_remaining: 0, pickup_remaining: 0 } as State;
  test("absent fields show nothing", () => {
    expect(mechanismState(legacy)).toEqual([]);
    expect(mechanismState(legacy, 50)).toEqual([]);
    expect(driverState(legacy.driver, 100)).toBeNull();
  });
  test("present timers show only while they hold the robot back, exact to the tick", () => {
    expect(mechanismState({ jam_remaining: 80, recovery_remaining: 40 })).toEqual(["Jammed 0.8 s", "Arm recovering 0.4 s"]);
    expect(mechanismState({ jam_remaining: 0, recovery_remaining: 0 })).toEqual([]);
    // A 4-tick remainder is not rounded away to "0.0 s" while the feed is still blocked.
    expect(mechanismState({ jam_remaining: 4 })).toEqual(["Jammed 0.04 s"]);
  });
  test("an idle shooter's whole spin-up time is not shown as spinning up", () => {
    // src/sim/drivetrain.rs Spinup::remaining: an idle shooter reports its whole spin-up time,
    // a running spin-up counts down from it, a spun-up wheel reports 0.
    expect(mechanismState({ spinup_remaining: 50 }, 50)).toEqual([]);
    expect(mechanismState({ spinup_remaining: 25 }, 50)).toEqual(["Spinning up 0.25 s"]);
    expect(mechanismState({ spinup_remaining: 0 }, 50)).toEqual([]);
    // Without the configured spin-up the two cases cannot be told apart, so nothing is claimed.
    expect(mechanismState({ spinup_remaining: 25 })).toEqual([]);
  });
  test("the driver report", () => {
    const d = { decided: 90, next: 100, objective: "Target hub", dwell_remaining: 20, hesitation_remaining: 0, abandoned: [["Station peg", 150], ["Piece 3", 50]] as [string, number][], aim_offset: 0.0349 };
    expect(driverState(d, 100)).toBe("Driver after Target hub · lining up 0.2 s · aim off by 2.0° · gave up on Station peg");
    expect(driverState({ ...d, objective: null, dwell_remaining: 0, hesitation_remaining: 40, abandoned: [], aim_offset: null }, 100)).toBe("Driver no objective · hesitating 0.4 s");
  });
});
