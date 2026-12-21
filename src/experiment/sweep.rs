//! Sensitivity sweeps: one parameter on one robot over several values, every value run on the
//! same seeds, each compared with the first (reference) value.
//!
//! Limits: 2 to [`MAX_VALUES`] values that stay distinct after quantization, 1 to
//! [`MAX_SWEEP_SEEDS`] unique seeds (at most 270 trials), and values x seeds x match duration at
//! most [`super::MAX_TRIAL_TICKS`] simulated ticks.
//!
//! All statistics use matched seeds only: the seeds for which every value produced the metric.
//! New sweeps refuse a metric a finished match can lack ([`metrics::Metric::optional`]), so for
//! them matched seeds are the seeds every value finished. On a tie for the best mean `best`
//! names the first tied value by convention; [`unique_best`] is what views show.
//! Intervals are per value against the reference and are not adjusted for comparing several
//! values at once.
use super::metrics::{self, Metric, TrialMetrics};
use super::parameters::{self, UnitKind};
use super::{
    check_metrics, check_seeds, check_work, digest, inputs_of, json, pool, robot_provenance, text,
    Engine, Inputs, Job, Kind, Options, RobotProvenance, Run, Status, Stop, VERSION,
};
use crate::model::Season;
use crate::sim::driver::behavioural;
use crate::stats::{self, Caveats, Describe, Paired};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

pub const FORMAT: &str = "fieldlab-sweep";
pub const MAX_VALUES: usize = 9;
pub const MAX_SWEEP_SEEDS: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepSpec {
    pub version: u32,
    pub name: String,
    /// The engineering hypothesis in words.
    pub question: String,
    pub season: Season,
    /// Robot whose parameter is swept. Robot metrics are reported for it.
    pub slot: usize,
    /// Parameter id from the experiment vocabulary.
    pub parameter: String,
    /// Entered values in physical units. The first is the reference.
    pub values: Vec<f64>,
    pub seeds: Vec<u32>,
    /// Key of the metric of interest, for example `focus.direct_points`.
    pub metric: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepTrial {
    pub seed: u32,
    pub error: Option<String>,
    pub metrics: Option<TrialMetrics>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepPoint {
    pub entered: f64,
    /// What the engine simulates after quantization.
    pub effective: f64,
    /// SHA-256 of this value's season.
    pub config: String,
    /// One per kept seed, ascending.
    pub trials: Vec<SweepTrial>,
    /// The metric of interest over the matched seeds.
    pub stats: Option<Describe>,
    /// This value minus the reference value over the matched seeds. Absent for the reference.
    pub paired: Option<Paired>,
}
/// Change in the metric between two neighbouring values, in ascending value order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gain {
    pub from: f64,
    pub to: f64,
    /// Mean metric at `to` minus mean metric at `from`, matched seeds.
    pub change: f64,
    /// `change` per unit of the parameter.
    pub per_unit: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Analysis {
    pub metric: String,
    pub higher_is_better: bool,
    /// Seeds for which every value produced the metric.
    pub matched: usize,
    pub gains: Vec<Gain>,
    /// Effective value with the best mean metric: the first in ascending order when several
    /// share it, a convention only (read it through [`unique_best`]). Absent without matched
    /// seeds.
    pub best: Option<f64>,
    /// See [`analyze`].
    pub diminishing_returns: bool,
    /// See [`analyze`].
    pub reversal: bool,
    pub notes: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepParameter {
    pub id: String,
    pub label: String,
    pub kind: UnitKind,
    pub unit: String,
    pub note: String,
    /// Robot the parameter is swept on.
    pub robot: String,
    /// The value in the season as supplied.
    pub current: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepFailure {
    pub entered: f64,
    pub seed: u32,
    pub error: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepHashes {
    pub spec: String,
    /// The season as supplied.
    pub season: String,
    /// Status and points.
    pub results: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepRecord {
    pub format: String,
    pub version: u32,
    pub kind: Kind,
    pub status: Status,
    /// Caller-supplied timestamp. Only the checksum covers it.
    pub created: Option<String>,
    pub engine: Engine,
    pub spec: SweepSpec,
    pub parameter: SweepParameter,
    pub inputs: Inputs,
    pub provenance: Vec<RobotProvenance>,
    /// In the order the values were entered. The first is the reference.
    pub points: Vec<SweepPoint>,
    pub analysis: Analysis,
    pub failures: Vec<SweepFailure>,
    pub limitations: Vec<String>,
    pub hashes: SweepHashes,
    /// SHA-256 of the record with this field empty.
    pub checksum: String,
}

impl SweepSpec {
    /// Checks the spec and returns the effective value and season of each point.
    pub fn plan(&self) -> Result<Vec<(f64, Season)>> {
        ensure!(
            self.version == VERSION,
            "E_VERSION sweep spec version {} is not {VERSION}",
            self.version
        );
        ensure!(
            text(&self.name, 120),
            "E_NAME name must have 1 to 120 characters"
        );
        ensure!(
            text(&self.question, 500),
            "E_QUESTION state the hypothesis in 1 to 500 characters"
        );
        check_seeds(&self.seeds, MAX_SWEEP_SEEDS)?;
        ensure!(
            (2..=MAX_VALUES).contains(&self.values.len()),
            "E_VALUES supply 2 to {MAX_VALUES} values, got {}",
            self.values.len()
        );
        metrics::metric(&self.metric)?;
        self.season
            .validate()
            .context("E_SEASON the season is invalid")?;
        let p = parameters::parameter(&self.parameter)?;
        // Swept as played: each bot carries its whole driver profile (`Season::resolved`).
        let base = self.season.resolved();
        let robot = base
            .robots
            .get(self.slot)
            .with_context(|| format!("E_SLOT robot {} does not exist", self.slot))?;
        let mut plan: Vec<(f64, Season)> = vec![];
        for (i, &value) in self.values.iter().enumerate() {
            let (next, effective) = p.quantize(robot, value)?;
            if let Some(k) = plan.iter().position(|(e, _)| *e == effective) {
                anyhow::bail!(
                    "E_VALUES values {} and {value} are both simulated as {effective} {}. Remove one",
                    self.values[k],
                    p.kind.unit()
                );
            }
            let mut season = base.clone();
            season.robots[self.slot] = next;
            season.validate().with_context(|| {
                format!(
                    "E_SEASON value {i} ({} = {value}) makes the season invalid",
                    p.id
                )
            })?;
            plan.push((effective, season));
        }
        check_work(self.values.len() * self.seeds.len(), self.season.duration())?;
        Ok(plan)
    }
}

/// One value's statistics on the metric of interest.
#[derive(Debug, Clone, PartialEq)]
pub struct PointStats {
    /// The metric over the matched seeds.
    pub stats: Option<Describe>,
    /// This value minus the reference over the matched seeds. Absent for the reference.
    pub paired: Option<Paired>,
}
/// Statistics per point and the sweep analysis, from the metric values of each point over the
/// matched seeds. `effective[i]` is the parameter value of point `i`, `samples[i]` its metric
/// values in matched-seed order; point 0 is the reference. Pure arithmetic, so it can be
/// tested on constructed numbers.
///
/// - `gains`: change in the mean metric between neighbouring values in ascending value order.
/// - `diminishing_returns`: with at least three values, (a) the swept range changes the metric
///   detectably: the paired difference between the value with the best mean and the value with
///   the worst mean, over the matched seeds, gives a direction by the [`stats::Verdict`] rule
///   (at least 5 seeds and a 95% interval that excludes zero); and (b) walking the values in
///   the direction that improves the metric overall, the last step's improvement per unit is
///   less than half of the best step's. Without (a) the gains are differences of noise and no
///   trend is reported. (a) is a necessary condition, not a corrected test: the best and worst
///   values are picked after seeing the means.
/// - `reversal`: the mean paired difference against the reference is positive for one value
///   and negative for another, or one value's 95% interval contains zero while another's
///   excludes it. Either means the conclusion may depend on which plausible value is chosen.
///   The sign rule also fires when no difference is beyond its interval; the note then says
///   that it may be seed-to-seed noise.
pub fn analyze(
    metric: &str,
    higher_is_better: bool,
    effective: &[f64],
    samples: &[Vec<f64>],
) -> (Vec<PointStats>, Analysis) {
    let points: Vec<PointStats> = samples
        .iter()
        .enumerate()
        .map(|(i, s)| PointStats {
            stats: stats::describe(s),
            paired: (i > 0)
                .then(|| stats::paired(&samples[0], s, higher_is_better))
                .flatten(),
        })
        .collect();
    let mut order: Vec<(f64, f64)> = effective
        .iter()
        .zip(&points)
        .filter_map(|(v, p)| Some((*v, p.stats.as_ref()?.mean)))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let gains: Vec<Gain> = order
        .windows(2)
        .filter(|w| w[1].0 > w[0].0)
        .map(|w| Gain {
            from: w[0].0,
            to: w[1].0,
            change: w[1].1 - w[0].1,
            per_unit: (w[1].1 - w[0].1) / (w[1].0 - w[0].0),
        })
        // Never a NaN or infinity in the record, whatever numbers a caller passes.
        .filter(|g| {
            [g.from, g.to, g.change, g.per_unit]
                .iter()
                .all(|v| v.is_finite())
        })
        .collect();
    let sign = if higher_is_better { 1. } else { -1. };
    let matched = samples.first().map_or(0, Vec::len);
    let mut notes = vec![];
    // Improvement per unit at each step, walked in the direction that helps overall.
    let mut steps: Vec<f64> = gains.iter().map(|g| g.per_unit * sign).collect();
    let rising = order
        .first()
        .zip(order.last())
        .is_none_or(|(a, b)| (b.1 - a.1) * sign >= 0.);
    if !rising {
        steps = steps.iter().rev().map(|s| -s).collect();
    }
    let peak = steps.iter().copied().fold(f64::MIN, f64::max);
    let trend =
        steps.len() >= 2 && peak > 0. && steps.last().is_some_and(|last| *last < 0.5 * peak);
    // The best against the worst value on matched seeds: is there any effect to speak of?
    let mean = |i: usize| points[i].stats.as_ref().map(|d| d.mean * sign);
    let scored: Vec<(usize, f64)> = (0..points.len())
        .filter_map(|i| Some((i, mean(i)?)))
        .collect();
    let pick = |better: bool| {
        scored
            .iter()
            .copied()
            .reduce(|a, b| {
                if (b.1 > a.1) == better && b.1 != a.1 {
                    b
                } else {
                    a
                }
            })
            .map(|(i, _)| i)
    };
    let detectable = pick(true).zip(pick(false)).is_some_and(|(top, bottom)| {
        stats::paired(&samples[bottom], &samples[top], higher_is_better).is_some_and(|p| {
            matches!(
                p.verdict,
                stats::Verdict::FavorsVariant | stats::Verdict::FavorsBaseline
            )
        })
    });
    let diminishing_returns = trend && detectable;
    if diminishing_returns {
        let direction = if rising { "up" } else { "down" };
        notes.push(if steps.last().is_some_and(|last| *last < 0.) {
            format!(
                "Diminishing returns: the last step {direction} the parameter makes the metric worse, after an earlier step improved it."
            )
        } else {
            format!(
                "Diminishing returns: the last step {direction} the parameter gains less than half as much per unit as the best step."
            )
        });
    } else if trend {
        notes.push(format!(
            "The gains shrink toward one end of the range, but the best and worst values do not differ beyond the 95% interval of their paired difference over {matched} matched seed{} (a direction needs at least {}), so no diminishing-returns trend is reported.",
            if matched == 1 { "" } else { "s" },
            stats::MIN_DIRECTION_N
        ));
    }
    let paired: Vec<&Paired> = points.iter().filter_map(|p| p.paired.as_ref()).collect();
    let flips = paired.iter().any(|p| p.mean > 0.) && paired.iter().any(|p| p.mean < 0.);
    let intervals: Vec<[f64; 2]> = paired.iter().filter_map(|p| p.ci95).collect();
    let mixed = intervals
        .iter()
        .any(|[low, high]| *low <= 0. && *high >= 0.)
        && intervals.iter().any(|[low, high]| *low > 0. || *high < 0.);
    if flips {
        let interior = effective.first().is_some_and(|reference| {
            effective.iter().any(|v| v < reference) && effective.iter().any(|v| v > reference)
        });
        let beyond = intervals.iter().any(|[low, high]| *low > 0. || *high < 0.);
        notes.push(format!(
            "The mean difference from the reference is positive for some values and negative for others, so the conclusion may depend on the value chosen.{}{}",
            if beyond {
                ""
            } else {
                " None of these differences is beyond its 95% interval, so this may be seed-to-seed noise."
            },
            if interior {
                " The reference lies inside the swept range, so values below and above it can differ in opposite directions."
            } else {
                ""
            }
        ));
    }
    if mixed {
        notes.push(
            "Some values differ from the reference beyond their 95% interval while others do not, so the conclusion depends on the value chosen.".into(),
        );
    }
    // On a tie for the best mean this names the first tied value by convention only: the rule
    // is kept so stored records verify, and the record's limitations and [`unique_best`] say
    // that no value is best (experiment-7).
    let best = first_best(&order, higher_is_better);
    let analysis = Analysis {
        metric: metric.into(),
        higher_is_better,
        matched,
        gains,
        best,
        diminishing_returns,
        reversal: flips || mixed,
        notes,
    };
    (points, analysis)
}

/// The value with the best mean, as the record's `best` field holds it: walking the values in
/// ascending order, the first with the best mean. `order` is (effective value, mean), ascending
/// by value. On a tie this is a convention, not a finding; see [`unique_best`].
fn first_best(order: &[(f64, f64)], higher_is_better: bool) -> Option<f64> {
    let sign = if higher_is_better { 1. } else { -1. };
    order
        .iter()
        .copied()
        .reduce(|a, b| if (b.1 - a.1) * sign > 0. { b } else { a })
        .map(|(value, _)| value)
}
/// Effective value and mean of each point with statistics, ascending by value.
fn means(points: &[SweepPoint]) -> Vec<(f64, f64)> {
    let mut order: Vec<(f64, f64)> = points
        .iter()
        .filter_map(|p| Some((p.effective, p.stats.as_ref()?.mean)))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    order
}
/// The record's best value when its mean is strictly better than every other value's mean, and
/// `None` on a tie for the best mean, where the record's `best` names the first tied value by
/// convention only. Every view of a sweep shows this, not the raw field (experiment-7).
pub fn unique_best(record: &SweepRecord) -> Option<f64> {
    let best = record.analysis.best?;
    let sign = if record.analysis.higher_is_better {
        1.
    } else {
        -1.
    };
    let order = means(&record.points);
    let top = order.iter().find(|(v, _)| *v == best)?.1;
    order
        .iter()
        .filter(|(v, _)| *v != best)
        .all(|(_, m)| (top - m) * sign > 0.)
        .then_some(best)
}
fn seeds_text(n: usize) -> String {
    format!("{n} {}", if n == 1 { "seed" } else { "seeds" })
}
/// Seeds every value finished (no failure, metrics present), by trial index.
fn finished(points: &[SweepPoint]) -> usize {
    let count = points.first().map_or(0, |p| p.trials.len());
    (0..count)
        .filter(|&k| {
            points
                .iter()
                .all(|p| p.trials.get(k).is_some_and(|t| t.metrics.is_some()))
        })
        .count()
}

fn matched_samples(points: &[SweepPoint], metric: &Metric, slot: usize) -> Vec<Vec<f64>> {
    let count = points.first().map_or(0, |p| p.trials.len());
    let value = |p: &SweepPoint, k: usize| {
        p.trials
            .get(k)
            .and_then(|t| t.metrics.as_ref())
            .and_then(|m| metric.value(m, slot))
    };
    let matched: Vec<usize> = (0..count)
        .filter(|&k| points.iter().all(|p| value(p, k).is_some()))
        .collect();
    points
        .iter()
        .map(|p| matched.iter().filter_map(|&k| value(p, k)).collect())
        .collect()
}
fn checksum(record: &SweepRecord) -> Result<String> {
    let mut copy = record.clone();
    copy.checksum = String::new();
    digest(&copy)
}
/// Builds the record from the spec and the per-point trials. [`verify_sweep`] recomputes it.
/// Public for tests that need a record a current run would refuse to make (an optional metric),
/// as older builds wrote them.
#[doc(hidden)]
pub fn assemble(
    spec: &SweepSpec,
    status: Status,
    trials: Vec<Vec<SweepTrial>>,
    engine: Engine,
    created: Option<String>,
) -> Result<SweepRecord> {
    let plan = spec.plan()?;
    ensure!(
        trials.len() == plan.len(),
        "E_TRIALS one trial list per value is required"
    );
    let p = parameters::parameter(&spec.parameter)?;
    let metric = metrics::metric(&spec.metric)?;
    let robot = &spec.season.robots[spec.slot];
    let mut points = vec![];
    for (((effective, season), &entered), trials) in plan.iter().zip(&spec.values).zip(trials) {
        points.push(SweepPoint {
            entered,
            effective: *effective,
            config: digest(season)?,
            trials,
            stats: None,
            paired: None,
        });
    }
    let effective: Vec<f64> = points.iter().map(|p| p.effective).collect();
    let samples = matched_samples(&points, metric, spec.slot);
    let (computed, analysis) = analyze(metric.key, metric.higher_is_better, &effective, &samples);
    for (point, computed) in points.iter_mut().zip(computed) {
        point.stats = computed.stats;
        point.paired = computed.paired;
    }
    let provenance = robot_provenance(&spec.season);
    // A reliability or driver value in the sweep makes those points uncertain too.
    let inputs = if plan
        .iter()
        .any(|(_, s)| inputs_of(&[&robot_provenance(s)]) == Inputs::Uncertain)
    {
        Inputs::Uncertain
    } else {
        Inputs::Nominal
    };
    let mut analysis = analysis;
    let done = finished(&points);
    let mut limitations = stats::limitations(Caveats {
        pairs: analysis.matched,
        uncertain: inputs == Inputs::Uncertain,
        uncalibrated: provenance
            .iter()
            .filter(|r| r.calibration.is_none())
            .count(),
        robots: provenance.len(),
        no_spread: analysis.matched > 1
            && points
                .iter()
                .filter_map(|p| p.paired.as_ref())
                .all(|p| p.sd == Some(0.)),
    });
    if done == 0 {
        // The shared sentence speaks of two arms; a sweep has one trial per value.
        limitations[0] = "No seed finished for every value, so there is nothing to compare.".into();
    } else if analysis.matched < done {
        // Every value's trial finished on these seeds, but some trials lack the metric: the
        // robot never scored, or its route never finished (experiment-3).
        let unit = p.kind.unit();
        let lacking: Vec<String> = points
            .iter()
            .filter_map(|point| {
                let n = point
                    .trials
                    .iter()
                    .filter(|t| {
                        t.metrics
                            .as_ref()
                            .is_some_and(|m| metric.value(m, spec.slot).is_none())
                    })
                    .count();
                (n > 0).then(|| format!("{} at {} {unit}", seeds_text(n), point.effective))
            })
            .collect();
        let text = format!(
            "{} is absent in finished trials where the robot never produced it (for example it never scored or its route never finished): {}. The statistics cover only the {} where every value produced it, of {} that finished for every value, so they leave out the matches where it mattered most.",
            metric.label,
            lacking.join(", "),
            seeds_text(analysis.matched),
            done
        );
        if analysis.matched == 0 {
            limitations[0] = text;
        } else {
            limitations.insert(0, text);
        }
    }
    if let Some(text) = super::incomplete(done, spec.seeds.len()) {
        limitations.insert(0, text);
    }
    // A tie for the best mean: the `best` field names the first tied value by convention only.
    if let Some(best) = analysis.best {
        let order = means(&points);
        let top = order.iter().find(|(v, _)| *v == best).map(|(_, m)| *m);
        let tied: Vec<String> = order
            .iter()
            .filter(|(_, m)| Some(*m) == top)
            .map(|(v, _)| v.to_string())
            .collect();
        if tied.len() > 1 {
            limitations.push(format!(
                "Values {} {unit} share the best mean, so no value is best. The record's best field names the first of them by convention only.",
                tied.join(", "),
                unit = p.kind.unit()
            ));
        }
    }
    // A driver parameter on a bot without a behavioural profile: a value equal to what the
    // robot runs now leaves it unprofiled while the others switch the profiled behaviour on
    // (experiment-2). Differences between the two kinds of value credit the parameter with
    // that switch too.
    if p.caveat(robot).is_some() {
        let (plain, profiled): (Vec<f64>, Vec<f64>) = {
            let (a, b): (Vec<_>, Vec<_>) = plan
                .iter()
                .partition(|(_, s)| !s.robots[spec.slot].driver.as_ref().is_some_and(behavioural));
            (
                a.iter().map(|(e, _)| *e).collect(),
                b.iter().map(|(e, _)| *e).collect(),
            )
        };
        if !plain.is_empty() && !profiled.is_empty() {
            let list = |v: &[f64]| v.iter().map(f64::to_string).collect::<Vec<_>>().join(", ");
            let text = format!(
                "Robot {} has no behavioural driver profile. {} {} what it runs now and {} it without one, while {} also {} on the profiled bot behaviour (objective choice, abandoning and traffic handling, docs/fidelity/driver-bots.md section 3). Differences between these values credit {} with that switch as well. Apply a driver preset to the season first to sweep this setting alone.",
                robot.id,
                list(&plain),
                if plain.len() == 1 { "equals" } else { "equal" },
                if plain.len() == 1 { "leaves" } else { "leave" },
                list(&profiled),
                if profiled.len() == 1 { "switches" } else { "switch" },
                p.label.to_lowercase()
            );
            analysis.notes.push(text.clone());
            limitations.insert(0, text);
        }
    }
    limitations.push(
        "Each value is compared with the first value on matched seeds. The intervals are not adjusted for comparing several values at once.".into(),
    );
    let failures = points
        .iter()
        .flat_map(|point| {
            point.trials.iter().filter_map(|t| {
                Some(SweepFailure {
                    entered: point.entered,
                    seed: t.seed,
                    error: t.error.clone()?,
                })
            })
        })
        .collect();
    let mut record = SweepRecord {
        format: FORMAT.into(),
        version: VERSION,
        kind: Kind::Sensitivity,
        status,
        created,
        engine,
        parameter: SweepParameter {
            id: p.id.into(),
            label: p.label.into(),
            kind: p.kind,
            unit: p.kind.unit().into(),
            note: p.note.into(),
            robot: robot.id.clone(),
            current: p.get(robot)?,
        },
        inputs,
        provenance,
        hashes: SweepHashes {
            spec: digest(spec)?,
            season: digest(&spec.season)?,
            results: digest(&(status, &points))?,
        },
        points,
        analysis,
        failures,
        limitations,
        spec: spec.clone(),
        checksum: String::new(),
    };
    record.checksum = checksum(&record)?;
    Ok(record)
}

/// Runs the sweep with the authoritative engine.
pub fn run_sweep(spec: &SweepSpec, options: &Options) -> Result<SweepRecord> {
    run_sweep_with(spec, options, super::simulate)
}
/// [`run_sweep`] with the per-trial function supplied by the caller, for tests.
#[doc(hidden)]
pub fn run_sweep_with<F>(spec: &SweepSpec, options: &Options, trial: F) -> Result<SweepRecord>
where
    F: Fn(&Season, u32, usize, &AtomicBool, bool) -> Result<Run, Stop> + Sync,
{
    let plan = spec.plan()?;
    // A new sweep is also refused when no value could reach the simulation; stored sweeps are
    // only checked against what `plan` checks, so they verify as before.
    let p = parameters::parameter(&spec.parameter)?;
    p.available(&spec.season.robots[spec.slot])
        .map_err(|reason| anyhow::anyhow!("E_UNAVAILABLE {}: {reason}", p.id))?;
    // A metric a finished match can lack leaves out exactly the matches where it mattered: a
    // value at which the robot never scores would drop every seed from every comparison
    // (experiment-3). Stored sweeps over such a metric still verify.
    let metric = metrics::metric(&spec.metric)?;
    ensure!(
        !metric.optional(),
        "E_METRIC {} ({}) is absent in any match where the robot never produced it, so a sweep over it would compare only the seeds where every value produced it and leave out the matches where it mattered most. Sweep a metric every match has, such as focus.direct_points or focus.credited_entries, and read this one per value in a One-setting comparison",
        metric.key,
        metric.label.to_lowercase()
    );
    ensure!(
        options.keep_events.is_none(),
        "E_OPTION a sweep does not keep event lists"
    );
    let mut seeds = spec.seeds.clone();
    seeds.sort_unstable();
    // Seed-major order, so a cancelled sweep still holds whole seeds.
    let jobs: Vec<Job> = seeds
        .iter()
        .flat_map(|&seed| {
            plan.iter().map(move |(_, season)| Job {
                season,
                seed,
                keep: false,
            })
        })
        .collect();
    let mut outcomes = pool(&jobs, spec.slot, options, &trial);
    let finished = outcomes.iter().all(Option::is_some);
    let width = plan.len();
    let mut trials: Vec<Vec<SweepTrial>> = vec![vec![]; width];
    for (k, &seed) in seeds.iter().enumerate() {
        let row = &mut outcomes[k * width..(k + 1) * width];
        if row.iter().any(Option::is_none) {
            continue;
        }
        for (i, outcome) in row.iter_mut().enumerate() {
            let (error, metrics) = match outcome.take() {
                Some(Ok(run)) => (None, Some(run.metrics)),
                Some(Err(error)) => (Some(error), None),
                None => unreachable!("checked above"),
            };
            trials[i].push(SweepTrial {
                seed,
                error,
                metrics,
            });
        }
    }
    let status = if !finished {
        Status::Cancelled
    } else if trials.iter().flatten().any(|t| t.error.is_some()) {
        Status::Partial
    } else {
        Status::Complete
    };
    assemble(
        spec,
        status,
        trials,
        Engine::current(options.build.clone()),
        options.created.clone(),
    )
}

/// Proves a sweep record is internally consistent, like [`super::verify`]: checksum, a valid
/// spec, the point layout, each trial's arithmetic, every hash, and that the statistics and
/// analysis are what the trials give. Wording is covered by the checksum only.
pub fn verify_sweep(record: &SweepRecord) -> Result<()> {
    ensure!(
        record.format == FORMAT && record.version == VERSION && record.kind == Kind::Sensitivity,
        "E_VERSION not a version {VERSION} sweep record"
    );
    ensure!(
        record.checksum == checksum(record)?,
        "E_CHECKSUM the record changed or is damaged"
    );
    let spec = &record.spec;
    // The spec and each stored trial are checked before anything is computed from them.
    let plan = spec.plan()?;
    ensure!(
        record.points.len() == plan.len(),
        "E_TRIALS one point per value is required"
    );
    let seeds: Vec<u32> = record.points[0].trials.iter().map(|t| t.seed).collect();
    ensure!(
        seeds.windows(2).all(|w| w[0] < w[1])
            && seeds.iter().all(|s| spec.seeds.contains(s))
            && record.points.iter().all(|p| p
                .trials
                .iter()
                .map(|t| t.seed)
                .eq(seeds.iter().copied())),
        "E_TRIALS every value must hold the same ascending requested seeds"
    );
    for (point, (_, season)) in record.points.iter().zip(&plan) {
        for t in &point.trials {
            ensure!(
                t.error.is_some() != t.metrics.is_some(),
                "E_TRIALS value {} seed {} has the wrong shape",
                point.entered,
                t.seed
            );
            if let Some(m) = &t.metrics {
                check_metrics(season, spec.slot, m).with_context(|| {
                    format!(
                        "E_TRIALS value {} seed {} was edited",
                        point.entered, t.seed
                    )
                })?;
            }
        }
    }
    let expected = assemble(
        spec,
        record.status,
        record.points.iter().map(|p| p.trials.clone()).collect(),
        record.engine.clone(),
        record.created.clone(),
    )?;

    let failed = !expected.failures.is_empty();
    ensure!(
        match record.status {
            Status::Complete => seeds.len() == spec.seeds.len() && !failed,
            Status::Partial => seeds.len() == spec.seeds.len() && failed,
            Status::Cancelled => seeds.len() < spec.seeds.len(),
        },
        "E_STATUS status {:?} does not match the trials",
        record.status
    );
    ensure!(
        record.hashes.spec == expected.hashes.spec
            && record.hashes.season == expected.hashes.season
            && record.hashes.results == digest(&(record.status, &record.points))?,
        "E_HASH a stored hash does not match the spec, season or results"
    );
    let facts = |r: &SweepRecord| {
        let mut analysis = r.analysis.clone();
        analysis.notes.clear();
        json(&(
            &r.points,
            analysis,
            &r.failures,
            r.inputs,
            &r.parameter.id,
            r.parameter.current,
            &r.parameter.robot,
        ))
    };
    super::check_modified(&record.provenance, &expected.provenance)?;
    ensure!(
        facts(record)? == facts(&expected)?,
        "E_DERIVED the stored points, analysis or failures are not what the spec and trials give"
    );
    Ok(())
}
