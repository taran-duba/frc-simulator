import { expect, test } from "vitest";
import { fields, labels, position, revise, type Edit } from "./fieldEdit";
import type { Season } from "./types";
import range from "../seasons/range.json";
const s = range as unknown as Season;
test("collider and scoring edits preserve source and unrelated rules", () => {
  const block: Edit = {
    selection: { kind: "blocks", index: 0 },
    values: ["2", "2", "0.3", "1", "2", "3", "-0.4"],
  };
  expect(labels(s, [], "blocks")).toEqual(["rail"]);
  expect(fields(s, [], block.selection)?.[1]).toEqual([
    5, 1, 0.3, 0.2, 2, 0.6, 0,
  ]);
  const changed = revise(s, block);
  expect(changed.blocks[0]).toMatchObject({
    center: [2, 2, 0.3],
    size: [1, 2, 3],
    pitch: -0.4,
  });
  const updated = revise(changed, {
    selection: { kind: "targets", index: 0 },
    values: ["8", "3", "1", ".4", "7"],
  });
  expect(updated.targets[0]).toMatchObject({
    id: "basket",
    side: 0,
    points: 7,
    radius: 0.4,
    center: [8, 3, 1],
  });
  expect(s.blocks[0].center).toEqual([5, 1, 0.3]);
  expect(s.targets[0].points).toBe(3);
  expect(updated.phases).toEqual(s.phases);
});
test("start heading is independent of marker height, spawns retain z", () => {
  const edit: Edit = {
    selection: { kind: "robots", index: 0 },
    values: ["2", "3", "1.2"],
  };
  expect(position(edit)).toEqual([2, 3, 0]);
  expect(revise(s, edit).robots[0].start).toEqual([2, 3, 1.2]);
  edit.selection.kind = "spawns";
  expect(revise(s, edit).piece.spawns[0]).toEqual([2, 3, 1.2]);
  edit.values[0] = "";
  expect(() => revise(s, edit)).toThrow();
  edit.values[0] = "2";
  edit.selection.kind = "tags";
  expect(() => revise(s, edit)).toThrow();
});

import sorting from "../seasons/sorting.json";
test("multiple spawn groups preserve type and stable instance order", () => {
  const s = sorting as unknown as Season;
  expect(labels(s, [], "spawns")).toEqual(["ball 1", "pearl 1"]);
  const changed = revise(s, {
    selection: { kind: "spawns", index: 1 },
    values: ["3", "2", ".14"],
  });
  expect(changed.extra_pieces![0].spawns).toEqual([[3, 2, 0.14]]);
  expect(changed.piece).toEqual(s.piece);
});
test("yaw edits retain field dimensions and pitch", () => {
  const season = structuredClone(s);
  season.blocks[0].yaw = 1;
  const selection = { kind: "blocks" as const, index: 0 };
  const values = fields(season, [], selection)![1].map(String);
  expect(values.pop()).toBe("1");
  const updated = revise(season, { selection, values: [...values, "-1.57"] });
  expect(updated.blocks[0]).toEqual({ ...s.blocks[0], yaw: -1.57 });
});

import { duplicate } from "./fieldEdit";
test("copy edits append without moving the original or changing spawn type", () => {
  const copy = duplicate(s, {
    selection: { kind: "targets", index: 0 },
    values: ["8", "3", "1", ".4", "7"],
  }, "second");
  expect(copy.targets[0]).toEqual(s.targets[0]);
  expect(copy.targets[1]).toMatchObject({ id: "second", center: [8,3,1], points: 7 });
  const sorted = sorting as unknown as Season;
  const more = duplicate(sorted, {
    selection: { kind: "spawns", index: 1 },
    values: ["3", "2", ".14"],
  }, "");
  expect(more.extra_pieces![0].spawns).toEqual([...sorted.extra_pieces![0].spawns,[3,2,.14]]);
  expect(more.piece).toEqual(sorted.piece);
});
