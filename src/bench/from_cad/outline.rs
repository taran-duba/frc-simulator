//! The outline a part throws on the side view, from its mesh: a silhouette, holes filled in,
//! simplified to few points that lie on the part itself.
use crate::bench::solve::V2;
use std::collections::{BTreeMap, BTreeSet};

/// Most points one outline keeps.
const MOST: usize = 32;
/// A shadow smaller than this both ways cannot stop a piece, m.
const TINY: f64 = 0.004;

fn cross(a: V2, b: V2) -> f64 {
    a.x * b.y - a.y * b.x
}
pub fn foot(p: V2, a: V2, b: V2) -> V2 {
    let along = b - a;
    a + along * ((p - a).dot(&along) / along.norm_squared().max(1e-18)).clamp(0., 1.)
}
/// Least and greatest corner.
pub fn bounds(points: impl Iterator<Item = V2>) -> Option<[V2; 2]> {
    points
        .map(|p| [p, p])
        .reduce(|[a, b], [c, d]| [a.inf(&c), b.sup(&d)])
}
fn edges(face: &[V2]) -> impl Iterator<Item = (V2, V2)> + '_ {
    (0..face.len()).map(|k| (face[k], face[(k + 1) % face.len()]))
}

/// Outlines of the union of these convex faces, counter-clockwise, largest first.
pub fn outlines(faces: &[Vec<V2>]) -> Vec<Vec<V2>> {
    let Some([low, high]) = bounds(faces.iter().flatten().copied()) else {
        return vec![];
    };
    let size = (high - low).max();
    // Fine, but never more than 2,000 cells across.
    let cell = (size / 400.).clamp(0.0005, 0.003).max(size / 2000.);
    // Two cells of nothing all round, so the outside is one region.
    let low = low - V2::repeat(2. * cell);
    let wide = ((high.x - low.x) / cell) as usize + 3;
    let tall = ((high.y - low.y) / cell) as usize + 3;
    let at = |p: V2| {
        let q = (p - low) / cell;
        (q.x as usize).min(wide - 1) + wide * (q.y as usize).min(tall - 1)
    };
    let mut full = vec![false; wide * tall];
    for face in faces {
        // Faces seen edge on are only lines here, so every edge is drawn.
        for (a, b) in edges(face) {
            let steps = ((b - a).norm() / (cell / 2.)).ceil().max(1.) as usize;
            for k in 0..=steps {
                full[at(a + (b - a) * (k as f64 / steps as f64))] = true;
            }
        }
        let area: f64 = edges(face)
            .map(|(a, b)| cross(a - face[0], b - face[0]))
            .sum();
        if area.abs() < cell * cell {
            continue;
        }
        let [a, b] = bounds(face.iter().copied()).unwrap().map(at);
        for j in a / wide..=b / wide {
            for i in a % wide..=b % wide {
                let p = low + V2::new(i as f64 + 0.5, j as f64 + 0.5) * cell;
                full[i + wide * j] |=
                    edges(face).all(|(a, b)| cross(b - a, p - a) * area.signum() >= 0.);
            }
        }
    }
    let mut outside = vec![false; wide * tall];
    let mut queue = vec![0];
    outside[0] = true;
    while let Some(k) = queue.pop() {
        let (i, j) = (k % wide, k / wide);
        for (ok, n) in [
            (i > 0, k.wrapping_sub(1)),
            (i + 1 < wide, k + 1),
            (j > 0, k.wrapping_sub(wide)),
            (j + 1 < tall, k + wide),
        ] {
            if ok && !outside[n] && !full[n] {
                outside[n] = true;
                queue.push(n);
            }
        }
    }
    let mut out: Vec<Vec<V2>> = loops(&outside, wide, tall)
        .into_iter()
        .map(|l| {
            l.into_iter()
                .map(|(i, j)| low + V2::new(i as f64, j as f64) * cell)
                .collect::<Vec<V2>>()
        })
        .filter(|l| {
            let [a, b] = bounds(l.iter().copied()).unwrap();
            (b - a).max() - 2. * cell >= TINY
        })
        .map(|l| settle(simplify(&l, (1.2 * cell).max(0.001)), faces))
        .collect();
    let area = |l: &Vec<V2>| edges(l).map(|(a, b)| cross(a, b)).sum::<f64>().abs();
    out.sort_by(|a, b| area(b).total_cmp(&area(a)));
    out
}
/// The borders between solid and outside cells, solid on the left. Cells that meet at a corner
/// only belong to one border.
fn loops(outside: &[bool], wide: usize, tall: usize) -> Vec<Vec<(usize, usize)>> {
    let mut next: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for j in 1..tall - 1 {
        for i in 1..wide - 1 {
            let k = i + wide * j;
            if outside[k] {
                continue;
            }
            for (open, from, to) in [
                (outside[k - wide], (i, j), (i + 1, j)),
                (outside[k + 1], (i + 1, j), (i + 1, j + 1)),
                (outside[k + wide], (i + 1, j + 1), (i, j + 1)),
                (outside[k - 1], (i, j + 1), (i, j)),
            ] {
                if open {
                    next.entry(from).or_default().push(to);
                }
            }
        }
    }
    let mut out = vec![];
    while let Some(start) = next.keys().next().copied() {
        let (mut points, mut at, mut came) = (vec![], start, (0i64, 0i64));
        while let Some(ways) = next.get_mut(&at) {
            let step = |to: &(usize, usize)| (to.0 as i64 - at.0 as i64, to.1 as i64 - at.1 as i64);
            // Turning right at a corner keeps cells that touch there together.
            let k = (0..ways.len())
                .min_by_key(|k| {
                    let s = step(&ways[*k]);
                    came.0 * s.1 - came.1 * s.0
                })
                .unwrap();
            let to = ways.swap_remove(k);
            let went = step(&to);
            if ways.is_empty() {
                next.remove(&at);
            }
            if went != came {
                points.push(at);
            }
            (came, at) = (went, to);
        }
        out.push(points);
    }
    out
}
/// Douglas-Peucker round a closed line, coarser until few enough points are left.
fn simplify(line: &[V2], mut tolerance: f64) -> Vec<V2> {
    let far = (0..line.len())
        .max_by(|a, b| {
            let d = |k: usize| (line[k] - line[0]).norm();
            d(*a).total_cmp(&d(*b))
        })
        .unwrap_or(0);
    loop {
        let mut keep = BTreeSet::from([0, far]);
        let mut spans = vec![(0, far), (far, line.len())];
        while let Some((a, b)) = spans.pop() {
            let end = line[b % line.len()];
            let worst = (a + 1..b)
                .map(|k| (k, (line[k] - foot(line[k], line[a], end)).norm()))
                .fold((0, 0.), |x, y| if y.1 > x.1 { y } else { x });
            if worst.1 > tolerance {
                keep.insert(worst.0);
                spans.extend([(a, worst.0), (worst.0, b)]);
            }
        }
        if keep.len() <= MOST {
            return keep.into_iter().map(|k| line[k]).collect();
        }
        tolerance *= 1.4;
    }
}
/// Moves each point from the edge of its grid cell onto the part, and drops doubles.
fn settle(line: Vec<V2>, faces: &[Vec<V2>]) -> Vec<V2> {
    let mut out: Vec<V2> = vec![];
    for p in line {
        let q = faces
            .iter()
            .flat_map(|f| edges(f))
            .map(|(a, b)| foot(p, a, b))
            .min_by(|a, b| (a - p).norm_squared().total_cmp(&(b - p).norm_squared()))
            .unwrap_or(p);
        if out.iter().all(|o| (o - q).norm() > 0.0005) {
            out.push(q);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<V2> {
        [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
            .map(|[a, b]| V2::new(a, b))
            .into()
    }
    #[test]
    fn an_outline_lies_on_the_part_and_stays_short() {
        // An L of two overlapping plates, 3 mm thick, tilted a little.
        let turn = |p: &V2| V2::new(p.x * 0.995 - p.y * 0.0998, p.x * 0.0998 + p.y * 0.995);
        let faces: Vec<Vec<V2>> = [rect(0., 0., 0.4, 0.003), rect(0., 0., 0.003, 0.2)]
            .iter()
            .map(|f| f.iter().map(turn).collect())
            .collect();
        let out = outlines(&faces);
        assert_eq!(out.len(), 1);
        assert!((6..=8).contains(&out[0].len()), "{:?}", out[0]);
        for corner in [[0.4, 0.], [0.4, 0.003], [0., 0.2], [0.003, 0.2]] {
            let c = turn(&V2::new(corner[0], corner[1]));
            let off = out[0].iter().map(|p| (p - c).norm()).fold(1., f64::min);
            assert!(off < 0.0015, "{corner:?} is off by {off}");
        }
    }
    #[test]
    fn edge_on_faces_make_a_solid_outline_and_separate_shadows_stay_apart() {
        // The four sides of a block seen from the end, as lines, and a second block of faces.
        let r = rect(0., 0., 0.05, 0.03);
        let mut faces: Vec<Vec<V2>> = edges(&r).map(|(a, b)| vec![a, b]).collect();
        faces.push(rect(0.2, 0., 0.1, 0.1));
        faces.push(rect(0.5, 0.5, 0.001, 0.001));
        let out = outlines(&faces);
        assert_eq!(out.len(), 2, "a speck is left out");
        assert_eq!((out[0].len(), out[1].len()), (4, 4));
        // A circle keeps few points.
        let round: Vec<V2> = (0..90)
            .map(|k| (k as f64 * std::f64::consts::TAU / 90.).sin_cos())
            .map(|(s, c)| V2::new(c, s) * 0.3)
            .collect();
        let n = outlines(&[round])[0].len();
        assert!((12..=MOST).contains(&n), "{n}");
    }
}
