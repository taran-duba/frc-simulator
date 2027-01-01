//! Opt-in mechanism reliability and variability. See docs/FIDELITY_SPEC.md sections 2.2 and 3
//! and docs/fidelity/reliability.md.
//!
//! Nothing here runs for a robot without `reliability`, and a field that is absent draws
//! nothing: the action succeeds on time exactly as the legacy engine does it. A field that is
//! present draws once per attempt from its own stream, keyed by the match seed, the stable
//! robot index and that robot's own attempt counter for the stream. So the k-th intake attempt
//! of a robot gets the same number whatever its shooter, its arm or any other robot did, and
//! adding one field never moves the draws of another.
//!
//! A failure only ever changes mechanism state and where a piece is. It never touches a score.
use super::*;

/// Planar speed given to a piece the intake fumbled, away from the intake edge, m/s. One
/// impulse per missed attempt, so the piece is not sitting in the identical pose for the retry.
pub const NUDGE: f32 = 0.5;
/// Launch speed ceiling, the validated maximum of `profile.launch`, m/s.
pub const LAUNCH_CEILING: f32 = 30.;
/// Second quantity of one attempt (jam duration, shot yaw): same counter, separate number.
const SECOND: u32 = 1 << 31;
/// Gap left under a fumbled piece released at floor level, m. The clearance test counts a
/// sphere that touches the carpet as overlapping it, so a release spot is never lower than one
/// piece extent plus this.
const LIFT: f32 = 1e-3;

/// Per-robot mechanism state. All zeros for a robot without `reliability`, and it stays so.
#[derive(Default)]
pub(super) struct Mechanism {
    /// Attempts made so far per stream, indexed by stream id.
    attempts: [u32; random::STREAMS],
    /// First tick the shooter may release again after a jam. 0 when it never jammed.
    pub jam_until: u32,
    /// First tick the arm may start an attempt again after a failed placement or climb.
    pub arm_until: u32,
    /// Extra arm travel drawn for the placement or climb attempt in progress.
    pub arm_extra: u32,
    /// A climb slipped and the robot has not yet started another arm attempt. While it is still
    /// off the floor (not resting on a fixed surface facing up) the arm starts nothing, so the
    /// fall is gravity alone and the next attempt lifts from where the robot landed.
    pub slipped: bool,
}
impl Mechanism {
    fn next(&mut self, stream: u32) -> u32 {
        let n = self.attempts[stream as usize];
        self.attempts[stream as usize] = n.wrapping_add(1);
        n
    }
    /// One attempt with success probability `p`. An absent probability succeeds without a draw.
    pub fn succeeds(&mut self, p: Option<f32>, seed: u32, stream: u32, robot: usize) -> bool {
        p.is_none_or(|p| random::chance(p, seed, stream, robot as u32, self.next(stream)))
    }
    /// Extra whole ticks for one attempt. An absent distribution adds nothing without a draw.
    pub fn delay(&mut self, v: Option<&Variation>, seed: u32, stream: u32, robot: usize) -> u32 {
        v.map_or(0, |v| {
            random::ticks(v, seed, stream, robot as u32, self.next(stream))
        })
    }
    /// One shot attempt. Some(ticks the feed stays blocked) when it jams.
    pub fn jam(&mut self, r: &Reliability, seed: u32, robot: usize) -> Option<u32> {
        let p = r.jam_chance?;
        let n = self.next(random::JAM);
        if !random::chance(p, seed, random::JAM, robot as u32, n) {
            return None;
        }
        // Validation requires jam_ticks whenever a jam can happen.
        let block = r.jam_ticks.as_ref().map_or(1, |v| {
            random::ticks(v, seed, random::JAM, robot as u32, n | SECOND)
        });
        Some(block.max(1) + r.recovery_ticks.unwrap_or(0))
    }
    /// Exit speed and horizontal swing (rad) of one released piece commanded at `speed`.
    /// The speed stays positive and at or below the launch ceiling.
    pub fn scatter(&mut self, r: &Reliability, seed: u32, robot: usize, speed: f32) -> (f32, f32) {
        if r.shot_speed_sd.is_none() && r.shot_yaw_sd.is_none() {
            return (speed, 0.);
        }
        let n = self.next(random::SHOT);
        let robot = robot as u32;
        // Validation keeps sd at or below 0.2 and the normal is bounded to ±4.25, so the factor
        // stays within 1 ± 0.85: the lower clamp never binds and is only a guard. A command
        // that is not a positive finite speed is left exactly as commanded.
        let out = r
            .shot_speed_sd
            .filter(|_| speed.is_finite() && speed > 0.)
            .map_or(speed, |sd| {
                (speed * (1. + sd * random::normal(seed, random::SHOT, robot, n)))
                    .clamp(speed * 0.1, LAUNCH_CEILING.max(speed))
            });
        let swing = r.shot_yaw_sd.map_or(0., |sd| {
            sd * random::normal(seed, random::SHOT, robot, n | SECOND)
        });
        (out, swing)
    }
    /// A route keeps its one-tick fire command through a jam, as it does through a spin-up.
    pub fn jammed(&self, tick: u32) -> bool {
        self.jam_until > 0 && tick <= self.jam_until
    }
}
/// Ticks a mechanism stays unavailable after a failed attempt.
pub(super) fn recovery(r: &Robot) -> u32 {
    r.reliability
        .as_ref()
        .and_then(|x| x.recovery_ticks)
        .unwrap_or(0)
}

impl Game {
    /// A placement that reached its seat did not seat: the piece leaves the gripper as a free
    /// body at the seat and falls. A seat lower than one piece extent (plus `LIFT`) above the
    /// carpet releases it at that height, resting on the carpet. When the seat is occupied by
    /// something solid it is let go up to three piece extents in front of it instead, and when
    /// no such spot is free it stays in the gripper. Either way no credit is given and the piece
    /// is never lost or duplicated.
    pub(super) fn fumble(&mut self, i: usize, j: usize) {
        let st = &self.season.stations.as_ref().unwrap()[j];
        let side = self.season.robots[i].side;
        let id = *self.drivers[i].inventory.front().unwrap();
        let kind = self.balls[id].kind;
        let piece = self.season.piece_at(kind);
        let radius = piece.extent();
        let from = *self.world.bodies[self.drivers[i].body].position();
        let center = Vector::from(st.center);
        let out = match &st.socket {
            Some(socket) => vector![socket.yaw.cos(), socket.yaw.sin(), 0.],
            None => {
                let back = from.translation.vector - center;
                vector![back.x, back.y, 0.]
                    .try_normalize(0.001)
                    .unwrap_or_else(Vector::zeros)
            }
        };
        let [l, w] = self.season.field;
        let spot = (0..4)
            .map(|k| {
                let v = center + out * (k as f32 * radius);
                [v.x, v.y, v.z.max(radius + LIFT)]
            })
            .find(|at| {
                (radius..=l - radius).contains(&at[0])
                    && (radius..=w - radius).contains(&at[1])
                    && self.world.clear_of(*at, radius, self.drivers[i].body)
            });
        if let Some(at) = spot {
            self.drivers[i].inventory.pop_front();
            let handle = self.world.ball(piece, at, [0.; 3]);
            if let Some(socket) = &st.socket {
                // It leaves in the pose it was presented in.
                self.world.bodies[handle].set_rotation(
                    rapier3d::na::UnitQuaternion::from_euler_angles(0., socket.tilt, socket.yaw),
                    true,
                );
            }
            self.balls[id] = Ball {
                kind,
                life: Life::Free(handle),
                last: Some(i),
                previous: at,
                release: Some(from),
                fresh: false,
                owner: None,
                handlers: self.balls[id].handlers,
            };
        }
        self.log("Placement failed".into(), Some(i), Some(id), side, 0);
    }
}

impl Game {
    /// Where pieces come back into play, in plan: goal returns and outlets, and feeders.
    pub(super) fn outlets(&self) -> Vec<[f32; 2]> {
        (self.season.targets.iter())
            .flat_map(|t| {
                (t.return_to.iter().copied()).chain(t.outlets.iter().flatten().map(|e| e.position))
            })
            .chain(self.season.sources.iter().flatten().map(|s| s.outlet))
            .map(|v| [v[0], v[1]])
            .collect()
    }
    /// How far from an outlet a resting piece of type `kind` has to be so that every piece
    /// still comes out: its own width, the widest piece and 0.1 m (estimate).
    pub(super) fn outlet_room(&self, kind: usize) -> f32 {
        let radius = self.season.piece_at(kind).extent();
        let widest = (self.season.pieces().map(|p| p.extent())).fold(radius, f32::max);
        2. * radius + widest + 0.1
    }
    /// The outlets alliance `side` has a reason to keep free: those a piece type comes out of
    /// that it can still score. A goal's return gives back what went into the goal, whoever
    /// owns the goal; a feeder counts only if it is the alliance's own. An outlet that only
    /// hands out pieces with nowhere left to go is left alone, or clearing it would just call
    /// the next such piece out, for ever.
    pub(super) fn wanted_outlets(&self, side: usize) -> Vec<[f32; 2]> {
        let open = |name: &Option<String>| {
            (self.season.piece_index(name.as_deref()))
                .is_some_and(|kind| self.free_places(side, kind) != Some(0))
        };
        (self.season.targets.iter())
            .filter(|t| open(&t.piece_type))
            .flat_map(|t| {
                (t.return_to.iter().copied()).chain(t.outlets.iter().flatten().map(|e| e.position))
            })
            .chain(
                (self.season.sources.iter().flatten())
                    .filter(|s| s.side == side && open(&s.piece_type))
                    .map(|s| s.outlet),
            )
            .map(|v| [v[0], v[1]])
            .collect()
    }
    /// A piece of type `kind` resting at `at` stands in the way of an outlet that alliance
    /// `side` wants free.
    pub(super) fn at_outlet(&self, side: usize, kind: usize, at: &Vector<f32>) -> bool {
        let room = self.outlet_room(kind);
        (self.wanted_outlets(side).iter()).any(|k| (k[0] - at.x).hypot(k[1] - at.y) < room)
    }
    /// Engine rules 2: a bot with an arm that holds a piece with nowhere left to score
    /// (every place station for its type is taken and no goal takes it) sets it down on the
    /// floor just ahead of itself, so it can go on with other pieces. Logged as `Put down`.
    pub(super) fn put_down_stuck(&mut self, i: usize) {
        let r = &self.season.robots[i];
        if self.season.engine_rules < Some(2)
            || r.bot.is_none()
            || self.human == Some(i)
            || !r.can(Action::Place)
            || self.season.phases[self.phase].control == Control::Coast
            || self.drivers[i].task.is_some()
        {
            return;
        }
        let Some(&id) = self.drivers[i].inventory.front() else {
            return;
        };
        let kind = self.balls[id].kind;
        if self.free_places(r.side, kind) != Some(0) {
            return;
        }
        let side = r.side;
        let piece = self.season.piece_at(kind);
        let radius = piece.extent();
        let from = *self.world.bodies[self.drivers[i].body].position();
        let ahead = from.rotation * Vector::x();
        let yaw = ahead.y.atan2(ahead.x);
        let [l, w] = self.season.field;
        // Where pieces come back into play or robots have to stand: a piece left there stops a
        // goal's returns or a feeder for the rest of the match, or takes a parking spot.
        let stations = self.season.stations.iter().flatten();
        let kept: Vec<[f32; 2]> = (self.outlets().into_iter())
            .chain(stations.flat_map(|t| {
                (t.spots.iter().flatten().copied()).chain([[t.center[0], t.center[1]]])
            }))
            .collect();
        let room = self.outlet_room(kind);
        // Ahead first, then round the robot in eighths of a turn, to the first clear spot.
        let spot = (0..8).find_map(|k| {
            let a = yaw + k as f32 * std::f32::consts::FRAC_PI_4;
            let reach = r.profile.size[0].hypot(r.profile.size[1]) / 2. + radius + 0.1;
            let v = from.translation.vector + vector![a.cos(), a.sin(), 0.] * reach;
            let at = [v.x, v.y, radius + LIFT];
            ((radius..=l - radius).contains(&at[0])
                && (radius..=w - radius).contains(&at[1])
                && !(kept.iter()).any(|k| (k[0] - at[0]).hypot(k[1] - at[1]) < room)
                && self.world.clear(at, radius))
            .then_some(at)
        });
        let Some(at) = spot else {
            return;
        };
        self.drivers[i].inventory.pop_front();
        let handle = self.world.ball(piece, at, [0.; 3]);
        self.balls[id] = Ball {
            kind,
            life: Life::Free(handle),
            last: Some(i),
            previous: at,
            release: Some(from),
            fresh: false,
            owner: None,
            handlers: self.balls[id].handlers,
        };
        self.log("Put down".into(), Some(i), Some(id), side, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rel(v: serde_json::Value) -> Reliability {
        let r: Reliability = serde_json::from_value(v).unwrap();
        assert!(r.valid());
        r
    }
    #[test]
    fn absent_fields_draw_nothing_and_present_ones_use_their_own_counter() {
        let mut m = Mechanism::default();
        let none = rel(serde_json::json!({}));
        assert!(m.succeeds(None, 1, random::INTAKE, 0));
        assert_eq!(m.delay(None, 1, random::ARM, 0), 0);
        assert_eq!(m.jam(&none, 1, 0), None);
        assert_eq!(m.scatter(&none, 1, 0, 6.4), (6.4, 0.));
        assert_eq!(m.attempts, [0; random::STREAMS]);
        // The k-th intake draw is draw(seed, INTAKE, robot, k) whatever else was drawn between.
        let mut a = Mechanism::default();
        let mut b = Mechanism::default();
        let noisy = rel(serde_json::json!({"shot_speed_sd":0.1,"shot_yaw_sd":0.1,
            "jam_chance":0.5,"jam_ticks":{"Uniform":{"min":1.0,"max":50.0}}}));
        for k in 0..200 {
            b.scatter(&noisy, 9, 3, 6.4);
            b.jam(&noisy, 9, 3);
            let expected = random::chance(0.5, 9, random::INTAKE, 3, k);
            assert_eq!(a.succeeds(Some(0.5), 9, random::INTAKE, 3), expected);
            assert_eq!(b.succeeds(Some(0.5), 9, random::INTAKE, 3), expected);
        }
        assert_eq!(a.attempts[random::INTAKE as usize], 200);
        assert_eq!(b.attempts[random::SHOT as usize], 200);
    }
    #[test]
    fn zero_scatter_is_exactly_nominal_and_scatter_stays_bounded() {
        let mut m = Mechanism::default();
        let zero = rel(serde_json::json!({"shot_speed_sd":0.0,"shot_yaw_sd":0.0}));
        for _ in 0..100 {
            assert_eq!(m.scatter(&zero, 5, 1, 6.4), (6.4, 0.));
        }
        // The normal is bounded to 4.25 sd: at the widest setting speed stays within
        // 1 ± 0.85 of the command, and never above the launch ceiling.
        let wide = rel(serde_json::json!({"shot_speed_sd":0.2,"shot_yaw_sd":0.2}));
        for _ in 0..5000 {
            let (v, yaw) = m.scatter(&wide, 5, 1, 28.);
            assert!((28. * 0.15..=LAUNCH_CEILING).contains(&v), "{v}");
            assert!(yaw.abs() <= 0.85 + 1e-6, "{yaw}");
        }
    }
    #[test]
    fn jam_duration_is_independent_of_the_jam_draw_and_includes_recovery() {
        // Uniform 1..=101 ticks: were the duration taken from the same number that decided
        // the jam (a uniform below 0.5), no duration could exceed 51.
        let r = rel(serde_json::json!({"jam_chance":0.5,"recovery_ticks":7,
            "jam_ticks":{"Uniform":{"min":1.0,"max":101.0}}}));
        let mut m = Mechanism::default();
        let blocks: Vec<u32> = (0..400).filter_map(|_| m.jam(&r, 3, 2)).collect();
        assert!(blocks.iter().all(|b| (8..=108).contains(b)));
        assert!(blocks.iter().any(|b| *b > 58 + 10));
        assert!(blocks.iter().any(|b| *b < 58 - 10));
    }
}
