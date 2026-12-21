import { expect, test } from "vitest";
import probe from "../tests/fixtures/stress/rapid-react-probe.json";
import { fidelityParameter, playedRobots } from "./parameters";
import type { Season } from "./types";

test("a bot reads and changes the driver profile it plays with, the season's bot_driver included", () => {
  const s = probe as unknown as Season,
    base = s.bot_driver!,
    slot = s.robots.findIndex((r) => r.bot),
    robots = playedRobots(s),
    aim = fidelityParameter("aim_error")!;
  expect(robots[slot].driver).toEqual(base);
  // Before, the bot read as "not set" (0) and one edit replaced the whole profile.
  expect(aim.effective(robots[slot]).value).toBeCloseTo(base.aim_error!);
  const edited = aim.write(robots[slot], 0.12);
  expect(edited.driver).toEqual({ ...base, aim_error: 0.12 });
  // The season is not changed, and a robot's own fields win.
  expect(s.robots[slot].driver).toBeUndefined();
  const own = playedRobots({ ...s, robots: s.robots.map((r, i) => (i === slot ? { ...r, driver: { aim_error: 0.01 } } : r)) });
  expect(own[slot].driver).toEqual({ ...base, aim_error: 0.01 });
});
