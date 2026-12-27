import { expect, it } from "vitest";
import { arm, engine, intake, roof } from "./benchFixture";
import { FEED, patched, renamed } from "./benchSketch";
import { blame, cancelled, compare, counts, differences, failures, findingName, outcomeWhy, refusal, sentence, setting, settingText, verdict } from "./benchWords";
import type { Robot } from "./types";

const { good, stall } = engine;
it("turns a refusal into a sentence and finds the part it names", () => {
  const e = "E_BENCH roller front is geared to itself";
  expect(refusal(e)).toBe(true);
  expect(sentence(e)).toBe("Roller front is geared to itself.");
  expect(sentence("E_BENCH the piece is 356 mm across", "imperial")).toBe("The piece is 14 in across.");
  expect(blame(e, intake)).toEqual([{ kind: "roller", id: "front" }]);
  expect(blame("E_BENCH the feed start overlaps roller front; move it", intake)[0]).toEqual(FEED);
  // "front" is not named by "front 2".
  const two = renamed(intake, { kind: "roller", id: "top" }, "front 2")!;
  expect(blame("E_BENCH roller front 2 is too small", two)).toEqual([{ kind: "roller", id: "front 2" }]);
  expect(refusal("E_BENCH_CANCELLED stopped")).toBe(false);
  expect(cancelled("E_BENCH_CANCELLED stopped")).toBe(true);
});
it("lists the trials to watch", () => {
  expect(counts(stall)).toMatchObject({ Fed: 0, Stalled: 10 });
  expect(failures(stall).map((f) => f.seed)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  expect(failures(good).length).toBe(1);
});
it("picks a better design only when the ranges are apart", () => {
  expect(verdict(good, stall)).toMatchObject({ better: "A", title: "Design A got more pieces through" });
  expect(verdict(stall, good).better).toBe("B");
  const same = verdict(good, { ...good, success: 0.8, low: 0.5, high: 0.95 });
  expect(same.better).toBe("same");
  expect(same.body).toContain("overlap");
});
it("compares each number the same way", () => {
  const rows = compare(good, stall, "metric");
  expect(rows[0]).toMatchObject({ label: "Got through", better: "A" });
  expect(rows.find((r) => r.label === "Exit speed")).toMatchObject({ b: "none", better: "none" });
  const slow = { ...good, feed: { ...good.feed!, min: 5, median: 6, max: 7 } };
  expect(compare(good, slow, "metric").find((r) => r.label === "Time to feed")).toMatchObject({ says: "A is faster", better: "A" });
  expect(compare(good, good, "metric").find((r) => r.label === "Exit speed")?.better).toBe("same");
});
it("names what changed", () => {
  expect(differences(intake, intake)).toEqual([]);
  expect(differences(intake, patched(intake, { kind: "roller", id: "top" }, { radius: 0.05 }))).toEqual(["top"]);
  expect(differences(roof, arm).length).toBeGreaterThan(3);
});
it("reads a robot setting and gives it a unit", () => {
  const f = engine.findings[0];
  expect(findingName(f)).toBe("Pieces the intake gets");
  expect(settingText(f.field, f.value, "metric")).toBe("95%");
  expect(settingText("/profile/pickup_ticks", 31, "metric")).toBe("0.31 s");
  expect(settingText(f.field, undefined, "metric")).toBe("not set");
  expect(setting({ reliability: { intake_success: 0.4 } } as unknown as Robot, f.field)).toBe(0.4);
  expect(setting({} as Robot, f.field)).toBeUndefined();
});
it("uses no em dashes", () => {
  expect(Object.values(outcomeWhy).join("")).not.toContain("\u2014");
});
