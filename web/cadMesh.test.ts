// Shapes are two unit boxes made here, so every hit and colour can be worked out by hand.
import { describe, expect, it } from "vitest";
import * as T from "three";
import type { CadPart, RobotCadJoint } from "./cad";
import type { XYZ } from "./geometry";
import { affordable, jointMotion, partColors, pickIndices, pickPart, placed, standing, turned } from "./cadMesh";
import { animate, farEnd, heldJoints, isBumper, outEnd, rolling, solidsGeometry, steers, steerTo, type Doing } from "./cadRobot";
import { pieceMatrix } from "./pieceShape";

const boxAt = (x: number) => new T.BoxGeometry(1, 1, 1).translate(x, 0, 0);
const both = [boxAt(0), boxAt(3)];
const mesh = {
  positions: new Float32Array(both.flatMap((g) => [...g.attributes.position.array])),
  indices: new Uint32Array(both.flatMap((g, k) => [...g.index!.array].map((i) => i + k * g.attributes.position.count))),
};
const parts = [0, 3].map((x, id) => ({ id, name: "Box", path: [], box: [[x - 0.5, -0.5, -0.5], [x + 0.5, 0.5, 0.5]], first: id * 12, count: 12, color: id ? "#ff0000" : undefined })) as unknown as CadPart[];

describe("the model", () => {
  it("picks the nearest part along a ray, through hidden ones", () => {
    expect(pickPart(mesh, parts, [-5, 0.1, 0.2], [1, 0, 0], () => false)).toBe(0);
    expect(pickPart(mesh, parts, [-5, 0.1, 0.2], [1, 0, 0], (i) => i === 0)).toBe(1);
    expect(pickPart(mesh, parts, [8, 0.1, 0.2], [-1, 0, 0], () => false)).toBe(1);
    expect(pickPart(mesh, parts, [-5, 2, 0], [1, 0, 0], () => false)).toBeNull();
  });
  it("draws chosen parts from the one index list", () => {
    expect([...pickIndices(mesh.indices, parts, [1])]).toEqual([...mesh.indices.subarray(36)]);
    expect(pickIndices(mesh.indices, parts, [0, 1])).toHaveLength(72);
    expect(pickIndices(mesh.indices, parts, [9])).toHaveLength(0);
  });
  it("colours parts by vertex", () => {
    const c = partColors(48, mesh.indices, parts);
    expect([...c.slice(24 * 4, 24 * 4 + 4)]).toEqual([255, 0, 0, 255]);
    expect(c[1]).toBeGreaterThan(0);
  });
  it("leaves the small parts out when they do not all fit", () => {
    const sized = [1, 0.1, 2].map((s, id) => ({ id, box: [[0, 0, 0], [s, s, s]], count: 10 })) as unknown as CadPart[];
    expect(affordable(sized, 30, () => false)).toEqual([0, 1, 2]);
    expect(affordable(sized, 20, () => false)).toEqual([0, 2]);
    expect(affordable(sized, 20, (i) => i === 2)).toEqual([0, 1]);
  });
});

describe("which way round", () => {
  it("turns the chosen front to X and top to Z, and stands the robot on the floor", () => {
    const setup = { up: "YPlus", front: "ZMinus" } as const;
    const q = turned(setup);
    expect(new T.Vector3(0, 1, 0).applyQuaternion(q).distanceTo(new T.Vector3(0, 0, 1))).toBeLessThan(1e-9);
    expect(new T.Vector3(0, 0, -1).applyQuaternion(q).distanceTo(new T.Vector3(1, 0, 0))).toBeLessThan(1e-9);
    const m = placed(standing(setup, [[1, 2, 3], [2, 4, 6]]));
    const box = new T.Box3(new T.Vector3(1, 2, 3), new T.Vector3(2, 4, 6)).applyMatrix4(m);
    expect(box.min.z).toBeCloseTo(0);
    expect(box.max.z).toBeCloseTo(2);
    expect(box.min.x + box.max.x).toBeCloseTo(0);
  });
});

const joint = (role: RobotCadJoint["role"], more: Partial<RobotCadJoint>): RobotCadJoint => ({ name: role, kind: "Revolute", role, origin: [0, 0, 0], axis: [0, 1, 0], parts: [], ...more });
const still: Doing = { velocity: [0, 0], turning: 0, running: true, intaking: false, feeding: false, shooting: false, lift: 0, climb: 0 };

describe("moving joints on the field", () => {
  it("turns about the axle, not the origin", () => {
    const at = new T.Vector3(1, 0, 0).applyMatrix4(jointMotion({ kind: "Revolute", origin: [1, 0, 1], axis: [0, 1, 0] }, Math.PI));
    expect(at.distanceTo(new T.Vector3(1, 0, 2))).toBeLessThan(1e-9);
    expect(new T.Vector3().applyMatrix4(jointMotion({ kind: "Slider", origin: [5, 5, 5], axis: [0, 0, 1] }, 0.4)).z).toBeCloseTo(0.4);
  });
  it("rolls a wheel the distance the robot drives", () => {
    const wheel = joint("DriveWheel", { origin: [0.2, 0.2, -0.15] });
    const at = [0];
    // A 5 cm wheel with the floor 20 cm below the middle, at 1 m/s for 0.1 s.
    animate([wheel], at, [0], 0.2, { ...still, velocity: [1, 0] }, 0.1);
    expect(Math.abs(at[0])).toBeCloseTo(2);
    // The top of the wheel goes forward.
    const top = new T.Vector3(0.2, 0.2, -0.1).applyMatrix4(jointMotion(wheel, Math.sign(at[0]) * 0.1));
    expect(top.x).toBeGreaterThan(0.2);
  });
  it("steers a swerve wheel the short way, rolling backwards if that is nearer", () => {
    expect(steerTo(0, [1, 0], [0.1, 1], 1)).toBeCloseTo(Math.atan2(1, 0.1));
    expect(Math.abs(steerTo(0, [1, 0], [-1, 0.01], 1))).toBeLessThan(0.02);
    expect(rolling([0, 1, 0]).map((v) => v + 0)).toEqual([1, 0]);
    const swerve = [joint("Other", { axis: [0, 0, 1], origin: [0.2, 0.2, 0] }), joint("DriveWheel", { origin: [0.2, 0.2, -0.15], parent: 0 })];
    expect(steers(swerve, 0)).toBe(true);
    const at = [0, 0];
    for (let i = 0; i < 20; i++) animate(swerve, at, [0, 0], 0.2, { ...still, velocity: [0, 2] }, 0.05);
    expect(Math.abs(at[0])).toBeCloseTo(Math.PI / 2);
  });
  it("runs rollers only while they work, and lifts to the far end", () => {
    const joints = [joint("IntakeRoller", {}), joint("ShooterWheel", {}), joint("Elevator", { kind: "Slider", axis: [0, 0, 1], limits: [0, 0.7] })];
    const at = [0, 0, 0];
    expect(animate(joints, at, [0, 0, 0], 0.2, still, 0.05)).toBe(false);
    expect(at).toEqual([0, 0, 0]);
    animate(joints, at, [0, 0, 0], 0.2, { ...still, intaking: true, lift: 1 }, 0.05);
    expect(at[0]).toBeGreaterThan(0);
    expect(at[1]).toBe(0);
    expect(at[2]).toBeCloseTo(0.05);
    expect(farEnd([-1.2, 0.1])).toBe(-1.2);
    expect(outEnd(joint("IntakeDeploy", { origin: [0.3, 0, 0], limits: [-1.5, 0] }), [0.3, 0, 0.3])).toBe(0 as number);
  });
  it("leaves a joint the engine moves where the snapshot put it", () => {
    const joints = [joint("IntakeRoller", {}), joint("Elevator", { kind: "Slider", axis: [0, 0, 1], limits: [0, 0.7] })];
    const at = [0, 0.31];
    // Asked to lift for looks, but the engine holds this joint: it stays, and nothing is on its way.
    expect(animate(joints, at, [0, 0], 0.2, { ...still, lift: 1 }, 0.05, new Set([1]))).toBe(false);
    expect(at[1]).toBe(0.31);
  });
  it("holds every joint of a moving role once the engine moves any, also one without an entry", () => {
    const lift = { kind: "Slider" as const, axis: [0, 0, 1] as XYZ, limits: [0, 0.3] as [number, number] };
    const joints = [joint("Climber", lift), joint("Climber", lift), joint("IntakeRoller", {})];
    expect([...heldJoints({ joints })]).toEqual([]);
    const moving = [{ ...joints[0], stowed: 0, extended: 0.3, joint: 0, solids: [] }];
    const held = heldJoints({ joints, moving });
    expect([...held]).toEqual([0, 1]);
    // Climbing for looks: the ninth hook, which the engine keeps stowed, is not drawn up.
    const at = [0, 0, 0];
    expect(animate(joints, at, [0, 0, 0], 0.2, { ...still, climb: 1 }, 0.05, held)).toBe(false);
    expect(at.slice(0, 2)).toEqual([0, 0]);
  });
  it("draws the collision solids and tells bumpers from brackets", () => {
    const cube = Array.from({ length: 8 }, (_, k) => [k & 1, (k >> 1) & 1, (k >> 2) & 1] as XYZ);
    expect(solidsGeometry([cube, cube])!.attributes.position.count).toBe(72);
    expect(solidsGeometry([])).toBeNull();
    const long: [XYZ, XYZ] = [[0, 0, 0], [0.8, 0.1, 0.1]];
    expect(isBumper({ name: "Front bumper", path: [], box: long })).toBe(true);
    expect(isBumper({ name: "Bumper bracket", path: [], box: [[0, 0, 0], [0.05, 0.05, 0.05]] })).toBe(false);
    // The robot's own name does not make every part a bumper.
    expect(isBumper({ name: "Rail", path: ["Bumper bot"], box: long })).toBe(false);
  });
});

describe("squeezed pieces", () => {
  const quarter = new T.Quaternion().setFromAxisAngle(new T.Vector3(0, 0, 1), Math.PI / 2).toArray();
  it("uses the rotation until the engine sends a squeezed shape, then only that", () => {
    const x = (m: T.Matrix4) => new T.Vector3(1, 0, 0).applyMatrix4(m).toArray().map((v) => +v.toFixed(6) + 0);
    expect(x(pieceMatrix([1, 2, 3], quarter, undefined, 1))).toEqual([1, 3, 3]);
    // Row by row: world x of the piece's x axis is the first number, world y the fourth.
    expect(x(pieceMatrix([1, 2, 3], quarter, [0.5, 0, 0, 0.25, 1, 0, 0, 0, 1], 1))).toEqual([1.5, 2.25, 3]);
    expect(x(pieceMatrix([0, 0, 0], null, undefined, 0.5))).toEqual([0.5, 0, 0]);
  });
  it("clears the last shape from a matrix it is given to reuse", () => {
    const m = pieceMatrix([0, 0, 0], quarter, [2, 1, 0, 0, 1, 0, 0, 0, 1], 1);
    expect(pieceMatrix([4, 5, 6], undefined, undefined, 1, m).elements).toEqual(new T.Matrix4().makeTranslation(4, 5, 6).elements);
  });
});
