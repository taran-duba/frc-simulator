//! Runs one trial of a bench: deformable pieces against rollers, belts, walls and pivots.
//!
//! Every substep the motors and pivots are pushed by what drives them, the pieces by gravity and
//! their own stiffness, and then all contacts are solved together for the impulses that keep
//! surfaces apart and make friction hold or slip. A roller or pivot takes the opposite of every
//! impulse it gives, so a wedged piece really stops the motor. docs/BENCH_MODEL.md has the
//! equations, thresholds and measured accuracy.
use super::*;
use crate::sim::random;
use crate::soft::{cap, push_out, returned, Body, Turn, PASSES, V3};
use anyhow::Result;
use rapier3d::na::Vector2;
use std::collections::VecDeque;

mod check;
mod motor;
mod ring;
pub use check::{check, MOST_PIECES};
use motor::Drive;
use ring::{Near, Ring, RECOVERY};

pub type V2 = Vector2<f64>;
/// Substeps per 0.01 s step. Pieces are calibrated at this rate.
pub const SUBSTEPS: usize = 40;
pub(super) const GRAVITY: f64 = 9.81;
/// Substeps between searches for what each piece might touch.
const SEARCH: usize = 4;
/// Nothing is felt from the wrong side of a thin plate beyond this share of the piece.
pub(crate) const THROUGH: f64 = 0.3;

// Outcome thresholds.
/// A driven roller below this share of its free speed counts as stopped.
pub const STOPPED: f64 = 0.1;
/// A piece is held when it stays within `HELD` metres for `WAIT` steps.
pub const HELD: f64 = 0.008;
pub const WAIT: usize = 50;
/// A pivot is still when it stays within this angle for `WAIT` steps, rad.
const SWUNG: f64 = 0.02;
/// Contact this recent, in steps, still counts as touching.
const RECENT: u32 = 10;
/// How far outside the mechanism a piece must get to be lost, m, beyond its own size.
pub const AWAY: f64 = 0.3;
/// Steps a fed piece stays before it is taken away.
const LINGER: u32 = 30;

// Feed draws, one stream each, keyed by the seed and the piece number.
const ACROSS: u32 = 1;
const ALONG: u32 = 2;
const TILT: u32 = 3;
const YAW: u32 = 4;

struct Shaft {
    speed: f64,
    inertia: f64,
    drives: Vec<Drive>,
    amps: f64,
    /// Unloaded speed, rad/s. 0 when nothing drives it.
    free: f64,
    /// Turned so far, rad, now and at the end of each of the last `WAIT` / 2 steps.
    turned: f64,
    trail: VecDeque<f64>,
}
impl Shaft {
    /// Driven, but hardly turning that way, or pushed back, over the last while. A stalled roller
    /// can still shiver, so the speed at one instant says little.
    fn stopped(&self) -> bool {
        // Not the first half of the wait: the roller may have been free until the piece got there.
        let then = self.trail.front().unwrap_or(&self.turned);
        let time = self.trail.len() as f64 * f64::from(crate::DT);
        (self.turned - then) * self.free.signum() < STOPPED * self.free.abs() * time
            && self.free != 0.
    }
}
struct Arm {
    at: V2,
    limits: [f64; 2],
    inertia: f64,
    gravity: f64,
    spring: f64,
    preload: f64,
    damping: f64,
    angle: f64,
    rate: f64,
    /// `rate` before this substep's contacts.
    before: f64,
    /// Angles at the end of the last `WAIT` steps.
    trail: VecDeque<f64>,
}
struct Plate {
    from: V2,
    to: V2,
    half: f64,
    friction: f64,
    pivot: Option<usize>,
}
/// A corner or end of a wall, which can press into a piece between its surface points.
struct Tip {
    at: V2,
    half: f64,
    friction: f64,
    pivot: Option<usize>,
}
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Ring(usize),
    /// A roller, or one pulley of a belt (true: `to`), and a triangle of the piece: a flat face
    /// meets a round thing between its surface points.
    Band(usize, bool),
    Plate(usize),
    /// A tip and a triangle of the piece.
    Tip(usize),
    Side(f64),
    Floor,
}
#[derive(Clone, Copy, PartialEq)]
enum Life {
    Waiting,
    Live,
    /// Fed, still in the mechanism, until this step.
    Leaving(u32),
    Gone,
}
struct Item {
    body: Body,
    life: Life,
    outcome: Option<Outcome>,
    near: Vec<(Target, u32)>,
    /// Seen alone and unstrained at the last search: moved as a rigid body.
    free: bool,
    /// Contact history: first touch of a roller or belt (s), and the last step with one and with
    /// a wall.
    first: Option<f64>,
    ring: Option<u32>,
    wall: Option<u32>,
    centre: V3,
    /// Centres of the last `WAIT` steps.
    trail: VecDeque<V3>,
    /// When it crossed the goal line, s from the start.
    crossed: Option<f64>,
    seconds: Option<f32>,
    exit: Option<P>,
    squash: f64,
    now: f64,
}
/// One contact for one substep. The first body side is up to three surface points of a piece.
struct Row {
    piece: usize,
    /// What touches what, to find the same contact in the substep before.
    key: (usize, Option<Target>, u32, u32),
    at: [(u32, f64); 3],
    count: usize,
    /// The spot on another piece's surface, pushed the other way.
    other: Option<(usize, [(u32, f64); 3])>,
    ring: Option<usize>,
    shaft: Option<usize>,
    pivot: Option<usize>,
    normal: V3,
    /// Friction directions, in the side view and across it.
    slide: [V3; 2],
    /// Predicted distance apart before any contact impulse, m.
    gap: f64,
    layer: Option<(f64, f64)>,
    friction: f64,
    /// Velocity of the surface here per unit shaft speed and per unit pivot rate, and on its own.
    turning: V3,
    swinging: V3,
    moving: V3,
    /// Inverse masses along the normal and both friction directions.
    give: [f64; 3],
    push: f64,
    drag: [f64; 2],
    /// Along the ring's surface and across the width, for the dent.
    along: f64,
    across: f64,
}
pub struct Run {
    bench: Bench,
    seed: u32,
    h: f64,
    substeps: usize,
    tick: u32,
    count: usize,
    items: Vec<Item>,
    pairs: Vec<(usize, u32, usize, u32)>,
    /// Triangles around each surface point of the piece.
    fans: Vec<Vec<u32>>,
    /// Longest edge of its skin, m.
    coarse: f64,
    rings: Vec<Ring>,
    shafts: Vec<Shaft>,
    arms: Vec<Arm>,
    plates: Vec<Plate>,
    tips: Vec<Tip>,
    rows: Vec<Row>,
    bounds: [V2; 2],
    stored: f64,
    /// See `Run::given`.
    given: f64,
    over: bool,
}

fn v2([x, z]: P) -> V2 {
    V2::new(x.into(), z.into())
}
fn v3(p: V2) -> V3 {
    V3::new(p.x, 0., p.y)
}
fn flat(p: &V3) -> V2 {
    V2::new(p.x, p.z)
}
/// A quarter turn counter-clockwise in the side view.
fn left(p: V2) -> V2 {
    V2::new(-p.y, p.x)
}
fn swung(p: V2, at: V2, angle: f64) -> V2 {
    let (sin, cos) = angle.sin_cos();
    let r = p - at;
    at + V2::new(cos * r.x - sin * r.y, sin * r.x + cos * r.y)
}
/// The piece's surface in its own frame, and how it lies before any random tilt: a long tube lies
/// across the mechanism when it fits, else along it; everything else as in its own frame, Z up.
fn outline(b: &Bench) -> Result<(Vec<V3>, Turn)> {
    let points = crate::soft::outline(
        b.piece.shape.as_ref(),
        b.piece.tube.as_ref(),
        b.piece.radius,
    )?;
    Ok((points, resting(b)))
}
fn resting(b: &Bench) -> Turn {
    let quarter = std::f64::consts::FRAC_PI_2;
    match &b.piece.tube {
        Some(t) if t.length > 2. * b.piece.radius => {
            if t.length <= b.width {
                Turn::from_axis_angle(&V3::x_axis(), -quarter)
            } else {
                Turn::from_axis_angle(&V3::y_axis(), quarter)
            }
        }
        _ => Turn::identity(),
    }
}
/// Middle of the piece at the start, `share` (-1 to 1) of the spread along its path.
fn stand(b: &Bench, share: f64) -> V2 {
    let path = v2(b.feed.velocity)
        .try_normalize(1e-6)
        .unwrap_or_else(|| V2::new(1., 0.));
    v2(b.feed.at) + path * f64::from(b.feed.along) * share
}

impl Run {
    pub fn new(b: &Bench, seed: u32) -> Result<Self> {
        Self::with_substeps(b, seed, SUBSTEPS)
    }
    /// The same trial at another substep, to show what the substep changes.
    pub fn with_substeps(b: &Bench, seed: u32, substeps: usize) -> Result<Self> {
        check(b)?;
        Ok(Self::prepared(b, seed, &piece(b, substeps)?))
    }
    /// A trial with a body already built by `piece` for this bench. The bench must have passed
    /// `check`.
    pub fn prepared(b: &Bench, seed: u32, body: &Body) -> Self {
        let h = body.h;
        let width = f64::from(b.width);
        let pivot = |on: &Option<String>| {
            on.as_ref()
                .and_then(|on| b.pivots.iter().position(|p| p.id == *on))
        };
        let mut rings: Vec<Ring> = b
            .rollers
            .iter()
            .map(|r| Ring::roller(r, width, pivot(&r.on)))
            .collect();
        rings.extend(b.belts.iter().map(|r| Ring::belt(r, width, pivot(&r.on))));
        let shafts = shafts(b, &mut rings);
        let (mut plates, mut tips) = (vec![], vec![]);
        for w in &b.walls {
            let half = f64::from(w.thickness) / 2.;
            let friction = f64::from(w.friction);
            let pivot = pivot(&w.on);
            let n = w.points.len();
            for k in 0..if w.closed { n } else { n - 1 } {
                plates.push(Plate {
                    from: v2(w.points[k]),
                    to: v2(w.points[(k + 1) % n]),
                    half,
                    friction,
                    pivot,
                });
            }
            tips.extend(w.points.iter().map(|p| Tip {
                at: v2(*p),
                half,
                friction,
                pivot,
            }));
        }
        let arms: Vec<Arm> = b
            .pivots
            .iter()
            .map(|p| Arm {
                at: v2(p.at),
                limits: p.limits.map(f64::from),
                inertia: p.inertia.into(),
                gravity: p.gravity.into(),
                spring: p.spring.into(),
                preload: p.preload.into(),
                damping: p.damping.into(),
                angle: 0.,
                rate: 0.,
                before: 0.,
                trail: VecDeque::new(),
            })
            .collect();
        let count = b.feed.count as usize;
        let mut run = Self {
            seed,
            h,
            substeps: (f64::from(crate::DT) / h).round() as usize,
            tick: 0,
            count,
            items: (0..count)
                .map(|_| Item {
                    body: body.clone(),
                    life: Life::Waiting,
                    outcome: None,
                    near: vec![],
                    free: true,
                    first: None,
                    ring: None,
                    wall: None,
                    centre: V3::zeros(),
                    trail: Default::default(),
                    crossed: None,
                    seconds: None,
                    exit: None,
                    squash: 0.,
                    now: 0.,
                })
                .collect(),
            pairs: vec![],
            fans: {
                let mut fans = vec![vec![]; body.mesh.skin.len()];
                for (k, t) in body.mesh.triangles.iter().enumerate() {
                    t.iter().for_each(|i| fans[*i as usize].push(k as u32));
                }
                fans
            },
            coarse: (body.mesh.triangles.iter())
                .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
                .map(|(a, b)| (body.mesh.skin[a as usize] - body.mesh.skin[b as usize]).norm())
                .fold(0., f64::max),
            rings,
            shafts,
            arms,
            plates,
            tips,
            rows: vec![],
            bounds: bounds(b),
            stored: 0.,
            given: 0.,
            over: false,
            bench: b.clone(),
        };
        run.given = run.machine();
        run.enter();
        run
    }
    pub fn time(&self) -> f64 {
        f64::from(self.tick) * f64::from(crate::DT)
    }
    /// Advances 0.01 s. Does nothing once the trial is over.
    pub fn step(&mut self) {
        if self.over {
            return;
        }
        for k in 0..self.substeps {
            if k % SEARCH == 0 {
                self.search();
            }
            self.substep(k % 2 == 0);
            if k % SEARCH == SEARCH - 1 || k + 1 == self.substeps {
                let part = (k + 1) as f64 / self.substeps as f64;
                self.goal((f64::from(self.tick) + part) * f64::from(crate::DT));
            }
        }
        self.tick += 1;
        self.judge();
        self.enter();
    }
    pub fn done(&self) -> bool {
        self.over
    }

    /// Feeds pieces whose time has come, once the way in is clear.
    fn enter(&mut self) {
        let b = &self.bench;
        for k in 0..self.count {
            if self.items[k].life != Life::Waiting {
                continue;
            }
            if self.time() + 1e-6 < k as f64 * f64::from(b.feed.interval) {
                return;
            }
            let draw =
                |stream: u32| 2. * f64::from(random::unit(self.seed, stream, k as u32, 0)) - 1.;
            let mesh = &self.items[k].body.mesh;
            let at = stand(b, draw(ALONG));
            let base = resting(b);
            let tilt = f64::from(b.feed.tilt);
            let width = f64::from(b.width) / 2.;
            // A big tilt can put a corner through something that was clear when upright. Then it
            // is tilted less. If something on a pivot has swung into the way, it waits.
            let now = self.posed();
            let mut pose = None;
            for part in [1., 0.6, 0.3, 0.] {
                let turn = Turn::from_axis_angle(&V3::y_axis(), -draw(TILT) * tilt * part)
                    * Turn::from_axis_angle(&V3::z_axis(), draw(YAW) * tilt * part)
                    * base;
                let shape: Vec<V3> = mesh.skin.iter().map(|p| turn * (p + mesh.centre)).collect();
                let wide = shape.iter().map(|p| p.y.abs()).fold(0., f64::max);
                let room = (width - wide).max(0.);
                let y = draw(ACROSS) * f64::from(b.feed.across).min(room);
                let mut origin = V3::new(at.x, y, at.y);
                if b.floor.is_some() {
                    let low = shape.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
                    origin.z = origin.z.max(-low);
                }
                let world: Vec<V3> = shape.iter().map(|p| p + origin).collect();
                if wide <= width + 1e-6
                    && check::blocked(now.as_ref().unwrap_or(b), &world, check::TOUCHING).is_none()
                {
                    pose = Some((origin + turn * mesh.centre, turn));
                    break;
                }
            }
            let Some((centre, turn)) = pose else {
                return;
            };
            // Wait for the piece before to move on.
            let reach = mesh.reach;
            let taken = self.items.iter().any(|i| {
                matches!(i.life, Life::Live | Life::Leaving(_))
                    && (0..mesh.skin.len()).any(|p| (i.body.point(p) - centre).norm() < reach)
            });
            if taken {
                return;
            }
            // The floor, and whatever lies on it, comes at the robot.
            let carried = b.floor.as_ref().map_or(0., |f| f64::from(f.speed));
            let velocity = v3(v2(b.feed.velocity)) - V3::x() * carried;
            let item = &mut self.items[k];
            item.body.place(centre, turn, velocity, V3::zeros());
            item.centre = centre;
            item.life = Life::Live;
            self.given += item.carries();
        }
    }

    /// The bench with everything on a pivot where it stands now. None without pivots.
    fn posed(&self) -> Option<Bench> {
        if self.arms.is_empty() {
            return None;
        }
        let mut b = self.bench.clone();
        let arms: Vec<(String, V2, f64)> = (b.pivots.iter().zip(&self.arms))
            .map(|(p, a)| (p.id.clone(), a.at, a.angle))
            .collect();
        let swing = |on: &Option<String>, p: &mut P| {
            if let Some((_, at, angle)) = arms.iter().find(|a| Some(&a.0) == on.as_ref()) {
                let q = swung(v2(*p), *at, *angle);
                *p = [q.x as f32, q.y as f32];
            }
        };
        b.rollers
            .iter_mut()
            .for_each(|r| swing(&r.on, &mut r.center));
        for r in &mut b.belts {
            swing(&r.on, &mut r.from);
            swing(&r.on, &mut r.to);
        }
        for w in &mut b.walls {
            w.points.iter_mut().for_each(|p| swing(&w.on, p));
        }
        Some(b)
    }

    /// Lists every surface point that could touch something before the next search.
    fn search(&mut self) {
        let span = self.h * SEARCH as f64;
        let half = f64::from(self.bench.width) / 2.;
        let swing = |pivot: Option<usize>, p: V2| {
            pivot.map_or((p, 0.), |k| {
                let a = &self.arms[k];
                (swung(p, a.at, a.angle), a.rate.abs() * (p - a.at).norm())
            })
        };
        self.pairs.clear();
        let mut points: Vec<Vec<V3>> = vec![];
        for item in &mut self.items {
            item.near.clear();
            if !matches!(item.life, Life::Live | Life::Leaving(_)) {
                points.push(vec![]);
                continue;
            }
            // Often enough that a piece shot between wheels in under a step is still seen.
            item.look();
            let mesh = item.body.mesh.clone();
            let p: Vec<V3> = (0..mesh.skin.len()).map(|i| item.body.point(i)).collect();
            let fast = item.body.v.iter().map(|v| v.norm()).fold(0., f64::max);
            let margin = 0.004 + span * fast;
            let (low, high) = p.iter().fold(
                (V3::repeat(f64::INFINITY), V3::repeat(f64::NEG_INFINITY)),
                |(l, h), q| (l.inf(q), h.sup(q)),
            );
            let clear = |a: V2, b: V2, r: f64| {
                a.x.max(b.x) + r < low.x
                    || a.x.min(b.x) - r > high.x
                    || a.y.max(b.y) + r < low.z
                    || a.y.min(b.y) - r > high.z
            };
            let near = &mut item.near;
            for (k, r) in self.rings.iter().enumerate() {
                let (a, va) = swing(r.pivot, r.from);
                let (b, vb) = swing(r.pivot, r.to);
                let r_all = r.radius + margin + span * va.max(vb);
                if clear(a, b, r_all) || low.y > r.span[1] || high.y < r.span[0] {
                    continue;
                }
                for (end, a) in [(false, a), (true, b)] {
                    if end && r.from == r.to {
                        continue;
                    }
                    for (i, t) in mesh.triangles.iter().enumerate() {
                        let [q, s, t] = t.map(|i| &p[i as usize]);
                        if reaches(&a, r_all, [flat(q), flat(s), flat(t)])
                            && q.y.min(s.y).min(t.y) < r.span[1]
                            && q.y.max(s.y).max(t.y) > r.span[0]
                            // Clearly facing away: `Line` would refuse it.
                            && flat(&(s - q).cross(&(t - q))).dot(&(a - flat(q))) > -1e-9
                        {
                            near.push((Target::Band(k, end), i as u32));
                        }
                    }
                }
                for (i, q) in p.iter().enumerate() {
                    if q.y >= r.span[0]
                        && q.y <= r.span[1]
                        && check::nearest(flat(q), a, b).1 < r_all
                    {
                        near.push((Target::Ring(k), i as u32));
                    }
                }
            }
            for (k, w) in self.plates.iter().enumerate() {
                let (a, va) = swing(w.pivot, w.from);
                let (b, vb) = swing(w.pivot, w.to);
                let r_all = w.half + margin + span * va.max(vb);
                if clear(a, b, r_all) {
                    continue;
                }
                for (i, q) in p.iter().enumerate() {
                    if check::nearest(flat(q), a, b).1 < r_all {
                        near.push((Target::Plate(k), i as u32));
                    }
                }
            }
            for (k, t) in self.tips.iter().enumerate() {
                let (a, va) = swing(t.pivot, t.at);
                let r_all = t.half + margin + span * va;
                if clear(a, a, r_all) {
                    continue;
                }
                for (i, t) in mesh.triangles.iter().enumerate() {
                    let [q, r, s] = t.map(|i| flat(&p[i as usize]));
                    if reaches(&a, r_all, [q, r, s]) {
                        near.push((Target::Tip(k), i as u32));
                    }
                }
            }
            for (i, q) in p.iter().enumerate() {
                if q.y.abs() > half - margin {
                    near.push((Target::Side(q.y.signum()), i as u32));
                }
                if self.bench.floor.is_some() && q.z < margin {
                    near.push((Target::Floor, i as u32));
                }
            }
            points.push(p);
        }
        for a in 0..self.items.len() {
            for b in 0..self.items.len() {
                if a == b || points[a].is_empty() || points[b].is_empty() {
                    continue;
                }
                let (ia, ib) = (&self.items[a], &self.items[b]);
                let reach = ia.body.mesh.reach;
                let margin = 0.004 + span * (ia.body.v[0] - ib.body.v[0]).norm();
                if (ia.centre - ib.centre).norm() > 2. * reach + margin + 0.02 {
                    continue;
                }
                let close = |p: &[V3], c: &V3| -> Vec<u32> {
                    (0..p.len() as u32)
                        .filter(|i| (p[*i as usize] - c).norm() < reach + margin)
                        .collect()
                };
                let (mine, theirs) = (close(&points[a], &ib.centre), close(&points[b], &ia.centre));
                let fast = |b: &Body| b.v.iter().map(|v| v.norm()).fold(0., f64::max);
                let soon = 0.004 + span * (fast(&ia.body) + fast(&ib.body));
                // A point on a face can be this far from every surface point around it.
                let reach = self.coarse + THROUGH * ia.body.mesh.thickness;
                for i in mine {
                    let p = points[a][i as usize];
                    let nearest = theirs
                        .iter()
                        .map(|j| (*j, (points[b][*j as usize] - p).norm()))
                        .fold((0, f64::INFINITY), |x, y| if y.1 < x.1 { y } else { x });
                    if nearest.1 >= reach {
                        continue;
                    }
                    // Too far outside to arrive before the next search.
                    let foot = Foot::new(&ib.body, &self.fans[nearest.0 as usize], &p);
                    if foot.away < soon || (p - foot.spot).dot(&foot.face) < 0. {
                        self.pairs.push((a, i, b, nearest.0));
                    }
                }
            }
        }
        for k in 0..self.items.len() {
            let touching = self.pairs.iter().any(|p| p.0 == k || p.2 == k);
            let item = &mut self.items[k];
            item.free = item.near.is_empty() && !touching && (item.free || item.body.relaxed());
        }
    }

    fn substep(&mut self, backward: bool) {
        let h = self.h;
        self.drive();
        let gravity = V3::new(0., 0., -GRAVITY);
        for item in &mut self.items {
            if matches!(item.life, Life::Live | Life::Leaving(_)) {
                if item.free {
                    item.body.coast(&gravity);
                } else {
                    item.body.advance(&gravity);
                }
            }
        }
        self.meet();
        for pass in 0..PASSES {
            for k in 0..self.rows.len() {
                let k = if (pass % 2 == 0) == backward {
                    self.rows.len() - 1 - k
                } else {
                    k
                };
                self.solve(k);
            }
            for a in &mut self.arms {
                a.stop(h);
            }
        }
        for item in &mut self.items {
            if matches!(item.life, Life::Live | Life::Leaving(_)) && !item.free {
                item.body.settle();
            }
        }
        for a in &mut self.arms {
            a.angle += a.rate * h;
        }
        for s in &mut self.shafts {
            s.turned += s.speed * h;
        }
        let keep = (-h / RECOVERY).exp();
        for r in &mut self.rings {
            r.angle += self.shafts[r.shaft].speed * r.gear * h;
            r.fade(keep);
            r.touched = false;
        }
        self.record();
    }
    /// Motors, springs and weight.
    fn drive(&mut self) {
        let h = self.h;
        // What each arm feels from the motors that ride on it: the torque a motor puts on its
        // roller comes back on its mount the other way round.
        let mut kick = vec![0.; self.arms.len()];
        for s in &mut self.shafts {
            let (mut torque, mut slope) = (0., 0.);
            s.amps = 0.;
            for d in &s.drives {
                let (t, amps) = d.torque(s.speed);
                if let Some(a) = d.arm.filter(|_| d.gear != 0.) {
                    kick[a] -= t / d.gear;
                }
                // Motor torque falls with speed; taking that into the step keeps a light roller
                // on a big reduction from hunting.
                let probe = 1e-3 * (1. + s.speed.abs());
                slope += ((t - d.torque(s.speed + probe).0) / probe).max(0.);
                torque += t;
                s.amps = s.amps.max(amps);
            }
            // The slope jumps at the current limit and where the losses change sign, so it is
            // bounded.
            let change = h * torque / (s.inertia + h * slope.min(1e3));
            self.given += s.inertia * change * (s.speed + change / 2.);
            s.speed += change;
        }
        for (a, kick) in self.arms.iter_mut().zip(kick) {
            let torque =
                a.gravity * a.angle.cos() + a.preload - a.spring * a.angle - a.damping * a.rate
                    + kick;
            // The motor's work on its own mount counts as put in by the motor.
            self.given += kick * a.rate * h;
            a.rate += h * torque / (a.inertia + h * a.damping + h * h * a.spring);
            a.stop(h);
            a.before = a.rate;
        }
    }

    /// Builds the contact rows from where everything is predicted to be.
    fn meet(&mut self) {
        let h = self.h;
        let last = std::mem::take(&mut self.rows);
        let mut rows = Vec::with_capacity(last.len() + 16);
        let place = |pivot: Option<usize>, p: V2| match pivot {
            Some(k) => {
                let a = &self.arms[k];
                swung(p, a.at, a.angle + a.rate * h)
            }
            None => p,
        };
        let rings: Vec<[V2; 2]> = self
            .rings
            .iter()
            .map(|r| [place(r.pivot, r.from), place(r.pivot, r.to)])
            .collect();
        let half = f64::from(self.bench.width) / 2.;
        let own = f64::from(self.bench.piece.friction);
        let mix = |other: f64| (own * other).sqrt();
        let side = mix(self.bench.side_friction.into());
        let floor = self.bench.floor.as_ref();
        // Area of each surface point that the bands of the ring at hand have taken over.
        let mut taken: Vec<f64> = vec![];
        for (k, item) in self.items.iter().enumerate() {
            if item.free || !matches!(item.life, Life::Live | Life::Leaving(_)) {
                continue;
            }
            let body = &item.body;
            let mesh = &body.mesh;
            let through = THROUGH * mesh.thickness;
            taken.resize(mesh.skin.len(), 0.);
            let mut ring_of = usize::MAX;
            for (target, i) in &item.near {
                let i = *i as usize;
                let mut row = Row::new(k, Some(*target), i as u32);
                let mut pivot = None;
                let p = match target {
                    Target::Tip(_) | Target::Band(..) => V3::zeros(),
                    _ => body.point(i),
                };
                let q = flat(&p);
                match *target {
                    Target::Band(r, end) => {
                        if ring_of != r {
                            ring_of = r;
                            taken.fill(0.);
                        }
                        let ring = &self.rings[r];
                        let axis = rings[r][usize::from(end)];
                        let toward = axis - flat(&item.centre);
                        let Some(line) = Line::new(body, axis, toward, ring.span, i) else {
                            continue;
                        };
                        (row.at, row.count) = (line.at, 3);
                        let p = row.spot(body);
                        let Near {
                            gap,
                            out,
                            arm,
                            along,
                            ..
                        } = ring.near(flat(&p), rings[r][0], rings[r][1]);
                        if gap > ROW {
                            continue;
                        }
                        row.gap = gap;
                        row.normal = v3(out);
                        row.friction = mix(ring.friction);
                        // Half the way to the triangle's ends on both sides belongs to this line
                        // and the rest to its corners, unless the contact is narrower than that: a
                        // round thing sunk by d into a flat one touches as far as sqrt(2 d r) to
                        // either side, and the mean depth there is two thirds of d.
                        let half = line.length * (line.sides[0] + line.sides[1]) / 2.;
                        for (k, w) in &line.at {
                            taken[*k as usize] += half * w;
                        }
                        let far = 2. / 3. * (2. * ring.radius * -gap.min(0.)).sqrt();
                        // Where a belt runs on straight, the depth only falls off as the face leans
                        // away from the belt.
                        let run = rings[r][usize::from(!end)] - axis;
                        let run = left(line.out).dot(&run) / run.norm().max(1e-9);
                        let reach = |k: usize, sign: f64| {
                            let lean = (1. - run * run).max(1e-12).sqrt();
                            let on = if run * sign > 0.5 {
                                -gap.min(0.) / (2. * lean)
                            } else {
                                0.
                            };
                            (line.sides[k] / 2.).min(far.max(on))
                        };
                        let wide = reach(0, -1.) + reach(1, 1.);
                        let area = (line.length * wide).max(0.05 * half);
                        row.layer = ring.layer.map(|(s, d)| (s * area, d));
                        row.turning = v3(left(arm)) * ring.gear;
                        row.ring = Some(r);
                        row.shaft = Some(ring.shaft);
                        (row.along, row.across) = (along, p.y);
                        pivot = ring.pivot;
                    }
                    Target::Ring(r) => {
                        if ring_of != r {
                            ring_of = r;
                            taken.fill(0.);
                        }
                        let ring = &self.rings[r];
                        let Near {
                            gap,
                            out,
                            arm,
                            along,
                            straight,
                        } = ring.near(q, rings[r][0], rings[r][1]);
                        if gap > ROW {
                            continue;
                        }
                        row.gap = gap;
                        row.normal = v3(out);
                        row.friction = mix(ring.friction);
                        // Finished in `weigh`, once the speed of the surface is known.
                        row.layer = ring.layer.map(|(s, d)| {
                            let all = body.facing(i, &row.normal);
                            // The same for a surface point `aside` from where the contact is
                            // deepest: half the way back there, and what is left beyond it.
                            let aside = (ring.radius + gap)
                                * out.perp(&flat(&(body.turn() * mesh.normals[i]))).abs();
                            let edge = (aside * aside - 2. * ring.radius * gap.min(0.)).sqrt();
                            let wide = aside / 2. + 2. / 3. * (edge - aside);
                            let most = if straight { all } else { all.sqrt() * wide };
                            let area = (all - taken[i]).min(most);
                            (s * area.max(0.05 * all), d)
                        });
                        row.turning = v3(left(arm)) * ring.gear;
                        row.ring = Some(r);
                        row.shaft = Some(ring.shaft);
                        (row.along, row.across) = (along, p.y);
                        pivot = ring.pivot;
                    }
                    Target::Plate(w) => {
                        let w = &self.plates[w];
                        let (foot, d) =
                            check::nearest(q, place(w.pivot, w.from), place(w.pivot, w.to));
                        let facing = flat(&(body.turn() * mesh.normals[i]));
                        let mut out = if d > 1e-9 {
                            (q - foot) / d
                        } else {
                            -facing.try_normalize(1e-9).unwrap_or_else(V2::x)
                        };
                        // A piece's surface faces the plate it touches. Where it faces away, either
                        // it is just the far side of the piece, or a hard squeeze has pushed the
                        // point through a thin plate and it has to come back.
                        let facing = out.dot(&facing);
                        if facing.abs() < 0.15 {
                            continue;
                        }
                        row.gap = d - w.half;
                        if facing > 0. {
                            let (a, b) = (place(w.pivot, w.from), place(w.pivot, w.to));
                            let across = left(b - a);
                            let middle = flat(&item.centre) - a;
                            let within = foot != a && foot != b;
                            if !within || across.dot(&(q - a)) * across.dot(&middle) > 0. {
                                continue;
                            }
                            out = -out;
                            row.gap = -d - w.half;
                        }
                        if row.gap > ROW || row.gap < -w.half - through {
                            continue;
                        }
                        row.normal = v3(out);
                        row.friction = mix(w.friction);
                        pivot = w.pivot;
                    }
                    Target::Tip(t) => {
                        let tip = &self.tips[t];
                        let at = place(tip.pivot, tip.at);
                        let toward = at - flat(&item.centre);
                        let all = [f64::NEG_INFINITY, f64::INFINITY];
                        let Some(line) = Line::new(body, at, toward, all, i) else {
                            continue;
                        };
                        (row.at, row.count) = (line.at, 3);
                        row.normal = v3(-line.out);
                        row.gap = line.out.dot(&(at - flat(&row.spot(body)))) - tip.half;
                        if row.gap < -through - tip.half {
                            continue;
                        }
                        row.friction = mix(tip.friction);
                        pivot = tip.pivot;
                    }
                    Target::Side(s) => {
                        row.gap = half - p.y * s;
                        row.normal = V3::y() * -s;
                        row.friction = side;
                    }
                    Target::Floor => {
                        let f = floor.unwrap();
                        row.gap = p.z;
                        row.normal = V3::z();
                        row.friction = mix(f.friction.into());
                        row.moving = V3::x() * -f64::from(f.speed);
                    }
                }
                if row.gap > ROW {
                    continue;
                }
                if let Some(a) = pivot {
                    row.pivot = pivot;
                    let at = if row.count == 1 { p } else { row.spot(body) };
                    row.swinging = v3(left(flat(&at) - self.arms[a].at));
                }
                rows.push(row);
            }
        }
        for (a, i, b, j) in &self.pairs {
            let (ba, bb) = (&self.items[*a].body, &self.items[*b].body);
            let mut row = Row::new(*a, None, *i);
            row.key.3 = *j;
            // Pushed along the face at the nearest spot on it: pushing on the nearest point would
            // make the two pushes a couple and turn both pieces out of nothing.
            let p = ba.point(*i as usize);
            let Foot { at, spot, face, .. } = Foot::new(bb, &self.fans[*j as usize], &p);
            // Round where the piece is round, flat where it is flat.
            let round = at.map(|(k, w)| (bb.turn() * bb.mesh.normals[k as usize], w));
            let normal = if round.iter().all(|(n, _)| n.dot(&face) > 0.9) {
                round.iter().map(|(n, w)| n * *w).sum::<V3>().normalize()
            } else {
                face
            };
            // Only a surface that faces the other one meets it.
            if (ba.turn() * ba.mesh.normals[*i as usize]).dot(&normal) > -0.2 {
                continue;
            }
            row.other = Some((*b, at));
            row.gap = (p - spot).dot(&normal);
            if row.gap > ROW || row.gap < -bb.mesh.thickness / 2. {
                continue;
            }
            row.normal = normal;
            row.friction = own;
            rows.push(row);
        }
        for row in &mut rows {
            row.weigh(h, &self.items, &self.shafts, &self.arms);
        }
        // A held piece needs nearly the same push every substep, so each contact starts from its
        // last one; three passes from nothing would leave the surface sliding. Rows come in the
        // same order every time, so the search only ever goes forward.
        let mut from = 0;
        for row in &mut rows {
            let Some(k) = last[from..].iter().position(|old| old.key == row.key) else {
                continue;
            };
            let old = &last[from + k];
            from += k + 1;
            if old.push > 0. {
                row.push = old.push * WARM;
                row.drag = old.drag.map(|d| d * WARM);
                let slide = row.slide[0] * row.drag[0] + row.slide[1] * row.drag[1];
                let j = row.normal * row.push + slide;
                apply(row, &j, &mut self.items, &mut self.shafts, &mut self.arms);
            }
        }
        self.rows = rows;
    }

    fn solve(&mut self, k: usize) {
        let h = self.h;
        let row = &mut self.rows[k];
        let body = &self.items[row.piece].body;
        let (mut moved, mut speed) = (V3::zeros(), V3::zeros());
        for (i, w) in &row.at[..row.count] {
            moved += body.moved(*i as usize) * *w;
        }
        if let Some((b, j)) = row.other {
            for (i, w) in &j {
                moved -= self.items[b].body.moved(*i as usize) * *w;
            }
        }
        if let Some(a) = row.pivot {
            moved -= row.swinging * (self.arms[a].rate - self.arms[a].before);
        }
        let gap = row.gap + h * moved.dot(&row.normal) - h * row.give[0] * row.push;
        let push = push_out(gap, row.give[0], h, row.layer);
        let normal = row.normal * (push - row.push);
        row.push = push;
        if push == 0. && row.drag == [0.; 2] {
            if normal != V3::zeros() {
                apply(
                    &self.rows[k],
                    &normal,
                    &mut self.items,
                    &mut self.shafts,
                    &mut self.arms,
                );
            }
            return;
        }
        apply(
            row,
            &normal,
            &mut self.items,
            &mut self.shafts,
            &mut self.arms,
        );
        let body = &self.items[row.piece].body;
        for (i, w) in &row.at[..row.count] {
            speed += body.speed(*i as usize) * *w;
        }
        speed -= row.moving;
        if let Some((b, j)) = row.other {
            for (i, w) in &j {
                speed -= self.items[b].body.speed(*i as usize) * *w;
            }
        }
        if let Some(s) = row.shaft {
            speed -= row.turning * self.shafts[s].speed;
        }
        if let Some(a) = row.pivot {
            speed -= row.swinging * self.arms[a].rate;
        }
        let want = [0, 1].map(|d| row.drag[d] - speed.dot(&row.slide[d]) / row.give[d + 1]);
        let want = cap(V3::new(want[0], want[1], 0.), row.friction * push);
        let change = row.slide[0] * (want.x - row.drag[0]) + row.slide[1] * (want.y - row.drag[1]);
        row.drag = [want.x, want.y];
        apply(
            row,
            &change,
            &mut self.items,
            &mut self.shafts,
            &mut self.arms,
        );
    }

    /// Dents, contact history and loads from the finished rows.
    fn record(&mut self) {
        let h = self.h;
        self.stored = 0.;
        let round = self.items[0].body.mesh.size / 2.;
        for row in &self.rows {
            if row.push <= 0. {
                continue;
            }
            if row.moving != V3::zeros() {
                let drag = row.slide[0] * row.drag[0] + row.slide[1] * row.drag[1];
                self.given += (row.normal * row.push + drag).dot(&row.moving);
            }
            for k in [Some(row.piece), row.other.map(|o| o.0)]
                .into_iter()
                .flatten()
            {
                let item = &mut self.items[k];
                match (row.ring, row.other) {
                    (Some(_), _) => {
                        item.ring = Some(self.tick);
                        if item.first.is_none() {
                            item.first = Some(self.tick as f64 * f64::from(crate::DT));
                        }
                    }
                    (None, None) => item.wall = Some(self.tick),
                    _ => {}
                }
            }
            if let (Some(r), Some((stiffness, depth))) = (row.ring, row.layer) {
                let squash = (row.push / h / stiffness).min(depth);
                self.stored += stiffness * squash * squash / 2.;
                self.rings[r].dent(row.along, row.across, squash, round);
            }
            if let Some(r) = row.ring {
                self.rings[r].touched = true;
            }
        }
        for r in &mut self.rings {
            if r.touched {
                let s = &self.shafts[r.shaft];
                r.amps = r.amps.max(s.amps);
                if s.free != 0. {
                    r.slowest = r.slowest.min((s.speed / s.free).max(0.));
                }
            }
        }
    }

    /// Goal crossings since the last look, and each piece's centre.
    fn goal(&mut self, time: f64) {
        let (from, to) = (v2(self.bench.goal.from), v2(self.bench.goal.to));
        for item in &mut self.items {
            if !matches!(item.life, Life::Live | Life::Leaving(_)) {
                continue;
            }
            let (centre, velocity, _) = item.body.motion();
            let was = flat(&item.centre);
            let now = flat(&centre);
            item.centre = centre;
            if item.life == Life::Live && crosses(was, now, from, to) {
                item.outcome = Some(Outcome::Fed);
                item.life = Life::Leaving(self.tick + LINGER);
                item.crossed = Some(time);
                item.seconds = item.first.map(|t| (time - t).max(0.) as f32);
                item.exit = Some([velocity.x as f32, velocity.z as f32]);
            }
        }
    }
    /// Decides what has become of each piece at the end of a step.
    fn judge(&mut self) {
        for s in &mut self.shafts {
            s.trail.push_back(s.turned);
            if s.trail.len() > WAIT / 2 {
                s.trail.pop_front();
            }
        }
        // Something still swinging may yet reach a piece that lies still.
        let mut moving = false;
        for a in &mut self.arms {
            a.trail.push_back(a.angle);
            if a.trail.len() > WAIT {
                a.trail.pop_front();
            }
            moving |= a.trail.iter().any(|t| (t - a.angle).abs() > SWUNG);
        }
        for item in &mut self.items {
            match item.life {
                Life::Live => {}
                Life::Leaving(until) => {
                    if self.tick >= until {
                        item.life = Life::Gone;
                        self.given -= item.carries();
                    }
                    continue;
                }
                _ => continue,
            }
            item.trail.push_back(item.centre);
            if item.trail.len() > WAIT {
                item.trail.pop_front();
            }
            let away = AWAY + item.body.mesh.reach;
            let p = flat(&item.centre);
            if p.x < self.bounds[0].x - away
                || p.y < self.bounds[0].y - away
                || p.x > self.bounds[1].x + away
                || p.y > self.bounds[1].y + away
                || !p.x.is_finite()
            {
                item.outcome = Some(if item.first.is_some() {
                    Outcome::Lost
                } else {
                    Outcome::Missed
                });
                item.life = Life::Gone;
                self.given -= item.carries();
                continue;
            }
            let held = item.trail.len() == WAIT
                && item.trail.iter().all(|q| (q - item.centre).norm() < HELD);
            moving |= !held;
        }
        // Pieces still to come may free the ones that are stuck. A piece whose way in is blocked
        // by one that is held never comes.
        let live = self.items.iter().any(|i| i.life == Life::Live);
        let due = |k: usize| k as f64 * f64::from(self.bench.feed.interval) <= self.time();
        let coming = self
            .items
            .iter()
            .enumerate()
            .any(|(k, i)| i.life == Life::Waiting && !(due(k) && live));
        self.over = !(moving || coming) || self.time() + 1e-6 >= f64::from(self.bench.seconds);
        if self.over {
            for k in 0..self.items.len() {
                if self.items[k].outcome.is_none() {
                    self.items[k].outcome = Some(self.stuck(k));
                }
            }
        }
    }
    /// Why a piece that is still in the mechanism did not get through.
    fn stuck(&self, k: usize) -> Outcome {
        let item = &self.items[k];
        let recent = |t: Option<u32>| t.is_some_and(|t| t + RECENT >= self.tick);
        if item.first.is_none() {
            return Outcome::Missed;
        }
        if !recent(item.ring) {
            // Sitting on a wall inside is stuck; on the open floor, or in the air, it got away.
            return if recent(item.wall) && self.bench.floor.is_none() {
                Outcome::Jammed
            } else {
                Outcome::Lost
            };
        }
        let stopped = item.near.iter().any(|(t, _)| match t {
            Target::Ring(r) => self.shafts[self.rings[*r].shaft].stopped(),
            _ => false,
        });
        if stopped {
            Outcome::Stalled
        } else {
            Outcome::Jammed
        }
    }

    /// When each piece that got through crossed the goal line, s from the start, in order.
    pub fn passed(&self) -> Vec<f64> {
        let mut out: Vec<f64> = self.items.iter().filter_map(|i| i.crossed).collect();
        out.sort_by(f64::total_cmp);
        out
    }
    pub fn trial(&self) -> Trial {
        let id = (self.bench.rollers.iter().map(|r| &r.id))
            .chain(self.bench.belts.iter().map(|r| &r.id));
        Trial {
            seed: self.seed,
            pieces: (0..self.count)
                .map(|k| {
                    let i = &self.items[k];
                    PieceResult {
                        outcome: i.outcome.unwrap_or_else(|| self.stuck(k)),
                        seconds: i.seconds,
                        exit: i.exit,
                        squash: i.squash as f32,
                    }
                })
                .collect(),
            loads: id
                .zip(&self.rings)
                .map(|(id, r)| RollerLoad {
                    id: id.clone(),
                    amps: r.amps as f32,
                    slowest: r.slowest as f32,
                    tread: r.deepest as f32,
                })
                .collect(),
        }
    }
    /// Surface points per piece and the triangles between them.
    pub fn shape(&self) -> Shape {
        let mesh = &self.items[0].body.mesh;
        Shape {
            nodes: mesh.skin.len(),
            triangles: mesh.triangles.clone(),
        }
    }
    /// The state to draw. `pieces` always has one entry per piece the trial feeds, in feed order;
    /// one that has not entered or has been taken away is empty.
    pub fn frame(&self) -> Frame {
        let turning = |r: &Ring, travel: bool| {
            let s = &self.shafts[r.shaft];
            let angle = if travel { r.angle * r.radius } else { r.angle };
            [angle as f32, (s.speed * r.gear) as f32, s.amps as f32]
        };
        let (rollers, belts) = self.rings.split_at(self.bench.rollers.len());
        Frame {
            time: self.time() as f32,
            pieces: self
                .items
                .iter()
                .map(|i| match i.life {
                    Life::Live | Life::Leaving(_) => (0..i.body.mesh.skin.len())
                        .flat_map(|p| {
                            let p = i.body.point(p);
                            [p.x as f32, p.y as f32, p.z as f32]
                        })
                        .collect(),
                    _ => vec![],
                })
                .collect(),
            squash: self.items.iter().map(|i| i.now as f32).collect(),
            rollers: rollers.iter().map(|r| turning(r, false)).collect(),
            belts: belts.iter().map(|r| turning(r, true)).collect(),
            treads: rollers.iter().map(Ring::outline).collect(),
            pivots: self.arms.iter().map(|a| a.angle as f32).collect(),
        }
    }
    /// What can be put to use at once, J: the motion and height of the pieces that are in the bench,
    /// and the same of shafts and pivots with their springs. What squashed pieces and treads hold is
    /// left out, so this may rise as they let go, but never above `given`.
    pub fn moving(&self) -> f64 {
        let live = |i: &&Item| matches!(i.life, Life::Live | Life::Leaving(_));
        let pieces: f64 = self.items.iter().filter(live).map(Item::carries).sum();
        pieces + self.machine()
    }
    /// Everything put into the bench so far, J: by motors and a moving floor, less what they took
    /// back, by the pieces that came in, less what those that are gone took with them, and what the
    /// shafts and pivots had at the start.
    pub fn given(&self) -> f64 {
        self.given
    }
    /// Everything stored or moving in the bench, J: pieces, shafts with their rotors, pivots with
    /// their springs, and squashed treads. Without motors or a moving floor it never grows. What a
    /// squashed piece holds is only known roughly (`Body::elastic`), so nothing is decided by this.
    pub fn energy(&self) -> f64 {
        let pieces: f64 = self
            .items
            .iter()
            .filter(|i| matches!(i.life, Life::Live | Life::Leaving(_)))
            .map(|i| {
                // Contacts have just moved the surface and the inside has yet to follow, so the
                // squash energy is read once it has.
                let mut body = i.body.clone();
                let (centre, _, _) = body.momentum();
                body.advance(&V3::zeros());
                body.kinetic() + body.elastic() + body.mesh.total * GRAVITY * centre.z
            })
            .sum();
        pieces + self.machine() + self.stored
    }
    /// Energy of shafts and pivots, J.
    fn machine(&self) -> f64 {
        let shafts: f64 = self
            .shafts
            .iter()
            .map(|s| s.inertia * s.speed * s.speed / 2.)
            .sum();
        let arms: f64 = self
            .arms
            .iter()
            .map(|a| {
                a.inertia * a.rate * a.rate / 2. + a.spring * a.angle * a.angle / 2.
                    - a.preload * a.angle
                    - a.gravity * a.angle.sin()
            })
            .sum();
        shafts + arms
    }
    /// Centre, velocity and spin (rad/s) of a piece that is in the bench.
    pub fn motion(&self, piece: usize) -> Option<(V3, V3, V3)> {
        let i = self.items.get(piece)?;
        matches!(i.life, Life::Live | Life::Leaving(_)).then(|| i.body.motion())
    }
}
/// Rows farther apart than this are not worth solving, m. A point closing faster than this per
/// substep is caught one substep later.
const ROW: f64 = 1e-4;
/// Fastest a piece is moved out of something it is already inside, m/s.
const EJECT: f64 = 1.;
/// Share of the last substep's contact impulse a contact starts from.
const WARM: f64 = 0.95;

/// The body a bench feeds, calibrated for this many substeps per step.
pub fn piece(b: &Bench, substeps: usize) -> Result<Body> {
    let p = &b.piece;
    Body::new(
        p.shape.as_ref(),
        p.tube.as_ref(),
        p.radius,
        p.mass,
        &p.soft,
        f64::from(crate::DT) / substeps as f64,
    )
}
impl Item {
    /// Motion and height, J.
    fn carries(&self) -> f64 {
        let (centre, _, _) = self.body.momentum();
        self.body.kinetic() + self.body.mesh.total * GRAVITY * centre.z
    }
    fn look(&mut self) {
        self.now = if self.free { 0. } else { self.body.squash() };
        self.squash = self.squash.max(self.now);
    }
}
impl Arm {
    /// Hard stops at both ends of travel.
    fn stop(&mut self, h: f64) {
        let next = self.angle + self.rate * h;
        if next > self.limits[1] {
            self.rate = self.rate.min((self.limits[1] - self.angle) / h);
        } else if next < self.limits[0] {
            self.rate = self.rate.max((self.limits[0] - self.angle) / h);
        }
    }
}
impl Row {
    fn new(piece: usize, target: Option<Target>, point: u32) -> Self {
        Self {
            piece,
            key: (piece, target, point, 0),
            at: [(point, 1.), (0, 0.), (0, 0.)],
            count: 1,
            other: None,
            ring: None,
            shaft: None,
            pivot: None,
            normal: V3::zeros(),
            slide: [V3::zeros(); 2],
            gap: 0.,
            layer: None,
            friction: 0.,
            turning: V3::zeros(),
            swinging: V3::zeros(),
            moving: V3::zeros(),
            give: [0.; 3],
            push: 0.,
            drag: [0.; 2],
            along: 0.,
            across: 0.,
        }
    }
    fn spot(&self, body: &Body) -> V3 {
        self.at[..self.count]
            .iter()
            .map(|(i, w)| body.point(*i as usize) * *w)
            .sum()
    }
    /// Friction directions and inverse masses.
    fn weigh(&mut self, h: f64, items: &[Item], shafts: &[Shaft], arms: &[Arm]) {
        let n = self.normal;
        let first = if n.y.abs() > 0.9 {
            V3::x()
        } else {
            V3::new(-n.z, 0., n.x).normalize()
        };
        self.slide = [first, n.cross(&first)];
        let body = &items[self.piece].body;
        let mut own = if self.count == 1 {
            body.mobility(self.at[0].0 as usize)
        } else {
            body.mobility_of(&self.at)
        };
        if let Some((b, j)) = self.other {
            own += items[b].body.mobility_of(&j);
        }
        let mut parting: f64 = self.at[..self.count]
            .iter()
            .map(|(i, w)| body.speed(*i as usize).dot(&n) * w)
            .sum();
        if let Some(a) = self.pivot {
            parting -= self.swinging.dot(&n) * arms[a].rate;
        }
        if let Some((b, j)) = &self.other {
            for (i, w) in j {
                parting -= items[*b].body.speed(*i as usize).dot(&n) * w;
            }
        }
        // What was inside a solid thing before this substep comes out at a limited speed. A corner
        // can be deep in a piece that is forced over it, or be found there by one more triangle, and
        // all of it at once would be a shove from nowhere.
        let solid = self.layer.map_or(0., |l| l.1);
        let inside = h * parting - self.gap - solid;
        self.gap += (inside - h * EJECT).max(0.);
        if let Some((stiffness, _)) = &mut self.layer {
            *stiffness *= returned(parting);
        }
        let turn = self.shaft.map_or(0., |s| 1. / shafts[s].inertia);
        let swing = self.pivot.map_or(0., |a| 1. / arms[a].inertia);
        self.give = [n, self.slide[0], self.slide[1]].map(|d| {
            own + self.turning.dot(&d).powi(2) * turn + self.swinging.dot(&d).powi(2) * swing
        });
    }
}
/// Where a line across the width meets one triangle of a piece head on: the stretch of the triangle
/// straight below the line, seen along the triangle's own normal.
struct Line {
    /// Middle of the stretch, as weights of the triangle's corners.
    at: [(u32, f64); 3],
    /// Out of the piece, in the side view.
    out: V2,
    /// Of the stretch, m, and how far the triangle goes to either side of it.
    length: f64,
    sides: [f64; 2],
}
impl Line {
    /// `span` is the part of the width the line covers. Where the line is narrower than the
    /// triangle and passes beside it, so that no surface point would feel it, the nearest edge
    /// counts.
    fn new(body: &Body, at: V2, toward: V2, span: [f64; 2], triangle: usize) -> Option<Self> {
        let t = body.mesh.triangles[triangle];
        let p = t.map(|i| body.point(i as usize));
        let [a, b, c] = p;
        let cross = (b - a).cross(&(c - a));
        let size = cross.norm();
        let out = flat(&cross) / size;
        let facing = out.norm();
        // Not the far side of the piece either.
        if !(facing >= 0.3 && out.dot(&toward) >= 0.) {
            return None;
        }
        let out = out / facing;
        let along = left(out);
        let side = p.map(|p| along.dot(&(flat(&p) - at)));
        // The two places where a cut through the triangle crosses its edges, as corner weights.
        let cut = |side: [f64; 3]| {
            let mut ends = [[0.; 3]; 2];
            let mut n = 0;
            for k in 0..3 {
                let m = (k + 1) % 3;
                if (side[k] < 0.) != (side[m] < 0.) {
                    let s = side[k] / (side[k] - side[m]);
                    (ends[n][k], ends[n][m]) = (1. - s, s);
                    n += 1;
                }
            }
            (n == 2).then_some(ends)
        };
        let spot = |w: &[f64; 3]| a * w[0] + b * w[1] + c * w[2];
        let ends = match cut(side) {
            Some([one, two]) => {
                // Only the part inside the span.
                let (y, z) = (spot(&one).y, spot(&two).y);
                let part = |edge: f64| (edge - y) / (z - y);
                let (mut s, mut e) = (0., 1.);
                if y.min(z) < span[0] || y.max(z) > span[1] {
                    if y.max(z) <= span[0] || y.min(z) >= span[1] {
                        return None;
                    }
                    let (i, o) = (part(span[0]), part(span[1]));
                    (s, e) = (i.min(o).max(0.), i.max(o).min(1.));
                }
                [s, e].map(|s| [0, 1, 2].map(|k| one[k] + (two[k] - one[k]) * s))
            }
            None => {
                if p.iter().any(|p| (span[0]..=span[1]).contains(&p.y)) {
                    return None;
                }
                let near = |level: f64| {
                    let far = |w: &[f64; 3]| (flat(&spot(w)) - at).norm();
                    cut(p.map(|p| p.y - level)).map(|[i, j]| if far(&i) < far(&j) { i } else { j })
                };
                [near(span[0])?, near(span[1])?]
            }
        };
        Some(Self {
            at: [0, 1, 2].map(|k| (t[k], (ends[0][k] + ends[1][k]) / 2.)),
            out,
            length: (spot(&ends[0]) - spot(&ends[1])).norm(),
            sides: [
                -side.iter().copied().fold(0., f64::min),
                side.iter().copied().fold(0., f64::max),
            ],
        })
    }
}
/// The spot nearest to a point on some of the triangles of a piece.
pub(crate) struct Foot {
    away: f64,
    pub(crate) at: [(u32, f64); 3],
    pub(crate) spot: V3,
    /// Out of the piece there.
    pub(crate) face: V3,
}
impl Foot {
    pub(crate) fn new(body: &Body, triangles: &[u32], p: &V3) -> Self {
        Self::on(body, |i| body.point(i as usize), triangles, p)
    }
    /// The same with the surface points already worked out.
    pub(crate) fn on(body: &Body, at: impl Fn(u32) -> V3, triangles: &[u32], p: &V3) -> Self {
        let mut best = Self {
            away: f64::INFINITY,
            at: [(0, 0.); 3],
            spot: V3::zeros(),
            face: V3::zeros(),
        };
        for k in triangles {
            let t = body.mesh.triangles[*k as usize];
            let [a, b, c] = t.map(&at);
            let (w, spot) = closest(p, [a, b, c]);
            let away = (p - spot).norm();
            if away > best.away + 1e-9 {
                continue;
            }
            let face = (b - a).cross(&(c - a)).normalize();
            // At a shared edge or corner, the face seen most squarely tells in from out.
            let square = |spot: &V3, face: &V3| (p - spot).dot(face).abs();
            if away > best.away - 1e-9 && square(&spot, &face) <= square(&best.spot, &best.face) {
                continue;
            }
            best = Self {
                away,
                at: [0, 1, 2].map(|k| (t[k], w[k])),
                spot,
                face,
            };
        }
        best
    }
}
/// The point of a triangle nearest to `p`, as corner weights and in place.
fn closest(p: &V3, [a, b, c]: [V3; 3]) -> ([f64; 3], V3) {
    let (u, v, d) = (b - a, c - a, p - a);
    let (uu, uv, vv) = (u.dot(&u), u.dot(&v), v.dot(&v));
    let (du, dv) = (d.dot(&u), d.dot(&v));
    let det = (uu * vv - uv * uv).max(1e-30);
    let (s, t) = ((vv * du - uv * dv) / det, (uu * dv - uv * du) / det);
    if s >= 0. && t >= 0. && s + t <= 1. {
        return ([1. - s - t, s, t], a + u * s + v * t);
    }
    // Outside it: the nearest point of the nearest edge.
    let edge = |from: V3, to: V3| {
        let along = to - from;
        let k = ((p - from).dot(&along) / along.norm_squared().max(1e-30)).clamp(0., 1.);
        (k, from + along * k)
    };
    let (ab, bc, ca) = (edge(a, b), edge(b, c), edge(c, a));
    [
        ([1. - ab.0, ab.0, 0.], ab.1),
        ([0., 1. - bc.0, bc.0], bc.1),
        ([ca.0, 0., 1. - ca.0], ca.1),
    ]
    .into_iter()
    .min_by(|x, y| {
        (x.1 - p)
            .norm_squared()
            .total_cmp(&(y.1 - p).norm_squared())
    })
    .unwrap()
}
/// Whether a circle might touch this triangle, by the box around the triangle.
fn reaches(at: &V2, radius: f64, [a, b, c]: [V2; 3]) -> bool {
    let (low, high) = (a.inf(&b).inf(&c), a.sup(&b).sup(&c));
    at.x + radius > low.x
        && at.x - radius < high.x
        && at.y + radius > low.y
        && at.y - radius < high.y
}
/// Gives an impulse to the piece and its opposite to whatever it touches.
fn apply(row: &Row, j: &V3, items: &mut [Item], shafts: &mut [Shaft], arms: &mut [Arm]) {
    let body = &mut items[row.piece].body;
    for (i, w) in &row.at[..row.count] {
        body.push(*i as usize, &(j * *w));
    }
    if let Some((b, at)) = &row.other {
        for (i, w) in at {
            items[*b].body.push(*i as usize, &(j * -*w));
        }
    }
    if let Some(s) = row.shaft {
        shafts[s].speed -= row.turning.dot(j) / shafts[s].inertia;
    }
    if let Some(a) = row.pivot {
        arms[a].rate -= row.swinging.dot(j) / arms[a].inertia;
    }
}
/// One shaft per roller or belt that turns by itself, with everything geared to it. Speeds follow
/// the gear ratios exactly, so a follower's inertia counts by its ratio squared.
fn shafts(b: &Bench, rings: &mut [Ring]) -> Vec<Shaft> {
    struct Part<'a> {
        id: &'a str,
        follows: &'a Option<(String, f32)>,
        drive: &'a Option<Motor>,
        inertia: f32,
    }
    let parts: Vec<Part> = (b.rollers.iter())
        .map(|r| Part {
            id: &r.id,
            follows: &r.follows,
            drive: &r.drive,
            inertia: r.inertia,
        })
        .chain(b.belts.iter().map(|r| Part {
            id: &r.id,
            follows: &r.follows,
            drive: &r.drive,
            inertia: r.inertia,
        }))
        .collect();
    let mut shafts: Vec<Shaft> = vec![];
    let mut of = vec![usize::MAX; parts.len()];
    for (k, p) in parts.iter().enumerate() {
        if p.follows.is_none() {
            of[k] = shafts.len();
            shafts.push(Shaft {
                speed: 0.,
                inertia: 0.,
                drives: vec![],
                amps: 0.,
                free: 0.,
                turned: 0.,
                trail: VecDeque::new(),
            });
        }
    }
    for (k, p) in parts.iter().enumerate() {
        let (mut root, mut gear) = (k, 1.);
        while let Some((next, ratio)) = parts[root].follows {
            gear *= f64::from(*ratio);
            root = parts.iter().position(|q| q.id == next).expect("checked");
        }
        let shaft = &mut shafts[of[root]];
        (rings[k].shaft, rings[k].gear) = (of[root], gear);
        shaft.inertia += f64::from(p.inertia) * gear * gear;
        if let Some(m) = p.drive {
            let mut d = Drive::new(m, gear);
            if m.on_arm == Some(true) {
                d.arm = rings[k].pivot;
            }
            shaft.inertia += d.inertia();
            shaft.drives.push(d);
        }
    }
    for s in &mut shafts {
        if s.drives.is_empty() {
            continue;
        }
        // Up to speed before the first piece arrives: where the torques balance.
        let most = s.drives.iter().map(|d| d.free().abs()).fold(0., f64::max) * 1.1;
        let (mut low, mut high) = (-most, most);
        for _ in 0..60 {
            let middle = (low + high) / 2.;
            if s.drives.iter().map(|d| d.torque(middle).0).sum::<f64>() > 0. {
                low = middle;
            } else {
                high = middle;
            }
        }
        s.free = (low + high) / 2.;
        s.speed = s.free;
    }
    shafts
}
fn bounds(b: &Bench) -> [V2; 2] {
    let mut out = [V2::repeat(f64::INFINITY), V2::repeat(f64::NEG_INFINITY)];
    let mut add = |p: P, r: f32| {
        let r = V2::repeat(r.into());
        out[0] = out[0].inf(&(v2(p) - r));
        out[1] = out[1].sup(&(v2(p) + r));
    };
    b.rollers.iter().for_each(|r| add(r.center, r.radius));
    for r in &b.belts {
        add(r.from, r.radius);
        add(r.to, r.radius);
    }
    b.walls
        .iter()
        .flat_map(|w| &w.points)
        .for_each(|p| add(*p, 0.));
    [b.feed.at, b.goal.from, b.goal.to]
        .iter()
        .for_each(|p| add(*p, 0.));
    out
}
/// Whether the path from `a` to `b` crosses the line from `c` to `d`.
fn crosses(a: V2, b: V2, c: V2, d: V2) -> bool {
    let turn = |p: V2, q: V2, r: V2| (q - p).perp(&(r - p));
    let (s, t) = (turn(c, d, a), turn(c, d, b));
    let (u, v) = (turn(a, b, c), turn(a, b, d));
    (s < 0.) != (t < 0.) && (u < 0.) != (v < 0.)
}
