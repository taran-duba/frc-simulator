/**
 * What the robot CAD operations exchange with Rust (src/cad.rs, docs/PROTOTYPING_SPEC.md 7).
 * Field names are the engine's; positions are metres in the CAD's own frame unless said otherwise.
 */
import type { XYZ } from "./geometry";
import type { Finding } from "./bench";
export type Quat = [number, number, number, number];
export type Placement = { position: XYZ; rotation: Quat };
export type SourceKind = "Step" | "Onshape" | "SolidWorks";
export type Axis = "XPlus" | "XMinus" | "YPlus" | "YMinus" | "ZPlus" | "ZMinus";
export type JointKind = "Revolute" | "Slider";
export type JointRole =
  | "DriveWheel"
  | "IntakeRoller"
  | "IntakeDeploy"
  | "Feeder"
  | "ShooterWheel"
  | "Hood"
  | "Turret"
  | "Elevator"
  | "Arm"
  | "Climber"
  | "Other";
export type CadPart = {
  id: number;
  name: string;
  path: string[];
  part_number?: string;
  material?: string;
  component?: number;
  box: [XYZ, XYZ];
  /** The part's triangles in the index file: first triangle and how many. */
  first: number;
  count: number;
  /** #RRGGBB */
  color?: string;
  volume: number;
  mass: number;
  mass_from: "Cad" | "Catalog" | "Material" | "Assumed";
  com: XYZ;
  inertia: number[];
  /** Id of a recognized catalog part. */
  catalog?: string;
};
export type Assembly = {
  version: number;
  id: string;
  source: { kind: SourceKind; name: string; document?: string; exporter?: string };
  parts: CadPart[];
  mates: { name: string; kind: string; a: number; b?: number; origin: XYZ; axis: XYZ; limits?: [number, number] }[];
  relations: { name: string; kind: string; a: number; b: number; ratio: number }[];
  bounds: [XYZ, XYZ];
  triangles: number;
  notes: string[];
};
export type CadGroup = { name: string; parts: number[] };
export type SetupJoint = {
  name: string;
  kind: JointKind;
  role: JointRole;
  /** The group that moves, and the one it moves against (absent: the chassis). */
  group: number;
  parent?: number;
  origin: XYZ;
  axis: XYZ;
  limits?: [number, number];
  motor?: string;
  motors?: number;
  ratio?: number;
  /** Joint position when the part is folded in, within `limits`. Absent: the import picks the end by the role and says which. */
  stowed?: number;
};
export type Setup = {
  version: number;
  up: Axis;
  front: Axis;
  bumper: number;
  /** The robot's weighed mass, kg. It scales every part so the total matches. */
  weighed?: number;
  /** `team` is the label of the team catalog row that set the part. */
  parts: { part: number; mass?: number; catalog?: string; ignored?: boolean; team?: string; /** Left out by a team catalog row, not by the user. */ team_out?: boolean; /** Put back by the user although a row leaves it out. */ team_in?: boolean }[];
  groups: CadGroup[];
  joints: SetupJoint[];
  /** Entries of the team's own catalog that parts here use. Written by the engine only. */
  team?: unknown[];
  /** The import this one took its setup from. */
  revises?: { from: string; name: string; number: number };
};
/** What became of a setup on a later revision (src/cad/revise.rs). */
export type Lines = { count: number; some: string[] };
export type Carried = {
  from: string;
  from_name: string;
  to: string;
  same: number;
  moved: Lines;
  reshaped: Lines;
  renamed: Lines;
  added: Lines;
  removed: Lines;
  kept: string[];
  check: string[];
  lost: string[];
  new: string[];
};
/** `cad_team`: the team's own parts catalog, when one is loaded. */
export type TeamStatus = { name: string; rows: number; /** Lines that start with # and look like a row. They were skipped as comments. */ skipped?: string[] } | null;
/** What applying the team catalog to one robot did. */
export type TeamApplied = { parts: number; rows: number; guessed_before: number; guessed_after: number; kept: number; unclear: { part: string; rows: string[] }[]; hollow: string[]; /** Parts a row leaves out that the user put back. */ put_back?: string[]; /** Joints that got their motor from the catalog, and joints whose motor is not what it gives. */ joints_set?: string[]; joints_differ?: string[] };
/** `cad_exporter`: what this computer can do about SolidWorks. */
export type ExporterInfo = { system: "windows" | "mac" | "other"; bundled: boolean; /** Custom properties this team keeps its part numbers in. */ numbers?: string[] };
/** `cad_checklist`: the list for the cut (src/bench/cut.rs). */
export type CutState = "Done" | "Open" | "Failed" | "Note";
export type CutItem = { state: CutState; title: string; lines?: string[] };
export type Checklist = { robot: string; revision: number; ready: boolean; says: string; /** Mechanisms with a current, passing test, and moving mechanisms with none. */ tested: string[]; untested: string[]; /** Of the untested, those the bench cannot test at all, such as a climber. */ beyond?: string[]; /** Named and not held against the robot: rollers with no motor, bare shafts with the joint they go along with, and the drive. */ idlers?: string[]; along?: string[]; drive?: string[]; items: CutItem[]; mechanisms: { name: string; /** Last worked on in an earlier revision. */ earlier?: boolean; items: CutItem[] }[] };
export type RobotCadJoint = {
  name: string;
  kind: JointKind;
  role: JointRole;
  /** Robot frame: origin at the centre of profile.size, X forward, Y left, Z up. */
  origin: XYZ;
  axis: XYZ;
  limits?: [number, number];
  parent?: number;
  /** Ranges of part ids this joint moves, first and last included. */
  parts: [number, number][];
};
/** What a season's robot carries. `placement` takes the CAD's frame to the robot's. */
export type RobotCad = {
  id: string;
  name: string;
  placement: Placement;
  /** Height of the box the robot drives on; the solids are above it. */
  base: number;
  solids: XYZ[][];
  inertia?: XYZ;
  joints: RobotCadJoint[];
  hidden?: [number, number][];
  /** Parts that move in a match and collide where they are. The snapshot says where each stands. */
  moving?: RobotCadMoving[];
};
/** Rust `CadMoving`: `solids` are given at joint position 0; `joint` is its entry of `joints`. */
export type RobotCadMoving = Pick<RobotCadJoint, "name" | "kind" | "role" | "origin" | "axis"> & {
  stowed: number;
  extended: number;
  parent?: number | null;
  joint?: number | null;
  solids: XYZ[][];
};
export type Derived = { cad: RobotCad; findings: Finding[]; notes: string[] };
export type CadEntry = { id: string; name: string; kind: SourceKind; parts: number; mass: number; imported: string };
/** `cad_open`. `derived` is null, with `error`, while the setup cannot be used. */
export type CadOpen = {
  assembly: Assembly;
  setup: Setup;
  derived: Derived | null;
  error?: string;
  /** How this import came from the one before it, when its setup was carried over. */
  revision?: Carried | null;
  /** Robots on this computer that look like an earlier revision of this one, best first. */
  earlier?: { id: string; name: string; share: number }[];
  /** With `cad_team_apply`. */
  applied?: TeamApplied;
};
/** `cad_setup`: saved either way; `error` says what still has to change. */
export type CadSaved = { derived: Derived | null; error?: string };
/** `cad_parts {query, kind?, limit?}`. */
export type CatalogPart = { id: string; kind: string; vendor: string; label: string; mass?: number; basis: "vendor" | "estimate"; source: string; note?: string };
export type OnshapeStatus = { saved: boolean; host: string };
/** `robot_ingest`. `public` is the user's yes to a public Onshape document, only for "pack". */
export type RobotSource = (
  | { source: "step" | "solidworks"; paths?: string[] }
  /** Windows only: runs the exporter against the SolidWorks that is open, then imports its file. */
  | { source: "exporter" }
  | { source: "onshape"; link: string }
  | { source: "pack"; paths?: string[]; keep: boolean; public: boolean }
) & {
  /** Id of an earlier import of the same robot. Its setup is carried over to the new one. */
  revises?: string;
};
