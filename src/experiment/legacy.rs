//! Reading stored records: version 2 experiments and sweeps, and the version 1 comparison
//! format (one seed, one profile key, full event lists) written before this extension.
//!
//! A version 1 record is converted to a displayable summary, never rewritten. Its metrics are
//! recomputed from the stored events with the same code version 2 uses.
//!
//! Version 1 records come in two layouts. Those written before the form shared the builder's
//! parameters name one profile key (`key`) and were entered in the original units: shot rate
//! per lane and pickup time in seconds, so for a multi-lane robot the summary reports the true
//! total rate from the stored configuration and says so. Those written since carry `changes`
//! (every engine field the setting moved) and usually `parameter` (the form's id); they were
//! entered with the shared conversions and are described by the setting that changed, which
//! may move two fields together (shooter lanes and cycle, intake batch and interval).
use super::metrics::{self, Final, LedgerEvent, Line, TrialMetrics};
use super::range::{self, RangeRecord};
use super::sweep::{self, SweepRecord};
use super::{
    diff, digest,
    parameters::{self, UnitKind},
    provenance, summarize, ArmId, Change, ExperimentRecord, ExperimentSpec, Kind, ParameterChange,
    Summary, Trial, VERSION,
};
use crate::model::Season;
use crate::package::hash;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Any stored record this build can read.
pub enum Record {
    Legacy(Box<LegacyRecord>),
    Experiment(Box<ExperimentRecord>),
    Sweep(Box<SweepRecord>),
    Range(Box<RangeRecord>),
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyParameter {
    /// The engine field the version 1 record changed: its `key`, or for a record with `changes`
    /// the setting's main field (`lanes` for a lane change that also moved `fire_ticks`).
    pub key: String,
    /// The matching parameter of the current vocabulary, or the form's id when the vocabulary
    /// has none (`pickup_batch`, a count).
    pub id: String,
    pub label: String,
    pub unit: String,
    /// Values the stored configurations simulate, in physical units.
    pub baseline: f64,
    pub variant: f64,
    /// Raw stored values of `key`.
    pub baseline_raw: f64,
    pub variant_raw: f64,
}
/// A version 1 comparison, converted for display. `legacy` is always true.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyRecord {
    pub version: u32,
    pub legacy: bool,
    pub mode: String,
    pub build: Option<String>,
    pub slot: usize,
    pub robot: String,
    pub seed: u32,
    pub parameter: LegacyParameter,
    /// What the reader must know about this old record.
    pub notes: Vec<String>,
    pub changes: Vec<Change>,
    /// Baseline then variant, with metrics recomputed from the stored events.
    pub trials: Vec<Trial>,
    pub summary: Summary,
}

/// Removes insignificant whitespace and the top-level `checksum` member from JSON text,
/// keeping member order and number spelling. This reproduces the bytes a version 1 checksum
/// was taken over whatever map type serde_json is built with.
fn without_checksum(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    let (mut depth, mut i, mut found) = (0usize, 0usize, false);
    let string_end = |from: usize| {
        let mut k = from + 1;
        while k < bytes.len() {
            match bytes[k] {
                b'\\' => k += 2,
                b'"' => return Some(k),
                _ => k += 1,
            }
        }
        None
    };
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\n' | b'\r' | b'\t' => i += 1,
            b'"' => {
                let end = string_end(i)?;
                let key = &bytes[i..=end];
                if depth == 1 && key == b"\"checksum\"" && !found {
                    // Skip the colon and the string value, then one adjoining comma.
                    let mut k = end + 1;
                    while bytes
                        .get(k)
                        .is_some_and(|c| c.is_ascii_whitespace() || *c == b':')
                    {
                        k += 1;
                    }
                    if bytes.get(k) != Some(&b'"') {
                        return None;
                    }
                    k = string_end(k)? + 1;
                    while bytes.get(k).is_some_and(u8::is_ascii_whitespace) {
                        k += 1;
                    }
                    if bytes.get(k) == Some(&b',') {
                        k += 1;
                    } else if out.last() == Some(&b',') {
                        out.pop();
                    }
                    found = true;
                    i = k;
                } else {
                    out.extend_from_slice(key);
                    i = end + 1;
                }
            }
            c => {
                match c {
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => depth = depth.checked_sub(1)?,
                    _ => {}
                }
                out.push(c);
                i += 1;
            }
        }
    }
    found.then_some(out)
}

#[derive(Deserialize)]
struct LegacyProject {
    season: Season,
    seed: u32,
}
struct LegacyTrial {
    season: Season,
    seed: u32,
    config: String,
    metrics: TrialMetrics,
}
fn legacy_trial(v: &Value, slot: usize, name: &str) -> Result<LegacyTrial> {
    let project: LegacyProject = serde_json::from_value(
        serde_json::json!({"season": v["project"]["season"], "seed": v["project"]["seed"]}),
    )
    .with_context(|| format!("Unreadable {name} project"))?;
    project.season.validate()?;
    let config = digest(&project.season)?;
    ensure!(
        v["config"] == config.as_str(),
        "The {name} configuration hash does not match its season"
    );
    let events: Vec<LedgerEvent> = serde_json::from_value(v["events"].clone())
        .with_context(|| format!("Unreadable {name} events"))?;
    let ledger = digest(&events)?;
    ensure!(
        v["ledger"] == ledger.as_str(),
        "The {name} ledger hash does not match its events"
    );
    ensure!(
        slot < project.season.robots.len(),
        "The {name} season has no robot {slot}"
    );
    let metrics = metrics::measure(
        &project.season,
        slot,
        events.iter().map(Line::from),
        &Final::from_json(&v["snapshot"])?,
        ledger,
    )?;
    Ok(LegacyTrial {
        season: project.season,
        seed: project.seed,
        config,
        metrics,
    })
}
/// A setting of the version 1 comparison form since it shared the builder's parameters
/// (web/parameters.ts). Records written by that form carry `changes`, every engine field the
/// setting moved, and usually `parameter`, the form's id. Their values were entered with the
/// shared conversions: shot rate as the total across lanes and intake as pieces per second.
struct FormSetting {
    /// The form's parameter id.
    form: &'static str,
    /// Engine fields the setting may write. The first is the one shown as the raw value.
    fields: &'static [&'static str],
    /// The current parameter that reads the setting's value, or `None` when the vocabulary has
    /// none (the intake batch, read as a count).
    core: Option<&'static str>,
}
const FORM_SETTINGS: &[FormSetting] = &[
    FormSetting {
        form: "capacity",
        fields: &["capacity"],
        core: Some("capacity"),
    },
    FormSetting {
        form: "speed",
        fields: &["speed"],
        core: Some("speed"),
    },
    FormSetting {
        form: "accel",
        fields: &["accel"],
        core: Some("accel"),
    },
    FormSetting {
        form: "yaw_rate",
        fields: &["yaw_rate"],
        core: Some("yaw_rate"),
    },
    FormSetting {
        form: "grip",
        fields: &["grip"],
        core: Some("grip"),
    },
    FormSetting {
        form: "mass",
        fields: &["mass"],
        core: Some("mass"),
    },
    FormSetting {
        form: "shot_rate",
        fields: &["fire_ticks"],
        core: Some("shot_rate"),
    },
    // The form keeps the total shot rate when the lane count changes, so it moves the cycle too.
    FormSetting {
        form: "lanes",
        fields: &["lanes", "fire_ticks"],
        core: Some("lanes"),
    },
    FormSetting {
        form: "intake_rate",
        fields: &["pickup_ticks", "pickup_batch"],
        core: Some("intake_rate"),
    },
    FormSetting {
        form: "pickup_batch",
        fields: &["pickup_batch"],
        core: None,
    },
    FormSetting {
        form: "handoff",
        fields: &["transfer_ticks"],
        core: Some("transfer_time"),
    },
    FormSetting {
        form: "arm_time",
        fields: &["arm_ticks"],
        core: Some("arm_time"),
    },
];
/// The form setting a record with `changes` was written by: its `parameter` when present, else
/// the setting whose fields the changed keys name (the lane count before the cycle, the intake
/// interval before the batch).
fn form_setting(parameter: Option<&str>, changed: &[&str]) -> Result<&'static FormSetting> {
    for key in changed {
        ensure!(
            FORM_SETTINGS.iter().any(|f| f.fields.contains(key)),
            "Unknown version 1 setting {key}"
        );
    }
    let setting = match parameter {
        Some(id) => FORM_SETTINGS
            .iter()
            .find(|f| f.form == id)
            .with_context(|| format!("Unknown version 1 parameter {id}"))?,
        None => {
            let has = |k: &str| changed.contains(&k);
            let id = if has("lanes") {
                "lanes"
            } else if has("pickup_ticks") {
                "intake_rate"
            } else if has("pickup_batch") {
                "pickup_batch"
            } else if has("fire_ticks") {
                "shot_rate"
            } else if has("transfer_ticks") {
                "handoff"
            } else if has("arm_ticks") {
                "arm_time"
            } else {
                changed
                    .first()
                    .copied()
                    .context("The comparison changes nothing")?
            };
            FORM_SETTINGS
                .iter()
                .find(|f| f.form == id)
                .context("Unknown version 1 setting")?
        }
    };
    for key in changed {
        ensure!(
            setting.fields.contains(key),
            "The version 1 parameter {} does not write {key}",
            setting.form
        );
    }
    Ok(setting)
}
/// A field the version 1 form writes, as stored on `robot`. An absent lane or batch count runs
/// as one.
fn form_field(robot: &crate::model::Robot, field: &str) -> Result<f64> {
    Ok(match field {
        "transfer_ticks" => robot
            .equipment
            .as_ref()
            .map(|e| f64::from(e.transfer_ticks))
            .context("Missing equipment")?,
        "arm_ticks" => robot
            .arm
            .as_ref()
            .map(|a| f64::from(a.ticks))
            .context("Missing arm")?,
        "lanes" => f64::from(robot.profile.lanes.unwrap_or(1)),
        "pickup_batch" => f64::from(robot.profile.pickup_batch.unwrap_or(1)),
        _ => serde_json::to_value(&robot.profile)?[field]
            .as_f64()
            .context("Missing profile value")?,
    })
}
/// The parameter a version 1 record describes and what the reader must know about it.
struct Described {
    parameter: LegacyParameter,
    notes: Vec<String>,
}
/// A record written before shared parameters: one profile key, entered in the original units.
/// Version 1 entered shot rate per lane and pickup time in seconds.
fn describe_original(
    key: &str,
    ra: &crate::model::Robot,
    rb: &crate::model::Robot,
) -> Result<Described> {
    let id = match key {
        "capacity" | "speed" | "accel" => key,
        "fire_ticks" => "shot_rate",
        "pickup_ticks" => "intake_rate",
        _ => bail!("Unknown version 1 setting {key}"),
    };
    let p = parameters::parameter(id)?;
    let raw = |r: &crate::model::Robot| -> Result<f64> {
        serde_json::to_value(&r.profile)?[key]
            .as_f64()
            .context("Missing profile value")
    };
    let parameter = LegacyParameter {
        key: key.into(),
        id: id.into(),
        label: p.label.into(),
        unit: p.kind.unit().into(),
        // Version 1 changed the profile key on any robot, whether or not the robot can use it,
        // so the stored value is read without the availability check.
        baseline: p.stored(ra),
        variant: p.stored(rb),
        baseline_raw: raw(ra)?,
        variant_raw: raw(rb)?,
    };
    let mut notes = vec![];
    if let Err(reason) = p.available(ra) {
        notes.push(format!(
            "{reason}. Version 1 changed the setting anyway; it cannot have affected the result."
        ));
    }
    let lanes = ra.profile.lanes.unwrap_or(1);
    if key == "fire_ticks" && lanes > 1 {
        notes.push(format!(
            "Version 1 interpreted shot rate per lane. This robot has {lanes} lanes: version 1 showed {} and {} pieces/s, but the stored configurations actually fire a total of {} and {} pieces/s.",
            100. / parameter.baseline_raw,
            100. / parameter.variant_raw,
            parameter.baseline,
            parameter.variant
        ));
    }
    if key == "pickup_ticks" {
        notes.push(
            "Version 1 entered pickup time in seconds. It is shown here as the intake rate the stored configuration gives.".into(),
        );
    }
    Ok(Described { parameter, notes })
}
/// A record written by the form with shared parameters (it has `changes`): described by the
/// setting it names, with the shared conversions it was entered with.
fn describe_shared(
    v: &Value,
    ra: &crate::model::Robot,
    rb: &crate::model::Robot,
) -> Result<Described> {
    let changes = v["changes"].as_object().context("Unreadable changes")?;
    let changed: Vec<&str> = changes.keys().map(String::as_str).collect();
    let parameter = match &v["parameter"] {
        Value::Null => None,
        p => Some(p.as_str().context("Unreadable parameter")?),
    };
    let setting = form_setting(parameter, &changed)?;
    let key = setting.fields[0];
    let mut notes = vec![];
    let (id, label, unit, baseline, variant) = match setting.core {
        Some(id) => {
            let p = parameters::parameter(id)?;
            if let Err(reason) = p.stored_in(ra) {
                notes.push(format!(
                    "{reason}. The comparison changed the setting anyway; it cannot have affected the result."
                ));
            }
            (id, p.label, p.kind.unit(), p.stored(ra), p.stored(rb))
        }
        None => (
            setting.form,
            "Intake batch",
            UnitKind::Count.unit(),
            form_field(ra, key)?,
            form_field(rb, key)?,
        ),
    };
    if setting.form == "lanes" {
        let rate = parameters::parameter("shot_rate")?;
        notes.push(format!(
            "Changing the lane count, the form also changes the cycle to keep the total shot rate, as far as whole ticks and the allowed cycle range permit: the stored configurations fire a total of {} and {} pieces/s.",
            rate.stored(ra),
            rate.stored(rb)
        ));
    }
    Ok(Described {
        parameter: LegacyParameter {
            key: key.into(),
            id: id.into(),
            label: label.into(),
            unit: unit.into(),
            baseline,
            variant,
            baseline_raw: form_field(ra, key)?,
            variant_raw: form_field(rb, key)?,
        },
        notes,
    })
}
fn read_legacy(bytes: &[u8], v: &Value) -> Result<LegacyRecord> {
    let stored = v["checksum"]
        .as_str()
        .context("This file is not an experiment record: it has no checksum")?;
    ensure!(
        without_checksum(bytes).is_some_and(|body| hash(&body) == stored),
        "E_CHECKSUM the comparison changed or is damaged"
    );
    let slot = v["slot"].as_u64().context("Missing slot")? as usize;
    let (a, b) = (
        legacy_trial(&v["baseline"], slot, "baseline")?,
        legacy_trial(&v["variant"], slot, "variant")?,
    );
    ensure!(a.seed == b.seed, "The two runs used different seeds");
    let (ra, rb) = (&a.season.robots[slot], &b.season.robots[slot]);
    // `changes` marks a record of the form with shared parameters; older records name one
    // profile key in the original units.
    let Described {
        parameter,
        notes: described,
    } = if v.get("changes").is_some() {
        describe_shared(v, ra, rb)?
    } else {
        describe_original(v["key"].as_str().context("Missing key")?, ra, rb)?
    };
    let id = parameter.id.clone();
    let mut notes = vec![
        "Legacy version 1 record: one seed and one simulated match per setting. It has no interval and cannot show a reliable difference.".to_string(),
        "Metrics were recomputed from the stored event lists.".to_string(),
    ];
    notes.extend(described);
    let trials: Vec<Trial> = [(ArmId::Baseline, &a), (ArmId::Variant, &b)]
        .into_iter()
        .map(|(arm, t)| Trial {
            seed: t.seed,
            arm,
            config: t.config.clone(),
            error: None,
            metrics: Some(t.metrics.clone()),
        })
        .collect();
    // The same summary code as version 2, over the single pair.
    let spec = ExperimentSpec {
        version: VERSION,
        kind: Kind::SingleVariable,
        name: format!("Legacy comparison: {}", parameter.label),
        question: "Legacy version 1 comparison".into(),
        slot,
        baseline: super::Arm {
            label: "A".into(),
            season: a.season.clone(),
        },
        variant: super::Arm {
            label: "B".into(),
            season: b.season.clone(),
        },
        seeds: vec![a.seed],
        parameter: Some(ParameterChange {
            id,
            entered: parameter.variant,
            baseline_effective: parameter.baseline,
            variant_effective: parameter.variant,
            unit: parameter.unit.clone(),
        }),
    };
    Ok(LegacyRecord {
        version: 1,
        legacy: true,
        mode: v["mode"].as_str().unwrap_or("timed bots").into(),
        build: v["build"].as_str().map(String::from),
        slot,
        robot: ra.id.clone(),
        seed: a.seed,
        parameter,
        notes,
        changes: diff(&a.season, &b.season)?,
        summary: summarize(&spec, &trials, &provenance(&spec)),
        trials,
    })
}

/// Reads and verifies a stored record of any supported version. A version 1 comparison is
/// checked against its checksum and stored hashes and converted for display; a version 2
/// experiment or sweep is fully verified.
pub fn read_record(bytes: &[u8]) -> Result<Record> {
    let v: Value = serde_json::from_slice(bytes).context("E_RECORD not a JSON record")?;
    match (v["version"].as_u64(), v["format"].as_str()) {
        (Some(1), None) => Ok(Record::Legacy(Box::new(read_legacy(bytes, &v)?))),
        (Some(2), Some(super::FORMAT)) => {
            let record: ExperimentRecord =
                serde_json::from_slice(bytes).context("E_RECORD unreadable experiment record")?;
            super::verify(&record)?;
            Ok(Record::Experiment(Box::new(record)))
        }
        (Some(2), Some(sweep::FORMAT)) => {
            let record: SweepRecord =
                serde_json::from_slice(bytes).context("E_RECORD unreadable sweep record")?;
            sweep::verify_sweep(&record)?;
            Ok(Record::Sweep(Box::new(record)))
        }
        (Some(1), Some(range::FORMAT)) => bail!(
            "E_VERSION this range was saved before ranges could be checked when they are opened. Run the range again"
        ),
        (Some(2), Some(range::FORMAT)) => {
            let record: RangeRecord =
                serde_json::from_slice(bytes).context("E_RECORD unreadable range record")?;
            range::verify(&record)?;
            Ok(Record::Range(Box::new(record)))
        }
        (version, format) => bail!(
            "E_VERSION unknown record version {} format {}",
            version.map_or("none".into(), |n| n.to_string()),
            format.unwrap_or("none")
        ),
    }
}
