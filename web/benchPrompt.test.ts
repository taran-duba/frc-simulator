import { expect, it } from "vitest";
import { engine, roof } from "./benchFixture";
import { benchPrompt, readBench } from "./benchPrompt";

const { presets } = engine;

it("puts the description, pieces, treads, motors and a readable example in the prompt", () => {
  const text = benchPrompt("  a belt that lifts the ball  ", presets);
  expect(text).toContain("What I want:\na belt that lifts the ball\n");
  for (const p of presets.pieces) expect(text).toContain(`"name":"${p.piece.name}"`);
  for (const t of presets.treads) expect(text).toContain(t.name);
  for (const m of presets.motors) expect(text).toContain(`${m.id} (`);
  const example = text.split("A working file to copy the format from:\n")[1].split("\n")[0];
  // The same numbers to the engine, which keeps them in single precision.
  const single = (x: unknown) => JSON.parse(JSON.stringify(x), (_, v) => (typeof v === "number" ? Math.fround(v) : v));
  expect(single(JSON.parse(example))).toEqual(single(presets.examples[0]));
  expect(text).not.toMatch(/\d\.\d{12}/);
  expect(text).not.toContain("undefined");
});
it("says which pieces belong to the open game", () => {
  expect(benchPrompt("x", { ...presets, game: [] })).not.toContain("the game I have open");
  expect(benchPrompt("x", { ...presets, game: presets.pieces.slice(0, 1) })).toContain("The first one is from the game I have open: use it unless");
  expect(benchPrompt("x", { ...presets, game: presets.pieces.slice(0, 2) })).toContain("The first 2 are from the game I have open: use one of those");
});
it("reads the mechanism out of an agent's answer", () => {
  const json = JSON.stringify(roof, null, 2);
  expect(readBench(json)).toEqual(roof);
  expect(readBench("It feeds 20 of 20.\n```json\n" + json + "\n```\nThe roof is a guess.")).toEqual(roof);
  expect(readBench(json.replace("{", '{"floor": null,'))).not.toHaveProperty("floor");
});
it("says what is wrong with an answer it cannot read", () => {
  expect(() => readBench("I could not do it.")).toThrow("no mechanism in that text");
  expect(() => readBench(JSON.stringify(roof).slice(0, -40))).toThrow("incomplete");
});
