import { pieces } from "./fieldEdit";
import { probe } from "./benchmark";
import { cameraView, FollowCamera } from "./camera";
import { DisplayFrames } from "./interpolate";
import { cadRobot, models, type CadRobot } from "./cadRobot";
import { keepMeshes } from "./cadMesh";
import { blockRobot } from "./blockRobot";
import { fitting, identify, toSpec } from "./robots";
import { footprint, pieceMatrix, shapeGeometry } from "./pieceShape";
import { labelBox, overlaps } from "./labels";
import { useEffect, useRef, useState } from "react";
import * as T from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { invoke } from "@tauri-apps/api/core";
import { scene, inverse, tagPose, type XYZ } from "./geometry";
import type { Frame, Info, Waypoint } from "./types";
type Props = {
  info: Info;
  f: Frame;
  /** The newest frame while someone drives. The 3D view draws it without waiting for React. */
  live?: { current: Frame | undefined };
  marker?: XYZ;
  selected: number;
  camera: string;
  tags: boolean;
  zones: boolean;
  blocks: boolean;
  cad: boolean;
  route: Waypoint[];
  /** Station index the human driver picked as the scoring level. */
  level?: number | null;
  /** Draft start pose [x, y, heading] while editing an auto. */
  start?: XYZ;
  move?: (i: number, x: number, y: number) => void;
  /** Drag a heading handle; i < 0 is the start pose. */
  turn?: (i: number, heading: number) => void;
  add?: (x: number, y: number) => void;
  onError: (s: string) => void;
  /** Leaves the 3D view when it cannot be drawn. */
  no3d?: () => void;
};
/** Per-vertex colors for the CAD mesh from each part's triangle count and color; null when no part has one. */
/**
 * Where a source's human player is drawn: the marker's origin just inside the nearest field wall
 * and its heading into the field, so the figure (0.96 m behind the origin) is outside the
 * perimeter wherever the release point is.
 */
export function humanPlayerStand([l, w]: [number, number] | number[], [x, y]: number[]) {
  const walls = [
    { gap: x, at: [0, y], yaw: 0 },
    { gap: l - x, at: [l, y], yaw: Math.PI },
    { gap: y, at: [x, 0], yaw: Math.PI / 2 },
    { gap: w - y, at: [x, w], yaw: -Math.PI / 2 },
  ];
  const near = walls.reduce((a, b) => (b.gap < a.gap ? b : a));
  const inset = 0.46;
  return { at: [near.at[0] + inset * Math.cos(near.yaw), near.at[1] + inset * Math.sin(near.yaw)], yaw: near.yaw };
}
export function cadColors(vertices: number, index: Uint32Array, tints: [number, string | null][]) {
  if (!tints.some(([, c]) => c)) return null;
  const out = new Float32Array(vertices * 3),
    c = new T.Color();
  let at = 0;
  for (const [count, hex] of tints) {
    c.set(hex ?? "#7c8997");
    for (const end = Math.min(index.length, at + count * 3); at < end; at++) out.set([c.r, c.g, c.b], index[at] * 3);
  }
  return out;
}
export const pieceColor = (i: number) =>
  i === 0
    ? "#ffbe4b"
    : "#" +
      new T.Color()
        .setHSL((0.47 + 0.618 * (i - 1)) % 1, 0.84, 0.58, T.SRGBColorSpace)
        .getHexString();
// Alliance bumper colors, matching --blue and --red in style.css.
const colors = ["#2B6CD0", "#D9333A"];
// Lighter alliance tints for text on the carpet (4.5:1 or better).
const textColors = ["#8DB4F0", "#F4999C"];
export function Plan({
  info,
  f,
  selected,
  marker,
  tags,
  zones,
  blocks,
  route,
  add,
  move,
  turn,
  start: draftStart,
}: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const frames = useRef(new DisplayFrames());
  const paint = useRef<() => void>(() => {});
  const [zoom, set] = useState(1),
    [offset, pan] = useState([0, 0]);
  const moving = useRef(-1);
  // Heading handle being dragged: waypoint index, -2 for the start pose, -1 for none.
  const turning = useRef(-1);
  const drag = useRef([0, 0, 0, 0]);
  const s = info.project.season,
    [l, w] = s.field;
  const view = () => {
    const a = ref.current!,
      scale =
        Math.min((a.clientWidth - 44) / l, (a.clientHeight - 44) / w) * zoom;
    return {
      scale,
      x: (a.clientWidth - l * scale) / 2 + offset[0],
      y: (a.clientHeight + w * scale) / 2 + offset[1],
    };
  };
  useEffect(() => {
    const a = ref.current!,
      ctx = a.getContext("2d")!;
    const styles = pieces(s).map((p, i) => ({
      radius: p.radius,
      tube: p.tube,
      shape: p.shape,
      color: p.color ?? (p.tube ? "#f3f6fa" : pieceColor(i)),
    }));
    frames.current.push(f);
    function draw() {
      const snap = frames.current.sample();
      const { scale, x, y } = view(),
        d = devicePixelRatio;
      if (a.width !== a.clientWidth * d || a.height !== a.clientHeight * d) {
        a.width = a.clientWidth * d;
        a.height = a.clientHeight * d;
      }
      ctx.resetTransform();
      ctx.clearRect(0, 0, a.width, a.height);
      ctx.setTransform(d * scale, 0, 0, -d * scale, d * x, d * y);
      const label = (v: string, x: number, y: number, color = "white") => {
        ctx.save();
        ctx.translate(x, y);
        ctx.scale(1 / scale, -1 / scale);
        ctx.font = "800 12px Archivo, system-ui";
        ctx.textAlign = "center";
        // Keep the whole name on the canvas and readable over whatever is under it.
        const half = ctx.measureText(v).width / 2 + 3,
          px = x * scale + view().x,
          shift = Math.max(half - px, Math.min(0, a.clientWidth - half - px));
        ctx.lineWidth = 3;
        ctx.lineJoin = "round";
        ctx.strokeStyle = "#1B1C1BCC";
        ctx.strokeText(v, shift, 4);
        ctx.fillStyle = colors.includes(color) ? textColors[colors.indexOf(color)] : color;
        ctx.fillText(v, shift, 4);
        ctx.restore();
      };
      const circle = (
        [x, y]: number[],
        r: number,
        color: string,
        stroke = false,
      ) => {
        ctx.beginPath();
        ctx.arc(x, y, r, 0, 7);
        ctx.fillStyle = color;
        ctx.fill();
        if (stroke) {
          ctx.strokeStyle = color.slice(0, 7);
          ctx.stroke();
        }
      };
      ctx.fillStyle = "#2E312E";
      ctx.fillRect(0, 0, l, w);
      ctx.lineWidth = 2 / scale;
      ctx.strokeStyle = "#7A8078";
      ctx.strokeRect(0, 0, l, w);
      ctx.lineWidth = 1 / scale;
      if (blocks)
        s.blocks.forEach((b, i) => {
          ctx.fillStyle =
            b.side == null
              ? "#4B504B"
              : colors[b.side] + (b.size[2] < 0.02 ? "44" : "dd");
          // A block on a hinged body is drawn where it is now (its plan centre moves as it tips).
          const live = f.snap.blocks?.find((x) => x.index === i)?.position ?? b.center;
          ctx.save();
          ctx.translate(live[0], live[1]);
          ctx.rotate(b.yaw ?? 0);
          ctx.fillRect(
            -b.size[0] / 2,
            -b.size[1] / 2,
            Math.max(b.size[0], 1.5 / scale),
            Math.max(b.size[1], 1.5 / scale),
          );
          ctx.restore();
        });
      if (zones)
        s.targets.forEach((t, i) => {
          const tint = (f.snap.target_active?.[i] ?? f.snap.active[t.side])
            ? colors[t.side]
            : f.snap.grace_remaining[i]
              ? "#F5D63D"
              : "#8D928A";
          if (t.rectangle) {
            const [x, y] = t.rectangle;
            ctx.fillStyle = tint + "66";
            ctx.fillRect(t.center[0] - x / 2, t.center[1] - y / 2, x, y);
          } else if (t.sides) {
            const r = t.radius / Math.cos(Math.PI / t.sides);
            ctx.beginPath();
            for (let j = 0; j < t.sides; j++) {
              const angle = (2 * Math.PI * j) / t.sides;
              ctx.lineTo(
                t.center[0] + r * Math.cos(angle),
                t.center[1] + r * Math.sin(angle),
              );
            }
            ctx.closePath();
            ctx.fillStyle = tint + "66";
            ctx.fill();
            ctx.strokeStyle = tint;
            ctx.stroke();
          } else circle(t.center, t.radius, tint + "66", true);
          label(t.label ?? t.id, t.center[0], t.center[1]);
        });
      if (zones) {
        const names = new Map<string, { name: string; at: number[]; color: string; live: boolean }>();
        for (const t of s.stations ?? []) {
          if (t.socket) {
            circle(t.center, 0.065, colors[t.side]);
            continue;
          }
          circle(t.center, 0.13, colors[t.side]);
          const live = t.phases.includes(s.phases[f.snap.phase].id);
          const name = t.label ?? (t.transfer_to ? t.id : t.kind);
          // Stacked levels share one spot in plan view, and a named group (the bars of one
          // structure) one name: draw the label once, above the group.
          const spot = t.group ? [name, t.side, t.group].join() : [name, t.center[0], t.center[1]].join();
          const mates = t.group ? (s.stations ?? []).filter((o) => !o.socket && o.side === t.side && o.group === t.group && (o.label ?? (o.transfer_to ? o.id : o.kind)) === name) : [t];
          const at = [mates.reduce((sum, o) => sum + o.center[0], 0) / mates.length, Math.max(...mates.map((o) => o.center[1]))];
          if (live || !names.has(spot)) names.set(spot, { name, at: [at[0], at[1] + 0.36], color: live ? "white" : colors[t.side], live });
        }
        // Stations packed closer than their names (a grid of nodes a few centimetres apart)
        // would print over each other: a name that would overlap one already drawn is left
        // out, live ones first. The markers still show every station.
        const { x: ox, y: oy } = view();
        ctx.save();
        ctx.font = "800 12px Archivo, system-ui";
        const taken = [...names.values()]
          .sort((m, n) => Number(n.live) - Number(m.live))
          .map((m) => ({ ...m, box: labelBox(ctx.measureText(m.name).width, m.at[0] * scale + ox, oy - m.at[1] * scale) }));
        ctx.restore();
        const drawn: number[][] = [];
        for (const m of taken) {
          if (drawn.some((b) => overlaps(b, m.box))) continue;
          drawn.push(m.box);
          label(m.name, m.at[0], m.at[1], m.color);
        }
      }
      snap.pieces.forEach((p, i) => {
        if (!p) return;
        const { radius, color, tube, shape } = styles[snap.piece_types?.[i] ?? 0];
        const q = snap.piece_rotations?.[i];
        if (shape) {
          ctx.fillStyle = color;
          for (const outline of footprint(shape, radius, q ?? undefined)) {
            ctx.beginPath();
            outline.forEach(([dx, dy], k) =>
              k ? ctx.lineTo(p[0] + dx, p[1] + dy) : ctx.moveTo(p[0] + dx, p[1] + dy),
            );
            ctx.closePath();
            ctx.fill();
          }
          return;
        }
        if (tube && q) {
          const axis = new T.Vector3(0, 0, tube.length / 2).applyQuaternion(
            new T.Quaternion(...q),
          );
          ctx.save();
          ctx.lineWidth = 2 * radius;
          ctx.strokeStyle = color;
          ctx.beginPath();
          ctx.moveTo(p[0] - axis.x, p[1] - axis.y);
          ctx.lineTo(p[0] + axis.x, p[1] + axis.y);
          ctx.stroke();
          ctx.restore();
          if (Math.abs(axis.z) > tube.length * 0.35) {
            circle(p, radius, color);
            circle(p, tube.bore, "#2E312E");
          }
          return;
        }
        circle(p, radius, color);
        if (p[2] > 0.22) circle(p, radius + p[2] * 0.035, color + "33", true);
      });
      if (tags)
        for (const tag of info.tags?.tags ?? []) {
          const {
            position: [x, y],
            normal: [nx, ny],
          } = tagPose(tag);
          ctx.strokeStyle = "#C9CEC6";
          ctx.beginPath();
          ctx.moveTo(x, y);
          ctx.lineTo(x + 0.22 * nx, y + 0.22 * ny);
          ctx.stroke();
          label(String(tag.ID), x, y, "#C9CEC6");
        }
      if (zones)
        s.sources?.forEach(({ outlet, side }, i) => {
          const g = snap.sources[i];
          const x =
            outlet[0] +
            (outlet[0] < l / 2 ? 1 : -1) * Math.max(0.65, 29 / scale);
          label("HP " + g.remaining, x, outlet[1], colors[side]);
          circle(
            outlet,
            0.105,
            g.blocked
              ? "#F5D63D"
              : g.open && g.remaining && g.enabled
                ? "#FFFFFF"
                : "#8D928A",
          );
        });
      snap.robots.forEach(({ pose }, i) => {
        const r = s.robots[i],
          [a, b] = r.profile.size,
          [x, y] = pose.pos;
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(pose.heading);
        ctx.fillStyle = colors[r.side];
        ctx.beginPath();
        ctx.roundRect(-a / 2, -b / 2, a, b, 0.09);
        ctx.fill();
        ctx.fillStyle = "#1B1C1B";
        ctx.fillRect(-a * 0.36, -b * 0.36, a * 0.72, b * 0.72);
        ctx.fillStyle = "white";
        ctx.fillRect(a / 2 - 0.04, -0.105, 0.09, 0.21);
        const robot = snap.robots[i];
        if (i === selected) {
          ctx.strokeStyle = "white";
          ctx.strokeRect(-a / 2 - 0.06, -b / 2 - 0.06, a + 0.12, b + 0.12);
        }
        ctx.restore();
        label(r.id, x, y);
        if (robot.inventory.length) {
          // On the rear bumper and over the name: a dot half hidden behind the id read as "(B1".
          const back = 0.045 - a / 2;
          circle([x + Math.cos(pose.heading) * back, y + Math.sin(pose.heading) * back], 0.07, robot.transfer_remaining ? "#FFFFFF" : "#F5D63D");
        }
      });
      if (marker) {
        ctx.lineWidth = 3 / scale;
        circle(marker, Math.max(0.2, 11 / scale), "#FFFFFF30", true);
        ctx.lineWidth = 1 / scale;
      }
      const start = draftStart ?? s.robots[selected].start;
      if (draftStart) {
        for (const z of s.start_zones ?? [])
          if (z.side === s.robots[selected].side) {
            ctx.fillStyle = textColors[z.side];
            ctx.fillRect(z.min[0], z.min[1], z.max[0] - z.min[0], z.max[1] - z.min[1]);
          }
        // Ghost of where the robot will start, with its nose marked.
        const [a, b] = s.robots[selected].profile.size;
        ctx.save();
        ctx.translate(start[0], start[1]);
        ctx.rotate(start[2]);
        ctx.strokeStyle = "white";
        ctx.lineWidth = 2 / scale;
        ctx.setLineDash([4 / scale, 3 / scale]);
        ctx.strokeRect(-a / 2, -b / 2, a, b);
        ctx.setLineDash([]);
        ctx.fillStyle = "white";
        ctx.fillRect(a / 2 - 0.04, -0.105, 0.09, 0.21);
        ctx.restore();
        circle([start[0] + (a / 2 + 0.25) * Math.cos(start[2]), start[1] + (a / 2 + 0.25) * Math.sin(start[2])], 0.09, "#FFFFFF");
        ctx.lineWidth = 1 / scale;
      }
      ctx.beginPath();
      ctx.moveTo(start[0], start[1]);
      for (const v of route) ctx.lineTo(v.x, v.y);
      ctx.strokeStyle = "#FFFFFF";
      ctx.setLineDash([6 / scale, 5 / scale]);
      ctx.stroke();
      ctx.setLineDash([]);
      route.forEach(({ x, y, heading }, i) => {
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x + 0.45 * Math.cos(heading), y + 0.45 * Math.sin(heading));
        ctx.strokeStyle = "#FFFFFF";
        ctx.lineWidth = 3 / scale;
        ctx.stroke();
        ctx.lineWidth = 1 / scale;
        circle([x, y], 0.15, "#FFFFFF");
        label(String(i + 1), x, y, "#17171A");
        circle([x + 0.45 * Math.cos(heading), y + 0.45 * Math.sin(heading)], 0.09, "#FFFFFF");
      });
    }
    paint.current = draw;
    if (!f.running) draw();
  });
  // Snapshot polling must not cancel the next display refresh.
  useEffect(() => {
    if (!f.running) {
      const obs = new ResizeObserver(() => paint.current());
      obs.observe(ref.current!);
      return () => obs.disconnect();
    }
    let id = 0;
    const animate = (now: number) => {
      paint.current();
      probe.draw(now, false);
      id = requestAnimationFrame(animate);
    };
    id = requestAnimationFrame(animate);
    return () => cancelAnimationFrame(id);
  }, [f.running]);
  return (
    <canvas
      ref={ref}
      onWheel={(e) =>
        set((v) => Math.max(0.6, Math.min(6, v * Math.exp(-e.deltaY * 0.002))))
      }
      onPointerDown={(e) => {
        const { scale, x, y } = view();
        const near = (px: number, py: number, r: number) =>
          Math.hypot(px * scale + x - e.nativeEvent.offsetX, y - py * scale - e.nativeEvent.offsetY) < r;
        const at = draftStart ?? s.robots[selected].start;
        const tip = (px: number, py: number, h: number, r: number) =>
          near(px + r * Math.cos(h), py + r * Math.sin(h), 12);
        // Heading handles win over the points they hang off.
        turning.current = turn
          ? draftStart && tip(at[0], at[1], at[2], s.robots[selected].profile.size[0] / 2 + 0.25)
            ? -2
            : route.findIndex((w) => tip(w.x, w.y, w.heading, 0.45))
          : -1;
        if (turning.current !== -1) {
          moving.current = -1;
          drag.current = [e.clientX, e.clientY, ...offset];
          if (e.isTrusted) e.currentTarget.setPointerCapture(e.pointerId);
          return;
        }
        moving.current = move ? route.findIndex((w) => near(w.x, w.y, 13)) : -1;
        // -2 marks the start pose; points on top of the robot win.
        if (move && draftStart && moving.current < 0 && near(at[0], at[1], (Math.max(...s.robots[selected].profile.size.slice(0, 2)) / 2) * scale))
          moving.current = -2;
        drag.current = [e.clientX, e.clientY, ...offset];
        if (e.isTrusted) e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        if (e.buttons && turn && turning.current !== -1) {
          const { scale, x, y } = view();
          const a = (e.nativeEvent.offsetX - x) / scale,
            b = (y - e.nativeEvent.offsetY) / scale;
          const [cx, cy] = turning.current === -2 ? (draftStart ?? s.robots[selected].start) : [route[turning.current].x, route[turning.current].y];
          turn(turning.current, +Math.atan2(b - cy, a - cx).toFixed(3));
          return;
        }
        if (e.buttons && move && moving.current !== -1) {
          const { scale, x, y } = view();
          const a = (e.nativeEvent.offsetX - x) / scale,
            b = (y - e.nativeEvent.offsetY) / scale;
          if (a >= 0 && a <= l && b >= 0 && b <= w)
            move(moving.current, +a.toFixed(3), +b.toFixed(3));
          return;
        }
        if (e.buttons) {
          const [x, y, a, b] = drag.current;
          pan([a + e.clientX - x, b + e.clientY - y]);
        }
      }}
      onPointerUp={(e) => {
        if (
          e.button ||
          moving.current !== -1 ||
          turning.current !== -1 ||
          !add ||
          Math.hypot(e.clientX - drag.current[0], e.clientY - drag.current[1]) >
            4
        )
          return;
        const { scale, x, y } = view();
        const [a, b] = inverse(
          [e.nativeEvent.offsetX - x, e.nativeEvent.offsetY - y + w * scale],
          w,
          scale,
        );
        if (a >= 0 && a <= l && b >= 0 && b <= w)
          add(+a.toFixed(3), +b.toFixed(3));
      }}
    />
  );
}
/** Triangles all CAD robots on the field may use together. More than this drops their smallest parts. */
const CAD_TRIANGLES = 3_000_000;
export function Perspective(props: Props) {
  const refresh = useRef<() => void>(() => {});
  const host = useRef<HTMLDivElement>(null),
    latest = useRef(props);
  latest.current = props;
  const { info } = props;
  useEffect(() => {
    const div = host.current!,
      s = info.project.season,
      [l, w] = s.field;
    let renderer: T.WebGLRenderer;
    try {
      renderer = new T.WebGLRenderer({
        antialias: true,
        preserveDrawingBuffer: true,
      });
    } catch {
      props.onError("3D needs WebGL, which this computer isn't offering right now. Showing 2D instead.");
      props.no3d?.();
      return;
    }
    renderer.debug.onShaderError = (gl, program, vs, fs) =>
      props.onError(
        [
          gl.getProgramInfoLog(program),
          gl.getShaderInfoLog(vs),
          gl.getShaderInfoLog(fs),
        ].join(" "),
      );
    renderer.setPixelRatio(Math.min(2, devicePixelRatio));
    div.append(renderer.domElement);
    const world = new T.Scene();
    world.background = new T.Color("#1E201E");
    const cam = new T.PerspectiveCamera(42, 1, 0.02, 200);
    const mounted = new T.PerspectiveCamera(72, 1, 0.02, 200);
    cam.position.set(l * 0.55, l * 0.72, l * 0.56);
    const ctl = new OrbitControls(cam, renderer.domElement);
    ctl.target.set(...scene([l / 2, w / 2, 0]));
    ctl.update();
    const root = new T.Group();
    root.rotation.x = -Math.PI / 2;
    world.add(root);
    const lamp = new T.DirectionalLight("#fff6de", 2);
    lamp.position.set(3, 10, 6);
    world.add(lamp, new T.HemisphereLight("#ffffff", "#7799aa", 1.7));
    const object = (
      geom: T.BufferGeometry,
      color: string,
      at: XYZ,
      parent: T.Object3D = root,
    ) => {
      const m = new T.Mesh(geom, new T.MeshStandardMaterial({ color }));
      m.position.set(...at);
      parent.add(m);
      return m;
    };
    const box = (size: XYZ, c: string, at: XYZ, parent?: T.Object3D) =>
      object(new T.BoxGeometry(...size), c, at, parent);
    box([l, w, 0.06], "#2E312E", [l / 2, w / 2, -0.033]);
    const collisionLayer = new T.Group(),
      goalLayer = new T.Group(),
      tagLayer = new T.Group(),
      cadLayer = new T.Group();
    root.add(collisionLayer, goalLayer, tagLayer, cadLayer);
    const height = s.perimeter_height;
    if (height) {
      for (const x of [-0.05, l + 0.05])
        box([0.1, w, height], "#5F645E", [x, w / 2, height / 2], collisionLayer);
      for (const y of [-0.05, w + 0.05])
        box([l, 0.1, height], "#5F645E", [l / 2, y, height / 2], collisionLayer);
    }
    // Blocks on a hinged or sliding body move: their meshes, by season index, follow snapshot.blocks.
    const moving = new Map<number, T.Mesh>();
    s.blocks.forEach((b, i) => {
      const m = box(b.size, b.side == null ? "#5F645E" : colors[b.side], b.center, collisionLayer);
      m.rotation.set(0, b.pitch, b.yaw ?? 0, "ZYX");
      if (b.hinge || b.slide || b.part_of) moving.set(i, m);
    });
    for (const t of s.stations ?? []) {
      if (t.socket?.peg_radius) {
        const { yaw, tilt, peg_radius: r } = t.socket;
        object(
          new T.CylinderGeometry(r, r, 0.35, 12).rotateX(Math.PI / 2),
          colors[t.side],
          t.center,
          goalLayer,
        ).rotation.set(0, tilt, yaw, "ZYX");
        continue;
      }
      object(
        new T.TorusGeometry(0.12, 0.02, 8, 24),
        colors[t.side],
        t.center,
        goalLayer,
      );
    }
    // Human-player markers stand outside the nearest wall and face the field.
    const indicators = (s.sources ?? []).map(({ outlet, side }) => {
      const g = new T.Group();
      const stand = humanPlayerStand(s.field, outlet);
      g.position.set(stand.at[0], stand.at[1], outlet[2]);
      g.rotation.z = stand.yaw;
      goalLayer.add(g);
      const z = outlet[2];
      const shirt = colors[side];
      object(
        new T.SphereGeometry(0.14, 16, 12),
        "#dce5ed",
        [-0.96, 0, 1.62 - z],
        g,
      );
      box([0.28, 0.43, 0.57], shirt, [-0.96, 0, 1.17 - z], g);
      for (const sign of [-1, 1]) {
        box([0.17, 0.15, 0.91], "#455569", [-0.96, 0.11 * sign, 0.455 - z], g);
        box(
          [0.52, 0.12, 0.13],
          shirt,
          [-0.74, 0.24 * sign, 1.18 - z],
          g,
        ).rotation.y = 0.48;
      }
      box([0.7, 0.64, 0.045], "#99abba", [-0.44, 0, -0.03], g).rotation.y =
        0.26;
      return box([0.04, 0.66, 0.08], "#FFFFFF", [-0.13, 0, 0.07], g);
    });
    function frame([x, y]: [number, number]) {
      const path = new T.CurvePath<T.Vector3>();
      const corners = [
        [-x, -y],
        [x, -y],
        [x, y],
        [-x, y],
      ].map(([a, b]) => new T.Vector3(a / 2, b / 2, 0));
      corners.forEach((c, i) =>
        path.add(new T.LineCurve3(c, corners[(i + 1) % 4])),
      );
      return new T.TubeGeometry(path, 64, 0.035, 8, true);
    }
    const rims = s.targets.map((t) =>
      object(
        t.rectangle
          ? frame(t.rectangle)
          : new T.TorusGeometry(
              t.sides ? t.radius / Math.cos(Math.PI / t.sides) : t.radius,
              0.035,
              8,
              t.sides ?? 48,
            ),
        colors[t.side],
        t.center,
        goalLayer,
      ),
    );
    for (const tag of info.tags?.tags ?? []) {
      const { position, rotation } = tagPose(tag);
      const g = new T.Group();
      tagLayer.add(g);
      g.position.set(...position);
      g.quaternion.copy(rotation);
      box([0.02, 0.206, 0.206], "#E8EAE4", [0, 0, 0], g);
      box([0.2, 0.025, 0.025], "white", [0.1, 0, 0], g);
      const c = document.createElement("canvas");
      c.width = c.height = 96;
      const ctx = c.getContext("2d")!;
      ctx.fillStyle = "#1B1C1B";
      ctx.fillRect(0, 0, 96, 96);
      ctx.fillStyle = "#E8EAE4";
      ctx.font = "bold 66px system-ui";
      ctx.textAlign = "center";
      ctx.fillText(String(tag.ID), 48, 72);
      const sprite = new T.Sprite(
        new T.SpriteMaterial({ map: new T.CanvasTexture(c) }),
      );
      sprite.scale.setScalar(0.26);
      sprite.position.z = 0.25;
      g.add(sprite);
    }
    const cadRobots = s.robots.filter((r) => r.cad);
    keepMeshes(cadRobots.map((r) => r.cad!.id));
    const cadModel = models();
    const robots = s.robots.map((r) => {
      const g = new T.Group();
      root.add(g);
      const [a, b, c] = r.profile.size;
      let drawn: CadRobot | undefined;
      if (r.cad) {
        drawn = cadRobot(r, r.cad, colors[r.side], CAD_TRIANGLES / cadRobots.length, cadModel, () => {
          dirty = true;
          refresh.current();
        });
        g.add(drawn.group);
      } else {
        const stored = fitting(s.id, r.id);
        g.add(blockRobot(r, colors[r.side], identify(toSpec(r, stored.wheel), stored.parts)));
      }
      const ring = object(
        new T.TorusGeometry(a * 0.8, 0.015, 6, 40),
        "#FFFFFF",
        [0, 0, 0.01 - c / 2],
        g,
      );
      const load = object(
        new T.SphereGeometry(0.105, 12, 8),
        "#ffbe4b",
        [0, 0, c / 2 + 0.08],
        g,
      );
      // Pick-and-place robots get a visible elevator: fixed outer stage, extending inner stage, carriage.
      // Climb-only seasons (REBUILT) give robots an arm for climbing; no lift to draw there.
      const placing = (s.stations ?? []).some((t) => t.kind === "Place");
      const arm = placing && r.arm && (r.equipment?.place ?? true) ? r.arm : null;
      let lift;
      if (arm && drawn) {
        // The CAD's own elevator or arm moves; only the height to reach is tracked here.
        const stow = Math.min(0, arm.height),
          top = Math.max(stow + 0.01, arm.height);
        lift = { x: 0, stow, top, inner: [], carriage: null, z: stow, speed: (top - stow) / Math.max(0.1, arm.ticks / 100) };
      } else if (arm) {
        const x = a * 0.3,
          stow = c / 2 + 0.08,
          top = Math.max(stow, arm.height),
          stage = Math.max(0.3, (top - c / 2) / 2 + 0.1);
        for (const y of [-b * 0.3, b * 0.3])
          box([0.045, 0.045, stage + .7 * c], "#8C959C", [x, y, .15 * c + stage / 2], g);
        const inner = [-b * 0.24, b * 0.24].map((y) =>
          box([0.032, 0.032, 1], "#B8C0C6", [x, y, c / 2], g),
        );
        const carriage = box([0.12, b * 0.62, 0.06], "#D8DCDF", [x + 0.05, 0, stow], g);
        lift = { x, stow, top, inner, carriage, z: stow, speed: (top - stow) / Math.max(0.1, arm.ticks / 100) };
        load.position.set(x + 0.14, 0, stow + 0.06);
      }
      return { g, ring, load, original: load.geometry, lift, drawn, turned: undefined as number | undefined };
    });
    let lastLift = performance.now();
    const styles = pieces(s).map((p, i) => {
      const color = new T.Color(p.color ?? (p.tube ? "#f3f6fa" : pieceColor(i)));
      if (p.shape) {
        const mesh = new T.InstancedMesh(
          shapeGeometry(p.shape, p.radius),
          new T.MeshStandardMaterial({ color, flatShading: !("Frustum" in p.shape) }),
          1500,
        );
        mesh.frustumCulled = false;
        root.add(mesh);
        return { radius: p.radius, color, mesh };
      }
      if (!p.tube) return { radius: p.radius, color };
      const { length, bore } = p.tube;
      const shape = new T.Shape(),
        hole = new T.Path();
      shape.absarc(0, 0, p.radius, 0, 2 * Math.PI, false);
      hole.absarc(0, 0, bore, 0, 2 * Math.PI, true);
      shape.holes.push(hole);
      const geometry = new T.ExtrudeGeometry(shape, {
        depth: length,
        bevelEnabled: false,
        curveSegments: 12,
      }).translate(0, 0, -length / 2);
      const mesh = new T.InstancedMesh(
        geometry,
        new T.MeshStandardMaterial({ color }),
        1500,
      );
      mesh.frustumCulled = false;
      root.add(mesh);
      return { radius: p.radius, color, mesh };
    });
    const balls = new T.InstancedMesh(
      new T.SphereGeometry(1, 12, 8),
      new T.MeshStandardMaterial(),
      1500,
    );
    balls.frustumCulled = false;
    root.add(balls);
    let disposed = false;
    let cadRequested = false,
      cadFailed = false;
    function loadCad() {
      cadRequested = true;
      Promise.all([
        ...[false, true].map((indices) => invoke<ArrayBuffer>("mesh", { indices })),
        // Older builds and packages converted without color leave the mesh one gray.
        invoke<[number, string | null][]>("mesh_tints").catch(() => []),
      ])
        .then(([v, i, tints]) => {
          if (disposed) return;
          const geo = new T.BufferGeometry(),
            positions = new Float32Array(v as ArrayBuffer),
            index = new Uint32Array(i as ArrayBuffer),
            tinted = cadColors(positions.length / 3, index, tints as [number, string | null][]);
          geo.setAttribute("position", new T.BufferAttribute(positions, 3));
          if (tinted) geo.setAttribute("color", new T.BufferAttribute(tinted, 3));
          geo.setIndex(new T.BufferAttribute(index, 1));
          const m = object(geo, tinted ? "#ffffff" : "#7c8997", s.cad_offset, cadLayer);
          m.material.vertexColors = !!tinted;
          m.material.flatShading = true;
          m.material.side = T.DoubleSide;
          m.rotation.set(...s.cad_rotation);
          dirty = true;
          refresh.current();
        })
        .catch((e) => {
          cadFailed = true;
          if (!disposed) props.onError(String(e));
        });
    }
    const fit = () => {
      renderer.setSize(div.clientWidth, div.clientHeight);
      cam.aspect = div.clientWidth / Math.max(1, div.clientHeight);
      cam.updateProjectionMatrix();
      mounted.aspect = cam.aspect;
      mounted.updateProjectionMatrix();
      dirty = true;
    };
    const resize = new ResizeObserver(() => {
      fit();
      refresh.current();
    });
    resize.observe(div);
    const marker = new T.Mesh(
      new T.TorusGeometry(0.24, 0.022, 8, 40),
      new T.MeshBasicMaterial({ color: "#FFFFFF", depthTest: false }),
    );
    marker.renderOrder = 100;
    root.add(marker);
    const matrix = new T.Matrix4();
    let dirty = true;
    ctl.addEventListener("change", () => (dirty = true));
    let previous: Props | undefined;
    let drawnFrame: Frame | undefined;
    const frames = new DisplayFrames();
    const follow = new FollowCamera();
    let lifting = false;
    const wall = new T.Plane();
    const cut = [wall];
    const draw = (now?: number) => {
      const p = latest.current;
      // The poll hands frames over directly; React hears of them less often.
      const direct = p.live?.current;
      const newest = direct?.epoch === info.epoch ? direct : p.f;
      if (!dirty && previous === p && drawnFrame === newest && !newest.running && !follow.moving && !lifting) return;
      drawnFrame = newest;
      dirty = false;
      previous = p;
      tagLayer.visible = p.tags;
      collisionLayer.visible = p.blocks;
      goalLayer.visible = p.zones;
      cadLayer.visible = p.cad;
      // With the CAD drawn, colliders become a ghost over it: still checkable, no longer the field.
      const ghost = p.cad && cadLayer.children.length > 0;
      if (collisionLayer.userData.ghost !== ghost) {
        collisionLayer.userData.ghost = ghost;
        collisionLayer.traverse((o) => {
          const m = (o as T.Mesh).material as T.MeshStandardMaterial | undefined;
          if (!m) return;
          m.transparent = ghost;
          m.opacity = ghost ? 0.16 : 1;
          m.depthWrite = !ghost;
          m.needsUpdate = true;
        });
      }
      if (p.cad && !cadRequested) loadCad();
      if (!p.cad && cadFailed) {
        cadRequested = false;
        cadFailed = false;
      }
      marker.visible = !!p.marker;
      if (p.marker) marker.position.set(...p.marker);
      frames.push(newest);
      const snap = frames.sample();
      const view = follow.sample(
        p.camera,
        cameraView(p.camera, s, snap.robots, mounted.aspect),
        performance.now(),
      );
      // Cut away the near alliance wall when tracking from outside the field.
      if (view?.wall !== undefined) {
        const sign = view.wall === 0 ? 1 : -1;
        wall.normal.set(sign, 0, 0);
        wall.constant = -sign * view.wall - 0.035;
        renderer.clippingPlanes = cut;
      } else if (renderer.clippingPlanes.length) renderer.clippingPlanes = [];
      ctl.enabled = !view;
      if (view) {
        if (mounted.fov !== (view.fov ?? 72)) {
          mounted.fov = view.fov ?? 72;
          mounted.updateProjectionMatrix();
        }
        mounted.position.set(...scene(view.eye));
        mounted.lookAt(...scene(view.target));
      }
      const t = performance.now(),
        dt = Math.min(0.1, (t - lastLift) / 1000);
      lastLift = t;
      lifting = false;
      robots.forEach((shown, i) => {
        const { g, ring, load, original, lift, drawn } = shown;
        const slot = snap.robots[i];
        if (lift) {
          // Raise to the engaged station, or to the driver's chosen level while holding a piece.
          const station = slot.station
            ? s.stations?.find((x) => x.id === slot.station)
            : i === p.info.project.human && p.level != null && slot.inventory.length
              ? s.stations?.[p.level]
              : undefined;
          const want = station
            ? Math.min(lift.top, Math.max(lift.stow, station.center[2] - slot.pose.pos[2]))
            : lift.stow;
          const step = lift.speed * dt;
          lift.z = Math.abs(want - lift.z) <= step ? want : lift.z + Math.sign(want - lift.z) * step;
          lifting ||= lift.z !== want;
          if (lift.carriage) {
            lift.carriage.position.z = lift.z;
            for (const m of lift.inner) {
              const h = Math.max(0.01, lift.z - lift.stow + 0.1);
              m.scale.z = h;
              m.position.z = lift.stow - 0.1 + h / 2;
            }
            load.position.z = lift.z + 0.06;
          }
        }
        if (drawn) {
          const { heading, vel } = slot.pose;
          const turn = shown.turned === undefined || dt <= 0 ? 0 : heading - shown.turned;
          shown.turned = heading;
          const [cos, sin] = [Math.cos(heading), Math.sin(heading)];
          const climbing = !!slot.station && s.stations?.find((x) => x.id === slot.station)?.kind === "Climb";
          const moving = drawn.step(
            {
              velocity: newest.running ? [vel[0] * cos + vel[1] * sin, vel[1] * cos - vel[0] * sin] : [0, 0],
              turning: newest.running && dt > 0 ? Math.max(-12, Math.min(12, Math.atan2(Math.sin(turn), Math.cos(turn)) / dt)) : 0,
              running: newest.running,
              intaking: newest.running && slot.pickup_remaining > 0,
              feeding: newest.running && slot.transfer_remaining > 0,
              shooting: newest.running && slot.fire_remaining > 0,
              lift: lift && !climbing ? (lift.z - lift.stow) / (lift.top - lift.stow) : 0,
              climb: climbing ? 1 : 0,
            },
            dt,
            slot.moving,
          );
          lifting ||= moving;
        }
        load.visible = slot.inventory.length > 0;
        const style = styles[snap.piece_types?.[slot.inventory[0]] ?? 0];
        load.geometry = style.mesh?.geometry ?? original;
        load.material.color.copy(style.color);
        if (slot.transfer_remaining) load.material.color.set("#FFFFFF");
        g.visible = view?.hide !== i;
        const { pose } = snap.robots[i];
        g.position.set(...pose.pos);
        g.quaternion.set(...pose.rotation);
        ring.visible = i === p.selected;
      });
      indicators.forEach((bar, i) => {
        const g = snap.sources[i];
        bar.material.color.set(
          g.blocked
            ? "#ffbe4b"
            : g.open && g.remaining && g.enabled
              ? "#FFFFFF"
              : "#89939a",
        );
      });
      rims.forEach((r, i) => {
        const side = s.targets[i].side;
        r.material.color.set(
          (snap.target_active?.[i] ?? snap.active[side])
            ? colors[side]
            : snap.grace_remaining[i]
              ? "#ffd078"
              : "#777777",
        );
      });
      for (const { index, position, rotation } of snap.blocks ?? []) {
        const m = moving.get(index);
        if (!m) continue;
        m.position.set(...position);
        m.quaternion.set(...rotation);
      }
      let n = 0;
      for (const { mesh } of styles) if (mesh) mesh.count = 0;
      const squashed = new Map(snap.deformed);
      snap.pieces.forEach((pos, i) => {
        if (!pos) return;
        const { radius, color, mesh } = styles[snap.piece_types?.[i] ?? 0];
        if (mesh) {
          mesh.setMatrixAt(mesh.count++, pieceMatrix(pos, snap.piece_rotations?.[i], squashed.get(i), 1, matrix));
          return;
        }
        balls.setColorAt(n, color);
        balls.setMatrixAt(n++, pieceMatrix(pos, null, squashed.get(i), radius, matrix));
      });
      for (const { mesh } of styles)
        if (mesh) mesh.instanceMatrix.needsUpdate = true;
      if (balls.instanceColor) balls.instanceColor.needsUpdate = true;
      balls.count = n;
      balls.instanceMatrix.needsUpdate = true;
      try {
        renderer.render(world, view ? mounted : cam);
        if (renderer.domElement.dataset.camera !== p.camera) {
          renderer.domElement.dataset.camera = p.camera;
          renderer.domElement.dataset.rendered = "true";
        }
        if (now !== undefined)
          probe.draw(
            now,
            true,
            cadLayer.visible && cadLayer.children.length > 0,
          );
      } catch (e) {
        renderer.setAnimationLoop(null);
        props.onError(String(e));
      }
    };
    fit();
    refresh.current = () => draw();
    renderer.setAnimationLoop(draw);
    return () => {
      disposed = true;
      refresh.current = () => {};
      resize.disconnect();
      renderer.setAnimationLoop(null);
      ctl.dispose();
      for (const { drawn } of robots) drawn?.drop();
      world.traverse((m) => {
        if (m instanceof T.Mesh || m instanceof T.Sprite) {
          m.geometry.dispose();
          m.material.map?.dispose();
          m.material.dispose();
        }
      });
      balls.dispose();
      renderer.dispose();
      renderer.domElement.remove();
    };
  }, [info.epoch]);
  // Apply view changes even when the WebView pauses animation callbacks.
  useEffect(
    () => refresh.current(),
    [
      info.epoch,
      props.camera,
      props.tags,
      props.blocks,
      props.zones,
      props.cad,
      props.f.running,
    ],
  );
  return <div className="viewport" ref={host} />;
}
