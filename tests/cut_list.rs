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
        stale.lines[0].contains("another revision"),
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
    // A mechanism of some other robot is said to be that, and blocks too.
    let (dir_x, x) = robot_at("Another robot", [0.5, 0., 0.4]).write(tmp.path());
    let sx = links::suggest(&x);
    let other = intake(&dir_x, &x, &sx);
    let l = list(cc, &[other]);
    assert_eq!(find(&l.items, "Made from another robot").state, State::Open);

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
        let wrong = find(&l.mechanisms[0].items, "is not a piece of the open game");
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
        assert_eq!(l.ready, i.state == State::Done);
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
    // Shown: it feeds everywhere, the sketch among the values.
    let (st, title) = state(8., 10, all(&[4., 8., 12.]));
    assert_eq!(
        (st, title.starts_with("Margin shown")),
        (State::Done, true),
        "{title}"
    );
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
