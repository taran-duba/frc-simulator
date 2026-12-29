//! The mechanism bench: a live trial the UI reads frame by frame, reports over many seeds, and the
//! user's saved benches. Everything is solved in Rust.
use super::*;
use frc_sim::{
    bench::{
        materials,
        report::{self, Report, Stage},
        solve, Bench, Frame, Trial,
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
    result: Arc<Mutex<Option<Result<Report, String>>>>,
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
fn begin(b: Bench, seeds: Vec<u32>) -> Result<()> {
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
            let run = || report::run(&b, &seeds, &cancel, &count);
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
        Some(Ok(r)) => v["report"] = json!(r),
        Some(Err(e)) => v["error"] = json!(e),
        None => {}
    }
    v
}

fn presets() -> Value {
    let motors: Vec<Value> = (parts::catalog().motors.iter())
        .map(|m| {
            json!({"id": m.id, "label": m.label, "free_speed": m.free_speed,
                "stall_torque": m.stall_torque, "stall_current": m.stall_current,
                "basis": m.basis, "source": m.source})
        })
        .collect();
    json!({"examples": materials::examples(), "treads": materials::treads(),
        "pieces": materials::pieces(), "motors": motors})
}

// ---- saved benches

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    name: String,
    bench: Bench,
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
fn list() -> Result<Value> {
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
    Ok(json!(all))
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
    let saved = Saved { name, bench };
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
        "bench_presets" => presets(),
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
            begin(field(&data, "bench")?, seeds(&data)?)?;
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
