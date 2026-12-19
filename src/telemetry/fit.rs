//! Estimating calibration quantities from logs, and measuring outcomes for model validation.
//!
//! Every estimator states its assumptions next to the code and in the `method` text it
//! returns. When the data cannot support an estimate the quantity is refused with a reason;
//! no number is invented. Thresholds below are fixed constants, documented in
//! docs/fidelity/calibration.md.
use super::{DriveLog, EventLog};
use crate::calibration::{
    self, Curve, Profile, Provenance, Quantity, Source, SourceKind, Uncertainty,
};
use anyhow::Result;
use serde::Serialize;

/// One fitted value.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Estimate {
    /// A profile quantity name, or a reported-only name such as `standstill_accel`.
    pub quantity: String,
    pub value: f64,
    pub unit: &'static str,
    /// Spread between individual observations, same unit. For success rates it is the
    /// standard error of the proportion, sqrt(p(1−p)/n).
    pub sd: Option<f64>,
    pub samples: u32,
    pub method: String,
}
/// A quantity the data could not support.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refusal {
    pub quantity: String,
    pub reason: String,
}
/// One speed bin of the acceleration curve.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bin {
    pub speed: f64,
    pub accel: f64,
    pub sd: f64,
    pub samples: u32,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CurveEstimate {
    /// [speed, acceleration] in SI, starting at [0, standstill acceleration].
    pub points: Vec<[f64; 2]>,
    pub bins: Vec<Bin>,
    pub samples: u32,
    pub method: String,
}
/// Everything one fit produced.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Fit {
    pub estimates: Vec<Estimate>,
    pub curve: Option<CurveEstimate>,
    pub refused: Vec<Refusal>,
    pub notes: Vec<String>,
}
impl Fit {
    fn refuse(&mut self, quantity: &str, reason: impl Into<String>) {
        self.refused.push(Refusal {
            quantity: quantity.into(),
            reason: reason.into(),
        });
    }
    fn estimate(
        &mut self,
        quantity: &str,
        value: f64,
        unit: &'static str,
        sd: Option<f64>,
        samples: usize,
        method: impl Into<String>,
    ) {
        self.estimates.push(Estimate {
            quantity: quantity.into(),
            value,
            unit,
            sd,
            samples: samples as u32,
            method: method.into(),
        });
    }
    pub fn get(&self, quantity: &str) -> Option<&Estimate> {
        self.estimates.iter().find(|e| e.quantity == quantity)
    }
}

pub fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}
/// Sample standard deviation (n − 1). Zero for fewer than two values.
pub fn sd(x: &[f64]) -> f64 {
    if x.len() < 2 {
        return 0.;
    }
    let m = mean(x);
    (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() - 1) as f64).sqrt()
}
pub fn median(x: &[f64]) -> f64 {
    let mut v = x.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.
    }
}
/// Value at fraction `q` of the sorted data (nearest rank).
pub fn quantile(x: &[f64], q: f64) -> f64 {
    let mut v = x.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q).round() as usize]
}
/// Ordinary least squares y = a + b x: (b, a, standard error of b, standard error of a).
pub fn line(x: &[f64], y: &[f64]) -> Option<(f64, f64, f64, f64)> {
    let n = x.len();
    if n < 3 {
        return None;
    }
    let (mx, my) = (mean(x), mean(y));
    let sxx: f64 = x.iter().map(|v| (v - mx).powi(2)).sum();
    if sxx <= 0. {
        return None;
    }
    let sxy: f64 = x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum();
    let b = sxy / sxx;
    let a = my - b * mx;
    let rss: f64 = x.iter().zip(y).map(|(u, v)| (v - a - b * u).powi(2)).sum();
    let s2 = rss / (n - 2) as f64;
    let se_b = (s2 / sxx).sqrt();
    let se_a = (s2 * (1. / n as f64 + mx * mx / sxx)).sqrt();
    Some((b, a, se_b, se_a))
}

/// Half-width of the sliding window used to differentiate speed, in samples.
const HALF: usize = 4;
/// Speed bins of the acceleration curve.
const BINS: usize = 8;
const MIN_BIN: usize = 5;
/// Fraction of the top speed treated as "at top speed".
const TOP: f64 = 0.97;
/// Fractions of the top speed (or yaw rate) at which the start of motion is back-extrapolated.
const LEVELS: [f64; 7] = [0.1, 0.15, 0.2, 0.25, 0.3, 0.35, 0.4];

/// Planar speed per sample: from velocity columns, else from positions by central
/// differences.
fn speeds(log: &DriveLog) -> Option<(Vec<f64>, &'static str)> {
    if let Some(vx) = log.get("vx_mps") {
        let vy = log.get("vy_mps");
        return Some((
            vx.iter()
                .enumerate()
                .map(|(i, v)| v.hypot(vy.map_or(0., |vy| vy[i])))
                .collect(),
            "velocity columns",
        ));
    }
    let x = log.get("x_m")?;
    let y = log.get("y_m");
    let n = x.len();
    Some((
        (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
                let dx = x[b] - x[a];
                let dy = y.map_or(0., |y| y[b] - y[a]);
                dx.hypot(dy) / (log.t[b] - log.t[a])
            })
            .collect(),
        "differentiated positions",
    ))
}
/// Yaw rate magnitude per sample: from the omega column, else the unwrapped heading.
fn yaw_rates(log: &DriveLog) -> Option<(Vec<f64>, &'static str)> {
    if let Some(w) = log.get("omega_radps") {
        return Some((w.iter().map(|w| w.abs()).collect(), "omega column"));
    }
    let h = log.get("heading_rad")?;
    let n = h.len();
    let wrap = |a: f64| a.sin().atan2(a.cos());
    Some((
        (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
                wrap(h[b] - h[a]).abs() / (log.t[b] - log.t[a])
            })
            .collect(),
        "differentiated heading",
    ))
}

/// A rise from rest to the top level: (last sample at rest, first sample at the top).
/// A fall from the top level to rest: (last sample at the top, first sample at rest).
fn rises(s: &[f64], rest: f64, top: f64) -> Vec<(usize, usize)> {
    let mut out = vec![];
    for j in 1..s.len() {
        if s[j] >= top && s[j - 1] < top {
            let mut k = j;
            while k > 0 && s[k] >= rest && (k == j || s[k] < top) {
                k -= 1;
            }
            if s[k] < rest {
                out.push((k, j));
            }
        }
    }
    out
}
fn falls(s: &[f64], rest: f64, top: f64) -> Vec<(usize, usize)> {
    let mut out = vec![];
    for j in 1..s.len() {
        if s[j] < rest && s[j - 1] >= rest {
            let mut k = j;
            while k > 0 && s[k] < top && (k == j || s[k] >= rest) {
                k -= 1;
            }
            if s[k] >= top {
                out.push((k, j));
            }
        }
    }
    out
}
/// Longest stretch of consecutive samples at or above `level`, in seconds.
fn longest(t: &[f64], s: &[f64], level: f64) -> f64 {
    let (mut best, mut from) = (0f64, None);
    for i in 0..s.len() {
        match (s[i] >= level, from) {
            (true, None) => from = Some(i),
            (false, Some(a)) => {
                best = best.max(t[i - 1] - t[a]);
                from = None;
            }
            _ => {}
        }
    }
    if let Some(a) = from {
        best = best.max(t[s.len() - 1] - t[a]);
    }
    best
}
/// Time at which `s` first reaches `level` between samples a and b, linearly interpolated.
fn crossing(t: &[f64], s: &[f64], a: usize, b: usize, level: f64) -> Option<f64> {
    (a.max(1)..=b.min(s.len() - 1))
        .find(|&i| s[i] >= level && s[i - 1] < level)
        .map(|i| t[i - 1] + (level - s[i - 1]) / (s[i] - s[i - 1]) * (t[i] - t[i - 1]))
}
/// Seconds to accelerate from 0 to `v` along a piecewise-linear curve a(v), integrated in
/// small speed steps. None if the curve reaches zero acceleration first.
fn time_to(points: &[[f64; 2]], v: f64) -> Option<f64> {
    let a = |u: f64| {
        let i = points.partition_point(|p| p[0] <= u);
        if i == 0 {
            points[0][1]
        } else if i == points.len() {
            points[i - 1][1]
        } else {
            let (p, q) = (points[i - 1], points[i]);
            p[1] + (q[1] - p[1]) * (u - p[0]) / (q[0] - p[0])
        }
    };
    let steps = 400;
    let dv = v / steps as f64;
    let mut t = 0.;
    for k in 0..steps {
        let acc = a((k as f64 + 0.5) * dv);
        if acc <= 0. {
            return None;
        }
        t += dv / acc;
    }
    Some(t)
}
/// Index of the command step before a motion start: the first sample of the last stretch in
/// which the command magnitude is at least half of `level`, searching back from `from`.
fn command_step(cmd: &[f64], from: usize, level: f64) -> Option<usize> {
    let half = level / 2.;
    let mut i = from.min(cmd.len() - 1);
    // The command may already have been issued long before motion: walk back over it.
    while i > 0 && cmd[i] >= half {
        i -= 1;
    }
    (cmd[i] < half && cmd.get(i + 1).is_some_and(|c| *c >= half)).then_some(i + 1)
}

/// Fits drivetrain quantities from a straight-line drive log.
///
/// Assumptions (also in each estimate's `method`):
/// - the log contains standing starts at full command along a line, held long enough to
///   settle at the commanded top speed, and stops from top speed to rest;
/// - top speed is the commanded top speed, not necessarily the motor free speed;
/// - acceleration depends on speed only (one battery state, one surface, no wheel slip
///   changes between runs) and is linear in speed near standstill;
/// - braking deceleration is constant between 80% and 20% of top speed;
/// - yaw rate and yaw acceleration the same, from turns in place (if heading or omega is
///   logged);
/// - response delays (if command columns are logged): the command column shows the command
///   at the time the robot code issued it.
pub fn drive(log: &DriveLog) -> Fit {
    let mut fit = Fit::default();
    let drive_names = ["max_speed", "accel_curve", "brake_decel", "response_delay"];
    let Some((s, origin)) = speeds(log) else {
        for q in drive_names {
            fit.refuse(
                q,
                "the log has neither velocity (vx_mps) nor position (x_m) columns",
            );
        }
        yaw(log, &mut fit);
        return fit;
    };
    let t = &log.t;
    let p99 = quantile(&s, 0.99);
    if p99 < 0.3 {
        for q in drive_names {
            fit.refuse(
                q,
                format!("the robot never moved faster than 0.3 m/s (99th percentile {p99:.3} m/s)"),
            );
        }
        yaw(log, &mut fit);
        return fit;
    }
    let plateau: Vec<f64> = s.iter().copied().filter(|v| *v >= TOP * p99).collect();
    let held = longest(t, &s, TOP * p99);
    if plateau.len() < 25 || held < 0.3 {
        for q in drive_names {
            fit.refuse(
                q,
                format!(
                    "the robot did not hold its top speed: {} samples at or above {:.2} m/s, longest stretch {held:.2} s (need 25 samples and 0.3 s)",
                    plateau.len(),
                    TOP * p99
                ),
            );
        }
        yaw(log, &mut fit);
        return fit;
    }
    let vtop = median(&plateau);
    fit.estimate(
        "max_speed",
        vtop,
        "m/s",
        Some(sd(&plateau)),
        plateau.len(),
        format!(
            "median planar speed ({origin}) over samples at or above {TOP} × the 99th percentile; \
             assumes the robot was commanded to its top speed and settled there"
        ),
    );
    let rest = (0.05 * vtop).max(0.1);
    let top = TOP * vtop;
    let starts = rises(&s, rest, top);
    // Sliding-window derivative inside each standing start, kept away from both ends so a
    // window never straddles the start of motion or the arrival at top speed.
    let mut windows: Vec<(f64, f64)> = vec![];
    for &(r, j) in &starts {
        let first = r + 1;
        if j < first + 2 * HALF + 2 {
            continue;
        }
        for i in first + HALF..j - HALF {
            let (ts, vs) = (&t[i - HALF..=i + HALF], &s[i - HALF..=i + HALF]);
            if let Some((b, a, _, _)) = line(ts, vs) {
                let fitted = a + b * t[i];
                if fitted < top {
                    windows.push((fitted, b));
                }
            }
        }
    }
    let mut points = None;
    if starts.is_empty() {
        fit.refuse(
            "accel_curve",
            "no standing start: the speed never rose from rest to top speed without stopping",
        );
    } else if windows.len() < 15 {
        fit.refuse(
            "accel_curve",
            format!(
                "only {} derivative windows inside {} standing start(s); need 15 (longer runs or a faster sample rate)",
                windows.len(),
                starts.len()
            ),
        );
    } else {
        let width = top / BINS as f64;
        let mut bins = vec![];
        for b in 0..BINS {
            let (lo, hi) = (b as f64 * width, (b + 1) as f64 * width);
            let inside: Vec<_> = windows
                .iter()
                .filter(|(v, _)| *v >= lo && *v < hi)
                .collect();
            if inside.len() >= MIN_BIN {
                let v: Vec<f64> = inside.iter().map(|w| w.0).collect();
                let a: Vec<f64> = inside.iter().map(|w| w.1).collect();
                bins.push(Bin {
                    speed: mean(&v),
                    accel: mean(&a),
                    sd: sd(&a),
                    samples: inside.len() as u32,
                });
            }
        }
        let low: Vec<_> = windows.iter().filter(|(v, _)| *v <= 0.5 * vtop).collect();
        let fitted = line(
            &low.iter().map(|w| w.0).collect::<Vec<_>>(),
            &low.iter().map(|w| w.1).collect::<Vec<_>>(),
        );
        match fitted {
            Some((_, a0, _, se)) if low.len() >= 8 && a0 > 0. && bins.len() >= 2 => {
                fit.estimate(
                    "standstill_accel",
                    a0,
                    "m/s^2",
                    Some(se),
                    low.len(),
                    "intercept at 0 m/s of a straight line through the windowed accelerations \
                     below half of top speed; assumes acceleration is linear in speed there. \
                     sd is the standard error of the intercept",
                );
                let mut pts = vec![[0., a0]];
                pts.extend(bins.iter().map(|b| [b.speed, b.accel.max(0.)]));
                fit.curve = Some(CurveEstimate {
                    points: pts.clone(),
                    bins,
                    samples: windows.len() as u32,
                    method: format!(
                        "speed differentiated by a least-squares line over {} samples, inside {} \
                         standing start(s), binned in {BINS} equal speed bins up to {TOP} × top \
                         speed (bins with fewer than {MIN_BIN} windows dropped), plus the \
                         standstill intercept",
                        2 * HALF + 1,
                        starts.len()
                    ),
                });
                points = Some(pts);
            }
            _ => fit.refuse(
                "accel_curve",
                format!(
                    "too little low-speed data: {} windows below half of top speed and {} usable bins (need 8 and 2, and a positive standstill acceleration)",
                    low.len(),
                    bins.len()
                ),
            ),
        }
    }
    // Braking: a straight line through speed against time between 80% and 20% of top speed.
    let stops = falls(&s, rest, top);
    let mut decels = vec![];
    let mut used = 0;
    for &(k, j) in &stops {
        let idx: Vec<usize> = (k..=j)
            .filter(|&i| s[i] <= 0.8 * vtop && s[i] >= 0.2 * vtop)
            .collect();
        if idx.len() >= 6 {
            let ts: Vec<f64> = idx.iter().map(|&i| t[i]).collect();
            let vs: Vec<f64> = idx.iter().map(|&i| s[i]).collect();
            if let Some((b, _, se, _)) = line(&ts, &vs) {
                if b < 0. {
                    decels.push((-b, se));
                    used += idx.len();
                }
            }
        }
    }
    if decels.is_empty() {
        fit.refuse(
            "brake_decel",
            format!(
                "no stop from top speed to rest with 6 samples between 80% and 20% of top speed ({} stop(s) found)",
                stops.len()
            ),
        );
    } else {
        let d: Vec<f64> = decels.iter().map(|x| x.0).collect();
        let spread = if d.len() >= 2 { sd(&d) } else { decels[0].1 };
        fit.estimate(
            "brake_decel",
            mean(&d),
            "m/s^2",
            Some(spread),
            used,
            format!(
                "slope of a straight line through speed between 80% and 20% of top speed in each \
                 of {} stop(s), averaged; assumes constant deceleration. sd is {}",
                d.len(),
                if d.len() >= 2 {
                    "the spread between stops"
                } else {
                    "the slope's standard error (one stop)"
                }
            ),
        );
    }
    // Response delay: command step to the back-extrapolated start of motion.
    match (log.get("cmd_vx_mps"), &points) {
        (None, _) => fit.refuse(
            "response_delay",
            "the log has no command columns (cmd_vx_mps, cmd_vy_mps)",
        ),
        (Some(_), None) => fit.refuse(
            "response_delay",
            "needs the acceleration curve, which was refused",
        ),
        (Some(cx), Some(pts)) => {
            let cy = log.get("cmd_vy_mps");
            let cmd: Vec<f64> = cx
                .iter()
                .enumerate()
                .map(|(i, v)| v.hypot(cy.map_or(0., |c| c[i])))
                .collect();
            let mut delays = vec![];
            for &(r, j) in &starts {
                let Some(step) = command_step(&cmd, r, quantile(&cmd[r..=j], 0.9)) else {
                    continue;
                };
                // Several speed levels, averaged, so one noisy crossing does not decide.
                let each: Vec<f64> = LEVELS
                    .iter()
                    .filter_map(|f| {
                        let level = f * vtop;
                        Some(crossing(t, &s, r, j, level)? - time_to(pts, level)? - t[step])
                    })
                    .collect();
                if !each.is_empty() {
                    delays.push(mean(&each));
                }
            }
            match delays.len() {
                0 => fit.refuse(
                    "response_delay",
                    "no standing start has a command step from below half to above half of the run's command",
                ),
                _ if mean(&delays) < -0.01 => fit.refuse(
                    "response_delay",
                    format!(
                        "the motion starts {:.3} s before the logged command: the command column is \
                         probably logged late or on another clock",
                        -mean(&delays)
                    ),
                ),
                n => fit.estimate(
                    "response_delay",
                    mean(&delays).max(0.),
                    "s",
                    Some(sd(&delays)),
                    n,
                    "time from the command step to the start of motion, the start found by \
                     subtracting the fitted curve's time to reach 10% to 40% of top speed from the \
                     moments those speeds are crossed (averaged); assumes the command column is \
                     logged when issued",
                ),
            }
        }
    }
    yaw(log, &mut fit);
    fit
}

/// Yaw rate, yaw acceleration and yaw response delay from turns in place.
fn yaw(log: &DriveLog, fit: &mut Fit) {
    let names = ["max_yaw_rate", "yaw_accel", "yaw_response_delay"];
    let Some((w, origin)) = yaw_rates(log) else {
        for q in names {
            fit.refuse(q, "the log has neither omega_radps nor heading_rad");
        }
        return;
    };
    let t = &log.t;
    let p99 = quantile(&w, 0.99);
    let plateau: Vec<f64> = w.iter().copied().filter(|v| *v >= TOP * p99).collect();
    if p99 < 0.5 || plateau.len() < 25 || longest(t, &w, TOP * p99) < 0.3 {
        for q in names {
            fit.refuse(
                q,
                format!(
                    "no turn held at a steady rate: 99th percentile {p99:.2} rad/s, {} samples near it (need 0.5 rad/s, 25 samples and 0.3 s)",
                    plateau.len()
                ),
            );
        }
        return;
    }
    let wtop = median(&plateau);
    fit.estimate(
        "max_yaw_rate",
        wtop,
        "rad/s",
        Some(sd(&plateau)),
        plateau.len(),
        format!(
            "median yaw rate magnitude ({origin}) over samples at or above {TOP} × the 99th \
             percentile; assumes turns were commanded at the top yaw rate and settled"
        ),
    );
    let rest = (0.05 * wtop).max(0.15);
    let starts = rises(&w, rest, TOP * wtop);
    let mut slopes = vec![];
    let mut used = 0;
    for &(r, j) in &starts {
        let idx: Vec<usize> = (r..=j)
            .filter(|&i| w[i] >= 0.2 * wtop && w[i] <= 0.8 * wtop)
            .collect();
        if idx.len() >= 5 {
            let ts: Vec<f64> = idx.iter().map(|&i| t[i]).collect();
            let ws: Vec<f64> = idx.iter().map(|&i| w[i]).collect();
            if let Some((b, _, se, _)) = line(&ts, &ws) {
                if b > 0. {
                    slopes.push((b, se));
                    used += idx.len();
                }
            }
        }
    }
    if slopes.is_empty() {
        fit.refuse(
            "yaw_accel",
            format!(
                "no turn from rest with 5 samples between 20% and 80% of the top yaw rate ({} turn start(s) found)",
                starts.len()
            ),
        );
        fit.refuse("yaw_response_delay", "needs yaw_accel, which was refused");
        return;
    }
    let b: Vec<f64> = slopes.iter().map(|x| x.0).collect();
    let alpha = mean(&b);
    fit.estimate(
        "yaw_accel",
        alpha,
        "rad/s^2",
        Some(if b.len() >= 2 { sd(&b) } else { slopes[0].1 }),
        used,
        "slope of a straight line through the yaw rate between 20% and 80% of its top value in \
         each turn from rest, averaged; assumes constant yaw acceleration",
    );
    let Some(cmd) = log.get("cmd_omega_radps") else {
        fit.refuse(
            "yaw_response_delay",
            "the log has no cmd_omega_radps column",
        );
        return;
    };
    let cmd: Vec<f64> = cmd.iter().map(|c| c.abs()).collect();
    let mut delays = vec![];
    for &(r, j) in &starts {
        let Some(step) = command_step(&cmd, r, quantile(&cmd[r..=j], 0.9)) else {
            continue;
        };
        let each: Vec<f64> = LEVELS
            .iter()
            .filter_map(|f| {
                let level = f * wtop;
                Some(crossing(t, &w, r, j, level)? - level / alpha - t[step])
            })
            .collect();
        if !each.is_empty() {
            delays.push(mean(&each));
        }
    }
    match delays.len() {
        0 => fit.refuse("yaw_response_delay", "no turn from rest has a command step"),
        _ if mean(&delays) < -0.01 => fit.refuse(
            "yaw_response_delay",
            "the turn starts before the logged command: the command column is probably logged late",
        ),
        n => fit.estimate(
            "yaw_response_delay",
            mean(&delays).max(0.),
            "s",
            Some(sd(&delays)),
            n,
            "time from the turn command step to the start of rotation, found by subtracting \
             (10% to 40% of the top yaw rate) / yaw_accel from the moments those rates are \
             crossed (averaged)",
        ),
    }
}

/// Gap above which two shots belong to different bursts, seconds.
pub const BURST_GAP: f64 = 1.0;

/// Pairs a start event with the next end event, counting attempts that ended with a
/// failure event or with another start (an unfinished attempt) as failures.
fn attempts(log: &EventLog, start: &str, done: &str, failed: &str) -> (Vec<f64>, usize, usize) {
    let (mut times, mut ok, mut bad) = (vec![], 0, 0);
    let mut open: Option<f64> = None;
    for e in &log.events {
        if e.event == start {
            if open.is_some() {
                bad += 1;
            }
            open = Some(e.t);
        } else if e.event == done {
            if let Some(t0) = open.take() {
                times.push(e.t - t0);
                ok += 1;
            }
        } else if e.event == failed && open.take().is_some() {
            bad += 1;
        }
    }
    (times, ok, bad)
}

/// Fits mechanism quantities from an event log.
///
/// Assumptions:
/// - `intake_attempt` marks the moment the intake starts working on a piece and
///   `intake_acquired` the moment it is secured; an attempt followed by `intake_miss` or by
///   another attempt failed. The acquire time is used by the engine as the time the intake is
///   busy per piece (FIDELITY notes, calibration.md);
/// - shots closer than [`BURST_GAP`] belong to one continuous burst, so their spacing is the
///   feed limit, not the driver;
/// - each `jam` event is one shot attempt that released nothing;
/// - `place_start`/`climb_start` mark the command and `*_done`/`*_failed` the outcome; the
///   time includes failed attempts (the arm moved either way). A start followed by another
///   start is an abandoned attempt: a failure with no duration.
pub fn events(log: &EventLog) -> Fit {
    let mut fit = Fit::default();
    let (times, ok, bad) = attempts(log, "intake_attempt", "intake_acquired", "intake_miss");
    if ok >= 3 {
        fit.estimate(
            "intake.acquire_time",
            mean(&times),
            "s",
            Some(sd(&times)),
            ok,
            "mean time from intake_attempt to intake_acquired over successful attempts",
        );
    } else {
        fit.refuse(
            "intake.acquire_time",
            format!("{ok} successful intake attempts; need 3"),
        );
    }
    success(&mut fit, "intake.success", ok, bad);
    let shots = log.count("shot");
    let gaps = shot_gaps(log);
    if gaps.len() >= 5 {
        let m = mean(&gaps);
        // Shot events that share a timestamp are one multi-lane volley: the spacing is between
        // volleys and the rate counts every piece.
        let per = per_volley(log);
        fit.estimate(
            "shooter.rate",
            per / m,
            "pieces/s",
            Some(per * sd(&gaps) / (m * m)),
            gaps.len(),
            format!(
                "pieces per release time ({per:.3}) / mean spacing of consecutive distinct shot \
                 times closer than {BURST_GAP} s (one burst) with no jam between them; assumes \
                 one shot event per piece and that shots sharing a timestamp left together; sd \
                 from the spacing spread to first order"
            ),
        );
    } else {
        fit.refuse(
            "shooter.rate",
            format!(
                "{} shot spacings inside bursts (gap at most {BURST_GAP} s); need 5",
                gaps.len()
            ),
        );
    }
    let jams = log.count("jam");
    let tries = shots + jams;
    if tries >= 20 {
        let p = jams as f64 / tries as f64;
        if p <= 0.5 {
            fit.estimate(
                "shooter.jam_chance",
                p,
                "1",
                Some((p * (1. - p) / tries as f64).sqrt()),
                tries,
                "jam events / (shot + jam events); sd is the standard error of the proportion",
            );
        } else {
            fit.refuse(
                "shooter.jam_chance",
                format!("{p:.2} is above the engine's limit of 0.5"),
            );
        }
    } else if jams > 0 {
        fit.refuse(
            "shooter.jam_chance",
            format!("{tries} shot attempts; need 20"),
        );
    }
    for (group, done, failed) in [
        ("placement", "place_done", "place_failed"),
        ("climb", "climb_done", "climb_failed"),
    ] {
        let start = if group == "placement" {
            "place_start"
        } else {
            "climb_start"
        };
        let mut times = vec![];
        let (mut ok, mut bad) = (0, 0);
        let mut open: Option<f64> = None;
        for e in &log.events {
            if e.event == start {
                // A new start before an outcome: the earlier attempt was abandoned. It counts
                // as a failure (as for the intake) but has no duration.
                if open.is_some() {
                    bad += 1;
                }
                open = Some(e.t);
            } else if e.event == done || e.event == failed {
                if let Some(t0) = open.take() {
                    times.push(e.t - t0);
                    if e.event == done {
                        ok += 1;
                    } else {
                        bad += 1;
                    }
                }
            }
        }
        let name = format!("{group}.time");
        if times.len() >= 3 {
            fit.estimate(
                &name,
                mean(&times),
                "s",
                Some(sd(&times)),
                times.len(),
                format!("mean time from {start} to {done} or {failed}"),
            );
        } else if ok + bad > 0 || log.count(start) > 0 {
            fit.refuse(&name, format!("{} finished attempts; need 3", times.len()));
        }
        if ok + bad > 0 || log.count(start) > 0 {
            success(&mut fit, &format!("{group}.success"), ok, bad);
        }
    }
    if log.count("score") > 0 {
        fit.notes.push(
            "score events were counted but not fitted: scoring success depends on the shot model \
             and the target, not on a profile quantity"
                .into(),
        );
    }
    if !log.unknown.is_empty() {
        fit.notes
            .push(format!("ignored unknown events: {:?}", log.unknown));
    }
    fit
}
fn success(fit: &mut Fit, name: &str, ok: usize, bad: usize) {
    let n = ok + bad;
    if n >= 5 {
        let p = ok as f64 / n as f64;
        fit.estimate(
            name,
            p,
            "1",
            Some((p * (1. - p) / n as f64).sqrt()),
            n,
            "successes / attempts; sd is the standard error of the proportion",
        );
    } else {
        fit.refuse(name, format!("{n} attempts; need 5"));
    }
}

/// Rounds to six significant digits for a readable profile.
fn tidy(v: f64) -> f64 {
    if v == 0. || !v.is_finite() {
        return v;
    }
    let scale = 10f64.powi(5 - v.abs().log10().floor() as i32);
    (v * scale).round() / scale
}

/// A fitted log and the source entry it becomes in a profile.
pub struct Input<'a> {
    pub id: &'a str,
    pub kind: SourceKind,
    pub sha256: &'a str,
    pub samples: usize,
    pub synthetic: bool,
    pub description: String,
    pub fit: &'a Fit,
}

/// Builds a profile from fits. Fitted quantities name their source file by hash. A fitted
/// value outside the engine's range is moved to `refused` (returned) instead of failing.
pub fn profile(
    id: &str,
    name: &str,
    inputs: &[Input],
    mass: Option<f64>,
) -> Result<(Profile, Vec<Refusal>)> {
    let mut p = Profile {
        format: calibration::FORMAT.into(),
        version: calibration::VERSION,
        id: id.into(),
        name: name.into(),
        robot: None,
        created: None,
        notes: Some(format!(
            "Fitted by frc-sim calibration fit from {} log(s).{} Fitted values carry the method \
             and its assumptions in their notes.",
            inputs.len(),
            if inputs.iter().any(|i| i.synthetic) {
                " SYNTHETIC: the logs are generated test data, not a real robot."
            } else {
                ""
            }
        )),
        sources: vec![],
        drivetrain: None,
        mechanisms: None,
    };
    let mut refused = vec![];
    for input in inputs {
        p.sources.push(Source {
            id: input.id.into(),
            kind: input.kind,
            description: Some(input.description.clone()),
            conditions: None,
            date: None,
            file_sha256: Some(input.sha256.into()),
            samples: Some(input.samples.max(1) as u32),
            synthetic: input.synthetic,
        });
        for e in &input.fit.estimates {
            let Some(spec) = calibration::spec_of(&e.quantity) else {
                continue;
            };
            let q = Quantity {
                value: Some(tidy(e.value)),
                unit: spec.dim.si().into(),
                provenance: Provenance::Fitted,
                source: Some(input.id.into()),
                uncertainty: e.sd.map(|sd| Uncertainty::Sd { sd: tidy(sd) }),
                samples: Some(e.samples.max(1)),
                conditions: None,
                notes: Some(e.method.clone()),
            };
            let issues = calibration::quantity_issues(&e.quantity, &q);
            if let Some(issue) = issues.first() {
                refused.push(Refusal {
                    quantity: e.quantity.clone(),
                    reason: format!(
                        "fitted {} {} but {}: {}",
                        e.value, e.unit, issue.code, issue.message
                    ),
                });
                continue;
            }
            p.set(&e.quantity, q)?;
        }
        if let Some(c) = &input.fit.curve {
            p.drivetrain
                .get_or_insert_with(Default::default)
                .accel_curve = Some(Curve {
                points: c.points.iter().map(|[v, a]| [tidy(*v), tidy(*a)]).collect(),
                unit: ["m/s".into(), "m/s^2".into()],
                provenance: Provenance::Fitted,
                source: Some(input.id.into()),
                samples: Some(c.samples.max(1)),
                conditions: None,
                notes: Some(c.method.clone()),
            });
            if !calibration::curve_issues(p.curve().expect("just set")).is_empty() {
                refused.push(Refusal {
                    quantity: "accel_curve".into(),
                    reason: "the fitted curve is outside the engine's curve limits".into(),
                });
                if let Some(d) = p.drivetrain.as_mut() {
                    d.accel_curve = None;
                }
            }
        }
    }
    if let Some(m) = mass {
        p.set(
            "mass",
            Quantity {
                value: Some(m),
                unit: "kg".into(),
                provenance: Provenance::Estimated,
                source: None,
                uncertainty: None,
                samples: None,
                conditions: None,
                notes: Some(
                    "entered on the command line, not read from a log; change provenance to \
                     Measured and name a source if it was weighed"
                        .into(),
                ),
            },
        )?;
    }
    calibration::check(&p)?;
    Ok((p, refused))
}

/// Outcomes measured directly from a log, for a validation dataset. Each is the mean over the
/// runs found, with the spread between runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outcome {
    pub value: f64,
    pub sd: f64,
    pub samples: u32,
}
fn outcome(x: &[f64]) -> Option<Outcome> {
    (!x.is_empty()).then(|| Outcome {
        value: mean(x),
        sd: sd(x),
        samples: x.len() as u32,
    })
}
/// Per standing start: (command step time, index of the step, index at top speed).
/// (command step time, index of the step, index at top speed) of one standing start.
type Run = (f64, usize, usize);
fn runs(log: &DriveLog) -> Option<(Vec<f64>, Vec<Run>)> {
    let (s, _) = speeds(log)?;
    let cx = log.get("cmd_vx_mps")?;
    let cy = log.get("cmd_vy_mps");
    let cmd: Vec<f64> = cx
        .iter()
        .enumerate()
        .map(|(i, v)| v.hypot(cy.map_or(0., |c| c[i])))
        .collect();
    let p99 = quantile(&s, 0.99);
    let vtop = median(
        &s.iter()
            .copied()
            .filter(|v| *v >= TOP * p99)
            .collect::<Vec<_>>(),
    );
    let rest = (0.05 * vtop).max(0.1);
    let out = rises(&s, rest, TOP * vtop)
        .into_iter()
        .filter_map(|(r, j)| {
            let step = command_step(&cmd, r, quantile(&cmd[r..=j], 0.9))?;
            Some((log.t[step], step, j))
        })
        .collect();
    Some((s, out))
}
/// Seconds from the command step to first reaching `speed`, per standing start.
pub fn accel_time(log: &DriveLog, speed: f64) -> Option<Outcome> {
    let (s, runs) = runs(log)?;
    let x: Vec<f64> = runs
        .iter()
        .filter_map(|&(t0, step, j)| {
            let end = (j + 500).min(s.len() - 1);
            Some(crossing(&log.t, &s, step, end, speed)? - t0)
        })
        .collect();
    outcome(&x)
}
/// Seconds from the command step until the path from the start position reaches `distance`.
pub fn traversal(log: &DriveLog, distance: f64) -> Option<Outcome> {
    let (_, runs) = runs(log)?;
    let x = log.get("x_m")?;
    let y = log.get("y_m");
    let d = |i: usize, k: usize| (x[k] - x[i]).hypot(y.map_or(0., |y| y[k] - y[i]));
    let out: Vec<f64> = runs
        .iter()
        .filter_map(|&(t0, step, _)| {
            let k = (step + 1..x.len()).find(|&k| d(step, k) >= distance)?;
            let (a, b) = (d(step, k - 1), d(step, k));
            Some(log.t[k - 1] + (distance - a) / (b - a) * (log.t[k] - log.t[k - 1]) - t0)
        })
        .collect();
    outcome(&out)
}
/// Metres travelled from the command to stop (command falling below half of its level while
/// at top speed) until the speed is back under the rest threshold, per stop. Also returns the
/// mean speed at the stop command.
pub fn stopping_distance(log: &DriveLog) -> Option<(Outcome, f64)> {
    let (s, _) = speeds(log)?;
    let x = log.get("x_m")?;
    let y = log.get("y_m");
    let cx = log.get("cmd_vx_mps")?;
    let cy = log.get("cmd_vy_mps");
    let cmd: Vec<f64> = cx
        .iter()
        .enumerate()
        .map(|(i, v)| v.hypot(cy.map_or(0., |c| c[i])))
        .collect();
    let p99 = quantile(&s, 0.99);
    let vtop = median(
        &s.iter()
            .copied()
            .filter(|v| *v >= TOP * p99)
            .collect::<Vec<_>>(),
    );
    let rest = (0.05 * vtop).max(0.1);
    let mut dist = vec![];
    let mut from = vec![];
    let half = quantile(&cmd, 0.99) / 2.;
    for (k, j) in falls(&s, rest, TOP * vtop) {
        // The stop command: the first sample under half the command level. The robot reacts
        // late, so it may lie before the last sample at top speed.
        let mut drop = k;
        while drop > 0 && cmd[drop] < half {
            drop -= 1;
        }
        let Some(drop) = (drop..=j).find(|&i| cmd[i] < half) else {
            continue;
        };
        if drop == 0 {
            continue;
        }
        dist.push((x[j] - x[drop]).hypot(y.map_or(0., |y| y[j] - y[drop])));
        from.push(s[drop - 1]);
    }
    Some((outcome(&dist)?, mean(&from)))
}
/// Spacings of consecutive shots inside one burst: at most [`BURST_GAP`] apart with no jam
/// between them (a jam is fitted separately as `shooter.jam_chance`).
pub fn shot_gaps(log: &EventLog) -> Vec<f64> {
    let mut gaps = vec![];
    let mut last: Option<f64> = None;
    for e in &log.events {
        match e.event.as_str() {
            "shot" => {
                if let Some(t0) = last {
                    let g = e.t - t0;
                    if g > 0. && g <= BURST_GAP {
                        gaps.push(g);
                    }
                }
                last = Some(e.t);
            }
            "jam" => last = None,
            _ => {}
        }
    }
    gaps
}
/// Shot events per distinct shot timestamp: 1 for a single-lane feed, the lane count when a
/// multi-lane shooter logs its pieces of one volley at the same time.
pub fn per_volley(log: &EventLog) -> f64 {
    let times: Vec<f64> = log
        .events
        .iter()
        .filter(|e| e.event == "shot")
        .map(|e| e.t)
        .collect();
    let mut distinct = times.clone();
    distinct.dedup();
    if distinct.is_empty() {
        1.
    } else {
        times.len() as f64 / distinct.len() as f64
    }
}
/// Mean spacing of consecutive shots inside bursts, seconds.
pub fn shot_interval(log: &EventLog) -> Option<Outcome> {
    outcome(&shot_gaps(log))
}
/// Time from intake_attempt to intake_acquired over successful attempts, seconds.
pub fn acquire_time(log: &EventLog) -> Option<Outcome> {
    outcome(&attempts(log, "intake_attempt", "intake_acquired", "intake_miss").0)
}
