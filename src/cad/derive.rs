//! From an imported assembly and the user's setup to a robot the engine can run: its footprint,
//! mass properties, mechanisms and collision solids, each with where it came from. Nothing here
//! is estimated silently: a finding says what it was read from, and what the CAD cannot answer
//! goes into the notes.
use super::links::{self, center, entry, vec};
use super::parts::{self, Kind};
use super::*;
use crate::limits::Build;
use crate::model::{Action, Arm, Edge, Equipment, Robot, Season};
use anyhow::{ensure, Context, Result};
use rapier3d::na::{Isometry3, Matrix3, Rotation3, Translation3, UnitQuaternion, Vector3};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

mod solids;

type P = Vector3<f32>;
/// Everything lower than this over the floor counts as floor level when the frame is measured, m.
const BAND: f32 = 0.2;
/// Typical top edge of a bumper when the CAD has none, m.
const BUMPER_TOP: f32 = 0.19;
/// Share of a drivetrain's free speed a robot reaches in a match. The robot library uses the same.
const REACHED: f32 = 0.8;

fn axis(k: usize) -> Edge {
    [Edge::Front, Edge::Rear, Edge::Left, Edge::Right][k]
}
/// Which way each edge faces, in the order of `axis`: axis index and sign.
const SIDES: [(usize, f32); 4] = [(0, 1.), (0, -1.), (1, 1.), (1, -1.)];
const SIDE_NAMES: [&str; 4] = ["front", "back", "left side", "right side"];

fn num(v: f32) -> Value {
    // Tenths of a millimetre or gram: finer digits are noise from the mesh.
    json!((f64::from(v) * 1e4).round() / 1e4)
}
fn point(v: P) -> Value {
    Value::Array(v.iter().map(|x| num(*x)).collect())
}
fn finding(field: &str, value: Value, basis: Basis, from: impl Into<String>) -> Finding {
    Finding {
        field: field.into(),
        value,
        basis,
        from: from.into(),
    }
}
fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
/// Ascending ids as inclusive ranges.
fn ranges(ids: impl Iterator<Item = u32>) -> Vec<[u32; 2]> {
    let mut out: Vec<[u32; 2]> = vec![];
    for id in ids {
        match out.last_mut() {
            Some([_, end]) if *end + 1 == id => *end = id,
            _ => out.push([id, id]),
        }
    }
    out
}
/// The assembly turned to the robot's axes (X forward, Z up) but not yet moved.
struct View<'a> {
    a: &'a Assembly,
    s: &'a Setup,
    turn: Rotation3<f32>,
    vertices: Vec<P>,
    triangles: Vec<[u32; 3]>,
    /// Bounds of each part's mesh, or of its box when it has none.
    boxes: Vec<[P; 2]>,
    kept: Vec<bool>,
    /// The joint that moves each part. None on the chassis.
    joint: Vec<Option<usize>>,
    kind: Vec<Option<Kind>>,
    /// Drive wheels on the floor.
    wheels: Vec<usize>,
    floor: f32,
}
fn read(dir: &Path, name: &str, size: u64) -> Result<Vec<u8>> {
    let bytes = std::fs::read(dir.join(name))
        .map_err(|_| anyhow::anyhow!("E_CAD {name} of this robot cannot be read"))?;
    ensure!(
        bytes.len() as u64 == size || size == 0,
        "E_CAD {name} does not match assembly.json"
    );
    Ok(bytes)
}
impl<'a> View<'a> {
    fn new(dir: &Path, a: &'a Assembly, s: &'a Setup) -> Result<Self> {
        let (front, up) = (vec(s.front.vector()), vec(s.up.vector()));
        let turn = Rotation3::from_matrix_unchecked(Matrix3::from_rows(&[
            front.transpose(),
            up.cross(&front).transpose(),
            up.transpose(),
        ]));
        let bytes = read(dir, "positions.bin", 0)?;
        let numbers: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        ensure!(
            bytes.len() % 12 == 0 && numbers.iter().all(|v| v.is_finite()),
            "E_CAD positions.bin is damaged"
        );
        let vertices: Vec<P> = numbers
            .as_chunks::<3>()
            .0
            .iter()
            .map(|v| turn * P::from(*v))
            .collect();
        let triangles: Vec<[u32; 3]> = read(dir, "indices.bin", a.triangles * 12)?
            .as_chunks::<4>()
            .0
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(u32::from_le_bytes))
            .collect();
        ensure!(
            triangles
                .iter()
                .flatten()
                .all(|i| (*i as usize) < vertices.len())
                && a.parts.iter().all(|p| {
                    p.first
                        .checked_add(p.count)
                        .is_some_and(|end| end <= triangles.len() as u64)
                }),
            "E_CAD indices.bin does not match assembly.json"
        );
        let mut kept = vec![true; a.parts.len()];
        for p in s.parts.iter().filter(|p| p.ignored) {
            kept[p.part as usize] = false;
        }
        let movers = links::movers(s);
        let mut joint = vec![None; a.parts.len()];
        for (g, list) in s.groups.iter().enumerate() {
            for p in &list.parts {
                joint[*p as usize] = movers[g];
            }
        }
        let mut view = Self {
            a,
            s,
            turn,
            vertices,
            triangles,
            boxes: vec![],
            joint,
            kind: (0..a.parts.len())
                .map(|i| entry(a, Some(s), i).map(|e| e.kind))
                .collect(),
            wheels: vec![],
            floor: 0.,
            kept,
        };
        view.boxes = (0..a.parts.len())
            .map(|i| {
                let [lo, hi] = a.parts[i].r#box.map(|c| view.turn * vec(c));
                let own = view
                    .mesh(i)
                    .flatten()
                    .fold([P::repeat(f32::MAX), P::repeat(f32::MIN)], |[lo, hi], p| {
                        [lo.inf(&p), hi.sup(&p)]
                    });
                if own[0].x <= own[1].x {
                    own
                } else {
                    [lo.inf(&hi), lo.sup(&hi)]
                }
            })
            .collect();
        ensure!(
            view.boxes
                .iter()
                .all(|b| b.iter().all(|c| c.iter().all(|x| x.is_finite()))),
            "E_CAD assembly.json has part bounds that are not numbers"
        );
        view.wheels = links::floor_wheels(a, s.up)
            .into_iter()
            .filter(|i| view.kept[*i])
            .collect();
        let low = |list: &mut dyn Iterator<Item = usize>| {
            list.map(|i| view.boxes[i][0].z).fold(f32::MAX, f32::min)
        };
        view.floor = if view.wheels.is_empty() {
            low(&mut view.parts())
        } else {
            low(&mut view.wheels.iter().copied())
        };
        Ok(view)
    }
    /// Triangles of one part.
    fn mesh(&self, part: usize) -> impl Iterator<Item = [P; 3]> + '_ {
        let p = &self.a.parts[part];
        self.triangles[p.first as usize..(p.first + p.count) as usize]
            .iter()
            .map(|t| t.map(|i| self.vertices[i as usize]))
    }
    /// Parts that belong to the robot.
    fn parts(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.a.parts.len()).filter(|i| self.kept[*i])
    }
    fn union(&self, parts: impl Iterator<Item = usize>) -> Option<[P; 2]> {
        parts
            .map(|i| self.boxes[i])
            .reduce(|[a, b], [c, d]| [a.inf(&c), b.sup(&d)])
    }
}
/// The robot's outline on the floor and where it came from.
struct Outline {
    lo: P,
    hi: P,
    /// Top of the bumpers, or of the frame when there are none.
    top: Option<f32>,
    /// Bumpers in the CAD: their parts and how far they stand out from the frame.
    bumpers: Vec<usize>,
    depth: Option<f32>,
    from: String,
}
/// Measures the outline from what runs around the robot at floor level. A mechanism that
/// reaches out over it (a deployed intake, a hook, an antenna) is left out in three ways: parts
/// that a joint moves and parts named as a mechanism are never counted; when the CAD has
/// bumpers they alone are the outline; otherwise each side is the outermost low rail that spans
/// most of that side, and only a side without one falls back to the outermost geometry.
fn outline(v: &View) -> Outline {
    let level = v.floor + BAND;
    let root = links::root(v.a);
    let fixed: Vec<usize> = v.parts().filter(|i| v.joint[*i].is_none()).collect();
    let plain: Vec<usize> = fixed
        .iter()
        .copied()
        .filter(|i| {
            !links::is_mechanism(&v.a.parts[*i], root) && !links::is_bumper(&v.a.parts[*i], root)
        })
        .collect();
    let plain = if plain.is_empty() {
        v.parts().collect()
    } else {
        plain
    };
    // The outermost geometry in the floor band, triangles cut at its top.
    let band = plain
        .iter()
        .filter(|i| v.boxes[**i][0].z < level)
        .flat_map(|i| v.mesh(*i))
        .filter(|t| t.iter().any(|p| p.z < level))
        .flat_map(|t| solids::cut(&t, 2, level, 1.))
        .fold([P::repeat(f32::MAX), P::repeat(f32::MIN)], |[a, b], p| {
            [a.inf(&p), b.sup(&p)]
        });
    let band = if band[0].x <= band[1].x {
        band
    } else {
        v.union(plain.iter().copied()).unwrap()
    };
    let wheels = v.union(v.wheels.iter().copied()).unwrap_or(band);
    let mut frame = band;
    let mut rails = 0;
    let mut rail_top = None::<f32>;
    for (k, sign) in SIDES {
        let other = 1 - k;
        let span = (wheels[1][other] - wheels[0][other]).max(0.2);
        let best = plain
            .iter()
            .filter(|i| {
                let [lo, hi] = v.boxes[**i];
                let along = hi[other] - lo[other];
                lo.z < level
                    && hi.z - lo.z <= BAND
                    && along >= 0.6 * span
                    && matches!(v.kind[**i], None | Some(Kind::Structure))
            })
            .max_by(|a, b| {
                let at = |i: usize| v.boxes[i][usize::from(sign > 0.)][k] * sign;
                at(**a).total_cmp(&at(**b))
            });
        if let Some(i) = best {
            rails += 1;
            frame[usize::from(sign > 0.)][k] = v.boxes[*i][usize::from(sign > 0.)][k];
            rail_top = Some(rail_top.map_or(v.boxes[*i][1].z, |t| t.max(v.boxes[*i][1].z)));
        }
    }
    let bumpers: Vec<usize> = fixed
        .into_iter()
        .filter(|i| links::is_bumper(&v.a.parts[*i], root))
        .collect();
    if let Some([mut lo, mut hi]) = v
        .union(bumpers.iter().copied())
        .filter(|[lo, hi]| (0..2).all(|k| hi[k] - lo[k] >= 0.3))
    {
        let depth = (0..2)
            .map(|k| ((hi[k] - lo[k]) - (frame[1][k] - frame[0][k])) / 2.)
            .fold(f32::MAX, f32::min);
        if rails == 4 {
            // Bumpers on two sides only: the frame is the outline of the others.
            for k in 0..2 {
                (lo[k], hi[k]) = (lo[k].min(frame[0][k]), hi[k].max(frame[1][k]));
            }
        }
        return Outline {
            lo,
            hi,
            top: Some(hi.z),
            depth: (rails == 4 && (0.02..=0.2).contains(&depth)).then_some(depth),
            from: format!(
                "The outline of {} in the CAD",
                plural(bumpers.len(), "bumper part")
            ),
            bumpers,
        };
    }
    Outline {
        lo: frame[0],
        hi: frame[1],
        top: rail_top.filter(|_| rails == 4),
        bumpers: vec![],
        depth: None,
        from: if rails == 4 {
            "The frame rails at floor level".into()
        } else {
            format!(
                "Everything within {} cm of the floor that is not a named mechanism, because the frame rails could not all be told apart",
                (BAND * 100.) as u32
            )
        },
    }
}
/// Mass, centre and inertia as they add up.
#[derive(Default)]
struct Weight {
    /// From CAD figures or a material, from the catalog, and guessed, kg.
    known: f32,
    catalog: f32,
    guessed: f32,
    /// Mass-weighted points and inertia about the origin.
    moment: P,
    inertia: Matrix3<f32>,
}
impl Weight {
    fn total(&self) -> f32 {
        self.known + self.catalog + self.guessed
    }
    fn add(&mut self, mass: f32, at: P, own: Matrix3<f32>) {
        self.moment += at * mass;
        self.inertia +=
            own + (Matrix3::identity() * at.norm_squared() - at * at.transpose()) * mass;
    }
    fn guess(&mut self, mass: f32, at: P, size: P) {
        self.guessed += mass;
        self.add(mass, at, brick(mass, size));
    }
    fn basis(&self) -> Basis {
        if self.guessed > 0.25 * self.total() {
            Basis::Assumed
        } else if self.catalog > self.known {
            Basis::Parts
        } else {
            Basis::Cad
        }
    }
}
fn brick(mass: f32, s: P) -> Matrix3<f32> {
    let q = s.component_mul(&s);
    Matrix3::from_diagonal(&(P::new(q.y + q.z, q.x + q.z, q.x + q.y) * (mass / 12.)))
}
/// Where a joint chain can put a group: the motion of each joint from the group up to the
/// chassis, as drawn, at both ends of its travel and `between` steps in between. Limits are
/// read from the drawn position.
fn poses(v: &View, joint: Option<usize>, between: usize) -> Vec<Isometry3<f32>> {
    let movers = links::movers(v.s);
    let mut out = vec![Isometry3::identity()];
    let mut at = joint;
    while let Some(k) = at {
        let j = &v.s.joints[k];
        let mut steps = vec![0.];
        if let Some([lo, hi]) = j.limits {
            steps
                .extend((0..between + 2).map(|n| lo + (hi - lo) * n as f32 / (between + 1) as f32));
        }
        let (o, u) = (v.turn * vec(j.origin), v.turn * vec(j.axis).normalize());
        let moves: Vec<Isometry3<f32>> = steps
            .iter()
            .map(|q| match j.kind {
                JointKind::Slider => Translation3::from(u * *q).into(),
                JointKind::Revolute => {
                    let r = UnitQuaternion::from_scaled_axis(u * *q);
                    Isometry3::from_parts(Translation3::from(o - r * o), r)
                }
            })
            .collect();
        // A long chain of limited joints is sampled at its ends only, so this stays bounded.
        if out.len() * moves.len() > 2000 {
            break;
        }
        out = moves
            .iter()
            .flat_map(|m| out.iter().map(move |q| m * q))
            .collect();
        at = j.parent.and_then(|g| movers[g]);
    }
    out
}
fn corners([lo, hi]: [P; 2]) -> impl Iterator<Item = P> {
    (0..8).map(move |k| P::from_fn(|i, _| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
}

pub fn derive(dir: &Path, a: &Assembly, s: &Setup) -> Result<Derived> {
    links::check(a, s)?;
    let v = View::new(dir, a, s)?;
    let mut notes = facing_notes(a, s);
    left_out(&v, &mut notes);
    if let Some(by) = links::turned(a, s.up).filter(|by| by.abs() > 3.) {
        notes.push(format!(
            "The robot stands turned by {:.0} degrees in the CAD, so its length and width come out too large. Turn it square to the axes and import it again.",
            by.abs()
        ));
    }
    let mut findings = vec![];

    // Size. The footprint is the outline plus any bumpers still to be added; the height is
    // everything as drawn.
    let o = outline(&v);
    // Which joints move in a match, and which end of each travel is stowed. The robot is
    // measured with those parts stowed, however they are drawn. A part that turns out not to
    // work as a moving part is planned again as part of the chassis, so it is measured and
    // collides as drawn: what is kept is settled before anything is measured.
    let order = order(&v);
    let wish: Vec<Option<f32>> = order.iter().map(|k| s.joints[*k].stowed).collect();
    let bumper = P::new(s.bumper, s.bumper, 0.);
    let turned = joints(&v, P::zeros());
    let mut skip: Vec<usize> = vec![];
    let mut reasons: Vec<String> = vec![];
    let (planned, moved, size, middle, half, joints, moving) = loop {
        let mut said = vec![];
        let planned = moving::plan(
            &turned,
            &wish,
            [o.lo - bumper, o.hi + bumper],
            v.floor,
            &skip,
            &mut said,
            |i| match v.kept[i as usize] {
                true => v.mesh(i as usize).flatten().collect(),
                false => vec![],
            },
        );
        let mut moved = vec![false; a.parts.len()];
        for i in planned.iter().flat_map(|p| &p.parts) {
            moved[*i as usize] = true;
        }
        let top = (v.parts().filter(|i| !moved[*i]))
            .map(|i| v.boxes[i][1].z)
            .chain(planned.iter().map(|p| p.top))
            .fold(f32::MIN, f32::max);
        let size = P::new(
            o.hi.x - o.lo.x + 2. * s.bumper,
            o.hi.y - o.lo.y + 2. * s.bumper,
            top - v.floor,
        );
        ensure!(
            size.iter().all(|x| (0.1..=2.).contains(x)),
            "E_SETUP the robot measures {:.2} m long, {:.2} m wide and {:.2} m tall, and each must be 0.1 to 2 m: check the up direction, and leave out parts that are not on the robot",
            size.x,
            size.y,
            size.z
        );
        let middle = P::new(
            (o.lo.x + o.hi.x) / 2.,
            (o.lo.y + o.hi.y) / 2.,
            v.floor + size.z / 2.,
        );
        let half = size / 2.;
        let joints = joints(&v, middle);
        let (moving, dropped) = moving::finish(&joints, &planned, middle, half, &mut said);
        let before = skip.len();
        for (p, why) in planned.iter().zip(dropped) {
            if let Some(why) = why {
                skip.push(p.joint);
                reasons.push(why);
            }
        }
        if skip.len() == before {
            notes.append(&mut said);
            notes.append(&mut reasons);
            break (planned, moved, size, middle, half, joints, moving);
        }
    };
    findings.push(finding(
        "/profile/size",
        point(size),
        Basis::Cad,
        format!(
            "{}{}. The height is the highest part as drawn{}.",
            o.from,
            if s.bumper > 0. {
                format!(" plus {:.1} cm of bumper on each side", s.bumper * 100.)
            } else {
                String::new()
            },
            if planned.is_empty() {
                ""
            } else {
                ", with the parts that move in a match stowed"
            }
        ),
    ));
    overhang(&v, &o, &moved, middle, half, &mut notes);

    let base = base(&v, &o, size.z, &mut notes);
    let weight = weigh(&v, &o, size, middle, base, &mut findings, &mut notes);
    drive(&v, &mut findings, &mut notes);
    intake(&v, middle, half, &mut findings, &mut notes);
    shooter(&v, middle, half, &mut findings, &mut notes);
    arm(&v, middle, &mut findings, &mut notes);
    let open = links::loops(a, s);
    if open > 0 {
        notes.push(format!(
            "{} between moving parts close a loop, as in a four-bar linkage. They are drawn as one simple joint each.",
            plural(open, "joint")
        ));
    }

    let solids = if base >= size.z {
        vec![]
    } else {
        // Reaching a little below the base leaves no groove where the two meet.
        let low = base - 0.035;
        // A part that moves in a match is not also part of the chassis where it was drawn.
        let mut list = solids::wrap(
            (v.parts().filter(|i| !moved[*i]))
                .flat_map(|i| v.mesh(i))
                .map(|t| t.map(|p| p - middle)),
            P::new(-half.x, -half.y, low - half.z),
            half,
        );
        list.retain(|s| s.iter().any(|p| p[2] > base - half.z + 0.01));
        // Tenths of a millimetre keep the season file small.
        for x in list.iter_mut().flatten().flatten() {
            *x = (*x * 1e4).round() / 1e4;
        }
        list
    };
    let hidden = ranges((0..a.parts.len()).filter(|i| !v.kept[*i]).map(|i| i as u32));
    let turn = UnitQuaternion::from_rotation_matrix(&v.turn);
    let q = turn.coords;
    Ok(Derived {
        cad: RobotCad {
            id: a.id.clone(),
            name: a.source.name.chars().take(64).collect(),
            placement: Placement {
                position: (-middle).into(),
                rotation: [q.x, q.y, q.z, q.w],
            },
            base,
            solids,
            inertia: weight,
            moving,
            joints,
            hidden,
        },
        findings,
        notes,
    })
}
/// Says which way the robot faces, and that a guess is a guess.
fn facing_notes(a: &Assembly, s: &Setup) -> Vec<String> {
    let name = |u: Axis| {
        let v = u.vector();
        let k = (0..3).find(|k| v[*k] != 0.).unwrap();
        format!(
            "{}{}",
            if v[k] < 0. { "-" } else { "+" },
            ["X", "Y", "Z"][k]
        )
    };
    let guess = links::facing(a);
    let mut out = vec![];
    if s.up == guess.up {
        out.push(format!(
            "Up is {} of the CAD. That is a guess: {}.",
            name(s.up),
            guess.up_from
        ));
    }
    if s.front == guess.front && s.up == guess.up {
        out.push(format!(
            "Forward is {} of the CAD. That is a guess: {}.",
            name(s.front),
            guess.front_from
        ));
    }
    out
}
/// Names what the suggested setup left out, because nothing else in the numbers shows it.
fn left_out(v: &View, notes: &mut Vec<String>) {
    let mut names: Vec<&str> = (links::apart(v.a).iter())
        .filter(|i| !v.kept[**i])
        .map(|i| v.a.parts[*i].name.as_str())
        .collect();
    let n = names.len();
    names.dedup();
    if n > 0 {
        let more = names.len().saturating_sub(4);
        names.truncate(4);
        notes.push(format!(
            "{} apart from the robot, such as a game piece drawn next to it, and {} left out: {}{}. Count {} again under Parts if that is wrong.",
            if n == 1 { "1 part stands".into() } else { format!("{n} parts stand") },
            if n == 1 { "is" } else { "are" },
            names.join(", "),
            if more > 0 { format!(" and {more} more") } else { String::new() },
            if n == 1 { "it" } else { "them" }
        ));
    }
}
/// What reaches past the footprint, so the user can see it was seen and left out.
fn overhang(v: &View, o: &Outline, moved: &[bool], middle: P, half: P, notes: &mut Vec<String>) {
    for (n, (k, sign)) in SIDES.into_iter().enumerate() {
        // A part that moves in a match collides where it is, and has a note of its own.
        let far = v
            .parts()
            .filter(|i| !moved[*i])
            .map(|i| {
                (
                    (v.boxes[i][usize::from(sign > 0.)][k] - middle[k]) * sign - half[k],
                    i,
                )
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((out, i)) = far.filter(|f| f.0 > 0.03) {
            notes.push(format!(
                "{} reaches {:.0} cm past the {} of the robot. It is not part of the footprint and pieces and walls pass through it.",
                v.a.parts[i].name,
                out * 100.,
                SIDE_NAMES[n]
            ));
        }
    }
    if v.s.bumper > 0. && !o.bumpers.is_empty() {
        notes.push("The CAD already has bumpers and the setup adds more. Set the bumper depth to 0 unless that is meant.".into());
    }
    let under = v
        .parts()
        .filter(|i| v.boxes[*i][0].z < v.floor - 0.02)
        .count();
    if under > 0 {
        notes.push(format!(
            "{} below the drive wheels. The floor is taken to be under the wheels.",
            if under == 1 {
                "1 part reaches".into()
            } else {
                format!("{under} parts reach")
            }
        ));
    }
}
fn base(v: &View, o: &Outline, height: f32, notes: &mut Vec<String>) -> f32 {
    let base = match o.top {
        Some(top) if !o.bumpers.is_empty() || v.s.bumper == 0. => top - v.floor,
        top => {
            if v.s.bumper > 0. {
                notes.push(format!(
                    "The CAD has no bumpers, so they are taken to end {:.0} cm above the floor.",
                    BUMPER_TOP * 100.
                ));
            }
            top.map_or(BUMPER_TOP, |t| (t - v.floor).max(BUMPER_TOP))
        }
    };
    let base = base.clamp(0.08, height.max(0.08));
    // A thin slice above the base is not worth a second shape.
    if height - base < 0.05 {
        height
    } else {
        base
    }
}
/// Mass, centre of mass, bumper and battery figures. Returns the inertia about X, Y and Z.
fn weigh(
    v: &View,
    o: &Outline,
    size: P,
    middle: P,
    base: f32,
    findings: &mut Vec<Finding>,
    notes: &mut Vec<String>,
) -> Option<V> {
    let own: BTreeMap<u32, f32> =
        v.s.parts
            .iter()
            .filter_map(|p| p.mass.map(|m| (p.part, m)))
            .collect();
    let mut w = Weight::default();
    let mut unknown = 0;
    for i in v.parts() {
        let p = &v.a.parts[i];
        let set = own.get(&p.id).copied();
        let mass = set.unwrap_or(p.mass);
        if !(mass > 0. && mass.is_finite()) {
            continue;
        }
        match p.mass_from {
            _ if set.is_some() => w.known += mass,
            MassFrom::Cad | MassFrom::Material => w.known += mass,
            MassFrom::Catalog => w.catalog += mass,
            MassFrom::Assumed => {
                w.guessed += mass;
                unknown += 1;
            }
        }
        let [xx, yy, zz, xy, xz, yz] = p.inertia;
        let given = Matrix3::new(xx, xy, xz, xy, yy, yz, xz, yz, zz);
        let [lo, hi] = v.boxes[i];
        let sound = p.mass > 0.
            && given.iter().all(|x| x.is_finite())
            && [xx, yy, zz].iter().all(|x| *x > 0.);
        let inertia = if sound {
            v.turn.matrix() * given * v.turn.matrix().transpose() * (mass / p.mass)
        } else {
            brick(mass, hi - lo)
        };
        let com = if p.com.iter().all(|x| x.is_finite()) {
            v.turn * vec(p.com)
        } else {
            (lo + hi) / 2.
        };
        w.add(mass, com - middle, inertia);
    }
    let usual = Build::default();
    let bumper = if v.s.bumper > 0. {
        v.s.bumper
    } else {
        o.depth.unwrap_or(usual.bumper)
    };
    let mut added = vec![];
    // Bumpers as four bars around the outline.
    let bumper_mass = if o.bumpers.is_empty() && v.s.bumper > 0. {
        let round = 2. * (size.x + size.y);
        for (k, sign) in SIDES {
            let bar = if k == 0 {
                P::new(bumper, size.y, 0.13)
            } else {
                P::new(size.x, bumper, 0.13)
            };
            let mut at = P::new(0., 0., base - 0.065 - size.z / 2.);
            at[k] = sign * (size[k] - bumper) / 2.;
            w.guess(usual.bumper_mass * size[1 - k] / round, at, bar);
        }
        added.push(format!("{} kg of bumpers", usual.bumper_mass));
        usual.bumper_mass
    } else {
        let mass: f32 = o
            .bumpers
            .iter()
            .map(|i| own.get(&(*i as u32)).copied().unwrap_or(v.a.parts[*i].mass))
            .sum();
        if mass > 0. {
            mass
        } else {
            usual.bumper_mass
        }
    };
    let bumper_guess = (o.bumpers.iter())
        .any(|i| v.a.parts[*i].mass_from == MassFrom::Assumed && !own.contains_key(&(*i as u32)));
    let battery: Vec<usize> = v
        .parts()
        .filter(|i| v.kind[*i] == Some(Kind::Battery) || links::is_battery(&v.a.parts[*i]))
        .collect();
    let battery_mass = if battery.is_empty() {
        // 18 by 8 by 17 cm, low in the middle: where it really sits is unknown.
        let at = P::new(0., 0., 0.12 - size.z / 2.);
        w.guess(usual.battery_mass, at, P::new(0.18, 0.08, 0.17));
        added.push(format!("a {} kg battery", usual.battery_mass));
        notes.push(
            "The CAD has no battery. One was added low in the middle of the robot; its real place moves the centre of mass."
                .into(),
        );
        usual.battery_mass
    } else {
        battery
            .iter()
            .map(|i| own.get(&(*i as u32)).copied().unwrap_or(v.a.parts[*i].mass))
            .sum()
    };
    let total = w.total();
    if total <= 0. {
        notes.push("No part has a mass, so the robot's mass was left alone.".into());
        return None;
    }
    let scale = v.s.weighed.map_or(1., |m| m / total);
    let mass = total * scale;
    let list = [
        (w.known, "from CAD figures, materials or the setup"),
        (w.catalog, "from vendor weights"),
        (w.guessed, "guessed"),
    ]
    .iter()
    .filter(|(m, _)| *m >= 0.05)
    .map(|(m, what)| format!("{m:.1} kg {what}"))
    .collect::<Vec<_>>()
    .join(", ");
    let added = if added.is_empty() {
        String::new()
    } else {
        format!(" The guess includes {}.", added.join(" and "))
    };
    if unknown > 0 && v.s.weighed.is_none() {
        notes.push(format!(
            "{} no material in the CAD, so their mass is a guess ({:.1} kg together with what was added). Set materials in the CAD, or enter the weighed mass.",
            if unknown == 1 { "1 part has".to_string() } else { format!("{unknown} parts have") },
            w.guessed
        ));
    }
    let basis = if v.s.weighed.is_some() {
        Basis::Cad
    } else {
        w.basis()
    };
    if (1.0..=200.).contains(&mass) {
        findings.push(finding(
            "/profile/mass",
            num(mass),
            basis,
            match v.s.weighed {
                Some(_) => {
                    format!("The weight you entered. The CAD alone adds up to {total:.1} kg.")
                }
                None => format!("The parts added up: {list}.{added}"),
            },
        ));
        findings.push(finding(
            "/build",
            json!({"bumper": num(bumper), "bumper_mass": num(bumper_mass * scale), "battery_mass": num(battery_mass * scale), "estimated": v.s.weighed.is_none()}),
            if o.bumpers.is_empty() || battery.is_empty() || o.depth.is_none() || bumper_guess {
                Basis::Assumed
            } else {
                Basis::Cad
            },
            format!(
                "{}{}",
                match (o.bumpers.is_empty(), battery.is_empty()) {
                    (true, true) => "Typical bumper and battery weights, because the CAD has neither.",
                    (true, false) => "The battery in the CAD and typical bumpers, because the CAD has none.",
                    (false, true) => "The bumpers in the CAD and a typical battery, because the CAD has none.",
                    (false, false) => "The bumpers and battery in the CAD.",
                },
                if bumper_guess { " The bumpers' weight is a guess." } else { "" }
            ),
        ));
    } else {
        notes.push(format!(
            "The parts add up to {mass:.1} kg, which is not a robot, so the mass was left alone. Check the masses or enter the weighed mass."
        ));
    }
    let com = w.moment / total;
    if (0..3).all(|k| com[k].abs() < size[k] / 2. - 0.001) {
        findings.push(finding(
            "/profile/com",
            point(com),
            w.basis(),
            format!(
                "The balance point of the parts: {:.1} cm above the floor.",
                (com.z + size.z / 2.) * 100.
            ),
        ));
    } else {
        notes.push("The parts balance outside the robot's own box, so the centre of mass was left alone. Check part masses.".into());
        return None;
    }
    let about =
        w.inertia - (Matrix3::identity() * com.norm_squared() - com * com.transpose()) * total;
    let inertia = [about[(0, 0)], about[(1, 1)], about[(2, 2)]].map(|x| x * scale);
    if !crate::model::inertia_ok(&inertia, size.into(), mass) {
        notes.push("The parts' inertia is not possible for a robot of this size and mass, so that of a plain box is used. Check part masses.".into());
        return None;
    }
    Some(inertia)
}
fn drive(v: &View, findings: &mut Vec<Finding>, notes: &mut Vec<String>) {
    let mut modules = links::modules(v.a, Some(v.s));
    modules.retain(|m| m.parts.iter().any(|i| v.kept[*i]));
    let up = vec(v.s.up.vector());
    let movers = links::movers(v.s);
    let wheels: Vec<&Joint> =
        v.s.joints
            .iter()
            .filter(|j| j.role == JointRole::DriveWheel)
            .collect();
    let steered = wheels
        .iter()
        .filter(|j| {
            j.parent
                .and_then(|g| movers[g])
                .is_some_and(|k| vec(v.s.joints[k].axis).dot(&up).abs() > 0.9)
        })
        .count();
    if modules.len() >= 3 {
        findings.push(finding(
            "/profile/drive",
            json!("Swerve"),
            Basis::Parts,
            format!(
                "{} recognized by name.",
                plural(modules.len(), "swerve module")
            ),
        ));
    } else if steered >= 3 {
        findings.push(finding(
            "/profile/drive",
            json!("Swerve"),
            Basis::Cad,
            format!(
                "{} that also turn about an upright axis.",
                plural(steered, "drive wheel")
            ),
        ));
    } else if wheels.len() >= 4 && steered == 0 && !v.a.mates.is_empty() {
        findings.push(finding(
            "/profile/drive",
            json!("Differential"),
            Basis::Cad,
            format!(
                "{} that only roll, mounted straight to the frame.",
                plural(wheels.len(), "drive wheel")
            ),
        ));
    } else {
        notes.push("The CAD does not show whether the drive is swerve or tank, so that setting was left alone.".into());
    }
    match top_speed(v, &modules, &wheels) {
        Ok(g) if !(0.125..=15.).contains(&g.free) => {
            notes.push("The drive gearing gives an impossible top speed, so it was left alone. Check the drive wheels' ratio.".into());
        }
        Ok(g) => {
            findings.push(finding(
                "/profile/speed",
                num(g.free * REACHED),
                Basis::Parts,
                format!(
                    "{}% of the {:.2} m/s the drive would reach without load: {}",
                    (REACHED * 100.) as u32,
                    g.free,
                    g.from
                ),
            ));
            match g.motors(modules.len() >= 3 || steered >= 3) {
                Ok(count) => findings.push(finding(
                    "/power",
                    crate::power::from_drive(g.motor, count, g.ratio, g.radius * 2.),
                    Basis::Parts,
                    format!(
                        "{count} drive motors: {} Current limits are the motor controller's defaults, and the battery and the other mechanisms' motors are typical ones.",
                        g.from
                    ),
                )),
                Err(why) => notes.push(why),
            }
        }
        Err(why) => notes.push(why),
    }
}
/// The drive's motor, gearing and wheels, and what they were read from.
struct Gearing {
    motor: &'static str,
    /// Motors found on the drive.
    count: u32,
    ratio: f32,
    /// m
    radius: f32,
    /// Speed at the floor with the motor at its free speed, m/s.
    free: f32,
    from: String,
}
impl Gearing {
    /// The number of drive motors, if the battery model can use it.
    fn motors(&self, swerve: bool) -> Result<u32, String> {
        let n = self.count;
        if n > 0 && n.is_multiple_of(if swerve { 4 } else { 2 }) && n <= 16 {
            return Ok(n);
        }
        Err(format!(
            "The CAD shows {} on the drive, and the battery model needs {}. So this robot gets no battery. Set the motors on the drive wheel joints, or choose them in the robot builder.",
            plural(n as usize, "motor"),
            if swerve { "one or two on each of four wheels" } else { "the same number on both sides" }
        ))
    }
}
/// What the drive's top speed follows from, or what is missing to know it.
fn top_speed(v: &View, modules: &[links::Module], wheels: &[&Joint]) -> Result<Gearing, String> {
    let known = wheels
        .iter()
        .find_map(|j| Some((*j, parts::motor(j.motor.as_deref()?)?, j.ratio?)));
    if let Some((j, motor, ratio)) = known {
        let radius = (v.turn * vec(j.origin)).z - v.floor;
        if (0.02..=0.2).contains(&radius) {
            let same = |w: &&&Joint| w.motor.as_deref() == j.motor.as_deref();
            return Ok(Gearing {
                motor: &motor.id,
                count: (wheels.iter().filter(same))
                    .map(|w| w.motors.unwrap_or(1))
                    .sum(),
                ratio,
                radius,
                free: motor.free_speed / ratio * radius,
                from: format!(
                    "{} at {ratio:.2} to 1 on {:.0} mm wheels.",
                    motor.label,
                    radius * 2000.
                ),
            });
        }
    }
    let Some(first) = modules.first() else {
        return Err("Top speed needs the drive motor and its gear ratio. Set them on a drive wheel joint, or set the speed by hand.".into());
    };
    let e = first.entry;
    let named = |ratio: &str| {
        let parts = first.parts.iter().map(|i| &v.a.parts[*i]);
        parts
            .flat_map(|p| std::iter::once(&p.name).chain(&p.path))
            .any(|t| {
                t.split(|c: char| !c.is_alphanumeric())
                    .any(|w| w.eq_ignore_ascii_case(ratio))
            })
    };
    let ratios = links::gearings(e);
    let ratio = match ratios.as_slice() {
        [one] => one,
        list => match list.iter().find(|r| named(&r.label)) {
            Some(r) => r,
            None => {
                return Err(format!(
                "The CAD does not say which gearing the {} have, so the top speed was left alone.",
                if e.vendor == "generic" {
                    "swerve modules".into()
                } else {
                    format!("{} modules", e.label)
                }
            ))
            }
        },
    };
    // The motors sitting on the modules. Mixed ones leave the drive motor unknown.
    let mut near: Vec<&str> = v
        .parts()
        .filter(|i| v.kind[*i] == Some(Kind::Motor))
        .filter(|i| {
            modules
                .iter()
                .any(|m| (vec(center(&v.a.parts[*i])) - vec(m.at)).norm() < 0.2)
        })
        .filter_map(|i| entry(v.a, Some(v.s), i).map(|e| e.id.as_str()))
        .collect();
    near.sort_unstable();
    near.dedup();
    let [motor] = near.as_slice() else {
        return Err(if near.is_empty() {
            "No motor was recognized on the swerve modules, so the top speed was left alone.".into()
        } else {
            format!(
                "The swerve modules carry different motors ({}), so the top speed was left alone.",
                near.join(", ")
            )
        });
    };
    let (Some(spec), Some(radius)) = (parts::motor(motor), e.wheel_diameter.map(|d| d / 2.)) else {
        return Err("The catalog has no wheel size for these swerve modules, so the top speed was left alone.".into());
    };
    Ok(Gearing {
        motor: &spec.id,
        // Each module has one drive motor; the other one next to it steers.
        count: modules.len() as u32,
        ratio: ratio.ratio,
        radius,
        free: spec.free_speed / ratio.ratio * radius,
        from: format!(
            "{} through {} {} ({:.2} to 1) on {:.0} mm wheels.",
            spec.label,
            e.label,
            ratio.label,
            ratio.ratio,
            radius * 2000.
        ),
    })
}
fn intake(v: &View, middle: P, half: P, findings: &mut Vec<Finding>, notes: &mut Vec<String>) {
    let rollers: Vec<usize> = (0..v.s.joints.len())
        .filter(|k| v.s.joints[*k].role == JointRole::IntakeRoller)
        .collect();
    // For each roller group: every place its deploy joints can put it, and its bounds there.
    let mut best: Option<(f32, usize, [P; 2])> = None;
    let mut spans: Vec<Vec<[P; 2]>> = vec![];
    for &k in &rollers {
        let Some(b) = v.union(v.parts().filter(|i| v.joint[*i] == Some(k))) else {
            continue;
        };
        let up = v.s.joints[k].parent.and_then(|g| links::movers(v.s)[g]);
        let places: Vec<[P; 2]> = poses(v, up, 0)
            .iter()
            .map(|m| {
                corners(b)
                    .map(|p| m * rapier3d::na::Point3::from(p))
                    .fold([P::repeat(f32::MAX), P::repeat(f32::MIN)], |[a, b], p| {
                        [a.inf(&p.coords), b.sup(&p.coords)]
                    })
            })
            // Only a roller near the floor picks anything up.
            .filter(|b| b[0].z < v.floor + 0.35)
            .collect();
        for b in &places {
            for (n, (axis, sign)) in SIDES.into_iter().enumerate() {
                let out = (b[usize::from(sign > 0.)][axis] - middle[axis]) * sign - half[axis];
                if best.is_none_or(|x| out > x.0) {
                    best = Some((out, n, *b));
                }
            }
        }
        spans.push(places);
    }
    let Some((out, side, b)) = best else {
        if !rollers.is_empty() {
            notes.push("The intake rollers never come near the floor, so the intake was left alone. Add travel limits to the joint that deploys it, or draw it deployed.".into());
        }
        return;
    };
    if out < -0.15 {
        notes.push("The intake rollers sit well inside the robot, so its side and reach were left alone. Draw it deployed, or add travel limits to the joint that deploys it.".into());
        return;
    }
    let (across, along) = (1 - SIDES[side].0, SIDES[side].0);
    // Every roller that can stand at about the same distance out widens the same mouth.
    let edge = |b: &[P; 2]| {
        let (axis, sign) = SIDES[side];
        (b[usize::from(sign > 0.)][axis] - middle[axis]) * sign - half[along]
    };
    let (lo, hi) = spans
        .iter()
        .flat_map(|p| p.iter().filter(|b| edge(b) > out - 0.05))
        .fold((b[0][across], b[1][across]), |(lo, hi), b| {
            (lo.min(b[0][across]), hi.max(b[1][across]))
        });
    let width = (hi.min(middle[across] + half[across]) - lo.max(middle[across] - half[across]))
        .clamp(0.05, 2. * half[across]);
    let name = SIDE_NAMES[side];
    let count = plural(spans.len(), "intake roller");
    findings.push(finding(
        "/equipment/intake",
        json!(true),
        Basis::Cad,
        format!("{count} in the CAD."),
    ));
    findings.push(finding(
        "/equipment/intake_edge",
        json!(axis(side)),
        Basis::Cad,
        format!("The {name} is where the intake rollers reach farthest out."),
    ));
    findings.push(finding(
        "/equipment/intake_width",
        num(width),
        Basis::Cad,
        "The rollers' length along that side, within the robot's width.",
    ));
    findings.push(finding(
        "/profile/intake",
        num(out.clamp(0., 1.)),
        Basis::Cad,
        if out > 0. {
            format!("How far the rollers reach past the {name} when they are out.")
        } else {
            format!("The rollers stay behind the {name}, so pieces must touch the robot.")
        },
    ));
}
fn shooter(v: &View, middle: P, half: P, findings: &mut Vec<Finding>, notes: &mut Vec<String>) {
    let wheels: Vec<[P; 2]> = (0..v.s.joints.len())
        .filter(|k| v.s.joints[*k].role == JointRole::ShooterWheel)
        .filter_map(|k| v.union(v.parts().filter(|i| v.joint[*i] == Some(k))))
        .collect();
    if wheels.is_empty() {
        return;
    }
    let at = wheels.iter().map(|[a, b]| (a + b) / 2.).sum::<P>() / wheels.len() as f32 - middle;
    findings.push(finding(
        "/equipment/shooter",
        json!(true),
        Basis::Cad,
        format!("{} in the CAD.", plural(wheels.len(), "shooter wheel axle")),
    ));
    findings.push(finding(
        "/profile/outlet",
        point(at),
        Basis::Cad,
        "The middle of the shooter wheels. The simulator lets go of a piece above the robot's top, so applying this raises it when it is lower.",
    ));
    if at.z < half.z {
        notes.push(format!(
            "The shooter wheels are {:.0} cm below the robot's top. Shots leave from above the top in the simulator, so they start higher than on the real robot.",
            (half.z - at.z) * 100.
        ));
    }
    notes.push("Launch speed, launch angle and firing rate are not in the CAD. Test the shooter on the bench or set them by hand.".into());
}
fn arm(v: &View, middle: P, findings: &mut Vec<Finding>, notes: &mut Vec<String>) {
    let list: Vec<usize> = (0..v.s.joints.len())
        .filter(|k| {
            matches!(
                v.s.joints[*k].role,
                JointRole::Elevator | JointRole::Arm | JointRole::Climber
            )
        })
        .collect();
    if list.is_empty() {
        return;
    }
    let limited: Vec<usize> = list
        .iter()
        .copied()
        .filter(|k| v.s.joints[*k].limits.is_some())
        .collect();
    if limited.is_empty() {
        notes.push("The CAD gives no travel limits for the elevator, arm or climber, so reach and height were left alone. Add limits to those mates, or set them by hand.".into());
        return;
    }
    let (mut reach, mut height) = (0f32, 0f32);
    for &k in &limited {
        let Some(b) = v.union(v.parts().filter(|i| v.joint[*i] == Some(k))) else {
            continue;
        };
        for m in poses(v, Some(k), 7) {
            for p in corners(b) {
                let q = (m * rapier3d::na::Point3::from(p)).coords - middle;
                reach = reach.max(q.x.abs()).max(q.y.abs());
                height = height.max(q.z);
            }
        }
    }
    let names = limited
        .iter()
        .map(|k| v.s.joints[*k].name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    findings.push(finding(
        "/arm/reach",
        num(reach.clamp(0.1, 3.)),
        Basis::Cad,
        format!("The farthest point from the robot's middle over the whole travel of {names}."),
    ));
    findings.push(finding(
        "/arm/height",
        num(height.clamp(0.1, 4.)),
        Basis::Cad,
        format!("The highest point above the robot's middle over the whole travel of {names}."),
    ));
    let role = |r: JointRole| list.iter().find(|k| v.s.joints[**k].role == r).copied();
    if let Some(k) = role(JointRole::Climber) {
        findings.push(finding(
            "/equipment/climb",
            json!(true),
            Basis::Cad,
            format!("{} in the CAD.", v.s.joints[k].name),
        ));
        let j = &v.s.joints[k];
        if let (JointKind::Slider, Some([lo, hi])) = (j.kind, j.limits) {
            findings.push(finding(
                "/arm/lift",
                num((hi - lo).clamp(0., 3.)),
                Basis::Cad,
                format!("The travel of {}.", j.name),
            ));
        }
    }
    if role(JointRole::Elevator).or(role(JointRole::Arm)).is_some() {
        // Not a finding: a robot told to place that cannot reach a goal stands in front of it.
        notes.push("The CAD does not say whether the elevator or arm places pieces. Turn placing on yourself if it does.".into());
    }
    notes.push("How long the arm or climber takes is not in the CAD. A robot that had none gets 1 s; set the real time by hand.".into());
}
/// Joints in the robot frame, each after the one it rides on.
/// The setup's joints in the order `joints` writes them: each after the one it rides on.
fn order(v: &View) -> Vec<usize> {
    let movers = links::movers(v.s);
    let above = |k: usize| v.s.joints[k].parent.and_then(|g| movers[g]);
    let depth = |k: usize| std::iter::successors(Some(k), |k| above(*k)).count();
    let mut order: Vec<usize> = (0..v.s.joints.len()).collect();
    order.sort_by_key(|k| (depth(*k), *k));
    order
}
fn joints(v: &View, middle: P) -> Vec<CadJoint> {
    let movers = links::movers(v.s);
    let above = |k: usize| v.s.joints[k].parent.and_then(|g| movers[g]);
    let order = order(v);
    order
        .iter()
        .map(|&k| {
            let j = &v.s.joints[k];
            let mut parts: Vec<u32> = v.s.groups[j.group].parts.clone();
            parts.sort_unstable();
            CadJoint {
                name: j.name.chars().take(64).collect(),
                kind: j.kind,
                role: j.role,
                origin: (v.turn * vec(j.origin) - middle).into(),
                axis: (v.turn * vec(j.axis).normalize()).into(),
                limits: j.limits,
                parent: above(k).map(|p| order.iter().position(|q| *q == p).unwrap()),
                parts: ranges(parts.into_iter()),
            }
        })
        .collect()
}

/// Writes the findings that are not skipped into a robot and gives it the CAD's shape. The
/// result is checked as a robot on its own; whether it also suits a game (starting place, robot
/// limits, piece sizes) is the season's own check, or `apply_in`.
pub fn apply(r: &Robot, d: &Derived, skip: &[String]) -> Result<Robot> {
    // The game's largest piece is unknown here. The clearance the robot had was enough for it.
    let clear = (r.profile.outlet[2] - r.profile.size[2] / 2.).max(0.);
    let out = write(r, d, skip, clear)?;
    let mut s: Season = serde_json::from_str(ALONE)?;
    let mut lone = out.clone();
    (lone.side, lone.start, lone.route) = (0, [5., 5., 0.], vec![]);
    (lone.allowed_pieces, lone.preload, lone.preload_type) = (None, 0, None);
    s.robots = vec![lone];
    s.validate()?;
    Ok(out)
}
/// Farthest a robot's starting place is moved to make room for its real size, m.
const NUDGE: f32 = 0.5;
/// `apply` for one robot of a game: shots clear the robot by the game's own piece size, and the
/// whole game must still pass its checks. A real robot is often larger than the one it replaces.
/// When it no longer fits where that one started, it starts at the nearest place where it does,
/// facing the same way; `moved` says so.
pub fn apply_in(s: &Season, slot: usize, d: &Derived, skip: &[String]) -> Result<Season> {
    let r = s
        .robots
        .get(slot)
        .with_context(|| format!("E_SLOT the game has no robot {slot}"))?;
    let clear = s
        .pieces()
        .enumerate()
        .filter(|(k, _)| r.accepts(s, *k))
        .map(|(_, p)| p.extent())
        .fold(0., f32::max);
    let mut out = s.clone();
    out.robots[slot] = write(r, d, skip, clear)?;
    let Err(e) = out.validate() else {
        return Ok(out);
    };
    // Only a place that is taken, off the starting line or too near the wall is worth moving for.
    let place = |e: &anyhow::Error| {
        ["E_OVERLAP", "E_START", "E_PROFILE"]
            .iter()
            .any(|code| e.to_string().starts_with(code))
    };
    let [x, y, heading] = r.start;
    let fits = |out: &mut Season| {
        // Straight back first: a robot starts with its front at a line or against something.
        for step in 1..=(NUDGE / 0.02) as i32 {
            for turn in [0., 45., -45., 90., -90., 135., -135., 180.] {
                let (sin, cos) = (heading + std::f32::consts::PI + f32::to_radians(turn)).sin_cos();
                let by = 0.02 * step as f32;
                let at = [x + cos * by, y + sin * by].map(|v| (v * 1e3).round() / 1e3);
                out.robots[slot].start = [at[0], at[1], heading];
                match out.validate() {
                    Ok(()) => return true,
                    Err(e) if place(&e) => {}
                    Err(_) => return false,
                }
            }
        }
        false
    };
    if !place(&e) {
        return Err(e);
    }
    if fits(&mut out) {
        return Ok(out);
    }
    let [l, w, _] = out.robots[slot].profile.size;
    Err(e.context(format!(
        "E_PLACE with this CAD {} is {l:.2} m long and {w:.2} m wide, and it does not fit where it starts or within {NUDGE} m of there. Move its starting place or the robots next to it, then try again",
        r.id
    )))
}
/// Says that `apply_in` had to move a robot's starting place, and where to.
pub fn moved(before: &Season, after: &Season, slot: usize) -> Option<String> {
    let (a, b) = (before.robots.get(slot)?, after.robots.get(slot)?);
    let by = (a.start[0] - b.start[0]).hypot(a.start[1] - b.start[1]);
    (by > 0.).then(|| {
        format!(
            "{} is too large for the place it started from, so it now starts {:.0} cm away, at x {:.2} m and y {:.2} m.",
            b.id,
            by * 100.,
            b.start[0],
            b.start[1]
        )
    })
}
/// An empty field with a tiny piece: every check on it is about the robot.
const ALONE: &str = r#"{"version":1,"id":"check","revision":"v1","manual":"-","variant":"-","field":[10,10],
"cad_offset":[0,0,0],"cad_rotation":[0,0,0],"blocks":[],
"targets":[{"id":"t","side":0,"center":[9,9,1],"radius":0.1,"points":0,"delay":0}],"robots":[],
"coverage":[{"source":"-","status":"Automatic","impact":"-","required":true}],
"phases":[{"id":"phase","ticks":1,"control":"Drive","active":"Both","count_entries":false}],
"piece":{"id":"piece","radius":0.02,"mass":0.1,"friction":0.5,"bounce":0,"spawns":[]}}"#;
fn write(r: &Robot, d: &Derived, skip: &[String], clear: f32) -> Result<Robot> {
    ensure!(
        !skip.iter().any(|f| f == "/profile/size"),
        "E_CAD the size cannot be left out: the CAD shape is built inside it"
    );
    let use_it: Vec<&Finding> = d
        .findings
        .iter()
        .filter(|f| !skip.contains(&f.field))
        .collect();
    let mut base = r.clone();
    let sets = |group: &str| use_it.iter().any(|f| f.field.starts_with(group));
    if base.equipment.is_none() && (sets("/equipment/") || base.arm.is_none() && sets("/arm/")) {
        // What a robot without the block can already do, written out: an arm alone would
        // otherwise start it placing and climbing.
        base.equipment = Some(Equipment {
            intake_height: None,
            intake: r.can(Action::Intake),
            shooter: r.can(Action::Fire),
            place: r.can(Action::Place),
            climb: r.can(Action::Climb),
            intake_edge: Edge::Front,
            intake_width: None,
            transfer_ticks: 0,
            elevation_spread: 0.,
            shoot_on_move: None,
            spinup_ticks: None,
        });
    }
    if base.arm.is_none() && sets("/arm/") {
        let size = &r.profile.size;
        base.arm = Some(Arm {
            reach: (size[0] / 2. + 0.14).max(0.1),
            height: (size[2] / 2.).max(0.1),
            lift: 0.,
            stroke: None,
            place_ticks: None,
            ticks: 100,
        });
    }
    let armed = base.arm.is_some();
    let mut json = serde_json::to_value(&base)?;
    for f in &use_it {
        // Climbing needs an arm. The user may have left its findings out.
        if !armed && f.field == "/equipment/climb" {
            continue;
        }
        let (parent, key) = f
            .field
            .rsplit_once('/')
            .with_context(|| format!("E_CAD {} is not a robot field", f.field))?;
        json.pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .with_context(|| format!("E_CAD {} is not a robot field", f.field))?
            .insert(key.into(), f.value.clone());
    }
    let mut out: Robot =
        serde_json::from_value(json).context("E_CAD a finding does not fit the robot")?;
    if sets("/power") {
        // What the CAD cannot say about the battery and the mechanisms stays what it was.
        out.power = out.power.take().map(|p| p.complete(&out, r.power.as_ref()));
    }
    let mut cad = d.cad.clone();
    // The inertia belongs to the mass the CAD found. A robot that keeps its own mass keeps the
    // way it is spread, not the amount.
    let found = d.findings.iter().find(|f| f.field == "/profile/mass");
    if let (Some(i), Some(m)) = (&mut cad.inertia, found.and_then(|f| f.value.as_f64())) {
        *i = i.map(|x| x * out.profile.mass / m as f32);
    }
    out.cad = Some(cad);
    let [l, w, h] = out.profile.size;
    if out.can(Action::Fire) {
        // The engine releases a piece above the box, never inside it.
        out.profile.outlet[2] = out.profile.outlet[2].max(h / 2. + clear + 0.001);
    }
    if let Some(e) = &mut out.equipment {
        let side = match e.intake_edge {
            Edge::Left | Edge::Right => l,
            _ => w,
        };
        e.intake_width = e.intake_width.map(|x| x.min(side));
    }
    Ok(out)
}
