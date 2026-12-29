//! Four driven wheels under a chassis: motor torque against tyre grip.
//!
//! Every wheel has a speed of its own, driven by its motors and held by the carpet. The carpet can
//! push a wheel along its rolling direction and across it, together never more than grip times the
//! load on that wheel (a friction circle). So speeding up, turning and holding a line share one
//! budget, a wheel that gets more torque than it can put down spins, and a robot pushed sideways
//! slides once its tyres give up. The load moves between the wheels with acceleration and the
//! height of the centre of mass.
//!
//! A tick is solved for the chassis as a whole: the wheel forces are found together, so that each
//! wheel meets its speed target if its motor and its grip allow. Swerve wheels steer at a limited
//! rate; the wheels of a tank drive point ahead and have to scrub sideways to turn.
use super::drivetrain::GRAVITY;
use crate::cad::parts::MotorSpec;
use crate::model::*;
use crate::power::{DriveMotors, Neutral};
use crate::DT;

/// Share of the motor torque that reaches the wheel. Estimate; the bench uses the same.
pub const EFFICIENCY: f32 = 0.9;
/// Rolling drag as a share of weight. Derived: FRC team 6328's 2025 code feeds 5 A per motor to
/// keep rolling (Kraken X60 FOC, 6.12 to 1), which is 12 N at each wheel; the 60 kg it is divided
/// by is an estimate.
const ROLLING: f32 = 0.08;
/// Rotor inertia when the catalog has none, kg m². Estimate, that of a Kraken X60.
const ROTOR: f32 = 6e-5;
/// Rolling mass of a wheel with its gears, kg at the tyre. Estimate.
const WHEEL: f32 = 0.4;
/// Fastest a swerve wheel turns to a new direction, rad/s. Estimate: about two thirds of the 29
/// rad/s a Kraken X60 reaches without load through an SDS MK4i's 150/7 steering gears.
const STEER: f32 = 20.;
/// Distance of the wheels from the edge of the frame, m. Estimate.
const INSET: f32 = 0.07;
/// Time over which the load moves between wheels, s. Estimate for tyres and carpet.
const SHIFT: f32 = 0.04;
/// A wheel this far off the surface carries nothing, m.
const LIFTED: f32 = 0.02;
/// How far a bot's ramp may run ahead of the robot, m/s. A choice, not a measurement.
const LEAD: f32 = 0.2;
/// Commands slower than this count as letting go, m/s at the wheel.
const STILL: f32 = 0.01;
/// Ticks above the lower supply limit before it applies: the 1 s default of a Talon FX.
const PATIENCE: u32 = 100;
const SWEEPS: usize = 40;

/// The chassis in its own axes at the start of a tick.
#[derive(Clone, Copy, Debug)]
pub struct Chassis {
    /// Velocity of the centre of mass, forward and left, m/s, with this tick's share of gravity
    /// along a slope already added.
    pub v: [f32; 2],
    /// rad/s
    pub spin: f32,
    /// Everything the wheels carry, kg.
    pub mass: f32,
    /// About the upright axis, kg m².
    pub inertia: f32,
    /// Centre of mass from the middle of the footprint and above the floor contact, m.
    pub com: [f32; 3],
    /// Tyre grip on this surface.
    pub grip: f32,
    /// Weight pressing on the surface as a share of `mass` times gravity.
    pub press: f32,
    /// Tilt against the surface: rise per metre forward and to the left.
    pub lean: [f32; 2],
}
/// What the drive code asks for: velocity of the middle of the robot in its own axes and yaw rate.
#[derive(Clone, Copy, Debug, Default)]
pub struct Command {
    pub v: [f32; 2],
    pub spin: f32,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    /// From the middle of the footprint, m.
    at: [f32; 2],
    /// Direction it rolls in, rad from the robot's front.
    angle: f32,
    /// Speed of the tyre, m/s.
    pub speed: f32,
    /// Speed the drive code wants, m/s.
    goal: f32,
    /// Impulse along and across the wheel last tick, N s.
    push: [f32; 2],
}
impl Wheel {
    pub fn angle(&self) -> f32 {
        self.angle
    }
}
/// One solved tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Solved {
    /// Force of the carpet on the robot, N, forward and left, and its torque about the upright
    /// axis through the centre of mass, N m.
    pub force: [f32; 2],
    pub torque: f32,
    /// Current from the battery, A.
    pub amps: f32,
    /// Heat in the windings, W.
    pub heat: f32,
    /// Power into the wheels, W.
    pub shaft: f32,
    /// Current per motor on the busiest wheel, A, through the windings and from the battery.
    pub stator: f32,
    pub supply: f32,
    pub limited: bool,
    pub slipping: bool,
    speed: [f32; 4],
    push: [[f32; 2]; 4],
}
pub struct Wheels {
    pub wheel: [Wheel; 4],
    steers: bool,
    motor: &'static MotorSpec,
    /// Motors per wheel.
    each: f32,
    /// Wheel radius over gear ratio, m: tyre speed over motor speed.
    lever: f32,
    stator: f32,
    supply: f32,
    /// The lower supply limit, and for how many ticks a motor has been above it.
    sustained: f32,
    above: u32,
    neutral: Neutral,
    max_accel: Option<f32>,
    /// Speed the ramp of a tank drive has got to, m/s. None while its motors are off.
    ramp: Option<f32>,
    /// Half the distance between the axles and between the sides, m, for the load on each wheel.
    half: [f32; 2],
    /// Fastest the drive code asks a wheel to go, m/s.
    top: f32,
    /// Mass at the tyre of the wheel, its gears and rotors, kg.
    rolling: f32,
    /// Acceleration the wheels gave the robot, smoothed, m/s².
    accel: [f32; 2],
}
impl Wheels {
    pub fn new(p: &Profile, d: &DriveMotors, motor: &'static MotorSpec) -> Self {
        let half = [p.size[0], p.size[1]].map(|s| (s / 2. - INSET).max(s / 4.));
        let steers = p.drive == Drive::Swerve;
        // A tank drive's middle wheels sit lower, so that only four of six touch at once and the
        // ones that do are half as far apart. Without that it could hardly turn.
        let reach = if steers { half[0] } else { half[0] / 2. };
        let lever = d.wheel_diameter / 2. / d.ratio;
        let each = d.count as f32 / 4.;
        Self {
            wheel: [[1., 1.], [1., -1.], [-1., 1.], [-1., -1.]].map(|[x, y]| Wheel {
                at: [x * reach, y * half[1]],
                ..Default::default()
            }),
            steers,
            motor,
            each,
            lever,
            stator: d.stator_limit.unwrap_or(f32::INFINITY),
            supply: d.supply_limit.unwrap_or(f32::INFINITY),
            sustained: d.sustained_limit.unwrap_or(f32::INFINITY),
            above: 0,
            neutral: d.neutral.unwrap_or(Neutral::Brake),
            max_accel: d.max_accel,
            ramp: None,
            half,
            top: motor.free_speed * lever * 0.95,
            rolling: WHEEL + each * motor.rotor_inertia.unwrap_or(ROTOR) / (lever * lever),
            accel: [0.; 2],
        }
    }
    /// How hard the steering works when a wheel turned by `angle` this tick, 0 to 1. Turning a tyre
    /// on carpet takes most of its torque however slow it goes: in a robot's log the current grows
    /// with about the square root of the rate.
    pub fn steering(&self, angle: f32) -> f32 {
        (angle / (STEER * DT)).min(1.).sqrt()
    }
    /// Supply limit now, A per motor.
    fn supply(&self) -> f32 {
        if self.above >= PATIENCE {
            self.supply.min(self.sustained)
        } else {
            self.supply
        }
    }
    /// Most force the motors of the whole robot can make at the floor at a standstill, N.
    pub fn stall_force(&self) -> f32 {
        let amps = self.motor.stall_current.min(self.stator);
        self.motor.kt() * amps * EFFICIENCY / self.lever * self.each * 4.
    }
    /// Turning the drive code can count on, rad/s²: what grip or motors allow, less a third for
    /// the work of driving at the same time.
    pub fn yaw_accel(&self, mass: f32, inertia: f32, grip: f32) -> f32 {
        let arm = self.wheel[0].at[0].hypot(self.wheel[0].at[1]);
        let arm = if self.steers { arm } else { self.half[1] };
        (self.stall_force().min(grip * GRAVITY * mass) * arm / inertia * 2. / 3.).clamp(0.5, 100.)
    }
    /// Weight on each wheel, N: the load moves back when the robot speeds up, to the outside in a
    /// turn, and off a wheel that has left the surface.
    fn loads(&self, c: &Chassis) -> [f32; 4] {
        let weight = c.mass * GRAVITY * c.press;
        let share: [f32; 2] = std::array::from_fn(|k| {
            ((c.com[k] - self.accel[k] * c.com[2] / (GRAVITY * c.press.max(0.1))) / self.half[k])
                .clamp(-1., 1.)
        });
        let height = |w: &Wheel| w.at[0].signum() * self.half[0] * c.lean[0] + w.at[1] * c.lean[1];
        let low = self.wheel.iter().map(height).fold(f32::INFINITY, f32::min);
        let mut load = [0.; 4];
        for (n, w) in load.iter_mut().zip(&self.wheel) {
            if height(w) - low <= LIFTED {
                *n = (1. + share[0] * w.at[0].signum()) * (1. + share[1] * w.at[1].signum()) / 4.;
            }
        }
        let sum: f32 = load.iter().sum();
        load.map(|n| if sum > 1e-6 { weight * n / sum } else { 0. })
    }
    /// Turns a command into a direction and speed for every wheel and steers towards it. `guard`
    /// keeps the robot below what would tip it, both speeding up and in a turn; only bots drive
    /// with it.
    pub fn aim(&mut self, mut want: Command, c: &Chassis, guard: bool) {
        // 0.8 is a margin for the load that has to swing across first.
        let safe = |half: f32| 0.8 * GRAVITY * half / c.com[2];
        let mut limit = self.max_accel.unwrap_or(f32::INFINITY);
        if guard {
            limit = limit.min(safe(self.half[0].min(self.half[1])));
        }
        if guard && !self.steers {
            // A tank goes where it points, so turning pulls it sideways by speed times turn rate.
            // Both give way alike, which keeps the bend, and the turn also waits for the speed
            // the robot still has. A swerve's command turns with the robot and pulls less.
            let side = safe(self.half[1]);
            let share = (side / (want.v[0] * want.spin).abs().max(1e-6))
                .sqrt()
                .min(1.);
            want.v[0] *= share;
            let most = side / c.v[0].abs().max(1e-3);
            want.spin = (want.spin * share).clamp(-most, most);
        }
        if limit.is_finite() {
            if self.steers {
                let dv = [want.v[0] - c.v[0], want.v[1] - c.v[1]];
                let scale = (limit * DT / dv[0].hypot(dv[1]).max(1e-6)).min(1.);
                want.v = [c.v[0] + dv[0] * scale, c.v[1] + dv[1] * scale];
                // The turn takes the same share of its step. Asked for all of it, the wheels point
                // the way a robot spins on the spot and it does not set off until it has turned.
                want.spin = c.spin + (want.spin - c.spin) * scale;
            } else {
                // A tank's ramp goes on from its last target, like the one in a motor controller.
                // Scrubbing sideways takes most of its grip, and one step above the measured
                // speed would never get it going.
                let mut last = self.ramp.unwrap_or(c.v[0]);
                if guard {
                    // A bot that was held up must not shoot off once it is free.
                    last = last.clamp(c.v[0] - LEAD, c.v[0] + LEAD);
                }
                want.v[0] = last + (want.v[0] - last).clamp(-limit * DT, limit * DT);
                self.ramp = Some(want.v[0]);
            }
        }
        let goal: [[f32; 2]; 4] = std::array::from_fn(|k| {
            let [x, y] = self.wheel[k].at;
            // A tank drive's turn is a speed difference between its sides.
            let along = want.v[0] - want.spin * y;
            if self.steers {
                [along, want.v[1] + want.spin * x]
            } else {
                [along, 0.]
            }
        });
        let fastest = goal.iter().map(|g| g[0].hypot(g[1])).fold(0., f32::max);
        let scale = (self.top / fastest.max(1e-6)).min(1.);
        for (w, g) in self.wheel.iter_mut().zip(goal) {
            let speed = g[0].hypot(g[1]) * scale;
            if !self.steers {
                w.goal = g[0] * scale;
                continue;
            }
            if speed < STILL {
                w.goal = 0.;
                continue;
            }
            // Turn the shorter way round and roll backwards if that is nearer.
            let turn = super::angle(g[1].atan2(g[0]) - w.angle);
            let (turn, sign) = if turn.abs() > std::f32::consts::FRAC_PI_2 {
                (super::angle(turn + std::f32::consts::PI), -1.)
            } else {
                (turn, 1.)
            };
            let step = turn.clamp(-STEER * DT, STEER * DT);
            w.angle = super::angle(w.angle + step);
            // A wheel still turning only drives the part that points the right way.
            w.goal = sign * speed * (turn - step).cos();
        }
    }
    /// The motors are off: the next ramp starts from the speed the robot then has.
    pub fn rest(&mut self) {
        self.ramp = None;
    }
    /// Least and most current through one motor at tyre speed `v` on a bus at `volts`.
    fn current(&self, volts: f32, v: f32) -> (f32, f32) {
        let r = self.motor.resistance();
        let emf = v / self.lever / self.motor.kv();
        let most = |e: f32| {
            let voltage = (volts - e) / r;
            // Battery current is winding current times duty: I (e + I R) / V, solved for the limit.
            let supply = self.supply();
            let battery = if supply.is_finite() {
                ((e * e + 4. * r * volts * supply).sqrt() - e) / (2. * r)
            } else {
                f32::INFINITY
            };
            voltage.min(battery).min(self.stator).max(-self.stator)
        };
        (-most(-emf), most(emf))
    }
    /// Force at one tyre from `amps` through each of its motors at tyre speed `v`, N.
    fn thrust(&self, amps: f32, v: f32) -> f32 {
        let m = self.motor;
        let torque = m.kt() * (amps - m.free_current * v / self.lever / m.free_speed);
        // Gears take their share from whichever side the power comes from.
        let gears = if torque * v >= 0. {
            EFFICIENCY
        } else {
            1. / EFFICIENCY
        };
        torque * gears / self.lever * self.each
    }
    fn amps(&self, force: f32, v: f32) -> f32 {
        let m = self.motor;
        let gears = if force * v >= 0. {
            1. / EFFICIENCY
        } else {
            EFFICIENCY
        };
        force * self.lever / self.each * gears / m.kt()
            + m.free_current * v / self.lever / m.free_speed
    }
    /// Solves the tick on a bus at `volts`. `dead` is a robot whose motors are switched off.
    pub fn solve(&self, volts: f32, dead: bool, c: &Chassis) -> Solved {
        let load = self.loads(c);
        let mut out = Solved::default();
        let (im, ii) = (1. / c.mass, 1. / c.inertia);
        // Per wheel: rolling and sideways direction, lever arms about the centre of mass, and the
        // range of net force from the motor and the rolling drag.
        let set: [_; 4] = std::array::from_fn(|k| {
            let w = &self.wheel[k];
            let (s, q) = w.angle.sin_cos();
            let r = [w.at[0] - c.com[0], w.at[1] - c.com[1]];
            let dir = [[q, s], [-s, q]];
            let arm = dir.map(|d| r[0] * d[1] - r[1] * d[0]);
            let free = dead || w.goal.abs() < STILL && self.max_accel.is_none();
            let drag = ROLLING * load[k];
            let (lo, hi) = if free {
                // Off is a shorted motor or an open one; either only ever slows the wheel.
                let stop = match self.neutral {
                    Neutral::Brake => {
                        let emf = w.speed / self.lever / self.motor.kv();
                        self.thrust(-emf / self.motor.resistance(), w.speed)
                    }
                    Neutral::Coast => self.thrust(0., w.speed),
                };
                (stop.min(0.) - drag, stop.max(0.) + drag)
            } else {
                let (lo, hi) = self.current(volts, w.speed);
                // Drag works against the motion, or at rest against the way it wants to go.
                let way = if w.speed.abs() > STILL {
                    w.speed
                } else {
                    w.goal
                };
                let drag = drag * way.signum();
                (
                    self.thrust(lo, w.speed) - drag,
                    self.thrust(hi, w.speed) - drag,
                )
            };
            let goal = if free { 0. } else { w.goal };
            (
                dir,
                arm,
                free,
                goal,
                lo * DT,
                hi * DT,
                load[k] * c.grip * DT,
            )
        });
        let (mut v, mut spin) = (c.v, c.spin);
        let push = |v: &mut [f32; 2], spin: &mut f32, d: [f32; 2], arm: f32, j: f32| {
            v[0] += d[0] * j * im;
            v[1] += d[1] * j * im;
            *spin += arm * j * ii;
        };
        // Start from last tick's answer: a steady state then takes one sweep.
        let mut j = self.wheel.map(|w| w.push);
        for (j, (dir, arm, _, _, _, _, most)) in j.iter_mut().zip(&set) {
            let scale = (most / j[0].hypot(j[1]).max(1e-9)).min(1.);
            *j = j.map(|x| x * scale);
            push(&mut v, &mut spin, dir[0], arm[0], j[0]);
            push(&mut v, &mut spin, dir[1], arm[1], j[1]);
        }
        let m = self.rolling;
        for _ in 0..SWEEPS {
            let mut change = 0f32;
            for (k, (dir, arm, _, goal, lo, hi, most)) in set.iter().enumerate() {
                let at = |d: usize, v: &[f32; 2], spin: f32| {
                    dir[d][0] * v[0] + dir[d][1] * v[1] + arm[d] * spin
                };
                let give = |d: usize| im + arm[d] * arm[d] * ii;
                let old = j[k];
                let across = old[1] - at(1, &v, spin) / give(1);
                // Along: the wheel meets its target speed if the motor can also turn its own
                // rotor and gears that far; if not, the motor gives all it has.
                let (a, u) = (give(0), at(0, &v, spin));
                let mut along = old[0] + (goal - u) / a;
                let speed = self.wheel[k].speed;
                let need = along + m * (goal - speed);
                if need < *lo || need > *hi {
                    let all = need.clamp(*lo, *hi);
                    along = (speed - u + a * old[0] + all / m) / (a + 1. / m);
                }
                j[k] = [along, across];
                if along.hypot(across) > *most {
                    // Past its grip the tyre slides, and the carpet pushes straight against the
                    // slide: step the force against the sliding speed and keep it on the circle.
                    let need = old[0] + m * (goal - speed);
                    let all = need.clamp(*lo, *hi);
                    let tyre = speed + (all - old[0]) / m;
                    let slide = [u - tyre, at(1, &v, spin)];
                    let own = if all == need { 0. } else { 1. / m };
                    let step = 1. / (a.max(give(1)) + own);
                    let to = [old[0] - step * slide[0], old[1] - step * slide[1]];
                    let scale = (most / to[0].hypot(to[1]).max(1e-9)).min(1.);
                    j[k] = to.map(|x| x * scale);
                }
                push(&mut v, &mut spin, dir[0], arm[0], j[k][0] - old[0]);
                push(&mut v, &mut spin, dir[1], arm[1], j[k][1] - old[1]);
                change = change.max((j[k][0] - old[0]).abs() + (j[k][1] - old[1]).abs());
            }
            if change < 1e-3 {
                break;
            }
        }
        for (k, (dir, arm, free, goal, lo, hi, _)) in set.iter().enumerate() {
            let w = &self.wheel[k];
            let net = (j[k][0] + m * (goal - w.speed)).clamp(*lo, *hi);
            let speed = w.speed + (net - j[k][0]) / m;
            out.speed[k] = speed;
            out.push[k] = j[k];
            for d in 0..2 {
                out.force[0] += dir[d][0] * j[k][d] / DT;
                out.force[1] += dir[d][1] * j[k][d] / DT;
                out.torque += arm[d] * j[k][d] / DT;
            }
            let ground = dir[0][0] * v[0] + dir[0][1] * v[1] + arm[0] * spin;
            // Enough for a driver to hear and see. A tyre creeps a little under any force.
            out.slipping |= (speed - ground).abs() > 0.3 + 0.1 * ground.abs();
            let r = self.motor.resistance();
            if *free {
                if self.neutral == Neutral::Brake {
                    let amps = w.speed / self.lever / self.motor.kv() / r;
                    out.heat += amps * amps * r * self.each;
                }
                continue;
            }
            let way = if w.speed.abs() > STILL {
                w.speed
            } else {
                w.goal
            };
            let force = net / DT + ROLLING * load[k] * way.signum();
            let amps = self.amps(force, w.speed);
            let terminal = w.speed / self.lever / self.motor.kv() + amps * r;
            let supply = amps * terminal / volts;
            out.amps += supply * self.each;
            out.heat += amps * amps * r * self.each;
            out.shaft += force * w.speed;
            out.stator = out.stator.max(amps.abs());
            out.supply = out.supply.max(supply);
        }
        // A braking motor feeds the others, but what the drive as a whole gives back does not reach
        // the battery: three match logs show next to nothing of it (docs/POWER.md). It ends as
        // heat.
        out.heat += (-out.amps).max(0.) * volts;
        out.amps = out.amps.max(0.);
        out.limited = out.stator >= 0.95 * self.stator || out.supply >= 0.95 * self.supply();
        out
    }
    /// Keeps a solved tick.
    pub fn accept(&mut self, s: &Solved, mass: f32) {
        for (k, w) in self.wheel.iter_mut().enumerate() {
            w.speed = s.speed[k];
            w.push = s.push[k];
        }
        // Held at the lower limit the current sits just under it, so letting go takes a margin.
        let held = if self.above >= PATIENCE { 0.95 } else { 1. };
        self.above = if s.supply > held * self.sustained {
            (self.above + 1).min(PATIENCE)
        } else {
            0
        };
        let blend = DT / (SHIFT + DT);
        for k in 0..2 {
            self.accel[k] += (s.force[k] / mass - self.accel[k]) * blend;
        }
    }
}
