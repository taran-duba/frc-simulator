//! Rung-by-rung climbing, for arms with a `stroke`. The hook reaches at most `arm.height` above the
//! robot's middle and one pull brings it down by `stroke`, so a robot gets to a bar it cannot
//! touch from the floor by pulling itself up bar by bar. Arms without a stroke climb in one lift.
use super::*;

/// Slack kept at both ends of the hook's travel, m.
const MARGIN: f32 = 0.02;
/// Bars this close in plan view are one structure, m.
const SITE: f32 = 0.1;

/// Progress up the bars of one climb.
pub(super) struct Ascent {
    step: usize,
    pub(super) since: u32,
    /// Height of the robot's middle when this step began.
    from: f32,
}

fn same_site(a: &Station, b: &Station) -> bool {
    a.kind == Task::Climb
        && b.kind == Task::Climb
        && a.side == b.side
        && ((flat(a.center) - flat(b.center)).norm() < SITE
            || (a.ladder.is_some() && a.ladder == b.ladder))
}

/// The bars a robot grabs on its way to station `t`, lowest first; None when this arm cannot get
/// there. The first is the highest bar it can touch from the floor; on a ladder each next bar is
/// also within the arm's reach across from the one before.
pub(super) fn bars(r: &Robot, stations: &[Station], t: &Station) -> Option<Vec<V>> {
    let arm = r.arm.as_ref()?;
    let stroke = arm.stroke?;
    let middle = r.profile.size[2] / 2.;
    let goal = t.center[2];
    // Where the pulled-up robot hangs must be within the hook's travel.
    let hang = goal - (middle + t.lift);
    if t.lift > arm.lift || hang > arm.height || hang < arm.height - stroke {
        return None;
    }
    let across = |a: &V, b: &V| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut all: Vec<V> = stations
        .iter()
        .filter(|u| (u.id == t.id || same_site(t, u)) && u.center[2] <= goal + 0.001)
        .map(|u| u.center)
        .collect();
    all.sort_by(|a, b| a[2].total_cmp(&b[2]));
    all.dedup_by(|a, b| (a[2] - b[2]).abs() < 0.001 && across(a, b) < SITE);
    // The final bar is the station itself, so a ladder ends where it is assessed.
    all.retain(|u| u[2] < goal - 0.001 || across(u, &t.center) < SITE);
    let mut k = all.iter().rposition(|z| z[2] - middle <= arm.height)?;
    let mut path = vec![all[k]];
    while k + 1 < all.len() {
        let from = all[k];
        k = (k + 1..all.len()).rfind(|&n| {
            all[n][2] - from[2] <= stroke - MARGIN
                && all[n][2] > from[2] + 0.001
                && across(&all[n], &from) <= arm.reach
        })?;
        path.push(all[k]);
    }
    Some(path)
}

/// Where a climb to `t` starts: the first bar on its way (a ladder's lowest usable rung), or the
/// station itself.
pub(super) fn entry(r: &Robot, stations: &[Station], t: &Station) -> V {
    bars(r, stations, t)
        .and_then(|p| p.first().copied())
        .unwrap_or(t.center)
}

/// Whether this robot's climber can finish on climb station `t` at all.
pub(super) fn scales(r: &Robot, stations: &[Station], t: &Station) -> bool {
    r.arm
        .as_ref()
        .is_some_and(|a| t.lift <= a.lift && (a.stroke.is_none() || bars(r, stations, t).is_some()))
}

impl Game {
    pub(super) fn scales(&self, i: usize, t: &Station) -> bool {
        scales(
            &self.season.robots[i],
            self.season.stations.as_deref().unwrap_or_default(),
            t,
        )
    }
    /// Whether the arm of a robot whose middle is at `z` reaches `t`: on a rung-by-rung climb, any
    /// bar on the way there.
    pub(super) fn in_height(&self, i: usize, t: &Station, z: f32) -> bool {
        let r = &self.season.robots[i];
        let near = |bar: f32| r.arm.as_ref().is_some_and(|a| (bar - z).abs() <= a.height);
        let stations = self.season.stations.as_deref().unwrap_or_default();
        match (t.kind == Task::Climb)
            .then(|| bars(r, stations, t))
            .flatten()
        {
            Some(path) => path.into_iter().any(|b| near(b[2])),
            None => near(t.center[2]),
        }
    }
    /// The robot's commanded height on its way up, and whether the last pull has finished.
    pub(super) fn ascend(
        &mut self,
        i: usize,
        t: &Station,
        path: &[V],
        travel: u32,
    ) -> (f32, bool, V) {
        let r = &self.season.robots[i];
        let (arm, middle) = (r.arm.as_ref().unwrap(), r.profile.size[2] / 2.);
        let d = &mut self.drivers[i];
        let b = &self.world.bodies[d.body];
        let now = self.tick;
        let a = d.ascent.get_or_insert(Ascent {
            step: 0,
            since: now,
            from: b.translation().z.max(middle),
        });
        let last = a.step + 1 == path.len();
        let to = if last {
            middle + t.lift
        } else {
            // High enough for the hook to reach over the next bar.
            (path[a.step + 1][2] - arm.height + MARGIN).max(a.from)
        };
        // On a ladder the hook holds the bar it has, until the last pull onto the station.
        let bar = if last { t.center } else { path[a.step] };
        // Between bars the free hook goes back up, unloaded: half the time of a pull.
        let reach = if a.step == 0 { 0 } else { travel / 2 };
        let t = now.saturating_sub(a.since + reach) as f32 / travel as f32;
        let goal = a.from + (to - a.from) * t.min(1.);
        let there = t >= 1.
            && b.translation().z >= goal - 0.03
            && b.linvel().norm() <= 0.25
            && (b.rotation() * Vector::z()).z >= 0.95;
        if there && !last {
            *a = Ascent {
                step: a.step + 1,
                since: now,
                from: to,
            };
        }
        (goal, there && last, bar)
    }
    /// Time ran out part way up: a robot off the floor stays on the bar it holds, and is judged
    /// for the best level its height earns.
    pub(super) fn hang(&mut self) {
        for i in 0..self.drivers.len() {
            let d = &self.drivers[i];
            let (Some((j, _, false)), Some(_)) = (d.task, &d.ascent) else {
                continue;
            };
            if self.world.supported(d.body) {
                continue;
            }
            let stations = self.season.stations.as_deref().unwrap();
            let bottom = self.bottom(i);
            let phase = |t: &Station| t.assessment.as_ref().map(|a| a.phase.clone());
            // On a ladder the rungs are apart in plan view. The robot counts for the bar it holds,
            // and only for one it has swung to: `station` drops a robot latched out of reach.
            let top = stations[j]
                .ladder
                .as_ref()
                .and_then(|_| bars(&self.season.robots[i], stations, &stations[j]))
                .and_then(|path| path.get(d.ascent.as_ref()?.step).map(|bar| bar[2] + 0.001))
                .unwrap_or(stations[j].center[2]);
            let at = *self.world.bodies[d.body].translation();
            let in_reach = |t: &Station| {
                let gap = Vector::from(t.center) - at;
                self.season.robots[i]
                    .arm
                    .as_ref()
                    .is_some_and(|arm| gap.x.hypot(gap.y) <= arm.reach && gap.z.abs() <= arm.height)
            };
            let best = stations
                .iter()
                .enumerate()
                .filter(|(n, t)| {
                    same_site(&stations[j], t)
                        && phase(t) == phase(&stations[j])
                        && t.phases == stations[j].phases
                        && t.center[2] <= top
                        && in_reach(t)
                        && t.assessment.as_ref().is_some_and(|a| {
                            bottom > a.clearance
                                && self
                                    .drivers
                                    .iter()
                                    .enumerate()
                                    .filter(|(k, d)| {
                                        *k != i && d.task.is_some_and(|(m, _, _)| m == *n)
                                    })
                                    .count()
                                    < a.slots
                        })
                })
                .max_by_key(|(_, t)| t.points)
                .map(|(n, t)| (n, format!("Latch {}", t.id), t.side));
            let Some((n, name, side)) = best else {
                continue;
            };
            let z = self.world.bodies[self.drivers[i].body].translation().z;
            let d = &mut self.drivers[i];
            d.task = Some((n, self.tick, true));
            d.hold = Some(z);
            self.log(name, Some(i), None, side, 0);
        }
    }
}
