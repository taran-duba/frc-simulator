//! Optional bot policy. Decisions use current observations and the same input path as drivers.
use super::*;
use std::collections::HashMap;

/// How far from a repeated stall a bot looks for its next piece (m).
const SHUN_RADIUS: f32 = 1.5;

#[derive(Default)]
pub(super) struct Memory {
    pub until: u32,
    pub check_at: u32,
    pub command: Input,
    pub piece: Option<usize>,
    pub approach: Option<Vector<f32>>,
    pub avoid: Option<(usize, u32)>,
    /// The piece being chased and the stall checks (160 ticks apart) it has lasted.
    pub chase: Option<(usize, u32)>,
    /// A place to collect nothing near until the tick: the bot stalled there repeatedly.
    pub shun: Option<(Vector<f32>, u32)>,
    pub retries: usize,
    /// Carrying a piece to station `.0`: where it stood at the last jam check, and when.
    pub jam: Option<(usize, Vector<f32>, u32)>,
    /// The Park station it has already backed out and gone round for, once.
    pub park_round: Option<usize>,
    /// No topping up before this tick: the last look for another piece found none.
    pub dry: u32,
    /// Shooting what it holds: no topping up until the hopper is empty.
    pub emptying: bool,
    /// Lobbing what it holds toward a declared shuttle landing: no collecting until it is empty.
    pub shuttling: bool,
}

impl Game {
    /// Ticks left in the current phase and the ones straight after it for which `open` holds.
    fn window(&self, open: impl Fn(usize) -> bool) -> u32 {
        if !open(self.phase) {
            return 0;
        }
        let later = (self.phase + 1..self.season.phases.len())
            .take_while(|&k| open(k))
            .map(|k| self.season.phases[k].ticks);
        later.fold(self.end.saturating_sub(self.tick), u32::saturating_add)
    }
    /// Whether a pacing bot holding pieces should collect more before it shoots: its hopper is
    /// not full, a piece is left, and the goal stays open long enough to fetch it, drive back
    /// and empty what it would then hold. A turret fills too, then shoots on the move.
    pub(super) fn tops_up(&self, i: usize) -> bool {
        let r = &self.season.robots[i];
        let (d, p) = (&self.drivers[i], &r.profile);
        let held = d.inventory.len();
        if !self.paces(i)
            || held == 0
            || held >= p.capacity
            || self.tick < d.memory.dry
            || d.memory.emptying
            || !r.can(Action::Intake)
        {
            return false;
        }
        let pos = flat((*self.world.bodies[d.body].translation()).into());
        let nearest = |points: &mut dyn Iterator<Item = Vector<f32>>| {
            points.map(|v| (v - pos).norm()).min_by(f32::total_cmp)
        };
        let goal = nearest(
            &mut self
                .season
                .targets
                .iter()
                .filter(|t| t.side == r.side && !self.disabled.contains(&t.id))
                .map(|t| flat(t.center)),
        );
        let piece = nearest(&mut self.balls.iter().filter_map(|ball| match ball.life {
            Life::Free(id)
                if r.accepts(&self.season, ball.kind) && ball.owner.is_none_or(|o| o == r.side) =>
            {
                Some(flat((*self.world.bodies[id].translation()).into()))
            }
            _ => None,
        }));
        let (Some(goal), Some(piece)) = (goal, piece) else {
            return false;
        };
        let open = self.window(|k| {
            let phase = &self.season.phases[k];
            phase.control != Control::Coast && self.active_in(k)[r.side]
        });
        // Half again the straight-line drive to the piece and from there to the goal (at most
        // piece + goal), the time to fire one more than it holds across its lanes, and 2 s.
        let speed = p.speed * r.bot.as_ref().map_or(1., |b| b.speed_scale);
        let lanes = p.lanes.unwrap_or(1).max(1);
        let empty = ((held as u32 + 1) * p.fire_ticks).div_ceil(lanes);
        let need = 150. * (piece + goal) / speed + empty as f32 + 200.;
        open as f32 > need
    }
    /// Whether lobbing its hopper toward a declared shuttle landing pays for bot `i`: its
    /// alliance stays unable to score long enough to lob what it holds and refill the hopper
    /// (twice the intake time for a full hopper, for the driving between pieces).
    pub(super) fn shuttle_pays(&self, i: usize) -> bool {
        let r = &self.season.robots[i];
        let p = &r.profile;
        let closed = self.window(|k| {
            self.season.phases[k].control != Control::Coast && !self.active_in(k)[r.side]
        });
        let lanes = p.lanes.unwrap_or(1).max(1);
        let lob = (self.drivers[i].inventory.len() as u32 * p.fire_ticks).div_ceil(lanes);
        let refill =
            2 * (p.capacity as u32 * p.pickup_ticks).div_ceil(p.pickup_batch.unwrap_or(1).max(1));
        closed > lob + refill
    }
    /// Whether it is time for a pacing bot to leave for climb station `j`: what is left of the
    /// station's phases is no more than twice the drive there and the pulls, plus 10 s and 5 s
    /// for each teammate that also climbs.
    /// Until then the bot keeps scoring.
    pub(super) fn climb_due(&self, i: usize, j: usize) -> bool {
        let r = &self.season.robots[i];
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let (Some(t), Some(arm)) = (stations.get(j), r.arm.as_ref()) else {
            return true;
        };
        let left = self.window(|k| {
            let phase = &self.season.phases[k];
            phase.control == Control::Drive
                && t.bot_phases
                    .as_ref()
                    .unwrap_or(&t.phases)
                    .contains(&phase.id)
        });
        let pos = flat((*self.world.bodies[self.drivers[i].body].translation()).into());
        let speed = r.profile.speed * r.bot.as_ref().map_or(1., |b| b.speed_scale);
        let pulls = climb::bars(r, stations, t).map_or(1, |b| b.len());
        // Teammates heading for the same structure get in each other's way: 5 s more for each.
        let mates = (self.season.robots.iter().enumerate())
            .filter(|(k, o)| *k != i && o.side == r.side && self.climb_choice(*k).is_some())
            .count();
        let need = 200. * (flat(t.center) - pos).norm() / speed
            + 2. * (pulls as u32 * arm.ticks) as f32
            + 500. * (2 + mates) as f32;
        left as f32 <= need
    }
    /// The Park station and spot bot `i` is assigned in this phase: bots of an alliance fill
    /// the eligible Park stations' spots in robot order. None for human-driven robots.
    pub(super) fn park_choice(&self, i: usize) -> Option<(usize, [f32; 2])> {
        let r = &self.season.robots[i];
        let phase = &self.season.phases[self.phase];
        let stations = self.season.stations.as_deref()?;
        if r.bot.is_none() || self.human == Some(i) || phase.control == Control::Coast {
            return None;
        }
        let spots = |t: &Station| {
            t.spots
                .clone()
                .unwrap_or_else(|| vec![[t.center[0], t.center[1]]])
        };
        let eligible: Vec<(usize, Vec<[f32; 2]>)> = stations
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.kind == Task::Park
                    && t.side == r.side
                    && !self.disabled.contains(&t.id)
                    && t.bot_phases
                        .as_ref()
                        .unwrap_or(&t.phases)
                        .contains(&phase.id)
            })
            .map(|(j, t)| (j, spots(t)))
            .collect();
        let mut used = vec![0; eligible.len()];
        for (k, other) in self.season.robots.iter().enumerate().take(i + 1) {
            if other.side != r.side || other.bot.is_none() || self.human == Some(k) {
                continue;
            }
            let (n, (j, at)) = eligible
                .iter()
                .enumerate()
                .find(|(n, (_, at))| used[*n] < at.len())?;
            if k == i {
                return Some((*j, at[used[n]]));
            }
            used[n] += 1;
        }
        None
    }
    /// Where a bot drives to park at `spot`. A spot on a hinged deck is entered along the
    /// deck's local X from whichever end is down now, since the end that is up stands off the
    /// carpet behind a steep ramp: a bot first goes round to a point clear of everything that
    /// rides on the deck on that end, then straight on. Elsewhere it is the spot itself.
    /// The bool is true for the straight last stretch, driven without the grid that routes
    /// round the deck.
    pub(super) fn park_route(&self, i: usize, spot: [f32; 2]) -> (Vector<f32>, bool) {
        let goal = vector![spot[0], spot[1], 0.];
        let blocks = &self.season.blocks;
        let deck = blocks.iter().enumerate().find_map(|(k, b)| {
            b.hinge.as_ref()?;
            let pose = self.world.hinged_pose(k)?;
            let local = pose.inverse_transform_point(&point![spot[0], spot[1], pose.translation.z]);
            (local.x.abs() <= b.size[0] / 2. && local.y.abs() <= b.size[1] / 2.)
                .then_some((b, pose))
        });
        let Some((b, pose)) = deck else {
            return (goal, false);
        };
        let along = pose.rotation * Vector::x();
        // The end whose local X is down, +1 or -1. A level deck takes the near end.
        let pos = *self.world.bodies[self.drivers[i].body].translation();
        let here = pose.inverse_transform_point(&pos.into());
        let end = if along.z.abs() > 0.02 {
            -along.z.signum()
        } else if here.x >= 0. {
            1.
        } else {
            -1.
        };
        // Everything that rides on the deck: its parts and the flaps pinned to it.
        let reach = blocks
            .iter()
            .filter(|o| {
                o.id == b.id
                    || o.part_of.as_deref() == Some(b.id.as_str())
                    || o.hinge.as_ref().and_then(|h| h.to.as_deref()) == Some(b.id.as_str())
            })
            .map(|o| {
                let c =
                    pose.inverse_transform_point(&point![o.center[0], o.center[1], o.center[2]]);
                (c.x * end + o.size[0] / 2.).max(0.)
            })
            .fold(b.size[0] / 2., f32::max);
        let size = self.season.robots[i].profile.size;
        let clear = reach + size[0].hypot(size[1]) / 2. + 0.3;
        let lateral = pose
            .inverse_transform_point(&point![spot[0], spot[1], pose.translation.z])
            .y;
        // Lined up on the low end (anywhere out from the far edge), or already on the deck.
        let lined = here.x * end > -b.size[0] / 2.
            && here.x * end < clear + 0.3
            && (here.y - lateral).abs() < 0.3;
        let aboard =
            here.x * end > -b.size[0] / 2. && here.x * end < reach && here.y.abs() < b.size[1] / 2.;
        if aboard && here.x.abs() < b.size[0] / 2. {
            // On the deck: lean toward the end that is up, as a driver balancing it does, by
            // up to a third of the deck's length.
            let lean = (along.z * 4.).clamp(-1., 1.) * b.size[0] / 3.;
            (goal + along.xy().push(0.) * lean, true)
        } else if lined || aboard {
            (goal, true)
        } else {
            let stage = pose * point![end * clear, lateral, 0.];
            (vector![stage.x, stage.y, 0.], false)
        }
    }
    /// A bot leaves for its parking spot when what is left of the station's bot phases is about
    /// the drive there plus 4 s to settle, and 3 s more for each teammate parking with it.
    pub(super) fn park_due(&self, i: usize, j: usize, spot: [f32; 2]) -> bool {
        let r = &self.season.robots[i];
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let Some(t) = stations.get(j) else {
            return false;
        };
        let left = self.window(|k| {
            let phase = &self.season.phases[k];
            phase.control != Control::Coast
                && t.bot_phases
                    .as_ref()
                    .unwrap_or(&t.phases)
                    .contains(&phase.id)
        });
        let pos = flat((*self.world.bodies[self.drivers[i].body].translation()).into());
        let speed = r.profile.speed * r.bot.as_ref().map_or(1., |b| b.speed_scale);
        let mates = (0..self.season.robots.len())
            .filter(|&k| k != i && self.park_choice(k).is_some_and(|(n, _)| n == j))
            .count();
        let need = 200. * (vector![spot[0], spot[1], 0.] - pos).norm() / speed
            + 400.
            + 300. * mates as f32;
        left as f32 <= need
    }
    pub(super) fn control(&mut self, i: usize, input: Input) -> Input {
        let phase = &self.season.phases[self.phase];
        let r = &self.season.robots[i];
        let policy = r.bot.clone().filter(|_| match phase.control {
            Control::Coast => false,
            Control::Drive => self.human != Some(i),
            Control::Auto => self.human != Some(i) && r.route.is_empty(),
        });
        let Some(policy) = policy else {
            let seen = self.ledger.len();
            let drive = &mut self.drivers[i].drive;
            drive.active = false;
            drive.hold = 0;
            // What happens while a human, a route or a Coast phase drives is not the driver's.
            drive.forget(seen);
            return self.plan(i, input);
        };
        // A profile without a behavioural field is the legacy bot.
        let profile = self.driver_of(i).cloned().filter(driver::behavioural);
        let delayed = r.drivetrain.as_ref().is_some_and(|d| {
            d.response_ticks.unwrap_or(0) > 0 || d.yaw_response_ticks.unwrap_or(0) > 0
        });
        self.drivers[i].drive.active = profile.is_some();
        let memory = &self.drivers[i].memory;
        if self.tick < memory.until {
            return memory.command;
        }
        let (hold, cap) = match &profile {
            Some(p) => self.decide(i, &policy, p),
            None => (policy.reaction_ticks, policy.speed_scale),
        };
        // The sample-and-hold of a decision is loop lag for the heading and translation
        // controllers of a profiled bot and of a bot with a command delay (section 4 of
        // docs/fidelity/driver-bots.md). Otherwise the legacy gains apply.
        self.drivers[i].drive.hold = if delayed || profile.is_some() {
            hold
        } else {
            0
        };
        let mut cmd = self.plan(i, input);
        let wake = match &profile {
            Some(p) => self.settle(i, p, &mut cmd),
            None => None,
        };
        let d = &mut self.drivers[i];
        let length = cmd.x.hypot(cmd.y);
        if length > cap {
            cmd.x *= cap / length;
            cmd.y *= cap / length;
        }
        let random =
            (self.seed ^ self.tick.wrapping_mul(2654435761) ^ (i as u32).wrapping_mul(2246822519))
                .wrapping_mul(3266489917);
        if length > 0.1 && !cmd.fire {
            cmd.turn += (2. * random as f32 / u32::MAX as f32 - 1.) * policy.steering_noise;
        }
        d.memory.until = self.tick + hold;
        if let Some(at) = wake.filter(|&at| at > self.tick) {
            d.memory.until = d.memory.until.min(at);
        }
        d.drive.next_decision = d.memory.until;
        d.memory.command = cmd;
        cmd
    }

    // Reserve a shared approach for the highest-value eligible teammate. Different
    // heights may describe the same physical attachment. The actual latch still
    // requires contact, alignment and time in station().
    pub(super) fn climb_choice(&self, i: usize) -> Option<usize> {
        let r = &self.season.robots[i];
        r.arm.as_ref()?;
        let phase = &self.season.phases[self.phase];
        let stations = self.season.stations.as_ref()?;
        let eligible = |t: &Station| {
            t.kind == Task::Climb
                && t.side == r.side
                && !self.disabled.contains(&t.id)
                && t.bot_phases
                    .as_ref()
                    .unwrap_or(&t.phases)
                    .contains(&phase.id)
        };
        // Separate attachment sites can be approached simultaneously. Assign
        // the nearest unreserved site in robot order, keeping shared-height
        // objectives on the existing highest-value policy.
        let sites: Vec<_> = stations
            .iter()
            .enumerate()
            .filter(|(_, t)| eligible(t))
            .collect();
        if sites.len() > 1
            && sites.iter().enumerate().all(|(k, (_, t))| {
                sites[..k]
                    .iter()
                    .all(|(_, u)| (flat(t.center) - flat(u.center)).norm() >= r.profile.size[1])
            })
        {
            let mut used = Vec::new();
            for (k, bot) in self.season.robots.iter().enumerate().take(i + 1) {
                if bot.side != r.side || self.human == Some(k) || !bot.can(Action::Climb) {
                    continue;
                }
                let choice = sites
                    .iter()
                    .filter(|(j, t)| !used.contains(j) && self.scales(k, t))
                    .min_by(|(_, a), (_, b)| {
                        let cost = |t: &Station| {
                            (flat(t.center) - flat(bot.start)).norm() - t.points as f32
                        };
                        cost(a).total_cmp(&cost(b))
                    })
                    .map(|(j, _)| *j);
                if k == i {
                    return choice;
                }
                if let Some(j) = choice {
                    used.push(j)
                }
            }
            return None;
        }
        stations
            .iter()
            .enumerate()
            .filter(|(_, t)| eligible(t) && self.scales(i, t))
            .filter(|(_, t)| {
                !self.season.robots.iter().enumerate().any(|(j, other)| {
                    j != i
                        && self.human != Some(j)
                        && other.side == r.side
                        && other.bot.is_some()
                        && other.can(Action::Climb)
                        && stations.iter().any(|u| {
                            eligible(u)
                                && self.scales(j, u)
                                && (u.points > t.points || (u.points == t.points && j < i))
                                && (flat(t.center) - flat(u.center)).norm() < r.profile.size[1]
                        })
                })
            })
            .max_by_key(|(_, t)| t.points)
            .map(|(j, _)| j)
    }

    pub(super) fn shadow(&self, i: usize) -> Option<Vector<f32>> {
        let r = &self.season.robots[i];
        let policy = r.bot.as_ref()?;
        if self.season.phases[self.phase].control != Control::Drive
            || self.human == Some(i)
            || policy.role == Role::Scorer
            || (policy.role == Role::Hybrid && self.active()[r.side])
        {
            return None;
        }
        let [l, w] = self.season.field;
        let own = if r.side == 0 { 0. } else { l };
        let opponent = self
            .drivers
            .iter()
            .enumerate()
            .filter(|(j, _)| self.season.robots[*j].side != r.side)
            .map(|(_, d)| self.world.bodies[d.body].translation())
            .min_by(|a, b| (a.x - own).abs().total_cmp(&(b.x - own).abs()))?;
        let margin = (r.profile.size[1] * 0.6).min(w / 2.);
        let x = own + (opponent.x - own) * 0.72;
        Some(vector![
            x.clamp(l * 0.20, l * 0.80),
            opponent.y.clamp(margin, w - margin),
            0.
        ])
    }

    /// How many place stations of alliance `side` are free for piece type `kind`. None when the
    /// type has no such limit: a goal takes it, or a station passes it on (`transfer_to`).
    pub(super) fn free_places(&self, side: usize, kind: usize) -> Option<usize> {
        let takes = |name: &Option<String>| self.season.piece_index(name.as_deref()) == Some(kind);
        if self
            .season
            .targets
            .iter()
            .any(|t| t.side == side && !self.disabled.contains(&t.id) && takes(&t.piece_type))
        {
            return None;
        }
        let mut free = 0;
        for (j, t) in self.season.stations.iter().flatten().enumerate() {
            if t.kind != Task::Place
                || t.side != side
                || !takes(&t.piece_type)
                || self.disabled.contains(&t.id)
            {
                continue;
            }
            if t.transfer_to.is_some() {
                return None;
            }
            let taken = (self.balls.iter()).any(|b| matches!(b.life, Life::Placed(n, _) if n == j));
            free += usize::from(!taken);
        }
        Some(free)
    }
    /// The way to the piece a bot collects next, and the direction its intake should face when
    /// that is not simply the way it is going.
    pub(super) fn collect(
        &mut self,
        i: usize,
        pos: Vector<f32>,
    ) -> Option<(Vector<f32>, Option<f32>)> {
        let r = &self.season.robots[i];
        let profile = self.profile(i).cloned();
        let profile = profile.as_ref();
        // Traffic cost per unit of congestion_awareness, m² (the piece cost is squared distance).
        let crowding = profile
            .and_then(|p| p.congestion_awareness)
            .filter(|c| *c > 0.)
            .map(|c| (c * 4., self.positions()));
        let kept = profile.and_then(|p| match self.drivers[i].drive.kept(p, self.tick) {
            Some(driver::Goal::Piece(k)) => Some(k),
            _ => None,
        });
        // Sweeping: free pieces it could take, counted in cells about one robot width across,
        // so a bot with room heads for a pile rather than the lone nearest piece.
        let room = r
            .profile
            .capacity
            .saturating_sub(self.drivers[i].inventory.len());
        let cell = r.profile.size[1].clamp(0.4, 1.5);
        let key = |v: Vector<f32>| ((v.x / cell).floor() as i32, (v.y / cell).floor() as i32);
        let mut piles: HashMap<(i32, i32), usize> = HashMap::new();
        if room > 1 {
            for ball in &self.balls {
                let Life::Free(id) = ball.life else { continue };
                if r.accepts(&self.season, ball.kind) && ball.owner.is_none_or(|o| o == r.side) {
                    *piles
                        .entry(key(flat((*self.world.bodies[id].translation()).into())))
                        .or_default() += 1;
                }
            }
        }
        let around = |v: Vector<f32>| {
            let (x, y) = key(v);
            let n: usize = (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
                .filter_map(|c| piles.get(&c))
                .sum();
            n.saturating_sub(1).min(room - 1)
        };
        // Halfway between the alliance walls (side 0 at x = 0), seen from this robot's side.
        let deny = r.bot.is_some() && !self.active()[r.side];
        let (mid, dir) = if r.side == 0 {
            (self.season.field[0] / 2., 1.)
        } else {
            (-self.season.field[0] / 2., -1.)
        };
        // A piece lying in the open top of a CAD robot is out of every intake's reach, this one's
        // own included. A box has no top to lie in: pieces roll off it.
        let tops: Vec<_> = (self.season.robots.iter().zip(&self.drivers))
            .filter_map(|(r, d)| {
                let cad = r.cad.as_ref().filter(|c| !c.solids.is_empty())?;
                let [l, w, h] = r.profile.size;
                Some((d.body, [l / 2., w / 2.], cad.base - h / 2.))
            })
            .collect();
        let carried = |p: Vector<f32>| {
            tops.iter().any(|&(body, [l, w], low)| {
                let b = &self.world.bodies[body];
                let v = b.rotation().inverse() * (p - b.translation());
                v.x.abs() < l && v.y.abs() < w && v.z > low
            })
        };
        // Bot rules 2: piece types this alliance has somewhere open to score. A type is open
        // while a goal takes it, or while more place stations for it are free than its robots
        // already hold pieces of that type.
        let open: Option<Vec<bool>> = (self.season.engine_rules >= Some(2)).then(|| {
            (0..self.season.pieces().count())
                .map(|kind| {
                    self.free_places(r.side, kind).is_none_or(|free| {
                        let held = (self.season.robots.iter().zip(&self.drivers))
                            .filter(|(o, _)| o.side == r.side)
                            .flat_map(|(_, d)| d.inventory.iter())
                            .filter(|&&id| self.balls[id].kind == kind)
                            .count();
                        free > held
                    })
                })
                .collect()
        });
        let mut best = None;
        let mut cost = f32::INFINITY;
        let mut committed = None;
        for (k, ball) in self.balls.iter().enumerate() {
            let Life::Free(id) = ball.life else { continue };
            if ball.owner.is_some_and(|o| o != r.side) {
                continue;
            }
            // A piece with nowhere to score is left alone, unless it lies where pieces come
            // back into play: there it stops the returns, so a bot takes it away.
            if open.as_ref().is_some_and(|o| !o[ball.kind])
                && !self.at_outlet(r.side, ball.kind, self.world.bodies[id].translation())
            {
                continue;
            }
            if self.drivers[i]
                .memory
                .avoid
                .is_some_and(|(id, until)| id == k && self.tick < until)
            {
                continue;
            }
            if profile.is_some()
                && self.drivers[i]
                    .drive
                    .banned(driver::Goal::Piece(k), self.tick)
            {
                continue;
            }
            let p = self.world.bodies[id].translation();
            if !r.accepts(&self.season, ball.kind)
                || p.z
                    > r.equipment
                        .as_ref()
                        .and_then(|e| e.intake_height)
                        .unwrap_or_else(|| {
                            r.profile.size[2] + self.season.piece_at(ball.kind).extent()
                        })
            {
                continue;
            }
            if carried(*p) {
                continue;
            }
            let delta = flat((*p).into()) - pos;
            if self.drivers[i].memory.shun.is_some_and(|(at, until)| {
                self.tick < until && (pos + delta - at).norm() < SHUN_RADIUS
            }) {
                continue;
            }
            if self.drivers[i].grid.barred_at(pos + delta) {
                continue;
            }
            if kept == Some(k) {
                committed = Some((k, delta));
            }
            // Squared distance over one plus the pieces around it: distance over its square root.
            // While its alliance cannot score, a piece on the opponents' half counts double
            // (stealing: it denies them and feeds the stockpile it shuttles home).
            let steal = if deny && (pos + delta).x * dir > mid {
                0.5
            } else {
                1.
            };
            let dist = steal * delta.norm_squared()
                / (1 + if room > 1 { around(pos + delta) } else { 0 }) as f32;
            if dist >= cost {
                continue;
            }
            let claimed = self.drivers.iter().enumerate().any(|(j, d)| {
                j != i && d.memory.piece == Some(k) && self.season.robots[j].side == r.side
            });
            let mut price = dist + if claimed { 4. } else { 0. };
            if let Some((weight, others)) = &crowding {
                price += weight * driver::traffic(others, i, pos, pos + delta, driver::TRAFFIC);
            }
            if price < cost {
                cost = price;
                best = Some((k, delta));
            }
        }
        // A committed piece that is still there and still collectable is kept.
        let best = committed.or(best);
        self.drivers[i].memory.piece = best.map(|(k, _)| k);
        // A profiled swerve bot collects a piece lying against a wall straight in from the
        // wall: driving at it along the wall, or turning beside it, only pushes it ahead and
        // into a corner. (A direct run first, or only for shallow runs, scored fewer pieces at
        // half a second of loop lag: a failed run leaves the piece in a worse place.) It turns to face the wall where it has room, squares up on the piece's
        // line out from the wall, then drives in holding that heading. The remaining distance
        // is the whole path.
        let swerve = r.profile.drive == Drive::Swerve;
        let yaw = self.world.bodies[self.drivers[i].body]
            .rotation()
            .euler_angles()
            .2;
        let edge = match r.intake_edge() {
            Edge::Front => 0.,
            Edge::Rear => std::f32::consts::PI,
            Edge::Left => std::f32::consts::FRAC_PI_2,
            Edge::Right => -std::f32::consts::FRAC_PI_2,
        };
        let best = best.map(|(k, delta)| {
            let grid = &self.drivers[i].grid;
            let Some(a) = profile
                .filter(|_| swerve)
                .and(grid.wall_approach(pos + delta))
            else {
                return (k, delta, None, delta.norm());
            };
            let face = (-a.normal.y).atan2(-a.normal.x);
            let from = pos - a.line;
            let lateral = (from - a.normal * from.dot(&a.normal)).norm();
            let leg = |to: Vector<f32>, rest: f32| (to - pos, (to - pos).norm() + rest);
            let in_line = (a.square - a.line).norm();
            let ((go, remaining), facing) = if angle(yaw + edge - face).abs() >= 0.25 {
                let (go, remaining) = leg(a.stage, (a.square - a.stage).norm() + in_line);
                ((go, remaining), (go.norm() < 0.25).then_some(face))
            } else if lateral > 0.08 {
                (leg(a.square, in_line), Some(face))
            } else {
                (leg(a.line, 0.), Some(face))
            };
            (k, go, facing, remaining)
        });
        if profile.is_some() {
            self.drivers[i].drive.next =
                Some(best.map(|(k, _, _, remaining)| (driver::Goal::Piece(k), remaining)));
        }
        best.map(|(_, delta, face, _)| (delta, face))
    }
    /// For a profiled bot whose assigned climb site is abandoned: the best other site it may
    /// use in this phase that is not abandoned and that no teammate bot is assigned to or
    /// heading for. A site within a chassis width of a teammate's site is the same physical
    /// attachment (as in `climb_choice`). None when every other site is taken.
    pub(super) fn climb_fallback(&self, i: usize) -> Option<usize> {
        let r = &self.season.robots[i];
        r.arm.as_ref()?;
        let phase = &self.season.phases[self.phase];
        let stations = self.season.stations.as_ref()?;
        // Sites teammates use: the legacy assignment of each teammate bot that has not
        // abandoned it, and the climb station a profiled teammate is committed to.
        let taken: Vec<usize> = (0..self.season.robots.len())
            .filter(|&k| {
                let other = &self.season.robots[k];
                k != i
                    && other.side == r.side
                    && other.bot.is_some()
                    && self.human != Some(k)
                    && other.can(Action::Climb)
            })
            .flat_map(|k| {
                let drive = &self.drivers[k].drive;
                let assigned = self
                    .climb_choice(k)
                    .filter(|&j| !drive.banned(driver::Goal::Station(j), self.tick));
                let committed = match drive.goal {
                    Some(driver::Goal::Station(j)) if stations[j].kind == Task::Climb => Some(j),
                    _ => None,
                };
                assigned.into_iter().chain(committed)
            })
            .collect();
        stations
            .iter()
            .enumerate()
            .filter(|(j, t)| {
                t.kind == Task::Climb
                    && t.side == r.side
                    && !self.disabled.contains(&t.id)
                    && self.scales(i, t)
                    && t.bot_phases
                        .as_ref()
                        .unwrap_or(&t.phases)
                        .contains(&phase.id)
                    && !self.drivers[i]
                        .drive
                        .banned(driver::Goal::Station(*j), self.tick)
                    && !taken.iter().any(|&k| {
                        (flat(t.center) - flat(stations[k].center)).norm() < r.profile.size[1]
                    })
            })
            .max_by_key(|(_, t)| t.points)
            .map(|(j, _)| j)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shunned_spot_is_skipped_until_it_expires() {
        let s = serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        let mut g = Game::new(s, 1, None).unwrap();
        let pos = vector![2., 2.5, 0.];
        assert!(g.collect(0, pos).is_some());
        // The only piece is at (2.6, 2.5).
        g.drivers[0].memory.shun = Some((vector![2.6, 2.5, 0.], 10));
        assert!(g.collect(0, pos).is_none());
        g.tick = 10;
        assert!(g.collect(0, pos).is_some());
    }
}
