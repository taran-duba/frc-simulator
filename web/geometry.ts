export type XYZ = [number, number, number];
export const scene = ([x, y, z]: XYZ): XYZ => [x, z, -y];
export const field = ([x, y, z]: XYZ): XYZ => [x, -z, y];
export const project = ([x, y]: number[], height: number, scale: number) => [
  x * scale,
  (height - y) * scale,
];
export const inverse = ([x, y]: number[], height: number, scale: number) => [
  x / scale,
  height - y / scale,
];
export function axis(v: number, deadzone = 0.14) {
  return !Number.isFinite(v) || Math.abs(v) <= deadzone
    ? 0
    : Math.sign(v) * Math.min(1, (Math.abs(v) - deadzone) / (1 - deadzone));
}

import { Quaternion, Vector3 } from "three";
import type { Tag } from "./types";

// Layout rotations map tag-local axes into the WPILib field frame. +X faces out.
export function tagPose(tag: Tag) {
  const { x, y, z } = tag.pose.translation;
  const { W, X, Y, Z } = tag.pose.rotation.quaternion;
  const rotation = new Quaternion(X, Y, Z, W).normalize();
  const normal = new Vector3(1, 0, 0).applyQuaternion(rotation).toArray();
  return { position: [x, y, z] as XYZ, rotation, normal };
}
