//! Experiment parameter vocabulary: what can be varied on a robot, in physical units.
//!
//! Each parameter knows which robot fields it owns, whether a given robot can use it, how to
//! read its current value and how to write a new one. Writing quantizes to what the engine
//! really simulates (ticks of 0.01 s, whole pieces, `f32` fields) and reports the effective
//! value, so a record never claims a value the engine did not run.
//!
//! Shot rate is the TOTAL release rate across all lanes: `fire_ticks = max(1, round(100 *
//! lanes / rate))` and the effective rate is `100 * lanes / fire_ticks`. Intake rate picks the
//! smallest batch (1 to 8) whose interval gives the requested rate within 2%, see
//! [`intake_setting`]. Both are tested against tests/fixtures/parameters.json, the same cases
//! the TypeScript builder uses.
use crate::model::{Action, DriverProfile, Reliability, Robot, Variation};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitKind {
    Count,
    Speed,
    Accel,
    Force,
    Mass,
    Turn,
    Ratio,
    Rate,
    Time,
    Probability,
    Angle,
}
impl UnitKind {
    /// SI unit text for the stored value.
    pub fn unit(self) -> &'static str {
        match self {
            UnitKind::Count => "count",
            UnitKind::Speed => "m/s",
            UnitKind::Accel => "m/s^2",
            UnitKind::Force => "N",
            UnitKind::Mass => "kg",
            UnitKind::Turn => "rad/s",
            UnitKind::Ratio => "1",
            UnitKind::Rate => "pieces/s",
            UnitKind::Time => "s",
            UnitKind::Probability => "probability",
            UnitKind::Angle => "rad",
        }
    }
}

/// Default jam duration written when a jam chance is first set on a robot that has none:
/// 100 ticks (1 s). A stated default, not a measurement.
pub const DEFAULT_JAM_TICKS: f32 = 100.;

pub struct Parameter {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: UnitKind,
    /// JSON pointers, relative to the robot, of every field this parameter may change. `*`
    /// matches one path segment.
    pub owns: &'static [&'static str],
    /// What else a reader must know to interpret a change.
    pub note: &'static str,
    available: fn(&Robot) -> Result<(), String>,
    get: fn(&Robot) -> f64,
    set: fn(&mut Robot, f64) -> Result<()>,
}

/// The exact decimal the season file shows for an `f32` field, as `f64`.
fn real(v: f32) -> f64 {
    v.to_string().parse().unwrap_or(f64::from(v))
}
fn within(id: &str, value: f64, low: f64, high: f64, unit: &str) -> Result<f32> {
    let q = value as f32;
    ensure!(
        q.is_finite() && f64::from(q) >= low - 1e-6 && f64::from(q) <= high + 1e-6,
        "E_PARAMETER {id}: {value} is outside {low} to {high} {unit}"
    );
    Ok(q.clamp(low as f32, high as f32))
}
fn whole(id: &str, value: f64, low: u32, high: u32, unit: &str) -> Result<u32> {
    let n = value.round();
    ensure!(
        n >= f64::from(low) && n <= f64::from(high),
        "E_PARAMETER {id}: {value} is outside {low} to {high} {unit}"
    );
    Ok(n as u32)
}
/// Seconds to ticks of 0.01 s.
fn ticks(id: &str, seconds: f64, low: u32, high: u32) -> Result<u32> {
    let n = (seconds * 100.).round();
    ensure!(
        n >= f64::from(low) && n <= f64::from(high),
        "E_PARAMETER {id}: {seconds} s is outside {} to {} s",
        f64::from(low) / 100.,
        f64::from(high) / 100.
    );
    Ok(n as u32)
}
fn always(_: &Robot) -> Result<(), String> {
    Ok(())
}
fn can(r: &Robot, action: Action, what: &str) -> Result<(), String> {
    if r.can(action) {
        Ok(())
    } else {
        Err(format!("Robot {} has no {what}", r.id))
    }
}
fn has_bot(r: &Robot) -> Result<(), String> {
    if r.bot.is_some() {
        Ok(())
    } else {
        Err(format!(
            "Robot {} has no bot policy. Driver parameters apply only to bot-controlled robots",
            r.id
        ))
    }
}
fn reliability(r: &mut Robot) -> &mut Reliability {
    r.reliability.get_or_insert(Reliability {
        intake_success: None,
        intake_retry_ticks: None,
        transfer_delay: None,
        jam_chance: None,
        jam_ticks: None,
        shot_speed_sd: None,
        shot_yaw_sd: None,
        place_success: None,
        arm_delay: None,
        climb_success: None,
        recovery_ticks: None,
    })
}
fn driver(r: &mut Robot) -> &mut DriverProfile {
    r.driver.get_or_insert(DriverProfile {
        label: None,
        reaction_jitter: None,
        throttle_variation: None,
        aim_error: None,
        align_delay: None,
        execution: None,
        reconsider_ticks: None,
        abandon_ticks: None,
        recovery_ticks: None,
        congestion_awareness: None,
        risk: None,
    })
}

/// Shot interval for a total rate in pieces per second across `lanes`. Returns
/// `(fire_ticks, effective rate)`.
pub fn shot_setting(lanes: u32, rate: f64) -> Result<(u32, f64)> {
    ensure!(
        (1..=8).contains(&lanes),
        "E_PARAMETER shot_rate: {lanes} lanes is outside 1 to 8"
    );
    ensure!(
        rate.is_finite() && rate > 0.,
        "E_PARAMETER shot_rate: rate must be above 0 pieces/s"
    );
    let n = (100. * f64::from(lanes) / rate).round().max(1.);
    ensure!(
        n <= 6000.,
        "E_PARAMETER shot_rate: {rate} pieces/s is slower than the engine's longest interval (60 s per volley)"
    );
    Ok((n as u32, 100. * f64::from(lanes) / n))
}
/// Largest relative rate error at which a smaller intake batch is taken over a closer larger
/// one.
pub const INTAKE_TOLERANCE: f64 = 0.02;
/// Pickup batch and interval for an intake rate in pieces per second. Returns
/// `(pickup_batch, pickup_ticks, effective rate)`.
///
/// For batch `n = 1..=8` in order, `ticks = max(1, round(100 * n / rate))`. The first batch
/// whose relative rate error is at most [`INTAKE_TOLERANCE`] wins; if none qualifies, the batch
/// with the smallest relative error (the smaller batch when two are within 1e-9). The smallest
/// adequate batch is preferred because the engine waits the whole interval after any pickup,
/// so a large batch with a long interval collects single-file pieces far slower than the rate.
pub fn intake_setting(rate: f64) -> Result<(u32, u32, f64)> {
    ensure!(
        rate.is_finite() && rate > 0.,
        "E_PARAMETER intake_rate: rate must be above 0 pieces/s"
    );
    let mut best: Option<(u32, u32, f64, f64)> = None;
    for batch in 1..=8u32 {
        let n = (100. * f64::from(batch) / rate).round().max(1.);
        if n > 6000. {
            continue;
        }
        let effective = 100. * f64::from(batch) / n;
        let error = (effective - rate).abs() / rate;
        if error <= INTAKE_TOLERANCE {
            return Ok((batch, n as u32, effective));
        }
        if best.is_none_or(|(_, _, _, e)| error < e - 1e-9) {
            best = Some((batch, n as u32, effective, error));
        }
    }
    best.map(|(batch, n, effective, _)| (batch, n, effective))
        .with_context(|| {
            format!("E_PARAMETER intake_rate: {rate} pieces/s is slower than the engine's longest interval (60 s per pickup)")
        })
}

pub const PARAMETERS: &[Parameter] = &[
    Parameter {
        id: "capacity",
        label: "Capacity",
        kind: UnitKind::Count,
        owns: &["/profile/capacity"],
        note: "Pieces held at once. Cannot go below the preload.",
        available: always,
        get: |r| r.profile.capacity as f64,
        set: |r, v| {
            let n = whole("capacity", v, 1, 200, "pieces")? as usize;
            ensure!(
                n >= r.preload,
                "E_PARAMETER capacity: {n} is below the preload of {} pieces",
                r.preload
            );
            r.profile.capacity = n;
            Ok(())
        },
    },
    Parameter {
        id: "speed",
        label: "Top speed",
        kind: UnitKind::Speed,
        owns: &["/profile/speed", "/route/*/speed"],
        note: "Commanded top speed. Route waypoints faster than a lowered top speed are clamped to it; raising the top speed does not speed up authored waypoints.",
        available: always,
        get: |r| real(r.profile.speed),
        set: |r, v| {
            let q = within("speed", v, 0.1, 12., "m/s")?;
            r.profile.speed = q;
            for w in &mut r.route {
                w.speed = w.speed.min(q);
            }
            Ok(())
        },
    },
    Parameter {
        id: "accel",
        label: "Acceleration",
        kind: UnitKind::Accel,
        owns: &["/profile/accel"],
        note: "Acceleration cap of the legacy drive model. Traction (grip x 9.81) still limits it.",
        available: |r| match r.drivetrain {
            None => Ok(()),
            Some(_) => Err(format!(
                "Robot {} uses the force-limited drivetrain, which ignores profile.accel. Vary max_force instead",
                r.id
            )),
        },
        get: |r| real(r.profile.accel),
        set: |r, v| {
            r.profile.accel = within("accel", v, 0.1, 30., "m/s^2")?;
            Ok(())
        },
    },
    Parameter {
        id: "max_force",
        label: "Peak drive force",
        kind: UnitKind::Force,
        owns: &["/drivetrain/max_force"],
        note: "Peak tractive force at standstill for the whole robot, force-limited drivetrain only.",
        available: |r| match r.drivetrain {
            Some(_) => Ok(()),
            None => Err(format!(
                "Robot {} uses the legacy acceleration cap and has no drivetrain block. Vary accel instead",
                r.id
            )),
        },
        get: |r| r.drivetrain.as_ref().map_or(0., |d| real(d.max_force)),
        set: |r, v| {
            let q = within("max_force", v, 10., 5000., "N")?;
            r.drivetrain.as_mut().context("E_PARAMETER max_force: no drivetrain")?.max_force = q;
            Ok(())
        },
    },
    Parameter {
        id: "mass",
        label: "Mass",
        kind: UnitKind::Mass,
        owns: &["/profile/mass"],
        note: "With the legacy drive model unobstructed acceleration does not depend on mass; mass still changes collisions and tipping. With the force-limited drivetrain it scales acceleration.",
        available: always,
        get: |r| real(r.profile.mass),
        set: |r, v| {
            r.profile.mass = within("mass", v, 1., 200., "kg")?;
            Ok(())
        },
    },
    Parameter {
        id: "yaw_rate",
        label: "Turn rate",
        kind: UnitKind::Turn,
        owns: &["/profile/yaw_rate"],
        note: "Yaw rate cap.",
        available: always,
        get: |r| real(r.profile.yaw_rate),
        set: |r, v| {
            r.profile.yaw_rate = within("yaw_rate", v, 0.1, 20., "rad/s")?;
            Ok(())
        },
    },
    Parameter {
        id: "grip",
        label: "Traction",
        kind: UnitKind::Ratio,
        owns: &["/profile/grip"],
        note: "Wheel-to-carpet friction coefficient. Caps acceleration at grip x 9.81 m/s^2.",
        available: always,
        get: |r| real(r.profile.grip),
        set: |r, v| {
            r.profile.grip = within("grip", v, 0.1, 3., "(coefficient)")?;
            Ok(())
        },
    },
    Parameter {
        id: "shot_rate",
        label: "Shot rate",
        kind: UnitKind::Rate,
        owns: &["/profile/fire_ticks"],
        note: "Total pieces per second across all lanes while fed. Stored as the volley interval in ticks, so only some rates are exact.",
        available: |r| can(r, Action::Fire, "shooter"),
        get: |r| 100. * f64::from(r.profile.lanes.unwrap_or(1)) / f64::from(r.profile.fire_ticks),
        set: |r, v| {
            r.profile.fire_ticks = shot_setting(r.profile.lanes.unwrap_or(1), v)?.0;
            Ok(())
        },
    },
    Parameter {
        id: "lanes",
        label: "Shooter lanes",
        kind: UnitKind::Count,
        owns: &["/profile/lanes"],
        note: "Pieces released side by side per volley. The volley interval is held, so the total shot rate scales with the lane count.",
        available: |r| can(r, Action::Fire, "shooter"),
        get: |r| f64::from(r.profile.lanes.unwrap_or(1)),
        set: |r, v| {
            let n = whole("lanes", v, 1, 8, "lanes")?;
            if n != r.profile.lanes.unwrap_or(1) {
                r.profile.lanes = Some(n);
            }
            Ok(())
        },
    },
    Parameter {
        id: "intake_rate",
        label: "Intake rate",
        kind: UnitKind::Rate,
        owns: &["/profile/pickup_ticks", "/profile/pickup_batch"],
        note: "Pieces per second while pieces are in reach. Stored as a batch size and an interval in ticks, so only some rates are exact. The smallest batch within 2% of the rate is used.",
        available: |r| can(r, Action::Intake, "intake"),
        get: |r| {
            100. * f64::from(r.profile.pickup_batch.unwrap_or(1)) / f64::from(r.profile.pickup_ticks)
        },
        set: |r, v| {
            let (batch, n, _) = intake_setting(v)?;
            r.profile.pickup_ticks = n;
            if batch != r.profile.pickup_batch.unwrap_or(1) {
                r.profile.pickup_batch = Some(batch);
            }
            Ok(())
        },
    },
    Parameter {
        id: "launch_speed",
        label: "Launch speed",
        kind: UnitKind::Speed,
        owns: &["/profile/launch"],
        note: "Full exit speed of a shot. Aimed shots may use less.",
        available: |r| can(r, Action::Fire, "shooter"),
        get: |r| real(r.profile.launch),
        set: |r, v| {
            r.profile.launch = within("launch_speed", v, 0.1, 30., "m/s")?;
            Ok(())
        },
    },
    Parameter {
        id: "transfer_time",
        label: "Handoff time",
        kind: UnitKind::Time,
        owns: &["/equipment/transfer_ticks"],
        note: "Time from pickup until the piece is ready to score.",
        available: |r| {
            can(r, Action::Intake, "intake")?;
            match r.equipment {
                Some(_) => Ok(()),
                None => Err(format!(
                    "Robot {} has no equipment block, where the handoff time is stored. Add one in the robot builder first",
                    r.id
                )),
            }
        },
        get: |r| r.equipment.as_ref().map_or(0., |e| f64::from(e.transfer_ticks) / 100.),
        set: |r, v| {
            let n = ticks("transfer_time", v, 0, 6000)?;
            r.equipment.as_mut().context("E_PARAMETER transfer_time: no equipment")?.transfer_ticks = n;
            Ok(())
        },
    },
    Parameter {
        id: "arm_time",
        label: "Arm travel time",
        kind: UnitKind::Time,
        owns: &["/arm/ticks"],
        note: "Time for one placement or one climb lift.",
        available: |r| match r.arm {
            Some(_) => Ok(()),
            None => Err(format!("Robot {} has no arm", r.id)),
        },
        get: |r| r.arm.as_ref().map_or(0., |a| f64::from(a.ticks) / 100.),
        set: |r, v| {
            let n = ticks("arm_time", v, 1, 6000)?;
            r.arm.as_mut().context("E_PARAMETER arm_time: no arm")?.ticks = n;
            Ok(())
        },
    },
    Parameter {
        id: "intake_success",
        label: "Intake success",
        kind: UnitKind::Probability,
        owns: &["/reliability/intake_success"],
        note: "Chance one pickup attempt acquires a piece in reach. Makes the robot's inputs uncertain. Takes effect only in an engine build that implements reliability.",
        available: |r| can(r, Action::Intake, "intake"),
        get: |r| r.reliability.as_ref().and_then(|x| x.intake_success).map_or(1., real),
        set: |r, v| {
            reliability(r).intake_success = Some(within("intake_success", v, 0., 1., "(probability)")?);
            Ok(())
        },
    },
    Parameter {
        id: "place_success",
        label: "Placement success",
        kind: UnitKind::Probability,
        owns: &["/reliability/place_success"],
        note: "Chance a placement that reaches its seat actually seats. Makes the robot's inputs uncertain. Takes effect only in an engine build that implements reliability.",
        available: |r| can(r, Action::Place, "placement arm"),
        get: |r| r.reliability.as_ref().and_then(|x| x.place_success).map_or(1., real),
        set: |r, v| {
            reliability(r).place_success = Some(within("place_success", v, 0., 1., "(probability)")?);
            Ok(())
        },
    },
    Parameter {
        id: "climb_success",
        label: "Climb success",
        kind: UnitKind::Probability,
        owns: &["/reliability/climb_success"],
        note: "Chance a climb attempt latches. Makes the robot's inputs uncertain. Takes effect only in an engine build that implements reliability.",
        available: |r| can(r, Action::Climb, "climber"),
        get: |r| r.reliability.as_ref().and_then(|x| x.climb_success).map_or(1., real),
        set: |r, v| {
            reliability(r).climb_success = Some(within("climb_success", v, 0., 1., "(probability)")?);
            Ok(())
        },
    },
    Parameter {
        id: "jam_chance",
        label: "Feed jam chance",
        kind: UnitKind::Probability,
        owns: &["/reliability/jam_chance", "/reliability/jam_ticks"],
        note: "Chance per shot attempt that the feed jams. If the robot has no jam duration, a fixed 1 s default is written with it and shown in the changes. Takes effect only in an engine build that implements reliability.",
        available: |r| can(r, Action::Fire, "shooter"),
        get: |r| r.reliability.as_ref().and_then(|x| x.jam_chance).map_or(0., real),
        set: |r, v| {
            let q = within("jam_chance", v, 0., 0.5, "(probability)")?;
            let x = reliability(r);
            x.jam_chance = Some(q);
            if q > 0. && x.jam_ticks.is_none() {
                x.jam_ticks = Some(Variation::Fixed { value: DEFAULT_JAM_TICKS });
            }
            Ok(())
        },
    },
    Parameter {
        id: "reaction_time",
        label: "Driver reaction time",
        kind: UnitKind::Time,
        owns: &["/bot/reaction_ticks"],
        note: "Time between bot decisions, 0.01 to 0.5 s.",
        available: has_bot,
        get: |r| r.bot.as_ref().map_or(0., |b| f64::from(b.reaction_ticks) / 100.),
        set: |r, v| {
            let n = ticks("reaction_time", v, 1, 50)?;
            r.bot.as_mut().context("E_PARAMETER reaction_time: no bot")?.reaction_ticks = n;
            Ok(())
        },
    },
    Parameter {
        id: "aim_error",
        label: "Driver aim error",
        kind: UnitKind::Angle,
        owns: &["/driver/aim_error"],
        note: "Heading error drawn per aim or alignment attempt. Makes the robot's inputs uncertain. Takes effect only in an engine build that implements driver profiles.",
        available: has_bot,
        get: |r| r.driver.as_ref().and_then(|d| d.aim_error).map_or(0., real),
        set: |r, v| {
            driver(r).aim_error = Some(within("aim_error", v, 0., 0.2, "rad")?);
            Ok(())
        },
    },
];

impl Parameter {
    /// Whether this robot can use the parameter, with the reason when it cannot.
    pub fn available(&self, robot: &Robot) -> Result<(), String> {
        (self.available)(robot)
    }
    /// Current effective value in physical units.
    pub fn get(&self, robot: &Robot) -> Result<f64> {
        self.available(robot)
            .map_err(|reason| anyhow::anyhow!("E_UNAVAILABLE {}: {reason}", self.id))?;
        Ok((self.get)(robot))
    }
    /// The value the robot's stored fields give, without asking whether the robot can use the
    /// parameter. For describing an old record whose robot lacks the mechanism.
    pub(crate) fn stored(&self, robot: &Robot) -> f64 {
        (self.get)(robot)
    }
    /// The robot as the engine would simulate `value`, and the effective value. Unlike
    /// [`Parameter::set`] this accepts a value that equals the current one.
    pub fn quantize(&self, robot: &Robot, value: f64) -> Result<(Robot, f64)> {
        let current = self.get(robot)?;
        ensure!(
            value.is_finite(),
            "E_PARAMETER {}: value must be a finite number",
            self.id
        );
        let mut next = robot.clone();
        (self.set)(&mut next, value)?;
        let effective = (self.get)(&next);
        if effective == current {
            // Keep the stored configuration byte for byte when nothing would change.
            return Ok((robot.clone(), current));
        }
        Ok((next, effective))
    }
    /// Writes `value`, quantized, and returns the effective value. Rejects a value the engine
    /// would simulate exactly like the current one.
    pub fn set(&self, robot: &mut Robot, value: f64) -> Result<f64> {
        let current = self.get(robot)?;
        let (next, effective) = self.quantize(robot, value)?;
        if effective == current {
            bail!(
                "E_NOCHANGE {}: {value} {unit} is simulated as {effective} {unit}, which is the current setting. Choose a different value",
                self.id,
                unit = self.kind.unit()
            );
        }
        *robot = next;
        Ok(effective)
    }
    /// True when `path` (a JSON pointer relative to the robot) is a field this parameter owns
    /// or lies inside one.
    pub fn owns(&self, path: &str) -> bool {
        self.owns.iter().any(|pattern| {
            let mut have = path.split('/');
            pattern
                .split('/')
                .all(|want| have.next().is_some_and(|got| want == "*" || want == got))
        })
    }
}
pub fn parameter(id: &str) -> Result<&'static Parameter> {
    PARAMETERS.iter().find(|p| p.id == id).with_context(|| {
        format!(
            "E_PARAMETER unknown parameter {id}. Known: {}",
            PARAMETERS
                .iter()
                .map(|p| p.id)
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// One row of the parameter listing for a robot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterInfo {
    pub id: String,
    pub label: String,
    pub kind: UnitKind,
    pub unit: String,
    pub owns: Vec<String>,
    pub note: String,
    pub available: bool,
    /// Why the parameter cannot be used on this robot.
    pub reason: Option<String>,
    /// Current effective value. Absent when unavailable.
    pub value: Option<f64>,
}
/// Every parameter with its availability and current effective value on `robot`.
pub fn list(robot: &Robot) -> Vec<ParameterInfo> {
    PARAMETERS
        .iter()
        .map(|p| {
            let reason = p.available(robot).err();
            ParameterInfo {
                id: p.id.into(),
                label: p.label.into(),
                kind: p.kind,
                unit: p.kind.unit().into(),
                owns: p.owns.iter().map(|s| s.to_string()).collect(),
                note: p.note.into(),
                available: reason.is_none(),
                value: reason.is_none().then(|| (p.get)(robot)),
                reason,
            }
        })
        .collect()
}
