//! Model validation: run the engine with a calibrated robot in controlled scenarios and
//! compare simulated outcomes with measured ones (docs/FIDELITY_SPEC.md section 5).
//!
//! Each metric of a `fieldlab-validation` dataset is simulated by the real engine
//! ([`Game::step`]), never by a closed form, on a SYNTHETIC empty 50 m × 20 m arena built from
//! the robot's own season (its pieces and surface grip, no obstacles, no opponents). The
//! human-control input path drives the robot, exactly as a driver at full stick would.
//!
//! A report is a holdout comparison only when the dataset's role is holdout, a profile was
//! given, every dataset source carries a file hash, every file-based source of the profile
//! (telemetry, event log, video) carries one too, no dataset hash is a source of the profile,
//! the profile applied at least one quantity, and the simulated robot carries no calibration
//! but that profile's own (an earlier profile's sources are not available to check, and its
//! values stay wherever the given profile does not write). Anything else is a calibration-fit
//! check. It says "validated against holdout" only
//! for a holdout comparison in which at least one metric was simulated and none fell outside
//! its outer limit. Tolerances are the
//! prospective targets of docs/FIDELITY_SPEC.md section 5; meeting them on a synthetic
//! dataset says the pipeline works, not that a model is accurate.
use super::units::Dim;
use super::*;
use crate::model::{Action, Robot, Season, V};
use crate::sim::{Game, Input};
use crate::telemetry::fit::{mean, BURST_GAP};
use crate::DT;
use serde_json::json;

pub const FORMAT: &str = "fieldlab-validation";
pub const MAX_METRICS: usize = 64;
/// Seeds every mechanism scenario runs, averaged. Drive scenarios have no random draws and
/// run once.
pub const SEEDS: [u32; 5] = [1, 2, 3, 4, 5];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The data the profile was fitted on, or data that may overlap it.
    Calibration,
    /// Data kept apart from fitting.
    Holdout,
}

/// What was measured. Parameters are SI (m/s, m).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Kind {
    /// Seconds from a full-speed command at rest until the planar speed first reaches `speed`.
    AccelTime {
        speed: f64,
    },
    /// Metres from the stop command, driving straight at `speed`, until the speed falls below
    /// max(0.1 m/s, 5% of `speed`).
    StoppingDistance {
        speed: f64,
    },
    /// Seconds from a full-speed command at rest until the robot is `distance` from its start.
    Traversal {
        distance: f64,
    },
    /// Mean seconds between consecutive distinct release times while firing continuously
    /// (pieces released in the same tick count once; gaps over one second and gaps with a feed
    /// jam between the two releases are excluded, as in the event fit).
    ShotInterval,
    /// Seconds from the first fire command to the first release, in runs where no feed jam
    /// came first.
    Spinup,
    /// Seconds the intake is busy per piece: on the robot, intake_attempt to intake_acquired;
    /// in the engine, the interval between pickups with pieces waiting at the intake.
    IntakeAcquire,
    /// Fraction of pickup attempts that acquire the piece.
    IntakeSuccess,
    PlacementTime,
    ClimbTime,
    CycleTime,
    AutoCompletion,
    ScoringSuccess,
    RuleOutcome,
}
impl Kind {
    fn dim(&self) -> Dim {
        match self {
            Kind::StoppingDistance { .. } => Dim::Length,
            Kind::IntakeSuccess | Kind::ScoringSuccess | Kind::RuleOutcome => Dim::Probability,
            _ => Dim::Time,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Kind::AccelTime { .. } => "AccelTime",
            Kind::StoppingDistance { .. } => "StoppingDistance",
            Kind::Traversal { .. } => "Traversal",
            Kind::ShotInterval => "ShotInterval",
            Kind::Spinup => "Spinup",
            Kind::IntakeAcquire => "IntakeAcquire",
            Kind::IntakeSuccess => "IntakeSuccess",
            Kind::PlacementTime => "PlacementTime",
            Kind::ClimbTime => "ClimbTime",
            Kind::CycleTime => "CycleTime",
            Kind::AutoCompletion => "AutoCompletion",
            Kind::ScoringSuccess => "ScoringSuccess",
            Kind::RuleOutcome => "RuleOutcome",
        }
    }
    /// Prospective tolerance: target, outer limit and whether it is absolute.
    pub fn tolerance(&self) -> Tolerance {
        let rel = |target, limit, basis: &'static str| Tolerance {
            target,
            limit,
            absolute: false,
            basis,
        };
        match self {
            Kind::AccelTime { .. } => rel(0.10, 0.10, "acceleration time 10%"),
            Kind::StoppingDistance { .. } => rel(0.10, 0.15, "stopping distance 10-15%"),
            Kind::Traversal { .. } => rel(0.10, 0.10, "traversal time 10%"),
            Kind::ShotInterval
            | Kind::Spinup
            | Kind::IntakeAcquire
            | Kind::PlacementTime
            | Kind::ClimbTime => rel(0.10, 0.15, "mechanism actuation 10-15%"),
            Kind::CycleTime => rel(0.15, 0.20, "cycle time 15-20%"),
            Kind::AutoCompletion => rel(0.10, 0.15, "autonomous completion 10-15%"),
            Kind::IntakeSuccess | Kind::ScoringSuccess => Tolerance {
                target: 0.10,
                limit: 0.10,
                absolute: true,
                basis: "success rate 10 percentage points",
            },
            Kind::RuleOutcome => Tolerance {
                target: 0.,
                limit: 0.,
                absolute: true,
                basis: "deterministic rules exact",
            },
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tolerance {
    pub target: f64,
    pub limit: f64,
    /// Absolute difference (success rates) rather than relative error.
    pub absolute: bool,
    pub basis: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataSource {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synthetic: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Metric {
    pub id: String,
    pub kind: Kind,
    pub measured: f64,
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
/// A `fieldlab-validation` version 1 dataset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Dataset {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub role: Role,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synthetic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub sources: Vec<DataSource>,
    pub metrics: Vec<Metric>,
}

impl Dataset {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        anyhow::ensure!(
            bytes.len() as u64 <= MAX_BYTES,
            "E_VAL_LIMIT dataset is larger than {MAX_BYTES} bytes"
        );
        let d: Dataset = serde_json::from_slice(bytes)
            .map_err(|e| anyhow::anyhow!("E_VAL_FORMAT not a validation dataset: {e}"))?;
        d.check()?;
        Ok(d)
    }
    pub fn check(&self) -> Result<()> {
        use anyhow::ensure;
        ensure!(
            self.format == FORMAT && self.version == 1,
            "E_VAL_FORMAT expected format {FORMAT} version 1"
        );
        ensure!(
            crate::model::valid_id(&self.id),
            "E_VAL_ID dataset id must be 1 to 64 letters, digits, - or _"
        );
        ensure!(
            (1..=MAX_METRICS).contains(&self.metrics.len()) && self.sources.len() <= 64,
            "E_VAL_LIMIT 1 to {MAX_METRICS} metrics and at most 64 sources"
        );
        let mut ids = HashSet::new();
        for s in &self.sources {
            ensure!(
                crate::model::valid_id(&s.id) && ids.insert(s.id.as_str()),
                "E_VAL_SOURCE source id '{}' is invalid or repeated",
                s.id
            );
            ensure!(
                s.file_sha256.as_deref().is_none_or(digest),
                "E_VAL_SOURCE {}: file_sha256 must be 64 lowercase hex digits",
                s.id
            );
        }
        let mut seen = HashSet::new();
        for m in &self.metrics {
            ensure!(
                crate::model::valid_id(&m.id) && seen.insert(m.id.as_str()),
                "E_VAL_ID metric id '{}' is invalid or repeated",
                m.id
            );
            ensure!(
                m.source.as_ref().is_none_or(|s| ids.contains(s.as_str())),
                "E_VAL_SOURCE metric {} names an unknown source",
                m.id
            );
            let dim = m.kind.dim();
            let k = dim.factor(&m.unit).ok_or_else(|| {
                anyhow::anyhow!(
                    "E_VAL_UNIT metric {}: unit '{}' is not accepted; use {}",
                    m.id,
                    m.unit,
                    dim.accepted().join(", ")
                )
            })?;
            let v = m.measured * k;
            ensure!(
                v.is_finite()
                    && if dim == Dim::Probability {
                        (0.0..=1.).contains(&v)
                    } else {
                        v > 0.
                    }
                    && m.sd.is_none_or(|s| s.is_finite() && s >= 0.)
                    && m.samples != Some(0),
                "E_VAL_VALUE metric {}: measured must be finite and in range, sd at least 0",
                m.id
            );
            let ok = match m.kind {
                Kind::AccelTime { speed } | Kind::StoppingDistance { speed } => {
                    speed.is_finite() && speed > 0. && speed <= 12.
                }
                Kind::Traversal { distance } => {
                    distance.is_finite() && distance > 0. && distance <= 40.
                }
                _ => true,
            };
            ensure!(
                ok,
                "E_VAL_VALUE metric {}: speed must be above 0 and at most 12 m/s, distance above 0 and at most 40 m",
                m.id
            );
        }
        Ok(())
    }
    fn measured_si(&self, m: &Metric) -> f64 {
        m.measured * m.kind.dim().factor(&m.unit).unwrap_or(1.)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Verdict {
    WithinTarget,
    WithinLimit,
    Outside,
    NotSimulated,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MetricResult {
    pub id: String,
    pub kind: Kind,
    /// Measured value in SI.
    pub measured: f64,
    pub unit: &'static str,
    pub simulated: Option<f64>,
    /// Simulated minus measured.
    pub error: Option<f64>,
    /// Error divided by the measured value (relative tolerances only).
    pub relative: Option<f64>,
    pub tolerance: Tolerance,
    pub verdict: Verdict,
    /// Engine runs behind the simulated value.
    pub trials: u32,
    pub detail: String,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Counts {
    pub within_target: usize,
    pub within_limit: usize,
    pub outside: usize,
    pub not_simulated: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub dataset: String,
    pub role: Role,
    /// The dataset, any of its sources, the profile or the simulated robot's calibration
    /// reference is synthetic test data.
    pub synthetic: bool,
    pub profile: Option<String>,
    pub profile_hash: Option<String>,
    pub robot: String,
    pub calibration: String,
    pub engine: String,
    /// True only under the holdout rule in the module documentation: the dataset is
    /// independent of the profile's sources. Says nothing about the errors.
    pub holdout: bool,
    /// True only for a holdout comparison with at least one simulated metric and no metric
    /// outside its outer limit. Metrics that were not simulated are listed, not passed.
    pub validated: bool,
    /// Why the result is or is not a holdout validation.
    pub independence: String,
    pub conclusion: String,
    pub counts: Counts,
    pub metrics: Vec<MetricResult>,
    pub scenario: String,
}

/// Decides whether a dataset is independent of a profile's sources.
pub fn independence(dataset: &Dataset, profile: Option<&Profile>) -> (bool, String) {
    if dataset.role == Role::Calibration {
        return (
            false,
            "the dataset's role is calibration, so this checks the fit, not its generalization"
                .into(),
        );
    }
    let Some(p) = profile else {
        return (
            false,
            "no calibration profile was given, so independence from the fitted data cannot be checked"
                .into(),
        );
    };
    if let Some(s) = dataset.sources.iter().find(|s| s.file_sha256.is_none()) {
        return (
            false,
            format!(
                "dataset source {} has no file hash, so independence from the profile's sources cannot be checked",
                s.id
            ),
        );
    }
    if dataset.sources.is_empty() {
        return (
            false,
            "the dataset lists no sources, so independence cannot be checked".into(),
        );
    }
    // A file-based profile source without a hash could be the very file the dataset was
    // measured from, so independence cannot be shown.
    if let Some(s) = p.sources.iter().find(|s| {
        s.file_sha256.is_none()
            && matches!(
                s.kind,
                SourceKind::Telemetry | SourceKind::EventLog | SourceKind::Video
            )
    }) {
        return (
            false,
            format!(
                "profile source {} ({:?}) has no file hash, so independence from the dataset cannot be checked",
                s.id, s.kind
            ),
        );
    }
    // An export of a calibrated robot names that robot's calibration as a source with no files:
    // its values may have been fitted on this very dataset.
    if let Some(s) = p.sources.iter().find(|s| apply::stands_for_calibration(s)) {
        return (
            false,
            format!(
                "profile source {} stands for an earlier calibration of the exported robot whose source files are not known, so independence from the dataset cannot be checked",
                s.id
            ),
        );
    }
    let fitted: HashSet<&str> = p
        .sources
        .iter()
        .filter_map(|s| s.file_sha256.as_deref())
        .collect();
    if let Some(s) = dataset
        .sources
        .iter()
        .find(|s| fitted.contains(s.file_sha256.as_deref().unwrap_or_default()))
    {
        return (
            false,
            format!(
                "dataset source {} (sha256 {}) is also a source of profile {}: the holdout overlaps the calibration data",
                s.id,
                s.file_sha256.as_deref().unwrap_or_default(),
                p.id
            ),
        );
    }
    (
        true,
        format!(
            "holdout dataset: none of its {} source file hash(es) is among the {} hashed source(s) of profile {}",
            dataset.sources.len(),
            fitted.len(),
            p.id
        ),
    )
}

/// Why the simulated robot is not the given profile on builder values, or None when it is:
/// the profile applied nothing, or the robot's calibration reference also counts an earlier
/// calibration whose sources cannot be checked against the dataset.
fn foreign(base: &Robot, p: &Profile, a: &apply::ApplyReport) -> Option<String> {
    if a.calibration.is_none() {
        return Some(format!(
            "profile {} applied nothing to robot {} (every quantity it lists was skipped), so the \
             comparison says nothing about it; the robot runs with the values it already has",
            p.id, base.id
        ));
    }
    let e = a.earlier.as_ref()?;
    Some(if e.hash == a.hash {
        format!(
            "robot {} carries a reference to profile {} that also counts an earlier calibration; \
             that calibration's sources are not available here, so its values may have been \
             fitted on this dataset. Validate a robot with builder values calibrated with {} \
             alone",
            base.id, p.id, p.id
        )
    } else {
        format!(
            "robot {} already carries calibration from profile {} (sha256 {}), whose sources are \
             not available here: the values profile {} does not overwrite may have been fitted \
             on this dataset. Validate a robot with builder values calibrated with {} alone",
            base.id, e.id, e.hash, p.id, p.id
        )
    })
}

/// Runs every metric of a dataset with the robot in `slot` of `season`, after applying
/// `profile` to it when one is given.
pub fn validate(
    season: &Season,
    slot: usize,
    profile: Option<&Profile>,
    dataset: &Dataset,
) -> Result<Report> {
    dataset.check()?;
    let base = season
        .robots
        .get(slot)
        .ok_or_else(|| anyhow::anyhow!("E_SLOT robot {slot} does not exist"))?;
    let (robot, applied) = match profile {
        Some(p) => {
            let (r, report) = apply::apply(p, base)?;
            (r, Some(report))
        }
        None => (base.clone(), None),
    };
    let profile_hash = applied.as_ref().map(|a| a.hash.clone());
    let (mut holdout, mut independence) = independence(dataset, profile);
    if let (true, Some(p), Some(a)) = (holdout, profile, &applied) {
        if let Some(why) = foreign(base, p, a) {
            holdout = false;
            independence = why;
        }
    }
    let synthetic = dataset.synthetic
        || dataset.sources.iter().any(|s| s.synthetic)
        || profile.is_some_and(Profile::synthetic)
        || robot.calibration.as_ref().is_some_and(|c| c.synthetic);
    let mut counts = Counts::default();
    let mut metrics = vec![];
    for m in &dataset.metrics {
        let measured = dataset.measured_si(m);
        let tolerance = m.kind.tolerance();
        let outcome = simulate(season, &robot, &m.kind);
        let (simulated, trials, detail) = match outcome {
            Ok((v, n, d)) => (Some(v), n, d),
            Err(reason) => (None, 0, reason),
        };
        let error = simulated.map(|s| s - measured);
        let relative = error.filter(|_| !tolerance.absolute).map(|e| e / measured);
        let size = if tolerance.absolute { error } else { relative }.map(f64::abs);
        // A hair of slack so a value exactly on the boundary is not lost to rounding.
        let verdict = match size {
            None => Verdict::NotSimulated,
            Some(e) if e <= tolerance.target + 1e-12 => Verdict::WithinTarget,
            Some(e) if e <= tolerance.limit + 1e-12 => Verdict::WithinLimit,
            Some(_) => Verdict::Outside,
        };
        match verdict {
            Verdict::WithinTarget => counts.within_target += 1,
            Verdict::WithinLimit => counts.within_limit += 1,
            Verdict::Outside => counts.outside += 1,
            Verdict::NotSimulated => counts.not_simulated += 1,
        }
        metrics.push(MetricResult {
            id: m.id.clone(),
            kind: m.kind.clone(),
            measured,
            unit: m.kind.dim().si(),
            simulated,
            error,
            relative,
            tolerance,
            verdict,
            trials,
            detail,
        });
    }
    let simulated = metrics.len() - counts.not_simulated;
    let validated = holdout && simulated > 0 && counts.outside == 0;
    let tally = format!(
        "{} of {simulated} simulated metric(s) within the target tolerance, {} more within the outer limit, {} outside; {} not simulated",
        counts.within_target, counts.within_limit, counts.outside, counts.not_simulated
    );
    let conclusion = format!(
        "{}{}: {tally}. {}",
        if synthetic { "SYNTHETIC data. " } else { "" },
        if validated {
            format!(
                "Validated against holdout dataset {} on the simulated metrics",
                dataset.id
            )
        } else if holdout {
            format!(
                "Holdout comparison with dataset {}: NOT validated ({})",
                dataset.id,
                if simulated == 0 {
                    "no metric could be simulated".to_string()
                } else {
                    format!("{} metric(s) outside the outer limit", counts.outside)
                }
            )
        } else {
            format!(
                "Calibration-fit check against dataset {}, not a holdout validation",
                dataset.id
            )
        },
        "Tolerances are prospective targets; meeting them on these metrics does not make other \
         behavior accurate."
    );
    Ok(Report {
        dataset: dataset.id.clone(),
        role: dataset.role,
        synthetic,
        profile: profile.map(|p| p.id.clone()),
        profile_hash,
        robot: robot.id.clone(),
        calibration: apply::label(&robot),
        engine: format!("frc-sim {}", env!("CARGO_PKG_VERSION")),
        holdout,
        validated,
        independence,
        conclusion,
        counts,
        metrics,
        scenario: "SYNTHETIC empty 50 m × 20 m arena with the robot's season pieces and surface \
                   grip, no obstacles or opponents; the robot is driven through the human input \
                   path after 50 ticks of settling"
            .into(),
    })
}

/// The robot's own season emptied into a large arena: same pieces (no spawns but the
/// scenario's) and surface, one far climbing post so the season validates.
fn arena(season: &Season, robot: &Robot, ticks: u32, spawns: Vec<(usize, V)>) -> Result<Season> {
    let mut s = season.clone();
    s.id = "fieldlab-validation-arena".into();
    s.revision = "v1".into();
    s.manual = "SYNTHETIC model-validation arena".into();
    s.variant = "synthetic".into();
    s.field = [50., 20.];
    s.cad_offset = [0.; 3];
    s.cad_rotation = [0.; 3];
    s.evidence = None;
    s.driver_station_y = None;
    s.hidden_parts = None;
    s.bot_avoid = None;
    // The game's own starting line and rule-driven buttons have no meaning in the empty arena.
    s.start_zones = None;
    s.buttons = None;
    s.rules = None;
    s.sources = None;
    s.blocks.clear();
    s.targets.clear();
    s.phases = vec![serde_json::from_value(
        json!({"id":"validation","ticks":ticks,
        "control":"Drive","active":"Both","count_entries":false}),
    )?];
    s.stations = Some(vec![serde_json::from_value(json!({
        "id":"fieldlab-validation-post","side":1,"kind":"Climb","center":[47.0,17.0,0.5],
        "tolerance":0.5,"lift":0.5,"points":0,"phases":["validation"],
        "piece_type":null,"assessment":null}))?]);
    s.coverage = vec![serde_json::from_value(json!({"source":"Model validation",
        "status":"Approximate","impact":"Synthetic scenario for one metric","required":false}))?];
    s.piece.spawns.clear();
    for p in s.extra_pieces.iter_mut().flatten() {
        p.spawns.clear();
    }
    for (kind, at) in spawns {
        if kind == 0 {
            s.piece.spawns.push(at);
        } else {
            s.extra_pieces.as_mut().expect("kind exists")[kind - 1]
                .spawns
                .push(at);
        }
    }
    let mut r = robot.clone();
    r.side = 0;
    r.route.clear();
    r.bot = None;
    r.driver = None;
    r.auto_aim = Some(false);
    r.preload = 0;
    s.robots = vec![r];
    Ok(s)
}

fn speed(g: &Game) -> f64 {
    let v = g.snapshot().robots[0].pose.vel;
    f64::from(v[0]).hypot(f64::from(v[1]))
}
fn position(g: &Game) -> [f64; 2] {
    let p = g.snapshot().robots[0].pose.pos;
    [f64::from(p[0]), f64::from(p[1])]
}
/// Farthest x (m) the robot's centre may reach in the 50 m arena: 2.5 m of clearance beyond
/// the largest chassis half-diagonal (sizes are at most 2 m, so at most 1.42 m). A scenario
/// that would carry the robot past it reports that instead of a value bent by the wall.
const FAR: f64 = 46.;
fn wall(g: &Game, what: &str) -> Result<(), String> {
    if position(g)[0] > FAR {
        Err(format!(
            "the robot would reach the end of the 50 m validation arena before {what}; the scenario cannot measure it"
        ))
    } else {
        Ok(())
    }
}
const SETTLE: u32 = 50;
/// Seconds per tick, exactly 0.01 (`DT` is the f32 0.01, which widens to 0.00999999977).
const TICK: f64 = 1. / super::units::HZ;
const _: () = assert!(DT == 0.01);

fn start(
    season: &Season,
    robot: &Robot,
    ticks: u32,
    edit: impl FnOnce(&mut Season),
) -> Result<Game, String> {
    let mut s = arena(season, robot, ticks + SETTLE, vec![]).map_err(|e| format!("{e:#}"))?;
    edit(&mut s);
    let mut g = Game::new(s, SEEDS[0], Some(0))
        .map_err(|e| format!("the scenario does not validate: {e:#}"))?;
    for _ in 0..SETTLE {
        g.step(Input::default());
    }
    Ok(g)
}
fn ahead(fraction: f32) -> Input {
    Input {
        x: fraction,
        ..Default::default()
    }
}

/// One simulated value, the number of engine runs and a description, or why the metric is
/// not simulated.
fn simulate(season: &Season, robot: &Robot, kind: &Kind) -> Result<(f64, u32, String), String> {
    let top = f64::from(robot.profile.speed);
    let place = |r: &mut Season| {
        r.robots[0].start = [3., 10., 0.];
    };
    match *kind {
        Kind::AccelTime { speed: v } => {
            if v >= top {
                return Err(format!(
                    "the robot's commanded top speed {top} m/s does not exceed {v} m/s"
                ));
            }
            let mut g = start(season, robot, 3000, place)?;
            let mut last = speed(&g);
            for n in 1..=3000u32 {
                g.step(ahead(1.));
                wall(&g, &format!("reaching {v} m/s"))?;
                let now = speed(&g);
                if now >= v {
                    let t = (f64::from(n) - 1. + (v - last) / (now - last)) * TICK;
                    return Ok((
                        t,
                        1,
                        format!("full command from rest; {v} m/s reached between ticks {} and {n}", n - 1),
                    ));
                }
                last = now;
            }
            Err(format!("{v} m/s was not reached within 30 s"))
        }
        Kind::Traversal { distance } => {
            let mut g = start(season, robot, 3000, place)?;
            let origin = position(&g);
            let away = |g: &Game| {
                let p = position(g);
                (p[0] - origin[0]).hypot(p[1] - origin[1])
            };
            let mut last = 0.;
            for n in 1..=3000u32 {
                g.step(ahead(1.));
                wall(&g, &format!("covering {distance} m"))?;
                let now = away(&g);
                if now >= distance {
                    let t = (f64::from(n) - 1. + (distance - last) / (now - last)) * TICK;
                    return Ok((t, 1, format!("full command from rest over {distance} m")));
                }
                last = now;
            }
            Err(format!("{distance} m was not covered within 30 s"))
        }
        Kind::StoppingDistance { speed: v } => {
            // A stop measured "from top speed" reads a little above or below the commanded
            // top speed through sensor noise; within 2% it is taken as the top speed.
            let v = if v > top && v <= 1.02 * top { top } else { v };
            if v > top {
                return Err(format!(
                    "the robot's commanded top speed {top} m/s is below {v} m/s"
                ));
            }
            let mut g = start(season, robot, 4000, place)?;
            let fraction = (v / top) as f32;
            let mut reached = None;
            for n in 0..2000u32 {
                g.step(ahead(fraction));
                wall(&g, &format!("settling at {v} m/s"))?;
                if reached.is_none() && speed(&g) >= 0.995 * v {
                    reached = Some(n);
                }
                if reached.is_some_and(|r| n >= r + 50) {
                    break;
                }
            }
            if reached.is_none() {
                return Err(format!("{v} m/s was not reached within 20 s"));
            }
            let from = position(&g);
            let rest = (0.05 * v).max(0.1);
            for n in 1..=2000u32 {
                g.step(Input::default());
                wall(&g, "stopping")?;
                if speed(&g) < rest {
                    let p = position(&g);
                    return Ok((
                        (p[0] - from[0]).hypot(p[1] - from[1]),
                        1,
                        format!(
                            "steady at {v} m/s, command released; below {rest:.2} m/s after {n} ticks"
                        ),
                    ));
                }
            }
            Err("the robot did not stop within 20 s".into())
        }
        Kind::ShotInterval | Kind::Spinup => shots(season, robot, kind),
        Kind::IntakeAcquire | Kind::IntakeSuccess => intake(season, robot, kind),
        Kind::PlacementTime | Kind::ClimbTime => Err(
            "needs a station scenario (a seat or bar the arm reaches); model validate does not simulate it in this version"
                .into(),
        ),
        Kind::CycleTime | Kind::AutoCompletion | Kind::ScoringSuccess | Kind::RuleOutcome => Err(
            "depends on a season's field, targets and rules; model validate does not simulate it in this version. Compare it with a full match or experiment instead"
                .into(),
        ),
    }
}

/// Index of the first piece type the robot accepts.
fn accepted(season: &Season, robot: &Robot) -> Option<usize> {
    (0..season.pieces().count()).find(|&k| robot.accepts(season, k))
}

fn shots(season: &Season, robot: &Robot, kind: &Kind) -> Result<(f64, u32, String), String> {
    if !robot.can(Action::Fire) {
        return Err(format!("{} has no shooter", robot.id));
    }
    let preload = robot.profile.capacity.min(6);
    if preload < 2 && *kind == Kind::ShotInterval {
        return Err("the robot holds fewer than two pieces".into());
    }
    let kind_ok = season
        .piece_index(robot.preload_type.as_deref())
        .is_some_and(|k| robot.accepts(season, k));
    if !kind_ok {
        return Err("the robot does not accept its own preload type".into());
    }
    let mut gaps = vec![];
    let mut firsts = vec![];
    let mut spanned = 0usize;
    // Runs whose first release came after a feed jam (left out of `Spinup`).
    let mut jam_first = 0usize;
    for seed in SEEDS {
        let mut s = arena(season, robot, 3000 + SETTLE, vec![]).map_err(|e| format!("{e:#}"))?;
        s.robots[0].start = [3., 10., 0.];
        s.robots[0].preload = preload;
        let mut g = Game::new(s, seed, Some(0))
            .map_err(|e| format!("the scenario does not validate: {e:#}"))?;
        for _ in 0..SETTLE {
            g.step(Input::default());
        }
        let from = g.tick;
        let fire = Input {
            fire: true,
            ..Default::default()
        };
        for _ in 0..3000 {
            g.step(fire);
            if g.snapshot().robots[0].inventory.is_empty() {
                break;
            }
        }
        let mine = |kind: &str| -> Vec<u32> {
            g.ledger
                .iter()
                .filter(|e| e.kind == kind && e.robot == Some(0))
                .map(|e| e.tick)
                .collect()
        };
        let (releases, jams) = (mine("Release"), mine("Feed jam"));
        if let Some(first) = releases.first() {
            // A jam before the first release is a jam, not spin-up.
            if jams.iter().any(|j| j < first) {
                jam_first += 1;
            } else {
                firsts.push(f64::from(first - from) * TICK);
            }
        }
        // Same definition as `telemetry::fit::shot_gaps`: pieces released in the same tick
        // (several lanes when fire_ticks < lanes) are one release time, and a spacing with a
        // jam between the two releases is not a shot spacing (the event fit starts afresh
        // after a `jam`).
        for w in releases.windows(2) {
            let gap = f64::from(w[1] - w[0]) * TICK;
            if gap <= 0. || gap > BURST_GAP {
                continue;
            }
            if jams.iter().any(|j| *j >= w[0] && *j <= w[1]) {
                spanned += 1;
            } else {
                gaps.push(gap);
            }
        }
    }
    match kind {
        Kind::Spinup if !firsts.is_empty() => Ok((
            mean(&firsts),
            firsts.len() as u32,
            format!(
                "time from the first fire command to the first release, averaged over {} seed(s){}",
                firsts.len(),
                if jam_first > 0 {
                    format!("; {jam_first} run(s) with a feed jam before the first release left out")
                } else {
                    String::new()
                }
            ),
        )),
        Kind::ShotInterval if !gaps.is_empty() => Ok((
            mean(&gaps),
            SEEDS.len() as u32,
            format!(
                "{preload} preloaded pieces fired continuously; mean of {} release spacings at most {BURST_GAP} s{}",
                gaps.len(),
                if spanned > 0 {
                    format!("; {spanned} spacing(s) with a feed jam between the releases left out")
                } else {
                    String::new()
                }
            ),
        )),
        Kind::Spinup if jam_first > 0 => Err(format!(
            "every run that released had a feed jam before its first release ({jam_first} run(s)), \
             so no spin-up could be timed"
        )),
        Kind::ShotInterval if spanned > 0 => Err(format!(
            "every release spacing of at most {BURST_GAP} s had a feed jam between its releases \
             ({spanned} spacing(s)), so no shot spacing could be timed"
        )),
        _ => Err("the robot released fewer pieces than needed within 30 s".into()),
    }
}

fn intake(season: &Season, robot: &Robot, kind: &Kind) -> Result<(f64, u32, String), String> {
    if !robot.can(Action::Intake) {
        return Err(format!("{} has no intake", robot.id));
    }
    let Some(piece) = accepted(season, robot) else {
        return Err("the robot accepts no piece type of its season".into());
    };
    let p = season.piece_at(piece);
    let (r, z) = (f64::from(p.extent()), p.height_radius());
    let q = &robot.profile;
    let [l, w, _] = q.size;
    // Turn the robot so the intake faces +x.
    let (heading, depth, across) = match robot.intake_edge() {
        crate::model::Edge::Front => (0., l, w),
        crate::model::Edge::Rear => (std::f32::consts::PI, l, w),
        crate::model::Edge::Left => (-std::f32::consts::FRAC_PI_2, w, l),
        crate::model::Edge::Right => (std::f32::consts::FRAC_PI_2, w, l),
    };
    let width = f64::from(
        robot
            .equipment
            .as_ref()
            .and_then(|e| e.intake_width)
            .unwrap_or(across),
    );
    let pitch = 2. * r + 0.02;
    let count = (q.capacity.min(4)).min((width / pitch).floor() as usize);
    if count < 2 {
        return Err(
            "the intake is too narrow to hold two pieces side by side, or the robot holds fewer than two"
                .into(),
        );
    }
    let x = 3. + f64::from(depth) / 2. + r + 0.005;
    let spawns: Vec<(usize, V)> = (0..count)
        .map(|k| {
            let y = 10. + (k as f64 - (count - 1) as f64 / 2.) * pitch;
            (piece, [x as f32, y as f32, z])
        })
        .collect();
    let mut gaps = vec![];
    let (mut picked, mut missed) = (0usize, 0usize);
    for seed in SEEDS {
        let mut s =
            arena(season, robot, 1500 + SETTLE, spawns.clone()).map_err(|e| format!("{e:#}"))?;
        s.robots[0].start = [3., 10., heading];
        let mut g = Game::new(s, seed, Some(0))
            .map_err(|e| format!("the scenario does not validate: {e:#}"))?;
        for _ in 0..SETTLE {
            g.step(Input::default());
        }
        let on = Input {
            intake: true,
            ..Default::default()
        };
        for _ in 0..1500 {
            g.step(on);
            if g.snapshot().robots[0].inventory.len() >= count {
                break;
            }
        }
        let mine: Vec<_> = g.ledger.iter().filter(|e| e.robot == Some(0)).collect();
        let mut ticks: Vec<u32> = mine
            .iter()
            .filter(|e| e.kind == "Pickup")
            .map(|e| e.tick)
            .collect();
        picked += ticks.len();
        let misses: Vec<u32> = mine
            .iter()
            .filter(|e| e.kind == "Intake miss")
            .map(|e| e.tick)
            .collect();
        missed += misses.len();
        ticks.dedup();
        gaps.extend(
            ticks
                .windows(2)
                .filter(|w| !misses.iter().any(|m| *m > w[0] && *m < w[1]))
                .map(|w| f64::from(w[1] - w[0]) * TICK),
        );
    }
    match kind {
        Kind::IntakeAcquire if !gaps.is_empty() => Ok((
            mean(&gaps),
            SEEDS.len() as u32,
            format!(
                "{count} pieces waiting at the intake; mean of {} intervals between pickups with no miss between them",
                gaps.len()
            ),
        )),
        Kind::IntakeSuccess if picked + missed > 0 => {
            let n = picked + missed;
            let rate = picked as f64 / n as f64;
            // The spread of a rate over n attempts: at the robot's configured success chance
            // when it has one (a run with no miss still varies), else at the simulated rate.
            let set = robot.reliability.as_ref().and_then(|x| x.intake_success);
            let q = set.map_or(rate, f64::from);
            Ok((
                rate,
                SEEDS.len() as u32,
                format!(
                    "{picked} pickups and {missed} 'Intake miss' events in {n} attempts over {} \
                     runs: simulated rate {rate:.3}, standard error of a rate over {n} attempts \
                     {:.3}{}",
                    SEEDS.len(),
                    (q * (1. - q) / n as f64).sqrt(),
                    set.map_or(String::new(), |p| format!(
                        " at the robot's reliability.intake_success {p}"
                    ))
                ),
            ))
        }
        _ => Err("no two pickups happened in the scenario".into()),
    }
}
