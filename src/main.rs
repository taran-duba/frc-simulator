use anyhow::{ensure, Result};
use clap::{Args, Parser, Subcommand};
use frc_sim::{model::Season, package::*, sim::*};
use serde_json::json;
use std::{path::PathBuf, time::Instant};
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
    },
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
                ensure!(!file.exists(), "E_EXISTS");
                save(&file, &game.ledger)?
            }
            json!({"rules":end.rules,"coverage":game.season.coverage,"seed":seed,"config":config,"ledger":hash(&serde_json::to_vec(&game.ledger)?),"events":end.events,"score":end.score,"entries":end.entries,"tick":end.tick,"robots":end.robots.len(),"pieces":end.pieces.len(),"seconds":elapsed,"p50_us":times[times.len()/2],"p99_us":times[times.len()*99/100],"overruns":times.iter().filter(|&&n|n>10000).count(),"completed":end.done})
        }
    };
    println!("{}", serde_json::to_string_pretty(&reply)?);
    Ok(())
}
