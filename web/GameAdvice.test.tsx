// Advice about a game. The Rust side finds it (src/advice.rs); these components only show it.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import { AdviceList, GameAdvice, adviceGroups } from "./GameAdvice";
import source from "../src/advice.rs?raw";

const words = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/\s+/g, " ");
const label = (n: number) => ({ code: "A_LABEL", path: `/targets/${n}`, text: `goal_${n} has no label.` });
const avoid = { code: "A_AVOID", path: "/rules/3", text: "Foul rule G404 fires when a robot enters its zone." };

describe("advice on a game", () => {
  it("groups by what it is about, what changes play first, and keeps the engine's words", () => {
    const items = [label(0), label(1), avoid];
    expect(adviceGroups(items).map((g) => [g.code, g.items.length])).toEqual([
      ["A_AVOID", 1],
      ["A_LABEL", 2],
    ]);
    const t = words(<AdviceList items={items} />);
    expect(t).toContain("3 things to check");
    for (const a of items) expect(t).toContain(a.text);
    expect(t).toContain("The game still plays");
  });
  it("has a plain title for every code the engine gives", () => {
    const codes = [...new Set([...source.matchAll(/"([AD]_[A-Z_]+)"/g)].map((m) => m[1]))];
    expect(codes.length).toBeGreaterThan(10);
    for (const code of codes) expect(adviceGroups([{ code, path: "", text: "" }])[0].title, code).not.toContain(code);
    // A code from a newer engine still shows.
    expect(words(<AdviceList items={[{ code: "A_NEW", path: "", text: "Something new." }]} />)).toContain("Something new.");
  });
  it("no advice is said plainly and is not called a check of the game", () => {
    const t = words(<AdviceList items={[]} />);
    expect(t).toContain("No advice");
    expect(t).toContain("does not mean the rules match the manual");
  });
  it("covers checking, failed, invalid and older desktops", () => {
    expect(words(<GameAdvice state="loading" />)).toContain("Checking this game");
    expect(words(<GameAdvice state={{ failed: "No such file" }} />)).toContain("could not be read for advice: No such file");
    expect(words(<GameAdvice state={{ valid: false, error: "E_PHASE no phases", advice: [] }} />)).toContain("E_PHASE no phases");
    expect(words(<GameAdvice state={{ valid: false, error: "E_PHASE no phases", advice: [] }} />)).not.toContain("No advice");
    expect(words(<GameAdvice state={{ valid: true, error: null, advice: [avoid] }} />)).toContain("1 thing to check");
    // A report from before advice existed says nothing rather than "no advice".
    expect(renderToStaticMarkup(<GameAdvice state={{ valid: true, error: null }} />)).toBe("");
  });
  it("is a list, not rule articles", () => {
    expect(renderToStaticMarkup(<AdviceList items={[label(0), avoid]} />)).not.toContain("<article");
  });
});
