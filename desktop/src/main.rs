mod diagnostics;
use anyhow::{ensure, Context, Result};
use frc_sim::{model::*, package::*, sim::*, validation::report};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::State;
#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Project {
    #[serde(default)]
    sandbox: bool,
    practice_phase: Option<String>,
    season: Season,
    human: Option<usize>,
    seed: u32,
    package: Option<String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Routine {
    version: u32,
    season: String,
    revision: String,
    route: Vec<Waypoint>,
}
struct Session {
    timing: Option<diagnostics::Timing>,
    reported: u64,
    game: Game,
    epoch: u64,
    running: bool,
    input: Input,
    received: Instant,
    late: usize,
    speed: f64,
    tags: Option<Layout>,
    pkg: Option<String>,
}
type Shared = Arc<Mutex<Session>>;
impl Session {
    fn project(&self) -> Project {
        Project {
            sandbox: self.game.sandbox,
            practice_phase: self.game.sandbox.then(|| {
                self.game.season.phases[self.game.snapshot().phase]
                    .id
                    .clone()
            }),
            season: self.game.season.clone(),
            seed: self.game.seed,
            human: self.game.human,
            package: self.pkg.clone(),
        }
    }
    fn reset(&mut self, p: Project, tags: Option<Layout>) -> Result<()> {
        let mut game = Game::new(p.season, p.seed, p.human)?;
        if p.sandbox {
            game.practice(p.practice_phase.as_deref())?
        }
        self.game = game;
        self.epoch += 1;
        self.running = false;
        self.input = Input::default();
        self.late = 0;
        self.tags = tags;
        self.pkg = p.package;
        Ok(())
    }
}
fn worker(shared: Shared) {
    let mut last = Instant::now();
    let mut debt = 0.;
    let mut epoch = 0;
    loop {
        thread::sleep(Duration::from_millis(2));
        let mut s = shared.lock().unwrap();
        let now = Instant::now();
        let elapsed = (now - last).as_secs_f64();
        last = now;
        if epoch != s.epoch || !s.running {
            epoch = s.epoch;
            debt = 0.;
            continue;
        }
        debt += elapsed * s.speed;
        if debt > 0.08 {
            s.late += 1;
            debt = 0.08
        }
        while debt >= 0.01 {
            let input = if s.received.elapsed() < Duration::from_millis(200) {
                s.input
            } else {
                Input::default()
            };
            let start = Instant::now();
            s.game.step(input);
            if let Some(ref mut timing) = s.timing {
                timing.ticks.push(start.elapsed().as_micros() as u64);
            }
            debt -= 0.01;
            if s.game.done() {
                if let Err(e) = s.finish_match() {
                    eprintln!("Benchmark failed {e:#}");
                }
                break;
            }
        }
    }
}
#[tauri::command]
fn frame(
    state: State<Shared>,
    input: Input,
    epoch: u64,
    sample: Option<diagnostics::Sample>,
) -> Value {
    let mut s = state.lock().unwrap();
    if s.epoch == epoch {
        if s.reported != epoch {
            eprintln!(
                "SESSION {}@{} epoch={} tick={}",
                s.game.season.id, s.game.season.revision, epoch, s.game.tick
            );
            s.reported = epoch;
        }
        if let Some(timing) = &mut s.timing {
            if let Some(sample) = sample {
                timing.sample(sample);
            }
        } else {
            s.input = input;
        }
        s.received = Instant::now()
    }
    json!({"epoch":s.epoch,"benchmarkView":s.timing.as_ref().map(|t|t.three()),"running":s.running,"speed":s.speed,"late":s.late,"snap":s.game.snapshot()})
}
fn installed(name: &str) -> Result<PathBuf> {
    let (id, rev) = name.split_once('@').context("Invalid revision")?;
    ensure!(valid_id(id) && valid_id(rev), "Invalid name");
    Ok(home()?.join(name))
}
fn info(s: &Session) -> Result<Value> {
    let mut items: Vec<_> = fs::read_dir(home()?)?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| installed(n).is_ok())
        .collect();
    items.sort();
    Ok(
        json!({"startupImport":startup_import(),"benchmark":s.timing.is_some(),"project":s.project(),"validation":report(&s.game.season),"tags":s.tags,"epoch":s.epoch,"installed":items,"hasSave":home()?.join("project.json").is_file()}),
    )
}
fn operation(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    if op == "write_project" || op == "write_route" {
        let mut project = shared.lock().unwrap().project();
        let (name, body) = if op == "write_route" {
            let i: usize = serde_json::from_value(data["slot"].clone())?;
            let route: Vec<Waypoint> = serde_json::from_value(data["route"].clone())?;
            project.season.robots.get_mut(i).context("slot")?.route = route.clone();
            project.season.validate()?;
            (
                "routine.json",
                json!(Routine {
                    version: 1,
                    season: project.season.id,
                    revision: project.season.revision,
                    route
                }),
            )
        } else {
            ("project.json", json!(project))
        };
        let dest = rfd::FileDialog::new()
            .set_file_name(name)
            .save_file()
            .context("Cancelled")?;
        save(&dest, &body)?;
        return Ok(Value::Null);
    }
    let selected = match op {
        "read_project" | "read_route" => Some(select("Open JSON", &["json"])?),
        _ => None,
    };
    if matches!(op, "export" | "export_validation") {
        let report = {
            let s = shared.lock().unwrap();
            let mut validation = report(&s.game.season);
            validation["configuration_sha256"] = json!(hash(&serde_json::to_vec(&s.game.season)?));
            validation["package"] = json!(s.pkg);
            if op == "export_validation" {
                validation
            } else {
                json!({"config":validation["configuration_sha256"],"validation":validation,"project":s.project(),"snapshot":s.game.snapshot(),"events":s.game.ledger,"draft":true})
            }
        };
        let dest = rfd::FileDialog::new()
            .set_file_name(if op == "export" {
                "results.json"
            } else {
                "validation.json"
            })
            .save_file()
            .context("Cancelled")?;
        save(&dest, &report)?;
        return Ok(json!("Exported"));
    }
    let mut s = shared.lock().unwrap();
    match op {
        "info" => return info(&s),
        "run" => {
            ensure!(!s.game.done(), "Reset before running");
            if let Some(timing) = &mut s.timing {
                timing.begin();
            }
            s.running = true
        }
        "pause" => s.running = false,
        "step" => {
            ensure!(!s.running, "Pause first");
            let input = s.input;
            s.game.step(input)
        }
        "speed" => {
            let speed = data.as_f64().context("speed")?;
            ensure!([0.5, 1., 2.].contains(&speed), "Invalid speed");
            s.speed = speed
        }
        "supply" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            s.game.supply(
                serde_json::from_value(data["index"].clone())?,
                serde_json::from_value(data["mode"].clone())?,
            )?
        }
        "aim" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            let slot: usize = serde_json::from_value(data["slot"].clone())?;
            let enabled = data["enabled"].as_bool().context("aim setting")?;
            s.game.season.robots.get_mut(slot).context("slot")?.auto_aim = Some(enabled);
            return info(&s);
        }
        "gate" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            s.game.gate(
                serde_json::from_value(data["index"].clone())?,
                data["open"].as_bool().context("gate state")?,
            )?
        }
        "drive" => {
            ensure!(!s.running && s.game.tick == 0, "Reset first");
            let slot: usize = serde_json::from_value(data["slot"].clone())?;
            ensure!(slot < s.game.season.robots.len(), "Invalid slot");
            s.game.practice(data["phase"].as_str())?;
            s.game.human = Some(slot);
            s.input = Input::default();
            s.epoch += 1;
            s.running = true;
            return info(&s);
        }
        "spawn" => {
            ensure!(!s.running, "Pause first");
            s.game.spawn(serde_json::from_value(data)?)?
        }
        "adjust" => s.game.adjust(
            serde_json::from_value(data["side"].clone())?,
            serde_json::from_value(data["delta"].clone())?,
            data["reason"].as_str().context("reason")?,
        )?,
        "events" => return Ok(json!(s.game.ledger)),
        "save" => save(&home()?.join("project.json"), &s.project())?,
        "read_project" | "read_route" | "apply" | "reset" | "load" | "open" | "range" => {
            ensure!(!s.running, "Pause first");
            let p = match op {
                "read_project" => load(&selected.context("project")?)?,
                "read_route" => {
                    let imported: Routine = load(&selected.context("routine")?)?;
                    let mut p = s.project();
                    ensure!(
                        imported.version == 1
                            && imported.season == p.season.id
                            && imported.revision == p.season.revision,
                        "Incompatible route version or season"
                    );
                    let i: usize = serde_json::from_value(data["slot"].clone())?;
                    p.season.robots.get_mut(i).context("slot")?.route = imported.route;
                    p
                }
                "range" => range(),
                "load" => load(&home()?.join("project.json"))?,
                "open" => {
                    let name = data.as_str().context("name")?;
                    let (season, _) = open(&installed(name)?)?;
                    Project {
                        sandbox: false,
                        practice_phase: None,
                        season,
                        seed: 42,
                        human: None,
                        package: Some(name.into()),
                    }
                }
                "reset" => s.project(),
                _ => serde_json::from_value(data)?,
            };
            let tags = if let Some(ref name) = p.package {
                let (base, l) = open(&installed(name)?)?;
                ensure!(
                    base.id == p.season.id
                        && base.revision == p.season.revision
                        && base.variant == p.season.variant,
                    "Package identity changed"
                );
                p.season.check_tags(&l)?;
                Some(l)
            } else {
                None
            };
            s.reset(p, tags)?;
            return info(&s);
        }
        _ => anyhow::bail!("Unknown command"),
    }
    Ok(Value::Null)
}
#[tauri::command]
async fn command(state: State<'_, Shared>, op: String, data: Value) -> Result<Value, String> {
    let shared = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        operation(&shared, &op, data).map_err(|e| {
            eprintln!("Operation {op} failed: {e:#}");
            format!("{e:#}")
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
static CANCEL: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
#[tauri::command]
fn cancel() {
    CANCEL.store(true, Ordering::Relaxed)
}
fn select(title: &str, extensions: &[&str]) -> Result<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(title, extensions)
        .pick_file()
        .context("Cancelled")
}
fn startup_import() -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--import-step"))
}
fn build_package(folder: bool, startup: bool) -> Result<String> {
    if folder {
        let path = rfd::FileDialog::new()
            .set_title("Season package")
            .pick_folder()
            .context("Cancelled")?;
        return Ok(install(&path)?
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into());
    }
    let (step, def, tags) = if startup {
        ensure!(startup_import(), "No startup files");
        let paths: Vec<_> = std::env::args_os().skip(2).map(PathBuf::from).collect();
        let [step, def, tags] = paths.try_into().map_err(|_| {
            anyhow::anyhow!("Expected --import-step FIELD.step SEASON.json TAGS.json")
        })?;
        (step, def, tags)
    } else {
        (
            select("Field STEP", &["step", "stp"])?,
            select("Season definition", &["json"])?,
            select("WPILib layout", &["json"])?,
        )
    };
    ensure!(!CANCEL.load(Ordering::Relaxed), "Cancelled");
    let s: Season = load(&def)?;
    s.validate()?;
    s.check_tags(&load(&tags)?)?;
    let name = format!("{}@{}", s.id, s.revision);
    let out = installed(&name)?;
    ensure!(!out.exists(), "Already installed");
    let cache = home()?.join(format!(
        "{}-{}",
        hash(&read(&step, 512 << 20)?),
        hash(include_bytes!("../../tools/convert.py"))
    ));
    prepare(&step, &cache, &CANCEL)?;
    ensure!(!CANCEL.load(Ordering::Relaxed), "Cancelled");
    import(&def, &tags, &cache, &out)?;
    Ok(name)
}
#[tauri::command]
async fn ingest(folder: bool, startup: bool) -> Result<String, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Busy".into());
    }
    CANCEL.store(false, Ordering::Relaxed);
    let r = tauri::async_runtime::spawn_blocking(move || {
        let start = Instant::now();
        let result = build_package(folder, startup).map_err(|e| format!("{e:#}"));
        eprintln!("IMPORT {:.3}s {result:?}", start.elapsed().as_secs_f64());
        result
    })
    .await;
    BUSY.store(false, Ordering::SeqCst);
    r.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn mesh(state: State<'_, Shared>, indices: bool) -> Result<tauri::ipc::Response, String> {
    let (name, hidden) = {
        let s = state.lock().unwrap();
        (
            s.pkg.clone().ok_or("No package")?,
            s.game.season.hidden_parts.clone().unwrap_or_default(),
        )
    };
    let path = installed(&name).map_err(|e| e.to_string())?;
    let bytes = mesh_data(&path.join("assets"), indices, &hidden).map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}
fn range() -> Project {
    Project {
        sandbox: false,
        practice_phase: None,
        season: serde_json::from_str(include_str!("../../seasons/range.json")).unwrap(),
        seed: 42,
        human: Some(0),
        package: None,
    }
}
fn main() {
    let p = range();
    let benchmark =
        std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--benchmark"));
    let shared = Arc::new(Mutex::new(Session {
        timing: benchmark.then(diagnostics::Timing::default),
        reported: 0,
        game: Game::new(p.season, p.seed, p.human).unwrap(),
        running: false,
        input: Input::default(),
        epoch: 1,
        late: 0,
        received: Instant::now(),
        speed: 1.,
        tags: None,
        pkg: None,
    }));
    // Reopen the newest installation, leaving any saved working copy untouched.
    if let Ok(dir) = home().and_then(|p| Ok(fs::read_dir(p)?)) {
        let newest = dir
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                installed(&name).ok()?;
                Some((entry.metadata().ok()?.modified().ok()?, name))
            })
            .max();
        if let Some((_, name)) = newest {
            if let Err(err) = operation(&shared, "open", json!(name)) {
                eprintln!("Could not open {name}, using synthetic range. {err:#}");
            }
        }
    }
    if benchmark {
        let name = std::env::args()
            .nth(2)
            .expect("Expected --benchmark id@revision");
        operation(&shared, "open", json!(name)).expect("Failed to open benchmark package");
    }
    let sim = shared.clone();
    thread::spawn(move || worker(sim));
    tauri::Builder::default()
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            command, frame, ingest, cancel, mesh
        ])
        .run(tauri::generate_context!())
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_lifecycle_and_corrupt_apply() {
        let p = range();
        let s = Arc::new(Mutex::new(Session {
            timing: None,
            reported: 0,
            game: Game::new(p.season, 42, Some(0)).unwrap(),
            epoch: 1,
            running: false,
            input: Default::default(),
            received: Instant::now(),
            late: 0,
            speed: 1.,
            tags: None,
            pkg: None,
        }));
        operation(&s, "step", Value::Null).unwrap();
        assert_eq!(s.lock().unwrap().game.tick, 1);
        operation(&s, "run", Value::Null).unwrap();
        assert!(operation(&s, "aim", json!({"slot":0,"epoch":0,"enabled":true})).is_err());
        let changed = operation(&s, "aim", json!({"slot":0,"epoch":1,"enabled":true})).unwrap();
        assert_eq!(changed["project"]["season"]["robots"][0]["auto_aim"], true);
        assert_eq!(s.lock().unwrap().game.tick, 1);
        assert!(operation(&s, "step", Value::Null).is_err());
        assert!(operation(&s, "reset", Value::Null).is_err());
        operation(&s, "pause", Value::Null).unwrap();
        let mut bad = range();
        bad.season.version = 77;
        assert!(operation(&s, "apply", json!(bad)).is_err());
        assert_eq!(s.lock().unwrap().game.tick, 1);
        let mut p = range();
        p.season.robots[0].route.push(Waypoint {
            x: 2.,
            y: 2.,
            heading: 0.,
            speed: 2.,
            wait: 5,
            action: Action::Fire,
        });
        p.season.robots[0].profile.drive = Drive::Differential;
        let path = std::env::temp_dir().join(format!("fieldlab-test-{}.json", std::process::id()));
        assert!(!path.exists());
        save(&path, &p).unwrap();
        let reopened: Project = load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(json!(p), json!(reopened));
        s.lock().unwrap().reset(reopened, None).unwrap();
        let session = s.lock().unwrap();
        assert_eq!(session.epoch, 2);
        assert_eq!(session.game.tick, 0);
        assert_eq!(session.game.season.robots[0].route.len(), 1);
        drop(session);
        assert!(operation(&s, "drive", json!({"slot":0,"phase":"missing"})).is_err());
        operation(&s, "drive", json!({"slot":0,"phase":"practice"})).unwrap();
        let session = s.lock().unwrap();
        assert!(session.running && session.game.sandbox);
        assert_eq!(session.game.human, Some(0));
    }
}
