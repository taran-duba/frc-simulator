// A robot's CAD mesh for Three.js. Full assemblies reach millions of triangles, so a robot is one
// vertex buffer with one index list; hiding, highlighting and moving parts only choose which
// triangles are drawn. The converter never shares a vertex between parts.
import { invoke } from "@tauri-apps/api/core";
import * as T from "three";
import type { CadPart, Placement, RobotCadJoint, Setup } from "./cad";
import type { XYZ } from "./geometry";
import { cross, vector } from "./cadSetup";

export type RawMesh = { positions: Float32Array; indices: Uint32Array };
type Ranges = [number, number][];
const plain = "#9aa1a8";

const cache = new Map<string, Promise<RawMesh>>();
let field = new Set<string>();
/** A large mesh holds over 100 MB, so only the field's robots and the last one looked at are kept. */
function trim() {
  const spare = [...cache.keys()].filter((id) => !field.has(id));
  for (const id of spare.slice(0, -1)) cache.delete(id);
}
/** The mesh arrays of one installed robot, fetched once however many views draw it. */
export function loadMesh(id: string): Promise<RawMesh> {
  const known = cache.get(id);
  if (known) return known;
  const mesh = Promise.all([false, true].map((indices) => invoke<ArrayBuffer>("robot_mesh", { id, indices }))).then(([p, i]) => ({
    positions: new Float32Array(p),
    indices: new Uint32Array(i),
  }));
  cache.set(id, mesh);
  mesh.catch(() => cache.delete(id));
  trim();
  return mesh;
}
/** Names the robots on the field; their meshes stay until the field changes. */
export function keepMeshes(ids: Iterable<string>) {
  field = new Set(ids);
  trim();
}

export const within = (ranges: Ranges | undefined, part: number) => !!ranges?.some(([a, b]) => part >= a && part <= b);
export const listed = (ranges: Ranges) => ranges.flatMap(([a, b]) => Array.from({ length: b - a + 1 }, (_, i) => a + i));

/** One color per vertex, four bytes each so graphics drivers can use them as they are. */
export function partColors(vertices: number, indices: Uint32Array, parts: Pick<CadPart, "first" | "count" | "color">[], recolor?: (part: number) => string | undefined) {
  const out = new Uint8Array(vertices * 4);
  const c = new T.Color();
  const known = new Map<string, [number, number, number]>();
  const rgb = (hex: string) => {
    let v = known.get(hex);
    if (!v) {
      c.set(hex);
      known.set(hex, (v = [c.r * 255, c.g * 255, c.b * 255]));
    }
    return v;
  };
  parts.forEach((p, i) => {
    const [r, g, b] = rgb(recolor?.(i) ?? p.color ?? plain);
    for (let k = p.first * 3, end = (p.first + p.count) * 3; k < end; k++) {
      const v = indices[k] * 4;
      out[v] = r;
      out[v + 1] = g;
      out[v + 2] = b;
      out[v + 3] = 255;
    }
  });
  return out;
}
/** The triangles of some parts, in one index list. */
export function pickIndices(indices: Uint32Array, parts: Pick<CadPart, "first" | "count">[], ids: Iterable<number>) {
  const list = [...ids].filter((i) => parts[i]?.count);
  const out = new Uint32Array(list.reduce((n, i) => n + parts[i].count * 3, 0));
  let at = 0;
  for (const i of list) {
    const { first, count } = parts[i];
    out.set(indices.subarray(first * 3, (first + count) * 3), at);
    at += count * 3;
  }
  return out;
}

/** CAD frame to robot directions for a setup: X is `front`, Z is `up`. No shift. */
export function turned(setup: Pick<Setup, "up" | "front">): T.Quaternion {
  const z = vector(setup.up),
    x = vector(setup.front),
    y = cross(z, x);
  return new T.Quaternion().setFromRotationMatrix(
    new T.Matrix4().set(x[0], x[1], x[2], 0, y[0], y[1], y[2], 0, z[0], z[1], z[2], 0, 0, 0, 0, 1),
  );
}
/** Where the CAD stands: turned the way the setup says, centred, lowest point on the floor. */
export function standing(setup: Pick<Setup, "up" | "front">, bounds: [XYZ, XYZ]): Placement {
  const q = turned(setup);
  const box = new T.Box3();
  for (let k = 0; k < 8; k++)
    box.expandByPoint(new T.Vector3(bounds[k & 1][0], bounds[(k >> 1) & 1][1], bounds[(k >> 2) & 1][2]).applyQuaternion(q));
  return {
    rotation: q.toArray() as Placement["rotation"],
    position: [-(box.min.x + box.max.x) / 2, -(box.min.y + box.max.y) / 2, -box.min.z],
  };
}
export const placed = (p: Placement) =>
  new T.Matrix4().compose(new T.Vector3(...p.position), new T.Quaternion(...p.rotation), new T.Vector3(1, 1, 1));

/** Distance along a ray to a box, or null when it misses. */
export function hitBox(o: XYZ, d: XYZ, [lo, hi]: [XYZ, XYZ]): number | null {
  let near = 0,
    far = Infinity;
  for (let k = 0; k < 3; k++) {
    if (Math.abs(d[k]) < 1e-12) {
      if (o[k] < lo[k] || o[k] > hi[k]) return null;
      continue;
    }
    const a = (lo[k] - o[k]) / d[k],
      b = (hi[k] - o[k]) / d[k];
    near = Math.max(near, Math.min(a, b));
    far = Math.min(far, Math.max(a, b));
  }
  return near <= far ? near : null;
}
/** The part a ray meets first. Boxes sort the parts, so only a few parts' triangles are tested. */
export function pickPart(mesh: RawMesh, parts: CadPart[], origin: XYZ, direction: XYZ, skip: (part: number) => boolean): number | null {
  const ray = new T.Ray(new T.Vector3(...origin), new T.Vector3(...direction));
  const boxes = parts
    .flatMap((p, i) => {
      const at = p.count && !skip(i) ? hitBox(origin, direction, p.box) : null;
      return at === null ? [] : [{ i, at }];
    })
    .sort((a, b) => a.at - b.at);
  const [a, b, c, hit] = [new T.Vector3(), new T.Vector3(), new T.Vector3(), new T.Vector3()];
  let best = Infinity,
    found: number | null = null;
  for (const { i, at } of boxes) {
    if (at > best) break;
    const p = parts[i];
    for (let k = p.first * 3, end = (p.first + p.count) * 3; k < end; k += 3) {
      a.fromArray(mesh.positions, mesh.indices[k] * 3);
      b.fromArray(mesh.positions, mesh.indices[k + 1] * 3);
      c.fromArray(mesh.positions, mesh.indices[k + 2] * 3);
      if (!ray.intersectTriangle(a, b, c, false, hit)) continue;
      const far = hit.distanceTo(ray.origin);
      if (far < best) {
        best = far;
        found = i;
      }
    }
  }
  return found;
}

/** How far a joint moves things at travel `at` (rad or m), in the frame its origin is given in. */
export function jointMotion(j: Pick<RobotCadJoint, "kind" | "origin" | "axis">, at: number, out = new T.Matrix4()): T.Matrix4 {
  const axis = new T.Vector3(...j.axis);
  if (j.kind === "Slider") return out.makeTranslation(axis.x * at, axis.y * at, axis.z * at);
  const o = new T.Vector3(...j.origin);
  out.makeRotationAxis(axis, at);
  return out.setPosition(o.clone().sub(o.clone().applyMatrix4(out)));
}

/**
 * Which parts to draw when they do not all fit in `most` triangles: largest first, since a robot
 * across the field shows its plates and not its bolts.
 */
export function affordable(parts: CadPart[], most: number, skip: (part: number) => boolean): number[] {
  const all = parts.flatMap((p, i) => (p.count && !skip(i) ? [{ i, n: p.count, size: Math.hypot(...p.box[1].map((v, k) => v - p.box[0][k])) }] : []));
  if (all.reduce((n, p) => n + p.n, 0) <= most) return all.map((p) => p.i);
  let left = most;
  return all
    .sort((a, b) => b.size - a.size)
    .flatMap(({ i, n }) => (n <= left ? ((left -= n), [i]) : []))
    .sort((a, b) => a - b);
}
