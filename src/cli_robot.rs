//! `frc-sim robot`: import and inspect robot CAD, and put it on a robot, from the command line.
//!
//! Each subcommand is one variant here and one arm in `run`; main.rs only forwards. Onshape keys
//! are read from the environment and go nowhere but to Onshape: they are never an argument, which
//! other users of the computer could see, and never printed.
use anyhow::{bail, ensure, Context, Result};
use clap::{Args, Subcommand};
use frc_sim::{
    cad::{derive, import, links, onshape, Assembly, Definition, Derived, MassFrom, Setup},
    model::Season,
    package::{load, save},
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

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
    /// Show what an imported robot gives the game: collision solids, joints and settings, each
    /// with where it comes from.
    Derive {
        #[command(flatten)]
        cad: Cad,
    },
    /// Write a copy of a season with the imported robot on one of its robots.
    Apply {
        #[command(flatten)]
        cad: Cad,
        /// The season file to start from.
        #[arg(long)]
        definition: PathBuf,
        /// Which robot, counted from 0.
        #[arg(long)]
        slot: usize,
        /// Leave out this setting, as `derive` names it, for example /profile/mass. Repeatable.
        #[arg(long)]
        skip: Vec<String>,
        /// The new season file.
        #[arg(long)]
        out: PathBuf,
    },
}
#[derive(Args)]
pub struct Cad {
    /// The folder `robot import` wrote.
    #[arg(long)]
    cad: PathBuf,
    /// A setup file to use instead of the one saved in the folder.
    #[arg(long)]
    setup: Option<PathBuf>,
}
#[derive(Args)]
pub struct ImportArgs {
    #[command(flatten)]
    source: From,
    /// The new folder to write.
    #[arg(long)]
    out: PathBuf,
    /// With --pack: go ahead when the account can only make public documents. Anyone can open the
    /// document until it is deleted after the import.
    #[arg(long)]
    allow_public: bool,
    /// With --pack: leave the converted document in the Onshape account.
    #[arg(long)]
    keep: bool,
    /// With --pack: the Onshape address the keys belong to, if not cad.onshape.com.
    #[arg(long)]
    host: Option<String>,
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
    /// The address of an Onshape assembly tab. Needs ONSHAPE_ACCESS_KEY and ONSHAPE_SECRET_KEY.
    #[arg(long)]
    onshape: Option<String>,
    /// A SolidWorks Pack and Go zip, converted in your Onshape account; needs the same keys. Mates
    /// are lost on the way.
    #[arg(long)]
    pack: Option<PathBuf>,
}

pub fn run(cmd: RobotCmd) -> Result<Value> {
    Ok(match cmd {
        RobotCmd::Import(args) => import_robot(args)?,
        RobotCmd::Inspect { cad, parts } => {
            let (a, _) = import::open(&cad)?;
            let mut v = summary(&a);
            if parts {
                v["list"] = json!(a.parts);
            }
            v
        }
        RobotCmd::Derive { cad } => json!(derived(&cad)?),
        RobotCmd::Apply {
            cad,
            definition,
            slot,
            skip,
            out,
        } => {
            vacant(&out)?;
            let season: Season = load(&definition)?;
            let d = derived(&cad)?;
            for field in &skip {
                ensure!(
                    d.findings.iter().any(|f| f.field == *field),
                    "E_CLI the CAD does not set {field}. `robot derive` lists what it sets"
                );
            }
            let before = season;
            let season = derive::apply_in(&before, slot, &d, &skip)?;
            place(&out)?;
            save(&out, &season)?;
            let set = d.findings.iter().filter(|f| !skip.contains(&f.field));
            let notes: Vec<_> = derive::moved(&before, &season, slot)
                .into_iter()
                .chain(d.notes.iter().cloned())
                .collect();
            json!({"out": out, "slot": slot, "cad": d.cad.id,
                "set": set.collect::<Vec<_>>(), "skipped": skip, "notes": notes})
        }
    })
}
fn derived(c: &Cad) -> Result<Derived> {
    let (a, saved) = import::open(&c.cad)?;
    let s: Setup = match &c.setup {
        Some(file) => load(file).context("E_SETUP")?,
        None => saved,
    };
    links::check(&a, &s)?;
    derive::derive(&c.cad, &a, &s)
}
/// Asked first, so that nothing long runs for a place that is taken.
fn vacant(out: &Path) -> Result<()> {
    ensure!(
        out.symlink_metadata().is_err(),
        "E_EXISTS {} is already there. Choose another --out",
        out.display()
    );
    Ok(())
}
/// The folder `out` goes in, made when it is missing.
fn place(out: &Path) -> Result<()> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("E_WRITE cannot make {}", parent.display()))?;
    }
    Ok(())
}
fn import_robot(args: ImportArgs) -> Result<Value> {
    let never = false.into();
    let From {
        step,
        bundle,
        onshape,
        pack,
    } = args.source;
    // clap drops a `requires` on something the other sources rule out, so it is checked here.
    ensure!(
        pack.is_some() || !(args.keep || args.allow_public || args.host.is_some()),
        "E_CLI --keep, --allow-public and --host only go with --pack"
    );
    vacant(&args.out)?;
    let tmp = tempfile::tempdir()?;
    if let Some(step) = step {
        return Ok(summary(&written(&step, None, &args.out)?));
    }
    if let Some(zip) = bundle {
        let (step, def) = import::unbundle(&zip, tmp.path())?;
        let a = written(&step, Some(def), &args.out)?;
        return Ok(summary(&a));
    }
    let say = |text: &str| eprintln!("{text}");
    let (client, link) = if let Some(url) = onshape {
        let link = onshape::parse_link(&url)?;
        (onshape::Client::new(&keys()?, &link.host)?, link)
    } else {
        let zip = pack.context("E_CLI choose a source")?;
        let client =
            onshape::Client::new(&keys()?, args.host.as_deref().unwrap_or("cad.onshape.com"))?;
        if !args.keep {
            say("Let this run to its end: it then deletes the document it makes in your Onshape account");
        }
        let link = client.convert_pack(&zip, args.keep, args.allow_public, &say, &never);
        let link = link.inspect_err(|_| used(&client))?;
        (client, link)
    };
    // This also deletes the temporary document, whether or not it works.
    let got = client
        .fetch(&link, tmp.path(), &say, &never)
        .inspect_err(|_| used(&client))?;
    say("Reading the parts. A whole robot takes a few minutes");
    let a = written(&got.step, Some(got.definition), &args.out).inspect_err(|_| used(&client))?;
    let mut v = summary(&a);
    v["onshape"] = json!({"calls": got.calls, "notes": got.notes});
    if args.keep {
        v["onshape"]["document"] = json!(link.url());
    }
    Ok(v)
}
/// `import::import` into a folder that may still have to be made.
fn written(step: &Path, def: Option<Definition>, out: &Path) -> Result<Assembly> {
    place(out)?;
    let say = |text: &str| eprintln!("{text}");
    import::import_saying(step, def, out, &say, &false.into())
}
/// A failed import has used up calls too.
fn used(client: &onshape::Client) {
    eprintln!("Used {} Onshape API calls", client.calls());
}
/// Only from the environment. An error names the variable, never what is in it.
fn keys() -> Result<onshape::Keys> {
    let read = |name: &str| {
        match std::env::var(name) {
        Ok(v) if !v.trim().is_empty() => Ok(v),
        Err(std::env::VarError::NotUnicode(_)) => bail!("E_ONSHAPE_KEYS {name} is not plain text"),
        _ => bail!("E_ONSHAPE_KEYS set ONSHAPE_ACCESS_KEY and ONSHAPE_SECRET_KEY to your Onshape API keys. {name} is not set"),
    }
    };
    Ok(onshape::Keys {
        access: read("ONSHAPE_ACCESS_KEY")?,
        secret: read("ONSHAPE_SECRET_KEY")?,
    })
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
