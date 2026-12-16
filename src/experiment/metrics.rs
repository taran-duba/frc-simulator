//! Trial metrics computed from the ledger and the final snapshot.
//!
//! This started as the Rust port of web/metrics.ts and adds alliance and match metrics. One
//! definition differs: `zero_point_entries` counts scoreless entries into EITHER alliance's
//! target, while web/metrics.ts later moved entries into the opponent's target to its own-goal
//! row (MET-03). The stored count is hashed into version 2 records and recomputed from their
//! retained events, so its meaning is kept; the experiment views say what it counts
//! (web/experiments.ts `metricNotes`). Direct
//! robot points and alliance totals are deliberately separate: a robot's direct points are the
//! positive `Entry`, `Place` and `Climb` credits it earned for its own alliance; an alliance
//! score also includes rule awards, awards caused by opponent fouls, corrections and debits.
use crate::model::Season;
use crate::sim::{Event, Snapshot};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One ledger line. Serializes byte for byte like `sim::Event`, so a retained event list
/// hashes to the trial's ledger hash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedgerEvent {
    pub id: usize,
    pub tick: u32,
    pub phase: usize,
    pub kind: String,
    pub robot: Option<usize>,
    pub piece: Option<usize>,
    pub side: usize,
    pub delta: i32,
}
impl From<&Event> for LedgerEvent {
    fn from(e: &Event) -> Self {
        Self {
            id: e.id,
            tick: e.tick,
            phase: e.phase,
            kind: e.kind.clone(),
            robot: e.robot,
            piece: e.piece,
            side: e.side,
            delta: e.delta,
        }
    }
}
/// The fields metrics read from an event, borrowed from either event type.
#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub tick: u32,
    pub phase: usize,
    pub kind: &'a str,
    pub robot: Option<usize>,
    pub side: usize,
    pub delta: i32,
}
impl<'a> From<&'a Event> for Line<'a> {
    fn from(e: &'a Event) -> Self {
        Line {
            tick: e.tick,
            phase: e.phase,
            kind: &e.kind,
            robot: e.robot,
            side: e.side,
            delta: e.delta,
        }
    }
}
impl<'a> From<&'a LedgerEvent> for Line<'a> {
    fn from(e: &'a LedgerEvent) -> Self {
        Line {
            tick: e.tick,
            phase: e.phase,
            kind: &e.kind,
            robot: e.robot,
            side: e.side,
            delta: e.delta,
        }
    }
}

/// End-of-match facts that are not in the ledger.
#[derive(Debug, Clone, PartialEq)]
pub struct Final {
    pub tick: u32,
    pub score: [i32; 2],
    pub entries: [u32; 2],
    pub ranking: [u32; 2],
    pub robots: Vec<FinalRobot>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct FinalRobot {
    pub inventory: usize,
    pub completed: Option<u32>,
    pub timeout: bool,
    pub stalled: bool,
    pub missed: u32,
}
impl From<&Snapshot> for Final {
    fn from(s: &Snapshot) -> Self {
        Final {
            tick: s.tick,
            score: s.score,
            entries: s.entries,
            ranking: [s.rules[0].ranking, s.rules[1].ranking],
            robots: s
                .robots
                .iter()
                .map(|r| FinalRobot {
                    inventory: r.inventory.len(),
                    completed: r.auto.completed,
                    timeout: r.auto.timeout,
                    stalled: r.auto.stalled,
                    missed: r.auto.missed,
                })
                .collect(),
        }
    }
}
impl Final {
    /// Reads the same facts from a serialized snapshot (version 1 records store one).
    pub fn from_json(snapshot: &Value) -> Result<Final> {
        #[derive(Deserialize)]
        struct Auto {
            completed: Option<u32>,
            timeout: bool,
            stalled: bool,
            missed: u32,
        }
        #[derive(Deserialize)]
        struct Robot {
            inventory: Vec<usize>,
            auto: Auto,
        }
        #[derive(Deserialize)]
        struct Rules {
            ranking: u32,
        }
        #[derive(Deserialize)]
        struct Snap {
            tick: u32,
            score: [i32; 2],
            entries: [u32; 2],
            rules: [Rules; 2],
            robots: Vec<Robot>,
        }
        let s: Snap = serde_json::from_value(snapshot.clone()).context("Unreadable snapshot")?;
        Ok(Final {
            tick: s.tick,
            score: s.score,
            entries: s.entries,
            ranking: [s.rules[0].ranking, s.rules[1].ranking],
            robots: s
                .robots
                .into_iter()
                .map(|r| FinalRobot {
                    inventory: r.inventory.len(),
                    completed: r.auto.completed,
                    timeout: r.auto.timeout,
                    stalled: r.auto.stalled,
                    missed: r.auto.missed,
                })
                .collect(),
        })
    }
}

/// The engine's ledger holds at most this many events (`Game::log` faults beyond it).
pub const MAX_EVENTS: usize = 100_000;
/// Largest score change of one event that [`measure`] accepts. 100,000 events of 10,000 points
/// sum to 1e9, inside the 32-bit range, so the totals cannot overflow.
pub const MAX_DELTA: u32 = 10_000;
/// Ledger kinds written when an opt-in reliability draw fails (FIDELITY_SPEC section 2.2).
pub const FAILURE_KINDS: [&str; 4] = ["Intake miss", "Feed jam", "Placement failed", "Climb slip"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failures {
    pub intake_miss: u32,
    pub feed_jam: u32,
    pub placement_failed: u32,
    pub climb_slip: u32,
}
impl Failures {
    /// The sum of the four counts, `None` if a stored record holds counts too large to add.
    pub fn checked_total(&self) -> Option<u32> {
        [self.feed_jam, self.placement_failed, self.climb_slip]
            .iter()
            .try_fold(self.intake_miss, |sum, n| sum.checked_add(*n))
    }
    pub fn total(&self) -> u32 {
        self.checked_total().unwrap_or(u32::MAX)
    }
}
/// Autonomous route report from the final snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoMetrics {
    /// Tick the authored route finished. Absent when it did not finish or there is no route.
    pub completed_tick: Option<u32>,
    pub missed_actions: u32,
    pub stalled: bool,
    pub timeout: bool,
}
/// What one robot did. Points are direct credits only, never the alliance total.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotMetrics {
    pub id: String,
    pub side: usize,
    /// Positive `Entry`, `Place` and `Climb` credits this robot earned for its own alliance.
    pub direct_points: i32,
    pub points_per_minute: f64,
    /// Seconds to the first direct credit. Absent when it earned none.
    pub first_credit_s: Option<f64>,
    pub pickups: u32,
    /// Release attempts, credited or not.
    pub releases: u32,
    pub credited_entries: u32,
    /// Entries by this robot that scored nothing (inactive target, wrong goal or zero value),
    /// into either alliance's target. web/metrics.ts counts only this alliance's targets under
    /// "Zero-point entries" and the rest as own-goal entries.
    pub zero_point_entries: u32,
    pub placements: u32,
    pub climbs: u32,
    pub failures: Failures,
    pub final_inventory: usize,
    pub auto: AutoMetrics,
    /// Direct points per phase, in season phase order.
    pub points_by_phase: Vec<i32>,
}
/// One alliance's totals. `score = direct_points + awards_from_opponent + other_points - debits`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllianceMetrics {
    pub side: usize,
    pub score: i32,
    pub ranking_points: u32,
    pub credited_entries: u32,
    /// Sum of the direct points of this alliance's robots.
    pub direct_points: i32,
    /// Points removed from this alliance: penalties, dislodged pieces and negative corrections.
    /// A positive number.
    pub debits: i32,
    /// Points credited to this alliance by `OpponentAward` rule effects, that is, by the other
    /// alliance's fouls. Kept apart from `debits`: a foul that awards the opponent does not
    /// lower the offender's own score.
    pub awards_from_opponent: i32,
    /// Every other positive credit: rule awards, unattributed credits and corrections.
    pub other_points: i32,
    /// Net score change per phase, in season phase order.
    pub points_by_phase: Vec<i32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchResult {
    Win,
    Tie,
    Loss,
}
/// Everything kept per trial instead of the event list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrialMetrics {
    /// SHA-256 of the serialized ledger.
    pub ledger: String,
    pub ticks: u32,
    pub events: usize,
    pub score: [i32; 2],
    pub ranking: [u32; 2],
    pub robots: Vec<RobotMetrics>,
    pub alliances: [AllianceMetrics; 2],
    /// Focus robot's alliance score minus the other alliance's.
    pub margin: i32,
    /// From the focus robot's alliance.
    pub result: MatchResult,
}

fn credit(kind: &str) -> Option<usize> {
    ["Entry ", "Place ", "Climb "]
        .iter()
        .position(|p| kind.len() > p.len() && kind.starts_with(p))
}
fn failure(kind: &str) -> Option<usize> {
    FAILURE_KINDS.iter().position(|k| {
        kind.strip_prefix(k)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    })
}

/// Computes the metrics of one finished run. `slot` is the focus robot.
pub fn measure<'a>(
    season: &Season,
    slot: usize,
    events: impl Iterator<Item = Line<'a>>,
    end: &Final,
    ledger: String,
) -> Result<TrialMetrics> {
    let phases = season.phases.len();
    ensure!(
        end.robots.len() == season.robots.len() && slot < season.robots.len(),
        "Snapshot and season disagree on the robots"
    );
    let mut robots: Vec<RobotMetrics> = season
        .robots
        .iter()
        .zip(&end.robots)
        .map(|(r, f)| RobotMetrics {
            id: r.id.clone(),
            side: r.side,
            direct_points: 0,
            points_per_minute: 0.,
            first_credit_s: None,
            pickups: 0,
            releases: 0,
            credited_entries: 0,
            zero_point_entries: 0,
            placements: 0,
            climbs: 0,
            failures: Failures::default(),
            final_inventory: f.inventory,
            auto: AutoMetrics {
                completed_tick: f.completed,
                missed_actions: f.missed,
                stalled: f.stalled,
                timeout: f.timeout,
            },
            points_by_phase: vec![0; phases],
        })
        .collect();
    let mut alliances = [0, 1].map(|side| AllianceMetrics {
        side,
        score: end.score[side],
        ranking_points: end.ranking[side],
        credited_entries: end.entries[side],
        direct_points: 0,
        debits: 0,
        awards_from_opponent: 0,
        other_points: 0,
        points_by_phase: vec![0; phases],
    });
    let mut total = [0i32; 2];
    let mut count = 0;
    for e in events {
        count += 1;
        ensure!(
            e.side < 2 && e.phase < phases && e.robot.is_none_or(|i| i < robots.len()),
            "Event {count} names an unknown side, phase or robot"
        );
        // The engine never logs a larger change than this (corrections are capped at 1000 and
        // rule values are validated), and with at most `MAX_EVENTS` events no sum below can
        // leave the 32-bit range. Retained events of a stored record are untrusted input.
        ensure!(
            count <= MAX_EVENTS && e.delta.abs_diff(0) <= MAX_DELTA,
            "Event {count} is beyond what the engine can log ({MAX_EVENTS} events, {MAX_DELTA} points each)"
        );
        let a = &mut alliances[e.side];
        total[e.side] += e.delta;
        a.points_by_phase[e.phase] += e.delta;
        if e.delta < 0 {
            a.debits -= e.delta;
        } else if e.delta > 0 && e.kind.starts_with("Rule ") && e.kind.contains(" OpponentAward(") {
            a.awards_from_opponent += e.delta;
        }
        let Some(i) = e.robot else { continue };
        let r = &mut robots[i];
        match e.kind {
            "Pickup" => r.pickups += 1,
            "Release" => r.releases += 1,
            _ => {}
        }
        if let Some(k) = failure(e.kind) {
            let f = &mut r.failures;
            *[
                &mut f.intake_miss,
                &mut f.feed_jam,
                &mut f.placement_failed,
                &mut f.climb_slip,
            ][k] += 1;
        }
        if e.kind.starts_with("Entry ") && e.delta == 0 {
            r.zero_point_entries += 1;
        }
        if e.side == r.side && e.delta > 0 {
            if let Some(k) = credit(e.kind) {
                r.direct_points += e.delta;
                r.points_by_phase[e.phase] += e.delta;
                r.first_credit_s.get_or_insert(f64::from(e.tick) / 100.);
                *[&mut r.credited_entries, &mut r.placements, &mut r.climbs][k] += 1;
                a.direct_points += e.delta;
            }
        }
    }
    ensure!(
        total == end.score,
        "Ledger totals {total:?} do not match the final score {:?}",
        end.score
    );
    for r in &mut robots {
        r.points_per_minute = if end.tick == 0 {
            0.
        } else {
            f64::from(r.direct_points) * 6000. / f64::from(end.tick)
        };
    }
    for a in &mut alliances {
        a.other_points = a.score - a.direct_points - a.awards_from_opponent + a.debits;
    }
    let side = season.robots[slot].side;
    let margin = end.score[side] - end.score[1 - side];
    Ok(TrialMetrics {
        ledger,
        ticks: end.tick,
        events: count,
        score: end.score,
        ranking: end.ranking,
        robots,
        alliances,
        margin,
        result: match margin {
            1.. => MatchResult::Win,
            0 => MatchResult::Tie,
            _ => MatchResult::Loss,
        },
    })
}

/// One summarized quantity. `value` reads it from a trial for the focus robot `slot`.
pub struct Metric {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub higher_is_better: bool,
    value: fn(&TrialMetrics, usize) -> Option<f64>,
}
impl Metric {
    pub fn value(&self, trial: &TrialMetrics, slot: usize) -> Option<f64> {
        (self.value)(trial, slot).filter(|v| v.is_finite())
    }
    /// True for a metric a finished match can lack: the time to the first credit (absent when
    /// the robot never scored) and the route time (absent when the route never finished).
    pub fn optional(&self) -> bool {
        matches!(self.key, "focus.first_credit_s" | "focus.auto_completed_s")
    }
}
fn own(t: &TrialMetrics, slot: usize) -> &AllianceMetrics {
    &t.alliances[t.robots[slot].side]
}
fn other(t: &TrialMetrics, slot: usize) -> &AllianceMetrics {
    &t.alliances[1 - t.robots[slot].side]
}
macro_rules! metric {
    ($key:literal, $label:literal, $unit:literal, $better:literal, |$t:ident, $s:ident| $value:expr) => {
        Metric {
            key: $key,
            label: $label,
            unit: $unit,
            higher_is_better: $better,
            value: |$t, $s| $value,
        }
    };
}
/// Every summarized metric. Where "better" is a convention rather than obvious it is stated:
/// more pickups and releases count as better (more activity), fewer pieces left in the robot
/// at the end count as better.
pub const METRICS: &[Metric] = &[
    metric!(
        "focus.direct_points",
        "Direct points",
        "points",
        true,
        |t, s| Some(f64::from(t.robots[s].direct_points))
    ),
    metric!(
        "focus.points_per_minute",
        "Direct points per minute",
        "points/min",
        true,
        |t, s| Some(t.robots[s].points_per_minute)
    ),
    metric!(
        "focus.first_credit_s",
        "Time to first credit",
        "s",
        false,
        |t, s| t.robots[s].first_credit_s
    ),
    metric!("focus.pickups", "Pickups", "pieces", true, |t, s| Some(
        f64::from(t.robots[s].pickups)
    )),
    metric!("focus.releases", "Releases", "pieces", true, |t, s| Some(
        f64::from(t.robots[s].releases)
    )),
    metric!(
        "focus.credited_entries",
        "Credited entries",
        "pieces",
        true,
        |t, s| Some(f64::from(t.robots[s].credited_entries))
    ),
    metric!(
        "focus.zero_point_entries",
        "Zero-point entries",
        "pieces",
        false,
        |t, s| Some(f64::from(t.robots[s].zero_point_entries))
    ),
    metric!("focus.placements", "Placements", "pieces", true, |t, s| {
        Some(f64::from(t.robots[s].placements))
    }),
    metric!("focus.climbs", "Climbs", "count", true, |t, s| Some(
        f64::from(t.robots[s].climbs)
    )),
    metric!(
        "focus.failures",
        "Mechanism failures",
        "events",
        false,
        |t, s| Some(f64::from(t.robots[s].failures.total()))
    ),
    metric!(
        "focus.final_inventory",
        "Pieces left in the robot",
        "pieces",
        false,
        |t, s| Some(t.robots[s].final_inventory as f64)
    ),
    metric!(
        "focus.auto_completed_s",
        "Autonomous route time",
        "s",
        false,
        |t, s| t.robots[s].auto.completed_tick.map(|n| f64::from(n) / 100.)
    ),
    metric!(
        "focus.auto_missed",
        "Missed autonomous actions",
        "count",
        false,
        |t, s| Some(f64::from(t.robots[s].auto.missed_actions))
    ),
    metric!(
        "alliance.score",
        "Alliance score",
        "points",
        true,
        |t, s| Some(f64::from(own(t, s).score))
    ),
    metric!(
        "alliance.ranking_points",
        "Alliance ranking points",
        "points",
        true,
        |t, s| Some(f64::from(own(t, s).ranking_points))
    ),
    metric!(
        "alliance.credited_entries",
        "Alliance credited entries",
        "pieces",
        true,
        |t, s| Some(f64::from(own(t, s).credited_entries))
    ),
    metric!(
        "alliance.debits",
        "Alliance penalties and debits",
        "points",
        false,
        |t, s| Some(f64::from(own(t, s).debits))
    ),
    metric!(
        "alliance.awards_to_opponent",
        "Points given to the opponent by fouls",
        "points",
        false,
        |t, s| Some(f64::from(other(t, s).awards_from_opponent))
    ),
    metric!(
        "opponent.score",
        "Opponent score",
        "points",
        false,
        |t, s| Some(f64::from(other(t, s).score))
    ),
    metric!(
        "match.margin",
        "Score margin",
        "points",
        true,
        |t, _s| Some(f64::from(t.margin))
    ),
];
pub fn metric(key: &str) -> Result<&'static Metric> {
    METRICS.iter().find(|m| m.key == key).with_context(|| {
        format!(
            "E_METRIC unknown metric {key}. Known: {}",
            METRICS.iter().map(|m| m.key).collect::<Vec<_>>().join(", ")
        )
    })
}
/// The end-of-match facts a stored trial carries, for recomputing metrics from retained events.
impl From<&TrialMetrics> for Final {
    fn from(m: &TrialMetrics) -> Self {
        Final {
            tick: m.ticks,
            score: m.score,
            entries: [
                m.alliances[0].credited_entries,
                m.alliances[1].credited_entries,
            ],
            ranking: m.ranking,
            robots: m
                .robots
                .iter()
                .map(|r| FinalRobot {
                    inventory: r.final_inventory,
                    completed: r.auto.completed_tick,
                    timeout: r.auto.timeout,
                    stalled: r.auto.stalled,
                    missed: r.auto.missed_actions,
                })
                .collect(),
        }
    }
}
