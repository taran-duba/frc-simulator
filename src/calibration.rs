//! Portable calibration profiles with provenance. Contract: docs/FIDELITY_SPEC.md section 4.
//!
//! A profile is a JSON document, independent of any season, that lists measured, fitted,
//! estimated or default values for one robot. This module parses and validates profiles,
//! converts their units, hashes them canonically and lists every quantity with the engine
//! field it feeds. [`apply::apply`] writes a profile into a [`Robot`](crate::model::Robot);
//! [`check`](mod@check) runs the engine against measured outcomes (model validation).
//!
//! Nothing here makes a profile accurate. A profile is only as good as the measurements it
//! names, and a synthetic or default profile is labeled as such everywhere it travels.
pub mod apply;
pub mod check;
pub mod units;

use anyhow::{bail, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
pub use units::Dim;

/// `format` value of a calibration profile.
pub const FORMAT: &str = "fieldlab-calibration";
/// Profile version this build reads and writes.
pub const VERSION: u32 = 1;
/// Largest profile document read, bytes.
pub const MAX_BYTES: u64 = 1 << 20;
const MAX_TEXT: usize = 4096;
const MAX_SOURCES: usize = 64;

/// Where a number came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Provenance {
    /// Read directly from an instrument (scale, tape, stopwatch, log) and named in `sources`.
    Measured,
    /// Estimated from logged data by a stated method and named in `sources`.
    Fitted,
    /// A considered guess, for example from CAD or a similar robot.
    Estimated,
    /// A builder default or a placeholder. Not evidence of anything.
    Default,
}

/// Spread of a quantity between individual attempts, in the quantity's own unit.
///
/// Where the engine field is a [`Variation`](crate::model::Variation) (transfer delay, jam
/// time, placement time) the spread becomes the per-attempt distribution: `Range` a uniform
/// draw between `low` and `high`, `Sd` a normal draw truncated at two standard deviations.
/// Elsewhere it is recorded and reported but the engine field holds one value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Uncertainty {
    Range { low: f64, high: f64 },
    Sd { sd: f64 },
}

/// One number with its unit and provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Quantity {
    /// The value in `unit`. `null` only in an unfilled template; validation refuses it.
    pub value: Option<f64>,
    pub unit: String,
    pub provenance: Provenance,
    /// Id of an entry in `sources`. Required for Measured and Fitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<Uncertainty>,
    /// Number of observations behind the value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Net acceleration against speed, measured at the robot's mass. One provenance block covers
/// every point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    /// [speed, acceleration] pairs, speeds strictly ascending from 0.
    pub points: Vec<[f64; 2]>,
    /// Units of the speed and acceleration columns, for example ["m/s", "m/s^2"].
    pub unit: [String; 2],
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SourceKind {
    Telemetry,
    EventLog,
    Measurement,
    Video,
    Document,
    Other,
}

/// Evidence a quantity can name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub kind: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// SHA-256 of the file the numbers were read from, lowercase hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    /// Generated test data, not a real robot. Forces every summary to say synthetic.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synthetic: bool,
}

macro_rules! group {
    ($(#[$doc:meta])* $name:ident, $prefix:literal { $($field:ident),* $(,)? } $(extra { $($(#[$xa:meta])* $xf:ident : $xt:ty),* })?) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(#[serde(default, skip_serializing_if = "Option::is_none")] pub $field: Option<Quantity>,)*
            $($($(#[$xa])* #[serde(default, skip_serializing_if = "Option::is_none")] pub $xf: $xt,)*)?
        }
        impl $name {
            /// Every quantity name of the group, present or not.
            pub const NAMES: &'static [&'static str] = &[$(concat!($prefix, stringify!($field))),*];
            /// Present quantities with their full names, in declaration order.
            pub fn entries(&self) -> Vec<(&'static str, &Quantity)> {
                let mut out = Vec::new();
                $(if let Some(q) = &self.$field { out.push((concat!($prefix, stringify!($field)), q)); })*
                out
            }
            fn slot(&mut self, name: &str) -> Option<&mut Option<Quantity>> {
                match name {
                    $(concat!($prefix, stringify!($field)) => Some(&mut self.$field),)*
                    _ => None,
                }
            }
        }
    };
}

group!(
    /// Drivetrain quantities. Their names carry no prefix (`mass`, `max_speed`).
    DrivetrainQuantities, "" {
        mass, com_x, com_y, com_z, max_speed, max_yaw_rate, max_force, free_speed, brake_decel,
        traction, yaw_accel, response_delay, yaw_response_delay
    } extra { accel_curve: Option<Curve> }
);
group!(
    /// Intake quantities.
    Intake, "intake." { acquire_time, success, retry_delay }
);
group!(
    /// Intake-to-shooter handoff.
    Transfer, "transfer." { delay, delay_sd }
);
group!(
    /// Storage.
    Storage, "storage." { capacity }
);
group!(
    /// Shooter quantities.
    Shooter, "shooter." {
        rate, exit_speed, elevation, speed_sd, yaw_sd, elevation_spread, jam_chance, jam_time, spinup
    }
);
group!(
    /// Placement arm.
    Placement, "placement." { time, time_sd, success }
);
group!(
    /// Climb.
    Climb, "climb." { time, success }
);
group!(
    /// Recovery after a failed attempt.
    Recovery, "recovery." { time }
);

/// Mechanism quantities, grouped by mechanism.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mechanisms {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intake: Option<Intake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<Transfer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<Storage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shooter: Option<Shooter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub climb: Option<Climb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<Recovery>,
}
impl Mechanisms {
    pub fn entries(&self) -> Vec<(&'static str, &Quantity)> {
        let mut out = Vec::new();
        macro_rules! add {($($g:ident),*) => {$(if let Some(g) = &self.$g { out.extend(g.entries()); })*}}
        add!(intake, transfer, storage, shooter, placement, climb, recovery);
        out
    }
}

/// A calibration profile document (docs/FIDELITY_SPEC.md section 4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drivetrain: Option<DrivetrainQuantities>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanisms: Option<Mechanisms>,
}

/// Name, dimension and engine range of one scalar quantity.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Spec {
    pub name: &'static str,
    pub dim: Dim,
    /// Inclusive engine range in SI, or in ticks when `ticks` is set.
    pub low: f64,
    pub high: f64,
    /// The engine stores whole ticks of 0.01 s; the range is checked after rounding.
    pub ticks: bool,
    /// Engine field written, as a path into the robot.
    pub field: &'static str,
    pub meaning: &'static str,
}
const fn spec(
    name: &'static str,
    dim: Dim,
    (low, high): (f64, f64),
    ticks: bool,
    field: &'static str,
    meaning: &'static str,
) -> Spec {
    Spec {
        name,
        dim,
        low,
        high,
        ticks,
        field,
        meaning,
    }
}
/// Every scalar quantity. Ranges are the engine's own validation ranges (`Season::validate`,
/// `Drivetrain::valid`, `Reliability::valid` in src/model.rs); the test
/// `ranges_match_the_engine_validators` in tests/calibration.rs checks both edges of each
/// against those validators. Robot-dependent limits (centre of mass inside the frame,
/// capacity at least the preload, shot interval with the robot's lanes, route speeds) are
/// checked when the profile is applied.
#[rustfmt::skip]
pub const QUANTITIES: &[Spec] = &[
    spec("mass", Dim::Mass, (1., 200.), false, "profile.mass", "Robot mass with bumpers and battery"),
    spec("com_x", Dim::Length, (-1., 1.), false, "profile.com[0]", "Centre of mass ahead of the frame centre"),
    spec("com_y", Dim::Length, (-1., 1.), false, "profile.com[1]", "Centre of mass left of the frame centre"),
    spec("com_z", Dim::Length, (-1., 1.), false, "profile.com[2]", "Centre of mass above the frame centre"),
    spec("max_speed", Dim::Speed, (0.1, 12.), false, "profile.speed", "Commanded top speed"),
    spec("max_yaw_rate", Dim::AngularRate, (0.1, 20.), false, "profile.yaw_rate", "Top turning rate"),
    spec("max_force", Dim::Force, (10., 5000.), false, "drivetrain.max_force", "Peak tractive force at standstill, whole robot"),
    spec("free_speed", Dim::Speed, (0.1, 20.), false, "drivetrain.free_speed", "Speed where drive force reaches zero"),
    spec("brake_decel", Dim::Accel, (0.1, 30.), false, "drivetrain.brake_decel", "Peak deceleration when the command opposes the motion"),
    spec("traction", Dim::Coefficient, (0.1, 3.), false, "profile.grip", "Tyre-carpet traction coefficient"),
    spec("yaw_accel", Dim::AngularAccel, (0.5, 100.), false, "drivetrain.yaw_accel", "Peak yaw acceleration"),
    spec("response_delay", Dim::Time, (0., 50.), true, "drivetrain.response_ticks", "Delay between a translation command and the drivetrain acting"),
    spec("yaw_response_delay", Dim::Time, (0., 50.), true, "drivetrain.yaw_response_ticks", "Delay between a turn command and the drivetrain acting"),
    spec("intake.acquire_time", Dim::Time, (1., 6000.), true, "profile.pickup_ticks", "Time the intake is busy per acquisition"),
    spec("intake.success", Dim::Probability, (0., 1.), false, "reliability.intake_success", "Chance one pickup attempt acquires the piece"),
    spec("intake.retry_delay", Dim::Time, (0., 600.), true, "reliability.intake_retry_ticks", "Extra wait after a missed pickup"),
    spec("transfer.delay", Dim::Time, (0., 6000.), true, "equipment.transfer_ticks", "Handoff time from intake to shooter per piece"),
    spec("transfer.delay_sd", Dim::Time, (0., 600.), true, "reliability.transfer_delay", "Spread of the handoff time between pieces"),
    spec("storage.capacity", Dim::Count, (1., 200.), false, "profile.capacity", "Pieces the robot can hold"),
    spec("shooter.rate", Dim::Rate, (1. / 60., 800.), false, "profile.fire_ticks", "Pieces released per second while firing"),
    spec("shooter.exit_speed", Dim::Speed, (0.1, 30.), false, "profile.launch", "Piece exit speed"),
    spec("shooter.elevation", Dim::Angle, (0., 1.571), false, "profile.elevation", "Launch angle above horizontal"),
    spec("shooter.speed_sd", Dim::Fraction, (0., 0.2), false, "reliability.shot_speed_sd", "Shot-to-shot exit speed scatter as a fraction"),
    spec("shooter.yaw_sd", Dim::Angle, (0., 0.2), false, "reliability.shot_yaw_sd", "Shot-to-shot horizontal direction scatter"),
    spec("shooter.elevation_spread", Dim::Angle, (0., 0.25), false, "equipment.elevation_spread", "Half-width of the uniform elevation scatter"),
    spec("shooter.jam_chance", Dim::Probability, (0., 0.5), false, "reliability.jam_chance", "Chance per shot attempt that the feed jams"),
    spec("shooter.jam_time", Dim::Time, (1., 1000.), true, "reliability.jam_ticks", "How long a jam blocks the shooter"),
    spec("shooter.spinup", Dim::Time, (0., 600.), true, "equipment.spinup_ticks", "Wait from idle to the first release"),
    spec("placement.time", Dim::Time, (1., 6000.), true, "arm.ticks", "Arm travel time per placement"),
    spec("placement.time_sd", Dim::Time, (0., 600.), true, "reliability.arm_delay", "Spread of the placement time between attempts"),
    spec("placement.success", Dim::Probability, (0., 1.), false, "reliability.place_success", "Chance a placement that reaches its seat seats"),
    spec("climb.time", Dim::Time, (1., 6000.), true, "arm.ticks", "Arm travel time per climb"),
    spec("climb.success", Dim::Probability, (0., 1.), false, "reliability.climb_success", "Chance a climb attempt latches"),
    spec("recovery.time", Dim::Time, (0., 1000.), true, "reliability.recovery_ticks", "Time a mechanism is unavailable after a failed attempt"),
];
/// Engine range of the acceleration curve (`Drivetrain::valid`).
pub const CURVE_SPEED: (f64, f64) = (0., 20.);
pub const CURVE_ACCEL: (f64, f64) = (0., 30.);
pub const CURVE_POINTS: (usize, usize) = (2, 16);

pub fn spec_of(name: &str) -> Option<&'static Spec> {
    QUANTITIES.iter().find(|s| s.name == name)
}

impl Profile {
    /// Every scalar quantity present, with its name, in document order.
    pub fn entries(&self) -> Vec<(&'static str, &Quantity)> {
        let mut out = self
            .drivetrain
            .as_ref()
            .map(DrivetrainQuantities::entries)
            .unwrap_or_default();
        out.extend(
            self.mechanisms
                .as_ref()
                .map(Mechanisms::entries)
                .unwrap_or_default(),
        );
        out
    }
    pub fn get(&self, name: &str) -> Option<&Quantity> {
        self.entries()
            .into_iter()
            .find(|(n, _)| *n == name)
            .map(|(_, q)| q)
    }
    pub fn curve(&self) -> Option<&Curve> {
        self.drivetrain.as_ref()?.accel_curve.as_ref()
    }
    /// True when any source is synthetic test data.
    pub fn synthetic(&self) -> bool {
        self.sources.iter().any(|s| s.synthetic)
    }
    /// Sets a scalar quantity by its full name.
    pub fn set(&mut self, name: &str, q: Quantity) -> Result<()> {
        let unknown = || anyhow::anyhow!("E_CAL_UNKNOWN quantity {name}");
        let slot = if DrivetrainQuantities::NAMES.contains(&name) {
            self.drivetrain
                .get_or_insert_with(Default::default)
                .slot(name)
        } else {
            let (group, _) = name.split_once('.').ok_or_else(unknown)?;
            let m = self.mechanisms.get_or_insert_with(Default::default);
            match group {
                "intake" => m.intake.get_or_insert_with(Default::default).slot(name),
                "transfer" => m.transfer.get_or_insert_with(Default::default).slot(name),
                "storage" => m.storage.get_or_insert_with(Default::default).slot(name),
                "shooter" => m.shooter.get_or_insert_with(Default::default).slot(name),
                "placement" => m.placement.get_or_insert_with(Default::default).slot(name),
                "climb" => m.climb.get_or_insert_with(Default::default).slot(name),
                "recovery" => m.recovery.get_or_insert_with(Default::default).slot(name),
                _ => None,
            }
        };
        match slot {
            Some(slot) => *slot = Some(q),
            None => {
                self.prune();
                return Err(unknown());
            }
        }
        self.prune();
        Ok(())
    }
    /// Drops empty groups so a profile serializes without `{}` placeholders.
    fn prune(&mut self) {
        if self
            .drivetrain
            .as_ref()
            .is_some_and(|d| *d == DrivetrainQuantities::default())
        {
            self.drivetrain = None;
        }
        if let Some(m) = &mut self.mechanisms {
            macro_rules! prune {($($g:ident),*) => {$(if m.$g.as_ref().is_some_and(|g| *g == Default::default()) { m.$g = None; })*}}
            prune!(intake, transfer, storage, shooter, placement, climb, recovery);
            if *m == Mechanisms::default() {
                self.mechanisms = None;
            }
        }
    }
}

/// One problem found in a profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub path: String,
    pub message: String,
}

/// A unit conversion performed on load.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conversion {
    pub quantity: String,
    pub entered: f64,
    pub unit: String,
    pub si: f64,
    pub si_unit: &'static str,
}

/// The result of validating a profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checked {
    pub id: String,
    pub name: String,
    /// SHA-256 of the canonical JSON of the profile.
    pub hash: String,
    pub synthetic: bool,
    pub quantities: usize,
    pub measured: u32,
    pub fitted: u32,
    pub estimated: u32,
    pub defaults: u32,
    /// Conversions from an accepted alternate unit to SI.
    pub conversions: Vec<Conversion>,
    /// A plain sentence on what the profile is, never a claim of accuracy.
    pub summary: String,
}

/// A value converted to SI with its uncertainty converted the same way.
#[derive(Debug, Clone, PartialEq)]
pub struct Si {
    pub value: f64,
    pub uncertainty: Option<Uncertainty>,
}

/// Converts a filled quantity to SI. Errors carry E_CAL_ codes.
pub fn to_si(name: &str, q: &Quantity) -> Result<Si> {
    let spec = spec_of(name).ok_or_else(|| anyhow::anyhow!("E_CAL_UNKNOWN quantity {name}"))?;
    let value = q
        .value
        .ok_or_else(|| anyhow::anyhow!("E_CAL_EMPTY {name} has no value"))?;
    let k = spec.dim.factor(&q.unit).ok_or_else(|| {
        anyhow::anyhow!(
            "E_CAL_UNIT {name}: unit '{}' is not accepted; use {}",
            q.unit,
            spec.dim.accepted().join(", ")
        )
    })?;
    Ok(Si {
        value: value * k,
        uncertainty: q.uncertainty.as_ref().map(|u| match *u {
            Uncertainty::Range { low, high } => Uncertainty::Range {
                low: low * k,
                high: high * k,
            },
            Uncertainty::Sd { sd } => Uncertainty::Sd { sd: sd * k },
        }),
    })
}
/// The curve in SI: [m/s, m/s²] pairs.
pub fn curve_si(c: &Curve) -> Result<Vec<[f64; 2]>> {
    let ks = Dim::Speed.factor(&c.unit[0]).ok_or_else(|| {
        anyhow::anyhow!(
            "E_CAL_UNIT accel_curve: speed unit '{}' is not accepted; use {}",
            c.unit[0],
            Dim::Speed.accepted().join(", ")
        )
    })?;
    let ka = Dim::Accel.factor(&c.unit[1]).ok_or_else(|| {
        anyhow::anyhow!(
            "E_CAL_UNIT accel_curve: acceleration unit '{}' is not accepted; use {}",
            c.unit[1],
            Dim::Accel.accepted().join(", ")
        )
    })?;
    Ok(c.points.iter().map(|[v, a]| [v * ks, a * ka]).collect())
}

/// Status of a set of applied quantities, by the rule of docs/FIDELITY_SPEC.md section 2.4
/// (the same rule `CalibrationRef::valid` enforces).
pub fn status(
    measured: u32,
    fitted: u32,
    estimated: u32,
    defaults: u32,
) -> crate::model::CalibrationStatus {
    use crate::model::CalibrationStatus::*;
    let total = measured + fitted + estimated + defaults;
    let sourced = measured + fitted;
    if total > 0 && sourced == total {
        Calibrated
    } else if sourced > 0 {
        Partial
    } else if estimated > 0 {
        Estimated
    } else {
        Uncalibrated
    }
}

/// Serializes a JSON value with object keys sorted at every level and no whitespace. The
/// order does not depend on how serde_json was compiled (insertion-ordered maps when another
/// crate in the build enables `preserve_order`).
pub fn canonical(v: &Value) -> String {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort();
            let body: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{}:{}", Value::String(k.clone()), canonical(&map[k])))
                .collect();
            format!("{{{}}}", body.join(","))
        }
        Value::Array(items) => {
            let body: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", body.join(","))
        }
        other => other.to_string(),
    }
}
/// SHA-256 of the canonical JSON of any serializable value.
pub fn canonical_hash(v: &impl Serialize) -> Result<String> {
    Ok(crate::package::hash(
        canonical(&serde_json::to_value(v)?).as_bytes(),
    ))
}
/// Canonical content hash of a profile: equal for documents that differ only in whitespace,
/// key order or omitted optional fields.
pub fn hash(p: &Profile) -> Result<String> {
    canonical_hash(p)
}

pub(crate) fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Reads a profile document: size limit, JSON, format and version, then the typed structure.
pub fn parse(bytes: &[u8]) -> Result<Profile> {
    if bytes.len() as u64 > MAX_BYTES {
        bail!("E_CAL_LIMIT profile is larger than {MAX_BYTES} bytes");
    }
    let doc: Value =
        serde_json::from_slice(bytes).map_err(|e| anyhow::anyhow!("E_CAL_FORMAT not JSON: {e}"))?;
    if doc.get("format").and_then(Value::as_str) != Some(FORMAT) {
        bail!("E_CAL_FORMAT expected \"format\": \"{FORMAT}\"");
    }
    if doc.get("version").and_then(Value::as_u64) != Some(u64::from(VERSION)) {
        bail!(
            "E_CAL_VERSION version {} is not supported; this build reads version {VERSION}",
            doc.get("version").unwrap_or(&Value::Null)
        );
    }
    serde_json::from_value(doc).map_err(|e| {
        let text = e.to_string();
        if text.contains("unknown field") || text.contains("unknown variant") {
            anyhow::anyhow!("E_CAL_UNKNOWN {text}")
        } else {
            anyhow::anyhow!("E_CAL_FORMAT {text}")
        }
    })
}

/// Validates a profile. Every problem found is listed in the error, the first one leading.
pub fn check(p: &Profile) -> Result<Checked> {
    let issues = issues(p);
    if let Some(first) = issues.first() {
        let rest: Vec<String> = issues
            .iter()
            .skip(1)
            .map(|i| format!("{} {}: {}", i.code, i.path, i.message))
            .collect();
        bail!(
            "{} {}: {}{}",
            first.code,
            first.path,
            first.message,
            if rest.is_empty() {
                String::new()
            } else {
                format!(" (and {} more: {})", rest.len(), rest.join("; "))
            }
        );
    }
    let mut conversions = Vec::new();
    let mut tally = [0u32; 4];
    for (name, q) in p.entries() {
        tally[q.provenance as usize] += 1;
        let si = to_si(name, q)?;
        let spec = spec_of(name).expect("group names have specs");
        if spec.dim.factor(&q.unit) != Some(1.) {
            conversions.push(Conversion {
                quantity: name.into(),
                entered: q.value.unwrap_or_default(),
                unit: q.unit.clone(),
                si: si.value,
                si_unit: spec.dim.si(),
            });
        }
    }
    if let Some(c) = p.curve() {
        tally[c.provenance as usize] += 1;
        let si = curve_si(c)?;
        for (i, (entered, si)) in c.points.iter().zip(&si).enumerate() {
            for (k, (dim, unit)) in [(Dim::Speed, &c.unit[0]), (Dim::Accel, &c.unit[1])]
                .into_iter()
                .enumerate()
            {
                if dim.factor(unit) != Some(1.) {
                    conversions.push(Conversion {
                        quantity: format!("accel_curve[{i}][{k}]"),
                        entered: entered[k],
                        unit: unit.clone(),
                        si: si[k],
                        si_unit: dim.si(),
                    });
                }
            }
        }
    }
    let [measured, fitted, estimated, defaults] = tally;
    let synthetic = p.synthetic();
    let quantities = tally.iter().sum::<u32>() as usize;
    let summary = format!(
        "{}profile {} with {quantities} quantities: {measured} measured, {fitted} fitted, \
         {estimated} estimated, {defaults} default. {}",
        if synthetic { "SYNTHETIC test " } else { "" },
        p.id,
        if synthetic {
            "Its data is generated, not measured on a robot."
        } else if measured + fitted == 0 {
            "No value is backed by a measurement."
        } else {
            "Values are only as good as the sources they name."
        }
    );
    Ok(Checked {
        id: p.id.clone(),
        name: p.name.clone(),
        hash: hash(p)?,
        synthetic,
        quantities,
        measured,
        fitted,
        estimated,
        defaults,
        conversions,
        summary,
    })
}

/// Parses and validates in one step.
pub fn load(bytes: &[u8]) -> Result<(Profile, Checked)> {
    let p = parse(bytes)?;
    let c = check(&p)?;
    Ok((p, c))
}

fn text_ok(t: &Option<String>) -> bool {
    t.as_ref().is_none_or(|t| t.len() <= MAX_TEXT)
}

/// Every problem in a profile, in document order.
pub fn issues(p: &Profile) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut add = |code: &'static str, path: &str, message: String| {
        out.push(Issue {
            code,
            path: path.into(),
            message,
        })
    };
    if p.format != FORMAT {
        add("E_CAL_FORMAT", "/format", format!("expected {FORMAT}"));
    }
    if p.version != VERSION {
        add(
            "E_CAL_VERSION",
            "/version",
            format!("version {} is not supported", p.version),
        );
    }
    if !crate::model::valid_id(&p.id) {
        add("E_CAL_ID", "/id", "1 to 64 letters, digits, - or _".into());
    }
    if p.name.trim().is_empty() || p.name.len() > 128 {
        add("E_CAL_TEXT", "/name", "1 to 128 characters".into());
    }
    for (path, t) in [
        ("/robot", &p.robot),
        ("/created", &p.created),
        ("/notes", &p.notes),
    ] {
        if !text_ok(t) {
            add("E_CAL_TEXT", path, format!("at most {MAX_TEXT} bytes"));
        }
    }
    if p.sources.len() > MAX_SOURCES {
        add(
            "E_CAL_LIMIT",
            "/sources",
            format!("at most {MAX_SOURCES} sources"),
        );
    }
    let mut ids = HashSet::new();
    for (i, s) in p.sources.iter().enumerate() {
        let path = format!("/sources/{i}");
        if !crate::model::valid_id(&s.id) || !ids.insert(s.id.as_str()) {
            add(
                "E_CAL_SOURCE",
                &path,
                format!("source id '{}' is invalid or repeated", s.id),
            );
        }
        if s.file_sha256.as_deref().is_some_and(|h| !digest(h)) {
            add(
                "E_CAL_SOURCE",
                &format!("{path}/file_sha256"),
                "64 lowercase hex digits".into(),
            );
        }
        if s.samples == Some(0) {
            add(
                "E_CAL_SOURCE",
                &format!("{path}/samples"),
                "at least 1 when given".into(),
            );
        }
        if ![&s.description, &s.conditions, &s.date]
            .into_iter()
            .all(text_ok)
        {
            add("E_CAL_TEXT", &path, format!("at most {MAX_TEXT} bytes"));
        }
    }
    let sourcing = |name: &str, provenance: Provenance, source: &Option<String>| match source {
        None if matches!(provenance, Provenance::Measured | Provenance::Fitted) => Some(Issue {
            code: "E_CAL_SOURCE",
            path: name.into(),
            message: format!("{provenance:?} values must name a source"),
        }),
        Some(id) if !ids.contains(id.as_str()) => Some(Issue {
            code: "E_CAL_SOURCE",
            path: name.into(),
            message: format!("source '{id}' is not listed in sources"),
        }),
        _ => None,
    };
    let mut found = Vec::new();
    for (name, q) in p.entries() {
        found.extend(sourcing(name, q.provenance, &q.source));
        found.extend(quantity_issues(name, q));
    }
    if let Some(c) = p.curve() {
        found.extend(sourcing("accel_curve", c.provenance, &c.source));
        found.extend(curve_issues(c));
    }
    out.extend(found);
    out
}

pub(crate) fn quantity_issues(name: &str, q: &Quantity) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut add = |code: &'static str, message: String| {
        out.push(Issue {
            code,
            path: name.into(),
            message,
        })
    };
    let spec = spec_of(name).expect("every group field has a spec");
    if q.samples == Some(0) || !text_ok(&q.conditions) || !text_ok(&q.notes) {
        add(
            "E_CAL_TEXT",
            format!("samples must be at least 1 and texts at most {MAX_TEXT} bytes"),
        );
    }
    let Some(value) = q.value else {
        add(
            "E_CAL_EMPTY",
            "no value: fill it in or delete the quantity".into(),
        );
        return out;
    };
    if !value.is_finite() {
        add("E_CAL_VALUE", "value is not a finite number".into());
        return out;
    }
    let Some(k) = spec.dim.factor(&q.unit) else {
        add(
            "E_CAL_UNIT",
            format!(
                "unit '{}' is not accepted for this quantity; use {}",
                q.unit,
                spec.dim.accepted().join(", ")
            ),
        );
        return out;
    };
    let si = value * k;
    match q.uncertainty {
        Some(Uncertainty::Range { low, high }) => {
            if !(low.is_finite() && high.is_finite() && low <= value && value <= high) {
                add(
                    "E_CAL_UNCERTAINTY",
                    format!("range [{low}, {high}] must be finite and contain the value {value}"),
                );
            } else if spec.dim != Dim::Length && low < 0. {
                add(
                    "E_CAL_UNCERTAINTY",
                    format!("range low {low} is negative for a quantity that cannot be"),
                );
            }
        }
        Some(Uncertainty::Sd { sd }) if !(sd.is_finite() && sd >= 0.) => {
            add(
                "E_CAL_UNCERTAINTY",
                format!("sd {sd} must be a finite number at least 0"),
            );
        }
        _ => {}
    }
    let engine = if spec.ticks { units::ticks(si) } else { si };
    let whole = spec.dim != Dim::Count || si.fract() == 0.;
    if !(spec.low..=spec.high).contains(&engine) || !whole {
        let (low, high, unit) = if spec.ticks {
            (spec.low / units::HZ, spec.high / units::HZ, "s")
        } else {
            (spec.low, spec.high, spec.dim.si())
        };
        add(
            "E_CAL_RANGE",
            format!(
                "{value} {} is {si} {} in SI{}, outside the engine range {low} to {high} {unit}{}",
                q.unit,
                spec.dim.si(),
                if spec.ticks {
                    format!(" ({engine} ticks)")
                } else {
                    String::new()
                },
                if whole { "" } else { ", or not a whole number" }
            ),
        );
    }
    out
}

pub(crate) fn curve_issues(c: &Curve) -> Vec<Issue> {
    let issue = |code, message| Issue {
        code,
        path: "accel_curve".into(),
        message,
    };
    let mut out = Vec::new();
    if c.samples == Some(0) || !text_ok(&c.conditions) || !text_ok(&c.notes) {
        out.push(issue(
            "E_CAL_TEXT",
            format!("samples must be at least 1 and texts at most {MAX_TEXT} bytes"),
        ));
    }
    match curve_si(c) {
        Err(e) => out.push(issue("E_CAL_UNIT", format!("{e:#}"))),
        Ok(points) if points.is_empty() => out.push(issue(
            "E_CAL_EMPTY",
            "no points: fill them in or delete the curve".into(),
        )),
        Ok(points) => {
            if !points.iter().flatten().all(|x| x.is_finite()) {
                out.push(issue("E_CAL_VALUE", "a point is not finite".into()));
            } else if !((CURVE_POINTS.0..=CURVE_POINTS.1).contains(&points.len())
                && points[0][0] == 0.
                && points[0][1] > 0.
                && points.windows(2).all(|w| w[0][0] < w[1][0])
                && points.iter().all(|[v, a]| {
                    (CURVE_SPEED.0..=CURVE_SPEED.1).contains(v)
                        && (CURVE_ACCEL.0..=CURVE_ACCEL.1).contains(a)
                }))
            {
                out.push(issue(
                    "E_CAL_RANGE",
                    format!(
                        "needs {} to {} points, speeds strictly ascending from 0 within {} to {} m/s \
                         and accelerations within {} to {} m/s^2, above 0 at standstill (after conversion)",
                        CURVE_POINTS.0,
                        CURVE_POINTS.1,
                        CURVE_SPEED.0,
                        CURVE_SPEED.1,
                        CURVE_ACCEL.0,
                        CURVE_ACCEL.1
                    ),
                ));
            }
        }
    }
    out
}

/// An unfilled profile listing every quantity with its SI unit, engine field and meaning. All
/// values are null and every provenance is Default: it does not validate until a team fills
/// in the numbers it has and deletes the rest.
pub fn template() -> Profile {
    let mut p = Profile {
        format: FORMAT.into(),
        version: VERSION,
        id: "my-robot".into(),
        name: "My robot (fill in)".into(),
        robot: Some("Which robot, which configuration".into()),
        created: None,
        notes: Some(
            "Template. Fill in only what you measured, fitted or estimated, set provenance \
             (Measured, Fitted, Estimated or Default), name a source for every Measured or Fitted \
             value and delete every quantity you leave empty. Alternate units accepted: lb, in, \
             ft, ft/s, ft/s^2, deg, deg/s, ms, %. Uncertainty is the spread between attempts in \
             the quantity's unit: {\"Sd\":{\"sd\":s}} or {\"Range\":{\"low\":a,\"high\":b}}."
                .into(),
        ),
        sources: vec![Source {
            id: "source-1".into(),
            kind: SourceKind::Measurement,
            description: Some("What was measured, how and with what".into()),
            conditions: Some("Surface, battery, configuration".into()),
            date: None,
            file_sha256: None,
            samples: None,
            synthetic: false,
        }],
        drivetrain: None,
        mechanisms: None,
    };
    for s in QUANTITIES {
        p.set(
            s.name,
            Quantity {
                value: None,
                unit: s.dim.si().into(),
                provenance: Provenance::Default,
                source: None,
                uncertainty: None,
                samples: None,
                conditions: None,
                notes: Some(format!("{}. Engine field {}", s.meaning, s.field)),
            },
        )
        .expect("table names are group fields");
    }
    p.drivetrain
        .get_or_insert_with(Default::default)
        .accel_curve = Some(Curve {
        points: vec![],
        unit: ["m/s".into(), "m/s^2".into()],
        provenance: Provenance::Default,
        source: None,
        samples: None,
        conditions: None,
        notes: Some(
            "Net acceleration against speed at the robot's mass, from 0 m/s upward. Moves the \
             robot to the force-limited drivetrain. Engine field drivetrain.accel_curve"
                .into(),
        ),
    });
    p
}
