//! `frc-sim robot`: import and inspect robot CAD from the command line.
//!
//! Each subcommand is one variant here and one arm in `run`; main.rs only forwards. Applying CAD
//! to a season and the Onshape sources belong here too.
use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use frc_sim::cad::{import, Assembly, MassFrom};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum RobotCmd {
    /// Import robot CAD into a new folder that `inspect` and the app can open.
    Import(ImportArgs),
    /// Check an imported robot and summarize it: masses, bounds, mates and import notes.
    Inspect {
        /// The folder `robot import` wrote.
        #[arg(long)]
        cad: PathBuf,
        /// List every part.
        #[arg(long)]
        parts: bool,
    },
}
#[derive(Args)]
pub struct ImportArgs {
    #[command(flatten)]
    source: From,
    /// The new folder to write.
    #[arg(long)]
    out: PathBuf,
}
/// Where the robot comes from, exactly one. A new source is a field here and an arm in
/// `import_robot`.
#[derive(Args)]
#[group(required = true, multiple = false)]
struct From {
    /// A STEP assembly (.step or .stp): geometry, names and colors, without mates.
    #[arg(long)]
    step: Option<PathBuf>,
    /// A .fieldlab-robot file from the SolidWorks exporter: the same plus mates and masses.
    #[arg(long)]
    bundle: Option<PathBuf>,
}

pub fn run(cmd: RobotCmd) -> Result<Value> {
    Ok(match cmd {
        RobotCmd::Import(args) => summary(&import_robot(args)?),
        RobotCmd::Inspect { cad, parts } => {
            let (a, _) = import::open(&cad)?;
            let mut v = summary(&a);
            if parts {
                v["list"] = json!(a.parts);
            }
            v
        }
    })
}
fn import_robot(args: ImportArgs) -> Result<Assembly> {
    let never = false.into();
    if let Some(zip) = args.source.bundle {
        let tmp = tempfile::tempdir()?;
        let (step, def) = import::unbundle(&zip, tmp.path())?;
        return import::import(&step, Some(def), &args.out, &never);
    }
    let step = args.source.step.context("E_CLI choose a source")?;
    import::import(&step, None, &args.out, &never)
}
fn summary(a: &Assembly) -> Value {
    let total: f64 = a.parts.iter().map(|p| f64::from(p.mass)).sum();
    let com = [0, 1, 2].map(|k| {
        let moment = |p: &frc_sim::cad::Part| f64::from(p.mass) * f64::from(p.com[k]);
        a.parts.iter().map(moment).sum::<f64>() / total
    });
    // Adding to 0 keeps an empty sum from printing as -0.
    let by = |from: MassFrom| {
        let of: Vec<_> = a.parts.iter().filter(|p| p.mass_from == from).collect();
        json!({"parts":of.len(), "kg":of.iter().fold(0., |sum, p| sum + f64::from(p.mass))})
    };
    json!({
        "id": a.id,
        "source": a.source,
        "parts": a.parts.len(),
        "described": a.parts.iter().filter(|p| p.component.is_some()).count(),
        "recognized": a.parts.iter().filter(|p| p.catalog.is_some()).count(),
        "mates": a.mates.len(),
        "relations": a.relations.len(),
        "triangles": a.triangles,
        "bounds": a.bounds,
        "mass": {
            "kg": total,
            "com": (total > 0.).then_some(com),
            "cad": by(MassFrom::Cad),
            "catalog": by(MassFrom::Catalog),
            "material": by(MassFrom::Material),
            "assumed": by(MassFrom::Assumed),
        },
        "notes": a.notes,
    })
}
