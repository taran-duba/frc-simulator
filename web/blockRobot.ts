import * as T from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import { intakeEdge, type Fitted } from "./robots";
import type { Robot } from "./types";

// Unit footprint, +X forward, Z measured from the carpet. Bake the static parts into one draw.
export function blockRobot(r: Robot, alliance: string, parts: Fitted) {
  const p = r.profile, e = r.equipment;
  const steel = "#b5c2cc", frame = "#475360", rubber = "#19202a", tread = "#44bc89";
  const shapes: T.BufferGeometry[] = [];
  function add(g: T.BufferGeometry, color: string, x: number, y: number, z: number, yaw = 0) {
    const rgb = new T.Color(color);
    const colors = new T.BufferAttribute(new Float32Array(g.attributes.position.count * 3), 3);
    for (let i = 0; i < colors.count; i++) colors.setXYZ(i, rgb.r, rgb.g, rgb.b);
    g.setAttribute("color", colors);
    shapes.push(g.translate(x, y, z).rotateZ(yaw));
  }
  const box = (l: number, w: number, h: number) => new T.BoxGeometry(l, w, h);
  const roll = (radius: number, width: number) => new T.CylinderGeometry(radius, radius, width, 16);
  const disc = (radius: number, height: number) => roll(radius, height).rotateX(Math.PI / 2);
  const sides = [-1, 1];
  add(box(.86, .86, .13), frame, 0, 0, .245);
  for (const s of sides) {
    add(box(1, .09, .2), alliance, 0, s * .455, .2);
    add(box(.09, .82, .2), alliance, s * .455, 0, .2);
    for (const x of p.drive === "Differential" ? [-.32, 0, .32] : [-.32, .32]) {
      add(roll(.105, .09), rubber, x, s * .375, .105);
      if (p.drive === "Swerve") add(disc(.072, .09), steel, x, s * .35, .35);
    }
  }
  add(box(.075, .46, .018), "white", .455, 0, .309);
  add(box(.018, .36, .12), "white", .49, 0, .35);

  if (e?.intake !== false) {
    const edge = e?.intake_edge ?? "Front";
    const yaw = { Front: 0, Rear: Math.PI, Left: Math.PI / 2, Right: -Math.PI / 2 }[edge];
    const span = intakeEdge(p.size, edge);
    const width = Math.min(.84, e?.intake_width != null ? e.intake_width / span : parts.intake === "narrow-end-effector-intake" ? .32 : .84);
    for (const angle of parts.intake === "dual-intake" ? [yaw, yaw + Math.PI] : [yaw]) {
      for (const s of sides) add(box(.21, .035, .14), steel, .37, s * width / 2, .39, angle);
      add(roll(.063, width), rubber, .425, 0, .414, angle);
      for (const i of [-2, -1, 0, 1, 2]) add(roll(.072, width * .13), tread, .425, i * width * .18, .414, angle);
    }
  }

  if (parts.storage === "spindexer") {
    add(disc(.26, .15), rubber, -.06, 0, .385);
    for (let i = 0; i < 3; i++) add(box(.46, .035, .08).rotateZ(i * Math.PI / 3), steel, -.06, 0, .49);
  } else if (Number(p.capacity) > 1) {
    const h = Number(p.capacity) > 20 ? .46 : .24;
    for (const s of sides) {
      add(box(.51, .03, h), frame, -.08, s * .275, .31 + h / 2);
      add(box(.55, .05, .04), steel, -.08, s * .275, .31 + h);
      add(box(.04, .55, h), frame, -.08 + s * .245, 0, .31 + h / 2);
    }
  }

  if (e?.shooter !== false) {
    const turret = parts.shooter === "turreted-shooter";
    const wide = parts.shooter === "wide-drum-multilane" || (!parts.shooter && (p.lanes ?? 1) > 1);
    const width = wide ? .68 : .28;
    add(box(.2, width, .4), frame, .21, 0, .51);
    if (turret) add(disc(.225, .1), alliance, .21, 0, .73);
    for (const s of sides) {
      add(box(.34, .04, .15).rotateY(-.48), steel, .21, s * width / 2, .84);
    }
    add(roll(.087, width), rubber, .245, 0, .896);
    const lanes = wide ? Math.min(6, Math.max(2, p.lanes ?? 4)) : 1;
    for (let i = 0; i < lanes; i++) add(roll(.094, width * .66 / lanes), alliance, .245, width * ((i + .5) / lanes - .5), .896);
  }
  if (r.arm && e?.climb !== false) {
    for (const s of sides) {
      add(box(.06, .055, .64), steel, -.35, s * .34, .63);
      add(box(.15, .06, .055), alliance, -.305, s * .34, .96);
    }
  }
  const geometry = mergeGeometries(shapes)!.translate(0, 0, -.5).scale(...p.size);
  return new T.Mesh(geometry, new T.MeshStandardMaterial({ vertexColors: true }));
}
