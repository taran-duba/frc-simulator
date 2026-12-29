// A small made-up robot: a frame plate, two wheels on forks, a roller and two copies of a bracket.
import { describe, expect, it } from "vitest";
import type { Assembly, CadPart, Setup } from "./cad";
import type { XYZ } from "./geometry";
import { addJoint, axes, carried, changeJoint, cross, findParts, groupOf, jointOf, opposite, override, partRows, removeJoint, rides, roundAxis, sameDrive, toFrame, toggled, toJoint, totals, turnUp, vector } from "./cadSetup";

const part = (id: number, name: string, box: [XYZ, XYZ], more: Partial<CadPart> = {}): CadPart => ({
  id, name, path: ["Robot", name], box, first: id * 12, count: 12, volume: 0.001, mass: 1, mass_from: "Cad", com: [0, 0, 0], inertia: [1, 1, 1, 0, 0, 0], ...more,
});
const a = {
  parts: [
    part(0, "Belly pan", [[-0.3, -0.3, 0.05], [0.3, 0.3, 0.06]], { mass: 6, material: "6061 aluminum" }),
    part(1, "Fork", [[0.2, 0.2, 0.05], [0.25, 0.25, 0.15]]),
    part(2, "Wheel", [[0.18, 0.21, 0], [0.28, 0.24, 0.1]], { mass_from: "Assumed" }),
    part(3, "Roller tube", [[0.35, -0.25, 0.2], [0.4, 0.25, 0.25]], { mass: 2 }),
    part(4, "Bracket <1>", [[0, 0, 0.1], [0.05, 0.02, 0.2]], { mass: 0.5, mass_from: "Assumed" }),
    part(5, "Bracket <2>", [[0.1, 0, 0.1], [0.12, 0.05, 0.2]], { mass: 0.5, mass_from: "Assumed" }),
  ],
} as unknown as Assembly;
const setup: Setup = {
  version: 1, up: "ZPlus", front: "XPlus", bumper: 0.08, parts: [],
  groups: [{ name: "Fork", parts: [1] }, { name: "Wheel", parts: [2] }],
  joints: [
    { name: "Steer", kind: "Revolute", role: "Other", group: 0, origin: [0.22, 0.22, 0.1], axis: [0, 0, 1] },
    { name: "Wheel", kind: "Revolute", role: "DriveWheel", group: 1, parent: 0, origin: [0.23, 0.22, 0.05], axis: [0, 1, 0], motor: "kraken_x60", motors: 1, ratio: 6.12 },
  ],
};
/** What `links::check` in Rust refuses. */
function sound(s: Setup) {
  const all = s.groups.flatMap((g) => g.parts);
  expect(new Set(all).size).toBe(all.length);
  expect(s.groups.every((g) => g.parts.length > 0)).toBe(true);
  expect(new Set(s.joints.map((j) => j.group)).size).toBe(s.joints.length);
  expect(new Set(s.joints.map((j) => j.name)).size).toBe(s.joints.length);
  for (const j of s.joints) {
    expect(s.groups[j.group]).toBeDefined();
    if (j.parent !== undefined) expect(s.groups[j.parent]).toBeDefined();
    expect(j.parent).not.toBe(j.group);
  }
}

describe("directions", () => {
  it("keeps up and front at right angles whichever top is pressed", () => {
    for (const up of axes)
      for (const front of axes.filter((f) => f[0] !== up[0]))
        for (const next of axes) {
          const s = turnUp({ ...setup, up, front }, next);
          expect(s.up).toBe(next);
          expect(s.front[0]).not.toBe(s.up[0]);
        }
  });
  it("tips the robot a quarter turn when its front becomes the top", () => {
    expect(turnUp(setup, "XPlus")).toMatchObject({ up: "XPlus", front: "ZMinus" });
    expect(turnUp(setup, "YPlus")).toMatchObject({ up: "YPlus", front: "XPlus" });
    expect(opposite("YMinus")).toBe("YPlus");
    expect(cross(vector("ZPlus"), vector("XPlus"))).toEqual(vector("YPlus"));
  });
});

describe("the parts table", () => {
  const rows = partRows(a, setup);
  it("puts copies on one row, even when a copy is turned", () => {
    expect(rows.map((r) => r.ids)).toEqual([[0], [1], [2], [3], [4, 5]]);
  });
  it("finds by every word, in the name, folder or material, heaviest first", () => {
    expect(findParts(rows, "", "mass").map((r) => r.part.name)).toEqual(["Belly pan", "Roller tube", "Fork", "Wheel", "Bracket <1>"]);
    expect(findParts(rows, "ALUMINUM belly", "mass").map((r) => r.ids)).toEqual([[0]]);
    expect(findParts(rows, "belly steel", "mass")).toEqual([]);
    expect(findParts(rows, "", "name", true).map((r) => r.part.name)).toEqual(["Bracket <1>", "Wheel"]);
  });
  it("writes an override, takes it back, and leaves nothing empty behind", () => {
    const typed = override(setup, [4, 5], { mass: 0.2 });
    expect(typed.parts).toEqual([{ part: 4, mass: 0.2 }, { part: 5, mass: 0.2 }]);
    expect(findParts(partRows(a, typed), "", "mass", true).map((r) => r.ids)).toEqual([[2]]);
    expect(override(typed, [4, 5], { mass: undefined }).parts).toEqual([]);
    expect(override(override(setup, [4], { ignored: true }), [4], { ignored: false }).parts).toEqual([]);
    // R10: a part the team catalog left out and the user then decides about is the user's.
    const byRow = { ...setup, parts: [{ part: 4, ignored: true, team: "Jig", team_out: true }] };
    expect(override(byRow, [4], { ignored: true }).parts).toEqual([{ part: 4, ignored: true, team: "Jig" }]);
    // Put back: the row is not applied to it again (src/cad/team.rs reads team_in).
    expect(override(byRow, [4], { ignored: false }).parts).toEqual([{ part: 4, team: "Jig", team_in: true }]);
    expect(override(override(byRow, [4], { ignored: false }), [4], { ignored: true }).parts).toEqual([{ part: 4, ignored: true, team: "Jig" }]);
    // Put back, left out and put back again: still the user's decision to keep it in.
    const again = override(override(override(byRow, [4], { ignored: false }), [4], { ignored: true }), [4], { ignored: false });
    expect(again.parts).toEqual([{ part: 4, team: "Jig", team_in: true }]);
  });
  it("adds up the masses without the parts left out, and says how much is a guess", () => {
    expect(totals(a, setup)).toEqual({ mass: 11, guess: 2, guesses: 3 });
    expect(totals(a, override(override(setup, [0], { ignored: true }), [2], { mass: 0.4 }))).toEqual({ mass: 4.4, guess: 1, guesses: 2 });
  });
});

describe("joints", () => {
  it("knows what a joint carries and what it can ride on", () => {
    expect(carried(setup, 0)).toEqual([1, 2]);
    expect(jointOf(setup, 2)).toBe(1);
    expect(jointOf(setup, 0)).toBe(-1);
    expect(rides(setup, 0)).toEqual([]);
    expect(rides(setup, 1)).toEqual([0]);
  });
  it("puts a new joint's axle along a round part", () => {
    expect(roundAxis(a, 3)).toEqual([0, 1, 0]);
    expect(roundAxis(a, 4)).toBeNull();
    const s = addJoint(a, setup, [3, 4], "IntakeRoller", "Intake");
    sound(s);
    expect(s.joints[2]).toMatchObject({ kind: "Revolute", role: "IntakeRoller", axis: [0, 1, 0], group: 2 });
    expect(s.joints[2].origin[0]).toBeCloseTo(0.375);
    expect(s.groups[2].parts).toEqual([3, 4]);
  });
  it("makes an elevator slide up whichever way up the CAD is, with its own name", () => {
    const s = addJoint(a, { ...setup, up: "YPlus" }, [3], "Elevator", "Wheel");
    expect(s.joints[2]).toMatchObject({ name: "Wheel 2", kind: "Slider", axis: [0, 1, 0] });
    sound(s);
  });
  it("moves a part between joints, dropping a joint left with nothing", () => {
    const s = toJoint(setup, 1, [1, 4]);
    sound(s);
    expect(s.joints.map((j) => j.name)).toEqual(["Wheel"]);
    expect(s.groups[s.joints[0].group].parts).toEqual([1, 2, 4]);
    expect(s.joints[0].parent).toBeUndefined();
    expect(toJoint(setup, 1, [2])).toBe(setup);
  });
  it("removes a joint and hands what rode on it to the frame", () => {
    const s = removeJoint(setup, 0);
    sound(s);
    expect(s.joints).toHaveLength(1);
    expect(s.joints[0]).toMatchObject({ name: "Wheel", group: 0 });
    expect(groupOf(s, 1)).toBe(-1);
    sound(toFrame(setup, [2]));
  });
  it("copies a motor to every joint that does the same thing", () => {
    const two = addJoint(a, setup, [3], "DriveWheel", "Other wheel");
    expect(sameDrive(two, 1).joints[2]).toMatchObject({ motor: "kraken_x60", motors: 1, ratio: 6.12 });
    expect(sameDrive(two, 1).joints[0].motor).toBeUndefined();
    expect("motor" in changeJoint(setup, 1, { motor: undefined }).joints[1]).toBe(false);
  });
});

it("adds a row's copies to a selection, and takes them off again", () => {
  expect([...toggled(new Set([1]), [4, 5])]).toEqual([1, 4, 5]);
  expect([...toggled(new Set([1, 4]), [4, 5])]).toEqual([1, 4, 5]);
  expect([...toggled(new Set([1, 4, 5]), [4, 5])]).toEqual([1]);
});
