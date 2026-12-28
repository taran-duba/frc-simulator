//! A later revision of a robot keeps the setup of the earlier import, says what changed, and
//! does not decide what it cannot know.
#[path = "support/cad.rs"]
mod support;
use frc_sim::cad::{links, revise, Assembly, Joint, JointRole, PartSetup, Setup};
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
    });
    s.parts.push(PartSetup {
        part: at(a, "Shelf"),
        mass: None,
        catalog: None,
        ignored: true,
        team: None,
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
