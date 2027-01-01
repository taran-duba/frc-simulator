//! What the person driving one robot sees: the driving view and the summary after a run.
//!
//! Every word and entry comes from the season and the robot. An entry the robot or the season has no
//! use for is absent, so the app does not have to know which game it shows.
use super::*;

/// Releases closer together than this belong to one visit to the goal, ticks. Estimate.
const VISIT: u32 = 200;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Goal {
    pub open: bool,
    /// Ticks until that changes. None: it stays so until the robots stop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes_in: Option<u32>,
    /// The change hangs on which alliance leads, and that can still turn.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unsure: bool,
    /// Ticks pieces still count after it closed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grace: Option<u32>,
}
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Aim {
    pub state: String,
    /// The nearest goal is close enough for this shooter from here.
    pub in_range: bool,
}
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Sensor {
    pub label: &'static str,
    pub on: bool,
}
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Count {
    /// Index into the season's piece types.
    pub kind: usize,
    pub scored: u32,
}
/// What the driver of one robot sees besides the field.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct DriverView {
    pub phase: String,
    /// Ticks left in the period. None in a sandbox, where it does not end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining: Option<u32>,
    /// Present when this robot shoots at goals of its alliance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim: Option<Aim>,
    pub held: usize,
    pub capacity: usize,
    /// One entry per piece type this robot can hold.
    pub counts: Vec<Count>,
    pub cycles: usize,
    /// Ticks
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_cycle: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mean_cycle: Option<u32>,
    pub sensors: Vec<Sensor>,
}
/// What one robot did in the run so far.
#[derive(Serialize, Debug, Clone)]
pub struct RunReport {
    pub robot: String,
    pub ticks: u32,
    pub counts: Vec<Count>,
    /// Length of every cycle and the tick it ended, ticks.
    pub cycles: Vec<[u32; 2]>,
    /// Energy names, in the order of `power.energy`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mechanisms: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<electrics::Report>,
    /// Bus voltage now, for the voltage at the end of the run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volts: Option<f32>,
}

/// An id as a name, for a season that gives none: `end_game` reads `End game`.
fn readable(id: &str) -> String {
    let text = id.replace(['-', '_'], " ");
    let mut c = text.chars();
    c.next()
        .map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
}
/// Whether the intake of `r` reaches a piece at `v` from the middle of the robot, in its own axes.
/// `moving` is where a moving intake stands now (`parts::intake_out`): then the reach ends at
/// the front of the intake where it is, and it takes nothing until it is far enough out.
pub(super) fn at_intake(
    r: &Robot,
    piece: &Piece,
    v: Vector<f32>,
    moving: Option<(f32, bool)>,
) -> bool {
    let p = &r.profile;
    let rad = piece.extent();
    let [l, w, _] = p.size;
    let (x, y, width) = match r.intake_edge() {
        Edge::Front => (v.x - l / 2., v.y, w),
        Edge::Rear => (-v.x - l / 2., v.y, w),
        Edge::Left => (v.y - w / 2., v.x, l),
        Edge::Right => (-v.y - w / 2., v.x, l),
    };
    let width = r
        .equipment
        .as_ref()
        .and_then(|e| e.intake_width)
        .unwrap_or(width);
    let reach = match moving {
        Some((_, false)) => return false,
        Some((out, true)) => parts::intake_reach(out, piece),
        None => p.intake + rad,
    };
    x >= -0.01
        && x <= reach
        && y.abs() < width / 2. + rad
        && (v.z + p.size[2] / 2. <= rad * 2. + 0.07
            || (r
                .equipment
                .as_ref()
                .and_then(|e| e.intake_height)
                .is_some_and(|height| v.z + p.size[2] / 2. <= height)))
        && v.z + p.size[2] / 2. >= 0.
}

impl Game {
    /// Whether the goals of `side` are open, and until when.
    fn goal(&self, side: usize) -> Option<Goal> {
        let mine = || self.season.targets.iter().filter(|t| t.side == side);
        mine().next()?;
        let enabled = mine().any(|t| !self.disabled.contains(&t.id));
        let open = self.active()[side] && enabled;
        let grace = mine()
            .map(|t| self.grace_until(t).saturating_sub(self.tick))
            .max()
            .filter(|n| *n > 0 && !open);
        let mut goal = Goal {
            open,
            changes_in: None,
            unsure: false,
            grace,
        };
        if self.sandbox || !enabled {
            return Some(goal);
        }
        let mut wait = self.end.saturating_sub(self.tick);
        let mut counting = self.season.phases[self.phase].count_entries;
        for (k, phase) in self.season.phases.iter().enumerate().skip(self.phase + 1) {
            if phase.control == Control::Coast && k + 1 == self.season.phases.len() {
                break;
            }
            let led = matches!(phase.active, Active::Leader | Active::Trailer);
            if self.active_in(k)[side] != open || led && counting {
                goal.changes_in = Some(wait);
                goal.unsure = led && counting;
                break;
            }
            counting |= phase.count_entries;
            wait += phase.ticks;
        }
        Some(goal)
    }
    /// Lengths of this robot's cycles and the ticks they ended, from one visit to the goal to the
    /// next with a pickup in between.
    fn cycles(&self, i: usize) -> Vec<[u32; 2]> {
        let mut out = vec![];
        let (mut start, mut last, mut loaded) = (0, None::<u32>, false);
        for e in self.ledger.iter().filter(|e| e.robot == Some(i)) {
            match e.kind.as_str() {
                "Pickup" => loaded = true,
                k if k == "Release" || k.starts_with("Place ") => {
                    if last.is_none_or(|t| e.tick - t > VISIT) {
                        if std::mem::take(&mut loaded) {
                            out.push([e.tick - start, e.tick]);
                        }
                        start = e.tick;
                    }
                    last = Some(e.tick);
                }
                _ => {}
            }
        }
        out
    }
    fn counts(&self, i: usize) -> Vec<Count> {
        let r = &self.season.robots[i];
        let mut counts: Vec<_> = (0..self.season.pieces().count())
            .filter(|&k| r.accepts(&self.season, k))
            .map(|kind| Count { kind, scored: 0 })
            .collect();
        for e in self.ledger.iter().filter(|e| e.robot == Some(i)) {
            let scored =
                e.delta > 0 && (e.kind.starts_with("Entry ") || e.kind.starts_with("Place "));
            if let (true, Some(id)) = (scored, e.piece) {
                let kind = self.balls[id].kind;
                if let Some(c) = counts.iter_mut().find(|c| c.kind == kind) {
                    c.scored += 1;
                }
            }
        }
        counts
    }
    /// A piece its intake would take in now if it ran.
    fn piece_waiting(&self, i: usize) -> bool {
        let r = &self.season.robots[i];
        let b = &self.world.bodies[self.drivers[i].body];
        let moving = self.intake_now(i);
        self.balls.iter().any(|ball| {
            let Life::Free(id) = ball.life else {
                return false;
            };
            r.accepts(&self.season, ball.kind)
                && ball.owner.is_none_or(|o| o == r.side)
                && at_intake(
                    r,
                    self.season.piece_at(ball.kind),
                    b.rotation().inverse()
                        * (self.world.bodies[id].translation() - b.translation()),
                    moving,
                )
        })
    }
    fn aim_view(&self, i: usize) -> Option<Aim> {
        let (r, d) = (&self.season.robots[i], &self.drivers[i]);
        if !r.can(Action::Fire) || r.auto_aim == Some(false) {
            return None;
        }
        let b = &self.world.bodies[d.body];
        let from = b.translation() + b.rotation() * Vector::from(r.profile.outlet);
        let goal = self
            .season
            .targets
            .iter()
            .filter(|t| t.side == r.side)
            .min_by(|a, c| {
                let far = |t: &Target| (flat(t.center) - flat((*b.translation()).into())).norm();
                far(a).total_cmp(&far(c))
            })?;
        let p = &r.profile;
        let to = goal.center.into();
        let state = match d.mode.as_str() {
            "Human" | "Ready" | "Aligning" | "Route" | "Disabled" => "Not aiming",
            other => other,
        };
        Some(Aim {
            state: state.into(),
            in_range: ballistic(from, to, *b.linvel(), p.launch, p.elevation, false).is_some(),
        })
    }
    pub fn driver_view(&self, i: usize) -> Result<DriverView> {
        let r = self.season.robots.get(i).context("E_SLOT robot")?;
        let d = &self.drivers[i];
        let phase = &self.season.phases[self.phase];
        let cycles = self.cycles(i);
        let mut sensors = vec![];
        if r.can(Action::Intake) {
            sensors.push(Sensor {
                label: "Piece at intake",
                on: self.piece_waiting(i),
            });
        }
        if r.can(Action::Fire) || r.can(Action::Place) {
            sensors.push(Sensor {
                label: "Piece loaded",
                on: !d.inventory.is_empty() && self.transfer_remaining(d) == 0,
            });
        }
        Ok(DriverView {
            phase: phase.label.clone().unwrap_or_else(|| readable(&phase.id)),
            remaining: (!self.sandbox).then_some(self.end - self.tick),
            goal: self.goal(r.side).filter(|_| r.can(Action::Fire)),
            aim: self.aim_view(i),
            held: d.inventory.len(),
            capacity: r.profile.capacity,
            counts: self.counts(i),
            cycles: cycles.len(),
            last_cycle: cycles.last().map(|c| c[0]),
            mean_cycle: (!cycles.is_empty())
                .then(|| cycles.iter().map(|c| c[0]).sum::<u32>() / cycles.len() as u32),
            sensors,
        })
    }
    pub fn run_report(&self, i: usize) -> Result<RunReport> {
        let r = self.season.robots.get(i).context("E_SLOT robot")?;
        let rig = self.world.rig(self.drivers[i].body);
        Ok(RunReport {
            robot: r.id.clone(),
            ticks: self.tick,
            counts: self.counts(i),
            cycles: self.cycles(i),
            mechanisms: rig.map_or(vec![], |_| electrics::NAMES.to_vec()),
            power: rig.map(|x| x.report.clone()),
            volts: rig.map(|x| x.volts),
        })
    }
}
