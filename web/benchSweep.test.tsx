// Sweeps on the Prototype page: what can be swept, in which units, and how a result reads.
import { expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Report, Swept } from "./bench";
import { intake } from "./benchFixture";
import { wheelSpans } from "./BenchParts";
import { history } from "./BenchStart";
import { choices, currentOf, firstRange, knobsFor, spaced, SweepView, valueText } from "./BenchSweep";

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ");

it("offers what a part has: a wall can move, a motor can be swept", () => {
  const all = choices(intake);
  const of = (id: string) => knobsFor(all.find((c) => c.id === id)!);
  expect(of("front")).toEqual(["Up", "Along", "Radius", "Volts", "Ratio", "CurrentLimit"]);
  // The top roller follows the front one: its own voltage is not a setting.
  expect(of("top")).toEqual(["Up", "Along", "Radius"]);
  expect(of("bumper")).toEqual(["Up", "Along"]);
});
it("starts from a range around what the sketch has, in the direction the motor already turns", () => {
  // The motor runs at -10 V; a sweep leaves the direction alone.
  expect(currentOf(intake, "front", "Volts")).toBe(10);
  expect(firstRange(intake, "front", "Volts")).toEqual([3, 12]);
  expect(firstRange(intake, "front", "Up")).toEqual([-0.015, 0.015]);
  const [low, high] = firstRange(intake, "front", "Ratio");
  expect([low, high]).toEqual([1.5, 6]);
  expect(spaced(0.015, -0.015, 5)).toEqual([-0.015, -0.0075, 0, 0.0075, 0.015]);
});
it("writes values the way the team measures", () => {
  expect(valueText("Up", -0.0075, "metric")).toBe("-7.5 mm");
  expect(valueText("Up", 0, "metric")).toBe("as drawn");
  expect(valueText("Along", 0.0254, "imperial")).toBe("+1 in");
  expect(valueText("Radius", 0.03, "metric")).toBe("30 mm");
  // The sign of a voltage is only the direction.
  expect(valueText("Volts", -9, "metric")).toBe("9 V");
  expect(valueText("Ratio", 4.5, "metric")).toBe("4.5 : 1");
  expect(valueText("CurrentLimit", 40, "metric")).toBe("40 A");
});
const report = (fed: number): Report => ({ name: "x", trials: 10, pieces: 20, fed, stalled: 20 - fed, jammed: 0, lost: 0, missed: 0, success: fed / 20, low: Math.max(0, fed / 20 - 0.2), high: Math.min(1, fed / 20 + 0.2), squash: 0.12 + fed / 400, loads: [], warnings: [], runs: [] });
const swept: Swept = {
  sweep: { part: "front", knob: "Volts", values: [3, 6, 9, 12] },
  current: 6,
  trials: 10,
  points: [
    { value: 3, verdict: "Invalid", problem: "E_BENCH the voltage of front must be from -12 to 12" },
    { value: 6, verdict: "Stalls", report: report(2) },
    { value: 9, verdict: "Feeds", report: report(20) },
    { value: 12, verdict: "Feeds", report: report(20) },
  ],
  works: { from: 9, to: 12, below: 6, middle: 9 },
  noise: false,
  says: ["Tried 4 values for the voltage on front, 10 tries each.", "It feeds from 9 V to 12 V.", "Below that, at 6 V, the motor stalls.", "At 6 V now, the sketch is outside the range that feeds. The middle of that range is 9 V."],
};
it("leads with the answer, marks the range that feeds and where the sketch is now", () => {
  const html = renderToStaticMarkup(<SweepView swept={swept} units="metric" use={() => {}} busy={false} />);
  const t = text(html);
  expect(t).toContain("It feeds from 9 V to 12 V.");
  expect(t).toContain("at 6 V, the motor stalls");
  expect(t).toContain("Tried 4 values for the voltage on front, 10 tries each. The shaded rows are the range that feeds.");
  expect(html.match(/<tr class="works"/g)).toHaveLength(2);
  expect(html).toMatch(/<tr class="" aria-current="true"><th>6 V<small> now<\/small>/);
  expect(t).toContain("Stalls");
  // A value the sketch cannot be built at says why, without the code, and cannot be used.
  expect(t).toContain("Cannot be built the voltage of front must be from -12 to 12");
  expect(html.match(/>Use</g)).toHaveLength(2);
  // Outside the range that feeds is a warning, not a pass.
  expect(html).toContain('data-better="same"');
});
it("splits a roller into wheels with even gaps, edge to edge", () => {
  expect(wheelSpans([-0.15, 0.15], 3, 0.03)).toEqual([[-0.15, -0.12], [-0.015, 0.015], [0.12, 0.15]]);
  // Wider wheels than there is room for touch each other: no gaps, no overlap.
  const tight = wheelSpans([-0.1, 0.1], 4, 0.08);
  expect(tight[0][1]).toBeCloseTo(tight[1][0]);
  expect(tight[3][1]).toBeCloseTo(0.1);
});
it("says where a saved mechanism came from and whether it was tested", () => {
  expect(history({ name: "x", bench: intake })).toBe("");
  const origin = { cad: "a".repeat(16), name: "Robot v3", parts: [1, 2], drawn: intake, notes: [] };
  expect(history({ name: "x", bench: intake, origin })).toBe("from Robot v3 · not tested");
  expect(history({ name: "x", bench: intake, origin, report: report(19) })).toBe("from Robot v3 · 19 of 20 through in 10 tries");
});
