//! The parts catalog: the data file, the units in it, and what names and boxes are taken for.
use frc_sim::cad::parts::{catalog, density, motor, recognize, Basis, Entry, Kind};
use std::collections::HashSet;

/// A name with nothing known about its size.
fn named(name: &str) -> Option<&'static Entry> {
    recognize(name, None, [0.; 3], 0.)
}
fn id(name: &str) -> &'static str {
    named(name).map_or("nothing", |e| &e.id)
}

#[test]
fn data_is_complete_and_says_where_it_is_from() {
    let c = catalog();
    assert_eq!(c.version, 1);
    let mut ids = HashSet::new();
    for e in &c.entries {
        assert!(ids.insert(&e.id), "{} twice", e.id);
        assert!(e.source.starts_with("https://"), "{} has no source", e.id);
        assert!(!e.patterns.is_empty() && !e.label.is_empty(), "{}", e.id);
        // Grams or pounds left in the file would land outside this range.
        if let Some(m) = e.mass {
            assert!((0.004..=6.5).contains(&m), "{} weighs {m} kg", e.id);
        }
        // An estimate with a figure has to explain it.
        if e.basis == Basis::Estimate && e.mass.is_some() {
            assert!(e.note.is_some(), "{} guesses without saying why", e.id);
        }
        if e.basis == Basis::Vendor {
            let states = e.mass.is_some() || !e.ratios.is_empty();
            assert!(states, "{} is vendor data without a figure", e.id);
        }
        for r in &e.ratios {
            assert!((1. ..=100.).contains(&r.ratio), "{} {}", e.id, r.label);
        }
        if let Some(w) = &e.wheel {
            assert!((0.02..=0.26).contains(&w.diameter), "{}", e.id);
            assert!(w.width.is_none_or(|x| (0.01..=0.06).contains(&x)));
            assert!(w.durometer.is_none_or(|a| (20. ..=99.).contains(&a)));
        }
        if let Some(s) = e.size {
            assert!(
                s[0] >= s[1] && s[1] >= s[2] && s[2] > 0.005 && s[0] < 0.4,
                "{}",
                e.id
            );
        }
        assert_eq!(c.entry(&e.id).unwrap().id, e.id);
    }
    // Every motor the bench can name is a part, apart from the FOC variants of the same part.
    for m in &c.motors {
        let part = c.entry(m.id.trim_end_matches("-foc"));
        let part = part.unwrap_or_else(|| panic!("{} has no entry", m.id));
        assert_eq!(part.kind, Kind::Motor);
        assert_eq!(part.mass, m.mass, "{}", m.id);
    }
    for text in c
        .entries
        .iter()
        .flat_map(|e| e.note.iter().chain([&e.label]))
        .chain(c.motors.iter().flat_map(|m| m.note.iter()))
    {
        assert!(!text.contains('\u{2014}'), "{text}");
    }
}

#[test]
fn motor_figures_agree_with_the_published_peak_power() {
    let mut checked = 0;
    for m in &catalog().motors {
        assert!((5. ..=12.).contains(&m.volts), "{}", m.id);
        assert!((1. ..=700.).contains(&m.stall_current), "{}", m.id);
        assert!(
            (10. ..=2500.).contains(&m.free_speed),
            "{} is {} rad/s: rpm?",
            m.id,
            m.free_speed
        );
        // A linear motor peaks at half its stall torque and half its free speed.
        if let Some(p) = m.peak_power {
            let got = m.stall_torque * m.free_speed / 4.;
            assert!((got / p - 1.).abs() < 0.05, "{}: {got} W, not {p} W", m.id);
            checked += 1;
        }
        // An ideal motor gives 1 here, a small one or one with a gearbox less. Published stall
        // figures are extrapolated and can be up
        // a quarter high (the NEO). A wrong unit is off by far more.
        let ideal = m.stall_torque * m.free_speed / (m.volts * m.stall_current);
        assert!((0.25..1.3).contains(&ideal), "{}: {ideal}", m.id);
        assert!(m.rotor_inertia.is_none_or(|i| (1e-7..1e-3).contains(&i)));
    }
    assert!(checked >= 12, "only {checked} motors publish a peak power");
}

#[test]
fn the_motor_model_meets_the_published_points() {
    for m in &catalog().motors {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3 * b.abs().max(1e-2);
        let (torque, amps) = m.torque(m.volts, 0., None);
        assert!(close(torque, m.stall_torque) && close(amps, m.stall_current));
        let (torque, amps) = m.torque(m.volts, m.free_speed, None);
        assert!(torque.abs() < 2e-3 * m.stall_torque, "{}: {torque}", m.id);
        assert!((amps - m.free_current).abs() < 0.02 * m.free_current.max(1.));
        // The limit holds in both directions, and a shorted motor brakes.
        assert!(m.torque(m.volts, 0., 20.).1 <= 20.);
        assert!(close(m.torque(-m.volts, 0., 2.).0, -2. * m.kt()));
        assert!(m.torque(0., m.free_speed / 2., None).0 < 0.);
    }
    let x60 = motor("kraken-x60").unwrap();
    assert!((x60.kt() - 7.157 / 374.4).abs() < 1e-6);
    assert!((x60.resistance() - 12. / 374.4).abs() < 1e-6);
    assert!(motor("kraken").is_none());
}

/// Most swerve ratios were read from pictures. The options of one stage differ only in the pinion,
/// so ratio times pinion teeth is the same number for all of them, which a misread digit breaks.
#[test]
fn swerve_ratios_follow_their_pinions() {
    let mut checked = 0;
    for e in catalog().entries.iter().filter(|e| e.kind == Kind::Swerve) {
        let mut stages: Vec<(&str, f32)> = Vec::new();
        for r in &e.ratios {
            // "X1 10t" is a stage and its pinion, "12t/18t" a pinion and the stage it drives.
            let split = r.label.split_once(' ').or(r.label.split_once('/'));
            let Some((a, b)) = split else { continue };
            let teeth = |x: &str| x.strip_suffix('t').and_then(|x| x.parse::<f32>().ok());
            let (stage, pinion) = match (teeth(a), teeth(b)) {
                (Some(p), _) => (b, p),
                (_, Some(p)) => (a, p),
                _ => continue,
            };
            let product = r.ratio * pinion;
            match stages.iter().find(|s| s.0 == stage) {
                Some(s) => {
                    assert!((product / s.1 - 1.).abs() < 0.004, "{} {}", e.id, r.label);
                    checked += 1;
                }
                None => stages.push((stage, product)),
            }
        }
    }
    assert!(checked > 60, "only {checked}");
}

#[test]
fn names_people_write_are_recognized() {
    for (name, want) in [
        ("WCP-0940 Kraken X60", "kraken-x60"),
        ("kraken x60 <2>", "kraken-x60"),
        ("KRAKEN_X60-3", "kraken-x60"),
        ("KrakenX60:1", "kraken-x60"),
        ("Kraken X44 Brushless Motor", "kraken-x44"),
        ("Minion (2)", "minion"),
        ("Falcon 500 Brushless Motor (V3) (Cut Shaft)", "falcon-500"),
        ("NEO Brushless Motor V1.1", "neo"),
        ("NEO 2.0 Brushless Motor", "neo-2"),
        // The second copy of a NEO is not a NEO 2.0.
        ("NEO <2>", "neo"),
        ("neo550", "neo-550"),
        ("NEO Vortex <4>", "neo-vortex"),
        ("Mini CIM Motor", "mini-cim"),
        ("CIM", "cim"),
        ("SDS MK4i Swerve Module, Falcons", "sds-mk4i"),
        ("MK4n-L2+ (Kraken X60)", "sds-mk4n"),
        ("SDS MK5n Top Assembly (A)", "sds-mk5n"),
        ("WCP Swerve X2S", "wcp-swerve-x2s"),
        ("Simplified MAXSwerve Module", "rev-maxswerve"),
        ("Thrifty Swerve", "thrifty-swerve"),
        ("Swerve Module", "swerve-module"),
        (
            "2\" Flex Wheel (45A, 1\" Wide, 1/2\" Hex Bore)",
            "wcp-flex-2x1-45a",
        ),
        (
            "2\" Flex Wheel (45A, 1/2\" Wide, 1/2\" Hex Bore)",
            "wcp-flex-2x0.5-45a",
        ),
        ("4in Compliant Wheel 40A", "am-compliant-4x1"),
        ("Colson 4 x 1.5", "wcp-colson-4x1.5"),
        (
            "4\" HiGrip Wheel (60A, 1.125\" Bearing Bore)",
            "am-higrip-4",
        ),
        ("100mm wheel", "wheel-4"),
        ("MAX 90 Degree Gearbox (REV)", "rev-max-90"),
        ("MAXPlanetary (REV)", "rev-maxplanetary"),
        (
            "84T Aluminum Spur Gear (20 DP, 1/2\" Hex Bore)",
            "gear-20dp-84t",
        ),
        ("24t HTD 5mm Pulley", "pulley-htd-5mm-24t"),
        (
            "36t Aluminum Pulley (GT2 3mm, 9mm Wide)",
            "pulley-gt2-3mm-36t",
        ),
        ("22t Sprocket (#25, 1/2\" Hex Bore)", "sprocket-25-22t"),
        ("16t Aluminum Plate Sprocket (#35)", "sprocket-35-16t"),
        ("HTD 5mm Belt 100T x 9mm", "belt-htd-5mm-100t"),
        ("FR8ZZ-Hex Bearing", "bearing"),
        ("1/2\" Hex Shaft x 14.5\"", "hex-shaft"),
        ("2x1x.125 Tube", "tube-2x1"),
        ("#10-32 x 1-1/2\" L BHCS (Steel, Black Oxide)", "screw"),
        ("91251A542", "screw"),
        ("roboRIO 2.0", "roborio"),
        ("Power Distribution Hub (PDH)", "rev-pdh"),
        ("PDP 2.0", "ctre-pdp-2"),
        ("SPARK MAX-2", "spark-max"),
        ("CANcoder:3", "cancoder"),
        ("Pigeon 2.0", "pigeon-2"),
        ("Limelight 4 Camera", "limelight-4"),
        ("120A Main Breaker", "main-breaker"),
        ("Robot Battery", "battery-frc"),
        ("Bumper Front Left", "bumper"),
    ] {
        assert_eq!(id(name), want, "{name}");
    }
}

#[test]
fn part_numbers_are_found_with_any_punctuation() {
    for (name, number, want) in [
        ("Part 1", "WCP-0940", "kraken-x60"),
        ("Part 1", "wcp 0940", "kraken-x60"),
        ("REV-21-1650", "", "neo"),
        ("217-6515 <3>", "", "falcon-500"),
        ("am-2256_blue", "", "am-higrip-4"),
        // One number for a whole family: the name gives the size.
        (
            "5\" Star Flex Wheel (45A)",
            "WCP-0338",
            "wcp-star-flex-5x0.5-45a",
        ),
        ("Import 7", "REV-21-1650 Rev B", "neo"),
        // A number that is not in the catalog leaves the name to decide.
        ("Kraken X60", "TEAM-0042", "kraken-x60"),
    ] {
        let number = Some(number).filter(|n| !n.is_empty());
        let got = recognize(name, number, [0.; 3], 0.).map(|e| e.id.as_str());
        assert_eq!(got, Some(want), "{name} / {number:?}");
    }
}

#[test]
fn parts_that_only_mention_a_motor_are_not_motors() {
    let names = [
        "plate",
        "motor mount",
        "Motor",
        "Motor Controller",
        "Kraken Mount",
        "KrakenPlate",
        "Kraken X60 Mounting Plate",
        "Kraken X60 Spacer",
        "Kraken Shaft Retention Bolt",
        "Kraken X60 Pinion Gear 10T",
        "Kraken X44 Cap",
        "KrakenX60 Heatsink",
        "Kraken Cable Clip",
        "Plate for Kraken X60",
        "Spacer (Kraken X60)",
        "Intake Plate w/ NEO 550",
        "Falcon 500 Mount Plate",
        "Falcon Spline Pinion 14T",
        "Falcon Wing",
        "NEO Pinion 12T",
        "NEO 550 Mount",
        "NEO Encoder Cable",
        "NEO Shaft Key",
        "Neoprene Pad",
        "Neon Sign",
        "CIM Gearbox Plate",
        "CIMcoder",
        "CIM Motor Bolt",
        "3 CIM Ball Shifter",
        "Mini CIM spacer",
        "Minion Bracket",
        "Minions Banner",
        "Minion Shaft Adapter",
        "Bag",
        "Bagel holder",
        "Bag Motor Mount",
        "Vortex Shaft",
        "Vortex Generator",
        "775pro Mounting Plate",
        "775 Motor Plate",
        "RS550 Pinion",
        "Window Motor Bracket",
        "X60 cover",
        "Motor Shroud",
        "Motor Pulley 24T HTD5",
        "Swerve Motor Guard",
        "Motor Side Plate",
        "Talon FX Cable",
        "Falcon Bearing Block",
        "Drivetrain",
        "Superstructure",
        "Part 1",
        "Imported",
        "Robot",
    ];
    assert!(names.len() >= 40);
    for name in names {
        let kind = named(name).map(|e| e.kind);
        assert_ne!(kind, Some(Kind::Motor), "{name}");
    }
    // The same care for the other costly mistakes.
    for (name, not) in [
        ("MK4i Mounting Bracket", Kind::Swerve),
        ("MK4i Bevel Gear", Kind::Swerve),
        ("Swerve Cover", Kind::Swerve),
        ("Battery Mount", Kind::Battery),
        ("Battery Strap", Kind::Battery),
        ("Limelight Mount", Kind::Electronics),
        ("roboRIO Plate", Kind::Electronics),
        ("Wheel Hub", Kind::Wheel),
        ("Wheel Spacer", Kind::Wheel),
        ("Gear Cover", Kind::Gear),
        ("Bearing Block", Kind::Bearing),
        ("Gearbox Plate 1", Kind::Gearbox),
    ] {
        assert_ne!(named(name).map(|e| e.kind), Some(not), "{name}");
    }
}

#[test]
fn the_box_picks_between_sizes_and_rejects_the_absurd() {
    let at = |name: &str, size: [f32; 3]| {
        recognize(name, None, size, size.iter().product::<f32>() * 0.5).map(|e| e.id.as_str())
    };
    // Both krakens go by the short name. Any axis order will do.
    assert_eq!(at("Kraken", [0.06, 0.11, 0.0635]), Some("kraken-x60"));
    assert_eq!(at("Kraken", [0.044, 0.047, 0.075]), Some("kraken-x44"));
    assert_eq!(at("Kraken", [0.001, 0.001, 0.001]), None);
    assert_eq!(at("Kraken X60", [1.2, 0.8, 0.3]), None);
    assert_eq!(at("CIM", [0.01, 0.01, 0.002]), None);
    // A part turned in the assembly has a larger box, up to its diagonal.
    assert_eq!(at("Kraken X60", [0.115, 0.115, 0.063]), Some("kraken-x60"));
    // A wheel without a size in its name is measured.
    let four = [0.1016, 0.1016, 0.0254];
    assert_eq!(at("Compliant Wheel", four), Some("am-compliant-4x1"));
    assert_eq!(at("Wheel", four), Some("wheel-4"));
    assert_eq!(at("4in Compliant Wheel", four), Some("am-compliant-4x1"));
    assert_eq!(at("4in Compliant Wheel", [0.02, 0.02, 0.01]), None);
    assert_eq!(
        at("Compliant Wheel", [0.3, 0.3, 0.05]),
        Some("am-compliant")
    );
    // Half an inch or one inch wide weigh differently.
    let wide = [0.0508, 0.0254, 0.0508];
    let narrow = [0.0508, 0.0508, 0.0127];
    assert_eq!(at("Flex Wheel 45A", wide), Some("wcp-flex-2x1-45a"));
    assert_eq!(at("Flex Wheel 45A", narrow), Some("wcp-flex-2x0.5-45a"));
    // Tooth count, pitch and diameter have to agree: 60 teeth at 20 DP is 3.1 inches.
    let gear = [0.0787, 0.0787, 0.0127];
    assert_eq!(at("60T 20DP Gear", gear), Some("gear-20dp-60t"));
    assert_ne!(at("20T 20DP Gear", gear), Some("gear-20dp-20t"));
    // A part number does not get past the box either.
    let tiny = recognize("Part", Some("WCP-0940"), [0.001; 3], 1e-9);
    assert!(tiny.is_none());
}

/// Names and boxes as real robots spell them. A match carries a vendor weight, so a wrong one is
/// kilograms that are not there.
#[test]
fn a_piece_of_a_product_is_not_the_product() {
    let at = |name: &str, size: [f32; 3], volume: f32| {
        recognize(name, None, size, volume).map(|e| (e.id.as_str(), e.mass))
    };
    let mass = |name: &str, size: [f32; 3], volume: f32| at(name, size, volume).and_then(|m| m.1);
    // A plate of a swerve module, in the configuration for Falcon motors.
    let plate = "MK4i Master Part_Default Falcon 500 Config";
    assert_eq!(mass(plate, [0.17, 0.17, 0.008], 33e-6), None);
    assert_eq!(mass(plate, [0.164, 0.164, 0.009], 40e-6), None);
    assert_eq!(mass("SDS MK4i Module", [0.17, 0.17, 0.02], 100e-6), None);
    // The body of that module, wide both ways. A motor is not, even at 45 degrees with a long shaft.
    assert_eq!(mass(plate, [0.189, 0.134, 0.189], 148e-6), None);
    assert_eq!(
        mass("Falcon 500", [0.145, 0.145, 0.06], 200e-6),
        Some(0.567)
    );
    // What holds a cable into a motor controller.
    assert_eq!(
        mass("SPARKMAX_CABLE_LOCK", [0.083, 0.03, 0.029], 9e-6),
        None
    );
    // The whole motor, saved with its terminal cover on: the box says so. The cover alone is not.
    let cover = "WCP-0940_Terminal Cover";
    let motor = at(cover, [0.112, 0.066, 0.06], 200e-6);
    assert_eq!(motor.map(|m| m.0), Some("kraken-x60"));
    assert_eq!(mass(cover, [0.06, 0.03, 0.012], 5e-6), None);
    assert_eq!(
        mass("WCP-0940 Mounting Plate", [0.11, 0.0635, 0.006], 30e-6),
        None
    );
}

#[test]
fn a_large_robot_is_named_quickly_and_the_same_every_time() {
    let names = [
        "Kraken X60 <1>",
        "#10-32 x 1/2\" L SHCS (Steel, Black Oxide)",
        "Intake Side Plate Left",
        "2\" Flex Wheel (45A, 1\" Wide, 1/2\" Hex Bore)",
        "84T Aluminum Spur Gear (20 DP)",
        "Part 12",
        "SDS MK4i Swerve Module (Kraken X60)",
        "0.196\" ID x 3/8\" OD x 0.5\" Aluminum Spacer",
        "1/2\" Hex Bore Bearing (1.125\" OD, 0.313\" WD, Sealed, Flanged)",
        "Elevator Carriage Weldment",
    ];
    let _ = catalog();
    let start = std::time::Instant::now();
    let run = || -> Vec<Option<&str>> {
        (0..5000)
            .map(|i| recognize(names[i % names.len()], Some("P-100"), [0.; 3], 0.))
            .map(|e| e.map(|e| e.id.as_str()))
            .collect()
    };
    let first = run();
    let took = start.elapsed();
    assert_eq!(first, run());
    assert!(took.as_millis() < 1000, "5000 parts took {took:?}");
}

#[test]
fn odd_input_does_no_harm() {
    for name in [
        "",
        " ",
        "()",
        "<>",
        "((((",
        "))))",
        ".",
        "..5",
        "1/",
        "1/0",
        "1-1/8",
        "\u{201d}",
        "4\u{2033} wheel",
        "\u{7535}\u{673a}",
        "Kraken\u{ae} X60",
        "99999999999999999999999999T gear",
        "w/",
        "/w/w/",
        "#",
        "+++",
        "1 1/2 1 1/2 in",
        "x",
        "?",
        "9????A???",
        "-1",
        "0.0in wheel",
        "1e9 in wheel",
    ] {
        let _ = recognize(name, Some(name), [0.1, 0.1, 0.02], 1e-5);
        let _ = density(name);
    }
    assert_eq!(id("Kraken\u{ae} X60"), "kraken-x60");
    assert_eq!(id("4\u{2033} wheel"), "wheel-4");
    let nan = recognize("Kraken X60", None, [f32::NAN; 3], f32::NAN);
    assert_eq!(nan.unwrap().id, "kraken-x60");
}

#[test]
fn materials_from_cad_have_a_density() {
    for (name, want) in [
        ("6061-T6 (SS)", 2700.),
        ("Aluminum - 6061", 2700.),
        ("5052-H32", 2680.),
        ("5052 Aluminum", 2680.),
        ("7075-T6 (SN)", 2810.),
        ("Aluminum", 2700.),
        ("1060 Alloy", 2700.),
        ("Polycarbonate", 1200.),
        ("PC High Viscosity", 1200.),
        ("Lexan", 1200.),
        ("HDPE", 955.),
        ("PE High Density", 955.),
        (
            "Delrin 2700 NC010, Low Viscosity Acetal Copolymer (SS)",
            1410.,
        ),
        ("Acetal", 1410.),
        ("4130 Steel, annealed", 7850.),
        ("AISI 1020", 7850.),
        ("Plain Carbon Steel", 7850.),
        ("Alloy Steel (SS)", 7850.),
        ("AISI 304", 8000.),
        ("Stainless Steel", 8000.),
        ("Steel, stainless", 8000.),
        ("PLA", 1240.),
        ("PLA+", 1240.),
        ("PLA-CF", 1220.),
        ("ABS", 1040.),
        ("PETG", 1270.),
        ("PETG (HF)", 1270.),
        ("Nylon 6/6", 1140.),
        ("Nylon 6/10", 1140.),
        ("PA6-CF", 1150.),
        ("TPU 95A", 1210.),
        ("Onyx", 1200.),
        ("Carbon Fiber", 1600.),
        ("Carbon Fiber Nylon", 1150.),
        ("Plywood", 680.),
        ("Baltic Birch", 680.),
        ("Brass", 8500.),
        ("Titanium Ti-6Al-4V", 4430.),
        ("Copper", 8960.),
        ("Acrylic", 1190.),
        ("ASA", 1070.),
        ("Neoprene", 1230.),
        ("G10", 1850.),
        ("UHMW", 935.),
    ] {
        assert_eq!(density(name), Some(want), "{name}");
    }
    for name in [
        "",
        "Material <not specified>",
        "Generic",
        "Plate",
        "Custom",
        "Unobtainium",
        "Default",
        "Black",
        "Placeholder",
        "Alarm",
    ] {
        assert_eq!(density(name), None, "{name}");
    }
    assert!(catalog()
        .materials
        .iter()
        .all(|m| (20. ..20000.).contains(&m.density)));
}

/// Reads "name, tab, part number" lines from PARTS_NAMES and prints what each is taken for:
/// `PARTS_NAMES=names.tsv cargo test --release -p frc-sim --test parts -- --ignored --nocapture`.
#[test]
#[ignore = "needs PARTS_NAMES, a list of CAD names (see docs/PARTS_CATALOG.md)"]
fn names_from_file() {
    let _ = catalog();
    let text = std::fs::read_to_string(std::env::var("PARTS_NAMES").unwrap()).unwrap();
    for line in text.lines() {
        let (name, number) = line.split_once('\t').unwrap_or((line, ""));
        let by_name = id(name);
        let both = recognize(name, Some(number), [0.; 3], 0.).map_or("nothing", |e| &e.id);
        println!("{by_name}\t{both}\t{name}\t{number}");
    }
}
