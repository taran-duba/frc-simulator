import type { Season, Tag } from "./types";
import type { XYZ } from "./geometry";
import { tagPose } from "./geometry";

export const groups = {
  blocks: "Collider",
  targets: "Scoring volume",
  spawns: "Piece spawn",
  robots: "Robot start",
  stations: "Station",
  sources: "Supply outlet",
  cad: "CAD registration",
  tags: "Tag landmark",
};
export type Group = keyof typeof groups;
export type Selection = { kind: Group; index: number };
export type Edit = { selection: Selection; values: string[] };
export function pieces(s: Season) {
  return [s.piece, ...(s.extra_pieces ?? [])];
}
function spawn(s: Season, index: number) {
  for (const kind of pieces(s)) {
    if (index < kind.spawns.length) return { kind, index };
    index -= kind.spawns.length;
  }
}
export function labels(s: Season, tags: Tag[], kind: Group) {
  if (kind === "spawns")
    return pieces(s).flatMap((p) =>
      p.spawns.map((_, i) => p.id + " " + (i + 1)),
    );
  if (kind === "tags") return tags.map((t) => "ID " + t.ID);
  if (kind === "cad") return ["Field mesh"];
  return (s[kind] ?? []).map((item) => item.id);
}
export function fields(
  s: Season,
  tags: Tag[],
  { kind, index }: Selection,
): [string[], number[]] | undefined {
  const xyz = ["X", "Y", "Z"];
  switch (kind) {
    case "cad":
      return [
        [...xyz, "Roll", "Pitch", "Yaw"],
        [...s.cad_offset, ...s.cad_rotation],
      ];
    case "tags":
      return tags[index] && [xyz, tagPose(tags[index]).position];
    case "robots":
      return s.robots[index] && [["X", "Y", "Heading"], s.robots[index].start];
    case "spawns": {
      const entry = spawn(s, index);
      return entry && [xyz, entry.kind.spawns[entry.index]];
    }
    case "sources": {
      const a = s.sources?.[index];
      return a && [xyz, a.outlet];
    }
    case "stations": {
      const a = s.stations?.[index];
      return a && [xyz, a.center];
    }
    case "blocks": {
      const a = s.blocks[index];
      return (
        a && [
          [
            ...xyz,
            "Length",
            "Width",
            "Height",
            "Pitch",
            ...(a.yaw != null ? ["Yaw"] : []),
          ],
          [...a.center, ...a.size, a.pitch, ...(a.yaw != null ? [a.yaw] : [])],
        ]
      );
    }
    case "targets": {
      const a = s.targets[index];
      return (
        a && [
          [...xyz, "Radius", "Points"],
          [...a.center, a.radius, a.points],
        ]
      );
    }
  }
}
export function position({ selection, values }: Edit): XYZ | undefined {
  if (values.some((v) => !v.trim() || !Number.isFinite(Number(v)))) return;
  return [+values[0], +values[1], selection.kind === "robots" ? 0 : +values[2]];
}
// Work on a project copy. Only the Rust apply command can replace the running world.
export function revise(s: Season, edit: Edit): Season {
  const { kind, index } = edit.selection;
  const axes = position(edit);
  if (
    !axes ||
    kind === "tags" ||
    fields(s, [], edit.selection)?.[0].length !== edit.values.length
  )
    throw Error("Select a field object and enter finite coordinates.");
  const next = structuredClone(s);
  const values = edit.values.map(Number);
  switch (kind) {
    case "robots":
      next.robots[index].start = [axes[0], axes[1], values[2]];
      break;
    case "spawns":
      {
        const entry = spawn(next, index)!;
        entry.kind.spawns[entry.index] = axes;
      }
      break;
    case "sources":
      next.sources![index].outlet = axes;
      break;
    case "stations":
      next.stations![index].center = axes;
      break;
    case "blocks":
      Object.assign(next.blocks[index], {
        center: axes,
        size: values.slice(3, 6),
        pitch: values[6],
        ...(values.length > 7 ? { yaw: values[7] } : {}),
      });
      break;
    case "targets":
      Object.assign(next.targets[index], {
        center: axes,
        radius: values[3],
        points: values[4],
      });
      break;
    case "cad":
      next.cad_offset = axes;
      next.cad_rotation = [values[3], values[4], values[5]];
      break;
  }
  return next;
}

// Copy the edited geometry into a new entry. Rust validates the complete
// candidate before replacing the project, including cross-object references.
export function duplicate(s: Season, edit: Edit, id: string): Season {
  const { kind, index } = edit.selection;
  const changed = revise(s, edit);
  const next = structuredClone(s);
  if (kind === "spawns") {
    const src = spawn(changed, index)!;
    spawn(next, index)!.kind.spawns.push(src.kind.spawns[src.index]);
  } else if (kind === "blocks" || kind === "targets" ||
             kind === "stations" || kind === "sources") {
    const entries: { id: string }[] = next[kind]!;
    entries.push({ ...changed[kind]![index], id });
  } else {
    throw Error("Use a new definition for layout or robot changes.");
  }
  return next;
}
