import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { lanes, Research } from "./Research";
import type { Idea, Season } from "./types";

const idea = (o: Partial<Idea>): Idea => ({ action: "Intake", title: "T", what: "w", sources: [], kept: true, why: "y", ...o });
const page = (research: unknown, bench_examples: unknown[] = []) =>
  renderToStaticMarkup(<Research season={{ id: "g", research, bench_examples } as unknown as Season} tryIt={() => {}} />);

describe("research board", () => {
  it("groups ideas by action in the order the actions first appear", () => {
    const got = lanes([idea({ action: "B", title: "1" }), idea({ action: "A", title: "2" }), idea({ action: "B", title: "3" })]);
    expect(got.map(([a, i]) => [a, i.map((x) => x.title)])).toEqual([["B", ["1", "3"]], ["A", ["2"]]]);
  });
  it("shows kept ideas, folds dropped ones, and offers the bench only for a mechanism the season ships", () => {
    const r = {
      summary: "s", rewards: [], strategies: [],
      ideas: [idea({ title: "Roller", bench: "Roller bench" }), idea({ title: "Vacuum", kept: false, why: "too heavy" }), idea({ title: "Arm", bench: "gone" })],
    };
    const html = page(r, [{ name: "Roller bench" }]);
    expect(html).toContain("Roller");
    expect(html).toContain("1 dropped");
    expect(html).toContain("too heavy");
    expect(html.match(/Try it on the bench/g)).toHaveLength(1);
  });
  it("says so when the game has no research, and shows source text only as text", () => {
    expect(page(undefined)).toContain("No research for this game");
    const r = { summary: "s", rewards: [], strategies: [], ideas: [idea({ title: "<img src=x onerror=alert(1)>" })] };
    expect(page(r)).not.toContain("<img");
  });
});
