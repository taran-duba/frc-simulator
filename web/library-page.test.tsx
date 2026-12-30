import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { gameName, gameOf, games, savesFor } from "./GameLibrary";
import { Home } from "./Home";
import type { SaveEntry } from "./types";

const save = (name: string, pkg: string | null, readable = true): SaveEntry => ({ name, package: pkg, season: pkg ? gameOf(pkg) : "range", readable, modified: 1_700_000_000 });

describe("the library groups saves under games", () => {
  it("names games for people", () => {
    expect(gameName("range")).toBe("Practice field");
    expect(gameName(null)).toBe("Practice field");
    expect(gameName("reefscape-study")).toBe("Reefscape study");
  });
  it("groups installed versions by game, newest first, with the practice field last", () => {
    const list = games(["rebuilt-fuel-study@draft5", "rebuilt-fuel-study@draft13", "reefscape-study@study1"]);
    expect(list.map((g) => g.id)).toEqual(["rebuilt-fuel-study", "reefscape-study", "range"]);
    expect(list[0].packages).toEqual(["rebuilt-fuel-study@draft13", "rebuilt-fuel-study@draft5"]);
  });
  it("lists each save under its own game and leaves unreadable ones out", () => {
    const all = [save("worlds", "reefscape-study@study1"), save("drills", null), save("broken", null, false)];
    expect(savesFor(all, "reefscape-study").map((x) => x.name)).toEqual(["worlds"]);
    expect(savesFor(all, "range").map((x) => x.name)).toEqual(["drills"]);
    // A game opened from a file has no package; its saves still belong to it.
    const loose = { ...save("loose", null), season: "synthetic-arena" };
    expect(savesFor([...all, loose], "synthetic-arena").map((x) => x.name)).toEqual(["loose"]);
    expect(savesFor([...all, loose], "range").map((x) => x.name)).toEqual(["drills"]);
  });
});

describe("the home lesson card", () => {
  const home = (imported: boolean) =>
    renderToStaticMarkup(<Home game="Reefscape study" manual="Game Manual" cad="verified" bots={6} locked={false} lesson={false} progress={0} imported={imported} go={() => {}} learn={() => {}} match={() => {}} />);
  it("offers a field picker only when a real game is open", () => {
    expect(home(true)).toContain("Lesson field");
    expect(home(true)).toContain("Practice field");
    expect(home(false)).not.toContain("Lesson field");
    expect(home(true)).not.toContain("instead of the range");
  });
});

it("offers robot CAD and the mechanism bench from the home page", () => {
  const html = renderToStaticMarkup(<Home game="Range" manual="Practice" cad="" bots={0} locked={false} lesson={false} progress={0} imported={false} go={() => {}} learn={() => {}} match={() => {}} />);
  expect(html).toContain("Bring in your CAD");
  expect(html).toContain("Test a mechanism");
});

describe("the coding-agent prompt", async () => {
  const { agentPrompt } = await import("./agentPrompt");
  it("carries the full kit instructions and asks for an importable export, not an install", () => {
    expect(agentPrompt).toContain("Manual audit. Do this before authoring");
    expect(agentPrompt).toContain("export/<id>@<revision>.zip");
    expect(agentPrompt).toContain("do not install into the app");
    expect(agentPrompt).not.toMatch(/Install a clearly labeled draft/);
  });
  it("works pasted alone on kickoff day, before team updates and the tag layout are out", () => {
    const [intro, kit] = agentPrompt.split("\nInstructions:\n");
    expect(intro).toContain("Look in the current folder first");
    expect(intro).toContain("Both are required");
    expect(intro).toContain("If there are none, carry on");
    expect(intro).toContain("carry on with the provisional layout");
    expect(kit).toContain("provisional-layout --alignment");
    expect(kit).toContain("soft_pieces: true");
    expect(kit).toContain("work/physics.csv");
    expect(kit).toContain("Robot appearance follows the data");
    expect(kit).toContain("smoke --expect");
    expect(intro).toContain("validate-season --package on the extracted folder");
    expect(intro).toContain("omit the installable zip");
    expect(intro).toContain("no level was named");
  });
});
