#![allow(non_snake_case)]
use anyhow::{ensure, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
macro_rules! record {
 ($name:ident {$($(#[$attr:meta])* $field:ident:$ty:ty),* $(,)?})=>{
 #[derive(Debug,Clone,Serialize,Deserialize,JsonSchema)]
 #[serde(deny_unknown_fields)]
 pub struct $name {$($(#[$attr])* pub $field:$ty),*}
 }
}
macro_rules! choice {
 ($name:ident {$($v:ident),*})=>{
 #[derive(Debug,Copy,Clone,PartialEq,Eq,Serialize,Deserialize,JsonSchema)]
 pub enum $name {$($v),*}
 }
}
pub type V = [f32; 3];
choice!(Control { Auto, Drive, Coast });
choice!(Active {
    Both,
    Leader,
    Trailer,
    None
});
choice!(Drive {
    Swerve,
    Differential
});
choice!(Action {
    Intake,
    Fire,
    Idle,
    Place,
    Climb
});
// Park: a spot a robot drives onto and holds, such as a platform or tilting deck. It scores
// nothing itself; rules judge it (OnBlock, Level, Inside). Bots go there in its bot phases.
choice!(Task { Place, Climb, Park });
record!(Assessment {
    /// Phase at whose end (or `assess_at_rest`) a latched climb is judged and credited.
    phase: String,
    /// How far the lowest point of the chassis must be above the floor to earn this station, m.
    clearance: f32,
    /// Most robots credited at this station in one assessment.
    slots: usize
});
choice!(Restore { Slot, Group });
record!(Socket {
    #[serde(skip_serializing_if="Option::is_none")] supported_by:Option<String>,
    #[serde(skip_serializing_if="Option::is_none")] restore:Option<Restore>,
    // Outward normal in the floor plane. The gripper faces inward.
    yaw:f32,
    tilt:f32,
    peg_radius:f32,
    blocked_by: Option<String>
});
record!(Station {
    /// Name shown to the user instead of the id.
    #[serde(default, skip_serializing_if="Option::is_none")] label:Option<String>,
    /// Phases in which bots use this station. Absent means `phases`.
    #[serde(skip_serializing_if="Option::is_none")] bot_phases:Option<Vec<String>>,
    /// Place only: id of a source that receives the placed piece instead of it being seated (a processor that feeds a human player).
    #[serde(skip_serializing_if="Option::is_none")] transfer_to:Option<String>,
    /// Climb stations a robot must be latched on to place here; it cannot be reached from the floor.
    #[serde(default, skip_serializing_if="Option::is_none")] from_climb:Option<Vec<String>>,
    /// Place only: an oriented seat for a tube piece.
    #[serde(skip_serializing_if="Option::is_none")] socket:Option<Socket>,
    /// Points by phase id for a placement made in that phase. A phase not listed earns `points`.
    #[serde(skip_serializing_if="Option::is_none")] phase_points:Option<std::collections::BTreeMap<String,i32>>,
    /// Name shared by related stations, for `Group` rule conditions and grouped removal.
    #[serde(skip_serializing_if="Option::is_none")] group:Option<String>,
    /// Climb stations sharing a ladder id are one structure whose bars may stand apart in plan
    /// (staggered rungs): a robot with `arm.stroke` climbs bar to bar, each next bar within one
    /// stroke up and within its arm's reach across. Absent means only bars stacked above each
    /// other (within 0.1 m in plan) belong together.
    #[serde(default, skip_serializing_if="Option::is_none")] ladder:Option<String>,
    /// Park only: where each robot stands, one per robot (x, y). Absent means the centre, for one.
    #[serde(default, skip_serializing_if="Option::is_none")] spots:Option<Vec<[f32;2]>>,
    /// Piece id this station takes. Absent or null means the primary piece.
    piece_type: Option<String>,
    /// Climb only: when and how a latched robot is judged. Absent credits the climb when the lift completes.
    assessment:Option<Assessment>,
    /// Unique id (letters, digits, - and _). Shown only when there is no label.
    id: String,
    /// Alliance that uses it: 0 or 1.
    side: usize,
    /// Place (a piece is put here), Climb (a robot hangs here) or Park (a robot drives here and rules judge it).
    kind:Task,
    /// Where the piece rests, or the bar a climber grabs, m (x, y, z).
    center:V,
    /// How far in plan the robot may be from the ideal pose and still use the station, m. With a socket, also the heading error allowed, rad.
    tolerance: f32,
    /// Climb: how far the robot is pulled up, m; the arm needs at least this much `lift`. Place and Park: 0.
    lift: f32,
    /// Points for a placement or a credited climb. 0 for Park.
    points: i32,
    /// Phase ids in which the station can be used.
    phases: Vec<String>
});
record!(Arm {
    /// How far from the centre of the robot the arm reaches in plan, m. A bot stands with its front against a structure, so this must cover half the chassis plus the depth of the station inside the structure.
    reach: f32,
    /// How far above or below the middle of the robot the arm reaches, m.
    height: f32,
    /// Greatest climb `lift` this arm can pull, m.
    lift: f32,
    /// How far one pull brings the hook down, m. With it the robot climbs bar by bar, so `height`
    /// can stay legal; absent means it goes from the floor to the station in one lift.
    #[serde(default, skip_serializing_if="Option::is_none")] stroke:Option<f32>,
    /// Ticks one placement takes. Absent means `ticks`, the time for a climb.
    #[serde(default, skip_serializing_if="Option::is_none")] place_ticks:Option<u32>,
    /// Ticks one climb takes, and one placement when `place_ticks` is absent.
    ticks: u32
});
choice!(Status {
    Automatic,
    Approximate,
    Manual,
    Unsupported
});
record!(Coverage {
    /// Manual section or rule number, the same text as the `source` of the rules it covers.
    source: String,
    /// Automatic (matches the manual exactly), Approximate (an estimate, say which), Manual (a person must apply it) or Unsupported.
    status: Status,
    /// What the difference from the manual does to a match, in a sentence.
    impact: String,
    /// True when the game cannot be played as the manual describes without it. Required and Unsupported fails validation.
    required: bool
});
record!(RestAssessment {
    linear_mps: f32,
    angular_rad_s: f32,
    ticks: u32
});
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    /// Coast phases only: credit stations assessed in this phase as soon as every robot has
    /// been this still for this long, instead of at the end of the phase.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assess_at_rest: Option<RestAssessment>,
    /// Unique id, used by rules, stations and sources.
    pub id: String,
    /// Name shown to the driver instead of the id, such as "Shift 2".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Length in ticks. One tick is 0.01 s.
    pub ticks: u32,
    /// Auto: authored routes and bots, no human driving. Drive: people and bots drive. Coast:
    /// robots are disabled, as after the final buzzer; use it for the settle time and nothing
    /// else.
    pub control: Control,
    /// Whose goals score in this phase: Both, None, or Leader or Trailer, the alliance with more
    /// or fewer entries counted so far (a tie is drawn from the seed).
    pub active: Active,
    /// Entries scored in this phase count toward that lead and toward the entry totals rules
    /// read (`EntriesAtLeast`).
    pub count_entries: bool,
}
record!(Throw {
    /// Where a thrown piece leaves, m.
    outlet: V,
    /// Velocity of the throw, m/s.
    velocity: V,
    /// Ticks between throws.
    interval: u32,
    /// Greatest random change of the throw direction, rad.
    spread: f32
});
record!(Source {
    /// Name shown to the user instead of the id.
    #[serde(default, skip_serializing_if="Option::is_none")] label:Option<String>,
    /// Piece id this source holds. Absent or null means the primary piece.
    piece_type: Option<String>,
    /// A human player's throw onto the field. With it an open source starts by throwing on its own;
    /// without it an open source drops its pieces at `outlet`.
    throw: Option<Throw>,
    /// Only this source's alliance can collect a piece it released, until one of its robots has.
    #[serde(default, skip_serializing_if="Option::is_none")] reserved:Option<bool>,
    /// Unique id.
    id: String,
    /// Alliance whose human player runs it: 0 or 1.
    side: usize,
    /// Pieces it holds at the start, beyond those on the field and preloaded.
    stock: usize,
    /// Where a fed piece appears, m.
    outlet: V,
    /// Velocity of a fed piece, m/s.
    velocity: V,
    /// Ticks between fed pieces.
    interval: u32,
    /// Phase ids in which it feeds.
    phases: Vec<String>,
    /// True when it feeds from the start. A rule can open or close it later.
    open: bool
});
record!(Hinge {
    /// Furthest the body turns either way from its declared pose about its local Y axis, rad.
    limit: f32,
    /// Mass of the moving body with its parts, kg, spread over their volumes.
    mass: f32,
    /// Viscous damping of the pivot (a gas shock or friction), N·m·s/rad. Absent means 0.
    #[serde(default, skip_serializing_if="Option::is_none")] damping:Option<f32>,
    /// Centering torque per angle from the declared pose (springs under a deck that returns
    /// to level), N·m/rad. Absent means none.
    #[serde(default, skip_serializing_if="Option::is_none")] stiffness:Option<f32>,
    /// Friction coefficient of the body against the carpet and blocks, for one that slides
    /// (a plastic ramp foot). Absent means 0.5 averaged with the other surface; declared, the
    /// lower of the two surfaces applies. Robot tyres keep their own grip.
    #[serde(default, skip_serializing_if="Option::is_none")] friction:Option<f32>,
    /// Pivot point in the block's own frame, m from its centre. Absent means the centre.
    #[serde(default, skip_serializing_if="Option::is_none")] pivot:Option<V>,
    /// Id of another hinged block this one is pinned to, so it rides on it (a ramp flap on a
    /// tilting deck). Absent means pinned to the field.
    #[serde(default, skip_serializing_if="Option::is_none")] to:Option<String>
});
record!(Slide {
    /// How far the block moves from its declared place when fully out, m along the field axes:
    /// up for a lift, a growing tower or a gate that rises, sideways for a sliding door.
    travel: V,
    /// Ticks a full trip takes, either way.
    ticks: u32
});
record!(Block {
    /// Lets rules move this block (`Transition` with a `Block` change): a gate, lift, door or
    /// structure that grows. It starts at its declared place and carries its `part_of` blocks.
    #[serde(default, skip_serializing_if="Option::is_none")] slide:Option<Slide>,
    /// Turn about the vertical axis, rad. Absent means none.
    #[serde(skip_serializing_if="Option::is_none")] yaw:Option<f32>,
    /// Makes this block a body that turns about a pivot at its centre, along its local Y axis
    /// (a seesaw or tilting platform). Robots and pieces push it; it is driven over, not around.
    #[serde(default, skip_serializing_if="Option::is_none")] hinge:Option<Hinge>,
    /// Id of a hinged or sliding block this block is fixed to: it moves with it (a ramp on a
    /// tilting deck).
    #[serde(default, skip_serializing_if="Option::is_none")] part_of:Option<String>,
    /// Alliance it belongs to, for display only: 0, 1 or null.
    side: Option<usize>,
    /// Unique id, used by rules (`OpponentTouching`, `OnBlock`) and by `part_of`.
    id: String,
    /// Centre of the box, m.
    center: V,
    /// Length, width and height of the box, m.
    size: V,
    /// Tilt about the local Y axis, rad: a ramp. 0 for a level box.
    pitch: f32
});
record!(Outlet {
    /// Where a scored piece comes back out, m.
    position: V,
    /// Its velocity there, m/s.
    velocity: V
});
record!(Shuttle {
    /// A bot lobs pieces home only from more than this far beyond the goal, m.
    margin: f32,
    /// Where the lob lands, as a share of the distance from the alliance wall to the goal.
    landing_fraction: f32
});
record!(Target {
    /// Name shown to the user instead of the id.
    #[serde(default, skip_serializing_if="Option::is_none")] label:Option<String>,
    /// Lets bots lob full hoppers toward their own end while they cannot score (MECHANICS.md, intermediate delivery).
    #[serde(skip_serializing_if="Option::is_none")] shuttle:Option<Shuttle>,
    /// A rectangular opening [x width, y length], m, instead of the disc of `radius`.
    #[serde(skip_serializing_if="Option::is_none")] rectangle:Option<[f32;2]>,
    /// Piece id that scores here. Absent or null means the primary piece.
    piece_type: Option<String>,
    /// Sides of a regular polygon opening whose inner radius (centre to the middle of a side) is
    /// `radius`, first corner on +X. Absent means a disc.
    sides:Option<u8>,
    /// Where scored pieces come back onto the field, used in turn. Absent uses `return_to`.
    outlets:Option<Vec<Outlet>>,
    /// Ticks between a piece crossing the opening and its score being assessed. Absent means at once.
    sensor_ticks: Option<u32>,
    /// Ticks after the goal turns inactive in which a piece already on its way still scores.
    grace_ticks: Option<u32>,
    /// Headings, rad, from which bots shoot at this goal: robot k uses entry k modulo the count, and stands on that side of it. Give ones inside the legal shooting area. Absent lets a bot shoot from wherever it is.
    approach: Option<Vec<f32>>,
    /// Unique id. Shown only when there is no label.
    id: String,
    /// Alliance that scores here: 0 or 1.
    side: usize,
    /// Centre of the opening, m. A piece scores when its centre passes down through the opening. Keep every structure top at least one piece radius below it.
    center:V,
    /// Radius of the opening, m.
    radius: f32,
    /// Points for each piece while the goal is active.
    points: i32,
    /// Where a scored piece reappears, m. Null with `outlets` or when pieces are not returned.
    return_to: Option<V>,
    /// Velocity of a returned piece, m/s.
    return_velocity: Option<V>,
    /// Ticks from the score to the piece coming back.
    delay: u32
});
record!(Profile {
    /// Swerve moves in any direction; Differential (tank) only along its heading.
    drive: Drive,
    /// Length (along the heading), width and height of the chassis box with bumpers, m.
    size: V,
    /// Mass, kg.
    mass: f32,
    /// Top speed, m/s.
    speed: f32,
    /// Greatest acceleration, m/s².
    accel: f32,
    /// Greatest turn rate, rad/s.
    yaw_rate: f32,
    /// Tyre friction coefficient, about 1.
    grip: f32,
    /// Most pieces held at once.
    capacity: usize,
    /// How far the intake reaches out from its edge, m.
    intake: f32,
    /// Ticks between pickups.
    pickup_ticks: u32,
    /// Where a shot leaves, m from the centre of the chassis in its own frame (x forward, z up). Its z must be at least half the chassis height plus the farthest reach of the largest accepted piece.
    outlet: V,
    /// Greatest exit speed, m/s.
    launch: f32,
    /// Shot angle above horizontal, rad.
    elevation: f32,
    /// Ticks between shots of one lane.
    fire_ticks: u32,
    /// Centre of mass, m from the centre of the box. Real robots sit low: about [0, 0, -0.05] or lower, or they tip on ramps.
    com: Option<V>,
    /// Balls released side by side per shot (wide drum shooters). Absent means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lanes: Option<u32>,
    /// Pieces an intake can take in at once per pickup interval (wide rollers). Absent means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pickup_batch: Option<u32>
});
record!(Waypoint {
    /// m.
    x: f32,
    /// m.
    y: f32,
    /// rad.
    heading: f32,
    /// Speed limit on the way there, m/s.
    speed: f32,
    /// Ticks to stay once there.
    wait: u32,
    /// What to do there: Idle, Intake, Fire, Place or Climb.
    action: Action
});
choice!(Role {
    Scorer,
    Defender,
    Hybrid
});
record!(Bot {
    /// Scorer collects and scores, Defender shadows opponents, Hybrid does both.
    role: Role,
    /// Share of top speed the bot drives at, 0 to 1.
    speed_scale: f32,
    /// Ticks between decisions; the command is held in between.
    reaction_ticks: u32,
    /// Random turn added while driving, as a share of the turn rate.
    steering_noise: f32
});
choice!(Edge {
    Front,
    Left,
    Rear,
    Right
});
record!(Equipment {
    /// Highest piece the intake can take, m above the floor. Absent means floor pieces only.
    #[serde(skip_serializing_if="Option::is_none")] intake_height:Option<f32>,
    /// Has an intake.
    intake:bool,
    /// Has a shooter.
    shooter:bool,
    /// Can place (needs `arm`).
    place:bool,
    /// Can climb (needs `arm`).
    climb:bool,
    /// Edge of the chassis the intake is on.
    intake_edge:Edge,
    /// Width of the intake centred on its edge, m. Null means the whole edge.
    intake_width:Option<f32>,
    /// Ticks from a pickup until that piece can be shot or placed.
    transfer_ticks:u32,
    /// Greatest random change of the shot angle, rad.
    elevation_spread:f32,
    /// Turret: aims independently of the chassis and leads for robot velocity, so it fires while driving.
    #[serde(default, skip_serializing_if="Option::is_none")] shoot_on_move:Option<bool>,
    /// Ticks a shooter needs from idle before its first release. Absent means none.
    #[serde(default, skip_serializing_if="Option::is_none")] spinup_ticks:Option<u32>
});
/// Extra time or scatter drawn per event from a seeded stream. Bounds are validated per field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Variation {
    Fixed {
        value: f32,
    },
    Uniform {
        min: f32,
        max: f32,
    },
    /// Clamped to [min, max]: a draw beyond a bound returns that bound (censored, not
    /// redrawn). A bound within about two sd of the mean therefore holds a share of the draws
    /// exactly at it, and asymmetric bounds move the mean drawn away from `mean`.
    Normal {
        mean: f32,
        sd: f32,
        min: f32,
        max: f32,
    },
}
impl Variation {
    /// Smallest and largest value a draw can return.
    pub fn bounds(&self) -> (f32, f32) {
        match *self {
            Variation::Fixed { value } => (value, value),
            Variation::Uniform { min, max } | Variation::Normal { min, max, .. } => (min, max),
        }
    }
    /// The value with no variability: the fixed value, the midpoint or the mean.
    pub fn nominal(&self) -> f32 {
        match *self {
            Variation::Fixed { value } => value,
            Variation::Uniform { min, max } => (min + max) / 2.,
            Variation::Normal { mean, .. } => mean,
        }
    }
    /// True when the distribution is well formed and stays inside [lo, hi].
    pub fn within(&self, lo: f32, hi: f32) -> bool {
        let (min, max) = self.bounds();
        min >= lo
            && max <= hi
            && min <= max
            && match *self {
                Variation::Normal { mean, sd, .. } => {
                    sd >= 0. && sd.is_finite() && (min..=max).contains(&mean)
                }
                _ => true,
            }
    }
}
// Opt-in force-limited drivetrain response. Absent keeps the legacy acceleration cap.
// See docs/FIDELITY_SPEC.md section 2.1.
record!(Drivetrain {
    /// Peak tractive force at standstill for the whole robot, N.
    max_force: f32,
    /// Speed where available force reaches zero, m/s. Absent means constant force.
    #[serde(default, skip_serializing_if="Option::is_none")] free_speed:Option<f32>,
    /// Fitted net acceleration (m/s²) against speed (m/s) at reference_mass. Replaces the force line.
    #[serde(default, skip_serializing_if="Option::is_none")] accel_curve:Option<Vec<[f32;2]>>,
    /// Mass the curve was measured at, kg. Required with accel_curve.
    #[serde(default, skip_serializing_if="Option::is_none")] reference_mass:Option<f32>,
    /// Peak deceleration when the command opposes the motion, m/s².
    #[serde(default, skip_serializing_if="Option::is_none")] brake_decel:Option<f32>,
    /// Peak yaw acceleration, rad/s². Absent means the legacy 12.
    #[serde(default, skip_serializing_if="Option::is_none")] yaw_accel:Option<f32>,
    /// Ticks between a translation command and the drivetrain acting on it.
    #[serde(default, skip_serializing_if="Option::is_none")] response_ticks:Option<u32>,
    /// Ticks between a turn command and the drivetrain acting on it.
    #[serde(default, skip_serializing_if="Option::is_none")] yaw_response_ticks:Option<u32>
});
impl Drivetrain {
    pub fn valid(&self) -> bool {
        (10.0..=5000.).contains(&self.max_force)
            && self.free_speed.is_none_or(|v| (0.1..=20.).contains(&v))
            && self.accel_curve.is_some() == self.reference_mass.is_some()
            && self
                .reference_mass
                .is_none_or(|m| (1.0..=200.).contains(&m))
            && self.accel_curve.as_ref().is_none_or(|c| {
                (2..=16).contains(&c.len())
                    && c[0][0] == 0.
                    // A drivetrain with no acceleration at standstill never starts, and without
                    // brake_decel never stops.
                    && c[0][1] > 0.
                    && c.iter()
                        .all(|[v, a]| (0.0..=20.).contains(v) && (0.0..=30.).contains(a))
                    && c.windows(2).all(|w| w[0][0] < w[1][0])
            })
            && self.brake_decel.is_none_or(|a| (0.1..=30.).contains(&a))
            && self.yaw_accel.is_none_or(|a| (0.5..=100.).contains(&a))
            && self.response_ticks.is_none_or(|n| n <= 50)
            && self.yaw_response_ticks.is_none_or(|n| n <= 50)
    }
}
// Opt-in mechanism reliability and variability. Absent means every action succeeds on time.
// See docs/FIDELITY_SPEC.md section 2.2.
record!(Reliability {
    /// Chance one pickup attempt acquires a piece inside the intake zone.
    #[serde(default, skip_serializing_if="Option::is_none")] intake_success:Option<f32>,
    /// Extra ticks after a missed pickup before the intake tries again.
    #[serde(default, skip_serializing_if="Option::is_none")] intake_retry_ticks:Option<u32>,
    /// Extra handoff ticks per acquired piece, added to equipment.transfer_ticks.
    #[serde(default, skip_serializing_if="Option::is_none")] transfer_delay:Option<Variation>,
    /// Chance per shot attempt that the feed jams and nothing is released.
    #[serde(default, skip_serializing_if="Option::is_none")] jam_chance:Option<f32>,
    /// Ticks a jam blocks the shooter. Required when jam_chance is above zero.
    #[serde(default, skip_serializing_if="Option::is_none")] jam_ticks:Option<Variation>,
    /// Exit speed scatter per shot, standard deviation as a fraction of the commanded speed.
    #[serde(default, skip_serializing_if="Option::is_none")] shot_speed_sd:Option<f32>,
    /// Horizontal direction scatter per shot, standard deviation in radians.
    #[serde(default, skip_serializing_if="Option::is_none")] shot_yaw_sd:Option<f32>,
    /// Chance a placement that reaches its seat actually seats.
    #[serde(default, skip_serializing_if="Option::is_none")] place_success:Option<f32>,
    /// Extra arm ticks per placement or climb attempt.
    #[serde(default, skip_serializing_if="Option::is_none")] arm_delay:Option<Variation>,
    /// Chance a climb attempt latches.
    #[serde(default, skip_serializing_if="Option::is_none")] climb_success:Option<f32>,
    /// Ticks the affected mechanism is unavailable after a failed attempt.
    #[serde(default, skip_serializing_if="Option::is_none")] recovery_ticks:Option<u32>,
    /// Turret only (`shoot_on_move`): ticks between the chassis velocity the aim is worked out
    /// from and the piece leaving, the sum of sensing, tracking and feed delay. The lead is then
    /// right at a steady speed and wrong while the robot speeds up, brakes or turns, by that much
    /// change in velocity. Absent means none: the turret leads with the exact velocity at release
    /// and shoots as well on the move as standing, which no real turret does. 0 to 50.
    #[serde(default, skip_serializing_if="Option::is_none")] aim_latency_ticks:Option<u32>
});
impl Reliability {
    pub fn valid(&self) -> bool {
        let chance = |p: Option<f32>, hi: f32| p.is_none_or(|p| (0.0..=hi).contains(&p));
        chance(self.intake_success, 1.)
            && chance(self.place_success, 1.)
            && chance(self.climb_success, 1.)
            && chance(self.jam_chance, 0.5)
            && chance(self.shot_speed_sd, 0.2)
            && chance(self.shot_yaw_sd, 0.2)
            && self.intake_retry_ticks.is_none_or(|n| n <= 600)
            && self.recovery_ticks.is_none_or(|n| n <= 1000)
            && self.aim_latency_ticks.is_none_or(|n| n <= 50)
            && self
                .transfer_delay
                .as_ref()
                .is_none_or(|v| v.within(0., 600.))
            && self.arm_delay.as_ref().is_none_or(|v| v.within(0., 600.))
            && self.jam_ticks.as_ref().is_none_or(|v| v.within(1., 1000.))
            && (self.jam_chance.unwrap_or(0.) == 0. || self.jam_ticks.is_some())
    }
}
// Opt-in driver behavior for a bot-controlled robot. Changes controller commands only.
// See docs/FIDELITY_SPEC.md section 2.3.
record!(DriverProfile {
    /// Display name such as a preset. No effect on behavior.
    #[serde(default, skip_serializing_if="Option::is_none")] label:Option<String>,
    /// Uniform extra ticks added to bot.reaction_ticks per decision.
    #[serde(default, skip_serializing_if="Option::is_none")] reaction_jitter:Option<u32>,
    /// Per decision the speed scale is multiplied by 1 minus a uniform draw up to this fraction.
    #[serde(default, skip_serializing_if="Option::is_none")] throttle_variation:Option<f32>,
    /// Heading error in radians drawn per aim or alignment attempt and held for that attempt.
    #[serde(default, skip_serializing_if="Option::is_none")] aim_error:Option<f32>,
    /// Dwell after alignment before the driver triggers a shot or placement, ticks.
    #[serde(default, skip_serializing_if="Option::is_none")] align_delay:Option<Variation>,
    /// Chance per decision that a ready mechanism action is actually triggered.
    #[serde(default, skip_serializing_if="Option::is_none")] execution:Option<f32>,
    /// Minimum ticks a chosen objective is kept unless it becomes unavailable.
    #[serde(default, skip_serializing_if="Option::is_none")] reconsider_ticks:Option<u32>,
    /// Ticks without progress before the objective is abandoned for an alternative.
    #[serde(default, skip_serializing_if="Option::is_none")] abandon_ticks:Option<u32>,
    /// Hesitation ticks after a missed or failed action.
    #[serde(default, skip_serializing_if="Option::is_none")] recovery_ticks:Option<u32>,
    /// 0 ignores traffic. Higher values prefer objectives away from other robots and yield earlier.
    #[serde(default, skip_serializing_if="Option::is_none")] congestion_awareness:Option<f32>,
    /// 0 conservative, 1 aggressive: how much misalignment and range error is accepted before triggering.
    #[serde(default, skip_serializing_if="Option::is_none")] risk:Option<f32>,
    /// Unset or true paces the match: the bot fills its hopper before shooting while its goal
    /// stays open, empties it once it starts, and leaves for a climb only when the time left
    /// requires it. False shoots each piece as it is collected.
    #[serde(default, skip_serializing_if="Option::is_none")] pacing:Option<bool>,
    /// Which driver rules a profiled bot follows. Absent or 1 keeps the first rules, so saved
    /// robots and records replay exactly. 2 corrects two faults of the first rules: a dodge
    /// changes the bot's direction and never raises its speed (the first rules add the push to
    /// the command, which with `congestion_awareness` above about 0.5 carries a bot past its
    /// shooting spot at full speed), and a bot waiting at its spot for a goal that is closed is
    /// not counted as stalled (the first rules abandon the goal after `abandon_ticks` and keep
    /// it banned after it opens). New work should set 2.
    #[serde(default, skip_serializing_if="Option::is_none")] rules:Option<u32>
});
impl DriverProfile {
    /// This profile with every field it leaves unset taken from `base`.
    pub fn over(&self, base: &DriverProfile) -> DriverProfile {
        let (Ok(serde_json::Value::Object(mut out)), Ok(serde_json::Value::Object(own))) =
            (serde_json::to_value(base), serde_json::to_value(self))
        else {
            unreachable!("a driver profile serializes to an object")
        };
        out.extend(own);
        serde_json::from_value(serde_json::Value::Object(out)).expect("same fields")
    }
    /// Sets nothing but `pacing`: a decision rule with no chance in it, so the robot's inputs
    /// stay nominal.
    pub fn only_paces(&self) -> bool {
        let rest = Self {
            pacing: None,
            rules: None,
            ..self.clone()
        };
        serde_json::to_value(rest).is_ok_and(|v| v.as_object().is_some_and(|o| o.is_empty()))
    }
    pub fn valid(&self) -> bool {
        let unit = |v: Option<f32>| v.is_none_or(|v| (0.0..=1.).contains(&v));
        self.label
            .as_ref()
            .is_none_or(|l| !l.trim().is_empty() && l.len() <= 64)
            && self.reaction_jitter.is_none_or(|n| n <= 50)
            && self
                .throttle_variation
                .is_none_or(|v| (0.0..=0.5).contains(&v))
            && self.aim_error.is_none_or(|v| (0.0..=0.2).contains(&v))
            && self.align_delay.as_ref().is_none_or(|v| v.within(0., 300.))
            && self.execution.is_none_or(|v| (0.05..=1.).contains(&v))
            && self.reconsider_ticks.is_none_or(|n| n <= 1000)
            && self.abandon_ticks.is_none_or(|n| (50..=3000).contains(&n))
            && self.recovery_ticks.is_none_or(|n| n <= 600)
            && unit(self.congestion_awareness)
            && unit(self.risk)
            && self.rules.is_none_or(|n| (1..=2).contains(&n))
    }
}
choice!(CalibrationStatus {
    Uncalibrated,
    Estimated,
    Partial,
    Calibrated
});
// Where a robot's numbers came from. Written when a calibration profile is applied.
// See docs/FIDELITY_SPEC.md section 2.4.
record!(CalibrationRef {
    /// Calibration profile id.
    id: String,
    /// SHA-256 of the applied profile document.
    hash: String,
    /// Computed from the provenance of the applied quantities, never typed in.
    status: CalibrationStatus,
    measured: u32,
    fitted: u32,
    estimated: u32,
    defaults: u32,
    /// True when any source of the profile is synthetic test data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    synthetic: bool,
    /// SHA-256 of the robot's calibrated fields at apply time. A mismatch means edited since.
    fingerprint: String
});
impl CalibrationRef {
    pub fn valid(&self) -> bool {
        let digest = |s: &str| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit());
        let total = self.measured + self.fitted + self.estimated + self.defaults;
        let sourced = self.measured + self.fitted;
        valid_id(&self.id)
            && digest(&self.hash)
            && digest(&self.fingerprint)
            && total <= 256
            && self.status
                == if total > 0 && sourced == total {
                    CalibrationStatus::Calibrated
                } else if sourced > 0 {
                    CalibrationStatus::Partial
                } else if self.estimated > 0 {
                    CalibrationStatus::Estimated
                } else {
                    CalibrationStatus::Uncalibrated
                }
    }
}
record!(Robot {
    #[serde(default, skip_serializing_if="Option::is_none")] drivetrain:Option<Drivetrain>,
    #[serde(default, skip_serializing_if="Option::is_none")] reliability:Option<Reliability>,
    #[serde(default, skip_serializing_if="Option::is_none")] driver:Option<DriverProfile>,
    #[serde(default, skip_serializing_if="Option::is_none")] calibration:Option<CalibrationRef>,
    /// Bumper and battery figures for the season's robot limits. Absent means typical ones.
    #[serde(default, skip_serializing_if="Option::is_none")] build:Option<crate::limits::Build>,
    /// Its battery and motors. With it the drive, the shooter and the other mechanisms run on motor
    /// curves and a battery that sags under load; `drivetrain` then only adds its response delays.
    /// Absent means mechanisms that never slow down. docs/POWER.md
    #[serde(default, skip_serializing_if="Option::is_none")] power:Option<crate::power::Power>,
    /// The robot's own CAD, simplified: its collision shape, inertia and moving parts. Written by
    /// the app's CAD import, never by hand. Absent means a plain box.
    #[serde(default, skip_serializing_if="Option::is_none")] cad:Option<crate::cad::RobotCad>,
    /// Which mechanisms the robot has. Absent means a front intake, a shooter and whatever `arm` allows.
    equipment:Option<Equipment>,
    /// Piece ids this robot takes. Absent or null means the PRIMARY PIECE ONLY: list every type the robot handles.
    allowed_pieces: Option<Vec<String>>,
    /// Piece id of the preload. Absent or null means the primary piece.
    preload_type: Option<String>,
    /// How a bot drives this robot when no person does. Absent means it stands still outside its route.
    bot:Option<Bot>,
    /// False turns off automatic aiming for a human driver. Leave out to keep it on.
    auto_aim: Option<bool>,
    #[serde(default, skip_serializing_if="Option::is_none")] auto_align:Option<bool>,
    /// Arm for placing and climbing. Absent means neither.
    arm: Option<Arm>,
    /// Unique id, shown to people.
    id: String,
    /// Alliance: 0 or 1.
    side: usize,
    /// Starting x, y in m and heading in rad.
    start:V,
    /// Chassis, drive and shooter figures.
    profile:Profile,
    /// Pieces held at the start.
    preload: usize,
    /// Authored autonomous waypoints. Empty lets the bot play autonomous itself.
    route: Vec<Waypoint>
});
record!(Tube {
    length: f32,
    bore: f32
});
/// A solid piece shape other than a sphere or tube, in the piece's own frame (Z up as it rests,
/// origin at the body's origin).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum PieceShape {
    /// A box of this length, width and height, m, centred on the origin.
    Box { size: V },
    /// A frustum (a cone when `top_radius` is 0) standing on its base: base radius is the
    /// piece's `radius`, `height` m, centred on the origin along Z.
    Frustum { height: f32, top_radius: f32 },
    /// An ellipsoid of this length, width and height, m, centred on the origin: an egg, seed,
    /// football or flattened ball. It collides as a 62-point solid, not a smooth surface.
    Ellipsoid { size: V },
    /// One or more convex solids, each the convex hull of its points (m, 4 to 64 each, at most
    /// 8 parts). Several parts make a non-convex piece such as an L, a T or a bracket.
    Hull { parts: Vec<Vec<V>> },
}
impl PieceShape {
    /// Every corner point, for bounds. Frustum circles are sampled.
    pub fn points(&self, radius: f32) -> Vec<V> {
        match self {
            Self::Box { size: [x, y, z] } => (0..8)
                .map(|k| {
                    let s = |bit: usize, v: f32| if k & bit == 0 { -v / 2. } else { v / 2. };
                    [s(1, *x), s(2, *y), s(4, *z)]
                })
                .collect(),
            Self::Frustum { height, top_radius } => (0..16)
                .flat_map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 16.;
                    let (sin, cos) = a.sin_cos();
                    [
                        [radius * cos, radius * sin, -height / 2.],
                        [top_radius * cos, top_radius * sin, height / 2.],
                    ]
                })
                .collect(),
            Self::Ellipsoid { size: [x, y, z] } => {
                let mut out = vec![[0., 0., -z / 2.], [0., 0., z / 2.]];
                for ring in 1..6 {
                    let (across, up) = (ring as f32 * std::f32::consts::PI / 6.).sin_cos();
                    out.extend((0..12).map(|k| {
                        let (sin, cos) = (k as f32 * std::f32::consts::TAU / 12.).sin_cos();
                        [x / 2. * across * cos, y / 2. * across * sin, z / 2. * up]
                    }));
                }
                out
            }
            Self::Hull { parts } => parts.iter().flatten().copied().collect(),
        }
    }
}
record!(Piece {
    /// Makes the piece a hollow tube or flat ring of outer `radius` (MECHANICS.md, "Hollow tubes").
    #[serde(skip_serializing_if="Option::is_none")] tube:Option<Tube>,
    /// A box, cone or convex (or several-part) shape instead of a sphere. `radius` is then the
    /// size intakes, goals and stations see (about half the piece's width); for a Frustum it is
    /// also the base radius.
    #[serde(default, skip_serializing_if="Option::is_none")] shape:Option<PieceShape>,
    /// Display color as #RRGGBB. Presentation only.
    #[serde(default, skip_serializing_if="Option::is_none")] color:Option<String>,
    /// Spin damping. Absent means the legacy 1.2.
    #[serde(default, skip_serializing_if="Option::is_none")] angular_damping:Option<f32>,
    /// Lumped air drag and rolling loss. Absent means none.
    #[serde(default, skip_serializing_if="Option::is_none")] linear_damping:Option<f32>,
    /// How the piece squashes. Absent means rigid. Used by the test bench, and in matches when
    /// the season sets `soft_pieces`.
    #[serde(default, skip_serializing_if="Option::is_none")] soft:Option<crate::bench::SoftPiece>,
    /// Unique id.
    id: String,
    /// Radius of a ball, or the half width intakes, goals and stations see for another shape, m.
    radius: f32,
    /// kg.
    mass: f32,
    /// Friction coefficient.
    friction: f32,
    /// Restitution, 0 (dead) to 1.
    bounce: f32,
    /// Where each piece of this type starts on the field, m (x, y, z of its centre).
    spawns: Vec<V>
});
record!(Avoid {
    /// Id of a foul rule with a positive zone box.
    rule: String,
    /// Alliance whose bots stay out of that zone: 0 or 1.
    side: usize,
    /// Phase ids in which they stay out. Absent means every phase.
    #[serde(skip_serializing_if="Option::is_none")] phases:Option<Vec<String>>
});
record!(Button {
    /// Name shown on the button instead of the id.
    #[serde(default, skip_serializing_if="Option::is_none")] label:Option<String>,
    id: String,
    /// The alliance whose human player presses it.
    side: usize
});
record!(Pinning {
    /// Ticks in one counting period, also how long the robots must stay apart to end a count.
    ticks: u32,
    /// Separation, or travel from where the pin began, that pauses the count (m).
    distance: f32
});
record!(StartZone {
    side: usize,
    /// The manual rule this comes from, shown when a robot breaks it.
    source: String,
    min: V,
    max: V
});
record!(Reward {
    /// What a robot does, in the manual's words: "Score in the hub", "Climb".
    action: String,
    /// What it earns, in match points.
    points: f32,
    #[serde(default, skip_serializing_if="Option::is_none")] note:Option<String>
});
record!(Reference {
    url: String,
    title: String,
    /// What was taken from this page.
    took: String
});
record!(Strategy {
    name: String,
    note: String,
    /// The one the ideas are built for.
    chosen: bool
});
record!(Idea {
    /// The scoring action it serves. Ideas with the same action share a column.
    action: String,
    title: String,
    /// What it is and how it works, one or two sentences.
    what: String,
    /// The estimate behind it, with units: "gap 0.20 m, piece 0.24 m".
    #[serde(default, skip_serializing_if="Option::is_none")] numbers:Option<String>,
    /// The earlier game it is borrowed from. Absent means it was worked out from this game's manual.
    #[serde(default, skip_serializing_if="Option::is_none")] earlier:Option<String>,
    #[serde(default)] sources:Vec<Reference>,
    /// Kept ideas are the ones worth building; dropped ones say why in `why`.
    kept: bool,
    why: String,
    /// The `name` of the `bench_examples` entry that tries it.
    #[serde(default, skip_serializing_if="Option::is_none")] bench:Option<String>
});
record!(Research {
    /// What the game rewards and what limits a robot, in a few sentences.
    summary: String,
    #[serde(default)] rewards:Vec<Reward>,
    #[serde(default)] strategies:Vec<Strategy>,
    #[serde(default)] ideas:Vec<Idea>
});
record!(Season {
    /// Mechanism ideas for this game, shown as the Prototype page's Examples in place of the generic
    /// ones. Each is a bench (docs/PROTOTYPING_SPEC.md) built around one of this game's pieces.
    /// At most 8. Absent keeps the generic examples.
    /// What was found out about the game before it was built, shown on the Research page: what it
    /// rewards, the strategies weighed and the mechanism ideas kept or dropped. Changes nothing in a match.
    #[serde(default, skip_serializing_if="Option::is_none")] research:Option<Research>,
    #[serde(default, skip_serializing_if="Option::is_none")] bench_examples:Option<Vec<crate::bench::Bench>>,
    /// Pieces with a `soft` block deform while they are squeezed. Absent or false keeps every
    /// piece rigid, as all games made before this setting play.
    #[serde(default, skip_serializing_if="Option::is_none")] soft_pieces:Option<bool>,
    /// Where robots may start: a robot's box must overlap one of its alliance's zones. An alliance
    /// with none may start anywhere.
    #[serde(skip_serializing_if="Option::is_none")] start_zones:Option<Vec<StartZone>>,
    /// Construction limits every robot must meet. Absent means none are checked.
    #[serde(skip_serializing_if="Option::is_none")] robot_limits:Option<crate::limits::RobotLimits>,
    /// How pins are counted for `Pin` rules. Absent means pins are not watched.
    #[serde(skip_serializing_if="Option::is_none")] pinning:Option<Pinning>,
    /// Foul zones bots stay out of. Every RobotEnter foul needs an entry for each alliance it can penalize, or bots drive in (advice code A_AVOID).
    #[serde(skip_serializing_if="Option::is_none")] bot_avoid:Option<Vec<Avoid>>,
    /// Buttons a human player presses during a match (a game-specific action). A `Button` rule
    /// says what a press does. Absent means none.
    #[serde(default, skip_serializing_if="Option::is_none")] buttons:Option<Vec<Button>>,
    /// Multiplier on profile.grip for robots using the force-limited drivetrain. Absent means 1.
    #[serde(default, skip_serializing_if="Option::is_none")] surface_grip:Option<f32>,
    /// Friction coefficient of the carpet for pieces and structures. Absent means the default.
    #[serde(skip_serializing_if="Option::is_none")] floor_friction:Option<f32>,
    /// Height of the field wall, m. Absent means 0.6.
    #[serde(skip_serializing_if="Option::is_none")] perimeter_height:Option<f32>,
    /// Sources, hashes and CAD registration of an official game. Absent for synthetic games.
    #[serde(skip_serializing_if="Option::is_none")] evidence:Option<crate::registration::Evidence>,
    /// Driver behaviour for every bot-driven robot that has no `driver` of its own, so a season
    /// can make its stock bots miss, hesitate and misjudge like people instead of playing
    /// perfectly. Same fields and limits as `robot.driver`; a robot's own profile wins.
    #[serde(default, skip_serializing_if="Option::is_none")] bot_driver:Option<DriverProfile>,
    /// Which engine rules the game plays with. Absent or 1 keeps the first rules, so games made
    /// before this setting replay exactly. 2 corrects three faults: a bot leaves a piece on the
    /// floor when its alliance has nowhere open to score that type (every place station for it
    /// is taken or spoken for by a piece a teammate holds, and no goal takes it) and sets down one it
    /// is stuck with, instead of filling its hopper with pieces that block it; and the
    /// floor is 2 m thick instead of 0.2 m, so a piece crushed more than 0.1 m into it is pushed
    /// back up instead of out underneath; and a robot on a block that slides sideways is held
    /// against the block, not against the field, so it rides with it. With `soft_pieces`, a piece squashed past its
    /// `max_squash` is also written to the ledger as `Crushed`. Every new game should set 2.
    #[serde(default, skip_serializing_if="Option::is_none")] engine_rules:Option<u32>,
    /// Always 1.
    version: u32,
    /// Unique id of the game (letters, digits, - and _).
    id: String,
    /// Revision of this draft. An installed revision is never overwritten.
    revision: String,
    /// Which manual and updates this was made from, or a statement that the game is synthetic.
    manual: String,
    /// Event level or other variant the values are for.
    variant: String,
    /// Length (x) and width (y) of the field inside the walls, m. Alliance 0 is at x = 0.
    field:[f32;2],
    /// Translation that puts the field CAD into field coordinates, m.
    cad_offset:V,
    /// Rotation of the field CAD, rad about x, y and z.
    cad_rotation:V,
    /// For each alliance, the y of its three driver stations, m. Null when not known.
    driver_station_y: Option<[[f32;3];2]>,
    /// Human player feeds.
    sources: Option<Vec<Source>>,
    /// Places to put pieces, climb or park.
    stations: Option<Vec<Station>>,
    /// Exact names of CAD parts not drawn: the game pieces staged in the model.
    hidden_parts: Option<Vec<String>>,
    /// Fouls, bonuses, counters and ranking points, in the order they are applied.
    rules: Option<Vec<crate::rules::Rule>>,
    /// Collision boxes of the field structures.
    blocks: Vec<Block>,
    /// Goals a piece scores in by passing through an opening.
    targets: Vec<Target>,
    /// The periods of a match, in order. One tick is 0.01 s.
    phases: Vec<Phase>,
    /// The default robots. Each needs the mechanisms for every scoring action of the game.
    robots: Vec<Robot>,
    /// The primary piece type.
    piece:Piece,
    /// Further piece types.
    extra_pieces:Option<Vec<Piece>>,
    /// What of the manual is modelled, how well, and what is not. At most 128 entries.
    coverage: Vec<Coverage>
});
record!(Layout {
    field:Dimensions,
    tags: Vec<Tag>,
    /// Set only on a layout derived from the field CAD by `frc-sim provisional-layout`
    /// because the official one was not available. Never present in an official file.
    #[serde(default, skip_serializing_if="Option::is_none")] provisional: Option<Provisional>
});
record!(Provisional {
    /// Always "cad": tag poses were computed from the registration landmarks.
    source: String,
    step_sha256: String,
    geometry_sha256: String,
    note: String
});
record!(Dimensions {
    length: f32,
    width: f32
});
record!(Tag {
    ID: u32,
    pose: Pose
});
record!(Pose {
    translation: Translation,
    rotation: Rotation
});
record!(Translation {
    x: f32,
    y: f32,
    z: f32
});
record!(Rotation {
    quaternion: Quaternion
});
record!(Quaternion {
    W: f32,
    X: f32,
    Y: f32,
    Z: f32
});
/// A display name: 1 to 40 printable characters.
pub fn label_ok(label: &Option<String>) -> bool {
    label.as_ref().is_none_or(|l| {
        (1..=40).contains(&l.chars().count()) && l.trim() == l && !l.chars().any(char::is_control)
    })
}
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}
use rapier3d::{
    na::{Isometry3, Translation3, UnitQuaternion, Vector3},
    parry::{
        query::intersection_test,
        shape::{Ball, Cuboid},
    },
};
impl Piece {
    /// Bounding sphere radius about the body origin.
    pub fn extent(&self) -> f32 {
        if let Some(shape) = &self.shape {
            return shape
                .points(self.radius)
                .iter()
                .map(|[x, y, z]| (x * x + y * y + z * z).sqrt())
                .fold(0., f32::max);
        }
        self.tube
            .as_ref()
            .map_or(self.radius, |t| self.radius.hypot(t.length / 2.))
    }
    /// Farthest reach of the piece across the floor plane from its origin, as it rests.
    pub fn plan_radius(&self) -> f32 {
        self.shape.as_ref().map_or(self.radius, |shape| {
            shape
                .points(self.radius)
                .iter()
                .map(|[x, y, _]| x.hypot(*y))
                .fold(0., f32::max)
        })
    }
    /// Reach of the piece above its body origin as it rests.
    pub fn height_top(&self) -> f32 {
        if let Some(shape) = &self.shape {
            return shape
                .points(self.radius)
                .iter()
                .map(|p| p[2])
                .fold(f32::MIN, f32::max);
        }
        self.tube.as_ref().map_or(self.radius, |t| t.length / 2.)
    }
    /// Height of the body origin above the floor when the piece rests as declared.
    pub fn height_radius(&self) -> f32 {
        if let Some(shape) = &self.shape {
            return -shape
                .points(self.radius)
                .iter()
                .map(|p| p[2])
                .fold(f32::MAX, f32::min);
        }
        self.tube.as_ref().map_or(self.radius, |t| t.length / 2.)
    }
}
impl Station {
    pub fn value(&self, phase: &str) -> i32 {
        self.phase_points
            .as_ref()
            .and_then(|v| v.get(phase))
            .copied()
            .unwrap_or(self.points)
    }
}
/// The convex hull of these points is a solid at least 5 mm thick: its volume over half its
/// surface area, which is the thickness of a plate. Flat or nearly flat points would collide as
/// a sheet of no thickness.
pub(crate) fn encloses(q: &[V]) -> bool {
    let points: Vec<_> = q.iter().map(|v| rapier3d::na::Point3::from(*v)).collect();
    rapier3d::parry::shape::ConvexPolyhedron::from_convex_hull(&points).is_some_and(|hull| {
        let (vertices, faces) = hull.to_trimesh();
        let area: f32 = faces
            .iter()
            .map(|[i, j, k]| {
                let (a, b, c) = (
                    vertices[*i as usize],
                    vertices[*j as usize],
                    vertices[*k as usize],
                );
                (b - a).cross(&(c - a)).norm() / 2.
            })
            .sum();
        let volume = rapier3d::parry::shape::Shape::mass_properties(&hull, 1.).mass();
        area > 0. && volume / (area / 2.) >= 0.005
    })
}
/// Whether a body of this size and mass can have this inertia about X, Y and Z, kg m².
pub(crate) fn inertia_ok(inertia: &V, size: V, mass: f32) -> bool {
    let [a, b, h] = size.map(|v| v * v);
    // Three times the inertia of a uniform box is all the mass at the corners. Far below it the
    // solver would spin the robot at a touch.
    let boxed = [b + h, a + h, a + b].map(|v| v * mass / 12.);
    let largest = inertia.iter().fold(0f32, |a, b| a.max(*b));
    inertia.iter().sum::<f32>() * 1.001 >= 2. * largest
        && inertia
            .iter()
            .zip(boxed)
            .all(|(i, b)| (0.02 * b..=3.01 * b).contains(i))
}
/// `Robot.cad` against the profile it was derived for. The text after the code is the reason.
/// How far a moving part may reach when no `robot_limits` say: past the box in plan, and above
/// the floor, m. Wide enough for any robot, narrow enough to catch a wrong unit or axis.
pub(crate) const MOVING_OUT: f32 = 2.;
pub(crate) const MOVING_UP: f32 = 4.;
/// How far under the floor a moving part may be drawn, m. The engine lets a part overlap the
/// floor by 3 mm before it counts as blocked (physics.rs `SKIN`), so a part lower than this
/// would never come out.
pub(crate) const MOVING_UNDER: f32 = 0.002;
/// Greatest joint position of a moving part: a full turn, or 3 m.
pub(crate) const MOVING_TURN: f32 = 6.3;
pub(crate) const MOVING_SLIDE: f32 = 3.;
/// `Robot.cad.moving`: each part inside the robot's size when stowed, and over its whole travel
/// inside the season's extension and height limits (the bounds above where it declares none).
pub(crate) fn check_moving(
    list: &[crate::cad::CadMoving],
    joints: usize,
    size: V,
    limits: Option<&crate::limits::RobotLimits>,
    bumper: f32,
) -> Result<(), String> {
    use crate::cad::{moving_poses, CadMoving, JointKind};
    if list.len() > 8 {
        return Err("at most 8 moving parts: leave out the ones that matter least".into());
    }
    let finite = |v: &V| v.iter().all(|x| x.is_finite() && x.abs() <= 10.);
    for (k, m) in list.iter().enumerate() {
        let at = format!("moving/{k} ({})", m.name);
        if m.name.chars().count() > 64 {
            return Err(format!(
                "moving/{k} has a name of {} characters: shorten it to 64",
                m.name.chars().count()
            ));
        }
        if !CadMoving::moves(m.role) {
            return Err(format!(
                "{at} has role {:?}, which does not move in a match: use IntakeDeploy, Elevator, Arm or Climber, or leave the entry out",
                m.role
            ));
        }
        let span = if m.kind == JointKind::Revolute {
            MOVING_TURN
        } else {
            MOVING_SLIDE
        };
        if !finite(&m.origin)
            || !finite(&m.axis)
            || ((m.axis.iter().map(|x| x * x).sum::<f32>()).sqrt() - 1.).abs() >= 0.01
            || !(m.stowed.abs() <= span && m.extended.abs() <= span)
            || (m.extended - m.stowed).abs() < 1e-4
        {
            return Err(format!(
                "{at} needs a finite origin, a unit axis, and stowed and extended positions that differ, within {span} (rad for Revolute, m for Slider)"
            ));
        }
        if m.parent.is_some_and(|p| p >= k) || m.joint.is_some_and(|j| j >= joints) {
            return Err(format!(
                "{at}: parent must be an earlier moving entry and joint an entry of joints"
            ));
        }
        if !(1..=8).contains(&m.solids.len()) {
            return Err(format!("{at} needs 1 to 8 solids"));
        }
        for (n, s) in m.solids.iter().enumerate() {
            if !(4..=32).contains(&s.len()) || !s.iter().all(finite) || !encloses(s) {
                return Err(format!(
                    "{at} solids/{n} needs 4 to 32 finite points that enclose a volume"
                ));
            }
        }
    }
    // Stowed, everything is inside the box the rest of the engine plans with.
    let reach = |shares: &[f32], k: usize| {
        let pose = moving_poses(list, shares)[k];
        let mut far = [0f32; 3];
        let mut low = f32::MAX;
        for p in list[k].solids.iter().flatten() {
            let v = pose * rapier3d::na::Point3::from(*p);
            for i in 0..3 {
                far[i] = far[i].max(if i < 2 { v[i].abs() } else { v[i] } - size[i] / 2.);
            }
            low = low.min(v.z + size[2] / 2.);
        }
        (far, low)
    };
    let stowed = vec![0.; list.len()];
    let out = (limits.and_then(|l| l.extension.as_ref()))
        .map(|l| ((l.max - bumper).max(0.), l.source.as_str()));
    let up = (limits.and_then(|l| l.height.as_ref())).map(|l| (l.max, l.source.as_str()));
    for (k, m) in list.iter().enumerate() {
        let at = format!("moving/{k} ({})", m.name);
        let (far, _) = reach(&stowed, k);
        if !far.iter().all(|x| x.is_finite() && *x <= 0.02) {
            return Err(format!(
                "{at} is outside the robot's size ({:?} m) when stowed: set `stowed` to the position where it is folded in, or make the size larger",
                size
            ));
        }
        // Over its whole travel and that of what it rides on, by a method that is never short
        // of the truth (`moving_extent`).
        let e = crate::cad::moving_extent(list, k);
        let plan = (e.x - size[0] / 2.).max(e.y - size[1] / 2.).max(0.);
        let (top, low) = (e.top + size[2] / 2., e.low + size[2] / 2.);
        if !(plan.is_finite() && top.is_finite()) || low < -MOVING_UNDER {
            return Err(format!(
                "{at} goes {:.3} m under the floor on its way out: check its axis and origin, or shorten its travel (`extended`) to where it meets the floor",
                -low
            ));
        }
        // A part on several hinges is measured a little too large. Say by how much at most,
        // so a robot refused within that margin is not a mystery.
        let slack = if e.slack > 0.001 {
            format!(
                " (it rides on hinges, so this figure may be up to {:.3} m too large)",
                e.slack
            )
        } else {
            String::new()
        };
        let (most, source) = out.unwrap_or((MOVING_OUT, ""));
        if plan > most + 0.0005 {
            return Err(if source.is_empty() {
                format!("{at} reaches {plan:.3} m past the robot's box when extended{slack}, and a robot_limits-free season accepts at most {MOVING_OUT} m: check the unit, axis and `extended`")
            } else {
                format!("{at} reaches {plan:.3} m past the robot's box when extended{slack} and this game allows {most:.3} m past the bumpers ({source}): shorten its travel (`extended`) or leave the entry out")
            });
        }
        let (most, source) = up.unwrap_or((MOVING_UP, ""));
        if top > most + 0.0005 {
            return Err(if source.is_empty() {
                format!("{at} reaches {top:.3} m above the floor when extended{slack}, and a season without a height limit accepts at most {MOVING_UP} m: check the unit, axis and `extended`")
            } else {
                format!("{at} reaches {top:.3} m above the floor when extended{slack} and this game allows {most:.3} m ({source}): shorten its travel (`extended`) or leave the entry out")
            });
        }
    }
    Ok(())
}
fn check_cad(
    c: &crate::cad::RobotCad,
    q: &Profile,
    limits: Option<&crate::limits::RobotLimits>,
    bumper: f32,
) -> Result<(), String> {
    let near = |v: &V| {
        v.iter()
            .zip(q.size)
            .all(|(x, side)| x.is_finite() && x.abs() <= side / 2. + 0.02)
    };
    let finite = |v: &V| v.iter().all(|x| x.is_finite() && x.abs() <= 10.);
    let fail = |what: String| Err(what);
    if c.id.is_empty() || c.id.len() > 64 || c.name.len() > 256 {
        return fail("id must be 1 to 64 characters and name at most 256".into());
    }
    // The base is a box with rounded 35 mm edges, so it cannot be flatter than that allows.
    if !(c.base >= 0.08 && c.base <= q.size[2] + 0.001) {
        return fail(format!(
            "base must be between 0.08 m and the robot's height, {} m",
            q.size[2]
        ));
    }
    if c.solids.len() > 48 {
        return fail("at most 48 solids".into());
    }
    for (k, s) in c.solids.iter().enumerate() {
        if !(4..=32).contains(&s.len()) || !s.iter().all(near) {
            return fail(format!(
                "solids/{k} needs 4 to 32 points inside the robot's size ({:?} m); import the CAD again after changing the size",
                q.size
            ));
        }
        if !encloses(s) {
            return fail(format!("solids/{k} is flat: it must enclose a volume"));
        }
    }
    if c.inertia.is_some_and(|i| !inertia_ok(&i, q.size, q.mass)) {
        return fail("inertia is not possible for this mass and size".into());
    }
    let unit = |v: &V| finite(v) && (v.iter().map(|x| x * x).sum::<f32>().sqrt() - 1.).abs() < 0.01;
    // In order and within what an import can hold, so that a viewer can write them out.
    let ranges = |r: &[[u32; 2]]| {
        r.len() <= 8192
            && r.iter()
                .all(|[a, b]| a <= b && (*b as usize) < crate::cad::import::PARTS)
            && r.windows(2).all(|w| w[0][1] < w[1][0])
    };
    if c.joints.len() > 64 {
        return fail("at most 64 joints".into());
    }
    for (k, j) in c.joints.iter().enumerate() {
        if j.parent.is_some_and(|p| p >= k) {
            return fail(format!("joints/{k} parent must be an earlier joint"));
        }
        if !finite(&j.origin)
            || !unit(&j.axis)
            || j.name.len() > 256
            || !ranges(&j.parts)
            || !j
                .limits
                .is_none_or(|[a, b]| a <= b && a.abs() <= 1000. && b.abs() <= 1000.)
        {
            return fail(format!(
                "joints/{k} needs a finite origin, a unit axis, limits in order and part ranges in order"
            ));
        }
    }
    check_moving(&c.moving, c.joints.len(), q.size, limits, bumper)?;
    let q = c.placement;
    if !finite(&q.position)
        || !((q.rotation.iter().map(|x| x * x).sum::<f32>()).sqrt() - 1.)
            .abs()
            .lt(&0.01)
        || !ranges(&c.hidden)
    {
        return fail("placement needs a finite position and a unit rotation, and hidden needs part ranges in order".into());
    }
    Ok(())
}
fn footprint(r: &Robot) -> (Isometry3<f32>, Cuboid) {
    let [x, y, h] = r.start;
    (
        Isometry3::from_parts(
            Translation3::new(x, y, r.profile.size[2] / 2.),
            UnitQuaternion::from_euler_angles(0., 0., h),
        ),
        Cuboid::new(Vector3::from(r.profile.size) * 0.5),
    )
}
fn obstacle(b: &Block) -> (Isometry3<f32>, Cuboid) {
    (
        Isometry3::from_parts(
            Translation3::from(Vector3::from(b.center)),
            UnitQuaternion::from_euler_angles(0., b.pitch, b.yaw.unwrap_or_default()),
        ),
        Cuboid::new(Vector3::from(b.size) * 0.5),
    )
}
impl Robot {
    /// Uncertain robots draw from seeded streams: any `reliability` or `driver` block. A robot
    /// with neither is nominal. See docs/FIDELITY_SPEC.md section 2.2.
    pub fn uncertain(&self) -> bool {
        self.reliability.is_some() || self.driver.is_some()
    }
    pub fn can(&self, action: Action) -> bool {
        let e = self.equipment.as_ref();
        match action {
            Action::Idle => true,
            Action::Intake => e.is_none_or(|e| e.intake),
            Action::Fire => e.is_none_or(|e| e.shooter),
            Action::Place => self.arm.is_some() && e.is_none_or(|e| e.place),
            Action::Climb => self.arm.is_some() && e.is_none_or(|e| e.climb),
        }
    }
    pub fn intake_edge(&self) -> Edge {
        self.equipment
            .as_ref()
            .map_or(Edge::Front, |e| e.intake_edge)
    }

    pub fn accepts(&self, season: &Season, kind: usize) -> bool {
        self.allowed_pieces
            .as_ref()
            .map_or(kind == 0, |ids| ids.contains(&season.piece_at(kind).id))
    }
}
impl Season {
    /// The driver actions the app offers for each default robot, as the control bar derives them:
    /// a control exists only when the robot has the mechanism and the season has something to use it on.
    pub fn driver_controls(&self) -> Vec<(String, Vec<&'static str>)> {
        let stations = self.stations.as_deref().unwrap_or_default();
        self.robots
            .iter()
            .map(|r| {
                let fits = |kind: &Option<String>| {
                    self.piece_index(kind.as_deref())
                        .is_some_and(|k| r.accepts(self, k))
                };
                let has = |task: Task| stations.iter().any(|t| t.side == r.side && t.kind == task);
                let shoot = r.can(Action::Fire)
                    && self
                        .targets
                        .iter()
                        .any(|t| t.side == r.side && fits(&t.piece_type));
                let place = r.can(Action::Place) && has(Task::Place);
                let levels = stations
                    .iter()
                    .any(|t| t.side == r.side && t.socket.is_some());
                let dump = self
                    .sources
                    .iter()
                    .flatten()
                    .any(|g| g.side == r.side && g.stock > 0 && !g.open);
                let offered = [
                    (r.can(Action::Intake), "Intake"),
                    (shoot, "Shoot"),
                    (shoot, "Drive to shoot"),
                    (place && levels, "Pick scoring level"),
                    (place, "Place"),
                    (r.can(Action::Climb) && has(Task::Climb), "Climb"),
                    (dump, "Human player dump"),
                ];
                let list = offered.into_iter().filter(|x| x.0).map(|x| x.1).collect();
                (r.id.clone(), list)
            })
            .collect()
    }
    pub fn pieces(&self) -> impl Iterator<Item = &Piece> {
        std::iter::once(&self.piece).chain(self.extra_pieces.iter().flatten())
    }
    pub fn piece_index(&self, name: Option<&str>) -> Option<usize> {
        name.map_or(Some(0), |name| self.pieces().position(|p| p.id == name))
    }
    /// The driver profile robot `i` plays with: its own fields over the season's `bot_driver`
    /// for a bot, its own profile otherwise.
    pub fn driver_for(&self, i: usize) -> Option<DriverProfile> {
        let r = &self.robots[i];
        match (
            &r.driver,
            self.bot_driver.as_ref().filter(|_| r.bot.is_some()),
        ) {
            (Some(own), Some(base)) => Some(own.over(base)),
            (own, base) => own.as_ref().or(base).cloned(),
        }
    }
    /// The same game with `bot_driver` written into each bot's own profile and then cleared.
    /// It simulates exactly like `self`; experiments compare robots in this form, so a driver
    /// setting reads and changes the profile the bot actually plays with.
    pub fn resolved(&self) -> Season {
        let mut out = self.clone();
        for i in 0..out.robots.len() {
            out.robots[i].driver = self.driver_for(i);
        }
        out.bot_driver = None;
        out
    }
    pub fn piece_at(&self, kind: usize) -> &Piece {
        if kind == 0 {
            &self.piece
        } else {
            &self.extra_pieces.as_ref().unwrap()[kind - 1]
        }
    }
    fn check_piece(&self, name: &Option<String>) -> Result<&Piece> {
        let i = self
            .piece_index(name.as_deref())
            .ok_or_else(|| anyhow::anyhow!("E_PIECE unknown type {name:?}"))?;
        Ok(self.piece_at(i))
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.hidden_parts
                .as_ref()
                .is_none_or(|v| v.len() <= 128 && v.iter().all(|name| name.len() <= 640)),
            "E_LIMIT hidden parts"
        );
        let [l, w] = self.field;
        ensure!(
            self.floor_friction.is_none_or(|v| (0.0..=2.).contains(&v)),
            "E_RANGE /floor_friction"
        );
        ensure!(
            self.perimeter_height
                .is_none_or(|v| (0.05..=5.).contains(&v)),
            "E_RANGE /perimeter_height"
        );
        ensure!(
            self.surface_grip.is_none_or(|v| (0.2..=1.5).contains(&v)),
            "E_RANGE /surface_grip"
        );
        ensure!(self.version == 1, "E_VERSION /version expected 1");
        if let Some(r) = &self.research {
            r.check(self.bench_examples.as_deref().unwrap_or_default())?;
        }
        if let Some(list) = &self.bench_examples {
            ensure!(list.len() <= 8, "E_LIMIT bench_examples: at most 8");
            for (k, b) in list.iter().enumerate() {
                crate::bench::solve::check(b)
                    .map_err(|e| anyhow::anyhow!("E_BENCH /bench_examples/{k}: {e}"))?;
            }
        }
        ensure!(
            valid_id(&self.id)
                && valid_id(&self.revision)
                && !self.manual.is_empty()
                && !self.variant.is_empty(),
            "E_ID /id revision, manual and variant required"
        );
        ensure!(
            (2.0..=50.).contains(&l)
                && (2.0..=30.).contains(&w)
                && self.cad_offset.iter().all(|v| v.abs() < 100.)
                && self.cad_rotation.iter().all(|v| v.abs() < 7.),
            "E_RANGE /field or CAD transform"
        );
        let inside = |[x, y, z]: V, r: f32| {
            x >= r && x <= l - r && y >= r && y <= w - r && z >= r && z <= 10.
        };
        if let Some(rows) = self.driver_station_y {
            for row in rows {
                ensure!(
                    row.iter().all(|y| *y > 0. && *y < w)
                        && row[0] != row[1]
                        && row[1] != row[2]
                        && row[0] != row[2],
                    "E_RANGE /driver_station_y"
                );
            }
        }
        let starts = self.start_zones.as_deref().unwrap_or_default();
        ensure!(starts.len() <= 16, "E_LIMIT /start_zones");
        for (i, z) in starts.iter().enumerate() {
            ensure!(
                z.side < 2
                    && (1..=64).contains(&z.source.len())
                    && (0..3).all(|k| z.min[k] >= 0. && z.min[k] < z.max[k] && z.max[k] < 100.),
                "E_RANGE /start_zones/{i}"
            );
        }
        ensure!(self.pieces().count() <= 16, "E_LIMIT /extra_pieces");
        let mut ids = HashSet::new();
        let stations = self.stations.as_deref().unwrap_or_default();
        let mut supports = HashSet::new();
        ensure!(stations.len() <= 128, "E_LIMIT /stations");
        for (i, t) in stations.iter().enumerate() {
            let piece = self.check_piece(&t.piece_type)?;
            if let Some(id) = &t.transfer_to {
                ensure!(
                    t.kind == Task::Place
                        && t.socket.is_none()
                        && self.sources.iter().flatten().any(|g| g.id == *id
                            && self.piece_index(g.piece_type.as_deref())
                                == self.piece_index(t.piece_type.as_deref())),
                    "E_TRANSFER /stations/{i}"
                );
            }
            if let Some(socket) = &t.socket {
                ensure!(
                    t.kind == Task::Place
                        && (socket.restore != Some(Restore::Group) || t.group.is_some())
                        && socket.yaw.abs() <= 7.
                        && socket.tilt.abs() <= 1.571
                        && piece.tube.as_ref().is_some_and(
                            |tube| socket.peg_radius >= 0. && socket.peg_radius < tube.bore
                        )
                        && socket
                            .blocked_by
                            .as_ref()
                            .is_none_or(|id| self.piece_index(Some(id)).is_some()),
                    "E_SOCKET /stations/{i}"
                );
                if let Some(base) = &socket.supported_by {
                    // One upright tube resting on another. Shared credit means a
                    // surviving top piece can settle without a second award.
                    ensure!(
                        supports.insert(base)
                            && stations.iter().any(|b| b.id == *base
                                && b.side == t.side
                                && b.group == t.group
                                && b.piece_type == t.piece_type
                                && b.center[..2] == t.center[..2]
                                && ((t.center[2] - b.center[2]) - 2. * piece.height_radius())
                                    .abs()
                                    < 0.001
                                && b.socket.as_ref().is_some_and(|lower| lower
                                    .supported_by
                                    .is_none()
                                    && [lower, socket].iter().all(|v| v.tilt == 0.
                                        && v.peg_radius == 0.
                                        && v.restore == Some(Restore::Group)))),
                        "E_SUPPORT /stations/{i}/socket/supported_by"
                    );
                }
            }
            ensure!(
                t.bot_phases
                    .as_ref()
                    .is_none_or(|v| v.iter().all(|k| t.phases.contains(k)))
                    && t.group.as_ref().is_none_or(|g| valid_id(g))
                    && t.ladder
                        .as_ref()
                        .is_none_or(|g| valid_id(g) && t.kind == Task::Climb)
                    && t.phase_points
                        .as_ref()
                        .is_none_or(|table| t.kind == Task::Place
                            && table
                                .iter()
                                .all(|(key, value)| t.phases.contains(key)
                                    && (0..=1000).contains(value))),
                "E_STATION /stations/{i}/phase_points, bot_phases, group or ladder"
            );
            ensure!(
                t.kind == Task::Place || t.piece_type.is_none(),
                "E_PIECE /stations/{i}"
            );
            ensure!(
                (t.spots.is_none() || t.kind == Task::Park)
                    && t.spots.as_ref().is_none_or(|v| (1..=6).contains(&v.len())
                        && v.iter().all(|&[x, y]| inside([x, y, 0.], 0.)))
                    && (t.kind != Task::Park
                        || t.points == 0 && t.lift == 0. && t.group.is_none()),
                "E_PARK /stations/{i} ({}): spots (1 to 6, inside the field) only on Park; a Park station has points 0, lift 0 and no group (rules score it)",
                t.id
            );
            ensure!(
                t.from_climb.as_ref().is_none_or(|ids| t.kind == Task::Place
                    && t.socket.is_none()
                    && t.transfer_to.is_none()
                    && (1..=8).contains(&ids.len())
                    && ids.iter().all(|id| stations
                        .iter()
                        .any(|c| c.kind == Task::Climb && c.side == t.side && c.id == *id))),
                "E_STATION /stations/{i} ({}): from_climb needs a Place station with no socket or transfer_to and 1 to 8 Climb stations of its own alliance", t.id
            );
            if let Some(a) = &t.assessment {
                let end = self.phases.iter().position(|p| p.id == a.phase);
                ensure!(
                    t.kind == Task::Climb
                        && (0.0..=t.lift).contains(&a.clearance)
                        && (1..=6).contains(&a.slots)
                        && end.is_some_and(|k| t
                            .phases
                            .iter()
                            .all(|id| self.phases[..=k].iter().any(|p| p.id == *id))),
                    "E_ASSESS /stations/{i}/assessment"
                );
            }
            ensure!(
                valid_id(&t.id)
                    && label_ok(&t.label)
                    && ids.insert(&t.id)
                    && t.side < 2
                    && inside(t.center, 0.)
                    && (0.01..=3.15).contains(&t.tolerance)
                    && (0..=1000).contains(&t.points)
                    && !t.phases.is_empty()
                    && t.phases.len() <= 32
                    && t.phases.iter().all(|id| self
                        .phases
                        .iter()
                        .any(|p| p.id == *id && p.control != Control::Coast))
                    && match t.kind {
                        Task::Place | Task::Park => t.lift == 0.,
                        Task::Climb => (0.05..=3.).contains(&t.lift),
                    },
                "E_STATION /stations/{i} ({}): unique id, center inside the field, tolerance 0.01 to 3.15 rad, points 0 to 1000, 1 to 32 non-Coast phases, lift 0 for Place and 0.05 to 3 m for Climb", t.id
            );
        }
        // Seated tubes are not colliders, so two seats that can be filled together
        // must not share wall material. Samples the mid-wall of each tube inside
        // the other's wall: a hit rejects the draft, a miss is not a proof.
        let seats: Vec<_> = stations
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let socket = t.socket.as_ref()?;
                let piece = self.check_piece(&t.piece_type).ok()?;
                let tube = piece.tube.as_ref()?;
                let turn =
                    rapier3d::na::UnitQuaternion::from_euler_angles(0., socket.tilt, socket.yaw);
                Some((i, t, piece.radius, tube, turn))
            })
            .collect();
        for (i, a, radius, tube, turn) in &seats {
            for (j, b, outer, other, frame) in &seats {
                let delta =
                    rapier3d::na::Vector3::from(a.center) - rapier3d::na::Vector3::from(b.center);
                if i == j
                    || delta.norm()
                        > radius.hypot(tube.length / 2.) + outer.hypot(other.length / 2.)
                {
                    continue;
                }
                let mid = (radius + tube.bore) / 2.;
                let hit = (0..12).any(|n| {
                    let angle = std::f32::consts::TAU * n as f32 / 12.;
                    (-19..20).any(|k| {
                        let local = rapier3d::na::Vector3::new(
                            mid * angle.cos(),
                            mid * angle.sin(),
                            k as f32 * tube.length / 40.,
                        );
                        let p = frame.inverse_transform_vector(&(delta + turn * local));
                        p.z.abs() < other.length / 2.
                            && (other.bore / (std::f32::consts::PI / 12.).cos()..*outer)
                                .contains(&p.x.hypot(p.y))
                    })
                });
                ensure!(
                    !hit,
                    "E_OVERLAP /stations/{i}/socket seated piece intersects /stations/{j} ({})",
                    b.id
                );
            }
        }
        for id in self
            .blocks
            .iter()
            .map(|x| &x.id)
            .chain(self.targets.iter().map(|x| &x.id))
            .chain(self.robots.iter().map(|x| &x.id))
            .chain(self.phases.iter().map(|x| &x.id))
            .chain(self.pieces().map(|p| &p.id))
        {
            ensure!(
                valid_id(id) && ids.insert(id),
                "E_ID duplicate or invalid {id}"
            );
        }
        ensure!(
            (1..=128).contains(&self.coverage.len()),
            "E_COVERAGE /coverage"
        );
        for (i, c) in self.coverage.iter().enumerate() {
            ensure!(
                !(c.required && c.status == Status::Unsupported),
                "E_UNSUPPORTED /coverage/{i} {} · blocker · {}",
                c.source,
                c.impact
            );
            ensure!(
                !c.source.trim().is_empty() && !c.impact.trim().is_empty(),
                "E_COVERAGE /coverage/{i} {}",
                c.source
            )
        }
        ensure!(
            (1..=32).contains(&self.phases.len()) && self.duration() <= 60000,
            "E_PHASE /phases"
        );
        let mut closed = false;
        for (i, p) in self.phases.iter().enumerate() {
            ensure!(
                label_ok(&p.label),
                "E_LABEL /phases/{i}/label needs 1 to 40 printable characters without spaces around them, such as \"Shift 2\", or leave it out"
            );
            ensure!(
                p.ticks > 0
                    && !(closed && (p.control == Control::Auto || p.count_entries))
                    && !(p.count_entries && p.active != Active::Both),
                "E_ORDER /phases/{i} needs ticks above 0, no Auto control or counted entries after a phase that stopped counting entries, and active Both wherever entries count"
            );
            if let Some(rest) = &p.assess_at_rest {
                ensure!(
                    p.control == Control::Coast
                        && (1..=p.ticks).contains(&rest.ticks)
                        && (0.0..=0.5).contains(&rest.linear_mps)
                        && (0.0..=1.).contains(&rest.angular_rad_s)
                        && self
                            .stations
                            .iter()
                            .flatten()
                            .any(|s| s.assessment.as_ref().is_some_and(|a| a.phase == p.id)),
                    "E_REST /phases/{i}/assess_at_rest"
                );
            }
            closed |= !p.count_entries;
        }
        ensure!(
            self.blocks.len() <= 512
                && self.targets.len() <= 64
                && (!self.targets.is_empty() || !stations.is_empty()),
            "E_LIMIT /blocks or targets"
        );
        for (i, b) in self.blocks.iter().enumerate() {
            ensure!(
                inside(b.center, 0.)
                    && b.side.is_none_or(|v| v < 2)
                    && b.size.iter().all(|s| (0.005..=50.).contains(s))
                    && b.pitch.abs() <= 3.15
                    && b.yaw.is_none_or(|a| a.abs() <= 7.),
                "E_RANGE /blocks/{i} ({}): center inside the field with z >= 0, each size 0.005 to 50 m, pitch within 3.15 rad, yaw within 7 rad",
                b.id
            );
            ensure!(
                b.hinge.as_ref().is_none_or(|h| (0.005..=1.6).contains(&h.limit)
                    && (0.5..=2000.).contains(&h.mass)
                    && h.damping.is_none_or(|d| (0.0..=10000.).contains(&d))
                    && h.stiffness.is_none_or(|k| (0.0..=100000.).contains(&k))
                    && h.friction.is_none_or(|f| (0.0..=2.).contains(&f))
                    && h.pivot.is_none_or(|p| (0..3).all(|k| p[k].abs() <= b.size[k] / 2. + 0.001))
                    && h.to.as_ref().is_none_or(|id| *id != b.id
                        && self.blocks.iter().any(|o| o.id == *id
                            && o.hinge.as_ref().is_some_and(|g| g.to.is_none())
                            && (o.yaw.unwrap_or_default() - b.yaw.unwrap_or_default()).abs() < 1e-4))
                    && b.part_of.is_none()
                    && b.slide.is_none()),
                "E_HINGE /blocks/{i} ({}): limit 0.005 to 1.6 rad, mass 0.5 to 2000 kg, damping 0 to 10000, stiffness 0 to 100000, friction 0 to 2, pivot inside the block, `to` names another hinged block with the same yaw that is pinned to the field, and a hinged block is not part_of another",
                b.id
            );
            ensure!(
                b.slide.as_ref().is_none_or(|v| {
                    let far = Vector3::from(v.travel).norm();
                    (1..=6000).contains(&v.ticks)
                        && (0.005..=10.).contains(&far)
                        && far / v.ticks as f32 / crate::DT <= 3.
                        && inside(std::array::from_fn(|k| b.center[k] + v.travel[k]), 0.)
                        && b.part_of.is_none()
                }),
                "E_SLIDE /blocks/{i} ({}): travel 0.005 to 10 m that ends inside the field, ticks 1 to 6000 and no faster than 3 m/s, and a sliding block is not part_of another or hinged",
                b.id
            );
            if let Some(owner) = &b.part_of {
                ensure!(
                    self.blocks.iter().any(|o| o.id == *owner
                        && (o.hinge.is_some() || o.slide.is_some())
                        && (o.yaw.unwrap_or_default() - b.yaw.unwrap_or_default()).abs() < 1e-4),
                    "E_HINGE /blocks/{i} ({}): part_of names a hinged or sliding block with the same yaw",
                    b.id
                );
            }
        }
        {
            let mut seen = HashSet::new();
            for (i, b) in self.blocks.iter().enumerate() {
                ensure!(
                    (b.hinge.is_none() && b.part_of.is_none() && b.slide.is_none())
                        || seen.insert(b.id.as_str()),
                    "E_HINGE /blocks/{i} ({}): moving blocks need a unique id",
                    b.id
                );
            }
            for b in self
                .blocks
                .iter()
                .filter(|b| b.hinge.is_some() || b.slide.is_some())
            {
                ensure!(
                    self.blocks.iter().filter(|o| o.id == b.id).count() == 1,
                    "E_HINGE moving block id {} is not unique",
                    b.id
                );
            }
        }
        for p in self.pieces() {
            let r = p.radius;
            ensure!(
                (0.02..=0.5).contains(&r)
                    && (0.01..=20.).contains(&p.mass)
                    && (0.0..=1.).contains(&p.bounce)
                    && (0.0..=2.).contains(&p.friction)
                    && p.angular_damping.is_none_or(|v| (0.0..=10.).contains(&v))
                    && p.linear_damping.is_none_or(|v| (0.0..=5.).contains(&v))
                    && p.tube
                        .as_ref()
                        .is_none_or(|t| (0.04..=1.).contains(&t.length)
                            && (0.005..=r - 0.002).contains(&t.bore))
                    && (p.tube.is_none() || p.shape.is_none()),
                "E_RANGE /piece {}",
                p.id
            );
            if let Some(shape) = &p.shape {
                let fine = |v: &V| v.iter().all(|c| c.is_finite() && c.abs() <= 1.);
                ensure!(
                    match shape {
                        PieceShape::Box { size } => size.iter().all(|v| (0.01..=1.).contains(v)),
                        PieceShape::Ellipsoid { size } =>
                            size.iter().all(|v| (0.02..=1.).contains(v)),
                        PieceShape::Frustum { height, top_radius } =>
                            (0.02..=1.).contains(height) && (0.0..=r).contains(top_radius),
                        PieceShape::Hull { parts } =>
                            (1..=8).contains(&parts.len())
                                && parts.iter().all(|q| (4..=64).contains(&q.len())
                                    && q.iter().all(fine)
                                    && encloses(q)),
                    } && (0.005..=1.).contains(&p.height_radius())
                        && r <= p.extent() + 0.001,
                    "E_SHAPE /piece {}: box sides 0.01 to 1 m; ellipsoid axes 0.02 to 1 m; frustum height 0.02 to 1 m and top_radius 0 to radius; hull 1 to 8 parts of 4 to 64 points within 1 m, each a solid at least 5 mm thick; radius no larger than the shape; and not also a tube",
                    p.id
                );
            }
            if let Some(soft) = &p.soft {
                ensure!(
                    (0.5..=20_000.).contains(&soft.squash)
                        && (0.0..=1.).contains(&soft.damping)
                        && soft.max_squash.is_none_or(|v| (0.01..=0.9).contains(&v)),
                    "E_SOFT /piece {}: squash 0.5 to 20000 N, damping 0 to 1, max_squash 0.01 to 0.9",
                    p.id
                );
                if self.soft_pieces == Some(true) {
                    crate::soft::whole(p.shape.as_ref(), p.tube.as_ref(), p.radius)
                        .map_err(|e| anyhow::anyhow!("{e} (/piece {})", p.id))?;
                }
            }
            ensure!(
                p.color.as_ref().is_none_or(|c| c.len() == 7
                    && c.starts_with('#')
                    && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
                    && p.spawns.len() <= 1024,
                "E_RANGE /piece {}",
                p.id
            );
        }
        let sources = self.sources.as_deref().unwrap_or_default();
        ensure!(sources.len() <= 16, "E_LIMIT /sources");
        let mut total: usize = self.pieces().map(|p| p.spawns.len()).sum();
        for (i, source) in sources.iter().enumerate() {
            let r = self.check_piece(&source.piece_type)?.extent();
            ensure!(
                valid_id(&source.id)
                    && label_ok(&source.label)
                    && ids.insert(&source.id)
                    && source.side < 2
                    && source.stock <= 1024
                    && (source.stock > 0
                        || stations
                            .iter()
                            .any(|t| t.transfer_to.as_ref() == Some(&source.id)))
                    && inside(source.outlet, r)
                    && source.velocity.iter().all(|x| x.abs() <= 10.)
                    && (1..=60000).contains(&source.interval)
                    // A transfer destination that only collects pieces needs no feeding phase.
                    && (usize::from(source.stock > 0)..=32).contains(&source.phases.len())
                    && source.phases.iter().all(|id| self
                        .phases
                        .iter()
                        .any(|p| p.id == *id && p.control != Control::Coast)),
                "E_SOURCE /sources/{i} ({}): unique id, stock up to 1024 (0 only for a transfer_to destination), outlet inside the field by the piece's bounding radius, velocity within 10 m/s, interval 1 to 60000, 1 to 32 non-Coast phases (none needed with stock 0)", source.id
            );
            total += source.stock;
            if let Some(t) = &source.throw {
                ensure!(
                    inside(t.outlet, r)
                        && t.velocity.iter().all(|x| x.abs() <= 15.)
                        && (1..=60000).contains(&t.interval)
                        && (0.0..=1.).contains(&t.spread),
                    "E_SOURCE /sources/{i}/throw"
                );
            }
            for [x, y, z] in
                std::iter::once(source.outlet).chain(source.throw.iter().map(|t| t.outlet))
            {
                for (block, (other, object)) in self.blocks.iter().map(obstacle).enumerate() {
                    ensure!(
                        !intersection_test(
                            &Isometry3::translation(x, y, z),
                            &Ball::new(r),
                            &other,
                            &object
                        )
                        .map_err(|_| anyhow::anyhow!("intersection"))?,
                        "E_OVERLAP /sources/{i}/outlet at [{x},{y},{z}] with /blocks/{block} ({})",
                        self.blocks[block].id
                    );
                }
            }
        }
        ensure!(total <= 1024, "E_LIMIT spawns and reserves");
        for (i, t) in self.targets.iter().enumerate() {
            if let Some(policy) = &t.shuttle {
                ensure!(
                    (0.0..l).contains(&policy.margin)
                        && (0.01..=0.99).contains(&policy.landing_fraction),
                    "E_SHUTTLE /targets/{i}/shuttle"
                );
            }
            ensure!(label_ok(&t.label), "E_LABEL /targets/{i}");
            // The sensor tests the piece's center, so a tube or ring scores like a sphere.
            let target_piece = self.check_piece(&t.piece_type)?;
            let r = target_piece.radius;
            if let Some(exits) = &t.outlets {
                ensure!(
                    t.return_to.is_none()
                        && t.return_velocity.is_none()
                        && (1..=60000).contains(&t.delay)
                        && (1..=32).contains(&exits.len()),
                    "E_OUTLET /targets/{i}"
                );
                for (j, e) in exits.iter().enumerate() {
                    let [x, y, z] = e.position;
                    ensure!(
                        inside(e.position, r) && e.velocity.iter().all(|v| v.abs() <= 10.),
                        "E_OUTLET /targets/{i}/outlets/{j}"
                    );
                    for (block, (other, object)) in self.blocks.iter().map(obstacle).enumerate() {
                        ensure!(
                            !intersection_test(
                                &Isometry3::translation(x, y, z),
                                &Ball::new(r),
                                &other,
                                &object
                            )
                            .unwrap_or(true),
                            "E_OVERLAP /targets/{i}/outlets/{j} with /blocks/{block} ({})",
                            self.blocks[block].id
                        );
                    }
                }
            }
            ensure!(
                t.side < 2
                    && t.rectangle.is_none_or(|[a, b]| t.sides.is_none()
                        && a >= 2. * r
                        && b >= 2. * r
                        && t.center[0] >= a / 2.
                        && t.center[0] <= l - a / 2.
                        && t.center[1] >= b / 2.
                        && t.center[1] <= w - b / 2.)
                    && t.sides.is_none_or(|n| (3..=32).contains(&n))
                    && inside(t.center, t.radius)
                    && t.sensor_ticks.unwrap_or_default() <= 6000
                    && t.grace_ticks.unwrap_or_default() <= 6000
                    && t.approach.as_ref().is_none_or(|a| !a.is_empty()
                        && a.len() <= 6
                        && a.iter().all(|h| h.abs() < 7.))
                    && t.radius >= r
                    && (0..=1000).contains(&t.points)
                    && t.return_velocity
                        .is_none_or(|v| t.return_to.is_some() && v.iter().all(|x| x.abs() <= 10.))
                    && t.return_to
                        .is_none_or(|v| inside(v, r) && t.delay > 0 && t.delay <= 60000),
                "E_RANGE /targets/{i} ({}): the center must be inside the field by `radius` (also with a rectangle), radius at least the piece radius, a rectangle at least the piece diameter each way and inside the field", t.id
            )
        }
        ensure!((1..=6).contains(&self.robots.len()), "E_LIMIT /robots");
        for (i, a) in self.robots.iter().enumerate() {
            ensure!(
                a.equipment
                    .as_ref()
                    .and_then(|e| e.intake_height)
                    .is_none_or(|h| (0.05..=3.).contains(&h)),
                "E_INTAKE /robots/{i}"
            );
            if let Some(arm) = &a.arm {
                ensure!(
                    (0.1..=3.).contains(&arm.reach)
                        && (0.1..=4.).contains(&arm.height)
                        && (0.0..=3.).contains(&arm.lift)
                        && arm.stroke.is_none_or(|s| (0.05..=3.).contains(&s))
                        && arm.place_ticks.is_none_or(|n| (1..=1000).contains(&n))
                        && (1..=6000).contains(&arm.ticks),
                    "E_ARM /robots/{i}"
                )
            }
            if let Some(bot) = &a.bot {
                ensure!(
                    (0.1..=1.).contains(&bot.speed_scale)
                        && (1..=50).contains(&bot.reaction_ticks)
                        && (0.0..=0.25).contains(&bot.steering_noise),
                    "E_BOT /robots/{i}/bot"
                );
            }
            ensure!(
                a.drivetrain.as_ref().is_none_or(Drivetrain::valid),
                "E_DRIVETRAIN /robots/{i}/drivetrain"
            );
            if let Some(Err(why)) = a.power.as_ref().map(|p| p.check(a)) {
                anyhow::bail!("E_POWER /robots/{i}/power {why}");
            }
            ensure!(
                a.reliability.as_ref().is_none_or(Reliability::valid),
                "E_RELIABILITY /robots/{i}/reliability"
            );
            ensure!(
                self.bot_driver.as_ref().is_none_or(DriverProfile::valid),
                "E_DRIVER /bot_driver in-range values"
            );
            ensure!(
                self.engine_rules.is_none_or(|n| (1..=2).contains(&n)),
                "E_RULES /engine_rules is 1 or 2"
            );
            ensure!(
                a.driver
                    .as_ref()
                    .is_none_or(|d| a.bot.is_some() && d.valid()),
                "E_DRIVER /robots/{i}/driver needs a bot policy and in-range values"
            );
            ensure!(
                a.calibration.as_ref().is_none_or(CalibrationRef::valid),
                "E_CALIBRATION /robots/{i}/calibration"
            );
            let q = &a.profile;
            if let Some(e) = &a.equipment {
                let width = match e.intake_edge {
                    Edge::Left | Edge::Right => q.size[0],
                    _ => q.size[1],
                };
                ensure!(
                    e.transfer_ticks <= 6000
                        && e.spinup_ticks.is_none_or(|n| n <= 600)
                        && (0.0..=0.25).contains(&e.elevation_spread)
                        && e.intake_width.is_none_or(|w| w > 0. && w <= width)
                        && (e.shooter || a.auto_aim != Some(true))
                        && (e.place || a.auto_align != Some(true))
                        && (a.arm.is_some() || !(e.climb || e.place)),
                    "E_EQUIPMENT /robots/{i}"
                );
            }
            if let Some(types) = &a.allowed_pieces {
                let mut unique = HashSet::new();
                ensure!(
                    !types.is_empty()
                        && types
                            .iter()
                            .all(|k| self.piece_index(Some(k)).is_some() && unique.insert(k)),
                    "E_PIECE /robots/{i}/allowed_pieces"
                );
            }
            let preload = self
                .piece_index(a.preload_type.as_deref())
                .ok_or_else(|| anyhow::anyhow!("E_PIECE /robots/{i}/preload_type"))?;
            ensure!(
                a.preload == 0 || a.accepts(self, preload),
                "E_PIECE /robots/{i}/preload"
            );
            let r = self
                .pieces()
                .enumerate()
                .filter(|(k, _)| a.accepts(self, *k))
                .map(|(_, p)| p.extent())
                .fold(0., f32::max);
            let [x, y, h] = a.start;
            let radius = q.size[0].hypot(q.size[1]) / 2.;
            // The one cause, named, after the general sentence older tools match on.
            let why = if !inside([x, y, 2.], radius) {
                format!("the start {x}, {y} is closer than {radius:.3} m (the chassis half-diagonal) to the perimeter")
            } else if a.preload > q.capacity {
                format!("preload {} is more than capacity {}", a.preload, q.capacity)
            } else if a.can(Action::Fire) && q.outlet[2] < q.size[2] / 2. + r {
                format!(
                    "outlet z {} is under {:.3}: half the chassis height {} plus {r:.3}, the farthest reach from its centre of the largest piece this robot accepts (a box's corner, not half its width). Raise the outlet, or take that piece out of allowed_pieces or the shooter off",
                    q.outlet[2],
                    q.size[2] / 2. + r,
                    q.size[2] / 2.
                )
            } else {
                "a profile value is out of its range".to_string()
            };
            ensure!(
                a.side < 2
                    && inside([x, y, 2.], radius)
                    && h.abs() < 7.
                    && q.size.iter().all(|s| (0.1..=2.).contains(s))
                    && (1.0..=200.).contains(&q.mass)
                    && (0.1..=12.).contains(&q.speed)
                    && (0.1..=30.).contains(&q.accel)
                    && (0.1..=20.).contains(&q.yaw_rate)
                    && (0.1..=3.).contains(&q.grip)
                    && (1..=200).contains(&q.capacity)
                    && q.lanes.is_none_or(|n| (1..=8).contains(&n))
                    && q.pickup_batch.is_none_or(|n| (1..=8).contains(&n))
                    && a.preload <= q.capacity
                    && (0.0..=1.).contains(&q.intake)
                    && (1..=6000).contains(&q.pickup_ticks)
                    && (1..=6000).contains(&q.fire_ticks)
                    && (0.1..=30.).contains(&q.launch)
                    && (0.0..=1.571).contains(&q.elevation)
                    && q.com.is_none_or(|v| v
                        .iter()
                        .enumerate()
                        .all(|(i, x)| x.abs() < q.size[i] / 2.))
                    && q.outlet.iter().all(|v| v.abs() <= 2.)
                    && (!a.can(Action::Fire) || q.outlet[2] >= q.size[2] / 2. + r),
                "E_PROFILE /robots/{i} ({}): check the profile ranges; the start must be inside the perimeter by the chassis half-diagonal; a shooter's outlet z must be at least half the chassis height plus the largest piece radius above the chassis center. Here: {why}.",
                a.id
            );
            if let Some(cad) = &a.cad {
                let bumper = a.build.clone().unwrap_or_default().bumper;
                check_cad(cad, q, self.robot_limits.as_ref(), bumper)
                    .map_err(|e| anyhow::anyhow!("E_CAD /robots/{i}/cad {e}"))?;
            }
            let (pos, shape) = footprint(a);
            for (other, object) in self.robots[..i]
                .iter()
                .map(footprint)
                .chain(self.blocks.iter().map(obstacle))
            {
                ensure!(
                    !intersection_test(&pos, &shape, &other, &object)
                        .map_err(|_| anyhow::anyhow!("intersection"))?,
                    "E_OVERLAP /robots/{i}"
                );
            }
            let mut legal = starts.iter().filter(|z| z.side == a.side).peekable();
            if let Some(source) = legal.peek().map(|z| &z.source) {
                let mut inside = false;
                for z in legal {
                    let (lo, hi) = (Vector3::from(z.min), Vector3::from(z.max));
                    inside |= intersection_test(
                        &pos,
                        &shape,
                        &Isometry3::from((lo + hi) * 0.5),
                        &Cuboid::new((hi - lo) * 0.5),
                    )
                    .map_err(|_| anyhow::anyhow!("intersection"))?;
                }
                ensure!(
                    inside,
                    "E_START /robots/{i} {} must start with its bumpers over its alliance's starting line ({source})",
                    a.id
                );
            }
            ensure!(
                a.route.len() <= 256,
                "E_ROUTE /robots/{i}/route has more than 256 waypoints"
            );
            for (j, v) in a.route.iter().enumerate() {
                let cause = if !inside([v.x, v.y, 2.], radius) {
                    "is closer to the perimeter than the chassis radius"
                } else if v.heading.abs() >= 7. {
                    "heading is outside ±7 rad"
                } else if !(v.speed > 0. && v.speed <= q.speed) {
                    "speed must be above 0 and at most the profile speed"
                } else if v.wait > 6000 {
                    "wait exceeds 6000 ticks"
                } else if !a.can(v.action) {
                    "action needs equipment this robot lacks"
                } else {
                    continue;
                };
                anyhow::bail!("E_ROUTE /robots/{i}/route/{j} {cause}");
            }
        }
        // Centre, plan radius, reach below and above the centre, and whether it is a sphere.
        let mut seen: Vec<(V, f32, f32, f32, bool)> = Vec::new();
        for (kind, p) in self.pieces().enumerate() {
            let path = if kind == 0 {
                "/piece".to_string()
            } else {
                format!("/extra_pieces/{}", kind - 1)
            };
            let r = p.plan_radius();
            let (below, above) = (p.height_radius(), p.height_top());
            let sphere = p.tube.is_none() && p.shape.is_none();
            for (i, &[x, y, z]) in p.spawns.iter().enumerate() {
                ensure!(
                    inside([x, y, z.max(r)], r)
                        && z >= p.height_radius()
                        && z <= 10.
                        && seen.iter().all(|&([a, b, c], other, under, over, round)| {
                            let d2 = (x - a).powi(2) + (y - b).powi(2);
                            if sphere && round {
                                d2 + (z - c).powi(2) >= (other + r - 0.0001).powi(2)
                            } else {
                                // Apart in plan, or one wholly above the other.
                                let gap = if z >= c {
                                    (z - below) - (c + over)
                                } else {
                                    (c - under) - (z + above)
                                };
                                gap >= -0.0001 || d2 >= (other + r - 0.0001).powi(2)
                            }
                        }),
                    "E_SPAWN {path}/spawns/{i} {}",
                    p.id
                );
                seen.push(([x, y, z], r, below, above, sphere));
                for (block, (other, object)) in self.blocks.iter().map(obstacle).enumerate() {
                    ensure!(
                        !intersection_test(
                            &Isometry3::translation(x, y, z),
                            &Ball::new(p.extent()),
                            &other,
                            &object
                        )
                        .map_err(|_| anyhow::anyhow!("intersection"))?,
                        "E_OVERLAP {path}/spawns/{i} with /blocks/{block} ({}) using clearance {} m",self.blocks[block].id,p.extent()
                    );
                }
                for a in &self.robots {
                    let (s, c) = a.start[2].sin_cos();
                    let dx = x - a.start[0];
                    let dy = y - a.start[1];
                    ensure!(
                        z >= a.profile.size[2] + p.height_radius()
                            || (dx * c + dy * s).abs() + 0.00001 >= a.profile.size[0] / 2. + r
                            || (dy * c - dx * s).abs() + 0.00001 >= a.profile.size[1] / 2. + r,
                        "E_OVERLAP {path}/spawns/{i} robot {}",
                        a.id
                    )
                }
            }
        }
        crate::limits::validate(self)?;
        crate::registration::validate(self)?;
        crate::rules::validate(self)
    }
    pub fn duration(&self) -> u32 {
        self.phases
            .iter()
            .fold(0u32, |a, p| a.saturating_add(p.ticks))
    }
    pub fn check_tags(&self, tags: &Layout) -> Result<()> {
        tags.check_field(self.field)
    }
}
impl Layout {
    pub fn check_field(&self, [l, w]: [f32; 2]) -> Result<()> {
        let tags = self;
        let mut ids = HashSet::new();
        ensure!(
            (tags.field.length - l).abs() < 0.002
                && (tags.field.width - w).abs() < 0.002
                && (1..=512).contains(&tags.tags.len()),
            "E_LAYOUT /field"
        );
        for (i, t) in tags.tags.iter().enumerate() {
            let p = &t.pose.translation;
            let q = &t.pose.rotation.quaternion;
            ensure!(
                t.ID > 0
                    && ids.insert(t.ID)
                    && (-0.5..=l + 0.5).contains(&p.x)
                    && (-0.5..=w + 0.5).contains(&p.y)
                    && (0.0..=10.).contains(&p.z)
                    && (q.W * q.W + q.X * q.X + q.Y * q.Y + q.Z * q.Z - 1.).abs() < 0.001,
                "E_TAG /tags/{i} id, bounds or quaternion"
            )
        }
        Ok(())
    }
}

impl Research {
    /// Sizes and links only: the text is the agent's and is shown as plain text.
    fn check(&self, benches: &[crate::bench::Bench]) -> Result<()> {
        let text = |what: &str, t: &str, max: usize| {
            ensure!(
                !t.trim().is_empty() && t.len() <= max,
                "E_RESEARCH {what}: 1 to {max} characters"
            );
            Ok(())
        };
        text("/research/summary", &self.summary, 1500)?;
        ensure!(
            self.rewards.len() <= 16 && self.strategies.len() <= 8 && self.ideas.len() <= 40,
            "E_LIMIT research: at most 16 rewards, 8 strategies, 40 ideas"
        );
        for r in &self.rewards {
            text("/research/rewards action", &r.action, 80)?;
            ensure!(
                (0. ..=1000.).contains(&r.points),
                "E_RESEARCH reward {}: points 0 to 1000",
                r.action
            );
            text(
                "/research/rewards note",
                r.note.as_deref().unwrap_or("-"),
                400,
            )?;
        }
        for t in &self.strategies {
            text("/research/strategies name", &t.name, 80)?;
            text("/research/strategies note", &t.note, 600)?;
        }
        for i in &self.ideas {
            text("/research/ideas action", &i.action, 80)?;
            text("/research/ideas title", &i.title, 120)?;
            text("/research/ideas what", &i.what, 600)?;
            text("/research/ideas why", &i.why, 600)?;
            text(
                "/research/ideas numbers",
                i.numbers.as_deref().unwrap_or("-"),
                300,
            )?;
            text(
                "/research/ideas earlier",
                i.earlier.as_deref().unwrap_or("-"),
                80,
            )?;
            ensure!(
                i.sources.len() <= 6,
                "E_LIMIT research idea {}: at most 6 sources",
                i.title
            );
            for u in &i.sources {
                ensure!(
                    (u.url.starts_with("https://") || u.url.starts_with("http://"))
                        && u.url.len() <= 500,
                    "E_RESEARCH idea {}: a source needs an http(s) link of at most 500 characters",
                    i.title
                );
                text("/research/ideas sources title", &u.title, 200)?;
                text("/research/ideas sources took", &u.took, 300)?;
            }
            if let Some(n) = &i.bench {
                ensure!(
                    i.kept && benches.iter().any(|b| &b.name == n),
                    "E_RESEARCH idea {}: bench {n:?} must name a bench_examples entry, and only a kept idea has one",
                    i.title
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod research_tests {
    use super::*;
    fn season(research: serde_json::Value) -> Season {
        let mut v: serde_json::Value =
            serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        v["research"] = research;
        serde_json::from_value(v).unwrap()
    }
    fn idea(extra: serde_json::Value) -> serde_json::Value {
        let mut i =
            serde_json::json!({"action":"Intake","title":"T","what":"w","kept":true,"why":"y"});
        i.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::json!({"summary":"s","ideas":[i]})
    }
    #[test]
    fn research_accepts_notes_and_rejects_bad_links_and_unknown_benches() {
        assert!(season(idea(serde_json::json!({}))).validate().is_ok());
        let file =
            serde_json::json!({"sources":[{"url":"file:///etc/passwd","title":"t","took":"x"}]});
        assert!(season(idea(file))
            .validate()
            .unwrap_err()
            .to_string()
            .contains("E_RESEARCH"));
        let bench = serde_json::json!({"bench":"nothing by this name"});
        assert!(season(idea(bench))
            .validate()
            .unwrap_err()
            .to_string()
            .contains("E_RESEARCH"));
        let empty = serde_json::json!({"summary":" ","ideas":[]});
        assert!(season(empty).validate().is_err());
    }

    #[test]
    fn research_bench_must_name_a_kept_ideas_example() {
        let example = crate::bench::materials::examples().remove(0);
        let with_example = |research: serde_json::Value| {
            let mut s = season(research);
            s.bench_examples = Some(vec![example.clone()]);
            s.validate()
        };
        let named = serde_json::json!({"bench": example.name});
        assert!(with_example(idea(named.clone())).is_ok());
        let mut dropped = named;
        dropped["kept"] = false.into();
        let e = with_example(idea(dropped)).unwrap_err().to_string();
        assert!(
            e.contains("E_RESEARCH") && e.contains("only a kept idea"),
            "{e}"
        );
    }

    #[test]
    fn research_refuses_more_than_its_limits() {
        let many = |n: usize| {
            let mut r = idea(serde_json::json!({}));
            r["ideas"] = (0..n)
                .map(|_| idea(serde_json::json!({}))["ideas"][0].clone())
                .collect();
            r
        };
        assert!(season(many(40)).validate().is_ok());
        let e = season(many(41)).validate().unwrap_err().to_string();
        assert!(e.contains("E_LIMIT research"), "{e}");
        let long = serde_json::json!({"summary":"x".repeat(1501),"ideas":[]});
        assert!(season(long)
            .validate()
            .unwrap_err()
            .to_string()
            .contains("E_RESEARCH"));
    }
}
