//! Moving parts of CAD robots in a match (`RobotCad::moving`): where each joint should be for
//! what the robot does now, how fast it gets there, and what that means for the intake's reach
//! and for a bot. Robots without the list never get here.
use super::*;
use crate::cad::{moving_poses, CadMoving, JointRole};

/// Ticks a moving arm, elevator or climber takes for its whole travel on a robot without an
/// `arm` block: 1 s, the time the CAD import gives such a robot. Estimate.
const TRAVEL: u32 = 100;
/// An intake collects from this share of its way out. Estimate: a roller half way down already
/// reaches a piece, one folded in does not.
const DEPLOYED: f32 = 0.5;
/// How close a piece has to be to the front of the intake to be taken, beyond touching it, m.
/// Rigid contact leaves a gap of a few millimetres. Estimate.
const TOUCH: f32 = 0.03;
/// The most an intake pushes with on its way out or in, N. Estimate: about what a small air
/// cylinder or a current-limited motor on a deploy arm gives, enough to move pieces and far too
/// little to lift the robot (a 50 kg robot weighs 490 N). No figure for a typical robot is known.
const INTAKE_PUSH: f32 = 60.;
/// The same for an elevator or arm, N. Estimate: it lifts game pieces and its own carriage, not
/// the robot. A climber pushes with the robot's weight, since it has to carry it.
const LIFT_PUSH: f32 = 150.;
/// A bot puts its intake out this much earlier than the deploy time needs, m. Estimate.
const AHEAD: f32 = 0.5;

fn moving(r: &Robot) -> &[CadMoving] {
    r.cad.as_ref().map_or(&[], |c| &c.moving)
}
/// How far the front of the intake stands past its edge of the robot's box now, and whether it
/// is far enough out to collect. None for a robot whose CAD lists no moving intake: its reach is
/// `profile.intake`, as ever.
pub(super) fn intake_out(r: &Robot, at: &[f32]) -> Option<(f32, bool)> {
    let list = moving(r);
    let poses = moving_poses(list, at);
    let [l, w, _] = r.profile.size;
    let (dir, half) = match r.intake_edge() {
        Edge::Front => (Vector::x(), l / 2.),
        Edge::Rear => (-Vector::x(), l / 2.),
        Edge::Left => (Vector::y(), w / 2.),
        Edge::Right => (-Vector::y(), w / 2.),
    };
    let mut found = None;
    for (k, m) in list.iter().enumerate() {
        if m.role != JointRole::IntakeDeploy {
            continue;
        }
        let front = (m.solids.iter().flatten())
            .map(|p| (poses[k] * Point::from(*p)).coords.dot(&dir) - half)
            .fold(0f32, f32::max);
        let ready = at.get(k).copied().unwrap_or(0.) >= DEPLOYED;
        let (far, any) = found.unwrap_or((0f32, false));
        found = Some((far.max(front), any || ready));
    }
    found
}
/// The reach `view::at_intake` uses for a robot with a moving intake: to the front of the
/// intake where it is now. A piece touching it there is taken.
pub(super) fn intake_reach(out: f32, piece: &Piece) -> f32 {
    out + piece.extent() + TOUCH
}

impl Game {
    /// Where the intake of robot `i` is now: see `intake_out`.
    pub(super) fn intake_now(&self, i: usize) -> Option<(f32, bool)> {
        intake_out(
            &self.season.robots[i],
            self.world.parts(self.drivers[i].body),
        )
    }
    /// Joint positions of the moving parts of robot `i`, rad or m, in the order of the list.
    pub(super) fn part_positions(&self, i: usize) -> Vec<f32> {
        let at = self.world.parts(self.drivers[i].body);
        (moving(&self.season.robots[i]).iter().zip(at))
            .map(|(m, share)| m.position(*share))
            .collect()
    }
    /// One tick of the moving parts of robot `i` under the command `cmd`: the intake goes out
    /// while the robot collects, the elevator and arm while it places or climbs, the climber
    /// while it climbs, and everything folds in otherwise. While the robots coast (a disabled
    /// period) every part holds where it is. The whole travel takes the time the profile
    /// states for that mechanism: `pickup_ticks` for the intake, half of the arm's placing
    /// time for an elevator or arm and half of its climbing time for a climber, so each is out
    /// before the action it serves ends. With `power` a low battery slows them as it slows
    /// the mechanism's own timer.
    pub(super) fn move_parts(&mut self, i: usize, cmd: &Input) {
        let r = &self.season.robots[i];
        let list = moving(r);
        if list.is_empty() {
            return;
        }
        let d = &self.drivers[i];
        if self.season.phases[self.phase].control == Control::Coast {
            return;
        }
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let task = d.task.map(|(j, _, _)| stations[j].kind);
        let lifting = task.is_some() || d.reach.is_some() || d.placing;
        let climbing = task == Some(Task::Climb) || d.ascent.is_some();
        let collecting = cmd.intake && r.can(Action::Intake) && task.is_none();
        let pace = self.world.rig(d.body).map_or([1.; 4], |rig| rig.pace());
        let (place, climb) = r.arm.as_ref().map_or((TRAVEL, TRAVEL), |a| {
            (a.place_ticks.unwrap_or(a.ticks) / 2, a.ticks / 2)
        });
        let weight = r.profile.mass * drivetrain::GRAVITY;
        let mut goal = vec![];
        let mut step = vec![];
        let mut force = vec![];
        for m in list {
            let (out, ticks, pace, push) = match m.role {
                JointRole::IntakeDeploy => {
                    (collecting, r.profile.pickup_ticks, pace[0], INTAKE_PUSH)
                }
                JointRole::Climber => (climbing, climb, pace[3], weight),
                _ => (lifting, place, pace[2], LIFT_PUSH),
            };
            goal.push(f32::from(u8::from(out)));
            step.push(pace / ticks.max(1) as f32);
            // A mechanism on a low battery pushes less, as it moves slower.
            force.push(push * pace);
        }
        let body = d.body;
        self.world.move_parts(body, &goal, &step, &force);
    }
    /// A bot whose intake swings out keeps it in while it travels: it plans its way with the
    /// stowed box, so an intake that is out catches on what the plan passes closely. The intake
    /// goes out when a piece it could take is near enough to need it, and never under a
    /// structure the extended robot does not fit under.
    pub(super) fn stow_for_travel(&self, i: usize, cmd: &mut Input) {
        let r = &self.season.robots[i];
        if !cmd.intake || r.bot.is_none() || self.human == Some(i) {
            return;
        }
        let list = moving(r);
        let Some(k) = (list.iter()).position(|m| m.role == JointRole::IntakeDeploy) else {
            return;
        };
        let d = &self.drivers[i];
        let b = &self.world.bodies[d.body];
        let pos = flat((*b.translation()).into());
        if d.grid.low_at(pos) {
            cmd.intake = false;
            return;
        }
        let [l, w, _] = r.profile.size;
        let far = crate::cad::moving_extent(list, k);
        let out = (far.x - l / 2.).max(far.y - w / 2.).max(0.);
        let speed = r.profile.speed * r.bot.as_ref().map_or(1., |b| b.speed_scale);
        let near =
            l.hypot(w) / 2. + out + speed * r.profile.pickup_ticks as f32 * crate::DT + AHEAD;
        cmd.intake = self.balls.iter().any(|ball| {
            let Life::Free(id) = ball.life else {
                return false;
            };
            r.accepts(&self.season, ball.kind)
                && ball.owner.is_none_or(|o| o == r.side)
                && (flat((*self.world.bodies[id].translation()).into()) - pos).norm()
                    < near + self.season.piece_at(ball.kind).extent()
        });
    }
}
