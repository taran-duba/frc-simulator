import { expect, test } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Experiment, Outcome, type Pair } from "./Experiment";
import type { Entry, Info, Robot } from "./types";

// Synthetic comparison records built for these tests. No engine produced them and they are
// not measurements; they only exercise how a stored record is rendered.
const robot = (profile: Record<string, number>): Robot => ({
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 52, speed: 4, accel: 7, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
    ...profile,
  },
  route: [],
  start: [1, 1, 0],
  preload: 8,
});
const entry = (id: number, kind: string, delta: number, side = 0): Entry => ({ id, tick: 100 * (id + 1), phase: 0, kind, delta, robot: 0, side });
function trial(r: Robot, events: Entry[], config: string) {
  return {
    project: {
      seed: 42, sandbox: false, practice_phase: null, human: null, package: null,
      season: { id: "synthetic", revision: "test", robots: [r], phases: [{ id: "teleop", ticks: 6000 }], coverage: [] },
    },
    snapshot: { tick: 6000, score: [events.reduce((n, e) => n + (e.side ? 0 : e.delta), 0), 0], robots: [{ inventory: [], auto: { completed: null, missed: 0 } }] },
    events,
    config,
    ledger: "ledger-" + config,
  } as unknown as Pair["baseline"];
}
const render = (pair: Pair, units: "metric" | "imperial" = "metric") =>
  renderToStaticMarkup(<Outcome pair={pair} units={units} />)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/\s+/g, " ");

test("a version 1 fire_ticks record on a three-lane robot shows the true totals and a legacy note", () => {
  // Shape of a record saved before this change: a key, no parameter and no changes.
  const legacy: Pair = {
    slot: 0,
    key: "fire_ticks",
    build: "old-build",
    baseline: trial(robot({ lanes: 3, fire_ticks: 12 }), [entry(0, "Release", 0), entry(1, "Entry hub", 3)], "config-a"),
    variant: trial(robot({ lanes: 3, fire_ticks: 4 }), [entry(0, "Release", 0), entry(1, "Entry hub", 3), entry(2, "Entry hub", 3)], "config-b"),
  };
  const page = render(legacy);
  // The old header read "8.3 balls/s → 25 balls/s" for this pair.
  expect(page).toContain("B1 · Shot rate · 25 pieces/s → 75 pieces/s");
  expect(page).toContain("A ran 12 ticks per cycle across 3 lanes. B ran 4 ticks per cycle across 3 lanes.");
  expect(page).toContain("Stored engine settings that differ: fire_ticks 12 → 4.");
  expect(page).toContain("Legacy record: shot rate was entered per lane when this comparison was made (it showed 8.3 pieces/s → 25 pieces/s).");
  expect(page).toContain("true totals across 3 lanes");
  expect(page).toContain("timed bots");
  expect(page).toContain("Ledger ledger-config-b");
  expect(page).toContain("B1 earned 3 more direct points in B.");
});

test("a current record carries no legacy note and prints A and B apart", () => {
  const current: Pair = {
    mode: "timed bots",
    slot: 0,
    key: "fire_ticks",
    parameter: "shot_rate",
    changes: { fire_ticks: 34 },
    build: "build",
    baseline: trial(robot({ fire_ticks: 35 }), [], "config-a"),
    variant: trial(robot({ fire_ticks: 34 }), [], "config-b"),
  };
  const page = render(current);
  // Both rates print as 2.9 at the usual precision.
  expect(page).toContain("B1 · Shot rate · 2.86 pieces/s → 2.94 pieces/s");
  expect(page).toContain("A ran one shot every 35 ticks. B ran one shot every 34 ticks.");
  expect(page).not.toContain("Legacy record");
});

test("the header comes from the stored configurations, in the viewer's units, with engine caps", () => {
  const pair: Pair = {
    slot: 0,
    key: "accel",
    build: "build",
    baseline: trial(robot({}), [], "a"),
    variant: trial(robot({ accel: 20 }), [], "b"),
  };
  const page = render(pair, "imperial");
  expect(page).toContain("B1 · Acceleration · 23 ft/s² → 65.6 ft/s²");
  expect(page).toContain("B: traction (1 × 9.81 m/s²) limits it to 32.2 ft/s².");
  expect(page).toContain("Stored engine settings that differ: accel 7 → 20.");
});

test("rule-driven rows are in the table and unknown scoring kinds are called out", () => {
  const pair: Pair = {
    slot: 0,
    key: "speed",
    parameter: "speed",
    build: "build",
    baseline: trial(robot({}), [entry(0, "Rule G407 OpponentAward(15) vs R1", 15, 1), entry(1, "Entry red-hub", 3, 1)], "a"),
    variant: trial(robot({ speed: 3 }), [entry(0, "Bonus zone", 5)], "b"),
  };
  const page = render(pair);
  for (const rowName of ["Rule awards", "Rule penalties", "Conceded by rule", "Own-goal entries", "Own-goal points", "Rule-assigned climbs", "Alliance debits", "Direct points"])
    expect(page, rowName).toContain(rowName);
  expect(page).toContain("Conceded by rule 15 0 -15");
  expect(page).toContain("Own-goal entries 1 0 -1");
  expect(page).toContain("1 scoring event linked to B1 fit none of the rows above: Bonus zone.");
  expect(page).toContain("Conceded by rule is what rules gave the other alliance because of this robot");
});

test("the form states what A runs, the limits for B and why Run is not yet available", () => {
  const routed: Robot = {
    ...robot({}),
    bot: { role: "Scorer", speed_scale: 0.92, reaction_ticks: 10, steering_noise: 0 },
    route: [{ x: 2, y: 2, heading: 0, speed: 2.5, wait: 0, action: "Idle" }],
  };
  const info = { epoch: 1, project: { seed: 42, season: { robots: [routed] } } } as unknown as Info;
  const page = renderToStaticMarkup(<Experiment info={info} slot={0} select={() => {}} complete={() => {}} units="imperial" />)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/\s+/g, " ");
  // Top speed is the default setting. 4 m/s is 13.1 ft/s.
  expect(page).toContain("A uses 13.1 ft/s");
  expect(page).toContain("A: its bot policy drives at 92% of top speed, so bot-controlled driving peaks at 12.1 ft/s.");
  expect(page).toContain("A: route legs use their own waypoint speeds, not top speed.");
  expect(page).toContain("Allowed: 8.21 to 39.37 ft/s. The minimum is set because waypoint 1 of B1's route drives at 8.2 ft/s, and top speed cannot be below a waypoint speed.");
  expect(page).toContain("Enter a value for B.");
});

// The form as it stands after a value was typed, rendered without a browser.
const typed = (r: Robot, parameter: string, value: string, units: "metric" | "imperial" = "metric") =>
  renderToStaticMarkup(
    <Experiment info={{ epoch: 1, project: { seed: 42, season: { robots: [r] } } } as unknown as Info} slot={0} select={() => {}} complete={() => {}} units={units} start={{ parameter, value }} />,
  )
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/\s+/g, " ");
const runDisabled = (r: Robot, parameter: string, value: string) =>
  /<button class="primary" disabled=""/.test(
    renderToStaticMarkup(
      <Experiment info={{ epoch: 1, project: { seed: 42, season: { robots: [r] } } } as unknown as Info} slot={0} select={() => {}} complete={() => {}} units="metric" start={{ parameter, value }} />,
    ),
  );

test("the live preview states what B will run after quantization, on a multi-lane shooter", () => {
  const wide = robot({ lanes: 3, fire_ticks: 12 });
  // 100 × 3 ÷ 12 = 25 pieces/s. The form this replaces showed 8.3 here.
  expect(typed(wide, "shot_rate", "")).toContain("A uses 25 pieces/s (12 ticks per cycle across 3 lanes)");
  // 40 pieces/s over three lanes is 7.5 ticks, stored as 8: 37.5 pieces/s.
  const page = typed(wide, "shot_rate", "40");
  expect(page).toContain("B will run 37.5 pieces/s (8 ticks per cycle across 3 lanes).");
  expect(runDisabled(wide, "shot_rate", "40")).toBe(false);
  // Typing A's own rate is refused with the reason, and Run stays off.
  expect(typed(wide, "shot_rate", "25")).toContain("which is what A already uses");
  expect(runDisabled(wide, "shot_rate", "25")).toBe(true);
});

test("an intake rate that moves batch and interval together names both engine settings", () => {
  const batch = robot({ pickup_batch: 4, pickup_ticks: 47 });
  const page = typed(batch, "intake_rate", "30");
  expect(page).toContain("A uses 8.5 pieces/s (4 at a time every 47 ticks (0.47 s))");
  expect(page).toContain("B will run 30 pieces/s (3 at a time every 10 ticks (0.1 s)).");
  expect(page).toContain("It changes 2 engine settings together: pickup_ticks 47 → 10, pickup_batch 4 → 3.");
  // One engine setting: nothing extra to name.
  expect(typed(robot({}), "capacity", "20")).not.toContain("engine settings together");
});

test("a traction change the engine cannot see keeps Run off and says why", () => {
  const page = typed(robot({}), "grip", "2");
  expect(page).toContain("Allowed: 0.1 to 3.");
  expect(page).toContain("A and B would run the same: traction only acts through the acceleration cap");
  expect(runDisabled(robot({}), "grip", "2")).toBe(true);
  expect(runDisabled(robot({}), "grip", "0.5")).toBe(false);
});

test("a setting the robot cannot use is listed off with its reason and cannot run", () => {
  const none: Robot = { ...robot({}), equipment: { intake: true, shooter: false, place: false, climb: false, intake_edge: "Front", transfer_ticks: 0, elevation_spread: 0 } };
  const page = typed(none, "shot_rate", "10");
  expect(page).toContain("B1 has no shooter. Choose another setting.");
  expect(page).not.toContain("B will run");
  expect(runDisabled(none, "shot_rate", "10")).toBe(true);
});

test("limits that leave no other value say so instead of printing an empty range", () => {
  const pinned: Robot = { ...robot({ speed: 12 }), route: [{ x: 2, y: 2, heading: 0, speed: 12, wait: 0, action: "Idle" }] };
  const page = typed(pinned, "speed", "30", "imperial");
  expect(page).toContain("No other value is allowed. The minimum is set because waypoint 1 of B1's route drives at 39.4 ft/s");
  expect(page).not.toContain("Allowed: 39.38 to 39.37");
});
