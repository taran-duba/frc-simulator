//! The mechanism test bench: one mechanism in detail, with game pieces and wheels that really
//! deform. The contract is docs/PROTOTYPING_SPEC.md section 5.
//!
//! A `Bench` is a side view (X forward, Z up) with a width across it. The solver runs in 3D on
//! that extruded geometry, so the 2D sketch and the 3D view are the same simulation.
use crate::model::{PieceShape, Tube, V};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod cut;
pub mod from_cad;
pub mod materials;
pub mod report;
pub mod solve;
pub mod sweep;

pub type P = [f32; 2];
record!(SoftPiece {
    /// Force to squash the piece between two flat plates by 10 % of its diameter, N.
    squash: f32,
    /// Fraction of critical damping, 0 to 1.
    damping: f32,
    /// Squash beyond which the piece is taken to be damaged, as a fraction of its diameter.
    #[serde(default, skip_serializing_if="Option::is_none")] max_squash:Option<f32>
});
record!(BenchPiece {
    name: String,
    radius: f32,
    mass: f32,
    friction: f32,
    #[serde(default, skip_serializing_if="Option::is_none")] tube:Option<Tube>,
    #[serde(default, skip_serializing_if="Option::is_none")] shape:Option<PieceShape>,
    soft: SoftPiece
});
record!(Tread {
    /// Name of a material in `materials::treads`, or any label.
    material: String,
    /// Depth of the compliant layer, m. It cannot be squashed by more than this.
    depth: f32,
    /// Radial stiffness of the layer: N per metre of width, per metre of squash, per metre of
    /// arc (an elastic foundation modulus, Pa/m).
    stiffness: f32,
    friction: f32
});
record!(Motor {
    /// Catalog id (`cad::parts`), and how many share the shaft.
    motor: String,
    count: u32,
    /// Motor turns per roller turn.
    ratio: f32,
    /// Applied voltage, -12 to 12. Positive turns the roller counter-clockwise in the side view
    /// (X right, Z up).
    volts: f32,
    /// Stator current limit per motor, A.
    #[serde(default, skip_serializing_if="Option::is_none")] current_limit:Option<f32>,
    /// Drivetrain efficiency, 0.3 to 1.
    #[serde(default, skip_serializing_if="Option::is_none")] efficiency:Option<f32>,
    /// True when the motor and its gearing ride on the pivot that carries this roller or belt.
    /// The arm then feels the drive torque the other way round, so a loaded roller lifts or
    /// presses its own arm. Absent: the motor is taken to sit on the frame and the arm feels
    /// only the contact forces.
    #[serde(default, skip_serializing_if="Option::is_none")] on_arm:Option<bool>
});
record!(Roller {
    id: String,
    center: P,
    radius: f32,
    /// Part of the width it covers, from the middle, m. Absent: all of it.
    #[serde(default, skip_serializing_if="Option::is_none")] span:Option<P>,
    tread: Tread,
    /// About its own axis, kg m², without the motor rotor.
    inertia: f32,
    /// Absent with `follows` absent: a free idler.
    #[serde(default, skip_serializing_if="Option::is_none")] drive:Option<Motor>,
    /// Geared or belted to another roller: its id and this roller's turns per turn of that one
    /// (negative reverses).
    #[serde(default, skip_serializing_if="Option::is_none")] follows:Option<(String,f32)>,
    /// Rides on this pivot.
    #[serde(default, skip_serializing_if="Option::is_none")] on:Option<String>
});
record!(Wall {
    id: String,
    /// A polyline in the side view.
    points: Vec<P>,
    thickness: f32,
    friction: f32,
    #[serde(default)] closed:bool,
    #[serde(default, skip_serializing_if="Option::is_none")] on:Option<String>
});
record!(Belt {
    id: String,
    /// Pulley centres and radius: the belt runs around both.
    from: P,
    to: P,
    radius: f32,
    tread: Tread,
    #[serde(default, skip_serializing_if="Option::is_none")] drive:Option<Motor>,
    #[serde(default, skip_serializing_if="Option::is_none")] follows:Option<(String,f32)>,
    /// Belt and pulleys as inertia about a pulley axis, kg m².
    inertia: f32,
    #[serde(default, skip_serializing_if="Option::is_none")] on:Option<String>
});
record!(Pivot {
    id: String,
    at: P,
    /// Starting angle is 0. Travel either way, rad.
    limits: P,
    /// About the pivot, everything riding on it, kg m².
    inertia: f32,
    /// Weight times lever arm at angle 0, N m, positive turning counter-clockwise.
    #[serde(default)]
    gravity: f32,
    /// Spring toward angle 0, N m/rad, and its torque at angle 0, N m.
    #[serde(default)]
    spring: f32,
    #[serde(default)]
    preload: f32,
    #[serde(default)]
    damping: f32
});
record!(Floor {
    friction: f32,
    /// How fast the robot drives forward, m/s: the floor and the pieces on it come at it.
    speed: f32
});
record!(Feed {
    /// Where pieces start and how they move.
    at: P,
    velocity: P,
    count: u32,
    /// s between pieces.
    interval: f32,
    /// Largest random offset each way across the width, along the start position and in angle.
    #[serde(default)]
    across: f32,
    #[serde(default)]
    along: f32,
    #[serde(default)]
    tilt: f32
});
record!(Goal {
    /// A piece counts when its middle crosses this line in the side view.
    from: P,
    to: P
});
record!(Bench {
    version: u32,
    name: String,
    /// Inside width of the mechanism, m. Pieces are kept between two side plates.
    width: f32,
    #[serde(default)] side_friction:f32,
    piece: BenchPiece,
    #[serde(default)] rollers:Vec<Roller>,
    #[serde(default)] belts:Vec<Belt>,
    #[serde(default)] walls:Vec<Wall>,
    #[serde(default)] pivots:Vec<Pivot>,
    #[serde(default, skip_serializing_if="Option::is_none")] floor:Option<Floor>,
    feed: Feed,
    goal: Goal,
    /// Longest a trial may run, s.
    seconds: f32
});
/// How one piece's run ended.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Outcome {
    /// Crossed the goal line.
    Fed,
    /// Held by the mechanism with a driven roller at or near zero speed.
    Stalled,
    /// Held by the mechanism while the rollers keep turning (slipping or wedged).
    Jammed,
    /// Left without crossing the goal.
    Lost,
    /// Never touched a roller or belt.
    Missed,
}
record!(PieceResult {
    outcome: Outcome,
    /// First roller or belt contact to the goal line, s.
    #[serde(default, skip_serializing_if="Option::is_none")] seconds:Option<f32>,
    /// Velocity crossing the goal line, m/s in the side view.
    #[serde(default, skip_serializing_if="Option::is_none")] exit:Option<P>,
    /// Largest squash as a fraction of its diameter.
    squash: f32
});
record!(RollerLoad {
    id: String,
    /// Highest stator current per motor, A, and lowest speed as a fraction of free speed, while
    /// a piece was in contact.
    amps: f32,
    slowest: f32,
    /// Deepest tread squash, m.
    tread: f32
});
record!(Trial {
    seed: u32,
    pieces: Vec<PieceResult>,
    loads: Vec<RollerLoad>
});
/// One drawn frame. Node positions are world space, m; `triangles` in `Shape` index into them.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Frame {
    pub time: f32,
    /// Per live piece: surface node positions, flattened x, y, z.
    pub pieces: Vec<Vec<f32>>,
    /// Per piece: current squash fraction.
    pub squash: Vec<f32>,
    /// Per roller, then per belt: angle (rad) or belt travel (m), speed (rad/s), amps per motor.
    pub rollers: Vec<[f32; 3]>,
    pub belts: Vec<[f32; 3]>,
    /// Per roller: outward tread radius around the rim at even angles, m, across-width mean.
    pub treads: Vec<Vec<f32>>,
    /// Per pivot: angle, rad.
    pub pivots: Vec<f32>,
}
/// What `Frame.pieces` nodes mean.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Shape {
    pub nodes: usize,
    pub triangles: Vec<[u32; 3]>,
}
/// The roller `id` as separate wheels on one shaft: one roller for each span across the width,
/// lowest first. The first keeps the id, the motor and what it follows; the others follow it one
/// to one. The inertia is shared by width. A piece between two wheels touches neither.
pub fn wheels(b: &Bench, id: &str, spans: &[P]) -> anyhow::Result<Bench> {
    use anyhow::{ensure, Context};
    let at = (b.rollers.iter().position(|r| r.id == id))
        .with_context(|| format!("E_BENCH there is no roller called {id}"))?;
    ensure!(
        (2..=16).contains(&spans.len()),
        "E_BENCH a shaft takes 2 to 16 separate wheels"
    );
    let half = b.width / 2. + 1e-4;
    ensure!(
        spans.iter().all(|s| s[0].is_finite()
            && s[1].is_finite()
            && s[0] < s[1]
            && s[0] >= -half
            && s[1] <= half)
            && spans.windows(2).all(|w| w[0][1] <= w[1][0]),
        "E_BENCH the wheels must lie inside the width, side by side without overlap, lowest first"
    );
    let mut out = b.clone();
    let whole = out.rollers.remove(at);
    let total: f32 = spans.iter().map(|s| s[1] - s[0]).sum();
    let taken: std::collections::BTreeSet<String> = (b.rollers.iter().map(|r| r.id.clone()))
        .chain(b.belts.iter().map(|r| r.id.clone()))
        .chain(b.walls.iter().map(|r| r.id.clone()))
        .chain(b.pivots.iter().map(|r| r.id.clone()))
        .collect();
    let mut made = vec![];
    for (k, span) in spans.iter().enumerate() {
        let mut r = whole.clone();
        r.span = Some(*span);
        r.inertia = (whole.inertia * (span[1] - span[0]) / total).max(1e-7);
        if k > 0 {
            let mut n = k + 1;
            r.id = loop {
                let name = format!("{id} wheel {n}");
                if !taken.contains(&name) && !made.contains(&name) {
                    break name;
                }
                n += 1;
            };
            made.push(r.id.clone());
            r.drive = None;
            r.follows = Some((id.to_string(), 1.));
        }
        out.rollers.insert(at + k, r);
    }
    Ok(out)
}
/// Side-view point to world point.
pub fn world([x, z]: P, y: f32) -> V {
    [x, y, z]
}
