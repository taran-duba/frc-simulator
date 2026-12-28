import { expect, test, vi } from "vitest";
import { openInstalled } from "./imported";

function run(answer: boolean) {
  const order: string[] = [];
  const steps = {
    refresh: vi.fn(async () => void order.push("refresh")),
    agrees: vi.fn(async (_what: string) => (order.push("ask"), answer)),
    open: vi.fn(async (_name: string) => void order.push("open")),
    notify: vi.fn((_text: string) => void order.push("notify")),
  };
  return { order, steps, done: openInstalled("rebuilt-fuel-study@draft18", steps) };
}

test("keeping unapplied edits still lists the installed game and says so", async () => {
  const { order, steps, done } = run(false);
  await done;
  expect(order).toEqual(["refresh", "ask", "notify"]);
  expect(steps.notify).toHaveBeenCalledWith("Rebuilt fuel study is installed. Open it from Library when you're ready.");
});

test("the installed game opens once the person agrees", async () => {
  const { order, steps, done } = run(true);
  await done;
  expect(order).toEqual(["refresh", "ask", "open"]);
  expect(steps.agrees).toHaveBeenCalledWith("Rebuilt fuel study is installed. Opening it now");
  expect(steps.open).toHaveBeenCalledWith("rebuilt-fuel-study@draft18");
});
