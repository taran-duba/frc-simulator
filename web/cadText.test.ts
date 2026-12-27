import { describe, expect, it } from "vitest";
import arenaRaw from "../seasons/arena.json?raw";
import type { Finding } from "./bench";
import type { Setup, SetupJoint } from "./cad";
import { axisWords, findingRows, fronts, jointLine, presentValue, roles, sideOf, tops, trouble } from "./cadText";
import type { Season } from "./types";

const robot = (JSON.parse(arenaRaw) as Season).robots[0];

describe("directions in words", () => {
  it("names the sides of the robot as it is set up now", () => {
    expect(sideOf("YPlus", "ZPlus", "XPlus")).toBe("left side");
    expect(sideOf("ZMinus", "ZPlus", "XPlus")).toBe("bottom");
    // An Onshape robot drawn facing -Y.
    expect(sideOf("XPlus", "ZPlus", "YMinus")).toBe("left side");
    expect(sideOf("ZPlus", "YPlus", "XPlus")).toBe("right side");
  });
  it("lists the choices in the same order every time", () => {
    expect(fronts("ZPlus", "YMinus").map((a) => sideOf(a, "ZPlus", "YMinus"))).toEqual(["front", "left side", "back", "right side"]);
    expect(tops("YPlus", "ZMinus").map((a) => sideOf(a, "YPlus", "ZMinus"))).toEqual(["top", "front", "back", "left side", "right side", "bottom"]);
  });
  it("describes a joint by how it moves and what drives it", () => {
    const setup = { up: "ZPlus", front: "XPlus" } as Setup;
    const j = { name: "Wheel", kind: "Revolute", role: "DriveWheel", axis: [0, -1, 0] } as unknown as SetupJoint;
    const motor = (id: string) => (id === "neo" ? "NEO" : id);
    expect(axisWords([0.7, 0.7, 0], "ZPlus", "XPlus")).toBeNull();
    expect(jointLine(j, setup, motor)).toBe("Turns on a side to side axle, no motor set yet");
    expect(jointLine({ ...j, motor: "neo", motors: 2, ratio: 6.75 }, setup, motor)).toBe("Turns on a side to side axle, 2 × NEO at 6.8:1");
    expect(jointLine({ ...j, role: "Elevator", kind: "Slider", axis: [0, 0, 1] }, setup, motor)).toBe("Slides up and down");
  });
});

describe("findings", () => {
  const f = (field: string, value: unknown, basis: Finding["basis"] = "Cad"): Finding => ({ field, value, unit: "", basis, from: "Read from the CAD." }) as Finding;
  it("shows values in the user's units beside what the robot has now", () => {
    const [size, mass, drive] = findingRows([f("/profile/size", [0.8, 0.8, 1]), f("/profile/mass", 60), f("/profile/drive", robot.profile.drive)], robot, "metric");
    expect(size).toMatchObject({ label: "Size with bumpers", value: "80 × 80 × 100 cm", fixed: true });
    expect(mass).toMatchObject({ value: "60 kg", was: "58 kg", fixed: false });
    // Nothing to compare when the robot already has the value.
    expect(drive.was).toBeNull();
  });
  it("measures points up from the floor, not from the middle of the box", () => {
    const [, out] = findingRows([f("/profile/size", [0.8, 0.8, 1]), f("/profile/outlet", [0.1, 0, -0.03])], robot, "metric");
    expect(out.value).toBe("47 cm up, 10 cm forward");
  });
  it("reads a robot without the block as not set", () => {
    expect(presentValue({ ...robot, arm: null }, "/arm/reach")).toBeUndefined();
    expect(findingRows([f("/arm/reach", 0.3)], { ...robot, arm: null }, "metric")[0].was).toBe("Not set");
  });
});

describe("errors", () => {
  it("splits the code from the sentence and says what to do next", () => {
    expect(trouble("E_ONSHAPE_KEYS: the keys were refused")).toEqual({ code: "E_ONSHAPE_KEYS", text: "The keys were refused.", next: "Check both keys, or make a new one in Onshape." });
    expect(trouble(new Error("E_CAD the ratio must be above zero"))).toMatchObject({ code: "E_CAD", text: "The ratio must be above zero." });
    expect(trouble("E_STOP: cancelled").cancelled).toBe(true);
    expect(trouble("")).toMatchObject({ code: "", text: "Something went wrong." });
  });
});

it("says everything without em dashes", () => {
  expect(roles.map((r) => r.label + r.many + r.does).join("")).not.toMatch(/[\u2013\u2014]/);
});
