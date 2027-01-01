//! Opt-in force-limited drivetrain response. See docs/FIDELITY_SPEC.md section 2.1 and
//! docs/fidelity/drivetrain-physics.md.
//!
//! The functions here are the whole response model as pure arithmetic, so calibration, fitting
//! and tests can evaluate exactly what the engine applies. `Physics::drive` is the only caller
//! inside the simulation: humans, authored routes and bots all reach it through one path.
//! Nothing here runs for a robot without `drivetrain`.
//!
//! Per tick, for a robot that is upright on a floor-like surface:
//! 1. the translation and turn commands leave their FIFO delay lines (`response_ticks`,
//!    `yaw_response_ticks`);
//! 2. the commanded planar velocity is capped at `min(profile.speed, reachable_speed)`;
//! 3. the velocity change toward it is capped at `step(..)`: `limit(..) × DT`, where the speed
//!    that sets the available force is the robot's speed along that change, and a change that
//!    opposes the motion uses the brake limit until that speed is shed;
//! 4. the yaw rate slews toward the command at `yaw_accel`.
//!
//! The floor contact of such a robot is frictionless (see `physics::Frictionless`), so these
//! limits are the net response. A zero command is therefore an active stop at the brake limit.
use super::*;

/// Standard gravity used by the engine, m/s².
pub const GRAVITY: f32 = 9.81;
/// Yaw acceleration when `yaw_accel` is absent: the legacy constant, rad/s².
pub const LEGACY_YAW_ACCEL: f32 = 12.;

/// Fitted acceleration at `speed` from a validated curve: linear between points, clamped to the
/// first and last point outside them.
pub fn curve(points: &[[f32; 2]], speed: f32) -> f32 {
    let Some(&[first, low]) = points.first() else {
        return 0.;
    };
    if speed <= first {
        return low;
    }
    for pair in points.windows(2) {
        let ([v0, a0], [v1, a1]) = (pair[0], pair[1]);
        if speed <= v1 {
            return a0 + (a1 - a0) * (speed - v0) / (v1 - v0);
        }
    }
    points[points.len() - 1][1]
}
/// Acceleration the drivetrain can produce while speeding up from `speed` (m/s, the robot's
/// planar speed along the commanded change) moving a total `mass` (kg), before the traction cap:
/// `F(v) / mass`, or the fitted curve scaled by `reference_mass / mass`.
pub fn drive_accel(d: &Drivetrain, speed: f32, mass: f32) -> f32 {
    if let (Some(points), Some(reference)) = (&d.accel_curve, d.reference_mass) {
        return curve(points, speed) * reference / mass;
    }
    let force = match d.free_speed {
        Some(free) => d.max_force * (1. - speed / free).clamp(0., 1.),
        None => d.max_force,
    };
    force / mass
}
/// Speed above which the drivetrain cannot accelerate at all: `free_speed` for a force line, or
/// where a fitted curve reaches zero and stays there. None when it always has force to spare.
pub fn reachable_speed(d: &Drivetrain) -> Option<f32> {
    match &d.accel_curve {
        Some(points) => points
            .iter()
            .rev()
            .take_while(|p| p[1] <= 0.)
            .last()
            .map(|p| p[0]),
        None => d.free_speed,
    }
}
/// Deceleration available when the command opposes the motion, before the traction cap:
/// `brake_decel`, or the standstill drive acceleration of the loaded robot when absent.
pub fn brake_accel(d: &Drivetrain, mass: f32) -> f32 {
    d.brake_decel.unwrap_or_else(|| drive_accel(d, 0., mass))
}
/// Largest acceleration the tyres can transmit on this surface, m/s².
pub fn traction_accel(grip: f32, surface_grip: f32) -> f32 {
    grip * surface_grip * GRAVITY
}
/// The acceleration limit applied this tick, m/s². `speed` is the robot's planar speed along
/// the commanded velocity change and `braking` says that change opposes the motion.
pub fn limit(
    d: &Drivetrain,
    grip: f32,
    surface_grip: f32,
    speed: f32,
    mass: f32,
    braking: bool,
) -> f32 {
    if braking {
        brake_accel(d, mass)
    } else {
        drive_accel(d, speed, mass)
    }
    .min(traction_accel(grip, surface_grip))
}
/// Largest change of planar velocity along the commanded change during one tick of `dt`
/// seconds, m/s. `along` is the robot's planar speed along that change, negative while the
/// change opposes the motion.
///
/// A change that opposes the motion sheds that speed at the brake limit. If the speed runs out
/// inside the tick, the rest of the tick speeds the robot up from rest at the drive limit, so
/// `brake_decel` never accelerates the robot: not through zero on a reversal, and not from a
/// standstill whose residual velocity happens to point against the command.
pub fn step(d: &Drivetrain, grip: f32, surface_grip: f32, along: f32, mass: f32, dt: f32) -> f32 {
    if along >= 0. {
        return limit(d, grip, surface_grip, along, mass, false) * dt;
    }
    let brake = limit(d, grip, surface_grip, 0., mass, true);
    if brake * dt <= -along {
        return brake * dt;
    }
    // Here brake > 0. Shedding `-along` took `-along / brake` of the tick.
    -along + limit(d, grip, surface_grip, 0., mass, false) * (dt + along / brake)
}
/// Peak yaw acceleration, rad/s².
pub fn yaw_accel(d: &Drivetrain) -> f32 {
    d.yaw_accel.unwrap_or(LEGACY_YAW_ACCEL)
}

/// Shooter spin-up state (FIDELITY_SPEC 2.2, `equipment.spinup_ticks`). Inert when the robot has
/// no spin-up configured.
#[derive(Default)]
pub(super) struct Spinup {
    /// Last tick fire was commanded. None before the first command.
    last: Option<u32>,
    /// Tick the wheel reaches speed for the current run of fire commands.
    ready: u32,
    /// The latest fire command was held back by the spin-up.
    held: bool,
}
impl Spinup {
    fn idle(&self, tick: u32, ticks: u32) -> bool {
        self.last.is_none_or(|last| tick - last > ticks)
    }
    /// Registers a fire command on `tick`. True when a release is allowed on this tick.
    pub fn command(&mut self, tick: u32, ticks: Option<u32>) -> bool {
        let Some(ticks) = ticks.filter(|n| *n > 0) else {
            return true;
        };
        if self.idle(tick, ticks) {
            self.ready = tick + ticks;
        }
        self.last = Some(tick);
        self.held = tick < self.ready;
        !self.held
    }
    /// A fire command was held back and its spin-up has not run out yet. Lets the one-tick
    /// command of an authored route persist until the release. A spin-up that was abandoned
    /// stops counting once its ready tick has passed.
    pub fn waiting(&self, tick: u32) -> bool {
        self.held && tick <= self.ready
    }
    /// Ticks a fire command issued now would still wait. None without spin-up.
    pub fn remaining(&self, tick: u32, ticks: Option<u32>) -> Option<u32> {
        let ticks = ticks.filter(|n| *n > 0)?;
        Some(if self.idle(tick, ticks) {
            ticks
        } else {
            self.ready.saturating_sub(tick)
        })
    }
}

impl Game {
    /// Mass the drivetrain of robot `i` accelerates: the chassis plus every piece it holds, kg.
    /// Only force-model robots use it; the rigid body itself keeps the chassis mass.
    pub fn drive_mass(&self, i: usize) -> f32 {
        self.season.robots[i].profile.mass + self.payload(i)
    }
    fn payload(&self, i: usize) -> f32 {
        self.drivers[i]
            .inventory
            .iter()
            .map(|&id| self.season.piece_at(self.balls[id].kind).mass)
            .sum()
    }
    /// Tells the physics what a force-model robot is carrying. No-op for legacy robots.
    pub(super) fn load_drivetrain(&mut self, i: usize) {
        let r = &self.season.robots[i];
        if r.drivetrain.is_some() || r.power.is_some() {
            let payload = self.payload(i);
            self.world.set_payload(self.drivers[i].body, payload);
        }
    }
    /// A disabled force-model robot holds its brakes: a zero command through the same drive
    /// call, so it stops at its brake limit, and once stopped holds on a slope its standstill
    /// force and traction can hold. Its floor contact has no skid friction to stop it
    /// otherwise. Commands still inside its response delay are dropped: a disabled robot does
    /// not act on what it was told before. Legacy robots keep sliding on the chassis skid
    /// friction exactly as before.
    pub(super) fn coast(&mut self, i: usize) {
        self.world
            .halt(self.drivers[i].body, &self.season.robots[i].profile);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn model(v: serde_json::Value) -> Drivetrain {
        let d: Drivetrain = serde_json::from_value(v).unwrap();
        assert!(d.valid());
        d
    }
    #[test]
    fn force_line_curve_and_caps() {
        let constant = model(serde_json::json!({"max_force":300.0}));
        assert_eq!(drive_accel(&constant, 0., 50.), 6.);
        assert_eq!(drive_accel(&constant, 9., 50.), 6.);
        assert_eq!(drive_accel(&constant, 0., 100.), 3.);
        let line = model(serde_json::json!({"max_force":300.0,"free_speed":4.0}));
        assert_eq!(drive_accel(&line, 0., 50.), 6.);
        assert_eq!(drive_accel(&line, 1., 50.), 4.5);
        assert_eq!(drive_accel(&line, 4., 50.), 0.);
        assert_eq!(drive_accel(&line, 7., 50.), 0.);
        // Braking defaults to the standstill drive acceleration, or the stated value.
        assert_eq!(brake_accel(&line, 50.), 6.);
        let brake = model(serde_json::json!({"max_force":300.0,"brake_decel":9.0}));
        assert_eq!(brake_accel(&brake, 50.), 9.);
        // Traction binds both ways.
        assert_eq!(limit(&brake, 0.5, 1., 0., 50., true), 0.5 * GRAVITY);
        assert_eq!(limit(&brake, 0.5, 0.8, 0., 50., false), 0.5 * 0.8 * GRAVITY);
        assert_eq!(limit(&brake, 1., 1., 0., 50., false), 6.);
        assert_eq!(yaw_accel(&brake), 12.);
    }
    #[test]
    fn a_braking_tick_hands_over_to_the_drive_limit_at_zero() {
        // 104 N on 52 kg: drive 2 m/s². Brake 25 m/s², traction 3 g above both.
        let d = model(serde_json::json!({"max_force":104.0,"brake_decel":25.0}));
        let step = |along| step(&d, 3., 1., along, 52., 0.01);
        assert_eq!(step(0.), 0.02);
        assert_eq!(step(1.), 0.02);
        // More opposing speed than one tick of braking removes: the whole tick brakes.
        assert_eq!(step(-1.), 0.25);
        assert_eq!(step(-0.25), 0.25);
        // 0.1 m/s is shed in 0.004 s; the other 0.006 s speeds up at 2 m/s².
        assert!((step(-0.1) - (0.1 + 2. * 0.006)).abs() < 1e-6);
        // A standstill with residual velocity against the command starts at the drive limit.
        assert!((step(-1e-7) - 0.02).abs() < 1e-6);
        // A weaker brake than drive is honoured the same way.
        let soft = model(serde_json::json!({"max_force":104.0,"brake_decel":0.5}));
        assert_eq!(super::step(&soft, 3., 1., -1., 52., 0.01), 0.005);
        assert!(
            (super::step(&soft, 3., 1., -0.002, 52., 0.01) - (0.002 + 2. * 0.006)).abs() < 1e-6
        );
    }
    #[test]
    fn fitted_curve_interpolates_clamps_and_scales_with_mass() {
        let fitted = model(serde_json::json!({"max_force":300.0,
            "accel_curve":[[0.0,6.0],[2.0,4.0],[4.0,1.0]],"reference_mass":50.0}));
        let points = fitted.accel_curve.as_ref().unwrap();
        assert_eq!(curve(points, 0.), 6.);
        assert_eq!(curve(points, 1.), 5.);
        assert_eq!(curve(points, 3.), 2.5);
        assert_eq!(curve(points, 4.), 1.);
        assert_eq!(curve(points, 9.), 1.);
        assert_eq!(drive_accel(&fitted, 1., 50.), 5.);
        assert_eq!(drive_accel(&fitted, 1., 100.), 2.5);
        // The curve replaces the force line entirely.
        assert_eq!(brake_accel(&fitted, 25.), 12.);
    }
    #[test]
    fn reachable_speed_is_where_force_runs_out() {
        let speed = |v| reachable_speed(&model(v));
        assert_eq!(speed(serde_json::json!({"max_force":300.0})), None);
        assert_eq!(
            speed(serde_json::json!({"max_force":300.0,"free_speed":4.0})),
            Some(4.)
        );
        // A curve that still accelerates at its last point has no ceiling of its own.
        assert_eq!(
            speed(serde_json::json!({"max_force":300.0,
            "accel_curve":[[0.0,6.0],[4.0,1.0]],"reference_mass":50.0})),
            None
        );
        // One that reaches zero is capped where the trailing run of zeros starts.
        assert_eq!(
            speed(serde_json::json!({"max_force":300.0,"free_speed":9.0,
            "accel_curve":[[0.0,6.0],[3.0,0.0],[5.0,0.0]],"reference_mass":50.0})),
            Some(3.)
        );
    }
    #[test]
    fn spinup_gates_the_first_release_only() {
        let mut s = Spinup::default();
        assert!(s.command(10, None) && s.command(10, Some(0)));
        assert_eq!(s.remaining(10, None), None);
        assert_eq!(s.remaining(10, Some(20)), Some(20));
        // Commanded from idle at tick 10: ready at 30, and stays ready while held.
        for tick in 10..30 {
            assert!(!s.command(tick, Some(20)) && s.waiting(tick + 1));
            assert_eq!(s.remaining(tick, Some(20)), Some(30 - tick));
        }
        for tick in 30..60 {
            assert!(s.command(tick, Some(20)) && !s.waiting(tick + 1));
        }
        // Twenty ticks without a command keep it spinning; the twenty-first finds it idle.
        assert_eq!(s.remaining(79, Some(20)), Some(0));
        assert_eq!(s.remaining(80, Some(20)), Some(20));
        assert!(!s.command(80, Some(20)));
        assert!(s.command(100, Some(20)));
        // A spin-up abandoned part way stops holding a route command once its time has passed.
        let mut s = Spinup::default();
        assert!(!s.command(5, Some(20)));
        assert!(s.waiting(6) && s.waiting(25) && !s.waiting(26));
        // Without a spin-up nothing is ever held.
        let mut s = Spinup::default();
        assert!(s.command(5, None) && !s.waiting(6));
    }
}
