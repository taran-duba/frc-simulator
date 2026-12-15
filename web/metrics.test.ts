import { expect, it } from "vitest";
import { metrics, difference } from "./metrics";
it("isolates direct credits for this robot and alliance", () => {
  const events = [
    "Pickup",
    "Release",
    "Entry a",
    "Entry b",
    "Place x",
    "Climb y",
    "Rule a",
    "Correction: test",
    "Entry field",
    "Entry other",
    "Cross a",
  ].map((kind, i) => ({
    kind,
    id: i,
    phase: 0,
    tick: i * 100,
    robot: i === 8 ? null : 0,
    side: i === 9 ? 1 : 0,
    delta: i < 3 ? 0 : 2,
  }));
  expect(metrics(events, 0, 0, 3000)).toEqual({
    "Direct points": 6,
    "Points/min": 12,
    "First credit (s)": 3,
    Pickups: 1,
    Releases: 1,
    Entries: 1,
    "Zero-point entries": 1,
    Placements: 1,
    Climbs: 1,
    "Alliance debits": 0,
  });
  const removed = { ...events[4], kind: "Dislodged 4", robot: null, delta: -3 };
  expect(metrics([...events, removed], 0, 0, 3000)["Alliance debits"]).toBe(-3);
  expect(metrics([], 0, 0, 0)["Points/min"]).toBeNull();
  expect(metrics([], 0, 0, 1)["First credit (s)"]).toBeNull();
  expect(difference(0, 5)).toBe(5);
  expect(difference(null, 5)).toBeNull();
});
