use super::*;
// Project the obstructing piece onto the intended axis of the seated tube.
pub(super) fn obstructed(
    season: &Season,
    world: &Physics,
    balls: &[Ball],
    station: &Station,
) -> bool {
    let Some(socket) = &station.socket else {
        return false;
    };
    if let Some(base) = &socket.supported_by {
        let stations = season.stations.as_deref().unwrap_or_default();
        if !balls
            .iter()
            .any(|b| matches!(b.life, Life::Placed(j, _) if stations[j].id == *base))
        {
            return true;
        }
    }
    let Some(name) = &socket.blocked_by else {
        return false;
    };
    let Some(k) = season.piece_index(Some(name)) else {
        return false;
    };
    let tube = season.piece_at(season.piece_index(station.piece_type.as_deref()).unwrap());
    let dir =
        rapier3d::na::UnitQuaternion::from_euler_angles(0., socket.tilt, socket.yaw) * Vector::z();
    let half = tube.height_radius();
    balls.iter().any(|ball| {
        if ball.kind != k {
            return false;
        }
        let Life::Free(h) = ball.life else {
            return false;
        };
        let diff = world.bodies[h].translation() - Vector::from(station.center);
        (diff - dir * diff.dot(&dir).clamp(-half, half)).norm()
            < season.piece_at(k).extent() + tube.radius
    })
}
// A group shares the lowest occupied credit and restores in reverse order.
// A slot retains its own value even if a different instance is reseated.
fn same_credit(a: &Station, b: &Station) -> bool {
    a.id == b.id
        || (a.side == b.side
            && a.group == b.group
            && a.piece_type == b.piece_type
            && [a, b]
                .iter()
                .all(|s| s.socket.as_ref().and_then(|v| v.restore) == Some(Restore::Group)))
}
/// How far past its arm's reach a driver holding place is steered onto a station, m.
const ALIGN_RANGE: f32 = 3.;
/// Teammate bots stay this far from a station a driver is placing at, m.
const CLEARING: f32 = 2.;
/// Travel and heading that bring a chassis at `pos` to work a socketless station from `off`
/// metres away: along its current bearing, except that a station on a field wall is approached
/// square to that wall. Coming in on the diagonal wedges a chassis corner against the wall
/// short of the station.
pub(super) fn approach(
    [l, w]: [f32; 2],
    center: V,
    pos: Vector<f32>,
    half: f32,
    off: f32,
) -> (Vector<f32>, f32) {
    let [x, y, _] = center;
    let (gap, normal) = [
        (x, Vector::x()),
        (l - x, -Vector::x()),
        (y, Vector::y()),
        (w - y, -Vector::y()),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .unwrap();
    let delta = flat(center) - pos;
    if gap < half + 0.3 {
        let stand = flat(center) + normal * off.max(half + 0.05 - gap);
        (stand - pos, (-normal.y).atan2(-normal.x))
    } else {
        (
            delta.try_normalize(0.001).unwrap_or_else(Vector::x) * (delta.norm() - off),
            delta.y.atan2(delta.x),
        )
    }
}
impl Game {
    pub fn dislodge(&mut self, j: usize) -> Result<()> {
        ensure!(!self.done() && self.ledger.len() < 100000, "Match closed");
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let st = stations.get(j).context("Unknown station")?;
        let socket = st
            .socket
            .as_ref()
            .filter(|s| s.restore.is_some())
            .context("Fixed placement")?;
        let (id, original) = self
            .balls
            .iter()
            .enumerate()
            .find_map(|(id, b)| match b.life {
                Life::Placed(k, v) if k == j => Some((id, v)),
                _ => None,
            })
            .context("Station is empty")?;
        let piece = self.season.piece_at(self.balls[id].kind);
        let radius = piece.extent();
        let [x, y, z] = st.center;
        let at = [
            x + socket.yaw.cos() * radius * 2.,
            y + socket.yaw.sin() * radius * 2.,
            z.max(radius),
        ];
        let at = Some(at)
            .filter(|at| {
                at[0] >= radius
                    && at[0] + radius <= self.season.field[0]
                    && at[1] >= radius
                    && at[1] + radius <= self.season.field[1]
            })
            .and_then(|at| self.world.release_spot(at, radius))
            .context("Clear the space in front of the station first")?;
        let (payer, amount) = self
            .balls
            .iter()
            .enumerate()
            .filter_map(|(n, b)| match b.life {
                Life::Placed(k, v) if same_credit(st, &stations[k]) => Some((n, v)),
                _ => None,
            })
            .min_by_key(|&(_, v)| v)
            .unwrap();
        if let Life::Placed(_, v) = &mut self.balls[payer].life {
            *v = original;
        }
        self.removed.push((j, amount));
        self.balls[id] = Ball {
            kind: self.balls[id].kind,
            life: Life::Free(self.world.ball(piece, at, [0.; 3])),
            previous: at,
            last: None,
            release: None,
            fresh: false,
            owner: None,
            handlers: 0,
        };
        let settled = self.balls.iter_mut().enumerate().find_map(|(n, b)| {
            let Life::Placed(k, points) = b.life else {
                return None;
            };
            if stations[k].socket.as_ref()?.supported_by.as_ref()? != &st.id {
                return None;
            }
            b.life = Life::Placed(j, points);
            Some(n)
        });
        let side = st.side;
        let name = st.id.clone();
        self.log(
            format!("Dislodged {}", st.id),
            None,
            Some(id),
            side,
            -amount,
        );
        if let Some(n) = settled {
            self.log(format!("Settle {name}"), None, Some(n), side, 0);
        }
        self.dispatch(Trigger::Dislodged, side, None, Some(id), Some(j));
        Ok(())
    }

    /// Whether the chassis pose puts the arm on the station: reach, height,
    /// facing and, for a socket, the peg clearance of the tilted piece.
    pub(super) fn posed(&self, i: usize, station: &Station) -> bool {
        self.posed_within(i, station, 0.)
    }
    /// `posed` with `slack` metres more reach and that many radians more facing error.
    fn posed_within(&self, i: usize, station: &Station, slack: f32) -> bool {
        let Some(arm) = &self.season.robots[i].arm else {
            return false;
        };
        let b = &self.world.bodies[self.drivers[i].body];
        let yaw = b.rotation().euler_angles().2;
        let target = if station.kind == Task::Climb {
            climb::entry(
                &self.season.robots[i],
                self.season.stations.as_deref().unwrap_or_default(),
                station,
            )
        } else {
            station.center
        };
        let delta = Vector::from(target) - b.translation();
        delta.x.hypot(delta.y) <= arm.reach + slack
            && self.in_height(i, station, b.translation().z)
            && angle(delta.y.atan2(delta.x) - yaw).abs() <= station.tolerance + slack
            && (station.kind != Task::Place
                || station.socket.as_ref().is_none_or(|socket| {
                    let error = angle(yaw - socket.yaw - std::f32::consts::PI);
                    let piece = self.season.piece_at(
                        self.season
                            .piece_index(station.piece_type.as_deref())
                            .unwrap(),
                    );
                    let clearance = piece.tube.as_ref().unwrap().bore - socket.peg_radius;
                    error.abs() <= station.tolerance
                        && (socket.peg_radius == 0.
                            || piece.height_radius() * socket.tilt.sin().abs() * error.sin().abs()
                                < clearance)
                }))
    }

    /// A bot leaves a placing station to the human teammate who is holding place near it.
    pub(super) fn yielded(&self, i: usize, station: &Station) -> bool {
        let Some(h) = self.human.filter(|&h| h != i) else {
            return false;
        };
        let (me, human) = (&self.season.robots[i], &self.season.robots[h]);
        let d = &self.drivers[h];
        let near = human.arm.as_ref().is_some_and(|arm| {
            let pos = self.world.bodies[d.body].translation();
            (flat(station.center) - flat((*pos).into())).norm() <= arm.reach + ALIGN_RANGE
        });
        me.bot.is_some()
            && station.kind == Task::Place
            && human.side == me.side
            && d.placing
            && !d.inventory.is_empty()
            && near
    }
    /// Where a bot should back off to: away from a placing station it stands near while the
    /// human teammate is holding place for it. Teammates clear the way instead of jostling.
    pub(super) fn make_way(&self, i: usize) -> Option<Vector<f32>> {
        let pos = flat((*self.world.bodies[self.drivers[i].body].translation()).into());
        // A bot already working a station finishes; it is not dragged off mid-task.
        if self.drivers[i].task.is_some() {
            return None;
        }
        // A powered bot can keep pushing even at a standstill. Back off before
        // a climbing teammate's chassis catches a bumper and lifts it too.
        let me = &self.season.robots[i];
        if me.bot.is_some()
            && self.human != Some(i)
            && self.drivers[i].mode != "Route"
            && crate::power::Power::of(me).is_some()
        {
            let radius = |r: &Robot| r.profile.size[0].hypot(r.profile.size[1]) / 2.;
            let stations = self.season.stations.as_deref().unwrap_or_default();
            let nearest = self
                .drivers
                .iter()
                .zip(&self.season.robots)
                .filter(|(d, r)| {
                    r.side == me.side
                        && d.task
                            .is_some_and(|(j, _, _)| stations[j].kind == Task::Climb)
                })
                .filter_map(|(d, r)| {
                    let away = pos - flat((*self.world.bodies[d.body].translation()).into());
                    (away.norm() < radius(me) + radius(r)).then_some(away)
                })
                .min_by(|a, b| a.norm_squared().total_cmp(&b.norm_squared()));
            if let Some(away) = nearest {
                return away.try_normalize(0.01);
            }
        }
        self.season
            .stations
            .iter()
            .flatten()
            .filter(|t| self.yielded(i, t))
            .map(|t| pos - flat(t.center))
            .filter(|away| away.norm() < CLEARING)
            .min_by(|a, b| a.norm().total_cmp(&b.norm()))
            .map(|away| away.try_normalize(0.01).unwrap_or_else(Vector::x))
    }
    /// Auto align for a driver holding place: the field-frame travel and heading
    /// that bring the arm onto the chosen slot, or the nearest open one it pools
    /// with. None when the pose is already on a station, so a robot waiting for
    /// a slot to clear or a handoff to finish is never moved.
    pub(super) fn align(&self, i: usize, cmd: Input) -> Option<(Vector<f32>, f32)> {
        let r = &self.season.robots[i];
        let d = &self.drivers[i];
        let arm = r.arm.as_ref()?;
        let stations = self.season.stations.as_deref()?;
        let held = self.balls[*d.inventory.front()?].kind;
        if !cmd.place
            || cmd.assist
            || d.task.is_some()
            || !r.can(Action::Place)
            || self.transfer_remaining(d) > 0
            || self.candidates(i, cmd).next().is_some()
        {
            return None;
        }
        let b = &self.world.bodies[d.body];
        let pos = flat((*b.translation()).into());
        let phase = &self.season.phases[self.phase].id;
        let pooled = |j: usize, t: &Station| {
            t.socket.is_none()
                || cmd.placement.is_none_or(|k| {
                    k == j
                        || stations
                            .get(k)
                            .is_some_and(|a| a.group.is_some() && a.group == t.group)
                })
        };
        let (_, t) = stations
            .iter()
            .enumerate()
            .filter(|(j, t)| {
                t.kind == Task::Place
                    && t.from_climb.is_none()
                    && t.side == r.side
                    && !self.disabled.contains(&t.id)
                    && t.phases.contains(phase)
                    && pooled(*j, t)
                    && (t.socket.as_ref().is_none_or(|s| s.supported_by.is_none())
                        || !obstructed(&self.season, &self.world, &self.balls, t))
                    && self.season.piece_index(t.piece_type.as_deref()) == Some(held)
                    && (t.center[2] - b.translation().z).abs() <= arm.height
                    && (flat(t.center) - pos).norm() <= arm.reach + ALIGN_RANGE
                    && !self
                        .balls
                        .iter()
                        .any(|b| matches!(b.life, Life::Placed(n, _) if n == *j))
            })
            .min_by(|(j, a), (k, c)| {
                (Some(*j) != cmd.placement)
                    .cmp(&(Some(*k) != cmd.placement))
                    .then(
                        (flat(a.center) - pos)
                            .norm_squared()
                            .total_cmp(&(flat(c.center) - pos).norm_squared()),
                    )
            })?;
        if self.posed(i, t) {
            return None;
        }
        let delta = flat(t.center) - pos;
        Some(match &t.socket {
            Some(socket) => (
                delta
                    + vector![socket.yaw.cos(), socket.yaw.sin(), 0.]
                        * (arm.reach * 0.85).min(0.92),
                socket.yaw + std::f32::consts::PI,
            ),
            None => approach(
                self.season.field,
                t.center,
                pos,
                r.profile.size[0] / 2.,
                (r.profile.size[0] / 2. + 0.14).min(arm.reach * 0.85),
            ),
        })
    }

    // The display and the actual operation use exactly the same reach, inventory,
    // pose, timing and capacity checks. No reservation is made by a preview.
    pub(super) fn candidates(
        &self,
        i: usize,
        cmd: Input,
    ) -> impl Iterator<Item = (usize, &Station)> {
        let r = &self.season.robots[i];
        let side = r.side;
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let phase = &self.season.phases[self.phase];
        let driver = &self.drivers[i];
        let eligible = move |station: &&Station| {
            r.arm.is_some()
                && station.side == side
                && !self.disabled.contains(&station.id)
                && station.from_climb.is_none()
                && !self.yielded(i, station)
                // An arm recovering from a failed attempt starts nothing, nor while its robot is
                // still coming down from a slipped climb.
                && self.tick >= driver.mech.arm_until
                && !(driver.mech.slipped && !self.world.supported(driver.body))
                && station.phases.contains(&phase.id)
                && self.posed(i, station)
                && match station.kind {
                    Task::Place => {
                        r.can(Action::Place)
                            && (station.socket.is_none()
                                || !obstructed(&self.season, &self.world, &self.balls, station))
                            && self.transfer_remaining(driver) == 0
                            && cmd.place
                            && driver.inventory.front().is_some_and(|&id| {
                                self.season.piece_index(station.piece_type.as_deref())
                                    == Some(self.balls[id].kind)
                            })
                    }
                    Task::Climb => r.can(Action::Climb) && cmd.climb && self.scales(i, station),
                    // Parking is driving: nothing for the arm to do.
                    Task::Park => false,
                }
        };
        // A bot's plan names its climb site; passing a teammate's does not take it, though either
        // end of the chosen site's group will do. A climb already under way goes on wherever the
        // plan looks next.
        let chosen = cmd
            .placement
            .filter(|_| r.bot.is_some() && self.human != Some(i) && driver.task.is_none());
        stations.iter().enumerate().filter(move |(j, s)| {
            !(s.kind == Task::Climb
                && chosen.is_some_and(|k| {
                    k != *j
                        && !stations.get(k).is_some_and(|a| {
                            // A ladder's lower rungs are steps on the way, not other choices.
                            a.group.is_some() && a.group == s.group && a.ladder.is_none()
                        })
                }))
                && (s.socket.is_none()
                    || cmd.placement.is_none_or(|k| {
                        k == *j
                            || stations
                                .get(k)
                                .is_some_and(|a| a.group.is_some() && a.group == s.group)
                    }))
                && eligible(s)
                && !self
                    .balls
                    .iter()
                    .any(|b| matches!(b.life,Life::Placed(n,_) if n==*j))
                && self
                    .drivers
                    .iter()
                    .enumerate()
                    .filter(|(k, d)| *k != i && d.task.is_some_and(|(n, _, _)| n == *j))
                    .count()
                    < s.assessment.as_ref().map_or(1, |a| a.slots)
        })
    }
    pub(super) fn station(&mut self, i: usize, cmd: Input) -> bool {
        self.place_from_climb(i, cmd);
        let r = &self.season.robots[i];
        let side = r.side;
        let Some(arm) = &r.arm else { return false };
        let Some(stations) = &self.season.stations else {
            return false;
        };
        let phase = &self.season.phases[self.phase];
        let driver = &self.drivers[i];
        let existing = driver.task;
        let latched = existing.is_some_and(|(_, _, done)| done);
        // Part way along a ladder the robot hangs from a bar away from where it started, so it no
        // longer poses for the station from the floor; it keeps going while climb is held.
        let along = existing.map(|(j, _, _)| j).filter(|&j| {
            cmd.climb
                && driver.ascent.is_some()
                && stations[j].kind == Task::Climb
                && stations[j].ladder.is_some()
        });
        let choice = if latched {
            existing.map(|(j, _, _)| j)
        } else if along.is_some() {
            along
        } else {
            self.candidates(i, cmd)
                .max_by_key(|(_, s)| s.value(&phase.id))
                .map(|(j, _)| j)
                // A driver nudged a little off a socketless station mid-placement keeps going.
                .or_else(|| {
                    existing.map(|(j, _, _)| j).filter(|&j| {
                        let st = &stations[j];
                        self.human == Some(i)
                            && cmd.place
                            && st.kind == Task::Place
                            && st.socket.is_none()
                            && !self.disabled.contains(&st.id)
                            && !driver.inventory.is_empty()
                            && self.posed_within(i, st, 0.15)
                    })
                })
        };
        let d = &mut self.drivers[i];
        let Some(j) = choice else {
            (d.task, d.ascent) = (None, None);
            return false;
        };
        let st = &stations[j];
        let start = existing
            .filter(|(n, _, _)| *n == j)
            .map_or(self.tick, |(_, t, _)| t);
        d.task = Some((j, start, latched));
        // A new attempt draws its own extra arm travel.
        if existing.is_none_or(|(n, _, _)| n != j) {
            (d.ascent, d.hold) = (None, None);
            d.mech.slipped = false;
            d.mech.arm_extra = d.mech.delay(
                r.reliability.as_ref().and_then(|x| x.arm_delay.as_ref()),
                self.seed,
                random::ARM,
                i,
            );
        }
        let travel = d.mech.arm_extra
            + if st.kind == Task::Place {
                arm.place_ticks.unwrap_or(arm.ticks)
            } else {
                arm.ticks
            };
        let elapsed = self.tick - start;
        let path = (st.kind == Task::Climb && !latched)
            .then(|| climb::bars(r, stations, st))
            .flatten()
            .map(|p| (p, st.clone()));
        let ladder = path.map(|(p, st)| self.ascend(i, &st, &p, travel));
        let r = &self.season.robots[i];
        let stations = self.season.stations.as_ref().unwrap();
        let st = &stations[j];
        let phase = &self.season.phases[self.phase];
        let arm = r.arm.as_ref().unwrap();
        let d = &mut self.drivers[i];
        let b = &mut self.world.bodies[d.body];
        let height = r.profile.size[2] / 2.;
        if st.kind == Task::Climb {
            let (goal, pulled, bar) = ladder.unwrap_or((
                d.hold
                    .unwrap_or(height + st.lift * ((elapsed as f32 / travel as f32).min(1.))),
                elapsed >= travel,
                st.center,
            ));
            let mut correction = Vector::from(bar) - b.translation();
            let dist = correction.x.hypot(correction.y);
            if latched
                && st.assessment.is_some()
                && (dist > arm.reach || correction.z.abs() > arm.height)
            {
                d.task = None;
                self.log(format!("Detached {}", st.id), Some(i), None, side, 0);
                return true;
            }
            // Held at the bumper, but never farther out than the arm reaches: a short hook
            // would otherwise be pulled off the bar it has just taken.
            let hold = (r.profile.size[0] / 2. + 0.12).min(arm.reach * 0.95);
            correction *= 1. - hold / dist.max(0.01);
            correction.z = goal - b.translation().z;
            let dv = (correction * 8. - b.linvel() + Vector::z() * (9.81 * crate::DT))
                .cap_magnitude(0.28);
            b.apply_impulse(dv * b.mass(), true);
            // The virtual attachment resists swing. Limit the restoring torque so
            // contacts can still displace or break the latch. Never write a pose.
            let up = b.rotation() * Vector::z();
            let swing = up.cross(&Vector::z()) * 5. - b.angvel();
            let torque = (swing * (b.mass() * 0.8)).cap_magnitude(b.mass() * 1.5);
            b.apply_torque_impulse(torque * crate::DT, true);
            if latched
                || !pulled
                || b.translation().z < goal - 0.03
                || b.linvel().norm() > 0.25
                || (b.rotation() * Vector::z()).z < 0.95
            {
                return true;
            }
            // The hook would latch now. A slip lets go: the robot comes back down under
            // gravity alone and the arm may try again after its recovery, once the robot is
            // back on the floor.
            let hold = r.reliability.as_ref().and_then(|x| x.climb_success);
            if !d.mech.succeeds(hold, self.seed, random::CLIMB, i) {
                (d.task, d.ascent) = (None, None);
                d.mech.arm_until = self.tick + reliability::recovery(r);
                d.mech.slipped = true;
                self.log("Climb slip".into(), Some(i), None, side, 0);
                return true;
            }
            d.task = Some((j, start, true));
            if st.assessment.is_some() && !self.sandbox {
                self.log(format!("Latch {}", st.id), Some(i), None, side, 0);
            } else {
                self.credit_climb(i, j, false);
            }
        } else {
            self.world.drive(d.body, &r.profile, Vector::zeros(), 0.);
            if elapsed >= travel {
                let seats = r.reliability.as_ref().and_then(|x| x.place_success);
                if !d.mech.succeeds(seats, self.seed, random::PLACE, i) {
                    d.task = None;
                    d.mech.arm_until = self.tick + reliability::recovery(r);
                    self.fumble(i, j);
                    return true;
                }
                let id = d.inventory.pop_front().unwrap();
                let mut value = st.value(&phase.id);
                self.balls[id].life = if let Some(dest) = &st.transfer_to {
                    let gate = self
                        .season
                        .sources
                        .as_ref()
                        .unwrap()
                        .iter()
                        .position(|s| s.id == *dest)
                        .unwrap();
                    self.gates[gate].stock.push_back(id);
                    self.balls[id].last = None;
                    self.balls[id].release = None;
                    Life::Reserve(gate)
                } else {
                    if let Some(k) = self
                        .removed
                        .iter()
                        .rposition(|&(prior, _)| same_credit(st, &stations[prior]))
                    {
                        value = self.removed.remove(k).1;
                    }
                    Life::Placed(j, value)
                };
                d.task = None;
                self.log(format!("Place {}", st.id), Some(i), Some(id), side, value);
                self.dispatch(Trigger::Placement, side, Some(i), Some(id), Some(j));
            }
        }
        true
    }

    /// A latched robot seats its next piece in a Place station that names its climb station,
    /// after one arm travel. Bots do it unasked.
    fn place_from_climb(&mut self, i: usize, cmd: Input) {
        let r = &self.season.robots[i];
        let d = &self.drivers[i];
        let stations = self.season.stations.as_deref().unwrap_or_default();
        let phase = &self.season.phases[self.phase].id;
        let Some((on, _, true)) = d.task else { return };
        let ready = (cmd.place || r.bot.is_some())
            && r.can(Action::Place)
            && self.tick >= d.mech.arm_until
            && self.transfer_remaining(d) == 0;
        let goal = d.inventory.front().filter(|_| ready).and_then(|&id| {
            stations.iter().position(|s| {
                s.side == r.side
                    && !self.disabled.contains(&s.id)
                    && s.from_climb
                        .as_ref()
                        .is_some_and(|v| v.contains(&stations[on].id))
                    && s.phases.contains(phase)
                    && self.season.piece_index(s.piece_type.as_deref()) == Some(self.balls[id].kind)
            })
        });
        let free = |j: usize| {
            !self
                .balls
                .iter()
                .any(|b| matches!(b.life, Life::Placed(n, _) if n == j))
        };
        let Some(j) = goal.filter(|&j| free(j)) else {
            self.drivers[i].reach = None;
            return;
        };
        let travel = r
            .arm
            .as_ref()
            .map_or(0, |a| a.place_ticks.unwrap_or(a.ticks));
        let seats = r.reliability.as_ref().and_then(|x| x.place_success);
        let side = r.side;
        let pause = reliability::recovery(r);
        let value = stations[j].value(phase);
        let name = stations[j].id.clone();
        let d = &mut self.drivers[i];
        if self.tick - *d.reach.get_or_insert(self.tick) < travel {
            return;
        }
        d.reach = None;
        if !d.mech.succeeds(seats, self.seed, random::PLACE, i) {
            d.mech.arm_until = self.tick + pause;
            self.fumble(i, j);
            return;
        }
        let id = d.inventory.pop_front().unwrap();
        self.balls[id].life = Life::Placed(j, value);
        self.log(format!("Place {name}"), Some(i), Some(id), side, value);
        self.dispatch(Trigger::Placement, side, Some(i), Some(id), Some(j));
    }
    pub(super) fn bottom(&self, i: usize) -> f32 {
        let b = &self.world.bodies[self.drivers[i].body];
        let half = Vector::from(self.season.robots[i].profile.size) * 0.5;
        let vertical = b.rotation().inverse_transform_vector(&Vector::z()).abs();
        b.translation().z - half.dot(&vertical)
    }
    fn credit_climb(&mut self, i: usize, j: usize, awarded: bool) {
        let st = &self.season.stations.as_ref().unwrap()[j];
        let side = st.side;
        let b = &self.world.bodies[self.drivers[i].body];
        let robot = &self.season.robots[i];
        if let Some(a) = st.assessment.as_ref().filter(|_| !awarded) {
            let bottom = self.bottom(i);
            let delta = Vector::from(st.center) - b.translation();
            if bottom <= a.clearance
                || !robot.arm.as_ref().is_some_and(|arm| {
                    delta.xy().norm() <= arm.reach && delta.z.abs() <= arm.height
                })
            {
                self.log(format!("Unqualified {}", st.id), Some(i), None, side, 0);
                return;
            }
        }
        self.drivers[i].climbed = true;
        self.log(format!("Climb {}", st.id), Some(i), None, side, st.points);
        self.dispatch(Trigger::Climb, side, Some(i), None, Some(j));
    }
    pub(super) fn assess_latches(&mut self) {
        let Some(stations) = &self.season.stations else {
            return;
        };
        let phase = &self.season.phases[self.phase].id;
        let due = |j: usize| {
            stations[j]
                .assessment
                .as_ref()
                .is_some_and(|a| a.phase == *phase)
        };
        // Resolve credits before emitting any Climb triggers. A protected slot can
        // never stack the assigned level on top of a physical latch.
        let mut awards = Vec::new();
        for (i, d) in self.drivers.iter().enumerate() {
            if let Some(j) = d
                .credited_stations
                .iter()
                .copied()
                .filter(|&j| due(j))
                .max_by_key(|&j| stations[j].points)
            {
                awards.push((i, j, true));
            } else if let Some((j, _, true)) = d.task {
                if due(j) {
                    awards.push((i, j, false));
                }
            }
        }
        for (i, j, awarded) in awards {
            self.credit_climb(i, j, awarded);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wall_station_is_approached_square_to_its_wall() {
        let field = [16., 8.];
        // 0.26 m from the far side wall, robot off to one side: stand straight out from the wall.
        let (travel, facing) = approach(field, [2., 7.74, 0.9], vector![3.5, 6.5, 0.], 0.43, 0.5);
        let stand = vector![3.5, 6.5, 0.] + travel;
        assert!(
            (stand.x - 2.).abs() < 1e-5 && (stand.y - 7.24).abs() < 1e-5,
            "{stand:?}"
        );
        assert!((facing - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        // In the open, the approach stays on the current bearing.
        let (travel, facing) = approach(field, [8., 4., 0.9], vector![6., 4., 0.], 0.43, 0.5);
        assert!((travel.x - 1.5).abs() < 1e-5 && travel.y.abs() < 1e-5 && facing.abs() < 1e-5);
    }
}
