import { inUnits } from "./engineText";
// How robot CAD reads on screen: roles, directions, findings and errors in plain words.
import type { Finding } from "./bench";
import type { Assembly, Axis, CadPart, JointRole, Setup, SetupJoint, SourceKind } from "./cad";
import type { XYZ } from "./geometry";
import type { Robot } from "./types";
import { num, show, unit, type UnitSystem } from "./units";
import { axes, cross, dot, vector } from "./cadSetup";

/** In the order they are listed; `does` completes "This joint ...". */
export const roles: { id: JointRole; label: string; many: string; does: string }[] = [
  { id: "DriveWheel", label: "Drive wheel", many: "Drive wheels", does: "rolls the robot along the floor" },
  { id: "IntakeRoller", label: "Intake roller", many: "Intake rollers", does: "pulls pieces in" },
  { id: "IntakeDeploy", label: "Intake that swings or slides out", many: "Intakes that swing or slide out", does: "moves the whole intake in and out" },
  { id: "Feeder", label: "Feeder", many: "Feeders", does: "moves pieces inside the robot" },
  { id: "ShooterWheel", label: "Shooter wheel", many: "Shooter wheels", does: "throws pieces" },
  { id: "Hood", label: "Hood", many: "Hoods", does: "changes the shot angle" },
  { id: "Turret", label: "Turret", many: "Turrets", does: "turns the shooter" },
  { id: "Elevator", label: "Elevator", many: "Elevators", does: "lifts straight up" },
  { id: "Arm", label: "Arm", many: "Arms", does: "swings to reach" },
  { id: "Climber", label: "Climber", many: "Climbers", does: "lifts the robot at the end" },
  { id: "Other", label: "Something else", many: "Other moving parts", does: "moves, but the match does not use it" },
];
export const roleOf = (id: JointRole) => roles.find((r) => r.id === id)!;

export const sources: Record<SourceKind, string> = { Step: "STEP file", Onshape: "Onshape", SolidWorks: "SolidWorks" };

/** "X" with a sign, the way the CAD program labels it. */
export const axisName = (a: Axis) => (a.endsWith("Plus") ? "+" : "-") + a[0];

/** Which side of the robot, as it is set up now, a CAD direction points to. */
export function sideOf(a: Axis, up: Axis, front: Axis) {
  const v = vector(a),
    f = vector(front),
    u = vector(up);
  const along: [XYZ, string][] = [
    [f, "front"],
    [cross(u, f), "left side"],
    [u, "top"],
  ];
  for (const [d, name] of along) {
    const k = dot(v, d);
    if (k > 0.5) return name;
    if (k < -0.5) return { front: "back", "left side": "right side", top: "bottom" }[name]!;
  }
  return "";
}
const order = ["top", "front", "back", "left side", "right side", "bottom"];
/** Every direction, always named in the same order, for choosing the top. */
export const tops = (up: Axis, front: Axis): Axis[] => [...axes].sort((a, b) => order.indexOf(sideOf(a, up, front)) - order.indexOf(sideOf(b, up, front)));
/** The four directions `front` can take, starting with the current one and going round to the left. */
export function fronts(up: Axis, front: Axis): Axis[] {
  const round = ["front", "left side", "back", "right side"];
  return axes.filter((a) => a[0] !== up[0]).sort((a, b) => round.indexOf(sideOf(a, up, front)) - round.indexOf(sideOf(b, up, front)));
}

/** An axis in the robot's own directions, or null when it is slanted. */
export function axisWords(axis: XYZ, up: Axis, front: Axis): "Left to right" | "Front to back" | "Up and down" | null {
  const u = vector(up),
    f = vector(front);
  if (Math.abs(dot(axis, u)) > 0.98) return "Up and down";
  if (Math.abs(dot(axis, f)) > 0.98) return "Front to back";
  return Math.abs(dot(axis, cross(u, f))) > 0.98 ? "Left to right" : null;
}

/** One line under a joint's name. */
export function jointLine(j: SetupJoint, setup: Setup, motor: (id: string) => string) {
  const words = axisWords(j.axis, setup.up, setup.front);
  const moves = j.kind === "Slider" ? "Slides" : "Turns";
  const slides = { "Up and down": " up and down", "Front to back": " front to back", "Left to right": " side to side" };
  const turns = { "Up and down": " like a turntable", "Front to back": " on a front to back axle", "Left to right": " on a side to side axle" };
  const about = j.kind === "Slider" ? (words ? slides[words] : " at a slant") : words ? turns[words] : " on a slanted axle";
  const power = j.motor ? `, ${(j.motors ?? 1) > 1 ? j.motors + " × " : ""}${motor(j.motor)}${j.ratio ? ` at ${num(j.ratio)}:1` : ""}` : j.role === "DriveWheel" ? ", no motor set yet" : "";
  return moves + about + power;
}

export const massFrom: Record<CadPart["mass_from"], { label: string; says: string }> = {
  Cad: { label: "From the CAD", says: "The CAD file gave this mass." },
  Catalog: { label: "Parts catalog", says: "The maker's weight for this part, from the catalog in this app." },
  Material: { label: "Material", says: "Worked out from the part's shape and material." },
  Assumed: { label: "Guess", says: "No material in the CAD, so the density is a guess." },
};

// --- Findings -----------------------------------------------------------------------------
const drives = { Swerve: "Swerve", Differential: "Tank" } as Record<string, string>;
/** What each finding is called and how its value reads. Unknown ones keep their field name. */
const readers: Record<string, { label: string; kind?: "length" | "speed" | "mass" }> = {
  "/profile/size": { label: "Size with bumpers", kind: "length" },
  "/profile/mass": { label: "Mass", kind: "mass" },
  "/build": { label: "Bumpers and battery" },
  "/profile/com": { label: "Balance point" },
  "/profile/drive": { label: "Drivetrain" },
  "/profile/speed": { label: "Top speed", kind: "speed" },
  "/power": { label: "Drive motors" },
  "/equipment/intake": { label: "Has an intake" },
  "/equipment/intake_edge": { label: "Intake side" },
  "/equipment/intake_width": { label: "Intake width", kind: "length" },
  "/profile/intake": { label: "Intake reach", kind: "length" },
  "/equipment/shooter": { label: "Has a shooter" },
  "/profile/outlet": { label: "Where shots leave" },
  "/arm/reach": { label: "Arm reach", kind: "length" },
  "/arm/height": { label: "Arm height", kind: "length" },
  "/arm/lift": { label: "Climb lift", kind: "length" },
  "/equipment/climb": { label: "Can climb" },
};
export const findingLabel = (field: string) => readers[field]?.label ?? field;
export const unset = "Not set";
const signed = (v: number, plus: string, minus: string, u: UnitSystem) =>
  Math.abs(v) < 0.005 ? null : `${show(Math.abs(v), "length", u)} ${v > 0 ? plus : minus}`;
/** The engine measures from the middle of the box; people measure up from the floor. */
const offset = (v: unknown, tall: number, u: UnitSystem) => {
  if (!Array.isArray(v)) return "";
  return [`${show(v[2] + tall / 2, "length", u)} up`, signed(v[0], "forward", "back", u), signed(v[1], "left", "right", u)].filter(Boolean).join(", ");
};
/** A finding's value, or the robot's own value for the same field, as text. `tall` is the height of the robot it belongs to. */
export function findingValue(field: string, value: unknown, u: UnitSystem, tall = 0): string {
  if (value === undefined || value === null) return unset;
  if (field === "/profile/size" && Array.isArray(value)) {
    const x = unit("length", u);
    return value.map((v: number) => num(v * x.k)).join(" × ") + " " + x.label;
  }
  if (field === "/build") {
    const b = value as NonNullable<Robot["build"]>;
    return `${show(b.bumper_mass, "mass", u)} and ${show(b.battery_mass, "mass", u)}`;
  }
  if (field === "/power") {
    const d = (value as NonNullable<Robot["power"]>).drive;
    return `${d.count} × ${d.motor.replace(/-/g, " ")}, ${num(d.ratio)} to 1`;
  }
  if (field === "/profile/com" || field === "/profile/outlet") return offset(value, tall, u);
  if (field === "/profile/drive") return drives[String(value)] ?? String(value);
  if (typeof value === "boolean") return value ? "Yes" : "No";
  const kind = readers[field]?.kind;
  if (typeof value === "number") return kind ? show(value, kind, u) : num(value);
  return typeof value === "string" ? value : JSON.stringify(value);
}
/** The robot's present value for a finding's field. */
export function presentValue(r: Robot, field: string): unknown {
  const [, block, key] = field.split("/");
  if (block === "build") return r.build;
  if (block === "power") return r.power;
  const owner = { profile: r.profile, equipment: r.equipment, arm: r.arm }[block] as Record<string, unknown> | null | undefined;
  return owner?.[key];
}
export type FindingRow = { field: string; label: string; value: string; was: string | null; basis: Finding["basis"]; source: string; from: string; fixed: boolean };
/** Rows for the review list. `was` is null when the robot already has that value. `weighed` is set when the person entered the mass. */
export function findingRows(findings: Finding[], r: Robot, u: UnitSystem, weighed = false): FindingRow[] {
  const size = findings.find((f) => f.field === "/profile/size")?.value as number[] | undefined;
  return findings.map((f) => {
    const value = findingValue(f.field, f.value, u, size?.[2]),
      was = findingValue(f.field, presentValue(r, f.field), u, r.profile.size[2]);
    return { field: f.field, label: findingLabel(f.field), value, was: was === value ? null : was, basis: f.basis, source: weighed && f.field === "/profile/mass" ? "You weighed it" : basisWords[f.basis], from: f.from, fixed: f.field === "/profile/size" };
  });
}
/** Where a number came from. The same words as `massFrom`, so a guess is called one everywhere. */
export const basisWords: Record<Finding["basis"], string> = { Cad: "From the CAD", Parts: "Parts catalog", Assumed: "Guess" };

// --- Errors -------------------------------------------------------------------------------
/** What to do next, for codes whose own sentence does not already say it. */
const next: [RegExp, string][] = [
  [/^E_ONSHAPE_KEYS/, "Check both keys, or make a new one in Onshape."],
  [/^E_ONSHAPE_LINK/, "Open the assembly tab in Onshape and copy the whole address."],
  [/^E_ONSHAPE_ACCESS(?!.*\bimport that\b)/, "Open the link in your browser. If you can see it, make a copy of the document and use that link."],
  [/^E_ONSHAPE_QUOTA/, "Export a STEP file from Onshape and import that instead."],
  [/^E_ONSHAPE_NETWORK/, "Check your internet connection, then try again."],
  [/^E_ONSHAPE_(BUSY|SERVER|REPLY)(?!.*\bimport (that|it)\b)/, "Wait a minute, then try again."],
  [/^E_ONSHAPE_CONVERT/, "Ask for a STEP file of the robot and import that instead."],
  [/^E_(MESH|CAD assembly\.json|CAD mates)/, "Import the robot again. If that does not help, export a new file from your CAD program."],
  [/^E_(VERSION|STALE)/, "Import the robot again."],
  [/^E_(CAD|FILE).*\b(more than|limit)\b/, "Leave out screws and other small parts in your CAD program, then export it again."],
  [/^E_CAD (this is not|the STEP file|the assembly is nested)/, "Save the assembly as STEP again in your CAD program and try that file."],
  [/^E_DEFINITION/, "Run the newest SolidWorks exporter again and pick the file it makes."],
  [/^E_FILE expected/, "Choose the file again."],
  [/^E_WRITE/, "Check that this computer has free disk space, then try again."],
  [/^E_STEP (?!choose)/, "Export the STEP file again from your CAD program and try that one."],
  [/^E_BUNDLE/, "Run the SolidWorks exporter again and pick the file it makes."],
];
/** Sentences for what the engine says in its own shorthand. */
const plain: [RegExp, string][] = [
  [/^E_(MESH|CAD assembly\.json|CAD mates)/, "The files of this robot are damaged or not complete."],
  [/^E_FILE expected/, "That is a folder or a shortcut, not a file."],
  [/^E_DEFINITION/, "This SolidWorks file has something in it the app cannot read."],
];
export type Trouble = { code: string; text: string; next?: string; cancelled?: boolean };
/** An operation's error string as a stable code, its sentence and what to do about it. */
export function trouble(e: unknown): Trouble {
  const raw = String(e instanceof Error ? e.message : e).replace(/^Error:\s*/, "");
  const [, code = "", rest = raw] = /^(E_[A-Z_]+)[:\s]*([\s\S]*)$/.exec(raw) ?? [];
  if (code === "E_STOP" || /cancelled/i.test(raw)) return { code: "E_STOP", text: "Import cancelled. Nothing was changed.", cancelled: true };
  // A crashed reader's exit status means nothing to anyone but a developer.
  const line = (plain.find(([k]) => k.test(raw))?.[1] ?? rest.replace(/^.*?: (?=the STEP reader)/, "").trim()) || "Something went wrong.";
  const text = line[0].toUpperCase() + line.slice(1);
  return { code, text: /[.!?]$/.test(text) ? text : text + ".", next: next.find(([k]) => k.test(raw))?.[1] };
}

/**
 * A sentence about the drawing, in the units a CAD program is set to: millimetres as the engine
 * writes them, or inches. The app's own centimetres would be one more thing to convert.
 */
export const inCad = (text: string, units: UnitSystem): string => (units === "metric" ? text.replace(/(\d) %/g, "$1%") : inUnits(text, units));
