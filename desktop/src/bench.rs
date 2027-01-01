//! The mechanism bench: a live trial the UI reads frame by frame, reports over many seeds, and the
//! user's saved benches. Everything is solved in Rust.
use super::*;
use frc_sim::{
    bench::{
        cut, materials,
        report::{self, Report, Stage},
        solve,
        sweep::{self, Sweep},
        Bench, Frame, Trial,
    },
    cad::parts,
    stats::MAX_N,
};
use std::{
    sync::{
        atomic::AtomicU64,
        mpsc::{sync_channel, Receiver, TryRecvError},
    },
    thread::JoinHandle,
};

/// Frames solved ahead of the reader: with the one waiting to be sent, 0.5 s of simulated time.
const AHEAD: usize = 49;
/// Most frames one read returns.
const BATCH: usize = 200;
const NAME: usize = 64;

/// One trial on its own thread. The channel is what holds the thread back, and dropping the
/// receiver is what ends it.
struct Live {
    frames: Receiver<(Frame, Option<Trial>)>,
    thread: JoinHandle<()>,
    done: bool,
}
impl Live {
    fn end(self) {
        drop(self.frames);
        let _ = self.thread.join();
    }
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// Counts starts and stops. Getting a run ready takes a while, and whatever was asked for since
/// then goes first.
static ASKED: AtomicU64 = AtomicU64::new(0);
/// Frames the live runs have solved, for the test that a run nobody reads waits.
#[cfg(test)]
pub(super) static SOLVED: AtomicU64 = AtomicU64::new(0);

/// A report being worked out, or the last one.
struct Job {
    done: Arc<Mutex<usize>>,
    total: usize,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Tested>>>,
}
/// A report with what it was a test of, or why there is none.
type Tested = Result<(Report, cut::Stamp), String>;
/// What a test or sweep of `b` is tied to: the sketch itself and, when it was made from a robot's
/// CAD that is still here, that revision, its setup now and the parts beside the mechanism.
fn stamp(b: &Bench, origin: Option<&cut::Origin>, tries: u32) -> cut::Stamp {
    let robot = origin.and_then(|o| {
        let dir = robot_cad::folder(&o.cad).ok()?;
        let (a, s) = frc_sim::cad::import::open(&dir).ok()?;
        Some((dir, a, s))
    });
    let cad = robot.as_ref().map(|(dir, a, s)| cut::Cad { dir, a, s });
    cut::stamp(b, origin, cad, tries)
}
static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn field<T: serde::de::DeserializeOwned>(data: &Value, name: &str) -> Result<T> {
    serde_json::from_value(data[name].clone()).with_context(|| format!("Invalid {name}"))
}

pub(super) fn ask() -> u64 {
    ASKED.fetch_add(1, Ordering::SeqCst) + 1
}
fn start(b: &Bench, seed: u32) -> Result<Value> {
    let asked = ask();
    let run = solve::Run::new(b, seed)?;
    let shape = run.shape();
    go(asked, run)?;
    Ok(json!({ "shape": shape }))
}
/// Puts a run on its thread, unless a stop or a newer start came meanwhile: then it is over
/// already.
pub(super) fn go(asked: u64, mut run: solve::Run) -> Result<()> {
    let mut live = lock(&LIVE);
    if ASKED.load(Ordering::SeqCst) != asked {
        return Ok(());
    }
    if let Some(old) = live.take() {
        old.end();
    }
    let (send, frames) = sync_channel(AHEAD);
    let thread = thread::Builder::new()
        .name("bench".into())
        .spawn(move || loop {
            let trial = run.done().then(|| run.trial());
            let last = trial.is_some();
            #[cfg(test)]
            SOLVED.fetch_add(1, Ordering::SeqCst);
            // Fails once nobody reads any more.
            if send.send((run.frame(), trial)).is_err() || last {
                return;
            }
            run.step();
        })?;
    *live = Some(Live {
        frames,
        thread,
        done: false,
    });
    Ok(())
}
fn frames(max: usize) -> Result<Value> {
    let mut slot = lock(&LIVE);
    let (mut out, mut result) = (vec![], None);
    let mut done = true;
    if let Some(live) = slot.as_mut() {
        while out.len() < max && !live.done {
            match live.frames.try_recv() {
                Ok((frame, trial)) => {
                    out.push(frame);
                    live.done = trial.is_some();
                    result = trial;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    *slot = None;
                    anyhow::bail!(
                        "E_BENCH the run stopped early because of a fault. Start it again"
                    )
                }
            }
        }
        done = live.done;
    }
    let mut v = json!({"frames": out, "done": done});
    if let Some(t) = result {
        v["trial"] = json!(t);
    }
    Ok(v)
}
/// Ends the live run and the report. Also called when the app quits.
pub(super) fn stop() {
    ask();
    if let Some(live) = lock(&LIVE).take() {
        live.end();
    }
    if let Some(job) = lock(&JOB).as_ref() {
        job.cancel.store(true, Ordering::Relaxed);
    }
}

/// Where the sketch being run came from, when it was made from CAD.
fn origin(data: &Value) -> Result<Option<cut::Origin>> {
    if data["origin"].is_null() {
        return Ok(None);
    }
    field(data, "origin").map(Some)
}
/// Seeds as a list, or how many to run from 1.
fn seeds(data: &Value) -> Result<Vec<u32>> {
    let list: Vec<u32> = match data["seeds"].as_u64() {
        Some(n) => (1..=n.min(1 + MAX_N as u64) as u32).collect(),
        None => field(data, "seeds")?,
    };
    ensure!(
        (1..=MAX_N).contains(&list.len()),
        "E_BENCH_TRIALS run 1 to {MAX_N} trials"
    );
    Ok(list)
}
fn begin(b: Bench, origin: Option<cut::Origin>, seeds: Vec<u32>) -> Result<()> {
    solve::check(&b)?;
    let job = Job {
        done: Arc::default(),
        total: seeds.len(),
        cancel: Arc::default(),
        result: Arc::default(),
    };
    let (done, cancel, result) = (job.done.clone(), job.cancel.clone(), job.result.clone());
    let mut slot = lock(&JOB);
    if let Some(old) = slot.as_ref() {
        old.cancel.store(true, Ordering::Relaxed);
    }
    thread::Builder::new()
        .name("bench report".into())
        .spawn(move || {
            let count = |n: usize| {
                let mut done = lock(&done);
                *done = n.max(*done);
            };
            // The stamp is taken before the trials: it is of what they are about to run on.
            let run = || {
                let tied = stamp(&b, origin.as_ref(), seeds.len() as u32);
                report::run(&b, &seeds, &cancel, &count).map(|r| (r, tied))
            };
            let out =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| {
                    Err(anyhow::anyhow!(
                        "E_BENCH a trial stopped early because of a fault"
                    ))
                });
            *lock(&result) = Some(out.map_err(|e| format!("{e:#}")));
        })?;
    *slot = Some(job);
    Ok(())
}
fn status() -> Value {
    let slot = lock(&JOB);
    let Some(job) = slot.as_ref() else {
        return json!({"done": 0, "total": 0});
    };
    let mut v = json!({"done": *lock(&job.done), "total": job.total});
    match &*lock(&job.result) {
        Some(Ok((r, tied))) => {
            v["report"] = json!(r);
            v["stamp"] = json!(tied);
        }
        Some(Err(e)) => v["error"] = json!(e),
        None => {}
    }
    v
}

/// A sweep in the background, like a report: one at a time, and a new one stops the old.
struct SweepJob {
    done: Arc<Mutex<usize>>,
    total: usize,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<sweep::Swept, String>>>>,
}
static SWEEP: Mutex<Option<SweepJob>> = Mutex::new(None);
fn begin_sweep(b: Bench, origin: Option<cut::Origin>, s: Sweep, seeds: Vec<u32>) -> Result<()> {
    solve::check(&b)?;
    // Refusals that need no trial come back at once.
    sweep::current(&b, &s)?;
    ensure!(
        (2..=sweep::MOST).contains(&s.values.len()),
        "E_SWEEP try 2 to {} values",
        sweep::MOST
    );
    let job = SweepJob {
        done: Arc::default(),
        total: seeds.len() * s.values.len(),
        cancel: Arc::default(),
        result: Arc::default(),
    };
    let (done, cancel, result) = (job.done.clone(), job.cancel.clone(), job.result.clone());
    let mut slot = lock(&SWEEP);
    if let Some(old) = slot.as_ref() {
        old.cancel.store(true, Ordering::Relaxed);
    }
    thread::Builder::new()
        .name("bench sweep".into())
        .spawn(move || {
            let count = |n: usize| {
                let mut done = lock(&done);
                *done = n.max(*done);
            };
            let run = || {
                let tied = stamp(&b, origin.as_ref(), seeds.len() as u32);
                sweep::run(&b, &s, &seeds, &cancel, &count).map(|mut w| {
                    w.stamp = Some(tied);
                    w
                })
            };
            let out =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| {
                    Err(anyhow::anyhow!(
                        "E_BENCH a trial stopped early because of a fault"
                    ))
                });
            *lock(&result) = Some(out.map_err(|e| format!("{e:#}")));
        })?;
    *slot = Some(job);
    Ok(())
}
fn sweep_status() -> Value {
    let slot = lock(&SWEEP);
    let Some(job) = slot.as_ref() else {
        return json!({"done": 0, "total": 0});
    };
    let mut v = json!({"done": *lock(&job.done), "total": job.total});
    match &*lock(&job.result) {
        Some(Ok(r)) => v["swept"] = json!(r),
        Some(Err(e)) => v["error"] = json!(e),
        None => {}
    }
    v
}

fn presets(season: &Season) -> Value {
    let motors: Vec<Value> = (parts::catalog().motors.iter())
        .map(|m| {
            json!({"id": m.id, "label": m.label, "free_speed": m.free_speed,
                "stall_torque": m.stall_torque, "stall_current": m.stall_current,
                "basis": m.basis, "source": m.source})
        })
        .collect();
    // The open game's own pieces come first: a mechanism is for the game being played.
    let examples = season.bench_examples.clone().filter(|v| !v.is_empty());
    json!({"examples": examples.unwrap_or_else(materials::examples), "treads": materials::treads(),
        "pieces": materials::pieces(), "game": materials::of_season(season),
        "game_name": season.id, "motors": motors})
}

// ---- saved benches

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    name: String,
    bench: Bench,
    /// Where it came from and what was found on it, for the cut list. A sketch made by hand has
    /// no origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<cut::Origin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    report: Option<Report>,
    /// What the report was a test of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<cut::Stamp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sweeps: Vec<sweep::Swept>,
}
fn directory() -> Result<PathBuf> {
    let path = home()?.join("benches");
    fs::create_dir_all(&path)?;
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "Expected a local benches folder"
    );
    Ok(path)
}
/// The name as it is shown, and its file. The file is named by a hash, so a name can be any text,
/// and two that differ only in capitals are the same bench on every system.
fn place(data: &Value) -> Result<(String, PathBuf)> {
    let name = data["name"].as_str().unwrap_or_default().trim().to_owned();
    ensure!(
        (1..=NAME).contains(&name.chars().count()) && !name.chars().any(char::is_control),
        "Give the bench a name of up to {NAME} characters"
    );
    let id = &hash(name.to_lowercase().as_bytes())[..32];
    Ok((name, directory()?.join(format!("{id}.json"))))
}
/// Every saved mechanism with its history.
pub(super) fn proofs() -> Result<Vec<cut::Proof>> {
    Ok(saved()?
        .into_iter()
        .map(|s| cut::Proof {
            bench: s.bench,
            origin: s.origin,
            report: s.report,
            stamp: s.stamp,
            sweeps: s.sweeps,
        })
        .collect())
}
fn list() -> Result<Value> {
    Ok(json!(saved()?))
}
fn saved() -> Result<Vec<Saved>> {
    let mut all: Vec<Saved> = fs::read_dir(directory()?)?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            load(&e.path())
                .map_err(|x| eprintln!("Saved bench skipped: {x:#}"))
                .ok()
        })
        .collect();
    all.sort_by_key(|s| s.name.to_lowercase());
    Ok(all)
}
/// Brings a saved mechanism up to the newest revision of its robot that is on this computer.
fn follow(data: &Value) -> Result<Value> {
    let (name, _) = place(data)?;
    let all = saved()?;
    let s = (all.into_iter().find(|s| s.name == name))
        .context("That bench is not saved here any more")?;
    let origin = s.origin.clone().context("E_FOLLOW this mechanism was sketched by hand, not made from CAD, so there is nothing to follow")?;
    let mut proof = cut::Proof {
        bench: s.bench,
        origin: s.origin,
        report: s.report,
        stamp: s.stamp,
        sweeps: s.sweeps,
    };
    // Every import with the record of the revision it came from, newest first.
    let mut records = vec![];
    for e in fs::read_dir(robot_cad::library()?)?.flatten() {
        let Some(id) = e
            .file_name()
            .into_string()
            .ok()
            .filter(|n| robot_cad::valid(n))
        else {
            continue;
        };
        let dir = robot_cad::folder(&id)?;
        let Some(c) = frc_sim::cad::revise::record(&dir).filter(|c| c.to == id) else {
            continue;
        };
        let when = fs::metadata(dir.join(frc_sim::cad::revise::RECORD))
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        records.push((when, dir, c));
    }
    records.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    // The revisions to go through when the caller says where to: the chain that leads from this
    // mechanism's own revision to that one. Otherwise the newest at each step.
    let route: Option<Vec<String>> = match data["to"].as_str() {
        None => None,
        Some(to) => {
            let dir = robot_cad::folder(to)?;
            let (_, setup) = frc_sim::cad::import::open(&dir)?;
            let before = frc_sim::cad::revise::ancestors(&setup);
            let k = (before.iter().position(|x| x.0 == origin.cad)).context(
                "E_FOLLOW this mechanism was not made from an earlier revision of that robot",
            )?;
            let mut ids: Vec<String> = before[..k].iter().rev().map(|x| x.0.clone()).collect();
            ids.push(to.to_string());
            Some(ids)
        }
    };
    // From revision to revision, as far as the imports here go.
    let (mut at, mut notes, mut unchanged, mut robot) = (origin.cad, vec![], true, None);
    // With a place to go, one step for each revision on the way, and every one of them must be
    // here. Without, as far as the records go.
    let steps = route.as_ref().map_or(records.len(), Vec::len);
    for step in 0..steps {
        let wanted = route.as_ref().map(|r| &r[step]);
        let next: Vec<&(
            std::time::SystemTime,
            PathBuf,
            frc_sim::cad::revise::Carried,
        )> = (records.iter())
            .filter(|r| r.2.from == at && wanted.is_none_or(|id| *id == r.2.to))
            .collect();
        let Some((_, dir, carried)) = next.first() else {
            ensure!(
                route.is_none(),
                "E_FOLLOW the record of a revision between this mechanism's and that one is not on this computer any more, so the mechanism cannot be brought over part by part. Make the sketch again from this revision: step 2, choose its parts, To Prototype"
            );
            break;
        };
        let (a, setup) = frc_sim::cad::import::open(dir)?;
        if next.len() > 1 {
            notes.push(format!(
                "{} imports here are revisions of the same one. This went to the newest, {}. The others: {}.",
                next.len(),
                a.source.name,
                next[1..]
                    .iter()
                    .filter_map(|r| frc_sim::cad::import::open(&r.1).ok())
                    .map(|(a, _)| a.source.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let c = cut::Cad {
            dir,
            a: &a,
            s: &setup,
        };
        let f = cut::follow(&proof, carried, c)?;
        proof = f.proof;
        unchanged &= f.unchanged;
        // What the last step says is what holds now; what earlier steps said is kept after it.
        notes.splice(0..0, f.notes);
        at.clone_from(&carried.to);
        robot = Some(a.source.name);
    }
    let robot = robot.context("E_FOLLOW there is no later revision of this robot here. Import one in From CAD and say which robot it replaces")?;
    Ok(
        json!({"name": name, "bench": proof.bench, "origin": proof.origin,
        "report": proof.report, "stamp": proof.stamp, "sweeps": proof.sweeps,
        "unchanged": unchanged, "notes": notes, "robot": robot}),
    )
}
fn save_bench(data: &Value) -> Result<Value> {
    let (name, file) = place(data)?;
    let bench: Bench = field(data, "bench")?;
    if file.symlink_metadata().is_ok() {
        ensure!(
            data["replace"] == true,
            "There is already a bench called {name}. Choose another name or replace it"
        );
    }
    let opt =
        |k: &str| -> Result<Option<Value>> { Ok((!data[k].is_null()).then(|| data[k].clone())) };
    let saved = Saved {
        name,
        bench,
        origin: opt("origin")?
            .map(serde_json::from_value)
            .transpose()
            .context("Invalid origin")?,
        report: opt("report")?
            .map(serde_json::from_value::<Report>)
            .transpose()
            .context("Invalid report")?
            .map(|r| Report { runs: vec![], ..r }),
        stamp: opt("stamp")?
            .map(serde_json::from_value)
            .transpose()
            .context("Invalid stamp")?,
        sweeps: opt("sweeps")?
            .map(serde_json::from_value)
            .transpose()
            .context("Invalid sweeps")?
            .unwrap_or_default(),
    };
    ensure!(
        robot_cad::reads_back(&saved)?,
        "E_BENCH this bench is too large to save, or a number in it is"
    );
    save(&file, &saved)?;
    list()
}

fn findings(season: &Season, data: &Value) -> Result<(usize, Vec<frc_sim::cad::Finding>)> {
    let (b, r): (Bench, Report) = (field(data, "bench")?, field(data, "report")?);
    let (slot, stage): (usize, Stage) = (field(data, "slot")?, field(data, "stage")?);
    let robot = season.robots.get(slot);
    let robot = robot.context("E_SLOT the game has no such robot")?;
    Ok((slot, report::robot_patch(&b, &r, robot, stage)?))
}
/// Turns deforming pieces on or off in the open game. Pieces that do not say how soft they are get
/// an estimate, which the returned `soft_notes` name.
fn soft(shared: &Shared, enabled: bool) -> Result<Value> {
    let mut notes = vec![];
    let mut out = robot_cad::swap(shared, |season| {
        let mut season = season.clone();
        if enabled {
            notes = materials::fill_soft(&mut season);
        }
        // Left out when off, so a game that never used it stays the same file.
        season.soft_pieces = enabled.then_some(true);
        Ok(season)
    })?;
    out["soft_notes"] = json!(notes);
    Ok(out)
}

pub(super) fn operation(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    Ok(match op {
        "soft" => soft(
            shared,
            data["enabled"].as_bool().context("Invalid enabled")?,
        )?,
        "bench_presets" => presets(&shared.lock().unwrap().game.season.clone()),
        "bench_sweep" => {
            begin_sweep(
                field(&data, "bench")?,
                origin(&data)?,
                field(&data, "sweep")?,
                seeds(&data)?,
            )?;
            Value::Null
        }
        "bench_sweep_status" => sweep_status(),
        "bench_sweep_set" => {
            let (b, s, value): (Bench, Sweep, f32) = (
                field(&data, "bench")?,
                field(&data, "sweep")?,
                field(&data, "value")?,
            );
            let next = sweep::set(&b, &s, value)?;
            solve::check(&next)?;
            json!(next)
        }
        "bench_sweep_stop" => {
            if let Some(job) = lock(&SWEEP).as_ref() {
                job.cancel.store(true, Ordering::Relaxed);
            }
            Value::Null
        }
        "bench_wheels" => {
            let (b, id, spans): (Bench, String, Vec<[f32; 2]>) = (
                field(&data, "bench")?,
                field(&data, "id")?,
                field(&data, "spans")?,
            );
            json!(frc_sim::bench::wheels(&b, &id, &spans)?)
        }
        "bench_follow" => follow(&data)?,
        "bench_check" => {
            solve::check(&serde_json::from_value(data)?)?;
            Value::Null
        }
        "bench_start" => start(&field(&data, "bench")?, field(&data, "seed")?)?,
        "bench_frames" => frames(field::<usize>(&data, "max")?.clamp(1, BATCH))?,
        "bench_stop" => {
            stop();
            Value::Null
        }
        "bench_report" => {
            begin(field(&data, "bench")?, origin(&data)?, seeds(&data)?)?;
            Value::Null
        }
        "bench_report_status" => status(),
        "bench_findings" => {
            let season = shared.lock().unwrap().game.season.clone();
            json!(findings(&season, &data)?.1)
        }
        "bench_apply" => {
            let skip: Vec<String> = field(&data, "skip")?;
            robot_cad::swap(shared, |season| {
                let (slot, found) = findings(season, &data)?;
                let mut season = season.clone();
                season.robots[slot] = report::write(&season.robots[slot], &found, &skip)?;
                Ok(season)
            })?
        }
        "bench_list" => list()?,
        "bench_save" => save_bench(&data)?,
        "bench_delete" => {
            let (_, file) = place(&data)?;
            ensure!(
                file.symlink_metadata().is_ok_and(|m| m.is_file()),
                "That bench is not saved here any more"
            );
            fs::remove_file(file)?;
            list()?
        }
        _ => anyhow::bail!("Unknown command"),
    })
}
