import { describe, expect, it } from "vitest";
import * as T from "three";
import { footprint, pieceVolume, shapeGeometry, shapePoints } from "./pieceShape";
import { holds } from "./frame";
import type { PieceShape } from "./types";

const cube: PieceShape = { Box: { size: [0.24, 0.24, 0.24] } };
const cone: PieceShape = { Frustum: { height: 0.33, top_radius: 0.025 } };
const bar = (x0: number, x1: number, y0: number, y1: number) =>
  Array.from({ length: 8 }, (_, k) => [k & 1 ? x1 : x0, k & 2 ? y1 : y0, k & 4 ? 0.05 : -0.05] as [number, number, number]);
const ell: PieceShape = { Hull: { parts: [bar(-0.15, 0.15, -0.05, 0.05), bar(0.05, 0.15, 0.05, 0.25)] } };
const span = (pts: [number, number][], k: 0 | 1) =>
  Math.max(...pts.map((p) => p[k])) - Math.min(...pts.map((p) => p[k]));

describe("piece shapes", () => {
  it("draws a box footprint that turns with the piece", () => {
    expect(span(footprint(cube, 0.12)[0], 0)).toBeCloseTo(0.24);
    const [turned] = footprint(cube, 0.12, new T.Quaternion().setFromAxisAngle(new T.Vector3(0, 0, 1), Math.PI / 4).toArray() as [number, number, number, number]);
    expect(span(turned, 0)).toBeCloseTo(0.24 * Math.SQRT2);
    expect(turned).toHaveLength(4);
  });
  it("shows a tipped cone as long as it is tall", () => {
    expect(span(footprint(cone, 0.105)[0], 0)).toBeCloseTo(0.21);
    const tipped = new T.Quaternion().setFromAxisAngle(new T.Vector3(1, 0, 0), Math.PI / 2).toArray() as [number, number, number, number];
    expect(span(footprint(cone, 0.105, tipped)[0], 1)).toBeCloseTo(0.33);
  });
  it("outlines each part of a multi-part piece, so an L is not drawn as a wedge", () => {
    const parts = footprint(ell, 0.1);
    expect(parts).toHaveLength(2);
    // The bar and the leg, each a rectangle: the notch between them stays open.
    expect(parts.map((p) => p.length)).toEqual([4, 4]);
    expect(span(parts[0], 0)).toBeCloseTo(0.3);
    expect(span(parts[1], 1)).toBeCloseTo(0.2);
  });
  it("builds meshes the size of the engine's shapes", () => {
    for (const [shape, r] of [[cube, 0.12], [cone, 0.105], [ell, 0.1]] as const) {
      const box = new T.Box3().setFromBufferAttribute(shapeGeometry(shape, r).attributes.position as T.BufferAttribute);
      const pts = new T.Box3().setFromPoints(shapePoints(shape, r).map((v) => new T.Vector3(...v)));
      expect(box.min.distanceTo(pts.min)).toBeLessThan(1e-6);
      expect(box.max.distanceTo(pts.max)).toBeLessThan(1e-6);
    }
  });
  it("sizes storage by the shape's volume", () => {
    expect(pieceVolume({ radius: 0.12, shape: cube })).toBeCloseTo(0.24 ** 3, 8);
    expect(pieceVolume({ radius: 0.105, shape: cone })).toBeCloseTo((Math.PI * 0.33 * (0.105 ** 2 + 0.105 * 0.025 + 0.025 ** 2)) / 3, 8);
    expect(pieceVolume({ radius: 0.1, shape: ell })).toBeCloseTo(0.003 + 0.002, 8);
    // A cube holds fewer per hopper than a sphere of the same radius would suggest.
    expect(holds(0.7, 0.7, 0.9, { radius: 0.12, shape: cube })).toBeLessThan(holds(0.7, 0.7, 0.9, { radius: 0.12 }));
  });
});
