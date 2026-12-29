// Without this Windows opens a console window behind the app, and closing it ends the app.
#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod bench;
#[cfg(test)]
mod cad_tests;
mod calibration;
mod diagnostics;
mod experiment;
mod keys;
mod library;
mod portable;
mod robot_cad;
#[cfg(not(feature = "walkthrough"))]
mod update;
use anyhow::{ensure, Context, Result};
use frc_sim::{model::*, package::*, power::Power, sim::*, validation::report};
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
    parked: Option<Box<Session>>,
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
    fn fresh_input(&self) -> Input {
        if self.received.elapsed() < Duration::from_millis(200) {
            self.input
        } else {
            Input::default()
        }
    }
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
            let input = s.fresh_input();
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
    // What the person driving needs besides the field; nothing when bots play alone.
    let view = s.game.human.and_then(|i| s.game.driver_view(i).ok());
    json!({"view":view,"epoch":s.epoch,"benchmarkView":s.timing.as_ref().map(|t|t.three()),"running":s.running,"speed":s.speed,"late":s.late,"snap":s.game.snapshot()})
}
/// The driver's controls alone, sent far more often than frames are drawn so that the robot
/// answers the stick within a step or two.
#[tauri::command]
fn drive_input(state: State<Shared>, input: Input, epoch: u64) {
    let mut s = state.lock().unwrap();
    if s.epoch == epoch && s.timing.is_none() {
        s.input = input;
        s.received = Instant::now();
    }
}
/// Switches the battery and motor model of one robot. A robot without any gets typical parts, and
/// its `guessed` list names them.
fn set_power(p: &mut Project, data: &Value) -> Result<()> {
    let slot: usize = serde_json::from_value(data["slot"].clone())?;
    let r = p.season.robots.get_mut(slot).context("slot")?;
    let on = data["on"].as_bool().context("battery setting")?;
    if r.power.is_none() && on {
        r.power = Some(Power::typical(r, None));
    }
    if let Some(power) = &mut r.power {
        power.off = !on;
        if let Some(charge) = data.get("charge").filter(|c| !c.is_null()) {
            power.battery.charge = serde_json::from_value(charge.clone())?;
        }
    }
    p.season.validate()
}
fn installed(name: &str) -> Result<PathBuf> {
    let (id, rev) = name.split_once('@').context("Invalid revision")?;
    ensure!(valid_id(id) && valid_id(rev), "Invalid name");
    Ok(home()?.join(name))
}
fn review_record(data: &Value, epoch: u64, validation: &Value) -> Result<Value> {
    ensure!(
        data["epoch"].as_u64() == Some(epoch),
        "Review the current setup first"
    );
    ensure!(
        validation["valid"] == true
            && validation["registration"]["state"] == "aligned"
            && validation["evidence"]["manual_sha256"].is_string(),
        "Review requires a valid, registered draft with source evidence"
    );
    let reviewer = data["reviewer"].as_str().unwrap_or_default().trim();
    let scope = data["scope"].as_str().unwrap_or_default().trim();
    ensure!(
        !reviewer.is_empty()
            && reviewer.len() <= 256
            && !scope.is_empty()
            && scope.len() <= 8192
            && data["confirmed"] == true,
        "Confirm the manual, registration and cases and describe the review"
    );
    Ok(
        json!({"reviewer":reviewer,"scope":scope,"reviewed_unix_seconds":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs()}),
    )
}

fn current_report(s: &Session) -> Result<Value> {
    match &s.pkg {
        Some(name) => working_report(&installed(name)?, &s.game.season),
        None => Ok(report(&s.game.season)),
    }
}
fn info(s: &Session) -> Result<Value> {
    let mut items: Vec<_> = fs::read_dir(home()?)?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| installed(n).is_ok())
        .collect();
    items.sort();
    let quick = home()?.join("project.json");
    Ok(
        json!({"projects":library::list()?,"saves":library::entries()?,"quick":quick.is_file().then(|| library::summary("project", &quick)),"startupImport":startup_import(),"benchmark":s.timing.is_some(),"project":s.project(),"validation":current_report(s)?,"tags":s.tags,"epoch":s.epoch,"installed":items,"lesson":s.parked.is_some(),"soft":s.game.season.pieces().any(|p| p.soft.is_some()),"hasSave":home()?.join("project.json").is_file()}),
    )
}
#[cfg(feature = "walkthrough")]
fn walkthrough_enabled() -> bool {
    std::env::var_os("FIELDLAB_WALKTHROUGH").is_some_and(|dir| {
        std::env::var_os("HOME").as_ref() == Some(&dir)
            && PathBuf::from(dir).join(".walkthrough").is_file()
    })
}
/// Lets a walkthrough do what a page cannot do to itself. Files put in its private home are taken
/// one at a time: `next.js` is run in the page, and the paths in `drop.json` arrive as if they
/// were dropped on the window.
#[cfg(feature = "walkthrough")]
fn attend(view: &tauri::Webview) {
    use tauri::Emitter;
    let home = PathBuf::from(std::env::var_os("HOME").expect("walkthrough home"));
    let take = |name: &str| {
        let text = fs::read_to_string(home.join(name)).ok()?;
        fs::remove_file(home.join(name)).ok()?;
        Some(text)
    };
    loop {
        thread::sleep(Duration::from_millis(50));
        if let Some(script) = take("next.js") {
            view.eval(script).expect("walkthrough step");
        }
        if let Some(paths) = take("drop.json") {
            let paths: Vec<PathBuf> = serde_json::from_str(&paths).expect("dropped paths");
            let event = json!({"paths": paths, "position": {"x": 0, "y": 0}});
            view.emit_to(view.label(), "tauri://drag-drop", event)
                .expect("walkthrough drop");
        }
    }
}
fn project_path(_name: &str, choose: impl FnOnce() -> Result<PathBuf>) -> Result<PathBuf> {
    #[cfg(feature = "walkthrough")]
    if walkthrough_enabled() {
        return Ok(home()?.join(_name));
    }
    choose()
}
/// Body of an exported route file: the active season id and revision plus the route.
fn route_file(project: &mut Project, slot: usize, route: Vec<Waypoint>) -> Result<Value> {
    project.season.robots.get_mut(slot).context("slot")?.route = route.clone();
    project.season.validate()?;
    Ok(json!(Routine {
        version: 1,
        season: project.season.id.clone(),
        revision: project.season.revision.clone(),
        route
    }))
}
/// Applies an imported route to one robot; a file for another season or revision is rejected.
fn route_project(mut p: Project, imported: Routine, slot: usize) -> Result<Project> {
    ensure!(
        imported.version == 1
            && imported.season == p.season.id
            && imported.revision == p.season.revision,
        "Incompatible route version or season"
    );
    p.season.robots.get_mut(slot).context("slot")?.route = imported.route;
    Ok(p)
}
/// The solids of an imported robot fit one outside size. The core only sees that they no longer do;
/// here it is known that the user just edited it, on that robot or on a copy of it.
fn keeps_cad_size(now: &Season, edited: &Season) -> Result<()> {
    for b in &edited.robots {
        let Some(cad) = &b.cad else { continue };
        let same: Vec<[f32; 3]> = (now.robots.iter())
            .filter(|a| {
                a.cad
                    .as_ref()
                    .is_some_and(|c| c.id == cad.id && json!(c) == json!(cad))
            })
            .map(|a| a.profile.size)
            .collect();
        if let Some(size) = same.first().filter(|_| !same.contains(&b.profile.size)) {
            let [l, w, h] = size.map(|x| (x * 1000.).round() / 1000.);
            anyhow::bail!(
                "E_CAD The size of {} comes from its imported CAD ({l} m long, {w} m wide, {h} m high), so it cannot be edited here. Put it back, or take the CAD off this robot first",
                b.id
            );
        }
    }
    Ok(())
}
fn operation(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    #[cfg(feature = "walkthrough")]
    if op == "walkthrough" && walkthrough_enabled() {
        // A look script saves what it sees (a canvas data URL, page text) beside its log.
        if let (Some(file), Some(text)) = (data["file"].as_str(), data["text"].as_str()) {
            ensure!(
                !file.starts_with('.')
                    && file
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
                "walkthrough file name"
            );
            // Moved into place, so nobody ever reads half of it.
            let home = PathBuf::from(std::env::var_os("HOME").context("HOME")?);
            let whole = tempfile::NamedTempFile::new_in(&home)?;
            fs::write(whole.path(), text)?;
            whole.persist(home.join(file))?;
            return Ok(Value::Null);
        }
        eprintln!("WALK {}", data.as_str().context("message")?);
        return Ok(Value::Null);
    }
    if op.starts_with("experiment_") {
        return experiment::operation(shared, op, data);
    }
    if op.starts_with("calibration_") || op == "model_validate" {
        return calibration::operation(shared, op, data);
    }
    if op.starts_with("cad_") {
        return robot_cad::operation(shared, op, data);
    }
    if op.starts_with("onshape_") {
        return keys::operation(op, data);
    }
    if op.starts_with("bench_") || op == "soft" {
        return bench::operation(shared, op, data);
    }
    if op == "season_advice" {
        return library::advice(data.as_str().context("name")?);
    }
    if op == "write_bundle" {
        let p = shared.lock().unwrap().project();
        let out = project_path("exercise.fieldlab", || {
            rfd::FileDialog::new()
                .set_title("Create a new portable project folder")
                .set_file_name(format!("{}-{}.fieldlab", p.season.id, p.season.revision))
                .save_file()
                .context("Cancelled")
        })?;
        let notes = portable::write(&p, &out)?;
        // Null when everything went along.
        return Ok(json!((!notes.is_empty()).then(|| notes.join(" "))));
    }
    if op == "write_project" || op == "write_route" {
        let mut project = shared.lock().unwrap().project();
        let (name, body) = if op == "write_route" {
            let i: usize = serde_json::from_value(data["slot"].clone())?;
            let route: Vec<Waypoint> = serde_json::from_value(data["route"].clone())?;
            ("routine.json", route_file(&mut project, i, route)?)
        } else {
            ("project.json", json!(project))
        };
        let dest = project_path(
            if op == "write_route" {
                "routine.json"
            } else {
                "copy.json"
            },
            || {
                rfd::FileDialog::new()
                    .set_file_name(name)
                    .save_file()
                    .context("Cancelled")
            },
        )?;
        save(&dest, &body)?;
        return Ok(Value::Null);
    }
    let selected = match op {
        "read_bundle" => Some(project_path("exercise.fieldlab", || {
            rfd::FileDialog::new()
                .set_title("Open a portable project folder")
                .pick_folder()
                .context("Cancelled")
        })?),
        "read_project" | "read_route" => Some(project_path(
            if op == "read_route" {
                "routine.json"
            } else {
                "copy.json"
            },
            || select("Open JSON", &["json"]),
        )?),
        _ => None,
    };
    if matches!(op, "export" | "export_validation") {
        let report = {
            let s = shared.lock().unwrap();
            let mut validation = current_report(&s)?;
            validation["configuration_sha256"] = json!(hash(&serde_json::to_vec(&s.game.season)?));
            validation["package"] = json!(s.pkg);
            if op == "export_validation" {
                if !data.is_null() {
                    validation["human_review"] = review_record(&data, s.epoch, &validation)?;
                }
                validation
            } else {
                json!({"config":validation["configuration_sha256"],"validation":validation,"project":s.project(),"snapshot":s.game.snapshot(),"events":s.game.ledger,"draft":true})
            }
        };
        #[cfg(feature = "walkthrough")]
        if walkthrough_enabled() {
            save(&home()?.join(format!("{op}.json")), &report)?;
            return Ok(json!("Exported"));
        }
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
        "lesson" => {
            ensure!(
                !s.running && s.parked.is_none() && s.timing.is_none(),
                "Pause and exit any lesson first"
            );
            let mut lesson = Arc::try_unwrap(new_session(false))
                .ok()
                .unwrap()
                .into_inner()
                .unwrap();
            let (mut p, tags) = if data == true {
                (s.project(), s.tags.clone())
            } else {
                let mut p = range();
                let mut auto = p.season.phases[0].clone();
                auto.id = "Route".into();
                auto.control = Control::Auto;
                auto.ticks = 500;
                p.season.phases.insert(0, auto);
                p.season.revision = "lesson".into();
                (p, None)
            };
            p.human = Some(0);
            p.sandbox = true;
            p.practice_phase = None;
            lesson.reset(p, tags)?;
            lesson.epoch = s.epoch + 1;
            let mut result = info(&lesson)?;
            result["lesson"] = json!(true);
            let parked = std::mem::replace(&mut *s, lesson);
            s.parked = Some(Box::new(parked));
            return Ok(result);
        }
        "end_lesson" => {
            let mut prior = s.parked.take().context("No lesson")?;
            prior.epoch = s.epoch + 1;
            prior.input = Input::default();
            *s = *prior;
            return info(&s);
        }
        "save" | "replace_named" | "delete_named" if s.parked.is_some() => {
            anyhow::bail!("Exit lesson before modifying existing saves")
        }
        "preview_registration" => {
            let candidate: Season = serde_json::from_value(data)?;
            candidate.validate()?;
            return working_report(
                &installed(s.pkg.as_deref().context("Open an imported season")?)?,
                &candidate,
            );
        }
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
            let input = s.fresh_input();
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
        "press" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            s.game
                .press(serde_json::from_value(data["index"].clone())?)?
        }
        "button_mode" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            s.game.button_mode(
                serde_json::from_value(data["index"].clone())?,
                data["auto"].as_bool().context("button mode")?,
            )?
        }
        "power" => {
            ensure!(!s.running, "Pause first");
            let mut p = s.project();
            set_power(&mut p, &data)?;
            let tags = s.tags.clone();
            s.reset(p, tags)?;
            return info(&s);
        }
        // Typical motors for the robot as edited in the builder, before anything is applied.
        "power_typical" => {
            let r: Robot = serde_json::from_value(data)?;
            return Ok(json!(Power::typical(&r, None)));
        }
        "run_report" => {
            return Ok(json!(s
                .game
                .run_report(serde_json::from_value(data["slot"].clone())?)?));
        }
        "aim" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            let slot: usize = serde_json::from_value(data["slot"].clone())?;
            let enabled = data["enabled"].as_bool().context("aim setting")?;
            let robot = s.game.season.robots.get_mut(slot).context("slot")?;
            ensure!(!enabled || robot.can(Action::Fire), "Shooter disabled");
            robot.auto_aim = Some(enabled);
            return info(&s);
        }
        "align" => {
            ensure!(data["epoch"].as_u64() == Some(s.epoch), "Stale run");
            let slot: usize = serde_json::from_value(data["slot"].clone())?;
            let enabled = data["enabled"].as_bool().context("align setting")?;
            let robot = s.game.season.robots.get_mut(slot).context("slot")?;
            ensure!(!enabled || robot.can(Action::Place), "Placing arm disabled");
            robot.auto_align = Some(enabled);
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
            if data.is_array() {
                s.game.spawn(serde_json::from_value(data)?)?
            } else {
                s.game.spawn_type(
                    serde_json::from_value(data["at"].clone())?,
                    Some(data["kind"].as_str().context("piece type")?),
                )?
            }
        }
        "dislodge" => {
            ensure!(
                !s.running && data["epoch"].as_u64() == Some(s.epoch),
                "Pause the current run first"
            );
            s.game
                .dislodge(serde_json::from_value(data["station"].clone())?)?
        }
        "adjust" => s.game.adjust(
            serde_json::from_value(data["side"].clone())?,
            serde_json::from_value(data["delta"].clone())?,
            data["reason"].as_str().context("reason")?,
        )?,
        "events" => return Ok(json!(s.game.ledger)),
        "create_named" | "replace_named" | "delete_named" => {
            ensure!(!s.running, "Pause first");
            let name = data["name"].as_str().context("Project name")?;
            if op != "create_named" {
                ensure!(data["confirmed"] == true, "Confirm the action");
            }
            if op == "delete_named" {
                library::delete(name)?;
            } else {
                library::write(name, &s.project(), op == "replace_named")?;
            }
            return info(&s);
        }
        "save" => save(&home()?.join("project.json"), &json!(s.project()))?,
        "load_named" | "new_revision" | "read_bundle" | "read_project" | "read_route" | "apply"
        | "reset" | "load" | "open" | "range" => {
            ensure!(!s.running, "Pause first");
            let p = match op {
                "load_named" => load(&library::path(data.as_str().context("Project name")?)?)?,
                "new_revision" => {
                    library::revision(s.project(), data.as_str().context("Revision")?)?
                }
                "read_bundle" => portable::restore(&selected.context("bundle")?)?,
                "read_project" => load(&selected.context("project")?)?,
                "read_route" => {
                    let imported: Routine = load(&selected.context("routine")?)?;
                    let i: usize = serde_json::from_value(data["slot"].clone())?;
                    route_project(s.project(), imported, i)?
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
                _ => {
                    let p: Project = serde_json::from_value(data)?;
                    keeps_cad_size(&s.game.season, &p.season)?;
                    p
                }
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
                if p.season.cad_offset != base.cad_offset
                    || p.season.cad_rotation != base.cad_rotation
                    || p.season.evidence.is_some() != base.evidence.is_some()
                    || p.season.hidden_parts != base.hidden_parts
                    || json!(p.season.evidence) != json!(base.evidence)
                {
                    let report = working_report(&installed(name)?, &p.season)?;
                    let state = &report["registration"]["state"];
                    ensure!(
                        state != "failed"
                            && (base
                                .evidence
                                .as_ref()
                                .is_none_or(|e| e.registration.is_none())
                                || state == "aligned"
                                // Only a layout marked provisional can report this state.
                                || state == "provisional"),
                        "E_REGISTRATION Check the definition in Edit season before applying. {}",
                        report["registration"]["issues"]
                    );
                }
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
/// Source citations open in the default browser. Only web links pass, since
/// `open` would also launch local files and apps.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Only web links can be opened".into());
    }
    // No shell on any platform, so the URL is never interpolated.
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    command
        .arg(&url)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}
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
/// Sorts dropped files into the STEP, season definition and tag layout, or fails with a message.
fn classify_drop(paths: &[PathBuf]) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let ext = |p: &PathBuf| {
        p.extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    let (mut steps, mut seasons, mut tags) = (vec![], vec![], vec![]);
    for p in paths {
        match ext(p).as_str() {
            "step" | "stp" => steps.push(p.clone()),
            "json" => {
                let v: Value = load(p)?;
                if v["tags"].is_array() {
                    &mut tags
                } else {
                    &mut seasons
                }
                .push(p.clone());
            }
            _ => anyhow::bail!(
                "Unsupported file {}. Drop a season folder or .zip, or one .step, one season .json and one tag .json",
                p.display()
            ),
        }
    }
    ensure!(
        steps.len() == 1 && seasons.len() == 1 && tags.len() == 1,
        "Drop exactly one STEP file, one season definition and one WPILib tag layout together (got {} STEP, {} season, {} tag files)",
        steps.len(),
        seasons.len(),
        tags.len()
    );
    Ok((steps.remove(0), seasons.remove(0), tags.remove(0)))
}
fn installed_name(path: &std::path::Path) -> String {
    path.file_name().unwrap().to_string_lossy().into()
}
/// Most entries and unpacked bytes a season zip may hold; real packages are far smaller.
const ZIP_MAX_ENTRIES: usize = 5_000;
const ZIP_MAX_BYTES: u64 = 1 << 30;
/// Extracts regular files and folders only, counting real bytes written rather than trusting
/// headers; refuses links, unsafe paths and anything over the limits, so a bad zip fails early.
fn unpack_zip(zip: &std::path::Path, to: &std::path::Path, max_bytes: u64) -> Result<()> {
    let mut ar = zip::ZipArchive::new(fs::File::open(zip)?)
        .with_context(|| format!("{} is not a readable zip", zip.display()))?;
    ensure!(ar.len() <= ZIP_MAX_ENTRIES, "The zip holds too many files");
    let mut left = max_bytes;
    for i in 0..ar.len() {
        let mut f = ar.by_index(i)?;
        let rel = f.enclosed_name().context("The zip has an unsafe path")?;
        ensure!(
            f.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),
            "The zip contains a link"
        );
        let dest = to.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&dest)?;
            continue;
        }
        fs::create_dir_all(dest.parent().context("The zip has an unsafe path")?)?;
        let mut out = fs::File::create_new(&dest).context("The zip repeats a file")?;
        let n = std::io::copy(&mut std::io::Read::take(&mut f, left + 1), &mut out)?;
        ensure!(
            n <= left,
            "The zip unpacks to more than {} MB",
            max_bytes >> 20
        );
        left -= n;
    }
    Ok(())
}
/// Installs the one season folder inside a zip, at its root or one level down.
fn install_zip(zip: &std::path::Path) -> Result<String> {
    let tmp = tempfile::tempdir()?;
    unpack_zip(zip, tmp.path(), ZIP_MAX_BYTES)?;
    let root = tmp.path().to_path_buf();
    let dir = if root.join("season.json").is_file() {
        root
    } else {
        let subs: Vec<_> = fs::read_dir(&root)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir() && p.file_name() != Some("__MACOSX".as_ref()))
            .collect();
        match subs.as_slice() {
            [d] if d.join("season.json").is_file() => d.clone(),
            _ => anyhow::bail!(
                "The zip must hold one season folder with season.json, apriltags.json and assets/"
            ),
        }
    };
    Ok(installed_name(&install(&dir)?))
}
/// Folder holding the bundled CLI, converter, kit and example seasons; the checkout in dev builds.
fn resources() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let bin = exe.parent().context("Missing executable directory")?;
    if bin.file_name() == Some("MacOS".as_ref()) {
        return Ok(bin.with_file_name("Resources"));
    }
    // A build run from the checkout uses its live kit: target/release keeps the copy the last
    // bundle left there, which goes stale.
    let checkout = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
    if exe.starts_with(checkout.join("target")) && checkout.join("kit").is_dir() {
        return Ok(checkout);
    }
    // Windows NSIS installs resources beside the executable.
    if bin.join("kit").is_dir() {
        return Ok(bin.into());
    }
    Ok(checkout)
}
fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    fs::create_dir(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let kind = e.file_type()?;
        if kind.is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        } else if kind.is_file() {
            fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}
/// Writes everything an outside coding agent needs to author and check a season: the CLI,
/// the STEP converter, the kit (prompt, schema, mechanics) and the example seasons.
fn write_kit(res: &std::path::Path, out: &std::path::Path) -> Result<()> {
    ensure!(
        out.symlink_metadata().is_err(),
        "{} already exists. Choose another folder or remove it",
        out.display()
    );
    let x = std::env::consts::EXE_SUFFIX;
    let cli = [
        res.join(format!("frc-sim{x}")),
        res.join(format!("target/release/frc-sim{x}")),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .context("frc-sim missing. Run cargo build --release -p frc-sim")?;
    let staging = tempfile::tempdir_in(out.parent().context("Missing destination")?)?;
    let root = staging.path();
    fs::copy(&cli, root.join(format!("frc-sim{x}")))?;
    // Dev builds have no packaged converter; their CLI falls back to the checkout's venv.
    let converter = res.join(format!("field-converter{x}"));
    if converter.is_file() {
        fs::copy(&converter, root.join(format!("field-converter{x}")))?;
    }
    // Only what an author needs: the studies and fetch scripts beside them are this project's own.
    fs::create_dir(root.join("kit"))?;
    for name in ["AGENT_PROMPT.md", "MECHANICS.md", "season.schema.json"] {
        fs::copy(res.join("kit").join(name), root.join("kit").join(name))?;
    }
    copy_tree(&res.join("seasons"), &root.join("seasons"))?;
    fs::copy(res.join("NOTICES.md"), root.join("NOTICES.md"))?;
    fs::rename(staging.keep(), out)?;
    Ok(())
}
#[tauri::command]
async fn save_kit() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| -> Result<String> {
        let parent = rfd::FileDialog::new()
            .set_title("Where to save the season kit")
            .pick_folder()
            .context("Cancelled")?;
        let out = parent.join("Fieldlab season kit");
        write_kit(&resources()?, &out)?;
        Ok(out.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}
fn build_package(
    folder: bool,
    zip: bool,
    startup: bool,
    dropped: Option<Vec<PathBuf>>,
    sample: bool,
) -> Result<String> {
    let is_zip = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let dropped = match dropped {
        Some(paths) => match paths.as_slice() {
            [dir] if dir.is_dir() => return Ok(installed_name(&install(dir)?)),
            [file] if is_zip(file) => return install_zip(file),
            _ => Some(classify_drop(&paths)?),
        },
        None => None,
    };
    if zip {
        return install_zip(&select("Season zip", &["zip"])?);
    }
    if folder {
        let path = rfd::FileDialog::new()
            .set_title("Season package")
            .pick_folder()
            .context("Cancelled")?;
        return Ok(installed_name(&install(&path)?));
    }
    let (step, def, tags) = if let Some(files) = dropped {
        files
    } else if sample {
        // The REBUILT definition and tag layout ship with the app; the FIRST field CAD does not.
        let dir = resources()?.join("samples/rebuilt");
        (
            // Browsers show FIRST's file as text, and some save it with .txt added.
            select("Field STEP", &["step", "stp", "txt"])?,
            dir.join("season.json"),
            dir.join("apriltags.json"),
        )
    } else if startup {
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
    let source = hash(&read(&step, 512 << 20)?);
    // Said now rather than after a minute of conversion.
    ensure!(
        s.evidence
            .as_ref()
            .and_then(|e| e.registration.as_ref())
            .is_none_or(|r| r.step_sha256 == source),
        "E_REGISTRATION {}{}",
        frc_sim::registration::OTHER_STEP,
        if sample {
            " Add a game → Get the field CAD from FIRST opens it."
        } else {
            ""
        }
    );
    let cache = home()?.join(format!("{source}-{}", converter()));
    prepare(&step, &cache, &CANCEL)?;
    ensure!(!CANCEL.load(Ordering::Relaxed), "Cancelled");
    // Commit point: a cancel after this line is ignored and the result reports the
    // installed package truthfully. The conversion cache is kept for the next import.
    import(&def, &tags, &cache, &out)?;
    Ok(name)
}
#[tauri::command]
async fn ingest(
    folder: bool,
    zip: Option<bool>,
    startup: bool,
    paths: Option<Vec<PathBuf>>,
    sample: Option<bool>,
) -> Result<String, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Busy".into());
    }
    CANCEL.store(false, Ordering::Relaxed);
    let r = tauri::async_runtime::spawn_blocking(move || {
        let start = Instant::now();
        let result = build_package(
            folder,
            zip.unwrap_or(false),
            startup,
            paths,
            sample.unwrap_or(false),
        )
        .map_err(|e| format!("{e:#}"));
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
#[tauri::command]
async fn mesh_tints(state: State<'_, Shared>) -> Result<Vec<(u32, Option<String>)>, String> {
    let (name, hidden) = {
        let s = state.lock().unwrap();
        (
            s.pkg.clone().ok_or("No package")?,
            s.game.season.hidden_parts.clone().unwrap_or_default(),
        )
    };
    let path = installed(&name).map_err(|e| e.to_string())?;
    frc_sim::package::mesh_tints(&path.join("assets"), &hidden).map_err(|e| e.to_string())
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
fn new_session(benchmark: bool) -> Shared {
    let p = range();
    Arc::new(Mutex::new(Session {
        parked: None,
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
    }))
}

/// Ends the background work before the process does. Waits for `Exit`, not for the window: Cmd+Q on
/// macOS and the restart after an update never close a window.
fn on_run(event: &tauri::RunEvent) {
    if matches!(event, tauri::RunEvent::Exit) {
        wind_down();
    }
}
/// An import gets a moment to stop, because it may have a temporary document to delete from the
/// user's Onshape account.
fn wind_down() {
    bench::stop();
    CANCEL.store(true, Ordering::Relaxed);
    let start = Instant::now();
    while BUSY.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(10) {
        thread::sleep(Duration::from_millis(20));
    }
}

fn main() {
    let benchmark =
        std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--benchmark"));
    let shared = new_session(benchmark);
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
    let mut context = tauri::generate_context!();
    // A backgrounded WebKit window can suspend between native conversion and
    // the WebView opening the resulting season. Keep explicit import launches
    // active. Ordinary play and performance runs use the platform default.
    let keep_active = startup_import();
    #[cfg(feature = "walkthrough")]
    let keep_active = keep_active || walkthrough_enabled();
    if keep_active {
        for window in &mut context.config_mut().app.windows {
            window.background_throttling =
                Some(tauri::utils::config::BackgroundThrottlingPolicy::Disabled);
        }
    }
    let builder = tauri::Builder::default();
    #[cfg(feature = "walkthrough")]
    let builder = builder.on_page_load(|view, event| {
        if walkthrough_enabled() && matches!(event.event(), tauri::webview::PageLoadEvent::Finished)
        {
            // FIELDLAB_WALK_SCRIPT swaps in another script for the same isolated window (tests/look.py).
            let script = std::env::var_os("FIELDLAB_WALK_SCRIPT")
                .map(|p| fs::read_to_string(p).expect("walk script"))
                .unwrap_or_else(|| include_str!("../../tests/walkthrough.js").into());
            view.eval(script).expect("native walkthrough");
            let view = view.clone();
            thread::spawn(move || attend(&view));
        }
    });
    // Automated GUI runs must not be interrupted by an update prompt.
    #[cfg(not(feature = "walkthrough"))]
    let builder = builder.setup(|app| {
        update::spawn(app.handle().clone());
        Ok(())
    });
    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            command,
            frame,
            drive_input,
            ingest,
            cancel,
            mesh,
            mesh_tints,
            open_url,
            save_kit,
            robot_cad::robot_ingest,
            robot_cad::robot_progress,
            robot_cad::robot_mesh
        ])
        .build(context)
        .unwrap()
        .run(|_, event| on_run(&event))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn season_kit_copies_cli_converter_kit_and_seasons() -> Result<()> {
        let res = tempfile::tempdir()?;
        let r = res.path();
        let x = std::env::consts::EXE_SUFFIX;
        fs::create_dir_all(r.join("kit/sub"))?;
        fs::create_dir(r.join("seasons"))?;
        for f in [
            "kit/AGENT_PROMPT.md",
            "kit/MECHANICS.md",
            "kit/season.schema.json",
            "kit/rebuilt.py",
            "kit/sub/a.json",
            "seasons/range.json",
            "NOTICES.md",
        ] {
            fs::write(r.join(f), f)?;
        }
        fs::write(r.join(format!("frc-sim{x}")), "cli")?;
        fs::write(r.join(format!("field-converter{x}")), "conv")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                r.join(format!("frc-sim{x}")),
                fs::Permissions::from_mode(0o755),
            )?;
        }
        let dest = tempfile::tempdir()?;
        let out = dest.path().join("kit");
        write_kit(r, &out)?;
        for f in [
            "kit/AGENT_PROMPT.md",
            "kit/MECHANICS.md",
            "kit/season.schema.json",
            "seasons/range.json",
            "NOTICES.md",
        ] {
            assert_eq!(fs::read_to_string(out.join(f))?, f);
        }
        // This project's own studies stay behind.
        assert!(!out.join("kit/rebuilt.py").exists() && !out.join("kit/sub").exists());
        assert_eq!(
            fs::read_to_string(out.join(format!("field-converter{x}")))?,
            "conv"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(out.join(format!("frc-sim{x}")))?
                .permissions()
                .mode();
            assert!(mode & 0o111 != 0, "CLI stays executable");
        }
        // Never overwrites, and a missing CLI fails before anything is written.
        assert!(write_kit(r, &out).is_err());
        fs::remove_file(r.join(format!("frc-sim{x}")))?;
        let other = dest.path().join("other");
        assert!(write_kit(r, &other).is_err() && !other.exists());
        Ok(())
    }
    #[test]
    fn zip_without_a_season_folder_is_refused() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let d = dir.path();
        let zip = d.join("x.zip");
        // Written in-process: GNU tar (Linux) cannot write zips, unlike bsdtar.
        let mut w = zip::ZipWriter::new(fs::File::create(&zip)?);
        w.start_file("stuff/readme.txt", zip::write::SimpleFileOptions::default())?;
        std::io::Write::write_all(&mut w, b"x")?;
        w.finish()?;
        let e = install_zip(&zip).unwrap_err().to_string();
        assert!(e.contains("one season folder"), "{e}");
        fs::write(d.join("broken.zip"), "not a zip")?;
        assert!(install_zip(&d.join("broken.zip")).is_err());
        Ok(())
    }
    #[test]
    fn zip_extraction_is_bounded_and_refuses_links_and_escapes() -> Result<()> {
        use std::io::Write;
        let dir = tempfile::tempdir()?;
        let build = |name: &str, f: &dyn Fn(&mut zip::ZipWriter<fs::File>)| -> Result<PathBuf> {
            let path = dir.path().join(name);
            let mut w = zip::ZipWriter::new(fs::File::create(&path)?);
            f(&mut w);
            w.finish()?;
            Ok(path)
        };
        let o = zip::write::SimpleFileOptions::default();
        let big = build("big.zip", &|w| {
            w.start_file("a.bin", o).unwrap();
            w.write_all(&[0; 4096]).unwrap();
        })?;
        let e = unpack_zip(&big, &dir.path().join("o1"), 1024).unwrap_err();
        assert!(e.to_string().contains("unpacks to more"), "{e}");
        assert!(unpack_zip(&big, &dir.path().join("o2"), 4096).is_ok());
        let up = build("up.zip", &|w| {
            w.start_file("../evil", o).unwrap();
        })?;
        assert!(unpack_zip(&up, &dir.path().join("o3"), 1 << 20).is_err());
        assert!(!dir.path().join("evil").exists());
        let link = build("link.zip", &|w| {
            w.add_symlink("l", "/etc/passwd", o).unwrap();
        })?;
        let e = unpack_zip(&link, &dir.path().join("o4"), 1 << 20).unwrap_err();
        assert!(e.to_string().contains("link"), "{e}");
        Ok(())
    }
    #[test]
    fn open_url_only_accepts_web_links() {
        for url in [
            "file:///etc/passwd",
            "ftp://x",
            "calc.exe",
            "javascript:1",
            "",
        ] {
            assert!(open_url(url.into()).is_err(), "{url}");
        }
    }
    #[test]
    fn desktop_lifecycle_and_corrupt_apply() {
        let s = new_session(false);
        {
            let mut session = s.lock().unwrap();
            session.input.fire = true;
            session.received = Instant::now() - Duration::from_secs(1);
            assert!(!session.fresh_input().fire);
        }
        operation(&s, "step", Value::Null).unwrap();
        assert_eq!(s.lock().unwrap().game.tick, 1);
        operation(&s, "run", Value::Null).unwrap();
        assert!(operation(&s, "aim", json!({"slot":0,"epoch":0,"enabled":true})).is_err());
        let changed = operation(&s, "aim", json!({"slot":0,"epoch":1,"enabled":true})).unwrap();
        assert_eq!(changed["project"]["season"]["robots"][0]["auto_aim"], true);
        // The test season's robots have no placing arm, so auto align can only be switched off.
        assert!(operation(&s, "align", json!({"slot":0,"epoch":1,"enabled":true})).is_err());
        let off = operation(&s, "align", json!({"slot":0,"epoch":1,"enabled":false})).unwrap();
        assert_eq!(off["project"]["season"]["robots"][0]["auto_align"], false);
        assert_eq!(s.lock().unwrap().game.tick, 1);
        assert!(operation(&s, "step", Value::Null).is_err());
        assert!(operation(&s, "reset", Value::Null).is_err());
        let dislodge = |epoch| {
            operation(&s, "dislodge", json!({"epoch":epoch,"station":0}))
                .unwrap_err()
                .to_string()
        };
        assert!(dislodge(1).contains("Pause"), "running");
        operation(&s, "pause", Value::Null).unwrap();
        assert!(dislodge(0).contains("Pause"), "stale epoch");
        assert!(!dislodge(1).contains("Pause"), "reaches the game");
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

    #[test]
    fn route_file_roundtrip_and_rejection() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("routine.json");
        let s = new_session(false);
        let route = vec![Waypoint {
            x: 2.,
            y: 2.,
            heading: 0.5,
            speed: 2.,
            wait: 5,
            action: Action::Fire,
        }];
        // Same helpers the export and import dialogs call, with save()/load() in between.
        let mut p = s.lock().unwrap().project();
        save(&file, &route_file(&mut p, 0, route.clone())?)?;
        let imported = route_project(range(), load(&file)?, 0)?;
        assert_eq!(json!(imported.season.robots[0].route), json!(route));
        assert!(route_file(&mut p, 99, route.clone()).is_err());
        // A route for another revision, version or a corrupt file leaves the session untouched.
        let before = json!(s.lock().unwrap().project());
        let mut other = range();
        other.season.revision = "other".into();
        assert!(route_project(other, load(&file)?, 0).is_err());
        let mut body: Value = load(&file)?;
        body["version"] = json!(2);
        save(&file, &body)?;
        assert!(route_project(range(), load(&file)?, 0).is_err());
        fs::write(&file, b"[1,")?;
        assert!(load::<Routine>(&file).is_err());
        assert_eq!(json!(s.lock().unwrap().project()), before);
        Ok(())
    }

    #[test]
    fn the_battery_switch_adds_typical_motors_and_the_driver_view_follows() -> Result<()> {
        let shared = new_session(false);
        let run = |op: &str, data: Value| operation(&shared, op, data);
        run("apply", {
            let mut p = shared.lock().unwrap().project();
            p.human = Some(0);
            json!(p)
        })?;
        let v = run("power", json!({"slot":0,"on":true,"charge":"Used"}))?;
        let power = &v["project"]["season"]["robots"][0]["power"];
        assert_eq!(power["battery"]["charge"], "Used");
        assert!(power["guessed"]
            .as_array()
            .unwrap()
            .contains(&json!("drive")));
        run("step", Value::Null)?;
        let r = run("run_report", json!({"slot":0}))?;
        assert_eq!(r["ticks"], 1);
        assert!(r["power"]["lowest"].as_f64().unwrap() > 11.);
        assert!(shared.lock().unwrap().game.snapshot().robots[0]
            .power
            .is_some());
        // Off keeps the motors for the next time and plays the plain robot.
        let v = run("power", json!({"slot":0,"on":false}))?;
        assert_eq!(v["project"]["season"]["robots"][0]["power"]["off"], true);
        assert!(shared.lock().unwrap().game.snapshot().robots[0]
            .power
            .is_none());
        Ok(())
    }
    #[test]
    fn dropped_files_classified_or_rejected() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let f = |name: &str, body: &str| -> Result<PathBuf> {
            let p = dir.path().join(name);
            fs::write(&p, body)?;
            Ok(p)
        };
        let step = f("field.STEP", "x")?;
        let season = f("season.json", r#"{"id":"a"}"#)?;
        let tags = f("tags.json", r#"{"tags":[]}"#)?;
        let (a, b, c) = classify_drop(&[tags.clone(), step.clone(), season.clone()])?;
        assert_eq!((a, b, c), (step.clone(), season.clone(), tags.clone()));
        assert!(classify_drop(&[step.clone(), season.clone()]).is_err());
        assert!(
            classify_drop(&[step.clone(), season.clone(), tags.clone(), step.clone()]).is_err()
        );
        assert!(classify_drop(&[step, season, f("notes.txt", "")?]).is_err());
        assert!(classify_drop(&[f("bad.json", "{")?]).is_err());
        // Two definitions and no tag layout, a folder among files, or nothing at all.
        let (stp, twin) = (f("field.stp", "x")?, f("twin.json", r#"{"id":"b"}"#)?);
        let season = dir.path().join("season.json");
        let tags = dir.path().join("tags.json");
        assert!(classify_drop(&[stp.clone(), season.clone(), twin]).is_err());
        assert!(classify_drop(&[stp.clone(), season.clone(), dir.path().into()]).is_err());
        assert!(classify_drop(&[]).is_err());
        assert_eq!(classify_drop(&[season, stp.clone(), tags])?.0, stp);
        // A drop that fails classification never reaches validation, conversion or install.
        assert!(build_package(false, false, false, Some(vec![stp]), false).is_err());
        Ok(())
    }

    #[cfg(feature = "reference")]
    #[test]
    fn bundled_rebuilt_sample_is_a_valid_definition() -> Result<()> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/rebuilt");
        let season: Season = load(&dir.join("season.json"))?;
        season.validate()?;
        season.check_tags(&load(&dir.join("apriltags.json"))?)?;
        assert_eq!(season.id, "rebuilt-fuel-study");
        // FIRST's CAD, converted on this machine, must be accepted.
        let tags = dir.join("apriltags.json");
        let report = frc_sim::package::registration(
            &season,
            &load(&tags)?,
            &dir.join("../../work/prepared"),
            &hash(&fs::read(&tags)?),
        )?;
        assert_eq!(report["state"], "aligned", "{}", report["issues"]);
        Ok(())
    }
    #[test]
    fn another_field_step_is_refused_before_conversion() -> Result<()> {
        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/rebuilt");
        let dir = tempfile::tempdir()?;
        let files = ["field.step", "season.json", "tags.json"].map(|f| dir.path().join(f));
        fs::write(&files[0], "ISO-10303-21; an export with another timestamp")?;
        let mut season: Value = load(&sample.join("season.json"))?;
        season["revision"] = "never-installed".into();
        fs::write(&files[1], serde_json::to_vec(&season)?)?;
        fs::copy(sample.join("apriltags.json"), &files[2])?;
        let refused = build_package(false, false, false, Some(files.to_vec()), false).unwrap_err();
        assert!(
            refused
                .to_string()
                .contains(frc_sim::registration::OTHER_STEP),
            "{refused:#}"
        );
        Ok(())
    }
    #[cfg(feature = "reference")]
    #[test]
    fn imported_project_restart() -> Result<()> {
        // Child processes exercise production command handling with a private library.
        let Some(stage) = std::env::var_os("FIELDLAB_RESTART_STAGE") else {
            let dir = tempfile::tempdir()?;
            for step in ["save", "load", "portable", "corrupt"] {
                let status = std::process::Command::new(std::env::current_exe()?)
                    .args(["--exact", "tests::imported_project_restart", "--nocapture"])
                    .env("HOME", dir.path())
                    .env("FIELDLAB_RESTART_STAGE", step)
                    .status()?;
                assert!(status.success(), "{step}");
            }
            return Ok(());
        };
        let library = home()?;
        let s = new_session(false);
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../work/draft9");
        if stage == "save" {
            let run = operation(
                &s,
                "experiment_run",
                json!({"epoch":1,"slot":0,"key":"speed","value":2}),
            )?;
            save(&library.join("expected-pair.json"), &run)?;
            let folder = install(&fixture)?;
            let mut config = operation(
                &s,
                "open",
                json!(folder.file_name().unwrap().to_str().unwrap()),
            )?["project"]
                .take();
            config["human"] = json!(1);
            config["seed"] = json!(237);
            let robot = &mut config["season"]["robots"][1];
            robot["profile"]["drive"] = json!("Differential");
            robot["bot"]["reaction_ticks"] = json!(17);
            robot["route"] =
                json!([{"x":2.0,"y":3.0,"heading":0.5,"speed":1.0,"wait":12,"action":"Intake"}]);
            let active = operation(&s, "apply", config)?;
            save(
                &library.join("expected.json"),
                &json!([active["project"], active["tags"]]),
            )?;
            operation(&s, "save", Value::Null)?;
            portable::write(&s.lock().unwrap().project(), &library.join("bundle"))?;
            let item = json!({"name":"test-copy"});
            assert!(operation(&s, "create_named", json!({"name":"../bad"})).is_err());
            operation(&s, "create_named", item.clone())?;
            assert!(operation(&s, "create_named", item.clone()).is_err());
            assert!(operation(&s, "delete_named", item).is_err());
            let copy = operation(&s, "new_revision", json!("custom"))?;
            assert_eq!(copy["project"]["season"]["revision"], "custom");
            assert!(operation(&s, "new_revision", json!("custom")).is_err());
        } else if stage == "portable" {
            let folder = library.join("bundle");
            let expected: Value = load(&library.join("expected.json"))?;
            let name = expected[0]["package"].as_str().unwrap();
            let base = installed(name)?;
            fs::rename(&base, library.join("old-base"))?;
            let restored = portable::restore(&folder)?;
            assert_eq!(json!(restored), expected[0]);
            assert_eq!(json!(open(&base)?.1), expected[1]);
            assert!(portable::restore(&folder).is_ok());
            fs::write(folder.join("season/assets/indices.bin"), b"corrupt")?;
            assert!(portable::restore(&folder).is_err());
            assert!(open(&base).is_ok());
        } else if stage == "load" {
            let run = operation(&s, "experiment_load", Value::Null)?;
            assert_eq!(run, load::<Value>(&library.join("expected-pair.json"))?);
            let mut corrupt = run;
            corrupt["variant"]["snapshot"]["tick"] = json!(1);
            save(&library.join("comparison.json"), &corrupt)?;
            assert!(operation(&s, "experiment_load", Value::Null).is_err());
            operation(&s, "experiment_delete", json!(true))?;
            assert!(operation(&s, "experiment_load", Value::Null)?.is_null());
            let expected: Value = load(&library.join("expected.json"))?;
            let named = operation(&s, "load_named", json!("test-copy"))?;
            assert_eq!(named["project"], expected[0]);
            let confirmed = json!({"name":"test-copy","confirmed":true});
            operation(&s, "replace_named", confirmed.clone())?;
            operation(&s, "delete_named", confirmed)?;
            assert!(library::list()?.is_empty());
            let loaded = operation(&s, "load", Value::Null)?;
            assert_eq!(json!([loaded["project"], loaded["tags"]]), expected);
            assert_eq!(loaded["tags"]["tags"].as_array().unwrap().len(), 32);
            assert_eq!(
                loaded["project"]["season"]["robots"][1]["route"][0]["wait"],
                12
            );
            operation(&s, "step", Value::Null)?;
            assert_eq!(s.lock().unwrap().game.tick, 1);
        } else {
            let before = operation(&s, "info", Value::Null)?;
            let file = library.join("project.json");
            let mut invalid: Value = load(&file)?;
            invalid["season"]["revision"] = json!("wrong");
            save(&file, &invalid)?;
            assert!(operation(&s, "load", Value::Null).is_err());
            fs::write(&file, b"{")?;
            assert!(operation(&s, "load", Value::Null).is_err());
            let after = operation(&s, "info", Value::Null)?;
            assert_eq!(after["project"], before["project"]);
            assert_eq!(after["epoch"], before["epoch"]);
        }
        Ok(())
    }
}

#[test]
fn review_requires_live_epoch_confirmation_and_alignment() {
    let mut report = json!({"valid":true,"registration":{"state":"aligned"},"evidence":{"manual_sha256":"a".repeat(64)}});
    let mut form = json!({"reviewer":"Test","scope":"Synthetic case","confirmed":true,"epoch":4});
    assert!(review_record(&form, 3, &report).is_err());
    assert_eq!(
        review_record(&form, 4, &report).unwrap()["reviewer"],
        "Test"
    );
    form["confirmed"] = json!(false);
    assert!(review_record(&form, 4, &report).is_err());
    form["confirmed"] = json!(true);
    report["registration"]["state"] = json!("failed");
    assert!(review_record(&form, 4, &report).is_err());
}
