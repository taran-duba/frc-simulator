//! Background experiment jobs on the core multi-seed engine.
//!
//! `start` takes a plan built from a copy of the project, spawns one coordinator thread and
//! returns at once. The coordinator calls the core `run_with`, `run_sweep_with` or
//! `run_range_with`, which runs the
//! trials on its own bounded scoped pool, and saves the record in the library when it finishes.
//! The project lock is never held by a job: the plan already owns its seasons.
//!
//! Policy: at most one job runs at a time. A second `start` while one is queued or running is
//! refused with the running job's id and progress. Queueing was not chosen because a queued job
//! would run a project copy the user may since have changed, and because a refusal is visible
//! where a queue is not.
use super::request::Plan;
use super::store::{new_id, timestamp, Entry, Store};
use super::*;
use anyhow::bail;
use frc_sim::advice;
use frc_sim::experiment::{
    self as xp,
    metrics::{LedgerEvent, TrialMetrics},
    ArmId, ExperimentSpec, Kind, Options, Provenance, Run, Status, Stop, Trial,
};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// The per-trial function. Production uses `experiment::simulate`; tests inject failures.
pub(crate) type TrialFn =
    Arc<dyn Fn(&Season, u32, usize, &AtomicBool, bool) -> Result<Run, Stop> + Send + Sync>;
/// Finished jobs kept for `experiment_status`.
const KEEP_FINISHED: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    Queued,
    Running,
    Complete,
    Cancelled,
    Failed,
}
impl State {
    fn active(self) -> bool {
        matches!(self, State::Queued | State::Running)
    }
}
#[derive(Debug, Clone, serde::Serialize)]
struct JobFailure {
    seed: u32,
    /// Baseline or Variant for experiments; absent for sweeps.
    arm: Option<ArmId>,
    error: String,
}
struct Inner {
    state: State,
    completed: usize,
    finished: Option<Duration>,
    /// Experiments: metrics of finished trials by seed, for the partial summary.
    pairs: BTreeMap<u32, [Option<TrialMetrics>; 2]>,
    /// Ledgers of the finished matches the advice about the game is read from, by seed.
    played: BTreeMap<u32, Vec<Event>>,
    failures: Vec<JobFailure>,
    record: Option<Entry>,
    record_status: Option<Status>,
    message: Option<String>,
}
struct Job {
    id: String,
    /// Unique across launches, unlike `id`; stored with the saved record.
    run: String,
    kind: Kind,
    name: String,
    total: usize,
    threads: usize,
    started: Instant,
    cancel: AtomicBool,
    /// Experiments: spec and provenance for the partial summary.
    partial: Option<(Arc<ExperimentSpec>, Provenance)>,
    inner: Mutex<Inner>,
}
impl Job {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while holding the lock leaves plain data behind; keep reporting it.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn finish(&self, state: State, message: Option<String>) {
        let mut inner = self.lock();
        inner.state = state;
        inner.finished = Some(self.started.elapsed());
        if message.is_some() {
            inner.message = message;
        }
    }
    fn status(&self) -> Value {
        let inner = self.lock();
        let elapsed = inner
            .finished
            .unwrap_or_else(|| self.started.elapsed())
            .as_secs_f64();
        // Statistics over the seeds finished in both arms so far, from the core summarizer.
        let partial = self
            .partial
            .as_ref()
            .filter(|_| inner.record.is_none())
            .map(|(spec, provenance)| {
                let trials: Vec<Trial> = inner
                    .pairs
                    .iter()
                    .flat_map(|(seed, arms)| {
                        arms.iter().enumerate().map(move |(i, m)| Trial {
                            seed: *seed,
                            arm: if i == 0 {
                                ArmId::Baseline
                            } else {
                                ArmId::Variant
                            },
                            config: String::new(),
                            error: None,
                            metrics: m.clone(),
                        })
                    })
                    .collect();
                xp::summarize(spec, &trials, provenance)
            })
            .filter(|s| s.pairs > 0);
        json!({"job":self.id,"run":self.run,"state":inner.state,"kind":self.kind,"name":self.name,
            "completed":inner.completed,"total":self.total,"threads":self.threads,
            "elapsed_s":elapsed,"cancel_requested":self.cancel.load(Ordering::Relaxed),
            "failures":inner.failures,"partial":partial,"record":inner.record,
            "record_status":inner.record_status,"message":inner.message})
    }
}

pub(crate) struct Lab {
    pub(crate) store: Store,
    trial: TrialFn,
    build: Option<String>,
    jobs: Mutex<(u64, Vec<Arc<Job>>)>,
    /// The destination an export of this record id refused because a file was there. A
    /// confirmed `replace` writes to it without asking for the destination again.
    pending_export: Mutex<Option<(String, std::path::PathBuf)>>,
}
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".into())
}
impl Lab {
    pub(crate) fn new(store: Store, trial: TrialFn, build: Option<String>) -> Lab {
        Lab {
            store,
            trial,
            build,
            jobs: Mutex::new((0, vec![])),
            pending_export: Mutex::new(None),
        }
    }
    /// Remembers (or with `None` forgets) the destination a refused export chose.
    pub(crate) fn hold_export(&self, pending: Option<(String, std::path::PathBuf)>) {
        *self
            .pending_export
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = pending;
    }
    /// The destination a refused export of `id` chose, once.
    pub(crate) fn take_export(&self, id: &str) -> Option<std::path::PathBuf> {
        let mut held = self
            .pending_export
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match held.take() {
            Some((held_id, path)) if held_id == id => Some(path),
            other => {
                *held = other;
                None
            }
        }
    }
    fn table(&self) -> std::sync::MutexGuard<'_, (u64, Vec<Arc<Job>>)> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn find(&self, data: &Value) -> Result<Option<Arc<Job>>> {
        let table = self.table();
        if data.is_null() || data.get("job").is_none_or(Value::is_null) {
            return Ok(table.1.last().cloned());
        }
        let id = data["job"].as_str().context("E_JOB job must be a job id")?;
        Ok(Some(
            table
                .1
                .iter()
                .find(|j| j.id == id)
                .cloned()
                .with_context(|| {
                    format!("E_JOB no experiment job {id} in this session. Saved experiments are in the experiment list")
                })?,
        ))
    }
    /// Status of a job, or of the most recent one when `data` names none. Null when no job ran.
    pub(crate) fn status(&self, data: &Value) -> Result<Value> {
        Ok(self.find(data)?.map_or(Value::Null, |j| j.status()))
    }
    /// Asks a job to stop. Finished trials are kept and saved. Idempotent.
    pub(crate) fn cancel(&self, data: &Value) -> Result<Value> {
        let job = self
            .find(data)?
            .context("E_JOB no experiment job has run in this session")?;
        if job.lock().state.active() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        Ok(job.status())
    }
    /// Starts a job and returns its status at once.
    pub(crate) fn start(&self, plan: Plan, threads: usize) -> Result<Value> {
        let mut table = self.table();
        if let Some(running) = table.1.iter().find(|j| j.lock().state.active()) {
            let done = running.lock().completed;
            bail!(
                "E_BUSY experiment {} ({}) is still running: {done} of {} trials done. Wait for it to finish or cancel it, then start again",
                running.id,
                running.name,
                running.total
            );
        }
        table.0 += 1;
        let partial = match &plan {
            Plan::Experiment { spec, .. } => {
                let (baseline, variant) = (
                    xp::robot_provenance(&spec.baseline.season),
                    xp::robot_provenance(&spec.variant.season),
                );
                let inputs = if baseline
                    .iter()
                    .chain(&variant)
                    .any(|r| r.inputs == xp::Inputs::Uncertain)
                {
                    xp::Inputs::Uncertain
                } else {
                    xp::Inputs::Nominal
                };
                Some((
                    Arc::new((**spec).clone()),
                    Provenance {
                        inputs,
                        baseline,
                        variant,
                    },
                ))
            }
            Plan::Sweep { .. } | Plan::Range { .. } => None,
        };
        let job = Arc::new(Job {
            id: format!("job-{}", table.0),
            run: new_id(b"run"),
            kind: plan.kind(),
            name: plan.name().into(),
            total: plan.total(),
            threads,
            started: Instant::now(),
            cancel: AtomicBool::new(false),
            partial,
            inner: Mutex::new(Inner {
                state: State::Queued,
                completed: 0,
                finished: None,
                pairs: BTreeMap::new(),
                played: BTreeMap::new(),
                failures: vec![],
                record: None,
                record_status: None,
                message: None,
            }),
        });
        let (worker, store, trial, build) = (
            job.clone(),
            self.store.clone(),
            self.trial.clone(),
            self.build.clone(),
        );
        std::thread::Builder::new()
            .name(format!("experiment-{}", job.id))
            .spawn(move || {
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    execute(&worker, plan, &store, &trial, build)
                }));
                match outcome {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => worker.finish(State::Failed, Some(format!("{e:#}"))),
                    Err(payload) => worker.finish(
                        State::Failed,
                        Some(format!(
                            "E_INTERNAL the experiment stopped on an internal error ({}). Nothing was saved; the project is unaffected",
                            panic_text(&*payload)
                        )),
                    ),
                }
            })
            .context("E_THREAD could not start the experiment thread")?;
        // Keep the newest finished jobs and every active one.
        let finished: Vec<usize> = (0..table.1.len())
            .filter(|&i| !table.1[i].lock().state.active())
            .collect();
        if finished.len() >= KEEP_FINISHED {
            let oldest = finished[0];
            table.1.remove(oldest);
        }
        table.1.push(job.clone());
        drop(table);
        Ok(job.status())
    }
}

/// A kept event as the engine's own type, which the advice reads.
fn event(e: LedgerEvent) -> Event {
    Event {
        id: e.id,
        tick: e.tick,
        phase: e.phase,
        kind: e.kind,
        robot: e.robot,
        piece: e.piece,
        side: e.side,
        delta: e.delta,
    }
}
/// What the job's own matches of the first design show about the game. `None` when no full
/// match was kept: one robot alone leaves most of any game unused.
fn seen(job: &Job, season: &Season) -> Option<Value> {
    let played = std::mem::take(&mut job.lock().played);
    let full = (0..2).all(|side| season.robots.iter().any(|r| r.side == side));
    if played.is_empty() || !full {
        return None;
    }
    let matches: Vec<advice::Played> = played
        .values()
        .map(|ledger| advice::Played { ledger })
        .collect();
    Some(json!({"matches":matches.len(),"found":advice::matches(season, &matches)}))
}

/// Runs one job on the calling (coordinator) thread and saves its record.
fn execute(
    job: &Job,
    plan: Plan,
    store: &Store,
    trial: &TrialFn,
    build: Option<String>,
) -> Result<()> {
    job.lock().state = State::Running;
    let progress = |p: xp::Progress| job.lock().completed = p.completed;
    let options = Options {
        threads: Some(job.threads),
        cancel: &job.cancel,
        progress: Some(&progress),
        keep_events: None,
        build,
        created: Some(timestamp()),
    };
    // Records every finished trial for status and the partial summary, then hands the outcome
    // (or the panic) on to the core pool, which records it in the same way.
    let observe = |season: &Season,
                   seed: u32,
                   arm: Option<ArmId>,
                   cancel: &AtomicBool,
                   slot: usize,
                   keep: bool,
                   watch: bool| {
        let mut result = catch_unwind(AssertUnwindSafe(|| {
            trial(season, seed, slot, cancel, keep || watch)
        }));
        if let (true, Ok(Ok(run))) = (watch, &mut result) {
            let events = if keep {
                run.events.clone()
            } else {
                run.events.take()
            };
            let events = events.unwrap_or_default().into_iter().map(event).collect();
            job.lock().played.insert(seed, events);
        }
        let error = match &result {
            Ok(Ok(run)) => {
                if let Some(arm) = arm {
                    job.lock().pairs.entry(seed).or_default()[arm as usize] =
                        Some(run.metrics.clone());
                }
                None
            }
            Ok(Err(Stop::Failed(e))) => Some(e.clone()),
            Ok(Err(Stop::Cancelled)) => None,
            Err(payload) => Some(format!("Engine panic: {}", panic_text(&**payload))),
        };
        if let Some(error) = error {
            job.lock().failures.push(JobFailure { seed, arm, error });
        }
        match result {
            Ok(outcome) => outcome,
            Err(payload) => resume_unwind(payload),
        }
    };
    let (bytes, status, kept, advice) = match plan {
        Plan::Experiment { spec, .. } => {
            let record = xp::run_with(&spec, &options, |season, seed, slot, cancel, keep| {
                let arm = if std::ptr::eq(season, &spec.baseline.season) {
                    ArmId::Baseline
                } else {
                    ArmId::Variant
                };
                let watch = arm == ArmId::Baseline;
                observe(season, seed, Some(arm), cancel, slot, keep, watch)
            })?;
            (
                serde_json::to_vec_pretty(&record)?,
                record.status,
                record.trials.len(),
                seen(job, &spec.baseline.season),
            )
        }
        Plan::Sweep { spec, .. } => {
            let record =
                xp::sweep::run_sweep_with(&spec, &options, |season, seed, slot, cancel, keep| {
                    observe(season, seed, None, cancel, slot, keep, false)
                })?;
            let kept = record.points.first().map_or(0, |p| p.trials.len());
            (
                serde_json::to_vec_pretty(&record)?,
                record.status,
                kept,
                None,
            )
        }
        Plan::Range { spec, .. } => {
            let record =
                xp::range::run_range_with(&spec, &options, |season, seed, slot, cancel, keep| {
                    // The core asks for the events of the first design's matches as designed.
                    observe(season, seed, None, cancel, slot, false, keep)
                })?;
            match record {
                Some(record) => (
                    serde_json::to_vec_pretty(&record)?,
                    record.status,
                    record.seeds.len(),
                    seen(job, &spec.baseline),
                ),
                None => (vec![], Status::Cancelled, 0, None),
            }
        }
    };
    if kept == 0 {
        // Cancelled before any seed finished: there is nothing to keep.
        job.finish(
            State::Cancelled,
            Some("Cancelled before any seed finished. Nothing was saved".into()),
        );
        return Ok(());
    }
    let entry = store.save(&bytes, Some(&job.run), advice)?;
    let (state, message) = match status {
        Status::Complete => (State::Complete, None),
        Status::Partial => (
            State::Complete,
            Some(format!(
                "Finished with {} failed trial(s); the statistics leave those seeds out. See failures",
                job.lock().failures.len()
            )),
        ),
        Status::Cancelled => (
            State::Cancelled,
            Some(format!(
                "Cancelled. The {} finished seed(s) were saved; the statistics cover only those",
                entry.covered
            )),
        ),
    };
    {
        let mut inner = job.lock();
        inner.record_status = Some(status);
        inner.record = Some(entry);
    }
    job.finish(state, message);
    Ok(())
}
