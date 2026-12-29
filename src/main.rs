mod cli_bench;
use anyhow::{ensure, Context, Result};
use clap::{Args, Parser, Subcommand};
use frc_sim::experiment::{self, legacy::Record, parameters, sweep, Options, Progress, Status};
use frc_sim::{model::Season, package::*, sim::*};
use serde_json::json;
use std::sync::atomic::AtomicBool;
use std::{path::PathBuf, time::Instant};
mod cli_robot;
#[derive(Parser)]
#[command(
    version,
    about = "Local season tools. All successful commands output JSON."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}
#[derive(Args)]
struct Source {
    #[arg(
        long,
        required_unless_present = "definition",
        conflicts_with = "definition"
    )]
    package: Option<PathBuf>,
    #[arg(long)]
    definition: Option<PathBuf>,
}
impl Source {
    fn get(self) -> Result<Season> {
        if let Some(p) = self.package {
            return Ok(open(&p)?.0);
        }
        let s: Season = load(&self.definition.unwrap())?;
        s.validate()?;
        Ok(s)
    }
}
#[derive(Subcommand)]
enum Cmd {
    Schema,
    PrepareField {
        #[arg(long)]
        step: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    InspectField {
        #[arg(long)]
        prepared: PathBuf,
    },
    CheckRegistration {
        #[arg(
            long,
            required_unless_present = "alignment",
            conflicts_with = "alignment"
        )]
        definition: Option<PathBuf>,
        #[arg(long)]
        alignment: Option<PathBuf>,
        #[arg(long)]
        tags: PathBuf,
        #[arg(long)]
        prepared: PathBuf,
        /// Accept a layout made by provisional-layout (state "provisional") as well as an
        /// official one. Without it only "aligned" passes.
        #[arg(long)]
        allow_provisional: bool,
    },
    /// Kickoff fallback when FIRST has not released the tag layout: writes a layout derived
    /// from the alignment's landmarks and the prepared CAD, marked provisional. Drafts built on
    /// it register as "provisional", never "aligned", and cannot be recorded as reviewed.
    ProvisionalLayout {
        #[arg(long)]
        alignment: PathBuf,
        #[arg(long)]
        prepared: PathBuf,
        /// A new file to write the layout to.
        #[arg(long)]
        out: PathBuf,
    },
    ImportSeason {
        #[arg(long)]
        definition: PathBuf,
        #[arg(long)]
        tags: PathBuf,
        #[arg(long)]
        prepared: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    ValidateSeason(Source),
    InstallSeason {
        #[arg(long)]
        package: PathBuf,
    },
    Smoke {
        #[command(flatten)]
        source: Source,
        #[arg(long, default_value = "42")]
        seed: u32,
        #[arg(long)]
        events: Option<PathBuf>,
        #[arg(long)]
        expect: Option<PathBuf>,
        /// Write what each robot did: cycles, and for a robot with battery and motors its
        /// voltage, current and speed every quarter second.
        #[arg(long)]
        runs: Option<PathBuf>,
    },
    /// Plays many seeds at once and summarizes them: scores, fouls, what each robot did and
    /// when it last acted, and whether a repeated seed gave the identical ledger.
    Seeds {
        #[command(flatten)]
        source: Source,
        /// Seeds as a list and ranges, for example `1-10,42,43,42`. At most 64.
        #[arg(long, default_value = "1-10,42,43,42")]
        seeds: String,
        /// A new directory to write each seed's ledger into, as ledger-SEED.json.
        #[arg(long)]
        events: Option<PathBuf>,
    },
    /// Multi-seed paired experiments, sensitivity sweeps and record checks.
    Experiment {
        #[command(subcommand)]
        cmd: ExperimentCmd,
    },
    /// Calibration profiles: template, validate, apply, export and fit from logs.
    Calibration {
        #[command(subcommand)]
        cmd: CalibrationCmd,
    },
    /// Model validation against measured outcomes.
    Model {
        #[command(subcommand)]
        cmd: ModelCmd,
    },
    /// Robot CAD: import a STEP file or an exporter file, and inspect the result.
    Robot {
        #[command(subcommand)]
        cmd: cli_robot::RobotCmd,
    },
    /// Mechanism bench: rollers, belts and pieces that deform.
    Bench {
        #[command(subcommand)]
        cmd: cli_bench::BenchCmd,
    },
}
#[derive(Subcommand)]
enum CalibrationCmd {
    /// An empty annotated profile to fill in. Prints it, or writes it to a new --out file.
    Template {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate a profile and report every unit conversion.
    Validate {
        #[arg(long)]
        profile: PathBuf,
    },
    /// Apply a profile to one robot. Prints the report; --out writes the whole season.
    Apply {
        #[command(flatten)]
        source: Source,
        #[arg(long)]
        slot: usize,
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// A robot's current engine values as a profile (provenance Default unless --origin is
    /// the unedited profile the robot was calibrated with).
    Export {
        #[command(flatten)]
        source: Source,
        #[arg(long)]
        slot: usize,
        #[arg(long)]
        origin: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Fit a profile from a drive log (neutral CSV) and/or an event log.
    Fit {
        #[arg(long, required_unless_present = "events")]
        drive: Option<PathBuf>,
        #[arg(long)]
        events: Option<PathBuf>,
        /// Column map for the drive log (for example an AdvantageScope CSV export).
        #[arg(long)]
        map: Option<PathBuf>,
        /// Column map for the event log.
        #[arg(long)]
        event_map: Option<PathBuf>,
        /// Profile id.
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: Option<String>,
        /// Robot mass in kg, recorded as Estimated (not read from a log).
        #[arg(long)]
        mass: Option<f64>,
        /// Mark the logs as synthetic test data.
        #[arg(long)]
        synthetic: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Subcommand)]
enum ModelCmd {
    /// Simulate each metric of a validation dataset with the (calibrated) robot and compare.
    Validate {
        #[command(flatten)]
        source: Source,
        #[arg(long)]
        slot: usize,
        /// Calibration profile applied first. Without it the robot is simulated as it is and
        /// the result can never be a holdout validation.
        #[arg(long)]
        profile: Option<PathBuf>,
        #[arg(long)]
        dataset: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}
#[derive(Args)]
struct Workers {
    /// Worker threads. Default: available cores minus one, at most 4.
    #[arg(long)]
    threads: Option<usize>,
}
#[derive(Subcommand)]
enum ExperimentCmd {
    /// Run a version 2 experiment spec and write the record.
    Run {
        #[arg(long)]
        spec: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        workers: Workers,
        /// Keep the full event lists of this seed in the record.
        #[arg(long)]
        keep_events: Option<u32>,
    },
    /// Build and run a single-variable experiment: one parameter of one robot.
    Compare {
        #[command(flatten)]
        source: Source,
        #[arg(long)]
        slot: usize,
        /// Parameter id. List them all with `experiment parameters --all`.
        #[arg(long)]
        parameter: String,
        /// New value in physical units (seconds, pieces/s, m/s and so on).
        #[arg(long, allow_negative_numbers = true)]
        value: f64,
        /// A count (10 means seeds 1 to 10) or a comma list (3,7,11; a single seed as 42,).
        #[arg(long)]
        seeds: String,
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        workers: Workers,
        #[arg(long)]
        keep_events: Option<u32>,
        #[arg(long)]
        name: Option<String>,
        /// The hypothesis in words.
        #[arg(long)]
        question: Option<String>,
    },
    /// Sweep one parameter over 2 to 9 values on matched seeds.
    Sweep {
        #[command(flatten)]
        source: Source,
        #[arg(long)]
        slot: usize,
        #[arg(long)]
        parameter: String,
        /// Comma list of values in physical units. The first is the reference.
        #[arg(long, value_delimiter = ',', allow_negative_numbers = true)]
        values: Vec<f64>,
        /// A count (10 means seeds 1 to 10) or a comma list. At most 30 seeds.
        #[arg(long)]
        seeds: String,
        /// Metric of interest.
        #[arg(long, default_value = "focus.direct_points")]
        metric: String,
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        workers: Workers,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        question: Option<String>,
    },
    /// Run one design, or two, at every execution level (as designed, then each driver preset)
    /// on the same seeds: the range of the focus robot's points, and whether the order of two
    /// designs holds at every level.
    Range {
        #[command(flatten)]
        source: Source,
        /// A second design (season definition file) to compare at every level.
        #[arg(long)]
        variant: Option<PathBuf>,
        #[arg(long)]
        slot: usize,
        /// A count (10 means seeds 1 to 10) or a comma list. At most 30 seeds.
        #[arg(long)]
        seeds: String,
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        workers: Workers,
        #[arg(long)]
        name: Option<String>,
    },
    /// Check a stored record: version 2 experiment, sweep or range, or a version 1 comparison.
    Verify {
        #[arg(long)]
        record: PathBuf,
        /// Also rerun a version 2 experiment and require identical results.
        #[arg(long)]
        rerun: bool,
        #[command(flatten)]
        workers: Workers,
    },
    /// List experiment parameters for one robot with availability and current value. By default
    /// only the original 19 rows (capacity to aim_error); `--all` lists all 35, adding brake and
    /// yaw acceleration, response delay, spin-up, intake retry, shot scatter, recovery time and
    /// the remaining driver parameters, with their ranges. `compare`, `sweep` and `run` accept
    /// every id `--all` lists.
    Parameters {
        #[command(flatten)]
        source: Source,
        #[arg(long)]
        slot: usize,
        /// List every parameter (35), not only the original 19.
        #[arg(long)]
        all: bool,
    },
}
/// Largest spec or record file the experiment commands read.
const RECORD_LIMIT: u64 = 64 << 20;
fn seed_list(text: &str) -> Result<Vec<u32>> {
    if text.contains(',') {
        return text
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse()
                    .map_err(|_| anyhow::anyhow!("E_SEEDS {s} is not a seed"))
            })
            .collect();
    }
    let count: u32 = text
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("E_SEEDS give a count or a comma list of seeds"))?;
    // Checked before the list is built, so a huge count costs nothing.
    ensure!(
        (1..=experiment::MAX_SEEDS as u32).contains(&count),
        "E_SEEDS a seed count must be 1 to {}, got {count}",
        experiment::MAX_SEEDS
    );
    Ok(experiment::first_seeds(count))
}
/// The folder a new `--out` file is written into.
fn folder_of(out: &std::path::Path) -> &std::path::Path {
    out.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."))
}
/// Writes a new record file and never replaces an existing one, even one created while the
/// experiment was running: the finished temporary file is linked into place without clobbering.
/// Every failure to write is `E_WRITE`, an existing file `E_EXISTS`.
fn save_new(out: &std::path::Path, record: &impl serde::Serialize) -> Result<()> {
    write_new(out, &serde_json::to_vec_pretty(record)?, |file, out| {
        file.persist_noclobber(out).map(drop)
    })
}
/// [`save_new`] with the no-clobber link supplied by the caller, so tests can make it fail as
/// FAT and exFAT volumes do.
///
/// FAT and exFAT drives and some network shares support neither an exclusive rename (macOS
/// answers ENOTSUP) nor hard links, so a no-clobber link fails there even for a new name. The
/// file is then created exclusively instead: still never replacing an existing file, though not
/// atomic (a crash can leave a partial file, which fails verification). The desktop library does
/// the same (desktop/src/experiment/store.rs `write_file`).
fn write_new(
    out: &std::path::Path,
    bytes: &[u8],
    link: impl FnOnce(tempfile::NamedTempFile, &std::path::Path) -> Result<(), tempfile::PersistError>,
) -> Result<()> {
    use std::io::{ErrorKind, Write};
    let exists = || {
        anyhow::anyhow!(
            "E_EXISTS {} appeared while the experiment ran and was not replaced. Choose another --out and run again",
            out.display()
        )
    };
    let failed = |e: std::io::Error| anyhow::anyhow!("E_WRITE {}: {e}", out.display());
    let mut file = tempfile::NamedTempFile::new_in(folder_of(out)).map_err(failed)?;
    file.write_all(bytes).map_err(failed)?;
    file.as_file().sync_all().map_err(failed)?;
    match link(file, out) {
        Ok(()) => Ok(()),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => Err(exists()),
        Err(e) => {
            drop(e.file);
            let mut created = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(out)
            {
                Ok(f) => f,
                Err(again) if again.kind() == ErrorKind::AlreadyExists => return Err(exists()),
                Err(again) => return Err(failed(again)),
            };
            let written = created.write_all(bytes).and_then(|()| created.sync_all());
            if let Err(error) = written {
                drop(created);
                let _ = std::fs::remove_file(out);
                return Err(failed(error));
            }
            Ok(())
        }
    }
}
/// SHA-256 of this executable, for the record's build field. The path is resolved first:
/// macOS reports the path the program was started by, which may be a symbolic link, and the
/// file reader refuses links. When the hash cannot be taken the record has no build hash, as
/// the desktop's do in that case, and a note says why; the command still runs.
fn build_hash(exe: std::io::Result<PathBuf>) -> Option<String> {
    let taken = exe
        .and_then(std::fs::canonicalize)
        .map_err(anyhow::Error::from)
        .and_then(|path| read(&path, 512 << 20));
    match taken {
        Ok(bytes) => Some(hash(&bytes)),
        Err(e) => {
            eprintln!("note: the record has no build hash: {e:#}");
            None
        }
    }
}
/// UTC time as RFC 3339 text, from the system clock.
fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86400, secs % 86400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}
fn experiment_command(cmd: ExperimentCmd) -> Result<serde_json::Value> {
    let cancel = AtomicBool::new(false);
    let progress = |p: Progress| eprintln!("trial {}/{}", p.completed, p.total);
    let options = |workers: Workers, keep_events| -> Result<Options> {
        Ok(Options {
            threads: workers.threads,
            cancel: &cancel,
            progress: Some(&progress),
            keep_events,
            build: build_hash(std::env::current_exe()),
            created: Some(timestamp()),
        })
    };
    let fresh = |out: &PathBuf| new_path(out);
    let run = |spec: experiment::ExperimentSpec, out: PathBuf, options: Options| {
        fresh(&out)?;
        let start = Instant::now();
        let record = experiment::run(&spec, &options)?;
        let seconds = start.elapsed().as_secs_f64();
        save_new(&out, &record)?;
        let s = &record.summary;
        let reply = json!({"out":out,"format":record.format,"status":record.status,
            "requested":s.requested,"pairs":s.pairs,"primary":s.primary,"verdict":s.verdict,
            "primary_metric":s.metrics.iter().find(|m|m.key==s.primary),
            "parameter":record.spec.parameter,"changes":record.changes,
            "failures":record.failures,"inputs":record.provenance.inputs,
            "hashes":record.hashes,"checksum":record.checksum,
            "threads":options.threads.unwrap_or_else(experiment::default_threads),"seconds":seconds});
        if record.status != Status::Complete {
            println!("{}", serde_json::to_string_pretty(&reply)?);
            anyhow::bail!(
                "E_INCOMPLETE status {:?}: {} trial(s) failed. The record was written",
                record.status,
                record.failures.len()
            );
        }
        Ok(reply)
    };
    match cmd {
        ExperimentCmd::Run {
            spec,
            out,
            workers,
            keep_events,
        } => {
            let spec = serde_json::from_slice(&read(&spec, RECORD_LIMIT)?)?;
            run(spec, out, options(workers, keep_events)?)
        }
        ExperimentCmd::Compare {
            source,
            slot,
            parameter,
            value,
            seeds,
            out,
            workers,
            keep_events,
            name,
            question,
        } => {
            fresh(&out)?;
            let spec = experiment::single_variable(
                &source.get()?,
                slot,
                &parameter,
                value,
                seed_list(&seeds)?,
                name,
                question,
            )?;
            run(spec, out, options(workers, keep_events)?)
        }
        ExperimentCmd::Range {
            source,
            variant,
            slot,
            seeds,
            out,
            workers,
            name,
        } => {
            fresh(&out)?;
            let baseline = source.get()?;
            let variant = variant.map(|p| load::<Season>(&p)).transpose()?;
            let spec = experiment::range::RangeSpec {
                name: name.unwrap_or_else(|| "Execution range".into()),
                question: String::new(),
                slot,
                baseline,
                variant,
                labels: vec![],
                seeds: seed_list(&seeds)?,
            };
            let options = options(workers, None)?;
            let start = Instant::now();
            let record = experiment::range::run_range(&spec, &options)?;
            let seconds = start.elapsed().as_secs_f64();
            save_new(&out, &record)?;
            let levels: Vec<_> = record
                .levels
                .iter()
                .map(|l| json!({"level":l.level.label,
                    "baseline":{"mean":l.baseline.stats.mean,"ci95":l.baseline.ci95},
                    "variant":l.variant.as_ref().map(|v| json!({"mean":v.stats.mean,"ci95":v.ci95})),
                    "difference":l.paired.as_ref().map(|p| json!({"mean":p.mean,"ci95":p.ci95,"verdict":p.verdict}))}))
                .collect();
            Ok(
                json!({"out":out,"format":record.format,"robot":record.robot,"order":record.order,
                "statements":record.statements,"levels":levels,"range":record.range,
                "limitations":record.limitations,"seconds":seconds}),
            )
        }
        ExperimentCmd::Sweep {
            source,
            slot,
            parameter,
            values,
            seeds,
            metric,
            out,
            workers,
            name,
            question,
        } => {
            fresh(&out)?;
            let season = source.get()?;
            let p = parameters::parameter(&parameter)?;
            let robot = season
                .robots
                .get(slot)
                .map_or(String::new(), |r| r.id.clone());
            let spec = sweep::SweepSpec {
                version: experiment::VERSION,
                name: name.unwrap_or_else(|| format!("{robot} {} sweep", p.label)),
                question: question.unwrap_or_else(|| {
                    format!(
                        "How does {metric} respond to {} on {robot}?",
                        p.label.to_lowercase()
                    )
                }),
                season,
                slot,
                parameter,
                values,
                seeds: seed_list(&seeds)?,
                metric,
            };
            let options = options(workers, None)?;
            let start = Instant::now();
            let record = sweep::run_sweep(&spec, &options)?;
            let seconds = start.elapsed().as_secs_f64();
            save_new(&out, &record)?;
            let points: Vec<_> = record
                .points
                .iter()
                .map(|p| json!({"entered":p.entered,"effective":p.effective,"config":p.config,"stats":p.stats,"paired":p.paired}))
                .collect();
            let reply = json!({"out":out,"format":record.format,"status":record.status,
                "parameter":record.parameter,"points":points,"analysis":record.analysis,
                "failures":record.failures,"inputs":record.inputs,"hashes":record.hashes,
                "checksum":record.checksum,
                "threads":options.threads.unwrap_or_else(experiment::default_threads),"seconds":seconds});
            if record.status != Status::Complete {
                println!("{}", serde_json::to_string_pretty(&reply)?);
                anyhow::bail!(
                    "E_INCOMPLETE status {:?}: {} trial(s) failed. The record was written",
                    record.status,
                    record.failures.len()
                );
            }
            Ok(reply)
        }
        ExperimentCmd::Verify {
            record,
            rerun,
            workers,
        } => Ok(
            match experiment::legacy::read_record(&read(&record, RECORD_LIMIT)?)? {
                Record::Legacy(legacy) => {
                    ensure!(!rerun, "E_LEGACY a version 1 record cannot be rerun here");
                    json!({"valid":true,"format":"legacy comparison","version":1,"record":legacy})
                }
                Record::Experiment(found) => {
                    if rerun {
                        experiment::reproduce(&found, &options(workers, None)?)?;
                    }
                    json!({"valid":true,"format":found.format,"version":found.version,
                        "status":found.status,"reproduced":rerun,"pairs":found.summary.pairs,
                        "primary":found.summary.primary,"verdict":found.summary.verdict,
                        "engine":found.engine,"created":found.created,"hashes":found.hashes,
                        "checksum":found.checksum})
                }
                Record::Sweep(found) => {
                    ensure!(
                        !rerun,
                        "E_SWEEP rerun is available for experiment records only"
                    );
                    json!({"valid":true,"format":found.format,"version":found.version,
                        "status":found.status,"matched":found.analysis.matched,
                        "analysis":found.analysis,"engine":found.engine,"created":found.created,
                        "hashes":found.hashes,"checksum":found.checksum})
                }
                Record::Range(found) => {
                    ensure!(
                        !rerun,
                        "E_RANGE rerun is available for experiment records only"
                    );
                    json!({"valid":true,"format":found.format,"version":found.version,
                        "status":found.status,"order":found.order,"range":found.range,
                        "engine":found.engine,"created":found.created,"checksum":found.checksum})
                }
            },
        ),
        ExperimentCmd::Parameters { source, slot, all } => {
            let season = source.get()?.resolved();
            let robot = season
                .robots
                .get(slot)
                .ok_or_else(|| anyhow::anyhow!("E_SLOT robot {slot} does not exist"))?;
            let rows = if all {
                parameters::list_all(robot)
            } else {
                parameters::list(robot)
            };
            Ok(json!({"robot":robot.id,"slot":slot,"parameters":rows}))
        }
    }
}
/// Refuses an --out path that already exists (anything at the path, a dangling link too), or
/// whose folder is missing or cannot take a new file. Checked before anything runs, so a long
/// experiment is never lost to a mistyped folder after its last trial.
fn new_path(out: &std::path::Path) -> Result<()> {
    ensure!(
        out.symlink_metadata().is_err(),
        "E_EXISTS {} already exists. Choose another --out",
        out.display()
    );
    let folder = folder_of(out);
    ensure!(
        folder.is_dir(),
        "E_WRITE {}: the folder {} does not exist",
        out.display(),
        folder.display()
    );
    tempfile::NamedTempFile::new_in(folder).map_err(|e| {
        anyhow::anyhow!(
            "E_WRITE {}: cannot create a file in {}: {e}",
            out.display(),
            folder.display()
        )
    })?;
    Ok(())
}
fn calibration_command(cmd: CalibrationCmd) -> Result<serde_json::Value> {
    use frc_sim::calibration::{self, apply, SourceKind};
    use frc_sim::telemetry::{self, fit, ColumnMap};
    let profile = |path: &PathBuf| calibration::load(&read(path, calibration::MAX_BYTES)?);
    let robot = |season: &Season, slot: usize| {
        season
            .robots
            .get(slot)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("E_SLOT robot {slot} does not exist"))
    };
    Ok(match cmd {
        CalibrationCmd::Template { out } => {
            let t = calibration::template();
            match out {
                Some(out) => {
                    new_path(&out)?;
                    save_new(&out, &t)?;
                    json!({"out":out,"template":true})
                }
                None => json!(t),
            }
        }
        CalibrationCmd::Validate { profile: path } => {
            let (_, checked) = profile(&path)?;
            json!({"valid":true,"report":checked})
        }
        CalibrationCmd::Apply {
            source,
            slot,
            profile: path,
            out,
        } => {
            if let Some(out) = &out {
                new_path(out)?;
            }
            let mut season = source.get()?;
            let (p, _) = profile(&path)?;
            let (robot, report) = apply::apply(&p, &robot(&season, slot)?)?;
            season.robots[slot] = robot.clone();
            season.validate()?;
            if let Some(out) = &out {
                save_new(out, &season)?;
            }
            json!({"out":out,"report":report,"robot":robot,"label":apply::label(&robot)})
        }
        CalibrationCmd::Export {
            source,
            slot,
            origin,
            out,
        } => {
            if let Some(out) = &out {
                new_path(out)?;
            }
            let season = source.get()?;
            let origin = origin.as_ref().map(profile).transpose()?.map(|(p, _)| p);
            let p = apply::export(&robot(&season, slot)?, origin.as_ref())?;
            if let Some(out) = &out {
                save_new(out, &p)?;
            }
            json!({"out":out,"profile":p,"report":calibration::check(&p)?})
        }
        CalibrationCmd::Fit {
            drive,
            events,
            map,
            event_map,
            id,
            name,
            mass,
            synthetic,
            out,
        } => {
            if let Some(out) = &out {
                new_path(out)?;
            }
            let read_map = |p: &Option<PathBuf>| -> Result<Option<ColumnMap>> {
                p.as_ref()
                    .map(|p| ColumnMap::parse(&read(p, 1 << 20)?))
                    .transpose()
            };
            let (map, event_map) = (read_map(&map)?, read_map(&event_map)?);
            let file = |p: &PathBuf| {
                p.file_name()
                    .map_or(String::new(), |n| n.to_string_lossy().into_owned())
            };
            let drive_log = drive
                .as_ref()
                .map(|p| telemetry::read_drive(&read(p, telemetry::MAX_BYTES)?, map.as_ref()))
                .transpose()?;
            let event_log = events
                .as_ref()
                .map(|p| {
                    telemetry::read_events(&read(p, telemetry::MAX_BYTES)?, event_map.as_ref())
                })
                .transpose()?;
            let drive_fit = drive_log.as_ref().map(fit::drive);
            let event_fit = event_log.as_ref().map(fit::events);
            let mut inputs = vec![];
            if let (Some(log), Some(f), Some(p)) = (&drive_log, &drive_fit, &drive) {
                inputs.push(fit::Input {
                    id: "drive-log",
                    kind: SourceKind::Telemetry,
                    sha256: &log.sha256,
                    samples: log.t.len(),
                    synthetic: synthetic || log.synthetic,
                    description: format!("drive log {}", file(p)),
                    fit: f,
                });
            }
            if let (Some(log), Some(f), Some(p)) = (&event_log, &event_fit, &events) {
                inputs.push(fit::Input {
                    id: "event-log",
                    kind: SourceKind::EventLog,
                    sha256: &log.sha256,
                    samples: log.events.len(),
                    synthetic: synthetic || log.synthetic,
                    description: format!("event log {}", file(p)),
                    fit: f,
                });
            }
            let name = name.unwrap_or_else(|| format!("{id} (fitted)"));
            let (p, refused) = fit::profile(&id, &name, &inputs, mass)?;
            if let Some(out) = &out {
                save_new(out, &p)?;
            }
            json!({"out":out,"profile":p,"report":calibration::check(&p)?,
                "drive":drive_fit,"events":event_fit,"refused_in_profile":refused,
                "dropped_rows":{"drive":drive_log.as_ref().map(|l|l.dropped),"events":event_log.as_ref().map(|l|l.dropped)}})
        }
    })
}
fn model_command(cmd: ModelCmd) -> Result<serde_json::Value> {
    use frc_sim::calibration::{self, check};
    let ModelCmd::Validate {
        source,
        slot,
        profile,
        dataset,
        out,
    } = cmd;
    if let Some(out) = &out {
        new_path(out)?;
    }
    let season = source.get()?;
    let profile = profile
        .as_ref()
        .map(|p| calibration::load(&read(p, calibration::MAX_BYTES)?))
        .transpose()?
        .map(|(p, _)| p);
    let dataset = check::Dataset::parse(&read(&dataset, calibration::MAX_BYTES)?)?;
    let report = check::validate(&season, slot, profile.as_ref(), &dataset)?;
    if let Some(out) = &out {
        save_new(out, &report)?;
    }
    Ok(json!(report))
}
fn main() -> Result<()> {
    let reply = match Cli::parse().cmd {
        Cmd::Schema => json!(schemars::schema_for!(Season)),
        Cmd::PrepareField { step, out } => {
            let mut g = prepare(&step, &out, &false.into())?;
            g["parts"] = json!(g["parts"].as_array().map(Vec::len));
            g
        }
        Cmd::InspectField { prepared } => inspect(&prepared)?,
        Cmd::CheckRegistration {
            definition,
            alignment: spec,
            tags,
            prepared,
            allow_provisional,
        } => {
            let bytes = read(&tags, LIMIT)?;
            let tags = serde_json::from_slice(&bytes)?;
            let r = if let Some(file) = spec {
                alignment(&load(&file)?, &tags, &prepared, &hash(&bytes))?
            } else {
                registration(
                    &load(&definition.unwrap())?,
                    &tags,
                    &prepared,
                    &hash(&bytes),
                )?
            };
            let provisional = allow_provisional && r["state"] == "provisional";
            if r["state"] != "aligned" && !provisional {
                println!("{r}");
                anyhow::bail!(if r["state"] == "provisional" {
                    "E_REGISTRATION the layout is provisional: pass --allow-provisional to accept it"
                } else {
                    "E_REGISTRATION missing or failed"
                });
            }
            r
        }
        Cmd::ProvisionalLayout {
            alignment: file,
            prepared,
            out,
        } => {
            anyhow::ensure!(!out.exists(), "E_EXISTS choose a new output file");
            let layout = frc_sim::package::provisional(&load(&file)?, &prepared)?;
            let bytes = serde_json::to_vec_pretty(&layout)?;
            std::fs::write(&out, &bytes)?;
            json!({"layout":out,"layout_sha256":hash(&bytes),"tags":layout.tags.len(),
                "next":"Set registration.layout_sha256 to layout_sha256, then check-registration --allow-provisional"})
        }
        Cmd::ImportSeason {
            definition,
            tags,
            prepared,
            out,
        } => {
            import(&definition, &tags, &prepared, &out)?;
            json!({"draft":out})
        }
        Cmd::InstallSeason { package } => json!({"installed":install(&package)?}),
        Cmd::ValidateSeason(src) => {
            if let Some(p) = src.package {
                package_report(&p)?
            } else {
                let bytes = read(&src.definition.unwrap(), LIMIT)?;
                let season: Season = serde_json::from_slice(&bytes)?;
                let mut report = frc_sim::validation::report(&season);
                report["inputs"] = json!({"definition":hash(&bytes)});
                report["robot_limits"] = frc_sim::validation::robot_limits(&season);
                report["missing_names"] = json!(frc_sim::validation::missing_names(&season));
                if !report["valid"].as_bool().unwrap_or(false) {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                    anyhow::bail!("{}", report["error"]);
                }
                report
            }
        }
        Cmd::Smoke {
            source,
            seed,
            events,
            expect,
            runs,
        } => {
            let s = source.get()?;
            let config = hash(&serde_json::to_vec(&s)?);
            let mut game = Game::new(s, seed, None)?;
            let mut times = vec![];
            let start = Instant::now();
            while !game.done() {
                let now = Instant::now();
                game.step(Input::default());
                times.push(now.elapsed().as_micros());
                ensure!(game.conserved(), "piece conservation tick {}", game.tick)
            }
            let elapsed = start.elapsed().as_secs_f64();
            times.sort_unstable();
            let end = game.snapshot();
            ensure!(
                end.fault.is_none() && end.tick == game.season.duration(),
                "incomplete"
            );
            if let Some(file) = events {
                ensure!(
                    !file.exists(),
                    "E_EXISTS {} already exists. Choose a new --events file",
                    file.display()
                );
                save(&file, &game.ledger)?
            }
            if let Some(file) = runs {
                ensure!(
                    !file.exists(),
                    "E_EXISTS {} already exists. Choose a new --runs file",
                    file.display()
                );
                let all = (0..game.season.robots.len())
                    .map(|i| game.run_report(i))
                    .collect::<Result<Vec<_>>>()?;
                save(&file, &all)?
            }
            let fouls = fouls(&game.ledger);
            let mut result = json!({"fouls":fouls,"rules":end.rules,"coverage":game.season.coverage,"seed":seed,"config":config,"ledger":hash(&serde_json::to_vec(&game.ledger)?),"events":end.events,"score":end.score,"entries":end.entries,"tick":end.tick,"robots":end.robots.len(),"final":end.robots.iter().zip(&game.season.robots).map(|(r,d)|json!({"robot":d.id,"pos":r.pose.pos,"heading":r.pose.heading,"held":r.inventory.len()})).collect::<Vec<_>>(),"controls":game.season.driver_controls().into_iter().map(|(id,list)|json!({"robot":id,"driver":list})).collect::<Vec<_>>(),"pieces":end.pieces.len(),"seconds":elapsed,"p50_us":times[times.len()/2],"p99_us":times[times.len()*99/100],"overruns":times.iter().filter(|&&n|n>10000).count(),"completed":end.done,"conserved":game.conserved()});
            if let Some(path) = expect {
                let requirements: serde_json::Value = load(&path)?;
                let checks = requirements
                    .as_object()
                    .filter(|o| !o.is_empty() && o.len() <= 64)
                    .ok_or_else(|| anyhow::anyhow!("E_EXPECT supply 1–64 checks"))?;
                let mut failed = vec![];
                for (key, want) in checks {
                    let got = if let Some(kind) = key.strip_prefix("event:") {
                        json!(game.ledger.iter().filter(|e| e.kind == kind).count())
                    } else {
                        result
                            .pointer(key)
                            .ok_or_else(|| anyhow::anyhow!("E_EXPECT unknown JSON pointer {key}"))?
                            .clone()
                    };
                    if got != *want {
                        failed.push(json!({"check":key,"expected":want,"actual":got}));
                    }
                }
                result["failed_checks"] = json!(failed);
                if !failed.is_empty() {
                    println!("{result}");
                    anyhow::bail!("E_EXPECT smoke mismatch");
                }
            }
            result
        }
        Cmd::Seeds {
            source,
            seeds,
            events,
        } => seeds_command(source.get()?, &seeds, events)?,
        Cmd::Experiment { cmd } => experiment_command(cmd)?,
        Cmd::Calibration { cmd } => calibration_command(cmd)?,
        Cmd::Robot { cmd } => cli_robot::run(cmd)?,
        Cmd::Model { cmd } => model_command(cmd)?,
        Cmd::Bench { cmd } => cli_bench::run(cmd, seed_ranges)?,
    };
    println!("{}", serde_json::to_string_pretty(&reply)?);
    Ok(())
}
/// How often each penalty rule fired, so a draft whose bots foul constantly is seen.
fn fouls(ledger: &[frc_sim::sim::Event]) -> std::collections::BTreeMap<String, usize> {
    let mut fouls = std::collections::BTreeMap::new();
    for e in ledger {
        let mut words = e.kind.split(' ');
        if let (Some("Rule"), Some(id), Some(effect)) = (words.next(), words.next(), words.next()) {
            if effect.starts_with("Penalty(") || effect.starts_with("OpponentAward(") {
                *fouls.entry(id.to_string()).or_default() += 1;
            }
        }
    }
    fouls
}
fn seed_ranges(text: &str) -> Result<Vec<u32>> {
    let mut out = vec![];
    for part in text.split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let number = |s: &str| {
            s.trim()
                .parse::<u32>()
                .with_context(|| format!("E_SEEDS {part:?} is not a seed or a range such as 1-10"))
        };
        let (a, b) = (number(a)?, number(b)?);
        ensure!(a <= b, "E_SEEDS {part}: a range runs low-high");
        ensure!(b - a < 64, "E_SEEDS {part}: at most 64 seeds in one run");
        out.extend(a..=b);
    }
    ensure!((1..=64).contains(&out.len()), "E_SEEDS give 1 to 64 seeds");
    Ok(out)
}
/// When each robot fell onto its side or back and never got up again.
struct Falls(Vec<Option<u32>>);
impl Falls {
    fn see(&mut self, tick: u32, robots: &[RobotState]) {
        for (fallen, r) in self.0.iter_mut().zip(robots) {
            let [x, y, ..] = r.pose.rotation;
            self::note_fall(fallen, tick, 1. - 2. * (x * x + y * y));
        }
    }
}
/// `up` is the vertical part of the robot's up axis: 1 level, 0 on its side. A robot on a steep
/// ramp stays above 0.8.
fn note_fall(fallen: &mut Option<u32>, tick: u32, up: f32) {
    if up >= 0.5 {
        *fallen = None;
    } else if fallen.is_none() {
        *fallen = Some(tick);
    }
}
fn seeds_command(season: Season, text: &str, events: Option<PathBuf>) -> Result<serde_json::Value> {
    let seeds = seed_ranges(text)?;
    if let Some(dir) = &events {
        // The empty directory an interrupted run leaves behind may be used again.
        ensure!(
            !dir.exists() || std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none()),
            "E_EXISTS {} already exists. Choose a new --events directory",
            dir.display()
        );
        std::fs::create_dir_all(dir)?;
    }
    let mut unique = seeds.clone();
    unique.sort_unstable();
    unique.dedup();
    let play = |seed: u32| -> Result<(Game, Falls)> {
        let mut game = Game::new(season.clone(), seed, None)?;
        let mut falls = Falls(vec![None; season.robots.len()]);
        while !game.done() {
            game.step(Input::default());
            ensure!(
                game.conserved(),
                "piece conservation seed {seed} tick {}",
                game.tick
            );
            if game.tick.is_multiple_of(50) {
                falls.see(game.tick, &game.snapshot().robots);
            }
        }
        let end = game.snapshot();
        ensure!(end.fault.is_none(), "incomplete seed {seed}");
        falls.see(game.tick, &end.robots);
        Ok((game, falls))
    };
    // Every position in the list is played, so a repeated seed is a real second run.
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut games = Vec::with_capacity(seeds.len());
    for chunk in seeds.chunks(workers) {
        let done: Vec<Result<(Game, Falls)>> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|&seed| scope.spawn(move || play(seed)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("match thread"))
                .collect()
        });
        for game in done {
            games.push(game?);
        }
    }
    let actions = ["Pickup", "Release", "Place", "Latch", "Climb"];
    let mut rows = vec![];
    let mut hashes = std::collections::BTreeMap::<u32, Vec<String>>::new();
    let mut totals = std::collections::BTreeMap::<String, usize>::new();
    let (mut wins, mut sum) = ([0usize; 3], [0i64; 2]);
    let mut idle = std::collections::BTreeSet::new();
    let mut tipped = std::collections::BTreeMap::<String, Vec<u32>>::new();
    let duration = season.duration();
    for ((game, falls), &seed) in games.iter().zip(&seeds) {
        let end = game.snapshot();
        let digest = hash(&serde_json::to_vec(&game.ledger)?);
        if let Some(dir) = &events {
            let file = dir.join(format!("ledger-{seed}.json"));
            if !file.exists() {
                save(&file, &game.ledger)?
            }
        }
        let robots: Vec<_> = season
            .robots
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mine = || game.ledger.iter().filter(move |e| e.robot == Some(i));
                let count = |kind: &str| {
                    mine()
                        .filter(|e| e.kind.split(' ').next() == Some(kind))
                        .count()
                };
                let last = mine()
                    .filter(|e| actions.contains(&e.kind.split(' ').next().unwrap_or("")))
                    .map(|e| e.tick)
                    .max();
                // No action in the last third of the match: stuck, sealed in, or out of pieces.
                if last.is_none_or(|t| t < duration - duration / 3) {
                    idle.insert(r.id.clone());
                }
                if falls.0[i].is_some() {
                    tipped.entry(r.id.clone()).or_default().push(seed);
                }
                // A foul's points carry the robot that committed it but go to the other alliance.
                let points: i32 = mine().filter(|e| e.side == r.side).map(|e| e.delta).sum();
                json!({"robot":r.id,"points":points,
                    "pickups":count("Pickup"),"shots":count("Release"),"places":count("Place"),
                    "climbs":count("Climb"),"last_action_tick":last,"tipped_tick":falls.0[i]})
            })
            .collect();
        let f = fouls(&game.ledger);
        for (k, v) in &f {
            *totals.entry(k.clone()).or_default() += v;
        }
        let [a, b] = end.score;
        wins[if a > b {
            0
        } else if b > a {
            1
        } else {
            2
        }] += 1;
        sum[0] += i64::from(a);
        sum[1] += i64::from(b);
        hashes.entry(seed).or_default().push(digest.clone());
        rows.push(json!({"seed":seed,"score":end.score,"ranking":[end.rules[0].ranking,end.rules[1].ranking],
            "fouls":f,"ledger":digest,"robots":robots}));
    }
    let repeated: Vec<u32> = hashes
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, _)| *k)
        .collect();
    let n = seeds.len() as f64;
    let played: Vec<_> = games
        .iter()
        .map(|(game, _)| frc_sim::advice::Played {
            ledger: &game.ledger,
        })
        .collect();
    let mut advice = frc_sim::advice::season(&season);
    advice.extend(frc_sim::advice::matches(&season, &played));
    Ok(json!({
        "matches":rows,
        "summary":{
            "seeds":seeds,"wins":{"blue":wins[0],"red":wins[1],"tie":wins[2]},
            "mean_score":[sum[0] as f64 / n, sum[1] as f64 / n],
            "fouls":totals,
            "advice":advice,
            "idle_robots":idle,
            "tipped_robots":tipped,
            "repeated_seeds":repeated,
            "repeats_identical":hashes.values().all(|v| v.windows(2).all(|w| w[0] == w[1])),
            "duration_ticks":duration,"unique_seeds":unique.len()
        }
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fall_counts_only_if_the_robot_never_gets_up() {
        let mut fallen = None;
        // Up a 34 degree ramp, over on its side, then righted by a push.
        for (tick, up) in [(50, 1.), (100, 0.83), (150, 0.2), (200, 0.)] {
            note_fall(&mut fallen, tick, up);
        }
        assert_eq!(fallen, Some(150));
        note_fall(&mut fallen, 250, 0.99);
        assert_eq!(fallen, None);
        // The bundled range tips nobody, and says so for every robot.
        let season: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let out = seeds_command(season, "1,2", None).unwrap();
        assert_eq!(out["summary"]["tipped_robots"], json!({}));
        assert!(out["matches"][0]["robots"][0]["tipped_tick"].is_null());
    }
    #[test]
    fn save_new_writes_once_and_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("record.json");
        save_new(&out, &json!({"n": 1})).unwrap();
        let first = std::fs::read(&out).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&first).unwrap(),
            json!({"n": 1})
        );
        // The path now holds a file, as if one had appeared while an experiment ran.
        let error = save_new(&out, &json!({"n": 2})).unwrap_err().to_string();
        assert!(error.contains("E_EXISTS"), "{error}");
        assert_eq!(std::fs::read(&out).unwrap(), first);
        // No temporary file is left behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        // A missing folder is a write error, not "exists".
        let error = save_new(&dir.path().join("missing/record.json"), &json!(1))
            .unwrap_err()
            .to_string();
        assert!(!error.contains("E_EXISTS"), "{error}");
        // Seed counts are bounded before a list is built; lists are taken as written.
        assert_eq!(seed_list("3").unwrap(), [1, 2, 3]);
        assert_eq!(seed_list("42,").unwrap(), [42]);
        assert_eq!(seed_list(" 7, 9 ,11").unwrap(), [7, 9, 11]);
        for bad in ["0", "101", "4294967295", "-1", "x", "1,x"] {
            assert!(
                seed_list(bad).unwrap_err().to_string().contains("E_SEEDS"),
                "{bad}"
            );
        }
    }
    /// `experiment parameters` keeps its original 19 rows; `--all` lists every parameter the
    /// experiment commands accept, and parses from the command line.
    #[test]
    fn parameters_lists_the_original_rows_and_all_with_the_flag() {
        let definition = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("seasons/range.json");
        let listing = |all: bool| {
            let reply = experiment_command(ExperimentCmd::Parameters {
                source: Source {
                    package: None,
                    definition: Some(definition.clone()),
                },
                slot: 0,
                all,
            })
            .unwrap();
            reply["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        let original = listing(false);
        let every = listing(true);
        assert_eq!(original.len(), parameters::PARAMETERS.len());
        assert_eq!(original.len(), 19);
        assert_eq!(every.len(), parameters::all().count());
        assert_eq!(every.len(), 35);
        assert_eq!(&every[..original.len()], original.as_slice());
        for id in &every {
            assert!(parameters::parameter(id).is_ok(), "{id} is not accepted");
        }
        let parsed = Cli::try_parse_from([
            "frc-sim",
            "experiment",
            "parameters",
            "--definition",
            "x.json",
            "--slot",
            "0",
            "--all",
        ])
        .unwrap();
        assert!(matches!(
            parsed.cmd,
            Cmd::Experiment {
                cmd: ExperimentCmd::Parameters { all: true, .. }
            }
        ));
    }
    /// The help text of `experiment parameters` names the row counts and the first and last
    /// default ids; it must follow the tables if a parameter is ever added.
    #[test]
    fn parameters_help_text_matches_the_parameter_tables() {
        use clap::CommandFactory;
        let cli = Cli::command();
        let cmd = cli
            .find_subcommand("experiment")
            .and_then(|c| c.find_subcommand("parameters"))
            .unwrap();
        let about = cmd
            .get_long_about()
            .or(cmd.get_about())
            .unwrap()
            .to_string();
        let (first, last) = (
            parameters::PARAMETERS.first().unwrap().id,
            parameters::PARAMETERS.last().unwrap().id,
        );
        let (default, every) = (parameters::PARAMETERS.len(), parameters::all().count());
        assert!(
            about.contains(&format!("original {default} rows ({first} to {last})")),
            "{about}"
        );
        assert!(about.contains(&format!("lists all {every}")), "{about}");
        let flag = cmd
            .get_arguments()
            .find(|a| a.get_id() == "all")
            .and_then(|a| a.get_help())
            .unwrap()
            .to_string();
        assert!(
            flag.contains(&format!("({every}), not only the original {default}")),
            "{flag}"
        );
    }
    /// files-3: a missing or unusable folder is refused before anything runs, with E_WRITE.
    #[test]
    fn new_paths_need_a_folder_that_takes_a_new_file() {
        let dir = tempfile::tempdir().unwrap();
        new_path(&dir.path().join("record.json")).unwrap();
        // The probe leaves nothing behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        let error = new_path(&dir.path().join("missing/record.json"))
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with("E_WRITE") && error.contains("does not exist"),
            "{error}"
        );
        std::fs::write(dir.path().join("file"), b"x").unwrap();
        let error = new_path(&dir.path().join("file/record.json"))
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("E_WRITE"), "{error}");
        let error = new_path(&dir.path().join("file")).unwrap_err().to_string();
        assert!(error.starts_with("E_EXISTS"), "{error}");
        // A write that fails after the run is E_WRITE too.
        let error = save_new(&dir.path().join("missing/record.json"), &json!(1))
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("E_WRITE"), "{error}");
    }
    /// files-4: when the no-clobber link is not supported (FAT and exFAT answer ENOTSUP on
    /// macOS), the file is created exclusively instead, and an existing file is still kept.
    #[test]
    fn an_unsupported_no_clobber_link_falls_back_to_an_exclusive_create() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("record.json");
        let unsupported = |file: tempfile::NamedTempFile, _: &std::path::Path| {
            Err(tempfile::PersistError {
                error: std::io::Error::from(std::io::ErrorKind::Unsupported),
                file,
            })
        };
        write_new(&out, b"{\"n\":1}", unsupported).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"{\"n\":1}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let error = write_new(&out, b"{\"n\":2}", unsupported)
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("E_EXISTS"), "{error}");
        assert_eq!(std::fs::read(&out).unwrap(), b"{\"n\":1}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    /// files-5: a build hash is taken through a symbolic link to the executable.
    #[cfg(unix)]
    #[test]
    fn the_build_hash_follows_a_link_to_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("frc-sim");
        std::fs::write(&exe, b"synthetic executable bytes").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&exe, &link).unwrap();
        assert_eq!(
            build_hash(Ok(link)),
            Some(hash(b"synthetic executable bytes"))
        );
        assert_eq!(build_hash(Ok(dir.path().join("missing"))), None);
    }
}
