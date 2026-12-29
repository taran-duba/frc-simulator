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
  parts: { part: number; mass?: number; catalog?: string; ignored?: boolean }[];
  groups: CadGroup[];
  joints: SetupJoint[];
};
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
export type CadOpen = { assembly: Assembly; setup: Setup; derived: Derived | null; error?: string };
/** `cad_setup`: saved either way; `error` says what still has to change. */
export type CadSaved = { derived: Derived | null; error?: string };
/** `cad_parts {query, kind?, limit?}`. */
export type CatalogPart = { id: string; kind: string; vendor: string; label: string; mass?: number; basis: "vendor" | "estimate"; source: string; note?: string };
export type OnshapeStatus = { saved: boolean; host: string };
/** `robot_ingest`. `public` is the user's yes to a public Onshape document, only for "pack". */
export type RobotSource =
  | { source: "step" | "solidworks"; paths?: string[] }
  | { source: "onshape"; link: string }
  | { source: "pack"; paths?: string[]; keep: boolean; public: boolean };
