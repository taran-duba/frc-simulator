pub mod battery;
mod bot;
mod climb;
pub mod driver;
pub mod drivetrain;
pub mod electrics;
mod fouls;
mod navigation;
mod parts;
pub mod random;
pub mod reliability;
mod source;
mod station;
mod view;
pub mod wheels;
use crate::rules::{Change, Context, Effect, State, Trigger};
use crate::{model::*, physics::*};
use anyhow::{ensure, Context as _, Result};
pub use driver::DriverReport;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
pub use source::SupplyMode;
use source::{Gate, SourceState};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Default, Deserialize)]
pub enum Movement {
    #[default]
    Field,
    Alliance,
    Robot,
}
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(default)]
    pub movement: Movement,
    pub placement: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    #[serde(default)]
    pub assist: bool,
    pub intake: bool,
    pub fire: bool,
    pub place: bool,
    pub climb: bool,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Event {
    pub id: usize,
    pub tick: u32,
    pub phase: usize,
    pub kind: String,
    pub robot: Option<usize>,
    pub piece: Option<usize>,
    pub side: usize,
    pub delta: i32,
}
#[derive(Serialize)]
pub struct PoseState {
    pub pos: V,
    pub vel: V,
    pub rotation: [f32; 4],
    pub heading: f32,
}
impl From<&RigidBody> for PoseState {
    fn from(b: &RigidBody) -> Self {
        Self {
            pos: (*b.translation()).into(),
            vel: (*b.linvel()).into(),
            rotation: b.rotation().coords.into(),
            heading: b.rotation().euler_angles().2,
        }
    }
}
#[derive(Serialize)]
pub struct RobotState {
    pub pose: PoseState,
    pub inventory: VecDeque<usize>,
    pub transfer_remaining: u32,
    pub fire_remaining: u32,
    pub pickup_remaining: u32,
    pub waypoint: usize,
    pub controller: String,
    pub station: Option<String>,
    pub auto: AutoReport,
    /// Ticks a fire command issued now would wait for the shooter to spin up. Present only
    /// for robots with `equipment.spinup_ticks`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spinup_remaining: Option<u32>,
    /// Ticks until a jammed feed may release again. Present only for robots with
    /// `reliability.jam_chance`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jam_remaining: Option<u32>,
    /// Ticks until the arm may start a placement or climb again after a failed one. Present
    /// only for robots with `reliability.place_success` or `reliability.climb_success`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_remaining: Option<u32>,
    /// What the driver profile is doing. Present only for a robot whose `driver` sets a
    /// behavioural field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<DriverReport>,
    /// What its battery and motors do now. Present only for robots with `power`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<electrics::PowerState>,
    /// Where each moving part of the robot's CAD (`cad.moving`, same order) stands now: its
    /// joint position, rad for a hinge and m for a slide. The parts collide there, and the 3D
    /// view draws them there. Absent for a robot without moving parts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moving: Vec<f32>,
}
#[derive(Serialize)]
pub struct Snapshot {
    pub tick: u32,
    pub phase: usize,
    pub remaining: u32,
    pub done: bool,
    pub active: [bool; 2],
    pub score: [i32; 2],
    pub entries: [u32; 2],
    pub robots: Vec<RobotState>,
    pub pieces: Vec<Option<V>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removable: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ready_stations: Option<Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub piece_rotations: Option<Vec<Option<[f32; 4]>>>,
    /// Pieces squashed right now, as an index into `pieces` and a 3x3 matrix by rows in world axes
    /// that takes the resting shape, about the piece's position, to the shape it has. It includes
    /// the piece's turn. Only with `soft_pieces`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deformed: Vec<(usize, [f32; 9])>,
    pub piece_types: Option<Vec<usize>>,
    pub sources: Vec<SourceState>,
    pub free: usize,
    pub queued: usize,
    pub processing: usize,
    pub target_active: Vec<bool>,
    pub grace_remaining: Vec<u32>,
    pub events: usize,
    pub rules: [State; 2],
    pub fault: Option<String>,
    /// One entry per season button.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<ButtonState>,
    /// Pose of each block on a moving (hinged) body. Fixed blocks stand where the season says.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<BlockPose>,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct BlockPose {
    /// Index into the season's blocks.
    pub index: usize,
    pub position: V,
    /// Quaternion x, y, z, w.
    pub rotation: [f32; 4],
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ButtonState {
    /// The game presses it; false leaves it to the human player.
    pub auto: bool,
    /// A press right now would do something.
    pub ready: bool,
}
#[derive(Default, Clone, Serialize)]
pub struct AutoReport {
    pub completed: Option<u32>,
    pub timeout: bool,
    pub stalled: bool,
    pub missed: u32,
}
struct Driver {
    /// The driver profile this robot plays with (`Season::driver_for`).
    profile: Option<DriverProfile>,
    memory: bot::Memory,
    auto: AutoReport,
    progress: u32,
    best: f32,
    acted: bool,
    body: RigidBodyHandle,
    grid: navigation::Grid,
    inventory: VecDeque<usize>,
    pickup: u32,
    fire: u32,
    aim_angle: Option<f32>,
    /// Shots fired so far; picks the next lane of a wide shooter.
    shot: u32,
    /// Exit speed for this tick's aimed shot; None uses the profile's full launch speed.
    aim_speed: Option<f32>,
    /// World yaw a turret fires along this tick; None fires along the chassis.
    aim_yaw: Option<f32>,
    /// Chassis velocities of the last reliability.aim_latency_ticks ticks, oldest first. Empty
    /// without that setting.
    past: VecDeque<Vector<f32>>,
    waypoint: usize,
    arrived: Option<u32>,
    mode: String,
    anchor: V,
    recover: u32,
    climbed: bool,
    credited_stations: Vec<usize>,
    task: Option<(usize, u32, bool)>,
    /// When a latched robot began reaching for a `from_climb` station.
    reach: Option<u32>,
    /// The human driver is holding place this tick.
    placing: bool,
    ascent: Option<climb::Ascent>,
    /// Height a robot caught part way up a climb holds until it is judged.
    hold: Option<f32>,
    spin: drivetrain::Spinup,
    mech: reliability::Mechanism,
    /// Time the mechanisms owe because they run slow on a low battery (sim/electrics.rs), ticks.
    owed: [f32; 4],
    drive: driver::State,
    counters: BTreeMap<String, i32>,
}
enum Life {
    Reserve(usize),
    Free(RigidBodyHandle),
    Held(u32),
    Processing(u32, usize),
    Queued(u32, usize),
    Placed(usize, i32),
    Retired,
}
struct Ball {
    kind: usize,
    life: Life,
    last: Option<usize>,
    previous: V,
    release: Option<Isometry<Real>>,
    /// Put back on the field by a target and not yet in contact with anything but robots.
    fresh: bool,
    /// The alliance a reserved source released this piece to, until that alliance collects it.
    owner: Option<usize>,
    /// Robots that have held this piece since it last entered play, one bit per slot.
    handlers: u8,
}
pub struct Game {
    pub season: Season,
    pub seed: u32,
    pub sandbox: bool,
    pub human: Option<usize>,
    pub tick: u32,
    pub ledger: Vec<Event>,
    world: Physics,
    drivers: Vec<Driver>,
    gates: Vec<Gate>,
    balls: Vec<Ball>,
    removed: Vec<(usize, i32)>,
    score: [i32; 2],
    rules: [State; 2],
    fault: Option<String>,
    /// Pieces squashed past their `max_squash` right now (engine rules 2), so each squeeze is
    /// logged once.
    crushed: Vec<usize>,
    entries: [u32; 2],
    count: [u32; 2],
    disabled: BTreeSet<String>,
    pending: BTreeMap<(u32, usize), (usize, Change)>,
    deactivated: [Option<u32>; 2],
    observed: std::collections::BTreeMap<(usize, usize, Option<usize>), u32>,
    pins: BTreeMap<(usize, usize), fouls::Pin>,
    /// Full periods of the pin being dispatched.
    pin_periods: u32,
    /// The season button being dispatched.
    pressing: Option<usize>,
    /// Buttons left to the human player; the others are pressed by the game whenever they act.
    manual: Vec<bool>,
    phase: usize,
    /// Tick this phase began, which Interval rules count from.
    started: u32,
    end: u32,
    resting_ticks: u32,
    assessed: bool,
}
fn flat([x, y, _]: V) -> Vector<f32> {
    vector![x, y, 0.]
}
/// How far from a station's centre a bot stands to work it: clear of the bumper, and inside the
/// arm's reach (a stand-off past the reach never poses, so the bot would wait there all phase).
fn stand_off(length: f32, reach: f32) -> f32 {
    (length / 2. + 0.14).min(reach * 0.95)
}
/// Powered shooters inherit the outlet's motion, including rotation about the
/// centre of mass. Keep the old centre velocity for unpowered replay files.
fn outlet_velocity(b: &RigidBody, r: &Robot, outlet: Vector<f32>) -> Vector<f32> {
    if crate::power::Power::of(r).is_some_and(|p| p.shooter.is_some()) {
        b.velocity_at_point(&(b.position() * Point::from(outlet)))
    } else {
        *b.linvel()
    }
}

/// A turret fires on the move only with the robot's automation on; without it the driver
/// stops and faces the goal like any fixed shooter.
fn shoots_on_move(r: &Robot) -> bool {
    r.auto_aim != Some(false)
        && r.equipment
            .as_ref()
            .is_some_and(|e| e.shoot_on_move == Some(true))
}
fn angle(v: f32) -> f32 {
    v.sin().atan2(v.cos())
}
pub fn crossed(a: V, b: V, t: &Target) -> bool {
    let [x, y, h] = t.center;
    if a[2] <= h || b[2] > h {
        return false;
    }
    let u = (h - a[2]) / (b[2] - a[2]);
    let dx = a[0] + u * (b[0] - a[0]) - x;
    let dy = a[1] + u * (b[1] - a[1]) - y;
    if let Some([w, l]) = t.rectangle {
        return dx.abs() <= w / 2. && dy.abs() <= l / 2.;
    }
    if let Some(n) = t.sides {
        // Regular opening with its first vertex on +X. Radius is the apothem.
        (0..n).all(|i| {
            let theta = std::f32::consts::TAU * (i as f32 + 0.5) / n as f32;
            dx * theta.cos() + dy * theta.sin() <= t.radius
        })
    } else {
        dx.hypot(dy) <= t.radius
    }
}
impl Game {
    pub fn new(season: Season, seed: u32, human: Option<usize>) -> Result<Self> {
        season.validate()?;
        ensure!(
            human.is_none_or(|i| i < season.robots.len()),
            "E_SLOT human"
        );
        let mut world = Physics::field(&season);
        let mut balls = Vec::new();
        for (kind, p) in season.pieces().enumerate() {
            balls.extend(p.spawns.iter().map(|&v| Ball {
                kind,
                life: Life::Free(world.ball(p, v, [0.; 3])),
                last: None,
                previous: v,
                release: None,
                fresh: false,
                owner: None,
                handlers: 0,
            }));
        }
        let mut drivers = vec![];
        for (index, r) in season.robots.iter().enumerate() {
            let mut inventory = VecDeque::new();
            for _ in 0..r.preload {
                inventory.push_back(balls.len());
                balls.push(Ball {
                    kind: season.piece_index(r.preload_type.as_deref()).unwrap(),
                    life: Life::Held(0),
                    last: None,
                    previous: r.start,
                    release: None,
                    fresh: false,
                    owner: None,
                    handlers: 1 << index,
                })
            }
            drivers.push(Driver {
                profile: season.driver_for(index),
                memory: Default::default(),
                body: world.robot(r),
                auto: Default::default(),
                progress: 0,
                best: f32::INFINITY,
                acted: false,
                grid: {
                    let mut grid = navigation::Grid::new(&season, r);
                    grid.smooth = crate::power::Power::of(r).is_some();
                    grid
                },
                inventory,
                pickup: 0,
                fire: 0,
                aim_angle: None,
                shot: 0,
                aim_speed: None,
                aim_yaw: None,
                past: VecDeque::new(),
                waypoint: 0,
                arrived: None,
                mode: "Ready".into(),
                anchor: r.start,
                recover: 0,
                climbed: false,
                credited_stations: Vec::new(),
                task: None,
                reach: None,
                placing: false,
                ascent: None,
                hold: None,
                spin: Default::default(),
                mech: Default::default(),
                owed: Default::default(),
                drive: Default::default(),
                counters: Default::default(),
            })
        }
        let gates = source::stage(&season, &mut balls);
        let buttons = season.buttons.as_ref().map_or(0, |b| b.len());
        Ok(Self {
            gates,
            removed: Vec::new(),
            end: season.phases[0].ticks,
            season,
            seed,
            sandbox: false,
            human,
            tick: 0,
            ledger: vec![],
            world,
            drivers,
            balls,
            score: [0; 2],
            rules: Default::default(),
            fault: None,
            crushed: vec![],
            entries: [0; 2],
            count: [0; 2],
            disabled: Default::default(),
            pending: Default::default(),
            deactivated: [None; 2],
            observed: Default::default(),
            pins: Default::default(),
            pin_periods: 0,
            pressing: None,
            manual: vec![false; buttons],
            phase: 0,
            started: 0,
            resting_ticks: 0,
            assessed: false,
        })
    }
    pub fn sandbox(&mut self) -> Result<()> {
        self.practice(None)
    }
    pub fn practice(&mut self, phase: Option<&str>) -> Result<()> {
        ensure!(self.tick == 0, "Reset first");
        self.phase = self
            .season
            .phases
            .iter()
            .position(|p| p.control == Control::Drive && phase.is_none_or(|id| id == p.id))
            .context("No Drive phase for sandbox")?;
        self.end = u32::MAX - 60001;
        self.sandbox = true;
        Ok(())
    }
    pub fn spawn(&mut self, at: V) -> Result<()> {
        self.spawn_type(at, None)
    }
    pub fn spawn_type(&mut self, at: V, name: Option<&str>) -> Result<()> {
        let kind = self
            .season
            .piece_index(name)
            .ok_or_else(|| anyhow::anyhow!("Unknown piece type"))?;
        let piece = self.season.piece_at(kind);
        ensure!(
            self.sandbox && !self.done() && self.balls.len() < 1500,
            "Sandbox only, limit 1500 pieces"
        );
        let r = piece.extent();
        let [l, w] = self.season.field;
        let [x, y, z] = at;
        ensure!(
            (r..=l - r).contains(&x)
                && (r..=w - r).contains(&y)
                && (r..=10.).contains(&z)
                && self.world.clear(at, r),
            "Spawn out of bounds or obstructed"
        );
        let id = self.balls.len();
        self.balls.push(Ball {
            kind,
            life: Life::Free(self.world.ball(piece, at, [0.; 3])),
            last: None,
            previous: at,
            release: None,
            fresh: false,
            owner: None,
            handlers: 0,
        });
        self.log("Spawn".into(), None, Some(id), 0, 0);
        Ok(())
    }
    pub fn done(&self) -> bool {
        self.fault.is_some()
            || self.tick >= self.end && (self.sandbox || self.phase + 1 == self.season.phases.len())
    }
    pub fn active(&self) -> [bool; 2] {
        self.active_in(self.phase)
    }
    /// Which alliances may score in phase `k`, with the alliance leading now.
    fn active_in(&self, k: usize) -> [bool; 2] {
        let leader = match self.count[0].cmp(&self.count[1]) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            _ => (self.seed.wrapping_mul(2654435761) >> 31) as usize,
        };
        match self.season.phases[k].active {
            Active::Both => [true; 2],
            Active::None => [false; 2],
            Active::Leader => [leader == 0, leader == 1],
            Active::Trailer => [leader == 1, leader == 0],
        }
    }
    fn dispatch(
        &mut self,
        on: Trigger,
        side: usize,
        robot: Option<usize>,
        piece: Option<usize>,
        objective: Option<usize>,
    ) {
        self.dispatch_event(on, side, robot, piece, objective, None);
    }
    /// Whether robot `i`, judged where it stands now, would get points from a rule that judges
    /// robots at the end of a phase (a parking or zone award).
    fn earns_at_phase_end(&self, i: usize) -> bool {
        let side = self.season.robots[i].side;
        let mut ctx = self.context(Trigger::RobotPhaseEnd, side, Some(i), None, None, None);
        // The phase running now, and the phases straight after it in which the robots only
        // coast: a robot is judged there where it stands now. Many games judge the end of the
        // match in such a phase, once everything has come to rest.
        let later = (self.phase + 1..self.season.phases.len())
            .take_while(|k| self.season.phases[*k].control == Control::Coast);
        std::iter::once(self.phase).chain(later).any(|k| {
            ctx.phase = &self.season.phases[k].id;
            self.season.rules.iter().flatten().any(|rule| {
                rule.on == Trigger::RobotPhaseEnd
                    && (rule.effects.iter()).any(|e| matches!(e, Effect::Award(n) if *n > 0))
                    && rule.when.test(&ctx)
            })
        })
    }
    /// What a rule condition can see for one event.
    fn context<'a>(
        &'a self,
        on: Trigger,
        side: usize,
        robot: Option<usize>,
        piece: Option<usize>,
        objective: Option<usize>,
        opponent: Option<(usize, &'a Contacts)>,
    ) -> Context<'a> {
        let driver = robot.map(|i| &self.drivers[i]);
        let pose = if on == Trigger::Entry {
            piece.and_then(|i| self.balls[i].release)
        } else {
            driver.map(|d| *self.world.bodies[d.body].position())
        };
        Context {
            climbed: driver.is_some_and(|d| d.climbed),
            opponent_state: &self.rules[1 - side],
            robot_counters: driver.map(|d| &d.counters),
            handlers: piece.map_or(0, |id| {
                (0..self.season.robots.len())
                    .filter(|&k| {
                        self.season.robots[k].side == side && self.balls[id].handlers >> k & 1 == 1
                    })
                    .count() as u32
            }),
            group: objective.and_then(|j| {
                if matches!(on, Trigger::Placement | Trigger::Dislodged) {
                    self.season.stations.as_ref()?[j].group.as_deref()
                } else {
                    None
                }
            }),
            opponent_bottom: opponent.map(|(j, _)| self.bottom(j)),
            opponent_station: opponent
                .and_then(|(j, _)| self.drivers[j].task)
                .filter(|(_, _, latched)| *latched)
                .and_then(|(k, _, _)| self.season.stations.as_ref()?.get(k))
                .filter(|st| st.kind == Task::Climb)
                .map(|st| st.id.as_str()),
            opponent_blocks: opponent
                .into_iter()
                .flat_map(|(_, contacts)| {
                    contacts
                        .blocks
                        .iter()
                        .map(|&k| self.season.blocks[k].id.as_str())
                })
                .collect(),
            piece_type: piece.map(|id| self.season.piece_at(self.balls[id].kind).id.as_str()),
            button: self
                .pressing
                .and_then(|k| Some(self.season.buttons.as_ref()?.get(k)?.id.as_str())),
            side,
            phase: &self.season.phases[self.phase].id,
            objective: objective.map(|t| {
                if matches!(on, Trigger::Climb | Trigger::Placement | Trigger::Dislodged) {
                    self.season.stations.as_ref().unwrap()[t].id.as_str()
                } else {
                    self.season.targets[t].id.as_str()
                }
            }),
            pos: pose.map(|p| p.translation.vector.into()),
            footprint: pose
                .zip(robot)
                .map(|(p, i)| (p, self.season.robots[i].profile.size)),
            on_blocks: driver.map(|d| {
                let (blocks, floor) = self.world.resting(d.body);
                if floor {
                    return vec![];
                }
                resting_on(&self.season, blocks)
            }),
            tilts: self
                .season
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(k, b)| Some((b.id.as_str(), self.world.tilt(k)?)))
                .collect(),
            robot_side: robot.map(|i| self.season.robots[i].side),
            held: driver.map_or(0, |d| d.inventory.len()),
            active: self.active()[side],
            disabled: &self.disabled,
            credited: false,
            pin_periods: self.pin_periods,
            entries: self.entries[side],
            score: self.score[side],
            opponent: self.score[1 - side],
            state: &self.rules[side],
        }
    }
    fn dispatch_event(
        &mut self,
        on: Trigger,
        side: usize,
        robot: Option<usize>,
        piece: Option<usize>,
        objective: Option<usize>,
        opponent: Option<(usize, &Contacts)>,
    ) {
        let Some(ref rules) = self.season.rules else {
            return;
        };
        // An earlier rule may close this target. Credit is fixed at assessment.
        let credited = on == Trigger::Entry
            && objective.is_some_and(|j| self.eligible_entry(&self.season.targets[j]));
        let n = rules.len();
        for index in 0..n {
            let rule = &self.season.rules.as_ref().unwrap()[index];
            if rule.on != on
                || rule
                    .every
                    .is_some_and(|n| !(self.tick - self.started).is_multiple_of(n))
            {
                continue;
            }
            let mut ctx = self.context(on, side, robot, piece, objective, opponent);
            ctx.credited = credited;
            if !rule.when.test(&ctx) {
                continue;
            }
            // Rising edge per rule, actor and counterpart. A false tick rearms the rule.
            if matches!(
                on,
                Trigger::RobotEnter
                    | Trigger::OpponentContact
                    | Trigger::OpponentInteraction
                    | Trigger::Catch
            ) {
                let gap = if on == Trigger::Catch {
                    fouls::CATCH_GAP
                } else {
                    rule.rearm.unwrap_or(1)
                };
                let key = (index, robot.unwrap(), opponent.map(|(i, _)| i));
                if self
                    .observed
                    .insert(key, self.tick)
                    .is_some_and(|t| self.tick - t <= gap)
                {
                    continue;
                }
            }
            let id = rule.id.clone();
            for e in rule.effects.clone() {
                if self.ledger.len() >= 100000 {
                    self.fault = Some("Event limit reached. Discard this run.".into());
                    return;
                }
                let mut label = format!("Rule {id} {e:?}");
                if let Some((other, _)) = opponent {
                    label.push_str(&format!(" vs {}", self.season.robots[other].id));
                }
                let state = &mut self.rules[side];
                let mut recipient = side;
                let points = match e {
                    Effect::Transition { after, change } => {
                        if after == 0 {
                            self.transition(side, change);
                        } else {
                            if self.pending.len() >= 1024 {
                                self.fault = Some(
                                    "Pending transition limit reached. Discard this run.".into(),
                                );
                                return;
                            }
                            self.pending
                                .insert((self.tick + after, self.ledger.len()), (side, change));
                        }
                        0
                    }
                    Effect::Award(n) => n,
                    Effect::Penalty(n) => -n,
                    Effect::OpponentAward(n) => {
                        recipient = 1 - side;
                        n
                    }
                    Effect::CreditOpponentClimb(name) => {
                        let (j, _) = opponent.expect("validated opponent trigger");
                        let station = self.season.stations.iter().flatten().position(|t| {
                            t.id == name
                                && t.side == 1 - side
                                && t.phases.contains(&self.season.phases[self.phase].id)
                        });
                        let Some(k) = station else { continue };
                        if self.sandbox || self.drivers[j].credited_stations.contains(&k) {
                            continue;
                        }
                        self.drivers[j].credited_stations.push(k);
                        recipient = 1 - side;
                        0
                    }
                    Effect::Rank(n) => {
                        state.ranking += n;
                        0
                    }
                    Effect::Add { key, value } => {
                        *state.counters.entry(key).or_default() += value;
                        0
                    }
                    Effect::Set { key, value } => {
                        state.counters.insert(key, value);
                        0
                    }
                    Effect::RobotAdd { key, value } => {
                        let Some(i) = robot else { continue };
                        *self.drivers[i].counters.entry(key).or_default() += value;
                        0
                    }
                    Effect::RobotSet { key, value } => {
                        let Some(i) = robot else { continue };
                        self.drivers[i].counters.insert(key, value);
                        0
                    }
                    Effect::Draw { key, options } => {
                        let value = random::pick(self.seed, self.tick, &key, options);
                        label = format!("Rule {id} Draw({key} = {value} of {options})");
                        state.counters.insert(key, value as i32);
                        0
                    }
                    Effect::PiecesIn {
                        min,
                        max,
                        piece_type,
                        points,
                        key,
                    } => {
                        let kind = piece_type.map(|t| self.season.piece_index(Some(&t)));
                        let found = self
                            .balls
                            .iter()
                            .filter(|b| kind.is_none_or(|k| k == Some(b.kind)))
                            .filter_map(|b| match b.life {
                                Life::Free(h) => {
                                    Some(<V>::from(*self.world.bodies[h].translation()))
                                }
                                Life::Placed(j, _) => {
                                    Some(self.season.stations.as_ref().unwrap()[j].center)
                                }
                                _ => None,
                            })
                            .filter(|p| (0..3).all(|k| min[k] <= p[k] && p[k] <= max[k]))
                            .count() as i32;
                        label = format!("Rule {id} PiecesIn({found})");
                        if let Some(key) = key {
                            state.counters.insert(key, found);
                        }
                        found * points
                    }
                    Effect::Runs {
                        rows,
                        length,
                        points,
                        key,
                    } => {
                        let stations = self.season.stations.as_deref().unwrap_or_default();
                        let filled = |id: &String| {
                            self.balls.iter().any(
                                |b| matches!(b.life, Life::Placed(j, _) if stations[j].id == *id),
                            )
                        };
                        let runs = rows
                            .iter()
                            .map(|row| {
                                let (mut count, mut streak) = (0, 0);
                                for id in row {
                                    streak = if filled(id) { streak + 1 } else { 0 };
                                    if streak == length {
                                        (count, streak) = (count + 1, 0);
                                    }
                                }
                                count
                            })
                            .sum::<i32>();
                        let state = &mut self.rules[side];
                        if let Some(key) = key {
                            state.counters.insert(key, runs);
                        }
                        // The station lists are long; the ledger names the count instead.
                        label = format!("Rule {id} Runs({runs} runs of {length})");
                        runs * points
                    }
                };
                self.log(label, robot, piece, recipient, points)
            }
        }
    }
    fn transition(&mut self, side: usize, change: Change) {
        match change {
            Change::Counter { key, value } => {
                self.rules[side].counters.insert(key, value);
            }
            Change::Block { id, at } => {
                let k = self.season.blocks.iter().position(|b| b.id == id);
                if k.is_some_and(|k| self.world.slide(k, at)) {
                    self.survey();
                }
            }
            Change::Target { id, enabled } | Change::Station { id, enabled } => {
                let changed = if enabled {
                    self.disabled.remove(&id)
                } else {
                    self.disabled.insert(id)
                };
                if changed {
                    for driver in &mut self.drivers {
                        driver.memory.until = self.tick;
                    }
                }
            }
            Change::Source { id, open } => self.set_source(&id, open),
        }
    }
    /// Redraws the bots' map around sliding blocks: a block at rest where it stands, one on the
    /// move both where it is and where it is going.
    fn survey(&mut self) {
        let mut blocks = self.season.blocks.clone();
        for (k, at, goal) in self.world.slides() {
            let b = &self.season.blocks[k];
            let Some(v) = &b.slide else { continue };
            for (j, o) in self.season.blocks.iter().enumerate() {
                if j != k && o.part_of.as_ref() != Some(&b.id) {
                    continue;
                }
                let place =
                    |f: f32| std::array::from_fn::<f32, 3, _>(|n| o.center[n] + v.travel[n] * f);
                blocks[j].center = place(goal);
                if at != goal {
                    let mut now = o.clone();
                    now.center = place(at);
                    blocks.push(now);
                }
            }
        }
        for (d, r) in self.drivers.iter_mut().zip(&self.season.robots) {
            d.grid.survey(&blocks, r);
            d.memory.until = self.tick;
        }
    }
    fn run_transitions(&mut self) {
        while self
            .pending
            .first_key_value()
            .is_some_and(|((at, _), _)| *at <= self.tick)
        {
            let ((_, event), (side, change)) = self.pending.pop_first().unwrap();
            self.log(format!("Due {event} {change:?}"), None, None, side, 0);
            if self.fault.is_some() {
                return;
            }
            self.transition(side, change);
        }
    }
    /// Whether some Button rule would act on a press of this button now.
    fn button_ready(&self, index: usize) -> bool {
        let Some(b) = self.season.buttons.as_ref().and_then(|v| v.get(index)) else {
            return false;
        };
        if self.done() {
            return false;
        }
        let mut ctx = self.context(Trigger::Button, b.side, None, None, None, None);
        ctx.button = Some(b.id.as_str());
        self.season
            .rules
            .iter()
            .flatten()
            .any(|r| r.on == Trigger::Button && r.when.test(&ctx))
    }
    fn push_button(&mut self, index: usize) {
        let side = self.season.buttons.as_ref().unwrap()[index].side;
        self.pressing = Some(index);
        self.dispatch(Trigger::Button, side, None, None, None);
        self.pressing = None;
    }
    /// A human player presses a season button. A press that no rule acts on is still logged.
    pub fn press(&mut self, index: usize) -> Result<()> {
        ensure!(!self.done(), "Run ended");
        let b = self
            .season
            .buttons
            .as_ref()
            .and_then(|v| v.get(index))
            .context("Unknown button")?;
        let (id, side) = (b.id.clone(), b.side);
        self.log(format!("Press {id}"), None, None, side, 0);
        self.push_button(index);
        Ok(())
    }
    /// Leave a button to the human player (`auto` false) or let the game press it.
    pub fn button_mode(&mut self, index: usize, auto: bool) -> Result<()> {
        *self.manual.get_mut(index).context("Unknown button")? = !auto;
        Ok(())
    }
    fn observe_robots(&mut self) {
        let Some(rules) = &self.season.rules else {
            return;
        };
        let enter = rules.iter().any(|r| r.on == Trigger::RobotEnter);
        let contact = rules.iter().any(|r| {
            matches!(
                r.on,
                Trigger::OpponentContact | Trigger::OpponentInteraction
            )
        });
        let pin = self.season.pinning.is_some();
        if !enter && !contact && !pin {
            return;
        }
        let contacts: Vec<_> = if contact || pin {
            self.drivers
                .iter()
                .map(|d| self.world.contacts(d.body))
                .collect()
        } else {
            vec![]
        };
        for i in 0..self.drivers.len() {
            let side = self.season.robots[i].side;
            if enter {
                self.dispatch(Trigger::RobotEnter, side, Some(i), None, None);
            }
            for (j, other) in contacts.iter().enumerate().filter(|_| contact) {
                if self.season.robots[j].side == side {
                    continue;
                }
                let direct = contacts[i].robots.contains(&self.drivers[j].body);
                if direct {
                    self.dispatch_event(
                        Trigger::OpponentContact,
                        side,
                        Some(i),
                        None,
                        None,
                        Some((j, other)),
                    );
                }
                if direct
                    || contacts[i]
                        .pieces
                        .iter()
                        .any(|piece| other.pieces.contains(piece))
                {
                    self.dispatch_event(
                        Trigger::OpponentInteraction,
                        side,
                        Some(i),
                        None,
                        None,
                        Some((j, other)),
                    );
                }
            }
        }
        if pin {
            self.observe_pins(&contacts);
        }
    }
    /// Interval rules, after this tick's scoring and before a phase boundary on it.
    fn intervals(&mut self) {
        let due = |on: Trigger| {
            (self.season.rules.iter().flatten()).any(|r| {
                r.on == on
                    && r.every
                        .is_some_and(|n| (self.tick - self.started).is_multiple_of(n))
            })
        };
        let (sides, robots) = (due(Trigger::Interval), due(Trigger::RobotInterval));
        if sides {
            self.boundary(Trigger::Interval);
        }
        if robots {
            for i in 0..self.drivers.len() {
                let side = self.season.robots[i].side;
                self.dispatch(Trigger::RobotInterval, side, Some(i), None, None);
            }
        }
    }
    fn boundary(&mut self, trigger: Trigger) {
        for side in 0..2 {
            self.dispatch(trigger, side, None, None, None)
        }
    }
    fn log(
        &mut self,
        kind: String,
        robot: Option<usize>,
        piece: Option<usize>,
        side: usize,
        delta: i32,
    ) {
        if self.ledger.len() >= 100000 {
            self.fault = Some("Event limit reached. Discard this run.".into());
            return;
        }
        self.score[side] += delta;
        self.ledger.push(Event {
            id: self.ledger.len(),
            tick: self.tick,
            phase: self.phase,
            kind,
            robot,
            piece,
            side,
            delta,
        });
    }
    pub fn adjust(&mut self, side: usize, delta: i32, reason: &str) -> Result<()> {
        ensure!(
            !self.done()
                && side < 2
                && (-1000..=1000).contains(&delta)
                && delta != 0
                && !reason.trim().is_empty()
                && reason.len() <= 160
                && self.ledger.len() < 100000,
            "Invalid adjustment"
        );
        self.log(format!("Correction: {reason}"), None, None, side, delta);
        Ok(())
    }
    fn transfer_remaining(&self, d: &Driver) -> u32 {
        match d.inventory.front().map(|&i| &self.balls[i].life) {
            Some(Life::Held(at)) => at.saturating_sub(self.tick),
            _ => 0,
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            tick: self.tick,
            phase: self.phase,
            sources: self.source_states(),
            blocks: self
                .world
                .moving_blocks()
                .map(|(index, pose)| {
                    let q = pose.rotation.coords;
                    BlockPose {
                        index,
                        position: pose.translation.vector.into(),
                        rotation: [q.x, q.y, q.z, q.w],
                    }
                })
                .collect(),
            buttons: (0..self.manual.len())
                .map(|k| ButtonState {
                    auto: !self.manual[k],
                    ready: self.button_ready(k),
                })
                .collect(),
            removable: self
                .balls
                .iter()
                .filter_map(|b| {
                    let Life::Placed(j, _) = b.life else {
                        return None;
                    };
                    self.season.stations.as_ref()?[j]
                        .socket
                        .as_ref()?
                        .restore
                        .map(|_| j)
                })
                .collect(),
            ready_stations: self
                .human
                .filter(|&i| {
                    !self.done()
                        && self.season.phases[self.phase].control == Control::Drive
                        && !self.drivers[i].task.is_some_and(|(_, _, done)| done)
                        && self
                            .season
                            .stations
                            .iter()
                            .flatten()
                            .any(|s| s.socket.is_some())
                })
                .map(|i| {
                    self.candidates(
                        i,
                        Input {
                            place: true,
                            climb: true,
                            ..Default::default()
                        },
                    )
                    .map(|(j, _)| j)
                    .collect()
                }),
            piece_rotations: self
                .season
                .pieces()
                .any(|p| p.tube.is_some() || p.shape.is_some())
                .then(|| {
                    self.balls
                        .iter()
                        .map(|b| {
                            let piece = self.season.piece_at(b.kind);
                            if piece.tube.is_none() && piece.shape.is_none() {
                                return None;
                            }
                            match b.life {
                                Life::Free(h) => {
                                    Some(self.world.bodies[h].rotation().coords.into())
                                }
                                Life::Placed(j, _) => {
                                    Some(self.season.stations.as_ref()?[j].socket.as_ref().map_or(
                                        [0., 0., 0., 1.],
                                        |a| {
                                            rapier3d::na::UnitQuaternion::from_euler_angles(
                                                0., a.tilt, a.yaw,
                                            )
                                            .coords
                                            .into()
                                        },
                                    ))
                                }
                                _ => None,
                            }
                        })
                        .collect()
                }),
            deformed: self
                .world
                .deformed()
                .filter_map(|(h, m)| {
                    let own = |b: &Ball| matches!(b.life, Life::Free(o) if o == h);
                    Some((self.balls.iter().position(own)?, m))
                })
                .collect(),
            piece_types: self
                .season
                .extra_pieces
                .as_ref()
                .map(|_| self.balls.iter().map(|b| b.kind).collect()),
            remaining: self.end - self.tick,
            done: self.done(),
            active: self.active(),
            score: self.score,
            entries: self.entries,
            robots: self
                .drivers
                .iter()
                .zip(&self.season.robots)
                .enumerate()
                .map(|(i, (d, r))| RobotState {
                    pose: (&self.world.bodies[d.body]).into(),
                    auto: d.auto.clone(),
                    inventory: d.inventory.clone(),
                    transfer_remaining: self.transfer_remaining(d),
                    fire_remaining: d.fire.saturating_sub(self.tick),
                    pickup_remaining: d.pickup.saturating_sub(self.tick),
                    waypoint: d.waypoint,
                    controller: d.mode.clone(),
                    station: d
                        .task
                        .map(|(j, _, _)| self.season.stations.as_ref().unwrap()[j].id.clone()),
                    spinup_remaining: d
                        .spin
                        .remaining(self.tick, r.equipment.as_ref().and_then(|e| e.spinup_ticks)),
                    jam_remaining: r
                        .reliability
                        .as_ref()
                        .and_then(|x| x.jam_chance)
                        .map(|_| d.mech.jam_until.saturating_sub(self.tick)),
                    recovery_remaining: r
                        .reliability
                        .as_ref()
                        .filter(|x| x.place_success.is_some() || x.climb_success.is_some())
                        .map(|_| d.mech.arm_until.saturating_sub(self.tick)),
                    driver: self.driver_report(i),
                    power: self.world.rig(d.body).map(|x| x.state()),
                    moving: self.part_positions(i),
                })
                .collect(),
            free: self
                .balls
                .iter()
                .filter(|b| matches!(b.life, Life::Free(_)))
                .count(),
            processing: self
                .balls
                .iter()
                .filter(|b| matches!(b.life, Life::Processing(..)))
                .count(),
            target_active: self
                .season
                .targets
                .iter()
                .map(|t| self.active()[t.side] && !self.disabled.contains(&t.id))
                .collect(),
            grace_remaining: self
                .season
                .targets
                .iter()
                .map(|t| self.grace_until(t).saturating_sub(self.tick))
                .collect(),
            queued: self
                .balls
                .iter()
                .filter(|b| matches!(b.life, Life::Queued(..)))
                .count(),
            pieces: self
                .balls
                .iter()
                .map(|b| match b.life {
                    Life::Placed(j, _) => Some(self.season.stations.as_ref().unwrap()[j].center),
                    Life::Free(id) => Some((*self.world.bodies[id].translation()).into()),
                    _ => None,
                })
                .collect(),
            events: self.ledger.len(),
            rules: self.rules.clone(),
            fault: self.fault.clone(),
        }
    }
    pub fn conserved(&self) -> bool {
        let mut n = vec![0; self.balls.len()];
        for d in &self.drivers {
            for &id in &d.inventory {
                n[id] += 1
            }
        }
        for (j, g) in self.gates.iter().enumerate() {
            for &id in &g.stock {
                if !matches!(self.balls[id].life, Life::Reserve(k) if k == j) {
                    return false;
                }
                n[id] += 1;
            }
        }
        self.balls.iter().enumerate().all(|(i, b)| {
            n[i] == usize::from(matches!(b.life, Life::Held(_) | Life::Reserve(_)))
                && match b.life {
                    Life::Free(id) => self.world.bodies.contains(id),
                    _ => true,
                }
        })
    }
    fn plan(&mut self, i: usize, mut input: Input) -> Input {
        let shadow = self.shadow(i);
        let unpin = self.unpin(i);
        let climb = if self.season.robots[i].bot.is_some()
            && self.season.phases[self.phase].control == Control::Drive
        {
            self.climb_choice(i)
        } else {
            None
        };
        // Driver profile hooks (sim/driver.rs). All of them are skipped when `profile` is None,
        // which is every robot without a behavioural driver field and every human-driven slot.
        let profile = self.profile(i).cloned();
        let climb = match (climb, &profile) {
            (Some(j), Some(_))
                if self.drivers[i]
                    .drive
                    .banned(driver::Goal::Station(j), self.tick) =>
            {
                self.climb_fallback(i)
            }
            _ => climb,
        };
        // A pacing bot (every bot unless driver.pacing is false) scores until it has to leave
        // for the climb, and fills its hopper while its goal is open.
        let climb = climb.filter(|&j| !self.paces(i) || self.climb_due(i, j));
        let park = self
            .park_choice(i)
            .filter(|&(j, spot)| self.park_due(i, j, spot))
            .map(|(j, spot)| (j, self.park_route(i, spot)));
        let earns =
            park.is_some() && self.season.engine_rules >= Some(2) && self.earns_at_phase_end(i);
        let fill = self.tops_up(i);
        let (yaw_lag, move_lag) = self.lags(i);
        // Yaw acceleration limit of a force-model robot, for the heading loops (driver::turn).
        let alpha = self.world.yaw_accel(self.drivers[i].body).or_else(|| {
            self.season.robots[i]
                .drivetrain
                .as_ref()
                .map(drivetrain::yaw_accel)
        });
        let crowding = profile
            .as_ref()
            .and_then(|p| p.congestion_awareness)
            .filter(|c| *c > 0.)
            .map(|c| (c, self.positions()));
        let tolerance = profile.as_ref().map_or(1., |p| driver::tolerance(p.risk));
        let enabled = self.active()[self.season.robots[i].side];
        let phase = &self.season.phases[self.phase];
        let reserved: [_; 6] = std::array::from_fn(|k| {
            let other = self.drivers.get(k)?;
            (k != i && self.season.robots[k].side == self.season.robots[i].side)
                .then_some(other.memory.approach)?
        });
        // Single-place stations a teammate is already working: a bot that can shoot instead
        // does not queue behind it.
        let here = *self.world.bodies[self.drivers[i].body].translation();
        let busy: Vec<bool> = self
            .season
            .stations
            .iter()
            .flatten()
            .enumerate()
            .map(|(j, t)| {
                let center = flat(t.center);
                let mine = (center - flat(here.into())).norm();
                self.drivers.iter().enumerate().any(|(k, other)| {
                    let theirs = (center
                        - flat((*self.world.bodies[other.body].translation()).into()))
                    .norm();
                    k != i
                        && self.season.robots[k].side == self.season.robots[i].side
                        && (other.task.is_some_and(|(n, _, _)| n == j)
                            // Or heading for it from closer (ties go to the lower index).
                            || t.socket.is_none()
                                && other.memory.approach.is_some_and(|v| (v - center).norm() < 1.)
                                && (theirs < mine || theirs == mine && k < i))
                })
            })
            .collect();
        // Stations this bot leaves to a human teammate who is lining up on them.
        let yielded: Vec<bool> = self
            .season
            .stations
            .iter()
            .flatten()
            .map(|t| self.yielded(i, t))
            .collect();
        // Auto align is standard on any placing arm; only an explicit false opts out.
        let align = (self.human == Some(i) && self.season.robots[i].auto_align != Some(false))
            .then(|| self.align(i, input))
            .flatten();
        let landing = self.shuttle(i);
        // Bots only: whether shuttling now leaves time to refill (Game::shuttle_pays).
        let pays = landing.is_some() && self.shuttle_pays(i);
        // A bot that fires on the move holds fire where the shot would be a foul.
        let bot = &self.season.robots[i];
        let foul = if bot.bot.is_some() && shoots_on_move(bot) {
            self.release_fouls(i)
        } else {
            vec![]
        };
        // Where the other robots stand, for a detour when this bot is stuck behind them.
        let traffic: Vec<(Vector<f32>, f32)> = self
            .positions()
            .into_iter()
            .filter(|(j, _)| *j != i)
            .map(|(j, at)| {
                let size = self.season.robots[j].profile.size;
                (at, size[0].hypot(size[1]) / 2.)
            })
            .collect();
        let d = &mut self.drivers[i];
        d.memory.approach = None;
        d.grid.set_phase(self.phase);
        if profile.is_some() {
            d.drive.next = Some(None);
        }
        let r = &self.season.robots[i];
        let p = &r.profile;
        d.aim_angle = None;
        d.aim_speed = None;
        d.aim_yaw = None;
        let turret = shoots_on_move(r);
        let velocity = outlet_velocity(&self.world.bodies[d.body], r, p.outlet.into());
        // The outlet velocity a turret leads with: the current one, or with
        // reliability.aim_latency_ticks the one it had that many ticks ago.
        let lead = d.past.front().copied().unwrap_or(velocity);
        let previous_piece = d.memory.piece.take();
        let held = d.inventory.front().map(|&id| self.balls[id].kind);
        let compatible = |name: &Option<String>| {
            held.is_some() && held == self.season.piece_index(name.as_deref())
        };
        if phase.control == Control::Coast {
            d.mode = "Disabled".into();
            return Input::default();
        }
        let human = phase.control == Control::Drive && self.human == Some(i);
        if human {
            let basis = match input.movement {
                Movement::Field => Vector::y(),
                Movement::Alliance => {
                    if r.side == 0 {
                        Vector::x()
                    } else {
                        -Vector::x()
                    }
                }
                Movement::Robot => forward(&self.world.bodies[d.body]),
            };
            // W is forward and D is right in the chosen reference frame.
            (input.x, input.y) = (
                input.y * basis.x + input.x * basis.y,
                input.y * basis.y - input.x * basis.x,
            );
        }
        if human
            // Auto aim is standard on any shooter; only an explicit false opts out.
            && r.auto_aim != Some(false)
            && r.can(Action::Fire)
            && input.fire
            && !input.assist
            && !d.inventory.is_empty()
        {
            let b = &self.world.bodies[d.body];
            let goal = self
                .season
                .targets
                .iter()
                .filter(|t| {
                    t.side == r.side && !self.disabled.contains(&t.id) && compatible(&t.piece_type)
                })
                .min_by(|a, c| {
                    (flat(a.center) - b.translation())
                        .norm_squared()
                        .total_cmp(&(flat(c.center) - b.translation()).norm_squared())
                });
            // Turrets aim on their own and lead; shuttles lob back to the alliance zone.
            if let Some((aim, lob)) = landing
                .map(|v| (v, true))
                .or_else(|| (turret).then(|| goal.map(|t| (Vector::from(t.center), false)))?)
            {
                let mut cmd = input;
                cmd.fire = false;
                let origin = b.translation() + b.rotation() * Vector::from(p.outlet);
                let drift = if turret { lead } else { Vector::zeros() };
                d.mode = "Out of range".into();
                if let Some((yaw, elevation, speed)) =
                    ballistic(origin, aim, drift, p.launch, p.elevation, lob)
                {
                    d.aim_angle = Some(elevation);
                    d.aim_speed = Some(speed);
                    if turret {
                        d.aim_yaw = Some(yaw);
                        cmd.fire = true;
                    } else {
                        let error = angle(yaw - b.rotation().euler_angles().2);
                        cmd.turn = driver::turn(
                            error,
                            driver::gain(5., yaw_lag),
                            p.yaw_rate,
                            alpha,
                            b.angvel().z,
                        );
                        cmd.fire = error.abs() < 0.04 && b.angvel().z.abs() < 0.35;
                    }
                    d.mode = if lob { "Shuttle" } else { "Turret" }.into();
                }
                return cmd;
            }
            if let Some(target) = goal {
                let mut cmd = input;
                let origin = b.translation() + b.rotation() * Vector::from(p.outlet);
                let delta = Vector::from(target.center) - origin;
                // Lead for the robot's own motion: the launch inherits the chassis velocity.
                let shot = ballistic(
                    origin,
                    Vector::from(target.center),
                    velocity,
                    p.launch,
                    p.elevation,
                    false,
                )
                .filter(|_| delta.xy().norm() > 0.01);
                let heading = shot.map_or(delta.y.atan2(delta.x), |(yaw, _, _)| yaw);
                let error = angle(heading - b.rotation().euler_angles().2);
                // How fast the bearing to the goal swings as the robot drives past it. Turning at
                // that rate keeps the aim on while moving; correcting the error alone lags behind.
                let v = velocity;
                let sweep = (delta.y * v.x - delta.x * v.y) / delta.xy().norm_squared().max(0.01);
                let turn = driver::turn(
                    error,
                    driver::gain(5., yaw_lag),
                    p.yaw_rate,
                    alpha,
                    b.angvel().z - sweep,
                );
                cmd.turn = (turn + sweep / p.yaw_rate).clamp(-1., 1.);
                cmd.fire = false;
                d.mode = "Out of range".into();
                if let Some((_, elevation, speed)) = shot {
                    // Rapier resolves the actual shot.
                    d.aim_angle = Some(elevation);
                    d.aim_speed = Some(speed);
                    cmd.fire = error.abs() < 0.04 && (b.angvel().z - sweep).abs() < 0.35;
                    d.mode = if cmd.fire { "Aligned" } else { "Turning" }.into();
                }
                return cmd;
            }
        }
        // Auto align is standard on any pick-and-place arm; see station::align.
        if let (true, Some((travel, heading))) = (human, align) {
            let b = &self.world.bodies[d.body];
            let error = angle(heading - b.rotation().euler_angles().2);
            let k = driver::gain(2., move_lag);
            let v = travel.cap_magnitude(p.speed / k) * k / p.speed;
            d.mode = "Aligning".into();
            return Input {
                x: v.x,
                y: v.y,
                turn: driver::turn(
                    error,
                    driver::gain(4., yaw_lag),
                    p.yaw_rate,
                    alpha,
                    b.angvel().z,
                ),
                ..input
            };
        }
        if human
            && (!input.assist
                || d.inventory.is_empty()
                || !self.season.targets.iter().any(|t| {
                    t.side == r.side && !self.disabled.contains(&t.id) && compatible(&t.piece_type)
                }))
        {
            d.mode = "Human".into();
            return input;
        }
        let b = &self.world.bodies[d.body];
        let pos = flat((*b.translation()).into());
        let yaw = b.rotation().euler_angles().2;
        let omega = b.angvel().z;
        let (max_speed, yaw_rate) = (p.speed, p.yaw_rate);
        // Proportional heading and position gains, lowered for a robot with loop lag so the
        // loop stays stable (driver::gain). Without lag they are the legacy 4 and 2 per second.
        let (k_turn, k_move) = (driver::gain(4., yaw_lag), driver::gain(2., move_lag));
        let steer = |delta: Vector<f32>, heading: f32, speed: f32| {
            let e = angle(heading - yaw);
            let v = delta.cap_magnitude(speed / k_move) * k_move / max_speed;
            Input {
                x: v.x,
                y: v.y,
                turn: driver::turn(e, k_turn, yaw_rate, alpha, omega),
                ..Default::default()
            }
        };
        if phase.control == Control::Auto && (!r.route.is_empty() || self.human == Some(i)) {
            d.mode = "Route".into();
            let Some(w) = r.route.get(d.waypoint) else {
                return Input::default();
            };
            // The lift pulls the chassis toward its attachment, which can move
            // it outside waypoint tolerance. Hold the action through the wait.
            // station() still checks physical reach and attachment eligibility.
            if w.action == Action::Climb && d.arrived.is_some() && d.task.is_some() {
                return Input {
                    climb: true,
                    ..Default::default()
                };
            }
            let delta = vector![w.x, w.y, 0.] - pos;
            let near = delta.norm() < 0.1;
            if delta.norm() + 0.04 < d.best {
                d.best = delta.norm();
                d.progress = self.tick
            }
            if !near && self.tick - d.progress > 150 {
                d.auto.stalled = true
            }
            // Auto aim is standard on any shooter: a Fire waypoint faces the nearest goal itself
            // (a turret aims in place), so the waypoint heading only matters without a goal.
            let mut heading = w.heading;
            let mut turret_ready = false;
            if w.action == Action::Fire
                && r.auto_aim != Some(false)
                && r.can(Action::Fire)
                && !d.inventory.is_empty()
            {
                let b = &self.world.bodies[d.body];
                let outlet = b.translation() + b.rotation() * Vector::from(p.outlet);
                let goal = self
                    .season
                    .targets
                    .iter()
                    .filter(|t| {
                        t.side == r.side
                            && !self.disabled.contains(&t.id)
                            && compatible(&t.piece_type)
                    })
                    .min_by(|a, c| {
                        (flat(a.center) - b.translation())
                            .norm_squared()
                            .total_cmp(&(flat(c.center) - b.translation()).norm_squared())
                    });
                if let Some(t) = goal {
                    let target = Vector::from(t.center);
                    if turret {
                        if let Some((yaw, elevation, speed)) =
                            ballistic(outlet, target, lead, p.launch, p.elevation, false)
                        {
                            d.aim_yaw = Some(yaw);
                            d.aim_angle = Some(elevation);
                            d.aim_speed = Some(speed);
                            turret_ready = true;
                        }
                    } else {
                        let to = target - outlet;
                        // Face the goal even when it is out of range, as a human's aim does.
                        heading = to.y.atan2(to.x);
                        if let Some((elevation, speed)) =
                            arc(to.xy().norm(), to.z, p.launch, p.elevation)
                        {
                            d.aim_angle = Some(elevation);
                            d.aim_speed = Some(speed);
                        }
                    }
                }
            }
            let mut cmd = steer(
                delta,
                if !near && p.drive == Drive::Differential {
                    delta.y.atan2(delta.x)
                } else {
                    heading
                },
                w.speed,
            );
            cmd.intake = w.action == Action::Intake;
            if near && (turret_ready || angle(heading - yaw).abs() < 0.12) {
                let start = *d.arrived.get_or_insert(self.tick);
                cmd.place = w.action == Action::Place;
                cmd.climb = w.action == Action::Climb;
                // One command on arrival. A shooter still spinning up, or clearing a jam, keeps
                // it until it releases.
                cmd.fire = w.action == Action::Fire
                    && (self.tick == start
                        || d.spin.waiting(self.tick)
                        || self
                            .world
                            .rig(d.body)
                            .is_some_and(|x| x.has_shooter() && !d.acted)
                        || d.mech.jammed(self.tick));
            }
            return cmd;
        }
        if let Some((j, (goal, straight))) = park.filter(|_| !human) {
            // Parking is driving onto the spot and holding it; rules judge the result.
            d.mode = "Park".into();
            let travel = goal - pos;
            // Engine rules 2: a bot short of its spot and standing still is behind a robot
            // (often a teammate already parked between it and the spot). The grid knows no
            // robots, so it would push against that one to the end. It backs out and plans
            // round the robots near it, as a bot jammed on the way to a station does.
            let rules2 = self.season.engine_rules >= Some(2) && !straight;
            if rules2 && self.tick < d.recover {
                return back_out(
                    d,
                    profile.is_some(),
                    self.seed as usize + i,
                    pos,
                    yaw,
                    p.speed,
                );
            }
            // Once for a station: a second back-out would only undo the pushing that
            // sometimes gets a bot in. And never from where it already earns what the phase's
            // end gives a robot: a better place on the pad is not worth the award.
            if rules2 && d.memory.park_round != Some(j) && !earns {
                // Nearer than its own half diagonal it is on the spot as far as a neighbour
                // lets it be, and stays.
                let far = travel.norm() > p.size[0].hypot(p.size[1]) / 2.;
                match d.memory.jam {
                    Some((k, at, since)) if k == j && far => {
                        if self.tick >= since + JAM_TICKS {
                            d.memory.jam = Some((j, pos, self.tick));
                            if (pos - at).norm() < 0.14 {
                                d.recover = self.tick + 65;
                                d.memory.park_round = Some(j);
                                let near: Vec<_> = traffic
                                    .iter()
                                    .filter(|(v, _)| (v - pos).norm() < 2.)
                                    .copied()
                                    .collect();
                                d.grid.detour(&near, self.tick.saturating_add(400));
                                let parity = self.seed as usize + i;
                                return back_out(d, profile.is_some(), parity, pos, yaw, p.speed);
                            }
                        }
                    }
                    _ => d.memory.jam = far.then_some((j, pos, self.tick)),
                }
            }
            let heading = if p.drive == Drive::Differential && travel.norm() > 0.3 {
                travel.y.atan2(travel.x)
            } else {
                yaw
            };
            let path = if straight {
                travel
            } else {
                d.grid.steer(self.tick, pos, travel)
            };
            return steer(path, heading, p.speed);
        }
        if let (false, Some(arm), Some(stations)) = (human, &r.arm, &self.season.stations) {
            // Where the chassis stands to work a station: the socket approach point, or the
            // arm's stand-off on the current bearing.
            let stand = |t: &Station| {
                let delta = flat(t.center) - pos;
                match &t.socket {
                    Some(socket) => {
                        let out = vector![socket.yaw.cos(), socket.yaw.sin(), 0.];
                        flat(t.center) + out * (arm.reach * 0.85).min(0.92)
                    }
                    None => {
                        flat(t.center)
                            - delta.try_normalize(0.001).unwrap_or_else(Vector::x)
                                * stand_off(p.size[0], arm.reach)
                    }
                }
            };
            let options: Vec<(usize, &Station)> = stations
                .iter()
                .enumerate()
                .filter(|(j, t)| {
                    // A profiled bot skips abandoned stations and ones it may only work from
                    // inside a declared bot_avoid zone.
                    profile.as_ref().is_none_or(|_| {
                        !d.drive.banned(driver::Goal::Station(*j), self.tick)
                            && !d.grid.barred_at(stand(t))
                    }) && t.side == r.side
                        && !self.disabled.contains(&t.id)
                        && t.bot_phases
                            .as_ref()
                            .unwrap_or(&t.phases)
                            .contains(&phase.id)
                        && match t.kind {
                            Task::Climb => {
                                r.can(Action::Climb)
                                    && climb::scales(r, stations, t)
                                    && phase.control == Control::Drive
                                    && (r.bot.is_none() || climb == Some(*j))
                            }
                            // Parking is planned above (park_choice), not chosen here.
                            Task::Park => false,
                            Task::Place => r.can(Action::Place)
                                && t.from_climb.is_none()
                                && !yielded[*j]
                                && !(busy[*j] && d.task.is_none() && r.can(Action::Fire))
                                && compatible(&t.piece_type)
                                && (t.transfer_to.is_none()
                                    || !r.can(Action::Fire)
                                    || d.task.is_some()
                                    || !self.season.targets.iter().any(|goal| {
                                        goal.side == r.side
                                            && !self.disabled.contains(&goal.id)
                                            && compatible(&goal.piece_type)
                                            && (flat(goal.center) - pos).norm()
                                                < (flat(t.center) - pos).norm()
                                    }))
                                && (t.center[2] - b.translation().z).abs() <= arm.height
                                && !station::obstructed(&self.season, &self.world, &self.balls, t)
                                && !self.balls.iter().any(
                                    |b| matches!(b.life,Life::Placed(j,_) if stations[j].id==t.id),
                                ),
                        }
                })
                .collect();
            // A socket whose approach point a teammate is heading for.
            let occupied = |t: &Station| {
                t.socket.as_ref().is_some_and(|socket| {
                    let out = vector![socket.yaw.cos(), socket.yaw.sin(), 0.];
                    let goal = flat(t.center) + out * 0.92;
                    reserved
                        .iter()
                        .flatten()
                        .any(|other| (goal - other).norm() < p.size[1] + 0.2)
                })
            };
            let priority = |t: &Station| {
                let value = if let Some(socket) = &t.socket {
                    let out = vector![socket.yaw.cos(), socket.yaw.sin(), 0.];
                    let goal = flat(t.center) + out * 0.92;
                    let occupied = occupied(t);
                    t.value(&phase.id) as f32
                        - 0.45 * (goal - pos).norm()
                        - if occupied { 8. } else { 0. }
                } else {
                    t.points as f32
                };
                // Traffic costs up to 3 points per robot ahead, scaled by congestion_awareness.
                match &crowding {
                    Some((c, others)) => {
                        value
                            - c * 3.
                                * driver::traffic(others, i, pos, flat(t.center), driver::TRAFFIC)
                    }
                    None => value,
                }
            };
            // A committed station that is still available (eligible and not taken by a
            // teammate) is kept for reconsider_ticks.
            let kept = profile
                .as_ref()
                .and_then(|p| match d.drive.kept(p, self.tick) {
                    Some(driver::Goal::Station(k)) => options
                        .iter()
                        .find(|(j, t)| *j == k && !occupied(t))
                        .copied(),
                    _ => None,
                });
            if let Some((j, t)) = kept.or_else(|| {
                options
                    .iter()
                    .copied()
                    .max_by(|(_, a), (_, b)| priority(a).total_cmp(&priority(b)))
            }) {
                d.mode = format!("{:?}", t.kind);
                let delta = flat(t.center) - pos;
                // A bot carrying a piece to a station it has not reached and standing still is
                // jammed: in a lane one robot wide, bots meeting head on otherwise wait for each
                // other all match. It backs out and plans round the robots near it.
                if r.bot.is_some() && !human && t.kind == Task::Place && d.task.is_none() {
                    if self.tick < d.recover {
                        return back_out(
                            d,
                            profile.is_some(),
                            self.seed as usize + i,
                            pos,
                            yaw,
                            p.speed,
                        );
                    }
                    let far = delta.norm() > stand_off(p.size[0], arm.reach) + 0.3;
                    match d.memory.jam {
                        Some((k, at, since)) if k == j && far => {
                            if self.tick >= since + JAM_TICKS {
                                d.memory.jam = Some((j, pos, self.tick));
                                if (pos - at).norm() < 0.14 {
                                    d.recover = self.tick + 65;
                                    d.memory.retries += 1;
                                    let near: Vec<_> = traffic
                                        .iter()
                                        .filter(|(v, _)| (v - pos).norm() < 2.)
                                        .copied()
                                        .collect();
                                    d.grid.detour(&near, self.tick.saturating_add(400));
                                    let parity = self.seed as usize + i;
                                    return back_out(
                                        d,
                                        profile.is_some(),
                                        parity,
                                        pos,
                                        yaw,
                                        p.speed,
                                    );
                                }
                            }
                        }
                        _ => d.memory.jam = far.then_some((j, pos, self.tick)),
                    }
                }
                // The driver lines up on its own heading error for this attempt (aim_error).
                let offset = profile.as_ref().and_then(|p| {
                    let key = driver::Attempt {
                        goal: Some(driver::Goal::Station(j)),
                        held: d.inventory.len(),
                    };
                    d.drive.aim(p, key, self.seed, i, self.tick)
                });
                let heading = |h: f32| offset.map_or(h, |o| h + o);
                if let Some(socket) = &t.socket {
                    let out = vector![socket.yaw.cos(), socket.yaw.sin(), 0.];
                    let travel = delta + out * (arm.reach * 0.85).min(0.92);
                    d.memory.approach = Some(pos + travel);
                    if profile.is_some() {
                        let error = angle(heading(socket.yaw + std::f32::consts::PI) - yaw);
                        d.drive
                            .propose(driver::Goal::Station(j), driver::remaining(travel, error));
                    }
                    let mut cmd = steer(
                        d.grid.steer(self.tick, pos, travel),
                        heading(socket.yaw + std::f32::consts::PI),
                        p.speed,
                    );
                    cmd.place = travel.norm() < 0.22 * tolerance;
                    return cmd;
                }
                let off = stand_off(p.size[0], arm.reach);
                // A climb starts at its first bar, which on a ladder is not the station itself.
                let at = if t.kind == Task::Climb {
                    climb::entry(r, stations, t)
                } else {
                    t.center
                };
                let (mut travel, mut facing) =
                    station::approach(self.season.field, at, pos, p.size[0] / 2., off);
                if t.kind == Task::Climb {
                    // Posts beside the rung and structure above it leave room for a chassis on
                    // some bearings only: stand on the nearest one where it fits and can lift,
                    // not wedged against a post or under a beam.
                    let fit = (0usize..48).find_map(|n| {
                        let turn = n.div_ceil(2) as f32 * std::f32::consts::TAU / 48.;
                        let h = facing + if n % 2 == 0 { -turn } else { turn };
                        let v = flat(at) - vector![h.cos(), h.sin(), 0.] * off;
                        self.world
                            .fits([v.x, v.y], h, p.size, t.lift)
                            .then_some((v - pos, h))
                    });
                    (travel, facing) = fit.unwrap_or((travel, facing));
                }
                if t.kind == Task::Place {
                    // A node set back behind a fixed part (a grid's base, a shelf front) has no
                    // room for the chassis at the usual stand-off, and a bot sent there holds its
                    // piece all match. Only then, stand farther out, up to the arm's reach, on the
                    // nearest bearing where the chassis fits. Stations that had room are unchanged.
                    let here = pos + travel;
                    let [length, width] = self.season.field;
                    let margin = p.size[0].hypot(p.size[1]) / 2.;
                    let inside = |v: &Vector<f32>| {
                        (margin..=length - margin).contains(&v.x)
                            && (margin..=width - margin).contains(&v.y)
                    };
                    if !self.world.fits([here.x, here.y], facing, p.size, 0.) {
                        let far = arm.reach * 0.95;
                        let fit = (0usize..=8)
                            .map(|k| off + (far - off).max(0.) * k as f32 / 8.)
                            .find_map(|dist| {
                                (0usize..48).find_map(|n| {
                                    let turn = n.div_ceil(2) as f32 * std::f32::consts::TAU / 48.;
                                    let h = facing + if n % 2 == 0 { -turn } else { turn };
                                    let v = flat(t.center) - vector![h.cos(), h.sin(), 0.] * dist;
                                    (inside(&v) && self.world.fits([v.x, v.y], h, p.size, 0.))
                                        .then_some((v - pos, h))
                                })
                            });
                        (travel, facing) = fit.unwrap_or((travel, facing));
                    }
                    d.memory.approach = Some(pos + travel);
                }
                if profile.is_some() {
                    let error = angle(heading(facing) - yaw);
                    d.drive
                        .propose(driver::Goal::Station(j), driver::remaining(travel, error));
                }
                let mut cmd = steer(
                    d.grid.steer(self.tick, pos, travel),
                    heading(facing),
                    p.speed,
                );
                cmd.climb = t.kind == Task::Climb;
                cmd.place = t.kind == Task::Place;
                // A bot climbs at the site it chose, not one it passes on the way (`candidates`).
                if cmd.climb && r.bot.is_some() && !human {
                    cmd.placement = Some(j);
                }
                return cmd;
            }
        }
        if r.bot.is_some() && self.tick >= d.memory.check_at
            || r.bot.is_none() && self.tick.is_multiple_of(160)
        {
            d.memory.check_at = self.tick.saturating_add(160);
            // A profiled bot is only stalled while it has an objective it is not lined up on:
            // idling, a dwell or a hesitation are not stalls.
            let working = profile.as_ref().is_none_or(|_| {
                d.drive.goal.is_some() && !d.drive.ready && self.tick >= d.drive.hesitate
            });
            // Long enough to cross the field: a piece still not in hand is being pushed along.
            let chasing = r.bot.is_some() && d.mode == "Collect" && previous_piece.is_some();
            d.memory.chase = match d.memory.chase {
                Some((id, n)) if chasing && previous_piece == Some(id) => Some((id, n + 1)),
                _ => previous_piece.filter(|_| chasing).map(|id| (id, 0)),
            };
            let pushed = d.memory.chase.is_some_and(|(_, n)| n >= 4);
            // A robot without a `bot` block can be stuck on its way to a shot as well.
            let pilot = r.bot.is_some() || (d.grid.smooth && !human);
            if self.tick > 0
                && working
                && (pushed || (pos - flat(d.anchor)).norm() < 0.14)
                && (d.mode == "Collect"
                    || (pilot && d.mode == "Aim" && !d.memory.command.fire && enabled))
            {
                d.recover = self.tick + 65;
                d.memory.retries += 1;
                // Plan the next legs around the robots standing near it for a few seconds, so
                // a blocked lane sends it the other way round.
                if pilot {
                    let near: Vec<_> = traffic
                        .iter()
                        .filter(|(at, _)| (at - pos).norm() < 2.)
                        .copied()
                        .collect();
                    d.grid.detour(&near, self.tick.saturating_add(400));
                }
                if d.mode == "Collect" {
                    // Stalled again while already avoiding a piece here: the spot is the problem,
                    // often a corner holding pieces the intake cannot reach. Work elsewhere.
                    if d.memory.avoid.is_some_and(|(_, until)| self.tick < until) {
                        d.memory.shun = Some((pos, self.tick.saturating_add(500)));
                    }
                    d.memory.avoid = previous_piece.map(|id| (id, self.tick.saturating_add(500)));
                }
            }
            d.anchor = pos.into()
        }
        if self.tick < d.recover {
            return back_out(
                d,
                profile.is_some(),
                self.seed as usize + i,
                pos,
                yaw,
                p.speed,
            );
        }
        if let Some(goal) = unpin {
            d.mode = "Back off".into();
            return steer(goal - pos, yaw, p.speed);
        }
        if let Some(goal) = shadow {
            d.mode = "Defend".into();
            let nav = d.grid.steer(self.tick, pos, goal - pos);
            let ahead = if p.drive == Drive::Swerve {
                d.grid.facing(nav)
            } else {
                nav
            };
            return steer(nav, ahead.y.atan2(ahead.x), p.speed);
        }
        // A bot shuttles only while its alliance cannot score (a stockpiling tactic) and once its
        // hopper is full; once it shuttles it lobs everything it holds.
        let landing = landing.filter(|_| !enabled && pays);
        if d.inventory.is_empty() || landing.is_none() {
            d.memory.shuttling = false;
        }
        let stockpile = r.bot.is_some()
            && !human
            && d.inventory.len() < p.capacity
            && (!enabled || fill)
            && !d.memory.shuttling;
        if let (Some(land), true) = (
            landing,
            r.bot.is_some() && !d.inventory.is_empty() && !stockpile,
        ) {
            d.memory.shuttling = true;
            d.mode = "Shuttle".into();
            let origin = b.translation() + b.rotation() * Vector::from(p.outlet);
            let drift = if turret { lead } else { Vector::zeros() };
            if let Some((aim, elevation, speed)) =
                ballistic(origin, land, drift, p.launch, p.elevation, true)
            {
                d.aim_angle = Some(elevation);
                d.aim_speed = Some(speed);
                let offset = profile.as_ref().and_then(|p| {
                    let key = driver::Attempt {
                        goal: None,
                        held: d.inventory.len(),
                    };
                    d.drive.aim(p, key, self.seed, i, self.tick)
                });
                let aim = offset.map_or(aim, |o| aim + o);
                if turret {
                    d.aim_yaw = Some(aim);
                    return Input {
                        fire: true,
                        ..Default::default()
                    };
                }
                let mut cmd = steer(Vector::zeros(), aim, p.speed);
                cmd.fire = angle(aim - yaw).abs() < 0.05 * tolerance && b.angvel().z.abs() < 0.35;
                return cmd;
            }
        }
        // Bot rules 2: the piece at the front of the hopper has nowhere left to go (every place
        // station for it is taken and no goal takes it), and it blocks the pieces behind it. The
        // bot puts it back on the floor a little way ahead, toward the middle of the field.
        if let (Some(&front), true) = (
            d.inventory.front(),
            self.season.engine_rules >= Some(2) && r.bot.is_some() && !human && r.can(Action::Fire),
        ) {
            if self.free_places(r.side, self.balls[front].kind) == Some(0) {
                let [l, w] = self.season.field;
                let middle = vector![l / 2., w / 2., 0.];
                let way = (middle - pos)
                    .try_normalize(0.001)
                    .unwrap_or_else(Vector::x);
                let land = pos + way * DUMP;
                let origin = b.translation() + b.rotation() * Vector::from(p.outlet);
                if let Some((aim, elevation, speed)) =
                    ballistic(origin, land, Vector::zeros(), p.launch, p.elevation, true)
                {
                    let d = &mut self.drivers[i];
                    d.mode = "Dump".into();
                    d.aim_angle = Some(elevation);
                    d.aim_speed = Some(speed);
                    let mut cmd = steer(Vector::zeros(), aim, p.speed);
                    cmd.fire = angle(aim - yaw).abs() < 0.2 && b.angvel().z.abs() < 0.35;
                    return cmd;
                }
            }
        }
        let d = &mut self.drivers[i];
        d.memory.emptying = enabled && !stockpile && !d.inventory.is_empty();
        'aim: {
            if !d.inventory.is_empty() && !stockpile && r.can(Action::Fire) {
                d.mode = if enabled || r.bot.is_none() {
                    "Aim"
                } else {
                    "Stage"
                }
                .into();
                let side = r.side;
                let vz = p.launch * p.elevation.sin();
                let lift =
                    |t: &Target| vz * vz - 19.62 * (t.center[2] - b.translation().z - p.outlet[2]);
                // Stand off where a speed-dialed shot is accurate, not at full-speed reach.
                let stand_off = |t: &Target| {
                    let reach = p.outlet[0]
                        + p.launch * p.elevation.cos() * (vz + lift(t).max(0.).sqrt()) / 9.81;
                    reach.min(p.outlet[0] + 2.6)
                };
                // For a profiled bot, a firing pose outside any declared bot_avoid zone: the
                // stand-off on the current bearing, or else the nearest free pose around the
                // target at the same range (Grid::approach). None when every pose is barred.
                // A free pose too close to a wall to turn toward the target (Grid::cramped) gives
                // way to the nearest one with room, when there is one: a robot pinned flat to a
                // wall cannot line up, so it would aim there until the phase ends.
                // Legacy bots keep the bearing stand-off (steering holds at the boundary), and
                // targets with authored approach headings keep their own pose search.
                let free_stand = |t: &Target| -> Option<Option<Vector<f32>>> {
                    profile.as_ref()?;
                    if t.approach.is_some() {
                        return None;
                    }
                    let delta = flat(t.center) - pos;
                    let range = stand_off(t);
                    let spot = flat(t.center)
                        - delta.try_normalize(0.001).unwrap_or_else(Vector::x) * range;
                    let barred = d.grid.barred_at(spot);
                    if !barred && !d.grid.cramped(spot) {
                        return None;
                    }
                    let bearing = delta.y.atan2(delta.x);
                    let roomy = d
                        .grid
                        .approach_where(flat(t.center), bearing, range, 0, |v| {
                            !d.grid.barred_at(v) && !d.grid.cramped(v)
                        });
                    if roomy.is_some() || !barred {
                        return roomy.map(Some);
                    }
                    Some(
                        d.grid
                            .approach(flat(t.center), bearing, range, 0)
                            .filter(|v| !d.grid.barred_at(*v)),
                    )
                };
                // Behind a goal near a wall the usual spot lies past the perimeter, where a bot
                // would push into the wall all match: once it has stalled, go round to the nearest
                // pose that fits.
                let off_field = |t: &Target| -> Option<Option<Vector<f32>>> {
                    if r.bot.is_none() || d.memory.retries == 0 {
                        return None;
                    }
                    let delta = flat(t.center) - pos;
                    let range = stand_off(t);
                    let spot = flat(t.center)
                        - delta.try_normalize(0.001).unwrap_or_else(Vector::x) * range;
                    let half = p.size[0].min(p.size[1]) / 2.;
                    (0..2)
                        .any(|k| !(half..=self.season.field[k] - half).contains(&spot[k]))
                        .then(|| {
                            let bearing = delta.y.atan2(delta.x);
                            d.grid.approach(flat(t.center), bearing, range, 0)
                        })
                };
                // The spot on the current bearing can lie in a block, or in a wall's shadow where the
                // robot does not fit. Driving at it only presses the robot into the block.
                let inside = |t: &Target| -> Option<Option<Vector<f32>>> {
                    let delta = flat(t.center) - pos;
                    let range = stand_off(t);
                    let spot = flat(t.center)
                        - delta.try_normalize(0.001).unwrap_or_else(Vector::x) * range;
                    (d.grid.smooth && !d.grid.clear(spot)).then(|| {
                        let bearing = delta.y.atan2(delta.x);
                        d.grid
                            .approach(flat(t.center), bearing, range, d.memory.retries)
                    })
                };
                let options: Vec<(usize, &Target)> = self
                    .season
                    .targets
                    .iter()
                    .enumerate()
                    .filter(|(j, t)| {
                        t.side == side
                        && !self.disabled.contains(&t.id)
                        && compatible(&t.piece_type)
                        // A profiled bot skips abandoned targets and ones it cannot reach.
                        && profile.as_ref().is_none_or(|_| {
                            !d.drive.banned(driver::Goal::Target(*j), self.tick)
                                && lift(t) >= 0.
                                && !matches!(free_stand(t), Some(None))
                        })
                    })
                    .collect();
                let cost = |t: &Target| {
                    let near = (flat(t.center) - pos).norm_squared();
                    match &crowding {
                        // Metres, plus up to 3 m per robot ahead scaled by congestion_awareness.
                        Some((c, others)) => {
                            near.sqrt()
                                + c * 3.
                                    * driver::traffic(
                                        others,
                                        i,
                                        pos,
                                        flat(t.center),
                                        stand_off(t) + driver::TRAFFIC,
                                    )
                        }
                        None => near,
                    }
                };
                let kept = profile
                    .as_ref()
                    .and_then(|p| match d.drive.kept(p, self.tick) {
                        Some(driver::Goal::Target(k)) => {
                            options.iter().find(|(j, _)| *j == k).copied()
                        }
                        _ => None,
                    });
                let Some((j, t)) = kept.or_else(|| {
                    options
                        .iter()
                        .copied()
                        .min_by(|(_, a), (_, b)| cost(a).total_cmp(&cost(b)))
                }) else {
                    if profile.is_some() {
                        // Nowhere to shoot: with room, collect more; full, wait near the nearest
                        // goal of this alliance so a reopened goal is close.
                        if r.can(Action::Intake) && d.inventory.len() < p.capacity {
                            break 'aim;
                        }
                        if let Some(t) = self
                            .season
                            .targets
                            .iter()
                            .filter(|t| {
                                t.side == side
                                    && compatible(&t.piece_type)
                                    && !matches!(free_stand(t), Some(None))
                            })
                            .min_by(|a, b| {
                                (flat(a.center) - pos)
                                    .norm_squared()
                                    .total_cmp(&(flat(b.center) - pos).norm_squared())
                            })
                        {
                            d.mode = "Stage".into();
                            let delta = flat(t.center) - pos;
                            let travel = match free_stand(t) {
                                Some(Some(spot)) => spot - pos,
                                _ => {
                                    delta.try_normalize(0.001).unwrap_or_else(Vector::x)
                                        * (delta.norm() - stand_off(t))
                                }
                            };
                            let nav = d.grid.steer(self.tick, pos, travel);
                            return steer(nav, delta.y.atan2(delta.x), p.speed);
                        }
                    }
                    return Input::default();
                };
                let delta = flat(t.center) - pos;
                let disc = lift(t);
                let range = stand_off(t);
                let distance = delta.norm();
                let offset = profile.as_ref().and_then(|p| {
                    let key = driver::Attempt {
                        goal: Some(driver::Goal::Target(j)),
                        held: d.inventory.len(),
                    };
                    d.drive.aim(p, key, self.seed, i, self.tick)
                });
                let heading = delta.y.atan2(delta.x);
                let heading = offset.map_or(heading, |o| heading + o);
                let travel = if let Some(headings) = &t.approach {
                    let h = headings[i % headings.len()];
                    let preferred = delta - vector![h.cos(), h.sin(), 0.] * range;
                    if r.bot.is_some() {
                        d.grid
                            .approach(flat(t.center), h, range, d.memory.retries)
                            .map_or(preferred, |v| v - pos)
                    } else {
                        preferred
                    }
                } else if let Some(Some(spot)) =
                    free_stand(t).or_else(|| off_field(t)).or_else(|| inside(t))
                {
                    spot - pos
                } else {
                    delta.try_normalize(0.001).unwrap_or_else(Vector::x) * (distance - range)
                };
                if profile.is_some() {
                    let error = angle(heading - yaw);
                    d.drive
                        .propose(driver::Goal::Target(j), driver::remaining(travel, error));
                    // Rules 2: waiting at the spot for a closed goal, or lining up on it, is
                    // not a stalled objective.
                    if (!enabled || travel.norm() < LINE_UP)
                        && profile.as_ref().and_then(|p| p.rules) >= Some(2)
                    {
                        d.drive.wait();
                    }
                }
                let nav = d.grid.steer(self.tick, pos, travel);
                let mut cmd = steer(
                    nav,
                    if p.drive == Drive::Differential && travel.norm() > 0.2 {
                        nav.y.atan2(nav.x)
                    } else {
                        heading
                    },
                    p.speed,
                );
                if turret && !human {
                    let origin = b.translation() + b.rotation() * Vector::from(p.outlet);
                    if let Some((aim, elevation, speed)) = ballistic(
                        origin,
                        Vector::from(t.center),
                        lead,
                        p.launch,
                        p.elevation,
                        false,
                    ) {
                        d.aim_angle = Some(elevation);
                        d.aim_speed = Some(speed);
                        d.aim_yaw = Some(offset.map_or(aim, |o| aim + o));
                        cmd.fire = enabled && !foul.get(j).is_some_and(|f| *f);
                        return cmd;
                    }
                }
                // risk scales every tolerance around the legacy thresholds (exactly them at 0.5).
                cmd.fire = travel.norm() < t.radius * 0.55 * tolerance
                    && disc >= 0.
                    && (distance - range).abs() < t.radius * 0.45 * tolerance
                    && angle(heading - yaw).abs() < 0.05 * tolerance
                    && b.linvel().norm() < 0.28 * tolerance
                    && self.active()[side];
                if cmd.fire {
                    let dz = t.center[2] - b.translation().z - p.outlet[2];
                    if let Some((elevation, speed)) = arc(
                        (distance - p.outlet[0]).max(0.01),
                        dz,
                        p.launch,
                        p.elevation,
                    ) {
                        self.drivers[i].aim_angle = Some(elevation);
                        self.drivers[i].aim_speed = Some(speed);
                    }
                }
                if human {
                    if cmd.fire {
                        self.drivers[i].mode = "Ready to fire".into();
                    }
                    cmd.fire &= input.fire;
                }
                return cmd;
            }
        }
        let d = &mut self.drivers[i];
        if !r.can(Action::Intake) || d.inventory.len() >= p.capacity {
            d.mode = "Hold".into();
            return Input::default();
        }
        let intake_yaw = match r.intake_edge() {
            Edge::Front => 0.,
            Edge::Rear => std::f32::consts::PI,
            Edge::Left => std::f32::consts::FRAC_PI_2,
            Edge::Right => -std::f32::consts::FRAC_PI_2,
        };
        d.mode = "Collect".into();
        if r.bot.is_some() {
            let (speed, sideways) = (p.speed, p.drive == Drive::Swerve);
            let Some((delta, face)) = self.collect(i, pos) else {
                if fill {
                    // Nothing it may collect after all: shoot what it holds.
                    self.drivers[i].memory.dry = self.tick + 200;
                }
                return Input::default();
            };
            let grid = &mut self.drivers[i].grid;
            let nav = grid.steer(self.tick, pos, delta);
            let ahead = if sideways { grid.facing(nav) } else { nav };
            let facing = face.unwrap_or_else(|| ahead.y.atan2(ahead.x));
            let mut cmd = steer(nav, facing - intake_yaw, speed);
            cmd.intake = true;
            return cmd;
        }
        let Some(delta) = self
            .balls
            .iter()
            .filter_map(|ball| {
                if !r.accepts(&self.season, ball.kind) || ball.owner.is_some_and(|o| o != r.side) {
                    return None;
                }
                if let Life::Free(id) = ball.life {
                    Some(flat((*self.world.bodies[id].translation()).into()) - pos)
                } else {
                    None
                }
            })
            .min_by(|a, b| a.norm_squared().total_cmp(&b.norm_squared()))
        else {
            return Input::default();
        };
        let nav = d.grid.steer(self.tick, pos, delta);
        let mut cmd = steer(nav, nav.y.atan2(nav.x) - intake_yaw, p.speed);
        cmd.intake = true;
        cmd
    }
    // Only the nearest compatible goal may reroute the front piece.
    fn shuttle(&self, i: usize) -> Option<Vector<f32>> {
        let r = &self.season.robots[i];
        if !r.can(Action::Fire) {
            return None;
        }
        let d = &self.drivers[i];
        let kind = self.balls[*d.inventory.front()?].kind;
        let pos = self.world.bodies[d.body].translation();
        let goal = self
            .season
            .targets
            .iter()
            .filter(|t| {
                t.side == r.side
                    && !self.disabled.contains(&t.id)
                    && self.season.piece_index(t.piece_type.as_deref()) == Some(kind)
            })
            .min_by(|a, b| {
                (flat(a.center) - pos)
                    .norm_squared()
                    .total_cmp(&(flat(b.center) - pos).norm_squared())
            })?;
        let policy = goal.shuttle.as_ref()?;
        let [l, w] = self.season.field;
        let (wall, dir) = if r.side == 0 { (0., 1.) } else { (l, -1.) };
        let distance = (goal.center[0] - wall) * dir;
        let edge = 1.0_f32.min(w / 2.);
        // Never lob through the goal: a landing in line with it moves sideways clear of it.
        let clear = goal.radius + 0.6;
        let off = pos.y - goal.center[1];
        let y = if off.abs() < clear {
            goal.center[1] + clear.copysign(off)
        } else {
            pos.y
        };
        ((pos.x - wall) * dir > distance + policy.margin).then(|| {
            vector![
                wall + dir * distance * policy.landing_fraction,
                y.clamp(edge, w - edge),
                0.
            ]
        })
    }
    fn actuate(&mut self, i: usize, cmd: Input) {
        // Engine rules 2: a bot's intake leaves a piece type that has nowhere left to score,
        // except a piece within this distance of an outlet, which it takes out of the way.
        let (closed, outlets): (Vec<Option<f32>>, Vec<[f32; 2]>) = if self.season.engine_rules
            >= Some(2)
            && self.season.robots[i].bot.is_some()
            && self.human != Some(i)
            && cmd.intake
        {
            let side = self.season.robots[i].side;
            let closed = (0..self.season.pieces().count())
                .map(|kind| {
                    (self.free_places(side, kind) == Some(0)).then(|| self.outlet_room(kind))
                })
                .collect();
            (closed, self.wanted_outlets(side))
        } else {
            (vec![], vec![])
        };
        let ready = self.transfer_remaining(&self.drivers[i]) == 0;
        let d = &mut self.drivers[i];
        let r = &self.season.robots[i];
        let side = r.side;
        let p = &r.profile;
        let rel = r.reliability.as_ref();
        self.world.drive(
            d.body,
            p,
            vector![cmd.x, cmd.y, 0.] * p.speed,
            cmd.turn.clamp(-1., 1.) * p.yaw_rate,
        );
        let b = &self.world.bodies[d.body];
        // A shooter with motors releases once its wheel is at speed, and the piece leaves at the
        // speed the wheel has.
        let wheel = self.world.rig(d.body).filter(|x| x.has_shooter());
        // A shooter with spin-up releases only once it has been commanded long enough.
        let spun = !(cmd.fire && r.can(Action::Fire))
            || match wheel {
                Some(rig) => rig.ready(),
                None => d
                    .spin
                    .command(self.tick, r.equipment.as_ref().and_then(|e| e.spinup_ticks)),
            };
        if ready
            && spun
            && r.can(Action::Fire)
            && cmd.fire
            && self.tick >= d.fire
            && !d.inventory.is_empty()
        {
            // One shot attempt: a tick on which the feed would release. A jam releases
            // nothing, keeps the piece and blocks every lane until it clears.
            if let Some(block) = rel.and_then(|x| d.mech.jam(x, self.seed, i)) {
                d.fire = self.tick + block;
                d.mech.jam_until = d.fire;
                let piece = d.inventory.front().copied();
                self.log("Feed jam".into(), Some(i), piece, side, 0);
                return;
            }
            let lanes = p.lanes.unwrap_or(1);
            let from = *b.position();
            let (at, turn) = (*b.translation(), *b.rotation());
            let aim = d.aim_yaw.map_or(turn, |yaw| {
                rapier3d::na::UnitQuaternion::from_axis_angle(&Vector::z_axis(), yaw)
            });
            let base = d.aim_angle.unwrap_or(p.elevation);
            let mut released = Vec::new();
            // With a drawn handoff delay the pieces of one same-tick burst (fire_ticks < lanes)
            // can become ready at different ticks, so each one waits for its own handoff. A
            // robot without `transfer_delay` keeps the legacy burst, which checks only the
            // first piece (pinned multi-lane ledgers depend on it).
            let own_handoff = rel.is_some_and(|x| x.transfer_delay.is_some());
            // Lanes take turns across each interval: a steady stream at the same rate, not
            // a shotgun volley. Integer ticks split the interval (25 over 3 lanes: 8, 8, 9).
            while let Some(&id) = d.inventory.front() {
                if own_handoff
                    && !released.is_empty()
                    && matches!(self.balls[id].life, Life::Held(at) if at > self.tick)
                {
                    // `d.fire` is this tick (the previous lane's gap was 0), so the piece
                    // leaves on the tick its handoff ends, from the next lane in turn.
                    break;
                }
                d.inventory.pop_front();
                let lane = d.shot % lanes;
                d.shot = d.shot.wrapping_add(1);
                let kind = self.balls[id].kind;
                // Lanes sit side by side across the outlet, centered on it.
                let spacing = 2.1 * self.season.piece_at(kind).radius;
                let offset = (lane as f32 - (lanes - 1) as f32 / 2.) * spacing;
                let outlet = Vector::from(p.outlet) + vector![0., offset, 0.];
                let origin = at + turn * outlet;
                let drift = outlet_velocity(&self.world.bodies[d.body], r, outlet);
                let mut elevation = base;
                if let Some(e) = &r.equipment {
                    let seed = self.seed
                        ^ self.tick.wrapping_mul(2654435761)
                        ^ (id as u32).wrapping_mul(2246822519);
                    let noise = seed.wrapping_mul(3266489917) as f32 / u32::MAX as f32;
                    elevation += (noise * 2. - 1.) * e.elevation_spread;
                }
                // Same-tick lanes share a flywheel. Each piece sees the speed left
                // by the preceding piece, even when their masses differ.
                let mass = self.season.piece_at(kind).mass;
                let rig = self.world.rig_mut(d.body);
                let launch = rig
                    .as_ref()
                    .and_then(|x| x.shot_speed(mass))
                    .unwrap_or_else(|| d.aim_speed.unwrap_or(p.launch));
                // Shot-to-shot scatter of the exit speed and the horizontal direction.
                let (speed, swing) =
                    rel.map_or((launch, 0.), |x| d.mech.scatter(x, self.seed, i, launch));
                let speed = rig.map_or(speed, |x| x.fired(mass, speed));
                let mut exit = aim * vector![speed * elevation.cos(), 0., speed * elevation.sin()];
                if swing != 0. {
                    exit = rapier3d::na::UnitQuaternion::from_axis_angle(&Vector::z_axis(), swing)
                        * exit;
                }
                let velocity = drift + exit;
                let piece = self.season.piece_at(kind);
                let body = self.world.ball(piece, origin.into(), velocity.into());
                // A spherical piece rolls along the stationary upper hood. Its top
                // contact has zero tangential velocity relative to the shooter.
                if piece.shape.is_none()
                    && piece.tube.is_none()
                    && crate::power::Power::of(r)
                        .and_then(|p| p.shooter.as_ref())
                        .is_some_and(|s| !s.both_sides)
                {
                    let axis =
                        rapier3d::na::UnitQuaternion::from_axis_angle(&Vector::z_axis(), swing)
                            * (aim * -Vector::y());
                    self.world.bodies[body].set_angvel(axis * (speed / piece.radius), true);
                }
                self.balls[id] = Ball {
                    kind,
                    last: Some(i),
                    life: Life::Free(body),
                    previous: origin.into(),
                    release: Some(from),
                    fresh: false,
                    owner: None,
                    handlers: self.balls[id].handlers,
                };
                released.push(id);
                let gap = ((lane + 1) * p.fire_ticks) / lanes - (lane * p.fire_ticks) / lanes;
                d.fire = self.tick + gap;
                if gap > 0 {
                    break;
                }
            }
            for id in released {
                self.log("Release".into(), Some(i), Some(id), side, 0);
                self.dispatch(Trigger::Release, side, Some(i), Some(id), None);
            }
            return;
        }
        if r.can(Action::Intake)
            && cmd.intake
            && self.tick >= d.pickup
            && d.inventory.len() < p.capacity
        {
            let batch = p.pickup_batch.unwrap_or(1) as usize;
            let (at, turn) = (*b.translation(), *b.rotation());
            let moving = parts::intake_out(r, self.world.parts(d.body));
            // Each piece the intake reaches for is one attempt, in piece order, and takes one
            // place of the batch whether or not it is acquired.
            let mut tried = Vec::new();
            let mut missed = false;
            for (id, ball) in self.balls.iter_mut().enumerate() {
                let Life::Free(handle) = ball.life else {
                    continue;
                };
                if !r.accepts(&self.season, ball.kind) || ball.owner.is_some_and(|o| o != side) {
                    continue;
                }
                if let Some(room) = closed.get(ball.kind).copied().flatten() {
                    let v = self.world.bodies[handle].translation();
                    if !(outlets.iter()).any(|k| (k[0] - v.x).hypot(k[1] - v.y) < room) {
                        continue;
                    }
                }
                // Where catching a piece a goal just released is a foul, a bot lets it land.
                if ball.fresh
                    && r.bot.is_some()
                    && self.human != Some(i)
                    && (self.season.rules.iter().flatten()).any(|x| x.on == Trigger::Catch)
                {
                    continue;
                }
                let piece = self.season.piece_at(ball.kind);
                let v = turn.inverse() * (self.world.bodies[handle].translation() - at);
                // A raised intake must not recapture a launch on its way out.
                if ball.last == Some(i)
                    && self.world.bodies[handle].linvel().z > 0.
                    && v.z > p.size[2] / 2.
                {
                    continue;
                }
                if view::at_intake(r, piece, v, moving) {
                    let success = rel.and_then(|x| x.intake_success);
                    if d.mech.succeeds(success, self.seed, random::INTAKE, i) {
                        self.world.remove(handle);
                        let handoff = d.mech.delay(
                            rel.and_then(|x| x.transfer_delay.as_ref()),
                            self.seed,
                            random::TRANSFER,
                            i,
                        );
                        ball.life = Life::Held(
                            self.tick
                                + r.equipment.as_ref().map_or(0, |e| e.transfer_ticks)
                                + handoff,
                        );
                        d.inventory.push_back(id);
                        ball.owner = None;
                        ball.handlers |= 1 << i;
                        if !missed {
                            d.pickup = self.tick + p.pickup_ticks;
                        }
                        tried.push((id, true));
                    } else {
                        // The piece stays a free body, pushed off the intake edge.
                        let normal = match r.intake_edge() {
                            Edge::Front => Vector::x(),
                            Edge::Rear => -Vector::x(),
                            Edge::Left => Vector::y(),
                            Edge::Right => -Vector::y(),
                        };
                        let away = turn * normal;
                        if let Some(dir) = vector![away.x, away.y, 0.].try_normalize(0.001) {
                            let body = &mut self.world.bodies[handle];
                            body.apply_impulse(dir * (reliability::NUDGE * body.mass()), true);
                        }
                        missed = true;
                        d.pickup = self.tick
                            + p.pickup_ticks
                            + rel.and_then(|x| x.intake_retry_ticks).unwrap_or(0)
                            + reliability::recovery(r);
                        tried.push((id, false));
                    }
                    if tried.len() >= batch || d.inventory.len() >= p.capacity {
                        break;
                    }
                }
            }
            for (id, picked) in tried {
                if picked {
                    self.log("Pickup".into(), Some(i), Some(id), side, 0);
                    self.dispatch(Trigger::Pickup, side, Some(i), Some(id), None);
                    if std::mem::take(&mut self.balls[id].fresh) {
                        self.dispatch(Trigger::Catch, side, Some(i), Some(id), None);
                    }
                } else {
                    self.log("Intake miss".into(), Some(i), Some(id), side, 0);
                }
            }
        }
    }
    fn route_progress(&mut self, i: usize, before: usize) {
        let d = &mut self.drivers[i];
        let r = &self.season.robots[i];
        let Some(w) = r.route.get(d.waypoint) else {
            return;
        };
        d.acted |= match w.action {
            Action::Idle => true,
            Action::Intake => d.inventory.len() > before,
            Action::Fire | Action::Place => d.inventory.len() < before,
            Action::Climb => d.task.is_some_and(|(_, _, ok)| ok),
        };
        if d.arrived.is_some_and(|start| self.tick - start >= w.wait) {
            if !d.acted {
                d.auto.missed += 1
            }
            d.acted = false;
            d.waypoint += 1;
            d.arrived = None;
            d.best = f32::INFINITY;
            d.progress = self.tick;
            if d.waypoint == r.route.len() {
                d.auto.completed = Some(self.tick + 1)
            }
        }
    }
    fn grace_until(&self, t: &Target) -> u32 {
        if self.disabled.contains(&t.id) {
            return 0;
        }
        self.deactivated[t.side].map_or(0, |at| at + t.grace_ticks.unwrap_or_default())
    }
    fn eligible_entry(&self, t: &Target) -> bool {
        !self.disabled.contains(&t.id)
            && (self.active()[t.side] || self.tick <= self.grace_until(t))
    }
    fn assess_entry(&mut self, i: usize, j: usize) {
        let t = &self.season.targets[j];
        let side = t.side;
        let credit = self.eligible_entry(t);
        let robot = self.balls[i].last;
        self.balls[i].life = if t.return_to.is_some() || t.outlets.is_some() {
            Life::Queued(self.tick + t.delay, j)
        } else {
            Life::Retired
        };
        if credit {
            self.entries[side] += 1;
            if self.season.phases[self.phase].count_entries {
                self.count[side] += 1;
            }
        }
        self.log(
            format!("Entry {}", t.id),
            robot,
            Some(i),
            side,
            if credit { t.points } else { 0 },
        );
        self.dispatch(Trigger::Entry, side, robot, Some(i), Some(j));
    }
    /// Engine rules 2 with soft pieces: a piece squashed past the `max_squash` it declares is
    /// logged as `Crushed ID` once per squeeze, with the robot that last held it. Nothing else
    /// changes: the piece stays in play. The squash is one minus the smallest stretch of the
    /// piece's deformation, the share by which its thinnest direction has closed up.
    fn note_crushed(&mut self) {
        if self.season.engine_rules < Some(2) || self.season.soft_pieces != Some(true) {
            return;
        }
        let mut now = vec![];
        let mut fresh = vec![];
        for (handle, m) in self.world.deformed() {
            let Some(k) =
                (self.balls.iter()).position(|b| matches!(b.life, Life::Free(o) if o == handle))
            else {
                continue;
            };
            let piece = self.season.piece_at(self.balls[k].kind);
            let Some(most) = piece.soft.as_ref().and_then(|s| s.max_squash) else {
                continue;
            };
            let stretch = rapier3d::na::Matrix3::from_row_slice(&m)
                .singular_values()
                .min();
            if 1. - stretch > most {
                now.push(k);
                if !self.crushed.contains(&k) {
                    fresh.push((k, piece.id.clone(), self.balls[k].last));
                }
            }
        }
        self.crushed = now;
        for (k, id, last) in fresh {
            let side = last.map_or(0, |i| self.season.robots[i].side);
            self.log(format!("Crushed {id}"), last, Some(k), side, 0);
        }
    }
    pub fn step(&mut self, input: Input) {
        if self.done() {
            return;
        }
        if self.tick == 0 {
            self.boundary(Trigger::PhaseStart)
        }
        self.feed();
        // A button nobody took over is pressed as soon as a press would do something.
        for k in 0..self.manual.len() {
            if !self.manual[k] && self.button_ready(k) {
                self.push_button(k);
            }
        }
        let input = if [input.x, input.y, input.turn]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1.)
        {
            input
        } else {
            Input::default()
        };
        for i in 0..self.drivers.len() {
            self.load_drivetrain(i);
            if let Some(n) = (self.season.robots[i].reliability.as_ref())
                .and_then(|e| e.aim_latency_ticks)
                .filter(|n| *n > 0)
            {
                let d = &mut self.drivers[i];
                let r = &self.season.robots[i];
                let v = outlet_velocity(&self.world.bodies[d.body], r, r.profile.outlet.into());
                d.past.push_back(v);
                while d.past.len() > n as usize + 1 {
                    d.past.pop_front();
                }
            }
            let before = self.drivers[i].inventory.len();
            self.drivers[i].placing = self.human == Some(i) && input.place;
            self.put_down_stuck(i);
            let mut cmd = self.control(i, input);
            let d = &self.drivers[i];
            if self.profile(i).is_some() {
                self.separate(i, &mut cmd);
            } else if (d.mode == "Collect"
                || d.mode == "Aim"
                || (d.memory.approach.is_some() && !cmd.place))
                && !cmd.fire
            {
                let pos = self.world.bodies[d.body].translation();
                for (j, other) in self.drivers.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let diff = pos - self.world.bodies[other.body].translation();
                    let dist = diff.xy().norm();
                    if dist < 1.05 && dist > 0.01 && diff.x * cmd.x + diff.y * cmd.y < 0. {
                        let f = (1.05 - dist) / dist;
                        let [x, y] = driver::swerve([cmd.x, cmd.y], [diff.x, diff.y]);
                        cmd.x += f * x;
                        cmd.y += f * y;
                    }
                }
            }
            if let Some(away) = self.make_way(i) {
                cmd = Input {
                    x: away.x,
                    y: away.y,
                    ..Default::default()
                };
            }
            // Whatever chose the command, a bot does not drive itself into a declared zone.
            // An authored route is the author's choice and is left alone.
            if self.season.robots[i].bot.is_some()
                && self.human != Some(i)
                && self.drivers[i].mode != "Route"
            {
                let d = &self.drivers[i];
                let here = flat((*self.world.bodies[d.body].translation()).into());
                let kept = d.grid.keep_out(here, vector![cmd.x, cmd.y, 0.]);
                (cmd.x, cmd.y) = (kept.x, kept.y);
            }
            self.stow_for_travel(i, &mut cmd);
            self.load_power(i, &cmd);
            self.move_parts(i, &cmd);
            if self.season.phases[self.phase].control == Control::Coast {
                if self.drivers[i].task.is_some_and(|(_, _, latched)| latched) {
                    self.station(i, Input::default());
                } else {
                    self.coast(i);
                }
            } else if !self.station(i, cmd) {
                self.actuate(i, cmd)
            }
            self.slow_mechanisms(i);
            if self.drivers[i].mode == "Route" {
                self.route_progress(i, before)
            }
        }
        // Measure net travel across the full Rapier step. An impulse-supported
        // body can end a solver substep with nonzero velocity while stationary.
        let rest = self.season.phases[self.phase]
            .assess_at_rest
            .as_ref()
            .filter(|_| !self.sandbox && !self.assessed)
            .map(|policy| {
                (
                    policy.clone(),
                    self.drivers
                        .iter()
                        .map(|d| *self.world.bodies[d.body].position())
                        .collect::<Vec<_>>(),
                )
            });
        let sliding = |w: &Physics| w.slides().filter(|(_, at, goal)| at != goal).count();
        let before = sliding(&self.world);
        self.world.step();
        self.tick += 1;
        self.note_crushed();
        if sliding(&self.world) != before {
            self.survey();
        }
        self.run_transitions();
        self.observe_robots();
        let active = self.active();
        for i in 0..self.balls.len() {
            let ball = &mut self.balls[i];
            match ball.life {
                Life::Processing(at, j) if self.tick >= at => self.assess_entry(i, j),
                Life::Queued(at, j) if at <= self.tick => {
                    let t = &self.season.targets[j];
                    let (pos, velocity) = if let Some(exits) = &t.outlets {
                        let mix = (self.seed
                            ^ (i as u32).wrapping_mul(2654435761)
                            ^ at.wrapping_mul(2246822519))
                        .wrapping_mul(3266489917);
                        let start = ((mix as u64 * exits.len() as u64) >> 32) as usize;
                        let index = (start + ((self.tick - at) / 10) as usize) % exits.len();
                        let e = &exits[index];
                        (e.position, e.velocity)
                    } else {
                        (t.return_to.unwrap(), t.return_velocity.unwrap_or([0.; 3]))
                    };
                    let side = t.side;
                    let piece = self.season.piece_at(ball.kind);
                    if let Some(pos) = self.world.release_spot(pos, piece.extent()) {
                        ball.life = Life::Free(self.world.ball(piece, pos, velocity));
                        ball.previous = pos;
                        ball.last = None;
                        ball.release = None;
                        ball.fresh = true;
                        ball.handlers = 0;
                        self.log("Return".into(), None, Some(i), side, 0)
                    }
                }
                Life::Free(id) => {
                    ball.fresh = ball.fresh && !self.world.touched(id);
                    let pos = (*self.world.bodies[id].translation()).into();
                    let old = std::mem::replace(&mut ball.previous, pos);
                    if let Some((target, t)) =
                        self.season.targets.iter().enumerate().find(|(_, t)| {
                            self.season.piece_index(t.piece_type.as_deref()) == Some(ball.kind)
                                && crossed(old, pos, t)
                        })
                    {
                        self.world.remove(id);
                        let ticks = t.sensor_ticks.unwrap_or_default();
                        if ticks == 0 {
                            self.assess_entry(i, target);
                        } else {
                            ball.life = Life::Processing(self.tick + ticks, target);
                            let last = ball.last;
                            self.log(format!("Cross {}", t.id), last, Some(i), t.side, 0);
                        }
                    } else if pos[2] < -2. {
                        self.world.remove(id);
                        ball.life = Life::Retired;
                        let last = ball.last;
                        self.log("Out".into(), last, Some(i), 0, 0)
                    }
                }
                _ => {}
            }
        }
        // Early assessment freezes only station credit. Sensors and the phase
        // clock continue normally until the scheduled boundary.
        if let Some((policy, before)) = rest {
            let still = self.drivers.iter().zip(before).all(|(d, prior)| {
                let current = self.world.bodies[d.body].position();
                (current.translation.vector - prior.translation.vector).norm()
                    <= policy.linear_mps * crate::DT
                    && current.rotation.angle_to(&prior.rotation)
                        <= policy.angular_rad_s * crate::DT
            });
            self.resting_ticks = if still { self.resting_ticks + 1 } else { 0 };
            if self.resting_ticks >= policy.ticks {
                self.assess_latches();
                self.assessed = true;
            }
        }
        self.intervals();
        if self.tick == self.end {
            if self.season.phases[self.phase].control == Control::Auto {
                for (d, r) in self.drivers.iter_mut().zip(&self.season.robots) {
                    d.auto.timeout = d.waypoint < r.route.len();
                    d.arrived = None;
                }
            }
            self.hang();
            if !self.assessed {
                self.assess_latches();
            }
            if self
                .season
                .rules
                .iter()
                .flatten()
                .any(|r| r.on == Trigger::RobotPhaseEnd)
            {
                for i in 0..self.drivers.len() {
                    self.dispatch(
                        Trigger::RobotPhaseEnd,
                        self.season.robots[i].side,
                        Some(i),
                        None,
                        None,
                    );
                }
            }
            self.boundary(Trigger::PhaseEnd);
            if self.done() {
                self.boundary(Trigger::Finish)
            }
        }
        if self.tick == self.end && !self.done() {
            for d in &mut self.drivers {
                d.memory = Default::default();
                d.task = d.task.filter(|&(j, _, latched)| {
                    latched
                        && self.season.stations.as_ref().unwrap()[j]
                            .assessment
                            .as_ref()
                            .is_some_and(|a| a.phase != self.season.phases[self.phase].id)
                });
            }
            self.phase += 1;
            self.started = self.tick;
            self.resting_ticks = 0;
            self.assessed = false;
            let next = self.active();
            for side in 0..2 {
                if next[side] != active[side] {
                    self.deactivated[side] = (!next[side]).then_some(self.tick);
                }
            }
            self.end += self.season.phases[self.phase].ticks;
            self.boundary(Trigger::PhaseStart);
        }
    }
}

/// Elevation and exit speed reaching `dist` across and `dz` up with at most `max_speed`.
/// Like a real hooded shooter, it keeps the hood angle and dials speed down, which scatters far
/// less than a full-speed lob, as long as the ball still drops in at 15° or steeper. Otherwise
/// the full-speed arc, flatter one first under the same condition. None when out of reach.
fn arc(dist: f32, dz: f32, max_speed: f32, hood: f32) -> Option<(f32, f32)> {
    let steep = |elevation: f32, speed: f32| {
        let (vx, vz) = (speed * elevation.cos(), speed * elevation.sin());
        9.81 * dist / vx - vz >= 0.268 * vx
    };
    // Close in, tilt steeper from the hood angle until the ball comes down into the goal.
    for k in 0..=16 {
        let elevation = hood + (1.45 - hood).max(0.) * k as f32 / 16.;
        let rise = dist * elevation.tan() - dz;
        if rise <= 0. {
            continue;
        }
        let speed = (9.81 * dist * dist / (2. * elevation.cos().powi(2) * rise)).sqrt();
        if speed <= max_speed && steep(elevation, speed) {
            return Some((elevation, speed));
        }
    }
    let s2 = max_speed * max_speed;
    let disc = s2 * s2 - 9.81 * (9.81 * dist * dist + 2. * dz * s2);
    if disc < 0. {
        return None;
    }
    let low = (s2 - disc.sqrt()).atan2(9.81 * dist);
    Some(if steep(low, max_speed) {
        (low, max_speed)
    } else {
        ((s2 + disc.sqrt()).atan2(9.81 * dist), max_speed)
    })
}
/// World yaw, elevation and exit speed that carry a launch from `origin` to `aim`, leading for
/// the shooter's horizontal `drift`. Out of reach returns None, or with `lob` the full-speed
/// 45° maximum-range shot so a shuttle still travels as far as it can.
fn ballistic(
    origin: Vector<f32>,
    aim: Vector<f32>,
    drift: Vector<f32>,
    max_speed: f32,
    hood: f32,
    lob: bool,
) -> Option<(f32, f32, f32)> {
    let drift = vector![drift.x, drift.y, 0.];
    // Solve for flight time; flight time swings with distance, so damp each step to converge.
    let mut flight = 0.;
    let mut out = None;
    for _ in 0..24 {
        let lead = aim - origin - drift * flight;
        let dist = lead.xy().norm().max(0.01);
        let (elevation, speed) = if let Some(shot) = arc(dist, lead.z, max_speed, hood) {
            shot
        } else if lob {
            (std::f32::consts::FRAC_PI_4, max_speed)
        } else {
            return None;
        };
        out = Some((lead.y.atan2(lead.x), elevation, speed));
        flight = 0.5 * (flight + dist / (speed * elevation.cos()).max(0.1));
    }
    out
}

#[cfg(test)]
mod stand_off_tests {
    #[test]
    fn powered_outlet_inherits_translation_and_rotation() {
        use super::*;
        let mut season: Season =
            serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let r = &mut season.robots[0];
        let b = RigidBodyBuilder::dynamic()
            .linvel(vector![1., 0., 0.])
            .angvel(vector![0., 4., 2.])
            .build();
        let outlet = vector![0.25, 0., 0.5];
        assert_eq!(outlet_velocity(&b, r, outlet), *b.linvel());
        r.power = Some(crate::power::Power::typical(r, None));
        assert_eq!(outlet_velocity(&b, r, outlet), vector![3., 0.5, -1.]);
    }

    #[test]
    fn a_short_arm_stands_inside_its_reach() {
        // 0.875 m robot: the bumper stand-off (0.5775 m) is past a 0.552 m arm.
        assert!(super::stand_off(0.875, 0.552) < 0.552);
        // A long arm keeps the bumper stand-off.
        assert_eq!(super::stand_off(0.875, 1.0), 0.875 / 2. + 0.14);
    }
}

/// The block ids a robot resting on these blocks is `OnBlock`: a part answers to its own id and
/// to its owner's.
fn resting_on(season: &Season, blocks: impl IntoIterator<Item = usize>) -> Vec<&str> {
    blocks
        .into_iter()
        .flat_map(|k| {
            let b = &season.blocks[k];
            std::iter::once(b.id.as_str()).chain(b.part_of.as_deref())
        })
        .collect()
}

#[cfg(test)]
mod resting_tests {
    use super::*;
    #[test]
    fn a_robot_on_a_part_is_on_the_part_and_on_its_owner() {
        let mut s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
        let block = |v| serde_json::from_value::<Block>(v).unwrap();
        s.blocks.extend([
            block(
                serde_json::json!({"id": "deck", "center": [5., 3.5, 0.3], "size": [2., 1., 0.04],
                "pitch": 0., "hinge": {"limit": 0.2, "mass": 10.}}),
            ),
            block(
                serde_json::json!({"id": "step", "center": [5., 3.5, 0.35], "size": [1., 1., 0.04],
                "pitch": 0., "part_of": "deck"}),
            ),
        ]);
        s.validate().unwrap();
        let n = s.blocks.len();
        assert_eq!(resting_on(&s, [n - 1]), ["step", "deck"]);
        assert_eq!(resting_on(&s, [n - 2]), ["deck"]);
    }
}

/// How long a bot carrying a piece may stand still short of its station before it backs out.
const JAM_TICKS: u32 = 160;
/// How far ahead a bot puts down a piece it has nowhere to score, m: clear of its own bumper
/// and intake. A choice, not a measurement.
const DUMP: f32 = 1.5;
/// Within this distance of its shooting spot a bot is lining up, not travelling, m: about one
/// chassis length. A choice, not a measurement.
const LINE_UP: f32 = 0.75;
/// Backing out of a stall: reverse and swing aside for a moment, keeping the objective (and its
/// abandon clock). Backing out is a controller move too: it does not wiggle into a barred zone.
fn back_out(
    d: &mut Driver,
    profiled: bool,
    parity: usize,
    pos: Vector<f32>,
    yaw: f32,
    top: f32,
) -> Input {
    d.mode = "Recover".into();
    if profiled {
        d.drive.next = None;
    }
    let sign = if parity.is_multiple_of(2) { 1. } else { -1. };
    let back = vector![
        -0.4 * yaw.cos() - sign * 0.35 * yaw.sin(),
        -0.4 * yaw.sin() + sign * 0.35 * yaw.cos(),
        0.
    ];
    let blocked = d.grid.crosses_bar(pos, back);
    // Not into the next wall either: a robot with motors of its own is fast after half a second.
    let back = match back.try_normalize(1e-3) {
        Some(way) if d.grid.smooth => back.cap_magnitude(d.grid.pace(pos, way) / top),
        _ => back,
    };
    Input {
        x: if blocked { 0. } else { back.x },
        y: if blocked { 0. } else { back.y },
        turn: sign * 0.4,
        ..Default::default()
    }
}
