//! Which parts move together, about what, and which way the robot stands. `suggest` guesses it
//! from mates, names and geometry; `check` says whether a `Setup` holds together. A guess is a
//! starting point for the user, never a measurement.
use super::parts::{self, Kind};
use super::*;
use anyhow::{ensure, Result};
use rapier3d::na::Vector3;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Most joints a robot carries. The lightest moving parts beyond it ride with what holds them.
pub(crate) const JOINTS: usize = 64;
/// Wheels this close to the lowest one stand on the floor, m.
const LEVEL: f32 = 0.012;
const GROUND: Option<usize> = None;

pub(crate) fn vec(v: V) -> Vector3<f32> {
    Vector3::from(v)
}
/// A name as lower-case words: split at punctuation, digits and camel case.
fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut last = ' ';
    for c in text.chars() {
        if !c.is_alphabetic() {
            last = ' ';
            continue;
        }
        if last == ' ' || (last.is_lowercase() && c.is_uppercase()) {
            out.push(String::new());
        }
        out.last_mut().unwrap().extend(c.to_lowercase());
        last = c;
    }
    out
}
/// Whether a name holds one of `stems` anywhere in a word, or one of `whole` as a word of its
/// own (short stems such as "arm" sit inside unrelated words), singular or plural.
fn says(text: &str, stems: &[&str], whole: &[&str]) -> bool {
    words(text).iter().any(|w| {
        stems.iter().any(|s| w.contains(s))
            || whole
                .iter()
                .any(|s| w.strip_suffix('s').unwrap_or(w) == *s || w == s)
    })
}
/// How many path levels every part shares: the robot's own assembly, whose name says nothing
/// about one part ("Shooterbot").
pub(crate) fn root(a: &Assembly) -> usize {
    root_of(&a.parts)
}
pub(crate) fn root_of(parts: &[Part]) -> usize {
    let Some(first) = parts.first().map(|p| &p.path) else {
        return 0;
    };
    parts.iter().fold(first.len(), |n, p| {
        let own = p.path.len().saturating_sub(1);
        first[..n.min(first.len())]
            .iter()
            .zip(&p.path[..own])
            .take_while(|(x, y)| x == y)
            .count()
    })
}
/// Whether a part's name, or a subassembly it is in below level `root`, passes `test`.
fn named(p: &Part, root: usize, test: impl Fn(&str) -> bool) -> bool {
    test(&p.name) || p.path.iter().skip(root).any(|t| test(t))
}
pub(crate) fn is_bumper(p: &Part, root: usize) -> bool {
    // A bumper is a long bar: mounts, brackets and latches share its name.
    of_bumper(p, root) && dims(p).iter().any(|d| *d >= 0.25)
}
/// Named as a bumper or as something in one, whatever its size.
pub(crate) fn of_bumper(p: &Part, root: usize) -> bool {
    named(p, root, |t| says(t, &["bumper", "noodle"], &[]))
}
fn is_intake(p: &Part, root: usize) -> bool {
    named(p, root, |t| says(t, &["intake"], &[]))
}
/// Named as part of a mechanism that may reach past the frame at floor level.
pub(crate) fn is_mechanism(p: &Part, root: usize) -> bool {
    named(p, root, |t| {
        says(
            t,
            &[
                "intake", "climb", "roller", "elevator", "hopper", "turret", "shooter",
            ],
            &["hook", "arm", "hood", "wrist"],
        )
    })
}
/// The catalog kind of a part, after the user's own choice for it.
pub(crate) fn entry(a: &Assembly, s: Option<&Setup>, part: usize) -> Option<&'static parts::Entry> {
    let chosen = s.and_then(|s| {
        s.parts
            .iter()
            .find(|p| p.part as usize == part)
            .and_then(|p| p.catalog.as_deref())
    });
    let id = chosen.or(a.parts[part].catalog.as_deref())?;
    if id.starts_with(super::team::PREFIX) {
        // A team entry lives in the setup that names it. Without one, as when a setup is being
        // suggested, it is one that `team::suggest` put on the parts for the moment.
        return match s.and_then(|s| s.team.iter().find(|e| e.id == id)) {
            Some(e) => parts::team(e),
            None => parts::team_by_id(id),
        };
    }
    parts::catalog().entry(id)
}
pub(crate) fn dims(p: &Part) -> V {
    std::array::from_fn(|k| p.r#box[1][k] - p.r#box[0][k])
}
pub(crate) fn center(p: &Part) -> V {
    std::array::from_fn(|k| (p.r#box[1][k] + p.r#box[0][k]) / 2.)
}
/// Axis index and sign.
fn split(u: Axis) -> (usize, f32) {
    let v = u.vector();
    let k = (0..3).find(|k| v[*k] != 0.).unwrap();
    (k, v[k])
}
/// The part's lowest and highest point along `u`.
fn along(p: &Part, u: Axis) -> [f32; 2] {
    let (k, sign) = split(u);
    let (a, b) = (p.r#box[0][k] * sign, p.r#box[1][k] * sign);
    [a.min(b), a.max(b)]
}
/// The axis a disc-shaped part turns about, from its box: two equal sides and a shorter third.
/// None for a shape that is not round, or not square to the axes.
fn round(p: &Part) -> Option<usize> {
    let d = dims(p);
    (0..3).find(|&k| {
        let (a, b) = (d[(k + 1) % 3], d[(k + 2) % 3]);
        (0.03..=0.35).contains(&a.max(b))
            && (a - b).abs() <= 0.06 * a.max(b)
            && d[k] < 0.98 * a.min(b)
    })
}
/// Something the robot could roll on: a catalog wheel or swerve module, or a round part that
/// calls itself a wheel.
fn wheel_like(a: &Assembly, i: usize) -> bool {
    let p = &a.parts[i];
    match entry(a, None, i).map(|e| e.kind) {
        Some(Kind::Wheel | Kind::Swerve) => true,
        // A tread drawn as a ring of its own is what a wheel stands on. Sheets of it are not.
        Some(Kind::Structure) => {
            says(&p.name, &[], &["tread"]) && round(p).is_some_and(|k| dims(p)[(k + 1) % 3] >= 0.05)
        }
        Some(_) => false,
        None => {
            says(&p.name, &["wheel"], &["caster"])
                && !says(&p.name, &["flywheel"], &["hub", "spacer"])
                && round(p).is_some()
        }
    }
}
/// One swerve module: the catalog entry its names point to and the parts it is made of.
pub(crate) struct Module {
    pub entry: &'static parts::Entry,
    pub parts: Vec<usize>,
    /// Middle of the module, assembly frame.
    pub at: V,
    /// Its own subassembly, or a part with a module's name standing for those around it.
    whole: bool,
}
pub(crate) fn hull(all: &[Part], parts: &[usize]) -> [V; 2] {
    parts
        .iter()
        .fold([[f32::MAX; 3], [f32::MIN; 3]], |[lo, hi], &i| {
            let [a, b] = all[i].r#box;
            [
                std::array::from_fn(|k| lo[k].min(a[k])),
                std::array::from_fn(|k| hi[k].max(b[k])),
            ]
        })
}
fn middle([lo, hi]: [V; 2]) -> V {
    std::array::from_fn(|k| (lo[k] + hi[k]) / 2.)
}
/// The robot's swerve modules. Most CAD names the module's subassembly, not the parts in it, so
/// the path is read first: the outermost level that names a module and is the size of one.
pub(crate) fn modules(a: &Assembly, s: Option<&Setup>) -> Vec<Module> {
    let swerve =
        |t: &str| parts::recognize(t, None, [0.; 3], 0.).filter(|e| e.kind == Kind::Swerve);
    let mut known: BTreeMap<&str, Option<&'static parts::Entry>> = BTreeMap::new();
    let mut under: BTreeMap<&[String], Vec<usize>> = BTreeMap::new();
    let top = root(a);
    for (i, p) in a.parts.iter().enumerate() {
        for depth in top + 1..p.path.len() {
            let name = p.path[depth - 1].as_str();
            if known.entry(name).or_insert_with(|| swerve(name)).is_some() {
                under.entry(&p.path[..depth]).or_default().push(i);
            }
        }
    }
    let mut out: Vec<Module> = vec![];
    let mut taken = vec![false; a.parts.len()];
    // In path order, so an outer subassembly comes before those in it.
    for (path, list) in under {
        let b = hull(&a.parts, &list);
        let sides: V = std::array::from_fn(|k| b[1][k] - b[0][k]);
        if list.iter().any(|i| taken[*i])
            || list.len() < 3
            || !sides.iter().all(|d| (0.09..=0.45).contains(d))
        {
            continue;
        }
        // "Back left swerve" says less than the "MK4i Body" inside it.
        let inner = list
            .iter()
            .flat_map(|&i| &a.parts[i].path[path.len() - 1..]);
        let entry = inner
            .filter_map(|t| known.get(t.as_str()).copied().flatten())
            .reduce(|x, y| if x.vendor == "generic" { y } else { x })
            .expect("the subassembly is named after a module");
        list.iter().for_each(|&i| taken[i] = true);
        out.push(Module {
            entry,
            at: middle(b),
            parts: list,
            whole: true,
        });
    }
    // A module drawn as one part, or as several that each carry its name.
    for (i, p) in a.parts.iter().enumerate() {
        let Some(e) = entry(a, s, i).filter(|e| e.kind == Kind::Swerve) else {
            continue;
        };
        let at = center(p);
        if (out.iter()).all(|m| (vec(m.at) - vec(at)).norm() > 0.25) {
            out.push(Module {
                entry: e,
                parts: vec![i],
                at,
                whole: false,
            });
        }
    }
    out
}
/// The wheels standing on the floor when `up` is up, or none when they do not carry the robot:
/// at least three, spread out both ways, with next to nothing below them.
pub(crate) fn floor_wheels(a: &Assembly, up: Axis) -> Vec<usize> {
    standing(a, &rollers(a), up)
}
/// Every wheel or module, wherever it is, and the swerve modules by themselves.
fn rollers(a: &Assembly) -> (Vec<usize>, Vec<Module>) {
    (
        (0..a.parts.len()).filter(|&i| wheel_like(a, i)).collect(),
        modules(a, None),
    )
}
fn standing(a: &Assembly, (wheels, modules): &(Vec<usize>, Vec<Module>), up: Axis) -> Vec<usize> {
    let (k, _) = split(up);
    // A module stands on its wheel, whatever the CAD calls it and whichever way it is steered.
    let feet = modules.iter().filter(|m| m.whole).filter_map(|m| {
        let low = |i: &usize| along(&a.parts[*i], up)[0];
        let i = *m.parts.iter().min_by(|x, y| low(x).total_cmp(&low(y)))?;
        (0.05..=0.2).contains(&dims(&a.parts[i])[k]).then_some(i)
    });
    // A disc lying flat is not rolling on this floor.
    let wheels: BTreeSet<usize> = (wheels.iter().copied())
        .filter(|&i| round(&a.parts[i]) != Some(k))
        .chain(feet)
        .collect();
    let Some(low) = wheels
        .iter()
        .map(|&i| along(&a.parts[i], up)[0])
        .min_by(f32::total_cmp)
    else {
        return vec![];
    };
    let down: Vec<usize> = wheels
        .into_iter()
        .filter(|&i| along(&a.parts[i], up)[0] <= low + LEVEL)
        .collect();
    let below = a
        .parts
        .iter()
        .filter(|p| along(p, up)[0] < low - 0.02)
        .count();
    let spread = [(k + 1) % 3, (k + 2) % 3].iter().all(|&j| {
        let at = down.iter().map(|&i| center(&a.parts[i])[j]);
        at.clone().fold(f32::MIN, f32::max) - at.fold(f32::MAX, f32::min) >= 0.2
    });
    if down.len() >= 3 && spread && below * 50 <= a.parts.len() {
        down
    } else {
        vec![]
    }
}
/// Which way is up and forward, and what each was guessed from.
pub(crate) struct Facing {
    pub up: Axis,
    pub front: Axis,
    pub up_from: String,
    pub front_from: String,
}
const AXES: [Axis; 6] = [
    Axis::ZPlus,
    Axis::YPlus,
    Axis::XPlus,
    Axis::ZMinus,
    Axis::YMinus,
    Axis::XMinus,
];
/// Parts drawn in the file but standing clear of the robot: a game piece to try the intake with,
/// a loose spare. Only a small remainder counts, because half a robot apart is an exploded view.
pub(crate) fn apart(a: &Assembly) -> Vec<usize> {
    /// Closer than this is touching, m.
    const NEAR: f32 = 0.03;
    let top = root(a);
    let mut units: BTreeMap<&[String], Vec<usize>> = BTreeMap::new();
    for (i, p) in a.parts.iter().enumerate() {
        let to = (top + 1).min(p.path.len());
        units.entry(&p.path[..to]).or_default().push(i);
    }
    let mated: BTreeSet<usize> = (a.mates.iter())
        .flat_map(|m| [Some(m.a), m.b])
        .flatten()
        .collect();
    let mut units: Vec<Vec<usize>> = units.into_values().collect();
    let weight = |l: &[usize]| l.iter().map(|&i| a.parts[i].mass).sum::<f32>();
    // The unit of the most parts, not the heaviest: a solid ball outweighs an intake.
    units.sort_by(|x, y| {
        (y.len().cmp(&x.len()))
            .then(weight(y).total_cmp(&weight(x)))
            .then(x[0].cmp(&y[0]))
    });
    let Some(first) = units.first() else {
        return vec![];
    };
    let mut main = hull(&a.parts, first);
    let mut rest = units.split_off(1);
    loop {
        let before = rest.len();
        rest.retain(|u| {
            let b = hull(&a.parts, u);
            let touching =
                (0..3).all(|k| b[0][k] < main[1][k] + NEAR && b[1][k] > main[0][k] - NEAR);
            let robot = touching || u.iter().any(|i| mated.contains(i));
            if robot {
                main = [
                    std::array::from_fn(|k| main[0][k].min(b[0][k])),
                    std::array::from_fn(|k| main[1][k].max(b[1][k])),
                ];
            }
            !robot
        });
        if rest.len() == before {
            break;
        }
    }
    let mut out: Vec<usize> = rest.into_iter().flatten().collect();
    out.sort_unstable();
    if out.len() * 10 > a.parts.len() {
        out.clear();
    }
    out
}
/// Bounds of the robot without what stands apart from it.
fn bounds(a: &Assembly) -> [V; 2] {
    let off = apart(a);
    if off.is_empty() {
        return a.bounds;
    }
    let on: Vec<usize> = (0..a.parts.len())
        .filter(|i| off.binary_search(i).is_err())
        .collect();
    hull(&a.parts, &on)
}
/// How far the robot is turned about `up` from square to the CAD's axes, degrees from -45 to 45,
/// when four wheels or modules at the corners of a rectangle show it. Everything measured along
/// the axes is too large for a turned robot.
pub(crate) fn turned(a: &Assembly, up: Axis) -> Option<f32> {
    let (k, _) = split(up);
    let modules = modules(a, None);
    let at: Vec<V> = if modules.len() == 4 {
        modules.iter().map(|m| m.at).collect()
    } else {
        floor_wheels(a, up)
            .iter()
            .map(|&i| center(&a.parts[i]))
            .collect()
    };
    let at: Vec<[f32; 2]> = at
        .iter()
        .map(|p| [p[(k + 1) % 3], p[(k + 2) % 3]])
        .collect();
    let [first, rest @ ..] = at.as_slice() else {
        return None;
    };
    if rest.len() != 3 {
        return None;
    }
    // From one corner the farthest is opposite, and the other two are along the sides.
    let to = |p: &[f32; 2]| [p[0] - first[0], p[1] - first[1]];
    let mut sides: Vec<[f32; 2]> = rest.iter().map(to).collect();
    sides.sort_by(|x, y| x[0].hypot(x[1]).total_cmp(&y[0].hypot(y[1])));
    let [x, y, far] = sides[..] else {
        return None;
    };
    let (lx, ly) = (x[0].hypot(x[1]), y[0].hypot(y[1]));
    let off = (x[0] + y[0] - far[0]).hypot(x[1] + y[1] - far[1]);
    let square = (x[0] * y[0] + x[1] * y[1]).abs() < 0.05 * lx * ly && off < 0.05 * ly;
    let angle = y[1].atan2(y[0]).to_degrees();
    (lx > 0.2 && square).then(|| angle - 90. * (angle / 90.).round())
}
/// Up as the direction a flat thing at the bottom of the robot lies in: the axis it is thin
/// along, on the side with more robot. None when it is not flat or not alone in that.
fn upright(a: &Assembly, b: [V; 2], thin: f32, wide: f32) -> Option<Axis> {
    let side = |k: usize| b[1][k] - b[0][k];
    let k = (0..3)
        .find(|&k| side(k) <= thin && side((k + 1) % 3) >= wide && side((k + 2) % 3) >= wide)?;
    let above = middle(bounds(a))[k] - middle(b)[k];
    // Dead level tells nothing, and drawing upside down is rare.
    Some(AXES[if above < -0.02 { 5 - k } else { 2 - k }])
}
/// Up from what lies flat at the bottom of a robot, and what that was.
fn level(a: &Assembly, modules: &[Module]) -> Option<(Axis, String)> {
    let top = root(a);
    let bumpers: Vec<usize> = (0..a.parts.len())
        .filter(|&i| is_bumper(&a.parts[i], top))
        .collect();
    let flat = || {
        Some((
            upright(a, hull(&a.parts, &bumpers), 0.25, 0.4)?,
            "the bumpers lie flat that way".into(),
        ))
    };
    if let Some(found) = (!bumpers.is_empty()).then(flat).flatten() {
        return Some(found);
    }
    let at = modules.iter().map(|m| vec(m.at));
    let b = at.fold(
        [Vector3::repeat(f32::MAX), Vector3::repeat(f32::MIN)],
        |[a, b], p| [a.inf(&p), b.sup(&p)],
    );
    (modules.len() >= 3)
        .then(|| upright(a, b.map(Into::into), 0.05, 0.25))
        .flatten()
        .map(|up| {
            (
                up,
                format!("the {} swerve modules lie flat that way", modules.len()),
            )
        })
}
/// What the CAD system draws upright when nothing in the file says. A STEP file names the system
/// that wrote it in its first lines.
fn usual(a: &Assembly) -> (Axis, &'static str) {
    let by = a.source.exporter.as_deref().unwrap_or("").to_lowercase();
    match a.source.kind {
        SourceKind::SolidWorks => (Axis::YPlus, "SolidWorks (Y)"),
        SourceKind::Onshape => (Axis::ZPlus, "Onshape (Z)"),
        SourceKind::Step if by.contains("solidworks") => {
            (Axis::YPlus, "a STEP file from SolidWorks (Y)")
        }
        SourceKind::Step => (Axis::ZPlus, "a STEP file (Z)"),
    }
}
pub(crate) fn facing(a: &Assembly) -> Facing {
    let (usual, called) = usual(a);
    let wheels = rollers(a);
    let level = level(a, &wheels.1);
    // Bumpers and modules know the line; the wheels then have to stand along it.
    let line = level.as_ref().map(|l| split(l.0).0);
    let first = level.as_ref().map_or(usual, |l| l.0);
    // The usual axis first, so it wins a tie.
    let best = std::iter::once(first)
        .chain(AXES)
        .filter(|u| line.is_none_or(|k| split(*u).0 == k))
        .map(|u| (u, standing(a, &wheels, u).len()))
        .fold((first, 0), |best, x| if x.1 > best.1 { x } else { best });
    let (up, up_from) = if best.1 > 0 {
        (
            best.0,
            format!(
                "{} wheels stand on one plane with nothing under them",
                best.1
            ),
        )
    } else if let Some(found) = level {
        found
    } else {
        (
            usual,
            format!(
                "no set of wheels shows which way is down, so this is the usual up axis for {called}"
            ),
        )
    };
    let (front, front_from) = front(a, up, &standing(a, &wheels, up));
    Facing {
        up,
        front,
        up_from,
        front_from,
    }
}
fn front(a: &Assembly, up: Axis, wheels: &[usize]) -> (Axis, String) {
    let (k, _) = split(up);
    let flat: Vec<Axis> = AXES
        .iter()
        .rev()
        .copied()
        .filter(|u| split(*u).0 != k)
        .collect();
    // The intake side: where the middle of the intake's parts is farthest out, compared with the
    // robot's half size that way.
    let top = root(a);
    let intake: Vec<&Part> = a.parts.iter().filter(|p| is_intake(p, top)).collect();
    let whole = bounds(a);
    let middle = middle(whole);
    let half: V = std::array::from_fn(|j| ((whole[1][j] - whole[0][j]) / 2.).max(0.01));
    if !intake.is_empty() {
        let out = |u: Axis| {
            let (j, sign) = split(u);
            let at = intake.iter().map(|p| center(p)[j]).sum::<f32>() / intake.len() as f32;
            (at - middle[j]) * sign / half[j]
        };
        let best = flat
            .iter()
            .copied()
            .max_by(|x, y| out(*x).total_cmp(&out(*y)))
            .unwrap();
        if out(best) > 0.2 {
            return (best, "the parts named intake are on that side".into());
        }
    }
    let plus = [Axis::XPlus, Axis::YPlus, Axis::ZPlus];
    let (x, y) = ((k + 1) % 3, (k + 2) % 3);
    let axle = wheels.first().and_then(|&i| round(&a.parts[i]));
    if let Some(axle) = axle.filter(|_| wheels.iter().all(|&i| round(&a.parts[i]) == axle)) {
        return (
            plus[if axle == x { y } else { x }],
            "nothing in the CAD names an intake, but the drive wheels roll along that line; it may be the back".into(),
        );
    }
    // Otherwise the front is one of the two longest flat sides, so forward is the shorter way.
    let short = if (half[x] - half[y]).abs() < 0.02 * half[x].max(half[y]) {
        x.min(y)
    } else if half[x] < half[y] {
        x
    } else {
        y
    };
    (
        plus[short],
        "nothing in the CAD names an intake, so the front was put on one of the longest flat sides"
            .into(),
    )
}

/// Union-find over the parts, with one extra node for the assembly itself.
struct Sets(Vec<usize>);
impl Sets {
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        // The smaller index stays the root, so the result does not depend on the mate order.
        self.0[a.max(b)] = a.min(b);
    }
}
/// How two rigid groups can still move with these mates between them. None when the mates lock
/// them together.
fn freedom(a: &Assembly, mates: &[usize]) -> Option<JointKind> {
    let first = &a.mates[mates[0]];
    let u = vec(first.axis);
    let parallel = mates
        .iter()
        .all(|&m| vec(a.mates[m].axis).cross(&u).norm() < 0.02);
    let collinear = parallel
        && mates.iter().all(|&m| {
            (vec(a.mates[m].origin) - vec(first.origin))
                .cross(&u)
                .norm()
                < 0.002
        });
    let all = |kinds: [MateKind; 2]| mates.iter().all(|&m| kinds.contains(&a.mates[m].kind));
    let turns = collinear && all([MateKind::Revolute, MateKind::Cylindrical]);
    let slides = parallel && all([MateKind::Slider, MateKind::Cylindrical]);
    let sliding_name = || {
        mates.iter().any(|&m| {
            says(
                &a.mates[m].name,
                &["elevator", "slide", "telescop", "extend", "linear"],
                &["lift", "stage", "carriage"],
            )
        })
    };
    match (turns, slides) {
        (true, true) if sliding_name() => Some(JointKind::Slider),
        (true, _) => Some(JointKind::Revolute),
        (_, true) => Some(JointKind::Slider),
        _ => None,
    }
}
fn jointed(m: &Mate) -> bool {
    matches!(
        m.kind,
        MateKind::Revolute | MateKind::Slider | MateKind::Cylindrical
    )
}
/// A mate that names real parts, with a usable axis when it is a joint.
fn usable(a: &Assembly, m: &Mate) -> bool {
    let n = a.parts.len();
    m.a < n
        && m.b.is_none_or(|b| b < n && b != m.a)
        && (!jointed(m)
            || (m.origin.iter().all(|v| v.is_finite()) && (vec(m.axis).norm() - 1.).abs() < 0.05))
}
type Pairs = BTreeMap<(usize, usize), Vec<usize>>;
/// Joint mates between different rigid groups, by group pair (smaller root first).
fn pairs(a: &Assembly, sets: &mut Sets) -> Pairs {
    let mut out = Pairs::new();
    for (i, m) in a.mates.iter().enumerate() {
        if !usable(a, m) || !jointed(m) {
            continue;
        }
        let (x, y) = (sets.find(m.a), sets.find(m.b.unwrap_or(a.parts.len())));
        if x != y {
            out.entry((x.min(y), x.max(y))).or_default().push(i);
        }
    }
    out
}
/// A moving group on its way to becoming a `Group` and a `Joint`.
struct Moving {
    parts: Vec<u32>,
    mass: f32,
    /// Index into the list of moving groups. None is the chassis.
    parent: Option<usize>,
    kind: JointKind,
    mates: Vec<usize>,
    /// The moving side is the mate's `b`, so it travels backwards along the axis.
    flipped: bool,
}

pub fn suggest(a: &Assembly) -> Setup {
    let facing = facing(a);
    let wheels = floor_wheels(a, facing.up);
    let mut moving = tree(a, &wheels);
    fold(a, &mut moving, &wheels);
    if !a.mates.iter().any(|m| usable(a, m)) {
        moving.clear();
    }
    let mut setup = Setup {
        version: 1,
        up: facing.up,
        front: facing.front,
        bumper: if a.parts.iter().any(|p| is_bumper(p, root(a))) {
            0.
        } else {
            crate::limits::Build::default().bumper
        },
        weighed: None,
        parts: (apart(a).into_iter())
            .map(|i| PartSetup {
                part: i as u32,
                mass: None,
                catalog: None,
                ignored: true,
                team: None,
                team_out: false,
                team_in: false,
            })
            .collect(),
        groups: vec![],
        joints: vec![],
        team: vec![],
        revises: None,
    };
    let mut names = BTreeSet::new();
    let mut unique = |name: String| {
        let name: String = name.chars().take(100).collect();
        let mut out = name.clone();
        let mut n = 2;
        while !names.insert(out.clone()) {
            out = format!("{name} {n}");
            n += 1;
        }
        out
    };
    if moving.is_empty() {
        for (axis, origin, parts) in named_wheels(a, &wheels) {
            let role = if wheels.contains(&(parts[0] as usize)) {
                JointRole::DriveWheel
            } else {
                role(
                    a,
                    "",
                    &parts,
                    JointKind::Revolute,
                    vec(axis),
                    vec(origin),
                    facing.up,
                )
            };
            if role == JointRole::Other || setup.joints.len() == JOINTS {
                continue;
            }
            let name = unique(title(a, &parts));
            setup.joints.push(Joint {
                name: name.clone(),
                kind: JointKind::Revolute,
                role,
                group: setup.groups.len(),
                parent: None,
                origin,
                axis,
                limits: None,
                motor: None,
                motors: None,
                ratio: None,
                stowed: None,
            });
            setup.groups.push(Group { name, parts });
        }
        return setup;
    }
    for (i, g) in moving.iter().enumerate() {
        let m = &a.mates[g.mates[0]];
        let axis = vec(m.axis).normalize() * if g.flipped { -1. } else { 1. };
        let up = vec(facing.up.vector());
        let rolls = g.kind == JointKind::Revolute
            && axis.dot(&up).abs() < 0.2
            && g.parts.iter().any(|p| wheels.contains(&(*p as usize)));
        let mate = plain_name(&m.name);
        let mut role = if rolls {
            JointRole::DriveWheel
        } else {
            role(a, mate, &g.parts, g.kind, axis, vec(m.origin), facing.up)
        };
        // An intake that carries rollers of its own is the part that swings or slides out.
        if role == JointRole::IntakeRoller && moving.iter().any(|c| c.parent == Some(i)) {
            role = JointRole::IntakeDeploy;
        }
        let name = unique(title(a, &g.parts));
        let drive = drive(a, &g.mates);
        setup.joints.push(Joint {
            name: if mate.is_empty() {
                name.clone()
            } else {
                mate.chars().take(100).collect()
            },
            kind: g.kind,
            role,
            group: i,
            parent: g.parent,
            origin: m.origin,
            axis: axis.into(),
            limits: g
                .mates
                .iter()
                .find_map(|&m| a.mates[m].limits)
                .filter(|[lo, hi]| lo.is_finite() && hi.is_finite() && lo <= hi),
            motor: drive.as_ref().map(|d| d.0.clone()),
            motors: drive.as_ref().map(|d| d.1),
            ratio: drive.as_ref().map(|d| d.2),
            stowed: None,
        });
        setup.groups.push(Group {
            name,
            parts: g.parts.clone(),
        });
    }
    setup
}
/// Rigid groups as a tree of joints rooted at the chassis, parents before children. The chassis
/// itself is left out: it is every part not listed.
fn tree(a: &Assembly, wheels: &[usize]) -> Vec<Moving> {
    let n = a.parts.len();
    let mut sets = Sets((0..=n).collect());
    let mut mated = vec![false; n];
    for m in a.mates.iter().filter(|m| usable(a, m)) {
        mated[m.a] = true;
        if let Some(b) = m.b {
            mated[b] = true;
        }
        if m.kind == MateKind::Fastened {
            sets.join(m.a, m.b.unwrap_or(n));
        }
    }
    for ((x, y), mates) in pairs(a, &mut sets) {
        if freedom(a, &mates).is_none() {
            sets.join(x, y);
        }
    }
    adopt(a, &mated, &mut sets);

    let edges: Vec<((usize, usize), Vec<usize>)> = pairs(a, &mut sets).into_iter().collect();
    let mut near: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    for (e, ((x, y), _)) in edges.iter().enumerate() {
        near.entry(*x).or_default().push((*y, e));
        near.entry(*y).or_default().push((*x, e));
    }
    let mut members: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for i in 0..=n {
        let root = sets.find(i);
        let list = members.entry(root).or_default();
        if i < n {
            list.push(i as u32);
        }
    }
    let mass = |g: &usize| -> f32 { members[g].iter().map(|p| a.parts[*p as usize].mass).sum() };
    let ground = sets.find(n);
    let feet: BTreeSet<usize> = wheels.iter().map(|&w| sets.find(w)).collect();
    let chassis = chassis(&near, &feet)
        .into_iter()
        .max_by(|x, y| mass(x).total_cmp(&mass(y)).then(y.cmp(x)));
    let chassis = chassis.unwrap_or_else(|| {
        if !members[&ground].is_empty() {
            return ground;
        }
        *members
            .keys()
            .max_by(|x, y| mass(x).total_cmp(&mass(y)).then(y.cmp(x)))
            .unwrap()
    });
    // Anything no joint ties to the chassis is taken to be fixed to it, heaviest first.
    let mut roots: Vec<usize> = near.keys().copied().collect();
    roots.sort_by(|x, y| mass(y).total_cmp(&mass(x)).then(x.cmp(y)));
    roots.insert(0, ground);
    roots.insert(0, chassis);
    let mut seen: BTreeMap<usize, Option<usize>> = BTreeMap::new();
    let mut out: Vec<Moving> = vec![];
    for root in roots {
        if seen.contains_key(&root) {
            continue;
        }
        seen.insert(root, GROUND);
        let mut queue = VecDeque::from([root]);
        while let Some(g) = queue.pop_front() {
            for &(next, e) in near.get(&g).into_iter().flatten() {
                // The ground is never something that moves.
                if seen.contains_key(&next) || next == ground {
                    continue;
                }
                let mates = &edges[e].1;
                // A second pass can still meet a locked pair; it then rides along.
                let Some(kind) = freedom(a, mates) else {
                    let parent = seen[&g];
                    seen.insert(next, parent);
                    if let Some(p) = parent {
                        let more = members[&next].clone();
                        out[p].mass += mass(&next);
                        out[p].parts.extend(more);
                    }
                    queue.push_back(next);
                    continue;
                };
                let parent = seen[&g];
                seen.insert(next, Some(out.len()));
                out.push(Moving {
                    parts: members[&next].clone(),
                    mass: mass(&next),
                    parent,
                    kind,
                    flipped: sets.find(a.mates[mates[0]].a) != next,
                    mates: mates.clone(),
                });
                queue.push_back(next);
            }
        }
    }
    for g in &mut out {
        g.parts.sort_unstable();
    }
    out
}
/// Parts no mate mentions move with the rest of their subassembly when all of its mated parts
/// move as one. Otherwise they stay on the chassis.
fn adopt(a: &Assembly, mated: &[bool], sets: &mut Sets) {
    let mut owner: BTreeMap<&[String], Option<usize>> = BTreeMap::new();
    for (i, p) in a.parts.iter().enumerate().filter(|(i, _)| mated[*i]) {
        let root = sets.find(i);
        for depth in 1..p.path.len() {
            owner
                .entry(&p.path[..depth])
                .and_modify(|o| *o = o.filter(|r| *r == root))
                .or_insert(Some(root));
        }
    }
    for (i, p) in a.parts.iter().enumerate().filter(|(i, _)| !mated[*i]) {
        let nearest = (1..p.path.len())
            .rev()
            .find_map(|depth| owner.get(&p.path[..depth]));
        if let Some(Some(root)) = nearest {
            sets.join(i, *root);
        }
    }
}
/// The groups that hold most of the drive wheels, by the fewest joints in between: the wheels'
/// own group, else one joint away (a tank drive), else two (a swerve fork between).
fn chassis(near: &BTreeMap<usize, Vec<(usize, usize)>>, feet: &BTreeSet<usize>) -> Vec<usize> {
    if feet.len() == 1 {
        return feet.iter().copied().collect();
    }
    let mut reach: Vec<BTreeSet<usize>> = feet.iter().map(|f| BTreeSet::from([*f])).collect();
    for _ in 0..2 {
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for r in &mut reach {
            let more: Vec<usize> = r
                .iter()
                .flat_map(|g| near.get(g).into_iter().flatten().map(|(x, _)| *x))
                .collect();
            r.extend(more);
            for g in r.iter() {
                *count.entry(*g).or_default() += 1;
            }
        }
        let most = count.values().copied().max().unwrap_or(0);
        if most >= 2 && most * 2 > feet.len() {
            return count
                .into_iter()
                .filter(|(_, c)| *c == most)
                .map(|(g, _)| g)
                .collect();
        }
    }
    vec![]
}
/// Bolts, bearings and other small parts are often mated so they can turn. They are not
/// mechanisms: each rides with what holds it, as do the lightest groups past the joint limit.
fn fold(a: &Assembly, moving: &mut Vec<Moving>, wheels: &[usize]) {
    let hardware = |g: &Moving| {
        g.parts.iter().all(|&p| {
            matches!(
                entry(a, None, p as usize).map(|e| e.kind),
                Some(Kind::Bearing | Kind::Electronics | Kind::Battery)
            ) || says(
                &a.parts[p as usize].name,
                &["screw", "washer", "bearing", "spacer", "rivet", "bushing"],
                &["bolt", "nut", "clip", "zip"],
            )
        }) || (g.mass < 0.03 && !g.parts.iter().any(|&p| wheel_like(a, p as usize)))
    };
    // Judged before anything is folded in: a drawn chain is many small links, not one mechanism.
    let small: Vec<bool> = moving.iter().map(hardware).collect();
    let rolls: Vec<bool> = moving
        .iter()
        .map(|g| g.parts.iter().any(|p| wheels.contains(&(*p as usize))))
        .collect();
    // Children always follow their parents, so one pass from the end folds whole chains.
    let mut children = vec![0; moving.len()];
    for g in moving.iter() {
        if let Some(p) = g.parent {
            children[p] += 1;
        }
    }
    let mut gone = vec![false; moving.len()];
    let mut drop = |moving: &mut Vec<Moving>, children: &mut Vec<usize>, i: usize| {
        gone[i] = true;
        // The chassis is every part not listed, so nothing is written down for it.
        if let Some(p) = moving[i].parent {
            children[p] -= 1;
            let parts = std::mem::take(&mut moving[i].parts);
            moving[p].mass += moving[i].mass;
            moving[p].parts.extend(parts);
        }
    };
    let mut kept: BTreeSet<usize> = BTreeSet::new();
    for i in (0..moving.len()).rev() {
        if children[i] == 0 && small[i] {
            drop(moving, &mut children, i);
        } else {
            kept.insert(i);
        }
    }
    while kept.len() > JOINTS {
        let i = *kept
            .iter()
            .filter(|&&i| children[i] == 0)
            .min_by(|&&x, &&y| {
                rolls[x]
                    .cmp(&rolls[y])
                    .then(moving[x].mass.total_cmp(&moving[y].mass))
            })
            .expect("a tree has leaves");
        kept.remove(&i);
        drop(moving, &mut children, i);
    }
    let place: Vec<usize> = gone
        .iter()
        .scan(0, |n, gone| {
            let at = *n;
            *n += usize::from(!gone);
            Some(at)
        })
        .collect();
    let mut at = 0;
    moving.retain(|_| {
        at += 1;
        !gone[at - 1]
    });
    for g in moving {
        g.parts.sort_unstable();
        g.parent = g.parent.map(|p| place[p]);
    }
}
/// A mate's own name, or nothing when it is only what the CAD system called it.
fn plain_name(name: &str) -> &str {
    // SolidWorks numbers its mates ("Concentric12"), and a joint made of several carries all of
    // their names ("Concentric12 + Coincident31"). None of that says what the joint is.
    const KINDS: [&str; 17] = [
        "revolute",
        "cylindrical",
        "concentric",
        "coincident",
        "parallel",
        "perpendicular",
        "tangent",
        "distance",
        "angle",
        "limit",
        "lock",
        "width",
        "gear",
        "slider",
        "mate",
        "hinge",
        "joint",
    ];
    let generic = name.split(['+', ',', ';']).all(|piece| {
        let w = words(piece);
        w.len() <= 2
            && w.iter()
                .all(|x| KINDS.contains(&x.strip_suffix('s').unwrap_or(x)))
    });
    if generic || words(name).is_empty() {
        ""
    } else {
        name.trim()
    }
}
/// What to call a group: the subassembly it makes up on its own, else its heaviest part.
fn title(a: &Assembly, parts: &[u32]) -> String {
    let first = &a.parts[parts[0] as usize].path;
    let within = |p: &Part, depth: usize| p.path.len() > depth && p.path[..depth] == first[..depth];
    let own = (1..first.len()).find(|&depth| {
        parts.iter().all(|p| within(&a.parts[*p as usize], depth))
            && a.parts.iter().filter(|p| within(p, depth)).count() == parts.len()
    });
    if let Some(depth) = own.filter(|_| parts.len() > 1) {
        return first[depth - 1].clone();
    }
    let name = &heaviest(a, parts).name;
    if name.trim().is_empty() {
        "Unnamed part".into()
    } else {
        name.clone()
    }
}
fn heaviest<'a>(a: &'a Assembly, parts: &[u32]) -> &'a Part {
    parts
        .iter()
        .map(|p| &a.parts[*p as usize])
        .max_by(|x, y| x.mass.total_cmp(&y.mass).then(y.id.cmp(&x.id)))
        .unwrap()
}
/// What a joint does, guessed from the nearest name that says anything: the mate, the group,
/// its parts, then the subassemblies around it from the inside out.
fn role(
    a: &Assembly,
    mate: &str,
    parts: &[u32],
    kind: JointKind,
    axis: Vector3<f32>,
    origin: Vector3<f32>,
    up: Axis,
) -> JointRole {
    let mass: f32 = parts.iter().map(|p| a.parts[*p as usize].mass).sum();
    let com = parts
        .iter()
        .map(|p| vec(a.parts[*p as usize].com) * a.parts[*p as usize].mass)
        .sum::<Vector3<f32>>()
        / mass.max(1e-6);
    // A roller or flywheel turns about its own middle; an arm or a hood hangs off its pivot.
    let balanced = (com - origin).cross(&axis).norm() < 0.02;
    let upright = axis.dot(&vec(up.vector())).abs() > 0.9;
    let turning = kind == JointKind::Revolute;
    let main = heaviest(a, parts);
    let spins = says(&main.name, &["roller", "wheel"], &[]);
    let guess = |t: &str| {
        if says(t, &["climb", "winch"], &["hook", "hang", "hanger"]) {
            return Some(JointRole::Climber);
        }
        if turning && upright && says(t, &["turret"], &[]) {
            return Some(JointRole::Turret);
        }
        if turning && !balanced && says(t, &[], &["hood"]) {
            return Some(JointRole::Hood);
        }
        if says(t, &["intake"], &[]) {
            return Some(if turning && balanced {
                JointRole::IntakeRoller
            } else {
                JointRole::IntakeDeploy
            });
        }
        if turning
            && balanced
            && says(
                t,
                &[
                    "feeder",
                    "index",
                    "hopper",
                    "kicker",
                    "conveyor",
                    "serializer",
                    "magazine",
                    "spindex",
                ],
                &[],
            )
        {
            return Some(JointRole::Feeder);
        }
        if turning && balanced && says(t, &["shooter", "flywheel", "launcher"], &[]) {
            return Some(JointRole::ShooterWheel);
        }
        if !turning && says(t, &["elevator", "carriage"], &["lift", "stage"]) {
            return Some(JointRole::Elevator);
        }
        if turning
            && !(balanced && spins)
            && says(t, &["shoulder", "elbow"], &["arm", "wrist", "jib"])
        {
            return Some(JointRole::Arm);
        }
        None
    };
    if let Some(r) = guess(mate) {
        return r;
    }
    if let Some(r) = guess(&title(a, parts)).or_else(|| guess(&main.name)) {
        return r;
    }
    main.path
        .iter()
        .skip(root(a))
        .rev()
        .find_map(|t| guess(t))
        .unwrap_or(JointRole::Other)
}
/// The motor behind a joint, found by following the CAD's gear and belt relations to a mate on
/// a motor: its catalog id, how many motors, and motor turns per joint turn.
fn drive(a: &Assembly, mates: &[usize]) -> Option<(String, u32, f32)> {
    let mut seen: BTreeMap<usize, f32> = mates.iter().map(|m| (*m, 1.)).collect();
    let mut queue: VecDeque<usize> = mates.iter().copied().collect();
    let mut found: Option<(String, f32)> = None;
    let mut motors = BTreeSet::new();
    while let Some(m) = queue.pop_front() {
        let turns = seen[&m];
        let mate = &a.mates[m];
        for part in std::iter::once(mate.a).chain(mate.b) {
            if part < a.parts.len()
                && entry(a, None, part).is_some_and(|e| e.kind == Kind::Motor)
                && motors.insert(part)
                && found.is_none()
            {
                found = Some((a.parts[part].catalog.clone().unwrap(), turns));
            }
        }
        for r in &a.relations {
            if !(r.ratio.is_finite() && r.ratio != 0.) {
                continue;
            }
            let (next, factor) = if r.a == m {
                (r.b, r.ratio.abs())
            } else if r.b == m {
                (r.a, 1. / r.ratio.abs())
            } else {
                continue;
            };
            if next < a.mates.len() && usable(a, &a.mates[next]) && !seen.contains_key(&next) {
                seen.insert(next, turns * factor);
                queue.push_back(next);
            }
        }
    }
    let (id, ratio) = found.filter(|f| (0.01..=10000.).contains(&f.1))?;
    Some((id, motors.len().min(16) as u32, ratio))
}
/// Round parts called wheels, in a file without mates: one entry per shared axle.
fn named_wheels(a: &Assembly, floor: &[usize]) -> Vec<(V, V, Vec<u32>)> {
    let mut out: Vec<(V, V, Vec<u32>)> = vec![];
    for (i, p) in a.parts.iter().enumerate() {
        let known = entry(a, None, i).map(|e| e.kind);
        let Some(k) = (known == Some(Kind::Wheel)
            || matches!(known, None | Some(Kind::Structure))
                && (wheel_like(a, i) || says(&p.name, &["roller", "flywheel"], &[])))
        .then(|| round(p).or_else(|| long(p)))
        .flatten() else {
            continue;
        };
        let (axis, at) = (
            [Axis::XPlus, Axis::YPlus, Axis::ZPlus][k].vector(),
            center(p),
        );
        let mine = floor.contains(&i);
        // Drive wheels stay apart: the two sides of a robot do not share an axle.
        let same = out.iter_mut().find(|(u, o, list)| {
            !mine
                && !floor.contains(&(list[0] as usize))
                && *u == axis
                && (vec(at) - vec(*o)).cross(&vec(axis)).norm() < 0.005
        });
        match same {
            Some(row) => row.2.push(i as u32),
            None => out.push((axis, at, vec![i as u32])),
        }
    }
    out
}
/// The axis of a roller longer than it is wide.
fn long(p: &Part) -> Option<usize> {
    let d = dims(p);
    (0..3).find(|&k| {
        let (a, b) = (d[(k + 1) % 3], d[(k + 2) % 3]);
        (0.015..=0.2).contains(&a.max(b)) && (a - b).abs() <= 0.06 * a.max(b) && d[k] > a.max(b)
    })
}
/// Joints the CAD has between two moving groups that the tree could not keep: they close a loop,
/// as in a four-bar linkage.
pub(crate) fn loops(a: &Assembly, s: &Setup) -> usize {
    let mut group = vec![None; a.parts.len()];
    for (g, list) in s.groups.iter().enumerate() {
        for p in &list.parts {
            group[*p as usize] = Some(g);
        }
    }
    let linked: BTreeSet<(Option<usize>, Option<usize>)> = s
        .joints
        .iter()
        .flat_map(|j| [(Some(j.group), j.parent), (j.parent, Some(j.group))])
        .collect();
    let ends: BTreeSet<_> = a
        .mates
        .iter()
        .filter(|m| usable(a, m) && jointed(m))
        .filter_map(|m| {
            let (x, y) = (group[m.a], m.b.and_then(|b| group[b]));
            (x != y && !linked.contains(&(x, y))).then(|| (x.min(y), x.max(y)))
        })
        .collect();
    ends.len()
}

/// The joint that moves each group. A group without one is fixed to the chassis.
pub(crate) fn movers(s: &Setup) -> Vec<Option<usize>> {
    let mut out = vec![None; s.groups.len()];
    for (k, j) in s.joints.iter().enumerate() {
        out[j.group] = Some(k);
    }
    out
}

pub fn check(a: &Assembly, s: &Setup) -> Result<()> {
    let n = a.parts.len();
    let finite = |v: &V| v.iter().all(|x| x.is_finite() && x.abs() <= 1000.);
    let name_ok = |t: &str| !t.trim().is_empty() && t.len() <= 256;
    ensure!(s.version == 1, "E_SETUP version must be 1");
    ensure!(n > 0, "E_SETUP the assembly has no parts");
    ensure!(
        split(s.up).0 != split(s.front).0,
        "E_SETUP up and front must be different directions, and not opposite ones"
    );
    ensure!(
        (0.0..=0.3).contains(&s.bumper),
        "E_SETUP bumper depth must be 0 to 0.3 m"
    );
    ensure!(
        s.weighed.is_none_or(|m| (1.0..=200.).contains(&m)),
        "E_SETUP the weighed mass must be 1 to 200 kg"
    );
    let mut seen = BTreeSet::new();
    let mut ignored = 0;
    for p in &s.parts {
        ensure!(
            (p.part as usize) < n,
            "E_SETUP part {} does not exist: the assembly has {n} parts",
            p.part
        );
        ensure!(
            seen.insert(p.part),
            "E_SETUP part {} is listed twice",
            p.part
        );
        let name = &a.parts[p.part as usize].name;
        ensure!(
            p.mass.is_none_or(|m| (0.0..=200.).contains(&m)),
            "E_SETUP the mass of {name} must be 0 to 200 kg"
        );
        if let Some(id) = p.catalog.as_deref().filter(|id| !id.is_empty()) {
            ensure!(
                parts::catalog().entry(id).is_some() || s.team.iter().any(|e| e.id == id),
                "E_SETUP {name} is set to {id}, which is not in the parts catalog{}",
                if id.starts_with(super::team::PREFIX) {
                    " or in this robot's team entries. Load the team catalog again"
                } else {
                    ""
                }
            );
        }
        ignored += p.ignored as usize;
    }
    ensure!(ignored < n, "E_SETUP every part is left out");
    ensure!(
        s.team.len() <= 4096,
        "E_SETUP at most 4096 team catalog entries"
    );
    for e in &s.team {
        ensure!(
            super::team::sound(e),
            "E_SETUP the team catalog entry {} was changed by hand. Load the team catalog again",
            e.label
        );
    }
    ensure!(s.groups.len() <= 512, "E_SETUP at most 512 groups");
    let mut owner: BTreeMap<u32, &str> = BTreeMap::new();
    for g in &s.groups {
        ensure!(
            name_ok(&g.name),
            "E_SETUP a group needs a name of up to 256 characters"
        );
        ensure!(!g.parts.is_empty(), "E_SETUP group {} has no parts", g.name);
        for p in &g.parts {
            ensure!(
                (*p as usize) < n,
                "E_SETUP group {} names part {p}, which does not exist",
                g.name
            );
            if let Some(other) = owner.insert(*p, &g.name) {
                anyhow::bail!(
                    "E_SETUP {} is in two groups, {other} and {}",
                    a.parts[*p as usize].name,
                    g.name
                );
            }
        }
    }
    ensure!(s.joints.len() <= JOINTS, "E_SETUP at most {JOINTS} joints");
    let mut moved = BTreeSet::new();
    for j in &s.joints {
        ensure!(
            name_ok(&j.name),
            "E_SETUP a joint needs a name of up to 256 characters"
        );
        ensure!(
            j.group < s.groups.len() && j.parent.is_none_or(|p| p < s.groups.len()),
            "E_SETUP joint {} names a group that does not exist",
            j.name
        );
        ensure!(
            j.parent != Some(j.group),
            "E_SETUP joint {} moves a group on itself",
            j.name
        );
        ensure!(
            moved.insert(j.group),
            "E_SETUP group {} is moved by two joints",
            s.groups[j.group].name
        );
        ensure!(
            finite(&j.origin) && finite(&j.axis) && (vec(j.axis).norm() - 1.).abs() < 0.05,
            "E_SETUP joint {} needs a point and an axis of length 1",
            j.name
        );
        ensure!(
            j.limits
                .is_none_or(|[a, b]| a <= b && a.abs() <= 1000. && b.abs() <= 1000.),
            "E_SETUP joint {} needs its lower limit first",
            j.name
        );
        ensure!(
            j.stowed.is_none_or(|q| q.is_finite()
                && j.limits.is_none_or(|[a, b]| (a..=b).contains(&q))),
            "E_SETUP joint {} has its stowed position outside its travel limits: set it between the lowest and the highest",
            j.name
        );
        if let Some(id) = &j.motor {
            ensure!(
                parts::motor(id).is_some(),
                "E_SETUP joint {} has motor {id}, which is not in the parts catalog",
                j.name
            );
        }
        ensure!(
            j.motors.is_none_or(|m| (1..=16).contains(&m)),
            "E_SETUP joint {} needs 1 to 16 motors",
            j.name
        );
        ensure!(
            j.ratio.is_none_or(|r| (0.001..=100000.).contains(&r)),
            "E_SETUP joint {} needs a gear ratio above zero",
            j.name
        );
    }
    let movers = movers(s);
    for j in &s.joints {
        let mut at = j.parent;
        for _ in 0..=s.joints.len() {
            at = at.and_then(|g| movers[g]).and_then(|k| s.joints[k].parent);
        }
        ensure!(
            at.is_none(),
            "E_SETUP joint {} is part of a loop: each group must lead back to the chassis",
            j.name
        );
    }
    Ok(())
}
pub(crate) fn is_battery(p: &Part) -> bool {
    // A mount, strap or cable has the name but not the weight.
    says(&p.name, &["battery"], &[]) && p.mass > 2.
}
/// A swerve module's drive gearings: the vendor's name and motor turns per wheel turn. The
/// catalog lists the azimuth gearing with them, as "steer".
pub(crate) fn gearings(e: &parts::Entry) -> Vec<&parts::Ratio> {
    e.ratios.iter().filter(|r| r.label != "steer").collect()
}
