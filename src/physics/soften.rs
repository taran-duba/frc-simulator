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
/// The load that counts is at least this many times the weight of the piece: lying on something
/// is not being squeezed.
const WEIGHTS: f64 = 4.;
/// Steps a measured pinch must last, so that one piece knocking another into the floor does not
/// count, and steps a soft piece must stay relaxed.
const LASTING: u8 = 2;
const CALM: u8 = 5;
/// Two pushes oppose each other when the cosine between them is below minus this.
const OPPOSED: f64 = 0.5;
/// Squash at which the piece is solid: whatever holds it stops closing.
const SOLID: f64 = 0.55;
/// Substeps the last of the way there is spread over.
const EASE: f64 = 4.;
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
    /// Elastic energy and motion inside it below which it has relaxed, J.
    little: f64,
    /// Rest triangles around each surface point, and how far a point on the surface can be from
    /// all of them.
    fans: Vec<Vec<u32>>,
    coarse: f64,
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
/// Two soft pieces that could meet: points of `one` against the skin of `two`.
struct Pair {
    one: usize,
    two: usize,
    friction: f64,
    points: Vec<Close>,
    into: V3,
    total: f64,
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
    solids: Vec<Option<(ColliderHandle, Arc<[Part]>)>>,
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
            if a.into.dot(&b.into) < -OPPOSED && closing > 0. && wa + wb > 0. {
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

    /// Every push on every piece that can deform, by piece, from the contacts Rapier holds.
    fn pushes(&self, w: &Physics) -> Vec<(usize, Push)> {
        let mut out = self.felt.clone();
        let known = |b: Option<RigidBodyHandle>| {
            b.and_then(|b| self.pieces.get(slot(b))?.filter(|p| p.0 == b))
                .is_some_and(|p| !self.is_soft(p.0))
        };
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
            let bodies = ends.map(|c| c.parent());
            for (me, other, sign) in [(0, 1, -1.), (1, 0, 1.)] {
                if !known(bodies[me]) {
                    continue;
                }
                let body = bodies[other].map(|b| &w.bodies[b]);
                let inverse = (ends[other].user_data != PIECE).then(|| {
                    body.filter(|b| b.is_dynamic())
                        .map_or(0., |b| 1. / f64::from(b.mass()))
                });
                for m in &pair.manifolds {
                    let into = v(&m.data.normal) * sign;
                    let load: f32 = m.points.iter().map(|p| p.data.impulse).sum();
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
                            },
                        ));
                    }
                }
            }
        }
        out.sort_by_key(|p| p.0);
        out
    }
    /// Turns the hardest squeezed pieces soft, as many as there is room for.
    fn choose(&mut self, w: &mut Physics) {
        let mut wanted = vec![];
        let pushes = self.pushes(w);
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
        let still = (V3::zeros(), V3::zeros());
        let mut m = Mover {
            handle: id,
            at: V3::zeros(),
            origin: V3::zeros(),
            turn: Turn::identity(),
            velocity: V3::zeros(),
            spin: V3::zeros(),
            inverse: 0.,
            inertia: M3::zeros(),
            pull: still,
            given: still,
            gained: still,
        };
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
                .map_or(still, |p| p.1);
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
        if let Some((_, p)) = self.solids[at].as_ref().filter(|s| s.0 == id) {
            return p.clone();
        }
        let c = &w.colliders[id];
        let pose = match c.position_wrt_parent() {
            Some(p) => *p,
            None => *c.position(),
        };
        let mut out = vec![];
        parts(c.shape(), &pose, &mut out);
        if c.user_data == 0 && c.parent().is_none() {
            out.iter_mut().for_each(close);
        }
        let out: Arc<[Part]> = out.into();
        self.solids[at] = Some((id, out.clone()));
        out
    }
    /// Lists the parts and surface points that could meet during this step.
    fn look(&mut self, w: &Physics) -> (Vec<Mover>, Vec<Near>) {
        let mut movers = vec![Self::mover(w, &self.pulls, None)];
        let mut near: Vec<Near> = vec![];
        let mut around = vec![];
        for (id, c) in w.colliders.iter() {
            let body = c.parent();
            if body.is_some_and(|b| self.is_soft(b)) {
                continue;
            }
            let b = c.compute_aabb();
            let m = body.map(|b| Self::mover(w, &self.pulls, Some(b)));
            let sweep = m.as_ref().map_or(0., |m| {
                let arm = (b.half_extents().norm() + (b.center().coords - f(&m.at)).norm()) as f64;
                H * (m.velocity.norm() + m.spin.norm() * arm + 20. * H)
            });
            around.push((id, c, v(&b.mins.coords), v(&b.maxs.coords), sweep, m));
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
            for (i, (id, c, from, to, sweep, _)) in around.iter().enumerate() {
                let r = ahead + sweep;
                if (0..3).any(|a| low[a] - r > to[a] || high[a] + r < from[a]) {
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
                                movers.push(around[i].5.take().unwrap());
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
                            points,
                            overlap: deep,
                            total: 0.,
                            into: V3::zeros(),
                            now: (0., V3::zeros(), V3::zeros()),
                            piece: (around[i].1.user_data == PIECE)
                                .then(|| slot(around[i].1.parent().unwrap())),
                        });
                    }
                }
            }
        }
        (movers, near)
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
                    }));
                }
            }
        }
        out
    }
    /// Lists the points of one soft piece that could touch another over the next `span` seconds,
    /// each with the nearest surface point of that one.
    fn search(&self, pair: &mut Pair, span: f64) {
        let (one, two) = (&self.soft[pair.one].body, &self.soft[pair.two].body);
        let kind = &self.kinds[self.soft[pair.two].kind];
        let (ca, cb) = (self.centre(pair.one), self.centre(pair.two));
        // Speeds count from the motion they share, or a pile on the move would match everything.
        let share = (one.momentum().1 + two.momentum().1) / (one.mesh.total + two.mesh.total);
        let fast = |b: &Body| b.v.iter().map(|v| (v - share).norm()).fold(0., f64::max);
        let soon = MARGIN + span * (fast(one) + fast(two));
        let near = |body: &Body, to: &V3, reach: f64| -> Vec<(u32, V3)> {
            (0..body.mesh.ties.len())
                .map(|i| (i as u32, body.point(i)))
                .filter(|(_, p)| (p - to).norm_squared() < reach * reach)
                .collect()
        };
        let theirs = near(two, &ca, BULGE * one.mesh.reach + soon + kind.coarse);
        let reach = kind.coarse + THROUGH * two.mesh.thickness;
        pair.points.clear();
        for (i, p) in near(one, &cb, BULGE * two.mesh.reach + soon) {
            let (j, away) = theirs
                .iter()
                .map(|(j, q)| (*j, (q - p).norm_squared()))
                .fold((0, f64::INFINITY), |x, y| if y.1 < x.1 { y } else { x });
            // A point on a face can be `coarse` from every surface point around it.
            if away < reach * reach {
                let foot = Foot::new(two, &kind.fans[j as usize], &p);
                if (p - foot.spot).dot(&foot.face) < soon {
                    pair.points.push(Close {
                        point: i,
                        near: j,
                        at: foot.at,
                        face: foot.face,
                    });
                }
            }
        }
    }
    /// Contacts between the points of one soft piece and the skin of another.
    fn meet(&self, pair: &Pair, k: usize, h: f64, rows: &mut Vec<Row>) {
        let (one, two) = (&self.soft[pair.one].body, &self.soft[pair.two].body);
        let kind = &self.kinds[self.soft[pair.two].kind];
        for c in &pair.points {
            let i = c.point as usize;
            let p = one.point(i);
            // Most points listed are still on their way, which the last spot is enough to tell.
            let spot: V3 = (c.at.iter())
                .map(|(k, w)| two.point(*k as usize) * *w)
                .sum();
            if (p - spot).dot(&c.face) > MARGIN / 2. + 2. * h * (one.speed(i) - two.v[0]).norm() {
                continue;
            }
            let foot = Foot::new(two, &kind.fans[c.near as usize], &p);
            let gap = (p - foot.spot).dot(&foot.face);
            let speed: V3 = one.speed(i)
                - foot
                    .at
                    .iter()
                    .map(|(k, w)| two.speed(*k as usize) * *w)
                    .sum::<V3>();
            if gap > 2. * h * speed.norm() + 1e-4 || gap < -THROUGH * two.mesh.thickness {
                continue;
            }
            let weight = one.mobility(i) + two.mobility_of(&foot.at);
            rows.push(Row {
                soft: pair.one,
                point: i,
                on: On::Soft(k, foot.at),
                at: p,
                normal: foot.face,
                gap,
                kept: 0.,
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
        self.choose(w);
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
        let (mut movers, mut near) = self.look(w);
        let mut pairs = self.pairs(w);
        let h = H / self.substeps as f64;
        let mut rows = vec![];
        for k in 0..self.substeps {
            let left = 1. - (k + 1) as f64 / self.substeps as f64;
            if k % SEARCH == 0 {
                for p in &mut pairs {
                    self.search(p, h * SEARCH as f64);
                }
            }
            self.substep(h, left, &mut movers, &mut near, &mut pairs, &mut rows);
        }
        self.settle(w, &movers, &near, &pairs);
    }
    fn substep(
        &mut self,
        h: f64,
        left: f64,
        movers: &mut [Mover],
        near: &mut [Near],
        pairs: &mut [Pair],
        rows: &mut Vec<Row>,
    ) {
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
            // The overlap at the start is taken up evenly over the step, or at the most allowed.
            let kept = (n.overlap * left).max(n.overlap - TAKEN_UP * H * (1. - left));
            for &i in &n.points {
                let p = body.point(i as usize);
                let local = turn.tr_mul(&(p - at));
                let (mut gap, mut normal) = part.form.gap(&local);
                let speed = body.speed(i as usize) - m.speed(&p);
                if gap + kept > 2. * h * speed.norm() + 1e-4 {
                    continue;
                }
                if gap < 0. {
                    let before = local - turn.tr_mul(&speed) * h;
                    (gap, normal) = part.form.back(&local, &before);
                }
                let normal = turn * normal;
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
        for (k, p) in pairs.iter().enumerate() {
            self.meet(p, k, h, rows);
        }
        let count = rows.len();
        for pass in 0..PASSES {
            for k in 0..count {
                let k = if pass % 2 == 0 { k } else { count - 1 - k };
                self.solve(&mut rows[k], h, movers, pairs);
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
                    pairs[k].into += r.normal * r.push;
                    pairs[k].total += r.push;
                }
            }
        }
        self.stop(h, movers, near);
        for s in &mut self.soft {
            s.body.settle();
        }
        for m in movers.iter_mut() {
            m.at += m.gained.0 * h;
            m.turn = Turn::from_scaled_axis(m.gained.1 * h) * m.turn;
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
    /// A piece squashed to `SOLID` is a hard puck: the things on either side of it stop closing.
    /// The stop acts between those two directly, since a few hundred grams of soft body cannot
    /// carry the blow of a whole robot in one substep.
    fn stop(&self, h: f64, movers: &mut [Mover], near: &[Near]) {
        for group in near.chunk_by(|a, b| a.soft == b.soft) {
            for (i, a) in group.iter().enumerate().filter(|(_, n)| n.now.0 > 0.) {
                for b in group[i + 1..].iter().filter(|n| n.now.0 > 0.) {
                    if a.mover == b.mover {
                        continue;
                    }
                    let (na, nb) = (a.now.2.normalize(), b.now.2.normalize());
                    if na.dot(&nb) > -0.7 {
                        continue;
                    }
                    let along = (na - nb).normalize();
                    let (pa, pb) = (a.now.1 / a.now.0, b.now.1 / b.now.0);
                    let body = &self.soft[a.soft].body;
                    let flat = body.turn().inverse() * along;
                    let (low, high) = body
                        .mesh
                        .skin
                        .iter()
                        .map(|p| p.dot(&flat))
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| {
                            (l.min(d), h.max(d))
                        });
                    let room = (pb - pa).dot(&along) - (1. - SOLID) * (high - low);
                    let (one, two) = (&movers[a.mover], &movers[b.mover]);
                    let closing = (one.speed(&pa) - two.speed(&pb)).dot(&along);
                    let weight = one.mobility(&pa, &along) + two.mobility(&pb, &along);
                    // Past the limit it is let back out gently.
                    let allowed = (room / (EASE * h)).max(-0.5);
                    if closing > allowed && weight > 0. {
                        let j = along * ((closing - allowed) / weight);
                        movers[a.mover].push(&pa, &-j);
                        movers[b.mover].push(&pb, &j);
                    }
                }
            }
        }
    }
    /// Hands the results to the rigid bodies: a force for the step on whatever was pushed, and a
    /// speed that carries each stand-in to where its soft body is.
    fn settle(&mut self, w: &mut Physics, movers: &[Mover], near: &[Near], pairs: &[Pair]) {
        for m in movers.iter().filter(|m| m.inverse > 0.) {
            let id = m.handle.unwrap();
            if m.given.0 == V3::zeros() && m.given.1 == V3::zeros() {
                // A piece beside a soft one may have just lost what it was lying on.
                w.bodies[id].wake_up(false);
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
                && s.body.elastic() + inside < kind.little;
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
