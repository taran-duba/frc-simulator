use crate::{model::*, sim::drivetrain, DT};
use rapier3d::prelude::*;
use std::collections::VecDeque;
// Dynamic collider identities are independent of their collision geometry.
const PIECE: u128 = 1;
/// Chassis skid friction. The Min combine rule makes it the ceiling for every robot contact.
const SKID: f32 = 0.06;
/// The drive acts only on a surface whose normal is at least this upright, and only while the
/// chassis up vector is at least `UPRIGHT`.
const FLOOR: f32 = 0.5;
const UPRIGHT: f32 = 0.55;
/// State of one robot that opted into the force-limited drivetrain (FIDELITY_SPEC 2.1).
/// Robots without `drivetrain` have no entry and keep the legacy arithmetic untouched.
struct Traction {
    body: RigidBodyHandle,
    collider: ColliderHandle,
    model: Drivetrain,
    /// Mass of the pieces currently held, added to the chassis mass for acceleration only.
    payload: f32,
    /// Translation and turn commands waiting out their pure transport delay, oldest first.
    line: VecDeque<Vector<f32>>,
    yaw: VecDeque<f32>,
    /// A command entered the delay lines this tick.
    commanded: bool,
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
            let sign = if c.collider1 == t.collider && c.rigid_body2.is_none() {
                -1.
            } else if c.collider2 == t.collider && c.rigid_body1.is_none() {
                1.
            } else {
                continue;
            };
            if c.normal.z * sign > FLOOR && (c.bodies[t.body].rotation() * Vector::z()).z >= UPRIGHT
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
        let own = self.bodies[id].colliders()[0];
        for pair in self
            .narrow
            .contact_pairs_with(own)
            .filter(|p| p.has_any_active_contact)
        {
            let other = &self.colliders[if pair.collider1 == own {
                pair.collider2
            } else {
                pair.collider1
            }];
            if let Some(body) = other.parent() {
                if other.user_data == PIECE {
                    result.pieces.push(body)
                } else {
                    result.robots.push(body)
                }
            } else if other.user_data > 0 {
                result.blocks.push(other.user_data as usize - 1);
            }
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
                other.parent().is_none() || other.user_data == PIECE
            })
    }
    pub fn field(s: &Season) -> Self {
        let mut world = Self {
            surface_grip: s.surface_grip.unwrap_or(1.),
            ..Self::default()
        };
        let [l, w] = s.field;
        let floor = world.block([l / 2., w / 2., -0.1], [l, w, 0.2], 0., 0., 0);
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
            world.block(
                b.center,
                b.size,
                b.pitch,
                b.yaw.unwrap_or_default(),
                index as u128 + 1,
            );
        }
        world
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
        let mut chassis =
            ColliderBuilder::round_cuboid(a / 2. - 0.035, b / 2. - 0.035, c / 2. - 0.035, 0.035)
                .mass_properties(MassProperties::new(
                    Point::from(r.profile.com.unwrap_or([0.; 3])),
                    r.profile.mass,
                    vector![b * b + c * c, a * a + c * c, a * a + b * b] * (r.profile.mass / 12.),
                ))
                .friction(SKID)
                .friction_combine_rule(CoefficientCombineRule::Min);
        if r.drivetrain.is_some() {
            chassis = chassis.active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS);
        }
        let collider = self
            .colliders
            .insert_with_parent(chassis, id, &mut self.bodies);
        if let Some(model) = &r.drivetrain {
            self.traction.push(Traction {
                body: id,
                collider,
                model: model.clone(),
                payload: 0.,
                line: VecDeque::new(),
                yaw: VecDeque::new(),
                commanded: false,
            });
        }
        id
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
        let collider = if let Some(t) = &p.tube {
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
        self.colliders.insert_with_parent(
            collider
                .user_data(PIECE)
                .mass(p.mass)
                .friction(p.friction)
                .restitution(p.bounce),
            id,
            &mut self.bodies,
        );
        id
    }
    pub fn clear(&self, at: V, r: f32) -> bool {
        let sphere = Ball::new(r);
        let pos = Isometry::translation(at[0], at[1], at[2]);
        let bounds = sphere.compute_aabb(&pos);
        !self.colliders.iter().any(|(_, c)| {
            use rapier3d::parry::bounding_volume::BoundingVolume;
            bounds.intersects(&c.compute_aabb())
                && rapier3d::parry::query::intersection_test(&pos, &sphere, c.position(), c.shape())
                    .unwrap_or(true)
        })
    }
    /// A chassis of `size` centred at `at` and turned to `yaw` touches no fixed part of the
    /// field, there or lifted straight up by as much as `rise`. Parts under 6 cm (base plates,
    /// feet) are driven over and do not count.
    pub fn fits(&self, at: [f32; 2], yaw: f32, size: V, rise: f32) -> bool {
        let half = (size[2] + rise - 0.06) / 2.;
        let shape = Cuboid::new(vector![size[0] / 2., size[1] / 2., half]);
        let pos = Isometry::new(vector![at[0], at[1], 0.06 + half], Vector::z() * yaw);
        !self.colliders.iter().any(|(_, c)| {
            c.parent().is_none_or(|b| self.bodies[b].is_fixed())
                && rapier3d::parry::query::intersection_test(&pos, &shape, c.position(), c.shape())
                    .unwrap_or(true)
        })
    }
    pub fn remove(&mut self, id: RigidBodyHandle) {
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
                && self
                    .colliders
                    .get(other)
                    .is_some_and(|c| c.parent().is_none())
                && pair.manifolds.iter().any(|m| {
                    m.data.normal.z * if pair.collider1 == wheel { -1. } else { 1. } > FLOOR
                })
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
            if !pair.has_any_active_contact
                || self
                    .colliders
                    .get(other)
                    .is_none_or(|c| c.parent().is_some())
            {
                continue;
            }
            let sign = if pair.collider1 == wheel { -1. } else { 1. };
            for m in &pair.manifolds {
                let n = m.data.normal * sign;
                if n.z > FLOOR {
                    up += n;
                }
            }
        }
        let n = up.try_normalize(1e-6)?;
        if n.x.hypot(n.y) < 1e-3 {
            return None;
        }
        let g = vector![0., 0., -drivetrain::GRAVITY];
        Some(g - n * g.dot(&n))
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
        let Some(k) = slot else {
            let mut dv = target.cap_magnitude(p.speed) - b.linvel();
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
        let mut dv = target.cap_magnitude(top) - b.linvel();
        dv.z = 0.;
        // The force available for a change falls with the speed the robot already has along
        // that change. On a straight line this is its speed; steering at speed keeps authority.
        let planar = vector![b.linvel().x, b.linvel().y, 0.];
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
            // A tick without a drive call (climbing, disabled and latched) is a zero command.
            if !t.commanded {
                t.command(Vector::zeros(), 0.);
            }
            t.commanded = false;
        }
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
