//! Many trials of one bench, summed up, and what they say about a robot.
use super::*;
use crate::cad::{Basis, Finding};
use crate::model::Robot;
use crate::stats;
use anyhow::{bail, ensure, Result};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Mutex,
};

/// Fewest trials a robot's numbers may be taken from.
pub const FEWEST: usize = 10;
/// Current worth pointing out when a motor has no limit set, A: twice the largest FRC branch breaker,
/// which trips within seconds of it.
const BREAKER: f32 = 80.;
/// How long a jam blocks the shooter when the robot does not say, ticks. An assumption: a bench
/// shows that a piece sticks, not how long a driver takes to clear it.
const JAM: f32 = 100.;

record!(Spread {
    mean: f32,
    median: f32,
    /// Absent for a single value.
    #[serde(default, skip_serializing_if="Option::is_none")] sd:Option<f32>,
    min: f32,
    max: f32
});
record!(Report {
    name: String,
    trials: u32,
    pieces: u32,
    fed: u32,
    stalled: u32,
    jammed: u32,
    lost: u32,
    missed: u32,
    /// Share of all pieces that got through, and its 95 % interval. The interval counts trials,
    /// not pieces, because pieces in one trial affect each other.
    success: f32,
    low: f32,
    high: f32,
    /// First roller or belt contact to the goal line, s.
    #[serde(default, skip_serializing_if="Option::is_none")] feed:Option<Spread>,
    /// Speed crossing the goal line, m/s, and its angle above level, rad (either way along X).
    #[serde(default, skip_serializing_if="Option::is_none")] speed:Option<Spread>,
    #[serde(default, skip_serializing_if="Option::is_none")] angle:Option<Spread>,
    /// Pieces a second between the first and last through, over trials where two or more were.
    /// Never faster than they were fed.
    #[serde(default, skip_serializing_if="Option::is_none")] per_second:Option<f32>,
    /// Largest squash of any piece, as a fraction of its smallest size.
    squash: f32,
    /// Per roller, then per belt: the worst of all trials.
    loads: Vec<RollerLoad>,
    /// What to look at, in plain words.
    warnings: Vec<String>,
    /// Every trial, in the order the seeds were given.
    runs: Vec<Trial>
});
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Intake,
    Feed,
    Shooter,
}

/// A finished trial and when each piece got through.
type Done = (Trial, Vec<f64>);

/// Runs every seed, on as many threads as there are cores, and sums them up. The result does not
/// depend on the threads. `progress` is told how many trials are done.
pub fn run(
    b: &Bench,
    seeds: &[u32],
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Report> {
    ensure!(
        (1..=stats::MAX_N).contains(&seeds.len()),
        "E_BENCH_TRIALS a report takes 1 to {} seeds, not {}",
        stats::MAX_N,
        seeds.len()
    );
    let mut once = seeds.to_vec();
    once.sort_unstable();
    once.dedup();
    ensure!(
        once.len() == seeds.len(),
        "E_BENCH_TRIALS a seed is listed twice, which would count the same trial twice"
    );
    solve::check(b)?;
    let body = solve::piece(b, solve::SUBSTEPS)?;
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let slots = Mutex::new(vec![None::<Done>; seeds.len()]);
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(seeds.len());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some(seed) = seeds.get(k) else { return };
                let mut r = solve::Run::prepared(b, *seed, &body);
                while !r.done() {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    r.step();
                }
                slots.lock().unwrap()[k] = Some((r.trial(), r.passed()));
                progress(done.fetch_add(1, Ordering::Relaxed) + 1);
            });
        }
    });
    let Some(runs) = slots
        .into_inner()
        .unwrap()
        .into_iter()
        .collect::<Option<Vec<_>>>()
    else {
        bail!("E_BENCH_CANCELLED the tries were stopped before they finished")
    };
    Ok(sum_up(b, runs, body.held as f32))
}

fn spread(values: &[f64]) -> Option<Spread> {
    let d = stats::describe(values)?;
    Some(Spread {
        mean: d.mean as f32,
        median: d.median as f32,
        sd: d.sd.map(|s| s as f32),
        min: d.min as f32,
        max: d.max as f32,
    })
}
/// Wilson's 95 % interval for a share seen over `n` trials, with Student's t for small `n`. Unlike
/// the plain one it never closes to nothing when every trial went the same way.
fn interval(share: f64, n: usize) -> (f64, f64) {
    let t = stats::t_critical_95(n.saturating_sub(1).max(1)).unwrap_or(1.984);
    let (n, t2) = (n as f64, t * t);
    let middle = (share + t2 / (2. * n)) / (1. + t2 / n);
    let half = t * (share * (1. - share) / n + t2 / (4. * n * n)).sqrt() / (1. + t2 / n);
    ((middle - half).max(0.), (middle + half).min(1.))
}
fn sum_up(b: &Bench, runs: Vec<Done>, held: f32) -> Report {
    let pieces: Vec<&PieceResult> = runs.iter().flat_map(|(t, _)| &t.pieces).collect();
    let count = |o: Outcome| pieces.iter().filter(|p| p.outcome == o).count() as u32;
    let fed = count(Outcome::Fed);
    let success = f64::from(fed) / pieces.len() as f64;
    let (low, high) = interval(success, runs.len());
    let of = |f: &dyn Fn(&PieceResult) -> Option<f64>| {
        spread(&pieces.iter().filter_map(|p| f(p)).collect::<Vec<_>>())
    };
    let exit = |p: &PieceResult| p.exit.map(|[x, z]| (f64::from(x), f64::from(z)));
    let rates: Vec<f64> = runs
        .iter()
        .filter(|(_, at)| at.len() > 1 && at[at.len() - 1] > at[0])
        .map(|(_, at)| (at.len() - 1) as f64 / (at[at.len() - 1] - at[0]))
        .collect();
    let mut loads = runs[0].0.loads.clone();
    for l in runs.iter().flat_map(|(t, _)| t.loads.iter().enumerate()) {
        let (k, l) = l;
        loads[k].amps = loads[k].amps.max(l.amps);
        loads[k].slowest = loads[k].slowest.min(l.slowest);
        loads[k].tread = loads[k].tread.max(l.tread);
    }
    let mut out = Report {
        name: b.name.clone(),
        trials: runs.len() as u32,
        pieces: pieces.len() as u32,
        fed,
        stalled: count(Outcome::Stalled),
        jammed: count(Outcome::Jammed),
        lost: count(Outcome::Lost),
        missed: count(Outcome::Missed),
        success: success as f32,
        low: low as f32,
        high: high as f32,
        feed: of(&|p| p.seconds.map(f64::from)),
        speed: of(&|p| exit(p).map(|(x, z)| x.hypot(z))),
        angle: of(&|p| exit(p).map(|(x, z)| z.atan2(x.abs()))),
        per_second: stats::describe(&rates).map(|d| d.mean as f32),
        squash: pieces.iter().map(|p| p.squash).fold(0., f32::max),
        loads,
        warnings: vec![],
        runs: vec![],
    };
    out.warnings = warnings(b, &out, held);
    out.runs = runs.into_iter().map(|(t, _)| t).collect();
    out
}
/// The motor that turns a roller or belt, through any gearing: its own, or that of what it
/// follows, or that of something that follows it.
fn driven<'a>(b: &'a Bench, id: &str) -> Vec<&'a Motor> {
    let parts: Vec<_> = (b.rollers.iter().map(|r| (&r.id, &r.drive, &r.follows)))
        .chain(b.belts.iter().map(|r| (&r.id, &r.drive, &r.follows)))
        .collect();
    let root = |id: &str| {
        let mut at = id.to_string();
        for _ in 0..parts.len() {
            match parts.iter().find(|p| *p.0 == at).and_then(|p| p.2.as_ref()) {
                Some((next, _)) => at = next.clone(),
                None => break,
            }
        }
        at
    };
    let shaft = root(id);
    parts
        .iter()
        .filter(|p| root(p.0) == shaft)
        .filter_map(|p| p.1.as_ref())
        .collect()
}
fn warnings(b: &Bench, r: &Report, held: f32) -> Vec<String> {
    let mut out = vec![];
    let percent = |x: f32| format!("{:.0}%", x * 100.);
    if let Some(most) = b.piece.soft.max_squash.filter(|m| r.squash > *m) {
        out.push(format!(
            "Pieces reach {} squash, above the {} this piece is rated for.",
            percent(r.squash),
            percent(most)
        ));
    }
    if held < 0.9 * b.piece.soft.squash {
        out.push(format!(
            "This piece is stiffer for its weight than the bench can follow. It is run at {held:.0} N for 10% squash instead of {:.0} N, so real forces will be higher.",
            b.piece.soft.squash
        ));
    }
    for (k, l) in r.loads.iter().enumerate() {
        let motors = driven(b, &l.id);
        let id = &l.id;
        let limit = motors
            .iter()
            .filter_map(|m| m.current_limit)
            .fold(f32::INFINITY, f32::min);
        if l.amps >= 0.98 * limit {
            out.push(format!(
                "The motor on {id} reaches its {limit:.0} A current limit."
            ));
        } else if limit.is_infinite() && l.amps > BREAKER {
            out.push(format!(
                "The motor on {id} draws {:.0} A with no current limit set.",
                l.amps
            ));
        }
        if !motors.is_empty() && l.slowest < 0.5 {
            out.push(if l.slowest < solve::STOPPED as f32 {
                format!("{id} is stopped by a piece in at least one try.")
            } else {
                format!(
                    "{id} slows to {} of its free speed under a piece.",
                    percent(l.slowest)
                )
            });
        }
        let depth = b
            .rollers
            .iter()
            .map(|r| r.tread.depth)
            .chain(b.belts.iter().map(|r| r.tread.depth))
            .nth(k)
            .unwrap_or(f32::INFINITY);
        if l.tread >= 0.95 * depth {
            out.push(format!(
                "The tread on {id} is squashed all the way to its hub ({:.1} mm).",
                depth * 1000.
            ));
        }
    }
    if (b.feed.count - 1) as f32 * b.feed.interval >= b.seconds {
        out.push(format!(
            "The last of the {} pieces are due after the {} s time limit, and count as missed.",
            b.feed.count, b.seconds
        ));
    }
    if (r.trials as usize) < FEWEST {
        out.push(format!(
            "Only {} tries were run. Use at least {FEWEST} before trusting the success rate.",
            r.trials
        ));
    }
    out
}

/// What the trials say about fields the robot already has. Nothing is written; `write` does that.
pub fn robot_patch(b: &Bench, r: &Report, robot: &Robot, stage: Stage) -> Result<Vec<Finding>> {
    ensure!(
        r.name == b.name && r.pieces == r.trials * b.feed.count,
        "E_BENCH_REPORT this report is from another bench; run the tries again"
    );
    ensure!(
        r.trials as usize >= FEWEST,
        "E_BENCH_TRIALS {} tries are too few to set a robot from; run at least {FEWEST}",
        r.trials
    );
    let from = |what: &str| {
        format!(
            "{what}, from {} pieces in {} tries of the bench \"{}\".",
            r.pieces, r.trials, b.name
        )
    };
    let finding = |field: &str, value: Value, basis: Basis, from: String| Finding {
        field: field.into(),
        value,
        basis,
        from,
    };
    // Robot times are in ticks.
    let ticks = |s: f32| (s / crate::DT).round();
    let through = |s: &Option<Spread>| {
        s.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "E_BENCH_NONE no piece got through this bench{}, so it says nothing about the robot's {}. Change the sketch until some pieces get through, then test it again",
                if r.fed > 0 {
                    " by way of a roller or belt"
                } else {
                    ""
                },
                match stage {
                    Stage::Intake => "intake time",
                    Stage::Feed => "feed time",
                    Stage::Shooter => "shot",
                }
            )
        })
    };
    let mut out = vec![];
    match stage {
        Stage::Intake => {
            let time = through(&r.feed)?;
            out.push(finding(
                "/reliability/intake_success",
                json!(tidy(r.success)),
                Basis::Parts,
                from(&format!(
                    "{:.0}% of pieces were taken in (95% range {:.0}% to {:.0}%)",
                    r.success * 100.,
                    r.low * 100.,
                    r.high * 100.
                )),
            ));
            out.push(finding(
                "/profile/pickup_ticks",
                json!(ticks(time.median).clamp(1., 6000.) as u32),
                Basis::Parts,
                from(&format!(
                    "A piece took {:.2} s from first contact to fully in, in the middle case",
                    time.median
                )),
            ));
        }
        Stage::Feed => {
            let time = through(&r.feed)?;
            // The fastest trip is the fixed part and the rest varies from piece to piece.
            let least = if robot.equipment.is_some() {
                ticks(time.min).clamp(0., 6000.)
            } else {
                0.
            };
            if robot.equipment.is_some() {
                out.push(finding(
                    "/equipment/transfer_ticks",
                    json!(least as u32),
                    Basis::Parts,
                    from(&format!("The fastest piece took {:.2} s to feed", time.min)),
                ));
            }
            let extra = |s: f32| (ticks(s) - least).clamp(0., 600.);
            let sd = (time.sd.unwrap_or(0.) / crate::DT).min(600.);
            out.push(finding(
                "/reliability/transfer_delay",
                json!({"Normal": {
                    "mean": extra(time.mean),
                    "sd": tidy(sd),
                    "min": extra(time.min),
                    "max": extra(time.max),
                }}),
                Basis::Parts,
                from(&format!(
                    "Feeding took {:.2} s on average and {:.2} s at worst",
                    time.mean, time.max
                )),
            ));
            let stuck = (r.pieces - r.fed) as f32 / r.pieces as f32;
            let chance = tidy(stuck.min(0.5));
            out.push(finding(
                "/reliability/jam_chance",
                json!(chance),
                Basis::Parts,
                from(&format!(
                    "{:.0}% of pieces did not feed{}",
                    stuck * 100.,
                    if stuck > 0.5 {
                        " (the most a robot can carry is 50%)"
                    } else {
                        ""
                    }
                )),
            ));
            // A chance of jamming needs a length. The robot's own is kept.
            let set = robot
                .reliability
                .as_ref()
                .is_some_and(|x| x.jam_ticks.is_some());
            if chance > 0. && !set {
                out.push(finding(
                    "/reliability/jam_ticks",
                    json!({"Fixed": {"value": JAM}}),
                    Basis::Assumed,
                    format!(
                        "Clearing a jam is taken to last {:.0} s, because the bench cannot tell.",
                        JAM * crate::DT
                    ),
                ));
            }
        }
        Stage::Shooter => {
            let speed = through(&r.speed)?;
            let angle = through(&r.angle)?;
            ensure!(
                (0.1..=30.).contains(&speed.mean),
                "E_BENCH_RANGE pieces leave at {:.2} m/s; a robot's shot must be 0.1 to 30 m/s",
                speed.mean
            );
            ensure!(
                angle.mean >= 0.,
                "E_BENCH_RANGE pieces leave pointing down; a robot's shot must be level or higher"
            );
            out.push(finding(
                "/profile/launch",
                json!(tidy(speed.mean)),
                Basis::Parts,
                from(&format!("Pieces left at {:.2} m/s on average", speed.mean)),
            ));
            out.push(finding(
                "/profile/elevation",
                json!(tidy(angle.mean.min(1.571))),
                Basis::Parts,
                from(&format!(
                    "Pieces left {:.1} degrees above level on average",
                    angle.mean.to_degrees()
                )),
            ));
            let sd = speed.sd.unwrap_or(0.) / speed.mean;
            out.push(finding(
                "/reliability/shot_speed_sd",
                json!(tidy(sd.min(0.2))),
                Basis::Parts,
                from(&format!(
                    "Exit speed varied by {:.1}% (one standard deviation)",
                    sd * 100.
                )),
            ));
        }
    }
    Ok(out)
}
/// Four figures are more than the bench knows.
fn tidy(x: f32) -> f64 {
    (f64::from(x) * 1e4).round() / 1e4
}
/// The robot with these findings written in, except the fields in `skip`. Objects the robot does
/// not have yet, such as `reliability`, are made.
pub fn write(robot: &Robot, findings: &[Finding], skip: &[String]) -> Result<Robot> {
    let mut v = serde_json::to_value(robot)?;
    for f in findings.iter().filter(|f| !skip.contains(&f.field)) {
        let mut at = &mut v;
        for key in f.field.split('/').skip(1) {
            if at.is_null() {
                *at = json!({});
            }
            at = at
                .as_object_mut()
                .ok_or_else(|| anyhow::anyhow!("E_BENCH_FIELD the robot has no {}", f.field))?
                .entry(key)
                .or_insert(Value::Null);
        }
        *at = f.value.clone();
    }
    let out: Robot = serde_json::from_value(v)?;
    ensure!(
        out.reliability.as_ref().is_none_or(|r| r.valid()),
        "E_BENCH_FIELD these results put the robot's reliability outside its limits; a jam chance also needs the time a jam lasts"
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_interval_is_honest_at_both_ends() {
        let (low, high) = interval(1., 20);
        assert!(low > 0.75 && low < 0.86 && high > 0.999, "{low} {high}");
        let (low, high) = interval(0., 20);
        assert!(low < 0.001 && high > 0.14 && high < 0.25);
        let (low, high) = interval(0.5, 100);
        assert!((low - 0.4).abs() < 0.01 && (high - 0.6).abs() < 0.01);
        let (low, high) = interval(0.5, 1);
        assert!(low < 0.05 && high > 0.95);
    }
}
