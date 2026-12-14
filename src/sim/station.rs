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
                    Task::Place => cmd.place && !driver.inventory.is_empty(),
                    Task::Climb => cmd.climb && station.lift <= arm.lift,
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
                        && !self
                            .drivers
                            .iter()
                            .enumerate()
                            .any(|(k, d)| k != i && d.task.is_some_and(|(n, _, _)| n == *j))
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
            correction *= 1. - (r.profile.size[0] / 2. + 0.12) / dist.max(0.01);
            correction.z = goal - b.translation().z;
            let dv = (correction * 8. - b.linvel() + Vector::z() * (9.81 * crate::DT))
                .cap_magnitude(0.28);
            b.apply_impulse(dv * b.mass(), true);
            if latched
                || elapsed < arm.ticks
                || b.translation().z < goal - 0.03
                || b.linvel().norm() > 0.25
                || (b.rotation() * Vector::z()).z < 0.95
            {
                return true;
            }
            d.task = Some((j, start, true));
            self.log(format!("Climb {}", st.id), Some(i), None, side, st.points);
            self.dispatch(Trigger::Climb, side, Some(i), None, Some(j));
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
}
