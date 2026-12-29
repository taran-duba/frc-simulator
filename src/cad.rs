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
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod derive;
pub mod import;
pub mod links;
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
    #[serde(default, skip_serializing_if="Option::is_none")] ratio:Option<f32>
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
    #[serde(default, skip_serializing_if="Vec::is_empty")] hidden:Vec<[u32;2]>
});
