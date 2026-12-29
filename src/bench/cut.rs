//! From bench results to the revision that gets cut.
//!
//! A `Proof` is a bench with where it came from and what was found on it: the CAD it was made
//! from and what that CAD drew, the last test, and the sweeps. Every test and sweep carries a
//! `Stamp`: a fingerprint of everything its result depends on. `checklist` reads a robot and its
//! proofs and says, item by item, what is shown and what is not. A result counts only while its
//! stamp still fits: the same sketch, the same revision, the same setup, the same parts beside
//! the piece's path, the same piece, enough tries. Anything else is out of date and the list is
//! not ready. `follow` takes a proof to a later revision, where it has to be tested again.
//!
//! Nothing here simulates. It compares what is on file. A passing bench is a simulation with a
//! range, not a guarantee, and the list says so.
use super::report::{Report, FEWEST};
use super::sweep::{self, Swept};
use super::*;
use crate::cad::{links, revise::Carried, team, Assembly, JointRole, MassFrom, Setup};
use crate::package::hash;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Parts closer than this are in the same place, m. A bench made from CAD is rounded to 0.1 mm.
const SAME: f32 = 0.00025;
/// A drawing this close to a tested sketch is that sketch, m. A hand-typed dimension is rounded,
/// and the bench itself cannot tell a millimetre: at half its time step the height at which the
/// low-roof example stops stalling moves by 0.7 mm (docs/BENCH_MODEL.md, section 5).
pub const CLOSE: f32 = 0.001;

/// Which side of the robot is on the right of a bench made from its CAD.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Side {
    #[default]
    Front,
    Back,
    Left,
    Right,
}
/// A part that was beside the mechanism when the sketch was made, and its box then.
pub type Seen = (u32, [crate::model::V; 2]);

/// Where a bench came from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Origin {
    /// `Assembly.id` and name of the robot, and the parts that were chosen.
    pub cad: String,
    pub name: String,
    pub parts: Vec<u32>,
    /// The bench exactly as the CAD gave it, before the user changed anything.
    pub drawn: Bench,
    /// What the CAD did not say and was assumed.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Parts that were close to the chosen ones and were not chosen, as they were then. A part
    /// that turns up there later was never looked at. Absent in files from before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Vec<Seen>>,
}
impl Origin {
    /// What `from_cad::bench` gave for the chosen parts, as an origin.
    pub fn new(a: &Assembly, s: &Setup, parts: Vec<u32>, drawn: Bench, notes: Vec<String>) -> Self {
        let seen = Some(near(a, s, &parts, drawn.piece.radius));
        Self {
            cad: a.id.clone(),
            name: a.source.name.clone(),
            parts,
            drawn,
            notes,
            seen,
        }
    }
    /// The side of the robot on the right of the view. `from_cad` says so in a note when it
    /// turned the view.
    pub fn right(&self) -> Side {
        let turned = self
            .notes
            .iter()
            .find(|n| n.starts_with("The view is turned"));
        match turned {
            Some(n) if n.contains("robot's back") => Side::Back,
            Some(n) if n.contains("left side") => Side::Left,
            Some(n) if n.contains("right side") => Side::Right,
            _ => Side::Front,
        }
    }
    /// Whether a group was swung out of its drawn pose for the view.
    pub fn unfolded(&self) -> bool {
        self.notes
            .iter()
            .any(|n| n.contains("is drawn folded away"))
    }
}
record!(Stamp {
    /// Hash of the whole sketch that ran, without its name: every part, gearing, tread, grip,
    /// plate, pivot and limit, the piece and how it arrives.
    sketch: String,
    /// The piece by name, for people.
    piece: String,
    tries: u32,
    /// `Assembly.id` of the revision the sketch belonged to. Absent for a sketch made by hand.
    #[serde(default, skip_serializing_if="Option::is_none")] cad:Option<String>,
    /// Hash of what that revision and its setup drew for the chosen parts then: motors, ratios,
    /// catalog treads, parts left out and the pose all go into it.
    #[serde(default, skip_serializing_if="Option::is_none")] drawn:Option<String>,
    /// Hash of the parts beside the mechanism then, chosen or not.
    #[serde(default, skip_serializing_if="Option::is_none")] near:Option<String>,
    /// Hash of every joint of the setup that moves a chosen part: its motor, ratio, travel and
    /// axis. A roller that the CAD gears to another is drawn the same whatever its own joint
    /// says, so the drawing alone would not show such a change.
    #[serde(default, skip_serializing_if="Option::is_none")] joints:Option<String>
});
/// A bench with its history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proof {
    pub bench: Bench,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// The last test, without its single tries, and what it was a test of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<Stamp>,
    /// Sweeps, each with its own stamp.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sweeps: Vec<Swept>,
}

/// The robot a proof is checked against.
#[derive(Clone, Copy)]
pub struct Cad<'a> {
    pub dir: &'a Path,
    pub a: &'a Assembly,
    pub s: &'a Setup,
}

fn nameless(b: &Bench) -> String {
    let mut plain = b.clone();
    plain.name.clear();
    hash(&serde_json::to_vec(&plain).unwrap_or_default())
}
/// The parts beside a mechanism: not chosen, not left out, with a box that reaches into the box
/// around the chosen parts grown by one piece each way. Hardware is not told apart: a bolt that
/// appears in the way is in the way.
pub fn near(a: &Assembly, s: &Setup, chosen: &[u32], radius: f32) -> Vec<Seen> {
    let out: BTreeSet<u32> = (s.parts.iter())
        .filter(|p| p.ignored)
        .map(|p| p.part)
        .collect();
    let mine: BTreeSet<u32> = chosen.iter().copied().collect();
    let live: Vec<usize> = (chosen.iter())
        .filter(|p| !out.contains(p) && (**p as usize) < a.parts.len())
        .map(|p| *p as usize)
        .collect();
    if live.is_empty() {
        return vec![];
    }
    let [lo, hi] = links::hull(&a.parts, &live);
    let grow = 2. * radius;
    (a.parts.iter())
        .filter(|p| !mine.contains(&p.id) && !out.contains(&p.id))
        .filter(|p| (0..3).all(|k| p.r#box[0][k] <= hi[k] + grow && p.r#box[1][k] >= lo[k] - grow))
        .map(|p| (p.id, p.r#box))
        .collect()
}
fn near_hash(a: &Assembly, s: &Setup, chosen: &[u32], radius: f32) -> String {
    let all: Vec<(u32, &str, [crate::model::V; 2], f32)> = (near(a, s, chosen, radius).iter())
        .map(|(id, b)| {
            (
                *id,
                a.parts[*id as usize].name.as_str(),
                *b,
                a.parts[*id as usize].volume,
            )
        })
        .collect();
    hash(&serde_json::to_vec(&all).unwrap_or_default())
}
fn joints_hash(s: &Setup, chosen: &[u32]) -> String {
    let mine: Vec<&crate::cad::Joint> = (s.joints.iter())
        .filter(|j| {
            (s.groups.get(j.group)).is_some_and(|g| g.parts.iter().any(|p| chosen.contains(p)))
        })
        .collect();
    hash(&serde_json::to_vec(&mine).unwrap_or_default())
}
/// The fingerprint of a test or sweep of `bench` with `tries` tries, taken when it ran. With the
/// robot it was made from at hand, the revision, its setup and its surroundings go in too.
pub fn stamp(bench: &Bench, origin: Option<&Origin>, cad: Option<Cad>, tries: u32) -> Stamp {
    let mut out = Stamp {
        sketch: nameless(bench),
        piece: bench.piece.name.clone(),
        tries,
        cad: None,
        drawn: None,
        near: None,
        joints: None,
    };
    if let (Some(o), Some(c)) = (origin, cad) {
        if o.cad == c.a.id {
            out.cad = Some(c.a.id.clone());
            out.drawn = (from_cad::bench(c.dir, c.a, c.s, &o.parts, &bench.piece).ok())
                .map(|(b, _)| nameless(&b));
            out.near = Some(near_hash(c.a, c.s, &o.parts, bench.piece.radius));
            out.joints = Some(joints_hash(c.s, &o.parts));
        }
    }
    out
}
/// Why a stamp no longer fits, most telling first. Empty: the result still stands.
fn stale(stamp: Option<&Stamp>, p: &Proof, o: &Origin, c: Cad, tries: u32) -> Vec<String> {
    let Some(t) = stamp else {
        return vec!["It was saved without a record of what it was run on. Test it again.".into()];
    };
    let now = self::stamp(&p.bench, Some(o), Some(c), tries);
    let mut why = vec![];
    let here = t.cad.as_deref() == Some(c.a.id.as_str());
    if !here {
        why.push("It was run on another revision of the CAD.".into());
    }
    if t.sketch != now.sketch {
        why.push("The sketch was changed after it.".into());
    }
    if t.tries != tries {
        why.push("The number of tries on file is not the one it ran with.".into());
    }
    if here {
        if t.drawn.is_none() || t.drawn != now.drawn {
            why.push("The setup of this mechanism changed after it: a motor, a ratio, a tread, a joint or a part left out.".into());
        }
        if t.joints.is_some() && t.joints != now.joints && t.drawn == now.drawn {
            why.push("A joint of this mechanism was changed in step 2 after it: its motor, ratio, travel or axis.".into());
        }
        if t.near.is_none() || t.near != now.near {
            why.push("The parts beside this mechanism changed after it.".into());
        }
    }
    why
}

/// One difference between two benches that someone has to act on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub part: String,
    /// Where the change is made.
    pub place: Place,
    /// One sentence with the numbers.
    pub says: String,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    /// In the CAD model, or the setup made from it.
    Cad,
    /// In the robot's code.
    Code,
    /// An assumption of the bench that the CAD cannot hold: grip, how pieces arrive.
    Assumed,
    /// A pivot that only the sketch has. The CAD may well have the joint; the bench cannot tell.
    Pivot,
}
fn mm(x: f32) -> String {
    format!("{:.1} mm", x * 1000.)
}
/// "6.0 mm toward the robot's back and 2.0 mm up", from the first to the second.
fn shift(from: P, to: P, tol: f32, right: Side) -> Option<String> {
    let (dx, dz) = (to[0] - from[0], to[1] - from[1]);
    let mut out = vec![];
    if dx.abs() > tol {
        let way = match (right, dx > 0.) {
            (Side::Front, true) | (Side::Back, false) => "toward the robot's front",
            (Side::Front, false) | (Side::Back, true) => "toward the robot's back",
            (Side::Left, true) | (Side::Right, false) => "toward the robot's left side",
            (Side::Left, false) | (Side::Right, true) => "toward the robot's right side",
        };
        out.push(format!("{} {way}", mm(dx.abs())));
    }
    if dz.abs() > tol {
        out.push(format!(
            "{} {}",
            mm(dz.abs()),
            if dz > 0. { "up" } else { "down" }
        ));
    }
    (!out.is_empty()).then(|| out.join(" and "))
}
fn motor_changes(id: &str, a: &Option<Motor>, b: &Option<Motor>, out: &mut Vec<Change>) {
    let mut say = |place, says: String| {
        out.push(Change {
            part: id.into(),
            place,
            says,
        })
    };
    match (a, b) {
        (None, None) => {}
        (None, Some(m)) => say(
            Place::Cad,
            format!(
                "{id} gets a motor: {} × {}, {}:1.",
                m.count, m.motor, m.ratio
            ),
        ),
        (Some(_), None) => say(Place::Cad, format!("{id} loses its motor.")),
        (Some(a), Some(b)) => {
            // Every field, so that a new one cannot be forgotten here.
            let Motor {
                motor,
                count,
                ratio,
                volts,
                current_limit,
                efficiency,
                on_arm,
            } = a;
            if (motor.as_str(), *count) != (b.motor.as_str(), b.count) {
                say(
                    Place::Cad,
                    format!(
                        "{id}: {} × {} instead of {count} × {motor}.",
                        b.count, b.motor
                    ),
                );
            }
            if (ratio - b.ratio).abs() > 1e-4 {
                say(
                    Place::Cad,
                    format!("{id}: gear ratio {}:1 instead of {ratio}:1.", b.ratio),
                );
            }
            if on_arm.unwrap_or(false) != b.on_arm.unwrap_or(false) {
                say(
                    Place::Cad,
                    format!(
                        "{id}: its motor sits on the {}.",
                        if b.on_arm == Some(true) {
                            "arm"
                        } else {
                            "frame"
                        }
                    ),
                );
            }
            if (volts.abs() - b.volts.abs()).abs() > 1e-3 {
                say(
                    Place::Code,
                    format!(
                        "{id}: run it at {} V, not {} V.",
                        b.volts.abs(),
                        volts.abs()
                    ),
                );
            }
            if volts.signum() != b.volts.signum() {
                say(Place::Code, format!("{id}: turn it the other way."));
            }
            if current_limit != &b.current_limit {
                let amps = |l: Option<f32>| l.map_or("none".to_string(), |l| format!("{l} A"));
                say(
                    Place::Code,
                    format!(
                        "{id}: stator current limit {}, not {}.",
                        amps(b.current_limit),
                        amps(*current_limit)
                    ),
                );
            }
            if (efficiency.unwrap_or(0.9) - b.efficiency.unwrap_or(0.9)).abs() > 1e-4 {
                say(
                    Place::Assumed,
                    format!(
                        "{id}: gear efficiency {:.0}% was assumed instead of {:.0}%.",
                        b.efficiency.unwrap_or(0.9) * 100.,
                        efficiency.unwrap_or(0.9) * 100.
                    ),
                );
            }
        }
    }
}
fn tread_changes(id: &str, a: &Tread, b: &Tread, tol: f32, out: &mut Vec<Change>) {
    let Tread {
        material,
        depth,
        stiffness,
        friction,
    } = a;
    let mut say = |place, says: String| {
        out.push(Change {
            part: id.into(),
            place,
            says,
        })
    };
    if material != &b.material || (depth - b.depth).abs() > tol {
        say(
            Place::Cad,
            format!(
                "{id}: tread {} {} deep instead of {material} {} deep.",
                b.material,
                mm(b.depth),
                mm(*depth)
            ),
        );
    }
    let off = |x: f32, y: f32| (x - y).abs() > 1e-3 * x.abs().max(y.abs()).max(1e-6);
    if off(*friction, b.friction) {
        say(
            Place::Assumed,
            format!(
                "{id}: tread grip {} was assumed instead of {friction}.",
                b.friction
            ),
        );
    }
    if material == &b.material && off(*stiffness, b.stiffness) {
        say(
            Place::Assumed,
            format!(
                "{id}: its tread was made {} than the CAD's material gives.",
                if b.stiffness > *stiffness {
                    "stiffer"
                } else {
                    "softer"
                }
            ),
        );
    }
}
fn link_changes(
    id: &str,
    a: &Option<(String, f32)>,
    b: &Option<(String, f32)>,
    a_on: &Option<String>,
    b_on: &Option<String>,
    only: &[String],
    out: &mut Vec<Change>,
) {
    let mut say = |says: String| {
        out.push(Change {
            part: id.into(),
            place: Place::Cad,
            says,
        })
    };
    match (a, b) {
        (None, None) => {}
        (None, Some((to, r))) => say(format!(
            "{id} is geared to {to}, {} turns per turn{}.",
            r.abs(),
            if *r < 0. { ", the other way round" } else { "" }
        )),
        (Some((to, _)), None) => say(format!("{id} is no longer geared to {to}.")),
        (Some((x, r)), Some((y, q))) => {
            if x != y || (r - q).abs() > 1e-4 {
                say(format!(
                    "{id}: geared to {y} at {} turns per turn{}, instead of {x} at {}{}.",
                    q.abs(),
                    if *q < 0. { " the other way round" } else { "" },
                    r.abs(),
                    if *r < 0. { " the other way round" } else { "" }
                ));
            }
        }
    }
    if a_on != b_on {
        // Riding on a pivot that only the sketch has is part of that pivot, not a change of its own.
        let place = if b_on.as_ref().is_some_and(|p| only.contains(p)) {
            Place::Pivot
        } else {
            Place::Cad
        };
        out.push(Change {
            part: id.into(),
            place,
            says: format!(
                "{id} rides on {} instead of {}.",
                b_on.as_deref().unwrap_or("the frame"),
                a_on.as_deref().unwrap_or("the frame")
            ),
        });
    }
}
/// What `b` has that `a` does not: the changes that turn `a` into `b`, part by part, with
/// directions named for a view whose right is the robot's front.
pub fn changes(a: &Bench, b: &Bench) -> Vec<Change> {
    changes_within(a, b, SAME, Side::Front)
}
/// `changes`, passing over differences in place and size of up to `tol` metres, and naming
/// directions for a view with `right` on its right.
pub fn changes_within(a: &Bench, b: &Bench, tol: f32, right: Side) -> Vec<Change> {
    let mut out = vec![];
    let push = |out: &mut Vec<Change>, part: &str, place: Place, says: String| {
        out.push(Change {
            part: part.into(),
            place,
            says,
        })
    };
    // Every field of the sketch is named here once, so that a new one has to be dealt with.
    let Bench {
        version: _,
        name: _,
        width,
        side_friction,
        piece,
        rollers,
        belts,
        walls,
        pivots,
        floor,
        feed,
        goal,
        seconds,
    } = a;
    let only: Vec<String> = (b.pivots.iter())
        .filter(|p| !pivots.iter().any(|o| o.id == p.id))
        .map(|p| p.id.clone())
        .collect();
    if (width - b.width).abs() > tol {
        push(
            &mut out,
            "width",
            Place::Cad,
            format!("Inside width {} instead of {}.", mm(b.width), mm(*width)),
        );
    }
    if (side_friction - b.side_friction).abs() > 1e-4 {
        push(
            &mut out,
            "sides",
            Place::Assumed,
            format!(
                "Side plate grip {} was assumed instead of {side_friction}.",
                b.side_friction
            ),
        );
    }
    if serde_json::to_value(piece).ok() != serde_json::to_value(&b.piece).ok() {
        push(
            &mut out,
            "piece",
            Place::Assumed,
            format!(
                "The piece is {} instead of {}, or its numbers were changed.",
                b.piece.name, piece.name
            ),
        );
    }
    if serde_json::to_value(feed).ok() != serde_json::to_value(&b.feed).ok()
        || serde_json::to_value(floor).ok() != serde_json::to_value(&b.floor).ok()
        || serde_json::to_value(goal).ok() != serde_json::to_value(&b.goal).ok()
        || (seconds - b.seconds).abs() > 1e-4
    {
        push(&mut out, "feed", Place::Assumed, "How pieces arrive, the floor, the goal line or the time limit are not what a sketch made from this CAD starts with.".into());
    }
    for r in &b.rollers {
        match rollers.iter().find(|o| o.id == r.id) {
            None => push(
                &mut out,
                &r.id,
                Place::Cad,
                format!(
                    "{} is new: a roller of radius {} at {}, {} in the side view.",
                    r.id,
                    mm(r.radius),
                    mm(r.center[0]),
                    mm(r.center[1])
                ),
            ),
            Some(o) => {
                let Roller {
                    id,
                    center,
                    radius,
                    span,
                    tread,
                    inertia,
                    drive,
                    follows,
                    on,
                } = o;
                if let Some(how) = shift(*center, r.center, tol, right) {
                    push(&mut out, id, Place::Cad, format!("Move {id} {how}."));
                }
                if (radius - r.radius).abs() > tol {
                    push(
                        &mut out,
                        id,
                        Place::Cad,
                        format!(
                            "{id}: radius {} instead of {} (diameter {}).",
                            mm(r.radius),
                            mm(*radius),
                            mm(2. * r.radius)
                        ),
                    );
                }
                let (x, y) = (
                    span.unwrap_or([-width / 2., width / 2.]),
                    r.span.unwrap_or([-b.width / 2., b.width / 2.]),
                );
                if (x[0] - y[0]).abs() > tol || (x[1] - y[1]).abs() > tol {
                    push(
                        &mut out,
                        id,
                        Place::Cad,
                        format!(
                            "{id}: it covers {} of the width instead of {}.",
                            mm(y[1] - y[0]),
                            mm(x[1] - x[0])
                        ),
                    );
                }
                tread_changes(id, tread, &r.tread, tol, &mut out);
                if (inertia - r.inertia).abs() > 0.05 * inertia.abs().max(r.inertia.abs()) {
                    push(
                        &mut out,
                        id,
                        Place::Assumed,
                        format!("{id}: its spin inertia was changed."),
                    );
                }
                link_changes(id, follows, &r.follows, on, &r.on, &only, &mut out);
                motor_changes(id, drive, &r.drive, &mut out);
            }
        }
    }
    for o in rollers {
        if !b.rollers.iter().any(|r| r.id == o.id) {
            push(&mut out, &o.id, Place::Cad, format!("{} is removed.", o.id));
        }
    }
    for r in &b.belts {
        match belts.iter().find(|o| o.id == r.id) {
            None => push(
                &mut out,
                &r.id,
                Place::Cad,
                format!("{} is new: a belt.", r.id),
            ),
            Some(o) => {
                let Belt {
                    id,
                    from,
                    to,
                    radius,
                    tread,
                    drive,
                    follows,
                    inertia,
                    on,
                } = o;
                for (end, x, y) in [("first", *from, r.from), ("second", *to, r.to)] {
                    if let Some(how) = shift(x, y, tol, right) {
                        push(
                            &mut out,
                            id,
                            Place::Cad,
                            format!("Move the {end} pulley of {id} {how}."),
                        );
                    }
                }
                if (radius - r.radius).abs() > tol {
                    push(
                        &mut out,
                        id,
                        Place::Cad,
                        format!(
                            "{id}: pulley radius {} instead of {}.",
                            mm(r.radius),
                            mm(*radius)
                        ),
                    );
                }
                tread_changes(id, tread, &r.tread, tol, &mut out);
                if (inertia - r.inertia).abs() > 0.05 * inertia.abs().max(r.inertia.abs()) {
                    push(
                        &mut out,
                        id,
                        Place::Assumed,
                        format!("{id}: its inertia was changed."),
                    );
                }
                link_changes(id, follows, &r.follows, on, &r.on, &only, &mut out);
                motor_changes(id, drive, &r.drive, &mut out);
            }
        }
    }
    for o in belts {
        if !b.belts.iter().any(|r| r.id == o.id) {
            push(&mut out, &o.id, Place::Cad, format!("{} is removed.", o.id));
        }
    }
    for w in &b.walls {
        match walls.iter().find(|o| o.id == w.id) {
            None => push(
                &mut out,
                &w.id,
                Place::Cad,
                format!("{} is new: a plate with {} corners.", w.id, w.points.len()),
            ),
            Some(o) => {
                let Wall {
                    id,
                    points,
                    thickness,
                    friction,
                    closed,
                    on,
                } = o;
                if points.len() == w.points.len() {
                    let moved: Vec<(usize, String)> = (points.iter().zip(&w.points).enumerate())
                        .filter_map(|(k, (x, y))| Some((k, shift(*x, *y, tol, right)?)))
                        .collect();
                    let all_same =
                        moved.len() == w.points.len() && moved.windows(2).all(|m| m[0].1 == m[1].1);
                    if all_same {
                        push(
                            &mut out,
                            id,
                            Place::Cad,
                            format!("Move {id} {}.", moved[0].1),
                        );
                    } else {
                        for (k, how) in moved {
                            push(
                                &mut out,
                                id,
                                Place::Cad,
                                format!("{id}: move corner {} {how}.", k + 1),
                            );
                        }
                    }
                } else {
                    push(
                        &mut out,
                        id,
                        Place::Cad,
                        format!(
                            "{id} has {} corners instead of {}: its shape was redrawn.",
                            w.points.len(),
                            points.len()
                        ),
                    );
                }
                // The CAD sketch draws a plate as a thin skin, so only a real change counts.
                if (thickness - w.thickness).abs() > tol {
                    push(
                        &mut out,
                        id,
                        Place::Cad,
                        format!(
                            "{id}: {} thick instead of {}.",
                            mm(w.thickness),
                            mm(*thickness)
                        ),
                    );
                }
                if closed != &w.closed {
                    push(
                        &mut out,
                        id,
                        Place::Cad,
                        format!(
                            "{id} is {} outline.",
                            if w.closed {
                                "now a closed"
                            } else {
                                "no longer a closed"
                            }
                        ),
                    );
                }
                if on != &w.on {
                    let place = if w.on.as_ref().is_some_and(|p| only.contains(p)) {
                        Place::Pivot
                    } else {
                        Place::Cad
                    };
                    push(
                        &mut out,
                        id,
                        place,
                        format!(
                            "{id} rides on {} instead of {}.",
                            w.on.as_deref().unwrap_or("the frame"),
                            on.as_deref().unwrap_or("the frame")
                        ),
                    );
                }
                if (friction - w.friction).abs() > 1e-4 {
                    push(
                        &mut out,
                        id,
                        Place::Assumed,
                        format!(
                            "{id}: grip {} was assumed instead of {friction}.",
                            w.friction
                        ),
                    );
                }
            }
        }
    }
    for o in walls {
        if !b.walls.iter().any(|w| w.id == o.id) {
            push(&mut out, &o.id, Place::Cad, format!("{} is removed.", o.id));
        }
    }
    for p in &b.pivots {
        match pivots.iter().find(|o| o.id == p.id) {
            None => push(&mut out, &p.id, Place::Pivot, format!("{} is a pivot only the sketch has, at {}, {} in the side view, free to swing {:.0} to {:.0} degrees. Check that the CAD has this joint with that travel and spring.", p.id, mm(p.at[0]), mm(p.at[1]), p.limits[0].to_degrees(), p.limits[1].to_degrees())),
            Some(o) => {
                let Pivot { id, at, limits, inertia, gravity, spring, preload, damping } = o;
                if let Some(how) = shift(*at, p.at, tol, right) {
                    push(&mut out, id, Place::Cad, format!("Move the pivot {id} {how}."));
                }
                if (limits[0] - p.limits[0]).abs() > 1e-3 || (limits[1] - p.limits[1]).abs() > 1e-3 {
                    push(&mut out, id, Place::Cad, format!("{id}: travel {:.0} to {:.0} degrees instead of {:.0} to {:.0}.", p.limits[0].to_degrees(), p.limits[1].to_degrees(), limits[0].to_degrees(), limits[1].to_degrees()));
                }
                if (spring - p.spring).abs() > 1e-4 || (preload - p.preload).abs() > 1e-4 {
                    push(&mut out, id, Place::Cad, format!("{id}: spring {} N m/rad with {} N m of preload, instead of {spring} and {preload}.", p.spring, p.preload));
                }
                if (inertia - p.inertia).abs() > 1e-6 || (gravity - p.gravity).abs() > 1e-4 || (damping - p.damping).abs() > 1e-4 {
                    push(&mut out, id, Place::Assumed, format!("{id}: its weight, inertia or damping was changed."));
                }
            }
        }
    }
    for o in pivots {
        if !b.pivots.iter().any(|p| p.id == o.id) {
            push(
                &mut out,
                &o.id,
                Place::Cad,
                format!("The pivot {} is removed.", o.id),
            );
        }
    }
    out
}
/// Whether two benches are the same mechanism in the same place, to within `CLOSE`.
fn same_shape(a: &Bench, b: &Bench) -> bool {
    // A pivot that only one of the two has is the user's own addition, which the CAD sketch
    // never has. It is left out on both sides, with what rides on it.
    let without = |x: &Bench, y: &Bench| {
        let mut x = x.clone();
        let only: Vec<String> = (x.pivots.iter())
            .filter(|p| !y.pivots.iter().any(|q| q.id == p.id))
            .map(|p| p.id.clone())
            .collect();
        x.pivots.retain(|p| !only.contains(&p.id));
        let on = (x.rollers.iter_mut().map(|r| &mut r.on))
            .chain(x.belts.iter_mut().map(|r| &mut r.on))
            .chain(x.walls.iter_mut().map(|r| &mut r.on));
        for o in on {
            if o.as_ref().is_some_and(|p| only.contains(p)) {
                *o = None;
            }
        }
        x
    };
    let (a, b) = (without(a, b), without(b, a));
    let cad = |x: &Bench, y: &Bench| {
        changes_within(x, y, CLOSE, Side::Front)
            .iter()
            .any(|c| c.place == Place::Cad)
    };
    !cad(&a, &b) && !cad(&b, &a)
}

/// What became of a proof on a later revision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Followed {
    pub proof: Proof,
    /// True when the sketch was kept as it was. Its test is out of date either way: it ran on
    /// another revision.
    pub unchanged: bool,
    pub notes: Vec<String>,
}
/// Takes a proof to the revision `c` of its robot. `carried` is the record of that revision.
///
/// The sketch is kept when the chosen parts are drawn as before, or as the sketch already had
/// them. Otherwise it is made again from the new CAD and keeps the settings the CAD cannot know.
/// The old test and sweeps stay on file with their stamps, which name the old revision, so the
/// list shows them as out of date until the mechanism is tested again.
pub fn follow(p: &Proof, carried: &Carried, c: Cad) -> Result<Followed> {
    let Some(o) = &p.origin else {
        anyhow::bail!("E_FOLLOW this mechanism was sketched by hand, not made from CAD, so there is nothing to follow")
    };
    if o.cad != carried.from
        && crate::cad::revise::ancestors(c.s)
            .iter()
            .any(|x| x.0 == o.cad)
    {
        anyhow::bail!(
            "E_FOLLOW this mechanism was made from {}, which is more than one revision back. Follow it to each revision in between in turn, oldest first, and then to this one",
            o.name
        )
    }
    anyhow::ensure!(
        o.cad == carried.from && c.a.id == carried.to,
        "E_FOLLOW this mechanism was made from another robot, not from the revision before this one"
    );
    let mut notes = vec![];
    let parts: Vec<u32> = o.parts.iter().filter_map(|i| carried.part(*i)).collect();
    let gone = o.parts.len() - parts.len();
    if gone > 0 {
        notes.push(format!(
            "{gone} of the {} chosen parts are not in the new revision.",
            o.parts.len()
        ));
    }
    let (drawn, cad_notes) = from_cad::bench(c.dir, c.a, c.s, &parts, &p.bench.piece)?;
    // Only what was beside the mechanism before and has not changed counts as looked at.
    let seen = o.seen.as_ref().map(|list| {
        (list.iter())
            .filter_map(|(id, was)| {
                let k = carried.part(*id)?;
                let now = c.a.parts[k as usize].r#box;
                let same = (0..2).all(|e| (0..3).all(|x| (now[e][x] - was[e][x]).abs() <= SAME));
                same.then_some((k, now))
            })
            .collect()
    });
    let origin = Origin {
        cad: c.a.id.clone(),
        name: c.a.source.name.clone(),
        parts,
        drawn: drawn.clone(),
        notes: cad_notes,
        seen,
    };
    let fresh = unseen(&origin, c);
    if !fresh.is_empty() {
        notes.push(format!(
            "New or changed beside this mechanism, and not in the sketch: {}. Make the sketch again from the CAD if a piece can touch {}.",
            names(c.a, &fresh),
            if fresh.len() == 1 { "it" } else { "them" }
        ));
    }
    let mut named = drawn.clone();
    named.name.clone_from(&o.drawn.name);
    let mut tested = p.bench.clone();
    tested.name.clone_from(&named.name);
    let kept = gone == 0 && (same_shape(&o.drawn, &named) || same_shape(&named, &tested));
    if kept {
        notes.push(if same_shape(&o.drawn, &named) {
            "This mechanism is drawn the same in the new revision, so the sketch was kept.".into()
        } else {
            "The new revision is drawn like the sketch, so the sketch was kept.".into()
        });
        notes.push("Its test ran on the revision before. Test it again on this one.".into());
        // Where pieces start and the goal line are the CAD's when the user left them alone, so
        // the kept sketch is the one a fresh sketch of this revision would be.
        let mut bench = p.bench.clone();
        let mut led = vec![];
        if !mine(
            Some(&(o.drawn.feed.at, o.drawn.feed.velocity)),
            &(bench.feed.at, bench.feed.velocity),
        ) {
            if (bench.feed.at, bench.feed.velocity) != (drawn.feed.at, drawn.feed.velocity) {
                led.push("where pieces start");
            }
            (bench.feed.at, bench.feed.velocity) = (drawn.feed.at, drawn.feed.velocity);
        }
        if !mine(
            Some(&(o.drawn.goal.from, o.drawn.goal.to)),
            &(bench.goal.from, bench.goal.to),
        ) {
            if (bench.goal.from, bench.goal.to) != (drawn.goal.from, drawn.goal.to) {
                led.push("the goal line");
            }
            (bench.goal.from, bench.goal.to) = (drawn.goal.from, drawn.goal.to);
        }
        if !led.is_empty() {
            notes.push(format!(
                "Moved to where the new CAD puts it: {}.",
                led.join(" and ")
            ));
        }
        return Ok(Followed {
            proof: Proof {
                bench,
                origin: Some(origin),
                ..p.clone()
            },
            unchanged: true,
            notes,
        });
    }
    for ch in changes_within(&o.drawn, &named, SAME, origin.right())
        .iter()
        .filter(|x| x.place == Place::Cad)
    {
        notes.push(format!(
            "Changed in the CAD: {}",
            ch.says.trim_start_matches("Move ").trim_end_matches('.')
        ));
    }
    // The new CAD's shape, with what the user set on the bench.
    let mut next = drawn;
    next.name.clone_from(&p.bench.name);
    next.piece = p.bench.piece.clone();
    next.seconds = p.bench.seconds;
    next.side_friction = p.bench.side_friction;
    next.feed = Feed {
        at: next.feed.at,
        velocity: next.feed.velocity,
        ..p.bench.feed.clone()
    };
    if let (Some(f), Some(old)) = (&mut next.floor, &p.bench.floor) {
        *f = old.clone();
    }
    // Motor, gearing and tread: what the user changed on the bench stays. What they left as the
    // old CAD gave it is the new CAD's, so a change made in CAD is not put back.
    let mut kept = vec![];
    for r in &mut next.rollers {
        let Some(old) = p.bench.rollers.iter().find(|x| x.id == r.id) else {
            continue;
        };
        let was = o.drawn.rollers.iter().find(|x| x.id == r.id);
        if mine(was.map(|w| &w.drive), &old.drive) {
            r.drive.clone_from(&old.drive);
            kept.push(r.id.clone());
        }
        if mine(was.map(|w| &w.follows), &old.follows) {
            r.follows.clone_from(&old.follows);
            kept.push(r.id.clone());
        }
        if mine(was.map(|w| &w.tread), &old.tread) {
            r.tread = old.tread.clone();
        }
    }
    for r in &mut next.belts {
        let Some(old) = p.bench.belts.iter().find(|x| x.id == r.id) else {
            continue;
        };
        let was = o.drawn.belts.iter().find(|x| x.id == r.id);
        if mine(was.map(|w| &w.drive), &old.drive) {
            r.drive.clone_from(&old.drive);
            kept.push(r.id.clone());
        }
        if mine(was.map(|w| &w.follows), &old.follows) {
            r.follows.clone_from(&old.follows);
            kept.push(r.id.clone());
        }
        if mine(was.map(|w| &w.tread), &old.tread) {
            r.tread = old.tread.clone();
        }
    }
    kept.dedup();
    if !kept.is_empty() {
        notes.push(format!(
            "The motor or gearing you set on the bench was kept for {}.",
            kept.join(", ")
        ));
    }
    // A follower whose leader is gone would not run.
    let ids: Vec<String> = (next.rollers.iter().map(|r| r.id.clone()))
        .chain(next.belts.iter().map(|r| r.id.clone()))
        .collect();
    for f in (next.rollers.iter_mut().map(|r| &mut r.follows))
        .chain(next.belts.iter_mut().map(|r| &mut r.follows))
    {
        if f.as_ref().is_some_and(|f| !ids.contains(&f.0)) {
            *f = None;
        }
    }
    let dropped = p.bench.pivots.len();
    if dropped > 0 {
        notes.push(format!(
            "{dropped} {} you added to the sketch could not be carried over, because the parts moved. Add {} again.",
            if dropped == 1 { "pivot" } else { "pivots" },
            if dropped == 1 { "it" } else { "them" }
        ));
    }
    notes.push("The shape changed, so the old test does not count. Test it again.".into());
    Ok(Followed {
        proof: Proof {
            bench: next,
            origin: Some(origin),
            report: None,
            stamp: None,
            sweeps: vec![],
        },
        unchanged: false,
        notes,
    })
}
/// Whether the user changed a value on the bench: it is not what the old CAD gave. A part the old
/// CAD sketch did not have is the user's own.
fn mine<T: Serialize>(was: Option<&T>, old: &T) -> bool {
    was.is_none_or(|w| serde_json::to_value(w).ok() != serde_json::to_value(old).ok())
}
/// Puts a new sweep with those on file. It takes the place of an earlier sweep of the same
/// setting only when it covers at least the values that one tried, or when that one was of
/// another sketch. So a sweep that found an edge is not wiped out by a narrower one that stays
/// clear of it.
pub fn keep_sweep(on_file: &mut Vec<Swept>, new: Swept) {
    let ends = |w: &Swept| {
        (
            w.points.first().map(|p| p.value),
            w.points.last().map(|p| p.value),
        )
    };
    let (first, last) = ends(&new);
    on_file.retain(|w| {
        let same =
            (w.sweep.part.as_str(), w.sweep.knob) == (new.sweep.part.as_str(), new.sweep.knob);
        let (a, z) = ends(w);
        let covered =
            matches!((first, last, a, z), (Some(f), Some(l), Some(a), Some(z)) if f <= a && l >= z);
        let other = w.stamp.as_ref().map(|t| &t.sketch) != new.stamp.as_ref().map(|t| &t.sketch);
        !(same && (covered || other))
    });
    on_file.push(new);
}
/// Whether a passing test drove a joint: `id` is the joint's own roller or belt in the sketch.
/// All of it has to hold, and nothing is taken on trust: the setup states the motor and ratio,
/// the bench ran that roller with exactly those and the stated number of motors, under power,
/// and the trials on record show a piece pressed into it. The reason is given when it does not.
fn drove(
    b: &Bench,
    id: &str,
    j: &crate::cad::Joint,
    r: &Report,
) -> std::result::Result<(), String> {
    // The motor and the gearing of a roller or belt.
    type Turned<'a> = (&'a Option<Motor>, &'a Option<(String, f32)>);
    let of = |id: &str| -> Option<Turned> {
        (b.rollers
            .iter()
            .find(|x| x.id == id)
            .map(|x| (&x.drive, &x.follows)))
        .or_else(|| {
            b.belts
                .iter()
                .find(|x| x.id == id)
                .map(|x| (&x.drive, &x.follows))
        })
    };
    let Some((drive, follows)) = of(id) else {
        return Err("it is not in the sketch any more".into());
    };
    let (Some(motor), Some(ratio)) = (&j.motor, j.ratio) else {
        return Err(if j.motor.is_some() {
            "the setup gives it no gear ratio, so the bench guessed one".into()
        } else if drive.is_none() && follows.is_none() {
            "the setup gives it no motor, so it turned freely on the bench".into()
        } else {
            "the setup gives it no motor, and the bench turned it".into()
        });
    };
    // Its own motor, or the motor of the roller the sketch gears it to, seen from this roller.
    let ran: Option<(Motor, f32)> = match (drive, follows) {
        (Some(d), _) => Some((d.clone(), d.ratio)),
        (None, Some((lead, turns))) => (of(lead).and_then(|x| x.0.clone()))
            .filter(|_| turns.abs() > 1e-6)
            .map(|d| {
                let through = d.ratio / turns.abs();
                (d, through)
            }),
        (None, None) => None,
    };
    let Some((d, through)) = ran else {
        return Err("the bench did not drive it".into());
    };
    let count = j.motors.unwrap_or(1);
    if d.motor != *motor || d.count != count || (through - ratio).abs() > 0.01 * ratio.abs() {
        return Err(format!(
            "the bench ran it with {} × {} at {through:.3} : 1, and the setup says {count} × {motor} at {ratio} : 1",
            d.count, d.motor
        ));
    }
    if d.volts.abs() < 0.5 {
        return Err("its motor was not powered in the test".into());
    }
    match r.loads.iter().find(|l| l.id == id) {
        Some(l) if l.tread > 1e-6 => Ok(()),
        _ => Err("no piece pressed into it in any try of the test".into()),
    }
}
/// What differs between two pieces in what makes them another object: size, shape and weight.
/// Grip and squash force are estimates a team is meant to measure, and the name is only a name.
fn another_piece(a: &BenchPiece, b: &BenchPiece) -> bool {
    let off = |x: f32, y: f32| (x - y).abs() > 0.02 * x.abs().max(y.abs());
    let shape = |p: &BenchPiece| {
        (
            serde_json::to_value(&p.shape).ok(),
            serde_json::to_value(&p.tube).ok(),
        )
    };
    off(a.radius, b.radius) || off(a.mass, b.mass) || shape(a) != shape(b)
}
/// Parts beside the mechanism now that were not there, or not like this, when it was made.
fn unseen(o: &Origin, c: Cad) -> Vec<u32> {
    let Some(seen) = &o.seen else { return vec![] };
    (near(c.a, c.s, &o.parts, o.drawn.piece.radius).iter())
        .filter(|(id, b)| {
            !seen.iter().any(|(was, old)| {
                was == id && (0..2).all(|e| (0..3).all(|x| (b[e][x] - old[e][x]).abs() <= SAME))
            })
        })
        .map(|(id, _)| *id)
        .collect()
}
fn names(a: &Assembly, ids: &[u32]) -> String {
    let mut out: Vec<&str> = vec![];
    for i in ids {
        let n = a.parts[*i as usize].name.as_str();
        if !out.contains(&n) {
            out.push(n);
        }
    }
    let more = out.len().saturating_sub(6);
    let mut text = out.into_iter().take(6).collect::<Vec<_>>().join(", ");
    if more > 0 {
        text += &format!(" and {more} more");
    }
    text
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    /// Shown to be so.
    Done,
    /// Not shown yet, or something to change first.
    Open,
    /// Shown not to work.
    Failed,
    /// Worth knowing, with nothing to do about it here.
    Note,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub state: State,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mechanism {
    pub name: String,
    /// True when it was last worked on in an earlier revision and has to be brought to this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub earlier: bool,
    pub items: Vec<Item>,
    /// What to change, in the CAD and in the code, so that the robot is the bench that passed.
    pub changes: Vec<Change>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checklist {
    pub robot: String,
    /// Which revision this is, counted from 1.
    pub revision: u32,
    /// True only when nothing is open or failed and every moving mechanism of the setup has a
    /// passing test that is still current. It is never true for a robot of which only a part
    /// was tested.
    pub ready: bool,
    /// The answer in one or two sentences. It names what was tested and what was not.
    pub says: String,
    /// Mechanisms with a current, passing test, with the piece: "Intake (ball)".
    pub tested: Vec<String>,
    /// Joints of the setup that no current passing test drove: those the bench could test and
    /// those it cannot. The drive, idlers and bare shafts are not among them.
    pub untested: Vec<String>,
    /// The ones among `untested` that the bench has no test for: elevator, arm, climber.
    #[serde(default)]
    pub beyond: Vec<String>,
    /// Rollers with no motor in the setup that turn freely. Named, and they hold nothing back.
    #[serde(default)]
    pub idlers: Vec<String>,
    /// Bare transmission shafts, each with the tested joint it goes along with.
    #[serde(default)]
    pub along: Vec<String>,
    /// Joints of the drivetrain, which the bench does not test.
    #[serde(default)]
    pub drive: Vec<String>,
    pub items: Vec<Item>,
    pub mechanisms: Vec<Mechanism>,
}
/// Said on every list: what a pass is worth.
pub const CAVEAT: &str = "A pass here is a simulation result with a range, not a guarantee. The bench has not been compared with a real mechanism.";
impl Checklist {
    /// Works out `ready` and `says` from the items. Call it again after adding items.
    pub fn settle(&mut self) {
        let all = || {
            self.items
                .iter()
                .chain(self.mechanisms.iter().flat_map(|m| &m.items))
        };
        let open = all().filter(|i| i.state == State::Open).count();
        let failed = all().filter(|i| i.state == State::Failed).count();
        let list = |v: &[String]| v.join(", ");
        self.ready = open + failed == 0 && self.untested.is_empty() && !self.tested.is_empty();
        self.says = if failed > 0 {
            format!("Not ready to cut: {failed} failed and {open} still open.")
        } else if open > 0 {
            format!("Not ready to cut: {open} still open.")
        } else if self.tested.is_empty() {
            "Nothing was tested on this revision.".into()
        } else if self.untested.is_empty() {
            format!(
                "Every moving mechanism in the setup has a passing test on this revision: {}.",
                list(&self.tested)
            )
        } else {
            let open: Vec<String> = (self.untested.iter())
                .filter(|u| !self.beyond.contains(u))
                .cloned()
                .collect();
            format!(
                "Tested and passing on this revision: {}.{}{} This list says nothing about what was not tested.",
                list(&self.tested),
                if open.is_empty() { String::new() } else { format!(" Not tested: {}.", list(&open)) },
                if self.beyond.is_empty() {
                    String::new()
                } else {
                    format!(" The bench cannot test: {}.", list(&self.beyond))
                }
            )
        };
    }
}
fn item(state: State, title: impl Into<String>, lines: Vec<String>) -> Item {
    Item {
        state,
        title: title.into(),
        lines,
    }
}
fn percent(x: f32) -> String {
    format!("{:.0}%", x * 100.)
}
/// What a joint's role is called on the list.
fn role_word(r: JointRole) -> &'static str {
    match r {
        JointRole::DriveWheel => "drive",
        JointRole::IntakeRoller => "intake roller",
        JointRole::IntakeDeploy => "intake arm",
        JointRole::Feeder => "feeder",
        JointRole::ShooterWheel => "shooter",
        JointRole::Hood => "hood",
        JointRole::Turret => "turret",
        JointRole::Elevator => "elevator",
        JointRole::Arm => "arm",
        JointRole::Climber => "climber",
        JointRole::Other => "moving part",
    }
}

/// What the list is made from, besides the robot and its proofs.
#[derive(Default)]
pub struct Context<'a> {
    /// What `derive` said when the setup cannot be used.
    pub setup_error: Option<&'a str>,
    /// How this revision came from the one before, when it did.
    pub carried: Option<&'a Carried>,
    /// `Assembly.id` and name of every earlier revision of this robot, nearest first.
    pub ancestors: &'a [(String, String)],
    /// The pieces of the game the robot is meant for, when one is at hand.
    pub game: Option<&'a [BenchPiece]>,
}

/// The list for one robot. Proofs made by hand are passed over; those made from another robot
/// are named as such.
pub fn checklist(c: Cad, proofs: &[Proof], x: &Context) -> Checklist {
    let (a, s) = (c.a, c.s);
    let mut items = vec![];
    match x.setup_error {
        Some(e) => items.push(item(
            State::Open,
            "The setup is not finished",
            vec![e.to_string()],
        )),
        None => items.push(item(
            State::Done,
            "Directions, joints and masses are set",
            vec![],
        )),
    }
    if let Some(r) = x.carried {
        let n = r.check.len() + r.lost.len();
        let what = format!(
            "{} parts unchanged, {} moved, {} changed shape, {} new, {} gone since the revision before.",
            r.same, r.moved.count, r.reshaped.count, r.added.count, r.removed.count
        );
        if n == 0 {
            items.push(item(
                State::Done,
                "The setup came over from the revision before",
                vec![what],
            ));
        } else {
            let mut lines = vec![what];
            lines.extend(r.check.iter().chain(&r.lost).cloned());
            items.push(item(
                State::Note,
                format!(
                    "{n} setting{} to look at after the revision",
                    if n == 1 { "" } else { "s" }
                ),
                lines,
            ));
        }
    }
    // Mass.
    let (guess, count) = team::guessed(a, s);
    let said: BTreeMap<u32, &crate::cad::PartSetup> = s.parts.iter().map(|p| (p.part, p)).collect();
    let total: f32 = (a.parts.iter())
        .filter(|p| !said.get(&p.id).is_some_and(|o| o.ignored))
        .map(|p| said.get(&p.id).and_then(|o| o.mass).unwrap_or(p.mass))
        .sum();
    if let Some(m) = s.weighed {
        items.push(item(State::Done, format!("Weighed: {m:.1} kg"), vec![]));
    } else if count == 0 {
        items.push(item(
            State::Done,
            "Every part has a mass with a source",
            vec![format!(
                "{total:.1} kg of parts, before bumpers and battery if the CAD has none."
            )],
        ));
    } else {
        let mut heavy: Vec<&crate::cad::Part> = (a.parts.iter())
            .filter(|p| {
                p.mass_from == MassFrom::Assumed
                    && p.mass > 0.
                    && said
                        .get(&p.id)
                        .is_none_or(|o| !o.ignored && o.mass.is_none())
            })
            .collect();
        heavy.sort_by(|x, y| y.mass.total_cmp(&x.mass));
        let mut names: Vec<String> = vec![];
        for p in heavy {
            let line = format!("{} ({:.2} kg)", p.name, p.mass);
            if !names.contains(&line) {
                names.push(line);
            }
        }
        let state = if guess > 0.1 * total {
            State::Open
        } else {
            State::Note
        };
        items.push(item(
            state,
            format!(
                "{guess:.1} kg of {total:.1} kg is a guess ({count} {})",
                if count == 1 { "part" } else { "parts" }
            ),
            vec![
                format!(
                    "Heaviest: {}.",
                    names.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
                ),
                "Set materials in CAD, add the parts to your team catalog, or weigh the robot."
                    .into(),
            ],
        ));
    }

    let mut mechanisms = vec![];
    let mut tested = vec![];
    // Parts covered by a test that is current and passed.
    // Joints that a current, passing test really drove, and why others in a sketch do not count.
    let mut covered: BTreeSet<usize> = BTreeSet::new();
    let mut reasons: BTreeMap<usize, String> = BTreeMap::new();
    for p in proofs {
        let Some(o) = &p.origin else { continue };
        let mut list = vec![];
        let mut wanted = vec![];
        if o.cad != a.id {
            // A mechanism of another robot, or of a later revision of this one, says nothing
            // about this robot and does not hold it back.
            match x.ancestors.iter().find(|(id, _)| *id == o.cad) {
                None => {}
                Some((_, name)) => {
                    let last = match &p.report {
                        Some(r) => format!(
                            "Its last test there: {} of {} of {} in {} tries.",
                            r.fed, r.pieces, p.bench.piece.name, r.trials
                        ),
                        None => "It was never tested.".into(),
                    };
                    list.push(item(
                        State::Open,
                        format!("Last worked on in an earlier revision, {name}"),
                        vec![last, "Bring it to this revision and test it again, or delete it in Prototype if the robot no longer has it.".into()],
                    ));
                    mechanisms.push(Mechanism {
                        name: p.bench.name.clone(),
                        earlier: true,
                        items: list,
                        changes: vec![],
                    });
                }
            }
            continue;
        }
        let piece = &p.bench.piece.name;
        // What the CAD and the setup draw now for the same parts.
        let made = from_cad::made(c.dir, a, s, &o.parts, &p.bench.piece);
        let mine = made.as_ref().map_or(vec![], |m| m.drove.clone());
        let now = made.map(|mut m| {
            m.bench.name.clone_from(&p.bench.name);
            m.bench
        });
        if let Err(e) = &now {
            list.push(item(
                State::Open,
                "The mechanism cannot be made from this revision and setup any more",
                vec![format!("{e:#}")],
            ));
        }
        // The test.
        let mut passed = false;
        match &p.report {
            None => list.push(item(
                State::Open,
                "Not tested yet",
                vec![format!(
                    "Run at least {FEWEST} tries in Prototype, Test it, and save."
                )],
            )),
            Some(r) => {
                let why = stale(p.stamp.as_ref(), p, o, c, r.trials);
                let result = format!(
                    "{} of {} of {piece} got through in {} tries",
                    r.fed, r.pieces, r.trials
                );
                if !why.is_empty() {
                    let mut lines = why;
                    lines.push(format!("What it said then: {result}."));
                    lines.push("Test it again in Prototype and save.".into());
                    list.push(item(State::Open, "The test on file is out of date", lines));
                } else if (r.trials as usize) < FEWEST {
                    list.push(item(
                        State::Open,
                        format!("Only {} tries", r.trials),
                        vec![format!("{result}. Run at least {FEWEST} tries.")],
                    ));
                } else if r.success >= sweep::FEEDS {
                    passed = true;
                    list.push(item(
                        State::Done,
                        format!("Passed on this revision: {result}"),
                        vec![format!(
                            "95% range {} to {}.",
                            percent(r.low),
                            percent(r.high)
                        )],
                    ));
                } else {
                    list.push(item(
                        State::Failed,
                        format!("Only {} of {piece} got through", percent(r.success)),
                        vec![format!(
                            "{result}: {} stalled, {} jammed, {} got away, {} never reached a roller.",
                            r.stalled, r.jammed, r.lost, r.missed
                        )],
                    ));
                }
            }
        }
        // The piece, against what the sketch was made with and against the game the robot is for.
        if serde_json::to_value(&o.drawn.piece).ok() != serde_json::to_value(&p.bench.piece).ok() {
            let other = another_piece(&o.drawn.piece, &p.bench.piece);
            list.push(item(
                State::Note,
                if other {
                    format!("The piece was changed on the bench: {piece} is not the size, shape or weight the sketch was made with")
                } else {
                    format!("The grip or squash force of {piece} was changed on the bench")
                },
                vec![format!(
                    "Radius {:.1} mm and {:.0} g on the bench; {:.1} mm and {:.0} g when the sketch was made from the CAD. The result is for the piece as it is on the bench.",
                    p.bench.piece.radius * 1000.,
                    p.bench.piece.mass * 1000.,
                    o.drawn.piece.radius * 1000.,
                    o.drawn.piece.mass * 1000.
                )],
            ));
        }
        if let Some(game) = x.game {
            // The same object as one of the game's: size, shape and weight. Grip and squash
            // force may be the team's own measurement, and the name does not matter.
            let same = |g: &BenchPiece| !another_piece(g, &p.bench.piece);
            if !game.is_empty() && !game.iter().any(same) {
                list.push(item(
                    State::Open,
                    format!("Tested with {piece}, which is not the size, shape and weight of any piece of the open game"),
                    vec![format!("The open game has: {}. Test it with one of those.", game.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", "))],
                ));
                passed = false;
            }
        }
        // Margin, from the sweeps on file.
        if p.sweeps.is_empty() {
            list.push(item(
                State::Note,
                "No setting was swept",
                vec!["So it is not known how close this is to stalling or jamming. Sweep the compression and the voltage in Prototype.".into()],
            ));
        }
        for w in &p.sweeps {
            let lines: Vec<String> = w.says.clone();
            let why = stale(w.stamp.as_ref(), p, o, c, w.trials);
            if !why.is_empty() {
                let mut l = why;
                l.push("Sweep it again, or it says nothing about this sketch.".into());
                list.push(item(
                    State::Open,
                    format!("The sweep on file is out of date: {}", title(&w.sweep)),
                    l,
                ));
                continue;
            }
            let (first, last) = (
                w.points.first().map(|x| x.value),
                w.points.last().map(|x| x.value),
            );
            let within =
                matches!((w.current, first, last), (Some(c), Some(a), Some(b)) if a <= c && c <= b);
            let enough = w.trials as usize >= FEWEST;
            let range = w.works.as_ref().is_some_and(|r| r.from < r.to);
            let inside = w
                .works
                .as_ref()
                .is_some_and(|r| w.current.is_some_and(|c| (r.from..=r.to).contains(&c)));
            let everywhere = w.points.iter().all(|x| x.verdict == sweep::Verdict::Feeds);
            // Where the best and the worst value cannot be told apart, the edge the margin is
            // measured to is not shown either.
            let rough = w.noise && !everywhere;
            let shown = enough
                && within
                && range
                && inside
                && !rough
                && (everywhere || w.margin.is_some_and(|m| m >= sweep::MARGIN));
            let unknown = !enough
                || !within
                || (inside && !range)
                || (inside && !everywhere && w.margin.is_none())
                || (inside && rough && w.margin.is_none_or(|m| m >= sweep::MARGIN));
            let (state, head) = if shown && everywhere {
                // Nothing failed, so no edge was found and no margin is shown. It blocks nothing
                // and is not counted as one.
                (State::Note, "No edge found")
            } else if shown {
                (State::Done, "Margin shown")
            } else if unknown {
                (State::Open, "Margin not known")
            } else {
                (State::Open, "No margin")
            };
            list.push(item(state, format!("{head}: {}", title(&w.sweep)), lines));
        }
        // Parts that turned up beside it and were never looked at.
        if o.seen.is_none() {
            list.push(item(
                State::Open,
                "Saved before the parts beside a mechanism were recorded",
                vec!["So this list cannot tell whether a part was added in the piece's way since. Make the sketch again from the CAD (Prototype, From robot CAD), test it and save it.".into()],
            ));
            passed = false;
        }
        let fresh = unseen(o, c);
        if !fresh.is_empty() {
            list.push(item(
                State::Open,
                format!("New or changed beside this mechanism, and not in the sketch: {}", names(a, &fresh)),
                vec!["If a piece can touch one, the test does not hold. Make the sketch again from the CAD (Prototype, From robot CAD) and choose them, or choose the same parts again to say they are out of the way.".into()],
            ));
            passed = false;
        }
        // What the sketch has that the CAD and setup do not.
        if let Ok(n) = &now {
            wanted = changes_within(n, &p.bench, CLOSE, o.right());
            let of = |place: Place| -> Vec<String> {
                wanted
                    .iter()
                    .filter(|x| x.place == place)
                    .map(|x| x.says.clone())
                    .collect()
            };
            let cad = of(Place::Cad);
            if cad.is_empty() {
                list.push(item(
                    State::Done,
                    "The CAD and its setup are what was tested",
                    vec![format!(
                        "To within {:.0} mm, which is finer than the bench can tell.",
                        CLOSE * 1000.
                    )],
                ));
            } else {
                let mut lines = cad.clone();
                if o.unfolded() {
                    lines.push("Directions are for the mechanism swung out as the sketch shows it, not as it is drawn folded away.".into());
                }
                lines.push("Make them in the CAD or in step 2, import the revision, bring this mechanism to it and test again.".into());
                list.push(item(
                    State::Open,
                    format!(
                        "{} to make in CAD or its setup",
                        if cad.len() == 1 {
                            "1 change".to_string()
                        } else {
                            format!("{} changes", cad.len())
                        }
                    ),
                    lines,
                ));
                passed = false;
            }
            // Where pieces start and where they count as through decide what the test is a test
            // of. Moved, the list cannot tell that a piece still passes the whole mechanism.
            let far = |x: P, y: P| (x[0] - y[0]).hypot(x[1] - y[1]);
            let moved = far(n.feed.at, p.bench.feed.at) > CLOSE
                || far(n.feed.velocity, p.bench.feed.velocity)
                    > 0.01 * far(n.feed.velocity, [0.; 2]).max(0.01)
                || far(n.goal.from, p.bench.goal.from) > CLOSE
                || far(n.goal.to, p.bench.goal.to) > CLOSE;
            if moved {
                list.push(item(
                    State::Open,
                    "Where pieces start, how they arrive or the goal line was changed from what the CAD gives",
                    vec!["A piece counts as through when it crosses the goal line, so with these moved a test can pass without the piece going through the mechanism. Put them back as the sketch from the CAD has them (make the sketch again from the CAD) and test again.".into()],
                ));
                passed = false;
            }
            let pivots = of(Place::Pivot);
            if !pivots.is_empty() {
                list.push(item(State::Note, "Pivots that only the sketch has", pivots));
            }
            let code = of(Place::Code);
            if !code.is_empty() {
                list.push(item(State::Note, "For the robot's code", code));
            }
            let assumed = of(Place::Assumed);
            if !assumed.is_empty() {
                list.push(item(
                    State::Note,
                    "Assumptions changed on the bench",
                    assumed,
                ));
            }
        } else {
            passed = false;
        }
        // Guesses.
        let mut guesses: Vec<String> = o.notes.clone();
        guesses.push("Tread grip and the force to squash the piece are estimates until you measure them (docs/BENCH_MODEL.md, section 8).".into());
        list.push(item(State::Note, "Still guesses", guesses));
        // Which joints of the setup this test drove. A roller with no joint was run on a guess.
        let loose: Vec<&str> = (p.bench.rollers.iter().map(|r| r.id.as_str()))
            .chain(p.bench.belts.iter().map(|r| r.id.as_str()))
            .filter(|id| !mine.iter().any(|d| d.element == *id))
            .collect();
        if now.is_ok() && !loose.is_empty() {
            list.push(item(
                State::Open,
                format!("No joint in the setup for {}", loose.join(", ")),
                vec!["The bench ran it on a guessed motor or gearing, so the result is not this robot's. Make it a joint with its motor and ratio in step 2, or take it out of the sketch.".into()],
            ));
            passed = false;
        }
        if let (true, Some(r)) = (passed, &p.report) {
            let mut did = vec![];
            let mut not = vec![];
            for d in &mine {
                let Some(j) = s.joints.get(d.joint) else {
                    continue;
                };
                match drove(&p.bench, &d.element, j, r) {
                    Ok(()) => did.push(d.joint),
                    Err(why) => {
                        not.push(format!("{}: {why}.", j.name));
                        reasons.entry(d.joint).or_insert(why);
                    }
                }
            }
            if !not.is_empty() {
                list.push(item(
                    State::Note,
                    "In the sketch, but not counted as tested",
                    not,
                ));
            }
            if did.is_empty() {
                list.push(item(
                    State::Open,
                    "The test passed, but it drove no joint of the setup",
                    vec!["A joint counts when the bench ran its own roller or belt with the motor, the number of motors and the ratio the setup states, and a piece pressed into it in the test.".into()],
                ));
            } else {
                tested.push(format!("{} ({piece})", p.bench.name));
                covered.extend(did);
            }
        }
        mechanisms.push(Mechanism {
            name: p.bench.name.clone(),
            earlier: false,
            items: list,
            changes: wanted,
        });
    }
    // Every joint of the setup is one of: tested, the drive, a bare shaft that goes along with a
    // tested joint, a roller that turns freely, something the bench cannot test, or not tested.
    let named = |k: usize| format!("{} ({})", s.joints[k].name, role_word(s.joints[k].role));
    let wheel = |k: usize| s.joints[k].role == JointRole::DriveWheel;
    let geared = |from: usize, to: usize| -> Option<f32> {
        let sound = |k: usize| s.groups.get(s.joints[k].group).is_some();
        (sound(from) && sound(to))
            .then(|| from_cad::geared(a, s, from, to))
            .flatten()
    };
    let (mut drive, mut along, mut idlers, mut beyond, mut open) =
        (vec![], vec![], vec![], vec![], vec![]);
    for (k, j) in s.joints.iter().enumerate() {
        if covered.contains(&k) {
            continue;
        }
        let other = j.role == JointRole::Other;
        // The drive: its wheels, what carries a wheel (steering), and a bare shaft geared to one.
        let carries = (0..s.joints.len()).any(|w| wheel(w) && s.joints[w].parent == Some(j.group));
        let to_wheel = other && (0..s.joints.len()).any(|w| wheel(w) && geared(w, k).is_some());
        if wheel(k) || (other && carries) || to_wheel {
            drive.push(j.name.clone());
            continue;
        }
        // A bare transmission shaft: only gears, pulleys, shafts and the like on it, geared in
        // the CAD to a tested joint, and stating the same motor at the ratio that gearing gives.
        let bare = (s.groups.get(j.group)).is_some_and(|g| {
            !g.parts.is_empty()
                && g.parts
                    .iter()
                    .all(|p| from_cad::hardware(a, s, *p as usize))
        });
        let leads = covered.iter().copied().find(|c| {
            let t = &s.joints[*c];
            let (Some(turns), Some(mine), Some(theirs)) = (geared(*c, k), j.ratio, t.ratio) else {
                return false;
            };
            let through = theirs / turns;
            (other || j.role == t.role)
                && j.motor.is_some()
                && j.motor == t.motor
                && (mine - through).abs() <= 0.02 * through.abs()
        });
        if let (true, Some(c)) = (bare && j.kind == crate::cad::JointKind::Revolute, leads) {
            along.push(format!("{} with {}", j.name, s.joints[c].name));
            continue;
        }
        let turns_freely =
            j.kind == crate::cad::JointKind::Revolute && j.limits.is_none() && j.motor.is_none();
        let roller = matches!(
            j.role,
            JointRole::IntakeRoller
                | JointRole::Feeder
                | JointRole::ShooterWheel
                | JointRole::Other
        );
        // What the CAD gears to a motor does not turn freely, whatever the setup leaves out.
        let driven = turns_freely
            && (0..s.joints.len())
                .any(|e| e != k && s.joints[e].motor.is_some() && geared(e, k).is_some());
        if driven && roller {
            reasons.insert(
                k,
                "the CAD gears it to a motor, and the setup gives it none. Set its motor and ratio in step 2".into(),
            );
        }
        // A shooter wheel without a motor is a setup that is not finished, not an idler.
        if turns_freely && !driven && roller && j.role != JointRole::ShooterWheel {
            idlers.push(j.name.clone());
        } else if roller {
            open.push(named(k));
        } else {
            beyond.push(named(k));
        }
    }
    let untested: Vec<String> = open.iter().chain(&beyond).cloned().collect();
    if !open.is_empty() {
        let mut lines = vec!["No passing, current test on file drove these. A joint counts when the bench ran its own roller or belt with the motor, the number of motors and the ratio the setup states, and a piece pressed into it in the test. Being chosen, being geared to a tested roller or sharing its shaft does not count.".to_string()];
        for (k, why) in &reasons {
            if !covered.contains(k) {
                lines.push(format!("{}: {why}.", s.joints[*k].name));
            }
        }
        lines.push("In Prototype, choose From robot CAD, pick the parts of the mechanism, test it and save it.".into());
        items.push(item(
            State::Note,
            format!("Not tested on this revision: {}", open.join(", ")),
            lines,
        ));
    }
    if !beyond.is_empty() {
        items.push(item(
            State::Note,
            format!("The bench cannot test: {}", beyond.join(", ")),
            vec!["The bench tests rollers, belts and what a piece touches. It has no test for an elevator, an arm, a hood, a turret or a climber, so this list cannot call the whole robot ready. Check those another way before you cut.".into()],
        ));
    }
    if !idlers.is_empty() {
        items.push(item(
            State::Note,
            format!("Turn freely, with no motor in the setup: {}", idlers.join(", ")),
            vec!["Taken as idlers, which hold nothing back: nothing in the CAD gears them to a motor, and the bench lets them turn freely. If one is driven, set its motor and ratio in step 2 and test it.".into()],
        ));
    }
    if !along.is_empty() {
        items.push(item(
            State::Note,
            format!("Bare shafts that go along with a tested joint: {}", along.join(", ")),
            vec!["Only gears, pulleys or a motor sit on them, the CAD gears them to that joint, and their motor and ratio agree with it.".into()],
        ));
    }
    if !drive.is_empty() {
        items.push(item(
            State::Note,
            "The bench does not test the drive",
            vec![format!(
                "Wheels, steering and drive shafts are not bench mechanisms: {}.",
                drive.join(", ")
            )],
        ));
    }
    items.push(item(State::Note, "What a pass means", vec![CAVEAT.into()]));
    let mut out = Checklist {
        robot: a.source.name.clone(),
        revision: s.revises.as_ref().map_or(1, |o| o.number),
        ready: false,
        says: String::new(),
        tested,
        untested,
        beyond,
        idlers,
        along,
        drive,
        items,
        mechanisms,
    };
    out.settle();
    out
}

/// What the list says about a robot's battery and motors: which of those figures are typical
/// values and not this robot's own (`Power.guessed`). `who` names the robot, or is empty for
/// what the CAD alone would set. Absent power is said too: the robot then never runs low.
pub fn power_item(who: &str, guessed: Option<&[String]>) -> Item {
    let of = if who.is_empty() {
        String::new()
    } else {
        format!(" of {who}")
    };
    match guessed {
        None => item(
            State::Note,
            format!("The battery and motors{of} are not modelled"),
            vec!["Without them the robot never slows down as its battery drains. Apply the CAD to a robot, or set them in the Robot tab.".into()],
        ),
        Some([]) => item(State::Done, format!("Battery and motor figures{of} are the robot's own"), vec![]),
        Some(list) => item(
            State::Note,
            format!("Battery and motor figures{of} that are still guesses: {}", list.join(", ")),
            vec!["They decide how fast the battery sags and when the robot cuts out. Set the battery you use and the current limits from your robot code in the Robot tab.".into()],
        ),
    }
}
fn title(s: &sweep::Sweep) -> String {
    use sweep::Knob::*;
    match s.knob {
        Along => format!("{} moved along", s.part),
        Up => format!("{} moved up and down", s.part),
        Radius => format!("radius of {}", s.part),
        Volts => format!("voltage on {}", s.part),
        Ratio => format!("gear ratio of {}", s.part),
        CurrentLimit => format!("current limit of {}", s.part),
    }
}
/// The checklist as plain text, for a terminal or a file to print and hang on the machine.
pub fn text(c: &Checklist) -> String {
    let mark = |s: State| match s {
        State::Done => "[x]",
        State::Open => "[ ]",
        State::Failed => "[!]",
        State::Note => " - ",
    };
    let head = if c.ready {
        "EVERY MOVING MECHANISM IN THE SETUP PASSED ITS BENCH TEST."
    } else if c.says.starts_with("Not ready") || c.tested.is_empty() {
        "NOT READY TO CUT."
    } else {
        "ONLY PART OF THE ROBOT WAS TESTED."
    };
    let mut out = format!(
        "{}, revision {}\n{head}\n{}\n{CAVEAT}\n\n",
        c.robot, c.revision, c.says
    );
    let put = |items: &[Item], out: &mut String| {
        for i in items {
            *out += &format!("{} {}\n", mark(i.state), i.title);
            for l in &i.lines {
                *out += &format!("      {l}\n");
            }
        }
    };
    put(&c.items, &mut out);
    for m in &c.mechanisms {
        out += &format!("\n{}\n", m.name);
        put(&m.items, &mut out);
    }
    out
}
