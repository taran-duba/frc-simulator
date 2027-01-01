//! Robot CAD: what an imported assembly holds, what the user decides about it, and what the
//! engine gets from it. The contract is docs/PROTOTYPING_SPEC.md.
//!
//! Three importers (STEP, Onshape, SolidWorks exporter) write one format. A source describes its
//! components and mates in a `Definition`; the geometry always comes from STEP through the
//! packaged converter; `import` joins the two into an `Assembly`. The user's choices live in a
//! `Setup`, and `derive` turns both into a robot the engine can run. Nothing here simulates.
//!
//! Frames. Everything in `Definition` and `Assembly` is in the assembly frame of the source, in
//! SI units. Only `derive` moves to the robot frame: origin at the centre of `profile.size`,
//! X forward, Y left, Z up.
use crate::model::V;
use rapier3d::na::{Isometry3, Translation3, UnitQuaternion, Vector3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod derive;
pub mod import;
pub mod links;
pub mod moving;
pub mod onshape;
pub mod parts;
pub mod revise;
pub mod team;

/// A rigid transform: rotation as a quaternion x, y, z, w, then translation in metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub position: V,
    pub rotation: [f32; 4],
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            position: [0.; 3],
            rotation: [0., 0., 0., 1.],
        }
    }
}
choice!(SourceKind {
    Step,
    Onshape,
    SolidWorks
});
record!(Source {
    kind: SourceKind,
    /// Assembly name as the CAD system shows it.
    name: String,
    /// Where it came from, for example an Onshape link. Never a key or a local path.
    #[serde(default, skip_serializing_if="Option::is_none")] document:Option<String>,
    /// Name and version of the exporter that wrote the definition.
    #[serde(default, skip_serializing_if="Option::is_none")] exporter:Option<String>
});
record!(Component {
    /// Instance names from the root assembly down to this part.
    path: Vec<String>,
    name: String,
    #[serde(default, skip_serializing_if="Option::is_none")] part_number:Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] material:Option<String>,
    /// kg, as the CAD system computed it. Absent when it has no material.
    #[serde(default, skip_serializing_if="Option::is_none")] mass:Option<f32>,
    /// Centre of mass in the assembly frame, m.
    #[serde(default, skip_serializing_if="Option::is_none")] com:Option<V>,
    /// About the centre of mass on the assembly axes, kg m²: xx, yy, zz, xy, xz, yz (the
    /// tensor's own off-diagonal entries, so products of inertia carry a minus sign).
    #[serde(default, skip_serializing_if="Option::is_none")] inertia:Option<[f32;6]>,
    /// Part frame to assembly frame.
    placement: Placement,
    /// Grounded in the CAD.
    #[serde(default)] fixed:bool
});
choice!(MateKind {
    Fastened,
    Revolute,
    Slider,
    Cylindrical,
    Planar,
    PinSlot,
    Ball,
    Parallel
});
record!(Mate {
    name: String,
    kind: MateKind,
    /// Component indices. A subassembly mate names one component on each side. `b` absent means
    /// the assembly origin.
    a: usize,
    #[serde(default, skip_serializing_if="Option::is_none")] b:Option<usize>,
    /// A point on the mate axis and the axis itself (unit), assembly frame.
    origin: V,
    axis: V,
    /// Travel limits, rad for turning mates and m for sliding ones.
    #[serde(default, skip_serializing_if="Option::is_none")] limits:Option<[f32;2]>
});
choice!(RelationKind {
    Gear,
    Belt,
    RackPinion,
    Screw,
    Linear
});
record!(Relation {
    name: String,
    kind: RelationKind,
    /// Mate indices.
    a: usize,
    b: usize,
    /// Travel of `b` per unit travel of `a`.
    ratio: f32
});
record!(Definition {
    version: u32,
    source: Source,
    components: Vec<Component>,
    #[serde(default)] mates:Vec<Mate>,
    #[serde(default)] relations:Vec<Relation>,
    /// What the exporter was unsure of or could not carry over, in its own words: a sentence,
    /// then the names it is about, each on a line of its own that starts with spaces.
    #[serde(default, skip_serializing_if="Vec::is_empty")] notes:Vec<String>
});
/// Where a part's mass came from, best first.
#[derive(
    Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum MassFrom {
    /// The CAD system's own figure.
    Cad,
    /// A vendor weight from the parts catalog.
    Catalog,
    /// Volume times the density of the material the CAD names.
    Material,
    /// Volume times an assumed density. A guess, and shown as one.
    Assumed,
}
record!(Part {
    /// Index into `Assembly.parts`, the same order as geometry.json.
    id: u32,
    name: String,
    path: Vec<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] part_number:Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] material:Option<String>,
    /// Which `Definition` component this is. Absent for STEP, or when none matched.
    #[serde(default, skip_serializing_if="Option::is_none")] component:Option<usize>,
    /// Bounds, assembly frame, m: least corner then greatest.
    r#box: [V; 2],
    /// First triangle and triangle count in indices.bin.
    first: u64,
    count: u64,
    #[serde(default, skip_serializing_if="Option::is_none")] color:Option<String>,
    /// m³, from the solid itself, not the mesh.
    volume: f32,
    mass: f32,
    mass_from: MassFrom,
    com: V,
    inertia: [f32; 6],
    /// Catalog entry id (`parts::catalog`).
    #[serde(default, skip_serializing_if="Option::is_none")] catalog:Option<String>
});
record!(Assembly {
    version: u32,
    /// First 16 hex digits of the hash over the geometry and definition. Also its folder name.
    id: String,
    source: Source,
    parts: Vec<Part>,
    /// As in `Definition`, with component indices replaced by part ids. A mate whose
    /// component has no geometry is dropped and counted in `notes`.
    mates: Vec<Mate>,
    relations: Vec<Relation>,
    bounds: [V; 2],
    triangles: u64,
    /// Plain sentences on what the import could not carry over.
    notes: Vec<String>
});

choice!(Axis {
    XPlus,
    XMinus,
    YPlus,
    YMinus,
    ZPlus,
    ZMinus
});
impl Axis {
    pub fn vector(self) -> V {
        match self {
            Axis::XPlus => [1., 0., 0.],
            Axis::XMinus => [-1., 0., 0.],
            Axis::YPlus => [0., 1., 0.],
            Axis::YMinus => [0., -1., 0.],
            Axis::ZPlus => [0., 0., 1.],
            Axis::ZMinus => [0., 0., -1.],
        }
    }
}
choice!(JointKind { Revolute, Slider });
// What a joint does on the robot. It decides which robot setting the joint informs and what
// moves on screen; the match engine keeps its own intake, shooter and arm models.
choice!(JointRole {
    DriveWheel,
    IntakeRoller,
    IntakeDeploy,
    Feeder,
    ShooterWheel,
    Hood,
    Turret,
    Elevator,
    Arm,
    Climber,
    Other
});
record!(PartSetup {
    part: u32,
    /// Overrides the mass, kg.
    #[serde(default, skip_serializing_if="Option::is_none")] mass:Option<f32>,
    /// Overrides the catalog match. An empty string means "not a catalog part".
    #[serde(default, skip_serializing_if="Option::is_none")] catalog:Option<String>,
    /// Left out of the robot: no mass, no collision, not drawn.
    #[serde(default)] ignored:bool,
    /// Label of the team catalog row that set this part (`team`). Absent when the user did.
    #[serde(default, skip_serializing_if="Option::is_none")] team:Option<String>,
    /// True when it is left out because a team catalog row says so, not because the user did it.
    /// Such a mark goes away with the row.
    #[serde(default, skip_serializing_if="std::ops::Not::not")] team_out:bool,
    /// True when a team catalog row says to leave it out and the user put it back. The row is
    /// then not applied to it again.
    #[serde(default, skip_serializing_if="std::ops::Not::not")] team_in:bool
});
record!(Group {
    name: String,
    parts: Vec<u32>
});
record!(Joint {
    name: String,
    kind: JointKind,
    role: JointRole,
    /// The group that moves, and what it moves on (absent: the chassis).
    group: usize,
    #[serde(default, skip_serializing_if="Option::is_none")] parent:Option<usize>,
    origin: V,
    axis: V,
    #[serde(default, skip_serializing_if="Option::is_none")] limits:Option<[f32;2]>,
    /// Catalog id of the motor that drives it, how many, and motor turns per joint turn (for a
    /// slider: motor radians per metre).
    #[serde(default, skip_serializing_if="Option::is_none")] motor:Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] motors:Option<u32>,
    #[serde(default, skip_serializing_if="Option::is_none")] ratio:Option<f32>,
    /// Where the joint stands when the part is folded in, within `limits`: rad or m from the
    /// position drawn. Only read for a part that moves in a match. Absent: the import takes
    /// the end of the travel its role suggests (an elevator down, an intake or a hinged arm
    /// inside the frame) and says which. Set it when that is the wrong end.
    #[serde(default, skip_serializing_if="Option::is_none")] stowed:Option<f32>
});
record!(Setup {
    version: u32,
    /// Which way is up and which way the robot drives forward, in the assembly frame.
    up: Axis,
    front: Axis,
    /// Bumper depth to add around the frame, m. 0 when the CAD already includes bumpers.
    bumper: f32,
    /// A weighed robot, kg with bumpers and battery. Scales every part so they add up to it.
    #[serde(default, skip_serializing_if="Option::is_none")] weighed:Option<f32>,
    #[serde(default)] parts:Vec<PartSetup>,
    /// Parts that move together. Every part in no group belongs to the chassis; no part may be
    /// in two groups.
    #[serde(default)] groups:Vec<Group>,
    #[serde(default)] joints:Vec<Joint>,
    /// Entries of the team's own parts catalog that parts here name in `catalog`. Their ids start
    /// with "team:" and hold a hash of their content, so the robot opens the same without the file.
    #[serde(default, skip_serializing_if="Vec::is_empty")] team:Vec<parts::Entry>,
    /// The import this one took its setup from, when it is a later revision of the same robot.
    #[serde(default, skip_serializing_if="Option::is_none")] revises:Option<revise::Origin>
});
/// How sure a derived number is.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Basis {
    /// Measured from the CAD geometry or its own mass properties.
    Cad,
    /// Computed from catalog parts (vendor figures) found in the CAD.
    Parts,
    /// An assumption. The user should check it.
    Assumed,
}
record!(Finding {
    /// JSON pointer into `Robot` this value is written to, for example "/profile/mass".
    field: String,
    value: serde_json::Value,
    basis: Basis,
    /// One plain sentence: what it was read from.
    from: String
});
/// Everything `derive` works out. Applying it writes each finding into the robot and sets
/// `Robot.cad`; the user may leave findings out.
#[derive(Debug, Clone, Serialize)]
pub struct Derived {
    pub cad: RobotCad,
    pub findings: Vec<Finding>,
    /// Things the CAD could not answer and the user should look at.
    pub notes: Vec<String>,
}

// ---- What a season's robot carries (Robot.cad). Self-contained: a match never opens the CAD. ----
record!(CadJoint {
    name: String,
    kind: JointKind,
    role: JointRole,
    /// Robot frame.
    origin: V,
    axis: V,
    #[serde(default, skip_serializing_if="Option::is_none")] limits:Option<[f32;2]>,
    /// Joint this one rides on. Always an earlier entry.
    #[serde(default, skip_serializing_if="Option::is_none")] parent:Option<usize>,
    /// Part ids that move with it, as inclusive ranges. Drawing only.
    parts: Vec<[u32; 2]>
});
// A part of the robot that moves in a match and collides where it is: an intake that swings
// out, an elevator, an arm, a climber. The engine moves it between `stowed` and `extended` by
// what the robot does (sim/parts.rs).
record!(CadMoving {
    name: String,
    /// Revolute turns about the axis (a hinge), Slider moves along it.
    kind: JointKind,
    /// IntakeDeploy, Elevator, Arm or Climber.
    role: JointRole,
    /// A point on the axis and the axis itself (unit), robot frame, m. Both ride on `parent`.
    origin: V,
    axis: V,
    /// Joint position stowed and fully out, rad for Revolute and m for Slider, counted from the
    /// position `solids` are given in. Stowed, the part must lie inside `profile.size`.
    stowed: f32,
    extended: f32,
    /// The entry this one rides on, for an arm on an elevator. Always an earlier entry.
    #[serde(default, skip_serializing_if="Option::is_none")] parent:Option<usize>,
    /// The entry of `joints` this is, so the drawing moves the same parts. Drawing only.
    #[serde(default, skip_serializing_if="Option::is_none")] joint:Option<usize>,
    /// Convex solids at joint position 0, robot frame, m: 1 to 8 solids of 4 to 32 points.
    solids: Vec<Vec<V>>
});
impl CadMoving {
    /// The joint position at a share of the travel: 0 stowed, 1 extended.
    pub fn position(&self, share: f32) -> f32 {
        self.stowed + (self.extended - self.stowed) * share
    }
    /// Its own motion at joint position `q`, in the frame it rides in.
    pub fn motion(&self, q: f32) -> Isometry3<f32> {
        let axis = Vector3::from(self.axis);
        match self.kind {
            JointKind::Slider => Translation3::from(axis * q).into(),
            JointKind::Revolute => {
                let turn = UnitQuaternion::from_scaled_axis(axis * q);
                let o = Vector3::from(self.origin);
                Isometry3::from_parts(Translation3::from(o - turn * o), turn)
            }
        }
    }
    /// Whether the engine moves a part of this role in a match.
    pub fn moves(role: JointRole) -> bool {
        matches!(
            role,
            JointRole::IntakeDeploy | JointRole::Elevator | JointRole::Arm | JointRole::Climber
        )
    }
}
/// Where each moving part is in the robot frame when entry `k` stands at the share `at[k]` of
/// its travel. Entries ride on earlier ones only (validated), so one pass is enough.
pub fn moving_poses(list: &[CadMoving], at: &[f32]) -> Vec<Isometry3<f32>> {
    let mut out: Vec<Isometry3<f32>> = Vec::with_capacity(list.len());
    for (k, m) in list.iter().enumerate() {
        let own = m.motion(m.position(at.get(k).copied().unwrap_or(0.)));
        let base = (m.parent.and_then(|p| out.get(p))).map_or(own, |parent| parent * own);
        out.push(base);
    }
    out
}
/// How far one moving part gets over its whole travel and that of everything it rides on, robot
/// frame, m. Never less than the truth: see `moving_extent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    /// Greatest |x| and |y| of any point.
    pub x: f32,
    pub y: f32,
    /// Highest and lowest z of any point.
    pub top: f32,
    pub low: f32,
    /// How much too large the figures above may be, m: nothing for a part on the chassis or
    /// on slides, a millimetre or two on one or two hinges, a few centimetres on three or more.
    pub slack: f32,
}
/// The entry `k` rides on, then what that rides on, and so on. A parent that is not an earlier
/// entry ends the chain, so a list that was never validated cannot loop here.
fn chain_of(list: &[CadMoving], k: usize) -> Vec<usize> {
    std::iter::successors(Some(k), |i| {
        list.get(*i).and_then(|m| m.parent).filter(|p| p < i)
    })
    .skip(1)
    .collect()
}
/// The extent of part `k` over every position of its own joint and of the joints it rides on.
///
/// Its own joint is solved exactly: a point on a hinge moves on a circle, so along any direction
/// it is `a + b cos q + c sin q`, whose greatest value over the travel is at an end or at the one
/// angle where the circle peaks; a slide is greatest at an end. A hinge it rides on is stepped
/// (64 steps for one, 40 for two, 16 for three, 8 beyond), and for each the result is widened by the most a circle
/// can rise between two steps, `r (1 - cos(step / 2))`, with `r` no less than the point's
/// distance from that hinge. So the result can be a little too large and is never too small.
pub fn moving_extent(list: &[CadMoving], k: usize) -> Extent {
    let mut out = Extent {
        x: 0.,
        y: 0.,
        top: f32::MIN,
        low: f32::MAX,
        slack: 0.,
    };
    let Some(m) = list.get(k) else {
        return out;
    };
    let chain = chain_of(list, k);
    let hinges = (chain.iter())
        .filter(|i| list[**i].kind == JointKind::Revolute)
        .count();
    let steps = match hinges {
        0 | 1 => 64,
        2 => 40,
        3 => 16,
        _ => 8,
    };
    // How far a point of the part can be from the origin after its own joint and the joints
    // between it and an ancestor have moved it: the bound on `r` above.
    let size = (m.solids.iter().flatten())
        .map(|p| Vector3::from(*p).norm())
        .fold(0f32, f32::max);
    let shift = |j: &CadMoving| match j.kind {
        JointKind::Revolute => 2. * Vector3::from(j.origin).norm(),
        JointKind::Slider => j.stowed.abs().max(j.extended.abs()),
    };
    let mut margin = 0f32;
    let mut far = size + shift(m);
    let mut grid: Vec<Vec<f32>> = vec![];
    for i in &chain {
        let j = &list[*i];
        grid.push(match j.kind {
            JointKind::Slider => vec![0., 1.],
            JointKind::Revolute => {
                let step = (j.extended - j.stowed).abs() / steps as f32;
                let r = far + Vector3::from(j.origin).norm();
                margin += r * (1. - (step / 2.).cos());
                (0..=steps).map(|n| n as f32 / steps as f32).collect()
            }
        });
        far += shift(j);
    }
    let dirs = [Vector3::x(), Vector3::y(), Vector3::z()];
    let (lo, hi) = (m.stowed.min(m.extended), m.stowed.max(m.extended));
    let (axis, origin) = (Vector3::from(m.axis), Vector3::from(m.origin));
    let mut pick = vec![0usize; chain.len()];
    loop {
        let mut shares = vec![0.; list.len()];
        for (n, i) in chain.iter().enumerate() {
            shares[*i] = grid[n][pick[n]];
        }
        // The frame the part's own joint moves in.
        let base = (m.parent.filter(|p| *p < k))
            .map_or_else(Isometry3::identity, |p| moving_poses(list, &shares)[p]);
        for p in m.solids.iter().flatten() {
            let p = Vector3::from(*p);
            // Greatest and least value along each axis, over the part's own travel.
            let mut most = [f32::MIN; 3];
            let mut least = [f32::MAX; 3];
            match m.kind {
                JointKind::Slider => {
                    for q in [lo, hi] {
                        let v = base * rapier3d::na::Point3::from(p + axis * q);
                        for n in 0..3 {
                            most[n] = most[n].max(v[n]);
                            least[n] = least[n].min(v[n]);
                        }
                    }
                }
                JointKind::Revolute => {
                    let u = p - origin;
                    let along = axis * axis.dot(&u);
                    let (flat, side) = (u - along, axis.cross(&u));
                    let fixed = base * rapier3d::na::Point3::from(origin + along);
                    let (flat, side) = (base.rotation * flat, base.rotation * side);
                    for n in 0..3 {
                        let (b, c) = (dirs[n].dot(&flat), dirs[n].dot(&side));
                        let at = |q: f32| b * q.cos() + c * q.sin();
                        let (mut up, mut down) = (at(lo).max(at(hi)), at(lo).min(at(hi)));
                        let (radius, peak) = (b.hypot(c), c.atan2(b));
                        let tau = std::f32::consts::TAU;
                        // The peak, and the trough half a turn from it, if the travel holds them.
                        let inside = |q: f32| lo + (q - lo).rem_euclid(tau) <= hi;
                        if inside(peak) {
                            up = radius;
                        }
                        if inside(peak + std::f32::consts::PI) {
                            down = -radius;
                        }
                        most[n] = most[n].max(fixed[n] + up);
                        least[n] = least[n].min(fixed[n] + down);
                    }
                }
            }
            out.x = out.x.max(most[0].abs()).max(least[0].abs());
            out.y = out.y.max(most[1].abs()).max(least[1].abs());
            out.top = out.top.max(most[2]);
            out.low = out.low.min(least[2]);
        }
        // Next combination of the ancestors' positions.
        let mut n = 0;
        while n < pick.len() {
            pick[n] += 1;
            if pick[n] < grid[n].len() {
                break;
            }
            pick[n] = 0;
            n += 1;
        }
        if n == pick.len() {
            break;
        }
    }
    // Rounding in f32, and the step of the hinges it rides on.
    let margin = margin + 1e-5;
    Extent {
        slack: margin,
        x: out.x + margin,
        y: out.y + margin,
        top: out.top + margin,
        low: out.low - margin,
    }
}
/// The farthest the moving parts get over their whole travel, robot frame, m: the greatest
/// |x|, |y| and z of any point (`moving_extent` of every part).
pub fn moving_reach(list: &[CadMoving]) -> V {
    let mut far = [f32::MIN; 3];
    for k in 0..list.len() {
        let e = moving_extent(list, k);
        far = [far[0].max(e.x), far[1].max(e.y), far[2].max(e.top)];
    }
    far
}
record!(RobotCad {
    /// `Assembly.id`. The app draws this robot from its installed CAD when it has it, and from
    /// `solids` when it does not.
    id: String,
    name: String,
    /// Assembly frame to robot frame, for drawing.
    placement: Placement,
    /// Height above the floor up to which the robot fills its whole footprint, m: bumpers and
    /// drive base. The rest of its height is only `solids`.
    base: f32,
    /// Convex solids above the base, robot frame, m: 4 to 32 points each, at most 48. They
    /// collide, so what fits under a bar in the CAD fits under it here. Stowed configuration.
    solids: Vec<Vec<V>>,
    /// Principal-axis-aligned inertia about the centre of mass, kg m²: about X, Y and Z.
    #[serde(default, skip_serializing_if="Option::is_none")] inertia:Option<V>,
    #[serde(default)] joints:Vec<CadJoint>,
    /// Part ids that are not drawn, as inclusive ranges.
    #[serde(default, skip_serializing_if="Vec::is_empty")] hidden:Vec<[u32;2]>,
    /// Parts that move in a match and collide where they are, at most 8: an intake that swings
    /// out goes out while the robot collects, an elevator or arm while it places or climbs, a
    /// climber while it climbs, and each folds in otherwise. Absent: the robot is its stowed
    /// shape (`solids`) all match, and a reach is only a number.
    #[serde(default, skip_serializing_if="Vec::is_empty")] moving:Vec<CadMoving>
});
