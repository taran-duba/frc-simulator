import type { XYZ } from "./geometry";
import type { RobotCad } from "./cad";
import type { SoftPiece } from "./bench";
export type Waypoint = {
  x: number;
  y: number;
  heading: number;
  speed: number;
  wait: number;
  action: "Idle" | "Fire" | "Intake" | "Climb" | "Place";
};
/**
 * Extra time or scatter drawn per event from a seeded stream (Variation in src/model.rs).
 * Durations are engine ticks of 0.01 s. Exactly one of the three shapes.
 */
export type Variation =
  | { Fixed: { value: number } }
  | { Uniform: { min: number; max: number } }
  | { Normal: { mean: number; sd: number; min: number; max: number } };
/** Bot policy (Bot in src/model.rs, validated under E_BOT). */
export type Bot = {
  role: "Scorer" | "Hybrid" | "Defender";
  speed_scale: number;
  reaction_ticks: number;
  steering_noise: number;
};
/** Opt-in force-limited drivetrain (Drivetrain in src/model.rs, docs/FIDELITY_SPEC.md 2.1). */
export type Drivetrain = {
  max_force: number;
  free_speed?: number;
  /** Fitted [speed m/s, acceleration m/s²] points at reference_mass. Written by a calibration profile only. */
  accel_curve?: [number, number][];
  reference_mass?: number;
  brake_decel?: number;
  yaw_accel?: number;
  response_ticks?: number;
  yaw_response_ticks?: number;
};
/** Opt-in mechanism reliability (Reliability in src/model.rs, docs/FIDELITY_SPEC.md 2.2). */
export type Reliability = {
  intake_success?: number;
  intake_retry_ticks?: number;
  transfer_delay?: Variation;
  jam_chance?: number;
  jam_ticks?: Variation;
  shot_speed_sd?: number;
  shot_yaw_sd?: number;
  place_success?: number;
  arm_delay?: Variation;
  climb_success?: number;
  recovery_ticks?: number;
};
/** Opt-in driver behavior for a bot-controlled robot (DriverProfile in src/model.rs, docs/FIDELITY_SPEC.md 2.3). */
export type DriverProfile = {
  label?: string;
  reaction_jitter?: number;
  throttle_variation?: number;
  aim_error?: number;
  align_delay?: Variation;
  execution?: number;
  reconsider_ticks?: number;
  abandon_ticks?: number;
  recovery_ticks?: number;
  congestion_awareness?: number;
  risk?: number;
  /** True: tops up before shooting while the goal is open, and climbs only when time requires. */
  pacing?: boolean;
  /** Which driver rules the bot follows. Absent plays as before 2, whose fixes stop it stalling (src/model.rs). */
  rules?: number;
};
export type CalibrationStatus = "Uncalibrated" | "Estimated" | "Partial" | "Calibrated";
/** Where a robot's numbers came from (CalibrationRef in src/model.rs, docs/FIDELITY_SPEC.md 2.4). */
export type CalibrationRef = {
  id: string;
  hash: string;
  status: CalibrationStatus;
  measured: number;
  fitted: number;
  estimated: number;
  defaults: number;
  /** Present only when true. */
  synthetic?: boolean;
  fingerprint: string;
};
export type Robot = {
  id: string;
  side: number;
  bot?: Bot | null;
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
    /** Ticks from a fire command at idle to the first release. Nominal, not random. Omitted when unset. */
    spinup_ticks?: number;
  } | null;
  // The four opt-in fidelity blocks are omitted when unset, never written as null.
  /** When present the engine ignores profile.accel. */
  drivetrain?: Drivetrain;
  reliability?: Reliability;
  /** Battery and drive motors. Absent or `off`: the fixed limits above. */
  power?: Power;
  driver?: DriverProfile;
  calibration?: CalibrationRef;
  allowed_pieces?: string[] | null;
  preload_type?: string | null;
  auto_aim?: boolean | null;
  /** Absent or true: holding place steers a placing arm onto the open slot. */
  auto_align?: boolean | null;
  /** `stroke`: how far one pull brings the hook down; with it the robot climbs bar by bar. */
  arm?: { reach: number; height: number; lift: number; ticks: number; stroke?: number; place_ticks?: number } | null;
  /** Bumpers and battery, for the season's robot limits. Absent means typical ones (src/limits.rs). */
  build?: { bumper: number; bumper_mass: number; battery_mass: number; estimated?: boolean };
  profile: {
    size: XYZ;
    drive: string;
    speed: number;
    lanes?: number;
    [key: string]: number | string | XYZ | undefined;
  };
  /** A robot imported from CAD: what it collides with and how to draw it. Omitted when unset. */
  cad?: RobotCad;
  route: Waypoint[];
  start: XYZ;
  preload: number;
};
/** A box, ellipsoid, frustum (cone) or convex-hull piece; mirrors PieceShape in src/model.rs. */
export type PieceShape =
  | { Box: { size: [number, number, number] } }
  | { Ellipsoid: { size: [number, number, number] } }
  | { Frustum: { height: number; top_radius: number } }
  | { Hull: { parts: [number, number, number][][] } };
export type Piece = {
  tube?: { length: number; bore: number };
  /** Instead of a sphere; `radius` is then what intakes and goals see. */
  shape?: PieceShape;
  /** How it deforms. Used when the season turns soft_pieces on. */
  soft?: SoftPiece;
  /** Display color, #RRGGBB. */
  color?: string;
  id: string;
  radius: number;
  spawns: XYZ[];
  /** Absent keeps the legacy 1.2 (docs/FIDELITY_SPEC.md 2.5). */
  angular_damping?: number;
  /** Absent keeps 0. */
  linear_damping?: number;
};
export type Limit = { max: number; source: string };
export type RobotLimits = Partial<Record<"weight" | "weight_with_bumpers" | "perimeter" | "start_height" | "height" | "extension" | "bumper" | "pieces", Limit>> & { one_side?: string };
/** What was found out about a game before it was built (the season's `research` block). Shown as plain text. */
export type Research = {
  summary: string;
  rewards: { action: string; points: number; note?: string }[];
  strategies: { name: string; note: string; chosen: boolean }[];
  ideas: Idea[];
};
export type Idea = {
  action: string;
  title: string;
  what: string;
  numbers?: string;
  /** The earlier game it is borrowed from. Absent: worked out from this game's manual. */
  earlier?: string;
  sources: { url: string; title: string; took: string }[];
  kept: boolean;
  why: string;
  /** The `name` of a `bench_examples` entry that tries it. */
  bench?: string;
};
export type Season = {
  research?: Research;
  bench_examples?: import("./bench").Bench[];
  /** Driver profile for every bot, under each bot's own driver fields (Season::driver_for). */
  bot_driver?: DriverProfile;
  id: string;
  revision: string;
  manual: string;
  variant: string;
  field: [number, number];
  perimeter_height?: number;
  /** Multiplier on robot traction for force-limited drivetrains, 0.2 to 1.5. Absent means 1. */
  surface_grip?: number;
  driver_station_y?: number[][] | null;
  /** A robot's box must overlap one of its alliance's zones at the start. Absent means anywhere. */
  /** Construction limits every robot must meet (src/limits.rs). Absent means none. */
  robot_limits?: RobotLimits;
  start_zones?: { side: number; source: string; min: XYZ; max: XYZ }[];
  cad_rotation: XYZ;
  cad_offset: XYZ;
  robots: Robot[];
  rules?: unknown[] | null;
  stations?:
    | {
        /** Name shown instead of the id. */
        label?: string;
        id: string;
        center: XYZ;
        socket?: { yaw: number; tilt: number; peg_radius: number };
        group?: string;
        piece_type?: string;
        points: number;
        phase_points?: Record<string, number>;
        transfer_to?: string;
        from_climb?: string[];
        kind: string;
        side: number;
        /** Climb stations: how far the robot must be lifted, meters. */
        lift?: number;
        phases: string[];
      }[]
    | null;
  targets: {
    label?: string;
    piece_type?: string;
    rectangle?: [number, number];
    sides?: number | null;
    id: string;
    side: number;
    center: XYZ;
    radius: number;
    points: number;
  }[];
  /** Buttons a human player presses during a match; a Button rule says what a press does. */
  buttons?: { id: string; side: number; label?: string }[] | null;
  sources?:
    | {
        label?: string;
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
    /** A body turning about a pivot (a tilting deck). Its pose comes in `snapshot.blocks`. */
    hinge?: { limit: number; mass: number; damping?: number; stiffness?: number; friction?: number; pivot?: XYZ; to?: string } | null;
    /** A block rules move along a line (a gate, lift or growing structure). Pose in `snapshot.blocks`. */
    slide?: { travel: XYZ; ticks: number } | null;
    part_of?: string | null;
  }[];
  phases: {
    /** Name shown instead of the id. */
    label?: string;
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
  /** Squeezed pieces deform. Absent means they stay rigid. */
  soft_pieces?: boolean;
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
/** One thing a game's data, or its played matches, can still get wrong (src/advice.rs). */
export type Advice = { code: string; path: string; text: string };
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
    /** Present when the tag layout was derived from the CAD (frc-sim provisional-layout). */
    provisional?: { source: string; note: string } | null;
    unmatched_tags: number[];
    hidden: { name: string; matches: number }[];
    landmarks: { tag: number; part: number; mm: number; degrees: number }[];
  };
  valid: boolean;
  error: string | null;
  /** Empty when the game is invalid. Absent from desktops that do not give advice. */
  advice?: Advice[];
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
  /** Named saves, newest first, with the game each belongs to (desktop builds that report it). */
  saves?: SaveEntry[];
  /** The quick-save slot, when there is one. */
  quick?: SaveEntry | null;
  installed: string[];
  projects: string[];
  /** Whether any piece of the open game says how soft it is. */
  soft?: boolean;
  /** Only from the `soft` operation: a sentence for each piece whose softness was guessed. */
  soft_notes?: string[];
};
/** A robot's bus as the engine solved it (PowerState in src/sim/electrics.rs). */
export type PowerState = {
  volts: number;
  lowest: number;
  amps: number;
  brownout: boolean;
  brownouts: number;
  /** Ah */
  charge: number;
  limited: boolean;
  slipping: boolean;
  /** Shooter speed as a share of what it is asked for. */
  shooter?: number;
};
type Counted = { kind: number; scored: number }[];
/** What the driver sees (DriverView in src/sim/view.rs). Entries the robot or season has no use for are absent. Ticks of 0.01 s. */
export type DriverView = {
  phase: string;
  remaining?: number;
  goal?: { open: boolean; changes_in?: number; unsure?: boolean; grace?: number };
  aim?: { state: string; in_range: boolean };
  held: number;
  capacity: number;
  counts: Counted;
  cycles: number;
  last_cycle?: number;
  mean_cycle?: number;
  sensors: { label: string; on: boolean }[];
};
/** What one robot did in the run so far (RunReport in src/sim/view.rs). */
export type RunReport = {
  robot: string;
  ticks: number;
  counts: Counted;
  /** Length of every cycle and the tick it ended. */
  cycles: [number, number][];
  mechanisms?: string[];
  volts?: number;
  power?: {
    lowest: number;
    lowest_tick: number;
    brownouts: number;
    brownout_ticks: number;
    peak: number;
    /** J, in the order of `mechanisms`. */
    energy: number[];
    charge: number;
    limited_ticks: number;
    slip_ticks: number;
    ticks: number;
    /** Every quarter second: time s, lowest voltage, mean current A, speed m/s. */
    trace: [number, number, number, number][];
  };
};
type LoadMotors = { motor: string; count: number; load: number };
/** Battery and motors (Power in src/power.rs). Optional: without it the robot has fixed limits. */
export type Power = {
  off?: boolean;
  battery: { charge: "Fresh" | "Used" | "Tired"; resistance?: number; capacity?: number };
  drive: {
    motor: string;
    count: number;
    ratio: number;
    wheel_diameter: number;
    stator_limit?: number;
    supply_limit?: number;
    sustained_limit?: number;
    neutral?: "Brake" | "Coast";
    max_accel?: number;
  };
  shooter?: { motor: string; count: number; ratio: number; wheel_diameter: number; inertia: number; both_sides?: boolean; stator_limit?: number; supply_limit?: number };
  intake?: LoadMotors;
  feeder?: LoadMotors;
  arm?: LoadMotors;
  climber?: { motor: string; count: number; supply_limit?: number };
  base_current?: number;
  brownout?: number;
  guessed?: string[];
};
/** What a driver profile is doing (DriverReport in src/sim/driver.rs). Ticks of 0.01 s. */
export type DriverReport = {
  /** Tick of the latest decision; the command is held until `next`. */
  decided: number;
  next: number;
  /** Committed objective, such as "Target hub", "Station shelf" or "Piece 3". */
  objective: string | null;
  /** Ticks the driver still waits, lined up, before triggering. */
  dwell_remaining: number;
  /** Ticks the driver still hesitates after a missed or failed action. */
  hesitation_remaining: number;
  /** Objectives currently abandoned, with the tick each may be chosen again. */
  abandoned: [string, number][];
  /** Aim offset of the current attempt, rad. */
  aim_offset: number | null;
};
export type Frame = {
  benchmarkView: boolean | null;
  epoch: number;
  late: number;
  running: boolean;
  speed: number;
  /** For the robot a person drives. */
  view?: DriverView | null;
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
    /** One per season button: pressed by the game (`auto`), and whether a press would act now. */
    buttons?: { auto: boolean; ready: boolean }[];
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
      // Optional engine fields, present only for robots that use the opt-in fidelity blocks
      // (RobotState in src/sim.rs). Ticks of 0.01 s.
      /** Ticks a fire command issued now would wait to spin up: the whole spin-up time while the shooter is idle. Only with equipment.spinup_ticks. */
      spinup_remaining?: number;
      /** Ticks until a jammed feed may release again. Only with reliability.jam_chance. */
      jam_remaining?: number;
      /** Ticks until the arm may start a placement or climb after a failed one. Only with reliability.place_success or climb_success. */
      recovery_remaining?: number;
      /** What the driver profile is doing. Only for a robot whose driver sets a behavioural field. */
      driver?: DriverReport;
      /** Only for a robot whose battery and motors are switched on. */
      power?: PowerState;
      /** Joint position of each entry of the robot's `cad.moving`, rad or m. Only with that list. */
      moving?: number[];
    }[];
    pieces: (XYZ | null)[];
    removable?: number[];
    ready_stations?: number[];
    piece_rotations?: ([number, number, number, number] | null)[];
    /** Squeezed pieces only: index and a 3x3 matrix (row by row, world axes) that takes the resting
     * shape to the squashed one, turn included. It replaces the piece's rotation. */
    deformed?: [number, [number, number, number, number, number, number, number, number, number]][];
    piece_types?: number[] | null;
    /** Pose of each block on a moving (hinged or sliding) body; fixed blocks stand where the season says. */
    blocks?: { index: number; position: XYZ; rotation: [number, number, number, number] }[];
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

/** One saved project as the desktop lists it. `package` is null for the built-in practice field. */
export type SaveEntry = {
  name: string;
  package: string | null;
  season: string | null;
  readable: boolean;
  /** Unix seconds. */
  modified: number | null;
};
