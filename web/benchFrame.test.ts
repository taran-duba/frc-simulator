import { expect, it } from "vitest";
import { edgesOf, keep, load, outline, tick, treadRim } from "./benchFrame";
import { engine, roof } from "./benchFixture";
import type { P } from "./bench";

const kept = engine.frames.map(keep),
  edges = edgesOf(engine.shape),
  r = roof.piece.radius;
const spread = (p: P[], k: 0 | 1) => Math.max(...p.map((q) => q[k])) - Math.min(...p.map((q) => q[k]));
it("lists each side of the skin once", () => {
  // A closed skin has three sides for every two triangles.
  expect(edges.length / 2).toBe((engine.shape.triangles.length * 3) / 2);
});
it("outlines a round piece as round and a squashed one as flat", () => {
  const free = outline(kept[0].pieces[0], edges)!,
    held = outline(kept[2].pieces[0], edges)!;
  expect(spread(free.rim, 0)).toBeCloseTo(2 * r, 2);
  expect(spread(free.rim, 1)).toBeCloseTo(2 * r, 2);
  expect(free.hole).toBeNull();
  expect(spread(held.rim, 1)).toBeLessThan(2 * r * (1 - 0.7 * kept[2].squash[0]));
  expect(spread(held.rim, 0)).toBeGreaterThan(spread(held.rim, 1));
  expect(outline([], edges)).toBeNull();
});
it("leaves the bore of a ring open", () => {
  const n = 24,
    nodes = [0.05, 0.04].flatMap((q) => Array.from({ length: n }, (_, k) => [q * Math.cos((k * 2 * Math.PI) / n), 0, q * Math.sin((k * 2 * Math.PI) / n)]).flat());
  const around = Uint32Array.from([0, n].flatMap((o) => Array.from({ length: n }, (_, k) => [o + k, o + ((k + 1) % n)]).flat()));
  const o = outline(nodes, around)!;
  expect(o.hole).not.toBeNull();
  expect(spread(o.hole!, 0)).toBeCloseTo(0.08, 2);
  expect(spread(o.rim, 0)).toBeCloseTo(0.1, 2);
});
it("keeps the corners of a flat piece", () => {
  const box = [[-0.18, -0.025], [0.18, -0.025], [0.18, 0.025], [-0.18, 0.025]];
  const o = outline(box.flatMap(([x, z]) => [x, 0, z]), Uint32Array.from([0, 1, 1, 2, 2, 3, 3, 0]))!;
  for (const [x, z] of box) expect(o.rim.some((p) => Math.hypot(p[0] - x, p[1] - z) < 1e-9)).toBe(true);
});
it("puts the tread's points around the roller", () => {
  const rim = treadRim([1, 2, 1, 2], [10, 0]);
  expect(rim[0][0]).toBeCloseTo(10 + Math.SQRT1_2);
  expect(rim[1][1]).toBeCloseTo(2 * Math.SQRT1_2);
});
it("sees the belt that the piece stopped", () => {
  expect(load(kept[0], kept[0], "belts", 0).stopped).toBe(false);
  const now = load(kept[0], kept[2], "belts", 0);
  expect(now.stopped).toBe(true);
  expect(now.amps).toBeGreaterThan(5);
});
it("plays at the chosen speed, waits for frames, and stops at the end", () => {
  const c = { at: 0, playing: true, rate: 0.25 };
  expect(tick(c, 0.04, 100, false).at).toBeCloseTo(1);
  expect(tick({ ...c, at: 9 }, 1, 10, false)).toMatchObject({ at: 9, playing: true });
  expect(tick({ ...c, at: 9 }, 1, 10, true)).toMatchObject({ at: 9, playing: false });
  const paused = { ...c, playing: false };
  expect(tick(paused, 1, 10, true)).toBe(paused);
});
