//! `bench` commands: run a mechanism bench without the app.
use anyhow::{ensure, Context, Result};
use clap::Subcommand;
use frc_sim::bench::{
    cut::{self, Proof},
    materials, report, solve,
    sweep::{self, Knob, Sweep},
    Bench,
};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::atomic::AtomicBool};

#[derive(Subcommand)]
pub enum BenchCmd {
    /// Run a bench file over several seeds and print the report.
    Run {
        #[arg(long)]
        bench: PathBuf,
        /// Seeds: "1-20", "7" or "1-10,42".
        #[arg(long, default_value = "1-20")]
        seeds: String,
        /// Also write what the first seed looks like, one drawn frame every 0.01 s, as JSON.
        #[arg(long)]
        frames: Option<PathBuf>,
        /// Keep the result in the mechanism file, for the cut checklist. Needs --cad, so that
        /// the result is tied to the revision and setup it was run on.
        #[arg(long, requires = "cad")]
        record: bool,
        /// The robot's CAD folder the mechanism was made from.
        #[arg(long)]
        cad: Option<PathBuf>,
        /// With --record: drop the sweeps on file. Without it they stay, and the cut list calls
        /// those of another sketch out of date until they are run again.
        #[arg(long)]
        forget_sweeps: bool,
    },
    /// Try one setting at several values and say where it feeds, stalls or jams, and how much
    /// room the sketch has.
    Sweep {
        /// A bench file, or a mechanism file from `robot bench`.
        #[arg(long)]
        bench: PathBuf,
        /// Id of the roller, belt, wall or pivot.
        #[arg(long)]
        part: String,
        /// What to change: along or up (moves, m), radius (m), volts, ratio, current-limit (A).
        #[arg(long)]
        knob: String,
        /// First and last value, and how many in all (2 to 15).
        #[arg(long, allow_hyphen_values = true)]
        from: f32,
        #[arg(long, allow_hyphen_values = true)]
        to: f32,
        #[arg(long, default_value_t = 7)]
        steps: usize,
        #[arg(long, default_value = "1-10")]
        seeds: String,
        /// Keep the sweep in the mechanism file, for the cut checklist. Needs --cad.
        #[arg(long, requires = "cad")]
        record: bool,
        /// The robot's CAD folder the mechanism was made from.
        #[arg(long)]
        cad: Option<PathBuf>,
    },
    /// List the game pieces the bench knows, with their ids.
    Pieces,
    /// Write the starting mechanisms as bench files.
    Examples {
        /// Folder to write into. It is made if it does not exist; files are not overwritten.
        #[arg(long)]
        out: PathBuf,
    },
}

pub fn run(cmd: BenchCmd, ranges: impl Fn(&str) -> Result<Vec<u32>>) -> Result<Value> {
    match cmd {
        BenchCmd::Run {
            bench,
            seeds,
            frames,
            record,
            cad,
            forget_sweeps,
        } => {
            let (b, proof) = read(&bench)?;
            let seeds = ranges(&seeds)?;
            let started = std::time::Instant::now();
            let report = report::run(&b, &seeds, &AtomicBool::new(false), &|_| {})?;
            let seconds = started.elapsed().as_secs_f64();
            if let Some(out) = frames {
                let mut r = solve::Run::new(&b, seeds[0])?;
                let mut list = vec![r.frame()];
                while !r.done() {
                    r.step();
                    list.push(r.frame());
                }
                let all = json!({"seed": seeds[0], "shape": r.shape(), "frames": list});
                std::fs::write(&out, serde_json::to_vec(&all)?)
                    .with_context(|| format!("E_BENCH_FILE cannot write {}", out.display()))?;
            }
            if record {
                let mut p = proof
                    .context("E_BENCH_FILE --record needs a mechanism file from `robot bench`")?;
                p.stamp = Some(stamped(&p, cad.as_deref(), report.trials)?);
                p.report = Some(report::Report {
                    runs: vec![],
                    ..report.clone()
                });
                if forget_sweeps {
                    p.sweeps.clear();
                }
                frc_sim::package::save(&bench, &p)?;
            }
            Ok(json!({"report": report, "seconds": seconds}))
        }
        BenchCmd::Sweep {
            bench,
            part,
            knob,
            from,
            to,
            steps,
            seeds,
            record,
            cad,
        } => {
            let (b, proof) = read(&bench)?;
            let knob = match knob.to_lowercase().replace('_', "-").as_str() {
                "along" => Knob::Along,
                "up" => Knob::Up,
                "radius" => Knob::Radius,
                "volts" => Knob::Volts,
                "ratio" => Knob::Ratio,
                "current-limit" => Knob::CurrentLimit,
                other => anyhow::bail!("E_SWEEP {other} is not a setting. Use along, up, radius, volts, ratio or current-limit"),
            };
            ensure!(from < to, "E_SWEEP --from must be less than --to");
            let s = Sweep {
                part,
                knob,
                values: sweep::spaced(from, to, steps),
            };
            let mut out = sweep::run(&b, &s, &ranges(&seeds)?, &AtomicBool::new(false), &|_| {})?;
            if record {
                let mut p = proof
                    .context("E_BENCH_FILE --record needs a mechanism file from `robot bench`")?;
                out.stamp = Some(stamped(&p, cad.as_deref(), out.trials)?);
                p.sweeps
                    .retain(|w| (w.sweep.part.as_str(), w.sweep.knob) != (s.part.as_str(), s.knob));
                p.sweeps.push(out.clone());
                frc_sim::package::save(&bench, &p)?;
            }
            Ok(json!(out))
        }
        BenchCmd::Pieces => Ok(json!(materials::pieces()
            .iter()
            .map(|p| json!({"id": p.id, "season": p.season, "name": p.piece.name}))
            .collect::<Vec<_>>())),
        BenchCmd::Examples { out } => {
            std::fs::create_dir_all(&out)
                .with_context(|| format!("E_BENCH_FILE cannot make {}", out.display()))?;
            let list: Vec<(PathBuf, Bench)> = materials::examples()
                .into_iter()
                .map(|b| (out.join(format!("{}.json", slug(&b.name))), b))
                .collect();
            for (path, _) in &list {
                ensure!(
                    !path.exists(),
                    "E_BENCH_FILE {} is already there; choose another folder",
                    path.display()
                );
            }
            for (path, b) in &list {
                std::fs::write(path, serde_json::to_string_pretty(b)? + "\n")
                    .with_context(|| format!("E_BENCH_FILE cannot write {}", path.display()))?;
            }
            Ok(json!({"written": list.iter().map(|l| &l.0).collect::<Vec<_>>()}))
        }
    }
}
/// What a result of this mechanism is tied to: its sketch, and the revision and setup in `cad`.
fn stamped(p: &Proof, cad: Option<&std::path::Path>, tries: u32) -> Result<cut::Stamp> {
    let dir = cad.context("E_BENCH_FILE --record needs --cad")?;
    let (a, s) = frc_sim::cad::import::open(dir)?;
    let o = (p.origin.as_ref()).context("E_BENCH_FILE this mechanism was not made from CAD")?;
    ensure!(
        o.cad == a.id,
        "E_BENCH_FILE this mechanism was made from another robot or revision than {}. Use `robot follow` to bring it over",
        dir.display()
    );
    let c = cut::Cad { dir, a: &a, s: &s };
    Ok(cut::stamp(&p.bench, Some(o), Some(c), tries))
}
/// A bench file, or a mechanism file (a bench with where it came from and its tests).
fn read(file: &std::path::Path) -> Result<(Bench, Option<Proof>)> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("E_BENCH_FILE cannot read {}", file.display()))?;
    if let Ok(p) = serde_json::from_str::<Proof>(&text) {
        return Ok((p.bench.clone(), Some(p)));
    }
    let b: Bench = serde_json::from_str(&text)
        .with_context(|| format!("E_BENCH_FILE {} is not a bench file", file.display()))?;
    Ok((b, None))
}
fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
