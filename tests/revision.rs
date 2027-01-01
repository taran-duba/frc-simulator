//! A later revision of a robot keeps the setup of the earlier import, says what changed, and
//! does not decide what it cannot know.
#[path = "support/cad.rs"]
mod support;
use frc_sim::cad::{links, revise, Assembly, Axis, Joint, JointKind, JointRole, PartSetup, Setup};
use support::{robot, Cad};

fn at(a: &Assembly, name: &str) -> u32 {
    a.parts.iter().position(|p| p.name == name).unwrap() as u32
}
/// The support robot as its user left it: a typed mass, a part left out, a ratio and a renamed joint.
fn set_up(a: &Assembly) -> Setup {
    let mut s = links::suggest(a);
    s.parts.push(PartSetup {
        part: at(a, "Tower"),
        mass: Some(4.2),
        catalog: None,
        ignored: false,
        team: None,
        team_out: false,
        team_in: false,
    });
    s.parts.push(PartSetup {
        part: at(a, "Shelf"),
        mass: None,
        catalog: None,
        ignored: true,
        team: None,
        team_out: false,
        team_in: false,
    });
    s.parts.sort_by_key(|p| p.part);
    let j = roller(&mut s, "Front roller");
    j.name = "Our front roller".into();
    j.ratio = Some(4.5);
    j.role = JointRole::Feeder;
    s.weighed = None;
    links::check(a, &s).unwrap();
    s
}
fn roller<'a>(s: &'a mut Setup, name: &str) -> &'a mut Joint {
    let k = s.joints.iter().position(|j| j.name.contains(name)).unwrap();
    &mut s.joints[k]
}
/// The same robot after an edit in CAD.
fn edited(change: impl Fn(&mut Cad)) -> Cad {
    let mut c = robot("Test robot rev B");
    change(&mut c);
    c
}
fn shift(c: &mut Cad, name: &str, by: [f32; 3]) {
    // Only the description moves; the test never reads the mesh.
    for p in c.parts.iter_mut().filter(|p| p.name == name) {
        #[allow(clippy::needless_range_loop)]
        for k in 0..3 {
            p.r#box[0][k] += by[k];
            p.r#box[1][k] += by[k];
            p.com[k] += by[k];
        }
    }
    let moved: Vec<usize> = (c.parts.iter().enumerate())
        .filter(|(_, p)| p.name == name)
        .map(|(i, _)| i)
        .collect();
    for m in c.mates.iter_mut().filter(|m| moved.contains(&m.a)) {
        #[allow(clippy::needless_range_loop)]
        for k in 0..3 {
            m.origin[k] += by[k];
        }
    }
}

#[test]
fn an_unchanged_revision_keeps_everything() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = robot("Test robot").write(tmp.path());
    let (_, b) = edited(|_| ()).write(tmp.path());
    assert_ne!(a.id, b.id);
    let s = set_up(&a);
    let (next, r) = revise::carry(&a, &s, &b);
    links::check(&b, &next).unwrap();
    assert!(r.clean(), "{r:?}");
    assert_eq!(
        (r.same, r.added.count, r.removed.count),
        (a.parts.len(), 0, 0)
    );
    assert_eq!(
        next.revises.as_ref().map(|o| (o.from.as_str(), o.number)),
        Some((a.id.as_str(), 2))
    );
    let mut want = s.clone();
    want.revises = next.revises.clone();
    assert_eq!(
        serde_json::to_value(&next).unwrap(),
        serde_json::to_value(&want).unwrap()
    );
    // And the next one counts on.
    let (third, _) = revise::carry(&b, &next, &a);
    assert_eq!(third.revises.unwrap().number, 3);
}

#[test]
fn moved_added_and_removed_parts_are_followed_and_named() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = robot("Test robot").write(tmp.path());
    let s = set_up(&a);
    let (_, b) = edited(|c| {
        // The upper roller comes 12 mm down, the tower is gone, a guard is added to the intake
        // and a camera to the frame, and the parts come in another order.
        shift(c, "Upper roller", [0., 0., -0.012]);
        c.parts.retain(|p| p.name != "Tower");
        c.brick("Bot/Intake/Guard", [0.5, 0., 0.4], [0.2, 0.4, 0.004], 0.1);
        c.brick("Bot/Camera", [0., 0., 0.5], [0.03, 0.08, 0.03], 0.1);
        c.parts.reverse();
        for (i, p) in c.parts.iter_mut().enumerate() {
            p.id = i as u32;
            p.component = Some(i);
        }
        // As a plain STEP file would come: no mates.
        c.mates.clear();
        c.relations.clear();
    })
    .write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    links::check(&b, &next).unwrap();
    assert_eq!(r.removed.some, ["Tower"]);
    assert_eq!(r.added.count, 2);
    assert_eq!(r.moved.count, 1);
    assert!(
        r.moved.some[0].starts_with("Upper roller (12.0 mm)"),
        "{:?}",
        r.moved
    );
    // The typed mass went with its part, and says so.
    assert!(
        r.lost
            .iter()
            .any(|l| l.contains("Tower had its mass set to 4.200 kg")),
        "{:?}",
        r.lost
    );
    // The part left out by hand is still left out, under its new id.
    assert!(next
        .parts
        .iter()
        .any(|p| p.part == at(&b, "Shelf") && p.ignored));
    // The joints kept their names, roles and ratios, on the right parts.
    let mut next = next;
    let j = roller(&mut next, "Our front roller").clone();
    assert_eq!((j.role, j.ratio), (JointRole::Feeder, Some(4.5)));
    assert_eq!(next.groups[j.group].parts, [at(&b, "Front roller")]);
    // No mates in this revision, so the upper roller's axis went with its part.
    let up = roller(&mut next, "Upper roller").clone();
    let old = s
        .joints
        .iter()
        .find(|j| j.name.contains("Upper roller"))
        .unwrap();
    assert!((up.origin[2] - (old.origin[2] - 0.012)).abs() < 1e-5);
    assert!(
        r.new
            .iter()
            .any(|l| l.contains("Upper roller") && l.contains("12.0 mm")),
        "{:?}",
        r.new
    );
    // The new file says nothing about motors and ratios, so the old ones stay.
    assert_eq!(
        (up.motor.as_deref(), up.ratio),
        (old.motor.as_deref(), old.ratio)
    );
    assert!(up.motor.is_some());
    assert!(
        r.check.iter().any(|l| l.contains("came without mates")),
        "{:?}",
        r.check
    );
    // Every old part points at the same-named new one or at nothing.
    for (i, k) in r.map.iter().enumerate() {
        match k {
            Some(k) => assert_eq!(a.parts[i].name, b.parts[*k as usize].name),
            None => assert_eq!(a.parts[i].name, "Tower"),
        }
    }
}

#[test]
fn what_the_user_never_touched_follows_the_cad_and_what_they_set_stays() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = robot("Test robot").write(tmp.path());
    let s = set_up(&a);
    // Both rollers move 20 mm forward with their mates, and the belt ratio becomes 5.
    let (_, b) = edited(|c| {
        shift(c, "Front roller", [0.02, 0., 0.]);
        shift(c, "Upper roller", [0.02, 0., 0.]);
        for r in &mut c.relations {
            r.ratio = 5.;
        }
    })
    .write(tmp.path());
    let fresh = links::suggest(&b);
    let (mut next, r) = revise::carry(&a, &s, &b);
    links::check(&b, &next).unwrap();
    // The upper roller was never edited: axis and ratio are the new CAD's.
    let want = fresh
        .joints
        .iter()
        .find(|j| j.name.contains("Upper roller"))
        .unwrap();
    let up = roller(&mut next, "Upper roller").clone();
    assert_eq!((up.origin, up.ratio), (want.origin, want.ratio));
    assert_eq!(up.ratio, Some(5.));
    // The front roller's ratio was typed: it stays, and the report says the CAD disagrees now.
    let front = roller(&mut next, "Our front roller").clone();
    assert_eq!(front.ratio, Some(4.5));
    assert!(
        r.check
            .iter()
            .any(|l| l.contains("Our front roller") && l.contains("gear ratio")),
        "{:?}",
        r.check
    );
    assert!(!r.clean());
}

#[test]
fn a_new_part_joins_the_group_its_subassembly_is_in_or_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    // An arm of two parts that swings on the frame.
    let arm = |c: &mut Cad, extra: bool| {
        let frame = 0;
        let a1 = c.brick("Bot/Arm/Tube", [0., 0., 0.6], [0.4, 0.05, 0.05], 1.);
        let a2 = c.brick("Bot/Arm/Claw", [0.25, 0., 0.6], [0.1, 0.2, 0.05], 0.5);
        c.mate(
            "Shoulder",
            frc_sim::cad::MateKind::Revolute,
            a1,
            frame,
            [-0.2, 0., 0.6],
            support::Y,
        );
        c.fasten(a2, a1);
        if extra {
            c.brick("Bot/Arm/Sensor", [0.3, 0., 0.64], [0.02, 0.02, 0.02], 0.05);
            c.brick("Bot/Intake/Guard", [0.5, 0., 0.4], [0.2, 0.4, 0.004], 0.1);
        }
    };
    let mut first = robot("Test robot");
    arm(&mut first, false);
    let (_, a) = first.write(tmp.path());
    let s = links::suggest(&a);
    let shoulder = s
        .joints
        .iter()
        .position(|j| j.name.contains("Shoulder") || j.name.contains("Arm"))
        .expect("an arm joint");
    let mut second = robot("Test robot rev B");
    arm(&mut second, true);
    let (_, b) = second.write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    links::check(&b, &next).unwrap();
    // The sensor is in the arm's subassembly, where every old part moves with the arm.
    let group = &next.groups[next.joints[shoulder].group];
    assert!(group.parts.contains(&at(&b, "Sensor")), "{group:?}");
    assert!(
        r.new.iter().any(|l| l.contains("1 new part moves with")),
        "{:?}",
        r.new
    );
    // The guard is in the intake, where rollers turn and plates do not: fixed, and said.
    assert!(next
        .groups
        .iter()
        .all(|g| !g.parts.contains(&at(&b, "Guard"))));
    assert!(r.check.iter().any(|l| l.contains("Guard")), "{:?}", r.check);
}

// ---- Review findings on carrying a setup over. Each robot is a frame and what the case needs.

use frc_sim::cad::{team, team::TeamCatalog, MassFrom, MateKind, Relation, RelationKind};
use support::Y;
/// A quarter turn, rad.
const QUARTER: f32 = std::f32::consts::FRAC_PI_2;

/// A frame, bumpers of nothing, and one part fastened to it so that the frame is the main unit.
fn frame(name: &str) -> (Cad, usize) {
    let mut c = Cad::new(name);
    let frame = c.brick("Bot/Frame/Rail", [0., 0., 0.075], [0.7, 0.6, 0.05], 5.);
    let plate = c.brick("Bot/Frame/Belly", [0., 0., 0.04], [0.5, 0.4, 0.004], 1.);
    c.fasten(plate, frame);
    (c, frame)
}
const ROLLERS: [(&str, [f32; 3], f32); 3] = [
    ("Front", [0.6, 0., 0.17], 3.),
    ("Upper", [0.48, 0., 0.37], 5.),
    ("Feeder", [0.1, 0., 0.42], 9.),
];
/// Copies of one roller, numbered in file order as the STEP importer numbers SolidWorks copies.
fn rollers(name: &str, which: &[usize]) -> Cad {
    let (mut c, frame) = frame(name);
    for (n, k) in which.iter().enumerate() {
        let (mate, at, _) = ROLLERS[*k];
        let path = if n == 0 {
            "Bot/Roller".to_string()
        } else {
            format!("Bot/Roller <{}>", n + 1)
        };
        let r = c.drum(&path, at, 0.03, 0.4, 0.3);
        c.mate(mate, MateKind::Revolute, r, frame, at, Y);
    }
    c
}

/// R1: deleting the first of three copies renumbers the others. They are still themselves.
#[test]
fn deleting_one_copy_of_a_repeated_part_does_not_shift_the_others() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = rollers("Rollers", &[0, 1, 2]).write(tmp.path());
    let (_, b) = rollers("Rollers rev B", &[1, 2]).write(tmp.path());
    let mut s = links::suggest(&a);
    for (name, _, ratio) in ROLLERS {
        roller(&mut s, name).ratio = Some(ratio);
    }
    roller(&mut s, "Feeder").role = JointRole::Feeder;
    links::check(&a, &s).unwrap();
    let (next, r) = revise::carry(&a, &s, &b);
    links::check(&b, &next).unwrap();
    println!("{:#?}", revise::summary(&r));
    let got: Vec<(&str, Option<f32>, [f32; 3])> = (next.joints.iter())
        .map(|j| (j.name.as_str(), j.ratio, j.origin))
        .collect();
    assert_eq!(
        got,
        [
            ("Upper", Some(5.), ROLLERS[1].1),
            ("Feeder", Some(9.), ROLLERS[2].1)
        ]
    );
    assert_eq!(next.joints[1].role, JointRole::Feeder);
    assert!(
        r.lost.iter().any(|l| l.contains("The joint Front is gone")),
        "{:?}",
        r.lost
    );
    assert_eq!((r.removed.count, r.moved.count), (1, 0));
    // Inserting a copy in front shifts nothing either.
    let (back, r) = revise::carry(&b, &next, &a);
    assert_eq!(back.joints[0].origin, ROLLERS[1].1);
    assert_eq!(back.joints[1].origin, ROLLERS[2].1);
    assert_eq!((r.added.count, r.moved.count), (1, 0));
}
/// Copies on one path, one deleted and one added 0.6 m away. Whether the new one is the old one
/// moved cannot be told, so it is not taken to be: what was set on the old one is not carried,
/// and the list says what it may be.
#[test]
fn a_copy_that_may_be_a_moved_one_or_a_new_one_is_not_carried_and_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let gussets = |name: &str, at: &[f32]| {
        let (mut c, frame) = frame(name);
        for x in at {
            let g = c.brick(
                "Bot/Frame/Gusset",
                [*x, 0.2, 0.11],
                [0.05, 0.05, 0.004],
                0.05,
            );
            c.fasten(g, frame);
        }
        c
    };
    let gusset = |a: &Assembly, x: f32| {
        (a.parts.iter())
            .find(|p| p.name == "Gusset" && (p.com[0] - x).abs() < 0.01)
            .unwrap()
            .id
    };
    let mass = |part: u32| PartSetup {
        part,
        mass: Some(0.2),
        catalog: None,
        ignored: false,
        team: None,
        team_out: false,
        team_in: false,
    };
    let (_, a) = gussets("Gussets", &[-0.3, 0.]).write(tmp.path());
    let (_, b) = gussets("Gussets rev B", &[0., 0.3]).write(tmp.path());
    let mut s = links::suggest(&a);
    s.parts.push(mass(gusset(&a, -0.3)));
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    // The one that stayed is itself. It did not shift along with the other.
    assert_eq!(r.map[gusset(&a, 0.) as usize], Some(gusset(&b, 0.)));
    assert_eq!(r.map[gusset(&a, -0.3) as usize], None);
    assert!(next.parts.is_empty(), "{:?}", next.parts);
    assert!(
        (r.check.iter()).any(|l| l.starts_with("Gusset: 1 copy is not where it was before")),
        "{:?}",
        r.check
    );
    let line = (r.check.iter())
        .find(|l| l.starts_with("Gusset had its mass set to 0.200 kg."))
        .expect("the mass is named");
    assert!(
        line.contains("it may be Gusset at (300, 200, 110) mm, or that is a new part and this one is gone, so this was not carried"),
        "{line}"
    );
    assert!(!r.clean());
    // The checkers' case: two copies deleted and two added elsewhere are not two that moved.
    let (_, a) = gussets("Four", &[-0.3, -0.2, 0., 0.1]).write(tmp.path());
    let (_, b) = gussets("Four rev B", &[0., 0.1, 0.22, 0.31]).write(tmp.path());
    let mut s = links::suggest(&a);
    s.parts.push(mass(gusset(&a, -0.3)));
    s.parts.push(mass(gusset(&a, -0.2)));
    let (next, r) = revise::carry(&a, &s, &b);
    assert_eq!(
        r.map
            .iter()
            .flatten()
            .filter(|k| b.parts[**k as usize].name == "Gusset")
            .count(),
        2
    );
    assert!(next.parts.is_empty(), "{:?}", next.parts);
    assert!(
        (r.check.iter()).any(|l| l.starts_with("Gusset: 2 copies are not where they were before")),
        "{:?}",
        r.check
    );
    assert_eq!(
        r.check
            .iter()
            .filter(|l| l.starts_with("Gusset had its mass set"))
            .count(),
        2
    );
}

/// The checkers' inputs: copies of one roller named as the STEP importer names them, one deleted
/// and the others moved. Deleting the first and moving the rest back looks the same as deleting
/// the last and moving the rest forward, so neither is assumed: no setting lands on a roller,
/// and each joint is named with the rollers it may belong to.
#[test]
fn a_deleted_copy_with_the_rest_moved_carries_no_joint_to_a_guessed_roller() {
    for (pitch, by) in [
        (0.06f32, [0., 0., 0.005]),
        (0.15, [0., 0., 0.005]),
        // More than half the way to the next one: the nearest roller is the wrong one.
        (0.1, [-0.06, 0., 0.]),
        (0.1, [-0.07, 0., 0.]),
        (0.2, [-0.19, 0., 0.]),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let at = |k: usize, by: [f32; 3]| [0.30 + pitch * k as f32 + by[0], by[1], 0.3 + by[2]];
        let made = |name: &str, which: &[usize], by: [f32; 3]| {
            let (mut c, frame) = frame(name);
            for (n, k) in which.iter().enumerate() {
                let path = if n == 0 {
                    "Bot/Intake/Roller".to_string()
                } else {
                    format!("Bot/Intake/Roller <{}>", n + 1)
                };
                let r = c.drum(&path, at(*k, by), 0.02, 0.4, 0.3);
                c.parts[r].name = "Roller".into();
                c.mate(ROLLERS[*k].0, MateKind::Revolute, r, frame, at(*k, by), Y);
            }
            c
        };
        let (_, a) = made("Rollers", &[0, 1, 2], [0.; 3]).write(tmp.path());
        let (_, b) = made("Rollers rev B", &[1, 2], by).write(tmp.path());
        let mut s = links::suggest(&a);
        for (name, _, ratio) in ROLLERS {
            roller(&mut s, name).ratio = Some(ratio);
        }
        roller(&mut s, "Feeder").role = JointRole::Feeder;
        let (next, r) = revise::carry(&a, &s, &b);
        links::check(&b, &next).unwrap();
        let said = format!("pitch {pitch}, moved {by:?}: {:#?}", revise::summary(&r));
        // Nothing the user set is on any roller, and no roller is taken for another.
        assert!(next.joints.iter().all(|j| j.ratio.is_none()), "{said}");
        assert!(
            a.parts
                .iter()
                .filter(|p| p.name == "Roller")
                .all(|p| r.map[p.id as usize].is_none()),
            "{said}"
        );
        assert!((r.check.iter()).any(|l| l.starts_with("Roller: 3 copies are not where they were before, and which of the new ones is which cannot be told")), "{said}");
        for (name, _, ratio) in ROLLERS {
            let line = (r.check.iter())
                .find(|l| l.starts_with(&format!("The joint {name} was not carried, because its part Roller may be Roller at (")))
                .unwrap_or_else(|| panic!("{name}: {said}"));
            assert!(line.contains(" or Roller at ("), "{line}");
            assert!(
                line.ends_with(&format!(
                    "Add it again in step 2 on the right one. It had: {ratio} : 1."
                )),
                "{line}"
            );
        }
        assert!(r.lost.is_empty(), "{said}");
        // And the other way: a copy inserted in front, the rest moved back.
        let mut s = links::suggest(&b);
        roller(&mut s, "Upper").ratio = Some(5.);
        let (back, r) = revise::carry(&b, &s, &a);
        assert!(back.joints.iter().all(|j| j.ratio.is_none()), "{said}");
        assert!(
            (r.check.iter()).any(|l| l.starts_with("The joint Upper was not carried")),
            "{said}"
        );
    }
}

/// Copies that all moved by one shift, with none added or taken away, are themselves, and that
/// is said. Not when a shift at most half as large pairs all but one of them: the row may as
/// well have lost its first and gained a last.
#[test]
fn a_row_that_moved_is_followed_only_while_no_other_reading_is_as_good() {
    let row = |name: &str, by: [f32; 3], turned_last: bool| {
        let (mut c, frame) = frame(name);
        for k in 0..4 {
            let at = [0.1 + 0.1 * k as f32 + by[0], by[1], 0.3 + by[2]];
            let path = if k == 0 {
                "Bot/Roller".to_string()
            } else {
                format!("Bot/Roller <{}>", k + 1)
            };
            // The last one is another shape under the same name when asked.
            let r = c.drum(
                &path,
                at,
                if turned_last && k == 3 { 0.03 } else { 0.02 },
                0.4,
                0.3,
            );
            c.parts[r].name = "Roller".into();
            c.mate(&format!("R{k}"), MateKind::Revolute, r, frame, at, Y);
        }
        c
    };
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = row("Row", [0.; 3], false).write(tmp.path());
    let mut s = links::suggest(&a);
    for (k, j) in s.joints.iter_mut().enumerate() {
        j.ratio = Some(2. + k as f32);
    }
    let ratios = |next: &Setup| -> Vec<(String, Option<f32>)> {
        let mut v: Vec<_> = next
            .joints
            .iter()
            .map(|j| (j.name.clone(), j.ratio))
            .collect();
        v.sort_by(|x, y| x.0.cmp(&y.0));
        v
    };
    let all: Vec<(String, Option<f32>)> = (0..4)
        .map(|k| (format!("R{k}"), Some(2. + k as f32)))
        .collect();
    // 40 and 60 mm along the row, and 300 mm up: one reading, and it is named.
    for by in [
        [0.04, 0., 0.],
        [0.06, 0., 0.],
        [0., 0., 0.3],
        [0.01, 0.002, -0.004],
    ] {
        let (_, b) = row("Row rev B", by, false).write(tmp.path());
        let (next, r) = revise::carry(&a, &s, &b);
        assert_eq!(ratios(&next), all, "{by:?}: {:#?}", revise::summary(&r));
        assert!(
            (r.check.iter()).any(|l| l.starts_with("Roller: 4 copies moved, by up to ")
                && l.contains("taken to be the same copies")),
            "{by:?}: {:?}",
            r.check
        );
    }
    // 90 mm along the row, which is 10 mm short of where the next one was: R1 to R3 may be R0
    // to R2 moved back a little, with a new one in front.
    let (_, b) = row("Row rev C", [0.09, 0., 0.], false).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    assert!(
        next.joints.iter().all(|j| j.ratio.is_none()),
        "{:#?}",
        revise::summary(&r)
    );
    assert_eq!(
        r.check
            .iter()
            .filter(|l| l.contains("was not carried, because its part Roller may be"))
            .count(),
        4
    );
    // A copy of another shape is not one of the row, wherever it is.
    let (_, b) = row("Row rev D", [0.; 3], true).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    assert_eq!(ratios(&next)[..3], all[..3]);
    assert!(
        r.lost.iter().any(|l| l.contains("The joint R3 is gone")),
        "{:#?}",
        revise::summary(&r)
    );
    let (_, b) = row("Row rev E", [0.04, 0., 0.], true).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    assert!(
        next.joints.iter().all(|j| j.ratio != Some(5.)),
        "the fat roller is not R3"
    );
}

/// Copies that moved far are still followed, with what was set on their joints.
#[test]
fn copies_that_moved_far_keep_their_joints() {
    let tmp = tempfile::tempdir().unwrap();
    // Four wheels on one path, each 120 mm further out in the next revision.
    let wheels = |name: &str, out: f32| {
        let (mut c, frame) = frame(name);
        for x in [-0.25, 0.25] {
            for y in [-0.27f32, 0.27] {
                let at = [x, y + out.copysign(y), 0.05];
                let w = c.drum("Bot/Drive/Wheel", at, 0.05, 0.03, 0.2);
                c.mate("Wheel", MateKind::Revolute, w, frame, at, Y);
            }
        }
        c
    };
    let (_, a) = wheels("Wheels", 0.).write(tmp.path());
    let (_, b) = wheels("Wheels rev B", 0.12).write(tmp.path());
    let mut s = links::suggest(&a);
    for j in &mut s.joints {
        (j.motor, j.motors, j.ratio) = (Some("kraken-x60".into()), Some(1), Some(6.75));
    }
    links::check(&a, &s).unwrap();
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    assert_eq!((r.removed.count, r.added.count, r.moved.count), (0, 0, 4));
    assert!(r.lost.is_empty(), "{:?}", r.lost);
    assert_eq!(next.joints.len(), 4);
    for j in &next.joints {
        assert_eq!(
            (j.motor.as_deref(), j.ratio),
            (Some("kraken-x60"), Some(6.75))
        );
        assert!((j.origin[1].abs() - 0.39).abs() < 1e-4, "{:?}", j.origin);
    }
    // An arm made of two copies of one tube, level in A and upright in B.
    let arm2 = |name: &str, raised: bool| {
        let (mut c, frame) = frame(name);
        let mut tubes = vec![];
        for y in [-0.1, 0.1] {
            tubes.push(if raised {
                c.brick("Bot/Arm/Tube", [0., y, 0.9], [0.05, 0.05, 0.6], 1.)
            } else {
                c.brick("Bot/Arm/Tube", [0.3, y, 0.6], [0.6, 0.05, 0.05], 1.)
            });
        }
        c.fasten(tubes[1], tubes[0]);
        c.mate(
            "Shoulder",
            MateKind::Revolute,
            tubes[0],
            frame,
            [0., 0., 0.6],
            Y,
        );
        c
    };
    let (_, a) = arm2("Arm", false).write(tmp.path());
    let (_, b) = arm2("Arm rev B", true).write(tmp.path());
    let mut s = links::suggest(&a);
    let j = roller(&mut s, "Shoulder");
    (j.limits, j.motor, j.motors, j.ratio) = (
        Some([-QUARTER, 0.]),
        Some("kraken-x60".into()),
        Some(2),
        Some(80.),
    );
    links::check(&a, &s).unwrap();
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    assert!(r.lost.is_empty(), "{:?}", r.lost);
    assert_eq!(next.joints.len(), 1);
    let j = &next.joints[0];
    assert_eq!(
        (j.motor.as_deref(), j.motors, j.ratio),
        (Some("kraken-x60"), Some(2), Some(80.))
    );
    let l = j.limits.unwrap();
    assert!(l[0].abs() < 0.01 && (l[1] - QUARTER).abs() < 0.01, "{l:?}");
    assert_eq!(next.groups[j.group].parts.len(), 2);
}

/// Pairing stays fast for a robot of many thousand parts: about linear, not every part
/// against every other.
#[test]
fn pairing_twelve_thousand_parts_takes_well_under_a_second_of_work() {
    let many = |name: &str, n: usize| {
        let mut c = Cad::new(name);
        c.brick("Bot/Frame/Rail", [0., 0., 0.075], [0.7, 0.6, 0.05], 5.);
        for k in 0..n {
            let at = [
                0.012 * (k % 100) as f32,
                0.012 * ((k / 100) % 100) as f32,
                0.2 + 0.012 * (k / 10_000) as f32,
            ];
            // 211 names in 37 subassemblies, so many parts share a family.
            c.brick(
                &format!("Bot/Sub {}/Part {}", k % 37, k % 211),
                at,
                [0.01, 0.01, 0.01],
                0.01,
            );
        }
        c
    };
    let tmp = tempfile::tempdir().unwrap();
    for n in [2_002, 12_002] {
        let (_, a) = many("Many", n).write(tmp.path());
        let (_, b) = many("Many rev B", n).write(tmp.path());
        let started = std::time::Instant::now();
        let map = revise::pair(&a, &b);
        let took = started.elapsed();
        println!("{n} parts paired in {took:?}");
        assert!(map.iter().enumerate().all(|(i, k)| *k == Some(i as u32)));
        // Generous for a shared machine: the quadratic pass took 10 s here for 12,002 parts.
        assert!(took.as_secs_f32() < 2.5, "{n} parts took {took:?}");
    }
}

fn arm(name: &str, raised: bool, axis: [f32; 3]) -> Cad {
    let (mut c, frame) = frame(name);
    let tube = if raised {
        c.brick("Bot/Arm tube", [0., 0., 0.9], [0.05, 0.05, 0.6], 1.)
    } else {
        c.brick("Bot/Arm tube", [0.3, 0., 0.6], [0.6, 0.05, 0.05], 1.)
    };
    c.mate(
        "Shoulder",
        MateKind::Revolute,
        tube,
        frame,
        [0., 0., 0.6],
        axis,
    );
    c
}
fn with_limits(a: &Assembly, limits: [f32; 2]) -> Setup {
    let mut s = links::suggest(a);
    roller(&mut s, "Shoulder").limits = Some(limits);
    links::check(a, &s).unwrap();
    s
}
/// R2: the same arm saved raised. The stops the user set are where they were, so the numbers move.
#[test]
fn travel_the_user_set_follows_the_pose_the_arm_is_drawn_in() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = arm("Arm", false, Y).write(tmp.path());
    let (_, b) = arm("Arm rev B", true, Y).write(tmp.path());
    // Horizontal to straight up, counted from horizontal.
    let s = with_limits(&a, [-QUARTER, 0.]);
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    let l = roller(&mut next.clone(), "Shoulder").limits.unwrap();
    assert!(
        (l[0] - 0.).abs() < 0.01 && (l[1] - QUARTER).abs() < 0.01,
        "{l:?}"
    );
    let line = r
        .check
        .iter()
        .find(|l| l.starts_with("Shoulder"))
        .expect("a line to check");
    assert!(
        line.contains("90 degrees") && line.contains("shifted"),
        "{line}"
    );
    // Drawn as before: nothing to say.
    let (_, c) = arm("Arm rev C", false, Y).write(tmp.path());
    let (same, r) = revise::carry(&a, &s, &c);
    assert_eq!(
        roller(&mut same.clone(), "Shoulder").limits,
        Some([-QUARTER, 0.])
    );
    assert!(r.clean(), "{:?}", r.check);
}
/// The folded position is counted along the travel, so it goes where the travel goes.
#[test]
fn the_folded_position_goes_with_the_travel() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = arm("Arm", false, Y).write(tmp.path());
    let (_, b) = arm("Arm rev B", true, Y).write(tmp.path());
    let mut s = with_limits(&a, [-QUARTER, 0.]);
    roller(&mut s, "Shoulder").stowed = Some(0.);
    let (mut next, _) = revise::carry(&a, &s, &b);
    let j = roller(&mut next, "Shoulder");
    let (limits, stowed) = (j.limits.unwrap(), j.stowed.unwrap());
    assert!(
        (stowed - limits[1]).abs() < 1e-4 && stowed > 1.5,
        "{stowed} {limits:?}"
    );
    // The CAD's own travel changes: the old position may lie outside it, so it is dropped and named.
    let with = |name: &str, limits| {
        let mut c = arm(name, false, Y);
        c.mates.last_mut().unwrap().limits = Some(limits);
        c.write(tmp.path()).1
    };
    let (a, b) = (with("Arm C", [-QUARTER, 0.]), with("Arm D", [-1., -0.5]));
    let mut s = links::suggest(&a);
    roller(&mut s, "Shoulder").stowed = Some(0.);
    let (mut next, r) = revise::carry(&a, &s, &b);
    let j = roller(&mut next, "Shoulder");
    assert_eq!((j.limits, j.stowed), (Some([-1., -0.5]), None));
    assert!(
        r.check.iter().any(|l| l.contains("folded position")),
        "{:?}",
        r.check
    );
}
/// R3: a mate made again with its sides swapped points the axis the other way. The travel does
/// not reverse, and nothing is said to have moved.
#[test]
fn an_axis_that_flips_sign_keeps_the_direction_of_travel() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = arm("Arm", false, Y).write(tmp.path());
    let (_, b) = arm("Arm rev B", false, [0., -1., 0.]).write(tmp.path());
    let s = with_limits(&a, [-QUARTER, 0.]);
    let before = roller(&mut s.clone(), "Shoulder").axis;
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    let j = roller(&mut next.clone(), "Shoulder").clone();
    assert_eq!(j.axis, before);
    assert_eq!(j.limits, Some([-QUARTER, 0.]));
    assert!(r.clean(), "{:?}", r.check);
    assert!(
        !r.new.iter().any(|l| l.contains("moved 0.0 mm")),
        "{:?}",
        r.new
    );
    // A joint nobody set anything on is the CAD's: carried over, it is what a fresh setup of the
    // same CAD gives, axis included. With the CAD's own travel on the mate, too.
    for limits in [None, Some([-QUARTER, 0.])] {
        let sub = tempfile::tempdir().unwrap();
        let with = |name: &str, axis: [f32; 3]| {
            let mut c = arm(name, false, axis);
            c.mates.last_mut().unwrap().limits = limits;
            c.write(sub.path()).1
        };
        let (a, b) = (with("Arm", Y), with("Arm rev B", [0., -1., 0.]));
        let (next, r) = revise::carry(&a, &links::suggest(&a), &b);
        let fresh = links::suggest(&b);
        let (got, want) = (
            roller(&mut next.clone(), "Shoulder").clone(),
            roller(&mut fresh.clone(), "Shoulder").clone(),
        );
        assert_eq!(
            (got.axis.map(|x| x + 0.), got.limits),
            (want.axis, want.limits),
            "{limits:?}"
        );
        assert!(
            r.new
                .iter()
                .any(|l| l.contains("Shoulder: its axis points the other way")),
            "{:?}",
            r.new
        );
    }
}

/// The support robot with its intake motor under a team part number, and the belt ratio given.
fn team_robot(name: &str, motor: &str, ratio: f32) -> Cad {
    let mut c = robot(name);
    for p in &mut c.parts {
        if p.name == "Motor" {
            p.name = motor.into();
            p.catalog = None;
            p.mass_from = MassFrom::Assumed;
        }
    }
    for r in &mut c.relations {
        *r = Relation {
            kind: RelationKind::Belt,
            ratio,
            ..r.clone()
        };
    }
    c
}
const MOTORS: &str = "part_number,name,catalog\n,TM-1,kraken-x60\n,TM-2,neo-550\n";
/// R7: a motor known only from the team catalog, and its ratio, follow the new CAD when the
/// user never set them.
#[test]
fn a_team_catalog_motor_and_its_ratio_follow_the_new_cad() {
    let tmp = tempfile::tempdir().unwrap();
    let t = TeamCatalog::read(MOTORS.as_bytes(), "lib").unwrap();
    let (_, a) = team_robot("Team robot", "TM-1", 20.).write(tmp.path());
    let (s, _) = team::suggest(&t, &a).unwrap();
    let of = |s: &Setup| {
        let j = s.joints.iter().find(|j| j.name == "Front roller").unwrap();
        (j.motor.clone(), j.ratio)
    };
    let (motor, ratio) = of(&s);
    assert_eq!(motor.as_deref(), Some("kraken-x60"));
    // Another motor and another belt.
    let (_, b) = team_robot("Team robot rev B", "TM-2", 60.).write(tmp.path());
    let (want, _) = team::suggest(&t, &b).unwrap();
    assert_eq!(of(&want).0.as_deref(), Some("neo-550"));
    assert_ne!(of(&want).1, ratio);
    let (next, r) = revise::carry_with(&a, &s, &b, Some(&t));
    println!("{:#?}", revise::summary(&r));
    assert_eq!(of(&next), of(&want));
    assert!(
        r.new
            .iter()
            .any(|l| l.contains("Front roller: its motor changed")),
        "{:?}",
        r.new
    );
    // The same motor, only the belt: followed without the catalog file too.
    let (_, c) = team_robot("Team robot rev C", "TM-1", 60.).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &c);
    assert_eq!(of(&next).0.as_deref(), Some("kraken-x60"));
    assert_eq!(of(&next).1, of(&want).1);
    assert!(
        r.new.iter().any(|l| l.contains("gear ratio changed")),
        "{:?}",
        r.new
    );
    // What the user set stays, and is said.
    let mut mine = s.clone();
    roller(&mut mine, "Front roller").ratio = Some(7.);
    let (next, r) = revise::carry(&a, &mine, &c);
    assert_eq!(of(&next).1, Some(7.));
    assert!(r
        .check
        .iter()
        .any(|l| l.contains("Front roller: the CAD's gear ratio changed")));
    // Without the file, a motor under a part number nobody knows is not a motor any more. The
    // old one is kept, and that is said.
    let (next, r) = revise::carry(&a, &s, &b);
    assert_eq!(of(&next).0.as_deref(), Some("kraken-x60"));
    assert!(
        r.check
            .iter()
            .any(|l| l.contains("Front roller") && l.contains("no longer shows which motor")),
        "{:?}",
        r.check
    );
}

/// R8: what the new CAD's mates make move is not left fixed without a word.
#[test]
fn new_parts_and_new_joints_from_mates_are_taken_or_named() {
    let tmp = tempfile::tempdir().unwrap();
    let hooded = |name: &str, plate: bool, pivots: bool| {
        let mut c = arm(name, false, Y);
        let tube = c.parts.iter().position(|p| p.name == "Arm tube").unwrap();
        if plate {
            // At the top level, fastened to the arm.
            let g = c.brick("Bot/Gripper plate", [0.6, 0., 0.6], [0.01, 0.2, 0.2], 1.5);
            c.fasten(g, tube);
        }
        let hood = c.brick("Bot/Hood", [-0.2, 0., 0.3], [0.1, 0.3, 0.1], 0.5);
        if pivots {
            c.mate(
                "Hood pivot",
                MateKind::Revolute,
                hood,
                0,
                [-0.2, 0., 0.25],
                Y,
            );
        } else {
            c.fasten(hood, 0);
        }
        c
    };
    let (_, a) = hooded("Arm", false, false).write(tmp.path());
    let s = with_limits(&a, [-QUARTER, 0.]);
    let (_, b) = hooded("Arm rev B", true, true).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    links::check(&b, &next).unwrap();
    println!("{:#?}", revise::summary(&r));
    let id = |name: &str| b.parts.iter().find(|p| p.name == name).unwrap().id;
    let shoulder = next.joints.iter().find(|j| j.name == "Shoulder").unwrap();
    let mut group = next.groups[shoulder.group].parts.clone();
    group.sort_unstable();
    assert_eq!(group, [id("Arm tube"), id("Gripper plate")]);
    assert!(
        r.new.iter().any(|l| l.contains("1 new part moves with")),
        "{:?}",
        r.new
    );
    assert!(
        r.check
            .iter()
            .any(|l| l.contains("The new CAD lets Hood pivot move, and your setup has it fixed")),
        "{:?}",
        r.check
    );
    // A joint the user took out is not brought up again at every revision.
    let (_, c) = hooded("Arm rev C", true, true).write(tmp.path());
    let (_, r) = revise::carry(&b, &next, &c);
    assert!(r.clean(), "{:?}", r.check);
}

/// R9: a mass from a material goes with the shape; a plain mass from a row is named.
#[test]
fn a_team_mass_from_a_material_follows_the_new_shape() {
    let tmp = tempfile::tempdir().unwrap();
    let plates = |name: &str, thick: f32| {
        let (mut c, frame) = frame(name);
        for (part, y) in [("Side plate", 0.2), ("Top plate", -0.2)] {
            let p = c.brick(&format!("Bot/{part}"), [0., y, 0.3], [0.3, thick, 0.3], 0.1);
            c.fasten(p, frame);
        }
        c
    };
    let (_, a) = plates("Plates", 0.003).write(tmp.path());
    let (_, b) = plates("Plates rev B", 0.012).write(tmp.path());
    let t = TeamCatalog::read(
        "name,material,mass_kg\nSide plate,polycarbonate,\nTop plate,,0.4\n".as_bytes(),
        "lib",
    )
    .unwrap();
    let (s, _) = team::apply(&t, &a, &links::suggest(&a)).unwrap();
    let mass = |s: &Setup, x: &Assembly, name: &str| {
        let id = x.parts.iter().find(|p| p.name == name).unwrap().id;
        s.parts.iter().find(|p| p.part == id).unwrap().mass.unwrap()
    };
    let was = mass(&s, &a, "Side plate");
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    let now = mass(&next, &b, "Side plate");
    assert!((now / was - 4.).abs() < 0.01, "{was} to {now}");
    assert!(
        r.new
            .iter()
            .any(|l| l.starts_with("Side plate: its shape changed")),
        "{:?}",
        r.new
    );
    assert_eq!(mass(&next, &b, "Top plate"), 0.4);
    assert!(
        r.check
            .iter()
            .any(|l| l.starts_with("Top plate keeps 0.400 kg from the row")),
        "{:?}",
        r.check
    );
}

/// R11: a part the user put back stays in, and a part that newly stands apart is named.
#[test]
fn a_part_put_back_stays_in_and_a_part_newly_left_out_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let hooked = |name: &str, spare_apart: bool| {
        let (mut c, frame) = frame(name);
        // Enough robot that two loose parts are a small remainder, not an exploded view.
        for k in 0..24 {
            let x = -0.3 + 0.025 * k as f32;
            let g = c.brick("Bot/Frame/Rib", [x, 0., 0.11], [0.01, 0.5, 0.02], 0.1);
            c.fasten(g, frame);
        }
        // A hook drawn clear of the robot, with no mate.
        c.brick("Bot/Hook", [0., 0., 1.2], [0.05, 0.05, 0.1], 0.3);
        let x = if spare_apart { 2. } else { 0.2 };
        c.brick("Bot/Spare", [x, 0., 0.12], [0.05, 0.05, 0.04], 0.3);
        c
    };
    let (_, a) = hooked("Hook", false).write(tmp.path());
    let mut s = links::suggest(&a);
    let hook = a.parts.iter().find(|p| p.name == "Hook").unwrap().id;
    assert!(
        s.parts.iter().any(|p| p.part == hook && p.ignored),
        "{:?}",
        s.parts
    );
    // The user puts it back, as the app does: the entry goes.
    s.parts.retain(|p| p.part != hook);
    let (_, b) = hooked("Hook rev B", false).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    assert!(next.parts.iter().all(|p| !p.ignored), "{:?}", next.parts);
    assert!(r.clean(), "{:?}", r.check);
    // In the next revision the spare is drawn far off. It is left out, and that is said.
    let (_, c) = hooked("Hook rev C", true).write(tmp.path());
    let (next, r) = revise::carry(&b, &next, &c);
    let spare = c.parts.iter().find(|p| p.name == "Spare").unwrap().id;
    let out: Vec<u32> = next
        .parts
        .iter()
        .filter(|p| p.ignored)
        .map(|p| p.part)
        .collect();
    assert_eq!(out, [spare]);
    assert!(
        r.check
            .iter()
            .any(|l| l.starts_with("Left out now, and in the robot before: Spare")),
        "{:?}",
        r.check
    );
}

/// The checkers' travel cases. The stops the user set stay where they are in the world, whatever
/// the joint's axis was made from and wherever its origin is put.
#[test]
fn kept_travel_is_measured_from_the_parts_not_from_where_the_axis_is() {
    let tmp = tempfile::tempdir().unwrap();
    // 1. No mates at all: the joint was made by hand on a plain STEP import.
    let bare = |name: &str, raised: bool| {
        let mut c = arm(name, raised, Y);
        c.mates.retain(|m| m.name != "Shoulder");
        c.write(tmp.path()).1
    };
    let by_hand = |a: &Assembly, origin: [f32; 3]| {
        let mut s = links::suggest(a);
        let tube = at(a, "Arm tube");
        s.groups.push(frc_sim::cad::Group {
            name: "Arm".into(),
            parts: vec![tube],
        });
        s.joints.push(Joint {
            name: "Shoulder".into(),
            kind: frc_sim::cad::JointKind::Revolute,
            role: JointRole::Arm,
            group: s.groups.len() - 1,
            parent: None,
            origin,
            axis: Y,
            limits: Some([-QUARTER, 0.]),
            motor: Some("kraken-x60".into()),
            motors: Some(1),
            ratio: Some(100.),
            stowed: None,
        });
        links::check(a, &s).unwrap();
        s
    };
    let (a, b) = (bare("Arm", false), bare("Arm rev B", true));
    for pivot in [[0., 0., 0.6], [0.002, 0., 0.6]] {
        let (next, r) = revise::carry(&a, &by_hand(&a, pivot), &b);
        println!("{:#?}", revise::summary(&r));
        let j = roller(&mut next.clone(), "Shoulder").clone();
        assert!(
            revise::far_for_tests(j.origin, pivot) < 1e-4,
            "the pivot stays: {:?}",
            j.origin
        );
        let l = j.limits.unwrap();
        assert!(l[0].abs() < 0.02 && (l[1] - QUARTER).abs() < 0.02, "{l:?}");
        assert!(
            r.check
                .iter()
                .any(|x| x.starts_with("Shoulder: it is drawn 90 degrees further")),
            "{:?}",
            r.check
        );
        assert_eq!(
            (j.motor.as_deref(), j.ratio),
            (Some("kraken-x60"), Some(100.))
        );
    }

    // 2 and 3. A slider drawn 300 mm higher, with user travel 0 to 0.8 m.
    let lift = |name: &str, up: f32, origin_up: Option<f32>| {
        let (mut c, frame) = frame(name);
        let carriage = c.brick("Bot/Carriage", [0., 0., 0.3 + up], [0.2, 0.2, 0.1], 1.);
        let plate = c.brick(
            "Bot/Carriage plate",
            [0., 0.15, 0.3 + up],
            [0.2, 0.01, 0.2],
            0.3,
        );
        c.fasten(plate, carriage);
        if let Some(z) = origin_up {
            c.mate(
                "Lift",
                MateKind::Slider,
                carriage,
                frame,
                [0., 0., z],
                [0., 0., 1.],
            );
        }
        c.write(tmp.path()).1
    };
    let travel = |s: &Setup| roller(&mut s.clone(), "Lift").limits.unwrap();
    // The mate's origin on the carriage, fixed on the frame, and half way between.
    for (label, before, after) in [
        ("on the carriage", 0.3, 0.6),
        ("on the frame", 0.1, 0.1),
        ("half way", 0.15, 0.30),
    ] {
        let (a, b) = (
            lift("Lift", 0., Some(before)),
            lift("Lift rev B", 0.3, Some(after)),
        );
        let mut s = links::suggest(&a);
        roller(&mut s, "Lift").limits = Some([0., 0.8]);
        let (next, r) = revise::carry(&a, &s, &b);
        let l = travel(&next);
        assert!(
            (l[0] + 0.3).abs() < 1e-3 && (l[1] - 0.5).abs() < 1e-3,
            "{label}: {l:?}"
        );
        assert!(
            r.check
                .iter()
                .any(|x| x.starts_with("Lift: it is drawn 300.0 mm further")),
            "{label}: {:?}",
            r.check
        );
    }
    // A slider made by hand on a robot without mates.
    let (a, b) = (lift("Lift", 0., None), lift("Lift rev B", 0.3, None));
    let mut s = links::suggest(&a);
    s.groups.push(frc_sim::cad::Group {
        name: "Lift".into(),
        parts: vec![at(&a, "Carriage"), at(&a, "Carriage plate")],
    });
    s.joints.push(Joint {
        name: "Lift".into(),
        kind: frc_sim::cad::JointKind::Slider,
        role: JointRole::Elevator,
        group: s.groups.len() - 1,
        parent: None,
        origin: [0., 0., 0.3],
        axis: [0., 0., 1.],
        limits: Some([0., 0.8]),
        motor: None,
        motors: None,
        ratio: None,
        stowed: None,
    });
    links::check(&a, &s).unwrap();
    let (next, r) = revise::carry(&a, &s, &b);
    let l = travel(&next);
    assert!(
        (l[0] + 0.3).abs() < 1e-3 && (l[1] - 0.5).abs() < 1e-3,
        "{l:?} {:?}",
        r.check
    );
    // Not moved: nothing changes and nothing is said.
    let c = lift("Lift rev C", 0., None);
    let (next, r) = revise::carry(&a, &s, &c);
    assert_eq!(travel(&next), [0., 0.8]);
    assert!(r.clean(), "{:?}", r.check);
}

/// An arm with a hub on its pivot: the hub says nothing about the turn, the tube does.
#[test]
fn a_round_part_on_the_pivot_does_not_stop_the_travel_from_following() {
    let tmp = tempfile::tempdir().unwrap();
    let hubbed = |name: &str, raised: bool| {
        let mut c = arm(name, raised, Y);
        let tube = c.parts.iter().position(|p| p.name == "Arm tube").unwrap();
        let hub = c.drum("Bot/Hub", [0., 0., 0.6], 0.03, 0.04, 0.2);
        c.fasten(hub, tube);
        c.write(tmp.path()).1
    };
    let (a, b) = (hubbed("Arm", false), hubbed("Arm rev B", true));
    let s = with_limits(&a, [-QUARTER, 0.]);
    assert_eq!(
        s.groups[roller(&mut s.clone(), "Shoulder").group]
            .parts
            .len(),
        2
    );
    let (next, r) = revise::carry(&a, &s, &b);
    let l = roller(&mut next.clone(), "Shoulder").limits.unwrap();
    assert!(
        l[0].abs() < 0.01 && (l[1] - QUARTER).abs() < 0.01,
        "{l:?} {:?}",
        r.check
    );
    assert!(
        !r.check.iter().any(|x| x.contains("how far cannot be told")),
        "{:?}",
        r.check
    );
}

// ---- The second check: the whole robot turned, joints that ride on joints, the CAD's own
// travel, and the rules of pairing that no test needed.

/// An arm on the frame with a forearm on its end. `shoulder` and `elbow` are quarter turns up
/// from level, the elbow counted against the arm.
fn two_link(name: &str, shoulder: bool, elbow: bool) -> Cad {
    let (mut c, frame) = frame(name);
    let (arm, pivot) = if shoulder {
        (
            c.brick("Bot/Arm tube", [0., 0., 0.9], [0.05, 0.05, 0.6], 1.),
            [0., 0.1, 1.2],
        )
    } else {
        (
            c.brick("Bot/Arm tube", [0.3, 0., 0.6], [0.6, 0.05, 0.05], 1.),
            [0.6, 0.1, 0.6],
        )
    };
    // The forearm points along the arm, or a quarter turn further the same way round.
    let quarters = usize::from(shoulder) + usize::from(elbow);
    let (at, size) = match quarters {
        0 => ([pivot[0] + 0.2, 0.1, pivot[2]], [0.4, 0.05, 0.05]),
        1 => ([pivot[0], 0.1, pivot[2] + 0.2], [0.05, 0.05, 0.4]),
        _ => ([pivot[0] - 0.2, 0.1, pivot[2]], [0.4, 0.05, 0.05]),
    };
    let fore = c.brick("Bot/Forearm", at, size, 0.5);
    c.mate("Shoulder", MateKind::Revolute, arm, frame, [0., 0., 0.6], Y);
    c.mate("Elbow", MateKind::Revolute, fore, arm, pivot, Y);
    c
}
/// The checkers' case: the travel of a joint that rides on an arm is counted against the arm.
/// Raising the arm does not change it, and bending the elbow does.
#[test]
fn travel_of_a_joint_on_an_arm_is_counted_against_the_arm() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = two_link("Links", false, false).write(tmp.path());
    let mut s = links::suggest(&a);
    let arm = roller(&mut s, "Shoulder").group;
    assert_eq!(
        roller(&mut s, "Elbow").parent,
        Some(arm),
        "the forearm rides on the arm"
    );
    roller(&mut s, "Shoulder").limits = Some([-QUARTER, 0.]);
    roller(&mut s, "Elbow").limits = Some([-1., 1.]);
    // Hand-set axes: nothing here is the CAD's own.
    for name in ["Shoulder", "Elbow"] {
        roller(&mut s, name).ratio = Some(50.);
    }
    // The elbow's pivot was put 10 mm further out by hand, and the elbow comes first in the list.
    roller(&mut s, "Elbow").origin[1] += 0.01;
    s.joints.sort_by(|x, y| x.name.cmp(&y.name));
    assert_eq!(s.joints[0].name, "Elbow");
    links::check(&a, &s).unwrap();
    let limits = |next: &Setup, name: &str| roller(&mut next.clone(), name).limits.unwrap();
    let near = |got: [f32; 2], want: [f32; 2]| {
        (got[0] - want[0]).abs() < 0.01 && (got[1] - want[1]).abs() < 0.01
    };
    // The arm raised, the elbow as it was.
    let (_, b) = two_link("Links rev B", true, false).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    assert!(
        near(limits(&next, "Shoulder"), [0., QUARTER]),
        "{:?}",
        limits(&next, "Shoulder")
    );
    assert_eq!(limits(&next, "Elbow"), [-1., 1.]);
    assert!(
        !r.check.iter().any(|l| l.starts_with("Elbow")),
        "{:?}",
        r.check
    );
    let elbow = roller(&mut next.clone(), "Elbow").clone();
    assert!(
        revise::far_for_tests(elbow.origin, [0., 0.11, 1.2]) < 1e-3,
        "{:?}",
        elbow.origin
    );
    // The arm as it was, the elbow bent a quarter turn.
    let (_, c) = two_link("Links rev C", false, true).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &c);
    println!("{:#?}", revise::summary(&r));
    assert_eq!(limits(&next, "Shoulder"), [-QUARTER, 0.]);
    assert!(
        near(limits(&next, "Elbow"), [-1. + QUARTER, 1. + QUARTER]),
        "{:?}",
        limits(&next, "Elbow")
    );
    // Both at once.
    let (_, d) = two_link("Links rev D", true, true).write(tmp.path());
    let (next, r) = revise::carry(&a, &s, &d);
    println!("{:#?}", revise::summary(&r));
    assert!(near(limits(&next, "Shoulder"), [0., QUARTER]));
    assert!(
        near(limits(&next, "Elbow"), [-1. + QUARTER, 1. + QUARTER]),
        "{:?}",
        limits(&next, "Elbow")
    );
}

/// The checkers' case: the same robot drawn turned and moved is the same robot. Rows are not
/// paired in reverse, travel is not shifted, and joints set by hand are where their parts are.
#[test]
fn a_robot_that_was_turned_in_the_cad_is_the_same_robot() {
    let tmp = tempfile::tempdir().unwrap();
    let drawn = |name: &str| {
        let mut c = arm(name, false, Y);
        let frame = 0;
        for (k, at) in [[0.1, 0.2, 0.3], [0.2, 0.2, 0.3], [0.3, 0.2, 0.3]]
            .iter()
            .enumerate()
        {
            let path = if k == 0 {
                "Bot/Roller".to_string()
            } else {
                format!("Bot/Roller <{}>", k + 1)
            };
            let r = c.drum(&path, *at, 0.02, 0.1, 0.3);
            c.parts[r].name = "Roller".into();
            c.mate(&format!("R{k}"), MateKind::Revolute, r, frame, *at, Y);
        }
        // Posts of different sizes, so the frame says how the robot lies.
        for (k, at) in [[0.3, -0.25, 0.2], [-0.3, 0.2, 0.3], [-0.2, -0.2, 0.5]]
            .iter()
            .enumerate()
        {
            let p = c.brick(
                &format!("Bot/Post {k}"),
                *at,
                [0.03 + 0.01 * k as f32, 0.04, 0.05],
                0.4,
            );
            c.fasten(p, frame);
        }
        // A flap with no mate: its joint is made by hand.
        c.brick("Bot/Flap", [-0.2, 0.25, 0.45], [0.2, 0.01, 0.1], 0.2);
        c
    };
    let (_, a) = drawn("Robot").write(tmp.path());
    let mut s = with_limits(&a, [-QUARTER, 0.]);
    for (k, j) in s.joints.iter_mut().enumerate() {
        j.ratio = Some(2. + k as f32);
    }
    let flap = at(&a, "Flap");
    s.groups.push(frc_sim::cad::Group {
        name: "Flap".into(),
        parts: vec![flap],
    });
    let group = s.groups.len() - 1;
    s.joints.push(Joint {
        name: "Flap hinge".into(),
        kind: frc_sim::cad::JointKind::Revolute,
        role: JointRole::Other,
        group,
        parent: None,
        origin: [-0.2, 0.25, 0.5],
        axis: [1., 0., 0.],
        limits: Some([0., 1.]),
        motor: None,
        motors: None,
        ratio: None,
        stowed: None,
    });
    // A front the user chose, which is not what the app suggests.
    s.front = if s.front == Axis::YPlus {
        Axis::XPlus
    } else {
        Axis::YPlus
    };
    links::check(&a, &s).unwrap();
    for (yaw, by) in [
        (0f32, [0.25, -0.1, 0.]),
        (QUARTER, [0., 0., 0.]),
        (std::f32::consts::FRAC_PI_6, [0.3, 0.1, 0.05]),
        (-2.3, [-0.2, 0.4, 0.]),
    ] {
        let (_, b) = drawn("Robot rev B").turned(yaw, by).write(tmp.path());
        let (next, r) = revise::carry(&a, &s, &b);
        let said = format!("yaw {yaw}: {:#?}", revise::summary(&r));
        links::check(&b, &next).unwrap();
        // Every part is itself.
        for p in &a.parts {
            let k = r.map[p.id as usize].unwrap_or_else(|| panic!("{} is gone. {said}", p.name));
            assert_eq!(b.parts[k as usize].path, p.path, "{said}");
        }
        assert_eq!((r.removed.count, r.added.count), (0, 0), "{said}");
        assert!(
            r.new
                .iter()
                .any(|l| l.starts_with("The whole robot is drawn")),
            "{said}"
        );
        // Moved, the front is the user's. Turned, their front may be a side now.
        let asked = (r.check.iter()).any(|l| l.contains("was read from the new CAD. Check them."));
        let fresh = links::suggest(&b);
        assert_eq!(asked, yaw != 0., "{said}");
        assert_eq!(
            (next.up, next.front),
            if yaw == 0. {
                (s.up, s.front)
            } else {
                (fresh.up, fresh.front)
            },
            "{said}"
        );
        let (sin, cos) = yaw.sin_cos();
        let place = |v: [f32; 3], shift: bool| -> [f32; 3] {
            let t = if shift { by } else { [0.; 3] };
            [
                cos * v[0] - sin * v[1] + t[0],
                sin * v[0] + cos * v[1] + t[1],
                v[2] + t[2],
            ]
        };
        assert_eq!(next.joints.len(), s.joints.len(), "{said}");
        for j in &s.joints {
            let n = next.joints.iter().find(|n| n.name == j.name).unwrap();
            assert_eq!(
                (n.ratio, n.limits),
                (j.ratio, j.limits),
                "{}: {said}",
                j.name
            );
            assert!(
                revise::far_for_tests(n.origin, place(j.origin, true)) < 1e-3,
                "{} is at {:?}. {said}",
                j.name,
                n.origin
            );
            assert!(
                revise::far_for_tests(n.axis, place(j.axis, false)) < 1e-3,
                "{} points along {:?}. {said}",
                j.name,
                n.axis
            );
        }
        assert!(
            !r.check
                .iter()
                .any(|l| l.contains("travel") || l.contains("Roller")),
            "{said}"
        );
    }
}

/// The checkers' case: travel that is the CAD's own, which the user never changed, is the new
/// CAD's as it stands. It is not shifted because the mechanism is drawn in another pose.
#[test]
fn travel_that_is_the_cads_own_follows_the_new_cad_unshifted() {
    let tmp = tempfile::tempdir().unwrap();
    let limited = |name: &str, raised: bool, limits: [f32; 2]| {
        let mut c = arm(name, raised, Y);
        c.mates.last_mut().unwrap().limits = Some(limits);
        c.write(tmp.path()).1
    };
    let a = limited("Arm", false, [-QUARTER, 0.]);
    let s = links::suggest(&a);
    assert_eq!(
        roller(&mut s.clone(), "Shoulder").limits,
        Some([-QUARTER, 0.])
    );
    // Drawn raised, with the same numbers in the mate.
    let b = limited("Arm rev B", true, [-QUARTER, 0.]);
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    assert_eq!(
        roller(&mut next.clone(), "Shoulder").limits,
        Some([-QUARTER, 0.])
    );
    assert!(
        !r.check
            .iter()
            .any(|l| l.contains("shifted") || l.contains("travel")),
        "{:?}",
        r.check
    );
    // With other numbers in the mate, those.
    let c = limited("Arm rev C", true, [0., QUARTER]);
    let (next, r) = revise::carry(&a, &s, &c);
    assert_eq!(
        roller(&mut next.clone(), "Shoulder").limits,
        Some([0., QUARTER])
    );
    assert!(
        !r.check.iter().any(|l| l.contains("shifted")),
        "{:?}",
        r.check
    );
    // Travel the user did set is theirs, and it is shifted, in words that do not claim more.
    let mut mine = s.clone();
    roller(&mut mine, "Shoulder").limits = Some([-1., 0.2]);
    let (next, r) = revise::carry(&a, &mine, &b);
    let l = roller(&mut next.clone(), "Shoulder").limits.unwrap();
    assert!((l[0] - (QUARTER - 1.)).abs() < 0.01, "{l:?}");
    assert!(
        r.check
            .iter()
            .any(|l| l.contains("Its travel was shifted by that much")),
        "{:?}",
        r.check
    );
}

/// A part on its joint's axis says nothing about a turn. When that is all a joint has, the
/// boxes decide: unchanged, the pose is unchanged and nothing is said. Changed, how far it
/// turned is not known, so the travel is kept and the joint is named.
#[test]
fn a_joint_with_only_a_part_on_its_axis_goes_by_the_box() {
    let tmp = tempfile::tempdir().unwrap();
    let turret = |name: &str, size: [f32; 3]| {
        let (mut c, frame) = frame(name);
        let t = c.brick("Bot/Turret", [0., 0., 0.3], size, 2.);
        c.mate(
            "Turret",
            MateKind::Revolute,
            t,
            frame,
            [0., 0., 0.3],
            [0., 0., 1.],
        );
        c.write(tmp.path()).1
    };
    let a = turret("Turret", [0.3, 0.2, 0.05]);
    let mut s = links::suggest(&a);
    let j = roller(&mut s, "Turret");
    (j.limits, j.origin) = (Some([-1., 1.]), [0., 0., 0.31]);
    let same = turret("Turret rev B", [0.3, 0.2, 0.05]);
    let (next, r) = revise::carry(&a, &s, &same);
    assert_eq!(roller(&mut next.clone(), "Turret").limits, Some([-1., 1.]));
    assert!(r.clean(), "{:?}", r.check);
    // Drawn a quarter turn round: its middle is where it was, its box is not.
    let turned = turret("Turret rev C", [0.2, 0.3, 0.05]);
    let (next, r) = revise::carry(&a, &s, &turned);
    assert_eq!(roller(&mut next.clone(), "Turret").limits, Some([-1., 1.]));
    assert!(
        r.check.iter().any(|l| l.starts_with("Turret: its parts are drawn in another position than before, and how far cannot be told")),
        "{:#?}",
        revise::summary(&r)
    );
}

/// The rules of pairing that are not about copies moving: the same shape in the same place
/// under another name is the same part, a copy of another shape in the place of one is not,
/// and a large family that moved is paired quickly.
#[test]
fn renamed_parts_other_shapes_and_large_families() {
    let tmp = tempfile::tempdir().unwrap();
    let plates = |name: &str, called: &str, thick: f32| {
        let (mut c, frame) = frame(name);
        for (k, x) in [-0.2f32, 0.2].iter().enumerate() {
            let path = if k == 0 {
                format!("Bot/{called}")
            } else {
                format!("Bot/{called} <2>")
            };
            let p = c.brick(&path, [*x, 0., 0.3], [0.1, thick, 0.2], 0.4);
            c.parts[p].name = called.into();
            c.fasten(p, frame);
        }
        c.write(tmp.path()).1
    };
    let mass = |a: &Assembly, x: f32| PartSetup {
        part: (a.parts.iter())
            .find(|p| (p.com[0] - x).abs() < 0.01 && p.com[2] > 0.2)
            .unwrap()
            .id,
        mass: Some(0.7),
        catalog: None,
        ignored: false,
        team: None,
        team_out: false,
        team_in: false,
    };
    let a = plates("Plates", "Plate", 0.006);
    let mut s = links::suggest(&a);
    s.parts.push(mass(&a, -0.2));
    // Another name, the same shape and place: the same parts, and the mass with them.
    let b = plates("Plates rev B", "Side plate", 0.006);
    let (next, r) = revise::carry(&a, &s, &b);
    println!("{:#?}", revise::summary(&r));
    assert_eq!(r.renamed.count, 2);
    assert_eq!(next.parts.len(), 1);
    assert_eq!(next.parts[0].part, mass(&b, -0.2).part);
    assert!(r.clean(), "{:?}", r.check);
    // The same name in the same place and another shape: not the same copy.
    let c = plates("Plates rev C", "Plate", 0.012);
    let (next, r) = revise::carry(&a, &s, &c);
    println!("{:#?}", revise::summary(&r));
    assert!(next.parts.is_empty(), "{:?}", next.parts);
    assert_eq!((r.removed.count, r.added.count), (2, 2));
    assert!(
        r.lost
            .iter()
            .any(|l| l.starts_with("Plate had its mass set to 0.700 kg")),
        "{:?}",
        r.lost
    );

    // One family of thousands, all moved by the same amount.
    let many = |name: &str, n: usize, by: f32| {
        let mut c = Cad::new(name);
        c.brick("Bot/Frame/Rail", [0., 0., 0.075], [0.7, 0.6, 0.05], 5.);
        for k in 0..n {
            let at = [
                0.012 * (k % 100) as f32 + by,
                0.012 * ((k / 100) % 100) as f32,
                0.2 + 0.012 * (k / 10_000) as f32,
            ];
            let path = if k == 0 {
                "Bot/Pin".to_string()
            } else {
                format!("Bot/Pin <{}>", k + 1)
            };
            let p = c.brick(&path, at, [0.01, 0.01, 0.01], 0.01);
            c.parts[p].name = "Pin".into();
        }
        c.write(tmp.path()).1
    };
    for n in [4_000, 12_000] {
        let (a, b) = (many("Pins", n, 0.), many("Pins rev B", n, 0.005));
        let started = std::time::Instant::now();
        let p = revise::pairing(&a, &b);
        let took = started.elapsed();
        println!("{n} copies that moved, paired in {took:?}");
        assert!(p.map.iter().enumerate().all(|(i, k)| *k == Some(i as u32)));
        assert_eq!(p.unsure.len(), n);
        assert!(p.unsure.iter().all(|u| u.carried));
        // The checkers measured 2.5 s for 4,001 parts and 9 s for 12,001.
        assert!(took.as_secs_f32() < 1.5, "{n} copies took {took:?}");
    }
}

/// A group of tubes on a hinge or a slider made by hand, on a frame that stays where it is.
fn by_hand(
    dir: &std::path::Path,
    name: &str,
    tubes: &[([f32; 3], [f32; 3])],
    kind: JointKind,
) -> (Assembly, Setup) {
    let (mut c, frame) = frame(name);
    for (k, at) in [[0.3, -0.25, 0.2], [-0.3, 0.2, 0.3], [-0.2, -0.2, 0.5]]
        .iter()
        .enumerate()
    {
        let size = [0.03 + 0.01 * k as f32, 0.04, 0.05];
        let p = c.brick(&format!("Bot/Post {k}"), *at, size, 0.4);
        c.fasten(p, frame);
    }
    for (k, (at, size)) in tubes.iter().enumerate() {
        c.brick(&format!("Bot/Tube {k}"), *at, *size, 1.);
    }
    let (_, a) = c.write(dir);
    let mut s = links::suggest(&a);
    s.parts.clear();
    s.groups = vec![frc_sim::cad::Group {
        name: "Arm".into(),
        parts: (0..tubes.len())
            .map(|k| at(&a, &format!("Tube {k}")))
            .collect(),
    }];
    s.joints = vec![Joint {
        name: "Arm".into(),
        kind,
        role: JointRole::Other,
        group: 0,
        parent: None,
        origin: [0., 0., 0.6],
        axis: if kind == JointKind::Slider {
            [0., 0., 1.]
        } else {
            Y
        },
        limits: Some([-0.5, 0.25]),
        motor: None,
        motors: None,
        ratio: Some(20.),
        stowed: None,
    }];
    links::check(&a, &s).unwrap();
    (a, s)
}
/// A turn is believed only when every part of the joint shows the same one: at its distance from
/// the axis, by the same angle, and not slid along the axis against the others. Otherwise the
/// travel stays as it was and the joint is named.
#[test]
fn a_turn_is_measured_only_when_every_part_shows_it() {
    let tmp = tempfile::tempdir().unwrap();
    let level = |y: f32| ([0.3, y, 0.6], [0.6, 0.05, 0.05]);
    let raised = |y: f32| ([0., y, 0.9], [0.05, 0.05, 0.6]);
    let hinge = JointKind::Revolute;
    let (a, s) = by_hand(tmp.path(), "Arm", &[level(-0.1), level(0.1)], hinge);
    let after = |name: &str, tubes: &[([f32; 3], [f32; 3])]| {
        let (b, _) = by_hand(tmp.path(), name, tubes, hinge);
        let (next, r) = revise::carry(&a, &s, &b);
        assert_eq!(next.joints.len(), 1);
        (next.joints[0].clone(), r)
    };
    let (j, r) = after("Both raised", &[raised(-0.1), raised(0.1)]);
    let l = j.limits.unwrap();
    assert!((l[0] - (QUARTER - 0.5)).abs() < 0.01, "{l:?} {:?}", r.check);
    let longer = |y: f32| ([0., y, 0.95], [0.05, 0.05, 0.7]);
    for (name, tubes) in [
        ("One raised", [raised(-0.1), level(0.1)]),
        ("Raised and longer", [longer(-0.1), longer(0.1)]),
        (
            "Raised and one slid along the axis",
            [raised(-0.1), raised(0.15)],
        ),
    ] {
        let (j, r) = after(name, &tubes);
        assert_eq!(j.limits, s.joints[0].limits, "{name}: {:?}", r.check);
        assert!(
            (r.check.iter()).any(|l| l.starts_with("Arm: its parts are drawn in another position than before, and how far cannot be told")),
            "{name}: {:?}",
            r.check
        );
    }
}
/// A mechanism that was put somewhere else as one piece takes the axis that was set by hand with
/// it. A slider that went partly along its own travel is named, because its stops may be meant
/// from where it is now.
#[test]
fn an_axis_set_by_hand_goes_with_its_parts_when_they_move_as_one_piece() {
    let tmp = tempfile::tempdir().unwrap();
    let tubes = |by: [f32; 3]| -> Vec<([f32; 3], [f32; 3])> {
        [-0.1, 0.1]
            .iter()
            .map(|y| ([0.3 + by[0], y + by[1], 0.6 + by[2]], [0.6, 0.05, 0.05]))
            .collect()
    };
    for (kind, by, named) in [
        (JointKind::Revolute, [0.05, 0., 0.02], false),
        (JointKind::Slider, [0.05, 0., 0.], false),
        (JointKind::Slider, [0.05, 0., 0.02], true),
    ] {
        let (a, s) = by_hand(tmp.path(), "Arm", &tubes([0.; 3]), kind);
        let (b, _) = by_hand(tmp.path(), "Arm rev B", &tubes(by), kind);
        let (next, r) = revise::carry(&a, &s, &b);
        let said = format!("{kind:?} moved {by:?}: {:#?}", revise::summary(&r));
        let j = &next.joints[0];
        let there: [f32; 3] = std::array::from_fn(|k| s.joints[0].origin[k] + by[k]);
        assert!(revise::far_for_tests(j.origin, there) < 1e-4, "{said}");
        assert_eq!(j.limits, s.joints[0].limits, "{said}");
        assert!(
            (r.new.iter()).any(|l| l.contains("moved") && l.contains("its axis went with them")),
            "{said}"
        );
        assert_eq!(
            (r.check.iter()).any(|l| l.contains("partly along its own travel")),
            named,
            "{said}"
        );
        assert_eq!(r.clean(), !named, "{said}");
    }
}

/// A part that went to another subassembly is found again by its part number, and without one by
/// its name, but only near where it was. Further away it counts as new.
#[test]
fn a_part_in_another_subassembly_is_found_by_its_number_or_name_nearby() {
    let tmp = tempfile::tempdir().unwrap();
    let drawn = |name: &str, path: &str, number: Option<&str>, x: f32| {
        let (mut c, frame) = frame(name);
        let p = c.brick(path, [x, 0., 0.3], [0.1, 0.006, 0.2], 0.4);
        c.parts[p].part_number = number.map(Into::into);
        c.fasten(p, frame);
        c.write(tmp.path()).1
    };
    for (number, path) in [
        // The same number under another name, and the same name without a number.
        (Some("P-0012"), "Bot/Arm/Side"),
        (None, "Bot/Arm/Plate"),
    ] {
        let a = drawn("Plate", "Bot/Intake/Plate", number, 0.2);
        for (x, found) in [(0.23, true), (0.35, false)] {
            let b = drawn("Plate rev B", path, number, x);
            let p = revise::pairing(&a, &b);
            assert_eq!(
                p.map,
                [Some(0), Some(1), found.then_some(2)],
                "{path} at {x}"
            );
        }
    }
}

/// Under another name a part is the same only when it is the one part of that shape in that
/// place, and a copy that was in doubt among its own kind is not settled by it.
#[test]
fn a_new_name_settles_nothing_that_is_in_doubt() {
    let tmp = tempfile::tempdir().unwrap();
    // Two thin sheets, each 0.75 mm from where the one was.
    let sheets = |name: &str, all: &[(&str, f32)]| {
        let (mut c, frame) = frame(name);
        for (n, z) in all {
            let p = c.brick(&format!("Bot/{n}"), [0., 0., *z], [0.2, 0.2, 0.001], 0.1);
            c.fasten(p, frame);
        }
        c.write(tmp.path()).1
    };
    let a = sheets("Sheet", &[("Cover", 0.3)]);
    let one = sheets("Sheet rev B", &[("Lid", 0.30075)]);
    assert_eq!(revise::pair(&a, &one)[2], Some(2));
    let two = sheets("Sheet rev C", &[("Lid", 0.30075), ("Base", 0.29925)]);
    assert_eq!(revise::pair(&a, &two)[2], None);

    // The first of three rollers went and the others moved a little, so which is which cannot be
    // told. A spool of the same shape where the first one was does not change that.
    let row = |name: &str, which: &[usize], by: f32, spool: bool| {
        let (mut c, frame) = frame(name);
        for (n, k) in which.iter().enumerate() {
            let path = format!("Bot/Roller <{}>", n + 1);
            let at = [0.1 + 0.1 * *k as f32, 0., 0.3 + by];
            let r = c.drum(&path, at, 0.02, 0.4, 0.3);
            c.parts[r].name = "Roller".into();
            c.fasten(r, frame);
        }
        if spool {
            let s = c.drum("Bot/Spool", [0.1, 0., 0.3], 0.02, 0.4, 0.3);
            c.fasten(s, frame);
        }
        c.write(tmp.path()).1
    };
    let a = row("Row", &[0, 1, 2], 0., false);
    let p = revise::pairing(&a, &row("Row rev B", &[1, 2], 0.005, true));
    assert_eq!(p.map[2..], [None; 3]);
    assert_eq!(p.unsure.iter().filter(|u| !u.carried).count(), 3);
}

/// A new mechanism drawn inside the arm's subassembly, but mated to the frame, is a joint of its
/// own. It does not become a part of the arm.
#[test]
fn a_new_mechanism_does_not_join_the_group_its_folder_is_in() {
    let tmp = tempfile::tempdir().unwrap();
    let drawn = |name: &str, kicker: bool| {
        let (mut c, frame) = frame(name);
        let tube = c.brick("Bot/Arm/Tube", [0.3, 0., 0.6], [0.6, 0.05, 0.05], 1.);
        c.mate(
            "Shoulder",
            MateKind::Revolute,
            tube,
            frame,
            [0., 0., 0.6],
            Y,
        );
        if kicker {
            let at = [-0.2, 0., 0.3];
            let k = c.drum("Bot/Arm/Kicker", at, 0.03, 0.3, 0.3);
            c.mate("Kicker", MateKind::Revolute, k, frame, at, Y);
        }
        c.write(tmp.path()).1
    };
    let (a, b) = (drawn("Arm", false), drawn("Arm rev B", true));
    let (next, r) = revise::carry(&a, &with_limits(&a, [-1., 0.]), &b);
    let said = format!("{:#?}", revise::summary(&r));
    let group = |name: &str| {
        let j = roller(&mut next.clone(), name).clone();
        next.groups[j.group].parts.clone()
    };
    assert_eq!(next.joints.len(), 2, "{said}");
    assert_eq!(group("Shoulder"), [at(&b, "Tube")], "{said}");
    assert_eq!(group("Kicker"), [at(&b, "Kicker")], "{said}");
}

/// A row moved by just its own spacing looks like one that lost its first roller and gained a
/// last. The mates know better, so each joint that is now on another roller than its mate is
/// named, with where the mate went.
#[test]
fn a_joint_whose_mate_went_to_another_copy_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    // `swapped` draws each mate from the frame's side.
    let row = |name: &str, first: f32, swapped: bool| {
        let (mut c, frame) = frame(name);
        for k in 0..4 {
            let at = [first + 0.1 * k as f32, 0., 0.3];
            let r = c.drum(&format!("Bot/Roller <{}>", k + 1), at, 0.02, 0.4, 0.3);
            c.parts[r].name = "Roller".into();
            let (x, y) = if swapped { (frame, r) } else { (r, frame) };
            c.mate(&format!("R{k}"), MateKind::Revolute, x, y, at, Y);
        }
        c.write(tmp.path()).1
    };
    for swapped in [false, true] {
        let a = row("Row", 0.1, swapped);
        let mut s = links::suggest(&a);
        for (k, j) in s.joints.iter_mut().enumerate() {
            j.ratio = Some(2. + k as f32);
        }
        let named = |r: &revise::Carried| {
            (r.check.iter())
                .filter(|l| l.contains("but the mate R"))
                .cloned()
                .collect::<Vec<_>>()
        };
        let b = row("Row rev B", 0.2, swapped);
        let (_, r) = revise::carry(&a, &s, &b);
        assert_eq!(
            named(&r),
            [(1, 200, 300), (2, 300, 400), (3, 400, 500)].map(|(k, here, there)| format!(
                "R{k}: it was carried to Roller at ({here}, 0, 300) mm, but the mate R{k} that held it is on Roller at ({there}, 0, 300) mm in the new CAD. Look at which is which: its motor, ratio and travel may belong there."
            )),
            "{:#?}",
            revise::summary(&r)
        );
        // Moved by less, every joint is where its mate is.
        let c = row("Row rev C", 0.14, swapped);
        let (_, r) = revise::carry(&a, &s, &c);
        assert!(named(&r).is_empty(), "{:?}", r.check);
    }
}
