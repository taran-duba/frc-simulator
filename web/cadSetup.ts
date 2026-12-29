// Edits to a robot's setup.json. Every function returns a new Setup that keeps the rules of
// `links::check` in src/cad/links.rs: a part is in one group, a group is moved by one joint,
// groups are never empty and nothing rides on itself.
import type { Assembly, Axis, CadPart, JointKind, JointRole, Setup, SetupJoint } from "./cad";
import type { XYZ } from "./geometry";

export const axes: Axis[] = ["XPlus", "XMinus", "YPlus", "YMinus", "ZPlus", "ZMinus"];
export const vector = (a: Axis): XYZ => {
  const v: XYZ = [0, 0, 0];
  v["XYZ".indexOf(a[0])] = a.endsWith("Plus") ? 1 : -1;
  return v;
};
export const dot = (a: XYZ, b: XYZ) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: XYZ, b: XYZ): XYZ => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const opposite = (a: Axis) => (a[0] + (a.endsWith("Plus") ? "Minus" : "Plus")) as Axis;

/**
 * A new top side. The front stays unless it now points up or down; then it takes the direction
 * the old top or bottom left free, so one press is one quarter turn.
 */
export function turnUp(s: Setup, up: Axis): Setup {
  const front = s.front[0] !== up[0] ? s.front : up === s.front ? opposite(s.up) : s.up;
  return { ...s, up, front };
}

/** Same name, box and mass source: copies of one part, edited together. */
export type PartRow = { key: string; ids: number[]; part: CadPart; mass: number; set: boolean; catalog?: string; ignored: boolean; /** The team catalog row that set it. */ team?: string };
const size = (p: CadPart) => p.box[1].map((v, i) => Math.round((v - p.box[0][i]) * 1000)).sort((a, b) => a - b).join("x");
export function partRows(a: Assembly, s: Setup): PartRow[] {
  const said = new Map(s.parts.map((p) => [p.part, p]));
  const rows = new Map<string, PartRow>();
  for (const part of a.parts) {
    const o = said.get(part.id),
      mass = o?.mass ?? part.mass,
      catalog = o?.catalog ?? part.catalog,
      ignored = !!o?.ignored;
    // Copies turned another way have the same sorted size; a different override splits them.
    const key = [part.name.replace(/[ _-]?(?:<\d+>|\(\d+\)|:\d+)$/, ""), size(part), part.mass_from, mass.toFixed(4), catalog, ignored, o?.team].join("|");
    const row = rows.get(key);
    if (row) row.ids.push(part.id);
    else rows.set(key, { key, ids: [part.id], part, mass, set: o?.mass !== undefined, catalog, ignored, team: o?.team });
  }
  return [...rows.values()];
}
/** A mass nobody measured or looked up, which the setup has not answered either. */
export const guessed = (r: PartRow) => r.part.mass_from === "Assumed" && !r.set && !r.ignored;
export function findParts(rows: PartRow[], query: string, sort: "mass" | "name", onlyGuessed = false): PartRow[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const text = (r: PartRow) => [r.part.name, ...r.part.path, r.part.part_number, r.part.material].join(" ").toLowerCase();
  return rows
    .filter((r) => (!onlyGuessed || guessed(r)) && words.every((w) => text(r).includes(w)))
    .sort((x, y) => (sort === "name" ? x.part.name.localeCompare(y.part.name) : y.mass * y.ids.length - x.mass * x.ids.length) || x.part.id - y.part.id);
}
export type Override = { mass?: number; catalog?: string; ignored?: boolean };
/** Writes part overrides. An undefined value takes that override away; an empty one is dropped. */
export function override(s: Setup, ids: number[], change: Override): Setup {
  const mine = new Set(ids);
  const kept = s.parts.filter((p) => !mine.has(p.part));
  const old = new Map(s.parts.map((p) => [p.part, p]));
  const next = ids
    // A mass or a part chosen by hand is no longer the team catalog's, and neither is leaving it out or putting it back.
    .map((part) => ({ ...old.get(part), ...change, part, ...("mass" in change || "catalog" in change ? { team: undefined } : {}), ...("ignored" in change ? { team_out: undefined, team_in: change.ignored === false && old.get(part)?.team !== undefined ? true : undefined } : {}) }))
    .map((p) => Object.fromEntries(Object.entries(p).filter(([k, v]) => v !== undefined && !(k === "ignored" && !v))) as Setup["parts"][number])
    .filter((p) => Object.keys(p).length > 1);
  return { ...s, parts: [...kept, ...next].sort((a, b) => a.part - b.part) };
}
export const ignoredParts = (s: Setup) => new Set(s.parts.filter((p) => p.ignored).map((p) => p.part));

// --- Groups and joints --------------------------------------------------------------------
export const groupOf = (s: Setup, part: number) => s.groups.findIndex((g) => g.parts.includes(part));
export const jointOfGroup = (s: Setup, group: number) => s.joints.findIndex((j) => j.group === group);
/** The joint that moves a part, or -1 for the frame. */
export const jointOf = (s: Setup, part: number) => {
  const g = groupOf(s, part);
  return g < 0 ? -1 : jointOfGroup(s, g);
};
/** Everything a joint carries: its own parts and those of joints riding on it. */
export function carried(s: Setup, joint: number): number[] {
  const out: number[] = [],
    seen = new Set<number>();
  const walk = (g: number) => {
    if (seen.has(g) || !s.groups[g]) return;
    seen.add(g);
    out.push(...s.groups[g].parts);
    s.joints.forEach((j) => j.parent === g && walk(j.group));
  };
  if (s.joints[joint]) walk(s.joints[joint].group);
  return out;
}
/** Groups a joint can ride on: any that does not itself ride on this joint. */
export function rides(s: Setup, joint: number): number[] {
  const under = new Set<number>();
  const walk = (g: number) => {
    if (under.has(g)) return;
    under.add(g);
    s.joints.forEach((j) => j.parent === g && walk(j.group));
  };
  walk(s.joints[joint].group);
  return s.groups.map((_, i) => i).filter((i) => !under.has(i) && jointOfGroup(s, i) >= 0);
}
/** Drops one group: what rode on it rides on what carried it, and later groups move up one. */
function dropGroup(s: Setup, group: number): Setup {
  const mover = s.joints.find((j) => j.group === group);
  const shift = (g: number) => (g > group ? g - 1 : g);
  return {
    ...s,
    groups: s.groups.filter((_, i) => i !== group),
    joints: s.joints
      .filter((j) => j.group !== group)
      .map((j) => {
        const parent = j.parent === group ? mover?.parent : j.parent;
        const { parent: _, ...rest } = j;
        return { ...rest, group: shift(j.group), ...(parent === undefined || parent === null ? {} : { parent: shift(parent) }) };
      }),
  };
}
export const removeJoint = (s: Setup, joint: number) => dropGroup(s, s.joints[joint].group);
/** Takes parts out of whatever group holds them, back onto the frame. */
export function toFrame(s: Setup, parts: number[]): Setup {
  const mine = new Set(parts);
  let out: Setup = { ...s, groups: s.groups.map((g) => ({ ...g, parts: g.parts.filter((p) => !mine.has(p)) })) };
  for (let i = out.groups.length - 1; i >= 0; i--) if (!out.groups[i].parts.length) out = dropGroup(out, i);
  return out;
}
/** Gives a joint more parts, from the frame or from other joints. */
export function toJoint(s: Setup, joint: number, parts: number[]): Setup {
  const group = s.groups[s.joints[joint].group];
  const have = new Set(group.parts);
  const more = parts.filter((p) => !have.has(p));
  if (!more.length) return s;
  // The joint's own group is never emptied here, but its number can change as others empty.
  const cut = toFrame(s, more);
  return { ...cut, groups: cut.groups.map((g) => (g.parts[0] === group.parts[0] ? { ...g, parts: [...g.parts, ...more].sort((a, b) => a - b) } : g)) };
}
export const changeJoint = (s: Setup, joint: number, change: Partial<SetupJoint>): Setup => ({
  ...s,
  joints: s.joints.map((j, i) => (i === joint ? (Object.fromEntries(Object.entries({ ...j, ...change }).filter(([, v]) => v !== undefined)) as SetupJoint) : j)),
});

const boxOf = (a: Assembly, parts: number[]) => {
  const lo: XYZ = [Infinity, Infinity, Infinity],
    hi: XYZ = [-Infinity, -Infinity, -Infinity];
  for (const p of parts)
    for (let k = 0; k < 3; k++) {
      lo[k] = Math.min(lo[k], a.parts[p].box[0][k]);
      hi[k] = Math.max(hi[k], a.parts[p].box[1][k]);
    }
  return [lo, hi] as const;
};
export const centre = (a: Assembly, parts: number[]): XYZ => {
  const [lo, hi] = boxOf(a, parts);
  return [0, 1, 2].map((k) => (lo[k] + hi[k]) / 2) as XYZ;
};
/** A round part's own axis: the CAD direction across which its box is square, longest first for ties. */
export function roundAxis(a: Assembly, part: number): XYZ | null {
  const [lo, hi] = a.parts[part].box;
  const d = [0, 1, 2].map((k) => hi[k] - lo[k]);
  let best: number | null = null;
  for (let k = 0; k < 3; k++) {
    const [p, q] = [d[(k + 1) % 3], d[(k + 2) % 3]];
    if (Math.abs(p - q) > 0.02 * Math.max(p, q) + 1e-4) continue;
    if (best === null || Math.abs(d[k] - p) > Math.abs(d[best] - d[(best + 1) % 3])) best = k;
  }
  if (best === null) return null;
  return [0, 1, 2].map((k) => (k === best ? 1 : 0)) as XYZ;
}
const kinds: Partial<Record<JointRole, JointKind>> = { Elevator: "Slider", Climber: "Slider" };
/**
 * A new joint that moves `parts`. Its axle comes from the roundest thing picked, else from what
 * the role usually does; the user can change it.
 */
export function addJoint(a: Assembly, s: Setup, parts: number[], role: JointRole, name: string): Setup {
  const cut = toFrame(s, parts);
  const kind = kinds[role] ?? "Revolute";
  const up = vector(cut.up),
    side = cross(up, vector(cut.front));
  const round = parts.map((p) => roundAxis(a, p));
  const at = round.findIndex((v) => v);
  const axis = kind === "Slider" || role === "Turret" ? up : (round[at] ?? side);
  const used = new Set(cut.joints.map((j) => j.name));
  let label = name;
  for (let n = 2; used.has(label); n++) label = `${name} ${n}`;
  return {
    ...cut,
    groups: [...cut.groups, { name: label, parts: [...parts].sort((x, y) => x - y) }],
    joints: [...cut.joints, { name: label, kind, role, group: cut.groups.length, origin: centre(a, at >= 0 && kind === "Revolute" ? [parts[at]] : parts), axis }],
  };
}
/** Copies one joint's motor, motor count and ratio to every joint with the same role. */
export const sameDrive = (s: Setup, joint: number): Setup => {
  const { role, motor, motors, ratio } = s.joints[joint];
  return s.joints.reduce((out, j, i) => (j.role === role ? changeJoint(out, i, { motor, motors, ratio }) : out), s);
};
/** The mass the match would use before weighing: overrides win, ignored parts count nothing. */
export function totals(a: Assembly, s: Setup) {
  const rows = partRows(a, s).filter((r) => !r.ignored);
  const add = (list: PartRow[]) => list.reduce((n, r) => n + r.mass * r.ids.length, 0);
  return { mass: add(rows), guess: add(rows.filter(guessed)), guesses: rows.filter(guessed).reduce((n, r) => n + r.ids.length, 0) };
}
/** A selection with these parts added, or taken away when it has them all already. */
export function toggled(selected: ReadonlySet<number>, parts: readonly number[]): Set<number> {
  const next = new Set(selected),
    all = parts.every((p) => selected.has(p));
  parts.forEach((p) => (all ? next.delete(p) : next.add(p)));
  return next;
}
