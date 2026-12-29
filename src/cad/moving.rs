//! The parts of an imported robot that move in a match (`RobotCad::moving`), from the joints,
//! roles and travel limits its setup already has. A joint that cannot be made a moving part
//! (no travel limits, a travel that is not possible) stays stowed and a note names it and says
//! what to change: one joint never fails the import.
//!
//! It works in two steps, because the robot's height depends on the result. `plan` runs before
//! the robot is measured and decides which end of each travel is stowed. `finish` runs after
//! and writes the entries in the robot's frame.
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

/// One joint that will move in a match, before the robot is measured. Everything is in the
/// frame the CAD was turned to (X forward, Z up), not yet moved to the robot's middle.
pub(super) struct Planned {
    /// Index into the joints `plan` was given.
    pub joint: usize,
    stowed: f32,
    extended: f32,
    /// The earlier entry it rides on.
    parent: Option<usize>,
    /// Its triangles as drawn, three points each.
    points: Vec<P>,
    /// The part ids it is made of. They are no longer part of the chassis.
    pub parts: Vec<u32>,
    /// Its highest point when stowed.
    pub top: f32,
}
fn motion(j: &CadJoint, q: f32) -> Isometry3<f32> {
    let axis = Vector3::from(j.axis);
    match j.kind {
        JointKind::Slider => Translation3::from(axis * q).into(),
        JointKind::Revolute => {
            let turn = UnitQuaternion::from_scaled_axis(axis * q);
            let o = Vector3::from(j.origin);
            Isometry3::from_parts(Translation3::from(o - turn * o), turn)
        }
    }
}
/// Where entry `k` of the plan is carried to when everything it rides on is stowed.
fn carried(joints: &[CadJoint], plan: &[Planned], k: Option<usize>) -> Isometry3<f32> {
    std::iter::successors(k, |i| plan[*i].parent).fold(Isometry3::identity(), |pose, i| {
        motion(&joints[plan[i].joint], plan[i].stowed) * pose
    })
}
fn unit(kind: JointKind) -> &'static str {
    match kind {
        JointKind::Revolute => "rad",
        JointKind::Slider => "m",
    }
}

/// Decides which joints move in a match and which end of each travel is stowed.
///
/// The end comes from the role and the joint, not from how the robot happens to be drawn. An
/// elevator, arm or climber is stowed at the end where its top is lowest. An intake is stowed
/// at the end where it reaches least past the footprint `foot` (least corner, greatest corner;
/// only x and y count). Only on a tie does size decide (the smaller reach from the footprint's
/// middle), and then the end nearer to the drawing. A setup that gives `stowed` for the joint
/// (`wish`, in the order of `joints`) is taken at its word. The other end is fully out.
///
/// `joints` are in the turned frame, each after the one it rides on. `mesh` gives the
/// triangles of one part in that frame, three points each, and nothing for a part left out.
pub(super) fn plan(
    joints: &[CadJoint],
    wish: &[Option<f32>],
    foot: [P; 2],
    floor: f32,
    skip: &[usize],
    notes: &mut Vec<String>,
    mesh: impl Fn(u32) -> Vec<P>,
) -> Vec<Planned> {
    let mut entry: Vec<Option<usize>> = vec![None; joints.len()];
    let mut out: Vec<Planned> = vec![];
    let (mut unlimited, mut shapeless, mut extra, mut chosen) = (vec![], vec![], vec![], vec![]);
    let mut guessed: Vec<String> = vec![];
    let limited =
        |j: &CadJoint| CadMoving::moves(j.role) && j.limits.is_some_and(|[lo, hi]| hi - lo > 1e-3);
    // A joint in `skip` was found not to work as a moving part: it is part of what carries it.
    let limited = |i: usize| limited(&joints[i]) && !skip.contains(&i);
    for (k, j) in joints.iter().enumerate() {
        if !CadMoving::moves(j.role) || skip.contains(&k) {
            continue;
        }
        let Some([lo, hi]) = j.limits.filter(|_| limited(k)) else {
            unlimited.push(j.name.clone());
            continue;
        };
        // A joint position is at most one turn, or 3 m, from the drawing.
        let span = match j.kind {
            JointKind::Revolute => crate::model::MOVING_TURN - 0.01,
            JointKind::Slider => crate::model::MOVING_SLIDE,
        };
        let (lo, hi) = if lo < -span || hi > span {
            let cut = [lo.clamp(-span, span), hi.clamp(-span, span)];
            if cut[1] - cut[0] <= 1e-3 {
                notes.push(format!(
                    "{} has travel limits of {lo} to {hi} {}, all more than {span:.2} from how it is drawn, so it stays stowed in matches. Set limits that include the drawn position.",
                    j.name,
                    unit(j.kind)
                ));
                continue;
            }
            notes.push(format!(
                "{} has travel limits of {lo} to {hi} {}. In matches it moves from {:.2} to {:.2}: no more than {span:.2} from how it is drawn. Set the real end stops on the joint if they are nearer.",
                j.name,
                unit(j.kind),
                cut[0],
                cut[1]
            ));
            (cut[0], cut[1])
        } else {
            (lo, hi)
        };
        if out.len() >= PARTS {
            extra.push(j.name.clone());
            continue;
        }
        // Its own parts and those of everything that rides on it without moving in a match
        // itself (a roller on the arm that swings it out).
        let rides = |i: usize| {
            std::iter::successors(Some(i), |n| joints[*n].parent.filter(|_| !limited(*n)))
                .any(|n| n == k)
        };
        let parts: Vec<u32> = (k..joints.len())
            .filter(|i| *i == k || rides(*i))
            .flat_map(|i| joints[i].parts.iter())
            .flat_map(|[a, b]| *a..=*b)
            .collect();
        let points: Vec<P> = parts.iter().flat_map(|i| mesh(*i)).collect();
        if points.is_empty() {
            shapeless.push(j.name.clone());
            continue;
        }
        // The nearest joint below it that moves in a match carries it.
        let parent = std::iter::successors(j.parent, |p| joints[*p].parent).find_map(|p| entry[p]);
        let base = carried(joints, &out, parent);
        let centre = (foot[0] + foot[1]) / 2.;
        // In millimetres, so a tie is a tie: how far past the footprint, how high, how far
        // from the middle.
        let measure = |q: f32| {
            let pose = base * motion(j, q);
            let (mut past, mut top, mut far, mut low) = (0f32, f32::MIN, 0f32, f32::MAX);
            for p in &points {
                let v = (pose * rapier3d::na::Point3::from(*p)).coords;
                past = past.max(foot[0].x - v.x).max(v.x - foot[1].x);
                past = past.max(foot[0].y - v.y).max(v.y - foot[1].y);
                top = top.max(v.z);
                low = low.min(v.z);
                far = far.max((v - centre).norm());
            }
            [past, top, far, floor - low].map(|x| (x * 1000.).round() as i64)
        };
        let drawn = 0f32.clamp(lo, hi);
        let nearer = |q: f32| ((q - drawn).abs() * 1e4).round() as i64;
        let mut unsure = false;
        let (stowed, why) = match (wish.get(k).copied().flatten(), j.kind) {
            (Some(q), _) => (q.clamp(lo, hi), "as the setup says"),
            // An intake, hinged or sliding, is stowed where it reaches least past the frame.
            // Any other slide is stowed where it is lowest.
            (None, kind) if kind == JointKind::Slider || j.role == JointRole::IntakeDeploy => {
                let key = |q: f32| {
                    let [past, top, far, _] = measure(q);
                    match j.role {
                        JointRole::IntakeDeploy => (past, far, nearer(q)),
                        _ => (top, far, nearer(q)),
                    }
                };
                let end = if key(lo) <= key(hi) { lo } else { hi };
                let why = match j.role {
                    JointRole::IntakeDeploy => "where it reaches least past the frame",
                    _ => "where it is lowest",
                };
                (end, why)
            }
            // A hinged arm or climber: the end that stays inside the frame and over the floor,
            // to 2 cm. It may stow upright, level or hanging, so height says nothing. When
            // both ends are inside, or neither, the drawing decides and the user is asked.
            (None, _) => {
                let inside = |q: f32| {
                    let [past, _, _, under] = measure(q);
                    past <= 20 && under <= 20
                };
                match (inside(lo), inside(hi)) {
                    (true, false) => (lo, "the end that stays inside the frame"),
                    (false, true) => (hi, "the end that stays inside the frame"),
                    _ => {
                        unsure = true;
                        let end = if nearer(lo) <= nearer(hi) { lo } else { hi };
                        (end, "the end nearer to how it is drawn")
                    }
                }
            }
        };
        if unsure {
            guessed.push(j.name.clone());
        }
        let extended = if (hi - stowed).abs() >= (lo - stowed).abs() {
            hi
        } else {
            lo
        };
        chosen.push(format!(
            "{} is stowed at {stowed:.2} {} ({why}) and fully out at {extended:.2}",
            j.name,
            unit(j.kind)
        ));
        entry[k] = Some(out.len());
        out.push(Planned {
            joint: k,
            stowed,
            extended,
            parent,
            top: measure(stowed)[1] as f32 / 1000.,
            points,
            parts,
        });
    }
    if !chosen.is_empty() {
        notes.push(format!(
            "Parts that move in a match and collide where they are: {}. Positions count from how the joint is drawn. If an end is the wrong way round, set the joint's stowed position in the setup. The shape of a moving part is coarser than the chassis': hollows within it are filled in.",
            chosen.join("; ")
        ));
    }
    if !guessed.is_empty() {
        notes.push(format!(
            "The import could not tell which end of the travel of {} is the stowed one: both ends are inside the frame, or neither is. It took the end nearer to how the joint is drawn. If that is wrong, set `stowed` on the joint in the setup file to the joint position where the part is folded in.",
            guessed.join(", ")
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
    if !shapeless.is_empty() {
        notes.push(format!(
            "{} moves no part with a shape of its own, so nothing of it moves in matches. Put the parts that move with it into its group.",
            shapeless.join(", ")
        ));
    }
    if !extra.is_empty() {
        notes.push(format!(
            "{} stays stowed in matches: a robot has at most {PARTS} moving parts. Give the role Other to moving parts that matter less.",
            extra.join(", ")
        ));
    }
    out
}

/// Writes the planned parts as entries in the robot's frame. `joints` are the planned joints
/// in that frame, `middle` is the robot's middle in the turned frame and `half` half its size. Returns the entries and, for each planned part,
/// why it did not become one, if so. The caller then plans again without it, so that such a
/// part is measured and collides as it is drawn.
///
/// What a part shows outside the robot's size when stowed is cut off there, since the stowed
/// robot is the box the rest of the engine plans with. A part whose travel ends under the floor
/// has its travel shortened to where it meets the floor. A part that still cannot be right is
/// left stowed, with a note that names it and says what to change.
pub(super) fn finish(
    joints: &[CadJoint],
    plan: &[Planned],
    middle: P,
    half: P,
    notes: &mut Vec<String>,
) -> (Vec<CadMoving>, Vec<Option<String>>) {
    let mut out: Vec<CadMoving> = vec![];
    let mut entry: Vec<Option<usize>> = vec![None; plan.len()];
    let mut dropped: Vec<Option<String>> = vec![None; plan.len()];
    for (n, p) in plan.iter().enumerate() {
        let j = &joints[p.joint];
        let parent = match p.parent {
            Some(i) if entry[i].is_none() => {
                dropped[n] = Some(format!(
                    "{} rides on a part that stays stowed, so it stays stowed in matches too.",
                    j.name
                ));
                continue;
            }
            Some(i) => entry[i],
            None => None,
        };
        let mut next = CadMoving {
            name: j.name.chars().take(64).collect(),
            kind: j.kind,
            role: j.role,
            origin: j.origin,
            axis: j.axis,
            stowed: p.stowed,
            extended: p.extended,
            parent,
            joint: Some(p.joint),
            solids: vec![],
        };
        let base = (parent.map(|i| crate::cad::moving_poses(&out, &vec![0.; out.len()])[i]))
            .unwrap_or_else(Isometry3::identity);
        let fold = base * next.motion(p.stowed);
        let mut cut = 0f32;
        let points: Vec<P> = (p.points.iter())
            .map(|v| {
                let at = fold * rapier3d::na::Point3::from(v - middle);
                let kept = P::from_fn(|i, _| at[i].clamp(PAD - half[i], half[i] - PAD));
                cut = cut.max((at.coords - kept).amax() - PAD);
                (fold.inverse() * rapier3d::na::Point3::from(kept)).coords
            })
            .collect();
        next.solids = slabs(&points);
        if next.solids.is_empty() {
            dropped[n] = Some(format!(
                "{} has no shape that encloses a volume, so it stays stowed in matches.",
                j.name
            ));
            continue;
        }
        if cut > 0.005 {
            notes.push(format!(
                "{} sticks {:.0} cm out of the robot's size when stowed. That much is cut off its shape in matches, stowed and out. Check its stowed position in the setup.",
                j.name,
                cut * 100.
            ));
        }
        out.push(next);
        let k = out.len() - 1;
        // The floor stops a real part before a mate limit that lies under it.
        let low = |list: &[CadMoving]| crate::cad::moving_extent(list, k).low + half.z;
        if low(&out) < -crate::model::MOVING_UNDER / 2. {
            let (stowed, full) = (out[k].stowed, out[k].extended);
            let (mut fits, mut over) = (0f32, 1f32);
            for _ in 0..24 {
                let share = (fits + over) / 2.;
                out[k].extended = stowed + (full - stowed) * share;
                if low(&out) < -crate::model::MOVING_UNDER / 2. {
                    over = share;
                } else {
                    fits = share;
                }
            }
            out[k].extended = stowed + (full - stowed) * fits;
            if fits < 0.02 {
                dropped[n] = Some(format!(
                    "{} is under the floor at both ends of its travel, so it stays stowed in matches. Check which way is up, and the joint's axis and limits.",
                    j.name
                ));
                out.pop();
                continue;
            }
            notes.push(format!(
                "{} would go under the floor before the end of its travel ({full:.2} {}). In matches it stops where it meets the floor, at {:.2}.",
                j.name,
                unit(j.kind),
                out[k].extended
            ));
        }
        // The same check a season makes, without a game's limits. What it refuses stays stowed.
        if let Err(why) =
            crate::model::check_moving(&out, joints.len(), (half * 2.).into(), None, 0.)
        {
            dropped[n] = Some(format!(
                "{} stays stowed in matches, because as a moving part it would be refused: {why}",
                j.name
            ));
            out.pop();
            continue;
        }
        entry[n] = Some(k);
    }
    (out, dropped)
}
