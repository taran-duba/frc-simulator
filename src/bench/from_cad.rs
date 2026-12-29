//! A bench made from the parts of an imported robot. The chosen parts are looked at from the side,
//! or from the front when the rollers run front to back: what turns and is round becomes a roller,
//! a conveyor belt becomes a belt, and everything else in the way of a piece becomes the closed
//! outline it has in the slice the piece travels through.
//!
//! CAD says where things are, not how the mechanism is used. Whatever is filled in here gets a
//! note, and the user edits the result like any other bench.
use super::{
    solve::{self, V2},
    *,
};
use crate::cad::{
    derive, import,
    links::{self, entry, vec},
    parts::{self, Kind},
    Assembly, JointKind, JointRole, Setup,
};
use anyhow::{ensure, Context, Result};
use rapier3d::na::{Isometry3, Matrix3, Point3, Rotation3, Translation3, UnitQuaternion, Vector3};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
};

mod outline;
mod route;
use outline::{bounds, foot, outlines};
use route::{Surface, Way};

type V3 = Vector3<f64>;
type Pose = Isometry3<f64>;
type Face = [V3; 3];

/// Typical values, for what the CAD cannot say. Every one is named in a note.
const VOLTS: f32 = 10.;
const LIMIT: f32 = 40.;
const EFFICIENCY: f32 = 0.9;
const MOTOR: &str = "neo";
/// Free speed of a roller's surface when its gearing is unknown, m/s.
const SURFACE: f32 = 4.;
const PLATE: f32 = 0.3;
const CLOTH: f32 = 0.5;
const CARPET: f32 = 0.8;
const APPROACH: f32 = 1.;
/// Bottom edge of a bumper over the floor, m.
const BUMPER_LOW: f64 = 0.03;
/// Hardness (Shore A) and depth (m) of a surface nobody describes.
const SLEEVE: (f32, f32) = (30., 0.003);
const WHEEL: (f32, f32) = (50., 0.025);
const CONVEYOR: (f32, f32) = (40., 0.004);
/// Added around an outline that already has its true size, m.
const SKIN: f32 = 0.001;
/// Directions closer than this (cosine) are the same; about 8 degrees.
const LEVEL: f64 = 0.99;
/// Fewer walls than a bench may hold, so there is room to add some.
const WALLS: usize = 48;
/// Wheels that cover less than this share of their shaft are separate wheels, not one roller.
const GAPS: f64 = 0.6;
/// Most separate wheels on one shaft, and most rollers a bench holds.
const WHEELS: usize = 8;
const ROLLERS: usize = 32;

fn v3(v: Vector3<f32>) -> V3 {
    v.cast()
}
fn list(names: impl IntoIterator<Item = String>) -> String {
    let names: Vec<String> = names.into_iter().collect();
    let more = names.len().saturating_sub(4);
    let mut out = names.into_iter().take(4).collect::<Vec<_>>().join(", ");
    if more > 0 {
        out.push_str(&format!(" and {more} more"));
    }
    out
}

/// Where the robot stands: axes X forward, Y left, Z up, with the floor at 0.
struct Stand {
    pose: Pose,
    /// Half length and half width, and the height of the bumpers. None for a mechanism alone.
    robot: Option<([f64; 2], f64)>,
}
impl Stand {
    fn new(dir: &Path, a: &Assembly, s: &Setup, chosen: &[usize]) -> Self {
        // Anything `derive` refuses is not a whole robot. The mechanism can still be tested. What
        // has neither bumpers nor drive wheels is only a mechanism, whatever its outline.
        let drives = s.joints.iter().any(|j| j.role == JointRole::DriveWheel)
            || a.parts.iter().any(|p| links::is_bumper(p, links::root(a)));
        let whole = derive::derive(dir, a, s).ok().and_then(|d| {
            let size = d.findings.iter().find(|f| f.field == "/profile/size")?;
            let size: [f64; 3] = serde_json::from_value(size.value.clone()).ok()?;
            let [x, y, z, w] = d.cad.placement.rotation.map(f64::from);
            let turn = UnitQuaternion::from_quaternion([x, y, z, w].into());
            let at = v3(vec(d.cad.placement.position)) + V3::z() * (size[2] / 2.);
            Some(Self {
                pose: Pose::from_parts(at.into(), turn),
                robot: drives.then_some(([size[0] / 2., size[1] / 2.], d.cad.base.into())),
            })
        });
        whole.unwrap_or_else(|| {
            let (front, up) = (v3(vec(s.front.vector())), v3(vec(s.up.vector())));
            let turn = Rotation3::from_matrix_unchecked(Matrix3::from_rows(&[
                front.transpose(),
                up.cross(&front).transpose(),
                up.transpose(),
            ]));
            let corners = |i: usize| a.parts[i].r#box.map(|c| turn * v3(vec(c)));
            let all = chosen.iter().flat_map(|i| corners(*i));
            let (low, high) = all
                .fold((V3::repeat(f64::MAX), V3::repeat(f64::MIN)), |(a, b), c| {
                    (a.inf(&c), b.sup(&c))
                });
            let floor = (0..a.parts.len())
                .flat_map(corners)
                .map(|c| c.z)
                .fold(f64::MAX, f64::min);
            let at = -V3::new((low.x + high.x) / 2., (low.y + high.y) / 2., floor);
            Self {
                pose: Pose::from_parts(at.into(), UnitQuaternion::from_rotation_matrix(&turn)),
                robot: None,
            }
        })
    }
}

/// Parts on one shaft that turn together.
struct Axle {
    name: String,
    role: JointRole,
    joint: Option<usize>,
    parts: Vec<usize>,
    at: V3,
    axis: V3,
}
/// A roller or belt in the making.
struct Turner {
    name: String,
    role: JointRole,
    joint: Option<usize>,
    from: V2,
    to: V2,
    belt: bool,
    /// Only shafts, gears and pulleys: it may drive a belt but touches no piece itself.
    bare: bool,
    radius: f64,
    /// Across the mechanism.
    side: [f64; 2],
    /// Separate wheels on the shaft, when they leave more than `GAPS` of it bare.
    wheels: Vec<[f64; 2]>,
    tread: Tread,
    inertia: f64,
    drive: Option<Motor>,
    follows: Option<(usize, f32)>,
}
impl Turner {
    fn surface(&self, id: usize) -> Surface {
        Surface {
            from: self.from,
            to: self.to,
            radius: self.radius,
            hard: self.radius - 0.8 * f64::from(self.tread.depth),
            powered: Some(id),
        }
    }
}

struct Maker<'a> {
    a: &'a Assembly,
    s: &'a Setup,
    /// Per part: its triangles where the robot stands, for chosen parts only.
    mesh: BTreeMap<usize, Vec<Face>>,
    piece: &'a BenchPiece,
    /// Half its size along the mechanism, across it and up, as it lies.
    half: V3,
    /// From its middle down to what it lies on: not always half, as a hull may be off centre.
    down: f64,
    robot: Option<([f64; 2], f64)>,
    notes: Vec<String>,
    /// Joints of the setup that the bench really drives, each with the roller or belt (by its
    /// place in the list) that it turns: with the joint's own motor and ratio, or through the
    /// CAD's gearing from a joint that has them.
    drove: Vec<(usize, usize)>,
    /// Rollers that do not reach the piece on its way through. They prove nothing.
    idle: BTreeSet<usize>,
    /// `drove` by the names the rollers and belts got in the sketch.
    named: Vec<Drove>,
}
/// A joint of the setup that a bench made from CAD drives, and the roller or belt it turns there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Drove {
    pub joint: usize,
    pub element: String,
}
/// A bench made from CAD with what was assumed and what it really drives.
pub struct Made {
    pub bench: Bench,
    pub notes: Vec<String>,
    pub drove: Vec<Drove>,
}

/// Builds a bench from the chosen parts of an imported robot. The notes name every guess, and what
/// the user has to put right first when the bench cannot run as it is.
pub fn bench(
    dir: &Path,
    a: &Assembly,
    s: &Setup,
    parts: &[u32],
    piece: &BenchPiece,
) -> Result<(Bench, Vec<String>)> {
    made(dir, a, s, parts, piece).map(|m| (m.bench, m.notes))
}
/// `bench`, with the joints of the setup that the sketch drives. A part that is only drawn, held
/// still or out of the piece's way is not among them.
pub fn made(
    dir: &Path,
    a: &Assembly,
    s: &Setup,
    parts: &[u32],
    piece: &BenchPiece,
) -> Result<Made> {
    links::check(a, s)?;
    ensure!(
        parts.iter().all(|p| (*p as usize) < a.parts.len()),
        "E_BENCH_CAD a chosen part is not in this robot"
    );
    let ignored: BTreeSet<u32> = (s.parts.iter())
        .filter(|p| p.ignored)
        .map(|p| p.part)
        .collect();
    let chosen: BTreeSet<usize> = (parts.iter())
        .filter(|p| !ignored.contains(p))
        .map(|p| *p as usize)
        .collect();
    ensure!(
        !chosen.is_empty(),
        "E_BENCH_CAD choose the parts of one mechanism first: its rollers, and the plates a piece touches"
    );
    // Every gap is measured in pieces, and JSON has no infinity: it would reach the user as an
    // empty field.
    let text = serde_json::to_value(piece)?;
    let whole = serde_json::from_value::<BenchPiece>(text.clone())
        .is_ok_and(|p| serde_json::to_value(p).is_ok_and(|again| again == text));
    ensure!(
        whole && (0.005..=0.6).contains(&piece.radius),
        "E_BENCH_CAD choose a piece with a radius from 0.005 to 0.6 m and no number out of range"
    );
    let chosen: Vec<usize> = chosen.into_iter().collect();
    let stand = Stand::new(dir, a, s, &chosen);
    let mut m = Maker {
        a,
        s,
        mesh: BTreeMap::new(),
        piece,
        half: V3::zeros(),
        down: 0.,
        robot: stand.robot,
        notes: vec![],
        drove: vec![],
        idle: BTreeSet::new(),
        named: vec![],
    };
    if chosen.len() < parts.iter().collect::<BTreeSet<_>>().len() {
        m.notes
            .push("Parts that are left out of the robot are left out here too.".into());
    }
    let (poses, frames) = m.poses(&stand.pose, &chosen);
    m.read(dir, &stand.pose, &poses, &chosen)?;
    let mut axles = m.axles(&frames, &chosen);
    m.turn(&mut axles);
    m.build(axles)
}

impl Maker<'_> {
    /// Where each group stands, relative to where it is drawn, and each joint's point and axis
    /// there. An intake drawn folded away is put where it picks up.
    fn poses(&mut self, stand: &Pose, chosen: &[usize]) -> (Vec<Pose>, Vec<(V3, V3)>) {
        let s = self.s;
        let drawn: Vec<(V3, V3)> = (s.joints.iter())
            .map(|j| {
                (
                    (stand * Point3::from(v3(vec(j.origin)))).coords,
                    (stand * v3(vec(j.axis))).normalize(),
                )
            })
            .collect();
        let movers = links::movers(s);
        let moved = |k: usize, q: f64| -> Pose {
            let (at, axis) = drawn[k];
            match s.joints[k].kind {
                JointKind::Slider => Translation3::from(axis * q).into(),
                JointKind::Revolute => {
                    let r = UnitQuaternion::from_scaled_axis(axis * q);
                    Pose::from_parts((at - r * at).into(), r)
                }
            }
        };
        let place = |group: Option<usize>, set: &[f64]| -> Pose {
            let mut out = Pose::identity();
            let mut at = group.and_then(|g| movers[g]);
            while let Some(k) = at {
                out = moved(k, set[k]) * out;
                at = s.joints[k].parent.and_then(|g| movers[g]);
            }
            out
        };
        let rides = |k: usize, on: usize| {
            let mut at = Some(k);
            while let Some(k) = at {
                if k == on {
                    return true;
                }
                at = s.joints[k].parent.and_then(|g| movers[g]);
            }
            false
        };
        let has = |g: usize| {
            s.groups[g]
                .parts
                .iter()
                .any(|p| chosen.contains(&(*p as usize)))
        };
        let mut set = vec![0.; s.joints.len()];
        for (k, j) in s.joints.iter().enumerate() {
            let (JointRole::IntakeDeploy, Some(limits)) = (j.role, j.limits) else {
                continue;
            };
            let carried: Vec<usize> = (0..s.joints.len())
                .filter(|r| *r != k && rides(*r, k) && has(s.joints[*r].group))
                .collect();
            let low = |q: f64| {
                let mut set = set.clone();
                set[k] = q;
                carried
                    .iter()
                    .map(|r| {
                        let on = place(s.joints[*r].parent, &set);
                        (on * Point3::from(drawn[*r].0)).z
                    })
                    .fold(f64::MAX, f64::min)
            };
            if carried.is_empty() {
                continue;
            }
            let best = limits
                .map(f64::from)
                .into_iter()
                .filter(|q| low(*q) > 0.)
                .min_by(|a, b| low(*a).total_cmp(&low(*b)));
            if let Some(q) = best.filter(|q| low(0.) - low(*q) > 0.03) {
                set[k] = q;
                self.notes.push(format!(
                    "{} is drawn folded away. It is shown at the end of its travel, where its rollers are lowest.",
                    j.name
                ));
            }
        }
        let poses: Vec<Pose> = (0..s.groups.len()).map(|g| place(Some(g), &set)).collect();
        let frames = (s.joints.iter().enumerate())
            .map(|(k, j)| {
                let on = place(j.parent, &set);
                ((on * Point3::from(drawn[k].0)).coords, on * drawn[k].1)
            })
            .collect();
        (poses, frames)
    }

    fn read(&mut self, dir: &Path, stand: &Pose, poses: &[Pose], chosen: &[usize]) -> Result<()> {
        let (xyz, idx) = (import::mesh(dir, false)?, import::mesh(dir, true)?);
        let xyz = xyz.as_chunks::<4>().0.as_chunks::<3>().0;
        let idx = idx.as_chunks::<4>().0.as_chunks::<3>().0;
        let mut on = vec![*stand; self.a.parts.len()];
        for (g, pose) in self.s.groups.iter().zip(poses) {
            for p in &g.parts {
                on[*p as usize] = pose * stand;
            }
        }
        for &i in chosen {
            let p = &self.a.parts[i];
            let faces = usize::try_from(p.first)
                .ok()
                .and_then(|first| idx.get(first..first.checked_add(p.count as usize)?))
                .context("E_CAD indices.bin does not match assembly.json")?;
            let faces = faces
                .iter()
                .map(|f| {
                    let mut out = [V3::zeros(); 3];
                    for (o, k) in out.iter_mut().zip(f) {
                        let p = xyz
                            .get(u32::from_le_bytes(*k) as usize)
                            .context("E_CAD indices.bin does not match positions.bin")?;
                        let p = p.map(|b| f64::from(f32::from_le_bytes(b)));
                        *o = (on[i] * Point3::from(p)).coords;
                    }
                    Ok(out)
                })
                .collect::<Result<Vec<Face>>>()?;
            self.mesh.insert(i, faces);
        }
        Ok(())
    }

    fn kind(&self, i: usize) -> Option<Kind> {
        entry(self.a, Some(self.s), i).map(|e| e.kind)
    }
    fn named(&self, i: usize, words: &[&str]) -> bool {
        let name = self.a.parts[i].name.to_lowercase();
        words.iter().any(|w| name.contains(w))
    }
    fn points(&self, i: usize) -> impl Iterator<Item = V3> + '_ {
        self.mesh[&i].iter().flatten().copied()
    }

    /// What a shaft carries besides wheels does not touch pieces.
    fn hardware(&self, i: usize) -> bool {
        match self.kind(i) {
            Some(k) => matches!(
                k,
                Kind::Gear
                    | Kind::Pulley
                    | Kind::Sprocket
                    | Kind::Bearing
                    | Kind::Shaft
                    | Kind::Hub
                    | Kind::Motor
                    | Kind::Gearbox
                    | Kind::Fastener
                    | Kind::Belt
                    | Kind::Chain
            ),
            None => {
                let words = ["gear", "pinion", "pulley", "sprocket", "shaft", "bearing"];
                self.named(i, &words) && !self.named(i, &["roller", "wheel"])
            }
        }
    }
    /// Everything among the chosen parts that turns on its own axis.
    fn axles(&mut self, frames: &[(V3, V3)], chosen: &[usize]) -> Vec<Axle> {
        let mut out: Vec<Axle> = vec![];
        let mut used = BTreeSet::new();
        let (mut wheels, mut held) = (vec![], vec![]);
        for (k, j) in self.s.joints.iter().enumerate() {
            let parts: Vec<usize> = (self.s.groups[j.group].parts.iter())
                .map(|p| *p as usize)
                .filter(|p| chosen.contains(p))
                .collect();
            if parts.is_empty() {
                continue;
            }
            if j.role == JointRole::DriveWheel {
                wheels.push(j.name.clone());
                parts.iter().for_each(|p| drop(self.mesh.remove(p)));
                continue;
            }
            let spins = matches!(
                j.role,
                JointRole::IntakeRoller
                    | JointRole::Feeder
                    | JointRole::ShooterWheel
                    | JointRole::Other
            );
            if !spins || j.kind == JointKind::Slider {
                held.push(j.name.clone());
                continue;
            }
            used.extend(parts.iter().copied());
            out.push(Axle {
                name: j.name.clone(),
                role: j.role,
                joint: Some(k),
                parts,
                at: frames[k].0,
                axis: frames[k].1,
            });
        }
        if !wheels.is_empty() {
            self.notes
                .push(format!("Drive wheels are left out: {}.", list(wheels)));
        }
        if !held.is_empty() {
            self.notes.push(format!(
                "Held still where drawn: {}. Add a pivot if a piece can push it aside.",
                list(held)
            ));
        }
        // Wheels nobody gave a joint.
        for &i in chosen {
            let wheel = match self.kind(i) {
                Some(k) => k == Kind::Wheel,
                None => self.named(i, &["roller", "wheel"]),
            };
            if used.contains(&i) || !wheel || !self.mesh.contains_key(&i) {
                continue;
            }
            let (low, high) = self
                .points(i)
                .fold((V3::repeat(f64::MAX), V3::repeat(f64::MIN)), |(a, b), p| {
                    (a.inf(&p), b.sup(&p))
                });
            let at = (low + high) / 2.;
            let Some(axis) = [V3::y(), V3::x(), V3::z()]
                .into_iter()
                .find(|u| round(self.points(i), &at, u).is_some())
            else {
                continue;
            };
            let same = |x: &&mut Axle| {
                x.joint.is_none() && x.axis == axis && (x.at - at).cross(&axis).norm() < 0.005
            };
            match out.iter_mut().find(same) {
                Some(x) => x.parts.push(i),
                None => out.push(Axle {
                    name: self.a.parts[i].name.clone(),
                    role: JointRole::Other,
                    joint: None,
                    parts: vec![i],
                    at,
                    axis,
                }),
            }
        }
        // The notes name a roller, so two that share a name need telling apart here already.
        let mut names = BTreeSet::new();
        for x in &mut out {
            let name = x.name.trim().to_string();
            let mut n = 2;
            x.name.clone_from(&name);
            while !names.insert(x.name.clone()) {
                x.name = format!("{name} {n}");
                n += 1;
            }
        }
        out
    }

    /// Turns everything so that the rollers run across the view, and an intake faces right.
    fn turn(&mut self, axles: &mut Vec<Axle>) {
        let along = |u: V3| {
            axles
                .iter()
                .filter(|x| x.axis.dot(&u).abs() > LEVEL)
                .count()
        };
        let sideways = along(V3::x()) > along(V3::y());
        let across = if sideways { V3::x() } else { V3::y() };
        // Which of the two ways to look: an intake is at the end where its lowest roller is.
        let forward = if sideways { V3::y() } else { V3::x() };
        let lowest = (axles.iter())
            .filter(|x| x.role != JointRole::ShooterWheel && x.axis.dot(&across).abs() > LEVEL)
            .min_by(|a, b| a.at.z.total_cmp(&b.at.z));
        let high = 4. * f64::from(self.piece.radius) + 0.1;
        let back = self.robot.is_some()
            && lowest.is_some_and(|x| x.at.z < high && x.at.dot(&forward) < -0.05);
        let angle = match (sideways, back) {
            (false, false) => 0.,
            (false, true) => 180f64,
            (true, false) => -90.,
            (true, true) => 90.,
        };
        if sideways || back {
            self.notes.push(format!(
                "The view is turned so that the robot's {} is on the right.",
                match (sideways, back) {
                    (false, _) => "back",
                    (true, false) => "left side",
                    (true, true) => "right side",
                }
            ));
        }
        let turn = UnitQuaternion::from_axis_angle(&V3::z_axis(), angle.to_radians());
        for p in self.mesh.values_mut().flatten().flatten() {
            *p = turn * *p;
        }
        if sideways {
            if let Some((half, _)) = &mut self.robot {
                half.swap(0, 1);
            }
        }
        let mut lost = vec![];
        axles.retain_mut(|x| {
            (x.at, x.axis) = (turn * x.at, turn * x.axis);
            let level = x.axis.y.abs() > LEVEL;
            if !level {
                lost.push(x.name.clone());
                x.parts.iter().for_each(|p| drop(self.mesh.remove(p)));
            }
            level
        });
        if !lost.is_empty() {
            self.notes.push(format!(
                "Left out because they do not turn in the plane of this view: {}. A side view cannot show them.",
                list(lost)
            ));
        }
    }

    /// A roller from what sits on one shaft. None when it is not round.
    fn roller(&mut self, x: &Axle) -> Option<Turner> {
        let mut rim: Vec<usize> = (x.parts.iter().copied())
            .filter(|i| !self.hardware(*i))
            .collect();
        let bare = rim.is_empty();
        if bare {
            rim = x.parts.clone();
        }
        let radius = |i: usize| {
            self.points(i)
                .map(|p| (p.x - x.at.x).hypot(p.z - x.at.z))
                .fold(0., f64::max)
        };
        let most = rim.iter().map(|i| radius(*i)).fold(0., f64::max);
        rim.retain(|i| radius(*i) >= 0.8 * most);
        let radius = round(rim.iter().flat_map(|i| self.points(*i)), &x.at, &V3::y())?;
        if !(0.003..=0.5).contains(&radius) {
            return None;
        }
        let mut sides: Vec<[f64; 2]> = rim
            .iter()
            .map(|i| {
                self.points(*i)
                    .fold([f64::MAX, f64::MIN], |[a, b], p| [a.min(p.y), b.max(p.y)])
            })
            .collect();
        sides.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let side = sides
            .iter()
            .fold([f64::MAX, f64::MIN], |[a, b], s| [a.min(s[0]), b.max(s[1])]);
        // Wheels that touch or overlap are one; what is left are the wheels a piece can fall between.
        let mut wheels: Vec<[f64; 2]> = vec![];
        for s in &sides {
            match wheels.last_mut() {
                Some(last) if s[0] <= last[1] + 0.002 => last[1] = last[1].max(s[1]),
                _ => wheels.push(*s),
            }
        }
        let covered: f64 = wheels.iter().map(|s| s[1] - s[0]).sum();
        if bare || covered >= GAPS * (side[1] - side[0]) || wheels.len() < 2 {
            wheels.clear();
        } else if wheels.len() > WHEELS {
            self.notes.push(format!(
                "{} has {} separate wheels, more than the bench takes on one shaft, so it is one roller without gaps.",
                x.name,
                wheels.len()
            ));
            wheels.clear();
        } else {
            self.notes.push(format!(
                "{} is {} separate wheels with gaps between them, as drawn.",
                x.name,
                wheels.len()
            ));
        }
        let tread = if bare {
            tread(SLEEVE.0, SLEEVE.1, radius)
        } else {
            self.tread(x, &rim, radius)
        };
        Some(Turner {
            name: x.name.clone(),
            role: x.role,
            joint: x.joint,
            from: V2::new(x.at.x, x.at.z),
            to: V2::new(x.at.x, x.at.z),
            belt: false,
            bare,
            radius,
            side,
            wheels,
            tread,
            inertia: x.parts.iter().map(|i| self.spin(*i, x)).sum(),
            drive: None,
            follows: None,
        })
    }
    /// Inertia of one part about the shaft, kg m².
    fn spin(&self, i: usize, x: &Axle) -> f64 {
        let p = &self.a.parts[i];
        let set = self.s.parts.iter().find(|q| q.part as usize == i);
        let mass = f64::from(set.and_then(|q| q.mass).unwrap_or(p.mass)).max(0.);
        // As a ring or disc: the mean square distance of its surface from the shaft, which a mesh
        // gives without knowing how the part is turned.
        let (mut sum, mut area) = (0., 0.);
        for [a, b, c] in &self.mesh[&i] {
            let own = (b - a).cross(&(c - a)).norm();
            let mid = (a + b + c) / 3. - x.at;
            sum += own * (mid.x * mid.x + mid.z * mid.z);
            area += own;
        }
        mass * sum / area.max(1e-12)
    }
    fn tread(&mut self, x: &Axle, rim: &[usize], radius: f64) -> Tread {
        let wheel = rim
            .iter()
            .find_map(|i| entry(self.a, Some(self.s), *i)?.wheel.as_ref());
        let soft = |w: &str| {
            ["alumin", "steel", "brass", "nylon"]
                .iter()
                .all(|m| !w.contains(m))
        };
        let known = wheel.and_then(|w| Some((w.durometer?, w.tread_depth.unwrap_or(WHEEL.1))));
        let guess = match wheel {
            Some(w) if w.material.as_deref().is_some_and(|m| !soft(m)) => (95., 0.001),
            Some(_) => WHEEL,
            None if rim.iter().any(|i| self.named(*i, &["wheel"])) => WHEEL,
            None => SLEEVE,
        };
        let (shore, depth) = known.unwrap_or(guess);
        let t = tread(shore, depth, radius);
        if known.is_none() {
            self.notes.push(format!(
                "The CAD does not say how soft {} is. It was taken as \"{}\", {:.0} mm deep.",
                x.name,
                t.material,
                t.depth * 1000.
            ));
        }
        t
    }

    /// The chosen part as a conveyor belt, when its outline is a straight run round two ends.
    fn belt(&self, i: usize, line: &[V2], side: [f64; 2]) -> Option<Turner> {
        if self.kind(i) != Some(Kind::Belt) && !self.named(i, &["belt", "conveyor"]) {
            return None;
        }
        let (a, b) = (line.iter())
            .flat_map(|a| line.iter().map(move |b| (*a, *b)))
            .max_by(|x, y| (x.0 - x.1).norm().total_cmp(&(y.0 - y.1).norm()))?;
        // The two farthest points sit on the round ends, not quite on the belt's middle line: the
        // belt runs the way it is thinnest across.
        let mut points: Vec<V2> = self.points(i).map(|p| V2::new(p.x, p.z)).collect();
        points.sort_by(|a, b| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap());
        points.dedup();
        let span = |u: V2| {
            (points.iter())
                .map(|p| p.dot(&u))
                .fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(v), b.max(v)])
        };
        let straight = (b - a).try_normalize(1e-9)?;
        let turned = |k: i32| {
            let (sin, cos) = (f64::from(k) * 0.002).sin_cos();
            V2::new(
                straight.x * cos - straight.y * sin,
                straight.x * sin + straight.y * cos,
            )
        };
        let thick = |u: V2| {
            let [a, b] = span(V2::new(-u.y, u.x));
            b - a
        };
        let along = (-100..=100)
            .map(turned)
            .min_by(|a, b| thick(*a).total_cmp(&thick(*b)))?;
        let up = V2::new(-along.y, along.x);
        let ([l, r], [d, t]) = (span(along), span(up));
        let radius = (t - d) / 2.;
        if r - l < 2.6 * radius || radius < 0.003 {
            return None;
        }
        let middle = up * ((t + d) / 2.);
        let (from, to) = (middle + along * (l + radius), middle + along * (r - radius));
        let near = |p: &V2| ((p - foot(*p, from, to)).norm() - radius).abs();
        if line.iter().any(|p| near(p) > 0.1 * radius + 0.002) {
            return None;
        }
        let mass = f64::from(self.a.parts[i].mass).max(0.);
        Some(Turner {
            name: self.a.parts[i].name.clone(),
            role: JointRole::Other,
            joint: None,
            from,
            to,
            belt: true,
            bare: false,
            radius,
            side,
            wheels: vec![],
            tread: tread(CONVEYOR.0, CONVEYOR.1, radius),
            inertia: mass * radius * radius,
            drive: None,
            follows: None,
        })
    }

    /// Inside width and its middle: between the side plates when both are among the parts, else
    /// the length of the rollers.
    fn width(&mut self, turners: &[Turner], rest: &[usize]) -> (f64, f64) {
        let side = |parts: &mut dyn Iterator<Item = [f64; 2]>| {
            parts.reduce(|[a, b], [c, d]| [a.min(c), b.max(d)])
        };
        let Some([low, high]) = side(&mut turners.iter().map(|t| t.side)) else {
            let all = |i: &usize| self.points(*i).map(|p| [p.y, p.y]).collect::<Vec<_>>();
            let [a, b] = side(&mut rest.iter().flat_map(all)).unwrap_or([0., 0.3]);
            return (b - a, (a + b) / 2.);
        };
        let (mid, reach) = ((low + high) / 2., (high - low) / 2.);
        let (mut right, mut left) = (f64::MIN, f64::MAX);
        for i in rest {
            let (a, b) = self
                .points(*i)
                .fold((V3::repeat(f64::MAX), V3::repeat(f64::MIN)), |(a, b), p| {
                    (a.inf(&p), b.sup(&p))
                });
            // A plate: thin across, and alongside at least one roller.
            let beside = turners
                .iter()
                .any(|t| (a.x..=b.x).contains(&t.from.x) && (a.z..=b.z).contains(&t.from.y));
            if b.y - a.y > 0.03 || (b.x - a.x).min(b.z - a.z) < 0.03 || !beside {
                continue;
            }
            if b.y <= mid - 0.7 * reach {
                right = right.max(b.y);
            }
            if a.y >= mid + 0.7 * reach {
                left = left.min(a.y);
            }
        }
        if right > f64::MIN && left < f64::MAX {
            return (left - right, (left + right) / 2.);
        }
        self.notes.push(format!(
            "No side plates were found, so the inside width is the length of the rollers, {:.0} mm.",
            2000. * reach
        ));
        (high - low, mid)
    }

    /// Outlines of one part between `low` and `high` across the mechanism.
    fn shadow(&self, i: usize, low: f64, high: f64) -> Vec<Vec<V2>> {
        let faces: Vec<Vec<V2>> = (self.mesh[&i].iter())
            .filter_map(|f| {
                let mut p = f.to_vec();
                for (y, sign) in [(low, 1.), (high, -1.)] {
                    p = cut(&p, y, sign);
                }
                (p.len() > 1).then(|| p.iter().map(|p| V2::new(p.x, p.z)).collect())
            })
            .collect();
        outlines(&faces)
    }

    fn build(mut self, axles: Vec<Axle>) -> Result<Made> {
        let mut turners: Vec<Turner> = vec![];
        let mut rest: BTreeSet<usize> = self.mesh.keys().copied().collect();
        for x in &axles {
            match self.roller(x) {
                Some(t) => {
                    rest.retain(|p| !x.parts.contains(p));
                    turners.push(t);
                }
                None => self.notes.push(format!(
                    "{} turns but is not round, so it is held still where it is drawn.",
                    x.name
                )),
            }
        }
        let rest: Vec<usize> = rest.into_iter().collect();
        let (width, middle) = self.width(&turners, &rest);
        (self.half, self.down) = lying(self.piece, width);
        // The slice a piece in the middle passes through, just inside the plates at its sides.
        let slab = self.half.y.min(width / 2.).max(0.005) * 0.9;
        let mut walls: Vec<(String, Vec<V2>)> = vec![];
        let mut specks = 0;
        for i in rest {
            let lines = self.shadow(i, middle - slab, middle + slab);
            let Some(first) = lines.first() else {
                continue;
            };
            if self.kind(i) == Some(Kind::Fastener) {
                specks += 1;
                continue;
            }
            if let Some(b) = self.belt(i, first, [middle - width / 2., middle + width / 2.]) {
                turners.push(b);
                continue;
            }
            let name = &self.a.parts[i].name;
            walls.extend(lines.into_iter().map(|l| (name.clone(), l)));
        }
        if specks > 0 {
            self.notes
                .push("Bolts and other fasteners are left out.".into());
        }
        absorb(&mut turners, self.s);
        let bare = turners.iter().filter(|t| t.bare).map(|t| t.name.clone());
        let bare: Vec<String> = bare.collect();
        if !bare.is_empty() {
            self.notes.push(format!(
                "Shafts that carry only gears or pulleys are left out: {}.",
                list(bare)
            ));
            turners.retain(|t| !t.bare);
        }
        // Shafts and hubs inside a roller are never touched.
        let near = |l: &[V2]| {
            (turners.iter())
                .map(|t| {
                    l.iter()
                        .map(|p| (p - foot(*p, t.from, t.to)).norm() - t.radius)
                        .fold([f64::MAX, f64::MIN], |[a, b], d| [a.min(d), b.max(d)])
                })
                .fold([f64::MAX, f64::MAX], |[a, b], d| [a.min(d[0]), b.min(d[1])])
        };
        walls.retain(|(_, l)| near(l)[1] > 0.001 && l.len() > 1);
        walls.sort_by(|(_, a), (_, b)| near(a)[0].total_cmp(&near(b)[0]));
        if walls.len() > WALLS {
            self.notes.push(format!(
                "Only the {WALLS} outlines nearest the rollers are kept, out of {}. Choose fewer parts to say which matter.",
                walls.len()
            ));
            walls.truncate(WALLS);
        }
        if turners.len() > 32 {
            self.notes
                .push("A bench holds 32 rollers, so some were left out.".into());
            turners.truncate(32);
        }
        self.drives(&mut turners);
        self.finish(turners, walls, width, middle)
    }

    /// Motors and gearing from the joints, then from the CAD's gear and belt relations, then
    /// guessed.
    fn drives(&mut self, turners: &mut [Turner]) {
        let joint = |t: &Turner| t.joint.map(|k| &self.s.joints[k]);
        let mut unknown = BTreeSet::new();
        for k in 0..turners.len() {
            let mine = joint(&turners[k]).and_then(|j| Some((j.motor.clone()?, j.motors, j.ratio)));
            let source = match mine {
                Some(_) => None,
                None => turners[k].joint.and_then(|j| self.behind(j)),
            };
            let own = mine.or(source.as_ref().map(|s| s.1.clone()));
            // The same shaft line as an earlier roller must not get the motor a second time.
            let shared = (0..k)
                .filter(|e| turners[*e].drive.is_some())
                .find_map(|e| Some((e, self.geared(turners[e].joint?, turners[k].joint?)?)));
            if let Some((e, ratio)) = shared.filter(|s| (0.01..=100.).contains(&s.1)) {
                turners[k].follows = Some((e, ratio));
                // The CAD's gearing decides how this one turns. A motor or ratio on its own
                // joint that says otherwise is not what the bench runs, and that is said.
                let lead = turners[e].drive.as_ref();
                let said = joint(&turners[k]).and_then(|j| Some((j.motor.as_deref()?, j.ratio)));
                let agrees = match (said, lead) {
                    (None, _) => true,
                    (Some((motor, r)), Some(d)) => {
                        let through = d.ratio / ratio;
                        motor == d.motor && r.is_none_or(|r| (r - through).abs() <= 0.02 * through)
                    }
                    (Some(_), None) => false,
                };
                if agrees {
                    self.drove.extend(turners[k].joint.map(|j| (j, k)));
                } else if let (Some((motor, r)), Some(d)) = (said, lead) {
                    let label =
                        |id: &str| parts::motor(id).map_or(id.to_string(), |m| m.label.clone());
                    self.notes.push(format!(
                        "{} is geared to {} in the CAD, so it runs from that motor at {:.3} motor turns per turn. Its own joint says {}{}, which the bench does not use. Make the two agree: take the motor off the joint, or correct the gearing.",
                        turners[k].name,
                        turners[e].name,
                        d.ratio / ratio,
                        label(motor),
                        r.map_or(String::new(), |r| format!(" at {r} : 1")),
                    ));
                }
                continue;
            }
            let Some((motor, count, ratio)) = own else {
                unknown.insert(k);
                continue;
            };
            // Driven as the setup says: by its own joint's motor, or by the joint it is geared to.
            self.drove.extend(turners[k].joint.map(|j| (j, k)));
            self.drove.extend(source.map(|s| (s.0, k)));
            let guess = self.gearing(&motor, &turners[k]);
            if ratio.is_none() {
                self.notes.push(format!(
                    "{} has a motor but no gear ratio. {guess} motor turns per turn is a guess.",
                    turners[k].name
                ));
            }
            turners[k].drive = Some(Motor {
                motor,
                count: count.unwrap_or(1).clamp(1, 8),
                ratio: ratio.unwrap_or(guess).clamp(0.05, 1000.),
                volts: VOLTS,
                current_limit: Some(LIMIT),
                efficiency: Some(EFFICIENCY),
                on_arm: None,
            });
        }
        // A shaft that only carries the motor or a pulley, geared by the CAD to a roller that is
        // driven here, turns with it at the CAD's ratio: it is the motor side of that roller.
        let turning: BTreeSet<usize> = turners.iter().filter_map(|t| t.joint).collect();
        for e in (0..self.s.joints.len()).filter(|e| !turning.contains(e)) {
            let j = &self.s.joints[e];
            let with = (0..turners.len()).find(|k| {
                let lead = turners[*k].follows.map_or(*k, |f| f.0);
                let same = (j.motor.as_ref(), turners[lead].drive.as_ref());
                self.drove.iter().any(|d| d.1 == *k)
                    && !matches!(same, (Some(m), Some(d)) if *m != d.motor)
                    && turners[*k]
                        .joint
                        .is_some_and(|t| self.geared(t, e).is_some())
            });
            self.drove.extend(with.map(|k| (e, k)));
        }
        let shoots = |t: &Turner| t.role == JointRole::ShooterWheel;
        let (mut own, mut along) = (vec![], vec![]);
        for k in unknown {
            let with = (0..turners.len())
                .filter(|e| {
                    turners[*e].drive.is_some() && shoots(&turners[*e]) == shoots(&turners[k])
                })
                .min_by(|a, b| {
                    let d = |e: &usize| (turners[*e].from - turners[k].from).norm();
                    d(a).total_cmp(&d(b))
                });
            match with {
                Some(e) => {
                    let ratio = (turners[e].radius / turners[k].radius) as f32;
                    turners[k].follows = Some((e, ratio.clamp(0.01, 100.)));
                    along.push(turners[k].name.clone());
                }
                None => {
                    turners[k].drive = Some(Motor {
                        motor: MOTOR.into(),
                        count: 1,
                        ratio: self.gearing(MOTOR, &turners[k]),
                        volts: VOLTS,
                        current_limit: Some(LIMIT),
                        efficiency: Some(EFFICIENCY),
                        on_arm: None,
                    });
                    own.push(turners[k].name.clone());
                }
            }
        }
        if !own.is_empty() {
            let label = parts::motor(MOTOR).map_or(MOTOR, |m| &m.label);
            self.notes.push(format!(
                "No motor is set for {}. One {label} with a typical gear ratio is a guess. Set the motor and ratio on the joint, or here.",
                list(own)
            ));
        }
        if !along.is_empty() {
            self.notes.push(format!(
                "No motor is set for {}. It was geared to the nearest driven roller at the same surface speed, which is a guess.",
                list(along)
            ));
        }
        if !turners.is_empty() {
            self.notes.push(format!(
                "Motors run at {VOLTS} V with a {LIMIT} A limit. The CAD does not say, so set what your robot uses."
            ));
        }
    }
    /// The motor on another joint that this one is geared to, with the turns it makes per turn of
    /// this one.
    #[allow(clippy::type_complexity)]
    fn behind(&self, k: usize) -> Option<(usize, (String, Option<u32>, Option<f32>))> {
        (0..self.s.joints.len()).filter(|e| *e != k).find_map(|e| {
            let j = &self.s.joints[e];
            let motor = j.motor.clone()?;
            let turns = self.geared(k, e)?;
            Some((e, (motor, j.motors, Some(j.ratio.unwrap_or(1.) * turns))))
        })
    }
    fn gearing(&self, motor: &str, t: &Turner) -> f32 {
        if t.role == JointRole::ShooterWheel {
            return 1.;
        }
        let free = parts::motor(motor).map_or(600., |m| m.free_speed);
        ((free * t.radius as f32 / SURFACE).clamp(0.5, 100.) * 10.).round() / 10.
    }
    /// Turns of joint `to` per turn of joint `from`, when gears, belts or chains in the CAD tie
    /// them together. Without direction: that comes from the way the piece has to go.
    fn geared(&self, from: usize, to: usize) -> Option<f32> {
        let mates = |k: usize| {
            let j = &self.s.joints[k];
            let group = &self.s.groups[j.group].parts;
            let on = move |m: &crate::cad::Mate| {
                let mine = |p: usize| group.contains(&(p as u32));
                (mine(m.a) || m.b.is_some_and(mine))
                    && vec(m.axis).dot(&vec(j.axis)).abs() > 0.99
                    && (vec(m.origin) - vec(j.origin)).cross(&vec(j.axis)).norm() < 0.002
            };
            (0..self.a.mates.len()).filter(move |i| on(&self.a.mates[*i]))
        };
        let mut turns: BTreeMap<usize, f32> = mates(from).map(|m| (m, 1.)).collect();
        let mut queue: VecDeque<usize> = turns.keys().copied().collect();
        while let Some(m) = queue.pop_front() {
            for r in &self.a.relations {
                let (next, by) = if r.a == m {
                    (r.b, r.ratio.abs())
                } else if r.b == m {
                    (r.a, 1. / r.ratio.abs())
                } else {
                    continue;
                };
                if by.is_finite() && by > 0. && !turns.contains_key(&next) {
                    turns.insert(next, turns[&m] * by);
                    queue.push_back(next);
                }
            }
        }
        let found = mates(to).find_map(|m| turns.get(&m).copied());
        found
    }

    /// Adds the floor, bumper, start and goal, and turns the rollers the way a piece has to go.
    fn finish(
        mut self,
        mut turners: Vec<Turner>,
        walls: Vec<(String, Vec<V2>)>,
        width: f64,
        middle: f64,
    ) -> Result<Made> {
        let (tall, thick) = (self.half.z, self.half.x.min(self.half.z));
        let intake = turners.iter().any(|t| t.role == JointRole::IntakeRoller);
        let low = turners
            .iter()
            .map(|t| t.from.y.min(t.to.y) - t.radius)
            .fold(f64::MAX, f64::min);
        // An intake that a piece on the floor can reach picks it up there.
        let floor = low < 2. * tall + 0.02 && (intake || self.robot.is_some());
        if floor && self.robot.is_none() {
            self.notes.push("This CAD is not a whole robot, so the floor is taken to be at its lowest point and there is no bumper.".into());
        }
        let right = (turners.iter())
            .map(|t| t.from.x.max(t.to.x) + t.radius)
            .fold(f64::MIN, f64::max);
        let start = floor.then(|| V2::new(right + thick + 0.05, tall + 0.001));

        let mut surfaces: Vec<Surface> = turners
            .iter()
            .enumerate()
            .map(|(k, t)| t.surface(k))
            .collect();
        for (_, l) in &walls {
            for k in 0..l.len() {
                surfaces.push(edge(l[k], l[(k + 1) % l.len()], SKIN));
            }
        }
        if floor {
            surfaces.push(edge(V2::new(-3., 0.), V2::new(3., 0.), 0.));
        }
        let bumper = self.robot.filter(|_| floor).map(|([half, _], top)| {
            [[half, BUMPER_LOW], [half, top], [half - 0.3, top]].map(V2::from)
        });
        let give = thick * f64::from(self.piece.soft.max_squash.unwrap_or(0.3).min(0.3));
        let find = |s: &[Surface]| route::find(s, thick, give, start);
        let bare = find(&surfaces);
        let mut way = None;
        let mut fits = false;
        if let Some([a, b, c]) = bumper {
            let clear = |t: &Turner| {
                [(a, b), (b, c)]
                    .iter()
                    .all(|(a, b)| (t.from - foot(t.from, *a, *b)).norm() > t.radius)
            };
            if turners.iter().all(clear) {
                surfaces.extend([edge(a, b, 0.006), edge(b, c, 0.006)]);
                way = find(&surfaces);
                // The bumper may only change the way, not end it.
                let reach = |w: &Option<Way>| {
                    w.as_ref()
                        .map_or(0, |w| w.touched(&surfaces, 1.1 * thick).len())
                };
                fits = reach(&way) >= reach(&bare) && way.is_some();
                if !fits {
                    let n = surfaces.len();
                    surfaces.truncate(n - 2);
                }
            }
            self.notes.push(if fits {
                format!(
                    "The bumper is drawn from the robot's outline, {:.0} cm high and {:.0} cm off the floor. Its bottom edge is a guess.",
                    b.y * 100.,
                    BUMPER_LOW * 100.
                )
            } else {
                "The bumper is left out because it would close the way in. Draw it if yours is not cut open here.".into()
            });
        }
        if !fits {
            way = bare;
        }
        if way.is_none() && !turners.is_empty() {
            self.notes.push(format!(
                "No gap was found where rollers would grip a {:.0} mm piece against something opposite. Check the size of the piece, and that the plates it runs along are chosen. Which way the rollers turn, the start and the goal are only placeholders until then.",
                2000. * thick
            ));
        }
        let way = way.unwrap_or_else(|| self.plain(&turners, start, thick));
        let way = self.aim(way, &turners, &surfaces, start.is_some(), 1.1 * thick);

        if let Some((k, _)) = way.touched(&surfaces, 1.1 * thick).last() {
            let t = &turners[*k];
            let last = way.points.len() - 1;
            let end = way.points[last];
            if (end - foot(end, t.from, t.to)).dot(&way.heading(last)) < -0.3 * thick {
                self.notes.push(format!(
                    "A piece this size does not seem to fit past {}. Check the size of the piece and the gap there.",
                    t.name
                ));
            }
        }

        // Which way each has to turn to carry the piece along.
        let turn: Vec<f32> = (0..turners.len())
            .map(|k| {
                let s = &surfaces[k];
                let nearest = (0..way.points.len())
                    .min_by(|a, b| s.away(way.points[*a]).total_cmp(&s.away(way.points[*b])));
                let mut at: Vec<usize> = (0..way.points.len())
                    .filter(|i| s.away(way.points[*i]) < 1.1 * thick)
                    .collect();
                if at.is_empty() {
                    self.notes.push(format!(
                        "{} does not seem to touch the piece on its way through. Check which way it turns.",
                        turners[k].name
                    ));
                    self.idle.insert(k);
                    at.extend(nearest);
                }
                let sum: f64 = (at.iter())
                    .map(|i| {
                        let arm = way.points[*i] - s.foot(way.points[*i]);
                        V2::new(-arm.y, arm.x).dot(&way.heading(*i))
                    })
                    .sum();
                if sum < 0. { -1. } else { 1. }
            })
            .collect();
        for k in 0..turners.len() {
            if let Some(d) = &mut turners[k].drive {
                d.volts *= turn[k];
            }
            if let Some((e, ratio)) = &mut turners[k].follows {
                *ratio *= turn[k] * turn[*e];
            }
        }
        if !turners.is_empty() {
            self.notes.push("Which way the rollers turn, where pieces start and where the goal line is were worked out from the gap between the parts. Check them. To run a roller the other way, change its direction.".into());
        }

        let mut b = self.sheet(
            turners,
            walls,
            bumper.filter(|_| fits),
            width,
            middle,
            floor,
        );
        self.goal(&mut b, &way, &surfaces, thick);
        self.start(&mut b, &way, thick);
        Ok(Made {
            bench: b,
            notes: self.notes,
            drove: self.named,
        })
    }

    /// A way for a mechanism that grips nothing: past the rollers from right to left, or upward.
    fn plain(&self, turners: &[Turner], start: Option<V2>, thick: f64) -> Way {
        let ends = (turners.iter()).flat_map(|t| {
            let r = V2::repeat(t.radius);
            [t.from - r, t.from + r, t.to - r, t.to + r]
        });
        let [low, high] = bounds(ends).unwrap_or([V2::repeat(-0.2), V2::repeat(0.2)]);
        let (from, to) = match start {
            Some(s) => (s, V2::new(low.x - thick, s.y)),
            None => (
                V2::new(high.x + thick, low.y - thick),
                V2::new(high.x + thick, high.y + thick),
            ),
        };
        let n = 40;
        Way {
            points: (0..=n)
                .map(|k| from + (to - from) * (k as f64 / n as f64))
                .collect(),
        }
    }
    /// Turns the way round when the mechanism is meant to run the other way: into a shooter, out
    /// of an intake, else upward.
    fn aim(
        &self,
        mut way: Way,
        turners: &[Turner],
        all: &[Surface],
        fixed: bool,
        reach: f64,
    ) -> Way {
        if fixed {
            return way;
        }
        let touched = way.touched(all, reach);
        let rank = |k: usize| match turners[k].role {
            JointRole::IntakeRoller => 0,
            JointRole::ShooterWheel => 2,
            _ => 1,
        };
        let ends = touched.first().zip(touched.last());
        let (a, b) = ends.map_or((1, 1), |(a, b)| (rank(a.0), rank(b.0)));
        let rise = way.points[way.points.len() - 1] - way.points[0];
        let backwards = match a.cmp(&b) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            // Toward the back when it runs level, like an intake.
            _ if rise.y.abs() < 0.02 => rise.x > 0.,
            _ => rise.y < 0.,
        };
        if backwards {
            way.points.reverse();
        }
        way
    }

    fn sheet(
        &mut self,
        turners: Vec<Turner>,
        walls: Vec<(String, Vec<V2>)>,
        bumper: Option<[V2; 3]>,
        width: f64,
        middle: f64,
        floor: bool,
    ) -> Bench {
        let mut names = BTreeSet::new();
        let mut unique = |name: &str| {
            let name: String = name.trim().chars().take(56).collect();
            let name = if name.is_empty() { "Part".into() } else { name };
            let mut out = name.clone();
            let mut n = 2;
            while !names.insert(out.clone()) {
                out = format!("{name} {n}");
                n += 1;
            }
            out
        };
        let p = |v: V2| [v.x, v.y].map(|x| ((x * 1e4).round() / 1e4) as f32);
        let ids: Vec<String> = turners.iter().map(|t| unique(&t.name)).collect();
        // What idles drives nothing, and neither does what is geared only to it.
        let live = |k: usize| !self.idle.contains(&k);
        self.named = (self.drove.iter())
            .filter(|(_, k)| live(*k) && turners[*k].follows.is_none_or(|(e, _)| live(e)))
            .map(|(joint, k)| Drove {
                joint: *joint,
                element: ids[*k].clone(),
            })
            .collect();
        self.named
            .sort_by(|a, b| (a.joint, &a.element).cmp(&(b.joint, &b.element)));
        self.named.dedup();
        let (mut rollers, mut belts) = (vec![], vec![]);
        let mut split: Vec<(String, Vec<[f32; 2]>)> = vec![];
        let half = width / 2.;
        for (k, t) in turners.into_iter().enumerate() {
            let id = ids[k].clone();
            let follows = t.follows.map(|(e, ratio)| (ids[e].clone(), ratio));
            let inertia = t.inertia.clamp(1e-6, 10.) as f32;
            if t.belt {
                belts.push(Belt {
                    id,
                    from: p(t.from),
                    to: p(t.to),
                    radius: t.radius as f32,
                    tread: t.tread,
                    drive: t.drive,
                    follows,
                    inertia,
                    on: None,
                });
                continue;
            }
            let side = t.side.map(|y| (y - middle).clamp(-half, half) as f32);
            let part = f64::from(side[1] - side[0]);
            let spans: Vec<[f32; 2]> = (t.wheels.iter())
                .map(|w| w.map(|y| (y - middle).clamp(-half, half) as f32))
                .filter(|w| w[1] - w[0] > 0.002)
                .collect();
            split.push((id.clone(), spans));
            rollers.push(Roller {
                id,
                center: p(t.from),
                radius: t.radius as f32,
                span: (part > 0.002 && part < 0.95 * width).then_some(side),
                tread: t.tread,
                inertia,
                drive: t.drive,
                follows,
                on: None,
            });
        }
        let mut sheet: Vec<Wall> = walls
            .into_iter()
            .map(|(name, l)| Wall {
                id: unique(&name),
                closed: l.len() > 2,
                points: l.into_iter().map(p).collect(),
                thickness: SKIN,
                friction: PLATE,
                on: None,
            })
            .collect();
        if let Some(line) = bumper {
            sheet.push(Wall {
                id: unique("Bumper"),
                points: line.map(p).into(),
                thickness: 0.006,
                friction: CLOTH,
                closed: false,
                on: None,
            });
        }
        self.notes.push(format!(
            "Friction of plates ({PLATE}) and how pieces arrive are typical values{}.",
            if floor {
                format!(", and so are the carpet ({CARPET}) and driving at {APPROACH} m/s")
            } else {
                String::new()
            }
        ));
        let room = (half - self.half.y).max(0.) as f32;
        let mut made = Bench {
            version: 1,
            name: format!("{:.80} mechanism", self.a.source.name.trim())
                .trim()
                .into(),
            width: width.clamp(0.02, 2.) as f32,
            side_friction: PLATE,
            piece: self.piece.clone(),
            rollers,
            belts,
            walls: sheet,
            pivots: vec![],
            floor: floor.then_some(Floor {
                friction: CARPET,
                speed: APPROACH,
            }),
            feed: Feed {
                at: [0.; 2],
                velocity: [0.; 2],
                count: 2,
                interval: 0.5,
                across: (0.8 * room).min(0.06),
                along: 0.01,
                tilt: 0.3,
            },
            goal: Goal {
                from: [0.; 2],
                to: [0.; 2],
            },
            seconds: 3.,
        };
        // Wheels with gaps become one roller each, while the bench has room for them.
        for (id, spans) in split {
            if spans.len() < 2 {
                continue;
            }
            if made.rollers.len() + spans.len() - 1 > ROLLERS {
                self.notes.push(format!(
                    "{id} is drawn as separate wheels, but the bench is full, so it is one roller without gaps."
                ));
                continue;
            }
            if let Ok(next) = crate::bench::wheels(&made, &id, &spans) {
                made = next;
            }
        }
        made
    }
    /// Across the way out, just after the last grip.
    fn goal(&self, b: &mut Bench, way: &Way, all: &[Surface], thick: f64) {
        let last = way.points.len() - 1;
        let out = way.heading(last);
        let mut at = way.points[last] + out * (0.3 * thick);
        for k in 1..=6 {
            let next = way.points[last] + out * (0.3 + 0.25 * k as f64) * thick;
            if all
                .iter()
                .any(|s| s.away(next) < 0.6 * thick && s.powered.is_none())
            {
                break;
            }
            at = next;
        }
        let across = V2::new(-out.y, out.x) * (2. * thick);
        let p = |v: V2| [v.x as f32, v.y as f32];
        b.goal = Goal {
            from: p(at - across),
            to: p(at + across),
        };
    }
    /// The nearest open place before the first grip, moving toward it.
    fn start(&mut self, b: &mut Bench, way: &Way, thick: f64) {
        let first = way.points[0];
        let back = -way.heading(0);
        let shoots = b.rollers.iter().any(|r| {
            (self.s.joints.iter())
                .any(|j| j.role == JointRole::ShooterWheel && r.id.starts_with(j.name.trim()))
        });
        let speed = if shoots { 3. } else { 1.5 };
        let mut why = None;
        let places: Vec<V2> = if b.floor.is_some() {
            // On the floor itself: the way only knows it to the nearest of its grid cells.
            (0..12)
                .map(|k| V2::new(first.x + 0.05 * k as f64, self.down + 0.001))
                .collect()
        } else {
            [2.5, 2., 1.5, 1., 0.5, 0.2, 0.]
                .into_iter()
                .flat_map(|d| [0f64, 20., -20., 40., -40., 60., -60.].map(|a| (d, a)))
                .map(|(d, a)| {
                    let (sin, cos) = a.to_radians().sin_cos();
                    let u = V2::new(back.x * cos - back.y * sin, back.x * sin + back.y * cos);
                    first + u * (d * thick)
                })
                .collect()
        };
        for at in places {
            b.feed.at = [at.x as f32, at.y as f32];
            if b.floor.is_none() {
                let to = first - at;
                let u = to.try_normalize(1e-6).unwrap_or(-back);
                // Fast enough to get up there.
                let v = (speed * speed + 2. * solve::GRAVITY * to.y.max(0.)).sqrt();
                // Aimed above the way in by what the piece drops on the way there.
                let up = V2::y() - u * u.y;
                let lob = up * (solve::GRAVITY * to.norm() / (speed + v));
                b.feed.velocity = [(u.x * v + lob.x) as f32, (u.y * v + lob.y) as f32];
            }
            match solve::check(b) {
                Ok(()) => return,
                Err(e) => why = Some(why.unwrap_or(e)),
            }
            // Only the start itself is worth trying elsewhere.
            if why
                .as_ref()
                .is_some_and(|e| !e.to_string().contains("feed start"))
            {
                break;
            }
        }
        if let Some(e) = why {
            let e = e.to_string();
            self.notes.insert(
                0,
                format!(
                    "This bench cannot run yet: {}.",
                    e.trim_start_matches("E_BENCH ").trim_end_matches('.')
                ),
            );
        }
    }
}

fn edge(from: V2, to: V2, thickness: f32) -> Surface {
    let half = f64::from(thickness) / 2.;
    Surface {
        from,
        to,
        radius: half,
        hard: half,
        powered: None,
    }
}
/// The tread nearest to a hardness and depth, at that depth. A rigid core is always left.
fn tread(shore: f32, depth: f32, radius: f64) -> Tread {
    let off = |t: &materials::TreadMaterial| {
        (t.shore - shore).abs() / 10. + (t.depth - depth).abs() / 0.01
    };
    let t = materials::treads()
        .iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .expect("there are materials");
    let depth = depth.min(0.7 * radius as f32);
    Tread {
        depth,
        stiffness: t.stiffness_at(depth),
        ..t.tread()
    }
}
/// The radius about `axis` through `at`, when these points are round about it. A star or a flap
/// wheel is, by its tips.
fn round(points: impl Iterator<Item = V3>, at: &V3, axis: &V3) -> Option<f64> {
    let u = if axis.x.abs() > 0.9 { V3::y() } else { V3::x() };
    let u = (u - axis * axis.dot(&u)).normalize();
    let w = axis.cross(&u);
    let mut reach = [0f64; 16];
    let mut most = 0f64;
    for p in points {
        let q = p - at;
        let (x, y) = (q.dot(&u), q.dot(&w));
        most = most.max(x.hypot(y));
        for (k, r) in reach.iter_mut().enumerate() {
            let (sin, cos) = (k as f64 * std::f64::consts::TAU / 16.).sin_cos();
            *r = r.max(x * cos + y * sin);
        }
    }
    (most > 0. && reach.iter().all(|r| *r > 0.88 * most)).then_some(most)
}
/// The part of a convex face on one side of a plane across the mechanism.
fn cut(face: &[V3], y: f64, sign: f64) -> Vec<V3> {
    let mut out = vec![];
    for k in 0..face.len() {
        let (a, b) = (face[k], face[(k + 1) % face.len()]);
        let (p, q) = ((a.y - y) * sign, (b.y - y) * sign);
        if p >= 0. {
            out.push(a);
        }
        if (p > 0. && q < 0.) || (p < 0. && q > 0.) {
            out.push(a + (b - a) * (p / (p - q)));
        }
    }
    out
}
/// Half the size of a piece along the mechanism, across it and up, lying as the bench lays it, and
/// how far its middle is above what it lies on.
fn lying(p: &BenchPiece, width: f64) -> (V3, f64) {
    let r = f64::from(p.radius);
    if let Some(t) = &p.tube {
        let half = f64::from(t.length) / 2.;
        return if half <= r {
            (V3::new(r, r, half), half)
        } else if 2. * half <= width {
            (V3::new(r, half, r), r)
        } else {
            (V3::new(half, r, r), r)
        };
    }
    let points = crate::soft::outline(p.shape.as_ref(), None, p.radius).unwrap_or_default();
    let (low, high) = points
        .iter()
        .fold((V3::repeat(f64::MAX), V3::repeat(f64::MIN)), |(a, b), p| {
            (a.inf(p), b.sup(p))
        });
    if points.is_empty() {
        (V3::repeat(r), r)
    } else {
        ((high - low) / 2., -low.z)
    }
}
/// A belt takes over the rollers it runs around, with the motor of the first that has one.
fn absorb(turners: &mut Vec<Turner>, s: &Setup) {
    for k in 0..turners.len() {
        if !turners[k].belt {
            continue;
        }
        let (a, b, radius) = (turners[k].from, turners[k].to, turners[k].radius);
        let inside = |t: &Turner| {
            !t.belt && (t.from - foot(t.from, a, b)).norm() + t.radius < radius + 0.004
        };
        let pulleys: Vec<usize> = (0..turners.len())
            .filter(|i| inside(&turners[*i]))
            .collect();
        for i in pulleys {
            let (joint, role) = (turners[i].joint, turners[i].role);
            turners[k].inertia += turners[i].inertia;
            let motor = |j: Option<usize>| j.is_some_and(|j| s.joints[j].motor.is_some());
            if turners[k].joint.is_none() || (motor(joint) && !motor(turners[k].joint)) {
                (turners[k].joint, turners[k].role) = (joint, role);
            }
            // Marked by an impossible size and dropped below.
            turners[i].radius = -1.;
        }
    }
    turners.retain(|t| t.radius > 0.);
}
