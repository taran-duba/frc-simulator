//! Imported robot CAD: the folders under `robots` in the user's library, their setup, and putting
//! one on a robot of the open game. An id or name from the UI is checked before it is part of a
//! path.
use super::*;
use frc_sim::{
    bench::{from_cad, BenchPiece},
    cad::{derive, import, links, onshape, parts, Assembly, Derived, Setup},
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

/// Best match first: the whole query in the label, then how early and how fully words match.
fn search(query: &str, kind: Option<&str>, limit: usize) -> Value {
    let lower = |s: &str| s.to_lowercase();
    let query = lower(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<_> = (parts::catalog().entries.iter().enumerate())
        .filter_map(|(k, e)| {
            let of = json!(e.kind);
            let of = of.as_str().unwrap_or_default();
            if kind.is_some_and(|k| !k.eq_ignore_ascii_case(of)) {
                return None;
            }
            let label = lower(&e.label);
            let all = lower(&format!(
                "{} {} {} {of} {}",
                e.vendor,
                e.label,
                e.id,
                e.part_numbers.join(" ")
            ));
            if !words.iter().all(|w| all.contains(w)) {
                return None;
            }
            let exact = label == query.trim() || e.id == query.trim();
            let starts = |text: &str, w: &str| {
                text.split(|c: char| !c.is_alphanumeric() && c != '.')
                    .any(|t| t.starts_with(w))
            };
            let score = words.iter().filter(|w| starts(&label, w)).count() * 2
                + words.iter().filter(|w| starts(&all, w)).count()
                + if exact { 100 } else { 0 }
                + if label.starts_with(query.trim()) {
                    3
                } else {
                    0
                };
            Some((score, k, e, of.to_owned()))
        })
        .collect();
    found.sort_by_key(|(score, k, ..)| (std::cmp::Reverse(*score), *k));
    (found.into_iter().take(limit))
        .map(|(_, _, e, kind)| {
            let mut v = json!({"id": e.id, "kind": kind, "vendor": e.vendor, "label": e.label,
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
        "cad_open" => {
            let dir = named(&data)?;
            let (a, s) = read(&dir)?;
            let mut out = outcome(&dir, &a, &s);
            out["assembly"] = json!(a);
            out["setup"] = json!(s);
            out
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
            json!({"bench": bench, "notes": notes})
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
fn build(r: &Request, v: &dyn keys::Vault, cancel: &AtomicBool) -> Result<String> {
    let library = library()?;
    sweep(&library);
    let a = match r.source.as_str() {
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
    };
    Ok(a.id)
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
