import type { XYZ } from "./geometry";
export type Waypoint = {
  x: number;
  y: number;
  heading: number;
  speed: number;
  wait: number;
  action: "Idle" | "Fire" | "Intake" | "Climb" | "Place";
};
export type Robot = {
  id: string;
  side: number;
  bot?: {
    role: "Scorer" | "Hybrid" | "Defender";
    speed_scale: number;
    reaction_ticks: number;
    steering_noise: number;
  } | null;
  equipment?: {
    intake: boolean;
    shooter: boolean;
    place: boolean;
    climb: boolean;
    intake_edge: "Front" | "Rear" | "Left" | "Right";
    intake_height?: number | null;
    intake_width?: number | null;
    transfer_ticks: number;
    elevation_spread: number;
    shoot_on_move?: boolean | null;
    /** Ticks from idle to the first release. The builder does not edit it and must not drop it. */
    spinup_ticks?: number | null;
  } | null;
  /** Opt-in force-limited drivetrain (docs/FIDELITY_SPEC.md 2.1). When present the engine ignores profile.accel. */
  drivetrain?: { max_force: number; yaw_accel?: number; [key: string]: unknown } | null;
  /** Opt-in fidelity blocks the builder carries through untouched (docs/FIDELITY_SPEC.md 2.2 to 2.4). */
  reliability?: Record<string, unknown> | null;
  driver?: Record<string, unknown> | null;
  calibration?: Record<string, unknown> | null;
  allowed_pieces?: string[] | null;
  preload_type?: string | null;
  auto_aim?: boolean | null;
  arm?: { reach: number; height: number; lift: number; ticks: number } | null;
  profile: {
    size: XYZ;
    drive: string;
    speed: number;
    lanes?: number;
    [key: string]: number | string | XYZ | undefined;
  };
  route: Waypoint[];
  start: XYZ;
  preload: number;
};
export type Piece = {
  tube?: { length: number; bore: number };
  id: string;
  radius: number;
  spawns: XYZ[];
};
export type Season = {
  id: string;
  revision: string;
  manual: string;
  variant: string;
  field: [number, number];
  perimeter_height?: number;
  driver_station_y?: number[][] | null;
  cad_rotation: XYZ;
  cad_offset: XYZ;
  robots: Robot[];
  rules?: unknown[] | null;
  stations?:
    | {
        id: string;
        center: XYZ;
        socket?: { yaw: number; tilt: number; peg_radius: number };
        group?: string;
        piece_type?: string;
        points: number;
        phase_points?: Record<string, number>;
        transfer_to?: string;
        kind: string;
        side: number;
        /** Climb stations: how far the robot must be lifted, meters. */
        lift?: number;
        phases: string[];
      }[]
    | null;
  targets: {
    piece_type?: string;
    rectangle?: [number, number];
    sides?: number | null;
    id: string;
    side: number;
    center: XYZ;
    radius: number;
    points: number;
  }[];
  sources?:
    | {
        id: string;
        side: number;
        outlet: XYZ;
        velocity: XYZ;
        stock: number;
        throw?: { interval: number } | null;
      }[]
    | null;
  blocks: {
    id: string;
    side?: number | null;
    center: XYZ;
    size: XYZ;
    pitch: number;
    yaw?: number;
  }[];
  phases: {
    id: string;
    ticks: number;
    active: string;
    control: string;
    count_entries: boolean;
    assess_at_rest?: {
      linear_mps: number;
      angular_rad_s: number;
      ticks: number;
    };
  }[];
  piece: Piece;
  extra_pieces?: Piece[] | null;
  coverage: { source: string; status: string; impact: string }[];
};
export type Project = {
  season: Season;
  sandbox: boolean;
  practice_phase: string | null;
  human: number | null;
  seed: number;
  package: string | null;
};
export type Tag = {
  ID: number;
  pose: {
    translation: { x: number; y: number; z: number };
    rotation: { quaternion: { W: number; X: number; Y: number; Z: number } };
  };
};
export type Validation = {
  playable?: boolean;
  review_status?: string;
  registration?: {
    state: string;
    count?: number;
    max_mm?: number;
    rms_mm?: number;
    max_degrees?: number;
    issues?: string[];
    unmatched_tags: number[];
    hidden: { name: string; matches: number }[];
    landmarks: { tag: number; part: number; mm: number; degrees: number }[];
  };
  valid: boolean;
  error: string | null;
  scope: string;
  coverage: {
    path: string;
    source: string;
    status: string;
    impact: string;
    builtin?: string;
    unmapped?: boolean;
    severity: string;
    review: boolean;
    rules: string[];
    required: boolean;
  }[];
};
export type Info = {
  lesson?: boolean;
  validation: Validation;
  startupImport: boolean;
  benchmark: boolean;
  project: Project;
  tags: { tags: Tag[] } | null;
  epoch: number;
  hasSave: boolean;
  installed: string[];
  projects: string[];
};
export type Frame = {
  benchmarkView: boolean | null;
  epoch: number;
  late: number;
  running: boolean;
  speed: number;
  snap: {
    tick: number;
    phase: number;
    remaining: number;
    done: boolean;
    active: boolean[];
    score: number[];
    entries: number[];
    events: number;
    fault: string | null;
    sources: {
      mode: "Auto" | "Dump" | "Hold";
      open: boolean;
      enabled: boolean;
      remaining: number;
      blocked: boolean;
    }[];
    free: number;
    queued: number;
    processing: number;
    target_active?: boolean[];
    grace_remaining: number[];
    rules: { ranking: number; counters: Record<string, number> }[];
    robots: {
      pose: {
        pos: XYZ;
        heading: number;
        rotation: [number, number, number, number];
        vel: XYZ;
      };
      inventory: number[];
      transfer_remaining: number;
      fire_remaining: number;
      pickup_remaining: number;
      auto: {
        completed: number | null;
        stalled: boolean;
        timeout: boolean;
        missed: number;
      };
      waypoint: number;
      controller: string;
      station: string | null;
    }[];
    pieces: (XYZ | null)[];
    removable?: number[];
    ready_stations?: number[];
    piece_rotations?: ([number, number, number, number] | null)[];
    piece_types?: number[] | null;
  };
};
export type Entry = {
  id: number;
  tick: number;
  phase: number;
  kind: string;
  delta: number;
  robot: number | null;
  side: number;
};
