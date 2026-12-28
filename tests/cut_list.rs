//! The list for the cut: a tested mechanism, a change made on the bench, and the revision that
//! draws that change.
#[path = "support/cad.rs"]
mod support;
use frc_sim::bench::{
    cut::{self, Origin, Place, Proof, State},
    from_cad, materials, report,
    sweep::{self, Knob, Sweep},
    Bench,
};
use frc_sim::cad::{links, revise, Assembly, Setup};
use std::{path::Path, sync::atomic::AtomicBool};
use support::{robot, robot_at};

fn intake(dir: &Path, a: &Assembly, s: &Setup) -> Proof {
    let parts: Vec<u32> = (a.parts.iter())
        .filter(|p| p.path.join("/").contains("/Intake/"))
        .map(|p| p.id)
        .collect();
    let piece = materials::pieces()
        .iter()
        .find(|p| p.id == "2026-fuel")
        .unwrap()
        .piece
        .clone();
    let (drawn, notes) = from_cad::bench(dir, a, s, &parts, &piece).unwrap();
    Proof {
        bench: drawn.clone(),
        origin: Some(Origin {
            cad: a.id.clone(),
            name: a.source.name.clone(),
            parts,
            drawn,
            notes,
        }),
        report: None,
        sweeps: vec![],
    }
}
fn tested(b: &Bench) -> report::Report {
    let seeds: Vec<u32> = (1..=10).collect();
    let mut r = report::run(b, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    r.runs.clear();
    r
}
fn find<'a>(items: &'a [cut::Item], title: &str) -> &'a cut::Item {
    (items.iter().find(|i| i.title.contains(title)))
        .unwrap_or_else(|| panic!("no item {title:?} in {items:#?}"))
}

#[test]
fn the_list_goes_from_untested_to_ready_through_a_change_in_cad() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);

    // Nothing tested: not ready, and it says where to go.
    let list = cut::checklist(&dir, &a, &s, None, &[], None);
    assert!(!list.ready && list.revision == 1);
    assert_eq!(find(&list.items, "No mechanism").state, State::Open);

    // Made from CAD, not tested yet.
    let mut proof = intake(&dir, &a, &s);
    let list = cut::checklist(&dir, &a, &s, None, std::slice::from_ref(&proof), None);
    let m = &list.mechanisms[0];
    assert_eq!(find(&m.items, "Tested on this revision").state, State::Done);
    assert_eq!(find(&m.items, "Not tested yet").state, State::Open);
    assert_eq!(find(&m.items, "drawn as it was tested").state, State::Done);
    assert!(!list.ready);

    // Tested as drawn: it passes, and the list is ready. Guesses are named, not hidden.
    proof.report = Some(tested(&proof.bench));
    let list = cut::checklist(&dir, &a, &s, None, std::slice::from_ref(&proof), None);
    let m = &list.mechanisms[0];
    assert_eq!(
        find(&m.items, "Passed").state,
        State::Done,
        "{:#?}",
        proof.report
    );
    assert!(!find(&m.items, "Still guesses").lines.is_empty());
    assert_eq!(find(&m.items, "No setting was swept").state, State::Note);
    assert!(list.ready, "{}", cut::text(&list));
    assert!(list.says.contains("1 mechanism was tested"));

    // The team dials the upper roller 6 mm down on the bench and the voltage to 9, and tests that.
    let upper = proof
        .bench
        .rollers
        .iter()
        .position(|r| r.id.contains("Upper"))
        .unwrap();
    proof.bench.rollers[upper].center[1] -= 0.006;
    let driver = proof
        .bench
        .rollers
        .iter()
        .position(|r| r.drive.is_some())
        .unwrap();
    let volts = proof.bench.rollers[driver].drive.as_ref().unwrap().volts;
    proof.bench.rollers[driver].drive.as_mut().unwrap().volts = 9f32.copysign(volts);
    proof.report = Some(tested(&proof.bench));
    let seeds: Vec<u32> = (1..=6).collect();
    let id = proof.bench.rollers[upper].id.clone();
    let swept = sweep::run(
        &proof.bench,
        &Sweep {
            part: id.clone(),
            knob: Knob::Up,
            values: vec![-0.01, -0.005, 0., 0.005, 0.01],
        },
        &seeds,
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();
    println!("{:#?}", swept.says);
    proof.sweeps.push(swept);
    let list = cut::checklist(&dir, &a, &s, None, std::slice::from_ref(&proof), None);
    println!("{}", cut::text(&list));
    let m = &list.mechanisms[0];
    let change = find(&m.items, "1 change to make in CAD");
    assert_eq!(change.state, State::Open);
    assert_eq!(change.lines, [format!("Move {id} 6.0 mm down.")]);
    let code = find(&m.items, "For the robot's code");
    assert!(code.lines[0].contains("run it at 9 V"), "{:?}", code.lines);
    assert_eq!(
        m.changes.iter().filter(|c| c.place == Place::Cad).count(),
        1
    );
    assert!(!list.ready);

    // Revision B draws the roller 6 mm lower. The setup comes over, and so does the proof: the
    // CAD is now the sketch that passed, so the test holds and the list is ready.
    let (dir_b, b) = robot_at("Test robot rev B", [0.48, 0., 0.329]).write(tmp.path());
    let (s_b, carried) = revise::carry(&a, &s, &b);
    links::check(&b, &s_b).unwrap();
    // Before the proof is brought over, the list already sees that the drawing arrived.
    let list = cut::checklist(
        &dir_b,
        &b,
        &s_b,
        None,
        std::slice::from_ref(&proof),
        Some(&carried),
    );
    println!("{}", cut::text(&list));
    assert_eq!(list.revision, 2);
    let m = &list.mechanisms[0];
    assert_eq!(
        find(&m.items, "drawn like the sketch that was tested").state,
        State::Done
    );
    assert_eq!(
        find(&m.items, "The CAD is drawn as it was tested").state,
        State::Done
    );
    assert!(list.ready, "{}", cut::text(&list));
    let f = cut::follow(&proof, &carried, &dir_b, &b, &s_b).unwrap();
    assert!(f.unchanged, "{:?}", f.notes);
    assert_eq!(f.proof.origin.as_ref().unwrap().cad, b.id);
    assert!(f.proof.report.is_some() && f.proof.sweeps.len() == 1);
    let list = cut::checklist(&dir_b, &b, &s_b, None, &[f.proof], Some(&carried));
    assert!(list.ready);
    assert_eq!(
        find(&list.mechanisms[0].items, "Tested on this revision").state,
        State::Done
    );

    // Revision C moves it somewhere nobody tested: the old test does not count there.
    let (dir_c, c) = robot_at("Test robot rev C", [0.48, 0., 0.345]).write(tmp.path());
    let (s_c, carried_c) = revise::carry(&a, &s, &c);
    let list = cut::checklist(
        &dir_c,
        &c,
        &s_c,
        None,
        std::slice::from_ref(&proof),
        Some(&carried_c),
    );
    let m = &list.mechanisms[0];
    let changed = find(&m.items, "changed since it was tested");
    assert_eq!(changed.state, State::Open);
    assert!(
        changed.lines[0].contains("10.0 mm up"),
        "{:?}",
        changed.lines
    );
    assert!(!list.ready);
    let f = cut::follow(&proof, &carried_c, &dir_c, &c, &s_c).unwrap();
    assert!(!f.unchanged && f.proof.report.is_none() && f.proof.sweeps.is_empty());
    // What the CAD cannot know came over: the voltage the team set.
    let d = f
        .proof
        .bench
        .rollers
        .iter()
        .find_map(|r| r.drive.as_ref())
        .unwrap();
    assert_eq!(d.volts.abs(), 9.);
    assert!(
        f.notes.iter().any(|n| n.contains("Test it again")),
        "{:?}",
        f.notes
    );
    frc_sim::bench::solve::check(&f.proof.bench).unwrap();
}

#[test]
fn a_failed_test_and_guessed_masses_keep_the_list_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut cad = robot("Test robot");
    for p in &mut cad.parts {
        if p.name == "Tower" || p.name == "Shelf" {
            p.mass_from = frc_sim::cad::MassFrom::Assumed;
        }
    }
    let (dir, a) = cad.write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    // Hardly any voltage: nothing gets through.
    for r in &mut proof.bench.rollers {
        if let Some(d) = &mut r.drive {
            d.volts = 0.3f32.copysign(d.volts);
        }
    }
    proof.report = Some(tested(&proof.bench));
    let list = cut::checklist(
        &dir,
        &a,
        &s,
        Some("E_SETUP joint X needs its lower limit first"),
        &[proof],
        None,
    );
    println!("{}", cut::text(&list));
    assert!(!list.ready && list.says.contains("failed"));
    assert_eq!(
        find(&list.items, "setup is not finished").state,
        State::Open
    );
    let mass = find(&list.items, "is a guess (2 parts)");
    assert_eq!(mass.state, State::Open);
    assert!(
        mass.lines[0].starts_with("Heaviest: Tower"),
        "{:?}",
        mass.lines
    );
    assert_eq!(
        find(&list.mechanisms[0].items, "got through").state,
        State::Failed
    );
    // A sketch made by hand has no CAD to be compared with and is not on the list.
    let by_hand = Proof {
        bench: materials::examples().remove(0),
        origin: None,
        report: None,
        sweeps: vec![],
    };
    assert!(cut::checklist(&dir, &a, &s, None, &[by_hand], None)
        .mechanisms
        .is_empty());
}
