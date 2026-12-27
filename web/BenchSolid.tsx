/** One try in 3D: the solver's own skin for each piece, and the sketch pulled out to its width. */
import { useEffect, useRef } from "react";
import * as T from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { P } from "./bench";
import { Legend, mostSquash, squashColor } from "./BenchStage";
import type { Kept } from "./benchFrame";
import type { Run, Session } from "./benchSession";
import { bounds } from "./benchSketch";

// The bench has X forward and Z up. Three.js has Y up, so the whole scene is turned once.
const UP = -Math.PI / 2;
/** A cylinder lying across the mechanism, its axis along Y. */
const drum = (r: number, from: number, to: number) => new T.CylinderGeometry(r, r, to - from, 40).translate(0, (from + to) / 2, 0);
/** An outline in the side view, pulled out across the width. */
function prism(shape: T.Shape, width: number) {
  const g = new T.ExtrudeGeometry(shape, { depth: width, bevelEnabled: false, curveSegments: 16 });
  // Extrusion runs along Z of the drawn plane; that is -Y here.
  return g.rotateX(Math.PI / 2).translate(0, width / 2, 0);
}
/** A straight bar with round ends, as seen from the side. */
function bar([ax, az]: P, [bx, bz]: P, r: number) {
  const a = Math.atan2(bz - az, bx - ax),
    s = new T.Shape();
  s.absarc(ax, az, r, a + Math.PI / 2, a + 1.5 * Math.PI, false);
  s.absarc(bx, bz, r, a - Math.PI / 2, a + Math.PI / 2, false);
  s.closePath();
  return s;
}

export default function BenchSolid({ session, run }: { session: Session; run: Run }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = box.current!,
      b = run.bench,
      style = getComputedStyle(el),
      color = (name: string) => new T.Color(style.getPropertyValue(name).trim());
    let renderer: T.WebGLRenderer;
    try {
      renderer = new T.WebGLRenderer({ antialias: true });
    } catch {
      // No graphics card to draw with: the side view shows the same try.
      session.state.set({ solid: false, error: "3D is not available on this computer. The side view shows the same run." });
      return;
    }
    renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    el.prepend(renderer.domElement);
    const scene = new T.Scene(),
      world = new T.Group(),
      camera = new T.PerspectiveCamera(35, 1, 0.01, 50),
      controls = new OrbitControls(camera, renderer.domElement);
    scene.background = color("--sheet");
    world.rotation.x = UP;
    scene.add(world, new T.HemisphereLight(0xffffff, 0x888888, 2.2));
    const sun = new T.DirectionalLight(0xffffff, 1.6);
    sun.position.set(1, 3, 2);
    scene.add(sun);
    const mat = (c: T.Color, extra: T.MeshStandardMaterialParameters = {}) => new T.MeshStandardMaterial({ color: c, roughness: 0.8, ...extra });
    const rubber = mat(new T.Color("#3b3d42")),
      mark = mat(new T.Color("#f6f6f2")),
      plate = mat(color("--edge"), { transparent: true, opacity: 0.45, depthWrite: false, side: T.DoubleSide });
    // Each pivot carries what rides on it, so its angle moves them together.
    const arms = new Map(
      b.pivots.map((p) => {
        const turn = new T.Group(),
          inner = new T.Group();
        turn.position.set(p.at[0], 0, p.at[1]);
        inner.position.set(-p.at[0], 0, -p.at[1]);
        turn.add(inner);
        world.add(turn);
        return [p.id, { turn, inner }] as const;
      }),
    );
    const home = (on?: string): T.Object3D => (on && arms.get(on)?.inner) || world;
    const spin = b.rollers.map((r) => {
      const g = new T.Group(),
        [from, to] = r.span ?? [-b.width / 2, b.width / 2];
      g.position.set(r.center[0], 0, r.center[1]);
      g.add(new T.Mesh(drum(r.radius, from, to), rubber));
      // A light stripe, so its turning can be seen.
      const stripe = new T.Mesh(new T.BoxGeometry(r.radius * 0.5, to - from, 0.004), mark);
      stripe.position.set(0, 0, r.radius);
      g.add(stripe);
      home(r.on).add(g);
      return g;
    });
    for (const x of b.belts) home(x.on).add(new T.Mesh(prism(bar(x.from, x.to, x.radius), b.width), rubber));
    for (const w of b.walls)
      w.points.forEach((p, i) => {
        const q = w.points[i + 1] ?? (w.closed ? w.points[0] : null);
        if (q) home(w.on).add(new T.Mesh(prism(bar(p, q, w.thickness / 2), b.width), plate));
      });
    if (b.floor) {
      const lo = bounds(b),
        g = new T.Mesh(new T.PlaneGeometry(lo.max[0] - lo.min[0] + 0.6, b.width + 0.3), mat(color("--line"), { side: T.DoubleSide }));
      g.position.set((lo.min[0] + lo.max[0]) / 2, 0, -0.001);
      world.add(g);
    }
    const index = run.shape!.triangles.flat(),
      most = mostSquash(b);
    const pieces = Array.from({ length: b.feed.count }, () => {
      const g = new T.BufferGeometry();
      g.setAttribute("position", new T.BufferAttribute(new Float32Array(run.shape!.nodes * 3), 3));
      g.setIndex(index);
      const m = new T.Mesh(g, new T.MeshStandardMaterial({ roughness: 0.7, side: T.DoubleSide }));
      m.frustumCulled = false;
      world.add(m);
      return m;
    });
    const draw = (f: Kept | undefined) => {
      f?.pieces.forEach((nodes, k) => {
        const m = pieces[k];
        if (!m) return;
        m.visible = nodes.length > 0;
        if (!nodes.length) return;
        const at = m.geometry.attributes.position as T.BufferAttribute;
        (at.array as Float32Array).set(nodes);
        at.needsUpdate = true;
        m.geometry.computeVertexNormals();
        m.material.color.set(squashColor(f.squash[k], most).replace(/ /g, ","));
      });
      if (!f) pieces.forEach((m) => (m.visible = false));
      // Counter-clockwise in the side view is a turn about -Y.
      f?.rollers.forEach(([angle], k) => (spin[k].rotation.y = -angle));
      b.pivots.forEach((p, k) => (arms.get(p.id)!.turn.rotation.y = -(f?.pivots[k] ?? 0)));
      renderer.render(scene, camera);
    };
    const now = () => draw(run.frames[Math.min(Math.round(session.clock.get().at), run.frames.length - 1)]);
    const { min, max } = bounds(b),
      mid = new T.Vector3((min[0] + max[0]) / 2, (min[1] + max[1]) / 2, 0),
      far = Math.max(max[0] - min[0], max[1] - min[1], b.width) * 1.9;
    controls.target.copy(mid);
    camera.position.copy(mid).add(new T.Vector3(-0.45, 0.4, 0.8).multiplyScalar(far));
    controls.update();
    const size = () => {
      const { clientWidth: w, clientHeight: h } = el;
      if (!w || !h) return;
      renderer.setSize(w, h, false);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      now();
    };
    const watch = new ResizeObserver(size);
    watch.observe(el);
    size();
    controls.addEventListener("change", now);
    // Drawn only when the time, the frames or the camera changes.
    const off = [session.clock.subscribe(now), session.state.subscribe(now)];
    return () => {
      off.forEach((f) => f());
      watch.disconnect();
      controls.dispose();
      scene.traverse((o) => {
        if (!(o instanceof T.Mesh)) return;
        o.geometry.dispose();
        for (const m of [o.material].flat()) m.dispose();
      });
      renderer.dispose();
      renderer.domElement.remove();
    };
    // `run` is replaced as frames arrive while its frame list and shape stay the same.
  }, [session, run.bench, run.shape, run.frames]);
  return (
    <div className="bench-stage bench-solid" ref={box} role="img" aria-label={`${run.bench.name} in 3D`}>
      <Legend bench={run.bench} />
      <p className="bench-help">Drag to look around, scroll to zoom.</p>
    </div>
  );
}
