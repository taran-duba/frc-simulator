//! `bench` commands: run a mechanism bench without the app.
use anyhow::{ensure, Context, Result};
use clap::Subcommand;
use frc_sim::bench::{materials, report, solve, Bench};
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
    },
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
        } => {
            let text = std::fs::read_to_string(&bench)
                .with_context(|| format!("E_BENCH_FILE cannot read {}", bench.display()))?;
            let b: Bench = serde_json::from_str(&text)
                .with_context(|| format!("E_BENCH_FILE {} is not a bench file", bench.display()))?;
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
            Ok(json!({"report": report, "seconds": seconds}))
        }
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
fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
