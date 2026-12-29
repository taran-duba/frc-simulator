//! Headless multi-seed paired experiments. Contract: docs/FIDELITY_SPEC.md section 6.
//!
//! An experiment runs two complete seasons (baseline and variant) over the same seed list with
//! the one authoritative engine (`Game::new`, `Game::step`), keeps per-trial metrics and hashes
//! instead of event lists, and summarizes the paired differences. The record is plain data:
//! identical spec and seeds give identical bytes whatever the thread count.
//!
//! Limits (documented caps, enforced by [`ExperimentSpec::validate`]):
//! - 1 to [`MAX_SEEDS`] unique seeds.
//! - seeds x 2 arms x match duration is at most [`MAX_TRIAL_TICKS`] simulated ticks.
pub mod legacy;
pub mod metrics;
pub mod parameters;
pub mod range;
pub mod sweep;

use crate::calibration;
use crate::model::{CalibrationRef, Robot, Role, Season};
use crate::package::hash;
use crate::power::Power;
use crate::sim::{Game, Input};
use crate::stats::{self, Caveats, Describe, Paired, Verdict};
use anyhow::{bail, ensure, Context, Result};
use metrics::{Final, Line, METRICS};
pub use metrics::{LedgerEvent, MatchResult, TrialMetrics};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub const VERSION: u32 = 2;
pub const FORMAT: &str = "fieldlab-experiment";
/// Most seeds in one experiment.
pub const MAX_SEEDS: usize = 100;
/// Most simulated ticks in one experiment or sweep, all trials together: 4,000,000 ticks is
/// 100 seeds of a 200 s match in both arms.
pub const MAX_TRIAL_TICKS: u64 = 4_000_000;
/// Most worker threads, whatever is requested.
pub const MAX_THREADS: usize = 16;
/// Ticks between cancellation checks inside a trial.
pub const CANCEL_INTERVAL: u32 = 64;
/// Seed counts offered as presets.
pub const SEED_PRESETS: [u32; 3] = [5, 10, 30];
/// The seed list for a count: seeds 1 to `count`.
pub fn first_seeds(count: u32) -> Vec<u32> {
    (1..=count).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// One robot differs, only in the fields one parameter owns.
    SingleVariable,
    /// One slot differs; the whole robot in it may differ.
    Archetype,
    /// Any robots may differ.
    Alliance,
    /// A sweep of one parameter. Uses [`sweep::SweepSpec`], not [`ExperimentSpec`].
    Sensitivity,
    /// One design, or two, at every execution level. Uses [`range::RangeSpec`].
    Range,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arm {
    pub label: String,
    pub season: Season,
}
/// The single variable of a `SingleVariable` experiment, in physical units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterChange {
    pub id: String,
    /// What the user typed.
    pub entered: f64,
    /// What the engine simulates in each arm after quantization.
    pub baseline_effective: f64,
    pub variant_effective: f64,
    pub unit: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentSpec {
    pub version: u32,
    pub kind: Kind,
    pub name: String,
    /// The engineering hypothesis in words.
    pub question: String,
    /// Focus robot index. Robot metrics and the match margin are reported for it.
    pub slot: usize,
    pub baseline: Arm,
    pub variant: Arm,
    pub seeds: Vec<u32>,
    #[serde(default)]
    pub parameter: Option<ParameterChange>,
}
/// One differing configuration value. `path` is a JSON pointer into the season.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub path: String,
    /// `null` when the baseline does not have the field.
    pub baseline: Value,
    pub variant: Value,
}
/// One thing both arms share, as a stable key and a sentence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constant {
    pub key: String,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Inputs {
    /// No reliability or driver variability: every mechanism succeeds on time.
    Nominal,
    /// Carries reliability or driver variability.
    Uncertain,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotProvenance {
    pub index: usize,
    pub id: String,
    pub side: usize,
    pub inputs: Inputs,
    /// The robot's calibration reference, absent for builder values.
    pub calibration: Option<CalibrationRef>,
    pub calibration_label: String,
    /// Whether the robot's calibrated fields were edited after its profile was applied
    /// ("modified since calibration", docs/FIDELITY_SPEC.md 2.4): its fingerprint no longer
    /// matches the reference's. Absent without a calibration reference, and in records written
    /// before it was recorded. [`verify`] checks it when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<bool>,
    /// Driver profile label, absent without a driver profile.
    pub driver: Option<String>,
    /// Bot role, absent without a bot policy.
    pub role: Option<Role>,
    /// How the robot is controlled in a headless trial.
    pub control: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    /// `Uncertain` when any robot in either arm is uncertain.
    pub inputs: Inputs,
    pub baseline: Vec<RobotProvenance>,
    pub variant: Vec<RobotProvenance>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Engine {
    /// Core crate version.
    pub version: String,
    /// Hash of the executable, supplied by the caller. Absent when unknown.
    pub build: Option<String>,
}
impl Engine {
    pub fn current(build: Option<String>) -> Self {
        Engine {
            version: env!("CARGO_PKG_VERSION").into(),
            build,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ArmId {
    Baseline,
    Variant,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub seed: u32,
    pub arm: ArmId,
    /// SHA-256 of the arm's season, the same `config` hash the smoke command prints.
    pub config: String,
    /// Why the trial has no metrics. Exactly one of `error` and `metrics` is present.
    pub error: Option<String>,
    pub metrics: Option<TrialMetrics>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub seed: u32,
    pub arm: ArmId,
    pub error: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Every trial finished.
    Complete,
    /// Stopped early. Only seeds finished in both arms are kept.
    Cancelled,
    /// Every trial ran but at least one failed. Failures are listed.
    Partial,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricSummary {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub higher_is_better: bool,
    /// Over the paired seeds where the arm has a value.
    pub baseline: Option<Describe>,
    pub variant: Option<Describe>,
    /// Variant minus baseline over the seeds where both arms have a value.
    pub paired: Option<Paired>,
}
/// Simulated match results from the focus robot's alliance. Counts, never probabilities.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tally {
    pub wins: usize,
    pub ties: usize,
    pub losses: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// Seeds asked for.
    pub requested: usize,
    /// Seeds that finished in both arms. Statistics use only these.
    pub pairs: usize,
    pub seeds: Vec<u32>,
    /// Key of the metric the headline verdict is about.
    pub primary: String,
    pub verdict: Verdict,
    pub metrics: Vec<MetricSummary>,
    pub baseline_results: Tally,
    pub variant_results: Tally,
    pub limitations: Vec<String>,
}
/// The full event lists of one seed, kept on request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retained {
    pub seed: u32,
    pub baseline: Vec<LedgerEvent>,
    pub variant: Vec<LedgerEvent>,
}
/// SHA-256 digests. None of them covers a timestamp or the build hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hashes {
    /// The serialized spec.
    pub spec: String,
    /// Each arm's season.
    pub baseline: String,
    pub variant: String,
    /// Status, trials and summary.
    pub results: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentRecord {
    pub format: String,
    pub version: u32,
    pub status: Status,
    /// Caller-supplied timestamp. Only the checksum covers it.
    pub created: Option<String>,
    pub engine: Engine,
    pub spec: ExperimentSpec,
    /// Exactly what differs between the arms.
    pub changes: Vec<Change>,
    pub held_constant: Vec<Constant>,
    pub provenance: Provenance,
    /// Ordered by seed, then baseline before variant.
    pub trials: Vec<Trial>,
    pub failures: Vec<Failure>,
    pub summary: Summary,
    pub events: Option<Retained>,
    pub hashes: Hashes,
    /// SHA-256 of the record with this field empty.
    pub checksum: String,
}

/// Serializes through text so `f32` fields read as the decimals the season file shows, with
/// object keys sorted whatever map type serde_json was built with.
pub(crate) fn json<T: Serialize>(value: &T) -> Result<Value> {
    fn sorted(v: Value) -> Value {
        match v {
            Value::Object(map) => {
                let mut items: Vec<(String, Value)> = map.into_iter().collect();
                items.sort_by(|a, b| a.0.cmp(&b.0));
                Value::Object(items.into_iter().map(|(k, v)| (k, sorted(v))).collect())
            }
            Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
            v => v,
        }
    }
    Ok(sorted(serde_json::from_slice(&serde_json::to_vec(value)?)?))
}
pub(crate) fn digest<T: Serialize>(value: &T) -> Result<String> {
    Ok(hash(&serde_json::to_vec(value)?))
}
fn walk(path: &str, a: &Value, b: &Value, out: &mut Vec<Change>) {
    let object = |v: &Value| v.is_object() || v.is_null();
    let empty = serde_json::Map::new();
    match (a, b) {
        _ if a == b => {}
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                walk(&format!("{path}/{i}"), p, q, out);
            }
        }
        _ if object(a) && object(b) => {
            let (x, y) = (
                a.as_object().unwrap_or(&empty),
                b.as_object().unwrap_or(&empty),
            );
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for key in keys {
                let step = key.replace('~', "~0").replace('/', "~1");
                walk(
                    &format!("{path}/{step}"),
                    x.get(key).unwrap_or(&Value::Null),
                    y.get(key).unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        _ => out.push(Change {
            path: path.into(),
            baseline: a.clone(),
            variant: b.clone(),
        }),
    }
}
/// Every value that differs between two seasons, as JSON pointers to the smallest differing
/// parts. An absent optional field reads as `null`. Arrays of different length are reported
/// whole.
pub fn diff(baseline: &Season, variant: &Season) -> Result<Vec<Change>> {
    let mut out = vec![];
    walk("", &json(baseline)?, &json(variant)?, &mut out);
    Ok(out)
}

impl ExperimentSpec {
    /// Checks the whole spec and returns the configuration differences.
    pub fn validate(&self) -> Result<Vec<Change>> {
        ensure!(
            self.version == VERSION,
            "E_VERSION experiment spec version {} is not {VERSION}",
            self.version
        );
        ensure!(
            self.kind != Kind::Sensitivity,
            "E_KIND a sensitivity sweep uses a sweep spec, not an experiment spec"
        );
        ensure!(
            self.kind != Kind::Range,
            "E_KIND an execution range uses a range spec, not an experiment spec"
        );
        ensure!(
            text(&self.name, 120),
            "E_NAME name must have 1 to 120 characters"
        );
        ensure!(
            text(&self.question, 500),
            "E_QUESTION state the hypothesis in 1 to 500 characters"
        );
        ensure!(
            text(&self.baseline.label, 64) && text(&self.variant.label, 64),
            "E_LABEL each arm needs a label of 1 to 64 characters"
        );
        check_seeds(&self.seeds, MAX_SEEDS)?;
        for (name, arm) in [("baseline", &self.baseline), ("variant", &self.variant)] {
            arm.season
                .validate()
                .with_context(|| format!("E_SEASON the {name} season is invalid"))?;
        }
        // Compared as played: a season's `bot_driver` sits in each bot's own profile, so a
        // driver field set to the value the bot already plays with is no change.
        let (a, b) = (
            &self.baseline.season.resolved(),
            &self.variant.season.resolved(),
        );
        let (ja, jb) = (json(a)?, json(b)?);
        let keys: BTreeSet<&String> = [&ja, &jb]
            .iter()
            .flat_map(|v| v.as_object().into_iter().flat_map(|m| m.keys()))
            .collect();
        for key in keys {
            ensure!(
                key == "robots" || ja.get(key) == jb.get(key),
                "E_CONTROL /{key} differs between the arms. Only robots may differ: the season id, revision, field, phases, targets, stations, sources, rules, pieces and blocks are held constant"
            );
        }
        ensure!(
            a.robots.len() == b.robots.len(),
            "E_CONTROL the arms have {} and {} robots. The robot count is held constant",
            a.robots.len(),
            b.robots.len()
        );
        ensure!(
            self.slot < a.robots.len(),
            "E_SLOT focus robot {} does not exist",
            self.slot
        );
        let robots = |v: &Value| v["robots"].as_array().cloned().unwrap_or_default();
        let (ra, rb) = (robots(&ja), robots(&jb));
        let differing: Vec<usize> = (0..ra.len()).filter(|&i| ra[i] != rb[i]).collect();
        ensure!(
            !differing.is_empty(),
            "E_IDENTICAL both arms have the same configuration. Change something in the variant"
        );
        let only_slot = differing == [self.slot];
        match self.kind {
            Kind::SingleVariable => {
                let change = self
                    .parameter
                    .as_ref()
                    .context("E_PARAMETER a single-variable experiment names its parameter")?;
                let p = parameters::parameter(&change.id)?;
                ensure!(
                    only_slot,
                    "E_SINGLE a single-variable experiment changes only robot {} but robots {differing:?} differ",
                    self.slot
                );
                let mut inner = vec![];
                walk("", &ra[self.slot], &rb[self.slot], &mut inner);
                for c in &inner {
                    ensure!(
                        p.owns(&c.path),
                        "E_SINGLE the variant also changes {} on robot {}, which the parameter {} does not own ({})",
                        c.path,
                        a.robots[self.slot].id,
                        p.id,
                        p.owns.join(", ")
                    );
                }
                let (from, to) = (p.get(&a.robots[self.slot])?, p.get(&b.robots[self.slot])?);
                let same = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.);
                ensure!(
                    change.entered.is_finite()
                        && same(from, change.baseline_effective)
                        && same(to, change.variant_effective),
                    "E_EFFECTIVE parameter {}: the spec records {} -> {} but the seasons simulate {from} -> {to}",
                    p.id,
                    change.baseline_effective,
                    change.variant_effective
                );
                ensure!(
                    from != to,
                    "E_NOCHANGE parameter {}: both arms simulate {from} {}",
                    p.id,
                    p.kind.unit()
                );
                let (expected, entered) = p.quantize(&a.robots[self.slot], change.entered)?;
                ensure!(
                    same(entered, to),
                    "E_ENTERED parameter {}: the entered value {} is simulated as {entered}, not the variant's {to}",
                    p.id,
                    change.entered
                );
                // Owning a field is not enough: a parameter may own secondary fields (route
                // waypoint speeds, the jam duration), and the variant must hold exactly what
                // the parameter writes for the entered value, nothing chosen by hand.
                let mut unexplained = vec![];
                walk("", &json(&expected)?, &rb[self.slot], &mut unexplained);
                if let Some(c) = unexplained.iter().find(|c| !default_spelling(c)) {
                    bail!(
                        "E_SINGLE parameter {} = {} sets {} to {} on robot {}, but the variant holds {}. A single-variable experiment changes only what its parameter sets; use an Archetype experiment for more",
                        p.id,
                        change.entered,
                        c.path,
                        c.baseline,
                        a.robots[self.slot].id,
                        c.variant
                    );
                }
                ensure!(
                    change.unit == p.kind.unit(),
                    "E_UNIT parameter {} is recorded in {}",
                    p.id,
                    p.kind.unit()
                );
            }
            Kind::Archetype => {
                ensure!(
                    only_slot,
                    "E_ARCHETYPE an archetype experiment replaces only robot {} but robots {differing:?} differ",
                    self.slot
                );
                ensure!(
                    a.robots[self.slot].side == b.robots[self.slot].side,
                    "E_ARCHETYPE the replaced robot must stay on the same alliance"
                );
            }
            Kind::Alliance => ensure!(
                a.robots[self.slot].side == b.robots[self.slot].side,
                "E_ALLIANCE focus robot {} must stay on the same alliance: its metrics and the score margin are read from that side in both arms",
                self.slot
            ),
            Kind::Sensitivity | Kind::Range => {}
        }
        ensure!(
            self.kind == Kind::SingleVariable || self.parameter.is_none(),
            "E_PARAMETER only a single-variable experiment names a parameter"
        );
        check_work(self.seeds.len() * 2, a.duration())?;
        diff(a, b)
    }
}
/// True when a difference is only how a default is written: an absent `lanes` or
/// `pickup_batch` means 1, so `null` and `1` are the same setting.
fn default_spelling(c: &Change) -> bool {
    let one = |v: &Value| v.is_null() || v.as_u64() == Some(1);
    matches!(c.path.as_str(), "/profile/lanes" | "/profile/pickup_batch")
        && one(&c.baseline)
        && one(&c.variant)
}
pub(crate) fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max
}
pub(crate) fn check_seeds(seeds: &[u32], max: usize) -> Result<()> {
    let unique: BTreeSet<&u32> = seeds.iter().collect();
    ensure!(
        (1..=max).contains(&seeds.len()) && unique.len() == seeds.len(),
        "E_SEEDS supply 1 to {max} unique seeds, got {} ({} unique)",
        seeds.len(),
        unique.len()
    );
    Ok(())
}
pub(crate) fn check_work(trials: usize, duration: u32) -> Result<()> {
    let total = trials as u64 * u64::from(duration);
    ensure!(
        total <= MAX_TRIAL_TICKS,
        "E_WORK {trials} trials of {} s are {total} simulated ticks, above the cap of {MAX_TRIAL_TICKS}. Use fewer seeds or values",
        f64::from(duration) / 100.
    );
    Ok(())
}

/// Builds a validated single-variable spec: the variant is the baseline with `parameter` set to
/// `value` on robot `slot`, quantized to what the engine simulates.
pub fn single_variable(
    season: &Season,
    slot: usize,
    parameter: &str,
    value: f64,
    seeds: Vec<u32>,
    name: Option<String>,
    question: Option<String>,
) -> Result<ExperimentSpec> {
    let p = parameters::parameter(parameter)?;
    // Both arms carry each bot's whole driver profile, so the parameter reads and changes the
    // profile the bot plays with rather than replacing the season's `bot_driver`.
    let season = &season.resolved();
    let robot = season
        .robots
        .get(slot)
        .with_context(|| format!("E_SLOT robot {slot} does not exist"))?;
    let from = p.get(robot)?;
    let mut variant = season.clone();
    let to = p.set(&mut variant.robots[slot], value)?;
    variant
        .validate()
        .with_context(|| format!("E_SEASON {} = {value} makes the season invalid", p.id))?;
    let unit = p.kind.unit();
    // Display text only: at most four decimals. The exact values are in `parameter`.
    let show = |v: f64| {
        let text = format!("{v:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let (a, b) = (show(from), show(to));
    let spec = ExperimentSpec {
        version: VERSION,
        kind: Kind::SingleVariable,
        name: name.unwrap_or_else(|| format!("{} {}: {a} to {b} {unit}", robot.id, p.label)),
        question: question.unwrap_or_else(|| {
            format!(
                "Does changing {} on {} from {a} to {b} {unit} change what it scores?",
                p.label.to_lowercase(),
                robot.id
            )
        }),
        slot,
        baseline: Arm {
            label: format!("A: {a} {unit}"),
            season: season.clone(),
        },
        variant: Arm {
            label: format!("B: {b} {unit}"),
            season: variant,
        },
        seeds,
        parameter: Some(ParameterChange {
            id: p.id.into(),
            entered: value,
            baseline_effective: from,
            variant_effective: to,
            unit: unit.into(),
        }),
    };
    spec.validate()?;
    Ok(spec)
}

/// What both arms share, in words. `changes` is the result of [`ExperimentSpec::validate`].
pub fn held_constant(spec: &ExperimentSpec, changes: &[Change], engine: &Engine) -> Vec<Constant> {
    let s = &spec.baseline.season;
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut out = vec![Constant {
        key: "season".into(),
        text: format!(
            "Season {} revision {}: field, {} phase{} ({} s), targets, stations, sources, rules, pieces and blocks are identical in both arms.",
            s.id,
            s.revision,
            s.phases.len(),
            plural(s.phases.len()),
            f64::from(s.duration()) / 100.
        ),
    }];
    let seeds: Vec<String> = spec.seeds.iter().map(u32::to_string).collect();
    out.push(Constant {
        key: "seeds".into(),
        text: format!(
            "Both arms run the same {} seed{}: {}.",
            seeds.len(),
            plural(seeds.len()),
            seeds.join(", ")
        ),
    });
    let changed: BTreeSet<usize> = changes
        .iter()
        .filter_map(|c| {
            c.path
                .strip_prefix("/robots/")?
                .split('/')
                .next()?
                .parse()
                .ok()
        })
        .collect();
    let same: Vec<&str> = s
        .robots
        .iter()
        .enumerate()
        .filter(|(i, _)| !changed.contains(i))
        .map(|(_, r)| r.id.as_str())
        .collect();
    out.push(Constant {
        key: "robots".into(),
        text: if same.is_empty() {
            "No robot is identical in both arms.".into()
        } else {
            format!(
                "Identical in both arms: robot{} {}.",
                plural(same.len()),
                same.join(", ")
            )
        },
    });
    if spec.kind == Kind::SingleVariable {
        let prefix = format!("/robots/{}", spec.slot);
        let fields: Vec<&str> = changes
            .iter()
            .filter_map(|c| c.path.strip_prefix(&prefix))
            .collect();
        out.push(Constant {
            key: "focus".into(),
            text: format!(
                "Robot {}: every field except {}.",
                s.robots[spec.slot].id,
                fields.join(", ")
            ),
        });
    }
    out.push(Constant {
        key: "control".into(),
        text: "No human input: every robot runs its authored route, bot policy or the built-in planner for the full match in both arms.".into(),
    });
    out.push(Constant {
        key: "engine".into(),
        text: format!(
            "One engine build (core {}) with a fixed 0.01 s step runs every trial.",
            engine.version
        ),
    });
    out
}

/// Calibration reference, nominal or uncertain label, driver label and bot role per robot.
pub fn robot_provenance(season: &Season) -> Vec<RobotProvenance> {
    season
        .resolved()
        .robots
        .iter()
        .enumerate()
        .map(|(index, r)| RobotProvenance {
            index,
            id: r.id.clone(),
            side: r.side,
            inputs: if r.reliability.is_some() || r.driver.as_ref().is_some_and(|d| !d.only_paces())
            {
                Inputs::Uncertain
            } else {
                Inputs::Nominal
            },
            calibration_label: match &r.calibration {
                None => "Uncalibrated, builder values".into(),
                // The label keeps its earlier wording, which tests pin; whether the robot was
                // edited since calibration is the `modified` field.
                Some(c) => format!(
                    "{:?}, profile {}{}",
                    c.status,
                    c.id,
                    if c.synthetic { " (synthetic data)" } else { "" }
                ),
            },
            modified: calibration::apply::modified(r),
            calibration: r.calibration.clone(),
            driver: r.driver.as_ref().map(|d| {
                d.label
                    .clone()
                    .unwrap_or_else(|| "Unnamed driver profile".into())
            }),
            role: r.bot.as_ref().map(|b| b.role),
            control: match (&r.bot, r.route.is_empty()) {
                (Some(_), true) => "Bot policy",
                (Some(_), false) => "Authored route, then bot policy",
                (None, true) => "Built-in planner, no bot policy",
                (None, false) => "Authored route, then built-in planner",
            }
            .into(),
        })
        .collect()
}
pub(crate) fn inputs_of(robots: &[&[RobotProvenance]]) -> Inputs {
    if robots
        .iter()
        .flat_map(|list| list.iter())
        .any(|r| r.inputs == Inputs::Uncertain)
    {
        Inputs::Uncertain
    } else {
        Inputs::Nominal
    }
}
fn provenance(spec: &ExperimentSpec) -> Provenance {
    let (baseline, variant) = (
        robot_provenance(&spec.baseline.season),
        robot_provenance(&spec.variant.season),
    );
    Provenance {
        inputs: inputs_of(&[&baseline, &variant]),
        baseline,
        variant,
    }
}

/// A finished trial: its metrics and, on request, its events.
pub struct Run {
    pub metrics: TrialMetrics,
    pub events: Option<Vec<LedgerEvent>>,
}
/// Why a trial produced no metrics.
pub enum Stop {
    Cancelled,
    Failed(String),
}
/// Runs one headless match with the authoritative engine and measures it. `slot` is the focus
/// robot, `keep` retains the event list. Checks `cancel` every [`CANCEL_INTERVAL`] ticks and
/// piece conservation on every tick.
pub fn simulate(
    season: &Season,
    seed: u32,
    slot: usize,
    cancel: &AtomicBool,
    keep: bool,
) -> Result<Run, Stop> {
    let mut game =
        Game::new(season.clone(), seed, None).map_err(|e| Stop::Failed(format!("{e:#}")))?;
    let ticks = season.duration();
    for n in 0..ticks {
        if n % CANCEL_INTERVAL == 0 && cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        if game.done() {
            break;
        }
        game.step(Input::default());
        if !game.conserved() {
            return Err(Stop::Failed(format!(
                "Piece conservation failed at tick {}",
                game.tick
            )));
        }
    }
    let snap = game.snapshot();
    if let Some(fault) = &snap.fault {
        return Err(Stop::Failed(format!(
            "Engine fault at tick {}: {fault}",
            snap.tick
        )));
    }
    if !snap.done || snap.tick != ticks {
        return Err(Stop::Failed(format!(
            "Run incomplete at {} of {ticks} ticks",
            snap.tick
        )));
    }
    let ledger = digest(&game.ledger).map_err(|e| Stop::Failed(e.to_string()))?;
    let metrics = metrics::measure(
        season,
        slot,
        game.ledger.iter().map(Line::from),
        &Final::from(&snap),
        ledger,
    )
    .map_err(|e| Stop::Failed(format!("{e:#}")))?;
    Ok(Run {
        metrics,
        events: keep.then(|| game.ledger.iter().map(LedgerEvent::from).collect()),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Trials finished, including failed ones.
    pub completed: usize,
    pub total: usize,
}
pub struct Options<'a> {
    /// Worker threads. `None` uses [`default_threads`]. Clamped to 1 to [`MAX_THREADS`].
    pub threads: Option<usize>,
    /// Set to stop: running trials end within [`CANCEL_INTERVAL`] ticks and no new one starts.
    pub cancel: &'a AtomicBool,
    /// Called after each finished trial, one call at a time, with rising `completed`.
    pub progress: Option<&'a (dyn Fn(Progress) + Sync)>,
    /// Keep the full event lists of this seed in the record. Experiments only.
    pub keep_events: Option<u32>,
    /// Hash of the executable, recorded as `engine.build`.
    pub build: Option<String>,
    /// Timestamp text recorded as `created`. Only the checksum covers it.
    pub created: Option<String>,
}
impl<'a> Options<'a> {
    pub fn new(cancel: &'a AtomicBool) -> Self {
        Options {
            threads: None,
            cancel,
            progress: None,
            keep_events: None,
            build: None,
            created: None,
        }
    }
}
/// Available cores minus one, at least 1 and at most 4.
pub fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .saturating_sub(1)
        .clamp(1, 4)
}

pub(crate) struct Job<'a> {
    pub season: &'a Season,
    pub seed: u32,
    pub keep: bool,
}
pub(crate) type Outcome = Option<Result<Run, String>>;
/// Runs the jobs on bounded worker threads. The result has one slot per job in job order:
/// `None` when the job did not finish because of cancellation, otherwise the run or its error.
/// A panic inside a trial is caught and recorded as that trial's error.
pub(crate) fn pool<F>(jobs: &[Job], slot: usize, options: &Options, trial: &F) -> Vec<Outcome>
where
    F: Fn(&Season, u32, usize, &AtomicBool, bool) -> Result<Run, Stop> + Sync,
{
    let threads = options
        .threads
        .unwrap_or_else(default_threads)
        .clamp(1, MAX_THREADS)
        .min(jobs.len().max(1));
    let next = AtomicUsize::new(0);
    let done = Mutex::new((jobs.iter().map(|_| None).collect::<Vec<Outcome>>(), 0usize));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                if options.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(i) else { break };
                let outcome = match catch_unwind(AssertUnwindSafe(|| {
                    trial(job.season, job.seed, slot, options.cancel, job.keep)
                })) {
                    Ok(Ok(run)) => Ok(run),
                    Ok(Err(Stop::Failed(error))) => Err(error),
                    Ok(Err(Stop::Cancelled)) => break,
                    Err(payload) => Err(format!(
                        "Engine panic: {}",
                        payload
                            .downcast_ref::<&str>()
                            .map(|s| s.to_string())
                            .or_else(|| payload.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "no message".into())
                    )),
                };
                let mut guard = done.lock().unwrap_or_else(|e| e.into_inner());
                guard.0[i] = Some(outcome);
                guard.1 += 1;
                if let Some(report) = options.progress {
                    report(Progress {
                        completed: guard.1,
                        total: jobs.len(),
                    });
                }
            });
        }
    });
    done.into_inner().unwrap_or_else(|e| e.into_inner()).0
}

/// The metric the headline verdict is about: the focus robot's direct points for a
/// single-variable experiment, the score margin of its alliance otherwise.
pub fn primary_metric(kind: Kind) -> &'static str {
    match kind {
        Kind::SingleVariable | Kind::Sensitivity | Kind::Range => "focus.direct_points",
        Kind::Archetype | Kind::Alliance => "match.margin",
    }
}
/// Statistics over the seeds that finished in both arms.
pub fn summarize(spec: &ExperimentSpec, trials: &[Trial], provenance: &Provenance) -> Summary {
    let mut by_seed: BTreeMap<u32, [Option<&TrialMetrics>; 2]> = BTreeMap::new();
    for t in trials {
        by_seed.entry(t.seed).or_default()[t.arm as usize] = t.metrics.as_ref();
    }
    let pairs: Vec<(u32, &TrialMetrics, &TrialMetrics)> = by_seed
        .iter()
        .filter_map(|(seed, [a, b])| Some((*seed, (*a)?, (*b)?)))
        .collect();
    let metrics: Vec<MetricSummary> = METRICS
        .iter()
        .map(|m| {
            let values: Vec<(Option<f64>, Option<f64>)> = pairs
                .iter()
                .map(|(_, a, b)| (m.value(a, spec.slot), m.value(b, spec.slot)))
                .collect();
            let (a, b): (Vec<f64>, Vec<f64>) = values
                .iter()
                .filter_map(|(a, b)| Some(((*a)?, (*b)?)))
                .unzip();
            let column = |first: bool| {
                let side: Vec<f64> = values
                    .iter()
                    .filter_map(|v| if first { v.0 } else { v.1 })
                    .collect();
                stats::describe(&side)
            };
            MetricSummary {
                key: m.key.into(),
                label: m.label.into(),
                unit: m.unit.into(),
                higher_is_better: m.higher_is_better,
                baseline: column(true),
                variant: column(false),
                paired: stats::paired(&a, &b, m.higher_is_better),
            }
        })
        .collect();
    let primary = primary_metric(spec.kind);
    let headline = metrics
        .iter()
        .find(|m| m.key == primary)
        .and_then(|m| m.paired.as_ref());
    let tally = |pick: fn(&(u32, &TrialMetrics, &TrialMetrics)) -> MatchResult| {
        let mut t = Tally::default();
        for p in &pairs {
            match pick(p) {
                MatchResult::Win => t.wins += 1,
                MatchResult::Tie => t.ties += 1,
                MatchResult::Loss => t.losses += 1,
            }
        }
        t
    };
    // The shared caveat is given each robot slot once (uncalibrated when either arm runs it on
    // builder values); its sentence is then replaced below by one that counts each arm's robots
    // and says so, the total earlier records and tests state (experiment-5).
    let robots = provenance.baseline.len().max(provenance.variant.len());
    let uncalibrated = (0..robots)
        .filter(|&i| {
            [&provenance.baseline, &provenance.variant]
                .iter()
                .any(|arm| arm.get(i).is_some_and(|r| r.calibration.is_none()))
        })
        .count();
    let mut limitations = stats::limitations(Caveats {
        pairs: pairs.len(),
        uncertain: provenance.inputs == Inputs::Uncertain,
        uncalibrated,
        robots,
        no_spread: headline.is_some_and(|p| p.sd == Some(0.)),
    });
    // The shared sentence counts robots; an experiment has each robot once per arm. Its count
    // keeps the per-arm total the records have always stated, and says that it is one.
    let total = provenance.baseline.len() + provenance.variant.len();
    let counted = |arm: &[RobotProvenance]| arm.iter().filter(|r| r.calibration.is_none()).count();
    let (ua, ub) = (counted(&provenance.baseline), counted(&provenance.variant));
    let shared = format!("{uncalibrated} of {robots} robots use uncalibrated");
    if let Some(line) = limitations.iter_mut().find(|l| l.starts_with(&shared)) {
        *line = format!(
            "Counting the robots of A and B separately, {} of {total} robots use uncalibrated builder values rather than measurements ({ua} of {} in A, {ub} of {} in B).",
            ua + ub,
            provenance.baseline.len(),
            provenance.variant.len()
        );
    }
    if let Some(text) = incomplete(pairs.len(), spec.seeds.len()) {
        limitations.insert(0, text);
    }
    // A driver parameter on a bot without a behavioural profile also switches that behaviour
    // on in B (experiment-2). The form says so; the record now does too.
    if let Some(caveat) = spec
        .parameter
        .as_ref()
        .and_then(|c| parameters::parameter(&c.id).ok())
        .and_then(|p| p.caveat(spec.baseline.season.robots.get(spec.slot)?))
    {
        limitations.insert(0, format!("{caveat}."));
    }
    if let Some(text) = driver_caveat(spec) {
        limitations.insert(0, text);
    }
    limitations.splice(
        0..0,
        mixed_models(&spec.baseline.season, &spec.variant.season),
    );
    Summary {
        requested: spec.seeds.len(),
        pairs: pairs.len(),
        seeds: pairs.iter().map(|p| p.0).collect(),
        primary: primary.into(),
        verdict: headline.map_or(Verdict::Inconclusive, |p| p.verdict),
        baseline_results: tally(|p| p.1.result),
        variant_results: tally(|p| p.2.result),
        limitations,
        metrics,
    }
}
/// Robots whose driver (driver profile, or bot speed, reactions and steering) differs between
/// the arms as played, and whether anything else about that robot differs too.
pub fn driver_differences(spec: &ExperimentSpec) -> Vec<(String, bool)> {
    let (a, b) = (
        spec.baseline.season.resolved(),
        spec.variant.season.resolved(),
    );
    a.robots
        .iter()
        .zip(&b.robots)
        .filter_map(|(x, y)| {
            let part = |r: &Robot| {
                let mut v = json(r).unwrap_or_default();
                let o = v.as_object_mut()?;
                let mut driver = o.remove("driver").unwrap_or_default();
                // A label is a name, not behaviour.
                if let Some(d) = driver.as_object_mut() {
                    d.remove("label");
                    if d.is_empty() {
                        driver = Value::Null;
                    }
                }
                let mut bot = o.remove("bot").unwrap_or_default();
                // The role is a strategy the design is compared under, not skill.
                let role = bot.as_object_mut().and_then(|b| b.remove("role"));
                Some((driver, bot, role, v))
            };
            let ((da, ba, ra, rest_a), (db, bb, rb, rest_b)) = (part(x)?, part(y)?);
            (da != db || ba != bb).then(|| (x.id.clone(), rest_a != rest_b || ra != rb))
        })
        .collect()
}
/// A comparison whose arms give a robot different drivers says so: the driver can decide it.
/// A single-variable test of a driver setting already names its variable.
fn driver_caveat(spec: &ExperimentSpec) -> Option<String> {
    if spec.kind == Kind::SingleVariable {
        return None;
    }
    let found = driver_differences(spec);
    let both: Vec<&str> = (found.iter().filter(|f| f.1).map(|f| f.0.as_str())).collect();
    let only: Vec<&str> = (found.iter().filter(|f| !f.1).map(|f| f.0.as_str())).collect();
    let list = |ids: &[&str]| ids.join(", ");
    match (both.is_empty(), only.is_empty()) {
        (true, true) => None,
        (false, _) => Some(format!(
            "A and B differ in the driver as well as the robot ({}{}). A different driver setting alone can reverse a comparison of two designs, so this result does not say which design is better. Give both the same driver, or run each design with each driver.",
            list(&both),
            if only.is_empty() { String::new() } else { format!("; driver only: {}", list(&only)) }
        )),
        (true, false) => Some(format!(
            "A and B differ only in driver settings ({}). This compares drivers, not robot designs.",
            list(&only)
        )),
    }
}
/// Robots that run on the battery and motor model in one arm only. Their difference is then
/// partly that of two models, which no number of seeds takes out.
fn mixed_models(a: &Season, b: &Season) -> Option<String> {
    let on = |r: &Robot| Power::of(r).is_some();
    let mixed: Vec<&str> = (a.robots.iter().zip(&b.robots))
        .filter(|(x, y)| on(x) != on(y))
        .map(|(x, _)| x.id.as_str())
        .collect();
    (!mixed.is_empty()).then(|| {
        format!(
            "{} on a battery and motors in only one of A and B, so part of the difference comes from the drive model and not from the robot. Switch it on or off in both to compare the robots.",
            match mixed.as_slice() {
                [one] => format!("{one} runs"),
                all => format!("{} run", all.join(", ")),
            }
        )
    })
}
/// The caveat for a run that was cancelled or had failed trials: the statistics cover fewer
/// seeds than were asked for. `None` when every seed is covered or none is (the sample-size
/// caveat already says there is nothing to compare).
pub(crate) fn incomplete(covered: usize, requested: usize) -> Option<String> {
    (covered > 0 && covered < requested).then(|| {
        format!(
            "Incomplete: the statistics cover {covered} of the {requested} requested seeds, those that finished for every setting. If trials stopped or failed for a reason connected to the change being tested, leaving them out biases the comparison."
        )
    })
}

fn checksum(record: &ExperimentRecord) -> Result<String> {
    let mut copy = record.clone();
    copy.checksum = String::new();
    digest(&copy)
}
fn failures(trials: &[Trial]) -> Vec<Failure> {
    trials
        .iter()
        .filter_map(|t| {
            Some(Failure {
                seed: t.seed,
                arm: t.arm,
                error: t.error.clone()?,
            })
        })
        .collect()
}
/// Builds the record from the spec and the trials. Everything except the trials, the retained
/// events, `created` and `engine` is derived here, which is what [`verify`] recomputes.
fn assemble(
    spec: &ExperimentSpec,
    status: Status,
    trials: Vec<Trial>,
    events: Option<Retained>,
    engine: Engine,
    created: Option<String>,
) -> Result<ExperimentRecord> {
    let changes = spec.validate()?;
    let provenance = provenance(spec);
    let summary = summarize(spec, &trials, &provenance);
    let hashes = Hashes {
        spec: digest(spec)?,
        baseline: digest(&spec.baseline.season)?,
        variant: digest(&spec.variant.season)?,
        results: digest(&(status, &trials, &summary))?,
    };
    let mut record = ExperimentRecord {
        format: FORMAT.into(),
        version: VERSION,
        status,
        created,
        held_constant: held_constant(spec, &changes, &engine),
        engine,
        changes,
        provenance,
        failures: failures(&trials),
        trials,
        summary,
        events,
        hashes,
        spec: spec.clone(),
        checksum: String::new(),
    };
    record.checksum = checksum(&record)?;
    Ok(record)
}

/// Runs the experiment with the authoritative engine.
pub fn run(spec: &ExperimentSpec, options: &Options) -> Result<ExperimentRecord> {
    run_with(spec, options, simulate)
}
/// Refuses a new single-variable spec whose parameter could not reach the simulation on the
/// focus robot, as [`single_variable`] and new sweeps do (experiment-6). Stored records are
/// only checked against what the parameter is stored in, so [`verify`] and [`reproduce`] never
/// call this.
fn check_new(spec: &ExperimentSpec) -> Result<()> {
    if let (Kind::SingleVariable, Some(change)) = (spec.kind, &spec.parameter) {
        let p = parameters::parameter(&change.id)?;
        if let Some(robot) = spec.baseline.season.robots.get(spec.slot) {
            p.available(robot)
                .map_err(|reason| anyhow::anyhow!("E_UNAVAILABLE {}: {reason}", p.id))?;
        }
    }
    Ok(())
}
/// [`run`] with the per-trial function supplied by the caller. The seam exists so tests can
/// make a chosen trial fail; production callers use [`run`].
#[doc(hidden)]
pub fn run_with<F>(spec: &ExperimentSpec, options: &Options, trial: F) -> Result<ExperimentRecord>
where
    F: Fn(&Season, u32, usize, &AtomicBool, bool) -> Result<Run, Stop> + Sync,
{
    spec.validate()?;
    check_new(spec)?;
    execute(spec, options, trial)
}
/// Runs a validated spec. [`reproduce`] reruns stored records through this, without the checks
/// only new specs get.
fn execute<F>(spec: &ExperimentSpec, options: &Options, trial: F) -> Result<ExperimentRecord>
where
    F: Fn(&Season, u32, usize, &AtomicBool, bool) -> Result<Run, Stop> + Sync,
{
    spec.validate()?;
    let mut seeds = spec.seeds.clone();
    seeds.sort_unstable();
    if let Some(seed) = options.keep_events {
        ensure!(
            seeds.contains(&seed),
            "E_SEEDS cannot keep events for seed {seed}: it is not in the seed list"
        );
    }
    let arms = [
        (ArmId::Baseline, &spec.baseline.season),
        (ArmId::Variant, &spec.variant.season),
    ];
    let config = [digest(arms[0].1)?, digest(arms[1].1)?];
    let jobs: Vec<Job> = seeds
        .iter()
        .flat_map(|&seed| {
            arms.iter().map(move |(_, season)| Job {
                season,
                seed,
                keep: options.keep_events == Some(seed),
            })
        })
        .collect();
    let mut outcomes = pool(&jobs, spec.slot, options, &trial);
    let finished = outcomes.iter().all(Option::is_some);
    let mut trials = vec![];
    let mut events = None;
    for (k, &seed) in seeds.iter().enumerate() {
        // Only seeds that finished in both arms are kept.
        let (Some(a), Some(b)) = (outcomes[2 * k].take(), outcomes[2 * k + 1].take()) else {
            continue;
        };
        if let (
            Ok(Run {
                events: Some(x), ..
            }),
            Ok(Run {
                events: Some(y), ..
            }),
        ) = (&a, &b)
        {
            events = Some(Retained {
                seed,
                baseline: x.clone(),
                variant: y.clone(),
            });
        }
        for (i, outcome) in [a, b].into_iter().enumerate() {
            let (error, metrics) = match outcome {
                Ok(run) => (None, Some(run.metrics)),
                Err(error) => (Some(error), None),
            };
            trials.push(Trial {
                seed,
                arm: arms[i].0,
                config: config[i].clone(),
                error,
                metrics,
            });
        }
    }
    let status = if !finished {
        Status::Cancelled
    } else if trials.iter().any(|t| t.error.is_some()) {
        Status::Partial
    } else {
        Status::Complete
    };
    assemble(
        spec,
        status,
        trials,
        events,
        Engine::current(options.build.clone()),
        options.created.clone(),
    )
}

/// The arithmetic every stored trial must satisfy on its own.
pub(crate) fn check_metrics(season: &Season, slot: usize, m: &TrialMetrics) -> Result<()> {
    let side = season.robots[slot].side;
    ensure!(
        m.ticks == season.duration()
            && m.robots.len() == season.robots.len()
            && m.robots
                .iter()
                .zip(&season.robots)
                .all(|(x, r)| x.id == r.id
                    && x.side == r.side
                    && x.points_by_phase.len() == season.phases.len()),
        "trial metrics do not describe this season"
    );
    // Stored numbers are untrusted here, so sums are taken in 64 bits and cannot overflow.
    let wide = |values: &[i32]| values.iter().map(|v| i64::from(*v)).sum::<i64>();
    ensure!(
        i64::from(m.margin) == i64::from(m.score[side]) - i64::from(m.score[1 - side])
            && m.result
                == match m.margin {
                    1.. => MatchResult::Win,
                    0 => MatchResult::Tie,
                    _ => MatchResult::Loss,
                },
        "margin or result does not follow from the score"
    );
    for (i, a) in m.alliances.iter().enumerate() {
        let direct: i64 = m
            .robots
            .iter()
            .filter(|r| r.side == i)
            .map(|r| i64::from(r.direct_points))
            .sum();
        ensure!(
            a.side == i
                && a.score == m.score[i]
                && a.ranking_points == m.ranking[i]
                && i64::from(a.direct_points) == direct
                && a.debits >= 0
                && a.awards_from_opponent >= 0
                && i64::from(a.score)
                    == wide(&[a.direct_points, a.awards_from_opponent, a.other_points])
                        - i64::from(a.debits)
                && a.points_by_phase.len() == season.phases.len()
                && wide(&a.points_by_phase) == i64::from(a.score),
            "alliance {i} totals are inconsistent with the score"
        );
    }
    for r in &m.robots {
        ensure!(
            r.direct_points >= 0
                && wide(&r.points_by_phase) == i64::from(r.direct_points)
                && r.points_per_minute
                    == f64::from(r.direct_points) * 6000. / f64::from(m.ticks.max(1))
                && r.failures.checked_total().is_some(),
            "robot {} points are inconsistent",
            r.id
        );
    }
    Ok(())
}
/// The parts of a summary that are numbers and decisions, without wording.
fn facts(summary: &Summary) -> Summary {
    let mut s = summary.clone();
    s.limitations.clear();
    for m in &mut s.metrics {
        m.label.clear();
        m.unit.clear();
    }
    s
}
/// A stored `modified` flag must be what the season gives. Records written before the flag was
/// recorded have none, and are not checked for it.
pub(crate) fn check_modified(
    stored: &[RobotProvenance],
    derived: &[RobotProvenance],
) -> Result<()> {
    for (s, d) in stored.iter().zip(derived) {
        ensure!(
            s.modified.is_none() || s.modified == d.modified,
            "E_DERIVED the stored calibration state of robot {} is not what its season gives",
            s.id
        );
    }
    Ok(())
}
fn origin(p: &Provenance) -> Result<Value> {
    let robots = |list: &[RobotProvenance]| {
        list.iter()
            .map(|r| {
                json(&(
                    r.index,
                    &r.id,
                    r.side,
                    r.inputs,
                    &r.calibration,
                    &r.driver,
                    r.role,
                ))
            })
            .collect::<Result<Vec<Value>>>()
    };
    json(&(p.inputs, robots(&p.baseline)?, robots(&p.variant)?))
}
/// Proves a record is internally consistent: version, checksum, a valid spec, every hash, the
/// trial layout, each trial's own arithmetic, and that the changes, provenance, failure list
/// and summary statistics are exactly what the spec and trials give. An edited score, trial or
/// summary is rejected. Wording (labels, limitation and held-constant sentences) is covered by
/// the checksum only. It does not rerun the simulation; [`reproduce`] does.
pub fn verify(record: &ExperimentRecord) -> Result<()> {
    ensure!(
        record.format == FORMAT && record.version == VERSION,
        "E_VERSION not a version {VERSION} experiment record"
    );
    ensure!(
        record.checksum == checksum(record)?,
        "E_CHECKSUM the record changed or is damaged"
    );
    let spec = &record.spec;
    let arms = [&spec.baseline.season, &spec.variant.season];
    let mut seen = BTreeSet::new();
    ensure!(
        record.trials.len().is_multiple_of(2),
        "E_TRIALS trials are not in baseline and variant pairs"
    );
    for pair in record.trials.chunks(2) {
        ensure!(
            pair[0].arm == ArmId::Baseline
                && pair[1].arm == ArmId::Variant
                && pair[0].seed == pair[1].seed
                && spec.seeds.contains(&pair[0].seed)
                && seen.last().is_none_or(|last| *last < pair[0].seed)
                && seen.insert(pair[0].seed),
            "E_TRIALS trials are not ordered pairs of requested seeds"
        );
    }
    // The spec and each stored trial are checked before anything is computed from them.
    spec.validate()?;
    let configs = [digest(arms[0])?, digest(arms[1])?];
    for t in &record.trials {
        ensure!(
            t.config == configs[t.arm as usize] && t.error.is_some() != t.metrics.is_some(),
            "E_TRIALS seed {} {:?} has the wrong configuration hash or shape",
            t.seed,
            t.arm
        );
        if let Some(m) = &t.metrics {
            check_metrics(arms[t.arm as usize], spec.slot, m)
                .with_context(|| format!("E_TRIALS seed {} {:?} was edited", t.seed, t.arm))?;
        }
    }
    // Rebuilds every derived part from the spec and the trials.
    let expected = assemble(
        spec,
        record.status,
        record.trials.clone(),
        record.events.clone(),
        record.engine.clone(),
        record.created.clone(),
    )?;
    let failed = record.trials.iter().any(|t| t.error.is_some());
    ensure!(
        match record.status {
            Status::Complete => seen.len() == spec.seeds.len() && !failed,
            Status::Partial => seen.len() == spec.seeds.len() && failed,
            Status::Cancelled => seen.len() < spec.seeds.len(),
        },
        "E_STATUS status {:?} does not match the trials",
        record.status
    );
    ensure!(
        record.hashes.spec == expected.hashes.spec
            && record.hashes.baseline == expected.hashes.baseline
            && record.hashes.variant == expected.hashes.variant
            && record.hashes.results == digest(&(record.status, &record.trials, &record.summary))?,
        "E_HASH a stored hash does not match the spec, seasons or results"
    );
    for (name, stored, derived) in [
        (
            "summary",
            json(&facts(&record.summary))?,
            json(&facts(&expected.summary))?,
        ),
        ("changes", json(&record.changes)?, json(&expected.changes)?),
        (
            "provenance",
            origin(&record.provenance)?,
            origin(&expected.provenance)?,
        ),
        (
            "failures",
            json(&record.failures)?,
            json(&expected.failures)?,
        ),
    ] {
        ensure!(
            stored == derived,
            "E_DERIVED the stored {name} is not what the spec and trials give"
        );
    }
    check_modified(&record.provenance.baseline, &expected.provenance.baseline)?;
    check_modified(&record.provenance.variant, &expected.provenance.variant)?;
    if let Some(kept) = &record.events {
        for (arm, events) in [
            (ArmId::Baseline, &kept.baseline),
            (ArmId::Variant, &kept.variant),
        ] {
            let m = record
                .trials
                .iter()
                .find(|t| t.seed == kept.seed && t.arm == arm)
                .and_then(|t| t.metrics.as_ref())
                .context("E_EVENTS retained events have no finished trial")?;
            ensure!(
                digest(events)? == m.ledger,
                "E_EVENTS retained {arm:?} events do not match the trial's ledger hash"
            );
            let again = metrics::measure(
                arms[arm as usize],
                spec.slot,
                events.iter().map(Line::from),
                &Final::from(m),
                m.ledger.clone(),
            )
            .with_context(|| format!("E_EVENTS retained {arm:?} events are not a valid ledger"))?;
            ensure!(
                again == *m,
                "E_EVENTS {arm:?} metrics do not follow from the retained events"
            );
        }
    }
    Ok(())
}
/// Reruns a verified record's spec and requires the same status and the same trials (metrics
/// and ledger hashes). This is the only check that proves the numbers came from the engine. A
/// cancelled record cannot be reproduced.
pub fn reproduce(record: &ExperimentRecord, options: &Options) -> Result<ExperimentRecord> {
    verify(record)?;
    ensure!(
        record.status != Status::Cancelled,
        "E_STATUS a cancelled record holds only part of its seeds and cannot be reproduced"
    );
    let again = execute(&record.spec, options, simulate)?;
    ensure!(
        again.status != Status::Cancelled,
        "E_STATUS the rerun was cancelled"
    );
    // The trials are compared, not the results hash: that hash also covers the summary's
    // wording, which a later release may change without changing any number. `verify` has
    // already proven that the stored summary follows from the stored trials.
    if again.status != record.status || again.trials != record.trials {
        let differing = again
            .trials
            .iter()
            .zip(&record.trials)
            .find(|(a, b)| a != b)
            .map_or("the status or the trial count".to_string(), |(a, _)| {
                format!("seed {} {:?}", a.seed, a.arm)
            });
        bail!(
            "E_REPRODUCE the rerun does not give the recorded trials: {differing} differs (rerun results {}, recorded {}). Recorded with core {} build {}; this is core {} build {}",
            again.hashes.results,
            record.hashes.results,
            record.engine.version,
            record.engine.build.as_deref().unwrap_or("unknown"),
            again.engine.version,
            again.engine.build.as_deref().unwrap_or("unknown")
        );
    }
    Ok(again)
}
