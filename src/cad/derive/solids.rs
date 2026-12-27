//! Convex solids around a triangle mesh: few enough to collide quickly, tight enough that the
//! open space of a frame stays open. The mesh is cut into small cells, each cell becomes the
//! convex hull of what it holds, and neighbours are merged while that adds little volume.
use rapier3d::{
    na::{Point3, Vector3},
    parry::transformation::try_convex_hull,
};
use std::collections::{BTreeMap, BTreeSet};

type P = Vector3<f32>;
/// Cell edge, m. Gaps narrower than this may be filled.
const CELL: f32 = 0.1;
/// Every solid is grown by this much, m, so sheet metal has a thickness and the points left out
/// to simplify a curve stay inside. Also the largest error on a clearance to a flat face.
pub(super) const PAD: f32 = 0.005;
const SOLIDS: usize = 48;
const POINTS: usize = 32;

struct Piece {
    points: Vec<P>,
    lo: P,
    hi: P,
    volume: f32,
    /// Volume of the cells it was made of. The rest is space a merge filled in.
    filled: f32,
}
fn bounds(points: &[P]) -> (P, P) {
    points
        .iter()
        .fold((P::repeat(f32::MAX), P::repeat(f32::MIN)), |(lo, hi), p| {
            (lo.inf(p), hi.sup(p))
        })
}
fn corners(lo: &P, hi: &P) -> Vec<P> {
    (0..8)
        .map(|k| P::from_fn(|i, _| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
        .collect()
}
fn hull(points: &[P]) -> Option<(Vec<P>, Vec<[u32; 3]>)> {
    let points: Vec<_> = points.iter().map(|p| Point3::from(*p)).collect();
    let (v, f) = try_convex_hull(&points).ok()?;
    Some((v.iter().map(|p| p.coords).collect(), f))
}
fn volume((v, f): &(Vec<P>, Vec<[u32; 3]>)) -> f32 {
    let o = v[0];
    f.iter()
        .map(|[a, b, c]| {
            (v[*a as usize] - o)
                .cross(&(v[*b as usize] - o))
                .dot(&(v[*c as usize] - o))
        })
        .sum::<f32>()
        .abs()
        / 6.
}
/// Directions spread over the sphere: the 26 of a cube's faces, edges and corners, so boxes
/// keep their exact corners, and an even spiral between them.
fn directions() -> Vec<P> {
    let mut out = vec![];
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                if (x, y, z) != (0, 0, 0) {
                    out.push(P::new(x as f32, y as f32, z as f32).normalize());
                }
            }
        }
    }
    let turn = std::f32::consts::PI * (3. - 5f32.sqrt());
    out.extend((0..100).map(|k| {
        let z = 1. - (2 * k + 1) as f32 / 100.;
        let r = (1. - z * z).sqrt();
        let (sin, cos) = (k as f32 * turn).sin_cos();
        P::new(r * cos, r * sin, z)
    }));
    out
}
/// The points farthest out in each direction, in a stable order.
fn extremes(points: &[P], dirs: &[P]) -> Vec<P> {
    if points.len() <= 24 {
        return points.to_vec();
    }
    let keep: BTreeSet<usize> = dirs
        .iter()
        .map(|d| {
            let mut best = (f32::MIN, 0);
            for (i, p) in points.iter().enumerate() {
                let far = p.dot(d);
                if far > best.0 {
                    best = (far, i);
                }
            }
            best.1
        })
        .collect();
    keep.into_iter().map(|i| points[i]).collect()
}
impl Piece {
    fn new(points: Vec<P>, dirs: &[P]) -> Self {
        let points = extremes(&points, dirs);
        let (lo, hi) = bounds(&points);
        let (points, volume) = match hull(&points) {
            Some(h) if volume(&h) > 0. => {
                let v = volume(&h);
                (h.0, v)
            }
            // Points the hull code cannot order: their box holds them all the same.
            _ => (corners(&lo, &hi), (hi - lo).product()),
        };
        Self {
            points,
            lo,
            hi,
            volume,
            filled: volume,
        }
    }
    fn with(&self, other: &Self, dirs: &[P]) -> Self {
        let mut points = self.points.clone();
        points.extend(&other.points);
        Self {
            filled: self.filled + other.filled,
            ..Self::new(points, dirs)
        }
    }
    fn near(&self, other: &Self, gap: f32) -> bool {
        (0..3).all(|k| self.lo[k] <= other.hi[k] + gap && other.lo[k] <= self.hi[k] + gap)
    }
}
/// The part of a convex polygon where `sign * p[k] <= sign * at`.
pub(super) fn cut(poly: &[P], k: usize, at: f32, sign: f32) -> Vec<P> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, p) in poly.iter().enumerate() {
        let q = &poly[(i + 1) % poly.len()];
        let (a, b) = ((p[k] - at) * sign, (q[k] - at) * sign);
        if a <= 0. {
            out.push(*p);
        }
        if (a < 0. && b > 0.) || (a > 0. && b < 0.) {
            let mut x = p + (q - p) * (a / (a - b));
            x[k] = at;
            out.push(x);
        }
    }
    out
}
/// Convex solids that together hold every triangle inside the region `lo` to `hi`, at most 48
/// of 4 to 32 points. What lies outside the region is cut off.
pub(super) fn wrap(triangles: impl Iterator<Item = [P; 3]>, lo: P, hi: P) -> Vec<Vec<[f32; 3]>> {
    let (lo, hi) = (lo.add_scalar(PAD), hi.add_scalar(-PAD));
    if (0..3).any(|k| hi[k] <= lo[k]) {
        return vec![];
    }
    let dirs = directions();
    let count: [i32; 3] = std::array::from_fn(|k| ((hi[k] - lo[k]) / CELL).ceil().max(1.) as i32);
    let side = P::from_fn(|k, _| (hi[k] - lo[k]) / count[k] as f32);
    let cell = |v: f32, k: usize| (((v - lo[k]) / side[k]) as i32).clamp(0, count[k] - 1);
    let mut cells: BTreeMap<[i32; 3], Vec<P>> = BTreeMap::new();
    let mut put = |key: [i32; 3], points: &[P]| {
        let list = cells.entry(key).or_default();
        list.extend(points);
        if list.len() > 2048 {
            *list = extremes(list, &dirs);
        }
    };
    for t in triangles {
        let (a, b) = bounds(&t);
        if (0..3).any(|k| a[k] > hi[k] || b[k] < lo[k]) {
            continue;
        }
        let inside = (0..3).all(|k| a[k] >= lo[k] && b[k] <= hi[k]);
        let (from, to): ([i32; 3], [i32; 3]) = (
            std::array::from_fn(|k| cell(a[k], k)),
            std::array::from_fn(|k| cell(b[k], k)),
        );
        if inside && from == to {
            put(from, &t);
            continue;
        }
        let mut poly = t.to_vec();
        for k in 0..3 {
            poly = cut(&cut(&poly, k, hi[k], 1.), k, lo[k], -1.);
        }
        for x in from[0]..=to[0] {
            let edge = |i: i32, k: usize| lo[k] + side[k] * i as f32;
            let px = cut(&cut(&poly, 0, edge(x + 1, 0), 1.), 0, edge(x, 0), -1.);
            if px.is_empty() {
                continue;
            }
            for y in from[1]..=to[1] {
                let py = cut(&cut(&px, 1, edge(y + 1, 1), 1.), 1, edge(y, 1), -1.);
                if py.is_empty() {
                    continue;
                }
                for z in from[2]..=to[2] {
                    let pz = cut(&cut(&py, 2, edge(z + 1, 2), 1.), 2, edge(z, 2), -1.);
                    if !pz.is_empty() {
                        put([x, y, z], &pz);
                    }
                }
            }
        }
    }
    let grow = corners(&P::repeat(-PAD), &P::repeat(PAD));
    let pieces = cells
        .into_values()
        .map(|points| {
            let grown = extremes(&points, &dirs)
                .iter()
                .flat_map(|p| grow.iter().map(move |g| p + g))
                .collect();
            Piece::new(grown, &dirs)
        })
        .collect();
    merge(pieces, &dirs)
        .iter()
        .map(|p| simplify(p, &dirs))
        .collect()
}
/// Merges neighbours, cheapest first, until few enough are left and any further merge would
/// fill in open space.
fn merge(pieces: Vec<Piece>, dirs: &[P]) -> Vec<Piece> {
    let mut pieces: Vec<Option<Piece>> = pieces.into_iter().map(Some).collect();
    let mut left = pieces.len();
    let mut gap = 0.02;
    loop {
        // Added volume in cubic millimetres, so the order is exact; then the two pieces.
        let mut queue: BTreeSet<(i64, usize, usize)> = BTreeSet::new();
        let cost = |a: &Piece, b: &Piece| -> i64 {
            ((a.with(b, dirs).volume - a.volume - b.volume) * 1e9) as i64
        };
        for i in 0..pieces.len() {
            for j in 0..i {
                if let (Some(a), Some(b)) = (&pieces[i], &pieces[j]) {
                    if a.near(b, gap) {
                        queue.insert((cost(a, b), j, i));
                    }
                }
            }
        }
        while let Some((_, i, j)) = queue.pop_first() {
            let (Some(a), Some(b)) = (&pieces[i], &pieces[j]) else {
                continue;
            };
            let both = a.with(b, dirs);
            let wasted = both.volume - both.filled;
            if left <= SOLIDS && wasted > (0.03 * both.volume).max(1e-5) {
                continue;
            }
            pieces[i] = None;
            pieces[j] = None;
            left -= 1;
            let n = pieces.len();
            for (k, other) in pieces.iter().enumerate() {
                if let Some(o) = other.as_ref().filter(|o| o.near(&both, gap)) {
                    queue.insert((cost(&both, o), k, n));
                }
            }
            pieces.push(Some(both));
        }
        if left <= SOLIDS {
            return pieces.into_iter().flatten().collect();
        }
        // Too many separate islands: look farther for partners.
        gap = gap * 2. + 0.02;
    }
}
/// At most 32 of a piece's points, picked one at a time by how far each still sticks out.
fn simplify(p: &Piece, dirs: &[P]) -> Vec<[f32; 3]> {
    let plain = |v: &[P]| v.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>();
    if p.points.len() <= POINTS {
        return plain(&p.points);
    }
    // The cube directions come first and span all three axes.
    let mut kept = extremes(&p.points, &dirs[..26]);
    kept.truncate(POINTS);
    while kept.len() < POINTS {
        let Some((v, f)) = hull(&kept) else {
            break;
        };
        let middle = v.iter().sum::<P>() / v.len() as f32;
        let planes: Vec<(P, f32)> = f
            .iter()
            .filter_map(|[a, b, c]| {
                let (a, b, c) = (v[*a as usize], v[*b as usize], v[*c as usize]);
                let n = (b - a).cross(&(c - a)).try_normalize(1e-12)?;
                let n = if n.dot(&(middle - a)) > 0. { -n } else { n };
                Some((n, n.dot(&a)))
            })
            .collect();
        let out = |p: &P| {
            planes
                .iter()
                .map(|(n, d)| n.dot(p) - d)
                .fold(f32::MIN, f32::max)
        };
        let far = p
            .points
            .iter()
            .map(|p| (out(p), p))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match far {
            Some((d, q)) if d > 0.0005 => kept.push(*q),
            _ => break,
        }
    }
    if crate::model::encloses(&plain(&kept)) {
        plain(&kept)
    } else {
        plain(&corners(&p.lo, &p.hi))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rapier3d::parry::{
        query::PointQuery,
        shape::{ConvexPolyhedron, Cuboid},
    };
    /// Box triangles turned about Y by `lean`, centred at `at`.
    fn bar(size: [f32; 3], at: [f32; 3], lean: f32) -> Vec<[P; 3]> {
        let (v, f) = Cuboid::new(P::from(size) / 2.).to_trimesh();
        let turn = rapier3d::na::Rotation3::from_euler_angles(0., lean, 0.);
        f.iter()
            .map(|t| t.map(|i| turn * v[i as usize].coords + P::from(at)))
            .collect()
    }
    fn holds(solids: &[Vec<[f32; 3]>], p: P) -> bool {
        solids.iter().any(|s| {
            let points: Vec<_> = s.iter().map(|v| Point3::from(*v)).collect();
            ConvexPolyhedron::from_convex_hull(&points)
                .unwrap()
                .contains_local_point(&p.into())
        })
    }
    #[test]
    fn a_frame_stays_open_and_every_surface_is_covered() {
        // Two leaning masts, a cross beam on top and a plate at the back.
        let mut mesh = vec![];
        for y in [-0.3, 0.3] {
            mesh.extend(bar([0.05, 0.05, 1.], [0., y, 0.], 0.2));
        }
        mesh.extend(bar([0.05, 0.65, 0.05], [0.095, 0., 0.47], 0.));
        mesh.extend(bar([0.003, 0.5, 0.4], [-0.35, 0., -0.2], 0.));
        let (lo, hi) = (P::new(-0.4, -0.4, -0.5), P::new(0.4, 0.4, 0.5));
        let solids = wrap(mesh.iter().copied(), lo, hi);
        assert!(solids.len() <= 16, "{}", solids.len());
        for s in &solids {
            assert!((4..=32).contains(&s.len()) && crate::model::encloses(s));
            assert!(s
                .iter()
                .all(|v| v.iter().zip(hi.iter()).all(|(x, h)| x.abs() <= h + 1e-4)));
        }
        for t in &mesh {
            for k in 0..20 {
                let (u, v) = ((k % 5) as f32 / 5., (k / 5) as f32 / 5.);
                let (u, v) = if u + v > 1. { (1. - u, 1. - v) } else { (u, v) };
                let p = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
                if (0..3).all(|i| p[i] >= lo[i] + PAD && p[i] <= hi[i] - PAD) {
                    assert!(holds(&solids, p), "{p}");
                }
            }
        }
        // Under the beam, between the masts, nothing is there.
        for x in [-0.2, 0., 0.05, 0.1] {
            for z in [-0.3, 0., 0.3, 0.42] {
                assert!(!holds(&solids, P::new(x, 0., z)), "{x} {z} is filled");
            }
        }
    }
    #[test]
    fn many_scattered_parts_still_fit_the_budget() {
        let mut mesh = vec![];
        for k in 0..3000 {
            let f = |m: usize| ((k * m) % 997) as f32 / 997. - 0.5;
            mesh.extend(bar(
                [0.02, 0.004, 0.03],
                [f(31) * 0.8, f(57) * 0.8, f(101)],
                f(7),
            ));
        }
        let solids = wrap(mesh.iter().copied(), P::repeat(-0.5), P::repeat(0.5));
        assert!((1..=48).contains(&solids.len()));
        assert!(solids.iter().all(|s| s.len() <= 32));
    }
}
