//! The list for the cut: what counts as shown, and everything that makes a result out of date.
#[path = "support/cad.rs"]
mod support;
use frc_sim::bench::{
    cut::{self, Cad, Context, Origin, Place, Proof, Side, State},
    from_cad, materials, report,
    sweep::{self, Knob, Point, Sweep, Verdict},
    Bench, Pivot,
};
use frc_sim::cad::{links, revise, Assembly, MateKind, PartSetup, Setup};
use std::{path::Path, sync::atomic::AtomicBool};
use support::{robot, robot_at, Y};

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
        origin: Some(Origin::new(a, s, parts, drawn, notes)),
        report: None,
        stamp: None,
        sweeps: vec![],
    }
}
fn cad<'a>(dir: &'a Path, a: &'a Assembly, s: &'a Setup) -> Cad<'a> {
    Cad { dir, a, s }
}
/// Runs the test and keeps it with what it was run on, as the app and the CLI do.
fn test(p: &mut Proof, c: Cad) {
    let r = tested(&p.bench);
    p.stamp = Some(cut::stamp(&p.bench, p.origin.as_ref(), Some(c), r.trials));
    p.report = Some(r);
}
fn list(c: Cad, proofs: &[Proof]) -> cut::Checklist {
    let ancestors = revise::ancestors(c.s);
    let out = cut::checklist(
        c,
        proofs,
        &Context {
            ancestors: &ancestors,
            ..Context::default()
        },
    );
    println!("{}", cut::text(&out));
    out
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
fn has(items: &[cut::Item], title: &str) -> bool {
    items.iter().any(|i| i.title.contains(title))
}

#[test]
fn the_list_goes_from_untested_to_ready_through_a_change_in_cad() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let c = cad(&dir, &a, &s);

    // Nothing tested: not ready, and every moving mechanism is named as untested.
    let l = list(c, &[]);
    assert!(!l.ready && l.revision == 1);
    assert_eq!(l.says, "Nothing was tested on this revision.");
    assert!(!l.untested.is_empty());

    // Made from CAD, not tested yet.
    let mut proof = intake(&dir, &a, &s);
    let l = list(c, std::slice::from_ref(&proof));
    let m = &l.mechanisms[0];
    assert_eq!(find(&m.items, "Not tested yet").state, State::Open);
    assert_eq!(find(&m.items, "are what was tested").state, State::Done);
    assert!(!l.ready);

    // Tested as drawn: it passes. The headline names the mechanism and its piece, and says what
    // a pass is worth.
    test(&mut proof, c);
    let l = list(c, std::slice::from_ref(&proof));
    let m = &l.mechanisms[0];
    assert_eq!(find(&m.items, "Passed on this revision").state, State::Done);
    assert!(find(&m.items, "Passed")
        .title
        .contains(&proof.bench.piece.name));
    assert!(!find(&m.items, "Still guesses").lines.is_empty());
    assert_eq!(find(&m.items, "No setting was swept").state, State::Note);
    assert!(l.ready && l.untested.is_empty(), "{}", cut::text(&l));
    assert_eq!(
        l.tested,
        [format!("{} ({})", proof.bench.name, proof.bench.piece.name)]
    );
    assert!(l.says.contains(&l.tested[0]));
    let text = cut::text(&l);
    assert!(text.contains("simulation result with a range, not a guarantee"));
    assert!(find(&l.items, "What a pass means").lines[0].contains("not a guarantee"));

    // S7: the sketch is edited after the test. The result on file is of another sketch.
    let upper = (proof.bench.rollers.iter())
        .position(|r| r.id.contains("Upper"))
        .unwrap();
    proof.bench.rollers[upper].center[1] -= 0.006;
    let l = list(c, std::slice::from_ref(&proof));
    let stale = find(&l.mechanisms[0].items, "The test on file is out of date");
    assert_eq!(stale.state, State::Open);
    assert!(
        stale.lines[0].contains("sketch was changed"),
        "{:?}",
        stale.lines
    );
    assert!(!l.ready && l.tested.is_empty());

    // The team also sets 9 V and tests that, with a sweep.
    let driver = (proof.bench.rollers.iter())
        .position(|r| r.drive.is_some())
        .unwrap();
    let volts = proof.bench.rollers[driver].drive.as_ref().unwrap().volts;
    proof.bench.rollers[driver].drive.as_mut().unwrap().volts = 9f32.copysign(volts);
    test(&mut proof, c);
    let seeds: Vec<u32> = (1..=10).collect();
    let id = proof.bench.rollers[upper].id.clone();
    let up = Sweep {
        part: id.clone(),
        knob: Knob::Up,
        values: vec![-0.01, -0.005, 0., 0.005, 0.01],
    };
    let mut swept =
        sweep::run(&proof.bench, &up, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    swept.stamp = Some(cut::stamp(
        &proof.bench,
        proof.origin.as_ref(),
        Some(c),
        swept.trials,
    ));
    proof.sweeps.push(swept);
    let l = list(c, std::slice::from_ref(&proof));
    let m = &l.mechanisms[0];
    let change = find(&m.items, "1 change to make in CAD");
    assert_eq!(change.state, State::Open);
    assert_eq!(change.lines[0], format!("Move {id} 6.0 mm down."));
    let code = find(&m.items, "For the robot's code");
    assert!(code.lines[0].contains("run it at 9 V"), "{:?}", code.lines);
    assert_eq!(
        m.changes.iter().filter(|c| c.place == Place::Cad).count(),
        1
    );
    assert!(!has(&m.items, "sweep on file is out of date"));
    assert!(!l.ready && l.tested.is_empty());

    // Revision B draws the roller 6 mm lower. S6: until the mechanism is brought over it stays
    // on the list, open, whichever earlier revision it is from.
    let (dir_b, b) = robot_at("Test robot rev B", [0.48, 0., 0.329]).write(tmp.path());
    let (s_b, carried) = revise::carry(&a, &s, &b);
    links::check(&b, &s_b).unwrap();
    let cb = cad(&dir_b, &b, &s_b);
    let l = list(cb, std::slice::from_ref(&proof));
    assert_eq!(l.revision, 2);
    let earlier = find(
        &l.mechanisms[0].items,
        "Last worked on in an earlier revision",
    );
    assert_eq!(earlier.state, State::Open);
    assert!(!l.ready);

    // Brought over: the sketch is kept, because B draws what the sketch has. The test is not: it
    // ran on A.
    let f = cut::follow(&proof, &carried, cb).unwrap();
    assert!(f.unchanged, "{:?}", f.notes);
    assert!(
        f.notes.iter().any(|n| n.contains("Test it again")),
        "{:?}",
        f.notes
    );
    let mut on_b = f.proof;
    assert_eq!(on_b.origin.as_ref().unwrap().cad, b.id);
    let l = list(cb, std::slice::from_ref(&on_b));
    let m = &l.mechanisms[0];
    let stale = find(&m.items, "The test on file is out of date");
    assert!(
        stale.lines.iter().any(|l| l.contains("another revision")),
        "{:?}",
        stale.lines
    );
    assert_eq!(
        find(&m.items, "The sweep on file is out of date").state,
        State::Open
    );
    assert!(!l.ready);

    // Tested and swept again on B: now it counts.
    test(&mut on_b, cb);
    let mut swept = sweep::run(&on_b.bench, &up, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
    swept.stamp = Some(cut::stamp(
        &on_b.bench,
        on_b.origin.as_ref(),
        Some(cb),
        swept.trials,
    ));
    on_b.sweeps = vec![swept];
    let l = list(cb, std::slice::from_ref(&on_b));
    let m = &l.mechanisms[0];
    assert_eq!(find(&m.items, "Passed on this revision").state, State::Done);
    assert_eq!(find(&m.items, "are what was tested").state, State::Done);
    assert!(!has(&m.items, "out of date"));
    assert_eq!(l.tested.len(), 1);
    // Every moving joint of this robot is in the intake and was driven by the test. Without a
    // sweep that says otherwise, the list is ready after the retest on B.
    on_b.sweeps.clear();
    let l = list(cb, std::slice::from_ref(&on_b));
    assert!(l.untested.is_empty(), "{:?}", l.untested);
    assert!(l.ready, "{}", cut::text(&l));
    assert!(cut::text(&l).contains("EVERY MOVING MECHANISM IN THE SETUP PASSED ITS BENCH TEST."));

    // S6 again: a third revision. The mechanism from A is two back and is still listed.
    let (dir_c, c3) = robot_at("Test robot rev C", [0.48, 0., 0.345]).write(tmp.path());
    let (s_c, carried_c) = revise::carry(&b, &s_b, &c3);
    let cc = cad(&dir_c, &c3, &s_c);
    assert_eq!(revise::ancestors(&s_c).len(), 2);
    let l = list(cc, std::slice::from_ref(&proof));
    assert_eq!(l.revision, 3);
    assert!(has(
        &l.mechanisms[0].items,
        "Last worked on in an earlier revision"
    ));
    assert!(!l.ready);
    // A mechanism of some other robot says nothing about this one and does not hold it back,
    // and neither does one that was brought on to a later revision.
    let (dir_x, x) = robot_at("Another robot", [0.5, 0., 0.4]).write(tmp.path());
    let sx = links::suggest(&x);
    let mut other = intake(&dir_x, &x, &sx);
    test(&mut other, cad(&dir_x, &x, &sx));
    let l = list(cb, &[on_b.clone(), other.clone()]);
    assert!(l.ready && l.mechanisms.len() == 1, "{}", cut::text(&l));
    assert!(!cut::text(&l).contains("another robot"));
    let alone = list(cad(&dir_x, &x, &sx), std::slice::from_ref(&other));
    let l = list(cad(&dir_x, &x, &sx), &[other, on_b.clone(), proof.clone()]);
    assert_eq!(cut::text(&l), cut::text(&alone));
    assert_eq!(l.mechanisms.len(), 1);
    let l = list(c, std::slice::from_ref(&on_b));
    assert!(l.mechanisms.is_empty() && !has(&l.items, "another robot"));
    assert_eq!(l.says, "Nothing was tested on this revision.");
    assert_eq!(cut::text(&l).lines().nth(1), Some("NOT READY TO CUT."));

    // C moved the roller somewhere nobody tested: the sketch is made again and has no test.
    let f = cut::follow(&on_b, &carried_c, cc).unwrap();
    assert!(!f.unchanged && f.proof.report.is_none() && f.proof.sweeps.is_empty());
    assert!(
        f.notes.iter().any(|n| n.contains("16.0 mm up")),
        "{:?}",
        f.notes
    );
    // What the CAD cannot know came over: the voltage the team set.
    let d = (f.proof.bench.rollers.iter())
        .find_map(|r| r.drive.as_ref())
        .unwrap();
    assert_eq!(d.volts.abs(), 9.);
    frc_sim::bench::solve::check(&f.proof.bench).unwrap();
}

/// S1: a part that turns up beside the mechanism in a later revision was never in the sketch.
#[test]
fn a_new_part_beside_the_mechanism_keeps_the_list_open() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, cad(&dir, &a, &s));
    assert!(list(cad(&dir, &a, &s), std::slice::from_ref(&proof)).ready);

    let mut next = robot("Test robot rev B");
    let guard = next.brick("Bot/Guard bar", [0.5, 0., 0.25], [0.02, 0.4, 0.02], 0.2);
    next.fasten(guard, 0);
    let (dir_b, b) = next.write(tmp.path());
    let (s_b, carried) = revise::carry(&a, &s, &b);
    let cb = cad(&dir_b, &b, &s_b);
    let f = cut::follow(&proof, &carried, cb).unwrap();
    assert!(f.unchanged);
    assert!(
        f.notes.iter().any(|n| n.contains("Guard bar")),
        "{:?}",
        f.notes
    );
    let mut on_b = f.proof;
    test(&mut on_b, cb);
    let l = list(cb, std::slice::from_ref(&on_b));
    let new = find(
        &l.mechanisms[0].items,
        "New or changed beside this mechanism",
    );
    assert_eq!(new.state, State::Open);
    assert!(new.title.contains("Guard bar"));
    assert!(!l.ready && l.tested.is_empty());
    // Making the sketch again from this revision is how the user says they looked.
    let mut again = intake(&dir_b, &b, &s_b);
    test(&mut again, cb);
    let l = list(cb, &[again.clone()]);
    assert!(l.ready, "{}", cut::text(&l));
    // And a part that moves in beside it after that test makes the test out of date.
    let mut s2 = s_b.clone();
    s2.parts.push(PartSetup {
        part: b.parts.iter().find(|p| p.name == "Guard bar").unwrap().id,
        ignored: true,
        mass: None,
        catalog: None,
        team: None,
        team_out: false,
        team_in: false,
    });
    let l = list(cad(&dir_b, &b, &s2), &[again]);
    let stale = find(&l.mechanisms[0].items, "The test on file is out of date");
    assert!(
        stale.lines.iter().any(|x| x.contains("parts beside")),
        "{:?}",
        stale.lines
    );
}

/// S2, D3: the setup is changed after the test. The test ran on another mechanism.
#[test]
fn a_setup_change_after_the_test_makes_it_out_of_date() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, cad(&dir, &a, &s));
    assert!(list(cad(&dir, &a, &s), std::slice::from_ref(&proof)).ready);
    let changed = |edit: &dyn Fn(&mut Setup)| {
        let mut s2 = s.clone();
        edit(&mut s2);
        let l = list(cad(&dir, &a, &s2), std::slice::from_ref(&proof));
        let stale = find(&l.mechanisms[0].items, "The test on file is out of date");
        assert_eq!(stale.state, State::Open);
        assert!(
            stale.lines[0].contains("setup of this mechanism changed"),
            "{:?}",
            stale.lines
        );
        assert!(!l.ready && l.tested.is_empty());
    };
    // Another gear ratio on a roller.
    changed(&|s| {
        let mut n = 0;
        for j in s.joints.iter_mut().filter(|j| j.name.contains("roller")) {
            j.ratio = Some(j.ratio.expect("a geared joint") * 4.);
            n += 1;
        }
        assert_eq!(n, 2);
    });
    // Another motor.
    changed(&|s| {
        for j in s.joints.iter_mut().filter(|j| j.name.contains("roller")) {
            assert_ne!(j.motor.as_deref().expect("a driven joint"), "kraken-x60");
            j.motor = Some("kraken-x60".into());
        }
    });
    // A part of the mechanism left out of the robot.
    changed(&|s| {
        let shelf = a.parts.iter().find(|p| p.name == "Shelf").unwrap().id;
        s.parts.push(PartSetup {
            part: shelf,
            ignored: true,
            mass: None,
            catalog: None,
            team: None,
            team_out: false,
            team_in: false,
        });
    });
}

/// Item 2 of the brief: a robot with more mechanisms than were tested is never called ready.
#[test]
fn untested_mechanisms_are_named_and_the_robot_is_not_ready() {
    let tmp = tempfile::tempdir().unwrap();
    let mut c = robot("Test robot");
    let at = [-0.2, 0., 0.75];
    let wheel = c.drum("Bot/Shooter/Flywheel", at, 0.05, 0.3, 0.6);
    c.mate("Flywheel", MateKind::Revolute, wheel, 0, at, Y);
    let (dir, a) = c.write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, cad(&dir, &a, &s));
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(find(&l.mechanisms[0].items, "Passed").state, State::Done);
    assert!(!l.ready, "only the intake was tested");
    assert_eq!(l.untested.len(), 1, "{:?}", l.untested);
    assert!(l.untested[0].contains("Flywheel"));
    assert!(
        l.says.starts_with("Tested and passing on this revision: "),
        "{}",
        l.says
    );
    assert!(l.says.contains("Not tested: Flywheel"), "{}", l.says);
    assert!(find(&l.items, "Not tested on this revision")
        .title
        .contains("Flywheel"));
    let text = cut::text(&l);
    assert!(text.contains("ONLY PART OF THE ROBOT WAS TESTED"), "{text}");
    assert!(!text.contains("EVERY MOVING MECHANISM"));
}

/// S12, D5: items added after the list was made change the headline, in the text too.
#[test]
fn the_headline_is_worked_out_again_after_items_are_added() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, cad(&dir, &a, &s));
    let mut l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert!(l.ready);
    l.items.push(cut::Item {
        state: State::Open,
        title: "A robot still uses the revision before".into(),
        lines: vec![],
    });
    l.settle();
    assert!(!l.ready);
    assert_eq!(l.says, "Not ready to cut: 1 still open.");
    assert!(cut::text(&l).contains("NOT READY TO CUT."));
}

/// S9: a pivot the user adds on the bench is not a change to make in CAD.
#[test]
fn a_mechanism_with_a_pivot_can_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let c = cad(&dir, &a, &s);
    let mut proof = intake(&dir, &a, &s);
    let upper = (proof.bench.rollers.iter_mut())
        .find(|r| r.id.contains("Upper"))
        .unwrap();
    upper.on = Some("arm".into());
    let at = [upper.center[0] - 0.15, upper.center[1] + 0.05];
    proof.bench.pivots.push(Pivot {
        id: "arm".into(),
        at,
        limits: [-0.05, 0.2],
        inertia: 0.02,
        gravity: 0.,
        spring: 20.,
        preload: 2.,
        damping: 0.2,
    });
    frc_sim::bench::solve::check(&proof.bench).unwrap();
    test(&mut proof, c);
    let l = list(c, std::slice::from_ref(&proof));
    let m = &l.mechanisms[0];
    assert!(!has(&m.items, "to make in CAD"), "{:#?}", m.items);
    let pivots = find(&m.items, "Pivots that only the sketch has");
    assert_eq!(pivots.state, State::Note);
    assert!(pivots
        .lines
        .iter()
        .any(|l| l.contains("Check that the CAD has this joint")));
    // Whether it passes is the bench's business; the pivot itself blocks nothing.
    let r = proof.report.as_ref().unwrap();
    assert_eq!(l.ready, r.success >= sweep::FEEDS, "{}", cut::text(&l));
}

/// S10: the piece is named, and a piece that is not the game's does not count.
#[test]
fn the_piece_is_named_and_checked_against_the_game() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let c = cad(&dir, &a, &s);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, c);
    let with = |game: &[frc_sim::bench::BenchPiece]| {
        cut::checklist(
            c,
            std::slice::from_ref(&proof),
            &Context {
                game: Some(game),
                ..Context::default()
            },
        )
    };
    let mine = proof.bench.piece.clone();
    let l = with(std::slice::from_ref(&mine));
    assert!(l.ready, "{}", cut::text(&l));
    for season in ["arena", "stack"] {
        let file = format!("{}/seasons/{season}.json", env!("CARGO_MANIFEST_DIR"));
        let game: frc_sim::model::Season = frc_sim::package::load(Path::new(&file)).unwrap();
        let pieces: Vec<_> = (materials::of_season(&game).into_iter())
            .map(|p| p.piece)
            .collect();
        let l = with(&pieces);
        let wrong = find(
            &l.mechanisms[0].items,
            "which is not the size, shape and weight of any piece of the open game",
        );
        assert_eq!(wrong.state, State::Open);
        assert!(wrong.title.contains(&mine.name));
        assert!(wrong.lines[0].contains(&pieces[0].name));
        assert!(!l.ready && l.tested.is_empty());
    }
}

fn point(value: f32, verdict: Verdict) -> Point {
    Point {
        value,
        verdict,
        report: None,
        problem: None,
        shares: vec![],
        gap: None,
    }
}
/// S5: a sweep is green only when it shows a margin.
#[test]
fn a_sweep_without_a_shown_margin_is_never_green() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let c = cad(&dir, &a, &s);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, c);
    let part = (proof.bench.rollers.iter())
        .find(|r| r.drive.is_some())
        .unwrap()
        .id
        .clone();
    let volts = Sweep {
        part,
        knob: Knob::Volts,
        values: vec![],
    };
    use Verdict::*;
    let mut state = |current: f32, trials: u32, points: Vec<Point>| {
        let mut w = sweep::judge(volts.clone(), current, trials, points);
        w.stamp = Some(cut::stamp(
            &proof.bench,
            proof.origin.as_ref(),
            Some(c),
            trials,
        ));
        proof.sweeps = vec![w];
        let l = list(c, std::slice::from_ref(&proof));
        let i = find(&l.mechanisms[0].items, "voltage on").clone();
        assert_eq!(l.ready, i.state != State::Open);
        (i.state, i.title)
    };
    let all = |v: &[f32]| v.iter().map(|x| point(*x, Feeds)).collect::<Vec<_>>();
    // The sketch is outside the values tried.
    let (st, title) = state(10., 10, all(&[4., 6., 8.]));
    assert_eq!(
        (st, title.starts_with("Margin not known")),
        (State::Open, true),
        "{title}"
    );
    // One value is not a range.
    let (st, title) = state(10., 10, vec![point(1., Stalls), point(10., Feeds)]);
    assert_eq!(
        (st, title.starts_with("Margin not known")),
        (State::Open, true),
        "{title}"
    );
    // Too few tries.
    let (st, title) = state(8., 1, all(&[4., 8., 12.]));
    assert_eq!(
        (st, title.starts_with("Margin not known")),
        (State::Open, true),
        "{title}"
    );
    // Shown to be at the edge.
    let (st, title) = state(
        8.,
        10,
        vec![point(6., Stalls), point(8., Feeds), point(12., Feeds)],
    );
    assert_eq!(
        (st, title.starts_with("No margin")),
        (State::Open, true),
        "{title}"
    );
    // Shown to be outside the range that feeds.
    let (st, title) = state(
        6.,
        10,
        vec![point(6., Stalls), point(8., Feeds), point(12., Feeds)],
    );
    assert_eq!(
        (st, title.starts_with("No margin")),
        (State::Open, true),
        "{title}"
    );
    // Shown: inside, with room to the value that failed.
    let (st, title) = state(
        10.,
        10,
        vec![
            point(6., Stalls),
            point(8., Feeds),
            point(10., Feeds),
            point(12., Feeds),
        ],
    );
    assert_eq!(
        (st, title.starts_with("Margin shown")),
        (State::Done, true),
        "{title}"
    );
    // It feeds everywhere: no edge was found, so no margin is shown. Not green, and it blocks
    // nothing, like having no sweep. The sketch in the middle, at the first value, in a narrow
    // window: all the same.
    for (current, values) in [
        (8., [4., 8., 12.]),
        (10., [10., 11., 12.]),
        (10., [9.9, 10., 10.1]),
    ] {
        let (st, title) = state(current, 10, all(&values));
        assert_eq!(
            (st, title.starts_with("No edge found")),
            (State::Note, true),
            "{title}"
        );
    }
    // Inside with room, but the tries cannot tell the best value from the worst: the edge is rough.
    let mut w = sweep::judge(
        volts.clone(),
        10.,
        10,
        vec![
            point(6., Stalls),
            point(8., Feeds),
            point(10., Feeds),
            point(12., Feeds),
        ],
    );
    w.noise = true;
    w.stamp = Some(cut::stamp(&proof.bench, proof.origin.as_ref(), Some(c), 10));
    proof.sweeps = vec![w];
    let l = list(c, std::slice::from_ref(&proof));
    let i = find(&l.mechanisms[0].items, "voltage on");
    assert!(
        i.state == State::Open && i.title.starts_with("Margin not known"),
        "{}",
        i.title
    );
    assert!(!l.ready);
}

/// S3: every part of the sketch is compared. S4: directions follow the view.
#[test]
fn every_difference_between_two_sketches_is_reported() {
    let example = |name: &str| {
        let all = materials::examples();
        all.into_iter().find(|b| b.name.contains(name)).unwrap()
    };
    let said = |a: &Bench, b: &Bench, place: Place, words: &str| {
        let all = cut::changes(a, b);
        assert!(
            all.iter()
                .any(|c| c.place == place && c.says.contains(words)),
            "no {place:?} change with {words:?} in {all:#?}"
        );
    };
    let a = example("Two-roller intake");
    assert!(cut::changes(&a, &a).is_empty());
    let mut b = a.clone();
    b.rollers[1].follows = Some(("front".into(), 2.));
    said(&a, &b, Place::Cad, "geared to front at 2 turns per turn");
    let mut b = a.clone();
    b.rollers[1].follows = None;
    said(&a, &b, Place::Cad, "no longer geared to front");
    let mut b = a.clone();
    b.rollers[0].tread.friction += 0.3;
    said(&a, &b, Place::Assumed, "tread grip");
    let mut b = a.clone();
    b.rollers[0].tread.stiffness *= 2.;
    said(&a, &b, Place::Assumed, "stiffer");
    let mut b = a.clone();
    b.side_friction += 0.2;
    said(&a, &b, Place::Assumed, "Side plate grip");
    let mut b = a.clone();
    b.walls[0].thickness += 0.01;
    said(&a, &b, Place::Cad, "thick instead of");
    let mut b = a.clone();
    b.walls[0].friction += 0.2;
    said(&a, &b, Place::Assumed, "grip");
    let mut b = a.clone();
    b.walls[0].closed = !b.walls[0].closed;
    said(&a, &b, Place::Cad, "outline");
    let mut b = a.clone();
    b.rollers[0].span = Some([-0.05, 0.05]);
    said(&a, &b, Place::Cad, "of the width");

    let a = example("Belt indexer tunnel");
    let mut b = a.clone();
    b.belts[0].tread.depth += 0.004;
    said(&a, &b, Place::Cad, "belt: tread");
    let mut b = a.clone();
    b.belts[0].tread.friction += 0.3;
    said(&a, &b, Place::Assumed, "tread grip");

    let a = example("Sprung arm");
    let mut b = a.clone();
    b.pivots[0].limits[1] += 0.3;
    said(&a, &b, Place::Cad, "travel");
    let mut b = a.clone();
    b.pivots[0].damping += 1.;
    said(&a, &b, Place::Assumed, "damping");
    let mut b = a.clone();
    b.pivots.clear();
    b.rollers[0].on = None;
    said(&a, &b, Place::Cad, "The pivot arm is removed");
    said(&a, &b, Place::Cad, "rides on the frame instead of arm");
    said(&b, &a, Place::Pivot, "a pivot only the sketch has");
    let mut b = a.clone();
    let d = b.rollers[0].drive.as_mut().unwrap();
    d.on_arm = Some(!d.on_arm.unwrap_or(false));
    said(&a, &b, Place::Cad, "its motor sits on the");

    // S4: +X of the view is the robot's front only when the view was not turned.
    let a = example("Two-roller intake");
    let mut b = a.clone();
    b.rollers[0].center[0] += 0.006;
    for (side, words) in [
        (Side::Front, "6.0 mm toward the robot's front"),
        (Side::Back, "6.0 mm toward the robot's back"),
        (Side::Left, "6.0 mm toward the robot's left side"),
        (Side::Right, "6.0 mm toward the robot's right side"),
    ] {
        let all = cut::changes_within(&a, &b, cut::CLOSE, side);
        assert_eq!(all[0].says, format!("Move front {words}."));
    }
    assert!(!cut::changes(&a, &b)[0].says.contains("+X"));
    let turned = |note: &str| Origin {
        cad: String::new(),
        name: String::new(),
        parts: vec![],
        drawn: a.clone(),
        notes: vec![note.into()],
        seen: None,
    };
    assert_eq!(turned("Nothing.").right(), Side::Front);
    assert!(turned("X is drawn folded away, so it was swung out.").unfolded());
}

#[test]
fn a_failed_test_and_guessed_masses_keep_the_list_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut drawing = robot("Test robot");
    for p in &mut drawing.parts {
        if p.name == "Tower" || p.name == "Shelf" {
            p.mass_from = frc_sim::cad::MassFrom::Assumed;
        }
    }
    let (dir, a) = drawing.write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    // Hardly any voltage: nothing gets through.
    for r in &mut proof.bench.rollers {
        if let Some(d) = &mut r.drive {
            d.volts = 0.3f32.copysign(d.volts);
        }
    }
    let c = cad(&dir, &a, &s);
    test(&mut proof, c);
    let l = cut::checklist(
        c,
        &[proof],
        &Context {
            setup_error: Some("E_SETUP joint X needs its lower limit first"),
            ..Context::default()
        },
    );
    println!("{}", cut::text(&l));
    assert!(!l.ready && l.says.contains("failed"));
    assert_eq!(find(&l.items, "setup is not finished").state, State::Open);
    let mass = find(&l.items, "is a guess (2 parts)");
    assert_eq!(mass.state, State::Open);
    assert!(
        mass.lines[0].starts_with("Heaviest: Tower"),
        "{:?}",
        mass.lines
    );
    assert_eq!(
        find(&l.mechanisms[0].items, "got through").state,
        State::Failed
    );
    // A sketch made by hand has no CAD to be compared with and is not on the list.
    let by_hand = Proof {
        bench: materials::examples().remove(0),
        origin: None,
        report: None,
        stamp: None,
        sweeps: vec![],
    };
    assert!(list(c, &[by_hand]).mechanisms.is_empty());
}

// ---- From the independent check of 8de8930. Each uses the checker's own input.

// ---- What counts as tested. The rule: a joint is tested only when its own roller or belt is in
// the sketch, the bench ran it with the motor, the number of motors and the ratio the setup
// states for it, and the recorded trials show a piece pressed into it.

/// The parts of the intake plus any part with one of these names, made into a tested mechanism.
fn picked(dir: &Path, a: &Assembly, s: &Setup, more: &[&str]) -> (Proof, Vec<String>) {
    let parts: Vec<u32> = (a.parts.iter())
        .filter(|p| p.path.join("/").contains("/Intake/") || more.contains(&p.name.as_str()))
        .map(|p| p.id)
        .collect();
    let piece = intake(dir, a, s).bench.piece;
    let made = from_cad::made(dir, a, s, &parts, &piece).unwrap();
    let mut p = Proof {
        bench: made.bench.clone(),
        origin: Some(Origin::new(a, s, parts, made.bench, made.notes.clone())),
        report: None,
        stamp: None,
        sweeps: vec![],
    };
    test(&mut p, cad(dir, a, s));
    (p, made.notes)
}
fn joint<'a>(s: &'a mut Setup, name: &str) -> &'a mut frc_sim::cad::Joint {
    s.joints
        .iter_mut()
        .find(|j| j.name == name)
        .unwrap_or_else(|| panic!("no joint {name}"))
}
/// The support robot with something added, written out and set up.
fn with(
    tmp: &Path,
    name: &str,
    add: impl Fn(&mut support::Cad),
) -> (std::path::PathBuf, Assembly, Setup) {
    let mut c = robot(name);
    add(&mut c);
    let (dir, a) = c.write(tmp);
    let s = links::suggest(&a);
    (dir, a, s)
}
fn mate_named(c: &support::Cad, name: &str) -> usize {
    c.mates.iter().position(|m| m.name == name).unwrap()
}

/// A part that was merely chosen, held still, proves nothing: an elevator carriage picked with
/// the intake stays untested, and the list says the bench cannot test it.
#[test]
fn a_chosen_part_that_is_held_still_leaves_its_joint_untested() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a, s) = with(tmp.path(), "Lift robot", |c| {
        let carriage = c.brick("Bot/Lift/Carriage", [-0.2, 0., 0.5], [0.1, 0.3, 0.1], 1.);
        c.mate(
            "Lift",
            MateKind::Slider,
            carriage,
            0,
            [-0.2, 0., 0.5],
            [0., 0., 1.],
        );
    });
    let (proof, notes) = picked(&dir, &a, &s, &["Carriage"]);
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("Held still where drawn: Lift")),
        "{notes:?}"
    );
    assert_eq!(proof.report.as_ref().unwrap().fed, 20);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert!(
        l.untested.len() == 1 && l.untested[0].starts_with("Lift ("),
        "{:?}",
        l.untested
    );
    assert_eq!(l.beyond, l.untested);
    assert!(!l.ready);
    assert!(cut::text(&l).contains("ONLY PART OF THE ROBOT WAS TESTED."));
    // What did pass is still said, with what the bench cannot speak for.
    assert!(
        l.says
            .starts_with("Tested and passing on this revision: Lift robot mechanism"),
        "{}",
        l.says
    );
    assert!(l.says.contains("The bench cannot test: Lift"), "{}", l.says);
    assert_eq!(
        find(&l.items, "The bench cannot test: Lift").state,
        State::Note
    );
}

/// Whether a roller did anything is read off the recorded trials, not off the drawn path. A
/// motored wheel out of the piece's way is not tested; a third roller the piece runs over is.
#[test]
fn a_roller_counts_when_the_trials_show_a_piece_pressed_into_it() {
    let tmp = tempfile::tempdir().unwrap();
    let motored = |s: &mut Setup, name: &str| {
        let j = joint(s, name);
        (j.motor, j.motors, j.ratio, j.role) = (
            Some("neo".into()),
            Some(1),
            Some(3.),
            frc_sim::cad::JointRole::Feeder,
        );
    };
    // Out of the way: at the top of the tower.
    let (dir, a, mut s) = with(tmp.path(), "Far wheel", |c| {
        let at = [-0.2, 0., 0.75];
        let w = c.drum("Bot/Extra/Kicker roller", at, 0.03, 0.3, 0.3);
        c.mate("Kicker roller", MateKind::Revolute, w, 0, at, Y);
    });
    motored(&mut s, "Kicker roller");
    let (proof, _) = picked(&dir, &a, &s, &["Kicker roller"]);
    assert!(proof.report.as_ref().unwrap().success >= sweep::FEEDS);
    let load = |p: &Proof| {
        p.report
            .as_ref()
            .unwrap()
            .loads
            .iter()
            .find(|l| l.id == "Kicker roller")
            .unwrap()
            .tread
    };
    assert_eq!(load(&proof), 0.);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.untested, ["Kicker roller (feeder)"]);
    let said = find(
        &l.mechanisms[0].items,
        "In the sketch, but not counted as tested",
    );
    assert!(
        said.lines[0].contains("Kicker roller: no piece pressed into it in any try"),
        "{:?}",
        said.lines
    );
    assert!(!l.ready);
    // In the way: behind the upper roller, where the checker's kicker sat.
    let sub = tempfile::tempdir().unwrap();
    let (dir, a, mut s) = with(sub.path(), "Near wheel", |c| {
        let at = [0.24, 0., 0.39];
        let w = c.drum("Bot/Extra/Kicker roller", at, 0.03, 0.3, 0.3);
        c.mate("Kicker roller", MateKind::Revolute, w, 0, at, Y);
    });
    motored(&mut s, "Kicker roller");
    let (proof, _) = picked(&dir, &a, &s, &["Kicker roller"]);
    assert!(
        load(&proof) > 0.,
        "{:?}",
        proof.report.as_ref().unwrap().loads
    );
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(
        l.ready,
        proof.report.as_ref().unwrap().success >= sweep::FEEDS,
        "{}",
        cut::text(&l)
    );
    assert!(l.untested.is_empty(), "{:?}", l.untested);
}

/// Gearing and a shared shaft line never make another joint tested: a climber winch belted to
/// the intake motor, a feeder nobody chose, an intake roller left out of the sketch, and an arm
/// that pivots on a roller's shaft.
#[test]
fn a_joint_that_is_only_geared_to_a_tested_roller_is_not_tested() {
    let tmp = tempfile::tempdir().unwrap();
    // The checker's winch: belted 60:1 to the intake motor shaft, never chosen.
    let (dir, a, mut s) = with(tmp.path(), "Winch robot", |c| {
        let at = [-0.3, 0., 0.3];
        let w = c.drum("Bot/Climber/Winch pulley", at, 0.02, 0.05, 0.3);
        let m = c.mate("Climber winch", MateKind::Revolute, w, 0, at, Y);
        let shaft = mate_named(c, "Shaft");
        c.relations.push(frc_sim::cad::Relation {
            name: "Winch belt".into(),
            kind: frc_sim::cad::RelationKind::Belt,
            a: m,
            b: shaft,
            ratio: 60.,
        });
    });
    joint(&mut s, "Climber winch").role = frc_sim::cad::JointRole::Climber;
    let (proof, _) = picked(&dir, &a, &s, &[]);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.untested, ["Climber winch (climber)"]);
    assert!(
        !l.ready && l.along == ["Shaft with Front roller"],
        "{:?}",
        l.along
    );
    // With no role, the same motor and the ratio the belt gives, it is still not a bare shaft
    // unless only gears and pulleys sit on it. A pulley does: then it goes along, and is named.
    let j = joint(&mut s, "Climber winch");
    j.role = frc_sim::cad::JointRole::Other;
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    let stated = joint(&mut s.clone(), "Climber winch").clone();
    assert!(
        stated.motor.is_some() && stated.ratio.is_some(),
        "{stated:?}"
    );
    assert!(
        l.along.iter().any(|x| x.starts_with("Climber winch with ")),
        "{:?}",
        l.along
    );
    // As a slider it is no shaft: what it moves is something else.
    let mut slides = s.clone();
    joint(&mut slides, "Climber winch").kind = frc_sim::cad::JointKind::Slider;
    let l = list(cad(&dir, &a, &slides), std::slice::from_ref(&proof));
    assert_eq!(l.untested, ["Climber winch (moving part)"], "{:?}", l.along);
    // A ratio that does not agree with the CAD's gearing: not along, not tested.
    joint(&mut s, "Climber winch").ratio = Some(77.);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.untested, ["Climber winch (moving part)"]);

    // A feeder roller away from the intake, belted to the intake shaft, never chosen.
    let sub = tempfile::tempdir().unwrap();
    let (dir, a, s) = with(sub.path(), "Feeder robot", |c| {
        let at = [-0.2, 0., 0.6];
        let w = c.drum("Bot/Feeder/Feeder roller", at, 0.03, 0.3, 0.3);
        let m = c.mate("Feeder roller", MateKind::Revolute, w, 0, at, Y);
        let shaft = mate_named(c, "Shaft");
        c.relations.push(frc_sim::cad::Relation {
            name: "Feeder belt".into(),
            kind: frc_sim::cad::RelationKind::Belt,
            a: m,
            b: shaft,
            ratio: 5.,
        });
    });
    let (proof, _) = picked(&dir, &a, &s, &[]);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.untested.len(), 1);
    assert!(
        l.untested[0].starts_with("Feeder roller"),
        "{:?}",
        l.untested
    );

    // Only the front roller chosen: the upper roller was not in the test.
    let sub = tempfile::tempdir().unwrap();
    let (dir, a, s) = with(sub.path(), "Half intake", |_| {});
    let parts: Vec<u32> = (a.parts.iter())
        .filter(|p| ["Front roller", "Shelf", "Side plate"].contains(&p.name.as_str()))
        .map(|p| p.id)
        .collect();
    let piece = intake(&dir, &a, &s).bench.piece;
    let made = from_cad::made(&dir, &a, &s, &parts, &piece).unwrap();
    let mut half = Proof {
        bench: made.bench.clone(),
        origin: Some(Origin::new(&a, &s, parts, made.bench, made.notes)),
        report: None,
        stamp: None,
        sweeps: vec![],
    };
    test(&mut half, cad(&dir, &a, &s));
    assert!(half.report.as_ref().unwrap().success >= sweep::FEEDS);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&half));
    assert_eq!(
        l.untested,
        ["Upper roller (intake roller)"],
        "{}",
        cut::text(&l)
    );
    assert!(!l.ready);

    // An arm hinged on the upper roller's shaft line, not chosen: one mate line, no gearing.
    let sub = tempfile::tempdir().unwrap();
    let (dir, a, mut s) = with(sub.path(), "Arm robot", |c| {
        let at = [0.48, 0., 0.335];
        let arm = c.brick(
            "Bot/Arm/Arm plate",
            [0.48, 0.2, 0.45],
            [0.05, 0.01, 0.3],
            0.5,
        );
        c.mate("Shoulder", MateKind::Revolute, arm, 0, at, Y);
    });
    let j = joint(&mut s, "Shoulder");
    (j.role, j.limits) = (frc_sim::cad::JointRole::Arm, Some([-0.5, 0.5]));
    let (proof, _) = picked(&dir, &a, &s, &[]);
    assert_eq!(
        from_cad::geared(
            &a,
            &s,
            s.joints
                .iter()
                .position(|j| j.name == "Upper roller")
                .unwrap(),
            s.joints.iter().position(|j| j.name == "Shoulder").unwrap()
        ),
        None
    );
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.untested, ["Shoulder (arm)"]);
    assert!(!l.ready);

    // A pulley that turns on the upper roller's own shaft line, mated to the roller and not
    // geared to anything. With no role, the roller's motor and the roller's ratio it would pass
    // for a bare shaft that goes along, if a shared line counted as gearing.
    let sub = tempfile::tempdir().unwrap();
    let (dir, a, mut s) = with(sub.path(), "Pulley robot", |c| {
        let at = [0.48, 0.24, 0.335];
        let roller = c
            .parts
            .iter()
            .position(|p| p.name == "Upper roller")
            .unwrap();
        let p = c.drum("Bot/Extra/Idler pulley", at, 0.015, 0.01, 0.05);
        c.mate(
            "Idler pulley",
            MateKind::Revolute,
            p,
            roller,
            [0.48, 0., 0.335],
            Y,
        );
    });
    // With a pulley on it, the app takes the roller for an arm. The user puts that right.
    joint(&mut s, "Upper roller").role = frc_sim::cad::JointRole::IntakeRoller;
    let upper = joint(&mut s, "Upper roller").clone();
    assert!(upper.motor.is_some() && upper.ratio.is_some());
    let j = joint(&mut s, "Idler pulley");
    (j.role, j.motor, j.motors, j.ratio) = (
        frc_sim::cad::JointRole::Other,
        upper.motor,
        upper.motors,
        upper.ratio,
    );
    links::check(&a, &s).unwrap();
    let (proof, _) = picked(&dir, &a, &s, &[]);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert!(l.tested.len() == 1, "{}", cut::text(&l));
    assert_eq!(l.untested, ["Idler pulley (moving part)"], "{:?}", l.along);
    assert!(!l.ready);
}

/// A roller that the CAD gears to another runs from that one's motor. Its joint counts only
/// when it states that motor, that number of motors and the ratio the gearing gives.
#[test]
fn a_geared_roller_whose_joint_says_otherwise_is_not_tested() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    assert!(proof
        .bench
        .rollers
        .iter()
        .any(|r| r.id == "Upper roller" && r.follows.is_some()));
    test(&mut proof, cad(&dir, &a, &s));
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert!(
        l.ready && l.along == ["Shaft with Front roller"],
        "{}",
        cut::text(&l)
    );
    for change in 0..5 {
        let mut s2 = s.clone();
        let j = joint(&mut s2, if change == 4 { "Shaft" } else { "Upper roller" });
        match change {
            0 => (j.motor, j.ratio) = (Some("kraken-x60".into()), Some(12.)),
            1 => j.ratio = Some(3.2),
            2 => (j.motor, j.motors, j.ratio) = (None, None, None),
            3 => j.motors = Some(4),
            _ => j.ratio = Some(9.),
        }
        let c2 = cad(&dir, &a, &s2);
        let l = list(c2, std::slice::from_ref(&proof));
        if change != 4 {
            // The sketch the CAD gives is the same as before: only the joint changed.
            let again = from_cad::made(
                &dir,
                &a,
                &s2,
                &proof.origin.as_ref().unwrap().parts,
                &proof.bench.piece,
            )
            .unwrap();
            assert_eq!(
                serde_json::to_value(&again.bench).unwrap(),
                serde_json::to_value(&proof.origin.as_ref().unwrap().drawn).unwrap()
            );
            // And it says so where the joint states another motor or ratio than the belt gives.
            let unused = |notes: &[String]| {
                (notes.iter()).any(|n| {
                    n.starts_with("Upper roller is geared to Front roller in the CAD")
                        && n.contains("which the bench does not use")
                })
            };
            assert!(!unused(&proof.origin.as_ref().unwrap().notes));
            assert_eq!(unused(&again.notes), change < 2, "{:?}", again.notes);
            let stale = find(&l.mechanisms[0].items, "The test on file is out of date");
            assert!(
                stale.lines[0].contains("A joint of this mechanism was changed in step 2"),
                "{:?}",
                stale.lines
            );
        }
        assert!(!l.ready, "change {change}");
        // Tested again as it is now.
        let mut p2 = proof.clone();
        test(&mut p2, c2);
        let l = list(c2, std::slice::from_ref(&p2));
        match change {
            // No motor on the joint, and the CAD belts it to one: it neither turns freely nor
            // ran as the setup states.
            2 => {
                assert!(l.idlers.is_empty(), "{:?}", l.idlers);
                assert_eq!(l.untested, ["Upper roller (intake roller)"]);
                assert!(!l.ready, "{}", cut::text(&l));
            }
            // The motor shaft says 9:1 where the belt gives 1:1 to the motor: it does not go along.
            4 => {
                assert!(l.along.is_empty());
                assert_eq!(l.untested, ["Shaft (intake roller)"]);
                assert!(!l.ready);
            }
            _ => {
                assert_eq!(
                    l.untested,
                    ["Upper roller (intake roller)"],
                    "change {change}"
                );
                let said = find(
                    &l.mechanisms[0].items,
                    "In the sketch, but not counted as tested",
                );
                assert!(said.lines[0].starts_with("Upper roller: the bench ran it with 1 × neo at 3.000 : 1, and the setup says"), "{:?}", said.lines);
                assert!(!l.ready);
            }
        }
    }
}

/// A roller with no motor holds nothing back only when it really turns freely: nothing in the CAD
/// gears it to a motor, and the bench let it turn freely as well. A pass that needed a guessed
/// drive on it is not this robot's.
#[test]
fn a_roller_without_a_motor_is_an_idler_only_when_nothing_turned_it() {
    let tmp = tempfile::tempdir().unwrap();
    // A third roller above the way in, on nothing but its own axle.
    let (dir, a, mut s) = with(tmp.path(), "Idler robot", |c| {
        let at = [0.24, 0., 0.39];
        let w = c.drum("Bot/Extra/Guide roller", at, 0.03, 0.3, 0.3);
        c.mate("Guide roller", MateKind::Revolute, w, 0, at, Y);
    });
    let j = joint(&mut s, "Guide roller");
    j.role = frc_sim::cad::JointRole::Feeder;
    assert!(j.motor.is_none() && j.ratio.is_none(), "{j:?}");
    let (proof, notes) = picked(&dir, &a, &s, &["Guide roller"]);
    let guide = (proof.bench.rollers.iter())
        .find(|r| r.id == "Guide roller")
        .unwrap();
    assert!(
        guide.drive.is_none() && guide.follows.is_none(),
        "{guide:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("No motor is set for Guide roller, so it turns freely here.")),
        "{notes:?}"
    );
    assert!(proof.report.as_ref().unwrap().success >= sweep::FEEDS);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.idlers, ["Guide roller"]);
    assert!(l.untested.is_empty() && l.ready, "{}", cut::text(&l));
    let said = find(
        &l.mechanisms[0].items,
        "In the sketch, but not counted as tested",
    );
    assert_eq!(
        said.lines,
        ["Guide roller: the setup gives it no motor, so it turned freely on the bench."]
    );

    // A shooter wheel without a motor is a setup that is not finished, and what has stops or
    // slides is no idler roller.
    type Edit = fn(&mut frc_sim::cad::Joint);
    let edits: [Edit; 3] = [
        |j| j.role = frc_sim::cad::JointRole::ShooterWheel,
        |j| j.limits = Some([-1., 1.]),
        |j| j.kind = frc_sim::cad::JointKind::Slider,
    ];
    for (n, edit) in edits.into_iter().enumerate() {
        let mut other = s.clone();
        edit(joint(&mut other, "Guide roller"));
        let l = list(cad(&dir, &a, &other), std::slice::from_ref(&proof));
        assert!(l.idlers.is_empty(), "case {n}: {:?}", l.idlers);
        assert!(
            (l.untested.iter()).any(|u| u.starts_with("Guide roller (")),
            "case {n}: {:?}",
            l.untested
        );
        assert!(!l.ready, "case {n}");
    }

    // The same with the upper roller, which the CAD belts to the motor: it does not turn freely.
    joint(&mut s, "Upper roller").motor = None;
    let (proof, _) = picked(&dir, &a, &s, &["Guide roller"]);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert_eq!(l.untested, ["Upper roller (intake roller)"]);
    assert_eq!(l.idlers, ["Guide roller"]);
    assert!(!l.ready);
    let why = find(&l.items, "Not tested on this revision: Upper roller");
    assert!(
        why.lines
            .iter()
            .any(|x| x.starts_with("Upper roller: the CAD gears it to a motor")),
        "{:?}",
        why.lines
    );
}

/// Nothing guessed counts: a motor without a ratio, a roller without a joint, a setup without joints.
#[test]
fn a_guessed_ratio_or_a_roller_without_a_joint_is_not_tested() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    // A motor on each roller and no ratio on either.
    let mut s2 = s.clone();
    for name in ["Front roller", "Upper roller"] {
        joint(&mut s2, name).ratio = None;
    }
    let mut proof = intake(&dir, &a, &s2);
    for r in &mut proof.bench.rollers {
        if let Some(d) = &mut r.drive {
            d.volts = 12f32.copysign(d.volts);
        }
    }
    test(&mut proof, cad(&dir, &a, &s2));
    let l = list(cad(&dir, &a, &s2), std::slice::from_ref(&proof));
    assert!(proof.report.as_ref().unwrap().success >= sweep::FEEDS);
    let open = find(
        &l.mechanisms[0].items,
        "The test passed, but it drove no joint of the setup",
    );
    assert_eq!(open.state, State::Open);
    let said = find(
        &l.mechanisms[0].items,
        "In the sketch, but not counted as tested",
    );
    assert!(
        said.lines[0].contains("the setup gives it no gear ratio, so the bench guessed one"),
        "{:?}",
        said.lines
    );
    assert!(!l.ready && l.tested.is_empty());
    // The upper roller's joint deleted, and then every joint: rollers without a joint.
    for all in [false, true] {
        let mut s3 = s.clone();
        s3.joints.retain(|j| !all && j.name != "Upper roller");
        links::check(&a, &s3).unwrap();
        let mut proof = intake(&dir, &a, &s3);
        test(&mut proof, cad(&dir, &a, &s3));
        let l = list(cad(&dir, &a, &s3), std::slice::from_ref(&proof));
        let open = find(&l.mechanisms[0].items, "No joint in the setup for");
        assert_eq!(open.state, State::Open);
        assert!(open.title.contains("Upper roller"), "{}", open.title);
        assert!(!l.ready && l.tested.is_empty(), "{}", cut::text(&l));
        assert_eq!(cut::text(&l).lines().nth(1), Some("NOT READY TO CUT."));
    }
}

/// Wheels, the forks they steer on and the shafts geared to them are the drive, which the bench
/// does not test. They do not keep a robot from being ready, and the list says so.
#[test]
fn the_drive_and_its_steering_are_not_bench_mechanisms() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a, mut s) = with(tmp.path(), "Swerve robot", |c| {
        let at = [0.2, 0.2, 0.05];
        let fork = c.brick("Bot/Module/Fork", [0.2, 0.2, 0.12], [0.06, 0.06, 0.04], 0.3);
        c.mate(
            "Azimuth",
            MateKind::Revolute,
            fork,
            0,
            [0.2, 0.2, 0.12],
            [0., 0., 1.],
        );
        let wheel = c.drum("Bot/Module/Module wheel", at, 0.05, 0.03, 0.2);
        c.mate("Module wheel", MateKind::Revolute, wheel, fork, at, Y);
        let pulley = c.drum("Bot/Module/Drive pulley", [0.2, 0.2, 0.2], 0.01, 0.01, 0.05);
        let shaft = c.mate(
            "Drive shaft",
            MateKind::Revolute,
            pulley,
            0,
            [0.2, 0.2, 0.2],
            Y,
        );
        let wheel_mate = mate_named(c, "Module wheel");
        c.relations.push(frc_sim::cad::Relation {
            name: "Drive belt".into(),
            kind: frc_sim::cad::RelationKind::Belt,
            a: wheel_mate,
            b: shaft,
            ratio: 6.,
        });
    });
    joint(&mut s, "Module wheel").role = frc_sim::cad::JointRole::DriveWheel;
    joint(&mut s, "Azimuth").role = frc_sim::cad::JointRole::Other;
    joint(&mut s, "Drive shaft").role = frc_sim::cad::JointRole::Other;
    links::check(&a, &s).unwrap();
    let az = s.joints.iter().find(|j| j.name == "Azimuth").unwrap().group;
    assert_eq!(
        s.joints
            .iter()
            .find(|j| j.name == "Module wheel")
            .unwrap()
            .parent,
        Some(az),
        "the wheel rides on the fork"
    );
    let (proof, _) = picked(&dir, &a, &s, &[]);
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    for name in ["Module wheel", "Azimuth", "Drive shaft"] {
        assert!(l.drive.iter().any(|d| d == name), "{name} in {:?}", l.drive);
    }
    assert!(l.untested.is_empty(), "{:?}", l.untested);
    assert!(l.ready, "{}", cut::text(&l));
    assert_eq!(
        find(&l.items, "The bench does not test the drive").state,
        State::Note
    );
    // Only a moving part with no other role is taken for the drive. An arm that carries a wheel
    // and an intake shaft belted to one are what the setup says they are, and not tested.
    joint(&mut s, "Azimuth").role = frc_sim::cad::JointRole::Arm;
    let shaft = joint(&mut s, "Drive shaft");
    (shaft.role, shaft.motor, shaft.ratio) = (
        frc_sim::cad::JointRole::IntakeRoller,
        Some("neo".into()),
        Some(3.),
    );
    let l = list(cad(&dir, &a, &s), std::slice::from_ref(&proof));
    assert!(l.drive.iter().any(|d| d == "Module wheel"));
    assert!(
        !(l.drive.iter()).any(|d| d == "Azimuth" || d == "Drive shaft"),
        "{:?}",
        l.drive
    );
    assert!(
        l.untested.contains(&"Azimuth (arm)".to_string())
            && l.untested.iter().any(|u| u.starts_with("Drive shaft"))
            && !l.ready,
        "{}",
        cut::text(&l)
    );
}

/// A mechanism file from before the parts beside it were recorded cannot be called ready.
#[test]
fn a_mechanism_saved_without_its_surroundings_is_not_ready() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let made = intake(&dir, &a, &s);
    // As f79011e wrote it: no `seen`, no stamp.
    let mut v = serde_json::to_value(&made).unwrap();
    v["origin"].as_object_mut().unwrap().remove("seen");
    let mut old: Proof = serde_json::from_value(v).unwrap();
    old.report = Some(tested(&old.bench));
    assert!(old.origin.as_ref().unwrap().seen.is_none() && old.stamp.is_none());
    let mut next = robot("Test robot rev B");
    let guard = next.brick("Bot/Guard bar", [0.5, 0., 0.25], [0.02, 0.4, 0.02], 0.2);
    next.fasten(guard, 0);
    let (dir_b, b) = next.write(tmp.path());
    let (s_b, carried) = revise::carry(&a, &s, &b);
    let cb = cad(&dir_b, &b, &s_b);
    let f = cut::follow(&old, &carried, cb).unwrap();
    assert!(f.unchanged);
    let mut on_b = f.proof;
    test(&mut on_b, cb);
    let l = list(cb, std::slice::from_ref(&on_b));
    let open = find(
        &l.mechanisms[0].items,
        "Saved before the parts beside a mechanism were recorded",
    );
    assert_eq!(open.state, State::Open);
    assert!(!l.ready && l.tested.is_empty());
}

/// Moving the goal line or the start of the pieces so that a piece counts without meeting the
/// mechanism does not make it tested: the trials show that nothing pressed into the roller.
#[test]
fn a_pass_in_which_no_piece_met_the_roller_does_not_count() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let c = cad(&dir, &a, &s);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, c);
    assert!(list(c, std::slice::from_ref(&proof)).ready);
    let drawn = proof.clone();
    // The goal line 3 cm from where pieces start, with the rollers hardly turning.
    for r in &mut proof.bench.rollers {
        if let Some(d) = &mut r.drive {
            d.volts = 0.6f32.copysign(d.volts);
        }
    }
    let x = proof.bench.feed.at[0] - 0.03;
    proof.bench.goal.from = [x, 0.];
    proof.bench.goal.to = [x, 0.5];
    frc_sim::bench::solve::check(&proof.bench).unwrap();
    test(&mut proof, c);
    assert_eq!(proof.report.as_ref().unwrap().fed, 20);
    let l = list(c, std::slice::from_ref(&proof));
    let open = find(
        &l.mechanisms[0].items,
        "Where pieces start, how they arrive or the goal line was changed",
    );
    assert_eq!(open.state, State::Open);
    assert!(!l.ready && l.tested.is_empty());
    assert_eq!(cut::text(&l).lines().nth(1), Some("NOT READY TO CUT."));
    // The checker's start, past the front roller and heading for the upper one, which passes
    // with nothing in the front roller. Then only the place, by 3 cm, and only the speed.
    let ([x, y], [u, v]) = (drawn.bench.feed.at, drawn.bench.feed.velocity);
    for (at, velocity) in [
        ([0.5, 0.22], [-1.5, 0.5]),
        ([x, y + 0.03], [u, v]),
        ([x, y], [u - 0.3, v]),
    ] {
        let mut past = drawn.clone();
        (past.bench.feed.at, past.bench.feed.velocity) = (at, velocity);
        if at == [0.5, 0.22] {
            // It is a tight place: only without a spread along the path does a piece fit.
            past.bench.feed.along = 0.;
        }
        frc_sim::bench::solve::check(&past.bench).unwrap();
        test(&mut past, c);
        if at == [0.5, 0.22] {
            let r = past.report.as_ref().unwrap();
            assert!(r.success >= sweep::FEEDS);
            let front = r.loads.iter().find(|l| l.id == "Front roller").unwrap();
            assert_eq!(front.tread, 0.);
        }
        let l = list(c, std::slice::from_ref(&past));
        let open = find(
            &l.mechanisms[0].items,
            "Where pieces start, how they arrive or the goal line was changed",
        );
        assert_eq!(open.state, State::Open);
        assert!(!l.ready && l.tested.is_empty(), "{}", cut::text(&l));
    }
    // A roller that is not powered in the test is not tested either.
    let mut off = drawn.clone();
    for r in &mut off.bench.rollers {
        if let Some(d) = &mut r.drive {
            d.volts = 0.;
        }
    }
    off.report = drawn.report.clone();
    off.stamp = Some(cut::stamp(&off.bench, off.origin.as_ref(), Some(c), 10));
    let l = list(c, std::slice::from_ref(&off));
    assert!(!l.ready && l.tested.is_empty(), "{}", cut::text(&l));
}

/// The piece: its size and weight decide whether it is the game's. Grip is the team's to measure.
#[test]
fn a_piece_changed_on_the_bench_is_said_and_counts_by_what_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let c = cad(&dir, &a, &s);
    let mut proof = intake(&dir, &a, &s);
    let game = [proof.bench.piece.clone()];
    let with = |p: &Proof, game: Option<&[frc_sim::bench::BenchPiece]>| {
        cut::checklist(
            c,
            std::slice::from_ref(p),
            &Context {
                game,
                ..Context::default()
            },
        )
    };
    // Grip measured by the team: still the game's piece, and the change is said.
    proof.bench.piece.friction += 0.05;
    test(&mut proof, c);
    let l = with(&proof, Some(&game));
    assert!(l.ready, "{}", cut::text(&l));
    assert_eq!(
        find(&l.mechanisms[0].items, "The grip or squash force of").state,
        State::Note
    );
    // The same object under the bench library's own name counts too.
    let mut named = game[0].clone();
    named.name = "ball (some-season)".into();
    assert!(with(&proof, Some(&[named])).ready);
    // A smaller piece under the same name: said without a game, refused with one.
    proof.bench.piece.radius *= 0.89;
    test(&mut proof, c);
    let l = with(&proof, None);
    let said = find(&l.mechanisms[0].items, "The piece was changed on the bench");
    assert_eq!(said.state, State::Note);
    assert!(said.lines[0].contains("when the sketch was made from the CAD"));
    let l = with(&proof, Some(&game));
    assert_eq!(
        find(
            &l.mechanisms[0].items,
            "which is not the size, shape and weight"
        )
        .state,
        State::Open
    );
    assert!(!l.ready);
}

/// A setup that names a group which is not there is an unfinished setup, not a crash.
#[test]
fn a_setup_with_a_missing_group_is_said_not_panicked_on() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let mut s = links::suggest(&a);
    s.joints
        .iter_mut()
        .find(|j| j.name == "Upper roller")
        .unwrap()
        .group = 99;
    let error = format!("{:#}", links::check(&a, &s).unwrap_err());
    let l = cut::checklist(
        cad(&dir, &a, &s),
        &[],
        &Context {
            setup_error: Some(&error),
            ..Context::default()
        },
    );
    assert_eq!(
        find(&l.items, "The setup is not finished").state,
        State::Open
    );
    assert!(!l.ready);
}

/// A gearing change made in CAD is taken, not put back, when the user never changed the gearing
/// on the bench. A pivot the user added stays when the CAD is revised to match the sketch.
#[test]
fn following_takes_what_the_cad_changed_and_keeps_what_the_user_added() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let mut proof = intake(&dir, &a, &s);
    test(&mut proof, cad(&dir, &a, &s));
    let follows = |b: &Bench| {
        b.rollers
            .iter()
            .find(|r| r.id == "Upper roller")
            .unwrap()
            .follows
            .clone()
            .unwrap()
    };
    assert_eq!(follows(&proof.bench).1.abs(), 1.);
    // The upper roller's belt is 6:1 instead of 3:1.
    let mut geared = robot("Test robot rev Bgear");
    geared.relations[1].ratio = 6.;
    let (dir_b, b) = geared.write(tmp.path());
    let (s_b, carried) = revise::carry(&a, &s, &b);
    let f = cut::follow(&proof, &carried, cad(&dir_b, &b, &s_b)).unwrap();
    assert!(!f.unchanged);
    assert!(
        f.notes
            .iter()
            .any(|n| n.contains("geared to Front roller at 0.5 turns per turn")),
        "{:?}",
        f.notes
    );
    assert_eq!(follows(&f.proof.bench).1.abs(), 0.5);
    let mut on_b = f.proof;
    test(&mut on_b, cad(&dir_b, &b, &s_b));
    let l = list(cad(&dir_b, &b, &s_b), std::slice::from_ref(&on_b));
    assert!(
        !has(&l.mechanisms[0].items, "to make in CAD"),
        "{}",
        cut::text(&l)
    );
    // Gearing the user did set on the bench stays, and is said.
    let mut mine = proof.clone();
    mine.bench
        .rollers
        .iter_mut()
        .find(|r| r.id == "Upper roller")
        .unwrap()
        .follows = Some(("Front roller".into(), 2.));
    let f = cut::follow(&mine, &carried, cad(&dir_b, &b, &s_b)).unwrap();
    assert_eq!(follows(&f.proof.bench).1, 2.);
    assert!(
        f.notes.iter().any(|n| n
            .starts_with("The motor or gearing you set on the bench was kept for Upper roller")),
        "{:?}",
        f.notes
    );

    // A motor the user set on the bench stays too, and a tread they changed. A tread they left as
    // the old CAD gave it is the new CAD's.
    let mut mine = proof.clone();
    let front = mine
        .bench
        .rollers
        .iter_mut()
        .find(|r| r.id == "Front roller")
        .unwrap();
    front.drive.as_mut().unwrap().motor = "kraken-x60".into();
    front.tread.friction += 0.25;
    let f = cut::follow(&mine, &carried, cad(&dir_b, &b, &s_b)).unwrap();
    let got = f
        .proof
        .bench
        .rollers
        .iter()
        .find(|r| r.id == "Front roller")
        .unwrap()
        .clone();
    assert_eq!(got.drive.as_ref().unwrap().motor, "kraken-x60");
    assert_eq!(got.tread.friction, front_friction(&mine.bench));
    // The old CAD gave another tread than this revision does, and the user never touched it.
    let mut old = proof.clone();
    let was = front_friction(&old.bench);
    for b in [&mut old.bench, &mut old.origin.as_mut().unwrap().drawn] {
        b.rollers
            .iter_mut()
            .find(|r| r.id == "Front roller")
            .unwrap()
            .tread
            .friction = was + 0.4;
    }
    let f = cut::follow(&old, &carried, cad(&dir_b, &b, &s_b)).unwrap();
    assert_eq!(
        front_friction(&f.proof.bench),
        was,
        "the tread is the new CAD's"
    );

    // The roller 6 mm up on the bench, with a pivot. The CAD is then drawn that way.
    let mut swung = proof.clone();
    let upper = swung
        .bench
        .rollers
        .iter_mut()
        .find(|r| r.id == "Upper roller")
        .unwrap();
    upper.center[1] += 0.006;
    upper.on = Some("arm".into());
    let at = [upper.center[0] - 0.15, upper.center[1] + 0.05];
    swung.bench.pivots.push(Pivot {
        id: "arm".into(),
        at,
        limits: [-0.05, 0.2],
        inertia: 0.02,
        gravity: 0.,
        spring: 20.,
        preload: 2.,
        damping: 0.2,
    });
    let (dir_m, m) = robot_at("Test robot rev Bmove", [0.48, 0., 0.341]).write(tmp.path());
    let (s_m, carried_m) = revise::carry(&a, &s, &m);
    let f = cut::follow(&swung, &carried_m, cad(&dir_m, &m, &s_m)).unwrap();
    assert!(f.unchanged, "{:?}", f.notes);
    assert_eq!(f.proof.bench.pivots.len(), 1);
    assert!(
        f.notes.iter().any(|n| n.contains("drawn like the sketch")),
        "{:?}",
        f.notes
    );

    // Two revisions back: the answer says to go through the one between.
    let (dir_c, c3) = robot_at("Test robot rev C", [0.48, 0., 0.35]).write(tmp.path());
    let (s_c, carried_c) = revise::carry(&m, &s_m, &c3);
    let no = format!(
        "{:#}",
        cut::follow(&proof, &carried_c, cad(&dir_c, &c3, &s_c)).unwrap_err()
    );
    assert!(
        no.contains("more than one revision back") && no.contains("each revision in between"),
        "{no}"
    );
}

fn front_friction(b: &Bench) -> f32 {
    b.rollers
        .iter()
        .find(|r| r.id == "Front roller")
        .unwrap()
        .tread
        .friction
}
/// A sweep that found an edge is not wiped out by a narrower one that stays clear of it.
#[test]
fn a_narrower_sweep_does_not_replace_one_that_found_an_edge() {
    use Verdict::*;
    let volts = Sweep {
        part: "Front roller".into(),
        knob: Knob::Volts,
        values: vec![],
    };
    let wide = sweep::judge(
        volts.clone(),
        8.,
        10,
        vec![
            point(4., Stalls),
            point(6., Stalls),
            point(8., Feeds),
            point(12., Feeds),
        ],
    );
    let narrow = sweep::judge(
        volts.clone(),
        8.,
        10,
        vec![point(8., Feeds), point(10., Feeds), point(12., Feeds)],
    );
    let mut on_file = vec![wide.clone()];
    cut::keep_sweep(&mut on_file, narrow.clone());
    assert_eq!(on_file.len(), 2);
    // One that covers what the first tried takes its place, and so does one of another knob only its own.
    let wider = sweep::judge(
        volts.clone(),
        8.,
        10,
        vec![point(2., Stalls), point(8., Feeds), point(12., Feeds)],
    );
    cut::keep_sweep(&mut on_file, wider);
    assert_eq!(on_file.len(), 1);
    assert_eq!(on_file[0].points[0].value, 2.);
    // A sweep of another sketch is out of date anyway: a new one of the same setting replaces it,
    // however narrow.
    let stamp = |sketch: &str| cut::Stamp {
        sketch: sketch.into(),
        piece: "ball".into(),
        tries: 10,
        cad: None,
        drawn: None,
        near: None,
        joints: None,
    };
    on_file[0].stamp = Some(stamp("before the edit"));
    let mut narrow = narrow;
    narrow.stamp = Some(stamp("after the edit"));
    cut::keep_sweep(&mut on_file, narrow);
    assert_eq!(on_file.len(), 1);
    assert_eq!(on_file[0].points[0].value, 8.);
}
