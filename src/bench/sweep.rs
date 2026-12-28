//! One setting of a bench tried at several values: where it feeds, where it stalls or jams, how
//! wide the range that works is, and whether the differences are more than luck.
//!
//! A sweep changes one thing about one part: where it is, its radius, or the voltage, gear ratio
//! or current limit of its motor. Each value is a full report over the same seeds, so the points
//! differ only by the setting. What it says is held to what was tried: the range that works runs
//! from the first to the last value that fed, never to somewhere between two values.
use super::report::{self, Report};
use super::*;
use anyhow::{bail, ensure, Result};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Most values in one sweep.
pub const MOST: usize = 15;
/// A value feeds when at least this share of pieces got through, and fails at or under `FAILS`.
pub const FEEDS: f32 = 0.9;
pub const FAILS: f32 = 0.5;
/// docs/BENCH_MODEL.md section 5: within about a tenth of the point where a mechanism stalls, a
/// finer step can change the result, so less margin than this counts as none.
pub const MARGIN: f32 = 0.1;

// What a sweep changes. Along and Up move the part by each value, m (a pivot takes what rides on
// it along). Radius is that of a roller or a belt's pulleys, m. Volts (0 to 12, whichever way the
// motor turns now), Ratio (motor turns per turn) and CurrentLimit (stator, A) are those of the
// motor on the roller or belt.
choice!(Knob {
    Along,
    Up,
    Radius,
    Volts,
    Ratio,
    CurrentLimit
});
record!(Sweep {
    /// Id of the roller, belt, wall or pivot the setting belongs to.
    part: String,
    knob: Knob,
    /// The values to try, lowest first: 2 to 15 of them.
    values: Vec<f32>
});
/// How one value did.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Verdict {
    /// At least 90 % of pieces got through.
    Feeds,
    /// More than half got through, fewer than 90 %.
    Unsure,
    /// Half or fewer got through, and most of those that did not ended this way.
    Stalls,
    Jams,
    Loses,
    Misses,
    /// The sketch cannot be built at this value; `Point.problem` says why.
    Invalid,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point {
    pub value: f32,
    pub verdict: Verdict,
    /// Absent when the sketch cannot be built at this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Share of pieces that got through in each try, in the order of the seeds. The seeds are the
    /// same for every value, so two values are compared try by try.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<f32>,
    /// For a moved roller or belt: the narrowest way past it, surface to surface, m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
}
/// The values that fed, as tried: first and last, and what bounds them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Works {
    pub from: f32,
    pub to: f32,
    /// The nearest value on each side that did not feed. Absent: the sweep ended while it still fed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<f32>,
    /// The middle value of the range, of those tried.
    pub middle: f32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Swept {
    pub sweep: Sweep,
    /// What the bench has now, in the sweep's own terms: 0 for a move. Absent when the sketch has
    /// no such value, as with a current limit that is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f32>,
    pub trials: u32,
    pub points: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub works: Option<Works>,
    /// Whether `current` is inside the range that works, and how far from its nearer end as a
    /// share of the range's width. Absent when nothing works or the range is a single value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<f32>,
    /// True when the best and the worst value cannot be told apart with this many tries.
    pub noise: bool,
    /// The answer in plain sentences, most important first.
    pub says: Vec<String>,
    /// What this sweep was run on (`cut::stamp`). Whoever keeps the sweep sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::cut::Stamp>,
}

fn motor<'a>(b: &'a mut Bench, id: &str) -> Result<&'a mut Motor> {
    let follows = (b.rollers.iter().map(|r| (&r.id, &r.follows)))
        .chain(b.belts.iter().map(|r| (&r.id, &r.follows)))
        .find(|(i, _)| *i == id)
        .and_then(|(_, f)| f.as_ref().map(|f| f.0.clone()));
    let drive = (b.rollers.iter_mut().map(|r| (&r.id, &mut r.drive)))
        .chain(b.belts.iter_mut().map(|r| (&r.id, &mut r.drive)))
        .find(|(i, _)| *i == id)
        .map(|(_, d)| d);
    match (drive, follows) {
        (Some(Some(m)), _) => Ok(m),
        (Some(None), Some(f)) => {
            bail!("E_SWEEP {id} has no motor of its own: it follows {f}. Sweep {f} instead")
        }
        (Some(None), None) => {
            bail!("E_SWEEP {id} has no motor. Give it one, or sweep a part that has")
        }
        (None, _) => bail!("E_SWEEP there is no roller or belt called {id}"),
    }
}
/// What the bench has now for this setting.
pub fn current(b: &Bench, s: &Sweep) -> Result<f32> {
    let mut b = b.clone();
    Ok(match s.knob {
        Knob::Along | Knob::Up => {
            ensure!(
                has(&b, &s.part),
                "E_SWEEP there is no part called {}",
                s.part
            );
            0.
        }
        Knob::Radius => (b.rollers.iter().map(|r| (&r.id, r.radius)))
            .chain(b.belts.iter().map(|r| (&r.id, r.radius)))
            .find(|(i, _)| **i == s.part)
            .map(|(_, r)| r)
            .ok_or_else(|| {
                anyhow::anyhow!("E_SWEEP there is no roller or belt called {}", s.part)
            })?,
        // How hard the motor is driven. Which way it turns is not part of a sweep.
        Knob::Volts => motor(&mut b, &s.part)?.volts.abs(),
        Knob::Ratio => motor(&mut b, &s.part)?.ratio,
        Knob::CurrentLimit => motor(&mut b, &s.part)?.current_limit.unwrap_or(f32::NAN),
    })
}
fn has(b: &Bench, id: &str) -> bool {
    b.rollers.iter().any(|r| r.id == id)
        || b.belts.iter().any(|r| r.id == id)
        || b.walls.iter().any(|r| r.id == id)
        || b.pivots.iter().any(|r| r.id == id)
}
/// The bench with the setting at `value`.
pub fn set(b: &Bench, s: &Sweep, value: f32) -> Result<Bench> {
    let mut out = b.clone();
    let id = s.part.as_str();
    match s.knob {
        Knob::Along | Knob::Up => {
            ensure!(has(b, id), "E_SWEEP there is no part called {id}");
            let k = usize::from(s.knob == Knob::Up);
            // A pivot is moved with everything that rides on it.
            let pivot = b.pivots.iter().any(|p| p.id == id);
            let mine =
                |own: &str, on: &Option<String>| own == id || pivot && on.as_deref() == Some(id);
            for r in &mut out.rollers {
                if mine(&r.id, &r.on) {
                    r.center[k] += value;
                }
            }
            for r in &mut out.belts {
                if mine(&r.id, &r.on) {
                    r.from[k] += value;
                    r.to[k] += value;
                }
            }
            for w in &mut out.walls {
                if mine(&w.id, &w.on) {
                    for p in &mut w.points {
                        p[k] += value;
                    }
                }
            }
            for p in &mut out.pivots {
                if p.id == id {
                    p.at[k] += value;
                }
            }
        }
        Knob::Radius => {
            let mut found = false;
            for r in out.rollers.iter_mut().filter(|r| r.id == id) {
                (r.radius, found) = (value, true);
            }
            for r in out.belts.iter_mut().filter(|r| r.id == id) {
                (r.radius, found) = (value, true);
            }
            ensure!(found, "E_SWEEP there is no roller or belt called {id}");
        }
        Knob::Volts => {
            let m = motor(&mut out, id)?;
            ensure!(
                value >= 0.,
                "E_SWEEP give the voltage as a number from 0 to 12. The motor keeps turning the way it does now"
            );
            m.volts = if m.volts < 0. { -value } else { value };
        }
        Knob::Ratio => motor(&mut out, id)?.ratio = value,
        Knob::CurrentLimit => motor(&mut out, id)?.current_limit = Some(value),
    }
    Ok(out)
}
fn far(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Distance from a point to a segment.
fn to_segment(p: P, a: P, b: P) -> f32 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dz * dz;
    let t = if len > 0. {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / len).clamp(0., 1.)
    } else {
        0.
    };
    far(p, [a[0] + t * dx, a[1] + t * dz])
}
/// The narrowest way past a roller as drawn: from its surface to the nearest other surface. Only
/// rollers have one; the squash a report measures is the answer for everything else.
pub fn gap(b: &Bench, id: &str) -> Option<f32> {
    let r = b.rollers.iter().find(|r| r.id == id)?;
    let mut best = f32::INFINITY;
    for o in b.rollers.iter().filter(|o| o.id != id) {
        best = best.min(far(r.center, o.center) - o.radius);
    }
    for o in &b.belts {
        best = best.min(to_segment(r.center, o.from, o.to) - o.radius);
    }
    for w in &b.walls {
        let n = w.points.len();
        let last = if w.closed { n } else { n - 1 };
        for k in 0..last {
            let d = to_segment(r.center, w.points[k], w.points[(k + 1) % n]);
            best = best.min(d - w.thickness / 2.);
        }
    }
    if b.floor.is_some() {
        best = best.min(r.center[1]);
    }
    best.is_finite().then_some(best - r.radius)
}
fn verdict(r: &Report) -> Verdict {
    if r.success >= FEEDS {
        return Verdict::Feeds;
    }
    if r.success > FAILS {
        return Verdict::Unsure;
    }
    // Ties go to the kind that says most about the motor.
    let kinds = [
        (r.stalled, Verdict::Stalls),
        (r.jammed, Verdict::Jams),
        (r.lost, Verdict::Loses),
        (r.missed, Verdict::Misses),
    ];
    let most = kinds.iter().map(|k| k.0).max().unwrap_or(0);
    kinds
        .iter()
        .find(|k| k.0 == most)
        .map_or(Verdict::Jams, |k| k.1)
}

/// What the unit of a setting is called, and how many of it one of the engine's is.
pub fn unit(k: Knob) -> (&'static str, f32) {
    match k {
        Knob::Along | Knob::Up | Knob::Radius => ("mm", 1000.),
        Knob::Volts => ("V", 1.),
        Knob::Ratio => (":1", 1.),
        Knob::CurrentLimit => ("A", 1.),
    }
}
fn shown(k: Knob, v: f32) -> String {
    let (name, by) = unit(k);
    let x = v * by;
    let digits = if (x - x.round()).abs() < 0.05 { 0 } else { 1 };
    match k {
        Knob::Ratio => format!("{x:.digits$}{name}"),
        Knob::Along | Knob::Up if v == 0. => "0 mm (as drawn)".into(),
        Knob::Along | Knob::Up => format!("{x:+.digits$} {name}"),
        _ => format!("{x:.digits$} {name}"),
    }
}
fn what(s: &Sweep) -> String {
    match s.knob {
        Knob::Along => format!("moving {} along", s.part),
        Knob::Up => format!("moving {} up or down", s.part),
        Knob::Radius => format!("the radius of {}", s.part),
        Knob::Volts => format!("the voltage on {}", s.part),
        Knob::Ratio => format!("the gear ratio of {}", s.part),
        Knob::CurrentLimit => format!("the current limit of {}", s.part),
    }
}
fn failure(v: Verdict) -> &'static str {
    match v {
        Verdict::Stalls => "the motor stalls",
        Verdict::Jams => "pieces jam",
        Verdict::Loses => "pieces get away",
        Verdict::Misses => "pieces never reach a roller",
        Verdict::Unsure => "it feeds only some of the time",
        Verdict::Invalid => "the sketch cannot be built",
        Verdict::Feeds => "it feeds",
    }
}

/// Runs every value over the same seeds. `progress` is told how many trials are done of
/// `values × seeds`.
pub fn run(
    b: &Bench,
    s: &Sweep,
    seeds: &[u32],
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<Swept> {
    solve::check(b)?;
    ensure!(
        (2..=MOST).contains(&s.values.len()),
        "E_SWEEP try 2 to {MOST} values, not {}",
        s.values.len()
    );
    ensure!(
        s.values.iter().all(|v| v.is_finite()) && s.values.windows(2).all(|w| w[0] < w[1]),
        "E_SWEEP the values must rise from first to last, with none twice"
    );
    ensure!(
        s.knob != Knob::Volts || s.values.iter().all(|v| (0.0..=12.).contains(v)),
        "E_SWEEP give the voltage as a number from 0 to 12. The motor keeps turning the way it does now"
    );
    let now = current(b, s)?;
    // A value that is the sketch's own to within rounding is the sketch's own: evenly spaced
    // steps and a radius from CAD never meet to the last digit.
    let snap = if matches!(s.knob, Knob::Along | Knob::Up | Knob::Radius) {
        2e-6
    } else {
        1e-4
    };
    let mut s = s.clone();
    for v in &mut s.values {
        if (*v - now).abs() <= snap {
            *v = now;
        }
    }
    let s = &s;
    let done = AtomicUsize::new(0);
    let mut points = vec![];
    for (k, value) in s.values.iter().enumerate() {
        let before = k * seeds.len();
        // At its own value the sketch runs as it is, not as rebuilt by the setter.
        let made = if *value == now {
            Ok(b.clone())
        } else {
            set(b, s, *value)
        }
        .and_then(|x| solve::check(&x).map(|()| x));
        let point = match made {
            Err(e) => Point {
                value: *value,
                verdict: Verdict::Invalid,
                report: None,
                problem: Some(format!("{e:#}")),
                shares: vec![],
                gap: None,
            },
            Ok(x) => {
                let r = report::run(&x, seeds, cancel, &|n| {
                    done.store(before + n, Ordering::Relaxed);
                    progress(before + n);
                })?;
                Point {
                    value: *value,
                    verdict: verdict(&r),
                    shares: (r.runs.iter())
                        .map(|t| {
                            let fed = t
                                .pieces
                                .iter()
                                .filter(|p| p.outcome == Outcome::Fed)
                                .count();
                            fed as f32 / t.pieces.len().max(1) as f32
                        })
                        .collect(),
                    gap: matches!(s.knob, Knob::Along | Knob::Up | Knob::Radius)
                        .then(|| gap(&x, &s.part))
                        .flatten(),
                    report: Some(Report { runs: vec![], ..r }),
                    problem: None,
                }
            }
        };
        points.push(point);
        progress(before + seeds.len());
    }
    Ok(judge(s.clone(), now, seeds.len() as u32, points))
}

/// Whether two values did differently, by the exact sign test on tries with the same seed: of the
/// tries where they differ, so many go one way that chance would do it less than one time in 20.
/// It asks nothing of how the shares are spread.
pub fn differ(a: &[f32], b: &[f32]) -> bool {
    let (mut up, mut down) = (0u32, 0u32);
    for (x, y) in a.iter().zip(b) {
        up += u32::from(x > y);
        down += u32::from(x < y);
    }
    let (n, k) = (up + down, up.max(down));
    if n == 0 {
        return false;
    }
    // P(at least k of n one way) for a fair coin, both ways.
    let mut tail = 0f64;
    let mut choose = 1f64;
    for i in 0..=n {
        if i >= k {
            tail += choose;
        }
        choose = choose * f64::from(n - i) / f64::from(i + 1);
    }
    2. * tail / 2f64.powi(n as i32) < 0.05
}

/// Reads the range that works and its margin off the points.
pub fn judge(sweep: Sweep, current: f32, trials: u32, points: Vec<Point>) -> Swept {
    let k = sweep.knob;
    let feeds: Vec<bool> = points.iter().map(|p| p.verdict == Verdict::Feeds).collect();
    // The run of values that feed which holds what the bench has; failing that, the longest.
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut at = 0;
    while at < feeds.len() {
        if !feeds[at] {
            at += 1;
            continue;
        }
        let from = at;
        while at < feeds.len() && feeds[at] {
            at += 1;
        }
        runs.push((from, at - 1));
    }
    let holds = |r: &(usize, usize)| (points[r.0].value..=points[r.1].value).contains(&current);
    let best = runs
        .iter()
        .copied()
        .max_by_key(|r| (holds(r), r.1 - r.0, std::cmp::Reverse(r.0)));
    let works = best.map(|(from, to)| Works {
        from: points[from].value,
        to: points[to].value,
        below: from.checked_sub(1).map(|i| points[i].value),
        above: points.get(to + 1).map(|p| p.value),
        middle: points[(from + to) / 2].value,
    });
    // The best value against the worst, try by try on the same seeds. If even those two cannot
    // be told apart, no value is shown to be better than another.
    let tried: Vec<&Point> = points.iter().filter(|p| p.report.is_some()).collect();
    let rate = |p: &&&Point| p.report.as_ref().map_or(0., |r| r.success);
    let top = tried.iter().max_by(|x, y| rate(x).total_cmp(&rate(y)));
    let bottom = tried.iter().min_by(|x, y| rate(x).total_cmp(&rate(y)));
    let noise = match (top, bottom) {
        (Some(a), Some(b)) if tried.len() > 1 => !differ(&a.shares, &b.shares),
        _ => false,
    };
    // Room to spare is measured to an end where something was seen to fail. An end where the
    // sweep simply stopped is not an edge, so it sets no limit.
    let margin = works.as_ref().and_then(|w| {
        let width = w.to - w.from;
        if !(w.from..=w.to).contains(&current) || width <= 0. {
            return None;
        }
        let low = w.below.map(|_| current - w.from);
        let high = w.above.map(|_| w.to - current);
        match (low, high) {
            (Some(a), Some(b)) => Some(a.min(b) / width),
            (Some(a), None) | (None, Some(a)) => Some(a / width),
            (None, None) => None,
        }
    });

    let mut says = vec![];
    let n = points.len();
    let name = what(&sweep);
    let all_same = runs.len() == 1 && runs[0] == (0, n - 1);
    match (&works, best) {
        _ if all_same => says.push(format!(
            "It feeds at every value tried, from {} to {}. This setting is not what limits it here; the edge is outside what was tried.",
            shown(k, points[0].value),
            shown(k, points[n - 1].value)
        )),
        (None, _) => {
            let most = points.iter().filter(|p| p.report.is_some()).max_by(|x, y| {
                let s = |p: &Point| p.report.as_ref().map_or(0., |r| r.success);
                s(x).total_cmp(&s(y))
            });
            let now = points.iter().find(|p| p.value == current && p.report.is_some());
            says.push(match most {
                Some(p) if p.report.as_ref().is_some_and(|r| r.fed == 0) => format!(
                    "No value tried got a single piece through.{}",
                    match now {
                        Some(n) => format!(
                            " {}, {}.",
                            if matches!(k, Knob::Along | Knob::Up) { "As drawn".to_string() } else { format!("At {}", shown(k, n.value)) },
                            failure(n.verdict)
                        ),
                        None => String::new(),
                    }
                ),
                Some(p) => format!(
                    "No value tried feeds reliably. The best was {}, where {:.0}% got through and {}.",
                    shown(k, p.value),
                    p.report.as_ref().map_or(0., |r| r.success) * 100.,
                    failure(p.verdict)
                ),
                None => "The sketch cannot be built at any value tried.".into(),
            });
        }
        (Some(w), Some((from, to))) => {
            says.push(if from == to {
                format!(
                    "It feeds only at {} of the values tried. One value is not a range: try values closer together around it.",
                    shown(k, w.from)
                )
            } else {
                format!("It feeds from {} to {}.", shown(k, w.from), shown(k, w.to))
            });
            for (edge, i, side) in [(w.below, from.checked_sub(1), "Below"), (w.above, Some(to + 1), "Above")] {
                match (edge, i.and_then(|i| points.get(i))) {
                    (Some(v), Some(p)) => says.push(match &p.problem {
                        Some(why) => format!("{side} that, at {}, the sketch cannot be built: {}", shown(k, v), why.trim_start_matches("E_BENCH ")),
                        None => format!("{side} that, at {}, {}.", shown(k, v), failure(p.verdict)),
                    }),
                    _ => says.push(format!(
                        "{side} that nothing was tried, so that end of the range is not known."
                    )),
                }
            }
        }
        (Some(_), None) => {}
    }
    if let (Some((from, to)), true) = (best, runs.len() > 1) {
        let others: Vec<String> = (runs.iter())
            .filter(|r| **r != (from, to))
            .map(|r| {
                if r.0 == r.1 {
                    shown(k, points[r.0].value)
                } else {
                    format!(
                        "{} to {}",
                        shown(k, points[r.0].value),
                        shown(k, points[r.1].value)
                    )
                }
            })
            .collect();
        says.push(format!(
            "It also feeds at {}, with values that fail in between.",
            others.join(" and at ")
        ));
    }
    if let Some(w) = &works {
        let inside = (w.from..=w.to).contains(&current);
        let moves = matches!(k, Knob::Along | Knob::Up);
        let here = if moves && current == 0. {
            "As drawn, the sketch is".to_string()
        } else {
            format!("At {} now, the sketch is", shown(k, current))
        };
        let (first, last) = (points[0].value, points[n - 1].value);
        if current.is_nan() {
            says.push(
                "The sketch has no current limit set now, which is outside this sweep.".into(),
            );
        } else if current < first || current > last {
            says.push(format!(
                "The sketch is at {} now, which is outside the values tried, so this sweep does not say how it does there.",
                shown(k, current)
            ));
        } else if !inside {
            says.push(format!(
                "{here} outside the range that feeds. The middle of that range is {}.",
                shown(k, w.middle)
            ));
        } else if all_same {
            // Said already: it feeds everywhere that was tried.
        } else if let Some(m) = margin {
            if m < MARGIN {
                says.push(format!(
                    "{here} at the edge of the range. A real mechanism varies more than the bench{}",
                    if w.middle == current {
                        ". Try values closer together to see how much room there is.".to_string()
                    } else {
                        format!(", so move toward {}.", shown(k, w.middle))
                    }
                ));
            } else {
                says.push(format!(
                    "{here} inside the range, with {:.0}% of its width to spare before the nearest value that failed.",
                    m * 100.
                ));
            }
        }
    }
    let rates: Vec<f32> = (points.iter())
        .filter_map(|p| p.report.as_ref().map(|r| r.success))
        .collect();
    let level = rates.windows(2).all(|w| w[0] == w[1]);
    if noise && !all_same && !level {
        says.push(if works.is_some() {
            format!(
                "With {trials} tries, even the best and the worst value here cannot be told apart for sure, so take the ends of the range as rough. Run more tries to pin them down."
            )
        } else {
            format!(
                "The differences between these values are within what luck gives in {trials} tries, so none of them is shown to be better. Run more tries or try values further apart."
            )
        });
    }
    if (trials as usize) < report::FEWEST {
        says.push(format!(
            "Only {trials} tries for each value. Use at least {} before trusting where the edges are.",
            report::FEWEST
        ));
    }
    let squashed: Vec<(f32, f32)> = points
        .iter()
        .filter_map(|p| p.report.as_ref().map(|r| (p.value, r.squash)))
        .collect();
    if let (Some(w), true) = (&works, matches!(k, Knob::Along | Knob::Up | Knob::Radius)) {
        let of = |v: f32| squashed.iter().find(|s| s.0 == v).map(|s| s.1 * 100.);
        if let (Some(a), Some(z)) = (of(w.from), of(w.to)) {
            let (low, high) = (a.min(z), a.max(z));
            says.push(if (high - low) < 0.5 {
                format!("There the piece is squashed {high:.0}% at most.")
            } else {
                format!("Across that range the piece is squashed {low:.0}% to {high:.0}% at most.")
            });
        }
    }
    says.insert(
        0,
        format!("Tried {n} values for {name}, {trials} tries each."),
    );
    Swept {
        sweep,
        current: (!current.is_nan()).then_some(current),
        trials,
        points,
        works,
        margin,
        noise,
        says,
        stamp: None,
    }
}

/// Evenly spaced values from `from` to `to`.
pub fn spaced(from: f32, to: f32, count: usize) -> Vec<f32> {
    let n = count.clamp(2, MOST);
    (0..n)
        .map(|i| from + (to - from) * i as f32 / (n - 1) as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(fed: u32, of: u32, low: f32, high: f32, stalled: u32) -> Report {
        Report {
            name: "x".into(),
            trials: 10,
            pieces: of,
            fed,
            stalled,
            jammed: of - fed - stalled,
            lost: 0,
            missed: 0,
            success: fed as f32 / of as f32,
            low,
            high,
            feed: None,
            speed: None,
            angle: None,
            per_second: None,
            squash: 0.2,
            loads: vec![],
            warnings: vec![],
            runs: vec![],
        }
    }
    fn points(list: &[(f32, Report)]) -> Vec<Point> {
        (list.iter())
            .map(|(value, r)| Point {
                value: *value,
                verdict: verdict(r),
                report: Some(r.clone()),
                problem: None,
                // Ten tries of two pieces: as many whole tries as the count allows, then one half.
                shares: (0..10u32)
                    .map(|t| ((r.fed as i64 - 2 * t as i64).clamp(0, 2)) as f32 / 2.)
                    .collect(),
                gap: None,
            })
            .collect()
    }
    fn sweep(knob: Knob, n: usize) -> Sweep {
        Sweep {
            part: "top".into(),
            knob,
            values: (0..n).map(|i| i as f32).collect(),
        }
    }

    #[test]
    fn the_range_is_what_fed_and_the_margin_is_measured_inside_it() {
        let (good, bad) = (report(20, 20, 0.8, 1., 0), report(2, 20, 0.02, 0.35, 18));
        let list = [
            (2., bad.clone()),
            (4., good.clone()),
            (6., good.clone()),
            (8., good.clone()),
            (10., good.clone()),
            (12., bad.clone()),
        ];
        let out = judge(sweep(Knob::Volts, 6), 4., 10, points(&list));
        let w = out.works.clone().unwrap();
        assert_eq!(
            (w.from, w.to, w.below, w.above, w.middle),
            (4., 10., Some(2.), Some(12.), 6.)
        );
        assert_eq!(out.margin, Some(0.));
        assert!(!out.noise);
        let text = out.says.join(" ");
        assert!(text.contains("It feeds from 4 V to 10 V."), "{text}");
        assert!(
            text.contains("Below that, at 2 V, the motor stalls."),
            "{text}"
        );
        assert!(text.contains("at the edge of the range"), "{text}");
        assert!(text.contains("move toward 6 V"), "{text}");
        // In the middle there is room to spare, and it is said as a share of the range.
        let out = judge(sweep(Knob::Volts, 6), 8., 10, points(&list));
        assert!((out.margin.unwrap() - 1. / 3.).abs() < 1e-6);
        assert!(
            out.says.iter().any(|l| l
                .contains("with 33% of its width to spare before the nearest value that failed")),
            "{:?}",
            out.says
        );
    }
    #[test]
    fn overlapping_ranges_are_called_luck() {
        assert!(differ(&[1.; 6], &[0.; 6]) && !differ(&[1.; 5], &[0.; 5]));
        assert!(!differ(&[1., 1., 0.5, 1.], &[1., 0.5, 1., 1.]) && !differ(&[], &[]));
        // 17 and 19 of 20 through: nobody can tell these apart in 10 tries.
        let list = [
            (0., report(17, 20, 0.55, 0.96, 0)),
            (1., report(19, 20, 0.7, 0.99, 0)),
            (2., report(17, 20, 0.55, 0.96, 0)),
        ];
        let out = judge(sweep(Knob::Up, 3), 0., 10, points(&list));
        assert!(out.noise);
        assert!(
            out.says
                .iter()
                .any(|l| l.contains("even the best and the worst value here cannot be told apart")),
            "{:?}",
            out.says
        );
        // One value that feeds is not called a range.
        assert!(
            out.says
                .iter()
                .any(|l| l.contains("One value is not a range")),
            "{:?}",
            out.says
        );
    }
    #[test]
    fn feeding_everywhere_says_the_edge_was_not_found() {
        let good = report(20, 20, 0.8, 1., 0);
        let list = [(40., good.clone()), (60., good.clone()), (80., good)];
        let out = judge(sweep(Knob::CurrentLimit, 3), 60., 10, points(&list));
        let text = out.says.join(" ");
        assert!(
            text.contains("It feeds at every value tried, from 40 A to 80 A"),
            "{text}"
        );
        assert!(
            text.contains("the edge is outside what was tried"),
            "{text}"
        );
        assert!(!text.contains("luck"), "{text}");
    }
    #[test]
    fn nothing_feeding_names_the_best_and_why_it_fails() {
        let list = [
            (1., report(0, 20, 0., 0.2, 20)),
            (2., report(6, 20, 0.1, 0.6, 2)),
        ];
        let out = judge(sweep(Knob::Ratio, 2), 1., 10, points(&list));
        assert!(out.works.is_none() && out.margin.is_none());
        assert!(out.says.iter().any(|l| l.contains("No value tried feeds reliably. The best was 2:1, where 30% got through and pieces jam")), "{:?}", out.says);
    }
}
