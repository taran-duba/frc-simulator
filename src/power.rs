//! What a robot's battery and motors are: the optional `Robot.power` block.
//!
//! This file is the data, its checks and the typical set used when the motors are not known. The
//! model that runs on it is in `sim/battery.rs`, `sim/electrics.rs` and `sim/wheels.rs`, and
//! docs/POWER.md has every constant with its source. A robot without `power`, or with `power.off`,
//! never reaches any of that code.
use crate::cad::parts;
use crate::model::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

choice!(Charge { Fresh, Used, Tired });
choice!(Neutral { Brake, Coast });
record!(BatterySpec {
    /// Fresh: healthy and fully charged. Used: healthy, but it has already played one match.
    /// Tired: an old battery with less capacity and more resistance.
    charge: Charge,
    /// Measured internal resistance, ohm, as a battery tester shows it. Absent means the typical
    /// one for `charge`.
    #[serde(default, skip_serializing_if="Option::is_none")] resistance:Option<f32>,
    /// Measured 20 hour capacity, Ah. Absent means the typical one for `charge`.
    #[serde(default, skip_serializing_if="Option::is_none")] capacity:Option<f32>
});
record!(DriveMotors {
    /// Motor id from the parts catalog, such as "kraken-x60".
    motor: String,
    /// Drive motors on the whole robot, without steering motors. A multiple of 4 on a swerve
    /// drive, of 2 on a tank drive.
    count: u32,
    /// Motor turns per wheel turn.
    ratio: f32,
    /// m
    wheel_diameter: f32,
    /// Most current through one motor's windings, A. It caps the force. Absent means no limit.
    #[serde(default, skip_serializing_if="Option::is_none")] stator_limit:Option<f32>,
    /// Most current one motor may take from the battery, A. Absent means no limit.
    #[serde(default, skip_serializing_if="Option::is_none")] supply_limit:Option<f32>,
    /// The supply limit drops to this once a motor has taken more for a second, A, until it takes
    /// less. Absent means it does not drop.
    #[serde(default, skip_serializing_if="Option::is_none")] sustained_limit:Option<f32>,
    /// What the drive does when the driver lets go: Brake shorts the motors, Coast lets it roll.
    /// Absent means Brake.
    #[serde(default, skip_serializing_if="Option::is_none")] neutral:Option<Neutral>,
    /// Acceleration limit in the robot's own drive code, m/s². Absent means none.
    #[serde(default, skip_serializing_if="Option::is_none")] max_accel:Option<f32>
});
record!(ShooterMotors {
    motor: String,
    count: u32,
    /// Motor turns per shooter wheel turn.
    ratio: f32,
    /// m
    wheel_diameter: f32,
    /// Inertia of everything that spins with the wheels, without the motors, kg m² at the wheel.
    inertia: f32,
    /// Wheels on both sides of the piece. It leaves at wheel surface speed; against a fixed hood
    /// it leaves at half of that.
    #[serde(default, skip_serializing_if="std::ops::Not::not")] both_sides:bool,
    #[serde(default, skip_serializing_if="Option::is_none")] stator_limit:Option<f32>,
    #[serde(default, skip_serializing_if="Option::is_none")] supply_limit:Option<f32>
});
record!(LoadMotors {
    motor: String,
    count: u32,
    /// Current through one motor while it works, A.
    load: f32
});
record!(ClimbMotors {
    motor: String,
    count: u32,
    /// Most current one motor may take from the battery, A. Absent means no limit.
    #[serde(default, skip_serializing_if="Option::is_none")] supply_limit:Option<f32>
});
record!(Power {
    /// Keeps the data but plays the robot without it, as if the block were absent.
    #[serde(default, skip_serializing_if="std::ops::Not::not")] off:bool,
    battery: BatterySpec,
    drive: DriveMotors,
    #[serde(default, skip_serializing_if="Option::is_none")] shooter:Option<ShooterMotors>,
    #[serde(default, skip_serializing_if="Option::is_none")] intake:Option<LoadMotors>,
    /// Moves pieces from the intake to the shooter.
    #[serde(default, skip_serializing_if="Option::is_none")] feeder:Option<LoadMotors>,
    /// Places pieces.
    #[serde(default, skip_serializing_if="Option::is_none")] arm:Option<LoadMotors>,
    #[serde(default, skip_serializing_if="Option::is_none")] climber:Option<ClimbMotors>,
    /// Current the electronics always draw, A. Absent means a typical 3 A.
    #[serde(default, skip_serializing_if="Option::is_none")] base_current:Option<f32>,
    /// Voltage at which the control system switches the motors off, V. Absent means 6.75.
    #[serde(default, skip_serializing_if="Option::is_none")] brownout:Option<f32>,
    /// Parts of this block that are typical values, not this robot's own: any of "battery",
    /// "drive", "limits" (the drive's current limits), "shooter", "intake", "feeder", "arm", "climber".
    #[serde(default, skip_serializing_if="Vec::is_empty")] guessed:Vec<String>
});

pub const PARTS: [&str; 8] = [
    "battery", "drive", "limits", "shooter", "intake", "feeder", "arm", "climber",
];
/// Share of free speed a drive reaches; the CAD import uses the same share.
pub const REACHED: f32 = 0.8;
/// Share of its free speed a guessed shooter needs for the robot's full launch speed. Estimate:
/// the rest is what lets it recover between shots.
const SHOOTER_SHARE: f32 = 0.75;
/// Default current limits of a Talon FX, A: Phoenix 6 yearly changes for 2025,
/// v6.docs.ctr-electronics.com/en/2025/docs/yearly-changes/yearly-changelog.html
pub const STATOR: f32 = 120.;
pub const SUPPLY: f32 = 70.;
/// Supply limit of a drive whose own is not known, A. Estimate: teams lower the default until the
/// robot gets through a match without cutting out, and 40 A is where that motor controller settles
/// after a second by itself. With the 70 A default, six such robots on fresh batteries spent 4 to
/// 28 s of a match browned out (docs/POWER.md).
pub const TUNED: f32 = 40.;

impl Power {
    /// The part of a robot's `power` that is in use, if it has one and it is switched on.
    pub fn of(r: &Robot) -> Option<&Power> {
        r.power.as_ref().filter(|p| !p.off)
    }
    /// What is wrong with it, as a sentence that says what to change.
    pub fn check(&self, r: &Robot) -> Result<(), String> {
        let motor = |part: &str, id: &str, count: u32, most: u32| {
            if parts::motor(id).is_none() {
                let known: Vec<_> = parts::catalog()
                    .motors
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect();
                return Err(format!(
                    "{part}.motor \"{id}\" is not in the parts catalog. Use one of: {}",
                    known.join(", ")
                ));
            }
            if !(1..=most).contains(&count) {
                return Err(format!("{part}.count must be 1 to {most}"));
            }
            Ok(())
        };
        let range = |name: &str, v: Option<f32>, lo: f32, hi: f32, unit: &str| match v {
            Some(v) if !(lo..=hi).contains(&v) => {
                Err(format!("{name} must be {lo} to {hi} {unit}"))
            }
            _ => Ok(()),
        };
        let d = &self.drive;
        motor("drive", &d.motor, d.count, 16)?;
        let per = match r.profile.drive {
            Drive::Swerve => 4,
            Drive::Differential => 2,
        };
        if !d.count.is_multiple_of(per) {
            return Err(format!(
                "drive.count must be a multiple of {per} on this drive, without steering motors"
            ));
        }
        range(
            "drive.ratio",
            Some(d.ratio),
            0.5,
            100.,
            "motor turns per wheel turn",
        )?;
        range(
            "drive.wheel_diameter",
            Some(d.wheel_diameter),
            0.04,
            0.4,
            "m",
        )?;
        range("drive.stator_limit", d.stator_limit, 5., 800., "A")?;
        range("drive.supply_limit", d.supply_limit, 5., 800., "A")?;
        range("drive.sustained_limit", d.sustained_limit, 5., 800., "A")?;
        range("drive.max_accel", d.max_accel, 0.5, 50., "m/s²")?;
        range(
            "battery.resistance",
            self.battery.resistance,
            0.004,
            0.1,
            "ohm",
        )?;
        range("battery.capacity", self.battery.capacity, 1., 40., "Ah")?;
        range("base_current", self.base_current, 0., 40., "A")?;
        range("brownout", self.brownout, 5., 8., "V")?;
        if let Some(s) = &self.shooter {
            motor("shooter", &s.motor, s.count, 8)?;
            range(
                "shooter.ratio",
                Some(s.ratio),
                0.1,
                50.,
                "motor turns per wheel turn",
            )?;
            range(
                "shooter.wheel_diameter",
                Some(s.wheel_diameter),
                0.02,
                0.4,
                "m",
            )?;
            range("shooter.inertia", Some(s.inertia), 1e-5, 0.5, "kg m²")?;
            range("shooter.stator_limit", s.stator_limit, 5., 800., "A")?;
            range("shooter.supply_limit", s.supply_limit, 5., 800., "A")?;
        }
        for (name, m) in [
            ("intake", &self.intake),
            ("feeder", &self.feeder),
            ("arm", &self.arm),
        ] {
            if let Some(m) = m {
                motor(name, &m.motor, m.count, 8)?;
                // Half the stall current is where a motor gives most power: past it, it is stalling.
                let most = parts::motor(&m.motor).unwrap().stall_current / 2.;
                range(&format!("{name}.load"), Some(m.load), 0.5, most, "A")?;
            }
        }
        if let Some(c) = &self.climber {
            motor("climber", &c.motor, c.count, 8)?;
            range("climber.supply_limit", c.supply_limit, 5., 800., "A")?;
        }
        if let Some(other) = self.guessed.iter().find(|g| !PARTS.contains(&g.as_str())) {
            return Err(format!(
                "guessed names \"{other}\", which is not one of: {}",
                PARTS.join(", ")
            ));
        }
        Ok(())
    }
    /// Speed at the floor with the drive motors at their free speed, m/s.
    pub fn free_speed(&self) -> f32 {
        parts::motor(&self.drive.motor).map_or(0., |m| {
            m.free_speed / self.drive.ratio * self.drive.wheel_diameter / 2.
        })
    }
    /// The drive of this block with the rest of a robot's `old` one, or typical parts where it had
    /// none.
    pub fn complete(self, r: &Robot, old: Option<&Power>) -> Power {
        let Some(old) = old else {
            return Power::typical(r, Some(self.drive));
        };
        let mut p = old.clone();
        // CAD knows the motors and the gearing. What is set in software stays as it was.
        p.drive = DriveMotors {
            motor: self.drive.motor,
            count: self.drive.count,
            ratio: self.drive.ratio,
            wheel_diameter: self.drive.wheel_diameter,
            ..p.drive
        };
        for g in &mut p.guessed {
            if g == "drive" {
                *g = "limits".into();
            }
        }
        p
    }
    /// A typical set for a robot whose motors are not known, sized so it can do what its profile
    /// says. `drive` is the real drive when that is known. Everything else is listed in `guessed`.
    pub fn typical(r: &Robot, drive: Option<DriveMotors>) -> Power {
        const MOTOR: &str = "kraken-x60";
        let spec = parts::motor(MOTOR).expect("the catalog has it");
        let mut guessed = vec!["battery".to_string()];
        // Motors can be read from CAD. Nobody draws their current limits.
        guessed.push(if drive.is_some() { "limits" } else { "drive" }.into());
        let drive = drive.unwrap_or_else(|| {
            let wheel = 0.1016;
            DriveMotors {
                motor: MOTOR.into(),
                count: 4,
                ratio: (spec.free_speed * wheel / 2. * REACHED / r.profile.speed).clamp(0.5, 100.),
                wheel_diameter: wheel,
                stator_limit: Some(STATOR),
                supply_limit: Some(TUNED),
                sustained_limit: None,
                neutral: None,
                max_accel: None,
            }
        });
        let mut have = |part: &str, yes: bool| {
            if yes {
                guessed.push(part.into());
            }
            yes
        };
        let shooter = have("shooter", r.can(Action::Fire)).then(|| {
            let wheel = 0.1016;
            ShooterMotors {
                motor: MOTOR.into(),
                count: 2,
                ratio: (spec.free_speed * SHOOTER_SHARE * wheel / 4. / r.profile.launch)
                    .clamp(0.1, 50.),
                wheel_diameter: wheel,
                // About 1.5 kg of 4 in wheels and flywheel: half of mass times radius squared,
                // and as much again for a separate flywheel disc.
                inertia: 0.004,
                both_sides: false,
                stator_limit: Some(STATOR),
                supply_limit: Some(SUPPLY),
            }
        });
        // 20 A is the intake limit in CTRE's worked example of current limits. One 2026 robot's log
        // shows 12 A for each of its two intake motors and 20 A for each of its two feed motors.
        let load = |amps| LoadMotors {
            motor: MOTOR.into(),
            count: 1,
            load: amps,
        };
        Power {
            off: false,
            battery: BatterySpec {
                charge: Charge::Fresh,
                resistance: None,
                capacity: None,
            },
            drive,
            shooter,
            intake: have("intake", r.can(Action::Intake)).then(|| load(20.)),
            feeder: have("feeder", r.can(Action::Fire)).then(|| load(20.)),
            arm: have("arm", r.can(Action::Place)).then(|| load(20.)),
            climber: have("climber", r.can(Action::Climb)).then(|| ClimbMotors {
                motor: MOTOR.into(),
                count: 1,
                supply_limit: Some(SUPPLY),
            }),
            base_current: None,
            brownout: None,
            guessed,
        }
    }
}
/// A block with only a known drive in it, as JSON, for the CAD import to propose. The current
/// limits are guesses.
pub fn from_drive(motor: &str, count: u32, ratio: f32, wheel_diameter: f32) -> serde_json::Value {
    let tidy = |v: f32| (f64::from(v) * 1e4).round() / 1e4;
    serde_json::json!({
        "battery": {"charge": "Fresh"},
        "drive": {
            "motor": motor, "count": count, "ratio": tidy(ratio),
            "wheel_diameter": tidy(wheel_diameter), "stator_limit": STATOR,
            "supply_limit": TUNED
        },
        "guessed": ["battery", "limits"]
    })
}
