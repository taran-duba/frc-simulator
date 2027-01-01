use crate::{
    model::*,
    sim::{
        drivetrain,
        electrics::Rig,
        wheels::{self, Command},
    },
    DT,
};
use rapier3d::prelude::*;
use std::collections::VecDeque;

mod soften;
pub(crate) use soften::body as soft_body;
// Dynamic collider identities are independent of their collision geometry.
const PIECE: u128 = 1;
/// Set on the colliders of hinged blocks and their parts, over the block label (index + 1).
/// They have a parent body, unlike fixed blocks, but are field structure, not robots or pieces.
const MOVING: u128 = 1 << 64;
fn ground(c: &Collider) -> bool {
    c.parent().is_none() || c.user_data & MOVING != 0
}
/// Chassis skid friction. The Min combine rule makes it the ceiling for every robot contact.
const SKID: f32 = 0.06;
/// The drive acts only on a surface whose normal is at least this upright, and only while the
/// chassis up vector is at least `UPRIGHT`.
const FLOOR: f32 = 0.5;
const UPRIGHT: f32 = 0.55;
/// Which convex part of a robot carries its wheels: the footprint box, always the first part of
/// a CAD robot's compound and the only part of a plain one.
const BASE: u32 = 0;
/// Whether a manifold between a robot (`first`: it is the pair's first collider) and a fixed
/// surface can carry the robot on its wheels. A pair with a compound also holds manifolds of
/// parts that are merely close by, so each one needs a contact of its own.
fn on_wheels(m: &ContactManifold, first: bool) -> bool {
    let (part, sign) = if first {
        (m.subshape1, -1.)
    } else {
        (m.subshape2, 1.)
    };
    part == BASE && !m.data.solver_contacts.is_empty() && m.data.normal.z * sign > FLOOR
}
/// A robot's collision shape about its middle: one rounded box, or for a CAD robot the footprint
/// up to `base` and the convex solids above it as one compound. Either way it is one collider,
/// so contacts, support and the drive see one chassis.
fn chassis(r: &Robot) -> SharedShape {
    let [a, b, c] = r.profile.size;
    let rounded = |height: f32| {
        SharedShape::round_cuboid(a / 2. - 0.035, b / 2. - 0.035, height / 2. - 0.035, 0.035)
    };
    let Some(cad) = &r.cad else {
        return rounded(c);
    };
    let base = (
        Isometry::translation(0., 0., (cad.base - c) / 2.),
        rounded(cad.base),
    );
    SharedShape::compound(
        std::iter::once(base)
            .chain(cad.solids.iter().map(|q| {
                let points: Vec<_> = q.iter().map(|v| Point::from(*v)).collect();
                (
                    Isometry::identity(),
                    SharedShape::convex_hull(&points)
                        .expect("validated: the points enclose a volume"),
                )
            }))
            .collect(),
    )
}
/// A moving part may overlap what it touches by this much before it counts as pressed in, m.
/// A robot at rest sits about 1 mm into the carpet, and a contact at rest is never exactly zero.
/// Estimate.
const SKIN: f32 = 0.003;
/// The longest stretch of a moving part's way that is taken without a test, m: no corner of it
/// moves farther between two tests. Thinner than any field element or part the kit describes,
/// so nothing is stepped over. Estimate.
const SWEEP: f32 = 0.01;
/// The fastest a moving part brings what it meets up to, m/s: a mechanism that meets a load
/// slows down, and the parts have no speed of their own that a load could take away. Estimate:
/// a 0.3 m stroke in 0.1 s, about the quickest a robot's intake is.
const PUSHED: f32 = 3.;
/// How many pieces in a row a part can press against what is behind them. Estimate: a row of
/// more buckles.
const BACKED: usize = 4;
/// Something a moving part would be pressed into.
struct Met {
    what: ColliderHandle,
    /// The body it belongs to, when that can move. None for the field's structure.
    body: Option<RigidBodyHandle>,
    /// Where they touch, the direction from the part into it, and how fast that spot of the
    /// part moves on its robot. World frame.
    at: Point<f32>,
    into: Vector<f32>,
    speed: Vector<f32>,
}
/// Where two shapes touch and the direction from the first into the second.
type Touch = (Point<f32>, Vector<f32>);
/// How deep `shape` at `at` is in collider `c`, m, with where they touch and the direction from
/// the shape into the collider. Zero when they are apart. A collider of several convex parts is
/// measured part by part. For a shape whose depth cannot be measured (a mesh) the depth is
/// infinite where they overlap.
fn depth(at: &Isometry<f32>, shape: &dyn Shape, c: &Collider) -> (f32, Option<Touch>) {
    use rapier3d::parry::query;
    let one = |pose: &Isometry<f32>, other: &dyn Shape| match query::contact(
        at, shape, pose, other, 0.,
    ) {
        Ok(Some(k)) => ((-k.dist).max(0.), Some((k.point1, *k.normal1))),
        Ok(None) => (0., None),
        Err(_) => match query::intersection_test(at, shape, pose, other) {
            Ok(true) => (f32::INFINITY, None),
            _ => (0., None),
        },
    };
    match c.shape().as_compound() {
        Some(parts) => parts
            .shapes()
            .iter()
            .map(|(local, part)| one(&(c.position() * local), part.as_ref()))
            .fold((0., None), |a, b| if b.0 > a.0 { b } else { a }),
        None => one(c.position(), c.shape()),
    }
}
/// State of one robot that opted into the force-limited drivetrain (FIDELITY_SPEC 2.1).
/// Robots without `drivetrain` have no entry and keep the legacy arithmetic untouched.
struct Traction {
    body: RigidBodyHandle,
    collider: ColliderHandle,
    model: Drivetrain,
    /// Mass of the pieces currently held, added to the chassis mass for acceleration only.
    payload: f32,
    /// Tyre grip and chassis height, for `rig`.
    grip: f32,
    height: f32,
    /// Translation and turn commands waiting out their pure transport delay, oldest first.
    line: VecDeque<Vector<f32>>,
    yaw: VecDeque<f32>,
    /// A command entered the delay lines this tick.
    commanded: bool,
    /// Battery, motors and wheels of a robot with `power`. They replace the force model.
    rig: Option<Box<Rig>>,
}
impl Traction {
    /// Pure FIFO delay: the command issued `ticks` drive ticks ago, zero before the match.
    fn delay<T: Copy>(line: &mut VecDeque<T>, ticks: Option<u32>, now: T, zero: T) -> T {
        line.push_back(now);
        if line.len() > ticks.unwrap_or(0) as usize {
            line.pop_front().unwrap()
        } else {
            zero
        }
    }
    fn command(&mut self, desired: Vector<f32>, turn: f32) -> (Vector<f32>, f32) {
        self.commanded = true;
        (
            Self::delay(
                &mut self.line,
                self.model.response_ticks,
                desired,
                Vector::zeros(),
            ),
            Self::delay(&mut self.yaw, self.model.yaw_response_ticks, turn, 0.),
        )
    }
}
/// Removes the chassis skid friction from the surface a force-model robot drives on, so its net
/// unobstructed acceleration, braking and yaw response equal the modeled values. The drivetrain
/// servo is then the only horizontal force between that robot and the floor. Contacts with
/// walls, pieces and other robots keep their friction.
///
/// The test is the drive gate itself: a fixed surface facing up under an upright chassis. Rapier
/// builds the contacts for a step at the end of the previous one, from the same poses and
/// manifolds `Physics::drive` reads before that step, so the friction is gone on exactly the
/// ticks the drive can act. Rapier only calls this for colliders flagged with
/// `MODIFY_SOLVER_CONTACTS`, which legacy robots never are.
struct Frictionless<'a>(&'a [Traction]);
impl PhysicsHooks for Frictionless<'_> {
    fn modify_solver_contacts(&self, c: &mut ContactModificationContext) {
        for t in self.0 {
            let fixed = |h: ColliderHandle, b: Option<RigidBodyHandle>| {
                b.is_none() || c.colliders.get(h).is_some_and(ground)
            };
            let sign = if c.collider1 == t.collider && fixed(c.collider2, c.rigid_body2) {
                -1.
            } else if c.collider2 == t.collider && fixed(c.collider1, c.rigid_body1) {
                1.
            } else {
                continue;
            };
            // A CAD solid above the base has no wheels on it: only the base drives.
            let part = if sign < 0. {
                c.manifold.subshape1
            } else {
                c.manifold.subshape2
            };
            if part == BASE
                && c.normal.z * sign > FLOOR
                && (c.bodies[t.body].rotation() * Vector::z()).z >= UPRIGHT
            {
                for contact in c.solver_contacts.iter_mut() {
                    contact.friction = 0.;
                }
            }
        }
    }
}
#[derive(Default)]
pub struct Physics {
    surface_grip: f32,
    /// Engine rules 2: the drive holds a robot against the surface under it, not the field.
    carry: bool,
    traction: Vec<Traction>,
    pipeline: PhysicsPipeline,
    islands: IslandManager,
    broad: BroadPhaseMultiSap,
    narrow: NarrowPhase,
    pub bodies: RigidBodySet,
    colliders: ColliderSet,
    joints: ImpulseJointSet,
    multi: MultibodyJointSet,
    ccd: CCDSolver,
    /// Hinged blocks: season block index, moving body, and the body's pose at rest.
    hinged: Vec<(usize, RigidBodyHandle, Isometry<f32>)>,
    slides: Vec<Slider>,
    /// Every block on a moving body: season block index, body, and its pose on the body.
    moving: Vec<(usize, RigidBodyHandle, Isometry<f32>)>,
    /// Present when the season's pieces deform.
    soften: Option<Box<soften::Soften>>,
    /// Robots whose CAD lists moving parts.
    movers: Vec<Movers>,
    /// Piece type ids in season order, when some robot has an intake that moves. Empty
    /// otherwise, and then no collider has collision groups of its own.
    kinds: Vec<String>,
}
/// A robot whose intake is a moving part. Such an intake is open where pieces enter: a real one
/// is two side plates and rollers, and a piece goes in under or between them. Its solids here
/// are filled slabs, so they let the pieces this robot takes pass and stop everything else:
/// walls, robots, and pieces of a type it does not take.
fn has_mouth(r: &Robot) -> bool {
    r.can(Action::Intake)
        && (r.cad.iter().flat_map(|c| &c.moving))
            .any(|m| m.role == crate::cad::JointRole::IntakeDeploy)
}
/// The collision group of the pieces of type `kind`. Types beyond 31 share groups.
fn mouth(kind: usize) -> Group {
    Group::from_bits_truncate(1 << (kind % 31 + 1))
}
/// The moving parts of one CAD robot (`RobotCad::moving`): further colliders on the robot's
/// body, after the chassis, each put where its joint stands. They have no mass of their own,
/// so the robot keeps the mass, centre of mass and inertia its profile states.
struct Movers {
    body: RigidBodyHandle,
    list: Vec<crate::cad::CadMoving>,
    /// Share of its travel each part stands at: 0 stowed, 1 extended.
    at: Vec<f32>,
    colliders: Vec<Vec<ColliderHandle>>,
    /// The most each part pushes with, N, as of the last tick its mechanism ran, and how much
    /// of what that gives in one tick it has already pushed with this tick, N s.
    force: Vec<f32>,
    used: Vec<f32>,
}
impl Movers {
    /// Where every part is in the robot frame with part `k` at `share` and the others as now.
    fn poses(&self, k: usize, share: f32) -> Vec<Isometry<f32>> {
        let mut at = self.at.clone();
        at[k] = share;
        crate::cad::moving_poses(&self.list, &at)
    }
    /// Part `k` and everything that rides on it.
    fn riders(&self, k: usize) -> Vec<usize> {
        (k..self.list.len())
            .filter(|i| {
                std::iter::successors(Some(*i), |j| self.list[*j].parent.filter(|p| p < j))
                    .any(|j| j == k)
            })
            .collect()
    }
    /// The farthest any corner of these parts is from one set of poses to another, m.
    fn travel(&self, riders: &[usize], a: &[Isometry<f32>], b: &[Isometry<f32>]) -> f32 {
        (riders.iter())
            .flat_map(|i| (self.list[*i].solids.iter().flatten()).map(move |p| (*i, *p)))
            .map(|(i, p)| (a[i] * Point::from(p) - b[i] * Point::from(p)).norm())
            .fold(0f32, f32::max)
    }
}
/// A block rules move along a line (`Block::slide`), as a kinematic body.
struct Slider {
    block: usize,
    body: RigidBodyHandle,
    rest: Isometry<f32>,
    travel: Vector<f32>,
    ticks: u32,
    /// Where it is and where it is going, as a fraction of its travel.
    at: f32,
    goal: f32,
}
#[derive(Default)]
pub(crate) struct Contacts {
    pub robots: Vec<RigidBodyHandle>,
    pub pieces: Vec<RigidBodyHandle>,
    pub blocks: Vec<usize>,
}
impl Physics {
    pub(crate) fn contacts(&self, id: RigidBodyHandle) -> Contacts {
        let mut result = Contacts::default();
        // The chassis, then any moving parts: what an extended intake touches, the robot touches.
        let all = self.bodies[id].colliders();
        for (own, pair) in all.iter().flat_map(|own| {
            (self.narrow.contact_pairs_with(*own))
                .filter(|p| p.has_any_active_contact)
                .map(move |p| (*own, p))
        }) {
            let other = &self.colliders[if pair.collider1 == own {
                pair.collider2
            } else {
                pair.collider1
            }];
            if other.user_data & MOVING != 0 {
                result.blocks.push((other.user_data & !MOVING) as usize - 1);
            } else if let Some(body) = other.parent() {
                if other.user_data == PIECE {
                    result.pieces.push(body)
                } else {
                    result.robots.push(body)
                }
            } else if other.user_data > 0 {
                result.blocks.push(other.user_data as usize - 1);
            }
        }
        // With moving parts two robots can meet in more than one pair of colliders.
        if !self.movers.is_empty() {
            let mut seen = vec![];
            result.robots.retain(|b| {
                !seen.contains(b) && {
                    seen.push(*b);
                    true
                }
            });
            seen.clear();
            result.pieces.retain(|b| {
                !seen.contains(b) && {
                    seen.push(*b);
                    true
                }
            });
        }
        result
    }

    /// True when a piece touches anything that is not a robot: floor, structure or piece.
    pub(crate) fn touched(&self, id: RigidBodyHandle) -> bool {
        let own = self.bodies[id].colliders()[0];
        self.narrow
            .contact_pairs_with(own)
            .filter(|p| p.has_any_active_contact)
            .any(|p| {
                let other = &self.colliders[if p.collider1 == own {
                    p.collider2
                } else {
                    p.collider1
                }];
                ground(other) || other.user_data == PIECE
            })
    }
    pub fn field(s: &Season) -> Self {
        let mut world = Self {
            surface_grip: s.surface_grip.unwrap_or(1.),
            soften: soften::Soften::new(s),
            carry: s.engine_rules >= Some(2),
            kinds: if s.robots.iter().any(has_mouth) {
                s.pieces().map(|p| p.id.clone()).collect()
            } else {
                vec![]
            },
            ..Self::default()
        };
        let [l, w] = s.field;
        // The first floor is a 0.2 m slab: a piece pressed past its middle is pushed out
        // underneath. Engine rules 2 make it 2 m deep. Its top is at 0 either way.
        let depth = if s.engine_rules >= Some(2) { 2. } else { 0.2 };
        let floor = world.block([l / 2., w / 2., -depth / 2.], [l, w, depth], 0., 0., 0);
        if let Some(friction) = s.floor_friction {
            world.colliders[floor].set_friction(friction);
        }
        let h = s.perimeter_height.unwrap_or(0.6);
        for (center, size) in [
            ([-0.05, w / 2., h / 2.], [0.1, w, h]),
            ([l + 0.05, w / 2., h / 2.], [0.1, w, h]),
            ([l / 2., -0.05, h / 2.], [l, 0.1, h]),
            ([l / 2., w + 0.05, h / 2.], [l, 0.1, h]),
        ] {
            world.block(center, size, 0., 0., 0);
        }
        for (index, b) in s.blocks.iter().enumerate() {
            if b.hinge.is_none() && b.part_of.is_none() && b.slide.is_none() {
                world.block(
                    b.center,
                    b.size,
                    b.pitch,
                    b.yaw.unwrap_or_default(),
                    index as u128 + 1,
                );
            }
        }
        for (index, b) in s.blocks.iter().enumerate() {
            if let Some(v) = &b.slide {
                world.slider(s, index, b, v);
            }
        }
        // Bodies pinned to the field first, so a flap finds the deck it rides on.
        for pinned in [true, false] {
            for (index, b) in s.blocks.iter().enumerate() {
                if let Some(h) = b.hinge.as_ref().filter(|h| h.to.is_none() == pinned) {
                    world.hinge(s, index, b, h);
                }
            }
        }
        world
    }
    fn pose(b: &Block) -> Isometry<f32> {
        Isometry::from_parts(
            rapier3d::na::Translation3::from(Vector::from(b.center)),
            rapier3d::na::UnitQuaternion::from_euler_angles(0., b.pitch, b.yaw.unwrap_or_default()),
        )
    }
    /// A hinged block and its parts as one dynamic body on a revolute joint about the block's
    /// local Y axis through its centre, held by a fixed anchor at the same pose.
    fn hinge(&mut self, s: &Season, index: usize, b: &Block, h: &Hinge) {
        let rest = Self::pose(b);
        let parts: Vec<(usize, &Block)> = s
            .blocks
            .iter()
            .enumerate()
            .filter(|(k, o)| *k == index || o.part_of.as_deref() == Some(b.id.as_str()))
            .collect();
        let volume: f32 = parts
            .iter()
            .map(|(_, o)| o.size.iter().product::<f32>())
            .sum();
        let body = self.bodies.insert(
            RigidBodyBuilder::dynamic()
                .position(rest)
                .ccd_enabled(true)
                // Never asleep: a robot driving onto a resting deck must tip it.
                .can_sleep(false),
        );
        for (k, o) in parts {
            let local = rest.inverse() * Self::pose(o);
            let [x, y, z] = o.size;
            let mut collider = ColliderBuilder::cuboid(x / 2., y / 2., z / 2.)
                .position(local)
                .mass(h.mass * o.size.iter().product::<f32>() / volume)
                .user_data(MOVING | (k as u128 + 1))
                .friction(0.5);
            // A declared coefficient is the pair's, not averaged with the carpet's.
            if let Some(f) = h.friction {
                collider = collider
                    .friction(f)
                    .friction_combine_rule(CoefficientCombineRule::Min);
            }
            self.colliders
                .insert_with_parent(collider, body, &mut self.bodies);
            self.moving.push((k, body, local));
        }
        let (anchor, anchor_rest) = match &h.to {
            Some(id) => {
                let (_, other, pose) = self
                    .hinged
                    .iter()
                    .find(|(k, _, _)| s.blocks[*k].id == *id)
                    .copied()
                    .expect("validated: `to` names a hinged block pinned to the field");
                (other, pose)
            }
            None => (
                self.bodies.insert(RigidBodyBuilder::fixed().position(rest)),
                rest,
            ),
        };
        // The joint's free axis is its frame's X: turn it onto the block's local Y at the pivot.
        // Both frames coincide at rest, so the limits count from the declared pose.
        let own = Isometry::new(
            Vector::from(h.pivot.unwrap_or_default()),
            Vector::z() * std::f32::consts::FRAC_PI_2,
        );
        let mut joint = GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES)
            .local_frame1(anchor_rest.inverse() * rest * own)
            .local_frame2(own)
            .limits(JointAxis::AngX, [-h.limit, h.limit])
            .contacts_enabled(false)
            .build();
        // Spring and damper are one motor toward the declared pose. A motor with zero gains is
        // a stiff constraint in Rapier, so a free pivot gets none.
        let (k, c) = (h.stiffness.unwrap_or(0.), h.damping.unwrap_or(0.));
        if k > 0. || c > 0. {
            joint.set_motor_model(JointAxis::AngX, MotorModel::ForceBased);
            joint.set_motor(JointAxis::AngX, 0., 0., k, c);
        }
        self.joints.insert(anchor, body, joint, true);
        self.hinged.push((index, body, rest));
    }
    fn slider(&mut self, s: &Season, index: usize, b: &Block, v: &Slide) {
        let rest = Self::pose(b);
        let body = self
            .bodies
            .insert(RigidBodyBuilder::kinematic_position_based().position(rest));
        for (k, o) in s
            .blocks
            .iter()
            .enumerate()
            .filter(|(k, o)| *k == index || o.part_of.as_deref() == Some(b.id.as_str()))
        {
            let local = rest.inverse() * Self::pose(o);
            let [x, y, z] = o.size;
            self.colliders.insert_with_parent(
                ColliderBuilder::cuboid(x / 2., y / 2., z / 2.)
                    .position(local)
                    .user_data(MOVING | (k as u128 + 1))
                    .friction(0.5),
                body,
                &mut self.bodies,
            );
            self.moving.push((k, body, local));
        }
        self.slides.push(Slider {
            block: index,
            body,
            rest,
            travel: v.travel.into(),
            ticks: v.ticks,
            at: 0.,
            goal: 0.,
        });
    }
    /// Sends a sliding block to a fraction of its travel. True when that is a new destination.
    pub(crate) fn slide(&mut self, block: usize, goal: f32) -> bool {
        let Some(v) = self.slides.iter_mut().find(|v| v.block == block) else {
            return false;
        };
        std::mem::replace(&mut v.goal, goal) != goal
    }
    /// Each sliding block by season index: how far out it is and where it is going, as
    /// fractions of its travel.
    pub(crate) fn slides(&self) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
        self.slides.iter().map(|v| (v.block, v.at, v.goal))
    }
    /// Whether something that must not be crushed is in the way of a slider moving along `dir`:
    /// a robot ahead of it, or under one coming down a piece too. Going up it lifts what
    /// stands on it, until a robot it lifts meets field structure overhead.
    fn blocked(&self, v: &Slider, dir: Vector<f32>) -> bool {
        if dir.z > FLOOR {
            return self.bodies[v.body].colliders().iter().any(|&own| {
                self.above(own).any(|c| {
                    c.user_data != PIECE
                        && c.parent().is_some_and(|robot| {
                            !ground(c)
                                && self.bodies[robot].colliders().iter().any(|&part| {
                                    self.above(part)
                                        .any(|o| ground(o) && o.parent() != Some(v.body))
                                })
                        })
                })
            });
        }
        self.bodies[v.body].colliders().iter().any(|&own| {
            self.narrow
                .contact_pairs_with(own)
                .filter(|p| p.has_any_active_contact)
                .any(|p| {
                    let (other, sign) = if p.collider1 == own {
                        (p.collider2, 1.)
                    } else {
                        (p.collider1, -1.)
                    };
                    let Some(c) = self.colliders.get(other).filter(|c| !ground(c)) else {
                        return false;
                    };
                    (c.user_data != PIECE || dir.z < -FLOOR)
                        && p.manifolds
                            .iter()
                            .filter(|m| c.user_data == PIECE || !m.data.solver_contacts.is_empty())
                            .any(|m| (m.data.normal * sign).dot(&dir) > FLOOR)
                })
        })
    }
    /// Colliders in contact with the upper side of `own`.
    fn above(&self, own: ColliderHandle) -> impl Iterator<Item = &Collider> + '_ {
        self.narrow
            .contact_pairs_with(own)
            .filter(|p| p.has_any_active_contact)
            .filter_map(move |p| {
                let (other, sign) = if p.collider1 == own {
                    (p.collider2, 1.)
                } else {
                    (p.collider1, -1.)
                };
                p.manifolds
                    .iter()
                    .any(|m| !m.data.solver_contacts.is_empty() && m.data.normal.z * sign > FLOOR)
                    .then(|| self.colliders.get(other))?
            })
    }
    fn move_slides(&mut self) {
        for k in 0..self.slides.len() {
            let v = &self.slides[k];
            let left = v.goal - v.at;
            if left == 0. || self.blocked(v, v.travel.normalize() * left.signum()) {
                continue;
            }
            let v = &mut self.slides[k];
            let step = 1. / v.ticks as f32;
            // Land exactly on the goal, so an arrived block stops being "moving".
            v.at = if left.abs() <= step * 1.001 {
                v.goal
            } else {
                v.at + step * left.signum()
            };
            let mut pose = v.rest;
            pose.translation.vector += v.travel * v.at;
            self.bodies[v.body].set_next_kinematic_position(pose);
        }
    }
    /// Angle between a hinged block's up axis and vertical, rad, by season block index.
    pub(crate) fn tilt(&self, block: usize) -> Option<f32> {
        let (_, body, _) = self.hinged.iter().find(|(k, _, _)| *k == block)?;
        let up = self.bodies[*body].rotation() * Vector::z();
        Some(up.z.clamp(-1., 1.).acos())
    }
    /// World pose of a hinged block now. None for a fixed block.
    pub(crate) fn hinged_pose(&self, block: usize) -> Option<Isometry<f32>> {
        let (_, body, _) = self.hinged.iter().find(|(k, _, _)| *k == block)?;
        Some(*self.bodies[*body].position())
    }
    /// World pose of every block on a moving body, by season block index.
    pub(crate) fn moving_blocks(&self) -> impl Iterator<Item = (usize, Isometry<f32>)> + '_ {
        self.moving
            .iter()
            .map(|(k, body, local)| (*k, self.bodies[*body].position() * local))
    }
    /// Season blocks a robot rests on (a contact facing up under its chassis), and whether it
    /// also touches the floor or perimeter.
    pub(crate) fn resting(&self, id: RigidBodyHandle) -> (Vec<usize>, bool) {
        let own = self.bodies[id].colliders()[0];
        let mut blocks = vec![];
        let mut floor = false;
        for pair in self
            .narrow
            .contact_pairs_with(own)
            .filter(|p| p.has_any_active_contact)
        {
            let (other, sign) = if pair.collider1 == own {
                (pair.collider2, -1.)
            } else {
                (pair.collider1, 1.)
            };
            let Some(c) = self.colliders.get(other) else {
                continue;
            };
            if !ground(c) {
                continue;
            }
            let label = c.user_data & !MOVING;
            if label == 0 {
                floor = true;
            } else if pair
                .manifolds
                .iter()
                .any(|m| !m.data.solver_contacts.is_empty() && m.data.normal.z * sign > FLOOR)
            {
                blocks.push(label as usize - 1);
            }
        }
        (blocks, floor)
    }
    fn block(
        &mut self,
        center: V,
        [x, y, z]: V,
        pitch: f32,
        yaw: f32,
        label: u128,
    ) -> ColliderHandle {
        self.colliders.insert(
            ColliderBuilder::cuboid(x / 2., y / 2., z / 2.)
                .translation(center.into())
                .rotation(if yaw == 0. {
                    vector![0., pitch, 0.]
                } else {
                    rapier3d::na::UnitQuaternion::from_euler_angles(0., pitch, yaw).scaled_axis()
                })
                .user_data(label)
                .friction(0.5),
        )
    }
    pub fn robot(&mut self, r: &Robot) -> RigidBodyHandle {
        let [x, y, h] = r.start;
        let [a, b, c] = r.profile.size;
        let id = self.bodies.insert(
            RigidBodyBuilder::dynamic()
                .translation(vector![x, y, c / 2. + 0.001])
                .rotation(vector![0., 0., h])
                .ccd_enabled(true),
        );
        let inertia = r.cad.as_ref().and_then(|c| c.inertia).map_or(
            vector![b * b + c * c, a * a + c * c, a * a + b * b] * (r.profile.mass / 12.),
            Vector::from,
        );
        let mut chassis = ColliderBuilder::new(chassis(r))
            .mass_properties(MassProperties::new(
                Point::from(r.profile.com.unwrap_or([0.; 3])),
                r.profile.mass,
                inertia,
            ))
            .friction(SKID)
            .friction_combine_rule(CoefficientCombineRule::Min);
        let rig = Rig::new(r).map(Box::new);
        if r.drivetrain.is_some() || rig.is_some() {
            chassis = chassis.active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
        }
        let collider = self
            .colliders
            .insert_with_parent(chassis, id, &mut self.bodies);
        if let Some(list) = (r.cad.as_ref().map(|c| &c.moving)).filter(|l| !l.is_empty()) {
            let at = vec![0.; list.len()];
            let poses = crate::cad::moving_poses(list, &at);
            let mut colliders = vec![];
            for (m, pose) in list.iter().zip(&poses) {
                let mut own = vec![];
                // The pieces an intake takes go through its mouth (`has_mouth`).
                let mut open = Group::ALL;
                if has_mouth(r) && m.role == crate::cad::JointRole::IntakeDeploy {
                    for (kind, id) in self.kinds.iter().enumerate() {
                        let takes =
                            (r.allowed_pieces.as_ref()).map_or(kind == 0, |ids| ids.contains(id));
                        if takes {
                            open.remove(mouth(kind));
                        }
                    }
                }
                for q in &m.solids {
                    let points: Vec<_> = q.iter().map(|v| Point::from(*v)).collect();
                    let part = ColliderBuilder::new(
                        SharedShape::convex_hull(&points)
                            .expect("validated: the points enclose a volume"),
                    )
                    .position(*pose)
                    .density(0.)
                    .friction(SKID)
                    .friction_combine_rule(CoefficientCombineRule::Min)
                    .collision_groups(InteractionGroups::new(Group::ALL, open));
                    own.push(
                        self.colliders
                            .insert_with_parent(part, id, &mut self.bodies),
                    );
                }
                colliders.push(own);
            }
            self.movers.push(Movers {
                body: id,
                list: list.clone(),
                force: vec![0.; at.len()],
                used: vec![0.; at.len()],
                at,
                colliders,
            });
        }
        // With `power` the motors make the force, and only the response delays of `drivetrain` count.
        let delays = rig.is_some().then_some(Drivetrain {
            max_force: 10.,
            free_speed: None,
            accel_curve: None,
            reference_mass: None,
            brake_decel: None,
            yaw_accel: None,
            response_ticks: None,
            yaw_response_ticks: None,
        });
        if let Some(model) = r.drivetrain.clone().or(delays) {
            self.traction.push(Traction {
                body: id,
                collider,
                model,
                payload: 0.,
                grip: r.profile.grip,
                height: r.profile.size[2],
                line: VecDeque::new(),
                yaw: VecDeque::new(),
                commanded: false,
                rig,
            });
        }
        id
    }
    /// Share of its travel each moving part of a robot stands at. Empty for a robot without any.
    pub(crate) fn parts(&self, id: RigidBodyHandle) -> &[f32] {
        (self.movers.iter().find(|m| m.body == id)).map_or(&[], |m| &m.at)
    }
    /// Moves each part of a robot toward the share `goal` of its travel, by at most `step`,
    /// pushing with at most `force` newtons.
    ///
    /// A part is driven like a mechanism with a force limit, not placed. Its way to the new
    /// pose is tested in stretches of at most `SWEEP`, and it stops at the last pose that does
    /// not press it deeper than `SKIN` into anything: the field's structure, a piece or
    /// another robot. What it stops at and can move (a piece, a robot) gets an impulse along
    /// the contact, no more than the force allows in one tick and no more than brings it up to
    /// the part's own speed; the robot that owns the part gets the opposite impulse. So a part
    /// follows what gives way, stalls against what does not, and never appears inside either.
    /// A move that does not press deeper is always allowed, so a part can leave what it is in.
    pub(crate) fn move_parts(
        &mut self,
        id: RigidBodyHandle,
        goal: &[f32],
        step: &[f32],
        force: &[f32],
    ) {
        let Some(n) = self.movers.iter().position(|m| m.body == id) else {
            return;
        };
        let body = *self.bodies[id].position();
        for k in 0..self.movers[n].list.len() {
            let push = force.get(k).copied().unwrap_or(0.).max(0.);
            self.movers[n].force[k] = push;
            let m = &self.movers[n];
            let now = m.at[k];
            let reach = step.get(k).copied().unwrap_or(0.).max(0.);
            let want = goal.get(k).copied().unwrap_or(0.).clamp(0., 1.);
            let to = now + (want - now).clamp(-reach, reach);
            if to == now {
                continue;
            }
            let riders = m.riders(k);
            let (first, last) = (m.poses(k, now), m.poses(k, to));
            // The farthest any corner travels decides how many stretches the way is cut into.
            let travel = m.travel(&riders, &first, &last);
            let cuts = ((travel / SWEEP).ceil() as usize).clamp(1, 64);
            let mut reached = now;
            let mut before = first;
            let mut met: Vec<Met> = vec![];
            for cut in 1..=cuts {
                // The last stretch ends at `to` itself: rounding must not take it past the end.
                let share = if cut == cuts {
                    to
                } else {
                    now + (to - now) * cut as f32 / cuts as f32
                };
                let next = self.movers[n].poses(k, share);
                met = (riders.iter())
                    .flat_map(|i| {
                        self.part_meets(
                            n,
                            *i,
                            &(body * before[*i]),
                            &(body * next[*i]),
                            to > now,
                            cuts as f32,
                        )
                    })
                    .collect();
                if !met.is_empty() {
                    break;
                }
                (reached, before) = (share, next);
            }
            if reached != now {
                self.place_part(n, k, &riders, &before, reached);
            }
            // What stopped it is pushed, within what the force can do in one tick.
            let mut left = push * DT;
            let mut pushed: Vec<RigidBodyHandle> = vec![];
            for hit in met {
                let Some(other) = hit.body.filter(|b| !pushed.contains(b)) else {
                    continue;
                };
                pushed.push(other);
                let speed = hit.speed.cap_magnitude(PUSHED);
                let own = self.bodies[id].velocity_at_point(&hit.at) + speed;
                let body = &self.bodies[other];
                let closing = (own - body.velocity_at_point(&hit.at)).dot(&hit.into);
                // Pushed one way now and another in the next tick, as between a panel and the
                // floor, a thing still gets no faster than what pushes it.
                let (now, most) = (body.linvel(), own.norm().max(body.linvel().norm()));
                let along = now.dot(&hit.into);
                let room = (along * along - now.norm_squared() + most * most).max(0.);
                let gain = closing.min(room.sqrt() - along);
                let push = (body.mass() * gain).min(left);
                if push <= 0. {
                    continue;
                }
                left -= push;
                self.bodies[other].apply_impulse_at_point(hit.into * push, hit.at, true);
                self.bodies[id].apply_impulse_at_point(-hit.into * push, hit.at, true);
            }
            self.movers[n].used[k] = push * DT - left;
        }
    }
    /// Puts part `k` and its riders where they are with it at `share` of its travel.
    fn place_part(
        &mut self,
        n: usize,
        k: usize,
        riders: &[usize],
        at: &[Isometry<f32>],
        share: f32,
    ) {
        let Self {
            movers, colliders, ..
        } = self;
        for i in riders {
            for own in &movers[n].colliders[*i] {
                colliders[*own].set_position_wrt_parent(at[*i]);
            }
        }
        movers[n].at[k] = share;
    }
    /// Lets hinged parts that are out be pushed back by more than their mechanism can hold.
    ///
    /// The contact solver knows no force limit: to it a part that has stopped is as rigid as
    /// the chassis, and a robot that drove on climbed over its own intake. So before each step
    /// every such part is looked at where the bodies are about to carry it. What it would be
    /// pressed into, or what already presses on it, asks for an impulse; the share of it that
    /// acts against the joint is held up to the force the part moves with, the same for both.
    /// Beyond that the part pushes with that force and folds in far enough not to be in the
    /// way. The rest of the impulse goes through the hinge into the robot: a level panel
    /// pushed on its end stays rigid, and so does a part that is stowed.
    ///
    /// A part that slides stays where it stopped. Its force acts along its way, so what pushes
    /// a sliding intake back pushes along the floor and lifts nothing.
    fn give_way(&mut self) {
        for n in 0..self.movers.len() {
            for k in (0..self.movers[n].list.len()).rev() {
                let hinge = self.movers[n].list[k].kind == crate::cad::JointKind::Revolute;
                if hinge && self.movers[n].at[k] > 0. {
                    self.give_part(n, k);
                }
            }
            self.movers[n].used.fill(0.);
        }
    }
    fn give_part(&mut self, n: usize, k: usize) {
        let m = &self.movers[n];
        let (id, now, most) = (m.body, m.at[k], m.force[k] * DT);
        let riders = m.riders(k);
        let body = *self.bodies[id].position();
        let still = m.poses(k, now);
        let behind = m.poses(k, now - 0.01);
        // The share of a push in the direction `into`, from the part, that folding it in eases.
        let eased = |i: usize, at: &Point<f32>, into: &Vector<f32>| {
            let spot = (body * still[i]).inverse() * at;
            let back = (body * behind[i]) * spot - at;
            back.try_normalize(1e-6).map_or(0., |back| -back.dot(into))
        };
        // What pressed on it in the last step. More than it can hold: it gives, and the robot
        // comes down as it would without the part.
        let mut load = 0.;
        for i in &riders {
            for own in &m.colliders[*i] {
                for pair in self.narrow.contact_pairs_with(*own) {
                    let sign = if pair.collider1 == *own { 1. } else { -1. };
                    for f in &pair.manifolds {
                        let push: f32 = f.points.iter().map(|p| p.data.impulse).sum();
                        let spots = &f.data.solver_contacts;
                        if push <= 0. || spots.is_empty() {
                            continue;
                        }
                        let at = spots.iter().map(|c| c.point.coords).sum::<Vector<f32>>()
                            / spots.len() as f32;
                        load += push * eased(*i, &at.into(), &(f.data.normal * sign));
                    }
                }
            }
        }
        let fall = if load > most {
            vector![0., 0., -9.81 * DT]
        } else {
            Vector::zeros()
        };
        let next = |w: &Self| {
            Isometry::translation(0., 0., fall.z * DT)
                * w.bodies[id].predict_position_using_velocity(DT)
        };
        let going = next(self);
        let hits: Vec<(usize, Met)> = (riders.iter())
            .flat_map(|i| {
                let near = self.part_nears(n, *i, &(body * still[*i]), &(going * still[*i]));
                near.into_iter().map(|hit| (*i, hit))
            })
            .collect();
        let mut left = (most - m.used[k]).max(0.);
        let mut stronger: Vec<ColliderHandle> = vec![];
        let mut given = vec![];
        for (i, hit) in hits {
            let mut share = eased(i, &hit.at, &hit.into);
            // One spot says too little about a face: a level panel that meets a wall flat with
            // its end is above its hinge at one edge and below it at the other, so folding
            // presses one of them deeper. What counts is whether the whole part gets out.
            let there = self.drift(&self.colliders[hit.what]).inverse() * going;
            let deep = |poses: &[Isometry<f32>]| {
                (m.colliders[i].iter())
                    .map(|own| {
                        let shape = self.colliders[*own].shape();
                        depth(&(there * poses[i]), shape, &self.colliders[hit.what]).0
                    })
                    .fold(0f32, f32::max)
            };
            let spot = (body * still[i]).inverse() * hit.at;
            let moved = ((body * behind[i]) * spot - hit.at).norm();
            let out = (deep(&still) - deep(&behind)) / moved.max(1e-6);
            if out.is_finite() {
                share = share.min(out);
            }
            let other = (hit.body).map_or(Vector::zeros(), |b| {
                self.bodies[b].velocity_at_point(&hit.at)
            });
            let own = self.bodies[id].velocity_at_point(&hit.at) + fall;
            let closing = (own - other).dot(&hit.into);
            if share <= 1e-3 || closing <= 0. {
                continue;
            }
            // The impulse that stops them from closing. A piece that cannot get out of the
            // way asks for as much as what is behind it.
            let mine = self.mobility(id, &hit.at, &hit.into);
            let its = (hit.body).map_or(0., |b| self.mobility(b, &hit.at, &hit.into));
            let free = closing / (mine + its);
            let stop = match hit.body {
                Some(b) if self.backed(b, id, &hit.into, BACKED) => closing / mine,
                _ => free,
            };
            if stop * share <= left {
                left -= stop * share;
                continue;
            }
            let push = free.min(left / share);
            left -= push * share;
            stronger.push(hit.what);
            given.push((hit, push));
        }
        if stronger.is_empty() {
            return;
        }
        for (hit, push) in given {
            if let Some(b) = hit.body {
                self.bodies[b].apply_impulse_at_point(hit.into * push, hit.at, true);
            }
            self.bodies[id].apply_impulse_at_point(-hit.into * push, hit.at, true);
        }
        // It folds in until what is stronger no longer reaches it in this step. A soft piece
        // may stay as squeezed as it is.
        let going = next(self);
        let clear = |poses: &[Isometry<f32>]| {
            stronger.iter().all(|what| {
                let c = &self.colliders[*what];
                let soft = (c.parent()).is_some_and(|b| self.deformed().any(|(s, _)| s == b));
                let there = self.drift(c).inverse() * going;
                riders.iter().all(|i| {
                    self.movers[n].colliders[*i].iter().all(|own| {
                        let shape = self.colliders[*own].shape();
                        let kept = if soft {
                            depth(&(body * still[*i]), shape, c).0
                        } else {
                            0.
                        };
                        depth(&(there * poses[*i]), shape, c).0 <= kept + 1e-4
                    })
                })
            })
        };
        let m = &self.movers[n];
        let way = m.travel(&riders, &still, &m.poses(k, 0.));
        let cuts = ((way / SWEEP).ceil() as usize).clamp(1, 64);
        let (mut reached, mut before) = (now, still.clone());
        for cut in 1..=cuts {
            let share = now * (1. - cut as f32 / cuts as f32);
            let poses = m.poses(k, share);
            // It does not fold into something else on its way.
            let blocked = riders.iter().any(|i| {
                self.part_meets(n, *i, &(body * before[*i]), &(body * poses[*i]), false, 1.)
                    .iter()
                    .any(|hit| !stronger.contains(&hit.what))
            });
            if blocked {
                break;
            }
            let last = std::mem::replace(&mut reached, share);
            before = poses;
            if clear(&before) {
                // No farther than it has to.
                let mut pressed = last;
                for _ in 0..5 {
                    let middle = (pressed + reached) / 2.;
                    let poses = m.poses(k, middle);
                    if clear(&poses) {
                        (reached, before) = (middle, poses);
                    } else {
                        pressed = middle;
                    }
                }
                break;
            }
        }
        if reached != now {
            self.place_part(n, k, &riders, &before, reached);
        }
    }
    /// Speed a unit impulse at `at` along `along` gives that spot of a body, 1/kg. 0: it does
    /// not move.
    fn mobility(&self, id: RigidBodyHandle, at: &Point<f32>, along: &Vector<f32>) -> f32 {
        let b = &self.bodies[id];
        if !b.is_dynamic() {
            return 0.;
        }
        let root = (b.mass_properties().local_mprops).world_inv_inertia_sqrt(b.rotation());
        1. / b.mass() + (root * (at - b.center_of_mass()).cross(along)).norm_squared()
    }
    /// Whether piece `id` has something behind it, seen along `into`, that does not give way:
    /// the field, a robot other than `me`, or up to `more` pieces in a row before one of those.
    fn backed(
        &self,
        id: RigidBodyHandle,
        me: RigidBodyHandle,
        into: &Vector<f32>,
        more: usize,
    ) -> bool {
        let own = self.bodies[id].colliders()[0];
        if self.colliders[own].user_data != PIECE {
            return false;
        }
        self.narrow.contact_pairs_with(own).any(|pair| {
            let (other, sign) = if pair.collider1 == own {
                (pair.collider2, 1.)
            } else {
                (pair.collider1, -1.)
            };
            // A pair outlives a piece that was just taken until the next step.
            let Some(c) = self.colliders.get(other) else {
                return false;
            };
            c.parent() != Some(me)
                && pair.manifolds.iter().any(|f| {
                    !f.data.solver_contacts.is_empty() && (f.data.normal * sign).dot(into) > FLOOR
                })
                && match c.parent().filter(|_| c.user_data == PIECE) {
                    Some(next) => more > 0 && self.backed(next, me, into, more - 1),
                    None => true,
                }
        })
    }
    /// What the body of a collider is about to do in this step, as a motion of the world.
    fn drift(&self, c: &Collider) -> Isometry<f32> {
        match c.parent().map(|b| &self.bodies[b]) {
            Some(b) if b.is_dynamic() => {
                b.predict_position_using_velocity(DT) * b.position().inverse()
            }
            _ => Isometry::identity(),
        }
    }
    /// What part `i` of mover `n` meets on its way from the world pose `from` to `to` while the
    /// other bodies move as they are about to: every collider it gets deeper into, where it
    /// first does.
    fn part_nears(&self, n: usize, i: usize, from: &Isometry<f32>, to: &Isometry<f32>) -> Vec<Met> {
        use rapier3d::parry::bounding_volume::BoundingVolume;
        let me = self.movers[n].body;
        let mut out = vec![];
        for own in &self.movers[n].colliders[i] {
            let (shape, groups) = (
                self.colliders[*own].shape(),
                self.colliders[*own].collision_groups(),
            );
            let corners = shape.compute_local_aabb().vertices();
            for (what, c) in self.colliders.iter() {
                if c.parent() == Some(me) || !groups.test(c.collision_groups()) {
                    continue;
                }
                // As seen from the other thing, which is then where it is now.
                let to = self.drift(c).inverse() * to;
                if !(shape.compute_swept_aabb(from, &to)).intersects(&c.compute_aabb()) {
                    continue;
                }
                let way = (corners.iter())
                    .map(|p| (from * p - to * p).norm())
                    .fold(0f32, f32::max);
                let cuts = ((way / SWEEP).ceil() as usize).clamp(1, 64);
                let (was, _) = depth(from, shape, c);
                for cut in 1..=cuts {
                    let t = cut as f32 / cuts as f32;
                    let at = Isometry::from_parts(
                        (from.translation.vector.lerp(&to.translation.vector, t)).into(),
                        from.rotation.nlerp(&to.rotation, t),
                    );
                    let (deep, touch) = depth(&at, shape, c);
                    if deep <= was + 1e-4 {
                        continue;
                    }
                    if let Some((at, into)) = touch {
                        out.push(Met {
                            what,
                            body: c.parent().filter(|_| !ground(c)),
                            at,
                            into,
                            speed: Vector::zeros(),
                        });
                    }
                    break;
                }
            }
        }
        out
    }
    /// What part `i` of mover `n` would be pressed into by going from the world pose `from` to
    /// `to`: every collider of another body or of the field that it would be deeper in than
    /// `SKIN`, and deeper than it is now.
    fn part_meets(
        &self,
        n: usize,
        i: usize,
        from: &Isometry<f32>,
        to: &Isometry<f32>,
        outward: bool,
        cuts: f32,
    ) -> Vec<Met> {
        use rapier3d::parry::bounding_volume::BoundingVolume;
        let me = self.movers[n].body;
        let mut out = vec![];
        for own in &self.movers[n].colliders[i] {
            let shape = self.colliders[*own].shape();
            let bounds = shape.compute_aabb(to);
            for (what, c) in self.colliders.iter() {
                if c.parent() == Some(me)
                    || !self.colliders[*own]
                        .collision_groups()
                        .test(c.collision_groups())
                    || !bounds.intersects(&c.compute_aabb())
                {
                    continue;
                }
                let (deep, touch) = depth(to, shape, c);
                if deep <= SKIN {
                    continue;
                }
                let (was, _) = depth(from, shape, c);
                // A shape with no depth to measure counts as deep wherever it is touched: such
                // a part may fold in through it, never out.
                let deeper = if deep.is_finite() {
                    deep > was + 1e-4
                } else {
                    was <= SKIN || outward
                };
                if !deeper {
                    continue;
                }
                let middle = bounds.center();
                let (at, into) = touch.unwrap_or_else(|| {
                    let toward = c.compute_aabb().center() - middle;
                    (middle, toward.try_normalize(1e-6).unwrap_or_else(Vector::z))
                });
                // How fast that spot of the part moves on the robot: this stretch is one of
                // `cuts` it would cover in the tick.
                let speed = (to * (from.inverse() * at) - at) * (cuts / DT);
                out.push(Met {
                    what,
                    body: c.parent().filter(|_| !ground(c)),
                    at,
                    into,
                    speed,
                });
            }
        }
        out
    }
    /// A sphere of radius `r` at `at` touches nothing but, perhaps, the moving parts of robot
    /// `id`: a piece that leaves that robot's own arm is not held back by the arm.
    pub(crate) fn clear_of(&self, at: V, r: f32, id: RigidBodyHandle) -> bool {
        let own: Vec<ColliderHandle> = (self.movers.iter())
            .filter(|m| m.body == id)
            .flat_map(|m| m.colliders.iter().flatten().copied())
            .collect();
        self.clear_but(at, r, &own)
    }
    /// The electrical side of a robot with `power`.
    pub(crate) fn rig(&self, id: RigidBodyHandle) -> Option<&Rig> {
        self.traction.iter().find(|t| t.body == id)?.rig.as_deref()
    }
    pub(crate) fn rig_mut(&mut self, id: RigidBodyHandle) -> Option<&mut Rig> {
        self.traction
            .iter_mut()
            .find(|t| t.body == id)?
            .rig
            .as_deref_mut()
    }
    /// Yaw acceleration the drive code of a robot with `power` can count on, rad/s².
    pub(crate) fn yaw_accel(&self, id: RigidBodyHandle) -> Option<f32> {
        let t = self.traction.iter().find(|t| t.body == id)?;
        let b = &self.bodies[id];
        let inertia = b.mass_properties().local_mprops.principal_inertia().z;
        let mass = b.mass() + t.payload;
        Some(
            t.rig
                .as_ref()?
                .wheels
                .yaw_accel(mass, inertia, t.grip * self.surface_grip),
        )
    }
    /// One tick of a robot with `power`: battery, motors, wheels and what the carpet does to it.
    /// `goal` is the planar velocity and yaw rate asked for, None while the wheels do nothing.
    fn run_rig(&mut self, k: usize, goal: Option<(Vector<f32>, f32)>, ground: Option<Vector<f32>>) {
        let id = self.traction[k].body;
        let slope = goal.and_then(|_| self.slope_gravity(id));
        let t = &mut self.traction[k];
        let rig = t.rig.as_mut().expect("the caller checked");
        let b = &mut self.bodies[id];
        let Some((want, turn)) = goal else {
            rig.tick(None);
            return;
        };
        let [ahead, left, up] =
            [Vector::x(), Vector::y(), Vector::z()].map(|axis: Vector<f32>| b.rotation() * axis);
        let slope = slope.unwrap_or_else(Vector::zeros);
        // The surface normal from gravity's part along it.
        let normal = {
            let down = vector![0., 0., -drivetrain::GRAVITY] - slope;
            -down.normalize()
        };
        let own = &b.mass_properties().local_mprops;
        let (com, inertia) = (own.local_com, own.principal_inertia().z);
        let mass = b.mass() + t.payload;
        let v = b.linvel() + slope * DT;
        // On a sliding block the wheels see the robot's speed over the block.
        let v = ground.map_or(v, |g| v - g);
        let com = [com.x, com.y, com.z + t.height / 2.];
        let chassis = wheels::Chassis {
            v: [v.dot(&ahead), v.dot(&left)],
            spin: b.angvel().dot(&up),
            mass,
            inertia,
            com,
            grip: t.grip * self.surface_grip,
            press: normal.z,
            lean: [ahead.dot(&normal), left.dot(&normal)],
        };
        let flat = [ahead, left].map(|a| vector![a.x, a.y, 0.].normalize());
        let command = Command {
            v: flat.map(|a| want.dot(&a)),
            spin: turn,
        };
        let out = rig.tick(Some((chassis, command)));
        // The body keeps the chassis mass, so the pieces it carries lower the force instead. The
        // force acts where the tyres touch the carpet: its arm to the centre of mass is what
        // lifts the front wheels under hard acceleration and tips a tall robot.
        let push = (ahead * out.force[0] + left * out.force[1]) * (b.mass() / mass);
        b.reset_forces(false);
        b.reset_torques(false);
        b.add_force(push, true);
        b.add_torque(up * out.torque + (up * -com[2]).cross(&push), true);
    }
    /// Sets the mass of held pieces a force-model robot carries. No effect on legacy robots.
    pub(crate) fn set_payload(&mut self, id: RigidBodyHandle, mass: f32) {
        if let Some(t) = self.traction.iter_mut().find(|t| t.body == id) {
            t.payload = mass;
        }
    }
    /// Disables a force-model robot for this tick: commands still waiting out their response
    /// delay are dropped and the drivetrain gets a zero command, so the robot stops at its brake
    /// limit. No effect on legacy robots.
    pub(crate) fn halt(&mut self, id: RigidBodyHandle, p: &Profile) {
        let Some(t) = self.traction.iter_mut().find(|t| t.body == id) else {
            return;
        };
        t.line.clear();
        t.yaw.clear();
        self.drive(id, p, Vector::zeros(), 0.)
    }
    pub fn ball(&mut self, p: &Piece, at: V, vel: V) -> RigidBodyHandle {
        let id = self.bodies.insert(
            RigidBodyBuilder::dynamic()
                .translation(at.into())
                .linvel(vel.into())
                .ccd_enabled(true)
                .angular_damping(p.angular_damping.unwrap_or(1.2))
                .linear_damping(p.linear_damping.unwrap_or(0.)),
        );
        let collider = if let Some(shape) = &p.shape {
            let hull = |q: &[V]| {
                ColliderBuilder::convex_hull(&q.iter().map(|v| Point::from(*v)).collect::<Vec<_>>())
                    .expect("validated: the points enclose a volume")
            };
            match shape {
                PieceShape::Box { size: [x, y, z] } => {
                    ColliderBuilder::cuboid(x / 2., y / 2., z / 2.)
                }
                PieceShape::Frustum { .. } | PieceShape::Ellipsoid { .. } => {
                    hull(&shape.points(p.radius))
                }
                PieceShape::Hull { parts } if parts.len() == 1 => hull(&parts[0]),
                PieceShape::Hull { parts } => ColliderBuilder::compound(
                    parts
                        .iter()
                        .map(|q| (Isometry::identity(), hull(q).shape))
                        .collect(),
                ),
            }
        } else if let Some(t) = &p.tube {
            // Twelve tangent wall segments leave the bore open. The long axis is local Z.
            let angle = std::f32::consts::TAU / 12.;
            let mid = (p.radius + t.bore) / 2.;
            let wall = SharedShape::cuboid(
                (p.radius - t.bore) / 2.,
                p.radius * (angle / 2.).tan(),
                t.length / 2.,
            );
            ColliderBuilder::compound(
                (0..12)
                    .map(|j| {
                        let a = j as f32 * angle;
                        (
                            Isometry::new(
                                vector![mid * a.cos(), mid * a.sin(), 0.],
                                vector![0., 0., a],
                            ),
                            wall.clone(),
                        )
                    })
                    .collect(),
            )
        } else {
            ColliderBuilder::ball(p.radius)
        };
        // Only a field with an intake that moves tells piece types apart for collisions.
        let collider = match self.kinds.iter().position(|id| *id == p.id) {
            Some(kind) => {
                collider.collision_groups(InteractionGroups::new(mouth(kind), Group::ALL))
            }
            None => collider,
        };
        self.colliders.insert_with_parent(
            collider
                .user_data(PIECE)
                .mass(p.mass)
                .friction(p.friction)
                .restitution(p.bounce),
            id,
            &mut self.bodies,
        );
        if let Some(s) = &mut self.soften {
            s.add(id, p);
        }
        id
    }
    pub fn clear(&self, at: V, r: f32) -> bool {
        self.clear_but(at, r, &[])
    }
    fn clear_but(&self, at: V, r: f32, skip: &[ColliderHandle]) -> bool {
        let sphere = Ball::new(r);
        let pos = Isometry::translation(at[0], at[1], at[2]);
        let bounds = sphere.compute_aabb(&pos);
        !self.colliders.iter().any(|(handle, c)| {
            use rapier3d::parry::bounding_volume::BoundingVolume;
            !skip.contains(&handle)
                && bounds.intersects(&c.compute_aabb())
                && rapier3d::parry::query::intersection_test(&pos, &sphere, c.position(), c.shape())
                    .unwrap_or(true)
        })
    }
    /// Where a piece of bounding radius `r` can be released for a declared spot: there, or just
    /// off the floor when the spot has the piece resting on it, which `clear` counts as touching.
    /// None while something is in the way.
    pub fn release_spot(&self, at: V, r: f32) -> Option<V> {
        if self.clear(at, r) {
            return Some(at);
        }
        let lifted = [at[0], at[1], r + 1e-3];
        (at[2] < lifted[2] && self.clear(lifted, r)).then_some(lifted)
    }
    /// A chassis of `size` centred at `at` and turned to `yaw` touches no fixed part of the
    /// field, there or lifted straight up by as much as `rise`. Parts under 6 cm (base plates,
    /// feet) are driven over and do not count.
    pub fn fits(&self, at: [f32; 2], yaw: f32, size: V, rise: f32) -> bool {
        let half = (size[2] + rise - 0.06) / 2.;
        let shape = Cuboid::new(vector![size[0] / 2., size[1] / 2., half]);
        let pos = Isometry::new(vector![at[0], at[1], 0.06 + half], Vector::z() * yaw);
        !self.colliders.iter().any(|(_, c)| {
            c.parent().is_none_or(|b| {
                self.bodies[b].is_kinematic()
                    || self.bodies[b].is_fixed() && c.user_data & MOVING == 0
            }) && rapier3d::parry::query::intersection_test(&pos, &shape, c.position(), c.shape())
                .unwrap_or(true)
        })
    }
    /// Pieces deforming now: each one's body and the matrix, by rows in world axes, that takes its
    /// resting shape to the shape it has.
    pub(crate) fn deformed(&self) -> impl Iterator<Item = (RigidBodyHandle, [f32; 9])> + '_ {
        self.soften.iter().flat_map(|s| s.deformed())
    }
    pub fn remove(&mut self, id: RigidBodyHandle) {
        if let Some(s) = &mut self.soften {
            s.remove(id);
        }
        self.bodies.remove(
            id,
            &mut self.islands,
            &mut self.colliders,
            &mut self.joints,
            &mut self.multi,
            true,
        );
    }
    /// The robot's chassis rests on a fixed surface facing up (normal z above `FLOOR`): the
    /// carpet, a ramp or a platform. Contacts with pieces and other robots do not count.
    pub(crate) fn supported(&self, id: RigidBodyHandle) -> bool {
        let wheel = self.bodies[id].colliders()[0];
        self.narrow.contact_pairs_with(wheel).any(|pair| {
            let other = if pair.collider1 == wheel {
                pair.collider2
            } else {
                pair.collider1
            };
            pair.has_any_active_contact
                && self.colliders.get(other).is_some_and(ground)
                && pair
                    .manifolds
                    .iter()
                    .any(|m| on_wheels(m, pair.collider1 == wheel))
        })
    }
    /// Part of gravity along the fixed surface a robot stands on, m/s². None on level ground
    /// (the surface normal within about 0.06° of vertical) and when nothing facing up supports
    /// it. Several supporting surfaces (a ramp foot) use their mean normal.
    fn slope_gravity(&self, id: RigidBodyHandle) -> Option<Vector<f32>> {
        let wheel = self.bodies[id].colliders()[0];
        let mut up = Vector::zeros();
        for pair in self.narrow.contact_pairs_with(wheel) {
            let other = if pair.collider1 == wheel {
                pair.collider2
            } else {
                pair.collider1
            };
            if !pair.has_any_active_contact || self.colliders.get(other).is_none_or(|c| !ground(c))
            {
                continue;
            }
            let first = pair.collider1 == wheel;
            for m in pair.manifolds.iter().filter(|m| on_wheels(m, first)) {
                up += m.data.normal * if first { -1. } else { 1. };
            }
        }
        let n = up.try_normalize(1e-6)?;
        if n.x.hypot(n.y) < 1e-3 {
            return None;
        }
        let g = vector![0., 0., -drivetrain::GRAVITY];
        Some(g - n * g.dot(&n))
    }
    /// Velocity of the sliding block a robot stands on, in the floor plane. None on anything
    /// that is not moving, and always under the first engine rules.
    fn ground_velocity(&self, id: RigidBodyHandle) -> Option<Vector<f32>> {
        if !self.carry || self.slides.is_empty() {
            return None;
        }
        let wheel = self.bodies[id].colliders()[0];
        for pair in self.narrow.contact_pairs_with(wheel) {
            let first = pair.collider1 == wheel;
            let other = if first {
                pair.collider2
            } else {
                pair.collider1
            };
            if !pair.has_any_active_contact || !pair.manifolds.iter().any(|m| on_wheels(m, first)) {
                continue;
            }
            let Some(body) = self.colliders.get(other).and_then(|c| c.parent()) else {
                continue;
            };
            if self.slides.iter().any(|s| s.body == body) {
                let v = self.bodies[body].linvel();
                if v.x != 0. || v.y != 0. {
                    return Some(vector![v.x, v.y, 0.]);
                }
            }
        }
        None
    }
    /// Drives one robot toward a planar velocity and yaw rate for this tick.
    ///
    /// Legacy robots: a velocity change capped at `min(accel, grip g) DT`, applied as a
    /// mass-scaled impulse, and a 12 rad/s² yaw slew. Robots with `drivetrain` use the
    /// force-limited response of FIDELITY_SPEC 2.1 instead; see `sim::drivetrain`.
    pub fn drive(&mut self, id: RigidBodyHandle, p: &Profile, desired: Vector<f32>, turn: f32) {
        let slot = self.traction.iter().position(|t| t.body == id);
        // The command is delayed before the support gate: it ages whether or not the wheels grip.
        let (desired, turn) = match slot {
            Some(k) => self.traction[k].command(desired, turn),
            None => (desired, turn),
        };
        let supported = self.supported(id);
        if let Some(k) = slot.filter(|k| self.traction[*k].rig.is_some()) {
            let upright = (self.bodies[id].rotation() * Vector::z()).z >= UPRIGHT;
            let goal = (
                desired.cap_magnitude(p.speed),
                turn.clamp(-p.yaw_rate, p.yaw_rate),
            );
            let ground = self.ground_velocity(id);
            self.run_rig(k, (supported && upright).then_some(goal), ground);
            return;
        }
        let ground = self.ground_velocity(id);
        let b = &mut self.bodies[id];
        if !supported || (b.rotation() * Vector::z()).z < UPRIGHT {
            return;
        }
        let dir = forward(b);
        let target = if p.drive == Drive::Differential {
            dir * desired.dot(&dir)
        } else {
            desired
        };
        // The robot's speed as its wheels see it: over the block it stands on.
        let seen = ground.map_or(*b.linvel(), |g| b.linvel() - g);
        let Some(k) = slot else {
            let mut dv = target.cap_magnitude(p.speed) - seen;
            dv.z = 0.;
            let dv = dv.cap_magnitude(p.accel.min(p.grip * 9.81) * DT);
            b.apply_impulse(dv * b.mass(), true);
            let mut av = *b.angvel();
            av.z += (turn.clamp(-p.yaw_rate, p.yaw_rate) - av.z).clamp(-12. * DT, 12. * DT);
            b.set_angvel(av, true);
            return;
        };
        let t = &self.traction[k];
        // A command above the speed the drivetrain can reach asks for that speed.
        let top = drivetrain::reachable_speed(&t.model).map_or(p.speed, |v| v.min(p.speed));
        let mut dv = target.cap_magnitude(top) - seen;
        dv.z = 0.;
        // The force available for a change falls with the speed the robot already has along
        // that change. On a straight line this is its speed; steering at speed keeps authority.
        let planar = vector![seen.x, seen.y, 0.];
        let along = dv.try_normalize(1e-9).map_or(0., |d| planar.dot(&d));
        // A change that opposes the motion brakes, and only until that motion is gone.
        let step = drivetrain::step(
            &t.model,
            p.grip,
            self.surface_grip,
            along,
            b.mass() + t.payload,
            DT,
        );
        // On a slope the frictionless contact leaves the in-plane part of gravity to the tyres:
        // within the same limit they also supply the change that cancels what gravity adds
        // along the surface during this step. So a zero command holds the robot on any slope its
        // standstill force and traction can hold, and climbing or descending changes its net
        // acceleration by g sin θ. On level ground the term is exactly zero.
        let hold = self.slope_gravity(id).map_or(Vector::zeros(), |g| -g * DT);
        let b = &mut self.bodies[id];
        // The step is a velocity change of the loaded robot. The rigid body keeps the chassis
        // mass, so scaling the change by it yields exactly that change.
        let total = (dv + hold).cap_magnitude(step);
        // The part that cancels gravity is a force through the step, integrated with gravity in
        // each solver substep; an impulse at the start of the step would move the robot uphill
        // on the substeps before gravity caught up. The rest is the impulse it always was.
        let against = hold.cap_magnitude(step);
        b.reset_forces(false);
        b.add_force(against * (b.mass() / DT), true);
        b.apply_impulse((total - against) * b.mass(), true);
        let slew = drivetrain::yaw_accel(&t.model) * DT;
        let mut av = *b.angvel();
        av.z += (turn.clamp(-p.yaw_rate, p.yaw_rate) - av.z).clamp(-slew, slew);
        b.set_angvel(av, true)
    }
    pub fn step(&mut self) {
        self.move_slides();
        self.give_way();
        let mut soften = self.soften.take();
        if let Some(s) = &mut soften {
            s.prepare(self);
        }
        let parameters = IntegrationParameters {
            dt: DT,
            ..Default::default()
        };
        // Legacy worlds keep the exact call they always made: no hooks at all.
        let frictionless = Frictionless(&self.traction);
        let hooks: &dyn PhysicsHooks = if self.traction.is_empty() {
            &()
        } else {
            &frictionless
        };
        self.pipeline.step(
            &vector![0., 0., -9.81],
            &parameters,
            &mut self.islands,
            &mut self.broad,
            &mut self.narrow,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.joints,
            &mut self.multi,
            &mut self.ccd,
            None,
            hooks,
            &(),
        );
        for t in &mut self.traction {
            // The slope hold force lasts one step: a tick without a drive call has none.
            self.bodies[t.body].reset_forces(false);
            if let Some(rig) = &mut t.rig {
                self.bodies[t.body].reset_torques(false);
                // The arm holds the robot: the battery still runs everything but the wheels.
                if !t.commanded {
                    rig.tick(None);
                }
            }
            // A tick without a drive call (climbing, disabled and latched) is a zero command.
            if !t.commanded {
                t.command(Vector::zeros(), 0.);
            }
            t.commanded = false;
        }
        if let Some(s) = &mut soften {
            s.finish(self);
        }
        self.soften = soften;
    }
}
pub fn forward(b: &RigidBody) -> Vector<f32> {
    let yaw = b.rotation().euler_angles().2;
    vector![yaw.cos(), yaw.sin(), 0.]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn configurable_floor_and_perimeter() {
        let mut s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let crossing = |season: &Season| {
            let mut w = Physics::field(season);
            let h = w.ball(&season.piece, [9.6, 2., 1.0], [4., 0., 0.]);
            for _ in 0..20 {
                w.step();
            }
            w.bodies[h].translation().x
        };
        assert!(crossing(&s) > 10.);
        s.perimeter_height = Some(1.5);
        s.floor_friction = Some(0.25);
        s.validate().unwrap();
        assert!(crossing(&s) < 10.);
        assert!(Physics::field(&s)
            .colliders
            .iter()
            .any(|(_, c)| c.friction() == 0.25));
        s.perimeter_height = Some(-1.);
        assert!(s.validate().is_err());
    }
    /// A piece crushed 0.12 m into the floor (as in a pile under a robot) falls out underneath
    /// the first 0.2 m slab and is pushed back up by the 2 m floor of engine rules 2. Shown on
    /// two bundled seasons with different pieces.
    #[test]
    fn a_piece_pressed_into_the_floor_comes_back_up_under_engine_rules_2() {
        for file in [
            include_str!("../seasons/range.json"),
            include_str!("../seasons/stack.json"),
        ] {
            let mut s: Season = serde_json::from_str(file).unwrap();
            let lowest = |season: &Season| {
                let mut w = Physics::field(season);
                let h = w.ball(&season.piece, [3., 2., -0.12], [0., 0., 0.]);
                let mut low = f32::MAX;
                for _ in 0..150 {
                    w.step();
                    low = low.min(w.bodies[h].translation().z);
                }
                (low, w.bodies[h].translation().z)
            };
            let (low, end) = lowest(&s);
            assert!(low < -1., "{}: the first floor lets it out: {low}", s.id);
            assert!(end < -1.);
            s.engine_rules = Some(2);
            s.validate().unwrap();
            let (low, end) = lowest(&s);
            assert!(
                low > -0.13 && end > 0.,
                "{}: back on the floor: {low} {end}",
                s.id
            );
        }
    }
    /// A seesaw: a deck pinned to the field at its centre, with a flap pinned to its +x edge.
    fn seesaw() -> Season {
        let mut s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let deck: Block = serde_json::from_value(serde_json::json!({
            "id": "deck", "center": [5., 3.5, 0.3], "size": [2., 1., 0.04], "pitch": 0.,
            "hinge": {"limit": 0.2, "mass": 10., "damping": 5.}}))
        .unwrap();
        let flap: Block = serde_json::from_value(serde_json::json!({
            "id": "flap", "center": [6.4, 3.5, 0.3], "size": [0.8, 1., 0.02], "pitch": 0.,
            "hinge": {"limit": 1.2, "mass": 2., "pivot": [-0.4, 0., 0.], "to": "deck"}}))
        .unwrap();
        s.blocks.extend([deck, flap]);
        s
    }
    #[test]
    fn a_hinged_deck_tips_to_its_limit_under_a_load_and_carries_its_flap() {
        let s = seesaw();
        s.validate().unwrap();
        let mut w = Physics::field(&s);
        let (deck, flap) = (s.blocks.len() - 2, s.blocks.len() - 1);
        let mut heavy = s.piece.clone();
        heavy.mass = 20.;
        heavy.radius = 0.15;
        // Lands on the -x end, 0.8 m from the pivot.
        w.ball(&heavy, [4.2, 3.5, 0.6], [0.; 3]);
        // The ball rolls off once the deck tips, so watch the whole run.
        let (mut most, mut low, mut high) = (0f32, 1f32, 0f32);
        for _ in 0..150 {
            w.step();
            most = most.max(w.tilt(deck).unwrap());
            let pose = w.hinged_pose(deck).unwrap();
            low = low.min((pose * point![-1., 0., 0.]).z);
            high = high.max((pose * point![1., 0., 0.]).z);
            // The flap stays pinned to the deck's +x edge wherever it goes.
            let edge = pose * point![1., 0., 0.];
            let hinge = w.hinged_pose(flap).unwrap() * point![-0.4, 0., 0.];
            assert!((edge - hinge).norm() < 0.01, "{edge} {hinge}");
        }
        // The loaded end went down as far as the limit lets it (sin 0.2 = 0.199) and no further.
        assert!((low - (0.3 - 0.199)).abs() < 0.02, "{low}");
        assert!(high > 0.45, "{high}");
        assert!(most < 0.22, "{most}");
        // The snapshot pose of each moving block is its body's pose.
        let moved: Vec<_> = w.moving_blocks().map(|(k, _)| k).collect();
        assert_eq!(moved, vec![deck, flap]);
    }
    /// A flap pinned at one edge and let go level. Undamped it falls to its limit in a fifth
    /// of a second (a hinged plank starts at 3g/2L, 75 rad/s²); it used to creep at 0.16 rad/s
    /// because a motor with zero gains is a stiff constraint in Rapier. Damped, it falls at
    /// about the torque over the damping (13.4 N·m over 20 N·m·s/rad, 0.67 rad/s).
    #[test]
    fn an_undamped_hinge_swings_freely_and_a_damped_one_at_its_rate() {
        let fall = |damping: Option<f32>| {
            let mut s: Season =
                serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
            s.blocks.push(
                serde_json::from_value(serde_json::json!({
                "id": "flap", "center": [5., 3.5, 1.0], "size": [0.39, 1., 0.012], "pitch": 0.,
                "hinge": {"limit": 1.5, "mass": 7., "damping": damping,
                    "pivot": [-0.195, 0., 0.]}}))
                .unwrap(),
            );
            let mut w = Physics::field(&s);
            for _ in 0..20 {
                w.step();
            }
            w.tilt(s.blocks.len() - 1).unwrap()
        };
        assert!(fall(None) > 0.6, "undamped: {}", fall(None));
        assert!(fall(Some(0.)) > 0.6, "damping 0: {}", fall(Some(0.)));
        let damped = fall(Some(20.));
        assert!((0.1..0.17).contains(&damped), "damped: {damped}");
    }
    /// Charged Up's station: 0.39 m ramps on a deck that tips 15 degrees. The raised end's ramp
    /// stands at 63 degrees, where a friction of 0.5 locks its foot: it props the deck up even
    /// against centering springs. The manual has the ramps slide and the empty deck return to
    /// level (within 2.5 degrees), which takes a slippery foot and a spring.
    #[test]
    fn a_tipped_deck_returns_to_level_on_springs_and_sliding_ramps() {
        let rest = |friction: Option<f32>, stiffness: Option<f32>| {
            let mut s: Season =
                serde_json::from_str(include_str!("../tests/fixtures/stress/charged-up-cad.json"))
                    .unwrap();
            for h in s.blocks.iter_mut().filter_map(|b| b.hinge.as_mut()) {
                match h.to {
                    Some(_) => h.friction = friction,
                    None => h.stiffness = stiffness,
                }
            }
            let block = |id: &str| s.blocks.iter().position(|b| b.id == id).unwrap();
            let (deck, low, high) = (block("charge_0"), block("ramp_0_a"), block("ramp_0_b"));
            let mut load = s.piece.clone();
            load.mass = 60.;
            load.shape = Some(
                serde_json::from_value(serde_json::json!({"Box": {"size": [0.3, 0.3, 0.3]}}))
                    .unwrap(),
            );
            let mut w = Physics::field(&s);
            let load = w.ball(&load, [3.45, 2.74, 0.45], [0.; 3]);
            let mut most = 0f32;
            for _ in 0..200 {
                w.step();
                most = most.max(w.tilt(deck).unwrap());
            }
            assert!(most > 0.25, "a robot's weight tips it to the stop: {most}");
            // Manual 5.4: about 11 and 71.5 degrees fully tilted, both feet on the carpet.
            for (ramp, manual, outward) in [(low, 11., -1.), (high, 71.5, 1.)] {
                let angle = w.tilt(ramp).unwrap().to_degrees();
                assert!(
                    (angle - manual).abs() < 2.,
                    "ramp at {angle}, manual {manual}"
                );
                let half = s.blocks[ramp].size[0] / 2.;
                let foot = w.hinged_pose(ramp).unwrap() * point![outward * half, 0., 0.];
                assert!(foot.z.abs() < 0.02, "ramp foot {} m up", foot.z);
            }
            w.remove(load);
            for _ in 0..600 {
                w.step();
            }
            w.tilt(deck).unwrap()
        };
        let level = 0.044;
        assert!(rest(Some(0.2), Some(300.)) < level);
        assert!(rest(None, Some(300.)) > 0.15, "propped up by its ramp");
        assert!(rest(Some(0.2), None) > 0.15, "a seesaw without springs");
    }
    #[test]
    fn hinges_and_parks_are_checked() {
        let base = seesaw();
        let refuse = |edit: &dyn Fn(&mut Season), code: &str| {
            let mut s = base.clone();
            edit(&mut s);
            let e = s.validate().unwrap_err().to_string();
            assert!(e.contains(code), "{e}");
        };
        let n = base.blocks.len();
        refuse(
            &|s| s.blocks[n - 1].hinge.as_mut().unwrap().friction = Some(-0.1),
            "E_HINGE",
        );
        refuse(
            &|s| s.blocks[n - 2].hinge.as_mut().unwrap().stiffness = Some(f32::NAN),
            "E_HINGE",
        );
        refuse(
            &|s| s.blocks[n - 1].hinge.as_mut().unwrap().to = Some("rail".into()),
            "E_HINGE",
        );
        refuse(
            &|s| s.blocks[n - 1].hinge.as_mut().unwrap().to = Some("flap".into()),
            "E_HINGE",
        );
        refuse(
            &|s| s.blocks[n - 2].hinge.as_mut().unwrap().limit = 2.,
            "E_HINGE",
        );
        refuse(
            &|s| s.blocks[n - 1].hinge.as_mut().unwrap().pivot = Some([-0.5, 0., 0.]),
            "E_HINGE",
        );
        refuse(
            &|s| s.blocks[n - 1].part_of = Some("rail".into()),
            "E_HINGE",
        );
        let park = |points: i32, kind: &str| -> Station {
            serde_json::from_value(serde_json::json!({
                "id": "spot", "side": 0, "kind": kind, "center": [5., 3.5, 0.3],
                "spots": [[5., 3.5]], "tolerance": 1., "lift": 0., "points": points,
                "phases": ["practice"]}))
            .unwrap()
        };
        let mut ok = base.clone();
        ok.stations = Some(vec![park(0, "Park")]);
        ok.validate().unwrap();
        refuse(&|s| s.stations = Some(vec![park(5, "Park")]), "E_PARK");
        refuse(&|s| s.stations = Some(vec![park(0, "Place")]), "E_PARK");
        let rule = |when: serde_json::Value| -> crate::rules::Rule {
            serde_json::from_value(serde_json::json!({"id": "r", "source": "Exercise 1",
                "on": "RobotPhaseEnd", "when": when, "effects": [{"Award": 1}]}))
            .unwrap()
        };
        let mut ok = base.clone();
        ok.rules = Some(vec![rule(serde_json::json!({"All": [
            {"OnBlock": "deck"}, {"Level": {"block": "deck", "within": 0.05}}]}))]);
        ok.validate().unwrap();
        refuse(
            &|s| {
                s.rules = Some(vec![rule(
                    serde_json::json!({"Level": {"block": "rail", "within": 0.05}}),
                )])
            },
            "E_BLOCK",
        );
        refuse(
            &|s| s.rules = Some(vec![rule(serde_json::json!({"OnBlock": "nowhere"}))]),
            "E_BLOCK",
        );
    }
    /// The range piece reshaped, at 0.5 kg.
    fn shaped(s: &Season, shape: PieceShape, radius: f32) -> Piece {
        let mut p = s.piece.clone();
        p.radius = radius;
        p.mass = 0.5;
        p.shape = Some(shape);
        p
    }
    #[test]
    fn a_box_slides_to_a_stop_where_a_sphere_rolls_on() {
        let s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let mut w = Physics::field(&s);
        let cube = shaped(&s, PieceShape::Box { size: [0.24; 3] }, 0.12);
        assert_eq!(cube.height_radius(), 0.12);
        assert!((cube.extent() - 0.12 * 3f32.sqrt()).abs() < 1e-4);
        let mut ball = s.piece.clone();
        ball.radius = 0.12;
        ball.mass = 0.5;
        let b = w.ball(&cube, [3., 2., 0.121], [2., 0., 0.]);
        let r = w.ball(&ball, [3., 5., 0.121], [2., 0., 0.]);
        assert!((w.bodies[b].mass() - 0.5).abs() < 0.001);
        for _ in 0..150 {
            w.step()
        }
        let slid = w.bodies[b].translation().x - 3.;
        let rolled = w.bodies[r].translation().x - 3.;
        assert!(
            slid < 1.5 && rolled > 2. * slid,
            "box {slid} m, sphere {rolled} m"
        );
        assert!(w.bodies[b].linvel().norm() < 0.05);
        assert!((w.bodies[b].translation().z - 0.12).abs() < 0.01);
    }
    #[test]
    fn a_cone_stands_on_its_base_and_a_two_part_hull_keeps_its_mass() {
        let s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let mut w = Physics::field(&s);
        let cone = shaped(
            &s,
            PieceShape::Frustum {
                height: 0.33,
                top_radius: 0.025,
            },
            0.105,
        );
        assert!((cone.height_radius() - 0.165).abs() < 1e-5);
        assert!((cone.plan_radius() - 0.105).abs() < 1e-5);
        // An L: a 0.3 x 0.1 x 0.1 bar plus a 0.1 x 0.2 x 0.1 leg at its +x end.
        let bar = |x0: f32, x1: f32, y0: f32, y1: f32| -> Vec<V> {
            (0..8)
                .map(|k| {
                    [
                        if k & 1 == 0 { x0 } else { x1 },
                        if k & 2 == 0 { y0 } else { y1 },
                        if k & 4 == 0 { -0.05 } else { 0.05 },
                    ]
                })
                .collect()
        };
        let ell = shaped(
            &s,
            PieceShape::Hull {
                parts: vec![bar(-0.15, 0.15, -0.05, 0.05), bar(0.05, 0.15, 0.05, 0.25)],
            },
            0.1,
        );
        let c = w.ball(&cone, [3., 2., 0.166], [0.; 3]);
        let l = w.ball(&ell, [5., 2., 0.051], [0.; 3]);
        assert!((w.bodies[l].mass() - 0.5).abs() < 0.001);
        let compound = w.bodies[l].colliders()[0];
        assert_eq!(
            w.colliders[compound]
                .shape()
                .as_compound()
                .unwrap()
                .shapes()
                .len(),
            2
        );
        for _ in 0..100 {
            w.step()
        }
        // Stays upright: the up axis is still vertical, and the origin rests at half height.
        let up = w.bodies[c].rotation() * Vector::z();
        assert!(up.z > 0.999, "cone tipped: {up:?}");
        assert!((w.bodies[c].translation().z - 0.165).abs() < 0.01);
        assert!((w.bodies[l].translation().z - 0.05).abs() < 0.01);
    }
    #[test]
    fn bad_piece_shapes_are_refused() {
        let base: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let refuse = |f: &dyn Fn(&mut Piece), code: &str| {
            let mut s = base.clone();
            f(&mut s.piece);
            let e = s.validate().unwrap_err().to_string();
            assert!(e.contains(code), "{e}");
        };
        refuse(
            &|p| {
                p.shape = Some(PieceShape::Box {
                    size: [0.2, 0., 0.2],
                })
            },
            "E_SHAPE",
        );
        refuse(
            &|p| {
                p.shape = Some(PieceShape::Frustum {
                    height: 0.3,
                    top_radius: p.radius * 2.,
                })
            },
            "E_SHAPE",
        );
        // Flat points enclose no volume, lying (below the origin, so the rest height is fine)
        // or standing, alone or as one part of several; 2 mm thick is still a sheet.
        let lying = |z: f32| vec![[0., 0., z], [0.1, 0., z], [0., 0.1, z], [0.1, 0.1, z]];
        let standing = vec![
            [0., 0., -0.05],
            [0.1, 0., -0.05],
            [0., 0., 0.05],
            [0.1, 0., 0.05],
        ];
        let sheet = [lying(-0.05), lying(-0.048)].concat();
        let cube: Vec<V> = (0..8)
            .map(|k| {
                [
                    (k & 1) as f32 * 0.1 - 0.05,
                    (k >> 1 & 1) as f32 * 0.1 - 0.05,
                    (k >> 2) as f32 * 0.1 - 0.05,
                ]
            })
            .collect();
        for parts in [
            vec![lying(-0.05)],
            vec![standing],
            vec![sheet],
            vec![cube.clone(), lying(-0.05)],
        ] {
            refuse(
                &|p| {
                    p.shape = Some(PieceShape::Hull {
                        parts: parts.clone(),
                    })
                },
                "E_SHAPE",
            );
        }
        // A radius far larger than the shape would let intakes grab thin air.
        refuse(
            &|p| {
                p.radius = 0.5;
                p.shape = Some(PieceShape::Box { size: [0.1; 3] })
            },
            "E_SHAPE",
        );
        refuse(
            &|p| {
                p.tube = Some(Tube {
                    length: 0.3,
                    bore: 0.02,
                });
                p.shape = Some(PieceShape::Box { size: [0.2; 3] })
            },
            "E_RANGE",
        );
        let mut s = base.clone();
        s.piece.shape = Some(PieceShape::Box { size: [0.1; 3] });
        s.piece.radius = 0.05;
        s.validate().unwrap();
        s.piece.shape = Some(PieceShape::Hull { parts: vec![cube] });
        s.validate().unwrap();
        // A post whose origin sits near its base reaches 0.4 m up: two spawned 5 cm apart on
        // the same spot overlap, two a post's height apart stack.
        let post: Vec<V> = (0..8)
            .map(|k| {
                [
                    (k & 1) as f32 * 0.1 - 0.05,
                    (k >> 1 & 1) as f32 * 0.1 - 0.05,
                    (k >> 2) as f32 * 0.41 - 0.01,
                ]
            })
            .collect();
        s.piece.shape = Some(PieceShape::Hull { parts: vec![post] });
        // The shooter's outlet must clear the taller piece.
        for r in &mut s.robots {
            r.profile.outlet[2] = 1.;
        }
        s.piece.spawns = vec![[3., 2., 0.011], [3., 2., 0.061]];
        assert!(s.validate().unwrap_err().to_string().contains("E_SPAWN"));
        s.piece.spawns[1][2] = 0.011 + 0.41;
        s.validate().unwrap();
    }
    #[test]
    fn only_the_base_of_a_cad_robot_carries_it() {
        let mut s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        s.blocks = vec![serde_json::from_value(serde_json::json!(
            {"id": "beam", "center": [5., 2.5, 0.87], "size": [0.1, 4., 0.1], "pitch": 0.}))
        .unwrap()];
        let mut r = s.robots[0].clone();
        r.profile.size[2] = 0.9;
        r.profile.outlet[2] = 0.6;
        let slab = |x: f32, z: [f32; 2]| -> Vec<V> {
            (0..8)
                .map(|k| {
                    [
                        if k & 1 == 0 { -x } else { x },
                        if k & 2 == 0 { -0.3 } else { 0.3 },
                        z[k >> 2],
                    ]
                })
                .collect()
        };
        // A shelf on a post: the robot can hang from the beam by the shelf's underside.
        r.cad = Some(
            serde_json::from_value(serde_json::json!({
                "id": "0", "name": "shelf", "base": 0.2, "joints": [],
                "placement": {"position": [0., 0., 0.], "rotation": [0., 0., 0., 1.]},
                "solids": [slab(0.03, [-0.27, 0.35]), slab(0.35, [0.35, 0.45])]
            }))
            .unwrap(),
        );
        s.robots[0] = r.clone();
        s.validate().unwrap();
        let mut w = Physics::field(&s);
        let id = w.robot(&r);
        assert_eq!(w.bodies[id].colliders().len(), 1);
        assert!((w.bodies[id].mass() - r.profile.mass).abs() < 0.001);
        for _ in 0..20 {
            w.step();
        }
        assert!(w.supported(id), "standing on the carpet");
        assert_eq!(w.resting(id), (vec![], true));
        // Hung on the beam, 0.12 m off the floor, with the beam between post and shelf edge.
        w.bodies[id].set_translation(vector![4.8, 2.5, 0.575], true);
        let before = w.bodies[id].translation().z;
        w.bodies[id].lock_rotations(true, true);
        for _ in 0..20 {
            w.step();
        }
        let z = w.bodies[id].translation().z;
        assert!((z - before).abs() < 0.02 && z > 0.56, "it hangs: {z}");
        assert!(!w.supported(id), "its wheels are in the air");
        assert_eq!(w.contacts(id).blocks, vec![0]);
        let still = *w.bodies[id].linvel();
        w.drive(id, &r.profile, vector![3., 0., 0.], 0.);
        assert_eq!(*w.bodies[id].linvel(), still);
    }
    #[test]
    fn tube_preserves_mass_and_has_an_open_bore() {
        let s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let mut w = Physics::field(&s);
        let mut sleeve = s.piece.clone();
        sleeve.radius = 0.2;
        sleeve.mass = 3.;
        sleeve.tube = Some(Tube {
            length: 0.42,
            bore: 0.12,
        });
        let h = w.ball(&sleeve, [3., 2., 0.211], [0.; 3]);
        assert!((w.bodies[h].mass() - 3.).abs() < 0.001);
        let mut bead = s.piece.clone();
        bead.radius = 0.04;
        bead.mass = 0.02;
        bead.bounce = 0.;
        let through = w.ball(&bead, [3., 2., 0.7], [0.; 3]);
        let rim = w.ball(&bead, [3.16, 2., 0.7], [0.; 3]);
        for _ in 0..55 {
            w.step()
        }
        assert!(w.bodies[through].translation().z < 0.08);
        assert!(w.bodies[rim].translation().z > 0.4);
        assert!(w.contacts(h).pieces.contains(&rim));
    }
}
