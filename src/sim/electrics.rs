//! Everything on one robot that runs off the battery.
//!
//! Each tick the bus voltage is found at which what the battery gives equals what the motors, at
//! that voltage, take. So all mechanisms pull each other down: a shooter spinning up slows the
//! drive and the other way round. Below the brownout voltage the control system switches every
//! motor off until the bus recovers, as WPILib documents it.
//!
//! Mechanisms are motors with a load:
//! - the shooter is a flywheel; a piece takes speed out of it and it recovers as fast as its motors
//!   can on the voltage left;
//! - intake, feeder and arm work against a steady torque, so they run slower on a lower bus;
//! - the climber lifts the robot's weight, and its current follows from that.
//!
//! "Slower" acts on the times the robot's profile states, which are taken to hold at 12 V.
use super::battery::Battery;
use super::wheels::{Chassis, Command, Solved, Wheels, EFFICIENCY};
use super::{Game, Input, Life};
use crate::cad::parts::{self, MotorSpec};
use crate::model::*;
use crate::power::*;
use crate::DT;
use serde::Serialize;

/// The controller switches motors off below the first voltage and on again above the second.
/// WPILib, "Systemcore Brownout and Understanding Current Draw"; the roboRIO 2 has the same ones.
pub const BROWNOUT: f32 = 6.75;
const RECOVERY: f32 = 7.5;
/// Voltage the profile's mechanism times hold at, V.
const NOMINAL: f32 = 12.;
/// Controller, radio, sensors and motor controllers at rest, A. Estimate: FRC team 2619's log of a
/// robot waiting for a match shows 1 A, and swerve encoders and cameras came since.
const BASE: f32 = 3.;
/// Current of the four steering motors together at their fastest, A. Measured on one 2026 swerve
/// robot: fitted to the first half of a match, it gives the mean of the second half within 8%.
pub const STEERING: f32 = 35.;
/// A shot leaves once the wheel is within this share of its target speed. Estimate, typical of
/// team code.
const READY: f32 = 0.02;
/// Work a hood shot takes from the wheel as a multiple of m v², and the momentum behind it as a
/// multiple of m v. Derived for a solid ball that ends up rolling on the hood: the wheel gives 0.7
/// of m v at twice the exit speed.
const HOOD: f32 = 0.7;
/// Ticks without a cut-out before the next one counts as a new brownout. Estimate.
const APART: u32 = 50;
/// Ticks between two points of the trace.
const TRACE: u32 = 25;

/// What the robot is doing this tick, set by the game before it drives.
#[derive(Clone, Copy, Debug, Default)]
pub struct Work {
    /// Exit speed the shooter should hold, m/s. None lets it coast.
    pub shooter: Option<f32>,
    pub intake: bool,
    pub feeder: bool,
    pub arm: bool,
    /// Lifting: speed the robot rises at on a full bus, m/s.
    pub climb: Option<f32>,
    /// Keep the acceleration below what would tip the robot. Bots do.
    pub guard: bool,
}
/// The mechanisms in the order of `Report::energy`.
pub const NAMES: [&str; 7] = [
    "Drive",
    "Shooter",
    "Intake",
    "Feeder",
    "Arm",
    "Climber",
    "Electronics",
];
const LOADS: [usize; 3] = [2, 3, 4];

/// What happened since the start of the run.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    /// V, and the tick it happened.
    pub lowest: f32,
    pub lowest_tick: u32,
    /// Cut-outs less than half a second apart count as one.
    pub brownouts: u32,
    pub brownout_ticks: u32,
    /// A
    pub peak: f32,
    /// Energy from the battery by mechanism, J, in the order of `NAMES`.
    pub energy: [f32; 7],
    /// Ah
    pub charge: f32,
    /// Ticks with a drive motor within 5% of its current limit, and with a wheel spinning or
    /// sliding along its rolling direction.
    pub limited_ticks: u32,
    pub slip_ticks: u32,
    pub ticks: u32,
    /// Every quarter second: time s, lowest voltage, mean current A, speed m/s.
    pub trace: Vec<[f32; 4]>,
}
/// What the robot's bus shows now.
#[derive(Clone, Debug, Serialize)]
pub struct PowerState {
    pub volts: f32,
    pub lowest: f32,
    pub amps: f32,
    pub brownout: bool,
    pub brownouts: u32,
    /// Ah
    pub charge: f32,
    pub limited: bool,
    pub slipping: bool,
    /// Shooter speed as a share of what it is asked for. None while nothing is asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shooter: Option<f32>,
}
struct Flywheel {
    motor: &'static MotorSpec,
    count: f32,
    ratio: f32,
    /// Exit speed per rad/s of the wheel, m.
    exit: f32,
    radius: f32,
    share: f32,
    inertia: f32,
    stator: f32,
    supply: f32,
    /// rad/s
    speed: f32,
    target: Option<f32>,
}
impl Flywheel {
    fn new(s: &ShooterMotors) -> Option<Self> {
        let motor = parts::motor(&s.motor)?;
        let rotor = motor.rotor_inertia.unwrap_or(6e-5);
        let radius = s.wheel_diameter / 2.;
        Some(Self {
            motor,
            count: s.count as f32,
            ratio: s.ratio,
            exit: if s.both_sides { radius } else { radius / 2. },
            radius,
            share: if s.both_sides { 1. } else { HOOD },
            inertia: s.inertia + rotor * s.count as f32 * s.ratio * s.ratio,
            stator: s.stator_limit.unwrap_or(f32::INFINITY),
            supply: s.supply_limit.unwrap_or(f32::INFINITY),
            speed: 0.,
            target: None,
        })
    }
    /// Speed after a tick on a bus at `volts`, and the battery current it takes.
    fn tick(&self, volts: f32) -> (f32, f32) {
        let m = self.motor;
        let r = m.resistance();
        let shaft = self.speed * self.ratio;
        let emf = shaft / m.kv();
        let drag = m.free_current * shaft / m.free_speed;
        let gain = m.kt() * self.count * self.ratio * EFFICIENCY / self.inertia * DT;
        let Some(target) = self.target else {
            return ((self.speed - gain * drag).max(0.), 0.);
        };
        let battery = if self.supply.is_finite() {
            ((emf * emf + 4. * r * volts * self.supply).sqrt() - emf) / (2. * r)
        } else {
            f32::INFINITY
        };
        // It never brakes: a wheel above its target coasts down.
        let most = ((volts - emf) / r).min(self.stator).min(battery).max(0.);
        let amps = ((target - self.speed) / gain + drag).clamp(0., most);
        (
            (self.speed + gain * (amps - drag)).max(0.),
            amps * (emf + amps * r) / volts * self.count,
        )
    }
}
struct Load {
    motor: &'static MotorSpec,
    count: f32,
    amps: f32,
}
impl Load {
    fn new(l: &LoadMotors) -> Option<Self> {
        Some(Self {
            motor: parts::motor(&l.motor)?,
            count: l.count as f32,
            amps: l.load,
        })
    }
    /// Speed on this bus as a share of the speed at 12 V, under the same torque.
    fn pace(&self, volts: f32) -> f32 {
        let drop = self.amps * self.motor.resistance();
        ((volts - drop) / (NOMINAL - drop)).max(0.)
    }
}
/// The electrical side of one robot.
pub struct Rig {
    pub battery: Battery,
    pub wheels: Wheels,
    pub work: Work,
    flywheel: Option<Flywheel>,
    /// Intake, feeder, arm.
    loads: [Option<Load>; 3],
    climber: Option<(&'static MotorSpec, f32, f32)>,
    mass: f32,
    base: f32,
    cutoff: f32,
    /// Bus voltage and battery current of the last tick.
    pub volts: f32,
    pub amps: f32,
    pub dead: bool,
    /// The last tick the motors were off.
    out: Option<u32>,
    last: Solved,
    steering: f32,
    pub report: Report,
    window: (f32, f32),
}
impl Rig {
    pub fn new(r: &Robot) -> Option<Self> {
        let p = Power::of(r)?;
        let battery = Battery::new(&p.battery);
        let rested = battery.open_circuit();
        Some(Self {
            wheels: Wheels::new(&r.profile, &p.drive, parts::motor(&p.drive.motor)?),
            battery,
            work: Work::default(),
            flywheel: p.shooter.as_ref().and_then(Flywheel::new),
            loads: [&p.intake, &p.feeder, &p.arm].map(|l| l.as_ref().and_then(Load::new)),
            climber: p.climber.as_ref().and_then(|c| {
                let limit = c.supply_limit.unwrap_or(f32::INFINITY);
                Some((parts::motor(&c.motor)?, c.count as f32, limit))
            }),
            mass: r.profile.mass,
            base: p.base_current.unwrap_or(BASE),
            cutoff: p.brownout.unwrap_or(BROWNOUT),
            volts: rested,
            amps: 0.,
            dead: false,
            out: None,
            last: Solved::default(),
            steering: 0.,
            report: Report {
                lowest: rested,
                ..Default::default()
            },
            window: (f32::INFINITY, 0.),
        })
    }
    /// Current from the battery and share of the asked climb speed, on a bus at `volts`.
    fn climb(&self, volts: f32) -> (f32, f32) {
        let (Some((m, count, limit)), Some(rise)) = (self.climber, self.work.climb) else {
            return (0., 1.);
        };
        // The gearing is taken to suit the climb at 12 V: the least current whose power at the
        // shaft lifts the robot at the asked speed.
        let r = m.resistance();
        let each = self.mass * super::drivetrain::GRAVITY * rise / EFFICIENCY / count;
        let peak = NOMINAL / (2. * r);
        let need = (NOMINAL * NOMINAL - 4. * r * each).max(0.).sqrt();
        let amps = ((NOMINAL - need) / (2. * r) + m.free_current).min(peak);
        let able = ((NOMINAL - amps * r) * (amps - m.free_current) / each).min(1.);
        let pace = ((volts - amps * r) / (NOMINAL - amps * r)).max(0.);
        // A supply limit cuts the speed, not the torque: the load stays on the hook.
        let supply = amps * (amps * r + pace * (NOMINAL - amps * r)) / volts;
        let held = (limit / supply.max(1e-3)).min(1.);
        (supply * held * count, able * pace * held)
    }
    /// Battery current of everything but the drive at `volts`, by mechanism.
    fn others(&self, volts: f32) -> [f32; 7] {
        let mut out = [0.; 7];
        out[6] = self.base;
        if self.dead {
            return out;
        }
        let on = [self.work.intake, self.work.feeder, self.work.arm];
        for (k, load) in self.loads.iter().enumerate() {
            if let Some(l) = load.as_ref().filter(|_| on[k]) {
                out[LOADS[k]] = l.amps * l.count;
            }
        }
        if let Some(f) = &self.flywheel {
            out[1] = f.tick(volts).1;
        }
        out[5] = self.climb(volts).0;
        out
    }
    /// One tick of the whole robot. `chassis` is None when its wheels are off the ground or the
    /// arm holds it. Returns what the carpet does to it.
    pub fn tick(&mut self, chassis: Option<(Chassis, Command)>) -> Solved {
        self.steering = 0.;
        if let (Some((c, want)), false) = (&chassis, self.dead) {
            let before = self.wheels.wheel.map(|w| w.angle());
            self.wheels.aim(*want, c, self.work.guard);
            let turned = (0..4)
                .map(|k| super::angle(self.wheels.wheel[k].angle() - before[k]).abs())
                .fold(0., f32::max);
            self.steering = STEERING * self.wheels.steering(turned);
        }
        let (open, ohm) = self.battery.line();
        let solve = |volts: f32| {
            let drive = chassis.as_ref().map_or(Solved::default(), |(c, _)| {
                self.wheels.solve(volts, self.dead, c)
            });
            let others = self.others(volts);
            let amps = drive.amps + self.steering + others.iter().sum::<f32>();
            (open - ohm * amps - volts, drive, others, amps)
        };
        // More voltage never means less current, so the error falls with the voltage and has one
        // zero: false position with the Illinois step, from last tick's voltage.
        let (mut lo, mut hi) = (1., 16.);
        let mut volts = self.volts.clamp(lo, hi);
        let mut step = solve(volts);
        let (mut below, mut above) = (None, None);
        for _ in 0..24 {
            let error = step.0;
            if error.abs() < 0.005 {
                break;
            }
            if error > 0. {
                (lo, below) = (volts, Some(error));
                above = above.map(|e: f32| e / 2.);
            } else {
                (hi, above) = (volts, Some(error));
                below = below.map(|e: f32| e / 2.);
            }
            volts = match (below, above) {
                (Some(a), Some(b)) => (lo * b - hi * a) / (b - a),
                // The slope of the drive at its voltage limit is a few ohms' worth: a third of
                // the error is a fair first step and stays inside the bracket.
                _ => (volts + error / 3.).clamp(lo, hi),
            };
            if !(lo..=hi).contains(&volts) {
                volts = (lo + hi) / 2.;
            }
            step = solve(volts);
        }
        let (_, drive, mut others, amps) = step;
        others[0] = drive.amps + self.steering;
        self.volts = volts;
        self.amps = amps;
        self.battery.draw(amps);
        if let Some((c, _)) = &chassis {
            self.wheels.accept(&drive, c.mass);
        }
        if let Some(f) = &mut self.flywheel {
            if self.dead {
                f.target = None;
            }
            f.speed = f.tick(volts).0;
        }
        self.last = drive;
        self.note(&others, chassis.map_or(0., |(c, _)| c.v[0].hypot(c.v[1])));
        let was = self.dead;
        self.dead = volts
            < if was {
                RECOVERY.max(self.cutoff + 0.5)
            } else {
                self.cutoff
            };
        if self.dead {
            // The voltage recovers as soon as the motors are off, so under a steady load the
            // outputs cut in and out from tick to tick. That is one event to a driver.
            let now = self.report.ticks;
            if self.out.is_none_or(|t| now - t > APART) {
                self.report.brownouts += 1;
            }
            self.out = Some(now);
        }
        drive
    }
    fn note(&mut self, parts: &[f32; 7], speed: f32) {
        let r = &mut self.report;
        let now = r.ticks;
        if self.volts < r.lowest {
            (r.lowest, r.lowest_tick) = (self.volts, now);
        }
        for (sum, amps) in r.energy.iter_mut().zip(parts) {
            *sum += amps * self.volts * DT;
        }
        r.peak = r.peak.max(self.amps);
        r.charge = self.battery.used / 3600.;
        r.brownout_ticks += u32::from(self.dead);
        r.limited_ticks += u32::from(self.last.limited);
        r.slip_ticks += u32::from(self.last.slipping);
        r.ticks += 1;
        self.window.0 = self.window.0.min(self.volts);
        self.window.1 += self.amps;
        if r.ticks.is_multiple_of(TRACE) {
            r.trace.push([
                now as f32 * DT,
                self.window.0,
                self.window.1 / TRACE as f32,
                speed,
            ]);
            self.window = (f32::INFINITY, 0.);
        }
    }
    pub fn state(&self) -> PowerState {
        PowerState {
            volts: self.volts,
            lowest: self.report.lowest,
            amps: self.amps,
            brownout: self.dead,
            brownouts: self.report.brownouts,
            charge: self.report.charge,
            limited: self.last.limited,
            slipping: self.last.slipping,
            shooter: self
                .flywheel
                .as_ref()
                .and_then(|f| Some(f.speed / f.target?.max(1e-3))),
        }
    }
    /// Tells the shooter what exit speed to hold. A target past what its motors reach is held to
    /// what they do reach, so a weak battery shoots short instead of never.
    pub fn spin(&mut self, exit: Option<f32>) {
        self.work.shooter = exit;
        if let Some(f) = &mut self.flywheel {
            let m = f.motor;
            let most = m.free_speed / f.ratio * (self.volts / m.volts) * 0.97;
            f.target = exit.map(|v| (v / f.exit).min(most.max(0.)));
        }
    }
    /// Exit speed a shot would have now if the wheel is up to speed. None: not yet. A robot
    /// without shooter motors has no say: `Some(None)`.
    pub fn shot(&self) -> Option<Option<f32>> {
        let Some(f) = &self.flywheel else {
            return Some(None);
        };
        let target = f.target.filter(|_| !self.dead)?;
        (f.speed >= target * (1. - READY)).then_some(Some(f.speed * f.exit))
    }
    pub fn has_shooter(&self) -> bool {
        self.flywheel.is_some()
    }
    /// A piece of `mass` left at `speed`.
    pub fn fired(&mut self, mass: f32, speed: f32) {
        if let Some(f) = &mut self.flywheel {
            f.speed = (f.speed - f.share * mass * speed * f.radius / f.inertia).max(0.);
        }
    }
    /// How fast the mechanisms run now as a share of their 12 V speed: intake, feeder, arm, climb.
    pub fn pace(&self) -> [f32; 4] {
        if self.dead {
            return [0.; 4];
        }
        let p = |k: usize| self.loads[k].as_ref().map_or(1., |l| l.pace(self.volts));
        [p(0), p(1), p(2), self.climb(self.volts).1].map(|v| v.min(1.))
    }
}

impl Game {
    /// Tells the motors of robot `i` what this tick's command asks of them. Does nothing for a
    /// robot without `power`.
    pub(super) fn load_power(&mut self, i: usize, cmd: &Input) {
        let (r, d) = (&self.season.robots[i], &self.drivers[i]);
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let on = self.season.phases[self.phase].control != Control::Coast;
        let busy = |kind: Task| matches!(d.task, Some((j, _, false)) if stations[j].kind == kind);
        let lift = r
            .arm
            .as_ref()
            .filter(|_| busy(Task::Climb) && on)
            .map(|arm| {
                let (j, _, _) = d.task.expect("busy");
                stations[j].lift / (arm.ticks.max(1) as f32 * DT)
            });
        let aims = on
            && r.can(Action::Fire)
            && !d.inventory.is_empty()
            && (cmd.fire || d.aim_speed.is_some());
        let work = Work {
            shooter: aims.then(|| d.aim_speed.unwrap_or(r.profile.launch)),
            intake: on && cmd.intake && r.can(Action::Intake),
            feeder: on && (self.tick < d.fire || self.transfer_remaining(d) > 0),
            arm: on && (busy(Task::Place) || d.reach.is_some()),
            climb: lift,
            guard: self.human != Some(i),
        };
        if let Some(rig) = self.world.rig_mut(d.body) {
            rig.work = work;
            rig.spin(work.shooter);
        }
    }
    /// Holds the timers of robot `i` back by what its mechanisms ran short of their 12 V speed:
    /// a mechanism at 90% speed needs a tick more in every ten.
    pub(super) fn slow_mechanisms(&mut self, i: usize) {
        let d = &mut self.drivers[i];
        let Some(rig) = self.world.rig(d.body) else {
            return;
        };
        let mut late = rig.pace().map(|p| 1. - p);
        for (owed, late) in d.owed.iter_mut().zip(&mut late) {
            *owed += *late;
            *late = owed.trunc();
            *owed -= *late;
        }
        let [intake, feeder, arm, climb] = late.map(|n| n as u32);
        let now = self.tick;
        if now < d.pickup {
            d.pickup += intake;
        }
        if now < d.fire {
            d.fire += feeder;
        }
        for &id in &d.inventory {
            if let Life::Held(at) = &mut self.balls[id].life {
                if *at > now {
                    *at += feeder;
                }
            }
        }
        let stations = self.season.stations.as_deref().unwrap_or_default();
        if let Some((j, start, false)) = &mut d.task {
            let hold = if stations[*j].kind == Task::Climb {
                climb
            } else {
                arm
            };
            *start += hold;
            if let Some(a) = &mut d.ascent {
                a.since += hold;
            }
        }
        if let Some(start) = &mut d.reach {
            *start += arm;
        }
    }
}
