//! Imported robot CAD: the folders under `robots` in the user's library, their setup, and putting
//! one on a robot of the open game. An id or name from the UI is checked before it is part of a
//! path.
use super::*;
use frc_sim::{
    bench::{cut, from_cad, BenchPiece},
    cad::{
        derive, import, links, onshape, parts, revise, team, team::TeamCatalog, Assembly, Derived,
        Setup,
    },
};
use std::path::Path;

/// Longest a killed import's temporary folder stays, s.
const STALE: u64 = 24 * 3600;
/// Most catalog parts one search returns.
const FOUND: usize = 200;

/// What the running import is doing.
static PROGRESS: Mutex<String> = Mutex::new(String::new());
fn say(text: &str) {
    text.clone_into(&mut PROGRESS.lock().unwrap_or_else(|e| e.into_inner()));
}

/// Import ids are the first 16 hex digits of a hash.
pub(super) fn valid(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
pub(super) fn library() -> Result<PathBuf> {
    let path = home()?.join("robots");
    fs::create_dir_all(&path)?;
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "Expected a local robots folder"
    );
    Ok(path)
}
pub(super) fn folder(id: &str) -> Result<PathBuf> {
    ensure!(valid(id), "E_CAD choose an imported robot");
    let path = library()?.join(id);
    ensure!(
        path.symlink_metadata().is_ok_and(|m| m.is_dir()),
        "E_CAD that robot is not here any more. Import it again"
    );
    Ok(path)
}
fn named(data: &Value) -> Result<PathBuf> {
    folder(
        data["id"]
            .as_str()
            .context("E_CAD choose an imported robot")?,
    )
}
fn field<T: serde::de::DeserializeOwned>(data: &Value, name: &str) -> Result<T> {
    serde_json::from_value(data[name].clone()).with_context(|| format!("Invalid {name}"))
}

/// Whether a file of this opens again: small enough, and without numbers beyond single precision,
/// which JSON writes as null. One that does not would lock the user out of what it belongs to.
pub(super) fn reads_back<T: serde::Serialize + serde::de::DeserializeOwned>(v: &T) -> Result<bool> {
    let text = serde_json::to_vec_pretty(v)?;
    Ok(text.len() as u64 <= LIMIT
        && serde_json::from_slice::<T>(&text).is_ok_and(|again| json!(again) == json!(v)))
}

fn seconds(path: &Path) -> Option<u64> {
    let t = path.symlink_metadata().ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
}
/// Every robot that opens, newest first. One damaged folder must not hide the rest.
fn list() -> Result<Value> {
    let mut all: Vec<(u64, Value)> = fs::read_dir(library()?)?
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().into_string().ok().filter(|n| valid(n))?;
            let dir = folder(&id).ok()?;
            let (a, s) = import::open(&dir)
                .map_err(|e| eprintln!("Robot CAD {id} skipped: {e:#}"))
                .ok()
                .filter(|(a, _)| a.id == id)?;
            let mass = s.weighed.unwrap_or_else(|| {
                (a.parts.iter())
                    .filter_map(|p| match s.parts.iter().find(|q| q.part == p.id) {
                        Some(q) if q.ignored => None,
                        q => Some(q.and_then(|q| q.mass).unwrap_or(p.mass)),
                    })
                    .sum()
            });
            let at = seconds(&dir.join("manifest.json"))?;
            Some((
                at,
                json!({"id": id, "name": a.source.name, "kind": a.source.kind,
                    "parts": a.parts.len(), "mass": mass, "imported": experiment::stamp(Duration::from_secs(at))}),
            ))
        })
        .collect();
    all.sort_by(|(a, x), (b, y)| (b, x["id"].as_str()).cmp(&(a, y["id"].as_str())));
    Ok(all.into_iter().map(|(_, v)| v).collect())
}

fn read(dir: &Path) -> Result<(Assembly, Setup)> {
    import::open(dir).context("This imported robot cannot be opened. Remove it and import it again")
}
fn derived(dir: &Path, a: &Assembly, s: &Setup) -> Result<Derived> {
    links::check(a, s)?;
    derive::derive(dir, a, s)
}
/// `derived`, with `error` when the setup still needs work.
fn outcome(dir: &Path, a: &Assembly, s: &Setup) -> Value {
    match derived(dir, a, s) {
        Ok(d) => json!({ "derived": d }),
        Err(e) => json!({"derived": null, "error": format!("{e:#}")}),
    }
}

// ---- the team's own parts catalog

/// The team catalog as it was last loaded, checked. A copy in the app's own folder, so the file
/// the user chose can move or change without the app noticing halfway.
fn team_file() -> Result<PathBuf> {
    Ok(home()?.join("team-parts.json"))
}
pub(super) fn team_catalog() -> Result<Option<TeamCatalog>> {
    let file = team_file()?;
    if file.symlink_metadata().is_err() {
        return Ok(None);
    }
    let t: TeamCatalog = load(&file)
        .context("E_TEAM the saved team catalog does not read any more. Load your file again")?;
    t.check()?;
    Ok(Some(t))
}
fn team_status() -> Result<Value> {
    Ok(match team_catalog()? {
        Some(t) => json!({"name": t.name, "rows": t.parts.len(), "skipped": t.skipped}),
        None => Value::Null,
    })
}
/// Applies the loaded team catalog to one robot and saves its setup.
fn team_apply(dir: &Path, fresh: bool) -> Result<Option<team::Applied>> {
    let Some(t) = team_catalog()? else {
        return Ok(None);
    };
    let (a, s) = read(dir)?;
    let (setup, done) = if fresh {
        team::suggest(&t, &a)?
    } else {
        team::apply(&t, &a, &s)?
    };
    links::check(&a, &setup)?;
    import::save_setup(dir, &setup)?;
    Ok(Some(done))
}
/// Robots here that share at least half their parts with `a`, most alike first. Only a hint: the
/// user decides whether one of them is the revision before.
fn earlier(a: &Assembly) -> Vec<Value> {
    let Ok(lib) = library() else { return vec![] };
    let mut found: Vec<(f32, Value)> = fs::read_dir(lib)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().into_string().ok().filter(|n| valid(n))?;
            if id == a.id {
                return None;
            }
            let (old, _) = import::open(&folder(&id).ok()?).ok()?;
            let same = revise::pair(&old, a).iter().flatten().count();
            let share = same as f32 / a.parts.len().max(old.parts.len()) as f32;
            (share >= 0.5 && same >= 3).then(|| {
                (
                    share,
                    json!({"id": id, "name": old.source.name, "share": share}),
                )
            })
        })
        .collect();
    found.sort_by(|x, y| y.0.total_cmp(&x.0));
    found.into_iter().take(3).map(|x| x.1).collect()
}
/// In the folder of a robot from its import until its setup is first saved by the user. The team
/// catalog may have written a setup meanwhile, so the setup file alone does not say.
const UNTOUCHED: &str = "untouched";
/// Everything `cad_open` returns.
fn opened(dir: &Path) -> Result<Value> {
    let (a, s) = read(dir)?;
    let mut out = outcome(dir, &a, &s);
    out["revision"] = json!(revise::record(dir));
    // A robot nobody has touched yet may be the next revision of one that is set up.
    if dir.join(UNTOUCHED).exists() && s.revises.is_none() {
        out["earlier"] = json!(earlier(&a));
    }
    out["assembly"] = json!(a);
    out["setup"] = json!(s);
    Ok(out)
}
/// Every saved mechanism with its history, for the cut list.
fn checklist(shared: &Shared, dir: &Path) -> Result<Value> {
    let (a, s) = read(dir)?;
    let error = derived(dir, &a, &s).err().map(|e| format!("{e:#}"));
    let proofs = bench::proofs()?;
    let season = shared.lock().unwrap().game.season.clone();
    let carried = revise::record(dir);
    let ancestors = revise::ancestors(&s);
    let pieces: Vec<BenchPiece> = (frc_sim::bench::materials::of_season(&season).into_iter())
        .map(|p| p.piece)
        .collect();
    let mut list = cut::checklist(
        cut::Cad { dir, a: &a, s: &s },
        &proofs,
        &cut::Context {
            setup_error: error.as_deref(),
            carried: carried.as_ref(),
            ancestors: &ancestors,
            game: Some(&pieces),
        },
    );
    // Which robots of the open game drive this revision, and which an earlier one.
    let on: Vec<&str> = (season.robots.iter())
        .filter(|r| r.cad.as_ref().is_some_and(|c| c.id == a.id))
        .map(|r| r.id.as_str())
        .collect();
    let earlier: Vec<&str> = (season.robots.iter())
        .filter(|r| (r.cad.as_ref()).is_some_and(|c| ancestors.iter().any(|o| o.0 == c.id)))
        .map(|r| r.id.as_str())
        .collect();
    // The battery and motors of each robot that drives this revision, guesses named.
    for r in season.robots.iter().filter(|r| on.contains(&r.id.as_str())) {
        let guessed = frc_sim::power::Power::of(r).map(|p| p.guessed.as_slice());
        list.items.push(cut::power_item(&r.id, guessed));
    }
    let item = |state, title: String, lines: Vec<String>| cut::Item {
        state,
        title,
        lines,
    };
    if !earlier.is_empty() {
        list.items.push(item(
            cut::State::Open,
            format!("{} still drives an earlier revision", earlier.join(" and ")),
            vec!["Put this revision on it in step 3, so the drive team practices on what will be cut.".into()],
        ));
    } else if on.is_empty() {
        list.items.push(item(
            cut::State::Note,
            "This revision is not on a robot of the open game".into(),
            vec!["Put it on a robot in step 3 to drive it before it is built.".into()],
        ));
    } else {
        list.items.push(item(
            cut::State::Done,
            format!("{} drives this revision in {}", on.join(" and "), season.id),
            vec![],
        ));
    }
    list.settle();
    Ok(json!({"list": list, "text": cut::text(&list)}))
}

/// Swaps the season of the open project and resets, like applying an edited one.
pub(super) fn swap(
    shared: &Shared,
    change: impl FnOnce(&Season) -> Result<Season>,
) -> Result<Value> {
    let mut s = shared.lock().unwrap();
    ensure!(!s.running, "Pause first");
    let mut p = s.project();
    p.season = change(&p.season)?;
    let tags = s.tags.clone();
    s.reset(p, tags)?;
    info(&s)
}

/// Catalog parts that match, best first.
fn search(query: &str, kind: Option<&str>, limit: usize) -> Value {
    (parts::search(query, kind, limit).into_iter())
        .map(|e| {
            let mut v = json!({"id": e.id, "kind": e.kind, "vendor": e.vendor, "label": e.label,
                "basis": e.basis, "source": e.source});
            if let Some(m) = e.mass {
                v["mass"] = json!(m);
            }
            if let Some(n) = &e.note {
                v["note"] = json!(n);
            }
            v
        })
        .collect()
}

pub(super) fn operation(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    Ok(match op {
        "cad_list" => list()?,
        "cad_open" => opened(&named(&data)?)?,
        "cad_team" => team_status()?,
        "cad_team_load" => {
            let file = match data["paths"].as_array().and_then(|p| p.first()) {
                Some(p) => PathBuf::from(p.as_str().context("Invalid path")?),
                None => project_path("team-parts.csv", || {
                    select("Team parts catalog", &["csv", "json", "txt"])
                })?,
            };
            let bytes = frc_sim::package::read(&file, team::BYTES)
                .context("E_TEAM the file could not be read")?;
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            let t = TeamCatalog::read(&bytes, &name)?;
            ensure!(
                !t.parts.is_empty(),
                "E_TEAM the file has no rows yet. Fill in at least one part"
            );
            save(&team_file()?, &t)?;
            team_status()?
        }
        "cad_team_forget" => {
            let file = team_file()?;
            if file.symlink_metadata().is_ok() {
                fs::remove_file(file)?;
            }
            Value::Null
        }
        "cad_team_template" => {
            let dest = project_path("team-template.csv", || {
                rfd::FileDialog::new()
                    .set_title("Save an empty team catalog")
                    .set_file_name("team-parts.csv")
                    .save_file()
                    .context("Cancelled")
            })?;
            fs::write(&dest, team::template())?;
            json!(dest.file_name().unwrap_or_default().to_string_lossy())
        }
        "cad_team_apply" => {
            let dir = named(&data)?;
            let done = team_apply(&dir, false)?.context("E_TEAM load your team catalog first")?;
            let mut out = opened(&dir)?;
            out["applied"] = json!(done);
            out
        }
        "cad_unknown" => {
            let (a, s) = read(&named(&data)?)?;
            let list = team::unknown(&a, &s);
            if data["save"] == true {
                let dest = project_path("unknown-parts.csv", || {
                    rfd::FileDialog::new()
                        .set_title("Save the parts without a mass")
                        .set_file_name(format!(
                            "{} unknown parts.csv",
                            a.source.name.replace(['/', '\\', ':'], " ")
                        ))
                        .save_file()
                        .context("Cancelled")
                })?;
                fs::write(&dest, team::unknown_csv(&list, &a.source.name))?;
                return Ok(
                    json!({"saved": dest.file_name().unwrap_or_default().to_string_lossy(), "rows": list.len()}),
                );
            }
            let (kg, parts) = team::guessed(&a, &s);
            json!({"rows": list.len(), "guessed": kg, "parts": parts})
        }
        "cad_materials" => (parts::catalog().materials.iter())
            .map(|m| json!({"label": m.label, "density": m.density}))
            .collect(),
        "cad_revise" => {
            let dir = named(&data)?;
            let from = folder(
                data["from"]
                    .as_str()
                    .context("E_CAD choose the earlier import")?,
            )?;
            revise::adopt_with(&from, &dir, team_catalog()?.as_ref())?;
            let _ = fs::remove_file(dir.join(UNTOUCHED));
            // New and changed parts may be in the team's catalog too.
            team_apply(&dir, false)?;
            opened(&dir)?
        }
        "cad_checklist" => checklist(shared, &named(&data)?)?,
        "cad_checklist_save" => {
            let dir = named(&data)?;
            let v = checklist(shared, &dir)?;
            let dest = project_path("cut-checklist.txt", || {
                rfd::FileDialog::new()
                    .set_title("Save the list for the cut")
                    .set_file_name("cut-checklist.txt")
                    .save_file()
                    .context("Cancelled")
            })?;
            fs::write(&dest, v["text"].as_str().unwrap_or_default())?;
            json!(dest.file_name().unwrap_or_default().to_string_lossy())
        }
        "cad_exporter" => exporter()?,
        "cad_exporter_numbers" => {
            let list = checked_numbers(&field::<Vec<String>>(&data, "numbers")?)?;
            save(&numbers_file()?, &list)?;
            exporter()?
        }
        "cad_exporter_save" => {
            let from = exporter_file().context("E_EXPORTER this copy of the app does not carry the SolidWorks exporter. Download fieldlab-solidworks.exe from the release page")?;
            let dest = project_path("fieldlab-solidworks.exe", || {
                rfd::FileDialog::new()
                    .set_title(
                        "Save the SolidWorks exporter, for the Windows PC that has SolidWorks",
                    )
                    .set_file_name("fieldlab-solidworks.exe")
                    .save_file()
                    .context("Cancelled")
            })?;
            fs::copy(from, &dest)?;
            json!(dest.file_name().unwrap_or_default().to_string_lossy())
        }
        "cad_setup" => {
            let dir = named(&data)?;
            let s: Setup = field(&data, "setup")?;
            ensure!(
                reads_back(&s)?,
                "E_SETUP this setup is too large to save, or a number in it is"
            );
            let (a, _) = read(&dir)?;
            import::save_setup(&dir, &s)?;
            let _ = fs::remove_file(dir.join(UNTOUCHED));
            outcome(&dir, &a, &s)
        }
        "cad_suggest" => json!(links::suggest(&read(&named(&data)?)?.0)),
        "cad_apply" => {
            let dir = named(&data)?;
            let (slot, skip): (usize, Vec<String>) = (field(&data, "slot")?, field(&data, "skip")?);
            let (a, s) = read(&dir)?;
            // Outside the lock: it reads the mesh and takes a while.
            let d = derived(&dir, &a, &s)?;
            let mut moved = None;
            let mut info = swap(shared, |season| {
                let out = derive::apply_in(season, slot, &d, &skip)?;
                moved = derive::moved(season, &out, slot);
                Ok(out)
            })?;
            info["moved"] = json!(moved);
            info
        }
        "cad_clear" => {
            let slot: usize = field(&data, "slot")?;
            swap(shared, |season| {
                let mut season = season.clone();
                let robot = season.robots.get_mut(slot);
                robot.context("E_SLOT the game has no such robot")?.cad = None;
                Ok(season)
            })?
        }
        "cad_parts" => search(
            data["query"].as_str().unwrap_or_default(),
            data["kind"].as_str(),
            data["limit"].as_u64().unwrap_or(50).clamp(1, FOUND as u64) as usize,
        ),
        "cad_remove" => {
            let dir = named(&data)?;
            // Out of the list in one step, so a half-deleted folder is never seen.
            let gone = tempfile::tempdir_in(library()?)?;
            fs::rename(&dir, gone.path().join("robot"))?;
            Value::Null
        }
        "cad_bench" => {
            let dir = named(&data)?;
            let (parts, piece): (Vec<u32>, BenchPiece) =
                (field(&data, "parts")?, field(&data, "piece")?);
            let (a, s) = read(&dir)?;
            let (bench, notes) = from_cad::bench(&dir, &a, &s, &parts, &piece)?;
            let origin = cut::Origin::new(&a, &s, parts, bench.clone(), notes.clone());
            json!({"bench": bench, "notes": notes, "origin": origin})
        }
        _ => anyhow::bail!("Unknown command"),
    })
}

// ---- importing

/// What to import and from where, as web/cad.ts `RobotSource` has it.
#[derive(Default)]
struct Request {
    source: String,
    paths: Option<Vec<PathBuf>>,
    link: Option<String>,
    keep: bool,
    public: bool,
    /// Id of an earlier import of the same robot, whose setup is carried over.
    revises: Option<String>,
}
impl Request {
    /// The file the user dropped or picks now.
    fn file(&self, title: &str, extensions: &[&str]) -> Result<PathBuf> {
        let Some(paths) = &self.paths else {
            return select(title, extensions);
        };
        let [path] = paths.as_slice() else {
            anyhow::bail!("Drop one file at a time");
        };
        let is = |e: &std::ffi::OsStr| extensions.iter().any(|x| e.eq_ignore_ascii_case(x));
        ensure!(
            path.extension().is_some_and(is),
            "{} is not one of these: .{}",
            path.file_name().unwrap_or_default().display(),
            extensions.join(", .")
        );
        Ok(path.clone())
    }
}
/// Passes on how far the converter is, after what the user should keep seeing.
fn reading(note: &str) -> impl Fn(&str) + '_ {
    move |text| say(format!("{note} {text}. A whole robot takes a few minutes").trim_start())
}
fn stopped(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    Ok(())
}
/// Folders an import that was killed left behind. Nothing else here starts with a dot.
fn sweep(library: &Path) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    for e in fs::read_dir(library).into_iter().flatten().flatten() {
        let ours = e.file_name().to_string_lossy().starts_with(".tmp");
        if ours && seconds(&e.path()).is_some_and(|t| t + STALE < now) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}
/// Where the SolidWorks exporter is, when this copy of the app carries it.
fn exporter_file() -> Option<PathBuf> {
    let res = resources().ok()?;
    [
        res.join("solidworks/fieldlab-solidworks.exe"),
        res.join("tools/solidworks/App/bin/Release/net48/fieldlab-solidworks.exe"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}
/// What the page needs to say about getting a robot out of SolidWorks on this computer.
fn exporter() -> Result<Value> {
    Ok(json!({
        "system": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "mac" } else { "other" },
        "bundled": exporter_file().is_some(),
        "numbers": part_numbers(),
    }))
}
/// Where the names of the custom properties a team keeps its part numbers in are kept.
fn numbers_file() -> Result<PathBuf> {
    Ok(home()?.join("solidworks-part-numbers.json"))
}
/// The team's own property names, most wanted first. None saved: none.
fn part_numbers() -> Vec<String> {
    numbers_file()
        .ok()
        .and_then(|f| load::<Vec<String>>(&f).ok())
        .map(|list| checked_numbers(&list).unwrap_or_default())
        .unwrap_or_default()
}
/// Property names as they may be handed to the exporter: a few short names of plain text. One
/// that starts with a dash would read as an option of the exporter.
fn checked_numbers(list: &[String]) -> Result<Vec<String>> {
    let out: Vec<String> = (list.iter())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    ensure!(out.len() <= 8, "E_EXPORTER give at most 8 property names");
    for n in &out {
        ensure!(
            n.chars().count() <= 64 && !n.starts_with('-') && !n.chars().any(|c| c.is_control() || c == '"'),
            "E_EXPORTER {n:?} cannot be the name of a custom property. Write it as SolidWorks shows it, for example FRC PN"
        );
    }
    Ok(out)
}
/// How long a cancelled exporter gets to put SolidWorks back before it is ended. SolidWorks
/// cannot be interrupted while it writes the STEP file, which takes minutes for a whole robot.
const PUT_BACK: Duration = Duration::from_secs(600);
/// What a run of the exporter came to.
#[derive(Debug, PartialEq)]
pub(super) enum Exported {
    Written,
    Cancelled,
    /// Cancelled, and SolidWorks refused to take the user's STEP settings back.
    NotRestored,
    /// Ended from outside after `PUT_BACK`: SolidWorks may not be as it was.
    Killed,
    Failed(Option<i32>),
}
/// Starts the exporter and waits for it. A cancel is asked for through the cancel file, so that
/// the exporter ends by itself and puts the user's SolidWorks settings and selection back.
pub(super) fn run_exporter(
    mut command: std::process::Command,
    cancel_file: &Path,
    cancel: &AtomicBool,
    patience: Duration,
) -> Result<Exported> {
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("E_EXPORTER the exporter could not be started")?;
    let mut asked: Option<Instant> = None;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(match (status.code(), asked) {
                (Some(0), None) => Exported::Written,
                (Some(8), _) => Exported::NotRestored,
                (_, Some(_)) => Exported::Cancelled,
                (Some(7), _) => Exported::Cancelled,
                (code, _) => Exported::Failed(code),
            });
        }
        if cancel.load(Ordering::Relaxed) && asked.is_none() {
            say("Cancelling. Waiting for SolidWorks to finish what it is doing, so that your settings are put back");
            fs::write(cancel_file, b"")?;
            asked = Some(Instant::now());
        }
        if asked.is_some_and(|t| t.elapsed() > patience) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(Exported::Killed);
        }
        thread::sleep(Duration::from_millis(200));
    }
}
/// Runs the exporter against the SolidWorks that is open on this PC and returns the file it
/// wrote. Only the exporter this app carries is ever started, with fixed arguments.
fn export_from_solidworks(work: &Path, cancel: &AtomicBool) -> Result<PathBuf> {
    ensure!(
        cfg!(windows),
        "E_EXPORTER SolidWorks runs on Windows only. Run the exporter on the PC that has SolidWorks and bring the file here"
    );
    let exe = exporter_file().context("E_EXPORTER this copy of the app does not carry the SolidWorks exporter. Download fieldlab-solidworks.exe from the release page and run it beside SolidWorks")?;
    let out = work.join("robot.fieldlab-robot");
    let log = work.join("export-log.txt");
    let stop = work.join("cancel");
    let mut command = std::process::Command::new(exe);
    command
        .arg("--out")
        .arg(&out)
        .arg("--log")
        .arg(&log)
        .arg("--cancel")
        .arg(&stop)
        .arg("--no-wait");
    // The custom properties this team keeps its part numbers in, asked before the usual ones.
    for name in part_numbers() {
        command.arg("--part-number").arg(name);
    }
    let ended = run_exporter(command, &stop, cancel, PUT_BACK)?;
    // The log goes where the user can find and send it, whether the export worked or not.
    let kept = home()?.join("solidworks-export-log.txt");
    let saved = fs::copy(&log, &kept).is_ok();
    // The exporter's own exit codes, as docs/ROBOT_CAD_SOLIDWORKS.md lists them.
    let why = match ended {
        Exported::Written => return Ok(out),
        Exported::Cancelled => anyhow::bail!("Cancelled"),
        Exported::NotRestored => anyhow::bail!(
            "E_EXPORTER the export was cancelled, and SolidWorks would not take your STEP settings back: open Save As, STEP, Options and check the format (AP203 or AP214), solid or surface geometry, and one file for each part. The next export tries again"
        ),
        Exported::Killed => anyhow::bail!(
            "E_EXPORTER the export was cancelled, but SolidWorks did not finish in ten minutes, so the exporter was ended. It could not put your STEP settings back: in SolidWorks, open Save As, STEP, Options and check the format (AP203 or AP214), solid or surface geometry, and one file for each part"
        ),
        Exported::Failed(code) => code,
    };
    let why = match why {
        Some(2) => "SolidWorks is not running. Start it and open the robot's top assembly".into(),
        Some(3) => "No assembly is open in SolidWorks. Open the robot's top assembly, not a part or a drawing".into(),
        Some(4) => "The open assembly has no parts".into(),
        Some(5) => "SolidWorks could not write the STEP file. Look at the last lines of the log".into(),
        Some(6) => "The robot file could not be written".into(),
        code => format!("The exporter stopped unexpectedly ({code:?}). If its window was closed while SolidWorks wrote the STEP file, SolidWorks still has the exporter's STEP settings (AP214, solids, one file). The next export puts yours back, or check them under Save As, STEP, Options")
    };
    anyhow::bail!(
        "E_EXPORTER {why}.{}",
        if saved {
            " What it did is in solidworks-export-log.txt in the Fieldlab folder."
        } else {
            ""
        }
    )
}
fn build(r: &Request, v: &dyn keys::Vault, cancel: &AtomicBool) -> Result<String> {
    let library = library()?;
    sweep(&library);
    let earlier = match &r.revises {
        Some(id) => Some(folder(id)?),
        None => None,
    };
    let a = build_one(r, v, &library, cancel)?;
    let dir = library.join(&a.id);
    // A robot that is here already keeps what the user did to it.
    let fresh = !dir.join("setup.json").exists();
    if let Some(old) = earlier {
        // Chosen by the user, so it is either done or refused with the reason. Never skipped.
        ensure!(
            old != dir,
            "E_REVISION this is the same file as {}, not a later revision of it. It is open as it was",
            a.source.name
        );
        ensure!(
            fresh || dir.join(UNTOUCHED).exists(),
            "E_REVISION {} is already here with a setup of its own, so nothing was carried over to it. Open it as it is, or remove it in step 1 and import the file again as a revision",
            a.source.name
        );
        say("Carrying your setup over from the earlier revision");
        revise::adopt_with(&old, &dir, team_catalog()?.as_ref())?;
        let _ = fs::remove_file(dir.join(UNTOUCHED));
        team_apply(&dir, false)?;
    } else if fresh {
        fs::write(dir.join(UNTOUCHED), b"")?;
        team_apply(&dir, true)?;
    }
    Ok(a.id)
}
fn build_one(
    r: &Request,
    v: &dyn keys::Vault,
    library: &Path,
    cancel: &AtomicBool,
) -> Result<Assembly> {
    let library = library.to_path_buf();
    Ok(match r.source.as_str() {
        "exporter" => {
            let work = tempfile::tempdir_in(&library)?;
            say("Reading the open assembly from SolidWorks. Leave SolidWorks alone until this is done");
            let zip = export_from_solidworks(work.path(), cancel)?;
            stopped(cancel)?;
            say("Reading the file from SolidWorks. A whole robot takes a few minutes");
            import::import_bundle_saying(&zip, &library, &reading(""), cancel)?
        }
        "step" => {
            let step = r.file("Robot STEP file", &["step", "stp"])?;
            stopped(cancel)?;
            say("Reading the STEP file. A whole robot takes a few minutes");
            import::import_into_saying(&step, None, &library, &reading(""), cancel)?
        }
        "solidworks" => {
            let zip = r.file("Fieldlab file from SolidWorks", &["fieldlab-robot"])?;
            stopped(cancel)?;
            say("Reading the file from SolidWorks. A whole robot takes a few minutes");
            import::import_bundle_saying(&zip, &library, &reading(""), cancel)?
        }
        "onshape" => {
            let link = onshape::parse_link(r.link.as_deref().unwrap_or_default())?;
            let client = onshape::Client::new(&keys::load(v, &link.host)?, &link.host)?;
            let work = tempfile::tempdir_in(&library)?;
            fetched(&client, &link, work, &library, cancel)?
        }
        "pack" => {
            let host = keys::host(v)?;
            let client = onshape::Client::new(&keys::load(v, &host)?, &host)?;
            let zip = r.file("SolidWorks Pack and Go zip", &["zip"])?;
            stopped(cancel)?;
            // Everything that can fail comes before the upload: from there on `fetch` has to run,
            // because it deletes the temporary document.
            let work = tempfile::tempdir_in(&library)?;
            let link = client.convert_pack(&zip, r.keep, r.public, &say, cancel)?;
            fetched(&client, &link, work, &library, cancel)?
        }
        _ => anyhow::bail!("Choose where the robot comes from"),
    })
}
/// Downloads one assembly and imports it. `fetch` comes first, also when this was cancelled
/// meanwhile: it is what deletes a temporary document.
fn fetched(
    client: &onshape::Client,
    link: &onshape::Link,
    work: tempfile::TempDir,
    library: &Path,
    cancel: &AtomicBool,
) -> Result<Assembly> {
    let got = client.fetch(link, work.path(), &say, cancel);
    eprintln!("ONSHAPE {} API calls", client.calls());
    let got = got?;
    stopped(cancel)?;
    let mut note = format!("Used {} Onshape API calls.", got.calls);
    for n in &got.notes {
        note.push(' ');
        note.push_str(n);
    }
    say(&format!(
        "{note} Reading the parts. A whole robot takes a few minutes"
    ));
    let said = reading(&note);
    let a = import::import_into_saying(&got.step, Some(got.definition), library, &said, cancel)?;
    // Stays up after the import: it is the only place the call count is shown.
    say(&note);
    Ok(a)
}

#[tauri::command]
pub(super) async fn robot_ingest(
    source: String,
    paths: Option<Vec<PathBuf>>,
    link: Option<String>,
    keep: Option<bool>,
    public: Option<bool>,
    revises: Option<String>,
) -> Result<String, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Busy".into());
    }
    CANCEL.store(false, Ordering::Relaxed);
    say("");
    let request = Request {
        source,
        paths,
        link,
        keep: keep.unwrap_or(false),
        public: public.unwrap_or(false),
        revises,
    };
    let r = tauri::async_runtime::spawn_blocking(move || {
        let start = Instant::now();
        let result = build(&request, &keys::vault(), &CANCEL).map_err(|e| format!("{e:#}"));
        eprintln!(
            "ROBOT IMPORT {:.3}s {result:?}",
            start.elapsed().as_secs_f64()
        );
        result
    })
    .await;
    BUSY.store(false, Ordering::SeqCst);
    r.map_err(|e| e.to_string())?
}
#[tauri::command]
pub(super) fn robot_progress() -> String {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
#[tauri::command]
pub(super) async fn robot_mesh(id: String, indices: bool) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        folder(&id)
            .and_then(|dir| import::mesh(&dir, indices))
            .map(tauri::ipc::Response::new)
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
