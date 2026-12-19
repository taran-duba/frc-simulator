import { describe, expect, it } from "vitest";
import { fittable, guess, fit, partById, parts } from "./library";
import { knownSettings } from "./mechanism";
import { searcher } from "./search";
import { toSpec } from "./robots";

const researched = parts.filter((p) => p.sources?.length);
const ids = new Set(parts.map((p) => p.id));

describe("the mechanism catalog", () => {
  it("links only to ids that exist, and never to itself", () => {
    for (const p of parts) {
      if (p.parentId) expect(ids.has(p.parentId), p.id + " parent " + p.parentId).toBe(true);
      expect(p.parentId).not.toBe(p.id);
      for (const r of p.relatedIds ?? []) expect(ids.has(r), p.id + " related " + r).toBe(true);
    }
  });
  it("has no loop in the family tree", () => {
    for (const p of parts) {
      const seen = new Set<string>();
      for (let q: typeof p | undefined = p; q?.parentId; q = partById(q.parentId)) {
        expect(seen.has(q.id), "loop at " + p.id).toBe(false);
        seen.add(q.id);
      }
    }
  });
  it("cites only sources each entry lists, with real web addresses", () => {
    for (const p of researched) {
      const own = new Set(p.sources!.map((s) => s.id));
      expect(own.size, p.id + " duplicate source id").toBe(p.sources!.length);
      for (const s of p.sources!) expect(s.url, p.id).toMatch(/^https?:\/\/[\x21-\x7e]+$/);
      const cited = [
        ...(p.specs ?? []).map((x) => x.source),
        ...(p.examples ?? []).map((x) => x.source),
        ...(p.cots ?? []).map((x) => x.source),
        ...(p.ruleRefs ?? []).map((x) => x.source),
        p.weightKg?.source,
      ].filter((x): x is number => x !== undefined);
      for (const n of cited) expect(own.has(n), `${p.id} cites [${n}]`).toBe(true);
    }
  });
  it("gives every researched entry a level, search words and a season tag list", () => {
    for (const p of researched) {
      expect(p.level, p.id).toBeDefined();
      expect((p.keywords ?? []).length, p.id + " keywords").toBeGreaterThanOrEqual(5);
      expect(
        p.keywords!.every((k) => k === k.toLowerCase()),
        p.id,
      ).toBe(true);
      expect(new Set(p.keywords).size, p.id + " duplicate keyword").toBe(p.keywords!.length);
      expect(p.tags?.seasons, p.id).toBeDefined();
    }
  });
  it("backs every restricted or illegal status with a rule", () => {
    for (const p of parts.filter((x) => x.status === "restricted" || x.status === "illegal")) expect(p.ruleRefs?.length, p.id).toBeGreaterThan(0);
  });
  it("never fills a sim value it does not know", () => {
    expect(
      knownSettings({
        drive: {
          type: { value: "Swerve", provenance: "derived" },
          speed: { value: null, provenance: "unknown" },
          accel: { value: 9, provenance: "unknown" },
          yawRate: { value: null, provenance: "unknown" },
          grip: { value: null, provenance: "unknown" },
        },
      }),
    ).toEqual({ drive: "Swerve" });
  });
  it("fits an inheriting entry as its family with the sourced numbers on top", () => {
    const mk5n = partById("swerve-sds-mk5n")!,
      mk5 = partById("swerve-sds-mk5")!;
    expect(mk5n.set).toEqual({ ...mk5.set, speed: 4.4 });
    expect(guess(fit(toSpec(fixture), mk5n), "drive")?.id).toBe("swerve-sds-mk5n");
  });
  it("keeps reference entries out of the builder", () => {
    const diffy = partById("swerve-differential")!;
    expect(fittable(diffy)).toBe(false);
    expect(diffy.set).toEqual({});
  });
});

const fixture = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve",
    size: [0.75, 0.72, 0.45],
    mass: 52,
    speed: 3.5,
    accel: 6,
    yaw_rate: 5,
    grip: 1,
    capacity: 4,
    pickup_ticks: 15,
    intake: 0.28,
    outlet: [0.25, 0, 0.37],
    launch: 6.4,
    elevation: 0.85,
    fire_ticks: 25,
  },
  route: [],
  start: [1, 1, 0],
  preload: 3,
} as unknown as Parameters<typeof toSpec>[0];

describe("mechanism search", () => {
  const find = searcher(parts);
  const top = (q: string, n = 3) => find(q, { limit: n }).map((h) => h.part.id);
  // From the research report's example queries, limited to ids that exist in the catalog.
  it.each([
    ["WCD", "west-coast-drive-6wd"],
    ["MK4i", "swerve-sds-mk4-family"],
    ["mk5", "swerve-sds-mk5"],
    ["maxswerve", "swerve-rev-maxswerve"],
    ["max swerve", "swerve-rev-maxswerve"],
    ["diffy swerve", "swerve-differential"],
    ["shoot on the move", "turreted-shooter"],
    ["2022 cargo", "two-piece-serializer-2022"],
    ["climber that grabs a bar", "traversal-rung-climber"],
    ["rope climb", "rope-climber-ratchet-winch"],
    ["cascade elevator", "elevator-cascade"],
    ["belt elevator", "elevator-continuous"],
    ["coral", "coral-algae-end-effector-2025"],
    ["cage", "cage-claw-climber"],
    ["under bumper", "under-the-bumper"],
    ["forks", "buddy-climb-forks"],
    ["mechanum", "mecanum-drive"],
    ["kitbot", "kop-tank-am14u"],
    ["turet", "turreted-shooter"],
    ["sweve", "swerve-drive"],
  ])("%s finds %s first", (q, id) => expect(top(q)[0]).toBe(id));
  it("lists the rest of a family near the top", () => {
    expect(top("mk5")).toContain("swerve-sds-mk5n");
    expect(top("tank", 5)).toEqual(expect.arrayContaining(["kop-tank-am14u", "tank-8wd", "tank-treads"]));
    expect(top("fuel hopper", 4)).toEqual(expect.arrayContaining(["large-hopper-roller-floor", "expanding-net-hopper-2026"]));
  });
  it("stays inside one system when asked", () => {
    expect(find("2019", { system: "endgame" }).every((h) => h.part.system === "endgame")).toBe(true);
    expect(find("2019", { system: "endgame" }).map((h) => h.part.id)).toContain("suction-climber-2019");
  });
  it("says why a nickname matched and returns nothing for filler words", () => {
    expect(find("WCD")[0].reason).toBe("alias: WCD");
    expect(find("the a for")).toEqual([]);
    expect(find("zzzz")).toEqual([]);
  });
});
