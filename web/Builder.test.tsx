import { expect, test } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Builder } from "./Builder";
import type { Robot, Season } from "./types";

// A synthetic climb-only season for a render check. It is not an official field.
const robot: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 54, speed: 4, accel: 7, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 1.05, fire_ticks: 25,
  },
  bot: { role: "Scorer", speed_scale: 0.92, reaction_ticks: 10, steering_noise: 0 },
  auto_aim: true,
  route: [{ x: 2, y: 2, heading: 0, speed: 2, wait: 0, action: "Fire" }],
  start: [1, 1, 0],
  preload: 8,
};
const season = {
  id: "synthetic",
  field: [16.5, 8],
  robots: [robot],
  targets: [{ id: "hub", side: 0, center: [8, 4, 1.83], radius: 0.6, points: 1 }],
  stations: [{ id: "rung", kind: "Climb", side: 0, center: [3, 2, 0.69], lift: 0.1, points: 10, phases: ["endgame"] }],
} as unknown as Season;

test("the builder renders an applied robot with nothing to review", () => {
  const page = renderToStaticMarkup(
    <Builder season={season} slot={0} select={() => {}} locked={false} units="imperial" setUnits={() => {}} apply={() => {}} dirty={() => {}} />,
  )
    .replace(/<[^>]+>/g, " ")
    .replace(/\s+/g, " ");
  // Climb-only season: no Arm tab.
  expect(page).toContain("Drive");
  expect(page).not.toContain(" Arm ");
  // The drive tab states the bot's speed scale and nothing is pending.
  expect(page).toContain("its bot drives at 92% of this, 12.1 ft/s");
  expect(page).toContain("half turn from rest in 0.84 s");
  expect(page).not.toContain("Waypoint 1");
  expect(page).not.toContain("CHANGE");
});

test("the builder points at robot CAD until the robot has some", () => {
  const cad = { change() {}, box() {}, name: "Sample robot" };
  const draw = (r: Robot) =>
    renderToStaticMarkup(
      <Builder season={{ ...season, robots: [r] }} slot={0} select={() => {}} locked={false} units="imperial" setUnits={() => {}} apply={() => {}} dirty={() => {}} cad={cad as never} />,
    );
  expect(draw(robot)).toContain("Use your own CAD");
  const from = draw({ ...robot, cad: { id: "sample" } } as unknown as Robot);
  expect(from).not.toContain("Use your own CAD");
  expect(from).toContain("Drawn from CAD");
});

test("the frame size on the builder's rail follows the unit setting", () => {
  const draw = (units: "imperial" | "metric") =>
    renderToStaticMarkup(<Builder season={season} slot={0} select={() => {}} locked={false} units={units} setUnits={() => {}} apply={() => {}} dirty={() => {}} />);
  expect(draw("metric")).toMatch(/\d+×\d+ cm/);
  expect(draw("metric")).not.toMatch(/\d+×\d+ in/);
  expect(draw("imperial")).toMatch(/\d+×\d+ in/);
});
