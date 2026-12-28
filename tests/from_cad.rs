//! A bench made from CAD has to feed a piece the way the mechanism was meant to.
#[path = "support/cad.rs"]
mod support;
use frc_sim::{
    bench::{from_cad, materials, solve, Bench, BenchPiece, Outcome},
    cad::{links, Assembly, JointRole, Setup},
};
use std::path::Path;
use support::{robot, Cad, Y};

fn piece(id: &str) -> BenchPiece {
    let p = materials::pieces().iter().find(|p| p.id == id).unwrap();
    p.piece.clone()
}
fn named(a: &Assembly, words: &[&str]) -> Vec<u32> {
    a.parts
        .iter()
        .filter(|p| {
            let path = p.path.join("/");
            words.iter().any(|w| path.contains(w))
        })
        .map(|p| p.id)
        .collect()
}
fn made(dir: &Path, a: &Assembly, s: &Setup, words: &[&str], id: &str) -> (Bench, Vec<String>) {
    from_cad::bench(dir, a, s, &named(a, words), &piece(id)).unwrap()
}
/// Runs to the end and says how many pieces got through.
fn passed(b: &Bench) -> (usize, usize) {
    let mut run = solve::Run::new(b, 1).unwrap();
    while !run.done() {
        run.step();
    }
    let t = run.trial();
    (
        t.pieces
            .iter()
            .filter(|p| p.outcome == Outcome::Fed)
            .count(),
        t.pieces.len(),
    )
}

#[test]
fn an_intake_from_cad_picks_a_piece_off_the_floor() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let (b, notes) = made(&dir, &a, &s, &["/Intake/"], "2026-fuel");
    solve::check(&b).unwrap();
    assert_eq!(b.rollers.len(), 2);
    assert!((b.width - 0.5).abs() < 0.002, "{}", b.width);
    assert!(b.floor.is_some());
    for r in &b.rollers {
        assert!((r.radius - 0.03).abs() < 0.001);
        // One motor drives both, three turns to one, and both pull inward.
        match (&r.drive, &r.follows) {
            (Some(d), None) => {
                assert_eq!((d.motor.as_str(), d.ratio), ("neo", 3.));
                assert!(d.volts < 0.);
            }
            (None, Some((_, ratio))) => assert!((ratio - 1.).abs() < 1e-3),
            _ => panic!("{} has no drive", r.id),
        }
    }
    assert!(b.walls.iter().any(|w| w.id == "Bumper"));
    assert!(b.walls.iter().any(|w| w.id == "Shelf" && w.closed));
    assert!(!b.walls.iter().any(|w| w.id.starts_with("Side plate")));
    assert!(notes.iter().any(|n| n.contains("how soft")));
    assert!(notes.iter().all(|n| !n.contains('\u{2014}')));
    let (through, all) = passed(&b);
    assert_eq!((through, all), (2, 2), "{notes:#?}");
}

#[test]
fn an_upright_feeder_without_a_robot_carries_pieces_up() {
    let tmp = tempfile::tempdir().unwrap();
    let mut c = Cad::new("Feeder");
    let plate = c.brick(
        "Feeder/Side plate left",
        [0., 0.153, 0.5],
        [0.4, 0.006, 0.8],
        0.5,
    );
    let right = c.brick(
        "Feeder/Side plate right",
        [0., -0.153, 0.5],
        [0.4, 0.006, 0.8],
        0.5,
    );
    let back = c.brick(
        "Feeder/Back plate",
        [0.075, 0., 0.5],
        [0.006, 0.29, 0.8],
        0.5,
    );
    c.fasten(right, plate);
    c.fasten(back, plate);
    let ends = [[-0.1, 0., 0.25], [-0.1, 0., 0.75]];
    let belt = c.run("Feeder/Conveyor belt", ends, 0.025, 0.28, 0.3);
    c.fasten(belt, plate);
    for (name, at) in [("Lower pulley", ends[0]), ("Upper pulley", ends[1])] {
        let p = c.drum(&format!("Feeder/{name}"), at, 0.022, 0.28, 0.2);
        c.mate(name, frc_sim::cad::MateKind::Revolute, p, plate, at, Y);
    }
    let (dir, a) = c.write(tmp.path());
    let s = links::suggest(&a);
    let (b, notes) = made(&dir, &a, &s, &["Feeder"], "2026-fuel");
    solve::check(&b).unwrap();
    assert_eq!((b.belts.len(), b.rollers.len()), (1, 0), "{notes:#?}");
    let belt = &b.belts[0];
    let rise = (belt.to[1] - belt.from[1]).abs();
    assert!((rise - 0.5).abs() < 0.005 && (belt.radius - 0.025).abs() < 0.001);
    assert!(b.goal.from[1] > 0.7 && b.goal.to[1] > 0.7, "{:?}", b.goal);
    assert!(notes.iter().any(|n| n.contains("No motor is set")));
    // Nothing takes the first piece at the top, so it may fall back onto the second.
    assert!(passed(&b).0 >= 1, "{notes:#?}");
}

#[test]
fn a_piece_thrown_at_an_intake_above_the_floor_reaches_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut c = Cad::new("Raised intake");
    let ramp = c.brick("Intake/Ramp", [0.37, 0., 0.623], [0.2, 0.5, 0.006], 0.5);
    // Both rollers carry the same joint name, as two copies of one subassembly do.
    for (path, at) in [
        ("Intake/Front roller", [0.46, 0., 0.785]),
        ("Intake/Rear roller", [0.33, 0., 0.785]),
    ] {
        let r = c.drum(path, at, 0.025, 0.48, 0.3);
        c.mate("Roller", frc_sim::cad::MateKind::Revolute, r, ramp, at, Y);
    }
    let post = c.brick("Post", [0., 0.4, 0.3], [0.03, 0.03, 0.6], 1.);
    c.fasten(post, ramp);
    let (dir, a) = c.write(tmp.path());
    let s = links::suggest(&a);
    let (b, notes) = made(&dir, &a, &s, &["Intake/"], "2026-fuel");
    assert!(b.floor.is_none() && b.rollers.len() == 2, "{notes:#?}");
    let mut run = solve::Run::new(&b, 1).unwrap();
    while !run.done() {
        run.step();
    }
    let ends: Vec<Outcome> = run.trial().pieces.iter().map(|p| p.outcome).collect();
    assert!(ends.contains(&Outcome::Fed), "{ends:?} {:?}", b.feed);
    assert!(!ends.contains(&Outcome::Missed), "{ends:?}");
    // Every guess names the roller the sketch shows.
    for r in &b.rollers {
        let says = format!("how soft {} is.", r.id);
        assert!(notes.iter().any(|n| n.contains(&says)), "{notes:#?}");
    }
}

#[test]
fn a_mechanism_that_cannot_work_comes_back_with_what_to_fix() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let mut s = links::suggest(&a);
    // A boulder is too big for the gap under the front roller.
    let (_, notes) = made(&dir, &a, &s, &["/Intake/"], "2016-boulder");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("does not seem to fit past")),
        "{notes:#?}"
    );
    // Plates alone have nothing that moves a piece.
    let (b, _) = made(&dir, &a, &s, &["Side plate"], "2026-fuel");
    assert!(b.rollers.is_empty());
    // Drive wheels never join in.
    let (b, notes) = made(&dir, &a, &s, &["/Intake/", "/Drive/"], "2026-fuel");
    assert_eq!(b.rollers.len(), 2);
    assert!(notes
        .iter()
        .any(|n| n.contains("Drive wheels are left out")));
    // A joint that holds still is said to.
    let k = s
        .joints
        .iter()
        .position(|j| j.name.contains("Upper"))
        .unwrap();
    s.joints[k].role = JointRole::Arm;
    let (_, notes) = made(&dir, &a, &s, &["/Intake/"], "2026-fuel");
    assert!(notes.iter().any(|n| n.contains("Held still where drawn")));

    let no = |p: &[u32]| {
        from_cad::bench(&dir, &a, &s, p, &piece("2026-fuel"))
            .unwrap_err()
            .to_string()
    };
    assert!(no(&[]).starts_with("E_BENCH_CAD choose the parts"));
    assert!(no(&[9999]).starts_with("E_BENCH_CAD a chosen part"));
}

#[test]
fn the_same_parts_always_make_the_same_bench() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    let one = made(&dir, &a, &s, &["/Intake/"], "2026-fuel");
    let mut parts = named(&a, &["/Intake/"]);
    parts.reverse();
    let two = from_cad::bench(&dir, &a, &s, &parts, &piece("2026-fuel")).unwrap();
    let text = |x: &(Bench, Vec<String>)| serde_json::to_string(x).unwrap();
    assert_eq!(text(&one), text(&two));
}

#[test]
fn rollers_that_run_front_to_back_turn_the_view() {
    let tmp = tempfile::tempdir().unwrap();
    // The same intake on a robot whose front the user set to its side.
    let (dir, a) = robot("Test robot").write(tmp.path());
    let mut s = links::suggest(&a);
    s.front = frc_sim::cad::Axis::YPlus;
    let (b, notes) = made(&dir, &a, &s, &["/Intake/"], "2026-fuel");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("right side is on the right")),
        "{notes:#?}"
    );
    assert_eq!(b.rollers.len(), 2);
    assert!(b.walls.iter().any(|w| w.id == "Bumper"));
    assert_eq!(passed(&b), (2, 2));
}

#[test]
fn a_motor_on_a_shaft_drives_what_it_is_geared_to() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let mut s = links::suggest(&a);
    for j in &mut s.joints {
        if j.name == "Shaft" {
            (j.motor, j.motors, j.ratio) = (Some("kraken-x60".into()), Some(2), Some(1.));
        } else {
            (j.motor, j.motors, j.ratio) = (None, None, None);
        }
    }
    let (b, notes) = made(&dir, &a, &s, &["/Intake/"], "2026-fuel");
    let d = b.rollers.iter().find_map(|r| r.drive.as_ref()).unwrap();
    assert_eq!((d.motor.as_str(), d.count, d.ratio), ("kraken-x60", 2, 3.));
    assert!(
        !notes.iter().any(|n| n.contains("No motor is set")),
        "{notes:#?}"
    );
}

#[test]
fn every_kind_of_piece_starts_on_the_floor() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("Test robot").write(tmp.path());
    let s = links::suggest(&a);
    for p in materials::pieces() {
        let (b, notes) = made(&dir, &a, &s, &["/Intake/"], p.id.as_str());
        // Lying flat, some pieces are too low for these rollers.
        if b.floor.is_none() {
            assert!(!["2023-cone", "2022-cargo"].contains(&&*p.id));
            continue;
        }
        assert!(!notes[0].contains("the floor"), "{}: {}", p.id, notes[0]);
        let up = b.feed.at[1];
        if p.piece.shape.is_none() && p.piece.tube.is_none() {
            assert!((up - p.piece.radius - 0.001).abs() < 1e-5, "{}: {up}", p.id);
        }
        if p.id == "2023-cone" {
            assert!((up - 0.325 / 2. - 0.001).abs() < 1e-5, "{up}");
        }
    }
}

#[test]
fn a_piece_that_cannot_exist_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = robot("").write(tmp.path());
    let s = links::suggest(&a);
    let good = piece("2026-fuel");
    let make = |change: &dyn Fn(&mut BenchPiece)| {
        let mut p = good.clone();
        change(&mut p);
        from_cad::bench(&dir, &a, &s, &named(&a, &["/Intake/"]), &p)
    };
    for bad in [0., -1., 1e30, f32::INFINITY, f32::NAN] {
        let e = make(&|p| p.radius = bad).unwrap_err().to_string();
        assert!(e.starts_with("E_BENCH_CAD choose a piece"), "{bad}: {e}");
    }
    assert!(make(&|p| p.mass = f32::INFINITY).is_err());
    assert!(make(&|p| p.soft.max_squash = Some(f32::INFINITY)).is_err());
    assert_eq!(make(&|_| {}).unwrap().0.name, "mechanism");
}
