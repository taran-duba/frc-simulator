use crate::{model::*, DT};
use rapier3d::prelude::*;
// Dynamic collider identities are independent of their collision geometry.
const PIECE: u128 = 1;
#[derive(Default)]
pub struct Physics {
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

    pub fn field(s: &Season) -> Self {
        let mut world = Self::default();
        let [l, w] = s.field;
        for (center, size) in [
            ([l / 2., w / 2., -0.1], [l, w, 0.2]),
            ([-0.05, w / 2., 0.3], [0.1, w, 0.6]),
            ([l + 0.05, w / 2., 0.3], [0.1, w, 0.6]),
            ([l / 2., -0.05, 0.3], [l, 0.1, 0.6]),
            ([l / 2., w + 0.05, 0.3], [l, 0.1, 0.6]),
        ] {
            world.block(center, size, 0., 0)
        }
        for (index, b) in s.blocks.iter().enumerate() {
            world.block(b.center, b.size, b.pitch, index as u128 + 1)
        }
        world
    }
    fn block(&mut self, center: V, [x, y, z]: V, pitch: f32, label: u128) {
        self.colliders.insert(
            ColliderBuilder::cuboid(x / 2., y / 2., z / 2.)
                .translation(center.into())
                .rotation(vector![0., pitch, 0.])
                .user_data(label)
                .friction(0.5),
        );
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
        self.colliders.insert_with_parent(
            ColliderBuilder::round_cuboid(a / 2. - 0.035, b / 2. - 0.035, c / 2. - 0.035, 0.035)
                .mass_properties(MassProperties::new(
                    Point::from(r.profile.com.unwrap_or([0.; 3])),
                    r.profile.mass,
                    vector![b * b + c * c, a * a + c * c, a * a + b * b] * (r.profile.mass / 12.),
                ))
                .friction(0.06)
                .friction_combine_rule(CoefficientCombineRule::Min),
            id,
            &mut self.bodies,
        );
        id
    }
    pub fn ball(&mut self, p: &Piece, at: V, vel: V) -> RigidBodyHandle {
        let id = self.bodies.insert(
            RigidBodyBuilder::dynamic()
                .translation(at.into())
                .linvel(vel.into())
                .ccd_enabled(true)
                .angular_damping(1.2),
        );
        self.colliders.insert_with_parent(
            ColliderBuilder::ball(p.radius)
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
    pub fn drive(&mut self, id: RigidBodyHandle, p: &Profile, desired: Vector<f32>, turn: f32) {
        let b = &mut self.bodies[id];
        let wheel = b.colliders()[0];
        let supported = self.narrow.contact_pairs_with(wheel).any(|pair| {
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
                && pair
                    .manifolds
                    .iter()
                    .any(|m| m.data.normal.z * if pair.collider1 == wheel { -1. } else { 1. } > 0.5)
        });
        if !supported || (b.rotation() * Vector::z()).z < 0.55 {
            return;
        }
        let dir = forward(b);
        let target = if p.drive == Drive::Differential {
            dir * desired.dot(&dir)
        } else {
            desired
        };
        let mut dv = target.cap_magnitude(p.speed) - b.linvel();
        dv.z = 0.;
        let dv = dv.cap_magnitude(p.accel.min(p.grip * 9.81) * DT);
        b.apply_impulse(dv * b.mass(), true);
        let mut av = *b.angvel();
        av.z += (turn.clamp(-p.yaw_rate, p.yaw_rate) - av.z).clamp(-12. * DT, 12. * DT);
        b.set_angvel(av, true)
    }
    pub fn step(&mut self) {
        self.pipeline.step(
            &vector![0., 0., -9.81],
            &IntegrationParameters {
                dt: DT,
                ..Default::default()
            },
            &mut self.islands,
            &mut self.broad,
            &mut self.narrow,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.joints,
            &mut self.multi,
            &mut self.ccd,
            None,
            &(),
            &(),
        );
    }
}
pub fn forward(b: &RigidBody) -> Vector<f32> {
    let yaw = b.rotation().euler_angles().2;
    vector![yaw.cos(), yaw.sin(), 0.]
}
