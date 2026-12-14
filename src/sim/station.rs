use super::*;
impl Game {
    pub(super) fn station(&mut self, i: usize, cmd: Input) -> bool {
        let r = &self.season.robots[i];
        let side = r.side;
        let Some(arm) = &r.arm else { return false };
        let Some(stations) = &self.season.stations else {
            return false;
        };
        let phase = &self.season.phases[self.phase];
        let driver = &self.drivers[i];
        let b = &self.world.bodies[driver.body];
        let eligible = |station: &&Station| {
            let delta = Vector::from(station.center) - b.translation();
            let horizontal = delta.x.hypot(delta.y);
            station.side == side
                && station.phases.contains(&phase.id)
                && horizontal <= arm.reach
                && delta.z.abs() <= arm.height
                && angle(delta.y.atan2(delta.x) - b.rotation().euler_angles().2).abs()
                    <= station.tolerance
                && match station.kind {
                    Task::Place => {
                        r.can(Action::Place)
                            && self.transfer_remaining(driver) == 0
                            && cmd.place
                            && driver.inventory.front().is_some_and(|&id| {
                                self.season.piece_index(station.piece_type.as_deref())
                                    == Some(self.balls[id].kind)
                            })
                    }
                    Task::Climb => r.can(Action::Climb) && cmd.climb && station.lift <= arm.lift,
                }
        };
        let existing = driver.task;
        let latched = existing.is_some_and(|(_, _, done)| done);
        let choice = if latched {
            existing.map(|(j, _, _)| j)
        } else {
            stations
                .iter()
                .enumerate()
                .filter(|(j, s)| {
                    eligible(s)
                        && !self
                            .balls
                            .iter()
                            .any(|b| matches!(b.life,Life::Placed(n) if n==*j))
                        && self
                            .drivers
                            .iter()
                            .enumerate()
                            .filter(|(k, d)| *k != i && d.task.is_some_and(|(n, _, _)| n == *j))
                            .count()
                            < s.assessment.as_ref().map_or(1, |a| a.slots)
                })
                .max_by_key(|(_, s)| s.points)
                .map(|(j, _)| j)
        };
        let d = &mut self.drivers[i];
        let Some(j) = choice else {
            d.task = None;
            return false;
        };
        let st = &stations[j];
        let start = existing
            .filter(|(n, _, _)| *n == j)
            .map_or(self.tick, |(_, t, _)| t);
        d.task = Some((j, start, latched));
        let elapsed = self.tick - start;
        let b = &mut self.world.bodies[d.body];
        let height = r.profile.size[2] / 2.;
        if st.kind == Task::Climb {
            let goal = height + st.lift * ((elapsed as f32 / arm.ticks as f32).min(1.));
            let mut correction = Vector::from(st.center) - b.translation();
            let dist = correction.x.hypot(correction.y);
            if latched
                && st.assessment.is_some()
                && (dist > arm.reach || correction.z.abs() > arm.height)
            {
                d.task = None;
                self.log(format!("Detached {}", st.id), Some(i), None, side, 0);
                return true;
            }
            correction *= 1. - (r.profile.size[0] / 2. + 0.12) / dist.max(0.01);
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
                || elapsed < arm.ticks
                || b.translation().z < goal - 0.03
                || b.linvel().norm() > 0.25
                || (b.rotation() * Vector::z()).z < 0.95
            {
                return true;
            }
            d.task = Some((j, start, true));
            if st.assessment.is_some() && !self.sandbox {
                self.log(format!("Latch {}", st.id), Some(i), None, side, 0);
            } else {
                self.credit_climb(i, j);
            }
        } else {
            self.world.drive(d.body, &r.profile, Vector::zeros(), 0.);
            if elapsed >= arm.ticks {
                let id = d.inventory.pop_front().unwrap();
                self.balls[id].life = Life::Placed(j);
                d.task = None;
                self.log(
                    format!("Place {}", st.id),
                    Some(i),
                    Some(id),
                    side,
                    st.points,
                );
                self.dispatch(Trigger::Placement, side, Some(i), Some(id), Some(j));
            }
        }
        true
    }

    fn credit_climb(&mut self, i: usize, j: usize) {
        let st = &self.season.stations.as_ref().unwrap()[j];
        let side = st.side;
        let b = &self.world.bodies[self.drivers[i].body];
        let robot = &self.season.robots[i];
        if let Some(a) = &st.assessment {
            // Minimum height of the rotated chassis envelope, including pitch and roll.
            let half = Vector::from(robot.profile.size) * 0.5;
            let vertical = b.rotation().inverse_transform_vector(&Vector::z()).abs();
            let bottom = b.translation().z - half.dot(&vertical);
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
        self.log(format!("Climb {}", st.id), Some(i), None, side, st.points);
        self.dispatch(Trigger::Climb, side, Some(i), None, Some(j));
    }
    pub(super) fn assess_latches(&mut self) {
        for i in 0..self.drivers.len() {
            let Some((j, _, true)) = self.drivers[i].task else {
                continue;
            };
            let st = &self.season.stations.as_ref().unwrap()[j];
            if st
                .assessment
                .as_ref()
                .is_some_and(|a| a.phase == self.season.phases[self.phase].id)
            {
                self.credit_climb(i, j);
            }
        }
    }
}
