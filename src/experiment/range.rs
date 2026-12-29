//! From as designed to as played: one robot design, or two, run at every execution level on the
//! same seeds, so a kickoff comparison shows a range instead of one number and says whether the
//! order of two designs depends on how well they are driven.
//!
//! A level changes only the focus robot's driver (bot pace and driver profile). The design, its
//! own reliability settings and every other robot stay as they are, and both designs always get
//! the same level, so a level never favours one of them.
//!
//! The levels are the first one, "As designed" (the robot as given), and the driver presets of
//! data/driver-presets.json. Those presets are uncalibrated and say so in their labels: the range
//! is a sensitivity range, not a prediction (docs/EXECUTION_RANGE.md).
use super::{
    check_seeds, check_work, digest, json, pool, simulate, text, Engine, Job, Options, Run, Status,
    Stop,
};
use crate::model::{DriverProfile, Season};
use crate::stats::{self, Describe, Paired, Verdict};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

pub const FORMAT: &str = "fieldlab-range";
/// Version 1 had no spec and no checksum, so it cannot be verified and is not read.
pub const VERSION: u32 = 2;
/// Seeds per level. Each level plays every seed once per design.
pub const MAX_RANGE_SEEDS: usize = 30;
const PRESETS: &str = include_str!("../../data/driver-presets.json");

/// One execution level.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub id: String,
    pub label: String,
    /// Where the level's numbers come from, in words.
    pub basis: String,
    /// Bot pace: fraction of top speed, reaction ticks, steering noise. Absent keeps the robot's.
    pub pace: Option<[f32; 3]>,
    /// Driver profile. Absent keeps the robot's.
    pub driver: Option<DriverProfile>,
}

/// "As designed" first, then the driver presets from the most to the least skilled.
pub fn levels() -> Result<Vec<Level>> {
    let file: serde_json::Value = serde_json::from_str(PRESETS)?;
    let note = file["provenance"].as_str().unwrap_or("Uncalibrated");
    let mut out = vec![Level {
        id: "designed".into(),
        label: "As designed".into(),
        basis: "The robot as given: its own driver and reliability settings, or none.".into(),
        pace: None,
        driver: None,
    }];
    let presets = file["presets"].as_array().context("driver presets")?;
    let mut rest = vec![];
    for p in presets {
        let number = |k: &str| p["bot"][k].as_f64().map(|v| v as f32);
        let pace = [
            number("speed_scale").context("preset speed_scale")?,
            number("reaction_ticks").context("preset reaction_ticks")?,
            number("steering_noise").context("preset steering_noise")?,
        ];
        rest.push(Level {
            id: p["id"].as_str().context("preset id")?.into(),
            label: format!(
                "{} driver",
                p["label"].as_str().context("preset label")?
            ),
            basis: format!(
                "Driver preset from data/driver-presets.json ({note}, not measured), with driver rules 2: {}",
                p["summary"].as_str().unwrap_or_default()
            ),
            pace: Some(pace),
            driver: Some(DriverProfile {
                // The corrected driver rules: without them a preset stalls a bot for reasons
                // that have nothing to do with skill (model.rs, DriverProfile.rules).
                rules: Some(2),
                ..serde_json::from_value(p["driver"].clone())?
            }),
        });
    }
    // Most skilled first: fastest pace.
    rest.sort_by(|a, b| b.pace.unwrap()[0].total_cmp(&a.pace.unwrap()[0]));
    out.extend(rest);
    Ok(out)
}

/// The season with the focus robot driven at `level`. Nothing else changes.
pub fn at_level(season: &Season, slot: usize, level: &Level) -> Result<Season> {
    let mut out = season.resolved();
    let r = out.robots.get_mut(slot).context("E_RANGE slot")?;
    let bot = r.bot.as_mut().context(
        "E_RANGE the focus robot needs a bot policy: execution levels change how a bot drives it",
    )?;
    if let Some([speed, reaction, noise]) = level.pace {
        bot.speed_scale = speed;
        bot.reaction_ticks = reaction as u32;
        bot.steering_noise = noise;
    }
    if let Some(driver) = &level.driver {
        r.driver = Some(driver.clone());
    }
    out.validate()?;
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RangeSpec {
    pub name: String,
    /// What the team wants to know. May be empty.
    #[serde(default)]
    pub question: String,
    /// Focus robot index in both designs.
    pub slot: usize,
    pub baseline: Season,
    /// A second design to compare at every level. Absent reports one design's range.
    pub variant: Option<Season>,
    /// What to call each design in the result. Empty uses the robots' ids.
    #[serde(default)]
    pub labels: Vec<String>,
    pub seeds: Vec<u32>,
}

/// One design at one level: the focus robot's own points per match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Points {
    pub stats: Describe,
    /// 95 % interval of the mean over seeds. Absent for one seed.
    pub ci95: Option<[f64; 2]>,
    /// Focus robot points per seed, in seed order.
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelResult {
    pub level: Level,
    pub baseline: Points,
    pub variant: Option<Points>,
    /// Variant minus baseline on the same seeds at this level.
    pub paired: Option<Paired>,
}

/// What the levels say about two designs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    /// One design only.
    Single,
    /// The same design is ahead at every level, each time with an interval clear of zero.
    Holds,
    /// The same design is ahead wherever a level shows a difference, but not every level does.
    HoldsWhereClear,
    /// Different designs are ahead at different levels: the answer depends on execution.
    DependsOnExecution,
    /// No level shows a difference.
    NoClearDifference,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RangeRecord {
    pub format: String,
    pub version: u32,
    /// `Complete`, or `Cancelled` when it was stopped with some seeds finished.
    pub status: Status,
    pub created: Option<String>,
    pub engine: Engine,
    pub spec: RangeSpec,
    /// What each design is called. The second is empty for one design.
    pub robot: [String; 2],
    /// The seeds the figures cover: those finished at every level.
    pub seeds: Vec<u32>,
    pub metric: String,
    pub levels: Vec<LevelResult>,
    /// Lowest and highest level mean for each design, with the level ids.
    pub range: Vec<Span>,
    pub order: Order,
    /// The result in sentences, the most important first.
    pub statements: Vec<String>,
    pub limitations: Vec<String>,
    /// SHA-256 of the record with this field empty.
    pub checksum: String,
}
impl RangeRecord {
    fn sum(&self) -> Result<String> {
        digest(&RangeRecord {
            checksum: String::new(),
            ..self.clone()
        })
    }
    /// Writes the checksum of the record as it now is.
    #[doc(hidden)]
    pub fn reseal(&mut self) -> Result<()> {
        self.checksum = self.sum()?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub design: String,
    pub low: f64,
    pub low_level: String,
    pub high: f64,
    pub high_level: String,
    /// The "As designed" mean.
    pub designed: f64,
}

fn points(values: Vec<f64>) -> Result<Points> {
    let stats = stats::describe(&values).context("E_RANGE no finished match")?;
    let zeros = vec![0.; values.len()];
    let ci95 = stats::paired(&zeros, &values, true).and_then(|p| p.ci95);
    Ok(Points {
        stats,
        ci95,
        values,
    })
}

fn span(design: &str, levels: &[LevelResult], pick: impl Fn(&LevelResult) -> &Points) -> Span {
    let by = |best: bool| {
        levels
            .iter()
            .map(|l| (pick(l).stats.mean, l.level.label.clone()))
            .reduce(|a, b| if (b.0 > a.0) == best { b } else { a })
            .expect("at least one level")
    };
    let (low, high) = (by(false), by(true));
    Span {
        design: design.into(),
        low: low.0,
        low_level: low.1,
        high: high.0,
        high_level: high.1,
        designed: pick(&levels[0]).stats.mean,
    }
}

pub fn order(levels: &[LevelResult]) -> Order {
    let verdicts: Vec<Verdict> = levels
        .iter()
        .filter_map(|l| l.paired.as_ref().map(|p| p.verdict))
        .collect();
    if verdicts.is_empty() {
        return Order::Single;
    }
    let a = verdicts.iter().filter(|v| **v == Verdict::FavorsBaseline);
    let b = verdicts.iter().filter(|v| **v == Verdict::FavorsVariant);
    match (a.count(), b.count()) {
        (0, 0) => Order::NoClearDifference,
        (x, 0) | (0, x) if x == verdicts.len() => Order::Holds,
        (_, 0) | (0, _) => Order::HoldsWhereClear,
        _ => Order::DependsOnExecution,
    }
}

fn statements(record: &RangeRecord) -> Vec<String> {
    let mut out = vec![];
    let ahead = |l: &LevelResult| {
        l.paired.as_ref().map(|p| match p.verdict {
            Verdict::FavorsBaseline => format!("{} ahead by {:.0}", record.robot[0], -p.mean),
            Verdict::FavorsVariant => format!("{} ahead by {:.0}", record.robot[1], p.mean),
            _ => "no clear difference".into(),
        })
    };
    let list = || {
        record
            .levels
            .iter()
            .filter_map(|l| Some(format!("{}: {}", l.level.label, ahead(l)?)))
            .collect::<Vec<_>>()
            .join("; ")
    };
    match record.order {
        Order::Single => {}
        Order::Holds => out.push(format!(
            "The order holds at every execution level ({}).",
            list()
        )),
        Order::HoldsWhereClear => out.push(format!(
            "The order holds wherever a level shows a difference, but not every level shows one ({}).",
            list()
        )),
        Order::DependsOnExecution => out.push(format!(
            "The order depends on execution, so these runs do not say which design is better ({}).",
            list()
        )),
        Order::NoClearDifference => out.push(format!(
            "No execution level shows a clear difference between the two designs ({}).",
            list()
        )),
    }
    for s in &record.range {
        out.push(format!(
            "{}: {:.0} points a match as designed, from {:.0} ({}) to {:.0} ({}) over the levels.",
            s.design, s.designed, s.low, s.low_level, s.high, s.high_level
        ));
    }
    out
}

/// The season of every trial column: each level in order, the first design then the second.
/// Refuses everything that could stop the run later.
fn plan(spec: &RangeSpec, levels: &[Level]) -> Result<Vec<Season>> {
    check_seeds(&spec.seeds, MAX_RANGE_SEEDS)?;
    let focus = |s: &Season| s.robots.get(spec.slot).map(|r| r.side);
    let side = focus(&spec.baseline).context("E_RANGE slot")?;
    if let Some(v) = &spec.variant {
        ensure!(
            focus(v).context("E_RANGE slot")? == side,
            "E_RANGE both designs must play on the same alliance"
        );
    }
    let designs = 1 + usize::from(spec.variant.is_some());
    ensure!(
        spec.labels.is_empty() || spec.labels.len() == designs,
        "E_RANGE name every design or none"
    );
    ensure!(
        text(&spec.name, 120) && spec.question.chars().count() <= 500,
        "E_NAME a range needs a name of 1 to 120 characters and a question of at most 500"
    );
    ensure!(
        spec.labels.iter().all(|l| text(l, 64)),
        "E_LABEL each design needs a name of 1 to 64 characters"
    );
    let mut seasons = vec![];
    for level in levels {
        for design in std::iter::once(&spec.baseline).chain(&spec.variant) {
            seasons.push(at_level(design, spec.slot, level)?);
        }
    }
    let longest = seasons.iter().map(Season::duration).max().unwrap_or(0);
    check_work(seasons.len() * spec.seeds.len(), longest)?;
    Ok(seasons)
}
/// Checks a spec without running it and returns how many matches it will play.
pub fn check(spec: &RangeSpec) -> Result<usize> {
    Ok(plan(spec, &levels()?)?.len() * spec.seeds.len())
}

pub fn run_range(spec: &RangeSpec, options: &Options) -> Result<RangeRecord> {
    run_range_with(spec, options, simulate)?
        .context("E_RANGE cancelled before any seed finished at every level")
}
/// [`run_range`] with the per-trial function supplied by the caller. `None` when it was cancelled
/// before any seed finished at every level. The first design's "As designed" matches ask the
/// function to keep their events, which the record leaves out.
pub fn run_range_with<F>(
    spec: &RangeSpec,
    options: &Options,
    trial: F,
) -> Result<Option<RangeRecord>>
where
    F: Fn(&Season, u32, usize, &AtomicBool, bool) -> Result<Run, Stop> + Sync,
{
    let levels = levels()?;
    let seasons = plan(spec, &levels)?;
    // Seed by seed, so a cancelled range still holds whole seeds.
    let jobs: Vec<Job> = spec
        .seeds
        .iter()
        .flat_map(|&seed| {
            seasons.iter().enumerate().map(move |(i, season)| Job {
                season,
                seed,
                keep: i == 0,
            })
        })
        .collect();
    let done = pool(&jobs, spec.slot, options, &trial);
    let mut seeds = vec![];
    let mut columns = vec![vec![]; seasons.len()];
    for (row, &seed) in done.chunks(seasons.len()).zip(&spec.seeds) {
        for outcome in row.iter().flatten() {
            if let Err(e) = outcome {
                anyhow::bail!("E_RANGE seed {seed} failed: {e}");
            }
        }
        if row.iter().any(Option::is_none) {
            continue;
        }
        seeds.push(seed);
        for (column, run) in columns.iter_mut().zip(row.iter().flatten().flatten()) {
            column.push(f64::from(run.metrics.robots[spec.slot].direct_points));
        }
    }
    if seeds.is_empty() {
        return Ok(None);
    }
    assemble(
        spec,
        levels,
        seeds,
        columns,
        Engine::current(options.build.clone()),
        options.created.clone(),
    )
    .map(Some)
}

/// What the reader must know about the drivers the designs bring along themselves.
fn own_drivers(spec: &RangeSpec, robot: &[String; 2]) -> Option<String> {
    let seasons: Vec<Season> = std::iter::once(&spec.baseline)
        .chain(&spec.variant)
        .map(Season::resolved)
        .collect();
    let driver = |s: &Season| {
        // A label is a name, and pacing is how every bot in a comparison plays.
        s.robots[spec.slot].driver.clone().map(|d| DriverProfile {
            label: None,
            pacing: None,
            ..d
        })
    };
    let own: Vec<&str> = seasons
        .iter()
        .zip(robot)
        .filter(|(s, _)| driver(s).is_some_and(|d| crate::sim::driver::behavioural(&d)))
        .map(|(_, name)| name.as_str())
        .collect();
    let skill = |s: &Season| {
        let bot = s.robots[spec.slot].bot.as_ref();
        let own = driver(s).filter(crate::sim::driver::behavioural);
        let pace = bot.map(|b| (b.speed_scale, b.reaction_ticks, b.steering_noise));
        json(&(own, pace)).ok()
    };
    if seasons.len() == 2 && skill(&seasons[0]) != skill(&seasons[1]) {
        return Some(format!(
            "As designed, {} and {} have different drivers, so at that level the driver can decide the order. At every other level both have the same driver.",
            robot[0], robot[1]
        ));
    }
    let first = own.first()?;
    Some(format!(
        "{} driver settings of its own, and its \"As designed\" figure is played with them.",
        if own.len() == 2 {
            format!("Each of {first} and {} has", own[1])
        } else {
            format!("{first} has")
        }
    ))
}

/// Builds the record from the points of each column. [`verify`] builds it again.
fn assemble(
    spec: &RangeSpec,
    levels: Vec<Level>,
    seeds: Vec<u32>,
    columns: Vec<Vec<f64>>,
    engine: Engine,
    created: Option<String>,
) -> Result<RangeRecord> {
    let name = |i: usize, s: &Season| {
        spec.labels
            .get(i)
            .unwrap_or(&s.robots[spec.slot].id)
            .clone()
    };
    let mut robot = [name(0, &spec.baseline), String::new()];
    if let Some(v) = &spec.variant {
        robot[1] = name(1, v);
        if robot[1] == robot[0] {
            robot = [format!("A ({})", robot[0]), format!("B ({})", robot[1])];
        }
    }
    let n = seeds.len();
    let mut columns = columns.into_iter();
    let mut results = vec![];
    for level in levels {
        let a = columns.next().context("E_RANGE results")?;
        let b = spec.variant.as_ref().and_then(|_| columns.next());
        let paired = b.as_ref().and_then(|b| stats::paired(&a, b, true));
        results.push(LevelResult {
            level,
            baseline: points(a)?,
            variant: b.map(points).transpose()?,
            paired,
        });
    }
    let mut range = vec![span(&robot[0], &results, |l| &l.baseline)];
    if spec.variant.is_some() {
        range.push(span(&robot[1], &results, |l| {
            l.variant.as_ref().expect("variant")
        }));
    }
    let mut limitations: Vec<String> = vec![
        "The driver levels are uncalibrated presets, not measurements. The range shows how much the result depends on the driver; it does not predict a real robot's points.".into(),
        "\"As designed\" means every mechanism works every time unless the robot has reliability settings of its own. Real robots have landed well below it (docs/REAL_ROBOT_CHECK.md: 13 % below to 223 % above the real figure). How far a typical robot falls short differs by game, so no correction is applied (docs/EXECUTION_RANGE.md).".into(),
        "Only the focus robot's driver changes between levels. Its partners and opponents play as the season has them.".into(),
        "These are simulated matches. Each interval describes seed-to-seed variation inside this model only.".into(),
    ];
    if let Some(note) = own_drivers(spec, &robot) {
        limitations.insert(1, note);
    }
    if n < stats::MIN_DIRECTION_N {
        limitations.insert(
            0,
            format!(
                "{n} seeds are too few to call a direction at any level. At least {} are required.",
                stats::MIN_DIRECTION_N
            ),
        );
    }
    let status = if n < spec.seeds.len() {
        limitations.insert(
            0,
            format!(
                "Stopped early: the figures cover {n} of the {} seeds asked for.",
                spec.seeds.len()
            ),
        );
        Status::Cancelled
    } else {
        Status::Complete
    };
    let mut record = RangeRecord {
        format: FORMAT.into(),
        version: VERSION,
        status,
        created,
        engine,
        spec: spec.clone(),
        robot,
        seeds,
        metric: "focus.direct_points".into(),
        order: order(&results),
        levels: results,
        range,
        statements: vec![],
        limitations,
        checksum: String::new(),
    };
    record.statements = statements(&record);
    record.reseal()?;
    Ok(record)
}

/// Proves a stored range is internally consistent, like [`super::verify`]: the checksum, a spec
/// that can run, and that every figure is what the stored points give. The levels are the
/// record's own, so it still verifies after the presets change. Wording is covered by the
/// checksum only.
pub fn verify(record: &RangeRecord) -> Result<()> {
    ensure!(
        record.format == FORMAT && record.version == VERSION,
        "E_VERSION not a version {VERSION} range record"
    );
    ensure!(
        record.checksum == record.sum()?,
        "E_CHECKSUM the record changed or is damaged"
    );
    let levels: Vec<Level> = record.levels.iter().map(|l| l.level.clone()).collect();
    ensure!(!levels.is_empty(), "E_TRIALS the range has no levels");
    plan(&record.spec, &levels)?;
    let mut asked = record.spec.seeds.iter();
    ensure!(
        !record.seeds.is_empty() && record.seeds.iter().all(|s| asked.any(|a| a == s)),
        "E_TRIALS the seeds are not among those asked for"
    );
    let mut columns = vec![];
    for l in &record.levels {
        ensure!(
            l.variant.is_some() == record.spec.variant.is_some(),
            "E_TRIALS a level lacks a design"
        );
        for p in std::iter::once(&l.baseline).chain(&l.variant) {
            ensure!(
                p.values.len() == record.seeds.len(),
                "E_TRIALS a level does not hold one value per seed"
            );
            columns.push(p.values.clone());
        }
    }
    let expected = assemble(
        &record.spec,
        levels,
        record.seeds.clone(),
        columns,
        record.engine.clone(),
        record.created.clone(),
    )?;
    let facts =
        |r: &RangeRecord| json(&(r.status, &r.robot, &r.metric, &r.levels, &r.range, r.order));
    ensure!(
        facts(record)? == facts(&expected)?,
        "E_DERIVED the stored figures are not what the stored points give"
    );
    Ok(())
}
