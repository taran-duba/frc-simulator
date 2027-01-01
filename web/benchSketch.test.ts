import { expect, it } from "vitest";
import { arm, engine, intake, roof } from "./benchFixture";
import * as K from "./benchSketch";
import { FEED, GOAL, type Ref } from "./benchSketch";

const [front, top] = intake.rollers.map((r): Ref => ({ kind: "roller", id: r.id }));
const piece = (id: string) => engine.presets.pieces.find((p) => p.id === id)!.piece;

it("lists every part and finds it again", () => {
  expect(K.parts(intake).length).toBe(intake.rollers.length + intake.walls.length + 2);
  expect(K.parts(arm).every((r) => K.exists(arm, r))).toBe(true);
  expect(K.exists(intake, { kind: "roller", id: "nope" })).toBe(false);
});
it("draws a tube the way the engine lays it", () => {
  const size = (p: [number, number][]) => [0, 1].map((k) => Math.max(...p.map((q) => q[k])) - Math.min(...p.map((q) => q[k])));
  const note = piece("2024-note"),
    coral = piece("2025-coral");
  // A note is flat; a coral lies across when it fits and along the path when it does not.
  expect(size(K.outline(note, 0.6))).toEqual([2 * note.radius, note.tube!.length]);
  const across = size(K.outline(coral, 0.6));
  expect(across[0]).toBeCloseTo(2 * coral.radius);
  expect(across[1]).toBeCloseTo(2 * coral.radius);
  expect(size(K.outline(coral, 0.1))[0]).toBeCloseTo(coral.tube!.length);
  expect(K.boreShown(coral, 0.6)).toBe(coral.tube!.bore);
  expect(K.boreShown(note, 0.6)).toBeNull();
  expect(K.pieceSize(note)).toBe(note.tube!.length);
});
it("picks handles first, then parts, then nothing", () => {
  const r = intake.rollers[0],
    h = K.handles(intake, front)[0];
  expect(K.pick(intake, r.center, 0.01, null)).toEqual({ ref: front });
  expect(K.pick(intake, h.at, 0.01, front)).toEqual({ ref: front, handle: "radius" });
  expect(K.pick(intake, intake.feed.at, 0.01, null)).toEqual({ ref: FEED });
  expect(K.pick(intake, intake.goal.from, 0.005, null)?.ref.kind).toMatch(/goal|wall/);
  expect(K.pick(intake, [9, 9], 0.01, null)).toBeNull();
});
it("moves a pivot alone, or with what rides on it", () => {
  const p: Ref = { kind: "pivot", id: arm.pivots[0].id },
    before = arm.rollers[0].center;
  expect(K.moved(arm, p, [0.1, 0]).rollers[0].center).toEqual(before);
  const whole = K.moved(arm, p, [0.1, 0], true);
  expect(whole.rollers[0].center[0]).toBeCloseTo(before[0] + 0.1);
  expect(whole.pivots[0].at[0]).toBeCloseTo(arm.pivots[0].at[0] + 0.1);
});
it("bends a plate where its middle dot is pulled", () => {
  const w: Ref = { kind: "wall", id: intake.walls[0].id },
    next = K.pulled(intake, w, "mid:0", [0, 1]).walls[0].points;
  expect(next.length).toBe(intake.walls[0].points.length + 1);
  expect(next[1]).toEqual([0, 1]);
});
it("keeps the tread inside a roller that shrinks, and as stiff as its depth says", () => {
  const r = K.resized(arm, arm.rollers[0].id, 0.01).rollers[0],
    old = arm.rollers[0];
  expect(r.tread.depth).toBeLessThanOrEqual(0.95 * r.radius);
  expect(r.tread.stiffness * r.tread.depth).toBeCloseTo(old.tread.stiffness * old.tread.depth, 0);
  expect(r.inertia).toBeCloseTo(old.inertia * (0.01 / old.radius) ** 2);
  expect(K.resized(arm, old.id, 99).rollers[0].radius).toBe(K.RADIUS[1]);
});
it("adds parts with names of their own", () => {
  const [a, r] = K.addRoller(intake, [0, 0.3], engine.presets),
    [b, q] = K.addRoller(a, [0, 0.4], engine.presets);
  expect([r.id, q.id]).toEqual(["roller 1", "roller 2"]);
  expect(b.rollers.length).toBe(intake.rollers.length + 2);
  expect(K.addBelt(b, [0, 0], [1, 0], engine.presets)[0].belts[0].drive).toBeDefined();
  expect(K.duplicated(b, r, 0.01)![1].id).toBe("roller 3");
  expect(K.duplicated(b, GOAL, 0.01)).toBeNull();
});
it("lets go of what named a removed part", () => {
  expect(K.removed(intake, front).rollers.find((x) => x.id === top.id)?.follows).toBeUndefined();
  const free = K.removed(arm, { kind: "pivot", id: arm.pivots[0].id });
  expect(free.rollers.every((r) => !r.on)).toBe(true);
  expect(K.removed(intake, FEED)).toBe(intake);
});
it("renames a part everywhere, and refuses a taken or empty name", () => {
  const next = K.renamed(intake, front, " lower ")!;
  expect(next.rollers[0].id).toBe("lower");
  expect(next.rollers.filter((r) => r.follows).map((r) => r.follows![0])).toEqual(intake.rollers.filter((r) => r.follows).map(() => "lower"));
  expect(K.renamed(intake, front, top.id)).toBeNull();
  expect(K.renamed(intake, front, "  ")).toBeNull();
  const pivot = K.renamed(arm, { kind: "pivot", id: arm.pivots[0].id }, "hinge")!;
  expect(pivot.rollers[0].on).toBe("hinge");
});
it("drops a setting that is set to nothing", () => {
  const next = K.patched(intake, front, { drive: undefined }).rollers[0];
  expect("drive" in next).toBe(false);
});
it("turns riders about their pivot", () => {
  const p = arm.pivots[0],
    r = K.posed(arm, [Math.PI / 2]).rollers[0].center,
    [x, z] = K.sub(arm.rollers[0].center, p.at);
  expect(r[0]).toBeCloseTo(p.at[0] - z);
  expect(r[1]).toBeCloseTo(p.at[1] + x);
  expect(K.posed(roof, [])).toBe(roof);
});

it("places every kind of part without a pointer, centred on the point", () => {
  const at: [number, number] = [0.4, 0.3];
  for (const tool of ["roller", "belt", "wall", "pivot", "feed", "goal"] as const) {
    const [b, ref] = K.placed(tool, intake, at, engine.presets);
    const p = tool === "goal" ? [b.goal.from, b.goal.to] : K.anchors(b, ref);
    expect(ref.kind).toBe(tool);
    const mean = (k: 0 | 1) => p.reduce((n, q) => n + q[k], 0) / p.length;
    expect(mean(0)).toBeCloseTo(0.4, 5);
    expect(mean(1)).toBeCloseTo(0.3, 5);
  }
});
