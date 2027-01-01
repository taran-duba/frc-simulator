//! Calibration profiles, apply/export and model validation (docs/FIDELITY_SPEC.md sections
//! 2.4, 4 and 5).
//!
//! All data is SYNTHETIC: seasons/range.json is a synthetic exercise and the profiles and
//! datasets in tests/fixtures/calibration/ are generated test data (see tests/telemetry.rs).
//! Nothing here uses or claims real robot measurements.
use frc_sim::calibration::{self, apply, check, Profile, Provenance};
use frc_sim::model::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn range() -> Season {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}
/// The range robot with every mechanism switched on: equipment block and an arm.
fn equipped() -> Season {
    let mut s = range();
    let r = &mut s.robots[0];
    r.equipment = Some(
        serde_json::from_value(
            json!({"intake":true,"shooter":true,"place":true,"climb":true,
            "intake_edge":"Front","intake_width":null,"transfer_ticks":0,"elevation_spread":0.0}),
        )
        .unwrap(),
    );
    r.arm = Some(Arm {
        reach: 0.5,
        height: 1.0,
        lift: 0.3,
        ticks: 50,
        stroke: None,
        place_ticks: None,
    });
    s.validate().unwrap();
    s
}
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/calibration")
            .join(name),
    )
    .unwrap()
}
fn example() -> Profile {
    calibration::load(&fixture("example-profile.json"))
        .unwrap()
        .0
}
fn fitted() -> Profile {
    calibration::load(&fixture("fitted-profile.json"))
        .unwrap()
        .0
}
/// A profile from a JSON body (format, version, id and name filled in).
fn profile(body: Value) -> Profile {
    let mut doc =
        json!({"format":"fieldlab-calibration","version":1,"id":"t","name":"SYNTHETIC test"});
    for (k, v) in body.as_object().unwrap() {
        doc[k] = v.clone();
    }
    serde_json::from_value(doc).unwrap()
}
fn error(p: &Profile) -> String {
    calibration::check(p).unwrap_err().to_string()
}
/// Leaf paths where two JSON documents differ.
fn diff(a: &Value, b: &Value, path: String, out: &mut BTreeSet<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                diff(
                    x.get(k).unwrap_or(&Value::Null),
                    y.get(k).unwrap_or(&Value::Null),
                    format!("{path}/{k}"),
                    out,
                );
            }
        }
        _ if a != b => {
            out.insert(path);
        }
        _ => {}
    }
}
fn changed(a: &Robot, b: &Robot) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    diff(&json!(a), &json!(b), String::new(), &mut out);
    out
}

#[test]
fn unit_conversions_match_hand_computed_values() {
    let c = calibration::check(&example()).unwrap();
    let si = |q: &str| c.conversions.iter().find(|x| x.quantity == q).unwrap().si;
    // 121.25 lb × 0.45359237 kg/lb = 54.9980748625 kg.
    assert!((si("mass") - 54.998_074_862_5).abs() < 1e-9);
    // 13.12 ft/s × 0.3048 = 3.998976 m/s.
    assert!((si("max_speed") - 3.998_976).abs() < 1e-12);
    // 343.8 deg/s × π/180 = 6.000441968... rad/s.
    assert!((si("max_yaw_rate") - 343.8 * std::f64::consts::PI / 180.).abs() < 1e-12);
    assert!((si("response_delay") - 0.063).abs() < 1e-12);
    assert!((si("intake.success") - 0.85).abs() < 1e-12);
    // SI spellings are not reported as conversions.
    assert!(c
        .conversions
        .iter()
        .all(|x| x.unit != "kg" && x.unit != "s"));
    // Inches, feet, degrees and ft/s² on a curve.
    let p = profile(
        json!({"sources":[{"id":"s","kind":"Measurement"}],"drivetrain":{
        "com_z":{"value":-2,"unit":"in","provenance":"Measured","source":"s"},
        "com_x":{"value":0.25,"unit":"ft","provenance":"Measured","source":"s"},
        "accel_curve":{"points":[[0,20],[10,10]],"unit":["ft/s","ft/s^2"],"provenance":"Estimated"}},
        "mechanisms":{"shooter":{"elevation":{"value":45,"unit":"deg","provenance":"Estimated"}}}}),
    );
    let c = calibration::check(&p).unwrap();
    let si = |q: &str| c.conversions.iter().find(|x| x.quantity == q).unwrap().si;
    assert!((si("com_z") + 0.0508).abs() < 1e-12);
    assert!((si("com_x") - 0.0762).abs() < 1e-12);
    assert!((si("shooter.elevation") - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
    assert!((si("accel_curve[0][1]") - 6.096).abs() < 1e-12);
    assert!((si("accel_curve[1][0]") - 3.048).abs() < 1e-12);
}

#[test]
fn validation_rejects_each_class_of_bad_input() {
    let code = |bytes: &[u8]| calibration::load(bytes).unwrap_err().to_string();
    assert!(code(b"not json").starts_with("E_CAL_FORMAT"));
    assert!(code(br#"{"format":"other","version":1}"#).starts_with("E_CAL_FORMAT"));
    assert!(code(br#"{"format":"fieldlab-calibration","version":2}"#).starts_with("E_CAL_VERSION"));
    let mut doc: Value = serde_json::from_slice(&fixture("example-profile.json")).unwrap();
    doc["drivetrain"]["wheel_count"] = json!({"value":4,"unit":"1","provenance":"Measured"});
    assert!(code(doc.to_string().as_bytes()).starts_with("E_CAL_UNKNOWN"));
    let mut doc: Value = serde_json::from_slice(&fixture("example-profile.json")).unwrap();
    doc["colour"] = json!("red");
    assert!(code(doc.to_string().as_bytes()).starts_with("E_CAL_UNKNOWN"));
    assert!(code(&vec![b' '; (calibration::MAX_BYTES + 1) as usize]).starts_with("E_CAL_LIMIT"));

    let q = |value: Value, unit: &str, provenance: &str| json!({"value":value,"unit":unit,"provenance":provenance});
    let one = |name: &str, quantity: Value| {
        profile(json!({"sources":[{"id":"s","kind":"Measurement"}],"drivetrain":{name: quantity}}))
    };
    let cases = [
        (
            "E_CAL_UNIT",
            one("mass", q(json!(50), "stone", "Estimated")),
        ),
        ("E_CAL_UNIT", one("mass", q(json!(50), "ft", "Estimated"))),
        ("E_CAL_SOURCE", one("mass", q(json!(50), "kg", "Measured"))),
        (
            "E_CAL_SOURCE",
            one(
                "mass",
                json!({"value":50,"unit":"kg","provenance":"Fitted","source":"nope"}),
            ),
        ),
        ("E_CAL_EMPTY", one("mass", q(Value::Null, "kg", "Default"))),
        ("E_CAL_RANGE", one("mass", q(json!(500), "lb", "Estimated"))),
        ("E_CAL_RANGE", one("mass", q(json!(0.5), "kg", "Estimated"))),
        (
            "E_CAL_RANGE",
            one("response_delay", q(json!(0.6), "s", "Estimated")),
        ),
        (
            "E_CAL_RANGE",
            one("max_speed", q(json!(40), "ft/s", "Estimated")),
        ),
        (
            "E_CAL_UNCERTAINTY",
            one(
                "mass",
                json!({"value":50,"unit":"kg","provenance":"Estimated","uncertainty":{"Range":{"low":51,"high":52}}}),
            ),
        ),
        (
            "E_CAL_UNCERTAINTY",
            one(
                "mass",
                json!({"value":50,"unit":"kg","provenance":"Estimated","uncertainty":{"Sd":{"sd":-1}}}),
            ),
        ),
        (
            "E_CAL_UNCERTAINTY",
            one(
                "brake_decel",
                json!({"value":5,"unit":"m/s^2","provenance":"Estimated","uncertainty":{"Range":{"low":-1,"high":6}}}),
            ),
        ),
        (
            "E_CAL_TEXT",
            one(
                "mass",
                json!({"value":50,"unit":"kg","provenance":"Estimated","samples":0}),
            ),
        ),
        (
            "E_CAL_RANGE",
            one(
                "accel_curve",
                json!({"points":[[0.5,3],[1,2]],"unit":["m/s","m/s^2"],"provenance":"Estimated"}),
            ),
        ),
        (
            "E_CAL_RANGE",
            one(
                "accel_curve",
                json!({"points":[[0,0],[1,2]],"unit":["m/s","m/s^2"],"provenance":"Estimated"}),
            ),
        ),
        (
            "E_CAL_RANGE",
            one(
                "accel_curve",
                json!({"points":[[0,3],[1,2],[1,1]],"unit":["m/s","m/s^2"],"provenance":"Estimated"}),
            ),
        ),
        (
            "E_CAL_UNIT",
            one(
                "accel_curve",
                json!({"points":[[0,3],[1,2]],"unit":["mph","m/s^2"],"provenance":"Estimated"}),
            ),
        ),
        (
            "E_CAL_EMPTY",
            one(
                "accel_curve",
                json!({"points":[],"unit":["m/s","m/s^2"],"provenance":"Default"}),
            ),
        ),
        (
            "E_CAL_SOURCE",
            one(
                "accel_curve",
                json!({"points":[[0,3],[1,2]],"unit":["m/s","m/s^2"],"provenance":"Fitted"}),
            ),
        ),
    ];
    for (expected, p) in cases {
        let e = error(&p);
        assert!(e.starts_with(expected), "{expected}: {e}");
    }
    // Counts must be whole and probabilities stay probabilities.
    let p = profile(
        json!({"mechanisms":{"storage":{"capacity":{"value":3.5,"unit":"pieces","provenance":"Estimated"}},
        "intake":{"success":{"value":120,"unit":"%","provenance":"Estimated"}}}}),
    );
    let e = error(&p);
    assert!(
        e.contains("storage.capacity") && e.contains("intake.success"),
        "{e}"
    );
    // Non-finite values cannot come from JSON but are refused in a built profile.
    let mut p = one("mass", q(json!(50), "kg", "Estimated"));
    p.drivetrain.as_mut().unwrap().mass.as_mut().unwrap().value = Some(f64::NAN);
    assert!(error(&p).starts_with("E_CAL_VALUE"));
    // Sources: ids unique and valid, hashes are 64 lowercase hex digits.
    let p = profile(json!({"sources":[{"id":"s","kind":"Other"},{"id":"s","kind":"Other"}]}));
    assert!(error(&p).starts_with("E_CAL_SOURCE"));
    let p = profile(json!({"sources":[{"id":"s","kind":"Other","file_sha256":"ABC"}]}));
    assert!(error(&p).starts_with("E_CAL_SOURCE"));
    let mut p = example();
    p.id = "bad id!".into();
    assert!(error(&p).starts_with("E_CAL_ID"));
    // Every problem is listed, not only the first.
    let p = profile(
        json!({"drivetrain":{"mass":q(json!(500),"kg","Measured"),"traction":q(json!(1),"N","Default")}}),
    );
    let e = error(&p);
    assert!(e.contains("and 2 more"), "{e}");
}

#[test]
fn the_template_lists_every_quantity_and_does_not_validate() {
    let t = calibration::template();
    let names: BTreeSet<&str> = t.entries().into_iter().map(|(n, _)| n).collect();
    let all: BTreeSet<&str> = calibration::QUANTITIES.iter().map(|s| s.name).collect();
    assert_eq!(names, all);
    assert!(t.curve().is_some());
    assert!(t.entries().iter().all(|(_, q)| q.value.is_none()
        && q.provenance == Provenance::Default
        && q.notes.is_some()));
    let e = error(&t);
    assert!(e.starts_with("E_CAL_EMPTY"), "{e}");
    // It parses: only the empty values stop it.
    let bytes = serde_json::to_vec(&t).unwrap();
    assert_eq!(calibration::parse(&bytes).unwrap(), t);
    assert_eq!(
        fixture("template.json"),
        (serde_json::to_string_pretty(&json!(t)).unwrap() + "\n").into_bytes()
    );
}

#[test]
fn profiles_round_trip_and_hash_canonically() {
    let p = example();
    let text = serde_json::to_string(&p).unwrap();
    let back = calibration::parse(text.as_bytes()).unwrap();
    assert_eq!(back, p);
    let h = calibration::hash(&p).unwrap();
    assert_eq!(h.len(), 64);
    // Whitespace and key order do not change the hash.
    let mut v: Value = serde_json::from_slice(&fixture("example-profile.json")).unwrap();
    let reordered = format!(
        "{{\n  \"version\": 1, \"name\": {},\n\"format\":\"fieldlab-calibration\",\n {}}}",
        v["name"],
        v.as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| !["version", "name", "format"].contains(&k.as_str()))
            .map(|(k, v)| format!("{}: {}", json!(k), v))
            .collect::<Vec<_>>()
            .join(",\n")
    );
    assert_eq!(
        calibration::hash(&calibration::parse(reordered.as_bytes()).unwrap()).unwrap(),
        h
    );
    // Any value change does.
    v["drivetrain"]["mass"]["value"] = json!(121.5);
    let changed = calibration::parse(v.to_string().as_bytes()).unwrap();
    assert_ne!(calibration::hash(&changed).unwrap(), h);
    // canonical() sorts keys at every level.
    assert_eq!(
        calibration::canonical(&json!({"b":1,"a":{"d":[1,{"z":0,"y":1}],"c":"x"}})),
        r#"{"a":{"c":"x","d":[1,{"y":1,"z":0}]},"b":1}"#
    );
}

#[test]
fn apply_writes_exactly_the_listed_fields_and_reports_each() {
    let season = equipped();
    let before = &season.robots[0];
    let (after, report) = apply::apply(&example(), before).unwrap();
    let expected: BTreeSet<String> = [
        "/profile/mass",
        "/profile/speed",
        "/profile/yaw_rate",
        "/profile/grip",
        "/profile/pickup_ticks",
        "/profile/fire_ticks",
        "/drivetrain",
        "/equipment/transfer_ticks",
        "/reliability",
        "/calibration",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(changed(before, &after), expected);
    let d = after.drivetrain.as_ref().unwrap();
    assert_eq!(
        (d.max_force, d.free_speed, d.brake_decel, d.response_ticks),
        (330., Some(5.), Some(7.), Some(6))
    );
    assert!(d.accel_curve.is_none() && d.yaw_accel.is_none());
    assert_eq!(after.profile.pickup_ticks, 25);
    // 5 pieces/s on one lane: 100 / 5 = 20 ticks.
    assert_eq!(after.profile.fire_ticks, 20);
    let x = after.reliability.as_ref().unwrap();
    assert_eq!(x.intake_success, Some(0.85));
    assert_eq!(x.jam_chance, Some(0.04));
    // A range becomes a uniform draw in ticks.
    assert_eq!(x.jam_ticks, Some(Variation::Uniform { min: 30., max: 80. }));
    // 0.12 s with sd 0.02 s: fixed max(0, 12 − 2 × 2) = 8 ticks, plus Normal(4, 2) on [0, 8].
    assert_eq!(after.equipment.as_ref().unwrap().transfer_ticks, 8);
    assert_eq!(
        x.transfer_delay,
        Some(Variation::Normal {
            mean: 4.,
            sd: 2.,
            min: 0.,
            max: 8.
        })
    );
    // Quantization is reported: 63 ms is 6 ticks, 0.06 s.
    let a = report
        .applied
        .iter()
        .find(|a| a.quantity == "response_delay")
        .unwrap();
    assert_eq!(
        (a.si.as_f64(), a.effective.as_f64()),
        (Some(0.063), Some(6.))
    );
    assert!(a.quantized && (a.effective_si.as_f64().unwrap() - 0.06).abs() < 1e-12);
    assert_eq!((a.entered.as_f64(), a.unit.as_str()), (Some(63.), "ms"));
    let mass = report
        .applied
        .iter()
        .find(|a| a.quantity == "mass")
        .unwrap();
    assert_eq!(mass.provenance, Provenance::Measured);
    assert_eq!(mass.source.as_deref(), Some("scale-1"));
    // The sd on mass is recorded, the engine field holds one value.
    assert!(mass
        .uncertainty
        .as_deref()
        .unwrap()
        .contains("recorded only"));
    let jam = report
        .applied
        .iter()
        .find(|a| a.quantity == "shooter.jam_time")
        .unwrap();
    assert!(jam.uncertainty.as_deref().unwrap().contains("uniform"));
    // Every quantity is either applied or skipped; the robot moved to the force model.
    assert_eq!(
        report.applied.len() + report.skipped.len(),
        example().entries().len()
    );
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert!(report.notes.iter().any(|n| n.contains("profile.accel")));
    let reference = after.calibration.as_ref().unwrap();
    assert!(reference.valid());
    assert_eq!(
        (
            reference.measured,
            reference.fitted,
            reference.estimated,
            reference.defaults
        ),
        (1, 8, 4, 1)
    );
    assert_eq!(reference.status, CalibrationStatus::Partial);
    assert!(reference.synthetic && report.summary.contains("SYNTHETIC"));
    assert_eq!(reference.hash, calibration::hash(&example()).unwrap());
    assert_eq!(reference.fingerprint, apply::fingerprint(&after));
    // The calibrated season validates.
    let mut s = season.clone();
    s.robots[0] = after;
    s.validate().unwrap();
}

#[test]
fn apply_is_idempotent_and_leaves_unmentioned_fields_alone() {
    for season in [range(), equipped()] {
        for p in [example(), fitted()] {
            let (once, a) = apply::apply(&p, &season.robots[0]).unwrap();
            let (twice, b) = apply::apply(&p, &once).unwrap();
            assert_eq!(json!(once), json!(twice), "{}", p.id);
            assert_eq!(json!(a.applied), json!(b.applied));
            assert_eq!(
                a.calibration.unwrap().fingerprint,
                b.calibration.unwrap().fingerprint
            );
        }
    }
    // One quantity touches one field (plus the calibration reference).
    let r = equipped().robots[0].clone();
    let only = profile(
        json!({"drivetrain":{"traction":{"value":1.3,"unit":"1","provenance":"Estimated"}}}),
    );
    let (after, _) = apply::apply(&only, &r).unwrap();
    assert_eq!(
        changed(&r, &after),
        ["/calibration", "/profile/grip"]
            .into_iter()
            .map(String::from)
            .collect()
    );
    // A partial centre of mass keeps the other components at their effective 0.
    let com = profile(
        json!({"drivetrain":{"com_z":{"value":-0.05,"unit":"m","provenance":"Estimated"}}}),
    );
    let (after, _) = apply::apply(&com, &r).unwrap();
    assert_eq!(after.profile.com, Some([0., 0., -0.05]));
}

#[test]
fn apply_skips_what_the_robot_cannot_use_and_says_why() {
    // The range robot: legacy drivetrain, no equipment block, no arm.
    let mut legacy = range().robots[0].clone();
    legacy.preload = 3;
    legacy.route.push(Waypoint {
        x: 3.,
        y: 2.5,
        heading: 0.,
        speed: 3.,
        wait: 0,
        action: Action::Idle,
    });
    let p = profile(json!({"drivetrain":{
            "brake_decel":{"value":6,"unit":"m/s^2","provenance":"Estimated"},
            "yaw_response_delay":{"value":0.05,"unit":"s","provenance":"Estimated"},
            "com_x":{"value":0.5,"unit":"m","provenance":"Estimated"},
            "max_speed":{"value":2.5,"unit":"m/s","provenance":"Estimated"}},
        "mechanisms":{
            "storage":{"capacity":{"value":2,"unit":"pieces","provenance":"Estimated"}},
            "shooter":{"spinup":{"value":0.2,"unit":"s","provenance":"Estimated"},
                       "jam_chance":{"value":0.1,"unit":"1","provenance":"Estimated"}},
            "placement":{"time":{"value":1,"unit":"s","provenance":"Estimated"}},
            "climb":{"success":{"value":0.5,"unit":"1","provenance":"Estimated"}},
            "transfer":{"delay_sd":{"value":0.01,"unit":"s","provenance":"Estimated"}}}}));
    let (after, report) = apply::apply(&p, &legacy).unwrap();
    let reason = |q: &str| {
        report
            .skipped
            .iter()
            .find(|s| s.quantity == q)
            .unwrap_or_else(|| panic!("{q} not skipped"))
            .reason
            .clone()
    };
    assert!(reason("brake_decel").contains("legacy drivetrain"));
    assert!(reason("yaw_response_delay").contains("legacy drivetrain"));
    assert!(reason("com_x").contains("not inside the frame"));
    assert!(reason("max_speed").contains("waypoint 0"));
    assert!(reason("storage.capacity").contains("preloaded"));
    assert!(reason("shooter.spinup").contains("no equipment block"));
    assert!(reason("shooter.jam_chance").contains("jam time"));
    assert!(reason("placement.time").contains("no placement arm"));
    assert!(reason("climb.success").contains("no climber"));
    assert!(reason("transfer.delay_sd").contains("transfer.delay"));
    assert!(report.applied.is_empty());
    // Nothing applied: the robot is returned unchanged, without a calibration reference.
    assert_eq!(json!(after), json!(legacy));
    assert!(report.calibration.is_none());
    // A switched-off shooter skips every shooter quantity.
    let mut s = equipped();
    s.robots[0].equipment.as_mut().unwrap().shooter = false;
    let p = profile(
        json!({"mechanisms":{"shooter":{"rate":{"value":4,"unit":"pieces/s","provenance":"Estimated"},
        "exit_speed":{"value":7,"unit":"m/s","provenance":"Estimated"}}}}),
    );
    let (_, report) = apply::apply(&p, &s.robots[0]).unwrap();
    assert_eq!(report.skipped.len(), 2);
    assert!(report
        .skipped
        .iter()
        .all(|s| s.reason.contains("no shooter")));
    // Placement and climb share one arm time: a different climb time is skipped.
    let p = profile(
        json!({"mechanisms":{"placement":{"time":{"value":0.8,"unit":"s","provenance":"Estimated"}},
        "climb":{"time":{"value":3,"unit":"s","provenance":"Estimated"}}}}),
    );
    let (after, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    assert_eq!(after.arm.as_ref().unwrap().ticks, 80);
    assert!(report.skipped[0].reason.contains("one arm time"));
}

#[test]
fn force_model_migration_from_a_force_or_a_curve() {
    let r = range().robots[0].clone();
    let p = profile(
        json!({"drivetrain":{"max_force":{"value":300,"unit":"N","provenance":"Estimated"}}}),
    );
    let (after, report) = apply::apply(&p, &r).unwrap();
    assert_eq!(after.drivetrain.as_ref().unwrap().max_force, 300.);
    assert!(report.derived.is_empty());
    // A curve alone: reference mass is the robot's mass, max_force a derived placeholder.
    let p = profile(
        json!({"drivetrain":{"accel_curve":{"points":[[0,5],[2,3],[4,1]],
        "unit":["m/s","m/s^2"],"provenance":"Estimated"}}}),
    );
    let (after, report) = apply::apply(&p, &r).unwrap();
    let d = after.drivetrain.as_ref().unwrap();
    assert_eq!(d.reference_mass, Some(r.profile.mass));
    assert_eq!(d.max_force, 5. * r.profile.mass);
    assert_eq!(d.accel_curve.as_ref().unwrap().len(), 3);
    let fields: Vec<&str> = report.derived.iter().map(|d| d.field.as_str()).collect();
    assert_eq!(
        fields,
        ["drivetrain.max_force", "drivetrain.reference_mass"]
    );
    let mut s = range();
    s.robots[0] = after;
    s.validate().unwrap();
}

#[test]
fn status_follows_the_provenance_of_applied_quantities() {
    let r = range().robots[0].clone();
    let q = |p: &str| json!({"value":50,"unit":"kg","provenance":p,"source":"s"});
    let s = |p: &str| json!({"value":3,"unit":"m/s","provenance":p,"source":"s"});
    let src = json!([{"id":"s","kind":"Measurement","synthetic":true}]);
    let cases = [
        (
            "Default",
            "Default",
            CalibrationStatus::Uncalibrated,
            [0, 0, 0, 2],
        ),
        (
            "Estimated",
            "Default",
            CalibrationStatus::Estimated,
            [0, 0, 1, 1],
        ),
        (
            "Measured",
            "Estimated",
            CalibrationStatus::Partial,
            [1, 0, 1, 0],
        ),
        (
            "Measured",
            "Fitted",
            CalibrationStatus::Calibrated,
            [1, 1, 0, 0],
        ),
    ];
    for (a, b, status, counts) in cases {
        let p = profile(json!({"sources":src,"drivetrain":{"mass":q(a),"max_speed":s(b)}}));
        let (after, _) = apply::apply(&p, &r).unwrap();
        let c = after.calibration.unwrap();
        assert!(c.valid());
        assert_eq!(c.status, status, "{a} {b}");
        assert_eq!([c.measured, c.fitted, c.estimated, c.defaults], counts);
        assert_eq!(
            calibration::status(counts[0], counts[1], counts[2], counts[3]),
            status
        );
    }
    // Counts are over APPLIED quantities: a skipped Measured value does not count.
    let p = profile(json!({"sources":src,"drivetrain":{"mass":q("Estimated"),
        "brake_decel":{"value":5,"unit":"m/s^2","provenance":"Measured","source":"s"}}}));
    let (after, report) = apply::apply(&p, &r).unwrap();
    assert_eq!(report.skipped.len(), 1);
    assert_eq!(
        after.calibration.unwrap().status,
        CalibrationStatus::Estimated
    );
}

#[test]
fn legacy_robots_are_unchanged_and_edits_are_detected() {
    // Robots without a profile keep their builder values and say so.
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("seasons");
    let mut seen = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        seen += 1;
        let s: Season = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for r in &s.robots {
            assert!(r.calibration.is_none());
            assert_eq!(apply::modified(r), None);
            assert_eq!(apply::label(r), "Uncalibrated · builder values");
            // Serializing never adds a calibration key.
            assert!(json!(r).get("calibration").is_none());
        }
    }
    assert!(seen >= 2);
    let (mut r, _) = apply::apply(&example(), &equipped().robots[0]).unwrap();
    assert_eq!(apply::modified(&r), Some(false));
    assert!(!apply::label(&r).contains("modified"));
    r.profile.mass += 1.;
    assert_eq!(apply::modified(&r), Some(true));
    assert!(apply::label(&r).contains("modified since calibration"));
    // Fields no quantity writes are outside the fingerprint.
    let (mut r, _) = apply::apply(&example(), &equipped().robots[0]).unwrap();
    r.start[0] += 0.1;
    assert_eq!(apply::modified(&r), Some(false));
    // Experiment provenance reads the reference.
    let mut s = equipped();
    s.robots[0] = r;
    let label = &frc_sim::experiment::robot_provenance(&s)[0].calibration_label;
    assert!(
        label.contains("Partial") && label.contains("synthetic"),
        "{label}"
    );
}

#[test]
fn export_reads_the_robot_back_as_a_profile() {
    let r = equipped().robots[0].clone();
    let p = apply::export(&r, None).unwrap();
    let c = calibration::check(&p).unwrap();
    assert_eq!(c.defaults as usize, c.quantities);
    assert!(p.sources.is_empty());
    // Applying the export changes no engine field.
    let (back, report) = apply::apply(&p, &r).unwrap();
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(
        changed(&r, &back),
        ["/calibration"].into_iter().map(String::from).collect()
    );
    assert_eq!(
        back.calibration.unwrap().status,
        CalibrationStatus::Uncalibrated
    );
    // From a calibrated robot with its origin profile, provenance and sources are kept.
    let (cal, _) = apply::apply(&example(), &r).unwrap();
    let p = apply::export(&cal, Some(&example())).unwrap();
    let mass = p.get("mass").unwrap();
    assert_eq!(mass.provenance, Provenance::Measured);
    assert_eq!(
        (mass.unit.as_str(), mass.source.as_deref()),
        ("kg", Some("scale-1"))
    );
    assert!((mass.value.unwrap() - 54.998).abs() < 1e-3);
    assert_eq!(p.get("response_delay").unwrap().value, Some(0.06));
    assert_eq!(
        p.get("shooter.elevation").unwrap().provenance,
        Provenance::Default
    );
    assert!(p.sources.iter().all(|s| s.synthetic));
    calibration::check(&p).unwrap();
    // After an edit the origin no longer vouches for the values.
    let mut edited = cal.clone();
    edited.profile.mass += 1.;
    let p = apply::export(&edited, Some(&example())).unwrap();
    assert!(p
        .entries()
        .iter()
        .all(|(_, q)| q.provenance == Provenance::Default));
}

/// Both edges of every quantity with a direct engine field are accepted by the engine's own
/// validators after apply; values outside are refused before apply.
#[test]
fn ranges_match_the_engine_validators() {
    let robot_dependent = ["com_x", "com_y", "com_z"];
    let companions = |name: &str| -> Value {
        match name {
            "shooter.jam_chance" => {
                json!({"shooter":{"jam_time":{"value":0.5,"unit":"s","provenance":"Default"}}})
            }
            "transfer.delay_sd" => {
                json!({"transfer":{"delay":{"value":3,"unit":"s","provenance":"Default"}}})
            }
            "placement.time_sd" => {
                json!({"placement":{"time":{"value":5,"unit":"s","provenance":"Default"}}})
            }
            _ => json!({}),
        }
    };
    for spec in calibration::QUANTITIES {
        if robot_dependent.contains(&spec.name) {
            continue;
        }
        let edges = if spec.ticks {
            [spec.low / 100., spec.high / 100.]
        } else {
            [spec.low, spec.high]
        };
        let outside = if spec.ticks {
            [spec.low / 100. - 0.01, spec.high / 100. + 0.01]
        } else {
            [
                spec.low - 1e-3 * spec.high.abs().max(1.),
                spec.high * 1.001 + 1e-3,
            ]
        };
        let build = |v: f64| {
            let mut p = profile(json!({"mechanisms": companions(spec.name)}));
            p.set(
                spec.name,
                serde_json::from_value(
                    json!({"value":v,"unit":spec.dim.si(),"provenance":"Default"}),
                )
                .unwrap(),
            )
            .unwrap();
            p
        };
        for v in edges {
            let p = build(v);
            calibration::check(&p).unwrap_or_else(|e| panic!("{} = {v}: {e}", spec.name));
            let mut s = equipped();
            if spec.name.starts_with("max_force")
                || [
                    "free_speed",
                    "brake_decel",
                    "yaw_accel",
                    "response_delay",
                    "yaw_response_delay",
                ]
                .contains(&spec.name)
            {
                s.robots[0].drivetrain =
                    Some(serde_json::from_value(json!({"max_force": 300})).unwrap());
            }
            let (r, report) = apply::apply(&p, &s.robots[0]).unwrap();
            let sd = spec.name.ends_with("_sd") && spec.ticks;
            assert!(
                sd || report.applied.iter().any(|a| a.quantity == spec.name),
                "{} = {v} skipped: {:?}",
                spec.name,
                report.skipped
            );
            s.robots[0] = r;
            s.validate()
                .unwrap_or_else(|e| panic!("{} = {v}: {e}", spec.name));
        }
        for v in outside {
            let e = error(&build(v));
            assert!(e.contains("E_CAL_RANGE"), "{} = {v}: {e}", spec.name);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Model validation

fn dataset(name: &str) -> check::Dataset {
    check::Dataset::parse(&fixture(name)).unwrap()
}

#[test]
fn holdout_rule_needs_an_independent_holdout_dataset() {
    let p = fitted();
    let (yes, why) = check::independence(&dataset("validation-holdout.json"), Some(&p));
    assert!(yes, "{why}");
    let (no, why) = check::independence(&dataset("validation-calibration.json"), Some(&p));
    assert!(!no && why.contains("role is calibration"));
    // Declared holdout but built from the very logs the profile was fitted on.
    let mut d = dataset("validation-calibration.json");
    d.role = check::Role::Holdout;
    let (no, why) = check::independence(&d, Some(&p));
    assert!(!no && why.contains("also a source of profile"), "{why}");
    // Without a profile or without hashes independence cannot be shown.
    let (no, why) = check::independence(&dataset("validation-holdout.json"), None);
    assert!(!no && why.contains("no calibration profile"));
    let mut d = dataset("validation-holdout.json");
    d.sources[0].file_sha256 = None;
    let (no, why) = check::independence(&d, Some(&p));
    assert!(!no && why.contains("no file hash"));
    // The report wording follows the rule.
    let s = range();
    let r = check::validate(&s, 0, Some(&p), &dataset("validation-holdout.json")).unwrap();
    assert!(r.holdout && r.conclusion.contains("Validated against holdout"));
    let mut d = dataset("validation-calibration.json");
    d.role = check::Role::Holdout;
    let r = check::validate(&s, 0, Some(&p), &d).unwrap();
    assert!(!r.holdout && r.conclusion.contains("not a holdout validation"));
    assert!(!r.conclusion.contains("Validated against"));
}

/// REBUILT and REEFSCAPE declare a starting line, and other games buttons. The empty test arena
/// has neither, so they must not stop the scenarios from running.
#[test]
fn model_validate_runs_on_a_game_with_a_starting_line_and_buttons() {
    let mut s = range();
    let r = s.robots[0].start;
    s.start_zones = Some(vec![StartZone {
        side: s.robots[0].side,
        source: "G303".into(),
        min: [r[0] - 0.1, 0., 0.],
        max: [r[0] + 0.1, s.field[1], 2.],
    }]);
    s.buttons = Some(vec![Button {
        label: None,
        id: "amplify".into(),
        side: 0,
    }]);
    let plain = check::validate(
        &range(),
        0,
        Some(&fitted()),
        &dataset("validation-holdout.json"),
    );
    let game = check::validate(&s, 0, Some(&fitted()), &dataset("validation-holdout.json"));
    let (plain, game) = (plain.unwrap(), game.unwrap());
    assert!(plain.conclusion.contains("Validated against holdout"));
    assert_eq!(game.conclusion, plain.conclusion);
}

#[test]
fn model_validate_runs_the_engine_and_reports_per_metric_errors() {
    let s = range();
    let d = dataset("validation-holdout.json");
    let r = check::validate(&s, 0, Some(&fitted()), &d).unwrap();
    assert!(r.synthetic && r.conclusion.starts_with("SYNTHETIC"));
    assert!(r.calibration.contains("synthetic"));
    assert_eq!(r.metrics.len(), d.metrics.len());
    for m in &r.metrics {
        let sim = m
            .simulated
            .unwrap_or_else(|| panic!("{} not simulated: {}", m.id, m.detail));
        assert!((m.error.unwrap() - (sim - m.measured)).abs() < 1e-12);
        assert!(m.trials >= 1 && !m.detail.is_empty());
        // The synthetic truth model matches the engine's force model, so the fitted robot
        // lands inside the target tolerance on this generated holdout data. This checks the
        // pipeline end to end; it says nothing about a real robot.
        assert_eq!(m.verdict, check::Verdict::WithinTarget, "{}: {m:?}", m.id);
    }
    // The uncalibrated builder robot (legacy 6 m/s² cap, 3.5 m/s top speed) does not match.
    let r = check::validate(&s, 0, None, &d).unwrap();
    assert!(!r.holdout);
    assert!(
        r.counts.outside + r.counts.not_simulated > 0,
        "{:?}",
        r.counts
    );
    let stop = r.metrics.iter().find(|m| m.id == "stop-from-top").unwrap();
    assert_eq!(stop.verdict, check::Verdict::NotSimulated);
    assert!(stop.detail.contains("top speed"));
    // The same run twice gives the same report.
    assert_eq!(json!(check::validate(&s, 0, None, &d).unwrap()), json!(r));
}

#[test]
fn unsimulated_metrics_and_bad_datasets_are_reported() {
    let d: check::Dataset = serde_json::from_value(json!({
    "format":"fieldlab-validation","version":1,"id":"t","role":"holdout","synthetic":true,
    "sources":[{"id":"a","file_sha256":"0".repeat(64)}],
    "metrics":[
        {"id":"cycle","kind":"CycleTime","measured":8.5,"unit":"s"},
        {"id":"score","kind":"ScoringSuccess","measured":70,"unit":"%"},
        {"id":"place","kind":"PlacementTime","measured":900,"unit":"ms"},
        {"id":"spin","kind":"Spinup","measured":0.01,"unit":"s"}
    ]}))
    .unwrap();
    d.check().unwrap();
    let r = check::validate(&range(), 0, None, &d).unwrap();
    let get = |id: &str| r.metrics.iter().find(|m| m.id == id).unwrap();
    for id in ["cycle", "score", "place"] {
        assert_eq!(get(id).verdict, check::Verdict::NotSimulated);
        assert!(get(id).detail.contains("does not simulate"));
    }
    assert!((get("score").measured - 0.7).abs() < 1e-12);
    assert!(get("score").tolerance.absolute);
    assert!((get("place").measured - 0.9).abs() < 1e-12);
    assert_eq!(get("cycle").tolerance.limit, 0.20);
    // The range robot has no spin-up: its first release is immediate, so 0.01 s is far off
    // in relative terms.
    assert_eq!(get("spin").simulated, Some(0.0));
    assert_eq!(get("spin").verdict, check::Verdict::Outside);
    let bad = |v: Value| {
        check::Dataset::parse(v.to_string().as_bytes())
            .unwrap_err()
            .to_string()
    };
    let base = json!({"format":"fieldlab-validation","version":1,"id":"t","role":"holdout","sources":[],
        "metrics":[{"id":"m","kind":{"AccelTime":{"speed":2}},"measured":1,"unit":"s"}]});
    let mut v = base.clone();
    v["metrics"][0]["unit"] = json!("m");
    assert!(bad(v).contains("E_VAL_UNIT"));
    let mut v = base.clone();
    v["metrics"][0]["source"] = json!("ghost");
    assert!(bad(v).contains("E_VAL_SOURCE"));
    let mut v = base.clone();
    v["metrics"][0]["kind"] = json!({"Traversal":{"distance":100}});
    assert!(bad(v).contains("E_VAL_VALUE"));
    let mut v = base.clone();
    v["role"] = json!("training");
    assert!(bad(v).contains("E_VAL_FORMAT"));
    let mut v = base;
    v["metrics"] = json!([]);
    assert!(bad(v).contains("E_VAL_LIMIT"));
}

// ---------------------------------------------------------------------------------------------
// Command line

fn cli(args: &[&str]) -> (bool, Value, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_frc-sim"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.success(),
        serde_json::from_str(&text).unwrap_or(Value::Null),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cli_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let fx = |name: &str| format!("tests/fixtures/calibration/{name}");
    // Template, written once and never replaced.
    let (ok, reply, _) = cli(&["calibration", "template", "--out", &path("t.json")]);
    assert!(ok && reply["template"] == true);
    let first = std::fs::read(path("t.json")).unwrap();
    let (ok, _, err) = cli(&["calibration", "template", "--out", &path("t.json")]);
    assert!(!ok && err.contains("E_EXISTS"), "{err}");
    assert_eq!(std::fs::read(path("t.json")).unwrap(), first);
    let (ok, _, err) = cli(&["calibration", "validate", "--profile", &path("t.json")]);
    assert!(!ok && err.contains("E_CAL_EMPTY"), "{err}");
    // Fit from the synthetic logs gives the fitted fixture's quantities.
    let (ok, reply, err) = cli(&[
        "calibration",
        "fit",
        "--drive",
        &fx("calibration-drive.csv"),
        "--events",
        &fx("calibration-events.csv"),
        "--id",
        "synthetic-fitted",
        "--mass",
        "55",
        "--out",
        &path("fit.json"),
    ]);
    assert!(ok, "{err}");
    assert_eq!(reply["report"]["synthetic"], true);
    let fit: Profile = calibration::load(&std::fs::read(path("fit.json")).unwrap())
        .unwrap()
        .0;
    let fixture = fitted();
    assert_eq!(fit.drivetrain, fixture.drivetrain);
    assert_eq!(fit.mechanisms, fixture.mechanisms);
    assert_eq!(fit.sources, fixture.sources);
    // The same drive data in another layout, through the example column map.
    let (ok, reply, err) = cli(&[
        "calibration",
        "fit",
        "--drive",
        &fx("export-style-drive.csv"),
        "--map",
        &fx("column-map.json"),
        "--id",
        "mapped",
    ]);
    assert!(ok, "{err}");
    let mapped = reply["profile"]["drivetrain"]["max_speed"]["value"]
        .as_f64()
        .unwrap();
    assert!((mapped - fit.get("max_speed").unwrap().value.unwrap()).abs() < 1e-3);
    let (ok, reply, _) = cli(&["calibration", "validate", "--profile", &path("fit.json")]);
    assert!(ok && reply["valid"] == true);
    // Apply to the range robot and write the season; export it back with its origin.
    let (ok, reply, err) = cli(&[
        "calibration",
        "apply",
        "--definition",
        "seasons/range.json",
        "--slot",
        "0",
        "--profile",
        &path("fit.json"),
        "--out",
        &path("season.json"),
    ]);
    assert!(ok, "{err}");
    assert_eq!(reply["robot"]["calibration"]["id"], "synthetic-fitted");
    let season: Season =
        serde_json::from_slice(&std::fs::read(path("season.json")).unwrap()).unwrap();
    season.validate().unwrap();
    let (ok, _, err) = cli(&[
        "calibration",
        "apply",
        "--definition",
        "seasons/range.json",
        "--slot",
        "0",
        "--profile",
        &path("fit.json"),
        "--out",
        &path("season.json"),
    ]);
    assert!(!ok && err.contains("E_EXISTS"));
    let (ok, reply, err) = cli(&[
        "calibration",
        "export",
        "--definition",
        &path("season.json"),
        "--slot",
        "0",
        "--origin",
        &path("fit.json"),
    ]);
    assert!(ok, "{err}");
    assert_eq!(
        reply["profile"]["drivetrain"]["brake_decel"]["provenance"],
        "Fitted"
    );
    // Model validation, holdout and calibration-fit check.
    let validate = |dataset: &str| {
        cli(&[
            "model",
            "validate",
            "--definition",
            "seasons/range.json",
            "--slot",
            "0",
            "--profile",
            &path("fit.json"),
            "--dataset",
            &fx(dataset),
        ])
    };
    let (ok, reply, err) = validate("validation-holdout.json");
    assert!(ok, "{err}");
    assert_eq!(reply["holdout"], true);
    let (ok, reply, _) = validate("validation-calibration.json");
    assert!(ok && reply["holdout"] == false);
    let (ok, _, err) = cli(&[
        "calibration",
        "apply",
        "--definition",
        "seasons/range.json",
        "--slot",
        "7",
        "--profile",
        &path("fit.json"),
    ]);
    assert!(!ok && err.contains("E_SLOT"));
}

// ---------------------------------------------------------------------------------------------
// Review additions: provenance on export, the holdout verdict, the shared arm time, ranges and
// multi-lane shot spacing. Every profile here is SYNTHETIC test data.

#[test]
fn export_keeps_origin_provenance_only_for_quantities_it_wrote() {
    // A Measured top speed that cannot be applied (a route waypoint is faster) must not be
    // exported with Measured provenance: the robot still holds its builder speed.
    let mut r = range().robots[0].clone();
    r.route.push(Waypoint {
        x: 3.,
        y: 2.5,
        heading: 0.,
        speed: 3.,
        wait: 0,
        action: Action::Idle,
    });
    let p = profile(
        json!({"sources":[{"id":"s","kind":"Measurement","synthetic":true}],
        "drivetrain":{
            "max_speed":{"value":2.5,"unit":"m/s","provenance":"Measured","source":"s"},
            "mass":{"value":50,"unit":"kg","provenance":"Measured","source":"s"}}}),
    );
    let (cal, report) = apply::apply(&p, &r).unwrap();
    assert_eq!(report.skipped.len(), 1);
    let e = apply::export(&cal, Some(&p)).unwrap();
    let speed = e.get("max_speed").unwrap();
    assert_eq!(speed.value, Some(f64::from(r.profile.speed)));
    assert_eq!(speed.provenance, Provenance::Default);
    assert_eq!(speed.source, None);
    let mass = e.get("mass").unwrap();
    assert_eq!(
        (mass.value, mass.provenance),
        (Some(50.), Provenance::Measured)
    );
    // A climb time that conflicted with the placement time is not vouched for either.
    let p = profile(
        json!({"sources":[{"id":"s","kind":"Measurement"}],"mechanisms":{
        "placement":{"time":{"value":0.8,"unit":"s","provenance":"Measured","source":"s"}},
        "climb":{"time":{"value":3,"unit":"s","provenance":"Measured","source":"s"}}}}),
    );
    let (cal, _) = apply::apply(&p, &equipped().robots[0]).unwrap();
    let e = apply::export(&cal, Some(&p)).unwrap();
    assert_eq!(
        e.get("placement.time").unwrap().provenance,
        Provenance::Measured
    );
    let climb = e.get("climb.time").unwrap();
    assert_eq!(
        (climb.value, climb.provenance),
        (Some(0.8), Provenance::Default)
    );
}

#[test]
fn placement_and_climb_share_one_arm_time() {
    let robot = equipped().robots[0].clone();
    // 0.8 s with sd 0.08 s: fixed round(80 − 16) = 64 ticks plus Normal(16, 8) on [0, 32]; the
    // engine applies the extra to climbs too, so a climb time of 0.8 s is already in place.
    let p = profile(json!({"mechanisms":{
        "placement":{"time":{"value":0.8,"unit":"s","provenance":"Estimated","uncertainty":{"Sd":{"sd":0.08}}}},
        "climb":{"time":{"value":0.8,"unit":"s","provenance":"Estimated"}}}}));
    let (after, report) = apply::apply(&p, &robot).unwrap();
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(after.arm.as_ref().unwrap().ticks, 64);
    assert_eq!(
        after.reliability.as_ref().unwrap().arm_delay,
        Some(Variation::Normal {
            mean: 16.,
            sd: 8.,
            min: 0.,
            max: 32.
        })
    );
    let climb = report
        .applied
        .iter()
        .find(|a| a.quantity == "climb.time")
        .unwrap();
    assert!((climb.effective_si.as_f64().unwrap() - 0.8).abs() < 1e-9);
    assert!(climb.note.as_deref().unwrap().contains("already set"));
    // A climb time alone owns the arm time: the effective climb time is the stated one, so an
    // earlier per-attempt extra is removed and reported.
    let mut extra = robot.clone();
    extra.reliability =
        Some(serde_json::from_value(json!({"arm_delay":{"Fixed":{"value":30.0}}})).unwrap());
    let p = profile(
        json!({"mechanisms":{"climb":{"time":{"value":2.5,"unit":"s","provenance":"Estimated"}}}}),
    );
    let (after, report) = apply::apply(&p, &extra).unwrap();
    assert_eq!(after.arm.as_ref().unwrap().ticks, 250);
    assert_eq!(after.reliability.as_ref().unwrap().arm_delay, None);
    let climb = &report.applied[0];
    assert!((climb.effective_si.as_f64().unwrap() - 2.5).abs() < 1e-9);
    assert!(climb.note.as_deref().unwrap().contains("removed"));
    // Export then apply of a robot apply produced changes no engine field, extra arm delay
    // included: placement and climb both export 0.8 s with sd 0.08 s.
    let (r, _) = apply::apply(
        &profile(
            json!({"mechanisms":{"placement":{"time":{"value":0.8,"unit":"s",
            "provenance":"Estimated","uncertainty":{"Sd":{"sd":0.08}}}}}}),
        ),
        &robot,
    )
    .unwrap();
    let e = apply::export(&r, None).unwrap();
    assert_eq!(e.get("climb.time").unwrap().value, Some(0.8));
    let (back, report) = apply::apply(&e, &r).unwrap();
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert!(
        changed(&r, &back)
            .iter()
            .all(|path| path.starts_with("/calibration/")),
        "{:?}",
        changed(&r, &back)
    );
    // A hand-written split (50 ticks plus Normal(10, 4) on [2, 18]) comes back as apply's own
    // split (52 plus Normal(8, 4) on [0, 16]): the same total time distribution, 52 to 68
    // ticks around 60, written differently.
    let mut hand = robot.clone();
    hand.reliability = Some(
        serde_json::from_value(
            json!({"arm_delay":{"Normal":{"mean":10.0,"sd":4.0,"min":2.0,"max":18.0}}}),
        )
        .unwrap(),
    );
    let e = apply::export(&hand, None).unwrap();
    assert_eq!(e.get("climb.time").unwrap().value, Some(0.6));
    let (back, _) = apply::apply(&e, &hand).unwrap();
    let total = |r: &Robot| {
        let base = r.arm.as_ref().unwrap().ticks as f32;
        match r.reliability.as_ref().unwrap().arm_delay.clone().unwrap() {
            Variation::Normal { mean, sd, min, max } => (base + mean, sd, base + min, base + max),
            v => panic!("{v:?}"),
        }
    };
    assert_eq!(total(&back), total(&hand));
    assert_eq!(total(&back), (60., 4., 52., 68.));
}

#[test]
fn a_range_reports_that_the_engine_mean_is_its_midpoint() {
    // jam_time 0.5 s in [0.3, 0.8]: Uniform{30, 80} ticks, whose mean is 0.55 s.
    let (after, report) = apply::apply(&example(), &equipped().robots[0]).unwrap();
    let jam = report
        .applied
        .iter()
        .find(|a| a.quantity == "shooter.jam_time")
        .unwrap();
    assert!((jam.effective_si.as_f64().unwrap() - 0.55).abs() < 1e-9);
    assert!(jam.note.as_deref().unwrap().contains("midpoint 0.55 s"));
    assert_eq!(
        after.reliability.unwrap().jam_ticks,
        Some(Variation::Uniform { min: 30., max: 80. })
    );
    // A symmetric range gets no such note.
    let p = profile(
        json!({"mechanisms":{"shooter":{"jam_time":{"value":0.5,"unit":"s",
        "provenance":"Estimated","uncertainty":{"Range":{"low":0.3,"high":0.7}}}}}}),
    );
    let (_, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    assert_eq!(report.applied[0].note, None);
    // A batch intake is told that the busy time is per batch.
    let mut r = equipped().robots[0].clone();
    r.profile.pickup_batch = Some(2);
    let p = profile(
        json!({"mechanisms":{"intake":{"acquire_time":{"value":0.3,"unit":"s",
        "provenance":"Estimated"}}}}),
    );
    let (_, report) = apply::apply(&p, &r).unwrap();
    assert!(report.applied[0]
        .note
        .as_deref()
        .unwrap()
        .contains("per batch"));
}

#[test]
fn a_holdout_comparison_with_failures_is_not_called_validated() {
    let s = range();
    let d = dataset("validation-holdout.json");
    let good = check::validate(&s, 0, Some(&fitted()), &d).unwrap();
    assert!(good.holdout && good.validated);
    assert!(good.conclusion.contains("Validated against holdout"));
    // Independent data, but the profile leaves the drivetrain at builder values: several
    // metrics fall outside their limits, so the report must not say validated.
    let mut p = fitted();
    let dt = p.drivetrain.as_mut().unwrap();
    dt.max_speed = None;
    dt.accel_curve = None;
    let r = check::validate(&s, 0, Some(&p), &d).unwrap();
    assert!(r.holdout, "{}", r.independence);
    assert!(r.counts.outside > 0, "{:?}", r.counts);
    assert!(!r.validated);
    assert!(!r.conclusion.contains("Validated"), "{}", r.conclusion);
    assert!(r.conclusion.contains("NOT validated"), "{}", r.conclusion);
    // Nothing simulated: not validated either.
    let none: check::Dataset = serde_json::from_value(json!({
        "format":"fieldlab-validation","version":1,"id":"t","role":"holdout","synthetic":true,
        "sources":[{"id":"a","file_sha256":"0".repeat(64)}],
        "metrics":[{"id":"cycle","kind":"CycleTime","measured":8.5,"unit":"s"}]}))
    .unwrap();
    let r = check::validate(&s, 0, Some(&fitted()), &none).unwrap();
    assert!(r.holdout && !r.validated);
    assert!(r.conclusion.contains("no metric could be simulated"));
}

#[test]
fn a_profile_log_without_a_hash_cannot_prove_independence() {
    let mut p = fitted();
    p.sources[0].file_sha256 = None;
    let (yes, why) = check::independence(&dataset("validation-holdout.json"), Some(&p));
    assert!(
        !yes && why.contains("drive-log") && why.contains("no file hash"),
        "{why}"
    );
    // A scale reading has no file to compare, so it does not block independence.
    let mut p = fitted();
    p.sources.push(calibration::Source {
        id: "scale".into(),
        kind: calibration::SourceKind::Measurement,
        description: None,
        conditions: None,
        date: None,
        file_sha256: None,
        samples: None,
        synthetic: true,
    });
    assert!(check::independence(&dataset("validation-holdout.json"), Some(&p)).0);
}

#[test]
fn shot_spacing_is_measured_between_distinct_release_times() {
    // The engine streams lanes across each interval: fire_ticks 25 over 2 lanes releases at
    // gaps of 12 and 13 ticks (src/sim.rs). Four preloaded pieces: gaps 12, 13, 12, mean
    // 37/3 ticks. With fire_ticks 1 over 2 lanes two pieces leave in the same tick: releases at
    // t, t, t+1, t+1, so the only spacing between distinct release times is 1 tick, the same
    // definition `telemetry::fit::shot_gaps` applies to shots logged with one timestamp.
    let d: check::Dataset = serde_json::from_value(json!({
        "format":"fieldlab-validation","version":1,"id":"t","role":"calibration","synthetic":true,
        "sources":[],"metrics":[{"id":"shots","kind":"ShotInterval","measured":0.25,"unit":"s"}]}))
    .unwrap();
    for (lanes, fire, expected) in [(1, 25, 0.25), (2, 25, 0.37 / 3.), (2, 1, 0.01)] {
        let mut s = range();
        s.robots[0].profile.lanes = Some(lanes);
        s.robots[0].profile.fire_ticks = fire;
        s.validate().unwrap();
        let r = check::validate(&s, 0, None, &d).unwrap();
        let m = &r.metrics[0];
        assert!(
            (m.simulated.unwrap() - expected).abs() < 1e-12,
            "{lanes} lanes, {fire} ticks: {m:?}"
        );
    }
}

#[test]
fn a_scenario_that_runs_out_of_arena_is_not_simulated() {
    // SYNTHETIC slow robot: 40 N on the range robot's mass, braking at 0.5 m/s². A stop from
    // 6 m/s needs v² / (2 a) = 36 m after the run-up, more than the arena holds; reaching
    // 11 m/s needs even more. Both must be reported as not simulated, not as a distance cut
    // short by the wall.
    let mut s = range();
    s.robots[0].profile.speed = 12.;
    s.robots[0].drivetrain =
        Some(serde_json::from_value(json!({"max_force": 40, "brake_decel": 0.5})).unwrap());
    s.validate().unwrap();
    let d: check::Dataset = serde_json::from_value(json!({
        "format":"fieldlab-validation","version":1,"id":"t","role":"calibration","synthetic":true,
        "sources":[],"metrics":[
            {"id":"a","kind":{"AccelTime":{"speed":11.0}},"measured":5,"unit":"s"},
            {"id":"b","kind":{"StoppingDistance":{"speed":6.0}},"measured":36,"unit":"m"},
            {"id":"c","kind":{"Traversal":{"distance":2.0}},"measured":2,"unit":"s"}]}))
    .unwrap();
    let r = check::validate(&s, 0, None, &d).unwrap();
    for id in ["a", "b"] {
        let m = r.metrics.iter().find(|m| m.id == id).unwrap();
        assert_eq!(m.verdict, check::Verdict::NotSimulated, "{m:?}");
        assert!(
            m.detail.contains("end of the 50 m validation arena"),
            "{m:?}"
        );
    }
    // A short traversal fits and is simulated.
    assert!(r.metrics[2].simulated.is_some());
}

// ---------------------------------------------------------------------------------------------
// Final-review fixes (docs/fidelity/final-review-fixes.md, section fix-calibration). Every
// profile and dataset here is SYNTHETIC test data built from the synthetic fixtures; the
// "real-mass" profile below only stands in for a profile whose source is not synthetic.

/// A profile with one Measured mass from a scale reading (no file, not marked synthetic).
fn real_mass() -> Profile {
    let mut p = profile(json!({
        "sources":[{"id":"scale","kind":"Measurement","description":"stand-in scale reading"}],
        "drivetrain":{"mass":{"value":55,"unit":"kg","provenance":"Measured","source":"scale"}}}));
    p.id = "real-mass".into();
    p
}
/// The fitted fixture as if it had been fitted on the holdout dataset's own files.
fn fitted_on_holdout() -> Profile {
    let d = dataset("validation-holdout.json");
    let mut p = fitted();
    p.id = "fit-on-holdout".into();
    for s in &mut p.sources {
        let from = match s.kind {
            calibration::SourceKind::Telemetry => "drive",
            calibration::SourceKind::EventLog => "events",
            _ => continue,
        };
        s.file_sha256 = d
            .sources
            .iter()
            .find(|x| x.id == from)
            .unwrap()
            .file_sha256
            .clone();
    }
    calibration::check(&p).unwrap();
    p
}
fn with_robot(r: Robot) -> Season {
    let mut s = range();
    s.robots[0] = r;
    s.validate().unwrap();
    s
}

/// calibration-1: the holdout rule looks at the robot as simulated, not only at the profile.
#[test]
fn holdout_needs_a_robot_calibrated_only_by_the_given_profile() {
    let d = dataset("validation-holdout.json");
    let (on_holdout, _) = apply::apply(&fitted_on_holdout(), &range().robots[0]).unwrap();
    let s = with_robot(on_holdout.clone());
    // The given profile alone is independent of the holdout files...
    assert!(check::independence(&d, Some(&real_mass())).0);
    // ...but the robot it is applied to was fitted on them.
    let r = check::validate(&s, 0, Some(&real_mass()), &d).unwrap();
    assert!(!r.holdout && !r.validated, "{}", r.independence);
    assert!(
        r.independence.contains("fit-on-holdout"),
        "{}",
        r.independence
    );
    assert!(
        r.conclusion.contains("not a holdout validation"),
        "{}",
        r.conclusion
    );
    assert!(!r.conclusion.contains("Validated against"));
    // A reference with the given profile's hash that also carries an earlier calibration.
    let (merged, _) = apply::apply(&fitted(), &on_holdout).unwrap();
    let r = check::validate(&with_robot(merged), 0, Some(&fitted()), &d).unwrap();
    assert!(!r.holdout, "{}", r.independence);
    assert!(
        r.independence.contains("earlier calibration"),
        "{}",
        r.independence
    );
    // A robot calibrated only with the given profile is still a holdout comparison.
    let (pure, _) = apply::apply(&fitted(), &range().robots[0]).unwrap();
    let r = check::validate(&with_robot(pure), 0, Some(&fitted()), &d).unwrap();
    assert!(r.holdout && r.validated, "{}", r.independence);
    // A profile that applies nothing says nothing about the robot it leaves unchanged.
    let arm_only = profile(json!({"sources":[{"id":"s","kind":"Measurement"}],
        "mechanisms":{"placement":{"time":{"value":0.8,"unit":"s","provenance":"Measured","source":"s"}}}}));
    let r = check::validate(&range(), 0, Some(&arm_only), &d).unwrap();
    assert!(!r.holdout && !r.validated, "{}", r.independence);
    assert!(
        r.independence.contains("applied nothing"),
        "{}",
        r.independence
    );
}

/// calibration-2: a spacing with a feed jam between the two releases is not a shot spacing,
/// in the engine scenario as in `telemetry::fit::shot_gaps`.
#[test]
fn shot_spacing_leaves_out_spacings_that_span_a_feed_jam() {
    let mut s = range();
    s.robots[0].profile.fire_ticks = 20;
    s.robots[0].reliability = Some(
        serde_json::from_value(json!({"jam_chance":0.3,"jam_ticks":{"Fixed":{"value":40.0}}}))
            .unwrap(),
    );
    s.validate().unwrap();
    let d: check::Dataset = serde_json::from_value(json!({
        "format":"fieldlab-validation","version":1,"id":"t","role":"calibration","synthetic":true,
        "sources":[],"metrics":[
            {"id":"shots","kind":"ShotInterval","measured":0.2,"unit":"s"},
            {"id":"spin","kind":"Spinup","measured":0.01,"unit":"s"}]}))
    .unwrap();
    let r = check::validate(&s, 0, None, &d).unwrap();
    let m = &r.metrics[0];
    assert!((m.simulated.unwrap() - 0.2).abs() < 1e-12, "{m:?}");
    assert_eq!(m.verdict, check::Verdict::WithinTarget);
    assert!(
        m.detail.contains("feed jam") && !m.detail.contains("; 0 spacing"),
        "{}",
        m.detail
    );
    // A jam before the first release is not spin-up: the range robot has none.
    let spin = &r.metrics[1];
    assert_eq!(spin.simulated, Some(0.0), "{spin:?}");
}

/// calibration-4: a second profile does not erase the first one's status or synthetic flag;
/// model validation reads the robot's own synthetic flag.
#[test]
fn a_second_profile_keeps_the_earlier_calibration_in_status_and_synthetic_flag() {
    let (step1, _) = apply::apply(&fitted(), &range().robots[0]).unwrap();
    let first = step1.calibration.clone().unwrap();
    assert!(first.synthetic && first.status == CalibrationStatus::Partial);
    let (step2, report) = apply::apply(&real_mass(), &step1).unwrap();
    let c = step2.calibration.clone().unwrap();
    assert!(c.valid());
    assert_eq!(c.id, "real-mass");
    assert!(
        c.synthetic,
        "the earlier synthetic values are still in the robot"
    );
    assert_eq!(c.status, CalibrationStatus::Partial);
    assert_eq!(
        [c.measured, c.fitted, c.estimated, c.defaults],
        [
            first.measured + 1,
            first.fitted,
            first.estimated,
            first.defaults
        ]
    );
    let label = apply::label(&step2);
    assert!(label.contains("synthetic data"), "{label}");
    assert!(
        report.summary.contains("synthetic-fitted") && report.summary.contains("SYNTHETIC"),
        "{}",
        report.summary
    );
    // Applying the same profile again changes nothing.
    let (again, _) = apply::apply(&real_mass(), &step2).unwrap();
    assert_eq!(json!(again), json!(step2));
    // On a robot with builder values the same profile is Calibrated and not synthetic.
    let (alone, _) = apply::apply(&real_mass(), &range().robots[0]).unwrap();
    let alone = alone.calibration.unwrap();
    assert!(!alone.synthetic && alone.status == CalibrationStatus::Calibrated);
    // Validation of the synthetic-calibrated robot against data not marked synthetic.
    let mut d = dataset("validation-holdout.json");
    d.synthetic = false;
    for s in &mut d.sources {
        s.synthetic = false;
    }
    let s = with_robot(step1);
    for p in [None, Some(real_mass())] {
        let r = check::validate(&s, 0, p.as_ref(), &d).unwrap();
        assert!(r.synthetic, "{}", r.conclusion);
        assert!(r.conclusion.starts_with("SYNTHETIC"), "{}", r.conclusion);
    }
}

/// calibration-5: exporting a calibrated robot without its origin does not call its values
/// builder values and keeps the synthetic mark.
#[test]
fn export_without_its_origin_keeps_the_synthetic_label() {
    let (step1, _) = apply::apply(&fitted(), &range().robots[0]).unwrap();
    for origin in [None, Some(example())] {
        let e = apply::export(&step1, origin.as_ref()).unwrap();
        let notes = e.notes.clone().unwrap();
        assert!(!notes.contains("builder value"), "{notes}");
        assert!(notes.contains("synthetic-fitted"), "{notes}");
        assert!(e.synthetic());
        let c = calibration::check(&e).unwrap();
        assert!(
            c.synthetic && c.summary.starts_with("SYNTHETIC"),
            "{}",
            c.summary
        );
        let (laundered, _) = apply::apply(&e, &range().robots[0]).unwrap();
        assert!(laundered.calibration.as_ref().unwrap().synthetic);
        assert!(apply::label(&laundered).contains("synthetic"));
    }
    // A robot with builder values still exports as builder values with no sources.
    let e = apply::export(&range().robots[0], None).unwrap();
    assert!(e.sources.is_empty() && e.notes.unwrap().contains("builder value"));
    // Two profiles applied in turn, exported with the last one as origin: its quantity keeps
    // its provenance, the rest are not called builder values and the synthetic mark stays.
    let (step2, _) = apply::apply(&real_mass(), &step1).unwrap();
    let e = apply::export(&step2, Some(&real_mass())).unwrap();
    assert_eq!(e.get("mass").unwrap().provenance, Provenance::Measured);
    assert!(e.synthetic());
    assert!(!e.notes.unwrap().contains("builder value"));
}

/// calibration-8: a normal spread clamped unevenly (at 0 ticks) reports the engine's mean.
#[test]
fn an_sd_clamped_unevenly_reports_the_engine_mean() {
    use frc_sim::sim::random;
    let engine_mean = |v: &Variation, stream: u32| {
        let n = 200_000u32;
        (0..n)
            .map(|k| f64::from(random::ticks(v, 3, stream, 0, k)))
            .sum::<f64>()
            / f64::from(n)
    };
    let p = profile(
        json!({"mechanisms":{"transfer":{"delay":{"value":0.1,"unit":"s",
        "provenance":"Estimated","uncertainty":{"Sd":{"sd":0.1}}}}}}),
    );
    let (after, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    let v = after.reliability.unwrap().transfer_delay.unwrap();
    assert_eq!(
        v,
        Variation::Normal {
            mean: 10.,
            sd: 10.,
            min: 0.,
            max: 30.
        }
    );
    let a = &report.applied[0];
    let effective = a.effective_si.as_f64().unwrap() * 100.;
    let drawn = engine_mean(&v, random::TRANSFER);
    assert!((effective - drawn).abs() < 0.05, "{effective} vs {drawn}");
    assert!(effective > 10.5, "{effective}");
    assert!(a.quantized);
    assert!(a.note.as_deref().unwrap().contains("clamp"), "{:?}", a.note);
    // jam_time 0.3 s with sd 0.2 s: Normal{30, 20, 1, 70}.
    let p = profile(
        json!({"mechanisms":{"shooter":{"jam_time":{"value":0.3,"unit":"s",
        "provenance":"Estimated","uncertainty":{"Sd":{"sd":0.2}}}}}}),
    );
    let (after, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    let v = after.reliability.unwrap().jam_ticks.unwrap();
    let effective = report.applied[0].effective_si.as_f64().unwrap() * 100.;
    let drawn = engine_mean(&v, random::JAM);
    assert!((effective - drawn).abs() < 0.05, "{effective} vs {drawn}");
    // Bounds symmetric about the mean: the stated mean, no note.
    let p = profile(
        json!({"mechanisms":{"transfer":{"delay":{"value":0.12,"unit":"s",
        "provenance":"Estimated","uncertainty":{"Sd":{"sd":0.02}}}}}}),
    );
    let (_, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    let a = &report.applied[0];
    assert!((a.effective_si.as_f64().unwrap() - 0.12).abs() < 1e-12);
    assert!(!a.note.as_deref().unwrap_or_default().contains("clamp"));
}

/// calibration-9: a decimal half tick rounds away from zero.
#[test]
fn a_decimal_half_tick_rounds_up() {
    for (ms, ticks) in [(145., 15), (285., 29), (15., 2), (5., 1), (144.9, 14)] {
        let p = profile(
            json!({"mechanisms":{"intake":{"acquire_time":{"value":ms,"unit":"ms",
            "provenance":"Estimated"}}}}),
        );
        let (after, _) = apply::apply(&p, &range().robots[0]).unwrap();
        assert_eq!(after.profile.pickup_ticks, ticks, "{ms} ms");
    }
    let p = profile(
        json!({"mechanisms":{"intake":{"acquire_time":{"value":0.145,"unit":"s",
        "provenance":"Estimated"}}}}),
    );
    let (after, _) = apply::apply(&p, &range().robots[0]).unwrap();
    assert_eq!(after.profile.pickup_ticks, 15);
}

/// calibration-10: the engine adds recovery.time to every jam, and apply says so.
#[test]
fn a_jam_time_with_a_recovery_time_is_noted() {
    let p = profile(json!({"mechanisms":{
        "shooter":{"jam_time":{"value":0.5,"unit":"s","provenance":"Estimated"},
                   "jam_chance":{"value":0.1,"unit":"1","provenance":"Estimated"}},
        "recovery":{"time":{"value":0.5,"unit":"s","provenance":"Estimated"}}}}));
    let (after, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    assert_eq!(after.reliability.as_ref().unwrap().recovery_ticks, Some(50));
    let note = |name: &str| {
        report
            .applied
            .iter()
            .find(|a| a.quantity == name)
            .and_then(|a| a.note.clone())
            .unwrap_or_default()
    };
    assert!(
        note("shooter.jam_time").contains("recovery.time")
            && note("shooter.jam_time").contains("1 s"),
        "{}",
        note("shooter.jam_time")
    );
    assert!(
        note("recovery.time").contains("jam"),
        "{}",
        note("recovery.time")
    );
    // A recovery time the robot already holds counts too.
    let mut r = equipped().robots[0].clone();
    r.reliability = Some(serde_json::from_value(json!({"recovery_ticks":20})).unwrap());
    let p = profile(
        json!({"mechanisms":{"shooter":{"jam_time":{"value":0.5,"unit":"s",
        "provenance":"Estimated"}}}}),
    );
    let (_, report) = apply::apply(&p, &r).unwrap();
    let n = report.applied[0].note.clone().unwrap_or_default();
    assert!(n.contains("recovery") && n.contains("0.7 s"), "{n}");
    // Without a recovery time there is no such note.
    let (_, report) = apply::apply(&p, &equipped().robots[0]).unwrap();
    assert!(report.applied[0].note.is_none());
}

/// calibration-11: no miss in a run reports the attempts and the simulated standard error,
/// not a hint that the engine might not model misses.
#[test]
fn intake_success_reports_attempts_and_standard_error() {
    let p = profile(
        json!({"mechanisms":{"intake":{"success":{"value":0.95,"unit":"1",
        "provenance":"Estimated"}}}}),
    );
    let d: check::Dataset = serde_json::from_value(json!({
        "format":"fieldlab-validation","version":1,"id":"t","role":"calibration","synthetic":true,
        "sources":[],"metrics":[{"id":"ok","kind":"IntakeSuccess","measured":0.95,"unit":"1"}]}))
    .unwrap();
    let r = check::validate(&range(), 0, Some(&p), &d).unwrap();
    let m = &r.metrics[0];
    assert!(m.simulated.is_some(), "{m:?}");
    assert!(!m.detail.contains("does not model"), "{}", m.detail);
    assert!(
        m.detail.contains("attempts") && m.detail.contains("standard error"),
        "{}",
        m.detail
    );
}

// Adversarial review of the fix-calibration stage: further edge cases. All data SYNTHETIC.

/// calibration-1 through calibration-5: an export of a robot fitted on the holdout files,
/// re-applied to a robot with builder values, carries those fitted values under a new profile
/// whose only trace of them is the `robot-calibration` source. That profile cannot be shown to
/// be independent of the holdout, so the comparison is not a holdout validation.
#[test]
fn an_export_of_a_robot_fitted_on_the_holdout_is_not_a_holdout_profile() {
    let d = dataset("validation-holdout.json");
    let (on_holdout, _) = apply::apply(&fitted_on_holdout(), &range().robots[0]).unwrap();
    let e = apply::export(&on_holdout, None).unwrap();
    assert!(e.sources.iter().any(|s| s.id == "robot-calibration"));
    let (independent, why) = check::independence(&d, Some(&e));
    assert!(!independent, "{why}");
    assert!(why.contains("robot-calibration"), "{why}");
    let (laundered, _) = apply::apply(&e, &range().robots[0]).unwrap();
    let r = check::validate(&with_robot(laundered), 0, Some(&e), &d).unwrap();
    assert!(!r.holdout && !r.validated, "{}", r.conclusion);
    assert!(
        !r.conclusion.contains("Validated against"),
        "{}",
        r.conclusion
    );
    // An export of a robot with builder values has no such source and is not affected.
    let plain = apply::export(&range().robots[0], None).unwrap();
    assert!(plain.sources.is_empty());
    assert!(
        check::independence(&d, Some(&plain))
            .1
            .contains("none of its"),
        "{}",
        check::independence(&d, Some(&plain)).1
    );
}

/// calibration-2: runs whose first shot attempt jams are left out of `Spinup`, so with jams the
/// simulated spin-up equals the spin-up of the same robot without jams.
#[test]
fn spinup_leaves_out_runs_that_jam_before_the_first_release() {
    let mut s = equipped();
    s.robots[0].equipment.as_mut().unwrap().spinup_ticks = Some(30);
    s.validate().unwrap();
    let d: check::Dataset = serde_json::from_value(json!({
        "format":"fieldlab-validation","version":1,"id":"t","role":"calibration","synthetic":true,
        "sources":[],"metrics":[{"id":"spin","kind":"Spinup","measured":0.3,"unit":"s"}]}))
    .unwrap();
    let clean = check::validate(&s, 0, None, &d).unwrap().metrics[0].clone();
    let expected = clean.simulated.unwrap();
    assert!((expected - 0.3).abs() <= 0.011, "{clean:?}");
    s.robots[0].reliability = Some(
        serde_json::from_value(json!({"jam_chance":0.5,"jam_ticks":{"Fixed":{"value":40.0}}}))
            .unwrap(),
    );
    s.validate().unwrap();
    let m = check::validate(&s, 0, None, &d).unwrap().metrics[0].clone();
    // These seeds jam on the first attempt in at least one run (checked by the detail), and the
    // remaining runs give exactly the jam-free spin-up.
    assert!(
        m.detail
            .contains("feed jam before the first release left out"),
        "{}",
        m.detail
    );
    assert_eq!(m.simulated, Some(expected), "{m:?}");
}

/// calibration-4: merged counts stay within `CalibrationRef::valid` however many different
/// profiles are applied in turn, and applying the same chain again is stable at the cap.
#[test]
fn merged_counts_are_capped_and_stay_valid() {
    let mut r = range().robots[0].clone();
    for k in 0..10 {
        let mut p = fitted();
        p.id = format!("fit-{k}");
        let (next, report) = apply::apply(&p, &r).unwrap();
        let c = next.calibration.clone().unwrap();
        assert!(c.valid(), "{c:?}");
        assert!(c.synthetic && c.status == CalibrationStatus::Partial);
        assert!([c.measured, c.fitted, c.estimated, c.defaults]
            .iter()
            .all(|n| *n <= 64));
        assert_eq!(report.earlier.is_some(), k > 0);
        r = next;
    }
    let c = r.calibration.clone().unwrap();
    assert_eq!(c.fitted, 64, "{c:?}");
    // The same last profile again changes nothing.
    let mut p = fitted();
    p.id = "fit-9".into();
    let (again, _) = apply::apply(&p, &r).unwrap();
    assert_eq!(json!(again), json!(r));
}

#[test]
fn a_battery_switched_on_after_calibration_counts_as_an_edit() {
    let s: Season = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
    let r = &s.robots[0];
    let mut powered = r.clone();
    powered.power = Some(frc_sim::power::Power::typical(r, None));
    assert_ne!(apply::fingerprint(r), apply::fingerprint(&powered));
    powered.power.as_mut().unwrap().off = true;
    assert_eq!(apply::fingerprint(r), apply::fingerprint(&powered));
}
