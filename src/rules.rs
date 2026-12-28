//! Ordered, single-pass rule dispatch. Effects never emit new triggers.
use crate::model::{valid_id, Season, V};
use anyhow::{ensure, Result};
use rapier3d::{
    na::{Isometry3, Vector3},
    parry::{query::intersection_test, shape::Cuboid},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Trigger {
    /// A robot starts to meet the condition (checked for every robot every tick): entering a zone.
    RobotEnter,
    /// A robot touches an opposing robot chassis.
    OpponentContact,
    /// A robot touches an opposing robot, directly or through a loose piece both touch.
    OpponentInteraction,
    /// A robot has held an opponent against the field for another full period of `pinning.ticks`.
    Pin,
    /// A robot took a piece a target released before it touched anything else.
    Catch,
    /// A phase begins, once per alliance.
    PhaseStart,
    /// A phase ends, once per alliance.
    PhaseEnd,
    /// A phase ends, once per robot: where a robot is at the buzzer.
    RobotPhaseEnd,
    /// Every `every` ticks of a phase, once per alliance: points for time held.
    Interval,
    /// The same, once per robot: points or fouls for time a robot spends somewhere.
    RobotInterval,
    /// A robot takes a piece.
    Pickup,
    /// A robot shoots or drops a piece.
    Release,
    /// A piece scores in a target.
    Entry,
    /// A piece is placed at a station.
    Placement,
    /// A placed piece is removed.
    Dislodged,
    /// A climb is credited.
    Climb,
    /// The match is over. Only `Rank` effects are allowed.
    Finish,
    /// A human player pressed one of the season's `buttons` (or the game pressed it for them).
    Button,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Condition {
    /// Always true.
    Always,
    /// The event's alliance is ahead on points.
    Winning,
    /// Both alliances have the same points.
    Tied,
    /// The event's alliance may score in this phase (`phase.active`).
    Active,
    /// The named target has not been closed by a rule.
    TargetEnabled(String),
    /// The robot has a credited climb in this match.
    Climbed,
    /// The station of the event is in this group.
    Group(String),
    /// The other alliance's counter is at least this.
    OpponentCounterAtLeast { key: String, value: i32 },
    /// The entry earned points (the goal was active).
    Credited,
    /// The current phase has this id.
    Phase(String),
    /// The target or station of the event has this id.
    Objective(String),
    /// The piece of the event is of this type.
    PieceType(String),
    /// On a contact trigger: the other robot touches one of these blocks.
    OpponentTouching(Vec<String>),
    /// On a contact trigger: the other robot is using one of these climb stations.
    OpponentAttached(Vec<String>),
    /// On a contact trigger: the lowest point of the other robot is above this height, m.
    OpponentAbove(f32),
    /// The event's alliance: for a robot trigger, the acting robot's.
    Side(usize),
    /// The acting robot's alliance.
    RobotSide(usize),
    /// The robot's chassis box touches this box at all, m: partly inside counts. For "fully inside a zone" use Not Overlaps of the area around it. Bots can only stay out of a box given this way or with Inside, not one that is only negated.
    Overlaps { min: V, max: V },
    /// The robot holds at least this many pieces.
    HeldAtLeast(usize),
    /// On Pin: full periods counted so far, 1 on the first.
    PinPeriodsAtLeast(u32),
    /// The event's alliance has at least this many counted entries.
    EntriesAtLeast(u32),
    /// The event's alliance has at least this many points.
    ScoreAtLeast(i32),
    /// The event's alliance's counter is at least this.
    CounterAtLeast { key: String, value: i32 },
    /// This alliance's counter is higher than the opponent's: who owns, holds or leads something.
    CounterLeads(String),
    /// The acting robot's own counter (`RobotAdd`, `RobotSet`): laps, one award per robot.
    RobotCounterAtLeast { key: String, value: i32 },
    /// At least this many different robots of the event's alliance have held the piece since
    /// it last entered play: assists and passes.
    HandledByAtLeast(u32),
    /// On Button: the button that was pressed.
    Button(String),
    /// The point of the event, the robot's centre or the piece, is in this box, m.
    Inside { min: V, max: V },
    /// The robot rests on this block (or a block that is part_of it) and touches neither the
    /// carpet nor the perimeter: fully up on a platform or deck.
    OnBlock(String),
    /// A hinged block's top is within `within` rad of horizontal.
    Level { block: String, within: f32 },
    /// Every one holds.
    All(Vec<Condition>),
    /// At least one holds.
    Any(Vec<Condition>),
    /// The condition does not hold.
    Not(Box<Condition>),
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Change {
    /// Opens or closes a target.
    Target { id: String, enabled: bool },
    /// Opens or closes a source.
    Source { id: String, open: bool },
    /// Closes or opens a station: a level that unlocks, a node that is only there later.
    Station { id: String, enabled: bool },
    /// Sends a sliding block to a fraction of its travel: 0 its declared place, 1 fully out.
    Block { id: String, at: f32 },
    /// Sets the scheduling alliance's counter: with a delay, a timer or a switch that turns itself off.
    Counter { key: String, value: i32 },
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub enum Effect {
    /// Makes a change now (`after` 0) or that many ticks later.
    Transition {
        after: u32,
        change: Change,
    },
    /// Points for the event's alliance.
    Award(i32),
    /// Points taken from the event's alliance.
    Penalty(i32),
    /// Points given to the other alliance: the usual form of a foul.
    OpponentAward(i32),
    /// Credits the other robot with this climb station at its assessment (a foul on a climbing robot).
    CreditOpponentClimb(String),
    /// Adds to a counter of the event's alliance.
    Add {
        key: String,
        value: i32,
    },
    /// Sets a counter of the event's alliance.
    Set {
        key: String,
        value: i32,
    },
    /// Changes the acting robot's own counter. Nothing without a robot.
    RobotAdd {
        key: String,
        value: i32,
    },
    RobotSet {
        key: String,
        value: i32,
    },
    /// Sets the counter to a number from 0 up to but not including `options`, drawn from the
    /// match seed. Both alliances draw the same number for the same key on the same tick.
    Draw {
        key: String,
        options: u32,
    },
    /// Counts pieces whose centre is inside the box, loose or placed but not held by a robot,
    /// awards `points` for each and, with `key`, sets that counter to the count.
    PiecesIn {
        min: V,
        max: V,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        piece_type: Option<String>,
        points: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
    /// Ranking points, on Finish only.
    Rank(u32),
    /// Counts runs of `length` neighbouring occupied Place stations along each row, left to
    /// right without overlap (a row of 9 holds at most 3 runs of 3), awards `points` for each
    /// and, with `key`, sets that counter of the event's alliance to the count. For scoring
    /// that depends on adjacency, such as a line of pieces. Usually on PhaseEnd of the last
    /// phase.
    Runs {
        rows: Vec<Vec<String>>,
        length: u32,
        points: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<String>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Unique id, named in the ledger, in `fouls` and by `bot_avoid`.
    pub id: String,
    /// Manual section or rule number. Give it a coverage entry with the same text.
    pub source: String,
    /// The event that makes the rule look at its condition.
    pub on: Trigger,
    /// What must hold for the effects to apply.
    pub when: Condition,
    /// What happens, in order. A foul zone (RobotEnter with Penalty or OpponentAward) also needs
    /// a `bot_avoid` entry for each alliance it can penalize, or bots drive into it.
    pub effects: Vec<Effect>,
    /// Ticks the condition must stay false before this robot (and opponent) can trigger the rule
    /// again. For RobotEnter and the opponent triggers; absent means 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rearm: Option<u32>,
    /// Interval and RobotInterval only: ticks between firings, counted from the phase's start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
}
#[derive(Default, Clone, Debug, Serialize)]
pub struct State {
    pub counters: BTreeMap<String, i32>,
    pub ranking: u32,
}
pub struct Context<'a> {
    pub climbed: bool,
    pub group: Option<&'a str>,
    pub opponent_state: &'a State,
    pub robot_counters: Option<&'a BTreeMap<String, i32>>,
    /// Robots of the event's alliance that have held the piece.
    pub handlers: u32,
    pub opponent_bottom: Option<f32>,
    pub opponent_station: Option<&'a str>,
    pub opponent_blocks: Vec<&'a str>,
    pub piece_type: Option<&'a str>,
    pub button: Option<&'a str>,
    pub phase: &'a str,
    pub side: usize,
    pub objective: Option<&'a str>,
    pub pos: Option<V>,
    pub robot_side: Option<usize>,
    pub footprint: Option<(Isometry3<f32>, V)>,
    /// Blocks the robot rests on, by id (parts count as their hinged block), when it touches
    /// no floor. Empty when it touches the floor; None without a robot.
    pub on_blocks: Option<Vec<&'a str>>,
    /// Tilt of each hinged block's top from horizontal, rad.
    pub tilts: Vec<(&'a str, f32)>,
    pub held: usize,
    pub active: bool,
    pub disabled: &'a std::collections::BTreeSet<String>,
    pub credited: bool,
    pub pin_periods: u32,
    pub entries: u32,
    pub score: i32,
    pub opponent: i32,
    pub state: &'a State,
}
impl Trigger {
    /// Whether the event can have an acting robot.
    fn has_robot(self) -> bool {
        !matches!(
            self,
            Self::Finish
                | Self::PhaseStart
                | Self::PhaseEnd
                | Self::Interval
                | Self::Dislodged
                | Self::Button
        )
    }
}
impl Rule {
    pub fn zones(&self) -> Vec<(V, V)> {
        let mut out = vec![];
        self.when.zones(&mut out);
        out
    }
}
impl Condition {
    fn validate(&self, s: &Season, depth: usize, left: &mut usize, on: Trigger) -> Result<()> {
        ensure!(depth <= 8 && *left > 0, "E_LIMIT predicate");
        *left -= 1;
        if matches!(
            self,
            Self::Inside { .. }
                | Self::Overlaps { .. }
                | Self::HeldAtLeast(_)
                | Self::RobotSide(_)
                | Self::OnBlock(_)
                | Self::RobotCounterAtLeast { .. }
        ) {
            ensure!(on.has_robot(), "E_CONTEXT {on:?} has no robot");
        }
        match self {
            Self::OpponentAbove(h) => ensure!(
                matches!(on, Trigger::OpponentContact | Trigger::OpponentInteraction)
                    && (0.0..=10.).contains(h),
                "E_CONTACT /rules height"
            ),
            Self::OpponentAttached(ids) => ensure!(
                matches!(on, Trigger::OpponentContact | Trigger::OpponentInteraction)
                    && (1..=64).contains(&ids.len())
                    && ids.iter().all(|id| s
                        .stations
                        .iter()
                        .flatten()
                        .any(|t| t.kind == crate::model::Task::Climb && t.id == *id)),
                "E_CONTACT /rules station"
            ),
            Self::OpponentTouching(blocks) => ensure!(
                matches!(on, Trigger::OpponentContact | Trigger::OpponentInteraction)
                    && (1..=64).contains(&blocks.len())
                    && blocks.iter().all(|id| s.blocks.iter().any(|b| b.id == *id)),
                "E_CONTACT /rules opponent blocks"
            ),
            Self::Button(id) => ensure!(
                on == Trigger::Button && s.buttons.iter().flatten().any(|b| b.id == *id),
                "E_BUTTON a Button condition needs a Button rule and a declared button"
            ),
            Self::Climbed => ensure!(
                on == Trigger::RobotPhaseEnd,
                "E_CONTEXT Climbed needs RobotPhaseEnd"
            ),
            Self::Group(g) => {
                ensure!(
                    matches!(on, Trigger::Placement | Trigger::Dislodged)
                        && s.stations
                            .iter()
                            .flatten()
                            .any(|t| t.kind == crate::model::Task::Place
                                && t.group.as_ref() == Some(g)),
                    "E_CONTEXT Group needs a placement group"
                )
            }
            Self::OpponentCounterAtLeast { key, .. }
            | Self::RobotCounterAtLeast { key, .. }
            | Self::CounterLeads(key) => ensure!(valid_id(key), "E_COUNTER"),
            Self::HandledByAtLeast(n) => ensure!(
                (1..=6).contains(n)
                    && matches!(
                        on,
                        Trigger::Pickup
                            | Trigger::Catch
                            | Trigger::Release
                            | Trigger::Entry
                            | Trigger::Placement
                    ),
                "E_CONTEXT HandledByAtLeast is 1 to 6 and needs a piece a robot handled"
            ),
            Self::TargetEnabled(id) => {
                ensure!(s.targets.iter().any(|t| t.id == *id), "E_TARGET {id}")
            }
            Self::Phase(id) => ensure!(s.phases.iter().any(|p| p.id == *id), "E_PHASE {id}"),
            Self::Credited => ensure!(on == Trigger::Entry, "E_CONTEXT Credited needs Entry"),
            Self::PinPeriodsAtLeast(n) => ensure!(
                on == Trigger::Pin && *n > 0,
                "E_CONTEXT PinPeriodsAtLeast needs Pin and at least 1"
            ),
            Self::PieceType(id) => {
                ensure!(
                    matches!(
                        on,
                        Trigger::Pickup
                            | Trigger::Catch
                            | Trigger::Release
                            | Trigger::Entry
                            | Trigger::Placement
                            | Trigger::Dislodged
                    ),
                    "E_CONTEXT PieceType needs a piece"
                );
                ensure!(s.piece_index(Some(id)).is_some(), "E_PIECE {id}")
            }
            Self::Objective(id) => {
                ensure!(
                    match on {
                        Trigger::Entry => s.targets.iter().any(|t| t.id == *id),
                        Trigger::Placement | Trigger::Climb | Trigger::Dislodged =>
                            s.stations.iter().flatten().any(|t| t.id == *id
                                && (t.kind == crate::model::Task::Place) == (on != Trigger::Climb)),
                        _ => false,
                    },
                    "E_OBJECTIVE {id} unavailable for {on:?}"
                )
            }
            Self::OnBlock(id) => ensure!(
                s.blocks.iter().any(|b| b.id == *id),
                "E_BLOCK OnBlock names no block {id}"
            ),
            Self::Level { block, within } => ensure!(
                s.blocks.iter().any(|b| b.id == *block && b.hinge.is_some())
                    && (0.0..=0.5).contains(within),
                "E_BLOCK Level needs a hinged block and within 0 to 0.5 rad, got {block} {within}"
            ),
            Self::Side(i) | Self::RobotSide(i) => ensure!(*i < 2, "E_SIDE"),
            Self::CounterAtLeast { key, .. } => ensure!(valid_id(key), "E_COUNTER"),
            Self::Inside { min, max } | Self::Overlaps { min, max } => ensure!(
                (0..3).all(|i| min[i] >= 0. && min[i] < max[i] && max[i] < 100.),
                "E_ZONE require 0 <= min < max < 100 per axis, got {min:?}..{max:?}"
            ),
            Self::All(cs) | Self::Any(cs) => {
                ensure!(!cs.is_empty(), "E_EMPTY");
                for c in cs {
                    c.validate(s, depth + 1, left, on)?
                }
            }
            Self::Not(c) => c.validate(s, depth + 1, left, on)?,
            _ => {}
        }
        Ok(())
    }
    // Boxes the condition can only match from inside. Negated boxes are skipped.
    pub fn zones(&self, out: &mut Vec<(V, V)>) {
        match self {
            Self::Inside { min, max } | Self::Overlaps { min, max } => out.push((*min, *max)),
            Self::All(cs) | Self::Any(cs) => cs.iter().for_each(|c| c.zones(out)),
            _ => {}
        }
    }
    pub fn test(&self, c: &Context) -> bool {
        self.evaluate(c) == Some(true)
    }
    // An unattributed entry has no robot or release pose. Negating an
    // unknown predicate must not turn it into a match.
    fn evaluate(&self, c: &Context) -> Option<bool> {
        Some(match self {
            Self::Credited => c.credited,
            Self::Inside { .. } if c.pos.is_none() => return None,
            Self::Overlaps { .. } if c.footprint.is_none() => return None,
            Self::RobotSide(_) | Self::HeldAtLeast(_) if c.robot_side.is_none() => return None,
            Self::OnBlock(_) if c.on_blocks.is_none() => return None,
            Self::OnBlock(id) => c
                .on_blocks
                .as_ref()
                .is_some_and(|v| v.contains(&id.as_str())),
            Self::Level { block, within } => c
                .tilts
                .iter()
                .any(|(b, t)| b == block && t.abs() <= *within),
            Self::Always => true,
            Self::Winning => c.score > c.opponent,
            Self::Tied => c.score == c.opponent,
            Self::Active => c.active,
            Self::TargetEnabled(id) => !c.disabled.contains(id),
            Self::RobotCounterAtLeast { .. } if c.robot_counters.is_none() => return None,
            Self::RobotCounterAtLeast { key, value } => c
                .robot_counters
                .is_some_and(|m| m.get(key).copied().unwrap_or(0) >= *value),
            Self::CounterLeads(key) => {
                let read = |s: &State| s.counters.get(key).copied().unwrap_or(0);
                read(c.state) > read(c.opponent_state)
            }
            Self::HandledByAtLeast(n) => c.handlers >= *n,
            Self::Climbed => c.climbed,
            Self::Group(g) => c.group == Some(g.as_str()),
            Self::OpponentCounterAtLeast { key, value } => {
                c.opponent_state.counters.get(key).copied().unwrap_or(0) >= *value
            }
            Self::OpponentAbove(h) => c.opponent_bottom.is_some_and(|bottom| bottom > *h),
            Self::OpponentAttached(ids) => c
                .opponent_station
                .is_some_and(|name| ids.iter().any(|id| id == name)),
            Self::Phase(p) => p == c.phase,
            Self::OpponentTouching(blocks) => blocks
                .iter()
                .any(|id| c.opponent_blocks.contains(&id.as_str())),
            Self::PieceType(id) => Some(id.as_str()) == c.piece_type,
            Self::Button(id) => Some(id.as_str()) == c.button,
            Self::Objective(id) => Some(id.as_str()) == c.objective,
            Self::Side(i) => *i == c.side,
            Self::RobotSide(i) => Some(*i) == c.robot_side,
            Self::Overlaps { min, max } => c.footprint.is_some_and(|(pose, size)| {
                let (lo, hi) = (Vector3::from(*min), Vector3::from(*max));
                let center = (lo + hi) * 0.5;
                intersection_test(
                    &pose,
                    &Cuboid::new(Vector3::from(size) * 0.5),
                    &Isometry3::translation(center.x, center.y, center.z),
                    &Cuboid::new((hi - lo) * 0.5),
                )
                .unwrap_or(false)
            }),
            Self::HeldAtLeast(n) => c.held >= *n,
            Self::PinPeriodsAtLeast(n) => c.pin_periods >= *n,
            Self::EntriesAtLeast(n) => c.entries >= *n,
            Self::ScoreAtLeast(n) => c.score >= *n,
            Self::CounterAtLeast { key, value } => {
                c.state.counters.get(key).copied().unwrap_or(0) >= *value
            }
            Self::Inside { min, max } => c
                .pos
                .is_some_and(|p| (0..3).all(|i| min[i] <= p[i] && p[i] <= max[i])),
            Self::All(cs) | Self::Any(cs) => {
                let all = matches!(self, Self::All(_));
                let mut result = Some(all);
                for item in cs {
                    match item.evaluate(c) {
                        Some(v) if v != all => return Some(v),
                        None => result = None,
                        _ => {}
                    }
                }
                return result;
            }
            Self::Not(x) => !x.evaluate(c)?,
        })
    }
}
pub fn validate(s: &Season) -> Result<()> {
    let rules = s.rules.as_deref().unwrap_or_default();
    ensure!(rules.len() <= 128, "E_LIMIT /rules");
    let mut ids = HashSet::new();
    for (i, r) in rules.iter().enumerate() {
        ensure!(
            r.rearm.is_none_or(|n| (1..=6000).contains(&n)
                && matches!(
                    r.on,
                    Trigger::RobotEnter | Trigger::OpponentContact | Trigger::OpponentInteraction
                )),
            "E_REARM /rules/{i} ({}): rearm is 1 to 6000 ticks, on a RobotEnter, OpponentContact or OpponentInteraction rule", r.id
        );
        ensure!(
            match r.on {
                Trigger::Interval | Trigger::RobotInterval =>
                    r.every.is_some_and(|n| (10..=60000).contains(&n)),
                _ => r.every.is_none(),
            },
            "E_INTERVAL /rules/{i} ({}): an Interval or RobotInterval rule needs `every`, 10 to 60000 ticks, and no other rule takes it",
            r.id
        );
        ensure!(
            valid_id(&r.id)
                && ids.insert(&r.id)
                && s.coverage.iter().any(|c| c.source == r.source
                    && matches!(
                        c.status,
                        crate::model::Status::Automatic | crate::model::Status::Approximate
                    )),
            "E_RULE /rules/{i} id or source"
        );
        r.when
            .validate(s, 0, &mut 64, r.on)
            .map_err(|e| anyhow::anyhow!("{e} at /rules/{i}/when ({})", r.id))?;
        ensure!(
            (1..=8).contains(&r.effects.len()),
            "E_LIMIT /rules/{i}/effects"
        );
        for (j, e) in r.effects.iter().enumerate() {
            ensure!(
                r.on != Trigger::Finish || matches!(e, Effect::Rank(_)),
                "E_FINISH /rules/{i}/effects/{j} ({}) Finish accepts Rank only. Use PhaseEnd with Phase for final counter updates.",r.id
            );
            match e {
                Effect::Transition { after, change } => {
                    ensure!(*after <= 60000, "E_DELAY /rules/{i}/effects");
                    match change {
                        Change::Target { id, .. } => ensure!(
                            s.targets.iter().any(|t| t.id == *id),
                            "E_TARGET /rules/{i}/effects {id}"
                        ),
                        Change::Source { id, .. } => ensure!(
                            s.sources.iter().flatten().any(|t| t.id == *id),
                            "E_SOURCE /rules/{i}/effects {id}"
                        ),
                        Change::Station { id, .. } => ensure!(
                            s.stations.iter().flatten().any(|t| t.id == *id),
                            "E_STATION /rules/{i}/effects {id}"
                        ),
                        Change::Block { id, at } => ensure!(
                            (0.0..=1.).contains(at)
                                && s.blocks.iter().any(|b| b.id == *id && b.slide.is_some()),
                            "E_SLIDE /rules/{i}/effects: {id} must be a block with `slide`, at 0 to 1"
                        ),
                        Change::Counter { key, .. } => {
                            ensure!(valid_id(key), "E_COUNTER /rules/{i}/effects")
                        }
                    }
                }
                Effect::CreditOpponentClimb(id) => ensure!(
                    matches!(
                        r.on,
                        Trigger::OpponentContact | Trigger::OpponentInteraction
                    ) && s
                        .stations
                        .iter()
                        .flatten()
                        .any(|t| t.assessment.is_some() && t.id == *id),
                    "E_CONTACT /rules/{i} assessed climb"
                ),
                Effect::Rank(n) => {
                    ensure!(*n <= 100 && r.on == Trigger::Finish, "E_RANK /rules/{i}")
                }
                Effect::Add { key, value } | Effect::Set { key, value } => ensure!(
                    valid_id(key) && value.unsigned_abs() <= 1000,
                    "E_COUNTER /rules/{i}"
                ),
                Effect::RobotAdd { key, value } | Effect::RobotSet { key, value } => ensure!(
                    r.on.has_robot() && valid_id(key) && value.unsigned_abs() <= 1000,
                    "E_COUNTER /rules/{i}: a robot counter needs an event with a robot, a valid key and a value within 1000"
                ),
                Effect::Draw { key, options } => ensure!(
                    valid_id(key) && (2..=1000).contains(options),
                    "E_DRAW /rules/{i}: a valid key and 2 to 1000 options"
                ),
                Effect::PiecesIn {
                    min,
                    max,
                    piece_type,
                    points,
                    key,
                } => ensure!(
                    (0..3).all(|k| min[k] >= 0. && min[k] < max[k] && max[k] < 100.)
                        && (0..=1000).contains(points)
                        && (*points > 0 || key.is_some())
                        && key.as_ref().is_none_or(|k| valid_id(k))
                        && piece_type
                            .as_ref()
                            .is_none_or(|id| s.piece_index(Some(id)).is_some()),
                    "E_PIECES /rules/{i}/effects/{j}: a box with 0 <= min < max < 100, a known piece type, points 0 to 1000 and a counter key when points is 0"
                ),
                Effect::Award(v) | Effect::Penalty(v) | Effect::OpponentAward(v) => {
                    ensure!((1..=1000).contains(v), "E_POINTS /rules/{i}")
                }
                Effect::Runs {
                    rows,
                    length,
                    points,
                    key,
                } => ensure!(
                    (1..=32).contains(&rows.len())
                        && (2..=16).contains(length)
                        && (0..=1000).contains(points)
                        && key.as_ref().is_none_or(|k| valid_id(k))
                        && rows.iter().all(|row| {
                            (*length as usize..=64).contains(&row.len())
                                && row.iter().all(|id| {
                                    s.stations
                                        .iter()
                                        .flatten()
                                        .any(|t| t.id == *id && t.kind == crate::model::Task::Place)
                                })
                        }),
                    "E_RUNS /rules/{i}/effects/{j}: 1 to 32 rows of known Place stations, each at least `length` (2 to 16) long, points 0 to 1000"
                ),
            }
        }
    }
    if let Some(p) = &s.pinning {
        ensure!(
            (1..=6000).contains(&p.ticks) && p.distance > 0. && p.distance <= 10.,
            "E_PINNING ticks 1 to 6000 and distance above 0 to 10 m"
        );
    }
    ensure!(
        s.pinning.is_some() || rules.iter().all(|r| r.on != Trigger::Pin),
        "E_PINNING a Pin rule needs the season's pinning block"
    );
    let buttons = s.buttons.as_deref().unwrap_or_default();
    let mut names = HashSet::new();
    ensure!(
        buttons.len() <= 16
            && buttons.iter().all(|b| valid_id(&b.id)
                && names.insert(&b.id)
                && b.side < 2
                && b.label
                    .as_ref()
                    .is_none_or(|l| (1..=40).contains(&l.chars().count())
                        && !l.chars().any(char::is_control))),
        "E_BUTTON /buttons: at most 16, each with a unique id, side 0 or 1 and a label of 1 to 40 characters"
    );
    ensure!(
        buttons.is_empty() || rules.iter().any(|r| r.on == Trigger::Button),
        "E_BUTTON /buttons: a declared button needs a Button rule that says what a press does"
    );
    let avoid = s.bot_avoid.as_deref().unwrap_or_default();
    ensure!(avoid.len() <= 32, "E_LIMIT /bot_avoid");
    for (i, a) in avoid.iter().enumerate() {
        let rule = rules.iter().find(|r| r.id == a.rule);
        ensure!(
            a.side < 2
                && rule.is_some_and(|r| matches!(
                    r.on,
                    Trigger::RobotEnter | Trigger::OpponentContact | Trigger::OpponentInteraction
                ) && r.effects
                        .iter()
                        .any(|e| matches!(e, Effect::Penalty(_) | Effect::OpponentAward(_)))
                    && !r.zones().is_empty())
                && a.phases.iter().flatten().all(|id| s.phases.iter().any(|p| p.id == *id)),
            "E_AVOID /bot_avoid/{i} needs side 0 or 1, a RobotEnter or opponent contact penalty rule with a zone, and known phases"
        );
    }
    Ok(())
}
