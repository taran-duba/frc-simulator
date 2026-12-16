import { expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Lesson } from "./Lesson";
import type { Frame, Project } from "./types";

// A minimal synthetic project and frame: one robot at its start, nothing scored.
const robot = { id: "B1", side: 0, start: [1, 1, 0], route: [], preload: 0, profile: { size: [0.7, 0.7, 0.4], drive: "Swerve", speed: 4 } };
const p = { season: { id: "range", revision: "r1", robots: [robot] }, sandbox: true, practice_phase: null, human: 0, seed: 1, package: null } as unknown as Project;
const f = { tick: 0, done: false, robots: [{ pose: { pos: [1, 1, 0], heading: 0 }, inventory: [] }] } as unknown as Frame["snap"];
const step = (n: number) =>
  renderToStaticMarkup(<Lesson step={n} advance={() => {}} p={p} f={f} events={[]} compared={false} match={() => {}} exit={() => {}} page="Simulator" reset={false} />)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/\s+/g, " ");

it("the one-seed practice replay says a single seed can be luck", () => {
  const text = step(7);
  expect(text).toContain("8 / 15 · Change one setting");
  expect(text).toContain("keep everything else");
  expect(text).toContain("one simulated match per setting, so a difference here can be luck");
});

it("teaches a controlled experiment: seeds, the interval, inconclusive, many changes, not real probabilities", () => {
  const all = [11, 12, 13, 14].map(step).join(" ");
  expect(all).toContain("12 / 15 · Run several seeds");
  expect(all).toContain("A and B play the same seeds, so every seed gives one paired difference");
  expect(all).toContain("a direction from 5 or 10 is provisional");
  expect(all).toContain("With at least 5 seeds, if the whole interval is on one side of zero, the result favors A or B.");
  expect(all).toContain("If it includes zero, the answer is inconclusive");
  expect(all).toContain("That is a valid answer, not a failure");
  expect(all).toContain("changes many settings at once");
  expect(all).toContain("not which change caused it");
  expect(all).toContain("not the probability that a real robot wins a match");
});

it("reading steps can be passed and the closing exercise points to the workspace", () => {
  expect(renderToStaticMarkup(<Lesson step={12} advance={() => {}} p={p} f={f} events={[]} compared={false} match={() => {}} exit={() => {}} page="Simulator" reset={false} />)).toMatch(
    /<button class="primary">Next<\/button>/,
  );
  const end = step(15);
  expect(end).toContain("Next exercise");
  expect(end).toContain("Write your question, change one setting, run 10 seeds and read the headline interval");
  // The timed-bots button still sits on "Run the clock".
  expect(step(9)).toContain("Run the clock");
  expect(step(9)).toContain("Run timed bots");
});
