//! Where a piece can go through a mechanism in the side view: the way along which it is gripped
//! between a powered surface and something opposite. A guess at what the designer meant, used only
//! to set which way things turn, where pieces start and where the goal is.
use super::outline::{bounds, foot};
use crate::bench::solve::V2;
use std::{cmp::Reverse, collections::BinaryHeap};

/// A round-ended bar: a wall's edge, a roller (both ends in one place) or a belt.
pub struct Surface {
    pub from: V2,
    pub to: V2,
    /// To where it is touched, and to where it no longer gives way, m.
    pub radius: f64,
    pub hard: f64,
    /// Which roller or belt it is, when it moves pieces.
    pub powered: Option<usize>,
}
impl Surface {
    pub fn foot(&self, p: V2) -> V2 {
        foot(p, self.from, self.to)
    }
    /// From here to where it is touched, m.
    pub fn away(&self, p: V2) -> f64 {
        (p - self.foot(p)).norm() - self.radius
    }
}
pub struct Way {
    /// Where the middle of a piece goes, evenly spaced and smooth.
    pub points: Vec<V2>,
}
impl Way {
    /// Direction of travel around one of its points.
    pub fn heading(&self, k: usize) -> V2 {
        let n = self.points.len() - 1;
        (self.points[(k + 4).min(n)] - self.points[k.saturating_sub(4)])
            .try_normalize(1e-9)
            .unwrap_or_else(V2::x)
    }
    /// Which powered surfaces are touched, by first contact, each with the points it is touched at.
    pub fn touched(&self, all: &[Surface], reach: f64) -> Vec<(usize, Vec<usize>)> {
        let mut out: Vec<(usize, Vec<usize>)> = all
            .iter()
            .filter_map(|s| {
                let at: Vec<usize> = (0..self.points.len())
                    .filter(|k| s.away(self.points[*k]) < reach)
                    .collect();
                Some((s.powered?, at)).filter(|x| !x.1.is_empty())
            })
            .collect();
        out.sort_by_key(|x| x.1[0]);
        out
    }
}

struct Map<'a> {
    all: &'a [Surface],
    low: V2,
    cell: f64,
    wide: usize,
    tall: usize,
    free: Vec<bool>,
    /// Touched by something powered with something else opposite it.
    grip: Vec<bool>,
}
impl Map<'_> {
    fn at(&self, k: usize) -> V2 {
        self.low + V2::new((k % self.wide) as f64, (k / self.wide) as f64) * self.cell
    }
    /// Costs from `start`, with the cell each was reached from and the length of the way there. A
    /// piece out of every grip for longer than `gap` is not in the mechanism any more.
    fn spread(&self, start: usize, gap: f64) -> Vec<Option<(usize, f64)>> {
        let mut best = vec![u64::MAX; self.free.len()];
        let mut done: Vec<Option<(usize, f64)>> = vec![None; self.free.len()];
        let mut queue = BinaryHeap::from([(Reverse(0u64), start, start, 0., 0.)].map(Entry));
        best[start] = 0;
        while let Some(Entry((Reverse(cost), k, from, length, loose))) = queue.pop() {
            if done[k].is_some() {
                continue;
            }
            done[k] = Some((from, length));
            let (i, j) = ((k % self.wide) as i64, (k / self.wide) as i64);
            for (di, dj) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let (x, y) = (i + di, j + dj);
                if x < 0 || y < 0 || x >= self.wide as i64 || y >= self.tall as i64 {
                    continue;
                }
                let n = x as usize + self.wide * y as usize;
                let step = self.cell * ((di * di + dj * dj) as f64).sqrt();
                let loose = if self.grip[n] { 0. } else { loose + step };
                if !self.free[n] || done[n].is_some() || loose > gap {
                    continue;
                }
                let weight = if self.grip[n] { 1. } else { 4. };
                let cost = cost + (step * weight * 1e6) as u64;
                if cost < best[n] {
                    best[n] = cost;
                    queue.push(Entry((Reverse(cost), n, k, length + step, loose)));
                }
            }
        }
        done
    }
    /// The gripped cell with the highest score, which gets its place and the way there.
    fn farthest(
        &self,
        reached: &[Option<(usize, f64)>],
        score: impl Fn(V2, f64) -> f64,
    ) -> Option<usize> {
        (0..reached.len())
            .filter(|k| self.grip[*k])
            .filter_map(|k| Some((k, score(self.at(k), reached[k]?.1))))
            .fold(None, |b: Option<(usize, f64)>, x| {
                Some(b.filter(|b| b.1 >= x.1).unwrap_or(x))
            })
            .map(|b| b.0)
    }
}
/// Ordered by cost, then by cell, so equal costs always come out the same way.
struct Entry((Reverse<u64>, usize, usize, f64, f64));
impl Ord for Entry {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (self.0 .0, self.0 .1, self.0 .2).cmp(&(o.0 .0, o.0 .1, o.0 .2))
    }
}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o).is_eq()
    }
}
impl Eq for Entry {}

/// The longest way a piece of this radius is carried, from `start` toward the left
/// when that is known. `give` is
/// how far a wall may press into it, m. None when it is gripped nowhere.
pub fn find(all: &[Surface], radius: f64, give: f64, start: Option<V2>) -> Option<Way> {
    let powered = all.iter().filter(|s| s.powered.is_some());
    let ends = powered.flat_map(|s| {
        let r = V2::repeat(s.radius);
        [s.from - r, s.to - r, s.from + r, s.to + r]
    });
    let [mut low, mut high] = bounds(ends.chain(start))?;
    low -= V2::repeat(3. * radius);
    high += V2::repeat(3. * radius);
    // A sixth of the piece is fine enough to tell a gap from none; no more than 60,000 cells.
    let cell = (radius / 8.)
        .clamp(0.003, 0.012)
        .max(((high.x - low.x) * (high.y - low.y) / 60_000.).sqrt());
    let (wide, tall) = (
        ((high.x - low.x) / cell) as usize + 1,
        ((high.y - low.y) / cell) as usize + 1,
    );
    let mut map = Map {
        all,
        low,
        cell,
        wide,
        tall,
        free: vec![false; wide * tall],
        grip: vec![false; wide * tall],
    };
    for k in 0..wide * tall {
        let p = map.at(k);
        let mut touching: Vec<(V2, bool)> = vec![];
        map.free[k] = map.all.iter().all(|s| {
            let foot = s.foot(p);
            let d = (p - foot).norm();
            // Half a cell more, or a gap hardly tighter than the piece falls between two cells.
            if d - s.radius < radius + 0.5 * cell {
                touching.push(((foot - p) / d.max(1e-9), s.powered.is_some()));
            }
            d - s.hard >= radius - give - 0.5 * cell
        });
        map.grip[k] = map.free[k]
            && touching
                .iter()
                .any(|(a, on)| *on && touching.iter().any(|(b, _)| a.dot(b) < -0.3));
    }
    let gap = 3.5 * radius;
    let (from, reached) = match start {
        Some(s) => {
            let q = (s - low) / cell;
            let k = q.x.round() as usize + wide * q.y.round() as usize;
            map.free[k] = true;
            (k, map.spread(k, gap))
        }
        None => {
            // From anywhere in the group with the most grip, twice as far as possible.
            let mut left: Vec<usize> = (0..wide * tall).filter(|k| map.grip[*k]).collect();
            let mut best: (usize, Option<usize>) = (0, None);
            for _ in 0..8 {
                let Some(k) = left.first().copied() else {
                    break;
                };
                let reached = map.spread(k, gap);
                let before = left.len();
                left.retain(|k| reached[*k].is_none());
                if before - left.len() > best.0 {
                    best = (before - left.len(), map.farthest(&reached, |_, way| way));
                }
            }
            let k = best.1?;
            (k, map.spread(k, gap))
        }
    };
    // From the floor in front a piece goes in, and maybe up. Between two rollers there is often a
    // way back out over the first, which is longer.
    let mut k = map.farthest(&reached, |p, way| match start {
        Some(s) => s.x - p.x + 0.5 * p.y,
        None => way,
    })?;
    let mut points = vec![map.at(k)];
    while k != from {
        k = reached[k]?.0;
        points.push(map.at(k));
    }
    points.reverse();
    // The grid only knows eight directions.
    let n = points.len();
    let span = 4;
    let points: Vec<V2> = (0..n)
        .map(|k| {
            let r = span.min(k).min(n - 1 - k);
            points[k - r..=k + r].iter().sum::<V2>() / (2 * r + 1) as f64
        })
        .collect();
    (points.len() > 1).then_some(Way { points })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wall(from: [f64; 2], to: [f64; 2]) -> Surface {
        Surface {
            from: from.into(),
            to: to.into(),
            radius: 0.,
            hard: 0.,
            powered: None,
        }
    }
    fn roller(at: [f64; 2], radius: f64, id: usize) -> Surface {
        Surface {
            from: at.into(),
            to: at.into(),
            radius,
            hard: radius - 0.01,
            powered: Some(id),
        }
    }
    #[test]
    fn the_way_runs_between_rollers_and_what_is_opposite_them() {
        // Two rollers over a floor plate, too far apart to hand over directly to a small piece,
        // and a loose wall behind them that offers no grip.
        let all = [
            wall([-1., 0.], [1., 0.]),
            wall([-1., 0.4], [1., 0.4]),
            roller([0., 0.17], 0.03, 0),
            roller([0.2, 0.17], 0.03, 1),
        ];
        let way = find(&all, 0.075, 0.02, None).unwrap();
        let (a, b) = (way.points[0], *way.points.last().unwrap());
        assert!((a.x - b.x).abs() > 0.2 && (a.y - 0.07).abs() < 0.02);
        assert!(way.points.iter().all(|p| p.y < 0.09));
        assert_eq!(way.touched(&all, 0.075).len(), 2);
        // From a start on the right it ends on the left.
        let way = find(&all, 0.075, 0.02, Some(V2::new(0.35, 0.076))).unwrap();
        assert!(way.points[0].x > 0.3 && way.points.last().unwrap().x < 0.05);
        assert!(way.heading(way.points.len() / 2).x < -0.9);
        // Nothing grips a piece that is too small, and a wall across the way ends it.
        assert!(find(&all, 0.04, 0.01, None).is_none());
        let mut shut: Vec<Surface> = all.into_iter().collect();
        shut.push(wall([0.1, 0.], [0.1, 0.4]));
        let way = find(&shut, 0.075, 0.02, Some(V2::new(0.35, 0.076))).unwrap();
        assert!(way.points.iter().all(|p| p.x > 0.1));
    }
}
