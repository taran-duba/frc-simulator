/** The imported robot in 3D: orbit it, click parts, and see what is front, what moves and what it hits. */
import { useEffect, useRef, useState } from "react";
import * as T from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Assembly, Derived, Setup } from "./cad";
import { loadMesh, partColors, pickIndices, pickPart, placed, standing, turned, type RawMesh } from "./cadMesh";
import { solidsGeometry } from "./cadRobot";
import { ignoredParts } from "./cadSetup";
import { trouble } from "./cadText";
import type { XYZ } from "./geometry";

export type Side = "corner" | "front" | "left" | "top";
export type Layers = { simple: boolean; footprint: boolean; joints: boolean; leftOut: boolean };
type Props = {
  assembly: Assembly;
  setup: Setup;
  derived: Derived | null;
  /** Highlighted parts. */
  selected: ReadonlySet<number>;
  /** The joint being looked at, drawn with its axis. */
  joint: number | null;
  layers: Layers;
  side: Side;
  /** Changes when the view should fit the robot again. */
  fit: number;
  pick: (part: number | null, add: boolean) => void;
};
const yellow = "#f5d63d",
  blue = "#8db4f0";

function sign(text: string) {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 64;
  const x = c.getContext("2d")!;
  x.fillStyle = "#ffffff";
  x.font = "800 46px Archivo, system-ui, sans-serif";
  x.textAlign = "center";
  x.textBaseline = "middle";
  x.fillText(text, 128, 34);
  const s = new T.Sprite(new T.SpriteMaterial({ map: new T.CanvasTexture(c), depthTest: false }));
  s.scale.set(0.28, 0.07, 1);
  return s;
}
/** A two-way arrow along an axis, or a turning arrow around it. */
function motionArrow(kind: "Revolute" | "Slider", length: number, color: string) {
  const g = new T.Group(),
    paint = new T.MeshBasicMaterial({ color, depthTest: false, transparent: true });
  const add = (geo: T.BufferGeometry) => {
    const m = new T.Mesh(geo, paint);
    m.renderOrder = 20;
    g.add(m);
    return m;
  };
  const r = length * 0.018;
  add(new T.CylinderGeometry(r, r, length, 8).rotateX(Math.PI / 2));
  if (kind === "Slider")
    for (const s of [-1, 1]) add(new T.ConeGeometry(r * 3.5, r * 9, 12).rotateX((s * Math.PI) / 2).translate(0, 0, (s * length) / 2));
  else {
    const ring = length * 0.22;
    add(new T.TorusGeometry(ring, r, 6, 32, Math.PI * 1.5));
    add(new T.ConeGeometry(r * 3.5, r * 9, 12)).position.set(0, -ring, 0);
    g.children[2].rotation.z = -Math.PI / 2;
  }
  return g;
}
function clear(g: T.Object3D) {
  g.traverse((m) => {
    if (m instanceof T.Sprite) (m.material.map?.dispose(), m.material.dispose());
    else if (m instanceof T.Mesh || m instanceof T.LineSegments) (m.geometry.dispose(), (m.material as T.Material).dispose());
  });
  g.clear();
}

/** Everything drawn, behind plain calls, so React only says what changed. */
function stage(div: HTMLDivElement, a: Assembly, mesh: RawMesh, onPick: (part: number | null, add: boolean) => void) {
  const renderer = new T.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
  renderer.setPixelRatio(Math.min(2, devicePixelRatio));
  div.append(renderer.domElement);
  const world = new T.Scene();
  world.background = new T.Color("#1E201E");
  const root = new T.Group();
  root.rotation.x = -Math.PI / 2;
  const sun = new T.DirectionalLight("#fff6de", 2.2);
  sun.position.set(3, 8, 5);
  world.add(root, sun, new T.HemisphereLight("#ffffff", "#77868f", 1.9));
  const floor = new T.Mesh(new T.CircleGeometry(1, 64), new T.MeshStandardMaterial({ color: "#2E312E" }));
  floor.position.z = -0.002;
  /** The CAD's own frame, and things measured from the robot's middle on the floor. */
  const cad = new T.Group(),
    marks = new T.Group(),
    arrows = new T.Group(),
    solids = new T.Group();
  cad.matrixAutoUpdate = false;
  root.add(floor, cad, marks, solids);
  cad.add(arrows);

  const position = new T.BufferAttribute(mesh.positions, 3);
  const body = new T.BufferGeometry();
  body.setAttribute("position", position);
  body.setAttribute("color", new T.BufferAttribute(partColors(mesh.positions.length / 3, mesh.indices, a.parts), 4, true));
  // One index buffer for good: hiding parts rewrites it in place and shortens the drawn range.
  const index = new T.BufferAttribute(new Uint32Array(mesh.indices), 1);
  body.setIndex(index);
  const model = new T.Mesh(body, new T.MeshStandardMaterial({ vertexColors: true, flatShading: true, side: T.DoubleSide }));
  model.frustumCulled = false;
  cad.add(model);
  const glow = [
    new T.Mesh(new T.BufferGeometry(), new T.MeshStandardMaterial({ color: yellow, emissive: yellow, emissiveIntensity: 0.25, flatShading: true, side: T.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 })),
    // The same parts again, faint and through everything, so a part inside the robot can be found.
    new T.Mesh(new T.BufferGeometry(), new T.MeshBasicMaterial({ color: yellow, transparent: true, opacity: 0.28, depthTest: false, side: T.DoubleSide })),
  ];
  for (const g of glow) {
    g.frustumCulled = false;
    g.visible = false;
    cad.add(g);
  }
  glow[1].renderOrder = 10;

  const cam = new T.PerspectiveCamera(36, 1, 0.01, 100);
  const ctl = new OrbitControls(cam, renderer.domElement);
  ctl.maxDistance = 20;
  let dirty = true;
  ctl.addEventListener("change", () => (dirty = true));
  const size = () => {
    renderer.setSize(div.clientWidth, div.clientHeight);
    cam.aspect = div.clientWidth / Math.max(1, div.clientHeight);
    cam.updateProjectionMatrix();
    renderer.render(world, cam);
  };
  size();
  const resize = new ResizeObserver(size);
  resize.observe(div);
  let hidden = new Set<number>();
  let down: [number, number] | null = null;
  const canvas = renderer.domElement;
  const press = (e: PointerEvent) => (down = e.button === 0 ? [e.clientX, e.clientY] : null);
  const release = (e: PointerEvent) => {
    if (!down || Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
    down = null;
    if (!model.visible) return;
    const r = canvas.getBoundingClientRect();
    const ray = new T.Raycaster();
    ray.setFromCamera(new T.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2), cam);
    cad.updateWorldMatrix(true, false);
    const local = ray.ray.applyMatrix4(cad.matrixWorld.clone().invert());
    onPick(pickPart(mesh, a.parts, local.origin.toArray() as XYZ, local.direction.normalize().toArray() as XYZ, (i) => hidden.has(i)), e.shiftKey || e.metaKey || e.ctrlKey);
  };
  canvas.addEventListener("pointerdown", press);
  canvas.addEventListener("pointerup", release);
  renderer.setAnimationLoop(() => {
    if (!dirty) return;
    dirty = false;
    renderer.render(world, cam);
  });

  let facing: T.Quaternion | null = null;
  let height = 0.6,
    reach = 0.8,
    nose = 1.2;
  return {
    /** Stands the robot up. When only the front moved, the camera goes round with it: the robot stays put on screen and the arrow moves. */
    place(setup: Setup, derived: Derived | null) {
      const q = turned(setup);
      const ok = derived && new T.Quaternion(...derived.cad.placement.rotation).angleTo(q) < 0.02;
      const dims = ok ? (derived.findings.find((f) => f.field === "/profile/size")?.value as XYZ) : null;
      const p = ok && dims ? derived.cad.placement : standing(setup, a.bounds);
      const lift = ok && dims ? dims[2] / 2 : 0;
      cad.matrix.copy(placed({ rotation: p.rotation, position: [p.position[0], p.position[1], p.position[2] + lift] }));
      cad.matrixWorldNeedsUpdate = true;
      if (facing && !facing.equals(q)) {
        const turn = q.clone().multiply(facing.clone().invert());
        const up = new T.Vector3(0, 0, 1).applyQuaternion(turn);
        if (up.z > 0.99) {
          const yaw = 2 * Math.atan2(turn.z, turn.w);
          cam.position.sub(ctl.target).applyAxisAngle(new T.Vector3(0, 1, 0), yaw).add(ctl.target);
          ctl.update();
        }
      }
      facing = q;
      clear(marks);
      clear(solids);
      const box = new T.Box3(new T.Vector3(...a.bounds[0]), new T.Vector3(...a.bounds[1])).applyMatrix4(cad.matrix);
      height = box.max.z;
      const [l, w, h] = dims ?? [box.max.x - box.min.x, box.max.y - box.min.y, box.max.z];
      reach = Math.max(l, w, box.max.x * 2, box.max.y * 2) / 2;
      floor.scale.setScalar(reach * 9);
      if (dims) {
        const wire = new T.LineSegments(new T.EdgesGeometry(new T.BoxGeometry(l, w, h)), new T.LineBasicMaterial({ color: blue }));
        wire.position.z = h / 2;
        marks.add(wire);
      }
      const paint = new T.MeshBasicMaterial({ color: "#FFFFFF" });
      const front = Math.max(l / 2, box.max.x);
      nose = front + 0.6;
      const shaft = new T.Mesh(new T.BoxGeometry(0.16, 0.035, 0.004), paint);
      shaft.position.set(front + 0.14, 0, 0.004);
      const tip = new T.Mesh(new T.CircleGeometry(0.06, 3), paint);
      tip.position.set(front + 0.25, 0, 0.005);
      const word = sign("FRONT");
      word.position.set(front + 0.47, 0, 0.03);
      marks.add(shaft, tip, word);
      if (ok && dims) {
        const base = new T.Mesh(new T.BoxGeometry(l, w, derived.cad.base), new T.MeshStandardMaterial({ color: "#5F7FA8" }));
        base.position.z = derived.cad.base / 2;
        solids.add(base);
        const shape = solidsGeometry(derived.cad.solids);
        if (shape) {
          const m = new T.Mesh(shape, new T.MeshStandardMaterial({ color: "#C9CFD4", flatShading: true, side: T.DoubleSide }));
          m.position.z = dims[2] / 2;
          solids.add(m);
        }
      }
      dirty = true;
    },
    show(layers: Layers, left: Set<number>) {
      const next = layers.leftOut ? new Set<number>() : left;
      if (next.size !== hidden.size || [...next].some((i) => !hidden.has(i))) {
        const kept = a.parts.flatMap((_, i) => (next.has(i) ? [] : [i]));
        const list = pickIndices(mesh.indices, a.parts, kept);
        (index.array as Uint32Array).set(list);
        body.setDrawRange(0, list.length);
        index.needsUpdate = true;
      }
      hidden = next;
      const simple = layers.simple && solids.children.length > 0;
      model.visible = !simple;
      solids.visible = simple;
      marks.visible = layers.footprint;
      dirty = true;
    },
    glow(ids: ReadonlySet<number>) {
      // A shared position attribute would be freed with the old geometry, so only the index changes.
      const list = pickIndices(mesh.indices, a.parts, ids);
      for (const g of glow) {
        const old = g.geometry;
        g.geometry = new T.BufferGeometry();
        g.geometry.setIndex(new T.BufferAttribute(list, 1));
        g.geometry.setAttribute("position", position);
        g.visible = list.length > 0;
        old.deleteAttribute("position");
        old.dispose();
      }
      dirty = true;
    },
    joints(setup: Setup, active: number | null, all: boolean) {
      clear(arrows);
      setup.joints.forEach((j, i) => {
        if (i !== active && !all) return;
        const g = motionArrow(j.kind, i === active ? 0.42 : 0.2, i === active ? yellow : blue);
        g.position.set(...j.origin);
        g.quaternion.setFromUnitVectors(new T.Vector3(0, 0, 1), new T.Vector3(...j.axis).normalize());
        arrows.add(g);
      });
      dirty = true;
    },
    look(side: Side) {
      // The robot and the arrow in front of it both fit; the arrow sits off to one side of the middle.
      const long = (nose + reach) / 2,
        ahead = (nose - reach) / 2;
      const across = side === "front" ? reach * 2 : long * 2;
      const far = Math.max(height * 1.6, side === "top" ? reach * 3.4 : 0, across / Math.max(0.6, cam.aspect * 0.68)) / (2 * Math.tan((cam.fov * Math.PI) / 360)) + (side === "corner" ? 0.25 : reach);
      const to: Record<Side, XYZ> = { corner: [0.72, 0.5, -0.62], front: [1, 0.12, 0], left: [0, 0.12, -1], top: [0.001, 1, 0] };
      ctl.target.set(side === "front" ? 0 : ahead * 0.8, side === "top" ? 0 : height * (side === "corner" ? 0.36 : 0.48), 0);
      cam.position.copy(new T.Vector3(...to[side]).normalize().multiplyScalar(far)).add(ctl.target);
      ctl.update();
      dirty = true;
    },
    stop() {
      resize.disconnect();
      renderer.setAnimationLoop(null);
      canvas.removeEventListener("pointerdown", press);
      canvas.removeEventListener("pointerup", release);
      ctl.dispose();
      clear(world);
      renderer.dispose();
      canvas.remove();
    },
  };
}

export function CadView(props: Props) {
  const { assembly, setup, derived, selected, joint, layers, side, fit } = props;
  const host = useRef<HTMLDivElement>(null),
    latest = useRef(props);
  latest.current = props;
  // The drawing itself, not a "ready" flag: a second robot can load so fast that the flag never
  // changes, and the new drawing would then never be told where to look.
  const [view, setView] = useState<ReturnType<typeof stage> | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => {
    let live = true,
      made: ReturnType<typeof stage> | null = null;
    setView(null);
    setFailed(null);
    loadMesh(assembly.id).then(
      (mesh) => {
        if (!live || !host.current) return;
        try {
          made = stage(host.current, assembly, mesh, (part, add) => latest.current.pick(part, add));
          setView(made);
        } catch (e) {
          setFailed(trouble(e).text);
        }
      },
      (e) => live && setFailed(trouble(e).text),
    );
    return () => {
      live = false;
      made?.stop();
    };
  }, [assembly]);
  useEffect(() => view?.place(setup, derived), [view, setup.up, setup.front, derived]);
  useEffect(() => view?.show(layers, ignoredParts(setup)), [view, layers, setup.parts, derived]);
  useEffect(() => view?.glow(selected), [view, selected]);
  useEffect(() => view?.joints(setup, joint, layers.joints), [view, setup.joints, joint, layers.joints]);
  // After `place`, which measures the robot. A tip-over (new up) also deserves a fresh look.
  useEffect(() => view?.look(side), [view, side, fit, setup.up]);
  return (
    <>
      <div className="viewport" ref={host} role="img" aria-label={"3D model of " + assembly.source.name} />
      {!view && (
        <div className="cad-cover" role={failed ? "alert" : "status"}>
          <b>{failed ? "The model could not be drawn" : "Loading the model"}</b>
          <span>{failed ? failed + " You can still check the parts list." : "Large robots take a few seconds."}</span>
          {!failed && <progress aria-label="Loading the model" />}
        </div>
      )}
    </>
  );
}
