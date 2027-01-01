//! The whole path of a team that draws in SolidWorks, on a made-up robot with made-up part
//! numbers: out of the stand-in for the SolidWorks API, into the app with the team's own parts
//! catalog, a mechanism dialled in on the bench, the CAD changed, the revision imported with its
//! setup kept, the list for the cut, and the robot on the field of two different games.
//!
//! tests/workflow_robot.py draws the robot (two revisions). tools/solidworks/Tests builds the
//! same robot in the stand-in and runs the real exporter over it; what that wrote is in
//! tests/fixtures/workflow/{a,b}.json. This test joins the two. Like tests/robot_cad.rs it needs
//! the Python environment of `npm run cad`: without `--features reference` it is listed as
//! ignored, not passed.
use frc_sim::{
    bench::{
        cut::{self, Cad, Context, Origin, Proof, State},
        from_cad, materials, report,
        sweep::{self, Knob, Sweep, Verdict},
        Bench,
    },
    cad::{
        derive, import, links, revise, team, team::TeamCatalog, Assembly, JointRole, Setup,
        SourceKind,
    },
    model::Season,
    sim::{Game, Input},
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::AtomicBool, OnceLock},
};
use tempfile::TempDir;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
/// The drawn robot in both revisions, each as the file the exporter would hand over.
fn drawn() -> &'static TempDir {
    static ONCE: OnceLock<TempDir> = OnceLock::new();
    ONCE.get_or_init(|| {
        let python = root().join(if cfg!(windows) {
            "work/venv/Scripts/python.exe"
        } else {
            "work/venv/bin/python"
        });
        assert!(
            python.exists(),
            "NOT TESTED: {} is missing. Run npm run cad first.",
            python.display()
        );
        let dir = TempDir::new().unwrap();
        let out = Command::new(python)
            .arg(root().join("tests/workflow_robot.py"))
            .arg(dir.path())
            .current_dir(root().join("tests"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let fixtures = root().join("tests/fixtures/workflow");
        for revision in ["a", "b"] {
            // The stand-in was built from this very description. If the drawing changed, the
            // exporter's output is stale: run the generator and the exporter tests again.
            let spec = format!("{revision}.spec.json");
            assert_eq!(
                fs::read_to_string(dir.path().join(&spec))
                    .unwrap()
                    .replace("\r\n", "\n"),
                fs::read_to_string(fixtures.join(&spec))
                    .unwrap()
                    .replace("\r\n", "\n"),
                "tests/fixtures/workflow/{spec} is not what tests/workflow_robot.py draws now"
            );
            let file =
                fs::File::create(dir.path().join(format!("{revision}.fieldlab-robot"))).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("robot.json", options).unwrap();
            zip.write_all(&fs::read(fixtures.join(format!("{revision}.json"))).unwrap())
                .unwrap();
            zip.start_file("robot.step", options).unwrap();
            zip.write_all(&fs::read(dir.path().join(format!("{revision}.step"))).unwrap())
                .unwrap();
            zip.finish().unwrap();
        }
        dir
    })
}
fn go() -> AtomicBool {
    false.into()
}
fn season(name: &str) -> Season {
    frc_sim::package::load(&root().join(format!("seasons/{name}.json"))).unwrap()
}
fn joint<'a>(s: &'a Setup, name: &str) -> &'a frc_sim::cad::Joint {
    (s.joints.iter().find(|j| j.name == name)).unwrap_or_else(|| {
        panic!(
            "no joint {name:?} in {:?}",
            s.joints.iter().map(|j| &j.name).collect::<Vec<_>>()
        )
    })
}
/// The intake subassembly as a bench, with the piece of a game.
fn intake(dir: &Path, a: &Assembly, s: &Setup, game: &Season) -> Proof {
    let parts: Vec<u32> = (a.parts.iter())
        .filter(|p| p.path.iter().any(|x| x.starts_with("Intake")))
        .map(|p| p.id)
        .collect();
    let piece = materials::of_season(game).remove(0).piece;
    let (drawn, notes) = from_cad::bench(dir, a, s, &parts, &piece).unwrap();
    Proof {
        bench: drawn.clone(),
        origin: Some(Origin::new(a, s, parts, drawn, notes)),
        report: None,
        stamp: None,
        sweeps: vec![],
    }
}
/// Keeps a test with what it was run on, as the app and `bench run --record` do.
fn record(p: &mut Proof, c: Cad, r: report::Report) {
    p.stamp = Some(cut::stamp(&p.bench, p.origin.as_ref(), Some(c), r.trials));
    p.report = Some(r);
}
fn record_sweep(p: &mut Proof, c: Cad, mut w: sweep::Swept) {
    w.stamp = Some(cut::stamp(&p.bench, p.origin.as_ref(), Some(c), w.trials));
    p.sweeps
        .retain(|x| (x.sweep.part.as_str(), x.sweep.knob) != (w.sweep.part.as_str(), w.sweep.knob));
    p.sweeps.push(w);
}
fn tested(b: &Bench) -> report::Report {
    let seeds: Vec<u32> = (1..=10).collect();
    let r = report::run(b, &seeds, &go(), &|_| {}).unwrap();
    report::Report { runs: vec![], ..r }
}
fn swept(b: &Bench, part: &str, knob: Knob, values: Vec<f32>) -> sweep::Swept {
    let seeds: Vec<u32> = (1..=10).collect();
    let s = Sweep {
        part: part.into(),
        knob,
        values,
    };
    let out = sweep::run(b, &s, &seeds, &go(), &|_| {}).unwrap();
    for line in &out.says {
        println!("  {line}");
    }
    out
}
fn find<'a>(items: &'a [cut::Item], title: &str) -> &'a cut::Item {
    (items.iter().find(|i| i.title.contains(title)))
        .unwrap_or_else(|| panic!("no item {title:?} in {items:#?}"))
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_solidworks_team_goes_from_cad_to_the_field() {
    let files = drawn().path();
    let lib = tempfile::tempdir().unwrap();

    // ---- 1. Import, straight from what the exporter wrote.
    let a = import::import_bundle(&files.join("a.fieldlab-robot"), lib.path(), &go()).unwrap();
    let dir_a = lib.path().join(&a.id);
    assert_eq!(a.source.kind, SourceKind::SolidWorks);
    assert!(a
        .source
        .exporter
        .as_deref()
        .unwrap()
        .starts_with("fieldlab-solidworks"));
    assert!(
        a.mates.len() >= 14 && a.relations.len() == 8,
        "{} mates, {} ratios",
        a.mates.len(),
        a.relations.len()
    );
    // The team's own numbers came through its own property.
    let numbered = a
        .parts
        .iter()
        .filter(|p| {
            p.part_number
                .as_deref()
                .is_some_and(|n| n.starts_with("TM-"))
        })
        .count();
    assert_eq!(numbered, 21);
    assert!(
        a.notes
            .iter()
            .all(|n| !n.contains("matched no shape") && !n.contains("different place")),
        "{:?}",
        a.notes
    );

    // ---- 2. Every part mapped to real physics, with the team's catalog.
    let plain = links::suggest(&a);
    let (guess, guessed) = team::guessed(&a, &plain);
    println!("without the team catalog: {guess:.1} kg of {guessed} parts is a guess");
    assert!(guess > 8. && guessed >= 15);
    // What Fieldlab would hand the team to fill in: heaviest first, a line for each kind of part.
    let unknown = team::unknown(&a, &plain);
    assert!(unknown.len() >= 8 && unknown.windows(2).all(|w| w[0].guessed >= w[1].guessed));
    let catalog = TeamCatalog::read(
        &fs::read(files.join("team-parts.csv")).unwrap(),
        "team-parts",
    )
    .unwrap();
    let (mut setup, done) = team::suggest(&catalog, &a).unwrap();
    println!(
        "with it: {:.2} kg is a guess; {} parts follow {} rows",
        done.guessed_after, done.parts, done.rows
    );
    assert!(done.unclear.is_empty() && done.hollow.is_empty());
    assert_eq!(team::guessed(&a, &setup), (0., 0));
    assert!(team::unknown(&a, &setup).is_empty());
    // The drawn game piece is left out, by the catalog and by standing apart.
    let piece = a.parts.iter().find(|p| p.name == "Game Piece").unwrap().id;
    assert!(setup.parts.iter().any(|p| p.part == piece && p.ignored));
    // Joints are named after what moves, not after SolidWorks' mate numbers, and the team's
    // motors drive them at the ratios of the gear mates.
    let front = joint(&setup, "Intake Roller");
    assert_eq!(
        (front.role, front.motor.as_deref(), front.ratio),
        (JointRole::IntakeRoller, Some("neo"), Some(3.))
    );
    let wheel = joint(&setup, "Drive Wheel");
    assert_eq!(
        (wheel.role, wheel.motor.as_deref()),
        (JointRole::DriveWheel, Some("kraken-x60"))
    );
    assert!((wheel.ratio.unwrap() - 6.75).abs() < 1e-3);
    assert_eq!(
        joint(&setup, "Feeder Roller").motor.as_deref(),
        Some("neo-550")
    );
    let lift = joint(&setup, "Elevator Carriage");
    assert_eq!(lift.role, JointRole::Elevator);
    let travel = lift.limits.unwrap();
    assert!((travel[1] - travel[0] - 0.4).abs() < 1e-4, "{travel:?}");
    // ---- 3. The team's own setup on top: a name, a role and a weighed robot.
    let k = setup
        .joints
        .iter()
        .position(|j| j.name == "Intake Roller")
        .unwrap();
    setup.joints[k].name = "Front intake roller".into();
    let k = setup
        .joints
        .iter()
        .position(|j| j.name == "Feeder Roller")
        .unwrap();
    setup.joints[k].role = JointRole::Feeder;
    setup.joints[k].ratio = Some(2.);
    links::check(&a, &setup).unwrap();
    import::save_setup(&dir_a, &setup).unwrap();
    let derived = derive::derive(&dir_a, &a, &setup).unwrap();
    let mass = derived
        .findings
        .iter()
        .find(|f| f.field == "/profile/mass")
        .unwrap();
    assert_ne!(mass.basis, frc_sim::cad::Basis::Assumed, "{}", mass.from);

    // ---- 4. Dial in compression on the bench, with the piece of the game being played.
    let arena = season("arena");
    let mut proof = intake(&dir_a, &a, &setup, &arena);
    assert!(proof.bench.piece.name.starts_with("ball"));
    // The rollers' hardness is the team catalog's, so the tread is not a guess about softness.
    let notes = &proof.origin.as_ref().unwrap().notes;
    assert!(
        notes.iter().all(|n| !n.contains("does not say how soft")),
        "{notes:?}"
    );
    assert!(proof
        .bench
        .rollers
        .iter()
        .all(|r| r.tread.material.contains("35A")));
    let front = proof
        .bench
        .rollers
        .iter()
        .find(|r| r.drive.is_some())
        .unwrap()
        .id
        .clone();
    assert_eq!(front, "Front intake roller");
    let first = tested(&proof.bench);
    println!(
        "as drawn: {} of {} through, {} lost",
        first.fed, first.pieces, first.lost
    );
    assert!(
        first.success < sweep::FEEDS,
        "as drawn it should lose some pieces"
    );
    let found = swept(
        &proof.bench,
        &front,
        Knob::Up,
        vec![-0.05, -0.04, -0.03, -0.02, -0.01, 0., 0.01],
    );
    let works = found.works.clone().expect("a height that feeds");
    assert!(
        works.from <= -0.02 && works.to >= -0.02 && works.to < 0.,
        "{works:?}"
    );
    assert!(works.above.is_some(), "the upper edge was found");
    assert_ne!(
        found.points.iter().find(|p| p.value == 0.).unwrap().verdict,
        Verdict::Feeds
    );
    assert!(
        found
            .says
            .iter()
            .any(|l| l.contains("outside the range that feeds")),
        "{:?}",
        found.says
    );
    // Take the middle of the range, test it, and sweep around it for the margin.
    proof.bench = sweep::set(&proof.bench, &found.sweep, -0.02).unwrap();
    let report = tested(&proof.bench);
    println!("20 mm lower: {} of {} through", report.fed, report.pieces);
    assert!(report.success >= sweep::FEEDS);
    let ca = Cad {
        dir: &dir_a,
        a: &a,
        s: &setup,
    };
    record(&mut proof, ca, report);
    let around = swept(
        &proof.bench,
        &front,
        Knob::Up,
        vec![-0.03, -0.02, -0.01, 0., 0.01, 0.02, 0.03],
    );
    assert!(
        around.margin.is_some_and(|m| m >= sweep::MARGIN),
        "{:?} {:?}",
        around.margin,
        around.says
    );
    record_sweep(&mut proof, ca, around.clone());
    let list = cut::checklist(ca, std::slice::from_ref(&proof), &Context::default());
    println!("{}", cut::text(&list));
    assert!(!list.ready && list.tested.is_empty());
    let change = find(&list.mechanisms[0].items, "1 change to make in CAD");
    assert_eq!(change.lines[0], "Move Front intake roller 20.0 mm down.");

    // ---- 5. Change the CAD, export again, and import the revision with the setup kept.
    let b = import::import_bundle(&files.join("b.fieldlab-robot"), lib.path(), &go()).unwrap();
    let dir_b = lib.path().join(&b.id);
    assert_ne!(a.id, b.id);
    // E1: what the exporter was unsure of came with the file and is on the robot, first.
    assert!(
        b.notes[0].starts_with(import::FROM_EXPORTER),
        "{:?}",
        b.notes
    );
    assert!(
        b.notes.iter().any(|n| n.starts_with(import::FROM_EXPORTER)
            && n.contains("Not connected to anything fixed by a mate")),
        "{:?}",
        b.notes
    );
    let carried = revise::adopt(&dir_a, &dir_b).unwrap();
    for line in revise::summary(&carried) {
        println!("  {line}");
    }
    assert_eq!(
        (
            carried.moved.count,
            carried.added.count,
            carried.removed.count
        ),
        (1, 1, 0)
    );
    assert!(
        carried.moved.some[0].starts_with("Intake Roller (20.0 mm)"),
        "{:?}",
        carried.moved
    );
    assert_eq!(carried.added.some, ["Camera"]);
    assert!(carried.lost.is_empty(), "{:?}", carried.lost);
    let (_, kept) = import::open(&dir_b).unwrap();
    assert_eq!(kept.revises.as_ref().map(|o| o.number), Some(2));
    // Everything the team set is still there, on the new part ids.
    let renamed = joint(&kept, "Front intake roller");
    assert_eq!(
        (renamed.motor.as_deref(), renamed.ratio),
        (Some("neo"), Some(3.))
    );
    let feeder = joint(&kept, "Feeder Roller");
    assert_eq!((feeder.role, feeder.ratio), (JointRole::Feeder, Some(2.)));
    assert_eq!(kept.joints.len(), setup.joints.len());
    assert!(kept
        .parts
        .iter()
        .any(|p| p.team.as_deref() == Some("Battery")));
    // The roller's axis went down with it.
    let was = joint(&setup, "Front intake roller").origin;
    assert!(
        (renamed.origin[2] - (was[2] - 0.02)).abs() < 1e-4,
        "{:?} from {was:?}",
        renamed.origin
    );
    // The catalog again for what is new: the camera has no row, and that is said, not hidden.
    let (setup_b, again) = team::apply(&catalog, &b, &kept).unwrap();
    import::save_setup(&dir_b, &setup_b).unwrap();
    assert_eq!(again.unclear.len(), 0);
    let (left, n) = team::guessed(&b, &setup_b);
    assert!(n == 1 && left < 0.2, "{left} kg in {n} parts");
    assert_eq!(team::unknown(&b, &setup_b)[0].name, "Camera");
    let derived_b = derive::derive(&dir_b, &b, &setup_b).unwrap();
    // The drive motor is the team's own part number, mapped to a motor the engine knows, so the
    // battery model gets it too.
    let power = (derived_b.findings.iter().find(|f| f.field == "/power"))
        .expect("the CAD proposes the drive's motors");
    assert_eq!(power.value["drive"]["motor"], "kraken-x60");
    assert_eq!(power.value["drive"]["count"], 4);

    // ---- 6. The cut. Until it is brought over, the mechanism of revision A is on B's list as
    // open. Brought over, the sketch is kept, because B draws what the sketch has, but its test
    // ran on A and does not count.
    let cb = Cad {
        dir: &dir_b,
        a: &b,
        s: &setup_b,
    };
    let ancestors = revise::ancestors(&setup_b);
    let context = Context {
        carried: Some(&carried),
        ancestors: &ancestors,
        ..Context::default()
    };
    let list = cut::checklist(cb, std::slice::from_ref(&proof), &context);
    assert!(!list.ready);
    assert_eq!(
        find(
            &list.mechanisms[0].items,
            "Last worked on in an earlier revision"
        )
        .state,
        State::Open
    );
    let followed = cut::follow(&proof, &carried, cb).unwrap();
    assert!(followed.unchanged, "{:?}", followed.notes);
    // The roller went down, and with it where pieces start and the goal line. That is said.
    assert!(
        (followed.notes.iter()).any(|n| n.starts_with("Moved to where the new CAD puts it: ")),
        "{:?}",
        followed.notes
    );
    let mut on_b = followed.proof;
    let list = cut::checklist(cb, std::slice::from_ref(&on_b), &context);
    println!("{}", cut::text(&list));
    assert!(!list.ready && list.tested.is_empty());
    let stale = find(&list.mechanisms[0].items, "The test on file is out of date");
    assert!(
        stale.lines[0].contains("another revision"),
        "{:?}",
        stale.lines
    );
    // The camera is new and sits beside the intake: nobody has looked at whether a piece can
    // touch it, so the sketch is made again from B, which is how the team says it looked.
    println!("{:?}", followed.notes);
    let again = intake(&dir_b, &b, &setup_b, &arena);
    on_b.origin = again.origin;
    // Tested and swept again on B: now it counts.
    let report = tested(&on_b.bench);
    assert!(report.success >= sweep::FEEDS);
    record(&mut on_b, cb, report);
    let around = swept(
        &on_b.bench,
        &front,
        Knob::Up,
        vec![-0.03, -0.02, -0.01, 0., 0.01, 0.02, 0.03],
    );
    record_sweep(&mut on_b, cb, around);
    let list = cut::checklist(cb, std::slice::from_ref(&on_b), &context);
    println!("{}", cut::text(&list));
    assert_eq!(list.revision, 2);
    let m = &list.mechanisms[0];
    assert_eq!(find(&m.items, "Passed on this revision").state, State::Done);
    assert_eq!(find(&m.items, "are what was tested").state, State::Done);
    assert_eq!(find(&m.items, "Margin shown").state, State::Done);
    assert_eq!(list.tested.len(), 1);
    assert!(list.tested[0].contains(&on_b.bench.piece.name));
    // Only the intake was tested. The robot has a feeder and more, and the list says so instead
    // of calling the robot ready.
    assert!(!list.ready, "{}", cut::text(&list));
    assert!(
        list.untested.iter().any(|u| u.contains("Feeder Roller")),
        "{:?}",
        list.untested
    );
    assert!(
        list.says
            .starts_with("Tested and passing on this revision: "),
        "{}",
        list.says
    );
    assert!(list.says.contains("Not tested: "), "{}", list.says);
    assert!(cut::text(&list).contains("not a guarantee"));
    // The one guess left is named.
    assert!(find(&list.items, "is a guess (1 part)").lines[0].contains("Camera"));
    assert!(!find(&m.items, "Still guesses").lines.is_empty());

    // ---- 7. Another game, another piece: the same intake stalls on a stiff ring, and says so.
    let stack = season("stack");
    let mut rings = intake(&dir_b, &b, &setup_b, &stack);
    assert!(rings.bench.piece.name.starts_with("ring") && rings.bench.piece.tube.is_some());
    let report = tested(&rings.bench);
    println!(
        "rings: {} of {} through, {} stalled; {:?}",
        report.fed, report.pieces, report.stalled, report.warnings
    );
    assert_eq!(report.fed, 0);
    assert!(report.stalled >= report.pieces / 2);
    assert!(
        report.warnings.iter().any(|w| w.contains("current limit")),
        "{:?}",
        report.warnings
    );
    record(&mut rings, cb, report);
    let found = swept(&rings.bench, &front, Knob::Up, vec![-0.01, 0., 0.01, 0.02]);
    assert!(found.works.is_none());
    assert_eq!(found.points[1].verdict, Verdict::Stalls);
    assert!(
        found.says.iter().any(|l| l.contains("the motor stalls")),
        "{:?}",
        found.says
    );
    record_sweep(&mut rings, cb, found);
    let list = cut::checklist(cb, &[on_b.clone(), rings], &context);
    assert!(!list.ready && list.says.contains("failed"));
    assert_eq!(
        find(&list.mechanisms[1].items, "got through").state,
        State::Failed
    );

    // ---- 8. On the field before it is built, in two different games.
    for (game, slot) in [(&arena, 0), (&stack, 0)] {
        // Revision A went on this robot first, and the team then set its drive current limit.
        let mut first = derive::apply_in(game, slot, &derived, &[]).unwrap();
        let p = first.robots[slot]
            .power
            .as_mut()
            .expect("the CAD set the power block");
        assert!(
            p.guessed.iter().any(|g| g == "limits") && p.guessed.iter().any(|g| g == "battery")
        );
        p.drive.supply_limit = Some(55.);
        p.guessed.retain(|g| g != "limits");
        // Revision B keeps what was set in software, and the battery is still called a guess.
        let with = derive::apply_in(&first, slot, &derived_b, &[]).unwrap();
        with.validate().unwrap();
        let p = with.robots[slot].power.as_ref().unwrap();
        assert_eq!(
            (p.drive.supply_limit, p.drive.motor.as_str()),
            (Some(55.), "kraken-x60")
        );
        assert!(
            p.guessed.iter().any(|g| g == "battery") && p.guessed.iter().all(|g| g != "limits"),
            "{:?}",
            p.guessed
        );
        let said = cut::power_item(&with.robots[slot].id, Some(&p.guessed));
        assert!(
            said.state == State::Note && said.title.contains("still guesses: battery"),
            "{}",
            said.title
        );
        let robot = &with.robots[slot];
        assert_eq!(robot.cad.as_ref().unwrap().id, b.id);
        assert!(!robot.cad.as_ref().unwrap().solids.is_empty());
        let mut g = Game::new(with.clone(), 1, Some(slot)).unwrap();
        g.sandbox().unwrap();
        let from = g.snapshot().robots[slot].pose.pos;
        for _ in 0..300 {
            g.step(Input {
                x: 1.,
                ..Input::default()
            });
        }
        let snap = g.snapshot();
        let at = snap.robots[slot].pose.pos;
        let far = (at[0] - from[0]).hypot(at[1] - from[1]);
        println!("{}: the CAD robot drove {far:.2} m in 3 s", with.id);
        assert!(snap.fault.is_none(), "{:?}", snap.fault);
        assert!(far > 0.5, "{far}");
        // And a whole match of bots runs with it on the field.
        let mut g = Game::new(with, 1, None).unwrap();
        for _ in 0..1500 {
            g.step(Input::default());
        }
        assert!(g.snapshot().fault.is_none());
    }
}

/// The CLI takes the same path, so no second tool is needed to script it.
#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn the_same_path_from_the_command_line() {
    let files = drawn().path();
    let out = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| -> serde_json::Value {
        let o = Command::new(env!("CARGO_BIN_EXE_frc-sim"))
            .args(args)
            .current_dir(out.path())
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "frc-sim {args:?}\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).unwrap_or(serde_json::Value::Null)
    };
    let path = |p: PathBuf| p.to_string_lossy().into_owned();
    let (a, b, team) = (
        path(files.join("a.fieldlab-robot")),
        path(files.join("b.fieldlab-robot")),
        path(files.join("team-parts.csv")),
    );
    let v = run(&[
        "robot", "import", "--bundle", &a, "--out", "a", "--team", &team,
    ]);
    assert_eq!(v["team"]["guessed_after"], 0.0);
    let arena = path(root().join("seasons/arena.json"));
    let v = run(&[
        "robot",
        "bench",
        "--cad",
        "a",
        "--parts",
        "Intake",
        "--season",
        &arena,
        "--out",
        "intake.json",
    ]);
    assert_eq!(v["rollers"], 2);
    let v = run(&[
        "bench",
        "sweep",
        "--bench",
        "intake.json",
        "--part",
        "Intake Roller",
        "--knob",
        "up",
        "--from",
        "-0.04",
        "--to",
        "0.01",
        "--steps",
        "6",
        "--seeds",
        "1-10",
    ]);
    assert!(
        v["works"]["from"].as_f64().unwrap() <= -0.02 && v["works"]["to"].as_f64().unwrap() < 0.,
        "{}",
        v["says"]
    );
    // The revision keeps the setup, and the list for the cut reads the mechanism file.
    let v = run(&[
        "robot",
        "import",
        "--bundle",
        &b,
        "--out",
        "b",
        "--revises",
        "a",
        "--team",
        &team,
    ]);
    assert_eq!(v["revision"]["clean"], true, "{}", v["revision"]);
    // A result is kept with the revision and setup it ran on, so --record needs the folder.
    let refused = |args: &[&str], code: &str| {
        let o = Command::new(env!("CARGO_BIN_EXE_frc-sim"))
            .args(args)
            .current_dir(out.path())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&o.stderr).into_owned();
        assert!(
            !o.status.success() && said.contains(code),
            "{args:?}: {said}"
        );
    };
    let record = [
        "bench",
        "run",
        "--bench",
        "intake.json",
        "--seeds",
        "1-10",
        "--record",
    ];
    refused(&record, "--cad");
    refused(&[&record[..], &["--cad", "b"]].concat(), "E_BENCH_FILE");
    run(&[&record[..], &["--cad", "a"]].concat());
    // S8: a sweep on file stays on file when the test is run again.
    run(&[
        "bench",
        "sweep",
        "--bench",
        "intake.json",
        "--part",
        "Intake Roller",
        "--knob",
        "up",
        "--from",
        "-0.04",
        "--to",
        "0.01",
        "--steps",
        "6",
        "--seeds",
        "1-10",
        "--record",
        "--cad",
        "a",
    ]);
    run(&[&record[..], &["--cad", "a"]].concat());
    let kept: serde_json::Value =
        serde_json::from_slice(&fs::read(out.path().join("intake.json")).unwrap()).unwrap();
    assert_eq!(kept["sweeps"].as_array().map(Vec::len), Some(1));
    assert_eq!(kept["stamp"]["tries"], 10);
    assert!(kept["sweeps"][0]["stamp"]["drawn"].is_string());
    let v = run(&[
        "robot",
        "follow",
        "--mechanism",
        "intake.json",
        "--cad",
        "b",
        "--out",
        "intake-b.json",
    ]);
    assert_eq!(
        v["unchanged"], false,
        "revision B moved the roller, and this file was tested as first drawn"
    );
    let list = |files: &[&str]| {
        let mut args = vec![
            "robot",
            "checklist",
            "--cad",
            "b",
            "--game",
            &arena,
            "--text",
            "cut.txt",
        ];
        for f in files {
            args.extend(["--mechanism", f]);
        }
        let v = run(&args);
        (v, fs::read_to_string(out.path().join("cut.txt")).unwrap())
    };
    // Not tested on B yet, and the file of revision A is still listed as from an earlier one.
    let (v, text) = list(&["intake-b.json", "intake.json"]);
    assert_eq!(v["ready"], false);
    assert!(text.contains("Not tested yet"), "{text}");
    assert!(
        text.contains("Last worked on in an earlier revision"),
        "{text}"
    );
    run(&[
        "bench",
        "run",
        "--bench",
        "intake-b.json",
        "--seeds",
        "1-10",
        "--record",
        "--cad",
        "b",
    ]);
    let (v, text) = list(&["intake-b.json"]);
    assert_eq!(v["revision"], 2);
    // The intake passed. The robot has more than an intake, so it is not called ready.
    assert_eq!(v["tested"].as_array().map(Vec::len), Some(1), "{text}");
    assert_eq!(v["ready"], false, "{text}");
    assert!(!v["untested"].as_array().unwrap().is_empty());
    assert!(text.contains("ONLY PART OF THE ROBOT WAS TESTED"), "{text}");
    assert!(
        text.contains("simulation result with a range, not a guarantee"),
        "{text}"
    );
    // S7: the file is edited after the test. The result is of another sketch.
    let file = out.path().join("intake-b.json");
    let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let z = m["bench"]["rollers"][0]["center"][1].as_f64().unwrap();
    m["bench"]["rollers"][0]["center"][1] = serde_json::json!(z + 0.004);
    fs::write(&file, serde_json::to_vec(&m).unwrap()).unwrap();
    let (v, text) = list(&["intake-b.json"]);
    assert!(text.contains("The test on file is out of date"), "{text}");
    assert!(v["tested"].as_array().unwrap().is_empty());
    // On a robot of another game, from the same folder.
    let stack = path(root().join("seasons/stack.json"));
    let v = run(&[
        "robot",
        "apply",
        "--cad",
        "b",
        "--definition",
        &stack,
        "--slot",
        "0",
        "--out",
        "stack-with-robot.json",
    ]);
    assert!(v["set"].as_array().unwrap().len() > 5);
    run(&["validate-season", "--definition", "stack-with-robot.json"]);
    // A catalog with a mistake stops before the long import, and names the line.
    fs::write(
        out.path().join("bad.csv"),
        "part_number,mass_kg\nTM-1,heavy\n",
    )
    .unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_frc-sim"))
        .args([
            "robot", "import", "--bundle", &a, "--out", "c", "--team", "bad.csv",
        ])
        .current_dir(out.path())
        .output()
        .unwrap();
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("line 2: mass_kg"));
    assert!(!out.path().join("c").exists());
}
