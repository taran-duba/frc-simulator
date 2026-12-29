//! A team's own parts catalog on a robot: what it sets, what it leaves alone, and what stays
//! with the robot afterwards.
#[path = "support/cad.rs"]
mod support;
use frc_sim::cad::{derive, links, parts, team, team::TeamCatalog, MassFrom, PartSetup};
use support::robot;

/// The support robot, with names and numbers as a team's own library would have them, and no
/// masses for what the catalog is to answer.
fn drawn() -> support::Cad {
    let mut c = robot("Team robot");
    for p in &mut c.parts {
        match p.name.as_str() {
            "Motor" => {
                p.name = "TM-0001".into();
                p.catalog = None;
                p.mass_from = MassFrom::Assumed;
            }
            "Front roller" | "Upper roller" => {
                p.part_number = Some("TM-0420".into());
                p.mass_from = MassFrom::Assumed;
            }
            "Side plate" => p.mass_from = MassFrom::Assumed,
            "Shelf" => p.mass_from = MassFrom::Assumed,
            _ => {}
        }
    }
    c
}
const FILE: &str = "\
label,part_number,name,catalog,kind,mass_g,material,wheel_diameter_in,hardness_shore_a,leave_out
Intake motor,TM-0001,,neo,,,,,,
Roller 60 mm,TM-0420,,,Wheel,310,,2.36,35,
Plate,,Side plate*,,Structure,,polycarbonate,,,
";

#[test]
fn rows_set_mass_kind_and_wheel_and_the_setup_carries_them() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, a) = drawn().write(tmp.path());
    let t = TeamCatalog::read(FILE.as_bytes(), "Test library").unwrap();
    let plain = links::suggest(&a);
    let (before, _) = team::guessed(&a, &plain);
    let (s, done) = team::suggest(&t, &a).unwrap();
    links::check(&a, &s).unwrap();
    // 1 motor, 2 rollers, 2 plates; the shelf has no row and stays a guess.
    assert_eq!((done.parts, done.rows), (5, 3));
    assert!(done.unclear.is_empty() && done.kept == 0);
    assert!(done.guessed_before == before && done.guessed_after < before);
    assert_eq!(team::guessed(&a, &s).1, 1);
    let at = |name: &str| a.parts.iter().position(|p| p.name == name).unwrap();
    let of = |i: usize| s.parts.iter().find(|p| p.part as usize == i).unwrap();
    // A row that is a built-in part as it is names that part, with its vendor weight.
    let motor = of(at("TM-0001"));
    assert_eq!(motor.catalog.as_deref(), Some("neo"));
    assert_eq!(motor.mass, parts::catalog().entry("neo").unwrap().mass);
    assert_eq!(motor.team.as_deref(), Some("Intake motor"));
    // A row with its own figures becomes an entry that travels in the setup.
    let roller = of(at("Front roller"));
    assert_eq!(roller.mass, Some(0.31));
    let id = roller.catalog.clone().unwrap();
    let e = s.team.iter().find(|e| e.id == id).unwrap();
    assert_eq!((e.kind, e.basis), (parts::Kind::Wheel, parts::Basis::Team));
    let w = e.wheel.as_ref().unwrap();
    assert!((w.diameter - 0.059944).abs() < 1e-6 && w.durometer == Some(35.));
    // A material gives volume times density, part by part.
    let plate = &a.parts[at("Side plate")];
    let want = parts::density("polycarbonate").unwrap() * plate.volume;
    assert!((of(at("Side plate")).mass.unwrap() - want).abs() < 1e-6);
    // The team motor is a motor when joints are worked out: the rollers get it.
    let j = s.joints.iter().find(|j| j.name.contains("roller")).unwrap();
    assert_eq!(j.motor.as_deref(), Some("neo"));
    // The setup alone is enough: it saves, opens and derives without the file.
    frc_sim::cad::import::save_setup(&dir, &s).unwrap();
    let (a2, s2) = frc_sim::cad::import::open(&dir).unwrap();
    assert_eq!(
        serde_json::to_value(&s2).unwrap(),
        serde_json::to_value(&s).unwrap()
    );
    let d = derive::derive(&dir, &a2, &s2).unwrap();
    assert!(d.findings.iter().any(|f| f.field == "/profile/mass"));
}

#[test]
fn a_value_typed_by_hand_wins_and_a_removed_row_stops_counting() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let t = TeamCatalog::read(FILE.as_bytes(), "Test library").unwrap();
    let motor = a.parts.iter().position(|p| p.name == "TM-0001").unwrap() as u32;
    let mut s = links::suggest(&a);
    s.parts.push(PartSetup {
        part: motor,
        mass: Some(0.5),
        catalog: None,
        ignored: false,
        team: None,
        team_out: false,
        team_in: false,
    });
    s.parts.sort_by_key(|p| p.part);
    let (s, done) = team::apply(&t, &a, &s).unwrap();
    assert_eq!(done.kept, 1);
    let mine = s.parts.iter().find(|p| p.part == motor).unwrap();
    assert_eq!((mine.mass, mine.team.as_deref()), (Some(0.5), None));
    // The same catalog again changes nothing; without the roller row the rollers are guesses again.
    let (again, _) = team::apply(&t, &a, &s).unwrap();
    assert_eq!(
        serde_json::to_value(&again).unwrap(),
        serde_json::to_value(&s).unwrap()
    );
    let fewer: String = FILE
        .lines()
        .filter(|l| !l.starts_with("Roller"))
        .collect::<Vec<_>>()
        .join("\n");
    let (less, done) =
        team::apply(&TeamCatalog::read(fewer.as_bytes(), "x").unwrap(), &a, &s).unwrap();
    assert_eq!(done.parts, 2);
    assert!(
        less.team.iter().all(|e| e.kind != parts::Kind::Wheel),
        "{:?}",
        less.team
    );
    assert!(less
        .parts
        .iter()
        .all(|p| p.team.as_deref() != Some("Roller 60 mm")));
    links::check(&a, &less).unwrap();
}

#[test]
fn two_rows_that_claim_one_part_are_named_not_chosen() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let t = TeamCatalog::read(
        "label,name,mass_kg\nAny plate,*plate*,1\nSide things,Side*,2\n".as_bytes(),
        "x",
    )
    .unwrap();
    let (s, done) = team::apply(&t, &a, &links::suggest(&a)).unwrap();
    assert_eq!(done.parts, 0);
    assert_eq!(done.unclear.len(), 1);
    assert_eq!(done.unclear[0].rows, ["Any plate", "Side things"]);
    assert!(s.parts.iter().all(|p| p.team.is_none()));
}

#[test]
fn the_list_of_unknown_parts_reads_back_as_a_catalog() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let s = links::suggest(&a);
    let list = team::unknown(&a, &s);
    // Heaviest first, copies on one line.
    assert!(list.windows(2).all(|w| w[0].guessed >= w[1].guessed));
    let plates = list.iter().find(|u| u.name == "Side plate").unwrap();
    assert_eq!((plates.count, plates.parts.len()), (2, 2));
    let text = team::unknown_csv(&list, &a.source.name);
    // As written it says nothing about any part yet, and says which row.
    let e = format!("{:#}", TeamCatalog::read(text.as_bytes(), "x").unwrap_err());
    assert!(e.contains("says nothing about the part"), "{e}");
    // Filled in, it loads and answers every part on it.
    let filled: String = text
        .lines()
        .map(|l| {
            if l.starts_with('#') || l.starts_with("label") {
                return l.to_string();
            }
            let mut cells: Vec<&str> = l.split(',').collect();
            cells[5] = "0.2";
            cells.join(",")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let t = TeamCatalog::read(filled.as_bytes(), "x").unwrap();
    let (after, done) = team::apply(&t, &a, &s).unwrap();
    assert_eq!(done.parts, list.iter().map(|u| u.count).sum::<usize>());
    assert_eq!(team::guessed(&a, &after), (0., 0));
}

// ---- Review findings on the catalog file and on applying it again.

fn read(text: &str) -> TeamCatalog {
    TeamCatalog::read(text.as_bytes(), "lib").unwrap()
}
fn refused(text: &str) -> String {
    format!(
        "{:#}",
        TeamCatalog::read(text.as_bytes(), "lib").unwrap_err()
    )
}

/// R5: a row that begins with empty cells keeps its columns, whatever separates them.
#[test]
fn a_row_with_an_empty_first_cell_is_not_shifted() {
    for by in [",", ";", "\t"] {
        let text = format!("part_number{by}name{by}mass_kg{by}mass_g\n{by}Side Plate{by}{by}50\n");
        let t = read(&text);
        let p = &t.parts[0];
        assert!(p.part_numbers.is_empty(), "{by:?}: {:?}", p.part_numbers);
        assert_eq!(p.names, ["Side Plate"], "{by:?}");
        assert_eq!(p.mass, Some(0.05), "{by:?}");
    }
    // Windows line ends, spaces around cells, and a blank row of separators.
    let t = read("part_number\tname\tmass_g\r\n\t Side Plate \t50\r\n\t\t\r\n");
    assert_eq!((t.parts.len(), t.parts[0].mass), (1, Some(0.05)));
}

/// A line that starts with # is a comment, always, as the template says. One that looks like a
/// row is named, so a part called "#10 spacer" is not lost without a word, and a cell that would
/// not be used is refused instead of dropped.
#[test]
fn rows_and_cells_are_not_dropped_without_a_message() {
    // The checkers' files: a comment before the header, one between rows, a row switched off.
    let t = read("#2023 season parts\npart_number,mass_kg\nTM-1,1\n#1 weigh these again\nTM-2,2\n");
    assert_eq!((t.parts.len(), t.skipped.len()), (2, 0));
    let t = read("label,part_number,name,catalog,kind,mass_g\n#2 in roller old,TM-0420,,,Wheel,999\n#old roller,TM-0421,,,Wheel,999\nPlate,TM-1,,,Structure,100\n");
    assert_eq!(
        t.parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
        ["Plate"]
    );
    assert_eq!(t.skipped, ["#2 in roller old,TM-0420,,,Wheel,999"]);
    // A part whose name starts with # is skipped and named; in quotes it is a row.
    let t = read("name,mass_g\n#10 spacer,50\n# a comment\n#Example,1\nX1,3\n");
    assert_eq!(
        t.parts
            .iter()
            .map(|p| p.names[0].as_str())
            .collect::<Vec<_>>(),
        ["X1"]
    );
    assert_eq!(t.skipped, ["#10 spacer,50"]);
    let t = read("name,mass_g\n\"#10 spacer\",50\nX1,3\n");
    assert_eq!(t.parts[0].names, ["#10 spacer"]);
    assert!(t.skipped.is_empty());
    // The list of guessed parts the app writes never starts a row with #, so it reads back.
    let odd = [team::Unknown {
        name: "#10 spacer".into(),
        part_number: None,
        count: 2,
        guessed: 0.1,
        volume: 3.,
        parts: vec![1, 2],
    }];
    let filled = team::unknown_csv(&odd, "Robot")
        .replace(",2,0.100,", ",2,0.100,")
        .lines()
        .map(|l| {
            if l.starts_with("10 spacer") {
                l.replacen(",,,", ",,Fastener,", 1)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let t = read(&filled);
    assert_eq!((t.parts.len(), t.skipped.len()), (1, 0), "{filled}");
    assert_eq!(t.parts[0].names, ["#10 spacer"]);
    // The template's own comments and examples stay comments, and it still says so.
    assert!(read(&team::template()).parts.is_empty());
    assert!(team::template().contains("Lines that start with # are skipped"));
    assert!(
        refused("part_number,kind,hardness_shore_a,wheel_width_mm\nTM-5,Wheel,35,50")
            .contains("without a wheel diameter")
    );
    assert!(refused("part_number,mass_kg,ratio\nTM-5,1,4")
        .contains("gives a ratio or teeth but not what the part is"));
    assert!(refused("part_number,mass_kg,teeth\nTM-5,1,40")
        .contains("gives a ratio or teeth but not what the part is"));
    // With what they need, the same cells are used.
    let t = read("part_number,kind,hardness_shore_a,wheel_diameter_mm\nTM-5,Wheel,35,60");
    let (s, _) = team::apply(&t, &drawn_with("Front roller", "TM-5"), &plain()).unwrap();
    assert_eq!(s.team[0].wheel.as_ref().unwrap().durometer, Some(35.));
}
fn drawn_with(name: &str, number: &str) -> frc_sim::cad::Assembly {
    let tmp = tempfile::tempdir().unwrap();
    let mut c = drawn();
    for p in &mut c.parts {
        p.part_number = (p.name == name).then(|| number.to_string());
    }
    c.write(tmp.path()).1
}
fn plain() -> frc_sim::cad::Setup {
    let tmp = tempfile::tempdir().unwrap();
    links::suggest(&drawn().write(tmp.path()).1)
}

/// R6: a motor row is always the built-in motor, so the joint it drives knows it.
#[test]
fn a_motor_row_with_a_kind_is_still_the_built_in_motor() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let t = read("part_number,name,catalog,kind,mass_g\n,TM-0001,neo,Motor,500\n");
    let (s, _) = team::suggest(&t, &a).unwrap();
    links::check(&a, &s).unwrap();
    let motor = a.parts.iter().position(|p| p.name == "TM-0001").unwrap() as u32;
    let mine = s.parts.iter().find(|p| p.part == motor).unwrap();
    assert_eq!(
        (mine.catalog.as_deref(), mine.mass),
        (Some("neo"), Some(0.5))
    );
    assert!(s.team.is_empty());
    let j = s.joints.iter().find(|j| j.name.contains("roller")).unwrap();
    assert_eq!(j.motor.as_deref(), Some("neo"));
    // What a motor row cannot mean is refused with its row.
    assert!(refused("name,catalog,ratio\nTM-0001,neo,5")
        .contains("a motor has no ratio or teeth of its own"));
    assert!(refused("name,catalog,kind\nTM-0001,neo,Gearbox")
        .contains("do not agree on whether this is a motor"));
    let wheel = parts::catalog()
        .entries
        .iter()
        .find(|e| e.kind == parts::Kind::Wheel)
        .unwrap();
    assert!(
        refused(&format!("name,catalog,kind\nTM-0001,{},Motor", wheel.id))
            .contains("do not agree on whether this is a motor")
    );
}

/// R4: a mass typed on a part that a row describes does not break the next load.
#[test]
fn a_mass_typed_on_a_team_part_keeps_the_catalog_usable() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let t = read(FILE);
    let (mut s, _) = team::suggest(&t, &a).unwrap();
    // As the app does it for every copy of the row: the mass is the user's, the part stays what
    // the row said it is.
    let mut ids = vec![];
    for p in s
        .parts
        .iter_mut()
        .filter(|p| p.team.as_deref() == Some("Roller 60 mm"))
    {
        p.mass = Some(0.5);
        p.team = None;
        ids.push(p.catalog.clone().unwrap());
    }
    assert_eq!(ids.len(), 2);
    links::check(&a, &s).unwrap();
    for _ in 0..2 {
        let (next, done) = team::apply(&t, &a, &s).unwrap();
        links::check(&a, &next).unwrap();
        assert_eq!(done.kept, 2);
        assert!(next.team.iter().any(|e| e.id == ids[0]));
        s = next;
    }
    // A catalog without that row at all: the entry the parts still name stays with the robot.
    let other = read("name,mass_kg\nNothing here,1\n");
    let (next, _) = team::apply(&other, &a, &s).unwrap();
    links::check(&a, &next).unwrap();
    assert!(next.team.iter().any(|e| e.id == ids[0]));
}

/// R10: a part a row left out comes back when the row is corrected or removed. One the user
/// left out stays out.
#[test]
fn leaving_out_by_a_row_is_undone_with_the_row() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let shelf = a.parts.iter().find(|p| p.name == "Shelf").unwrap().id;
    let tower = a.parts.iter().find(|p| p.name == "Tower").unwrap().id;
    let mut s = links::suggest(&a);
    s.parts.push(PartSetup {
        part: tower,
        mass: None,
        catalog: None,
        ignored: true,
        team: None,
        team_out: false,
        team_in: false,
    });
    let of = |s: &frc_sim::cad::Setup, id: u32| s.parts.iter().find(|p| p.part == id).cloned();
    let wrong = read("name,leave_out\nShelf,yes\nTower,yes\n");
    let (s1, _) = team::apply(&wrong, &a, &s).unwrap();
    let out = of(&s1, shelf).unwrap();
    assert!(out.ignored && out.team_out);
    // The row is corrected.
    let right = read("name,leave_out,mass_kg\nShelf,no,2\n");
    let (s2, _) = team::apply(&right, &a, &s1).unwrap();
    let back = of(&s2, shelf).unwrap();
    assert_eq!(
        (back.ignored, back.team_out, back.mass),
        (false, false, Some(2.))
    );
    // The row is removed: nothing is left of it.
    let none = read("name,mass_kg\nNothing here,1\n");
    let (s3, _) = team::apply(&none, &a, &s1).unwrap();
    assert!(of(&s3, shelf).is_none());
    // What the user left out is the user's through all of it.
    for s in [&s1, &s2, &s3] {
        let mine = of(s, tower).unwrap();
        assert!(mine.ignored && !mine.team_out, "{mine:?}");
    }
    // Applying is repeatable: the same file twice gives the same setup, and going back to the
    // first file gives the first result again.
    let json = |s: &frc_sim::cad::Setup| serde_json::to_value(s).unwrap();
    assert_eq!(json(&team::apply(&wrong, &a, &s1).unwrap().0), json(&s1));
    assert_eq!(json(&team::apply(&wrong, &a, &s2).unwrap().0), json(&s1));
    assert_eq!(json(&team::apply(&right, &a, &s3).unwrap().0), json(&s2));
}

/// A part the user puts back after a row left it out stays in when the catalog is applied again.
#[test]
fn a_part_put_back_after_a_row_left_it_out_stays_in() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let shelf = a.parts.iter().find(|p| p.name == "Shelf").unwrap().id;
    let t = read("name,leave_out\nShelf,yes\n");
    let (mut s, _) = team::apply(&t, &a, &links::suggest(&a)).unwrap();
    // What the page writes when the user puts it back.
    let mine = s.parts.iter_mut().find(|p| p.part == shelf).unwrap();
    assert!(mine.ignored && mine.team_out);
    (mine.ignored, mine.team_out, mine.team_in) = (false, false, true);
    links::check(&a, &s).unwrap();
    for _ in 0..2 {
        let (next, done) = team::apply(&t, &a, &s).unwrap();
        let mine = next.parts.iter().find(|p| p.part == shelf).unwrap();
        assert!(!mine.ignored && !mine.team_out && mine.team_in, "{mine:?}");
        assert_eq!(done.put_back, ["Shelf"]);
        s = next;
    }
    // Without the row there is nothing left to remember.
    let (next, done) = team::apply(&read("name,mass_kg\nNothing here,1\n"), &a, &s).unwrap();
    assert!(next.parts.iter().all(|p| p.part != shelf) && done.put_back.is_empty());
}

/// Loading the catalog says what it makes of the joints: one without a motor gets the team's
/// motor that the CAD gears it to, and one that has another motor is named and left alone.
#[test]
fn applying_the_catalog_fills_or_names_joint_motors() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, a) = drawn().write(tmp.path());
    let t = read(FILE);
    // Set up without the catalog: nobody knew TM-0001 is a motor.
    let plain = links::suggest(&a);
    let front = |s: &frc_sim::cad::Setup| {
        s.joints
            .iter()
            .find(|j| j.name == "Front roller")
            .unwrap()
            .clone()
    };
    assert!(front(&plain).motor.is_none());
    let (s, done) = team::apply(&t, &a, &plain).unwrap();
    let (want, _) = team::suggest(&t, &a).unwrap();
    assert_eq!(
        (front(&s).motor, front(&s).ratio),
        (front(&want).motor, front(&want).ratio)
    );
    assert_eq!(front(&s).motor.as_deref(), Some("neo"));
    assert!(
        done.joints_set.iter().any(|j| j == "Front roller"),
        "{:?}",
        done.joints_set
    );
    assert!(done.joints_differ.is_empty());
    // A joint that has another motor, as after a revision carried over without the catalog.
    let mut kept = s.clone();
    for j in kept.joints.iter_mut().filter(|j| j.name == "Front roller") {
        (j.motor, j.ratio) = (Some("kraken-x60".into()), Some(20.));
    }
    let (next, done) = team::apply(&t, &a, &kept).unwrap();
    assert_eq!(front(&next).motor.as_deref(), Some("kraken-x60"));
    let line = done
        .joints_differ
        .iter()
        .find(|l| l.starts_with("Front roller: the joint has"))
        .expect("named");
    assert!(
        line.contains("at 20 : 1")
            && line.contains(&format!("at {} : 1", front(&want).ratio.unwrap())),
        "{line}"
    );
    assert!(done.joints_set.is_empty());
}
