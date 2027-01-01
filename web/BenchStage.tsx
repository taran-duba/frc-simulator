/**
 * The side view: a sketch to edit, or one try drawn from the solver's frames. Everything is drawn
 * from metres through `View`; chips with numbers are HTML over the drawing so they stay readable.
 */
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { P } from "./bench";
import { load, outline, treadRim, type Kept } from "./benchFrame";
import { useStore, type Run, type Session, type Tool } from "./benchSession";
import * as K from "./benchSketch";
import { ARROW, FEED, GOAL, type Handle, type Ref, type Sketch } from "./benchSketch";
import { gaps, snap, snapRadius, squashAt, type Guide } from "./benchSnap";
import { fit, grid, lines, pan, ruler, toScreen, toWorld, zoomAt, type Size, type View } from "./benchView";
import { freeSpeed } from "./benchDrive";
import { blame, sentence } from "./benchWords";
import { num, show, unit, type UnitSystem } from "./parameters";

const path = (p: P[], closed = true) => "M" + p.map(([x, y]) => x.toFixed(1) + " " + y.toFixed(1)).join("L") + (closed ? "Z" : "");
/** Px within which a click counts as on something. */
const REACH = 9;
const SQUASH = ["#fbe89a", "#f5c63d", "#e79a1c", "#bf6a10", "#7e3c0b"];
/** Darker the more it is squashed; the darkest is `most`, where the piece would be damaged. */
export function squashColor(f: number, most: number): string {
  const t = Math.min(0.999, Math.max(0, f / most)) * (SQUASH.length - 1),
    k = Math.floor(t),
    part = t - k;
  const rgb = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const [a, b] = [rgb(SQUASH[k]), rgb(SQUASH[k + 1])];
  return `rgb(${a.map((v, i) => Math.round(v + (b[i] - v) * part)).join(" ")})`;
}
/** Squash the drawing's darkest color stands for. */
export const mostSquash = (b: Sketch) => b.piece.soft.max_squash ?? 0.4;

type Drag = { from: P; origin: Sketch; ref: Ref; handle?: Handle; whole: boolean; tag: string; moved: boolean };
type Live = { ref: Ref; handle?: Handle; guides: Guide[] };

export function BenchStage({ session, units }: { session: Session; units: UnitSystem }) {
  const s = useStore(session.state);
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<Size>({ w: 860, h: 520 });
  const drag = useRef<Drag | null>(null);
  const hand = useRef<{ at: P; view: View; moved: boolean } | null>(null);
  const [live, setLive] = useState<Live | null>(null);
  const [hover, setHover] = useState<P | null>(null);
  /** Where a new belt, goal line or feed arrow was pressed, and the plate's points so far. */
  const [pressed, setPressed] = useState<P | null>(null);
  const [points, setPoints] = useState<P[]>([]);
  const bench = s.run?.bench ?? s.doc?.now;
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const read = () => el.clientWidth && setSize({ w: el.clientWidth, h: el.clientHeight });
    read();
    const watch = new ResizeObserver(read);
    watch.observe(el);
    return () => watch.disconnect();
  }, []);
  // Leaving a tool drops what it had half drawn.
  useEffect(() => {
    setPoints([]);
    setPressed(null);
    setHover(null);
  }, [s.tool]);
  const view = useMemo(() => s.view ?? (bench ? fit(K.bounds(bench), size) : { x: 0, z: 0.2, scale: 600 }), [s.view, bench, size]);
  // Until someone moves the view it follows the sketch; a drag must not shift the ground under it.
  const steady = () => !s.view && session.state.set({ view });
  // React attaches wheel listeners as passive, and this one has to stop the page from scrolling.
  const latest = useRef({ view, size });
  latest.current = { view, size };
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      session.state.set({ view: zoomAt(latest.current.view, latest.current.size, [e.clientX - r.left, e.clientY - r.top], Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015))) });
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, [session]);
  if (!bench) return <div className="bench-stage" ref={box} />;

  const px = (p: P) => toScreen(view, size, p);
  const local = (e: { clientX: number; clientY: number }): P => {
    const r = box.current!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const { step, major } = grid(view.scale, units);
  const metric = units === "metric";
  const others = (b: Sketch, but: Ref | null, whole = false) =>
    K.parts(b)
      .filter((r) => !K.same(r, but) && !(whole && but && K.riders(b, but.id).some((x) => K.same(x, r))))
      .flatMap((r) => K.anchors(b, r));
  /** A point on the grid or lined up with the other parts. */
  const place = (e: React.PointerEvent, but: Ref | null = null, extra: P[] = []): { at: P; guides: Guide[] } => {
    const w = toWorld(view, size, local(e));
    if (!s.snapping || e.altKey) return { at: w, guides: [] };
    const { by, guides } = snap([w], [0, 0], [...others(bench, but), ...extra], REACH / view.scale, step);
    return { at: [w[0] + by[0], w[1] + by[1]], guides };
  };
  const finish = (closed: boolean, list = points) => {
    const p = list.filter((q, i) => !i || K.dist(q, list[i - 1]) > 1e-4);
    if (p.length > 1) {
      const [next, ref] = K.addWall(bench, p, closed && p.length > 2);
      session.edit(next, null, ref);
    }
    session.state.set({ tool: "select" });
  };
  const down = (e: React.PointerEvent) => {
    if (e.button === 2) return;
    box.current!.setPointerCapture(e.pointerId);
    const w = toWorld(view, size, local(e)),
      drawing = !s.run && s.tool !== "select" && e.button === 0;
    if (drawing) {
      steady();
      const { at } = place(e, null, points);
      if (s.tool === "wall") {
        if (points.length > 2 && K.dist(at, points[0]) < REACH / view.scale) return finish(true);
        if (points.length && e.detail > 1) return finish(false);
        return setPoints([...points, at]);
      }
      return setPressed(at);
    }
    const hit = e.button === 0 ? K.pick(s.run ? shown : bench, w, REACH / view.scale, s.run ? null : s.selected) : null;
    if (!hit || s.run) {
      hand.current = { at: local(e), view, moved: false };
      if (hit) session.state.set({ selected: hit.ref });
      return;
    }
    steady();
    session.state.set({ selected: hit.ref, tab: "sketch" });
    drag.current = { from: w, origin: bench, ...hit, whole: e.shiftKey, tag: "drag " + performance.now(), moved: false };
  };
  const move = (e: React.PointerEvent) => {
    if (hand.current) {
      const p = local(e),
        d: P = [p[0] - hand.current.at[0], p[1] - hand.current.at[1]];
      if (!hand.current.moved && Math.hypot(...d) < 3) return;
      hand.current.moved = true;
      return session.state.set({ view: pan(hand.current.view, d[0], d[1]) });
    }
    const g = drag.current;
    if (!g) {
      if (s.run || s.tool === "select") return;
      const { at, guides } = place(e, null, pressed ? [pressed] : points);
      setHover(at);
      return setLive(guides.length ? { ref: GOAL, guides } : null);
    }
    const w = toWorld(view, size, local(e));
    let by = K.sub(w, g.from);
    if (!g.moved && Math.hypot(...by) * view.scale < 3) return;
    g.moved = true;
    const free = !s.snapping || e.altKey,
      from = g.handle ? K.handles(g.origin, g.ref).filter((h) => h.id === g.handle).map((h) => h.at) : K.anchors(g.origin, g.ref);
    let guides: Guide[] = [];
    if (!free && g.handle !== "radius" && g.handle !== "tip") {
      // The other end of the same part is worth lining up with too.
      const own = g.handle ? K.anchors(g.origin, g.ref).filter((p) => K.dist(p, from[0]) > 1e-6) : [];
      ({ by, guides } = snap(from, by, [...others(g.origin, g.ref, g.whole), ...own], REACH / view.scale, step));
    }
    let to = from[0] && K.add(from[0], by);
    if (g.handle === "radius" && !free) {
      const c = K.roller(g.origin, g.ref.id)!.center;
      to = [c[0] + snapRadius(K.dist(c, to), metric), c[1]];
    }
    if (g.handle === "tip" && !free) {
      // Whole tenths of a metre, or half feet, a second.
      const unitStep = metric ? 0.1 : 0.5 / 3.28084,
        v = K.sub(to, g.origin.feed.at).map((x) => Math.round(x / ARROW / unitStep) * unitStep * ARROW) as P;
      to = K.add(g.origin.feed.at, v);
    }
    session.edit(g.handle ? K.pulled(g.origin, g.ref, g.handle, to) : K.moved(g.origin, g.ref, by, g.whole), g.tag);
    setLive({ ref: g.ref, handle: g.handle, guides });
  };
  const up = (e: React.PointerEvent) => {
    if (hand.current && !hand.current.moved && !s.run && e.button === 0) session.state.set({ selected: null });
    hand.current = null;
    if (drag.current?.moved) session.seal();
    drag.current = null;
    setLive(null);
    if (!pressed || e.button !== 0) return;
    const { at } = place(e, null, [pressed]),
      [next, ref] = made(s.tool, bench, pressed, at, REACH / view.scale, session);
    session.edit(next, null, ref);
    session.state.set({ tool: "select" });
  };
  const key = (e: React.KeyboardEvent) => {
    if (s.run) return;
    if (s.tool === "wall" && points.length && e.key === "Enter") return finish(false);
    if (s.tool !== "select" && (e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      const [next, ref] = K.placed(s.tool, bench, [Math.round(view.x / step) * step, Math.round(view.z / step) * step], s.presets!);
      steady();
      session.edit(next, null, ref);
      return session.state.set({ tool: "select" });
    }
    const d = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] } as Record<string, P>)[e.key];
    if (!d || !s.selected) return;
    e.preventDefault();
    // Arrow keys can also be driving keys, and those are read from the window.
    e.stopPropagation();
    const by = e.shiftKey ? major : step;
    session.edit((b) => K.moved(b, s.selected!, [d[0] * by, d[1] * by]), "nudge " + s.selected.kind + s.selected.id);
  };

  // What would be there if the button were let go now, so gaps show while placing.
  let ghost: [Sketch, Ref] | null = null;
  if (hover && !s.run && (pressed || s.tool === "roller" || s.tool === "pivot")) ghost = made(s.tool, bench, pressed ?? hover, hover, REACH / view.scale, session);
  const drawn = ghost?.[0] ?? bench;
  const focus = ghost?.[1] ?? s.selected;
  const shown = s.run ? bench : drawn;
  const near = !s.run && focus ? gaps(drawn, focus) : [];
  const thick = K.pieceSize(drawn.piece);
  const wrong = !s.run && s.problem ? blame(s.problem, bench) : [];
  const chips: ReactNode[] = [];
  const taken: P[] = [];
  const chip = (name: string, p: P, text: ReactNode, tone = "") => {
    // Kept inside the drawing and off the chips before it, so every number can be read.
    const at = px(p),
      x = Math.min(size.w - 70, Math.max(70, at[0]));
    let y = Math.min(size.h - 14, Math.max(14, at[1]));
    for (const t of [...taken].sort((a, b) => a[1] - b[1])) if (Math.abs(t[0] - x) < 130 && Math.abs(t[1] - y) < 23) y = t[1] + 23;
    taken.push([x, y]);
    chips.push(
      <div key={name} className={"bench-chip m" + (tone ? " " + tone : "")} style={{ left: x, top: y }}>
        {text}
      </div>,
    );
  };
  near.forEach((g, i) => {
    const squeeze = squashAt(g.gap, thick);
    chip(
      "gap" + i,
      [(g.a[0] + g.b[0]) / 2, (g.a[1] + g.b[1]) / 2],
      g.gap <= 0 ? "touching" : <>{show(g.gap, "length", units)}{squeeze > 0 && <b> squash {Math.round(squeeze * 100)}%</b>}</>,
      squeeze > mostSquash(drawn) ? "warn" : squeeze > 0 ? "squash" : "",
    );
  });
  const measured = ghost ? dims(drawn, ghost[1], s.tool === "feed" ? "tip" : s.tool === "belt" || s.tool === "goal" ? "to" : undefined, units) : live && drag.current?.moved ? dims(drawn, live.ref, live.handle, units) : [];
  measured.forEach((d, i) => chip("size" + i, d.at, d.text, "size"));
  if (s.tool === "wall" && points.length && hover) chip("size", hover, span(points.at(-1)!, hover, units), "size");
  if (wrong.length) chip("problem", spot(bench, wrong.at(-1)!), sentence(s.problem, units), "problem");
  const guides = live?.guides ?? [];

  return (
    <div
      ref={box}
      className="bench-stage"
      data-testid="bench-stage"
      data-tool={s.run ? "run" : s.tool}
      tabIndex={0}
      role="application"
      aria-label={"Side view of " + bench.name + ". Arrow keys move the selected part, in bigger steps with Shift. With a tool chosen, Enter puts a part in the middle."}
      aria-describedby="bench-help"
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
      onPointerLeave={() => !drag.current && !pressed && setHover(null)}
      onKeyDown={key}
    >
      <svg width={size.w} height={size.h} aria-hidden="true">
        <Grid view={view} size={size} step={step} major={major} units={units} floor={bench.floor?.speed} />
        {s.run ? (
          <RunLayer session={session} run={s.run} px={px} scale={view.scale} selected={s.selected} />
        ) : (
          <>
            <Parts b={shown} px={px} scale={view.scale} selected={focus} wrong={wrong} speeds={(id) => (s.presets ? freeSpeed(shown, id, s.presets.motors) : null)} />
            <Start b={shown} px={px} scale={view.scale} on={K.same(focus, FEED)} wrong={wrong.some((r) => r.kind === "feed")} />
          </>
        )}
        {guides.map((g, i) => {
          const [x, y] = px([g.x ?? 0, g.z ?? 0]);
          return g.x !== undefined ? <line key={i} className="b-guide" x1={x} x2={x} y1={0} y2={size.h} /> : <line key={i} className="b-guide" x1={0} x2={size.w} y1={y} y2={y} />;
        })}
        {near.map((g, i) => {
          const [a, b] = [px(g.a), px(g.b)];
          return <path key={i} className={"b-gap" + (g.gap <= 0 ? " touch" : "")} d={path([a, b], false)} />;
        })}
        {s.tool === "wall" && points.length > 0 && (
          <g className="b-draft">
            <path d={path([...points, ...(hover ? [hover] : [])].map(px), false)} />
            {points.map((p, i) => {
              const [x, y] = px(p);
              return <circle key={i} cx={x} cy={y} r={i ? 3 : 5} />;
            })}
          </g>
        )}
        {hover && !s.run && s.tool !== "select" && <circle className="b-cursor" cx={px(hover)[0]} cy={px(hover)[1]} r={4} />}
        {!s.run && s.selected && s.tool === "select" && K.handles(bench, s.selected).map((h) => {
          const [x, y] = px(h.at),
            r = h.id.startsWith("mid") ? 3.5 : 5;
          return <rect key={h.id} className={"b-handle" + (h.id.startsWith("mid") ? " mid" : "")} x={x - r} y={y - r} width={2 * r} height={2 * r} rx={h.id.startsWith("mid") ? r : 1} />;
        })}
      </svg>
      {chips}
      {s.run && <RunChips session={session} run={s.run} px={px} size={size} />}
      {s.run && <Legend bench={s.run.bench} />}
      <p id="bench-help" className="bench-help">
        {help(s.tool, points.length, !!s.run, !!s.selected)}
      </p>
    </div>
  );
}

/** What the tool in hand makes from a press at `from` and a release at `to`. */
function made(tool: Tool, b: Sketch, from: P, to: P, reach: number, session: Session): [Sketch, Ref] {
  const presets = session.state.get().presets!,
    short = K.dist(from, to) < reach;
  if (tool === "roller") return K.addRoller(b, to, presets);
  if (tool === "belt") return K.addBelt(b, from, short ? [from[0] + 0.3, from[1]] : to, presets);
  if (tool === "pivot") return K.addPivot(b, to);
  if (tool === "goal") return [{ ...b, goal: { from, to: short ? [from[0], from[1] + 0.3] : to } }, GOAL];
  const placed = K.moved(b, FEED, K.sub(from, b.feed.at));
  return [short ? placed : K.pulled(placed, FEED, "tip", to), FEED];
}
function help(tool: Tool, drawn: number, running: boolean, selected: boolean): string {
  if (running) return "Drag to move the view, scroll to zoom.";
  if (tool === "wall") return drawn ? "Click to add corners. Click the first one to close the shape. Enter or a double click ends it." : "Click where the plate starts, or press Enter to put one in the middle.";
  if (tool === "roller" || tool === "pivot") return "Click to place it, or press Enter to put it in the middle.";
  if (tool === "belt") return "Drag from one pulley to the other, or press Enter to put one in the middle.";
  if (tool === "goal") return "Drag a line where a piece counts as through, or press Enter to put it in the middle.";
  if (tool === "feed") return "Press where pieces start, then drag the way they move. Longer is faster. Enter puts the start in the middle.";
  return selected ? "Drag or use the arrow keys to move, pull a square to resize. Hold Alt to turn snapping off." : "Click a part to change it. Drag the page to move the view, scroll to zoom.";
}
const span = (a: P, b: P, u: UnitSystem) => `${show(K.dist(a, b), "length", u)} at ${Math.round((Math.atan2(b[1] - a[1], b[0] - a[0]) * 180) / Math.PI)} deg`;
/** Sizes worth reading while a part is dragged, and where to put them. */
export function dims(b: Sketch, r: Ref, handle: Handle | undefined, u: UnitSystem): { at: P; text: string }[] {
  const k = unit("length", u),
    here = (p: P) => `X ${num(p[0] * k.k)}, Z ${num(p[1] * k.k)} ${k.label}`,
    mid = (a: P, c: P): P => [(a[0] + c[0]) / 2, (a[1] + c[1]) / 2];
  if (r.kind === "roller") {
    const x = K.roller(b, r.id)!;
    return [{ at: [x.center[0], x.center[1] + x.radius * 1.25], text: handle === "radius" ? `diameter ${show(2 * x.radius, "length", u)}` : here(x.center) }];
  }
  if (r.kind === "belt") {
    const x = K.belt(b, r.id)!;
    return [{ at: mid(x.from, x.to), text: handle ? span(x.from, x.to, u) : here(x.from) }];
  }
  if (r.kind === "goal") return [{ at: mid(b.goal.from, b.goal.to), text: span(b.goal.from, b.goal.to, u) }];
  if (r.kind === "feed") return [{ at: handle ? K.tip(b) : b.feed.at, text: handle ? show(Math.hypot(...b.feed.velocity), "speed", u) : here(b.feed.at) }];
  if (r.kind === "pivot") {
    const x = b.pivots.find((p) => p.id === r.id)!;
    return [{ at: x.at, text: here(x.at) }];
  }
  const w = b.walls.find((x) => x.id === r.id)!;
  if (!handle) return [{ at: w.points[0], text: here(w.points[0]) }];
  const [what, n] = handle.split(":"),
    i = Number(n) + (what === "mid" ? 1 : 0),
    p = w.points[i];
  return [w.points[i - 1] ?? (w.closed ? w.points.at(-1) : undefined), w.points[i + 1] ?? (w.closed ? w.points[0] : undefined)].flatMap((q) => (q ? [{ at: mid(p, q), text: span(p, q, u) }] : []));
}
/** Where a message about a part goes: just above it. */
function spot(b: Sketch, r: Ref): P {
  const c = K.capsules(b, r);
  if (c.length) {
    const top = c.flatMap((x) => [x.from, x.to].map((p) => ({ p, z: p[1] + x.r }))).sort((x, y) => y.z - x.z)[0];
    return [top.p[0], top.z + 0.03];
  }
  const p = K.anchors(b, r)[0] ?? b.feed.at;
  return [p[0], p[1] + (r.kind === "feed" ? K.pieceSize(b.piece) / 2 : 0) + 0.03];
}

// --- Drawing -------------------------------------------------------------------------------

/** Grid, floor and the ruler numbers, which stay readable over both. `floor` is its speed. */
function Grid({ view, size, step, major, units, floor }: { view: View; size: Size; step: number; major: number; units: UnitSystem; floor?: number }) {
  const [x0, z1] = toWorld(view, size, [0, 0]),
    [x1, z0] = toWorld(view, size, [size.w, size.h]);
  const across = lines(x0, x1, step, major),
    up = lines(z0, z1, step, major);
  // Numbers need room: every second or fifth bold line when they are close.
  const every = [1, 2, 5, 10].find((k) => major * view.scale * k >= 56) ?? 20;
  const ground = toScreen(view, size, [0, 0])[1];
  const numbered = (at: number) => Math.round(at / major) % every === 0;
  return (
    <g className="b-grid">
      {across.map(({ at, bold }) => <line key={"x" + at} className={bold ? "bold" : ""} x1={toScreen(view, size, [at, 0])[0]} x2={toScreen(view, size, [at, 0])[0]} y1={0} y2={size.h} />)}
      {up.map(({ at, bold }) => <line key={"z" + at} className={bold ? "bold" : ""} y1={toScreen(view, size, [0, at])[1]} y2={toScreen(view, size, [0, at])[1]} x1={0} x2={size.w} />)}
      {floor !== undefined && ground < size.h && (
        <g className="b-floor">
          <rect x={0} width={size.w} y={ground} height={size.h - ground} />
          <line x1={0} x2={size.w} y1={ground} y2={ground} />
          {/* The robot drives forward, to the right, so the floor runs back under it. */}
          {floor !== 0 && ground < size.h - 40 && (
            <text x={34} y={ground + 17}>
              {floor > 0 ? "\u2190" : "\u2192"} floor moves at {show(Math.abs(floor), "speed", units)}
            </text>
          )}
        </g>
      )}
      {across.map(({ at, bold }) => bold && numbered(at) && toScreen(view, size, [at, 0])[0] < size.w - 48 && <text key={"tx" + at} x={toScreen(view, size, [at, 0])[0] + 3} y={size.h - 5}>{ruler(at, units)}</text>)}
      {up.map(({ at, bold }) => {
        const y = toScreen(view, size, [0, at])[1];
        return bold && numbered(at) && y < size.h - 22 && y > 14 && <text key={"tz" + at} x={4} y={y - 3}>{ruler(at, units)}</text>;
      })}
      <text className="unit" x={size.w - 6} y={size.h - 5} textAnchor="end">{unit("length", units).label}</text>
    </g>
  );
}

type Px = (p: P) => P;
/** The outline of a belt or of any thick line. */
export function capsulePath(px: Px, from: P, to: P, r: number, scale: number): string {
  const [a, b] = [px(from), px(to)],
    d = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1,
    n: P = [(-(b[1] - a[1]) / d) * r * scale, ((b[0] - a[0]) / d) * r * scale],
    R = (r * scale).toFixed(2),
    at = (p: P, k: number) => `${(p[0] + n[0] * k).toFixed(2)} ${(p[1] + n[1] * k).toFixed(2)}`;
  // Counter-clockwise on screen, the way the belt's travel counts up.
  return `M${at(a, 1)}L${at(b, 1)}A${R} ${R} 0 0 0 ${at(b, -1)}L${at(a, -1)}A${R} ${R} 0 0 0 ${at(a, 1)}Z`;
}
/** A curved arrow inside a roller: which way it turns. */
function Turning({ at: [x, y], r, ccw, dark }: { at: P; r: number; ccw: boolean; /** Drawn over the tread. */ dark: boolean }) {
  if (r < 9) return null;
  const R = r * 0.55,
    p = (deg: number): P => [x + R * Math.cos((deg * Math.PI) / 180), y - R * Math.sin((deg * Math.PI) / 180)],
    [a, b] = ccw ? [p(-60), p(110)] : [p(120), p(-50)],
    end = ccw ? 110 : -50,
    back = ccw ? -1 : 1,
    tipAt = p(end),
    h = Math.min(6, R * 0.5);
  const dir = ((end + (ccw ? 90 : -90)) * Math.PI) / 180,
    wing = (turn: number): P => [tipAt[0] - h * Math.cos(dir + turn * 0.6), tipAt[1] + h * Math.sin(dir + turn * 0.6)];
  return (
    <g className={"b-turn" + (dark ? " light" : "")}>
      <path d={`M${a.map((v) => v.toFixed(1)).join(" ")}A${R} ${R} 0 0 ${ccw ? 0 : 1} ${b.map((v) => v.toFixed(1)).join(" ")}`} />
      <path d={path([wing(back), tipAt, wing(-back)], false)} />
    </g>
  );
}
type Look = { b: Sketch; px: Px; scale: number; selected: Ref | null; wrong?: Ref[]; frame?: Kept; speeds?: (id: string) => number | null };
/** Everything but the pieces. With a frame, rollers show their marks and dents instead of arrows. */
function Parts({ b, px, scale, selected, wrong = [], frame, speeds }: Look) {
  const tone = (kind: K.Kind, id = "") => (wrong.some((r) => r.kind === kind && r.id === id) ? " wrong" : "") + (selected?.kind === kind && selected.id === id ? " on" : "");
  const name = (p: P, id: string) => {
    const [x, y] = px(p);
    return (
      <text className="b-name" x={x} y={y} textAnchor="middle">
        {id}
      </text>
    );
  };
  const [gx, gy] = [px(b.goal.from), px(b.goal.to)];
  return (
    <g>
      <g className={"b-goal" + tone("goal")}>
        <path d={path([gx, gy], false)} />
        <text x={gy[0] + 6} y={gy[1] + 4}>
          goal
        </text>
      </g>
      {b.walls.map((w) => (
        <path key={w.id} className={"b-wall" + (w.closed ? " closed" : "") + tone("wall", w.id)} d={path(w.points.map(px), !!w.closed)} strokeWidth={Math.max(2, w.thickness * scale)} />
      ))}
      {b.pivots.map((p, k) => {
        const on = K.riders(b, p.id),
          arm = on.flatMap((r) => (r.kind === "wall" ? [] : K.capsules(b, r).map((c) => c.from))),
          [x, y] = px(p.at),
          reach = Math.max(0.08, ...arm.map((q) => K.dist(q, p.at)));
        const aim = arm[0] ? Math.atan2(arm[0][1] - p.at[1], arm[0][0] - p.at[0]) - (frame?.pivots[k] ?? 0) : 0;
        const swing = (angle: number): P => [p.at[0] + reach * Math.cos(aim + angle), p.at[1] + reach * Math.sin(aim + angle)];
        const turns = Array.from({ length: 25 }, (_, i) => p.limits[0] + ((p.limits[1] - p.limits[0]) * i) / 24);
        return (
          <g key={p.id} className={"b-pivot" + tone("pivot", p.id)}>
            {selected?.kind === "pivot" && selected.id === p.id && <path className="travel" d={path([p.at, ...turns.map(swing)].map(px))} />}
            {arm.map((q, i) => (
              <path key={i} className="arm" d={path([p.at, q].map(px), false)} strokeWidth={Math.max(4, 0.014 * scale)} />
            ))}
            <circle cx={x} cy={y} r={7} />
            <path d={`M${x - 4} ${y}h8M${x} ${y - 4}v8`} />
            {!frame && <text className="b-name" x={x + 11} y={y - 8}>{p.id}</text>}
          </g>
        );
      })}
      {b.belts.map((r, k) => {
        const travel = frame?.belts[k]?.[0] ?? 0,
          speed = speeds?.(r.id),
          rim = capsulePath(px, r.from, r.to, r.radius, scale),
          round = 2 * Math.PI * r.radius + 2 * K.dist(r.from, r.to),
          marks = Math.max(4, Math.round(round / 0.06));
        return (
          <g key={r.id} className={"b-belt" + tone("belt", r.id)}>
            <path className="rubber" d={rim} />
            <path className="inside" d={capsulePath(px, r.from, r.to, Math.max(r.radius * 0.3, r.radius - r.tread.depth), scale)} />
            {frame && <path className="marks" d={rim} strokeDasharray={`2.5 ${(round * scale) / marks - 2.5}`} strokeDashoffset={-travel * scale} />}
            {!frame && (
              <>
                {[r.from, r.to].map((p, i) => (
                  <circle key={i} className="hub" cx={px(p)[0]} cy={px(p)[1]} r={3} />
                ))}
                {speed ? <BeltArrow px={px} from={r.from} to={r.to} r={r.radius} scale={scale} ccw={speed > 0} /> : null}
                {name([(r.from[0] + r.to[0]) / 2, Math.min(r.from[1], r.to[1]) - r.radius - 15 / scale], r.id)}
              </>
            )}
          </g>
        );
      })}
      {b.rollers.map((r, k) => {
        const c = px(r.center),
          R = r.radius * scale,
          radii = frame?.treads[k],
          speed = speeds?.(r.id),
          hub = Math.max(R * 0.12, (r.radius - r.tread.depth) * scale),
          turned = frame?.rollers[k]?.[0] ?? 0;
        return (
          <g key={r.id} className={"b-roller" + tone("roller", r.id)}>
            {radii?.length ? <path className="rubber" d={path(treadRim(radii, r.center).map(px))} /> : <circle className="rubber" cx={c[0]} cy={c[1]} r={R} />}
            <circle className="inside" cx={c[0]} cy={c[1]} r={hub} />
            {frame ? (
              [0, 1, 2].map((i) => {
                const a = turned + (i * 2 * Math.PI) / 3,
                  u: P = [Math.cos(a), -Math.sin(a)];
                return <line key={i} className={i ? "spoke" : "spoke first"} x1={c[0] + u[0] * hub * 0.35} y1={c[1] + u[1] * hub * 0.35} x2={c[0] + u[0] * hub * 0.92} y2={c[1] + u[1] * hub * 0.92} />;
              })
            ) : (
              <>
                {speed ? <Turning at={c} r={R} ccw={speed > 0} dark={hub < R * 0.65} /> : null}
                <circle className="hub" cx={c[0]} cy={c[1]} r={2} />
                {name([r.center[0], r.center[1] - r.radius - 14 / scale], r.id)}
              </>
            )}
          </g>
        );
      })}
    </g>
  );
}
/** Which way the belt's top runs. */
function BeltArrow({ px, from, to, r, scale, ccw }: { px: Px; from: P; to: P; r: number; scale: number; ccw: boolean }) {
  const [a, b] = [px(from), px(to)],
    d = Math.hypot(b[0] - a[0], b[1] - a[1]);
  if (d < 40) return null;
  const u: P = [(b[0] - a[0]) / d, (b[1] - a[1]) / d],
    // The side to the left of from-to runs back when the belt turns counter-clockwise.
    n: P = [u[1], -u[0]],
    s = ccw ? -1 : 1,
    off = r * scale + 9,
    m: P = [(a[0] + b[0]) / 2 + n[0] * off, (a[1] + b[1]) / 2 + n[1] * off],
    at = (x: number, y: number): P => [m[0] + u[0] * x * s + n[0] * y, m[1] + u[1] * x * s + n[1] * y];
  return (
    <g className="b-turn">
      <path d={path([at(-12, 0), at(12, 0)], false)} />
      <path d={path([at(7, -4), at(12, 0), at(7, 4)], false)} />
    </g>
  );
}
/** The piece where it starts and the way it is thrown in. */
function Start({ b, px, scale, on, wrong }: { b: Sketch; px: Px; scale: number; on: boolean; wrong: boolean }) {
  const at = b.feed.at,
    bore = K.boreShown(b.piece, b.width),
    [x, y] = px(at),
    speed = Math.hypot(...b.feed.velocity),
    end = px(K.tip(b));
  const wing = (turn: number): P => {
    const a = Math.atan2(end[1] - y, end[0] - x) + Math.PI + turn;
    return [end[0] + 8 * Math.cos(a), end[1] + 8 * Math.sin(a)];
  };
  return (
    <g className={"b-start" + (on ? " on" : "") + (wrong ? " wrong" : "")}>
      <path d={path(K.outline(b.piece, b.width).map((p) => px(K.add(p, at))))} />
      {bore && <circle className="bore" cx={x} cy={y} r={bore * scale} />}
      <circle className="dot" cx={x} cy={y} r={2.5} />
      {speed > 0.01 && (
        <g className="arrow">
          <path d={path([[x, y], end], false)} />
          <path d={path([wing(0.45), end, wing(-0.45)], false)} />
        </g>
      )}
      <text className="b-name" x={x} y={y + (K.pieceSize(b.piece) / 2) * scale + 14} textAnchor="middle">
        {b.piece.name}
      </text>
    </g>
  );
}

// --- A try being played ---------------------------------------------------------------------

/** The frame to show now, null before the first arrives. */
export function useFrame(session: Session, run: Run): Kept | null {
  const { at } = useStore(session.clock);
  return run.frames[Math.min(Math.round(at), run.frames.length - 1)] ?? null;
}
function RunLayer({ session, run, px, scale, selected }: { session: Session; run: Run; px: Px; scale: number; selected: Ref | null }) {
  const f = useFrame(session, run);
  if (!f) return <Parts b={run.bench} px={px} scale={scale} selected={selected} />;
  const most = mostSquash(run.bench);
  return (
    <>
      <Parts b={K.posed(run.bench, f.pivots)} px={px} scale={scale} selected={selected} frame={f} />
      {f.pieces.map((nodes, k) => {
        const o = outline(nodes, run.edges);
        return (
          o && (
            <path
              key={k}
              className={"b-piece" + (f.squash[k] > most ? " over" : "")}
              fillRule="evenodd"
              fill={squashColor(f.squash[k], most)}
              d={path(o.rim.map(px)) + (o.hole ? path(o.hole.map(px)) : "")}
            />
          )
        );
      })}
    </>
  );
}
/** Current of every roller and belt with its own motor, beside it. */
function RunChips({ session, run, px, size }: { session: Session; run: Run; px: Px; size: Size }) {
  const f = useFrame(session, run);
  if (!f) return <p className="bench-wait">Starting…</p>;
  const b = K.posed(run.bench, f.pivots);
  const all = [
    ...b.rollers.map((r, k) => ({ r, at: K.add(r.center, [0, r.radius]), l: load(run.frames[0], f, "rollers", k) })),
    ...b.belts.map((r, k) => ({ r, at: [(r.from[0] + r.to[0]) / 2, Math.min(r.from[1], r.to[1]) - r.radius - 0.03] as P, l: load(run.frames[0], f, "belts", k) })),
  ];
  return (
    <>
      {all.map(({ r, at, l }) => {
        if (!r.drive) return null;
        const [x, y] = px(at);
        return (
          <div key={r.id} className={"bench-chip m amps" + (l.stopped ? " warn" : "")} style={{ left: Math.min(size.w - 60, Math.max(60, x)), top: Math.min(size.h - 14, Math.max(14, y - 14)) }}>
            {l.stopped && <b>stalled </b>}
            {Math.round(l.amps)} A
          </div>
        );
      })}
    </>
  );
}
export function Legend({ bench }: { bench: Sketch }) {
  const most = mostSquash(bench);
  return (
    <div className="bench-legend" role="img" aria-label={`Piece color shows squash, from none to ${Math.round(most * 100)} percent, ${bench.piece.soft.max_squash ? "the most this piece should take" : "or more"}`}>
      <span>Squash</span>
      <span className="m">0%</span>
      <i>
        {SQUASH.map((_, k) => (
          <b key={k} style={{ background: squashColor((k / (SQUASH.length - 1)) * most, most) }} />
        ))}
      </i>
      <span className="m">{Math.round(most * 100)}%{bench.piece.soft.max_squash ? " (its limit)" : ""}</span>
    </div>
  );
}
