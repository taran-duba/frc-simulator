// One robot drawn from its CAD on the 3D field. The engine knows only the box and the convex
// solids; every moving joint here is for looks, driven by what the snapshot says the robot does.
import { invoke } from "@tauri-apps/api/core";
import * as T from "three";
import { ConvexGeometry } from "three/examples/jsm/geometries/ConvexGeometry.js";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import type { CadOpen, CadPart, RobotCad, RobotCadJoint } from "./cad";
import { affordable, jointMotion, listed, loadMesh, partColors, pickIndices, within, type RawMesh } from "./cadMesh";
import type { XYZ } from "./geometry";
import type { Robot } from "./types";

type Model = { mesh: RawMesh; parts: CadPart[]; position: T.BufferAttribute; color: T.BufferAttribute };
/** Meshes for one 3D view. Robots with the same CAD share the vertex buffers on the graphics card. */
export function models() {
  const known = new Map<string, Promise<Model>>();
  return (id: string): Promise<Model> => {
    const old = known.get(id);
    if (old) return old;
    const next = Promise.all([loadMesh(id), invoke<CadOpen>("command", { op: "cad_open", data: { id } })]).then(([mesh, { assembly }]) => ({
      mesh,
      parts: assembly.parts,
      position: new T.BufferAttribute(mesh.positions, 3),
      color: new T.BufferAttribute(partColors(mesh.positions.length / 3, mesh.indices, assembly.parts), 4, true),
    }));
    known.set(id, next);
    return next;
  };
}

/** Same test as `links::is_bumper` in Rust: a part whose name says so and that is not a bracket. */
export const isBumper = (p: Pick<CadPart, "name" | "path" | "box">) =>
  [p.name, ...p.path.slice(1)].some((n) => /bumper/i.test(n)) && p.box[1].some((v, k) => v - p.box[0][k] >= 0.25);

export function solidsGeometry(solids: XYZ[][]): T.BufferGeometry | null {
  const parts = solids.map((q) => {
    const g = new ConvexGeometry(q.map((v) => new T.Vector3(...v))).toNonIndexed();
    g.deleteAttribute("uv");
    return g;
  });
  return parts.length ? mergeGeometries(parts) : null;
}

// --- Motion for looks ---------------------------------------------------------------------
/** Degrees of freedom a drive wheel's fork has: it stands upright and carries a drive wheel. */
export const steers = (joints: RobotCadJoint[], i: number) =>
  joints[i].kind === "Revolute" && Math.abs(joints[i].axis[2]) > 0.9 && joints.some((j) => j.role === "DriveWheel" && j.parent === i);
/** The direction a wheel rolls when it turns forward about its axis, flat on the floor. */
export const rolling = ([x, y]: XYZ): [number, number] => {
  const n = Math.hypot(x, y) || 1;
  return [y / n, -x / n];
};
/**
 * The nearest fork angle that points a wheel along (vx, vy): either way round, since a wheel
 * drives backwards as well as forwards.
 */
export function steerTo(now: number, rest: [number, number], v: [number, number], up: number) {
  const want = (Math.atan2(v[1], v[0]) - Math.atan2(rest[1], rest[0])) * Math.sign(up);
  return want - Math.round((want - now) / Math.PI) * Math.PI;
}
/** The end of a joint's travel that carries it farthest out from the robot's middle. */
export function outEnd(j: RobotCadJoint, middle: XYZ): number {
  if (!j.limits) return 0;
  const far = (at: number) => {
    const p = new T.Vector3(...middle).applyMatrix4(jointMotion(j, at));
    return Math.hypot(p.x, p.y);
  };
  const [lo, hi] = j.limits;
  return far(lo) > far(hi) ? lo : hi;
}
/** The end farthest from how the CAD is drawn: an elevator drawn down goes up. */
export const farEnd = ([lo, hi]: [number, number]) => (Math.abs(lo) > Math.abs(hi) ? lo : hi);

/**
 * Joints the drawing must not move for looks. Once a robot has parts the engine moves, every
 * intake deploy, elevator, arm and climber joint is the engine's: one with an entry stands where
 * the snapshot says, one without (no travel limits, or more than eight) stays stowed there too.
 */
export function heldJoints(cad: Pick<RobotCad, "joints" | "moving">): Set<number> {
  if (!cad.moving?.length) return new Set();
  const roles = ["IntakeDeploy", "Elevator", "Arm", "Climber"];
  return new Set(cad.joints.flatMap((j, i) => (roles.includes(j.role) ? [i] : [])));
}

export type Doing = {
  /** m/s in the robot's own directions, and rad/s to the left. */
  velocity: [number, number];
  turning: number;
  running: boolean;
  intaking: boolean;
  feeding: boolean;
  shooting: boolean;
  /** 0 stowed to 1 fully up. */
  lift: number;
  climb: number;
};
const roller = 25,
  flywheel = 60;
/** Moves every joint one drawn step. True while something is still on its way. */
export function animate(joints: RobotCadJoint[], at: number[], outs: number[], half: number, d: Doing, dt: number, held?: Set<number>): boolean {
  let busy = false;
  const ease = (i: number, to: number, rate: number) => {
    const gap = to - at[i],
      step = rate * dt;
    at[i] = Math.abs(gap) <= step ? to : at[i] + Math.sign(gap) * step;
    busy ||= at[i] !== to;
  };
  joints.forEach((j, i) => {
    // The engine moves this one and says where it is: nothing to make up.
    if (held?.has(i)) return;
    const travel = j.limits ? j.limits[1] - j.limits[0] : 0;
    switch (j.role) {
      case "DriveWheel": {
        const [x, y, z] = j.origin;
        const v: [number, number] = [d.velocity[0] - d.turning * y, d.velocity[1] + d.turning * x];
        const rest = rolling(j.axis);
        let along = v[0] * rest[0] + v[1] * rest[1];
        const fork = j.parent;
        if (fork !== undefined && steers(joints, fork)) {
          const speed = Math.hypot(...v);
          const up = joints[fork].axis[2];
          if (speed > 0.05) ease(fork, steerTo(at[fork], rest, v, up), 12);
          const turn = at[fork] * Math.sign(up),
            [c, s] = [Math.cos(turn), Math.sin(turn)];
          along = v[0] * (rest[0] * c - rest[1] * s) + v[1] * (rest[0] * s + rest[1] * c);
        }
        if (d.running) at[i] = (at[i] + (along / Math.max(0.02, z + half)) * dt) % (2 * Math.PI);
        break;
      }
      case "IntakeRoller":
        if (d.intaking) at[i] = (at[i] + roller * dt) % (2 * Math.PI);
        break;
      case "Feeder":
        if (d.intaking || d.feeding || d.shooting) at[i] = (at[i] + roller * dt) % (2 * Math.PI);
        break;
      case "ShooterWheel":
        if (d.shooting) at[i] = (at[i] + flywheel * dt) % (2 * Math.PI);
        break;
      case "IntakeDeploy":
        if (j.limits && d.running) ease(i, outs[i], travel / 0.4);
        break;
      case "Elevator":
      case "Arm":
        if (j.limits) ease(i, farEnd(j.limits) * d.lift, travel / 0.7);
        break;
      case "Climber":
        if (j.limits) ease(i, farEnd(j.limits) * d.climb, travel / 0.7);
        break;
    }
  });
  return busy;
}

/**
 * A CAD robot's scene node, in the robot frame. It starts as the engine's own box and solids and
 * becomes the full model once that has loaded; if the CAD is not on this computer it stays simple.
 */
export function cadRobot(r: Robot, cad: RobotCad, color: string, most: number, load: ReturnType<typeof models>, ready: () => void) {
  const group = new T.Group(),
    simple = new T.Group();
  const [a, b, c] = r.profile.size;
  let live = true;
  const box = (size: XYZ, at: XYZ, tint: string, parent: T.Object3D) => {
    const m = new T.Mesh(new T.BoxGeometry(...size), new T.MeshStandardMaterial({ color: tint }));
    m.position.set(...at);
    parent.add(m);
  };
  // The alliance reads from the bumpers: a painted band when the CAD has none of its own.
  const band = new T.Group();
  const deep = Math.max(0.03, r.build?.bumper ?? 0.08),
    tall = Math.min(0.13, cad.base),
    z = cad.base - c / 2 - tall / 2;
  for (const s of [-1, 1]) {
    box([deep, b, tall], [(s * (a - deep)) / 2, 0, z], color, band);
    box([a - 2 * deep, deep, tall], [0, (s * (b - deep)) / 2, z], color, band);
  }
  group.add(band);
  box([deep * 0.5, b * 0.5, 0.012], [(a - deep) / 2, 0, cad.base - c / 2 + 0.007], "#FFFFFF", group);
  box([a - 2 * deep, b - 2 * deep, cad.base], [0, 0, (cad.base - c) / 2], "#5F645E", simple);
  const shape = solidsGeometry(cad.solids);
  if (shape) simple.add(new T.Mesh(shape, new T.MeshStandardMaterial({ color: "#9aa1a8", flatShading: true, side: T.DoubleSide })));
  group.add(simple);
  group.userData.shape = "simple";

  const at = cad.joints.map(() => 0),
    outs = cad.joints.map(() => 0);
  const movers = cad.joints.map(() => {
    const g = new T.Group();
    g.matrixAutoUpdate = false;
    return g;
  });
  cad.joints.forEach((j, i) => (j.parent === undefined || j.parent === null ? group : movers[j.parent]).add(movers[i]));
  // Parts the engine moves (cad.moving). In the simple shape each is its own solids; in the full
  // model its joint is set from the snapshot instead of being animated for looks.
  const moving = cad.moving ?? [];
  const held = heldJoints(cad);
  const shapes = moving.map((m) => {
    const g = new T.Group();
    g.matrixAutoUpdate = false;
    const solid = solidsGeometry(m.solids);
    if (solid) g.add(new T.Mesh(solid, new T.MeshStandardMaterial({ color: "#c9ced3", flatShading: true, side: T.DoubleSide })));
    return g;
  });
  moving.forEach((m, k) => (m.parent === undefined || m.parent === null ? simple : shapes[m.parent]).add(shapes[k]));

  load(cad.id)
    .then(({ mesh, parts, position, color: tints }) => {
      if (!live) return;
      const shown = affordable(parts, most, (i) => within(cad.hidden, i));
      const owner = new Map<number, number>();
      cad.joints.forEach((j, i) => listed(j.parts).forEach((p) => owner.set(p, i)));
      const bumpers = new Set(shown.filter((i) => !owner.has(i) && isBumper(parts[i])));
      const lists = new Map<number | "bumpers", number[]>();
      for (const i of shown) {
        const key = bumpers.has(i) ? "bumpers" : (owner.get(i) ?? -1);
        if (!lists.has(key)) lists.set(key, []);
        lists.get(key)!.push(i);
      }
      const painted = new T.MeshStandardMaterial({ vertexColors: true, flatShading: true, side: T.DoubleSide });
      for (const [key, ids] of lists) {
        const g = new T.BufferGeometry();
        g.setAttribute("position", position);
        if (key !== "bumpers") g.setAttribute("color", tints);
        g.setIndex(new T.BufferAttribute(pickIndices(mesh.indices, parts, ids), 1));
        // Bounds of the drawn parts only; three would otherwise measure the whole robot each time.
        const bounds = new T.Box3();
        for (const i of ids) bounds.expandByPoint(new T.Vector3(...parts[i].box[0])).expandByPoint(new T.Vector3(...parts[i].box[1]));
        g.boundingSphere = bounds.getBoundingSphere(new T.Sphere());
        const m = new T.Mesh(g, key === "bumpers" ? new T.MeshStandardMaterial({ color, flatShading: true, side: T.DoubleSide }) : painted);
        m.position.set(...cad.placement.position);
        m.quaternion.set(...cad.placement.rotation);
        (typeof key === "number" && key >= 0 ? movers[key] : group).add(m);
        if (typeof key === "number" && key >= 0 && cad.joints[key].role === "IntakeDeploy") {
          const middle = bounds.getCenter(new T.Vector3()).applyQuaternion(m.quaternion).add(m.position);
          outs[key] = outEnd(cad.joints[key], middle.toArray() as XYZ);
        }
      }
      simple.visible = false;
      band.visible = !bumpers.size;
      group.userData.shape = "full";
      ready();
    })
    // Not installed here, or damaged: the simple shape is exactly what the match collides with.
    .catch(() => {});
  return {
    group,
    /** `positions` is the snapshot's joint position of each moving part; absent, they are stowed. */
    step(d: Doing, dt: number, positions?: number[]) {
      const busy = animate(cad.joints, at, outs, c / 2, d, dt, held);
      moving.forEach((m, k) => {
        const q = positions?.[k] ?? m.stowed;
        if (m.joint !== undefined && m.joint !== null) at[m.joint] = q;
        jointMotion(m, q, shapes[k].matrix);
        shapes[k].matrixWorldNeedsUpdate = true;
      });
      movers.forEach((g, i) => {
        jointMotion(cad.joints[i], at[i], g.matrix);
        g.matrixWorldNeedsUpdate = true;
      });
      return busy;
    },
    drop() {
      live = false;
    },
  };
}
export type CadRobot = ReturnType<typeof cadRobot>;
