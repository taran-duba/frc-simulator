import { Box3, Vector3 } from "three";
import { expect, test } from "vitest";
import arenaRaw from "../seasons/arena.json?raw";
import { blockRobot } from "./blockRobot";
import type { Robot } from "./types";

const robot: Robot = JSON.parse(arenaRaw).robots[0];
const color = "#2266cc";
const turret = { shooter: "turreted-shooter" };
const drum = { shooter: "wide-drum-multilane" };

test.each([turret, drum])("$shooter fits in one vertex-colored mesh inside the profile", (parts) => {
  const mesh = blockRobot(robot, color, parts);
  expect(mesh.isMesh).toBe(true);
  expect(mesh.children).toHaveLength(0);
  expect(mesh.material).toMatchObject({ vertexColors: true });
  const { position, color: colors } = mesh.geometry.attributes;
  expect(position.count).toBeGreaterThan(0);
  expect(colors.count).toBe(position.count);
  const profile = new Box3().setFromCenterAndSize(new Vector3(), new Vector3(...robot.profile.size));
  expect(profile.expandByScalar(1e-6).containsBox(new Box3().setFromObject(mesh))).toBe(true);
});

test("switching shooter changes the geometry on the same chassis", () => {
  const a = blockRobot(robot, color, turret);
  const b = blockRobot(robot, color, drum);
  expect(a.geometry.attributes.position.array).not.toEqual(b.geometry.attributes.position.array);
});

test("disabling the intake removes its geometry", () => {
  const off = { ...robot, equipment: { ...robot.equipment!, intake: false } };
  const parts = { intake: "full-width-otb-roller" };
  const count = (r: Robot) => blockRobot(r, color, parts).geometry.attributes.position.count;
  expect(count(off)).toBeLessThan(count(robot));
});
