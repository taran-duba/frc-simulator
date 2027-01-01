/**
 * What the mechanism bench exchanges with Rust (src/bench.rs, docs/PROTOTYPING_SPEC.md 5 and 7).
 * A bench is a side view: X forward, Z up, metres; `width` runs across it. All physics is in Rust.
 */
import type { PieceShape } from "./types";
export type P = [number, number];
export type SoftPiece = {
  /** Force at 10 % squash between plates, N. */
  squash: number;
  damping: number;
  max_squash?: number;
};
export type BenchPiece = {
  name: string;
  radius: number;
  mass: number;
  friction: number;
  tube?: { length: number; bore: number };
  shape?: PieceShape;
  soft: SoftPiece;
};
export type Tread = { material: string; depth: number; stiffness: number; friction: number };
export type Motor = {
  motor: string;
  count: number;
  ratio: number;
  volts: number;
  current_limit?: number;
  efficiency?: number;
  /** The motor rides on the pivot that carries the roller, so the arm feels the drive torque the other way round. */
  on_arm?: boolean;
};
type Driven = {
  tread: Tread;
  inertia: number;
  drive?: Motor;
  /** Geared to another roller or belt: its id and the ratio. */
  follows?: [string, number];
  /** Id of the pivot that carries it. */
  on?: string;
};
export type Roller = Driven & { id: string; center: P; radius: number; span?: P };
export type Belt = Driven & { id: string; from: P; to: P; radius: number };
export type Wall = { id: string; points: P[]; thickness: number; friction: number; closed?: boolean; on?: string };
export type Pivot = { id: string; at: P; limits: P; inertia: number; gravity?: number; spring?: number; preload?: number; damping?: number };
export type Bench = {
  version: number;
  name: string;
  width: number;
  side_friction?: number;
  piece: BenchPiece;
  rollers?: Roller[];
  belts?: Belt[];
  walls?: Wall[];
  pivots?: Pivot[];
  floor?: { friction: number; speed: number };
  feed: { at: P; velocity: P; count: number; interval: number; across?: number; along?: number; tilt?: number };
  goal: { from: P; to: P };
  seconds: number;
};
export type Outcome = "Fed" | "Stalled" | "Jammed" | "Lost" | "Missed";
export type RollerLoad = {
  id: string;
  amps: number;
  /** Slowest speed under load as a share of its speed before the piece arrived. */
  slowest: number;
  /** Deepest tread squash, m. */
  tread: number;
};
export type Trial = {
  seed: number;
  pieces: { outcome: Outcome; seconds?: number; exit?: P; squash: number }[];
  loads: RollerLoad[];
};
/** One drawn moment, every 0.01 s. See Frame in src/bench.rs for each layout. */
export type BenchFrame = {
  time: number;
  /** Per piece: x, y, z of every surface node. Empty before it enters and after it leaves. */
  pieces: number[][];
  /** Per piece: how squashed it is now, as a fraction. */
  squash: number[];
  /** Per roller, then per belt: angle (rad) or belt travel (m), speed (rad/s), amps per motor. */
  rollers: [number, number, number][];
  belts: [number, number, number][];
  /** Per roller: radii of the tread outline at even angles. */
  treads: number[][];
  pivots: number[];
};
export type BenchShape = { nodes: number; triangles: [number, number, number][] };
/** `bench_frames`. `trial` arrives with the last frame. */
export type BenchFrames = { frames: BenchFrame[]; done: boolean; trial?: Trial };
export type Spread = { mean: number; median: number; sd?: number; min: number; max: number };
export type Report = {
  name: string;
  trials: number;
  pieces: number;
  fed: number;
  stalled: number;
  jammed: number;
  lost: number;
  missed: number;
  /** Share of pieces that got through, and its 95 % interval. */
  success: number;
  low: number;
  high: number;
  feed?: Spread;
  speed?: Spread;
  angle?: Spread;
  per_second?: number;
  squash: number;
  loads: RollerLoad[];
  warnings: string[];
  runs: Trial[];
};
export type ReportStatus = { done: number; total: number; report?: Report; stamp?: Stamp; error?: string };
/** One robot setting something supports: a JSON pointer into the robot, and what it rests on. */
export type Finding = { field: string; value: unknown; basis: "Cad" | "Parts" | "Assumed"; from: string };
export type Stage = "Intake" | "Feed" | "Shooter";
export type TreadMaterial = { name: string; shore: number; modulus: number; fill: number; depth: number; stiffness: number; friction: number; note: string };
export type PiecePreset = { id: string; season: string; piece: BenchPiece; measured: string; estimated: string };
export type MotorOption = { id: string; label: string; free_speed: number; stall_torque: number; stall_current: number; basis: "vendor" | "estimate"; source: string };
/** `game` holds the pieces of the game that is open, `game_name` its id. */
export type BenchPresets = { examples: Bench[]; treads: TreadMaterial[]; pieces: PiecePreset[]; game?: PiecePreset[]; game_name?: string; motors: MotorOption[] };
/** One setting tried at several values (src/bench/sweep.rs). Moves and radii are in metres. */
export type Knob = "Along" | "Up" | "Radius" | "Volts" | "Ratio" | "CurrentLimit";
export type Sweep = { part: string; knob: Knob; values: number[] };
export type Verdict = "Feeds" | "Unsure" | "Stalls" | "Jams" | "Loses" | "Misses" | "Invalid";
export type SweepPoint = { value: number; verdict: Verdict; report?: Report; problem?: string; shares?: number[]; gap?: number };
export type Swept = {
  sweep: Sweep;
  /** What the sketch has now. Absent when it has no such value. */
  current?: number;
  trials: number;
  points: SweepPoint[];
  works?: { from: number; to: number; below?: number; above?: number; middle: number };
  margin?: number;
  /** The best and the worst value cannot be told apart with this many tries. */
  noise: boolean;
  says: string[];
  /** What the sweep was run on. The engine writes it; the page only carries it. */
  stamp?: Stamp;
};
/** What a test or sweep was run on (src/bench/cut.rs). The cut list compares it with what is there now. */
export type Stamp = { sketch: string; piece: string; tries: number; cad?: string; drawn?: string; near?: string };
export type SweepStatus = { done: number; total: number; swept?: Swept; error?: string };
/** Where a bench made from CAD came from: the robot, the chosen parts and what the CAD drew. */
export type Origin = { cad: string; name: string; parts: number[]; drawn: Bench; notes: string[]; seen?: [number, [number[], number[]]][] };
/** `bench_list`. A bench made from CAD carries its origin, its last test and its sweeps. */
export type SavedBench = { name: string; bench: Bench; origin?: Origin; report?: Report; stamp?: Stamp; sweeps?: Swept[] };
/** `bench_follow`: a saved bench brought up to the next revision of its robot. */
export type Followed = SavedBench & { unchanged: boolean; notes: string[]; robot: string };
