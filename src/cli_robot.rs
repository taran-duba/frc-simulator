//! `frc-sim robot`: import and inspect robot CAD, and put it on a robot, from the command line.
//!
//! Each subcommand is one variant here and one arm in `run`; main.rs only forwards. Onshape keys
//! are read from the environment and go nowhere but to Onshape: they are never an argument, which
//! other users of the computer could see, and never printed.
use anyhow::{bail, ensure, Context, Result};
use clap::{Args, Subcommand};
use frc_sim::{
    bench::{cut, from_cad, materials},
    cad::{
        derive, import, links, onshape, parts, revise, team, Assembly, Definition, Derived,
        MassFrom, Setup,
    },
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
    /// Apply your team's own parts catalog (CSV or JSON) to an imported robot and save the result
    /// in its setup. Masses and choices you set by hand are kept.
    Team {
        /// The folder `robot import` wrote.
        #[arg(long)]
        cad: PathBuf,
        /// The team catalog file. `robot catalog-template` writes an empty one.
        #[arg(long)]
        catalog: PathBuf,
    },
    /// Print an empty team catalog (CSV) with what each column means.
    CatalogTemplate,
    /// List the parts whose mass is still a guess, heaviest first, as a team catalog to fill in.
    Unknown {
        #[arg(long)]
        cad: PathBuf,
        /// Write the list here as CSV instead of printing a summary.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Search the built-in parts catalog. The id is what goes in the `catalog` column of a team
    /// catalog.
    Parts {
        /// Words to look for, for example: kraken x60.
        words: Vec<String>,
        /// Only this kind, for example Motor or Wheel.
        #[arg(long)]
        kind: Option<String>,
    },
    /// Carry the setup of an earlier import over to a later revision of the same robot, and say
    /// what was kept, what changed, what is new and what was lost.
    Revise {
        /// The folder of the earlier import, with its setup.
        #[arg(long)]
        from: PathBuf,
        /// The folder of the new import. Its setup is replaced.
        #[arg(long)]
        cad: PathBuf,
        /// The team's parts catalog, so that part numbers new in this revision are known while
        /// the joints are worked out. Apply it afterwards with `robot team` as well.
        #[arg(long)]
        team: Option<PathBuf>,
    },
    /// Make a mechanism bench from parts of an imported robot, as the Prototype page does.
    Bench {
        #[arg(long)]
        cad: PathBuf,
        /// Parts whose name or subassembly contains one of these words. Repeatable.
        #[arg(long, required = true)]
        parts: Vec<String>,
        /// The game piece: an id from `bench pieces`, or with --season the id of one of that
        /// game's own pieces (left out: its first).
        #[arg(long)]
        piece: Option<String>,
        /// A season file. The mechanism is then tried with that game's own piece.
        #[arg(long)]
        season: Option<PathBuf>,
        /// The mechanism file to write: the bench, and where it came from.
        #[arg(long)]
        out: PathBuf,
    },
    /// Bring a mechanism file made from an earlier revision up to a later one.
    Follow {
        /// The mechanism file `robot bench` or the app wrote.
        #[arg(long)]
        mechanism: PathBuf,
        /// The folder of the later revision, after `robot revise`.
        #[arg(long)]
        cad: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// The list for the cut: what was tested on this revision, what passed, what to change in CAD
    /// and what is still a guess. Exit code 0 either way; `ready` says whether it is.
    Checklist {
        #[arg(long)]
        cad: PathBuf,
        /// Mechanism files with their tests. Repeatable.
        #[arg(long)]
        mechanism: Vec<PathBuf>,
        /// Also write the list as plain text to print.
        #[arg(long)]
        text: Option<PathBuf>,
        /// The season the robot is for. A mechanism tested with a piece that is not one of its
        /// pieces is then not counted.
        #[arg(long)]
        game: Option<PathBuf>,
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
    /// The folder of an earlier import of the same robot. Its setup is carried over to this one.
    #[arg(long)]
    revises: Option<PathBuf>,
    /// Your team's parts catalog (CSV or JSON), applied to the new import.
    #[arg(long)]
    team: Option<PathBuf>,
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
        RobotCmd::Import(args) => {
            let (out, revises, catalog) =
                (args.out.clone(), args.revises.clone(), args.team.clone());
            // Read first: a mistake in the catalog should not cost a long import.
            let catalog = catalog.map(|f| team_file(&f)).transpose()?;
            if let Some(old) = &revises {
                import::open(old)
                    .context("E_REVISION the folder given with --revises does not open")?;
            }
            let mut v = import_robot(args)?;
            if let Some(old) = &revises {
                let carried = revise::adopt_with(old, &out, catalog.as_ref())?;
                v["revision"] =
                    json!({"summary": revise::summary(&carried), "clean": carried.clean()});
            }
            if let Some(t) = &catalog {
                v["team"] = json!(with_team(&out, t, revises.is_none())?);
            }
            v
        }
        RobotCmd::Team { cad, catalog } => {
            let t = team_file(&catalog)?;
            let fresh = !cad.join("setup.json").exists();
            let mut v = json!(with_team(&cad, &t, fresh)?);
            // Comment lines that look like rows, so a part whose name starts with # is not lost.
            v["skipped"] = json!(t.skipped);
            v
        }
        RobotCmd::CatalogTemplate => {
            print!("{}", team::template());
            Value::Null
        }
        RobotCmd::Unknown { cad, out } => {
            let (a, s) = import::open(&cad)?;
            let list = team::unknown(&a, &s);
            let (kg, parts) = team::guessed(&a, &s);
            if let Some(out) = &out {
                vacant(out)?;
                place(out)?;
                std::fs::write(out, team::unknown_csv(&list, &a.source.name))
                    .with_context(|| format!("E_WRITE cannot write {}", out.display()))?;
            }
            json!({"guessed_kg": kg, "parts": parts, "rows": list.len(), "out": out,
                "heaviest": list.iter().take(10).collect::<Vec<_>>()})
        }
        RobotCmd::Parts { words, kind } => {
            let found = parts::search(&words.join(" "), kind.as_deref(), 20);
            json!(found
                .iter()
                .map(|e| json!({"id": e.id, "kind": e.kind, "label": e.label, "vendor": e.vendor, "mass_kg": e.mass}))
                .collect::<Vec<_>>())
        }
        RobotCmd::Revise { from, cad, team } => {
            let catalog = team.map(|f| team_file(&f)).transpose()?;
            let carried = revise::adopt_with(&from, &cad, catalog.as_ref())?;
            json!({"summary": revise::summary(&carried), "clean": carried.clean(), "record": carried})
        }
        RobotCmd::Bench {
            cad,
            parts,
            piece,
            season,
            out,
        } => {
            vacant(&out)?;
            let (a, s) = import::open(&cad)?;
            let of_game = match &season {
                Some(file) => Some(materials::of_season(&load::<Season>(file)?)),
                None => None,
            };
            let all: Vec<&materials::PiecePreset> = match &of_game {
                Some(list) => list.iter().collect(),
                None => materials::pieces().iter().collect(),
            };
            // A game's piece goes by its own id, a piece on file by its preset id.
            let named = |p: &materials::PiecePreset| {
                p.id.strip_prefix("game:").unwrap_or(&p.id).to_string()
            };
            let preset = match &piece {
                None if of_game.is_some() => all.first().copied(),
                None => None,
                Some(id) => all.iter().copied().find(|p| named(p) == *id || p.id == *id),
            }
            .with_context(|| {
                format!(
                    "E_CLI choose a piece with --piece. Pieces: {}",
                    all.iter().map(|p| named(p)).collect::<Vec<_>>().join(", ")
                )
            })?;
            let chosen: Vec<u32> = (a.parts.iter())
                .filter(|p| {
                    let path = p.path.join("/").to_lowercase();
                    parts.iter().any(|w| path.contains(&w.to_lowercase()))
                })
                .map(|p| p.id)
                .collect();
            ensure!(
                !chosen.is_empty(),
                "E_CLI no part of this robot has {} in its name or subassembly",
                parts.join(" or ")
            );
            let (bench, notes) = from_cad::bench(&cad, &a, &s, &chosen, &preset.piece)?;
            let proof = cut::Proof {
                bench: bench.clone(),
                origin: Some(cut::Origin::new(
                    &a,
                    &s,
                    chosen.clone(),
                    bench,
                    notes.clone(),
                )),
                report: None,
                stamp: None,
                sweeps: vec![],
            };
            place(&out)?;
            save(&out, &proof)?;
            json!({"out": out, "parts": chosen.len(), "rollers": proof.bench.rollers.len(),
                "belts": proof.bench.belts.len(), "walls": proof.bench.walls.len(), "notes": notes})
        }
        RobotCmd::Follow {
            mechanism,
            cad,
            out,
        } => {
            vacant(&out)?;
            let proof: cut::Proof =
                load(&mechanism).context("E_CLI this is not a mechanism file")?;
            let (a, s) = import::open(&cad)?;
            let carried = revise::record(&cad)
                .context("E_FOLLOW this folder is not a revision of another import. Run `robot revise` first")?;
            let c = cut::Cad {
                dir: &cad,
                a: &a,
                s: &s,
            };
            let f = cut::follow(&proof, &carried, c)?;
            place(&out)?;
            save(&out, &f.proof)?;
            json!({"out": out, "unchanged": f.unchanged, "notes": f.notes})
        }
        RobotCmd::Checklist {
            cad,
            mechanism,
            text,
            game,
        } => {
            let (a, s) = import::open(&cad)?;
            let proofs = (mechanism.iter())
                .map(|f| {
                    load::<cut::Proof>(f)
                        .with_context(|| format!("E_CLI {} is not a mechanism file", f.display()))
                })
                .collect::<Result<Vec<_>>>()?;
            let error = links::check(&a, &s)
                .and_then(|()| derive::derive(&cad, &a, &s).map(|_| ()))
                .err()
                .map(|e| format!("{e:#}"));
            let carried = revise::record(&cad);
            let ancestors = revise::ancestors(&s);
            let pieces: Option<Vec<frc_sim::bench::BenchPiece>> = match &game {
                Some(file) => Some(
                    (materials::of_season(&load::<Season>(file)?).into_iter())
                        .map(|p| p.piece)
                        .collect(),
                ),
                None => None,
            };
            let mut list = cut::checklist(
                cut::Cad {
                    dir: &cad,
                    a: &a,
                    s: &s,
                },
                &proofs,
                &cut::Context {
                    setup_error: error.as_deref(),
                    carried: carried.as_ref(),
                    ancestors: &ancestors,
                    game: pieces.as_deref(),
                },
            );
            // What applying this CAD would set for the battery and motors, guesses named.
            if let Ok(d) = derive::derive(&cad, &a, &s) {
                if let Some(f) = d.findings.iter().find(|f| f.field == "/power") {
                    let guessed: Vec<String> =
                        serde_json::from_value(f.value["guessed"].clone()).unwrap_or_default();
                    list.items.push(cut::power_item("", Some(&guessed)));
                }
            }
            list.settle();
            if let Some(file) = &text {
                place(file)?;
                std::fs::write(file, cut::text(&list))
                    .with_context(|| format!("E_WRITE cannot write {}", file.display()))?;
            }
            json!(list)
        }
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
fn team_file(file: &Path) -> Result<team::TeamCatalog> {
    let bytes = frc_sim::package::read(file, team::BYTES)
        .with_context(|| format!("E_TEAM cannot read {}", file.display()))?;
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    team::TeamCatalog::read(&bytes, &name)
}
/// Applies a team catalog to the robot in `dir` and saves its setup. A robot nobody has set up
/// yet gets its joints suggested with the catalog in view.
fn with_team(dir: &Path, t: &team::TeamCatalog, fresh: bool) -> Result<team::Applied> {
    let (a, s) = import::open(dir)?;
    let (setup, done) = if fresh {
        team::suggest(t, &a)?
    } else {
        team::apply(t, &a, &s)?
    };
    links::check(&a, &setup)?;
    import::save_setup(dir, &setup)?;
    Ok(done)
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
