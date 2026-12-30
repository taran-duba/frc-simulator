//! Deforming pieces in a match. A piece with a `soft` block is a rigid body until something
//! squeezes it. Then a `soft::Body` stands in for it, pressed by the real colliders around it, and
//! the rigid body follows, so everything that reads a piece's pose, speed or contacts is unchanged.
//!
//! One step, in this order:
//! 1. `prepare`, before Rapier: choose what turns soft, run the soft substeps against bodies that
//!    move as they are about to, and leave the reaction on those bodies as a force for the step.
//! 2. Rapier moves everything. Its own solver skips a soft piece (empty solver groups) but still
//!    reports what it touches.
//! 3. `finish`: give each rigid stand-in the speed of its soft body, and turn relaxed ones back.
//!
//! Every impulse on a soft piece goes to the body behind it with the opposite sign, so momentum is
//! kept to rounding. All order comes from handles and list positions, never from a hash or a clock.
use super::*;
use crate::bench::solve::{Foot, THROUGH};
use crate::soft::{cap, push_out, Body, Turn, M3, PASSES, V3};
use rapier3d::na::{Point3, Quaternion, UnitQuaternion};
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
use std::sync::{Arc, Mutex};

const H: f64 = DT as f64;
const GRAVITY: V3 = V3::new(0., 0., -9.81);
/// Most pieces that are soft at once, at the fewest substeps. A season whose pieces need more
/// substeps gets fewer in proportion, so the most a step can cost stays about the same. The rest
/// stay rigid.
const MOST: usize = 24;
/// Substeps to try, fewest first. The first that holds the declared stiffness serves the season.
const SUBSTEPS: [usize; 2] = [10, 20];
/// A piece that keeps less than this share of its declared stiffness at the finest substep would
/// squash far too much, so it stays rigid. It is a hard piece and would hardly have moved.
const FAITHFUL: f64 = 0.8;
/// A pinch turns a piece soft when it would squash it by this much (a fraction of its size), and
/// it can turn rigid again once the pinch is below `RELEASE` of that load.
const NOTICED: f64 = 0.03;
const RELEASE: f64 = 0.4;
/// Strain of the material of a piece between two plates, on average, for each unit of squash.
const STRAINED: f64 = 0.8;
/// The load that counts is at least this many times the weight of the piece: lying on something
/// is not being squeezed.
const WEIGHTS: f64 = 4.;
/// Steps a measured pinch must last, so that one piece knocking another into the floor does not
/// count, and steps a soft piece must stay relaxed.
const LASTING: u8 = 2;
const CALM: u8 = 5;
/// Two pushes oppose each other when the cosine between them is below minus this.
const OPPOSED: f64 = 0.5;
/// Something closing on a piece through a row of others counts from this speed, m/s, and through at
/// most this many. A row pushed slowly is noticed by its load soon enough.
const CLOSING: f64 = 0.5;
const ROW: usize = 6;
/// Squash at which the piece is solid: whatever holds it stops closing.
const SOLID: f64 = 0.55;
/// Substeps the last of the way there is spread over.
const EASE: f64 = 4.;
/// Parts thinner than this could be passed through in a substep, m.
const THIN: f64 = 0.12;
/// How many contacts beyond the things next to a soft piece the substeps know about.
const BEHIND: usize = 3;
/// Most rounds over everything that is solid in a substep.
const ROUNDS: usize = 8;
/// Fastest an overlap left by the rigid solver is taken up, m/s. It becomes squash over the step
/// instead of a jump.
const TAKEN_UP: f64 = 4.;
/// A squashed piece bulges, by less than this in practice.
const BULGE: f64 = 1.3;
/// Substeps between searches for what soft pieces touch of each other.
const SEARCH: usize = 5;
/// Looking ahead beyond the distance covered in a step, m.
const MARGIN: f64 = 0.003;

/// A straight part and a turning part: of a speed, an acceleration or an impulse.
type Twist = (V3, V3);
/// Everything about one kind of piece that can deform.
struct Kind {
    id: String,
    body: Arc<Body>,
    /// Pinch that turns it soft, N.
    enter: f64,
    /// How little strained, and with how little motion inside it, J, it has relaxed.
    straight: f64,
    little: f64,
    /// Rest triangles around each surface point, and how far a point on the surface can be from
    /// all of them.
    fans: Vec<Vec<u32>>,
    coarse: f64,
    /// Radius of the solid middle that no other soft piece gets into, m. 0 for a piece whose middle
    /// may be empty.
    core: f64,
}
/// One push on a piece: into it, unit.
#[derive(Clone, Copy)]
struct Push {
    into: V3,
    load: f64,
    /// Speed of the surface into the piece, less the gap it has yet to cross, m/s.
    closing: f64,
    /// Of what pushes, 1/kg. None: another piece.
    inverse: Option<f64>,
    /// The piece that pushes, by the index of its body, and the gap to it, m.
    from: Option<usize>,
    gap: f64,
    /// What pushes does so through other pieces.
    far: bool,
}
/// A piece that is soft now.
struct Soft {
    handle: RigidBodyHandle,
    kind: usize,
    body: Body,
    calm: u8,
    /// What the rigid body was told, to notice an outside nudge.
    told: (Vector<f32>, Vector<f32>),
    damping: [f64; 2],
    /// Pushes of the last step.
    pushes: Vec<Push>,
    /// Best-fit matrix from rest to now, turn included.
    matrix: M3,
}
enum Form {
    Ball(f64),
    /// Half sizes of the core and the radius around it.
    Box(V3, f64),
    /// Outward normals and offsets.
    Planes(Vec<(V3, f64)>),
}
/// One convex part of a collider, about its own middle.
struct Part {
    turn: M3,
    /// In the frame of the body that carries it.
    at: V3,
    reach: f64,
    form: Form,
}
/// What a piece can touch: a rigid body, or the field (the first one, which never moves).
struct Mover {
    handle: Option<RigidBodyHandle>,
    /// Centre of mass now, and the body's origin from there in its own frame.
    at: V3,
    origin: V3,
    turn: Turn,
    velocity: V3,
    spin: V3,
    inverse: f64,
    inertia: M3,
    /// What else accelerates it, going by the last step: gravity, the floor, other contacts.
    pull: Twist,
    given: Twist,
    gained: Twist,
}
impl Mover {
    /// Something that never moves.
    fn still(handle: Option<RigidBodyHandle>) -> Self {
        let none = (V3::zeros(), V3::zeros());
        Self {
            handle,
            at: V3::zeros(),
            origin: V3::zeros(),
            turn: Turn::identity(),
            velocity: V3::zeros(),
            spin: V3::zeros(),
            inverse: 0.,
            inertia: M3::zeros(),
            pull: none,
            given: none,
            gained: none,
        }
    }
    fn speed(&self, p: &V3) -> V3 {
        self.velocity + self.spin.cross(&(p - self.at))
    }
    /// Speed a unit impulse at `p` along `n` gives that point.
    fn mobility(&self, p: &V3, n: &V3) -> f64 {
        if self.inverse == 0. {
            return 0.;
        }
        let arm = (p - self.at).cross(n);
        self.inverse + arm.dot(&(self.inertia * arm))
    }
    fn push(&mut self, p: &V3, j: &V3) {
        if self.inverse == 0. {
            return;
        }
        let turn = (p - self.at).cross(j);
        self.given.0 += j;
        self.given.1 += turn;
        let (dv, dw) = (j * self.inverse, self.inertia * turn);
        self.velocity += dv;
        self.spin += dw;
        self.gained.0 += dv;
        self.gained.1 += dw;
    }
}
/// A part close enough to a soft piece to touch it this step.
struct Near {
    soft: usize,
    mover: usize,
    parts: Arc<[Part]>,
    part: usize,
    friction: f64,
    points: Vec<u32>,
    /// For each of the points, the plane of the part that last showed it to be clear.
    clear: Vec<u32>,
    /// Overlap at the start of the step.
    overlap: f64,
    /// Push so far this step and its direction, weighted by it.
    total: f64,
    into: V3,
    /// Push of this substep, and its place and direction, weighted by it.
    now: (f64, V3, V3),
    /// The part is a piece that is not soft.
    piece: Option<usize>,
}
/// A point of one soft piece near another, as of the last search: the nearest surface point of the
/// other, and the spot on its skin with the way out of it.
struct Close {
    point: u32,
    near: u32,
    at: [(u32, f64); 3],
    face: V3,
}
/// The skin of a soft piece as it is now: its points and the way out at each.
struct Skin {
    at: Vec<V3>,
    speed: Vec<V3>,
    out: Vec<V3>,
}
impl Skin {
    fn new(b: &Body) -> Self {
        let at: Vec<V3> = (0..b.mesh.ties.len()).map(|i| b.point(i)).collect();
        let mut out = vec![V3::zeros(); at.len()];
        for t in &b.mesh.triangles {
            let [p, q, r] = t.map(|i| at[i as usize]);
            let face = (q - p).cross(&(r - p));
            t.iter().for_each(|i| out[*i as usize] += face);
        }
        for n in &mut out {
            *n = n.try_normalize(1e-14).unwrap_or_else(V3::zeros);
        }
        let speed = (0..at.len()).map(|i| b.speed(i)).collect();
        Self { at, speed, out }
    }
}
/// Two soft pieces that could meet: points of `one` against the skin of `two`.
struct Pair {
    one: usize,
    two: usize,
    friction: f64,
    points: Vec<Close>,
    into: V3,
    total: f64,
    /// As in `Near`.
    now: (f64, V3, V3),
    overlap: f64,
}
/// Something pushing on a piece or a robot: a mover, or a soft piece counted on from those.
#[derive(Clone, Copy)]
struct Side {
    who: usize,
    at: V3,
    into: V3,
    /// Space left before they meet, for two things that are not soft.
    gap: f64,
}
/// A contact between two movers, as Rapier left it. Rapier resolves it after the substeps, which is
/// too late for a light piece with a wall behind it: a robot pushing on it through a soft one would
/// have sent it through the wall by then.
struct Rest {
    ends: [usize; 2],
    at: V3,
    /// Into the second.
    into: V3,
    gap: f64,
}
/// How much of an overlap from before the step is still let be: it is taken up evenly over the
/// step, or at the most allowed.
/// The parts of one collider, and where on its body it was when they were made.
type Kept = (ColliderHandle, Isometry<f32>, Arc<[Part]>);
/// Pairs each thread should have before another thread is worth starting. Estimate: starting a
/// thread costs about as much as searching a few pairs.
const SHARE: usize = 24;
/// How many threads search `pairs` pairs: one for a few, at most four, and never more than the
/// machine has.
fn workers(pairs: usize) -> usize {
    static CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let cores = *CORES.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    let most = match THREADS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => cores.min(4),
        n => n,
    };
    (pairs / SHARE).clamp(1, most)
}
/// Threads to search with whatever the machine has, for the test that shows the number does
/// not change a result. 0: as many as the machine has, up to four.
static THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn kept(overlap: f64, left: f64) -> f64 {
    (overlap * left).max(overlap - TAKEN_UP * H * (1. - left))
}
/// A new contact point can be much deeper than the overlap measured at the
/// beginning of the tick, especially when a panel sweeps over a compressed
/// piece. Resolve the full closing motion, but never turn the old penetration
/// into an arbitrarily fast launch. Keep the geometric gap for the lever arm.
fn remaining_overlap(gap: f64, kept: f64, normal_speed: f64, h: f64) -> f64 {
    let closing = (-normal_speed).max(0.);
    kept.max(-gap - h * (closing + TAKEN_UP))
}

/// Whether two sides push against each other.
fn faces(a: &Side, b: &Side) -> bool {
    a.into.dot(&b.into) < -0.7
}
/// Two things that may only close at a certain speed, because what is between them is full.
struct Hold {
    ends: [usize; 2],
    at: [V3; 2],
    along: V3,
    allowed: f64,
    push: f64,
}
/// One end of a `Hold`: what a unit push along it does there.
struct End {
    who: usize,
    /// Turning part of the push, and what that does to the spin.
    lever: V3,
    turn: V3,
    inverse: f64,
}
impl End {
    fn new(m: &Mover, who: usize, at: &V3, along: &V3) -> Self {
        let lever = (at - m.at).cross(along);
        Self {
            who,
            lever,
            turn: m.inertia * lever,
            inverse: m.inverse,
        }
    }
    fn speed(&self, movers: &[Mover], along: &V3) -> f64 {
        let m = &movers[self.who];
        m.velocity.dot(along) + m.spin.dot(&self.lever)
    }
}
/// Where every collider is, sorted so that what is near a box is found without looking at all of
/// them. A game can have hundreds of pieces and only a few of them are near anything soft.
struct Crowd {
    all: Vec<(ColliderHandle, Aabb)>,
    /// Lower end in x of the short ones, in order, and the longest of those.
    short: Vec<(f32, u32)>,
    longest: f32,
    /// Walls and the like, which are looked at every time.
    long: Vec<u32>,
}
impl Crowd {
    fn new(w: &Physics) -> Self {
        const SHORT: f32 = 0.5;
        let all: Vec<_> = (w.colliders.iter())
            .map(|(id, c)| (id, c.compute_aabb()))
            .collect();
        let (mut short, mut long, mut longest) = (vec![], vec![], 0f32);
        for (k, (_, b)) in all.iter().enumerate() {
            let length = b.maxs.x - b.mins.x;
            if length < SHORT {
                short.push((b.mins.x, k as u32));
                longest = longest.max(length);
            } else {
                long.push(k as u32);
            }
        }
        short.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        Self {
            all,
            short,
            longest,
            long,
        }
    }
    /// The colliders whose boxes meet this one, in the order the world has them.
    fn near(&self, b: &Aabb) -> impl Iterator<Item = (ColliderHandle, &Aabb)> {
        let from = b.mins.x - self.longest - 1e-3;
        let from = self.short.partition_point(|s| s.0 < from);
        let mut found: Vec<u32> = (self.short[from..].iter())
            .take_while(|s| s.0 <= b.maxs.x)
            .map(|s| s.1)
            .chain(self.long.iter().copied())
            .filter(|k| b.intersects(&self.all[*k as usize].1))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|k| {
            let (id, around) = &self.all[k as usize];
            (*id, around)
        })
    }
}
/// The other side of a contact.
enum On {
    /// A mover, and the `Near` this came from.
    Mover(usize, usize),
    /// The second piece of a `Pair`, at these surface points of it.
    Soft(usize, [(u32, f64); 3]),
}
struct Row {
    soft: usize,
    point: usize,
    on: On,
    at: V3,
    normal: V3,
    /// How far outside the point is, and how much of that is an overlap still to be taken up.
    gap: f64,
    kept: f64,
    friction: f64,
    /// Inverse of the mobility across the contact.
    slip_weight: f64,
    weight: f64,
    push: f64,
    slip: V3,
}

pub(super) struct Soften {
    substeps: usize,
    kinds: Vec<Kind>,
    /// Kind and pressed steps of each live piece, by the index of its body.
    pieces: Vec<Option<(RigidBodyHandle, usize, u8)>>,
    soft: Vec<Soft>,
    /// Convex parts of each collider seen so far, by its index.
    solids: Vec<Option<Kept>>,
    /// Bodies pushed last step, with what else accelerated them.
    pulls: Vec<(RigidBodyHandle, Twist)>,
    /// Speeds before Rapier, and the impulses given, of bodies pushed this step.
    pushed: Vec<(RigidBodyHandle, Twist, Twist)>,
    /// Pushes by soft pieces on pieces that are not, last step.
    felt: Vec<(usize, Push)>,
}

fn v(a: &Vector<f32>) -> V3 {
    a.cast()
}
fn f(a: &V3) -> Vector<f32> {
    a.cast()
}
fn turned(r: &UnitQuaternion<f32>) -> Turn {
    UnitQuaternion::new_normalize(Quaternion::from(r.coords.cast::<f64>()))
}
/// Centre of mass, whether or not Rapier has caught up with the body's last placement.
fn middle(b: &RigidBody) -> V3 {
    v(&(b.position() * b.local_center_of_mass()).coords)
}
/// Inverse inertia in world axes.
fn lightness(b: &RigidBody) -> M3 {
    let mass = &b.mass_properties().local_mprops;
    let m = mass.world_inv_inertia_sqrt(b.rotation());
    let half = M3::new(
        m.m11.into(),
        m.m12.into(),
        m.m13.into(),
        m.m12.into(),
        m.m22.into(),
        m.m23.into(),
        m.m13.into(),
        m.m23.into(),
        m.m33.into(),
    );
    half * half
}
/// The label of the first block of the season is the mark of a piece too, but a fixed block has no
/// body.
/// Whether two colliders collide at all: the mouth of a moving intake lets the pieces it takes
/// through (physics.rs `has_mouth`).
fn passes(a: &Collider, b: &Collider) -> bool {
    a.collision_groups().test(b.collision_groups())
}
fn is_piece(c: &Collider) -> bool {
    c.user_data == PIECE && c.parent().is_some()
}
fn slot(h: RigidBodyHandle) -> usize {
    h.into_raw_parts().0 as usize
}
fn mix(a: &Collider, b: &Collider) -> f64 {
    let rule = (a.friction_combine_rule() as u8).max(b.friction_combine_rule() as u8);
    let (a, b) = (f64::from(a.friction()), f64::from(b.friction()));
    match rule {
        0 => (a + b) / 2.,
        1 => a.min(b),
        2 => a * b,
        _ => a.max(b),
    }
}

/// Bodies already built, newest last. Building one takes tens of milliseconds and gives the same
/// result every time, so matches with the same piece share it.
type Built = Vec<(String, Result<(usize, Arc<Body>), String>)>;
static BUILT: Mutex<Built> = Mutex::new(vec![]);
/// Substeps and body for a piece, or why it cannot deform in a match.
pub(crate) fn body(p: &Piece) -> Result<(usize, Arc<Body>), String> {
    let soft = p.soft.as_ref().ok_or("it has no soft block")?;
    let key = serde_json::to_string(&(&p.shape, &p.tube, p.radius, p.mass, soft))
        .map_err(|e| e.to_string())?;
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, b)) = built.iter().find(|(k, _)| *k == key) {
        return b.clone();
    }
    if f64::from(soft.squash) < WEIGHTS * f64::from(p.mass) * 9.81 {
        return Err(
            "it stays rigid, because it is too soft to hold its shape under its own weight".into(),
        );
    }
    let make = |n: usize| {
        let (shape, tube) = (p.shape.as_ref(), p.tube.as_ref());
        Body::light(shape, tube, p.radius, p.mass, soft, H / n as f64).map_err(|e| e.to_string())
    };
    let rated = f64::from(soft.squash);
    let mut out = Err(String::new());
    for (k, n) in SUBSTEPS.into_iter().enumerate() {
        out = make(n).and_then(|b| {
            if b.held >= FAITHFUL * rated {
                Ok((n, Arc::new(b)))
            } else {
                Err("it stays rigid, because it is too hard for its weight to follow".into())
            }
        });
        // The first try has to be close, the last only good enough.
        if out.as_ref().is_ok_and(|(_, b)| b.held >= 0.97 * rated) || k + 1 == SUBSTEPS.len() {
            break;
        }
    }
    if built.len() == 32 {
        built.drain(..1);
    }
    built.push((key, out.clone()));
    out
}

impl Kind {
    fn new(p: &Piece, substeps: usize, body: Arc<Body>) -> Self {
        let m = &body.mesh;
        let rated = body.held;
        // Between flat plates a round piece takes the 1.5 power of its squash.
        let load = |strain: f64| rated * (strain / crate::soft::RATED).powf(1.5);
        let enter = load(NOTICED).max(WEIGHTS * m.total * 9.81);
        let rest = crate::soft::RATED * (RELEASE * enter / rated).powf(2. / 3.);
        let mut fans = vec![vec![]; m.skin.len()];
        for (k, t) in m.triangles.iter().enumerate() {
            t.iter().for_each(|i| fans[*i as usize].push(k as u32));
        }
        let coarse = m
            .triangles
            .iter()
            .flat_map(|t| [(0, 1), (1, 2), (2, 0)].map(|(a, b)| (t[a], t[b])))
            .map(|(a, b)| (m.skin[a as usize] - m.skin[b as usize]).norm())
            .fold(0., f64::max);
        debug_assert!((body.h - H / substeps as f64).abs() < 1e-12);
        Self {
            id: p.id.clone(),
            enter,
            core: match (&p.shape, &p.tube) {
                (Some(PieceShape::Hull { parts }), _) if parts.len() > 1 => 0.,
                (_, Some(_)) => 0.,
                _ => (1. - SOLID) / 2. * m.thickness,
            },
            straight: STRAINED * rest,
            little: 0.4 * RELEASE * enter * rest * m.size,
            fans,
            coarse,
            body,
        }
    }
}

/// The convex parts of a shape in the frame of the body that carries it.
fn parts(shape: &dyn Shape, pose: &Isometry<f32>, out: &mut Vec<Part>) {
    let (form, reach) = match shape.as_typed_shape() {
        TypedShape::Ball(b) => (Form::Ball(b.radius.into()), b.radius.into()),
        TypedShape::Cuboid(b) => {
            let half = v(&b.half_extents);
            (Form::Box(half, 0.), half.norm())
        }
        TypedShape::RoundCuboid(b) => {
            let (half, round) = (v(&b.inner_shape.half_extents), f64::from(b.border_radius));
            (Form::Box(half, round), half.norm() + round)
        }
        TypedShape::Compound(c) => {
            for (local, s) in c.shapes() {
                parts(&**s, &(pose * local), out);
            }
            return;
        }
        TypedShape::ConvexPolyhedron(c) => {
            let (points, faces) = c.to_trimesh();
            let points: Vec<V3> = points.iter().map(|p| p.coords.cast()).collect();
            let middle = points.iter().sum::<V3>() / points.len() as f64;
            let mut planes: Vec<(V3, f64)> = vec![];
            for t in faces {
                let [a, b, c] = t.map(|i| points[i as usize] - middle);
                let Some(n) = (b - a).cross(&(c - a)).try_normalize(1e-14) else {
                    continue;
                };
                let n = if n.dot(&a) < 0. { -n } else { n };
                let far = n.dot(&a);
                if !planes
                    .iter()
                    .any(|(m, d)| (m - n).norm() < 1e-4 && (d - far).abs() < 1e-5)
                {
                    planes.push((n, far));
                }
            }
            let reach = points
                .iter()
                .map(|p| (p - middle).norm())
                .fold(0., f64::max);
            let at = pose * Point3::from(f(&middle));
            out.push(Part {
                turn: turned(&pose.rotation).to_rotation_matrix().into_inner(),
                at: v(&at.coords),
                reach,
                form: Form::Planes(planes),
            });
            return;
        }
        _ => unreachable!("every collider is made in physics.rs, from these shapes"),
    };
    out.push(Part {
        turn: turned(&pose.rotation).to_rotation_matrix().into_inner(),
        at: v(&pose.translation.vector),
        reach,
        form,
    });
}
/// The floor and the perimeter walls meet edge to edge, with nothing behind the seam. A surface
/// point pressed a hair into both would slip out there, so each reaches in under the next.
fn close(p: &mut Part) {
    const UNDER: f64 = 0.1;
    let Form::Box(half, _) = &mut p.form else {
        return;
    };
    if p.at.z + half.z < 1e-6 {
        *half += V3::new(UNDER, UNDER, 0.);
    } else {
        let long = usize::from(half.y > half.x);
        half[long] += UNDER;
        half.z += UNDER / 2.;
        p.at.z -= UNDER / 2.;
    }
    p.reach = half.norm();
}
impl Form {
    /// Distance outside the surface, and the way out. Exact inside, which is where it is used;
    /// outside a corner of `Planes` it is a little less than the true distance.
    fn gap(&self, p: &V3) -> (f64, V3) {
        match self {
            Self::Ball(r) => {
                let d = p.norm();
                (d - r, if d > 1e-9 { p / d } else { V3::z() })
            }
            Self::Box(half, round) => {
                let q = p.abs() - half;
                let k = q.imax();
                if q[k] <= 0. {
                    let mut n = V3::zeros();
                    n[k] = 1f64.copysign(p[k]);
                    return (q[k] - round, n);
                }
                let out = V3::from_fn(|k, _| q[k].max(0.).copysign(p[k]));
                let d = out.norm();
                (d - round, out / d)
            }
            Self::Planes(planes) => planes.iter().map(|(n, d)| (n.dot(p) - d, *n)).fold(
                (f64::NEG_INFINITY, V3::z()),
                |a, b| if b.0 > a.0 { b } else { a },
            ),
        }
    }
    /// The same for a point inside that was at `before` a moment ago: out through the face it came
    /// in by. A point deep in a thin plate would otherwise be sent out of the far side.
    fn back(&self, p: &V3, before: &V3) -> (f64, V3) {
        match self {
            Self::Box(half, 0.) => {
                let q = before.abs() - half;
                let k = q.imax();
                if q[k] <= 0. {
                    return self.gap(p);
                }
                let mut n = V3::zeros();
                n[k] = 1f64.copysign(before[k]);
                (n.dot(p) - half[k], n)
            }
            Self::Planes(planes) => {
                let (n, d) = planes
                    .iter()
                    .max_by(|a, b| {
                        let far = |(n, d): &(V3, f64)| n.dot(before) - d;
                        far(a).total_cmp(&far(b))
                    })
                    .unwrap();
                if n.dot(before) <= *d {
                    return self.gap(p);
                }
                (n.dot(p) - d, *n)
            }
            _ => self.gap(p),
        }
    }
    /// The same for a point of a convex piece whose middle is at `from`, when the straight line
    /// between them goes into the part: out through the face where it does. A point that went right
    /// through a thin plate still belongs on the side of its piece.
    fn between(&self, p: &V3, from: &V3) -> Option<(f64, V3)> {
        let line = p - from;
        let (mut enter, mut leave, mut face) = (0f64, 1f64, None);
        let mut cut = |n: V3, d: f64| {
            let (out, along) = (n.dot(from) - d, n.dot(&line));
            if along < 0. && out > 0. && -out / along > enter {
                (enter, face) = (-out / along, Some((n, d)));
            } else if along > 0. {
                leave = leave.min(-out / along);
            } else if along <= 0. && out > 0. && along == 0. {
                leave = -1.;
            }
        };
        match self {
            Self::Ball(_) => return None,
            Self::Box(half, round) => {
                for k in 0..3 {
                    for sign in [-1., 1.] {
                        let mut n = V3::zeros();
                        n[k] = sign;
                        cut(n, half[k] + round);
                    }
                }
            }
            Self::Planes(planes) => planes.iter().for_each(|(n, d)| cut(*n, *d)),
        }
        let (n, d) = face.filter(|_| enter < leave)?;
        Some((n.dot(p) - d, n))
    }
    /// How far plane `k` alone shows that a point stays outside, and with it the straight line to
    /// `from` if that is given. Never more than `gap`, and above zero `between` finds nothing.
    fn beyond(&self, k: u32, p: &V3, from: Option<&V3>) -> f64 {
        let Self::Planes(planes) = self else {
            return f64::NEG_INFINITY;
        };
        let (n, d) = &planes[k as usize];
        let out = n.dot(p) - d;
        match from {
            // Far enough past it that rounding cannot matter.
            Some(from) if n.dot(from) - d < 1e-9 || out < 1e-9 => f64::NEG_INFINITY,
            _ => out,
        }
    }
    /// The plane for which `beyond` gives the most.
    fn clearest(&self, p: &V3, from: Option<&V3>) -> u32 {
        let Self::Planes(planes) = self else {
            return 0;
        };
        let out = |(n, d): &(V3, f64)| from.map_or(n.dot(p), |m| n.dot(p).min(n.dot(m))) - d;
        let most = |best: (u32, f64), (k, plane)| {
            let out = out(plane);
            [best, (k, out)][usize::from(out > best.1)]
        };
        ((0..).zip(planes)).fold((0, f64::NEG_INFINITY), most).0
    }
    /// Thin enough for a fast point to pass through in a substep.
    fn thin(&self) -> bool {
        match self {
            Self::Ball(_) => false,
            Self::Box(half, round) => half.min() + round < THIN / 2.,
            Self::Planes(planes) => planes.iter().any(|p| p.1 < THIN / 2.),
        }
    }
}
/// Adds what closes on a piece through the pieces next to it. `out` is in order of piece.
fn through(out: &mut Vec<(usize, Push)>) {
    if !out
        .iter()
        .any(|(_, p)| p.inverse.is_some() && p.closing > CLOSING)
    {
        return;
    }
    let of = |k: usize| {
        let from = out.partition_point(|p| p.0 < k);
        from..from + out[from..].partition_point(|p| p.0 == k)
    };
    // For each push: how fast something fixed and something free closes along it, and its weight.
    let mut best: Vec<[Option<(f64, f64)>; 2]> = (out.iter())
        .map(|(_, p)| {
            let own = p.inverse.map(|w| (p.closing, w));
            [own.filter(|w| w.1 == 0.), own.filter(|w| w.1 > 0.)]
        })
        .collect();
    for _ in 0..ROW {
        let mut changed = false;
        for (i, (me, p)) in out.iter().enumerate() {
            let Some(from) = p.from else {
                continue;
            };
            for q in of(from) {
                let behind = &out[q].1;
                if behind.from == Some(*me) || behind.into.dot(&p.into) < 0.7 {
                    continue;
                }
                #[allow(clippy::needless_range_loop)]
                for free in 0..2 {
                    let Some((closing, w)) = best[q][free] else {
                        continue;
                    };
                    let closing = closing - p.gap / H;
                    if best[i][free].is_none_or(|b| b.0 < closing) {
                        best[i][free] = Some((closing, w));
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    let far: Vec<_> = (out.iter().zip(&best))
        .filter(|((_, p), _)| p.from.is_some())
        .flat_map(|((me, p), best)| {
            best.iter().flatten().map(|(closing, w)| {
                let p = Push {
                    load: 0.,
                    closing: *closing,
                    inverse: Some(*w),
                    far: true,
                    ..*p
                };
                (*me, p)
            })
        })
        .collect();
    out.extend(far);
    out.sort_by_key(|p| p.0);
}
/// The largest load that two sides of a piece push against each other with, N: as measured, and as
/// it would be if this step stopped everything that is closing on the piece.
fn pinch(pushes: &[Push]) -> (f64, f64) {
    let (mut measured, mut coming) = (0f64, 0f64);
    for (i, a) in pushes.iter().enumerate() {
        let side = |sign: f64| -> f64 {
            pushes
                .iter()
                .map(|p| p.load * (sign * p.into.dot(&a.into)).max(0.))
                .sum()
        };
        measured = measured.max(side(1.).min(side(-1.)));
        for b in &pushes[i + 1..] {
            let (Some(wa), Some(wb)) = (a.inverse, b.inverse) else {
                continue;
            };
            let closing = a.closing + b.closing;
            let clear = if a.far || b.far { CLOSING } else { 0. };
            if a.into.dot(&b.into) < -OPPOSED && closing > clear && wa + wb > 0. {
                coming = coming.max(closing / (wa + wb) / H);
            }
        }
    }
    (measured, coming)
}

impl Soften {
    /// None when no piece of the season can deform.
    pub(super) fn new(s: &Season) -> Option<Box<Self>> {
        if s.soft_pieces != Some(true) {
            return None;
        }
        let built: Vec<_> = s
            .pieces()
            .filter_map(|p| body(p).ok().map(|b| (p, b)))
            .collect();
        let substeps = built.iter().map(|(_, (n, _))| *n).max()?;
        let kinds = built
            .into_iter()
            .filter_map(|(p, (n, b))| {
                // Every soft piece takes the same substeps, so a kind that needs fewer is built
                // again for the shorter one.
                let b = if n == substeps {
                    b
                } else {
                    let soft = p.soft.as_ref()?;
                    let (shape, tube) = (p.shape.as_ref(), p.tube.as_ref());
                    let h = H / substeps as f64;
                    Arc::new(Body::light(shape, tube, p.radius, p.mass, soft, h).ok()?)
                };
                Some(Kind::new(p, substeps, b))
            })
            .collect();
        Some(Box::new(Self {
            substeps,
            kinds,
            pieces: vec![],
            soft: vec![],
            solids: vec![],
            pulls: vec![],
            pushed: vec![],
            felt: vec![],
        }))
    }
    pub(super) fn add(&mut self, id: RigidBodyHandle, p: &Piece) {
        let Some(kind) = self.kinds.iter().position(|k| k.id == p.id) else {
            return;
        };
        let at = slot(id);
        if self.pieces.len() <= at {
            self.pieces.resize(at + 1, None);
        }
        self.pieces[at] = Some((id, kind, 0));
    }
    pub(super) fn remove(&mut self, id: RigidBodyHandle) {
        if let Some(p) = self.pieces.get_mut(slot(id)) {
            *p = None;
        }
        self.soft.retain(|s| s.handle != id);
        self.pulls.retain(|p| p.0 != id);
        self.felt.retain(|p| p.0 != slot(id));
    }
    pub(super) fn deformed(&self) -> impl Iterator<Item = (RigidBodyHandle, [f32; 9])> + '_ {
        self.soft.iter().map(|s| {
            let m = &s.matrix;
            let row = |r: usize| [0, 1, 2].map(|c| m[(r, c)] as f32);
            let ([a, b, c], [d, e, f], [g, h, i]) = (row(0), row(1), row(2));
            (s.handle, [a, b, c, d, e, f, g, h, i])
        })
    }
    fn is_soft(&self, id: RigidBodyHandle) -> bool {
        self.soft.iter().any(|s| s.handle == id)
    }

    /// Every push on every piece that is rigid now, by piece, from the contacts Rapier holds. Pieces
    /// that cannot deform are in it too: they pass on what pushes them. Left out are pieces with a
    /// single push, which is most of them, lying on the floor: nothing can be squeezed by that, nor
    /// can it pass on anything but the push of its one neighbour back to it.
    fn pushes(&self, w: &Physics, crowd: &mut Option<Crowd>) -> Vec<(usize, Push)> {
        let mut coming = vec![];
        self.ahead(w, crowd, &mut coming);
        let mut count: Vec<u8> = vec![];
        let mut add = |at: usize, n: usize| {
            if count.len() <= at {
                count.resize(at + 1, 0);
            }
            count[at] = count[at].saturating_add(n.min(2) as u8);
        };
        for (at, _) in &self.felt {
            add(*at, 2);
        }
        for (at, p) in &coming {
            add(*at, 2);
            p.from.iter().for_each(|k| add(*k, 2));
        }
        let mut pairs = vec![];
        for pair in w
            .narrow
            .contact_pairs()
            .filter(|p| p.has_any_active_contact)
        {
            // A piece taken off the field since the last step is still in the list.
            let (Some(one), Some(two)) = (
                w.colliders.get(pair.collider1),
                w.colliders.get(pair.collider2),
            ) else {
                continue;
            };
            let ends = [one, two];
            let pushed = ends.map(|c| c.parent().filter(|b| is_piece(c) && !self.is_soft(*b)));
            if pushed == [None; 2] {
                continue;
            }
            let faces = (pair.manifolds.iter())
                .filter(|m| !m.data.solver_contacts.is_empty())
                .count();
            pushed.iter().flatten().for_each(|b| add(slot(*b), faces));
            pairs.push((pair, ends, pushed));
        }
        let mut out = self.felt.clone();
        for (pair, ends, pushed) in pairs {
            let bodies = ends.map(|c| c.parent());
            for (me, other, sign) in [(0, 1, -1.), (1, 0, 1.)] {
                if pushed[me].is_none_or(|b| count[slot(b)] < 2) {
                    continue;
                }
                let body = bodies[other].map(|b| &w.bodies[b]);
                let from = is_piece(ends[other]).then(|| slot(bodies[other].unwrap()));
                // What a soft piece pushes with is in `felt`. Rapier still shows the last push from
                // before it turned soft.
                if bodies[other].is_some_and(|b| self.is_soft(b)) {
                    continue;
                }
                let inverse = (!is_piece(ends[other])).then(|| {
                    body.filter(|b| b.is_dynamic())
                        .map_or(0., |b| 1. / f64::from(b.mass()))
                });
                for m in &pair.manifolds {
                    let into = v(&m.data.normal) * sign;
                    let load: f32 = m.points.iter().map(|p| p.data.impulse).sum();
                    let gap = (m.data.solver_contacts.iter())
                        .map(|c| f64::from(c.dist.max(0.)))
                        .fold(f64::INFINITY, f64::min);
                    let closing = m
                        .data
                        .solver_contacts
                        .iter()
                        .map(|c| {
                            let speed =
                                body.map_or(V3::zeros(), |b| v(&b.velocity_at_point(&c.point)));
                            speed.dot(&into) - f64::from(c.dist.max(0.)) / H
                        })
                        .fold(f64::NEG_INFINITY, f64::max);
                    if closing.is_finite() {
                        out.push((
                            slot(bodies[me].unwrap()),
                            Push {
                                into,
                                load: f64::from(load) / H,
                                closing,
                                inverse,
                                from,
                                gap,
                                far: false,
                            },
                        ));
                    }
                }
            }
        }
        out.extend(coming);
        out.sort_by_key(|p| p.0);
        through(&mut out);
        out
    }
    /// Adds what a fast robot is about to do in this step: the pieces it reaches, and what those have
    /// next to them. Rapier only lists what already touches, and by the time it does both sides are
    /// centimetres into the piece.
    fn ahead(&self, w: &Physics, crowd: &mut Option<Crowd>, out: &mut Vec<(usize, Push)>) {
        let size = |c: &Collider| c.shape().compute_local_bounding_sphere();
        let mut queue: Vec<(RigidBodyHandle, f64)> = vec![];
        let pieces: Vec<_> = (w.colliders.iter())
            .filter(|(_, c)| is_piece(c))
            .filter_map(|(_, c)| Some((c.parent()?, size(c).transform_by(c.position()))))
            .filter(|(b, _)| !self.is_soft(*b))
            .collect();
        for (id, c) in w.colliders.iter() {
            let Some(body) = c.parent().filter(|_| !is_piece(c)) else {
                continue;
            };
            let speed = f64::from(w.bodies[body].linvel().norm());
            if speed < CLOSING {
                continue;
            }
            let ball = size(c).transform_by(c.position());
            for (piece, around) in &pieces {
                let far = (around.center - ball.center).norm();
                if far < ball.radius + around.radius + (speed * H) as f32
                    && self.meets(w, *piece, id, speed * H, out)
                {
                    match queue.iter_mut().find(|q| q.0 == *piece) {
                        Some(q) => q.1 = q.1.max(speed * H),
                        None => queue.push((*piece, speed * H)),
                    }
                }
            }
        }
        if queue.is_empty() {
            return;
        }
        let crowd = crowd.get_or_insert_with(|| Crowd::new(w));
        let mut next = 0;
        let first = queue.len();
        while next < queue.len().min(first + MOST) {
            let (piece, reach) = queue[next];
            next += 1;
            let own = w.bodies[piece].colliders()[0];
            let bounds = w.colliders[own].compute_aabb().loosened(reach as f32);
            for (id, _) in crowd.near(&bounds) {
                let c = &w.colliders[id];
                let robot = c.user_data == 0 && c.parent().is_some();
                if id == own || robot || !passes(&w.colliders[own], c) {
                    continue;
                }
                let beside = c.parent().filter(|_| is_piece(c));
                if self.meets(w, piece, id, reach, out) {
                    if let Some(other) = beside.filter(|b| !self.is_soft(*b)) {
                        if !queue.iter().any(|q| q.0 == other) {
                            queue.push((other, reach));
                        }
                    }
                }
            }
        }
    }
    /// Whether a piece and a collider are within `reach`, and if they do not touch yet, a push on the
    /// piece for that.
    fn meets(
        &self,
        w: &Physics,
        piece: RigidBodyHandle,
        other: ColliderHandle,
        reach: f64,
        out: &mut Vec<(usize, Push)>,
    ) -> bool {
        let (own, c) = (
            &w.colliders[w.bodies[piece].colliders()[0]],
            &w.colliders[other],
        );
        let near = rapier3d::parry::query::contact(
            own.position(),
            own.shape(),
            c.position(),
            c.shape(),
            reach as f32,
        );
        let Ok(Some(near)) = near else {
            return false;
        };
        if near.dist > 0. {
            let body = c.parent().map(|b| &w.bodies[b]);
            let into = v(&near.normal2);
            let speed = body.map_or(V3::zeros(), |b| v(&b.velocity_at_point(&near.point2)));
            let gap = f64::from(near.dist);
            let from = c.parent().filter(|_| is_piece(c)).map(slot);
            out.push((
                slot(piece),
                Push {
                    into,
                    load: 0.,
                    closing: speed.dot(&into) - gap / H,
                    inverse: from.is_none().then(|| {
                        body.filter(|b| b.is_dynamic())
                            .map_or(0., |b| 1. / f64::from(b.mass()))
                    }),
                    from,
                    gap,
                    far: false,
                },
            ));
        }
        true
    }
    /// Turns the hardest squeezed pieces soft, as many as there is room for.
    fn choose(&mut self, w: &mut Physics, crowd: &mut Option<Crowd>) {
        let mut wanted = vec![];
        let pushes = self.pushes(w, crowd);
        for group in pushes.chunk_by(|a, b| a.0 == b.0) {
            let at = group[0].0;
            let Some((handle, kind, pressed)) = self.pieces.get_mut(at).and_then(Option::as_mut)
            else {
                continue;
            };
            let enter = self.kinds[*kind].enter;
            let group: Vec<Push> = group.iter().map(|p| p.1).collect();
            let (measured, coming) = pinch(&group);
            *pressed = if measured > enter { *pressed + 1 } else { 0 };
            // What is about to happen is a guess, so it has to be clear.
            if *pressed >= LASTING || coming > 2. * enter {
                *pressed = 0;
                wanted.push((measured.max(coming) / enter, *handle, *kind));
            }
        }
        wanted.sort_by(|a, b| b.0.total_cmp(&a.0).then(slot(a.1).cmp(&slot(b.1))));
        let most = MOST * SUBSTEPS[0] / self.substeps;
        wanted.truncate(most.saturating_sub(self.soft.len()));
        for (_, handle, kind) in wanted {
            self.soften(w, handle, kind);
        }
    }
    /// Puts a soft body where the rigid one is, moving as it does.
    fn soften(&mut self, w: &mut Physics, handle: RigidBodyHandle, kind: usize) {
        let b = &mut w.bodies[handle];
        let mut body = (*self.kinds[kind].body).clone();
        let turn = turned(b.rotation());
        let centre = v(b.translation()) + turn * body.mesh.centre;
        let speed = v(&b.velocity_at_point(&Point3::from(f(&centre))));
        body.place(centre, turn, speed, v(b.angvel()));
        let damping = [b.linear_damping(), b.angular_damping()].map(f64::from);
        // The stand-in is told where to go every step; nothing else may move it.
        b.set_linear_damping(0.);
        b.set_angular_damping(0.);
        b.set_gravity_scale(0., true);
        let told = (*b.linvel(), *b.angvel());
        let own = b.colliders()[0];
        w.colliders[own].set_solver_groups(InteractionGroups::none());
        self.soft.push(Soft {
            handle,
            kind,
            body,
            calm: 0,
            told,
            damping,
            pushes: vec![],
            matrix: turn.to_rotation_matrix().into_inner(),
        });
    }
    fn mover(
        w: &Physics,
        pulls: &[(RigidBodyHandle, Twist)],
        id: Option<RigidBodyHandle>,
    ) -> Mover {
        let mut m = Mover::still(id);
        let Some(b) = id.map(|id| &w.bodies[id]) else {
            return m;
        };
        m.turn = turned(b.rotation());
        m.at = middle(b);
        m.origin = m.turn.inverse() * (v(b.translation()) - m.at);
        if b.is_dynamic() {
            m.velocity = v(b.linvel());
            m.spin = v(b.angvel());
            m.inverse = 1. / f64::from(b.mass());
            m.inertia = lightness(b);
            m.pull = pulls
                .iter()
                .find(|p| Some(p.0) == id)
                .map_or(m.pull, |p| p.1);
        } else if b.is_kinematic() {
            // Its destination is already set for this step.
            let next = b.next_position();
            m.velocity = v(&(next.translation.vector - b.translation())) / H;
            m.spin = (turned(&next.rotation) * m.turn.inverse()).scaled_axis() / H;
        }
        m
    }
    fn solid(&mut self, w: &Physics, id: ColliderHandle) -> Arc<[Part]> {
        let at = id.into_raw_parts().0 as usize;
        if self.solids.len() <= at {
            self.solids.resize_with(at + 1, || None);
        }
        let c = &w.colliders[id];
        let pose = match c.position_wrt_parent() {
            Some(p) => *p,
            None => *c.position(),
        };
        // A moving part of a robot changes its place on the body, so it is kept with its pose.
        if let Some((_, _, p)) = (self.solids[at].as_ref()).filter(|s| s.0 == id && s.1 == pose) {
            return p.clone();
        }
        let mut out = vec![];
        parts(c.shape(), &pose, &mut out);
        if c.user_data == 0 && c.parent().is_none() {
            out.iter_mut().for_each(close);
        }
        let out: Arc<[Part]> = out.into();
        self.solids[at] = Some((id, pose, out.clone()));
        out
    }
    /// Lists the parts and surface points that could meet during this step.
    fn look(&mut self, w: &Physics, crowd: &Crowd) -> (Vec<Mover>, Vec<Near>) {
        let mut movers = vec![Self::mover(w, &self.pulls, None)];
        let mut near: Vec<Near> = vec![];
        let mut around = vec![];
        for (id, b) in &crowd.all {
            let c = &w.colliders[*id];
            let body = c.parent();
            if body.is_some_and(|b| self.is_soft(b)) {
                continue;
            }
            let sweep = body.map_or(0., |id| {
                let body = &w.bodies[id];
                let (velocity, spin) = if body.is_dynamic() {
                    (v(body.linvel()), v(body.angvel()))
                } else {
                    let m = Self::mover(w, &self.pulls, Some(id));
                    (m.velocity, m.spin)
                };
                let from = b.center().coords - f(&middle(body));
                let arm = (b.half_extents().norm() + from.norm()) as f64;
                H * (velocity.norm() + spin.norm() * arm + 20. * H)
            });
            around.push((*id, c, v(&b.mins.coords), v(&b.maxs.coords), sweep));
        }
        let mut places: Vec<Option<usize>> = vec![None; around.len()];
        for k in 0..self.soft.len() {
            let s = &self.soft[k];
            let own = &w.colliders[w.bodies[s.handle].colliders()[0]];
            let n = s.body.mesh.ties.len();
            let points: Vec<V3> = (0..n).map(|i| s.body.point(i)).collect();
            let fast = s.body.v.iter().map(|v| v.norm()).fold(0., f64::max);
            let ahead = MARGIN + H * (fast + 10. * H);
            let (low, high) = points.iter().fold(
                (V3::repeat(f64::INFINITY), V3::repeat(f64::NEG_INFINITY)),
                |(l, h), q| (l.inf(q), h.sup(q)),
            );
            let (middle, reach) = ((low + high) / 2., (high - low).norm() / 2.);
            let mut found = vec![];
            for (i, (id, c, from, to, sweep)) in around.iter().enumerate() {
                let r = ahead + sweep;
                if (0..3).any(|a| low[a] - r > to[a] || high[a] + r < from[a]) || !passes(own, c) {
                    continue;
                }
                found.push((i, *id, mix(own, c), r, c.parent().is_none()));
            }
            for (i, id, friction, r, fixed) in found {
                let solid = self.solid(w, id);
                let mover = if fixed {
                    0
                } else {
                    *places[i].get_or_insert_with(|| {
                        // Several colliders can ride one body.
                        let body = around[i].1.parent();
                        movers
                            .iter()
                            .position(|m| m.handle == body)
                            .unwrap_or_else(|| {
                                movers.push(Self::mover(w, &self.pulls, body));
                                movers.len() - 1
                            })
                    })
                };
                let m = &movers[mover];
                let base = m.turn.to_rotation_matrix().into_inner();
                let from = m.at + m.turn * m.origin;
                for (p, part) in solid.iter().enumerate() {
                    let (turn, at) = (base * part.turn, from + base * part.at);
                    let local = |q: &V3| turn.tr_mul(&(q - at));
                    if (middle - at).norm() > reach + part.reach + r
                        || part.form.gap(&local(&middle)).0 > reach + r
                    {
                        continue;
                    }
                    let mut deep = 0f64;
                    let points: Vec<u32> = (0..n as u32)
                        .filter(|i| {
                            let gap = part.form.gap(&local(&points[*i as usize])).0;
                            deep = deep.max(-gap);
                            gap < r
                        })
                        .collect();
                    if !points.is_empty() {
                        near.push(Near {
                            soft: k,
                            mover,
                            parts: solid.clone(),
                            part: p,
                            friction,
                            clear: vec![0; points.len()],
                            points,
                            overlap: deep,
                            total: 0.,
                            into: V3::zeros(),
                            now: (0., V3::zeros(), V3::zeros()),
                            piece: is_piece(around[i].1)
                                .then(|| slot(around[i].1.parent().unwrap())),
                        });
                    }
                }
            }
        }
        (movers, near)
    }
    /// What the movers touch besides soft pieces, and what that touches, a few contacts deep.
    fn rests(&self, w: &Physics, crowd: &Crowd, movers: &mut Vec<Mover>) -> Vec<Rest> {
        let mut out = vec![];
        let fast = movers.iter().map(|m| m.velocity.norm()).fold(0., f64::max);
        let reach = (MARGIN + H * fast) as f32;
        let mut depth = vec![0; movers.len()];
        let mut me = 1;
        while me < movers.len() {
            let body = movers[me].handle.filter(|_| movers[me].inverse > 0.);
            for own in body.iter().flat_map(|b| w.bodies[*b].colliders()) {
                let mut place = |c: &Collider| -> Option<usize> {
                    let Some(b) = c.parent() else {
                        return Some(0);
                    };
                    let it = match movers.iter().position(|m| m.handle == Some(b)) {
                        Some(k) => k,
                        None if self.is_soft(b) || depth[me] == BEHIND => return None,
                        None => {
                            movers.push(Self::mover(w, &self.pulls, Some(b)));
                            depth.push(depth[me] + 1);
                            movers.len() - 1
                        }
                    };
                    // Listed already, from the other end.
                    (it > me || movers[it].inverse == 0.).then_some(it)
                };
                let mut seen = vec![];
                for pair in w.narrow.contact_pairs_with(*own) {
                    let first = pair.collider1 == *own;
                    let other = if first {
                        pair.collider2
                    } else {
                        pair.collider1
                    };
                    let Some(c) = (w.colliders.get(other)).filter(|_| pair.has_any_active_contact)
                    else {
                        continue;
                    };
                    seen.push(other);
                    let Some(it) = place(c) else {
                        continue;
                    };
                    for m in &pair.manifolds {
                        let points = &m.data.solver_contacts;
                        if points.is_empty() {
                            continue;
                        }
                        let at: V3 = points.iter().map(|p| v(&p.point.coords)).sum();
                        let gap = points.iter().map(|p| p.dist).fold(f32::INFINITY, f32::min);
                        out.push(Rest {
                            ends: [it, me],
                            at: at / points.len() as f64,
                            into: v(&m.data.normal) * if first { -1. } else { 1. },
                            gap: gap.max(0.).into(),
                        });
                    }
                }
                // A light piece can also be driven into something it does not touch yet.
                let c = &w.colliders[*own];
                if !is_piece(c) {
                    continue;
                }
                let bounds = c.compute_aabb().loosened(reach);
                for (id, _) in crowd.near(&bounds) {
                    if id == *own || seen.contains(&id) || !passes(c, &w.colliders[id]) {
                        continue;
                    }
                    let other = &w.colliders[id];
                    let near = rapier3d::parry::query::contact(
                        c.position(),
                        c.shape(),
                        other.position(),
                        other.shape(),
                        reach,
                    );
                    let Some(near) = near.ok().flatten() else {
                        continue;
                    };
                    if let Some(it) = place(other) {
                        out.push(Rest {
                            ends: [it, me],
                            at: v(&near.point2.coords),
                            into: v(&near.normal2),
                            gap: near.dist.max(0.).into(),
                        });
                    }
                }
            }
            me += 1;
        }
        out
    }
    /// Soft pieces close enough to touch each other this step, both ways round.
    fn pairs(&self, w: &Physics) -> Vec<Pair> {
        let mut out = vec![];
        let at: Vec<(V3, f64)> = (0..self.soft.len())
            .map(|k| {
                let c = self.soft[k].body.momentum();
                (c.0, c.1.norm() / self.soft[k].body.mesh.total)
            })
            .collect();
        let own = |k: usize| &w.colliders[w.bodies[self.soft[k].handle].colliders()[0]];
        for a in 0..self.soft.len() {
            for b in a + 1..self.soft.len() {
                let reach = BULGE * (self.soft[a].body.mesh.reach + self.soft[b].body.mesh.reach);
                if (at[a].0 - at[b].0).norm() < reach + MARGIN + H * (at[a].1 + at[b].1) {
                    let friction = mix(own(a), own(b));
                    out.extend([(a, b), (b, a)].map(|(one, two)| Pair {
                        one,
                        two,
                        friction,
                        points: vec![],
                        into: V3::zeros(),
                        total: 0.,
                        now: (0., V3::zeros(), V3::zeros()),
                        overlap: 0.,
                    }));
                }
            }
        }
        out
    }
    /// `search` for every pair. In a heap this is the largest single cost of a step, and each
    /// pair is searched on its own: it reads the pieces and writes only itself. So the pairs
    /// are shared out over a few threads, and the result is the same to the bit as one after
    /// the other, whatever the number of threads.
    fn search_all(&self, skins: &[Skin], pairs: &mut [Pair], span: f64) -> Vec<f64> {
        let threads = workers(pairs.len());
        if threads < 2 {
            return (pairs.iter_mut())
                .map(|p| self.search(skins, p, span))
                .collect();
        }
        let size = pairs.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let mut chunks = pairs.chunks_mut(size);
            let first = chunks.next();
            let rest: Vec<_> = chunks
                .map(|chunk| {
                    scope.spawn(move || -> Vec<f64> {
                        (chunk.iter_mut())
                            .map(|p| self.search(skins, p, span))
                            .collect()
                    })
                })
                .collect();
            let mut out: Vec<f64> = (first.into_iter().flatten())
                .map(|p| self.search(skins, p, span))
                .collect();
            for h in rest {
                out.extend(h.join().expect("a search does not panic"));
            }
            out
        })
    }
    /// Lists the points of one soft piece that could touch another over the next `span` seconds,
    /// each with the nearest surface point of that one. Returns how far the deepest is inside.
    fn search(&self, skins: &[Skin], pair: &mut Pair, span: f64) -> f64 {
        let (one, two) = (&self.soft[pair.one].body, &self.soft[pair.two].body);
        let kind = &self.kinds[self.soft[pair.two].kind];
        let (ca, cb) = (self.centre(pair.one), self.centre(pair.two));
        // Speeds count from the motion they share, or a pile on the move would match everything.
        let share = (one.momentum().1 + two.momentum().1) / (one.mesh.total + two.mesh.total);
        let fast = |b: &Body| b.v.iter().map(|v| (v - share).norm()).fold(0., f64::max);
        let most = fast(one) + fast(two);
        let soon = MARGIN + span * most;
        let near = |skin: &Skin, to: &V3, reach: f64| -> Vec<(u32, V3)> {
            (skin.at.iter().enumerate())
                .filter(|(_, p)| (**p - to).norm_squared() < reach * reach)
                .map(|(i, p)| (i as u32, *p))
                .collect()
        };
        let theirs = &skins[pair.two];
        let mut around = near(theirs, &ca, BULGE * one.mesh.reach + soon + kind.coarse);
        // In order along an axis across the way between the two, so that the nearest is found
        // without looking at them all.
        let axis = (cb - ca).iamin();
        around.sort_unstable_by(|a, b| a.1[axis].total_cmp(&b.1[axis]).then(a.0.cmp(&b.0)));
        // A convex piece begins at its first point along the way to it. What stays well before
        // that cannot touch it.
        let way = (cb - ca).try_normalize(1e-9).unwrap_or_else(V3::z);
        let first = match kind.core > 0. {
            true => (around.iter().map(|q| q.1.dot(&way))).fold(f64::INFINITY, f64::min),
            false => f64::NEG_INFINITY,
        };
        let first = first - 2. * (MARGIN + 1.25 * span * most);
        let reach = kind.coarse + THROUGH * two.mesh.thickness;
        pair.points.clear();
        let mut deep = 0f64;
        for (i, p) in near(&skins[pair.one], &cb, BULGE * two.mesh.reach + soon) {
            if p.dot(&way) < first {
                continue;
            }
            let (mut j, mut away) = (0, reach * reach);
            let middle = around.partition_point(|q| q.1[axis] < p[axis]);
            let (below, above) = around.split_at(middle);
            let mut look = |(k, q): &(u32, V3)| {
                if (q[axis] - p[axis]).powi(2) > away {
                    return false;
                }
                let d = (q - p).norm_squared();
                if d < away || d == away && *k < j {
                    (j, away) = (*k, d);
                }
                true
            };
            above.iter().all(&mut look);
            below.iter().rev().all(&mut look);
            // A point on a face can be `coarse` from every surface point around it.
            if away < reach * reach {
                // What closes now counts in full, and any other motion might turn this way.
                let (own, out) = (&skins[pair.one].speed[i as usize], &theirs.out[j as usize]);
                let closing = (theirs.speed[j as usize] - own).dot(out).max(0.);
                let soon = MARGIN + span * (closing + 0.25 * most);
                // A convex piece is all behind the plane at each point of its skin.
                let ahead = (p - theirs.at[j as usize]).dot(out);
                if kind.core > 0. && ahead > 1.3 * soon + 1e-3 {
                    continue;
                }
                let fan = &kind.fans[j as usize];
                let foot = Foot::on(two, |i| theirs.at[i as usize], fan, &p);
                let gap = (p - foot.spot).dot(&foot.face);
                if gap < soon {
                    deep = deep.max(-gap);
                    pair.points.push(Close {
                        point: i,
                        near: j,
                        at: foot.at,
                        face: foot.face,
                    });
                }
            }
        }
        deep.min(THROUGH * two.mesh.thickness)
    }
    /// Contacts between the points of one soft piece and the skin of another.
    fn meet(
        &self,
        skins: &[Vec<V3>],
        pair: &Pair,
        k: usize,
        h: f64,
        left: f64,
        rows: &mut Vec<Row>,
    ) {
        let (one, two) = (&self.soft[pair.one].body, &self.soft[pair.two].body);
        let kind = &self.kinds[self.soft[pair.two].kind];
        let kept = kept(pair.overlap, left);
        let (mine, theirs) = (&skins[pair.one], &skins[pair.two]);
        for c in &pair.points {
            let i = c.point as usize;
            let p = mine[i];
            // Most points listed are still on their way, which the last spot is enough to tell.
            let spot: V3 = (c.at.iter()).map(|(k, w)| theirs[*k as usize] * *w).sum();
            if (p - spot).dot(&c.face) > MARGIN / 2. + 2. * h * (one.speed(i) - two.v[0]).norm() {
                continue;
            }
            let fan = &kind.fans[c.near as usize];
            let foot = Foot::on(two, |i| theirs[i as usize], fan, &p);
            let gap = (p - foot.spot).dot(&foot.face);
            let speed: V3 = one.speed(i)
                - foot
                    .at
                    .iter()
                    .map(|(k, w)| two.speed(*k as usize) * *w)
                    .sum::<V3>();
            if gap + kept > 2. * h * speed.norm() + 1e-4 || gap < -THROUGH * two.mesh.thickness {
                continue;
            }
            let kept = remaining_overlap(gap, kept, speed.dot(&foot.face), h);
            let weight = one.mobility(i) + two.mobility_of(&foot.at);
            rows.push(Row {
                soft: pair.one,
                point: i,
                on: On::Soft(k, foot.at),
                at: p,
                normal: foot.face,
                gap: gap + kept,
                kept,
                friction: pair.friction,
                slip_weight: 1. / weight,
                weight,
                push: 0.,
                slip: V3::zeros(),
            });
        }
    }
    fn centre(&self, k: usize) -> V3 {
        let b = &self.soft[k].body;
        b.x.iter()
            .zip(&b.mesh.mass)
            .map(|(x, m)| x * *m)
            .sum::<V3>()
            / b.mesh.total
    }

    pub(super) fn prepare(&mut self, w: &mut Physics) {
        let mut crowd = None;
        self.choose(w, &mut crowd);
        self.felt.clear();
        self.pushed.clear();
        if self.soft.is_empty() {
            self.pulls.clear();
            return;
        }
        for s in &mut self.soft {
            let b = &w.bodies[s.handle];
            // An intake may have knocked it since.
            let nudge = (v(&(b.linvel() - s.told.0)), v(&(b.angvel() - s.told.1)));
            let (centre, linear, spin) = s.body.motion();
            let slow = |d: f64| 1. / (1. + H * d) - 1.;
            let dv = nudge.0 + linear * slow(s.damping[0]);
            let dw = nudge.1 + spin * slow(s.damping[1]);
            for (x, v) in s.body.x.iter().zip(&mut s.body.v) {
                *v += dv + dw.cross(&(x - centre));
            }
        }
        let crowd = crowd.unwrap_or_else(|| Crowd::new(w));
        let (mut movers, mut near) = self.look(w, &crowd);
        let close = movers.len();
        let mut rests = self.rests(w, &crowd, &mut movers);
        let mut pairs = self.pairs(w);
        let h = H / self.substeps as f64;
        let mut rows = vec![];
        for k in 0..self.substeps {
            let left = 1. - (k + 1) as f64 / self.substeps as f64;
            if k % SEARCH == 0 {
                let skins: Vec<Skin> = match pairs.is_empty() {
                    true => vec![],
                    false => self.soft.iter().map(|s| Skin::new(&s.body)).collect(),
                };
                let deep = self.search_all(&skins, &mut pairs, h * SEARCH as f64);
                if k == 0 {
                    for (p, deep) in pairs.iter_mut().zip(deep) {
                        p.overlap = deep;
                    }
                }
            }
            self.substep(
                left,
                &mut movers,
                &mut near,
                &mut pairs,
                &mut rests,
                &mut rows,
            );
        }
        self.settle(w, &movers, close, &near, &pairs);
    }
    fn substep(
        &mut self,
        left: f64,
        movers: &mut Vec<Mover>,
        near: &mut [Near],
        pairs: &mut [Pair],
        rests: &mut [Rest],
        rows: &mut Vec<Row>,
    ) {
        let h = H / self.substeps as f64;
        for m in movers.iter_mut() {
            m.velocity += m.pull.0 * h;
            m.spin += m.pull.1 * h;
            m.at += m.velocity * h;
            m.turn = Turn::from_scaled_axis(m.spin * h) * m.turn;
            m.gained = (V3::zeros(), V3::zeros());
        }
        for s in &mut self.soft {
            s.body.advance(&GRAVITY);
        }
        rows.clear();
        for (k, n) in near.iter_mut().enumerate() {
            n.now = (0., V3::zeros(), V3::zeros());
            let (m, part) = (&movers[n.mover], &n.parts[n.part]);
            let base = m.turn.to_rotation_matrix().into_inner();
            let turn = base * part.turn;
            let at = m.at + base * (m.origin + part.at);
            let body = &self.soft[n.soft].body;
            let kept = kept(n.overlap, left);
            // Only a convex piece is sure to have its middle inside.
            let middle = (self.kinds[self.soft[n.soft].kind].core > 0.).then(|| body.momentum().0);
            let thin = part.form.thin();
            let start = middle.map(|m| turn.tr_mul(&(m - at)));
            for (&i, clear) in n.points.iter().zip(&mut n.clear) {
                let p = body.point(i as usize);
                let local = turn.tr_mul(&(p - at));
                let speed = body.speed(i as usize) - m.speed(&p);
                let soon = 2. * h * speed.norm() + 1e-4;
                // A robot from CAD has dozens of parts with dozens of planes each, and nearly every
                // point is well clear of nearly every part. One plane is enough to show that.
                let inner;
                let line = match &start {
                    _ if !thin => None,
                    None => {
                        inner = turn.tr_mul(&(body.inside(i as usize) - at));
                        Some(&inner)
                    }
                    start => start.as_ref(),
                };
                let out = part.form.beyond(*clear, &local, line);
                if out >= 0. && out + kept > soon {
                    continue;
                }
                let (mut gap, mut normal) = part.form.gap(&local);
                let from = match middle {
                    Some(m) if gap < 0. || thin => Some(m),
                    None if gap >= 0. && thin => Some(body.inside(i as usize)),
                    _ => None,
                };
                let passed = from.and_then(|m| part.form.between(&local, &turn.tr_mul(&(m - at))));
                if gap < 0. {
                    let before = local - turn.tr_mul(&speed) * h;
                    (gap, normal) = match passed {
                        Some(way) if part.form.gap(&before).0 < 0. => way,
                        _ => part.form.back(&local, &before),
                    };
                } else if let Some(way) = passed {
                    (gap, normal) = way;
                } else if gap + kept > soon {
                    *clear = part.form.clearest(&local, line);
                    continue;
                }
                let normal = turn * normal;
                let kept = remaining_overlap(gap, kept, speed.dot(&normal), h);
                let own = body.mobility(i as usize);
                let weight = own + m.mobility(&p, &normal);
                rows.push(Row {
                    soft: n.soft,
                    point: i as usize,
                    on: On::Mover(n.mover, k),
                    at: p,
                    normal,
                    gap: gap + kept,
                    kept,
                    friction: n.friction,
                    slip_weight: 1. / (own + m.inverse),
                    weight,
                    push: 0.,
                    slip: V3::zeros(),
                });
            }
        }
        // Where the surfaces of the pieces that may touch another are now.
        let mut skins = vec![vec![]; self.soft.len()];
        for p in pairs.iter().filter(|p| !p.points.is_empty()) {
            for k in [p.one, p.two] {
                let body = &self.soft[k].body;
                if skins[k].is_empty() {
                    skins[k] = (0..body.mesh.ties.len()).map(|i| body.point(i)).collect();
                }
            }
        }
        for (k, p) in pairs.iter_mut().enumerate() {
            p.now = (0., V3::zeros(), V3::zeros());
            self.meet(&skins, p, k, h, left, rows);
        }
        let count = rows.len();
        for pass in 0..PASSES {
            for k in 0..count {
                let k = if pass % 2 == 0 { k } else { count - 1 - k };
                self.solve(&mut rows[k], h, movers, pairs);
            }
            // A tube, or a piece of several parts, may be hollow in the middle, so its own skin
            // says when it is solid.
            for s in &mut self.soft {
                if self.kinds[s.kind].core == 0. {
                    s.body.keep_open(1. - SOLID);
                }
            }
        }
        for r in rows.iter().filter(|r| r.push > 0.) {
            match r.on {
                On::Mover(_, k) => {
                    let n = &mut near[k];
                    n.total += r.push;
                    n.into += r.normal * r.push;
                    n.now.0 += r.push;
                    // On the surface itself, not where the point is.
                    n.now.1 += (r.at - r.normal * (r.gap - r.kept)) * r.push;
                    n.now.2 += r.normal * r.push;
                }
                On::Soft(k, _) => {
                    let p = &mut pairs[k];
                    p.total += r.push;
                    p.into += r.normal * r.push;
                    p.now.0 += r.push;
                    p.now.1 += r.at * r.push;
                    p.now.2 += r.normal * r.push;
                }
            }
        }
        self.stop(h, movers, near, pairs, rests);
        for s in &mut self.soft {
            s.body.settle();
        }
        for m in movers.iter_mut() {
            m.at += m.gained.0 * h;
            m.turn = Turn::from_scaled_axis(m.gained.1 * h) * m.turn;
        }
        for r in rests {
            let [a, b] = r.ends.map(|k| movers[k].speed(&r.at));
            r.gap = (r.gap - h * (a - b).dot(&r.into)).max(0.);
        }
    }
    /// One contact: the push that keeps the point outside, then friction within its limit.
    fn solve(&mut self, r: &mut Row, h: f64, movers: &mut [Mover], pairs: &[Pair]) {
        let moved = |soft: &[Soft], movers: &[Mover], at: &V3| -> V3 {
            soft[r.soft].body.moved(r.point)
                - match &r.on {
                    On::Mover(m, _) => {
                        let m = &movers[*m];
                        m.gained.0 + m.gained.1.cross(&(at - m.at))
                    }
                    On::Soft(b, feet) => feet
                        .iter()
                        .map(|(k, w)| soft[pairs[*b].two].body.moved(*k as usize) * *w)
                        .sum(),
                }
        };
        let speed = |soft: &[Soft], movers: &[Mover]| -> V3 {
            soft[r.soft].body.speed(r.point)
                - match &r.on {
                    On::Mover(m, _) => movers[*m].speed(&r.at),
                    On::Soft(b, feet) => feet
                        .iter()
                        .map(|(k, w)| soft[pairs[*b].two].body.speed(*k as usize) * *w)
                        .sum(),
                }
        };
        let give = |soft: &mut [Soft], movers: &mut [Mover], j: V3| {
            soft[r.soft].body.push(r.point, &j);
            match &r.on {
                On::Mover(m, _) => movers[*m].push(&r.at, &-j),
                On::Soft(b, feet) => {
                    for (k, w) in feet {
                        soft[pairs[*b].two].body.push(*k as usize, &(j * -*w));
                    }
                }
            }
        };
        let gap =
            r.gap + h * moved(&self.soft, movers, &r.at).dot(&r.normal) - h * r.weight * r.push;
        let next = push_out(gap, r.weight, h, None);
        if next == 0. && r.push == 0. {
            return;
        }
        give(&mut self.soft, movers, r.normal * (next - r.push));
        r.push = next;
        let sliding = speed(&self.soft, movers);
        let sliding = sliding - r.normal * sliding.dot(&r.normal);
        let want = cap(r.slip - sliding * r.slip_weight, r.friction * next);
        give(&mut self.soft, movers, want - r.slip);
        r.slip = want;
    }
    /// What pushes on each mover and soft piece in this substep. Soft pieces count on from the
    /// movers.
    fn sides(
        &self,
        movers: usize,
        near: &[Near],
        pairs: &[Pair],
        rests: &[Rest],
    ) -> Vec<Vec<Side>> {
        let mut out: Vec<Vec<Side>> = vec![vec![]; movers + self.soft.len()];
        // `into` counts for the second.
        let mut add = |[a, b]: [usize; 2], at: V3, into: V3, gap: f64| {
            for (on, who, into) in [(b, a, into), (a, b, -into)] {
                out[on].push(Side { who, at, into, gap });
            }
        };
        for n in near.iter().filter(|n| n.now.0 > 0.) {
            if let Some(into) = n.now.2.try_normalize(1e-12) {
                add([n.mover, movers + n.soft], n.now.1 / n.now.0, into, 0.);
            }
        }
        // The two halves of a contact, the points of each piece on the other, are one side.
        for p in pairs.chunks(2) {
            let ((a, at, into), (b, other, back)) = (p[0].now, p[1].now);
            if let Some(into) = (into - back).try_normalize(1e-12) {
                let ends = [p[0].two, p[0].one].map(|k| movers + k);
                add(ends, (at + other) / (a + b), into, 0.);
            }
        }
        for r in rests {
            add(r.ends, r.at, r.into, r.gap);
        }
        out
    }
    /// How much closer the two sides may still come before the piece between them is solid.
    fn room(&self, k: usize, a: &Side, b: &Side) -> f64 {
        let along = (a.into - b.into).normalize();
        let body = &self.soft[k].body;
        let flat = body.turn().inverse() * along;
        let (low, high) = (body.mesh.skin.iter())
            .map(|p| p.dot(&flat))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| {
                (l.min(d), h.max(d))
            });
        (b.at - a.at).dot(&along) - (1. - SOLID) * (high - low)
    }
    /// A piece squashed to `SOLID` is a hard puck: the things on either side of it stop closing.
    /// The stop acts between those two directly, since a few hundred grams of soft body cannot
    /// carry the blow of a whole robot in one substep. For the same reason a row of soft pieces
    /// also stops the two things at its ends.
    fn stop(
        &mut self,
        h: f64,
        movers: &mut Vec<Mover>,
        near: &[Near],
        pairs: &[Pair],
        rests: &[Rest],
    ) {
        let count = movers.len();
        let sides = self.sides(count, near, pairs, rests);
        let mut holds: Vec<Hold> = (rests.iter())
            .map(|r| Hold {
                ends: r.ends,
                at: [r.at; 2],
                along: r.into,
                allowed: r.gap / h,
                push: 0.,
            })
            .collect();
        let mut hold = |a: &Side, b: &Side, room: f64| {
            let along = a.into - b.into;
            if a.who != b.who && along.norm() > 0. {
                holds.push(Hold {
                    ends: [a.who, b.who],
                    at: [a.at, b.at],
                    along: along.normalize(),
                    allowed: (room / (EASE * h)).max(0.),
                    push: 0.,
                });
            }
        };
        for (k, own) in sides[count..].iter().enumerate() {
            for (i, a) in own.iter().enumerate() {
                for b in own[i + 1..].iter().filter(|b| faces(a, b)) {
                    hold(a, b, self.room(k, a, b));
                }
                if a.who >= count {
                    continue;
                }
                // Straight on through the pieces behind this one to whatever backs them.
                let (mut at, mut from, mut room) = (count + k, *a, 0.);
                for step in 0..2 * ROW {
                    let Some(next) = (sides[at].iter())
                        .filter(|b| b.who != from.who && faces(&from, b))
                        .min_by(|x, y| {
                            let square = |s: &Side| s.into.dot(&from.into);
                            square(x).total_cmp(&square(y))
                        })
                    else {
                        break;
                    };
                    room += match at.checked_sub(count) {
                        Some(k) => self.room(k, &from, next).max(0.),
                        None => next.gap,
                    };
                    if next.who < count {
                        if step > 0 && faces(a, next) {
                            hold(a, next, room);
                        }
                        if movers[next.who].inverse == 0. {
                            break;
                        }
                    }
                    // Seen from the next one, this one pushes the other way.
                    from = Side {
                        who: at,
                        into: -next.into,
                        ..*next
                    };
                    at = next.who;
                }
            }
        }
        // Nor does anything get past the solid middle of a piece from one side.
        for (k, own) in sides[count..].iter().enumerate() {
            let (core, at) = (self.kinds[self.soft[k].kind].core, self.centre(k));
            for a in own.iter().filter(|a| core > 0. && a.who < count) {
                let room = (at - a.at).dot(&a.into) - core;
                holds.push(Hold {
                    ends: [a.who, count + k],
                    at: [a.at, at],
                    along: a.into,
                    allowed: (room / (EASE * h)).max(-0.5),
                    push: 0.,
                });
            }
        }
        // Contacts between two skins lose their sense once one is deep inside the other, so the
        // middles of two pieces are kept apart as well.
        for p in pairs.chunks(2) {
            let [a, b] = [p[0].one, p[0].two];
            let cores = [a, b].map(|k| self.kinds[self.soft[k].kind].core);
            let at = [a, b].map(|k| self.centre(k));
            let apart = at[1] - at[0];
            let room = apart.norm() - cores[0] - cores[1];
            if cores[0] * cores[1] > 0. && room < cores[0] {
                holds.push(Hold {
                    ends: [count + a, count + b],
                    at,
                    along: apart.try_normalize(1e-9).unwrap_or_else(V3::z),
                    // Out again gently.
                    allowed: (room / (EASE * h)).max(-0.5),
                    push: 0.,
                });
            }
        }
        if holds.is_empty() {
            return;
        }
        // For this a soft piece is one lump.
        for s in &self.soft {
            let (at, velocity, spin) = s.body.motion();
            movers.push(Mover {
                velocity,
                spin,
                at,
                inverse: 1. / s.body.mesh.total,
                inertia: (s.body.inertia(&at).try_inverse()).unwrap_or_else(M3::zeros),
                ..Mover::still(None)
            });
        }
        // Nothing is moved while the pushes are worked out, so what each does is found once.
        let mut holds: Vec<_> = (holds.into_iter())
            .filter_map(|k| {
                let end = |i: usize| End::new(&movers[k.ends[i]], k.ends[i], &k.at[i], &k.along);
                let ends = [end(0), end(1)];
                let give = |e: &End| e.inverse + e.lever.dot(&e.turn);
                let weight = give(&ends[0]) + give(&ends[1]);
                (weight > 0.).then_some((k, ends, weight))
            })
            .collect();
        for _ in 0..ROUNDS {
            let mut changed = false;
            for (k, ends, weight) in &mut holds {
                let closing = ends[0].speed(movers, &k.along) - ends[1].speed(movers, &k.along);
                let over = closing - k.allowed;
                if over <= 0. && k.push == 0. {
                    continue;
                }
                let next = (k.push + over / *weight).max(0.);
                let j = next - k.push;
                changed |= j != 0. && over.abs() > 1e-3;
                k.push = next;
                for (e, j) in ends.iter().zip([-j, j]) {
                    let m = &mut movers[e.who];
                    m.velocity += k.along * (e.inverse * j);
                    m.spin += e.turn * j;
                }
            }
            if !changed {
                break;
            }
        }
        for (k, ends, _) in holds.iter().filter(|h| h.0.push > 0.) {
            for (e, j) in ends.iter().zip([-k.push, k.push]) {
                let m = &mut movers[e.who];
                if e.inverse > 0. {
                    m.given.0 += k.along * j;
                    m.given.1 += e.lever * j;
                    m.gained.0 += k.along * (e.inverse * j);
                    m.gained.1 += e.turn * j;
                }
            }
        }
        for (s, lump) in self.soft.iter_mut().zip(movers.drain(count..)) {
            let (dv, dw) = lump.gained;
            if dv != V3::zeros() || dw != V3::zeros() {
                for (x, v) in s.body.x.iter().zip(&mut s.body.v) {
                    *v += dv + dw.cross(&(x - lump.at));
                }
            }
        }
    }
    /// Hands the results to the rigid bodies: a force for the step on whatever was pushed, and a
    /// speed that carries each stand-in to where its soft body is.
    fn settle(
        &mut self,
        w: &mut Physics,
        movers: &[Mover],
        close: usize,
        near: &[Near],
        pairs: &[Pair],
    ) {
        for (k, m) in movers.iter().enumerate().filter(|(_, m)| m.inverse > 0.) {
            let id = m.handle.unwrap();
            if m.given.0 == V3::zeros() && m.given.1 == V3::zeros() {
                // A piece beside a soft one may have just lost what it was lying on.
                if k < close {
                    w.bodies[id].wake_up(false);
                }
                continue;
            }
            let b = &mut w.bodies[id];
            self.pushed
                .push((id, (v(b.linvel()), v(b.angvel())), m.given));
            b.add_force(f(&(m.given.0 / H)), true);
            b.add_torque(f(&(m.given.1 / H)), true);
        }
        for s in &mut self.soft {
            s.pushes.clear();
        }
        let push = |into: V3, load: f64| Push {
            into,
            load: load / H,
            closing: f64::NEG_INFINITY,
            inverse: None,
            from: None,
            gap: 0.,
            far: false,
        };
        for n in near.iter().filter(|n| n.total > 0.) {
            let Some(into) = n.into.try_normalize(1e-12) else {
                continue;
            };
            self.soft[n.soft].pushes.push(push(into, n.total));
            if let Some(at) = n.piece {
                self.felt.push((at, push(-into, n.total)));
            }
        }
        for p in pairs {
            if let Some(into) = p.into.try_normalize(1e-12) {
                self.soft[p.one].pushes.push(push(into, p.total));
                self.soft[p.two].pushes.push(push(-into, p.total));
            }
        }
        for s in &mut self.soft {
            let b = &mut w.bodies[s.handle];
            let fit = s.body.fit();
            s.matrix = fit.affine;
            let centre = v(&b.local_center_of_mass().coords);
            let goal = fit.centre + fit.rotation * (centre - s.body.mesh.centre);
            let from = middle(b);
            let turn = fit.rotation * turned(b.rotation()).inverse();
            b.set_linvel(f(&((goal - from) / H)), true);
            b.set_angvel(f(&(turn.scaled_axis() / H)), true);
        }
    }

    pub(super) fn finish(&mut self, w: &mut Physics) {
        self.pulls.clear();
        for (id, (linear, spin), (push, twist)) in self.pushed.drain(..) {
            let b = &mut w.bodies[id];
            b.reset_forces(false);
            b.reset_torques(false);
            let inertia = lightness(b);
            let pull = (v(b.linvel()) - linear - push / f64::from(b.mass())) / H;
            let turn = (v(b.angvel()) - spin - inertia * twist) / H;
            // A crash lasts one step and says nothing about the next.
            self.pulls.push((id, (cap(pull, 20.), cap(turn, 60.))));
        }
        for s in &mut self.soft {
            let kind = &self.kinds[s.kind];
            let b = &mut w.bodies[s.handle];
            let turn = *s.body.turn();
            let (centre, linear, spin) = s.body.motion();
            // Rapier has carried it to the soft body's pose, right to rounding. What is left is made
            // up in the next step, which starts from where the stand-in is.
            let middle = turn * (v(&b.local_center_of_mass().coords) - s.body.mesh.centre);
            b.set_linvel(f(&(linear + spin.cross(&middle))), true);
            b.set_angvel(f(&spin), true);
            s.told = (*b.linvel(), *b.angvel());
            let inside: f64 = (s.body.x.iter().zip(&s.body.v).zip(&s.body.mesh.mass))
                .map(|((x, v), m)| (v - linear - spin.cross(&(x - centre))).norm_squared() * m / 2.)
                .sum();
            let calm = pinch(&s.pushes).0 < RELEASE * kind.enter
                && inside < kind.little
                && s.body.strain() < kind.straight;
            s.calm = if calm { s.calm + 1 } else { 0 };
            if s.calm >= CALM {
                b.set_linear_damping(s.damping[0] as f32);
                b.set_angular_damping(s.damping[1] as f32);
                b.set_gravity_scale(1., true);
                let own = b.colliders()[0];
                w.colliders[own].set_solver_groups(InteractionGroups::all());
            }
        }
        self.soft.retain(|s| s.calm < CALM);
    }
}

#[cfg(test)]
mod tests;
