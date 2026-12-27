// Piece shapes other than spheres and tubes, mirroring PieceShape in src/model.rs. The engine
// owns the physics; this draws them and sizes storage from them.
import * as T from "three";
import { ConvexGeometry } from "three/examples/jsm/geometries/ConvexGeometry.js";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import type { Piece, PieceShape } from "./types";

type V = [number, number, number];

/** Every corner point in the piece frame; frustum circles sampled 16 times, as the engine does. */
export function shapePoints(shape: PieceShape, radius: number): V[] {
  if ("Box" in shape) {
    const [x, y, z] = shape.Box.size;
    return Array.from({ length: 8 }, (_, k) => [
      k & 1 ? x / 2 : -x / 2,
      k & 2 ? y / 2 : -y / 2,
      k & 4 ? z / 2 : -z / 2,
    ]);
  }
  if ("Ellipsoid" in shape) {
    const [x, y, z] = shape.Ellipsoid.size;
    const rings = [1, 2, 3, 4, 5].flatMap((ring) => {
      const a = (ring * Math.PI) / 6;
      return Array.from({ length: 12 }, (_, k): V => {
        const b = (k * Math.PI) / 6;
        return [(x / 2) * Math.sin(a) * Math.cos(b), (y / 2) * Math.sin(a) * Math.sin(b), (z / 2) * Math.cos(a)];
      });
    });
    return [[0, 0, -z / 2], [0, 0, z / 2], ...rings];
  }
  if ("Frustum" in shape) {
    const { height, top_radius } = shape.Frustum;
    return Array.from({ length: 16 }, (_, k) => {
      const a = (k * 2 * Math.PI) / 16;
      return [
        [radius * Math.cos(a), radius * Math.sin(a), -height / 2] as V,
        [top_radius * Math.cos(a), top_radius * Math.sin(a), height / 2] as V,
      ];
    }).flat();
  }
  return shape.Hull.parts.flat();
}

/** Mesh in the piece frame (Z up as it rests). */
export function shapeGeometry(shape: PieceShape, radius: number): T.BufferGeometry {
  if ("Box" in shape) return new T.BoxGeometry(...shape.Box.size);
  if ("Ellipsoid" in shape) {
    const [x, y, z] = shape.Ellipsoid.size;
    return new T.SphereGeometry(0.5, 20, 14).rotateX(Math.PI / 2).scale(x, y, z);
  }
  if ("Frustum" in shape) {
    const { height, top_radius } = shape.Frustum;
    // Three's cylinder runs along Y; turn it so its top faces +Z.
    return new T.CylinderGeometry(top_radius, radius, height, 16).rotateX(Math.PI / 2);
  }
  const parts = shape.Hull.parts.map((q) =>
    new ConvexGeometry(q.map((v) => new T.Vector3(...v))).toNonIndexed(),
  );
  for (const g of parts) g.deleteAttribute("uv");
  return parts.length === 1 ? parts[0] : mergeGeometries(parts)!;
}

/**
 * Where one drawn piece stands. A squeezed piece's matrix (snapshot `deformed`, row by row) stands
 * in for its rotation. It is never blended between two snapshots: rotations are not either, so a
 * piece that turns soft or rigid again changes in one step and cannot flicker in between.
 */
export function pieceMatrix(at: V, rotation: readonly number[] | null | undefined, squashed: readonly number[] | undefined, scale: number, out = new T.Matrix4()) {
  if (squashed) {
    const [a, b, c, d, e, f, g, h, i] = squashed;
    out.set(a, b, c, 0, d, e, f, 0, g, h, i, 0, 0, 0, 0, 1);
  } else if (rotation) out.makeRotationFromQuaternion(new T.Quaternion(...(rotation as [number, number, number, number])));
  else out.identity();
  if (scale !== 1) out.scale(new T.Vector3(scale, scale, scale));
  return out.setPosition(...at);
}

/** Outlines seen from above at this rotation, one per convex part (a Hull's parts, otherwise
 * the whole shape): the convex hull of each part's projected points, CCW. */
export function footprint(shape: PieceShape, radius: number, rotation: [number, number, number, number] = [0, 0, 0, 1]) {
  const q = new T.Quaternion(...rotation);
  const parts = "Hull" in shape ? shape.Hull.parts : [shapePoints(shape, radius)];
  return parts.map((part) => outline(part, q));
}
function outline(points: V[], q: T.Quaternion) {
  const pts = points
    .map((v) => new T.Vector3(...v).applyQuaternion(q))
    .map((v) => [v.x, v.y] as [number, number])
    .sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const cross = (o: number[], a: number[], b: number[]) =>
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const half = (list: [number, number][]) => {
    const out: [number, number][] = [];
    for (const p of list) {
      while (out.length >= 2 && cross(out[out.length - 2], out[out.length - 1], p) <= 1e-12) out.pop();
      out.push(p);
    }
    out.pop();
    return out;
  };
  return [...half(pts), ...half([...pts].reverse())];
}

/** Solid volume of one piece, m³: what storage space a piece takes. */
export function pieceVolume(piece: Pick<Piece, "radius" | "tube" | "shape">) {
  const { radius: r, tube, shape } = piece;
  if (shape && "Box" in shape) return shape.Box.size.reduce((a, b) => a * b, 1);
  if (shape && "Ellipsoid" in shape) return (Math.PI / 6) * shape.Ellipsoid.size.reduce((a, b) => a * b, 1);
  if (shape && "Frustum" in shape) {
    const { height: h, top_radius: t } = shape.Frustum;
    return (Math.PI * h * (r * r + r * t + t * t)) / 3;
  }
  if (shape) {
    // Sum of each part's hull volume, from the signed tetrahedra of its faces. Parts that
    // overlap count the overlap twice, which only makes storage estimates cautious.
    const p = shapeGeometry(shape, r).attributes.position;
    let total = 0;
    for (let i = 0; i < p.count; i += 3) {
      const a = new T.Vector3().fromBufferAttribute(p, i),
        b = new T.Vector3().fromBufferAttribute(p, i + 1),
        c = new T.Vector3().fromBufferAttribute(p, i + 2);
      total += a.dot(b.cross(c)) / 6;
    }
    return Math.abs(total);
  }
  return tube ? Math.PI * r * r * tube.length : (4 / 3) * Math.PI * r ** 3;
}
