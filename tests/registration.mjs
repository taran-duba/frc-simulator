// Source-dependent REBUILT regression using the exact functions consumed by both renderers.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { Euler, Quaternion, Vector3 } from "three";
import { tagPose, field, scene, project, inverse } from "../web/geometry.ts";
const read = (name) => JSON.parse(readFileSync("work/" + name, "utf8"));
const s = read("rebuilt.json"),
  tags = read("tags.json").tags;
const { parts } = read("prepared/geometry.json");
const cadRotation = new Quaternion().setFromEuler(new Euler(...s.cad_rotation));
const root = new Quaternion().setFromEuler(new Euler(-Math.PI / 2, 0, 0));
const toWorld = (p) =>
  new Vector3(...p.box[0])
    .lerp(new Vector3(...p.box[1]), 0.5)
    .applyQuaternion(cadRotation)
    .add(new Vector3(...s.cad_offset));
assert.equal(tags.length, 32);
assert.equal(new Set(tags.map((t) => t.ID)).size, 32);
let mm = 0,
  angle = 0;
for (const tag of tags) {
  const { position, rotation, normal } = tagPose(tag);
  const center = new Vector3(...position);
  const faces = parts
    .filter((p) => p.name.includes("-ID" + tag.ID + "-Vinyl:"))
    .map(toWorld)
    .sort((a, b) => a.distanceTo(center) - b.distanceTo(center));
  // Each numbered sign has two thin vinyl sheets. The nominal position identifies
  // the front. Their separation independently determines which way the tag faces.
  assert.equal(faces.length, 2);
  const axis = faces[0].clone().sub(faces[1]);
  assert.ok(axis.length() > 0.006 && axis.length() < 0.0065);
  mm = Math.max(mm, faces[0].distanceTo(center) * 1000);
  angle = Math.max(
    angle,
    (axis.angleTo(new Vector3(...normal)) * 180) / Math.PI,
  );
  const worldNormal = new Vector3(1, 0, 0).applyQuaternion(
    root.clone().multiply(rotation),
  );
  assert.ok(worldNormal.distanceTo(new Vector3(...scene(normal))) < 1e-6);
  assert.ok(new Vector3(...field(scene(position))).distanceTo(center) < 1e-6);
  const up = new Vector3(0, 0, 1).applyQuaternion(rotation);
  assert.ok(up.z > 0.9999);
  const xy = inverse(project(position, 520, 47), 520, 47);
  assert.ok(Math.hypot(xy[0] - position[0], xy[1] - position[1]) < 1e-6);
}
console.log({ tags: tags.length, max_mm: mm, max_normal_degrees: angle });
assert.ok(mm < 0.3 && angle < 0.1);
