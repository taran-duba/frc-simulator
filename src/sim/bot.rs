//! Optional bot policy. Decisions use current observations and the same input path as drivers.
use super::*;

#[derive(Default)]
pub(super) struct Memory {
    pub until: u32,
    pub check_at: u32,
    pub command: Input,
    pub piece: Option<usize>,
    pub approach: Option<Vector<f32>>,
    pub avoid: Option<(usize, u32)>,
    pub retries: usize,
}

impl Game {
    pub(super) fn control(&mut self, i: usize, input: Input) -> Input {
        let phase = &self.season.phases[self.phase];
        let r = &self.season.robots[i];
        let policy = r.bot.clone().filter(|_| match phase.control {
            Control::Coast => false,
            Control::Drive => self.human != Some(i),
            Control::Auto => self.human != Some(i) && r.route.is_empty(),
        });
        let Some(policy) = policy else {
            return self.plan(i, input);
        };
        let memory = &self.drivers[i].memory;
        if self.tick < memory.until {
            return memory.command;
        }
        let mut cmd = self.plan(i, input);
        let d = &mut self.drivers[i];
        let length = cmd.x.hypot(cmd.y);
        if length > policy.speed_scale {
            cmd.x *= policy.speed_scale / length;
            cmd.y *= policy.speed_scale / length;
        }
        let random =
            (self.seed ^ self.tick.wrapping_mul(2654435761) ^ (i as u32).wrapping_mul(2246822519))
                .wrapping_mul(3266489917);
        if length > 0.1 && !cmd.fire {
            cmd.turn += (2. * random as f32 / u32::MAX as f32 - 1.) * policy.steering_noise;
        }
        d.memory.until = self.tick + policy.reaction_ticks;
        d.memory.command = cmd;
        cmd
    }

    // Reserve a shared approach for the highest-value eligible teammate. Different
    // heights may describe the same physical attachment. The actual latch still
    // requires contact, alignment and time in station().
    pub(super) fn climb_choice(&self, i: usize) -> Option<usize> {
        let r = &self.season.robots[i];
        let arm = r.arm.as_ref()?;
        let phase = &self.season.phases[self.phase];
        let stations = self.season.stations.as_ref()?;
        let eligible = |t: &Station| {
            t.kind == Task::Climb
                && t.side == r.side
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
                    .filter(|(j, t)| !used.contains(j) && t.lift <= bot.arm.as_ref().unwrap().lift)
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
            .filter(|(_, t)| eligible(t) && t.lift <= arm.lift)
            .filter(|(_, t)| {
                !self.season.robots.iter().enumerate().any(|(j, other)| {
                    j != i
                        && self.human != Some(j)
                        && other.side == r.side
                        && other.bot.is_some()
                        && other.can(Action::Climb)
                        && other.arm.as_ref().is_some_and(|a| {
                            stations.iter().any(|u| {
                                eligible(u)
                                    && u.lift <= a.lift
                                    && (u.points > t.points || (u.points == t.points && j < i))
                                    && (flat(t.center) - flat(u.center)).norm() < r.profile.size[1]
                            })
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

    pub(super) fn collect(&mut self, i: usize, pos: Vector<f32>) -> Option<Vector<f32>> {
        let r = &self.season.robots[i];
        let mut best = None;
        let mut cost = f32::INFINITY;
        for (k, ball) in self.balls.iter().enumerate() {
            let Life::Free(id) = ball.life else { continue };
            if self.drivers[i]
                .memory
                .avoid
                .is_some_and(|(id, until)| id == k && self.tick < until)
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
            let delta = flat((*p).into()) - pos;
            if self.drivers[i].grid.barred_at(pos + delta) {
                continue;
            }
            let dist = delta.norm_squared();
            if dist >= cost {
                continue;
            }
            let claimed = self.drivers.iter().enumerate().any(|(j, d)| {
                j != i && d.memory.piece == Some(k) && self.season.robots[j].side == r.side
            });
            let price = dist + if claimed { 4. } else { 0. };
            if price < cost {
                cost = price;
                best = Some((k, delta));
            }
        }
        self.drivers[i].memory.piece = best.map(|(k, _)| k);
        best.map(|(_, delta)| delta)
    }
}
