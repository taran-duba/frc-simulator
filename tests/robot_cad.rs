//! Robot CAD import: pairing, masses, the folder it writes and the files it refuses.
//!
//! Tests that convert a STEP file need the Python environment `npm run cad` makes. Without
//! `--features reference` they are listed as ignored, not passed; with it a missing environment
//! fails them. `cargo test --release -p frc-sim --test robot_cad -- --include-ignored` runs all.
use anyhow::Result;
use frc_sim::cad::{import, parts, *};
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{atomic::AtomicBool, OnceLock},
};
use tempfile::TempDir;

/// What tests/robot_step.py says a part must be, from closed-form solids.
#[derive(Deserialize)]
struct Truth {
    name: String,
    path: Vec<String>,
    color: Option<String>,
    material: Option<String>,
    position: V3,
    rotation: [f32; 4],
    volume: f32,
    com: V3,
    inertia: [f32; 6],
}
type V3 = [f32; 3];
struct Fixture {
    dir: TempDir,
    truth: Vec<Truth>,
}
impl Fixture {
    fn step(&self) -> PathBuf {
        self.dir.path().join("robot.step")
    }
}
/// The generated assembly. Written once for all tests.
fn fixture() -> &'static Fixture {
    static ONCE: OnceLock<Fixture> = OnceLock::new();
    ONCE.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let python = root.join(if cfg!(windows) {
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
            .arg(root.join("tests/robot_step.py"))
            .arg("--write")
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let truth = fs::read(dir.path().join("expected.json")).unwrap();
        Fixture {
            dir,
            truth: serde_json::from_slice(&truth).unwrap(),
        }
    })
}
fn go() -> AtomicBool {
    false.into()
}
fn close(a: &[f32], b: &[f32], tol: f32) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= tol)
}
fn source() -> Source {
    Source {
        kind: SourceKind::SolidWorks,
        name: "Test Robot".into(),
        document: None,
        exporter: Some("test".into()),
    }
}
fn mate(name: &str, a: usize, b: Option<usize>) -> Mate {
    Mate {
        name: name.into(),
        kind: MateKind::Revolute,
        a,
        b,
        origin: [0.1, 0.2, 0.3],
        axis: [0., 2., 0.],
        limits: None,
    }
}
/// The fixture as an exporter would describe it: another order, other instance names, and masses
/// that only fit the right part.
fn described(truth: &[Truth]) -> Definition {
    let mut components: Vec<_> = truth
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mass = 1. + i as f32;
            let scale = if t.volume > 0. { mass / t.volume } else { 0. };
            Component {
                path: t.path.iter().map(|p| p.replace('-', " <") + ">").collect(),
                name: t.name.clone(),
                part_number: Some(format!("PN-{i}")),
                material: None,
                mass: Some(mass),
                com: Some(t.com),
                inertia: (t.volume > 0.).then(|| t.inertia.map(|v| v * scale)),
                placement: Placement {
                    position: t.position,
                    // The same turn, written the other way round.
                    rotation: t.rotation.map(|v| -v),
                },
                fixed: i == 0,
            }
        })
        .collect();
    let n = components.len();
    components = (0..n).map(|i| components[i * 7 % n].clone()).collect();
    Definition {
        version: 1,
        source: source(),
        components,
        mates: vec![],
        relations: vec![],
        notes: vec![],
    }
}
fn number(c: &Component) -> usize {
    c.part_number.as_ref().unwrap()[3..].parse().unwrap()
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_step_file_alone_gives_every_part_its_place_and_mass() -> Result<()> {
    let f = fixture();
    let out = f.dir.path().join("alone");
    // The user watches this for minutes on a full robot, so it has to move.
    let said = std::cell::RefCell::new(vec![]);
    let say = |text: &str| said.borrow_mut().push(text.to_owned());
    let a = import::import_saying(&f.step(), None, &out, &say, &go())?;
    let said = said.into_inner();
    assert!(
        said.len() >= 2 && said.iter().any(|s| s.starts_with("Reading the file")),
        "{said:?}"
    );
    assert_eq!(a.source.kind, SourceKind::Step);
    assert_eq!(a.source.name, "Test Robot");
    assert_eq!(a.parts.len(), f.truth.len());
    assert!(a.mates.is_empty());
    for (p, t) in a.parts.iter().zip(&f.truth) {
        let at = p.path.join("/");
        assert_eq!(
            (&p.name, &p.path, &p.color, &p.material),
            (&t.name, &t.path, &t.color, &t.material)
        );
        assert_eq!(p.component, None);
        assert!((p.volume - t.volume).abs() <= t.volume * 1e-5, "{at}");
        assert!(close(&p.com, &t.com, 1e-6), "{at} {:?} {:?}", p.com, t.com);
        let known = p.material.as_deref().and_then(parts::density);
        match p.mass_from {
            MassFrom::Cad => panic!("{at}: a STEP file has no CAD mass"),
            MassFrom::Catalog => assert!(p.catalog.is_some(), "{at}"),
            MassFrom::Material => {
                assert!((p.mass - known.unwrap() * p.volume).abs() < p.mass * 1e-5)
            }
            MassFrom::Assumed => {
                assert!(known.is_none(), "{at}");
                // The roller is a large solid block, which counts as half hollow.
                let density = if t.name == "Roller" { 1350. } else { 2700. };
                assert!((p.mass - density * p.volume).abs() <= p.mass * 1e-5, "{at}");
            }
        }
        if t.volume > 0. {
            let want = t.inertia.map(|v| v * p.mass / t.volume);
            let most = want.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!(
                close(&p.inertia, &want, most * 1e-4),
                "{at} {:?} {want:?}",
                p.inertia
            );
        } else {
            assert_eq!((p.mass, p.inertia), (0., [0.; 6]), "{at}");
        }
    }
    let rail = &a.parts[0];
    assert_eq!(
        (rail.name.as_str(), rail.mass_from),
        ("Rail", MassFrom::Material)
    );
    assert!((rail.mass - 2.025).abs() < 0.05, "{}", rail.mass);
    assert!(
        a.notes.iter().any(|n| n.contains("assumed density")),
        "{:?}",
        a.notes
    );
    assert!(a.notes.iter().any(|n| n.contains("Decal")), "{:?}", a.notes);
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_shuffled_definition_with_a_missing_part_pairs_correctly() -> Result<()> {
    let f = fixture();
    let mut d = described(&f.truth);
    // One part only the CAD describes, one only the STEP file holds.
    let mut ghost = d.components[0].clone();
    ghost.name = "Spoke".into();
    ghost.part_number = Some("PN-99".into());
    ghost.placement.position = [3., 3., 3.];
    ghost.com = Some([3., 3., 3.]);
    d.components.insert(4, ghost);
    let rail = (d.components.iter()).position(|c| number(c) == 1).unwrap();
    d.components.remove(rail);
    let ghost = (d.components.iter()).position(|c| number(c) == 99).unwrap();
    let of = |n: usize| d.components.iter().position(|c| number(c) == n).unwrap();
    // Truth 11 is the intake roller; 3 and 7 are the plates on either side of it.
    assert_eq!(
        (f.truth[11].name.as_str(), f.truth[7].name.as_str()),
        ("Roller", "Plate é")
    );
    d.mates = vec![
        mate("lost", ghost, Some(of(0))),
        mate("roller", of(11), Some(of(7))),
        mate("grounded", of(0), None),
        mate("lost too", of(3), Some(ghost)),
    ];
    let relation = |a, b| Relation {
        name: "belt".into(),
        kind: RelationKind::Belt,
        a,
        b,
        ratio: 2.,
    };
    d.relations = vec![relation(0, 1), relation(1, 2)];
    let out = f.dir.path().join("paired");
    let a = import::import(&f.step(), Some(d.clone()), &out, &go())?;
    assert_eq!(a.source.kind, SourceKind::SolidWorks);
    for (i, (p, t)) in a.parts.iter().zip(&f.truth).enumerate() {
        if i == 1 {
            assert_eq!((p.component, p.mass_from), (None, MassFrom::Material));
            continue;
        }
        let c = &d.components[p
            .component
            .unwrap_or_else(|| panic!("{:?} not paired", p.path))];
        assert_eq!(number(c), i, "{:?} took another part's component", p.path);
        assert_eq!((p.mass, p.mass_from), (1. + i as f32, MassFrom::Cad));
        assert_eq!(p.part_number, c.part_number);
        assert!(close(&p.com, &t.com, 1e-6));
        if let Some(want) = c.inertia {
            assert_eq!(p.inertia, want);
        }
    }
    assert_eq!(a.mates.len(), 2);
    assert_eq!((a.mates[0].a, a.mates[0].b), (11, Some(7)));
    assert_eq!(a.mates[0].axis, [0., 1., 0.], "axes are made unit");
    assert_eq!((a.mates[1].a, a.mates[1].b), (0, None));
    assert_eq!(a.relations.len(), 1);
    assert_eq!((a.relations[0].a, a.relations[0].b), (0, 1));
    for want in [
        "1 part is in the CAD description",
        "1 part is in the STEP file",
        "2 mates are left out of 4",
        "1 mate relation is left out of 2",
    ] {
        assert!(
            a.notes.iter().any(|n| n.contains(want)),
            "{want}: {:?}",
            a.notes
        );
    }
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_moved_part_keeps_its_mass_and_loses_its_mates_and_bad_centres_are_refused() -> Result<()> {
    let f = fixture();
    let mut d = described(&f.truth);
    let of = |d: &Definition, n: usize| d.components.iter().position(|c| number(c) == n).unwrap();
    let (roller, rail) = (of(&d, 11), of(&d, 0));
    // The only roller sits elsewhere in the STEP file: another configuration was exported.
    d.components[roller].placement.position[2] += 0.2;
    d.components[roller].com.as_mut().unwrap()[2] += 0.2;
    // An exporter that forgets to leave the part frame.
    d.components[rail].com = Some([9., 9., 9.]);
    d.mates = vec![mate("roller", roller, Some(rail))];
    let a = import::import(&f.step(), Some(d), &f.dir.path().join("moved"), &go())?;
    assert_eq!(
        (a.parts[11].mass, a.parts[11].mass_from),
        (12., MassFrom::Cad)
    );
    assert!(close(&a.parts[11].com, &f.truth[11].com, 1e-6));
    assert!(close(&a.parts[0].com, &f.truth[0].com, 1e-6));
    assert!(a.mates.is_empty());
    for want in ["different place", "impossible centre"] {
        assert!(
            a.notes.iter().any(|n| n.contains(want)),
            "{want}: {:?}",
            a.notes
        );
    }
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn the_folder_is_checked_and_only_the_setup_changes() -> Result<()> {
    let f = fixture();
    let robots = TempDir::new()?;
    let a = import::import_into(&f.step(), None, robots.path(), &go())?;
    let dir = robots.path().join(&a.id);
    let (b, mut setup) = import::open(&dir)?;
    assert_eq!(serde_json::to_value(&a)?, serde_json::to_value(&b)?);
    let positions = import::mesh(&dir, false)?;
    assert_eq!(import::mesh(&dir, true)?.len() as u64, a.triangles * 12);
    setup.bumper = 0.08;
    import::save_setup(&dir, &setup)?;
    assert_eq!(import::open(&dir)?.1.bumper, 0.08);
    // The same file again is the same robot, and keeps the setup.
    assert_eq!(
        import::import_into(&f.step(), None, robots.path(), &go())?.id,
        a.id
    );
    assert_eq!(import::open(&dir)?.1.bumper, 0.08);
    assert_eq!(fs::read_dir(robots.path())?.count(), 1, "no leftovers");
    let e = import::import(&f.step(), None, &dir, &go()).unwrap_err();
    assert!(e.to_string().contains("E_EXISTS"), "{e}");
    let mut bad = positions.clone();
    bad[5] ^= 1;
    fs::write(dir.join("positions.bin"), &bad)?;
    for e in [
        import::open(&dir).unwrap_err(),
        import::mesh(&dir, false).unwrap_err(),
    ] {
        assert!(e.to_string().contains("E_HASH"), "{e}");
    }
    assert!(
        import::save_setup(robots.path(), &setup).is_err(),
        "not a robot folder"
    );
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_damaged_folder_is_repaired_by_importing_again() -> Result<()> {
    let f = fixture();
    let robots = TempDir::new()?;
    let again = || import::import_into(&f.step(), None, robots.path(), &go());
    let dir = robots.path().join(&again()?.id);
    let (_, mut setup) = import::open(&dir)?;
    setup.bumper = 0.08;
    import::save_setup(&dir, &setup)?;
    for name in ["positions.bin", "assembly.json", "manifest.json"] {
        fs::write(dir.join(name), "{}")?;
        assert!(import::open(&dir).is_err());
        again()?;
        assert_eq!(import::open(&dir)?.1.bumper, 0.08, "{name}");
    }
    fs::remove_file(dir.join("indices.bin"))?;
    fs::write(dir.join("setup.json"), "half a fi")?;
    again()?;
    assert_ne!(import::open(&dir)?.1.bumper, 0.08, "the suggested setup");
    assert_eq!(fs::read_dir(robots.path())?.count(), 1, "no leftovers");
    // Something else under that name is not ours to replace.
    fs::remove_dir_all(&dir)?;
    fs::write(&dir, "mine")?;
    assert!(again().is_err());
    assert_eq!(fs::read(&dir)?, b"mine");
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn imports_of_one_robot_at_the_same_time_give_one_folder() -> Result<()> {
    let f = fixture();
    let tmp = TempDir::new()?;
    let robots = tmp.path().join("not there yet é");
    let ids: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = (0..4)
            .map(|_| s.spawn(|| import::import_into(&f.step(), None, &robots, &go()).map(|a| a.id)))
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for id in &ids {
        assert_eq!(id.as_ref().unwrap(), ids[0].as_ref().unwrap());
    }
    assert_eq!(fs::read_dir(&robots)?.count(), 1, "no leftovers");
    import::open(&robots.join(ids[0].as_ref().unwrap()))?;
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn an_inertia_in_other_units_is_refused_and_a_centre_alone_is_used() -> Result<()> {
    let f = fixture();
    let mut d = described(&f.truth);
    let of = |d: &Definition, n: usize| d.components.iter().position(|c| number(c) == n).unwrap();
    let (rail, roller) = (of(&d, 0), of(&d, 11));
    // kg mm² instead of kg m².
    let i = d.components[rail].inertia.as_mut().unwrap();
    i.iter_mut().for_each(|v| *v *= 1e6);
    // A weighed part with a corrected centre, and no tensor.
    let mut at = f.truth[11].com;
    at[1] += 0.004;
    d.components[roller].com = Some(at);
    d.components[roller].inertia = None;
    let a = import::import(&f.step(), Some(d), &f.dir.path().join("units"), &go())?;
    for i in [0, 11] {
        let t = &f.truth[i];
        let want = t.inertia.map(|v| v * a.parts[i].mass / t.volume);
        let most = want.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(close(&a.parts[i].inertia, &want, most * 1e-4), "{i}");
    }
    assert!(close(&a.parts[0].com, &f.truth[0].com, 1e-6));
    assert_eq!(a.parts[11].com, at);
    let note = "1 part is given an impossible centre";
    assert!(a.notes.iter().any(|n| n.contains(note)), "{:?}", a.notes);
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_bundle_and_the_command_line_import_the_same_robot() -> Result<()> {
    let f = fixture();
    let robots = TempDir::new()?;
    let d = described(&f.truth);
    let zip = f.dir.path().join("robot.fieldlab-robot");
    pack(
        &zip,
        &[
            ("robot.json", &serde_json::to_vec(&d)?),
            ("robot.step", &fs::read(f.step())?),
        ],
    )?;
    let a = import::import_bundle(&zip, robots.path(), &go())?;
    assert!(a.parts.iter().all(|p| p.component.is_some()));
    assert_eq!(fs::read_dir(robots.path())?.count(), 1, "no leftovers");
    let cli = |args: &[&std::ffi::OsStr]| {
        let out = Command::new(env!("CARGO_BIN_EXE_frc-sim"))
            .arg("robot")
            .args(args)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        (
            out.status.success(),
            serde_json::from_slice::<serde_json::Value>(&out.stdout),
            text,
        )
    };
    let out = robots.path().join("from the CLI é");
    let (ok, v, e) = cli(&[
        "import".as_ref(),
        "--bundle".as_ref(),
        zip.as_ref(),
        "--out".as_ref(),
        out.as_ref(),
    ]);
    assert!(ok, "{e}");
    assert_eq!(v?["id"], a.id);
    let (ok, v, e) = cli(&[
        "inspect".as_ref(),
        "--parts".as_ref(),
        "--cad".as_ref(),
        out.as_ref(),
    ]);
    assert!(ok, "{e}");
    let v = v?;
    assert_eq!((&v["parts"], &v["described"]), (&17.into(), &17.into()));
    assert_eq!(v["mass"]["kg"], 153., "1 to 17 kg");
    assert_eq!(v["list"][11]["name"], "Roller");
    let (ok, _, e) = cli(&["import".as_ref(), "--out".as_ref(), "x".as_ref()]);
    assert!(!ok && e.contains("--step"), "{e}");
    Ok(())
}

#[test]
#[cfg_attr(
    not(feature = "reference"),
    ignore = "needs work/venv: npm run cad, then --features reference"
)]
fn a_cancelled_or_unreadable_import_leaves_nothing() -> Result<()> {
    let f = fixture();
    let robots = TempDir::new()?;
    let out = robots.path().join("r");
    let e = import::import(&f.step(), None, &out, &true.into()).unwrap_err();
    assert!(e.to_string().contains("E_STOP"), "{e}");
    // Partway: Python alone takes longer than this to start.
    let cancel = go();
    let e = std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(200));
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        import::import_into(&f.step(), None, robots.path(), &cancel).unwrap_err()
    });
    assert!(e.to_string().contains("E_STOP"), "{e}");
    assert_eq!(fs::read_dir(robots.path())?.count(), 0);
    let bad = f.dir.path().join("bad.step");
    fs::write(&bad, "ISO-10303-21;\nthis is not STEP\n")?;
    let e = import::import(&bad, None, &out, &go()).unwrap_err();
    assert!(e.to_string().contains("not a STEP file"), "{e}");
    assert_eq!(fs::read_dir(robots.path())?.count(), 0);
    Ok(())
}

fn pack(path: &Path, files: &[(&str, &[u8])]) -> Result<()> {
    let mut w = zip::ZipWriter::new(fs::File::create(path)?);
    for (name, bytes) in files {
        w.start_file(*name, zip::write::SimpleFileOptions::default())?;
        w.write_all(bytes)?;
    }
    w.finish()?;
    Ok(())
}
#[test]
fn a_bundle_holds_two_files_and_nothing_else() -> Result<()> {
    let dir = TempDir::new()?;
    let zip = dir.path().join("x.fieldlab-robot");
    let json = serde_json::to_vec(&described(&[]))?;
    let huge = vec![b' '; (64 << 20) + 1];
    let mut n = 0;
    let mut unpack = || {
        n += 1;
        let to = dir.path().join(n.to_string());
        fs::create_dir(&to).unwrap();
        import::unbundle(&zip, &to).map_err(|e| format!("{e:#}"))
    };
    pack(&zip, &[("robot.json", &json), ("robot.step", b"x")])?;
    let (step, def) = unpack().unwrap();
    assert_eq!(
        (fs::read(step)?, def.source.name.as_str()),
        (b"x".to_vec(), "Test Robot")
    );
    for (files, want) in [
        (vec![("robot.json", &json[..])], "nothing else"),
        (
            vec![
                ("robot.json", &json),
                ("robot.step", b"x"),
                ("readme.txt", b""),
            ],
            "nothing else",
        ),
        (
            vec![("robot.json", &json), ("../robot.step", b"x")],
            "unexpected entry",
        ),
        (
            vec![("robot.json", &json), ("/robot.step", b"x")],
            "unexpected entry",
        ),
        (
            vec![("robot.json", &json), ("robot.step/", b"")],
            "unexpected entry",
        ),
        (
            vec![("robot.json", &huge), ("robot.step", b"x")],
            "over 64 MB",
        ),
        (
            vec![("robot.json", b"{}"), ("robot.step", b"x")],
            "E_DEFINITION",
        ),
    ] {
        pack(&zip, &files)?;
        let e = unpack().unwrap_err();
        assert!(e.contains(want), "{want}: {e}");
    }
    let mut w = zip::ZipWriter::new(fs::File::create(&zip)?);
    w.start_file("robot.json", zip::write::SimpleFileOptions::default())?;
    w.write_all(&json)?;
    w.add_symlink(
        "robot.step",
        "/etc/passwd",
        zip::write::SimpleFileOptions::default(),
    )?;
    w.finish()?;
    let e = unpack().unwrap_err();
    assert!(e.contains("not a regular file"), "{e}");
    assert!(!dir.path().join("robot.step").exists());
    fs::write(&zip, "not a zip")?;
    assert!(unpack().unwrap_err().contains("E_BUNDLE"));
    Ok(())
}
#[test]
fn a_definition_that_cannot_be_used_is_refused_before_converting() -> Result<()> {
    let dir = TempDir::new()?;
    let step = dir.path().join("r.step");
    fs::write(&step, "")?;
    let part = Component {
        path: vec!["A-1".into()],
        name: "A".into(),
        part_number: None,
        material: None,
        mass: None,
        com: None,
        inertia: None,
        placement: Placement::default(),
        fixed: false,
    };
    let good = Definition {
        version: 1,
        source: source(),
        components: vec![part.clone(), part],
        mates: vec![mate("m", 0, Some(1))],
        relations: vec![],
        notes: vec![],
    };
    type Edit = fn(&mut Definition);
    let edits: [Edit; 7] = [
        |d| d.version = 2,
        |d| d.components[0].placement.rotation = [0.; 4],
        |d| d.components[1].mass = Some(f32::INFINITY),
        |d| d.mates[0].b = Some(2),
        |d| d.mates[0].axis = [0.; 3],
        |d| d.mates[0].limits = Some([1., 0.]),
        |d| {
            d.relations.push(Relation {
                name: "r".into(),
                kind: RelationKind::Gear,
                a: 0,
                b: 1,
                ratio: 1.,
            })
        },
    ];
    let out = dir.path().join("out");
    for (i, edit) in edits.iter().enumerate() {
        let mut d = good.clone();
        edit(&mut d);
        let e = import::import(&step, Some(d), &out, &go()).unwrap_err();
        assert!(e.to_string().contains("E_DEFINITION"), "{i}: {e}");
    }
    let e = import::import(&dir.path().join("r.sldasm"), None, &out, &go()).unwrap_err();
    assert!(e.to_string().contains("E_STEP"), "{e}");
    assert!(!out.exists());
    Ok(())
}
