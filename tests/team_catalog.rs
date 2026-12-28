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
