//! The parts of an imported robot that move in a match (`RobotCad::moving`), from the joints,
//! roles and travel limits its setup already has. Nothing is guessed here: a joint without
//! travel limits stays stowed, and a note says so.
//!
//! The solids of a moving part are coarser than the chassis': the part is cut into slabs along
//! its longest side and each slab becomes one convex solid, so a hollow or a bend within a
//! slab is filled in. A part is never smaller in a match than in the CAD, and can be up to a
//! slab's cross section larger.
use super::*;
use crate::model::encloses;

type P = Vector3<f32>;
/// Most moving parts a robot carries, and most solids each.
pub(crate) const PARTS: usize = 8;
const SOLIDS: usize = 8;
const POINTS: usize = 32;
/// Shortest slab, m: thinner slabs add solids without adding shape. Estimate.
const SLAB: f32 = 0.12;
/// Each solid is grown by this, m, so a sheet has a thickness. The same as the chassis solids.
const PAD: f32 = 0.005;

/// Directions over the sphere: the 26 of a cube's faces, edges and corners, so a box keeps its
/// corners, and six more between them.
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
    for (a, b) in [(1., 0.4), (0.4, 1.)] {
        out.push(P::new(a, b, 0.).normalize());
        out.push(P::new(a, 0., b).normalize());
        out.push(P::new(0., a, b).normalize());
    }
    out.truncate(POINTS);
    out
}
/// The points of `all` farthest along each direction, each once, in a fixed order.
fn extremes(all: &[P], dirs: &[P]) -> Vec<P> {
    let mut picked: Vec<usize> = vec![];
    for d in dirs {
        let best = (0..all.len())
            .max_by(|a, b| all[*a].dot(d).total_cmp(&all[*b].dot(d)).then(b.cmp(a)))
            .unwrap();
        if !picked.iter().any(|k| (all[*k] - all[best]).norm() < 1e-4) {
            picked.push(best);
        }
    }
    picked.sort_unstable();
    picked.into_iter().map(|k| all[k]).collect()
}
/// Convex solids that together hold every point: three points a triangle.
fn slabs(inside: &[P]) -> Vec<Vec<V>> {
    if inside.is_empty() {
        return vec![];
    }
    let lo = inside.iter().fold(P::repeat(f32::MAX), |a, p| a.inf(p));
    let hi = inside.iter().fold(P::repeat(f32::MIN), |a, p| a.sup(p));
    let long = (0..3)
        .max_by(|a, b| (hi[*a] - lo[*a]).total_cmp(&(hi[*b] - lo[*b])))
        .unwrap();
    let count = (((hi[long] - lo[long]) / SLAB).ceil() as usize).clamp(1, SOLIDS);
    let width = ((hi[long] - lo[long]) / count as f32).max(1e-6);
    let dirs = directions();
    let grow: Vec<P> = (0..8)
        .map(|k| P::from_fn(|i, _| if k >> i & 1 == 0 { -PAD } else { PAD }))
        .collect();
    // Triangles come three points at a time; one that spans slabs is given to each it touches.
    let mut cells: Vec<Vec<P>> = vec![vec![]; count];
    for t in inside.chunks(3) {
        let slab = |p: &P| (((p[long] - lo[long]) / width) as usize).min(count - 1);
        let (a, b) = t
            .iter()
            .fold((count, 0), |(a, b), p| (a.min(slab(p)), b.max(slab(p))));
        for (n, cell) in cells.iter_mut().enumerate().take(b + 1).skip(a) {
            let (from, to) = (
                lo[long] + width * n as f32,
                lo[long] + width * (n + 1) as f32,
            );
            cell.extend(t.iter().map(|p| {
                let mut q = *p;
                q[long] = q[long].clamp(from, to);
                q
            }));
        }
    }
    cells
        .iter()
        .filter(|c| !c.is_empty())
        .filter_map(|c| {
            let grown: Vec<P> = extremes(c, &dirs)
                .iter()
                .flat_map(|p| grow.iter().map(move |g| p + g))
                .collect();
            let solid: Vec<V> = extremes(&grown, &dirs)
                .iter()
                // Tenths of a millimetre keep the season file small.
                .map(|p| [p.x, p.y, p.z].map(|x| (x * 1e4).round() / 1e4))
                .collect();
            (solid.len() >= 4 && encloses(&solid)).then_some(solid)
        })
        .collect()
}

/// The moving parts for `joints` (robot frame, each after the one it rides on, as `derive`
/// writes them). `mesh` gives the triangles of one part in the robot frame, three points each,
/// and nothing for a part that is left out. `half` is half the robot's size.
pub(super) fn derive(
    joints: &[CadJoint],
    half: V,
    notes: &mut Vec<String>,
    mesh: impl Fn(u32) -> Vec<V>,
) -> Vec<CadMoving> {
    let half = P::from(half);
    // Which entry of the result each joint became.
    let mut entry: Vec<Option<usize>> = vec![None; joints.len()];
    let mut out: Vec<CadMoving> = vec![];
    let mut unlimited = vec![];
    let mut dropped = vec![];
    for (k, j) in joints.iter().enumerate() {
        if !CadMoving::moves(j.role) {
            continue;
        }
        let Some([lo, hi]) = j.limits.filter(|[lo, hi]| hi - lo > 1e-3) else {
            unlimited.push(j.name.clone());
            continue;
        };
        if out.len() >= PARTS {
            dropped.push(j.name.clone());
            continue;
        }
        // Its own parts and those of everything that rides on it without moving in a match
        // itself (a roller on the arm that swings it out).
        let own = |i: usize| {
            CadMoving::moves(joints[i].role)
                && joints[i].limits.is_some_and(|[lo, hi]| hi - lo > 1e-3)
        };
        let rides = |i: usize| {
            std::iter::successors(Some(i), |n| joints[*n].parent.filter(|_| !own(*n)))
                .any(|n| n == k)
        };
        let points: Vec<P> = (k..joints.len())
            .filter(|i| rides(*i))
            .flat_map(|i| joints[i].parts.iter())
            .flat_map(|[a, b]| *a..=*b)
            .flat_map(&mesh)
            .map(P::from)
            .collect();
        // The nearest joint below it that moves in a match carries it.
        let parent = std::iter::successors(j.parent, |p| joints[*p].parent).find_map(|p| entry[p]);
        let mut next = CadMoving {
            name: j.name.chars().take(64).collect(),
            kind: j.kind,
            role: j.role,
            origin: j.origin,
            axis: j.axis,
            stowed: 0.,
            extended: 0.,
            parent,
            joint: Some(k),
            solids: vec![],
        };
        // Stowed is the end of the travel, or the position drawn, where the part sticks out of
        // the robot's size least: an intake drawn folded out is stowed at its other end. The
        // travel's end farther from there is fully out.
        let carried = (parent.map(|p| crate::cad::moving_poses(&out, &vec![0.; out.len()])[p]))
            .unwrap_or_else(Isometry3::identity);
        let outside = |q: f32| {
            let pose = carried * next.motion(q);
            points
                .iter()
                .map(|p| {
                    let v = pose * rapier3d::na::Point3::from(*p);
                    (0..3).fold(0f32, |m, i| m.max(v[i].abs() - half[i]))
                })
                .fold(0f32, f32::max)
        };
        let drawn = 0f32.clamp(lo, hi);
        let stowed = [drawn, lo, hi]
            .into_iter()
            .min_by(|a, b| {
                // To the millimetre, so a tie goes to the position drawn.
                let mm = |q: f32| (outside(q) * 1000.).round() as i64;
                mm(*a).cmp(&mm(*b))
            })
            .unwrap();
        let extended = if (hi - stowed).abs() >= (lo - stowed).abs() {
            hi
        } else {
            lo
        };
        // What still shows outside the robot's size when stowed is cut off there, as the
        // chassis solids are: the stowed robot is the box the rest of the engine plans with.
        let fold = carried * next.motion(stowed);
        let cut: Vec<P> = points
            .iter()
            .map(|p| {
                let v = fold * rapier3d::na::Point3::from(*p);
                let kept = P::from_fn(|i, _| v[i].clamp(PAD - half[i], half[i] - PAD));
                (fold.inverse() * rapier3d::na::Point3::from(kept)).coords
            })
            .collect();
        (next.stowed, next.extended, next.solids) = (stowed, extended, slabs(&cut));
        if next.solids.is_empty() {
            dropped.push(j.name.clone());
            continue;
        }
        entry[k] = Some(out.len());
        out.push(next);
    }
    if !out.is_empty() {
        let names: Vec<&str> = out.iter().map(|m| m.name.as_str()).collect();
        notes.push(format!(
            "{} in a match and {} where {}: {}. Stowed is the end of the travel where the part fits inside the robot's size, and the other end is fully out. The shape of a moving part is coarser than the chassis': hollows within it are filled in.",
            if out.len() == 1 { "One part moves" } else { "These parts move" },
            if out.len() == 1 { "collides" } else { "collide" },
            if out.len() == 1 { "it is" } else { "they are" },
            names.join(", ")
        ));
    }
    if !unlimited.is_empty() {
        notes.push(format!(
            "{} {} no travel limits in the CAD, so {} stowed in matches and never in the way when out. Add limits to the mate, or to the joint in the setup, and import again.",
            unlimited.join(", "),
            if unlimited.len() == 1 { "has" } else { "have" },
            if unlimited.len() == 1 { "it stays" } else { "they stay" },
        ));
    }
    if !dropped.is_empty() {
        notes.push(format!(
            "{} could not be made a moving part (no shape of its own, or more than {PARTS} moving parts), so it stays stowed in matches.",
            dropped.join(", ")
        ));
    }
    out
}
