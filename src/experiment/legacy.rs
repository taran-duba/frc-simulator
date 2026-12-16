//! Reading stored records: version 2 experiments and sweeps, and the version 1 comparison
//! format (one seed, one profile key, full event lists) written before this extension.
//!
//! A version 1 record is converted to a displayable summary, never rewritten. Its metrics are
//! recomputed from the stored events with the same code version 2 uses. Version 1 entered shot
//! rate per lane, so for a multi-lane robot the summary reports the true total rate from the
//! stored configuration and says so.
use super::metrics::{self, Final, LedgerEvent, Line, TrialMetrics};
use super::sweep::{self, SweepRecord};
use super::{
    diff, digest, parameters, provenance, summarize, ArmId, Change, ExperimentRecord,
    ExperimentSpec, Kind, ParameterChange, Summary, Trial, VERSION,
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
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyParameter {
    /// The profile key the version 1 record changed.
    pub key: String,
    /// The matching parameter of the current vocabulary.
    pub id: String,
    pub label: String,
    pub unit: String,
    /// Values the stored configurations simulate, in physical units.
    pub baseline: f64,
    pub variant: f64,
    /// Raw stored field values.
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
fn read_legacy(bytes: &[u8], v: &Value) -> Result<LegacyRecord> {
    let stored = v["checksum"]
        .as_str()
        .context("Missing comparison checksum")?;
    ensure!(
        without_checksum(bytes).is_some_and(|body| hash(&body) == stored),
        "E_CHECKSUM the comparison changed or is damaged"
    );
    let slot = v["slot"].as_u64().context("Missing slot")? as usize;
    let key = v["key"].as_str().context("Missing key")?;
    let (a, b) = (
        legacy_trial(&v["baseline"], slot, "baseline")?,
        legacy_trial(&v["variant"], slot, "variant")?,
    );
    ensure!(a.seed == b.seed, "The two runs used different seeds");
    let id = match key {
        "capacity" | "speed" | "accel" => key,
        "fire_ticks" => "shot_rate",
        "pickup_ticks" => "intake_rate",
        _ => bail!("Unknown version 1 setting {key}"),
    };
    let p = parameters::parameter(id)?;
    let (ra, rb) = (&a.season.robots[slot], &b.season.robots[slot]);
    let raw = |season: &Season| -> Result<f64> {
        serde_json::to_value(&season.robots[slot].profile)?[key]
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
        baseline_raw: raw(&a.season)?,
        variant_raw: raw(&b.season)?,
    };
    let mut notes = vec![
        "Legacy version 1 record: one seed and one simulated match per setting. It has no interval and cannot show a reliable difference.".to_string(),
        "Metrics were recomputed from the stored event lists.".to_string(),
    ];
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
        name: format!("Legacy comparison: {}", p.label),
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
            id: id.into(),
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
        (version, format) => bail!(
            "E_VERSION unknown record version {} format {}",
            version.map_or("none".into(), |n| n.to_string()),
            format.unwrap_or("none")
        ),
    }
}
