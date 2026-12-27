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
const GRAVITY: f64 = 9.81;
/// Substeps between searches for what each piece might touch.
const SEARCH: usize = 4;
/// Nothing is felt from the wrong side of a thin plate beyond this share of the piece.
const THROUGH: f64 = 0.3;

// Outcome thresholds.
/// A driven roller below this share of its free speed counts as stopped.
pub const STOPPED: f64 = 0.1;
/// A piece is held when it stays within `HELD` metres for `WAIT` steps.
pub const HELD: f64 = 0.008;
pub const WAIT: usize = 50;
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
    /// Driven, but hardly turning that way, or pushed back, over the last while. A stalled roller can still shiver, so the
    /// speed at one instant says little.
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
    /// Another piece's surface point, pushed the other way.
    other: Option<(usize, u32)>,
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
    rings: Vec<Ring>,
    shafts: Vec<Shaft>,
    arms: Vec<Arm>,
    plates: Vec<Plate>,
    tips: Vec<Tip>,
    rows: Vec<Row>,
    bounds: [V2; 2],
    stored: f64,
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
                    seconds: None,
                    exit: None,
                    squash: 0.,
                    now: 0.,
                })
                .collect(),
            pairs: vec![],
            rings,
            shafts,
            arms,
            plates,
            tips,
            rows: vec![],
            bounds: bounds(b),
            stored: 0.,
            over: false,
            bench: b.clone(),
        };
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
            // is tilted less.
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
                pose = Some((origin + turn * mesh.centre, turn));
                if wide <= width + 1e-6 && check::blocked(b, &world, 0.001).is_none() {
                    break;
                }
            }
            let (centre, turn) = pose.unwrap();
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
        }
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
                if clear(a, b, r_all) {
                    continue;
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
                    if a.x + r_all > q.x.min(r.x).min(s.x)
                        && a.x - r_all < q.x.max(r.x).max(s.x)
                        && a.y + r_all > q.y.min(r.y).min(s.y)
                        && a.y - r_all < q.y.max(r.y).max(s.y)
                    {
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
                let reach = 0.35 * ia.body.mesh.thickness;
                for i in mine {
                    let p = points[a][i as usize];
                    let nearest = theirs
                        .iter()
                        .map(|j| (*j, (points[b][*j as usize] - p).norm()))
                        .fold((0, f64::INFINITY), |x, y| if y.1 < x.1 { y } else { x });
                    if nearest.1 < reach {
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
        for s in &mut self.shafts {
            let (mut torque, mut slope) = (0., 0.);
            s.amps = 0.;
            for d in &s.drives {
                let (t, amps) = d.torque(s.speed);
                // Motor torque falls with speed; taking that into the step keeps a light roller
                // on a big reduction from hunting.
                let probe = 1e-3 * (1. + s.speed.abs());
                slope += ((t - d.torque(s.speed + probe).0) / probe).max(0.);
                torque += t;
                s.amps = s.amps.max(amps);
            }
            // The slope jumps at the current limit and where the losses change sign, so the step
            // is also kept from crossing the free speed.
            let change = h * torque / (s.inertia + h * slope.min(1e3));
            s.speed += change;
        }
        for a in &mut self.arms {
            let torque =
                a.gravity * a.angle.cos() + a.preload - a.spring * a.angle - a.damping * a.rate;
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
        for (k, item) in self.items.iter().enumerate() {
            if item.free || !matches!(item.life, Life::Live | Life::Leaving(_)) {
                continue;
            }
            let body = &item.body;
            let mesh = &body.mesh;
            let through = THROUGH * mesh.thickness;
            for (target, i) in &item.near {
                let i = *i as usize;
                let mut row = Row::new(k, Some(*target), i as u32);
                let mut pivot = None;
                let p = match target {
                    Target::Tip(_) => V3::zeros(),
                    _ => body.point(i),
                };
                let q = flat(&p);
                match *target {
                    Target::Ring(r) => {
                        let ring = &self.rings[r];
                        let Near {
                            gap,
                            out,
                            arm,
                            along,
                        } = ring.near(q, rings[r][0], rings[r][1]);
                        if gap > ROW {
                            continue;
                        }
                        row.gap = gap;
                        row.normal = v3(out);
                        row.friction = mix(ring.friction);
                        // Finished in `weigh`, once the speed of the surface is known.
                        row.layer = ring
                            .layer
                            .map(|(s, d)| (s * body.facing(i, &row.normal), d));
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
                        if !row.poke(body, at, toward, tip.half, through, i) {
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
            let na = ba.turn() * ba.mesh.normals[*i as usize];
            let nb = bb.turn() * bb.mesh.normals[*j as usize];
            let Some(normal) = (nb - na).try_normalize(0.5) else {
                continue;
            };
            let mut row = Row::new(*a, None, *i);
            row.key.3 = *j;
            row.other = Some((*b, *j));
            row.gap = (ba.point(*i as usize) - bb.point(*j as usize)).dot(&normal);
            if row.gap > ROW {
                continue;
            }
            row.normal = normal;
            row.friction = own;
            rows.push(row);
        }
        for row in &mut rows {
            row.weigh(&self.items, &self.shafts, &self.arms);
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
            moved -= self.items[b].body.moved(j as usize);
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
            speed -= self.items[b].body.speed(j as usize);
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
                item.seconds = Some(item.first.map_or(0., |t| (time - t).max(0.)) as f32);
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
        let mut moving = false;
        for item in &mut self.items {
            match item.life {
                Life::Live => {}
                Life::Leaving(until) => {
                    if self.tick >= until {
                        item.life = Life::Gone;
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
        let mut out: Vec<f64> = (self.items.iter())
            .filter_map(|i| Some(i.first.unwrap_or(0.) + f64::from(i.seconds?)))
            .collect();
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
    /// Everything stored or moving in the bench, J: pieces, shafts with their rotors, pivots with
    /// their springs, and squashed treads. Without motors or a moving floor it never grows.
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
        pieces + shafts + arms + self.stored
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
    /// A wall edge (a line across the width, rounded by `half`) against one triangle: they meet
    /// at the middle of the line where the triangle faces it. False when they do not.
    fn poke(
        &mut self,
        body: &Body,
        at: V2,
        toward: V2,
        half: f64,
        through: f64,
        triangle: usize,
    ) -> bool {
        let t = body.mesh.triangles[triangle];
        let [a, b, c] = t.map(|i| body.point(i as usize));
        let out = flat(&(b - a).cross(&(c - a)).normalize());
        let facing = out.norm();
        // Not the far side of the piece either.
        if facing < 0.3 || out.dot(&toward) < 0. {
            return false;
        }
        let out = out / facing;
        let along = left(out);
        let side = [a, b, c].map(|p| along.dot(&(flat(&p) - at)));
        let mut weight = [0.; 3];
        let mut cuts = 0;
        for k in 0..3 {
            let m = (k + 1) % 3;
            if (side[k] < 0.) != (side[m] < 0.) {
                let s = side[k] / (side[k] - side[m]);
                weight[k] += (1. - s) / 2.;
                weight[m] += s / 2.;
                cuts += 1;
            }
        }
        if cuts != 2 {
            return false;
        }
        let spot: V3 = a * weight[0] + b * weight[1] + c * weight[2];
        self.gap = out.dot(&(at - flat(&spot))) - half;
        self.normal = v3(-out);
        self.at = [0, 1, 2].map(|k| (t[k], weight[k]));
        self.count = 3;
        (-through - half..ROW).contains(&self.gap)
    }
    /// Friction directions and inverse masses.
    fn weigh(&mut self, items: &[Item], shafts: &[Shaft], arms: &[Arm]) {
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
            own += items[b].body.mobility(j as usize);
        }
        if let Some((stiffness, _)) = &mut self.layer {
            let mut parting = body.speed(self.at[0].0 as usize).dot(&n);
            if let Some(a) = self.pivot {
                parting -= self.swinging.dot(&n) * arms[a].rate;
            }
            *stiffness *= returned(parting);
        }
        let turn = self.shaft.map_or(0., |s| 1. / shafts[s].inertia);
        let swing = self.pivot.map_or(0., |a| 1. / arms[a].inertia);
        self.give = [n, self.slide[0], self.slide[1]].map(|d| {
            own + self.turning.dot(&d).powi(2) * turn + self.swinging.dot(&d).powi(2) * swing
        });
    }
}
/// Gives an impulse to the piece and its opposite to whatever it touches.
fn apply(row: &Row, j: &V3, items: &mut [Item], shafts: &mut [Shaft], arms: &mut [Arm]) {
    let body = &mut items[row.piece].body;
    for (i, w) in &row.at[..row.count] {
        body.push(*i as usize, &(j * *w));
    }
    if let Some((b, k)) = row.other {
        items[b].body.push(k as usize, &-j);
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
            let d = Drive::new(m, gear);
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
