//! Opt-in driver behaviour for bot-controlled robots. See docs/FIDELITY_SPEC.md 2.3 and 3 and
//! docs/fidelity/driver-bots.md.
//!
//! A robot's driver profile is *active* on a tick when its bot policy drives it (the test
//! `control` already uses: not the human's slot, no authored route in Auto, not a Coast phase)
//! and the profile sets at least one behavioural field. Nothing here runs otherwise, so a robot
//! without `driver`, or with only a `label`, replays the legacy bot exactly. A human driving a
//! robot that has a profile (with or without assist) is never affected.
//!
//! Driver fields act on controller commands, their timing and objective choice only. They never
//! touch a score, a piece or a pose. Draws come from the DRIVER_* streams of `random`, keyed by
//! the match seed, the stable robot index and this robot's own attempt counter per stream. The
//! counters live on `State`, which is never reset during a match (the bot `Memory` is wiped at
//! every phase boundary and would replay the same draws).
use super::*;

/// Bound on gain × loop lag for the built-in proportional controllers (rad). A proportional
/// gain K on an integrator behind a pure delay T is stable for K·T < π/2; 0.5 keeps a phase
/// margin of about 61°, which also covers the sample-and-hold of a bot decision. See `gain`.
/// The bound depends on the lag only; the yaw acceleration limit is handled by `turn`.
pub const LOOP_LAG: f32 = 0.5;
/// An aim offset is redrawn when its attempt has not ended this long after the draw (ticks): a
/// driver whose line-up cannot work (an offset beyond a station's tolerance) re-adjusts.
pub const REAIM: u32 = 300;
/// Radius around an objective in which another robot counts as traffic (m). Targets add their
/// stand-off range to it.
pub const TRAFFIC: f32 = 1.5;
/// A goal counts as progress when `remaining` is this much below the best so far (m).
const STEP: f32 = 0.05;
/// Ticks a driver with no `align_delay` takes to line a station up by hand when the robot's
/// automation is off: the Experienced driver preset's dwell (data/driver-presets.json), uncalibrated.
const MANUAL_LINE_UP: Variation = Variation::Uniform { min: 15., max: 50. };
/// Weight of the line-up heading error in `remaining` (m per rad): turning 0.1 rad toward the
/// line-up heading counts as much progress as 5 cm of travel.
const ALIGN: f32 = 0.5;
/// Decisions in a row without progress before an objective can be abandoned.
const STALE: u32 = 2;
/// At most this many objectives are blacklisted at once; the oldest is dropped first.
const BANS: usize = 16;
/// A released piece is followed for at most this long to see whether it scored (ticks).
const FLIGHT: u32 = 800;

/// An objective a driver can commit to and abandon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Goal {
    Target(usize),
    Station(usize),
    Piece(usize),
}
impl Goal {
    fn describe(self, s: &Season) -> String {
        match self {
            Self::Target(j) => format!("Target {}", s.targets[j].id),
            Self::Station(j) => format!("Station {}", s.stations.as_ref().unwrap()[j].id),
            Self::Piece(k) => format!("Piece {k}"),
        }
    }
}

/// What a profiled driver is doing, for display and tests. Present in the snapshot only for a
/// robot whose profile has a behavioural field.
#[derive(Serialize, Clone, Debug, Default)]
pub struct DriverReport {
    /// Tick of the latest decision (the command is held until the next one).
    pub decided: u32,
    /// Tick of the next decision.
    pub next: u32,
    /// Committed objective, such as `Target basket`, `Station shelf` or `Piece 3`.
    pub objective: Option<String>,
    /// Ticks the driver still waits, lined up, before triggering.
    pub dwell_remaining: u32,
    /// Ticks the driver still hesitates after a missed or failed action.
    pub hesitation_remaining: u32,
    /// Objectives currently abandoned, with the tick each may be chosen again.
    pub abandoned: Vec<(String, u32)>,
    /// Aim offset of the current attempt, rad.
    pub aim_offset: Option<f32>,
}

/// Identity of one aim or alignment attempt: the objective and how many pieces were held.
/// A released, placed or dropped piece, or another objective, starts a new attempt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Attempt {
    pub goal: Option<Goal>,
    pub held: usize,
}

/// Per-robot driver state. Stays at its default for a robot that is never profiled.
#[derive(Default)]
pub(super) struct State {
    attempts: [u32; random::STREAMS],
    /// The profile drives this robot on this tick.
    pub active: bool,
    /// Phase index the transient state belongs to.
    phase: Option<usize>,
    /// Hold of the current decision when it counts as loop lag (ticks), else 0.
    pub hold: u32,
    /// Objective proposed by the latest plan: None keeps the committed one (recovering),
    /// Some(None) means no objective, Some(Some((goal, distance to its goal point))).
    pub next: Option<Option<(Goal, f32)>>,
    pub goal: Option<Goal>,
    chosen: u32,
    best: f32,
    progress: u32,
    /// Decisions in a row, up to the previous one, that saw no progress.
    stale: u32,
    held: Option<usize>,
    banned: Vec<(Goal, u32)>,
    aim: Option<(Attempt, u32, f32)>,
    /// Trigger attempt in progress: its key and the tick the dwell ends.
    dwell: Option<(Attempt, u32)>,
    executing: Option<Attempt>,
    /// The trigger conditions held at the latest decision.
    pub ready: bool,
    pub hesitate: u32,
    seen: usize,
    flight: Vec<(usize, u32)>,
    decided: u32,
    pub next_decision: u32,
    waiting: bool,
}

impl State {
    fn draw(&mut self, stream: u32) -> u32 {
        let n = self.attempts[stream as usize];
        self.attempts[stream as usize] = n.wrapping_add(1);
        n
    }
    /// The robot is not driven by its profile: events up to `seen` and pieces released so far
    /// are not this driver's misses or failures.
    pub fn forget(&mut self, seen: usize) {
        self.seen = seen;
        self.flight.clear();
    }
    pub fn banned(&self, goal: Goal, tick: u32) -> bool {
        self.banned
            .iter()
            .any(|&(g, until)| g == goal && tick < until)
    }
    /// The committed objective of this kind, while `reconsider_ticks` has not run out.
    pub fn kept(&self, p: &DriverProfile, tick: u32) -> Option<Goal> {
        let n = p.reconsider_ticks?;
        self.goal.filter(|_| tick < self.chosen.saturating_add(n))
    }
    pub fn propose(&mut self, goal: Goal, distance: f32) {
        self.next = Some(Some((goal, distance)));
    }
    /// The objective cannot be worked on yet through no fault of the driver (its goal is
    /// closed): time spent waiting for it is not a stall.
    pub fn wait(&mut self) {
        self.waiting = true;
    }
    /// Heading offset for this aim or alignment attempt, held until the attempt ends. None when
    /// the profile has no `aim_error`, so the legacy heading is used without any arithmetic.
    pub fn aim(
        &mut self,
        p: &DriverProfile,
        key: Attempt,
        seed: u32,
        robot: usize,
        tick: u32,
    ) -> Option<f32> {
        let sd = p.aim_error?;
        match self.aim {
            Some((k, at, offset)) if k == key && tick < at.saturating_add(REAIM) => Some(offset),
            _ => {
                let n = self.draw(random::DRIVER_AIM);
                let offset = sd * random::normal(seed, random::DRIVER_AIM, robot as u32, n);
                self.aim = Some((key, tick, offset));
                Some(offset)
            }
        }
    }
    fn report(&self, s: &Season, tick: u32) -> DriverReport {
        DriverReport {
            decided: self.decided,
            next: self.next_decision,
            objective: self.goal.map(|g| g.describe(s)),
            dwell_remaining: self.dwell.map_or(0, |(_, end)| end.saturating_sub(tick)),
            hesitation_remaining: self.hesitate.saturating_sub(tick),
            abandoned: self
                .banned
                .iter()
                .filter(|(_, until)| tick < *until)
                .map(|(g, until)| (g.describe(s), *until))
                .collect(),
            aim_offset: self.aim.map(|(_, _, o)| o),
        }
    }
}

/// What is left of an aim or station objective for the progress test of `abandon_ticks`: the
/// distance to the line-up pose plus the heading error to it, weighted by `ALIGN`. Turning into
/// line at the stand-off is progress, not a stall.
pub(super) fn remaining(travel: Vector<f32>, heading_error: f32) -> f32 {
    travel.norm() + ALIGN * heading_error.abs()
}

/// A profile with at least one field that changes behaviour. `label` alone does not.
pub fn behavioural(p: &DriverProfile) -> bool {
    p.reaction_jitter.is_some()
        || p.throttle_variation.is_some()
        || p.aim_error.is_some()
        || p.align_delay.is_some()
        || p.execution.is_some()
        || p.reconsider_ticks.is_some()
        || p.abandon_ticks.is_some()
        || p.recovery_ticks.is_some()
        || p.congestion_awareness.is_some()
        || p.risk.is_some()
        || p.pacing == Some(true)
}

/// Proportional gain `k` (1/s) limited so that gain × lag stays at `LOOP_LAG`. A lag of zero
/// returns `k` itself, so robots without delays keep the exact legacy arithmetic.
pub fn gain(k: f32, lag: f32) -> f32 {
    if lag > 0. && k * lag > LOOP_LAG {
        LOOP_LAG / lag
    } else {
        k
    }
}

/// Turn command (a fraction of `yaw_rate`, within ±1) of a proportional heading loop with gain
/// `k` (1/s) on a heading `error` (rad).
///
/// `alpha` is the yaw acceleration limit of a force-model robot (rad/s²). The commanded rate is
/// then also kept at or below `sqrt(2 alpha e)`: the rate the robot can still brake to zero at
/// `alpha` within the remaining error `e`, which is the error less what the current yaw rate
/// `omega` (rad/s) covers in the tick the command acts. So a robot that turns sluggishly does
/// not overshoot. A gain bound alone cannot do this: the rate the robot builds up grows with the
/// error, not with the gain. Loop lag is left to `gain`; with a long response delay at a low
/// `alpha` some overshoot remains (docs/fidelity/drivetrain-physics.md). Without a limit
/// (legacy robots) the result is exactly the legacy `error × k / yaw_rate` clamped to ±1.
pub fn turn(error: f32, k: f32, yaw_rate: f32, alpha: Option<f32>, omega: f32) -> f32 {
    let mut rate = error * k;
    if let Some(alpha) = alpha {
        let ahead = crate::DT * omega * error.signum();
        let stop = (2. * alpha * (error.abs() - ahead).max(0.)).sqrt();
        rate = rate.clamp(-stop, stop);
    }
    (rate / yaw_rate).clamp(-1., 1.)
}

/// Trigger tolerance multiplier for `risk`: 0.5 (and absent) is exactly the legacy threshold,
/// 0 halves every tolerance, 1 doubles it.
pub fn tolerance(risk: Option<f32>) -> f32 {
    match risk {
        None | Some(0.5) => 1.,
        Some(r) => (2. * (r - 0.5)).exp2(),
    }
}

/// Traffic at `point` as seen by robot `i` at `me`: every other robot within `radius` of the
/// point that is closer to it than `i` (ties go to the lower index) adds up to 1, more the
/// closer it is. Teammates and opponents count alike.
pub(super) fn traffic(
    others: &[(usize, Vector<f32>)],
    i: usize,
    me: Vector<f32>,
    point: Vector<f32>,
    radius: f32,
) -> f32 {
    let mine = (me - point).norm();
    others
        .iter()
        .filter(|(j, _)| *j != i)
        .map(|&(j, q)| {
            let d = (q - point).norm();
            if d < radius && (d < mine || (d == mine && j < i)) {
                1. - d / radius
            } else {
                0.
            }
        })
        .sum()
}

impl Game {
    /// The driver profile that drives robot `i` on this tick, if any.
    /// Whether robot `i` is a bot-driven robot that paces the match: on unless its driver
    /// profile sets `pacing` to false.
    pub(super) fn paces(&self, i: usize) -> bool {
        let r = &self.season.robots[i];
        r.bot.is_some()
            && self.human != Some(i)
            && self.driver_of(i).is_none_or(|p| p.pacing != Some(false))
    }
    /// The robot's driver profile: its own fields over the season's `bot_driver` for a bot.
    pub(super) fn driver_of(&self, i: usize) -> Option<&DriverProfile> {
        self.drivers[i].profile.as_ref()
    }
    pub(super) fn profile(&self, i: usize) -> Option<&DriverProfile> {
        self.driver_of(i).filter(|_| self.drivers[i].drive.active)
    }
    pub(super) fn driver_report(&self, i: usize) -> Option<DriverReport> {
        self.driver_of(i)
            .filter(|p| behavioural(p))
            .map(|_| self.drivers[i].drive.report(&self.season, self.tick))
    }
    /// Planar positions of every robot, for the traffic cost.
    pub(super) fn positions(&self) -> Vec<(usize, Vector<f32>)> {
        self.drivers
            .iter()
            .enumerate()
            .map(|(j, d)| (j, flat((*self.world.bodies[d.body].translation()).into())))
            .collect()
    }
    /// Heading and translation loop lag of robot `i` (s): the drivetrain response delays plus,
    /// on a decision of a profiled bot or of a bot with a delay, half the hold (the
    /// sample-and-hold lag). Zero for a robot without delays that no profile drives, which
    /// keeps the legacy gains.
    pub(super) fn lags(&self, i: usize) -> (f32, f32) {
        let (yaw, move_) = self.season.robots[i]
            .drivetrain
            .as_ref()
            .map_or((0, 0), |d| {
                (
                    d.yaw_response_ticks.unwrap_or(0),
                    d.response_ticks.unwrap_or(0),
                )
            });
        let hold = self.drivers[i].drive.hold as f32 / 2.;
        if yaw == 0 && move_ == 0 && hold == 0. {
            return (0., 0.);
        }
        (
            (yaw as f32 + hold) * crate::DT,
            (move_ as f32 + hold) * crate::DT,
        )
    }
    /// Start of a profiled decision: follow up on what happened since the last one, abandon a
    /// stalled objective, and draw this decision's hold and speed cap.
    pub(super) fn decide(&mut self, i: usize, policy: &Bot, p: &DriverProfile) -> (u32, f32) {
        let (seed, tick, phase) = (self.seed, self.tick, self.phase);
        let held = self.drivers[i].inventory.len();
        // Missed or failed actions of this robot since the last decision.
        let mut failed = false;
        let mut released = Vec::new();
        let mut entered = Vec::new();
        let seen = self.drivers[i].drive.seen.min(self.ledger.len());
        if p.recovery_ticks.is_some() {
            for e in &self.ledger[seen..] {
                if e.robot != Some(i) {
                    continue;
                }
                match e.kind.as_str() {
                    "Intake miss" | "Feed jam" | "Placement failed" | "Climb slip" | "Out" => {
                        failed = true
                    }
                    "Release" => released.extend(e.piece),
                    k if k.starts_with("Entry ") => entered.extend(e.piece),
                    _ => {}
                }
            }
        }
        // A released piece that comes to rest low on the field without an entry was a miss.
        let mut flight = std::mem::take(&mut self.drivers[i].drive.flight);
        flight.extend(released.into_iter().map(|id| (id, tick)));
        flight.retain(|&(id, at)| {
            if entered.contains(&id) || tick > at + FLIGHT {
                return false;
            }
            match self.balls[id].life {
                Life::Free(h) => {
                    let b = &self.world.bodies[h];
                    let low = b.translation().z
                        < 2. * self.season.piece_at(self.balls[id].kind).extent() + 0.05;
                    if tick > at + 20 && low && b.linvel().norm() < 0.3 {
                        failed = true;
                        false
                    } else {
                        true
                    }
                }
                Life::Processing(..) => true,
                _ => false,
            }
        });
        let d = &mut self.drivers[i].drive;
        d.flight = flight;
        d.seen = self.ledger.len();
        if d.phase != Some(phase) {
            // A new phase starts with a fresh view: objectives, line-ups and pauses end.
            d.phase = Some(phase);
            d.goal = None;
            d.aim = None;
            d.dwell = None;
            d.executing = None;
            d.hesitate = 0;
            d.held = None;
        }
        if let (true, Some(n)) = (failed, p.recovery_ticks) {
            d.hesitate = d.hesitate.max(tick + n);
        }
        if d.held != Some(held) {
            d.held = Some(held);
            d.progress = tick;
        }
        // Progress is observed at decisions only. An objective is abandoned once more than
        // `abandon_ticks` have passed since the last progress and at least `STALE` decisions in
        // a row have seen none, so a hold near or above `abandon_ticks` (and the overshoot of a
        // held command) does not abandon an objective the driver is still closing on.
        d.stale = if d.progress < d.decided {
            d.stale.saturating_add(1)
        } else {
            0
        };
        if let (Some(n), Some(goal)) = (p.abandon_ticks, d.goal) {
            if tick.saturating_sub(d.progress) > n && d.stale >= STALE {
                d.banned.retain(|&(_, until)| tick < until);
                if d.banned.len() >= BANS {
                    d.banned.remove(0);
                }
                d.banned.push((goal, tick + 2 * n));
                d.goal = None;
                d.aim = None;
                d.dwell = None;
                d.executing = None;
            }
        }
        let hold = policy.reaction_ticks
            + p.reaction_jitter.map_or(0, |j| {
                let n = d.draw(random::DRIVER_REACTION);
                ((random::unit(seed, random::DRIVER_REACTION, i as u32, n) * (j + 1) as f32) as u32)
                    .min(j)
            });
        let cap = p.throttle_variation.map_or(policy.speed_scale, |x| {
            let n = d.draw(random::DRIVER_THROTTLE);
            policy.speed_scale * (1. - x * random::unit(seed, random::DRIVER_THROTTLE, i as u32, n))
        });
        d.decided = tick;
        (hold, cap)
    }
    /// End of a profiled decision: commit the objective the plan chose, then apply hesitation,
    /// the alignment dwell and execution to the trigger. Returns a tick at which the driver
    /// should decide again before its hold runs out (the end of a dwell or a pause).
    pub(super) fn settle(&mut self, i: usize, p: &DriverProfile, cmd: &mut Input) -> Option<u32> {
        let (seed, tick) = (self.seed, self.tick);
        let busy = self.drivers[i].task.is_some();
        let wants_station = cmd.place || cmd.climb;
        let posed = !busy && wants_station && self.candidates(i, *cmd).next().is_some();
        let held = self.drivers[i].inventory.len();
        // Without automation the driver lines a station up by hand before the usual dwell.
        let line_up = (wants_station && self.season.robots[i].auto_align == Some(false))
            .then(|| p.align_delay.clone().unwrap_or(MANUAL_LINE_UP));
        let d = &mut self.drivers[i].drive;
        if let Some(next) = d.next.take() {
            let goal = next.map(|(g, _)| g);
            if goal != d.goal {
                d.goal = goal;
                d.chosen = tick;
                d.best = f32::INFINITY;
                d.progress = tick;
            }
            if let Some((_, distance)) = next {
                if distance < d.best - STEP {
                    d.best = distance;
                    d.progress = tick;
                }
            }
        }
        if busy {
            d.progress = tick;
        }
        let withhold = |cmd: &mut Input| {
            cmd.fire = false;
            cmd.place = false;
            cmd.climb = false;
        };
        if tick < d.hesitate && !busy {
            *cmd = Input::default();
            d.ready = false;
            // A pause is the driver's own hesitation, not a stalled objective.
            d.progress = tick;
            return Some(d.hesitate);
        }
        let gated = p.align_delay.is_some() || p.execution.is_some() || line_up.is_some();
        let ready = !busy && (cmd.fire || posed);
        d.ready = ready;
        if ready || std::mem::take(&mut d.waiting) {
            d.progress = tick;
        }
        if !gated || busy {
            return None;
        }
        if !ready {
            // Not lined up: nothing to trigger, and a station must not start on a held command.
            d.dwell = None;
            d.executing = None;
            withhold(cmd);
            return None;
        }
        // A shot attempt is the line-up on one target and lasts through the volley; a placement
        // or climb attempt is one piece (or one climb) at one station.
        let key = Attempt {
            goal: d.goal,
            held: if cmd.fire { 0 } else { held },
        };
        if d.executing == Some(key) {
            return None;
        }
        d.executing = None;
        let line_up = line_up.filter(|_| !cmd.fire);
        if p.align_delay.is_some() || line_up.is_some() {
            let end = match d.dwell {
                Some((k, end)) if k == key => end,
                _ => {
                    let mut end = tick;
                    if let Some(v) = &p.align_delay {
                        let n = d.draw(random::DRIVER_ALIGN);
                        end += random::ticks(v, seed, random::DRIVER_ALIGN, i as u32, n);
                    }
                    if let Some(v) = &line_up {
                        let n = d.draw(random::DRIVER_LINE_UP);
                        end += random::ticks(v, seed, random::DRIVER_LINE_UP, i as u32, n);
                    }
                    d.dwell = Some((key, end));
                    end
                }
            };
            if tick < end {
                withhold(cmd);
                return Some(end);
            }
        }
        if let Some(x) = p.execution {
            let n = d.draw(random::DRIVER_EXECUTION);
            if !random::chance(x, seed, random::DRIVER_EXECUTION, i as u32, n) {
                withhold(cmd);
                return None;
            }
        }
        d.executing = Some(key);
        d.dwell = None;
        None
    }
    /// Separation for a profiled bot: the legacy swirl push, turned away from the other robot, reaching out `1 + c` times as far
    /// and pushing `1 + c` times as hard with `congestion_awareness` c, and never toward a
    /// declared `bot_avoid` zone. With c absent or 0 and no zone this is the legacy push.
    pub(super) fn separate(&self, i: usize, cmd: &mut Input) {
        let d = &self.drivers[i];
        if !((d.mode == "Collect"
            || d.mode == "Aim"
            || (d.memory.approach.is_some() && !cmd.place))
            && !cmd.fire)
        {
            return;
        }
        let c = self
            .driver_of(i)
            .and_then(|p| p.congestion_awareness)
            .unwrap_or(0.);
        let (reach, push) = if c > 0. {
            (1.05 * (1. + c), 1. + c)
        } else {
            (1.05, 1.)
        };
        let original = *cmd;
        let pos = self.world.bodies[d.body].translation();
        for (j, other) in self.drivers.iter().enumerate() {
            if i == j {
                continue;
            }
            let diff = pos - self.world.bodies[other.body].translation();
            let dist = diff.xy().norm();
            if dist < reach && dist > 0.01 && diff.x * cmd.x + diff.y * cmd.y < 0. {
                let f = if c > 0. {
                    push * (reach - dist) / dist
                } else {
                    (1.05 - dist) / dist
                };
                let [x, y] = swerve([cmd.x, cmd.y], [diff.x, diff.y]);
                cmd.x += f * x;
                cmd.y += f * y;
            }
        }
        // Rules 2: a dodge turns the bot aside and never speeds it up, and it fades with the
        // square of the planned speed, so a bot creeping onto its spot is not carried off by a
        // robot standing two metres away.
        if self.driver_of(i).and_then(|p| p.rules) >= Some(2) {
            let planned = original.x.hypot(original.y).min(1.);
            cmd.x = original.x + (cmd.x - original.x) * planned * planned;
            cmd.y = original.y + (cmd.y - original.y) * planned * planned;
            let pushed = cmd.x.hypot(cmd.y);
            if pushed > planned && pushed > 0. {
                cmd.x *= planned / pushed;
                cmd.y *= planned / pushed;
            }
        }
        // The planned command already respects the zones; a push that heads into one is dropped.
        let here = flat((*pos).into());
        if d.grid.crosses_bar(here, vector![cmd.x, cmd.y, 0.]) {
            *cmd = original;
        }
    }
}

/// The push away from a robot at `-diff`, turned 45 degrees to the side that robot is not on, so
/// a mirrored field plays the same for both alliances. Dead ahead keeps the legacy left turn.
pub(super) fn swerve(cmd: [f32; 2], diff: [f32; 2]) -> [f32; 2] {
    let turn = if cmd[0] * diff[1] - cmd[1] * diff[0] <= 0. {
        1.
    } else {
        -1.
    };
    [diff[0] - turn * diff[1], diff[1] + turn * diff[0]]
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Bots without a driver profile dodge a teammate the same way seen from either end of a
    /// mirrored field: one leaves the community as the other comes back, beside the barrier.
    #[test]
    fn bots_without_a_profile_dodge_alike_on_both_ends_of_a_mirrored_field() {
        let season: Season = serde_json::from_str(include_str!(
            "../../tests/fixtures/stress/charged-up-cad.json"
        ))
        .unwrap();
        let length = season.field[0];
        let play = |side: usize| {
            let mut s = season.clone();
            s.robots.retain(|r| r.side == side);
            s.robots.truncate(2);
            for (r, (x, y, yaw)) in s
                .robots
                .iter_mut()
                .zip([(1.95, 4.8, 0.3f32), (3.3, 4.6, 3.)])
            {
                r.start = if side == 0 {
                    [x, y, yaw]
                } else {
                    [length - x, y, std::f32::consts::PI - yaw]
                };
                r.bot.as_mut().unwrap().steering_noise = 0.;
            }
            s.robots[0].preload = 0;
            s.robots[0].preload_type = None;
            let mut g = Game::new(s, 1, None).unwrap();
            assert!(g.profile(0).is_none() && g.profile(1).is_none());
            let mut met = false;
            let mut path = vec![];
            for _ in 0..90 {
                g.step(Input::default());
                let at: Vec<_> = (g.drivers.iter())
                    .map(|d| *g.world.bodies[d.body].translation())
                    .collect();
                met |= (at[0] - at[1]).xy().norm() < 1.05;
                path.extend(at.iter().map(|p| {
                    let x = if side == 0 { p.x } else { length - p.x };
                    [x, p.y]
                }));
            }
            assert!(met, "the two must come within dodging distance");
            path
        };
        for (n, (a, b)) in play(0).iter().zip(play(1)).enumerate() {
            let off = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(off < 0.01, "tick {}: {a:?} and {b:?}", n / 2);
        }
    }
    #[test]
    fn the_swerve_around_a_robot_mirrors_with_the_field() {
        for (cmd, diff) in [
            ([1., 0.], [-1., -0.2]),
            ([1., 0.], [-1., 0.2]),
            ([0.3, -0.8], [0.5, 0.9]),
            ([-0.6, 0.2], [0.4, -1.1]),
        ] {
            let [x, y] = swerve(cmd, diff);
            // Reflect the field end to end: the push must be the reflection too.
            let mirrored = swerve([-cmd[0], cmd[1]], [-diff[0], diff[1]]);
            assert_eq!(mirrored, [-x, y], "{cmd:?} {diff:?}");
            // And it never steers toward the side the other robot is on.
            let side = |v: [f32; 2]| cmd[0] * v[1] - cmd[1] * v[0];
            assert!(side([x, y]) * side([-diff[0], -diff[1]]) <= 0.);
        }
    }
    #[test]
    fn gains_keep_the_legacy_value_without_lag_and_bound_gain_times_lag() {
        for k in [2., 4., 5.] {
            assert_eq!(gain(k, 0.), k);
            assert_eq!(gain(k, 0.05), k);
            for lag in [0.2, 0.25, 0.5, 0.55] {
                assert!(gain(k, lag) * lag <= LOOP_LAG + 1e-6);
                assert!(gain(k, lag) <= k);
            }
        }
        assert_eq!(gain(4., 0.5), 1.);
    }
    #[test]
    fn traffic_counts_only_robots_ahead_within_the_radius() {
        let at = |x: f32| vector![x, 0., 0.];
        let others = [(0, at(0.)), (1, at(1.)), (2, at(5.))];
        // Robot 0 at 0 looking at a point at 2: robot 1 is ahead (1 m away), robot 2 is 3 m out.
        let t = traffic(&others, 0, at(0.), at(2.), 1.5);
        assert!((t - (1. - 1. / 1.5)).abs() < 1e-6, "{t}");
        // Robot 1 sees robot 0 behind it: no traffic.
        assert_eq!(traffic(&others, 1, at(1.), at(2.), 1.5), 0.);
        // Equal distance: the lower index is ahead.
        let pair = [(0, at(1.)), (1, at(3.))];
        assert!(traffic(&pair, 1, at(3.), at(2.), 1.5) > 0.);
        assert_eq!(traffic(&pair, 0, at(1.), at(2.), 1.5), 0.);
    }
}
