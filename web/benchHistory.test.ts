import { expect, it } from "vitest";
import { KEPT, push, redo, seal, start, undo } from "./benchHistory";

it("undoes and redoes", () => {
  const h = push(push(start(1), 2), 3);
  expect(undo(h).now).toBe(2);
  expect(redo(undo(h)).now).toBe(3);
  expect(undo(undo(undo(h))).now).toBe(1);
  expect(redo(h)).toBe(h);
});
it("makes one step of a drag, and a new one after it", () => {
  let h = start(0);
  for (const v of [1, 2, 3]) h = push(h, v, "drag");
  expect(undo(h).now).toBe(0);
  h = push(seal(h), 4, "drag");
  expect(undo(h).now).toBe(3);
});
it("drops what was undone once something new is done", () => {
  expect(push(undo(push(start("a"), "b")), "c").future).toEqual([]);
});
it("ignores a change to the same value and forgets the oldest steps", () => {
  let h = start(0);
  expect(push(h, 0)).toBe(h);
  for (let k = 1; k < KEPT + 50; k++) h = push(h, k);
  expect(h.past.length).toBe(KEPT);
});
