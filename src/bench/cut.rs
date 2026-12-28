//! From bench results to the revision that gets cut.
//!
//! A `Proof` is a bench with where it came from and what was found on it: the CAD it was made
//! from and what that CAD drew, the last test, and the sweeps. `follow` takes a proof to a later
//! revision of the same robot. `checklist` reads a robot and its proofs and says, item by item,
//! whether the drawing in CAD is the one that was shown to work: what was tested on this
//! revision, what passed, which dimensions the sketch has that the CAD does not, what is still a
//! guess, and whether the CAD changed since the test.
//!
//! Nothing here simulates. It compares what is on file.
use super::report::{Report, FEWEST};
use super::sweep::{self, Swept};
use super::*;
use crate::cad::{revise::Carried, team, Assembly, MassFrom, Setup};
use anyhow::Result;
use std::path::Path;

/// Parts closer than this are in the same place, m. A bench made from CAD is rounded to 0.1 mm.
const SAME: f32 = 0.00025;
/// A drawing this close to a tested sketch is that sketch, m. A hand-typed dimension is rounded,
/// and the bench itself cannot tell a millimetre: at half its time step the height at which the
/// low-roof example stops stalling moves by 0.7 mm (docs/BENCH_MODEL.md, section 5).
pub const CLOSE: f32 = 0.001;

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
}
/// A bench with its history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Proof {
    pub bench: Bench,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// The last test of exactly this bench, without its single tries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// Sweeps run on exactly this bench.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sweeps: Vec<Swept>,
}

/// One difference between two benches that someone has to act on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub part: String,
    /// Where the change is made: in the CAD model, or in the robot's code.
    pub place: Place,
    /// One sentence with the numbers.
    pub says: String,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Cad,
    Code,
}
fn mm(x: f32) -> String {
    format!("{:.1} mm", x * 1000.)
}
/// "6.0 mm back and 2.0 mm up", from the first to the second. X is forward in a bench.
fn shift(from: P, to: P, tol: f32) -> Option<String> {
    let (dx, dz) = (to[0] - from[0], to[1] - from[1]);
    let mut out = vec![];
    if dx.abs() > tol {
        out.push(format!(
            "{} {}",
            mm(dx.abs()),
            if dx > 0. { "forward (+X)" } else { "back (-X)" }
        ));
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
            if (a.motor.as_str(), a.count) != (b.motor.as_str(), b.count) {
                say(
                    Place::Cad,
                    format!(
                        "{id}: {} × {} instead of {} × {}.",
                        b.count, b.motor, a.count, a.motor
                    ),
                );
            }
            if (a.ratio - b.ratio).abs() > 1e-4 {
                say(
                    Place::Cad,
                    format!("{id}: gear ratio {}:1 instead of {}:1.", b.ratio, a.ratio),
                );
            }
            if (a.volts - b.volts).abs() > 1e-3 {
                say(
                    Place::Code,
                    format!(
                        "{id}: run it at {} V, not {} V.",
                        b.volts.abs(),
                        a.volts.abs()
                    ),
                );
            }
            if a.current_limit != b.current_limit {
                let amps = |l: Option<f32>| l.map_or("none".to_string(), |l| format!("{l} A"));
                say(
                    Place::Code,
                    format!(
                        "{id}: stator current limit {}, not {}.",
                        amps(b.current_limit),
                        amps(a.current_limit)
                    ),
                );
            }
        }
    }
}
/// What `b` has that `a` does not: the changes that turn `a` into `b`, part by part. Walls are
/// compared only when both have one of that name with as many points.
pub fn changes(a: &Bench, b: &Bench) -> Vec<Change> {
    changes_within(a, b, SAME)
}
/// `changes`, passing over differences in place and size of up to `tol` metres.
pub fn changes_within(a: &Bench, b: &Bench, tol: f32) -> Vec<Change> {
    let mut out = vec![];
    let mut cad = |part: &str, says: String| {
        out.push(Change {
            part: part.into(),
            place: Place::Cad,
            says,
        })
    };
    if (a.width - b.width).abs() > tol {
        cad(
            "width",
            format!("Inside width {} instead of {}.", mm(b.width), mm(a.width)),
        );
    }
    for r in &b.rollers {
        match a.rollers.iter().find(|o| o.id == r.id) {
            None => cad(
                &r.id,
                format!(
                    "{} is new: a roller of radius {} at {}, {} in the side view.",
                    r.id,
                    mm(r.radius),
                    mm(r.center[0]),
                    mm(r.center[1])
                ),
            ),
            Some(o) => {
                if let Some(how) = shift(o.center, r.center, tol) {
                    cad(&r.id, format!("Move {} {how}.", r.id));
                }
                if (o.radius - r.radius).abs() > tol {
                    cad(
                        &r.id,
                        format!(
                            "{}: radius {} instead of {} (diameter {}).",
                            r.id,
                            mm(r.radius),
                            mm(o.radius),
                            mm(2. * r.radius)
                        ),
                    );
                }
                let (x, y) = (
                    o.span.unwrap_or([-a.width / 2., a.width / 2.]),
                    r.span.unwrap_or([-b.width / 2., b.width / 2.]),
                );
                if (x[0] - y[0]).abs() > tol || (x[1] - y[1]).abs() > tol {
                    cad(
                        &r.id,
                        format!(
                            "{}: it covers {} of the width instead of {}.",
                            r.id,
                            mm(y[1] - y[0]),
                            mm(x[1] - x[0])
                        ),
                    );
                }
                if o.tread.material != r.tread.material
                    || (o.tread.depth - r.tread.depth).abs() > tol
                {
                    cad(
                        &r.id,
                        format!(
                            "{}: tread {} {} deep instead of {} {} deep.",
                            r.id,
                            r.tread.material,
                            mm(r.tread.depth),
                            o.tread.material,
                            mm(o.tread.depth)
                        ),
                    );
                }
            }
        }
    }
    for o in &a.rollers {
        if !b.rollers.iter().any(|r| r.id == o.id) {
            cad(&o.id, format!("{} is removed.", o.id));
        }
    }
    for r in &b.belts {
        match a.belts.iter().find(|o| o.id == r.id) {
            None => cad(&r.id, format!("{} is new: a belt.", r.id)),
            Some(o) => {
                for (end, x, y) in [("first", o.from, r.from), ("second", o.to, r.to)] {
                    if let Some(how) = shift(x, y, tol) {
                        cad(&r.id, format!("Move the {end} pulley of {} {how}.", r.id));
                    }
                }
                if (o.radius - r.radius).abs() > tol {
                    cad(
                        &r.id,
                        format!(
                            "{}: pulley radius {} instead of {}.",
                            r.id,
                            mm(r.radius),
                            mm(o.radius)
                        ),
                    );
                }
            }
        }
    }
    for o in &a.belts {
        if !b.belts.iter().any(|r| r.id == o.id) {
            cad(&o.id, format!("{} is removed.", o.id));
        }
    }
    for w in &b.walls {
        match a.walls.iter().find(|o| o.id == w.id) {
            None => cad(
                &w.id,
                format!("{} is new: a plate with {} corners.", w.id, w.points.len()),
            ),
            Some(o) if o.points.len() == w.points.len() => {
                let moved: Vec<(usize, String)> = (o.points.iter().zip(&w.points).enumerate())
                    .filter_map(|(k, (x, y))| Some((k, shift(*x, *y, tol)?)))
                    .collect();
                let all_same =
                    moved.len() == w.points.len() && moved.windows(2).all(|m| m[0].1 == m[1].1);
                if all_same {
                    cad(&w.id, format!("Move {} {}.", w.id, moved[0].1));
                } else {
                    for (k, how) in moved {
                        cad(&w.id, format!("{}: move corner {} {how}.", w.id, k + 1));
                    }
                }
            }
            Some(o) => cad(
                &w.id,
                format!(
                    "{} has {} corners instead of {}: its shape was redrawn.",
                    w.id,
                    w.points.len(),
                    o.points.len()
                ),
            ),
        }
    }
    for o in &a.walls {
        if !b.walls.iter().any(|w| w.id == o.id) {
            cad(&o.id, format!("{} is removed.", o.id));
        }
    }
    for p in &b.pivots {
        match a.pivots.iter().find(|o| o.id == p.id) {
            None => cad(&p.id, format!("{} is new: a pivot at {}, {} in the side view, free to swing {:.0} to {:.0} degrees.", p.id, mm(p.at[0]), mm(p.at[1]), p.limits[0].to_degrees(), p.limits[1].to_degrees())),
            Some(o) => {
                if let Some(how) = shift(o.at, p.at, tol) {
                    cad(&p.id, format!("Move the pivot {} {how}.", p.id));
                }
                if (o.spring - p.spring).abs() > 1e-4 || (o.preload - p.preload).abs() > 1e-4 {
                    cad(&p.id, format!("{}: spring {} N m/rad with {} N m of preload, instead of {} and {}.", p.id, p.spring, p.preload, o.spring, o.preload));
                }
            }
        }
    }
    let drives = |x: &Bench| -> Vec<(String, Option<Motor>)> {
        (x.rollers.iter().map(|r| (r.id.clone(), r.drive.clone())))
            .chain(x.belts.iter().map(|r| (r.id.clone(), r.drive.clone())))
            .collect()
    };
    let before = drives(a);
    for (id, m) in drives(b) {
        if let Some((_, o)) = before.iter().find(|(i, _)| *i == id) {
            motor_changes(&id, o, &m, &mut out);
        }
    }
    out
}
/// Whether two benches are the same mechanism in the same place: every part of the CAD kind.
fn same_shape(a: &Bench, b: &Bench) -> bool {
    changes_within(a, b, CLOSE)
        .iter()
        .all(|c| c.place == Place::Code)
        && changes_within(b, a, CLOSE)
            .iter()
            .all(|c| c.place == Place::Code)
        && a.walls.len() == b.walls.len()
}

/// What became of a proof on a later revision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Followed {
    pub proof: Proof,
    /// True when the mechanism is drawn the same in the new revision, so the test still holds.
    pub unchanged: bool,
    pub notes: Vec<String>,
}
/// Takes a proof to the revision `a` of its robot. `carried` is the record of that revision.
///
/// When the chosen parts are drawn the same, the proof stays as it is and only names the new
/// revision. When they are not, the bench is made again from the new CAD, keeps the settings the
/// CAD cannot know (motors, treads, the piece, how pieces arrive, pivots that were added), and
/// loses its test: that was of another shape.
pub fn follow(
    p: &Proof,
    carried: &Carried,
    dir: &Path,
    a: &Assembly,
    s: &Setup,
) -> Result<Followed> {
    let Some(o) = &p.origin else {
        anyhow::bail!("E_FOLLOW this mechanism was sketched by hand, not made from CAD, so there is nothing to follow")
    };
    anyhow::ensure!(
        o.cad == carried.from && a.id == carried.to,
        "E_FOLLOW this mechanism was made from another robot or another revision"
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
    let (drawn, cad_notes) = from_cad::bench(dir, a, s, &parts, &p.bench.piece)?;
    let origin = Origin {
        cad: a.id.clone(),
        name: a.source.name.clone(),
        parts,
        drawn: drawn.clone(),
        notes: cad_notes,
    };
    let mut named = drawn.clone();
    named.name.clone_from(&o.drawn.name);
    if same_shape(&o.drawn, &named) && gone == 0 {
        notes.push(
            "This mechanism is drawn the same in the new revision, so its test still holds.".into(),
        );
        return Ok(Followed {
            proof: Proof {
                origin: Some(origin),
                ..p.clone()
            },
            unchanged: true,
            notes,
        });
    }
    let mut tested = p.bench.clone();
    tested.name.clone_from(&named.name);
    if same_shape(&named, &tested) && gone == 0 {
        notes.push(
            "The new revision is drawn like the sketch that was tested, so its test holds.".into(),
        );
        return Ok(Followed {
            proof: Proof {
                origin: Some(origin),
                ..p.clone()
            },
            unchanged: true,
            notes,
        });
    }
    for c in changes(&o.drawn, &named)
        .iter()
        .filter(|c| c.place == Place::Cad)
    {
        notes.push(format!(
            "Changed in the CAD: {}",
            c.says.trim_start_matches("Move ").trim_end_matches('.')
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
    for r in &mut next.rollers {
        if let Some(old) = p.bench.rollers.iter().find(|x| x.id == r.id) {
            r.drive.clone_from(&old.drive);
            r.follows.clone_from(&old.follows);
            if old.tread.material != r.tread.material {
                r.tread = old.tread.clone();
            }
        }
    }
    for r in &mut next.belts {
        if let Some(old) = p.bench.belts.iter().find(|x| x.id == r.id) {
            r.drive.clone_from(&old.drive);
            r.follows.clone_from(&old.follows);
            r.tread = old.tread.clone();
        }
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
            sweeps: vec![],
        },
        unchanged: false,
        notes,
    })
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
    pub items: Vec<Item>,
    /// What to change, in the CAD and in the code, so that the robot is the bench that passed.
    pub changes: Vec<Change>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checklist {
    pub robot: String,
    /// Which revision this is, counted from 1.
    pub revision: u32,
    pub ready: bool,
    /// The answer in one sentence.
    pub says: String,
    pub items: Vec<Item>,
    pub mechanisms: Vec<Mechanism>,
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

/// The list for one robot. `setup_error` is what `derive` said when the setup cannot be used.
/// `proofs` are the saved mechanisms; those made from another robot are passed over. `carried` is
/// the record of how this revision came from the one before, when it did.
pub fn checklist(
    dir: &Path,
    a: &Assembly,
    s: &Setup,
    setup_error: Option<&str>,
    proofs: &[Proof],
    carried: Option<&Carried>,
) -> Checklist {
    let mut items = vec![];
    match setup_error {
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
    if let Some(c) = carried {
        let n = c.check.len() + c.lost.len();
        let what = format!(
            "{} parts unchanged, {} moved, {} changed shape, {} new, {} gone since the revision before.",
            c.same, c.moved.count, c.reshaped.count, c.added.count, c.removed.count
        );
        if n == 0 {
            items.push(item(
                State::Done,
                "The setup came over from the revision before",
                vec![what],
            ));
        } else {
            let mut lines = vec![what];
            lines.extend(c.check.iter().chain(&c.lost).cloned());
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
    let said: std::collections::BTreeMap<u32, &crate::cad::PartSetup> =
        s.parts.iter().map(|p| (p.part, p)).collect();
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
    for p in proofs {
        let Some(o) = &p.origin else { continue };
        let here = o.cad == a.id;
        let before = carried.is_some_and(|c| c.from == o.cad);
        if !here && !before {
            continue;
        }
        let mut list = vec![];
        // What the CAD draws now for the same parts.
        let now = if here {
            Ok(o.drawn.clone())
        } else {
            let parts: Vec<u32> = (o.parts.iter())
                .filter_map(|i| carried.and_then(|c| c.part(*i)))
                .collect();
            from_cad::bench(dir, a, s, &parts, &p.bench.piece).map(|(mut b, _)| {
                b.name.clone_from(&o.drawn.name);
                b
            })
        };
        let unchanged = now.as_ref().is_ok_and(|n| same_shape(&o.drawn, n));
        let arrived = now.as_ref().is_ok_and(|n| {
            let mut tested = p.bench.clone();
            tested.name.clone_from(&n.name);
            same_shape(n, &tested)
        });
        match (&now, here, unchanged) {
            (_, true, _) => list.push(item(State::Done, "Tested on this revision", vec![])),
            (Ok(_), false, false) if arrived => list.push(item(
                State::Done,
                "This revision is drawn like the sketch that was tested",
                vec![],
            )),
            (Ok(_), false, true) => list.push(item(
                State::Done,
                "Tested on the revision before, and these parts did not change",
                vec![],
            )),
            (Ok(n), false, false) => list.push(item(
                State::Open,
                "The CAD of this mechanism changed since it was tested",
                (changes(&o.drawn, n).into_iter())
                    .filter(|c| c.place == Place::Cad)
                    .map(|c| c.says)
                    .chain([
                        "Open it in Prototype, bring it up to this revision and test it again."
                            .to_string(),
                    ])
                    .collect(),
            )),
            (Err(e), ..) => list.push(item(
                State::Open,
                "The mechanism cannot be made from this revision",
                vec![format!("{e:#}")],
            )),
        }
        match &p.report {
            None => list.push(item(State::Open, "Not tested yet", vec!["Run at least 10 tries in Prototype, Test it.".into()])),
            Some(r) if (r.trials as usize) < FEWEST => list.push(item(
                State::Open,
                format!("Only {} tries", r.trials),
                vec![format!("{} of {} pieces got through. Run at least {FEWEST} tries.", r.fed, r.pieces)],
            )),
            Some(r) if r.success >= sweep::FEEDS => list.push(item(
                State::Done,
                format!("Passed: {} of {} pieces in {} tries", r.fed, r.pieces, r.trials),
                vec![format!("95% range {} to {}.", percent(r.low), percent(r.high))],
            )),
            Some(r) => list.push(item(
                State::Failed,
                format!("Only {} got through", percent(r.success)),
                vec![format!(
                    "{} of {} pieces in {} tries: {} stalled, {} jammed, {} got away, {} never reached a roller.",
                    r.fed, r.pieces, r.trials, r.stalled, r.jammed, r.lost, r.missed
                )],
            )),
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
            let inside = w
                .works
                .as_ref()
                .is_some_and(|r| w.current.is_some_and(|c| (r.from..=r.to).contains(&c)));
            let thin = w.margin.is_some_and(|m| m < sweep::MARGIN);
            let everywhere = w.points.iter().all(|x| x.verdict == sweep::Verdict::Feeds);
            let state = if everywhere || inside && !thin {
                State::Done
            } else {
                State::Open
            };
            let what = w.says.first().cloned().unwrap_or_default();
            list.push(item(
                state,
                if state == State::Done {
                    format!("Margin: {}", title(&w.sweep))
                } else {
                    format!("No margin: {}", title(&w.sweep))
                },
                std::iter::once(what)
                    .chain(w.says.iter().skip(1).cloned())
                    .collect(),
            ));
        }
        // What the sketch has that the CAD does not.
        let wanted = match &now {
            Ok(n) => {
                let mut named = p.bench.clone();
                named.name.clone_from(&n.name);
                changes_within(n, &named, CLOSE)
            }
            Err(_) => vec![],
        };
        let (cad, code): (Vec<&Change>, Vec<&Change>) =
            wanted.iter().partition(|c| c.place == Place::Cad);
        if now.is_ok() {
            if cad.is_empty() {
                list.push(item(
                    State::Done,
                    "The CAD is drawn as it was tested",
                    vec![format!(
                        "To within {:.0} mm, which is finer than the bench can tell.",
                        CLOSE * 1000.
                    )],
                ));
            } else {
                list.push(item(
                    State::Open,
                    format!(
                        "{} to make in CAD",
                        if cad.len() == 1 {
                            "1 change".to_string()
                        } else {
                            format!("{} changes", cad.len())
                        }
                    ),
                    cad.iter().map(|c| c.says.clone()).collect(),
                ));
            }
            if !code.is_empty() {
                list.push(item(
                    State::Note,
                    "For the robot's code",
                    code.iter().map(|c| c.says.clone()).collect(),
                ));
            }
        }
        // Guesses.
        let mut guesses: Vec<String> = o.notes.clone();
        guesses.push("Tread grip and the force to squash the piece are estimates until you measure them (docs/BENCH_MODEL.md, section 8).".into());
        list.push(item(State::Note, "Still guesses", guesses));
        mechanisms.push(Mechanism {
            name: p.bench.name.clone(),
            items: list,
            changes: wanted,
        });
    }
    if mechanisms.is_empty() {
        items.push(item(
            State::Open,
            "No mechanism of this robot has been tested",
            vec!["In Prototype, choose From my robot, pick the parts of the intake, feeder or shooter, test it and save it.".into()],
        ));
    }
    let all = || items.iter().chain(mechanisms.iter().flat_map(|m| &m.items));
    let (open, failed) = (
        all().filter(|i| i.state == State::Open).count(),
        all().filter(|i| i.state == State::Failed).count(),
    );
    let ready = open + failed == 0;
    let says = if ready {
        format!(
            "Every check on file passed for this revision. {} tested.",
            match mechanisms.len() {
                1 => "1 mechanism was".to_string(),
                n => format!("{n} mechanisms were"),
            }
        )
    } else if failed > 0 {
        format!("Not ready to cut: {failed} failed and {open} still open.")
    } else {
        format!("Not ready to cut: {open} still open.")
    };
    Checklist {
        robot: a.source.name.clone(),
        revision: s.revises.as_ref().map_or(1, |o| o.number),
        ready,
        says,
        items,
        mechanisms,
    }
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
            vec![
                "They decide how fast the battery sags and when the robot cuts out. Set the battery you use and the current limits from your robot code in the Robot tab.".into(),
            ],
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
    let mut out = format!("{}, revision {}\n{}\n\n", c.robot, c.revision, c.says);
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
