//! Multi-seed paired experiment engine: parameters, controlled specs, deterministic runner,
//! cancellation, failures, verification, legacy records and sweeps.
//!
//! The `arena` season used here is SYNTHETIC: seasons/range.json extended in code with a second
//! target, four bot-controlled robots and a grid of pieces. It exists to exercise the engine
//! with several robots and seed-dependent outcomes; it describes no real game.
use frc_sim::experiment::legacy::{read_record, Record};
use frc_sim::experiment::metrics::{measure, Final, FinalRobot, LedgerEvent, Line, METRICS};
use frc_sim::experiment::parameters::{self, intake_setting, parameter, shot_setting, PARAMETERS};
use frc_sim::experiment::sweep::{self, analyze, run_sweep, verify_sweep, SweepRecord, SweepSpec};
use frc_sim::experiment::*;
use frc_sim::model::Season;
use frc_sim::package::hash;
use frc_sim::sim::{Game, Input};
use frc_sim::stats::Verdict;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn range() -> Value {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}
fn season(v: &Value) -> Season {
    let s: Season = serde_json::from_value(v.clone()).unwrap();
    s.validate().unwrap();
    s
}
/// SYNTHETIC two-alliance arena. Built as JSON so model fields added later keep their defaults.
fn arena_json() -> Value {
    let mut s = range();
    s["id"] = json!("arena");
    s["manual"] = json!("Synthetic two-alliance test arena");
    s["phases"] = json!([{"id":"drive","ticks":1200,"control":"Drive","active":"Both","count_entries":false}]);
    s["blocks"] = json!([]);
    s["targets"] = json!([
        {"id":"blue-basket","side":0,"center":[7,2.5,1],"radius":0.52,"points":3,"return_to":null,"delay":0},
        {"id":"red-basket","side":1,"center":[3,2.5,1],"radius":0.52,"points":3,"return_to":null,"delay":0}
    ]);
    let mut blue = s["robots"][0].clone();
    blue["bot"] =
        json!({"role":"Scorer","speed_scale":0.9,"reaction_ticks":8,"steering_noise":0.05});
    blue["equipment"] = json!({"intake":true,"shooter":true,"place":false,"climb":false,
        "intake_edge":"Front","intake_width":null,"transfer_ticks":10,"elevation_spread":0.04});
    blue["start"] = json!([1, 1.2, 0]);
    let robot = |id: &str, side: usize, start: [f64; 3], role: &str| {
        let mut r = blue.clone();
        r["id"] = json!(id);
        r["side"] = json!(side);
        r["start"] = json!(start);
        r["bot"]["role"] = json!(role);
        r
    };
    s["robots"] = json!([
        blue.clone(),
        robot("R1", 1, [9., 3.8, 3.1], "Scorer"),
        robot("B2", 0, [1., 3.8, 0.], "Hybrid"),
        robot("R2", 1, [9., 1.2, 3.1], "Defender"),
    ]);
    let spawns: Vec<[f64; 3]> = (0..6)
        .flat_map(|i| (0..3).map(move |j| [3.5 + 0.6 * i as f64, 0.6 + 1.9 * j as f64, 0.091]))
        .collect();
    s["piece"]["spawns"] = json!(spawns);
    s
}
fn arena() -> Season {
    season(&arena_json())
}
fn seeds(n: u32) -> Vec<u32> {
    (1..=n).collect()
}
fn compare(s: &Season, id: &str, value: f64, n: u32) -> ExperimentSpec {
    single_variable(s, 0, id, value, seeds(n), None, None).unwrap()
}
fn go(spec: &ExperimentSpec, threads: usize) -> ExperimentRecord {
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(threads);
    run(spec, &options).unwrap()
}
fn error<T>(result: anyhow::Result<T>) -> String {
    match result {
        Ok(_) => panic!("expected an error"),
        Err(e) => format!("{e:#}"),
    }
}
fn resign(record: &mut ExperimentRecord) {
    record.checksum = String::new();
    record.checksum = hash(&serde_json::to_vec(record).unwrap());
}
fn reseal(record: &mut ExperimentRecord) {
    record.hashes.results =
        hash(&serde_json::to_vec(&(record.status, &record.trials, &record.summary)).unwrap());
    resign(record);
}

// ---- Parameter vocabulary ----

#[test]
fn shot_and_intake_rates_match_every_shared_fixture_case() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/parameters.json")).unwrap();
    let (shots, intakes) = (
        cases["shot"].as_array().unwrap(),
        cases["intake"].as_array().unwrap(),
    );
    assert!(shots.len() >= 75 && intakes.len() >= 16);
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * b.abs().max(1.);
    let mut lanes_seen = std::collections::BTreeSet::new();
    for c in shots {
        let (lanes, rate) = (
            c["lanes"].as_u64().unwrap() as u32,
            c["rate"].as_f64().unwrap(),
        );
        let (ticks, effective) = (
            c["fire_ticks"].as_u64().unwrap() as u32,
            c["effective"].as_f64().unwrap(),
        );
        lanes_seen.insert(lanes);
        let got = shot_setting(lanes, rate).unwrap();
        assert!(
            got.0 == ticks && close(got.1, effective),
            "shot {c}: {got:?}"
        );
        // The same through the parameter, on a robot with that many lanes.
        let mut v = arena_json();
        v["robots"][0]["profile"]["lanes"] = json!(lanes);
        v["robots"][0]["profile"]["fire_ticks"] = json!(6000);
        let robot = &season(&v).robots[0];
        let (next, value) = parameter("shot_rate")
            .unwrap()
            .quantize(robot, rate)
            .unwrap();
        assert_eq!(next.profile.fire_ticks, ticks, "shot {c}");
        assert_eq!(
            next.profile.lanes,
            Some(lanes),
            "shot rate must not change lanes"
        );
        assert!(close(value, effective), "shot {c}: {value}");
        assert!(close(
            parameter("shot_rate").unwrap().get(&next).unwrap(),
            effective
        ));
    }
    assert!(lanes_seen.contains(&1) && lanes_seen.iter().any(|n| *n > 1));
    let mut batched = 0;
    for c in intakes {
        let rate = c["rate"].as_f64().unwrap();
        let (batch, ticks, effective) = (
            c["pickup_batch"].as_u64().unwrap() as u32,
            c["pickup_ticks"].as_u64().unwrap() as u32,
            c["effective"].as_f64().unwrap(),
        );
        batched += usize::from(batch > 1);
        let got = intake_setting(rate).unwrap();
        assert!(
            got.0 == batch && got.1 == ticks && close(got.2, effective),
            "intake {c}: {got:?}"
        );
        let mut v = arena_json();
        v["robots"][0]["profile"]["pickup_ticks"] = json!(6000);
        let robot = &season(&v).robots[0];
        let (next, value) = parameter("intake_rate")
            .unwrap()
            .quantize(robot, rate)
            .unwrap();
        assert_eq!(next.profile.pickup_ticks, ticks, "intake {c}");
        assert_eq!(next.profile.pickup_batch.unwrap_or(1), batch, "intake {c}");
        assert!(close(value, effective), "intake {c}: {value}");
    }
    assert!(batched > 0, "the fixture must exercise batch intakes");
}

/// A robot with every mechanism, so each parameter has something to change.
fn full_robot() -> Value {
    let mut v = arena_json();
    let r = &mut v["robots"][0];
    r["arm"] = json!({"reach":0.6,"height":1.0,"lift":0.3,"ticks":120});
    r["equipment"]["place"] = json!(true);
    r["equipment"]["climb"] = json!(true);
    v
}

#[test]
fn single_variable_changes_only_the_intended_fields_and_records_effective_values() {
    let legacy = season(&full_robot());
    let mut forced = full_robot();
    forced["robots"][0]["drivetrain"] = json!({"max_force": 300.0});
    let forced = season(&forced);
    // (parameter, entered value, expected effective value)
    let cases: [(&str, f64, f64); 19] = [
        ("capacity", 6.4, 6.),
        ("speed", 2.2, 2.2),
        ("accel", 3., 3.),
        ("max_force", 400., 400.),
        ("mass", 60.5, 60.5),
        ("yaw_rate", 3., 3.),
        ("grip", 0.8, 0.8),
        ("shot_rate", 6.5, 100. / 15.),
        ("lanes", 3., 3.),
        ("intake_rate", 15., 15.),
        ("launch_speed", 7.25, 7.25),
        ("transfer_time", 0.254, 0.25),
        ("arm_time", 0.333, 0.33),
        ("intake_success", 0.9, 0.9),
        ("place_success", 0.8, 0.8),
        ("climb_success", 0.7, 0.7),
        ("jam_chance", 0.1, 0.1),
        ("reaction_time", 0.123, 0.12),
        ("aim_error", 0.05, 0.05),
    ];
    assert_eq!(
        cases.len(),
        PARAMETERS.len(),
        "every parameter is exercised"
    );
    for (id, entered, effective) in cases {
        let base = if id == "max_force" { &forced } else { &legacy };
        let spec = single_variable(base, 0, id, entered, seeds(2), None, None).unwrap();
        let p = parameter(id).unwrap();
        let change = spec.parameter.as_ref().unwrap();
        assert_eq!(change.id, id);
        assert_eq!(change.entered, entered);
        assert!(
            (change.variant_effective - effective).abs() < 1e-12,
            "{id}: {change:?}"
        );
        assert_eq!(change.unit, p.kind.unit());
        // What the record says is exactly what the seasons hold.
        assert_eq!(
            change.baseline_effective,
            p.get(&spec.baseline.season.robots[0]).unwrap()
        );
        assert_eq!(
            change.variant_effective,
            p.get(&spec.variant.season.robots[0]).unwrap()
        );
        let changes = spec.validate().unwrap();
        assert!(!changes.is_empty(), "{id}");
        for c in &changes {
            let inner = c.path.strip_prefix("/robots/0").unwrap_or_else(|| {
                panic!("{id} changed {} outside the focus robot", c.path);
            });
            assert!(p.owns(inner), "{id} changed {}", c.path);
        }
        // Nothing but robot 0 moved, and the baseline is the supplied season byte for byte.
        assert_eq!(
            serde_json::to_vec(&spec.baseline.season).unwrap(),
            serde_json::to_vec(base).unwrap()
        );
        for i in 1..base.robots.len() {
            assert_eq!(
                serde_json::to_value(&spec.variant.season.robots[i]).unwrap(),
                serde_json::to_value(&base.robots[i]).unwrap()
            );
        }
    }
    // Spot checks of the stored fields behind the physical units.
    let stored = |id: &str, value: f64| -> Value {
        // Through text, so decimals read as the season file shows them.
        let robot = &compare(&legacy, id, value, 1).variant.season.robots[0];
        serde_json::from_slice(&serde_json::to_vec(robot).unwrap()).unwrap()
    };
    assert_eq!(stored("shot_rate", 6.5)["profile"]["fire_ticks"], 15);
    assert_eq!(
        stored("transfer_time", 0.254)["equipment"]["transfer_ticks"],
        25
    );
    assert_eq!(stored("arm_time", 0.333)["arm"]["ticks"], 33);
    assert_eq!(stored("reaction_time", 0.123)["bot"]["reaction_ticks"], 12);
    let jam = stored("jam_chance", 0.1);
    assert_eq!(
        jam["reliability"]["jam_ticks"],
        json!({"Fixed":{"value":100.0}})
    );
    assert_eq!(jam["reliability"].as_object().unwrap().len(), 2);
    assert_eq!(
        stored("aim_error", 0.05)["driver"],
        json!({"aim_error":0.05})
    );
    // Multi-lane shot rate is the total across lanes.
    let mut three = full_robot();
    three["robots"][0]["profile"]["lanes"] = json!(3);
    let three = season(&three);
    let spec = compare(&three, "shot_rate", 6., 1);
    let change = spec.parameter.as_ref().unwrap();
    assert_eq!(
        (change.baseline_effective, change.variant_effective),
        (12., 6.)
    );
    assert_eq!(spec.variant.season.robots[0].profile.fire_ticks, 50);
}

#[test]
fn lowering_top_speed_clamps_route_waypoints_it_owns() {
    let mut v = arena_json();
    v["robots"][0]["route"] = json!([
        {"x":2.0,"y":1.2,"heading":0.0,"speed":3.0,"wait":0,"action":"Idle"},
        {"x":2.5,"y":1.2,"heading":0.0,"speed":1.5,"wait":0,"action":"Idle"}
    ]);
    let spec = compare(&season(&v), "speed", 2., 1);
    let paths: Vec<String> = spec
        .validate()
        .unwrap()
        .into_iter()
        .map(|c| c.path)
        .collect();
    assert_eq!(
        paths,
        ["/robots/0/profile/speed", "/robots/0/route/0/speed"]
    );
    let route = &spec.variant.season.robots[0].route;
    assert_eq!((route[0].speed, route[1].speed), (2., 1.5));
}

#[test]
fn unavailable_parameters_and_no_op_values_are_rejected_with_clear_messages() {
    let s = arena();
    let fails = |v: &Value, id: &str, value: f64| {
        error(single_variable(
            &season(v),
            0,
            id,
            value,
            seeds(2),
            None,
            None,
        ))
    };
    let base = arena_json();
    // Capability-aware availability.
    let mut no_shooter = base.clone();
    no_shooter["robots"][0]["equipment"]["shooter"] = json!(false);
    assert!(fails(&no_shooter, "shot_rate", 2.)
        .contains("E_UNAVAILABLE shot_rate: Robot B1 has no shooter"));
    assert!(fails(&no_shooter, "lanes", 2.).contains("no shooter"));
    assert!(fails(&no_shooter, "launch_speed", 5.).contains("no shooter"));
    assert!(fails(&no_shooter, "jam_chance", 0.1).contains("no shooter"));
    let mut no_intake = base.clone();
    no_intake["robots"][0]["equipment"]["intake"] = json!(false);
    assert!(fails(&no_intake, "intake_rate", 2.).contains("has no intake"));
    assert!(fails(&no_intake, "intake_success", 0.5).contains("has no intake"));
    assert!(fails(&base, "arm_time", 1.).contains("has no arm"));
    assert!(fails(&base, "place_success", 0.5).contains("no placement arm"));
    assert!(fails(&base, "climb_success", 0.5).contains("no climber"));
    assert!(fails(&base, "max_force", 300.).contains("Vary accel instead"));
    let mut forced = base.clone();
    forced["robots"][0]["drivetrain"] = json!({"max_force": 300.0});
    assert!(fails(&forced, "accel", 3.).contains("Vary max_force instead"));
    let mut no_bot = base.clone();
    no_bot["robots"][0]["bot"] = Value::Null;
    assert!(fails(&no_bot, "reaction_time", 0.2).contains("no bot policy"));
    assert!(fails(&no_bot, "aim_error", 0.05).contains("no bot policy"));
    let plain = range();
    assert!(fails(&plain, "transfer_time", 0.2).contains("no equipment block"));
    // The listing reports the same reasons without failing.
    let listing = parameters::list(&season(&plain).robots[0]);
    assert_eq!(listing.len(), PARAMETERS.len());
    let row = |id: &str| listing.iter().find(|p| p.id == id).unwrap();
    assert!(row("shot_rate").available && row("shot_rate").value == Some(4.));
    assert!(!row("arm_time").available && row("arm_time").value.is_none());
    assert!(row("arm_time").reason.as_ref().unwrap().contains("no arm"));
    assert_eq!(row("intake_rate").unit, "pieces/s");
    // Values that change nothing after quantization.
    let same = fails(&base, "shot_rate", 3.95);
    assert!(
        same.contains("E_NOCHANGE shot_rate") && same.contains("simulated as 4"),
        "{same}"
    );
    assert!(fails(&base, "speed", 3.5).contains("E_NOCHANGE"));
    assert!(fails(&base, "transfer_time", 0.104).contains("E_NOCHANGE"));
    assert!(fails(&base, "intake_success", 1.).contains("E_NOCHANGE"));
    assert!(fails(&base, "jam_chance", 0.).contains("E_NOCHANGE"));
    assert!(fails(&base, "capacity", 4.2).contains("E_NOCHANGE"));
    // A rejected value leaves the robot untouched.
    let mut robot = s.robots[0].clone();
    assert!(parameter("shot_rate")
        .unwrap()
        .set(&mut robot, 3.95)
        .is_err());
    assert_eq!(
        serde_json::to_value(&robot).unwrap(),
        serde_json::to_value(&s.robots[0]).unwrap()
    );
    // Out of range, not a number, unknown.
    assert!(fails(&base, "speed", 50.).contains("outside 0.1 to 12 m/s"));
    assert!(fails(&base, "shot_rate", 0.).contains("above 0"));
    assert!(fails(&base, "shot_rate", 0.001).contains("slower than"));
    assert!(fails(&base, "reaction_time", 2.).contains("outside 0.01 to 0.5 s"));
    assert!(fails(&base, "jam_chance", 0.9).contains("outside 0 to 0.5"));
    assert!(fails(&base, "speed", f64::NAN).contains("finite"));
    let mut loaded = base.clone();
    loaded["robots"][0]["preload"] = json!(3);
    loaded["piece"]["spawns"] = json!([]);
    assert!(fails(&loaded, "capacity", 2.).contains("below the preload of 3"));
    let unknown = fails(&base, "warp", 1.);
    assert!(unknown.contains("unknown parameter warp") && unknown.contains("shot_rate"));
    assert!(error(single_variable(&s, 9, "speed", 2., seeds(2), None, None)).contains("E_SLOT"));
}

// ---- Spec validation ----

#[test]
fn spec_validation_enforces_the_controlled_design() {
    let s = arena();
    let good = compare(&s, "speed", 2., 3);
    good.validate().unwrap();
    let reject = |edit: &dyn Fn(&mut ExperimentSpec), code: &str| {
        let mut spec = good.clone();
        edit(&mut spec);
        let message = error(spec.validate());
        assert!(message.contains(code), "expected {code}, got {message}");
    };
    reject(&|s| s.version = 1, "E_VERSION");
    reject(&|s| s.kind = Kind::Sensitivity, "E_KIND");
    reject(&|s| s.name = "  ".into(), "E_NAME");
    reject(&|s| s.question = String::new(), "E_QUESTION");
    reject(&|s| s.variant.label = String::new(), "E_LABEL");
    reject(&|s| s.seeds = vec![], "E_SEEDS");
    reject(&|s| s.seeds = (0..101).collect(), "E_SEEDS");
    reject(&|s| s.seeds = vec![4, 7, 4], "E_SEEDS");
    reject(&|s| s.slot = 7, "E_SLOT");
    // Everything except the robots is held constant.
    reject(
        &|s| s.variant.season.phases[0].ticks = 900,
        "E_CONTROL /phases",
    );
    reject(
        &|s| s.variant.season.targets[0].points = 5,
        "E_CONTROL /targets",
    );
    reject(
        &|s| s.variant.season.revision = "v2".into(),
        "E_CONTROL /revision",
    );
    reject(&|s| s.variant.season.piece.bounce = 0.5, "E_CONTROL /piece");
    reject(
        &|s| drop(s.variant.season.robots.pop()),
        "E_CONTROL the arms have 4 and 3 robots",
    );
    reject(
        &|s| s.variant.season = s.baseline.season.clone(),
        "E_IDENTICAL",
    );
    reject(
        &|s| s.variant.season.robots[0].profile.speed = 99.,
        "E_SEASON the variant season is invalid",
    );
    // Single variable: one robot, only the fields the parameter owns, honest effective values.
    reject(&|s| s.parameter = None, "E_PARAMETER");
    reject(
        &|s| s.variant.season.robots[0].profile.capacity = 9,
        "E_SINGLE the variant also changes /profile/capacity",
    );
    reject(
        &|s| s.variant.season.robots[2].profile.capacity = 9,
        "E_SINGLE",
    );
    reject(
        &|s| s.parameter.as_mut().unwrap().variant_effective = 2.5,
        "E_EFFECTIVE",
    );
    reject(
        &|s| s.parameter.as_mut().unwrap().baseline_effective = 3.,
        "E_EFFECTIVE",
    );
    reject(
        &|s| s.parameter.as_mut().unwrap().entered = 2.4,
        "E_ENTERED",
    );
    reject(
        &|s| s.parameter.as_mut().unwrap().unit = "ft/s".into(),
        "E_UNIT",
    );
    reject(
        &|s| s.parameter.as_mut().unwrap().id = "accel".into(),
        "E_SINGLE",
    );
    reject(&|s| s.slot = 1, "E_SINGLE");
    // Archetype: the whole robot in one slot may differ, nothing else.
    let mut archetype = good.clone();
    archetype.kind = Kind::Archetype;
    archetype.parameter = None;
    {
        let r = &mut archetype.variant.season.robots[0];
        r.id = "B1-wide".into();
        r.profile.capacity = 8;
        r.profile.lanes = Some(2);
        r.profile.mass = 60.;
        r.bot.as_mut().unwrap().speed_scale = 0.7;
    }
    let changes = archetype.validate().unwrap();
    assert!(changes.len() >= 5 && changes.iter().all(|c| c.path.starts_with("/robots/0/")));
    let mut bad = archetype.clone();
    bad.variant.season.robots[1].profile.capacity = 2;
    assert!(error(bad.validate()).contains("E_ARCHETYPE"));
    let mut bad = archetype.clone();
    bad.parameter = good.parameter.clone();
    assert!(error(bad.validate()).contains("E_PARAMETER only a single-variable"));
    let mut bad = archetype.clone();
    bad.variant.season.robots[0].side = 1;
    assert!(error(bad.validate()).contains("E_ARCHETYPE the replaced robot must stay"));
    // Alliance: any robots may differ.
    let mut alliance = archetype.clone();
    alliance.kind = Kind::Alliance;
    alliance.variant.season.robots[2].profile.speed = 2.;
    alliance.variant.season.robots[3]
        .bot
        .as_mut()
        .unwrap()
        .reaction_ticks = 20;
    assert_eq!(alliance.validate().unwrap().len(), changes.len() + 2);
    // Total work is capped: 100 seeds of a 10 minute match in two arms is too much.
    let mut long = arena_json();
    long["phases"][0]["ticks"] = json!(60000);
    let mut spec = single_variable(&season(&long), 0, "speed", 2., seeds(33), None, None).unwrap();
    spec.seeds = seeds(34);
    let message = error(spec.validate());
    assert!(
        message.contains("E_WORK") && message.contains("4000000"),
        "{message}"
    );
}

#[test]
fn diff_and_held_constant_describe_exactly_what_changes() {
    let s = arena();
    let spec = compare(&s, "shot_rate", 2., 3);
    let changes = diff(&spec.baseline.season, &spec.variant.season).unwrap();
    assert_eq!(
        serde_json::to_value(&changes).unwrap(),
        json!([{"path":"/robots/0/profile/fire_ticks","baseline":25,"variant":50}])
    );
    assert!(diff(&s, &s).unwrap().is_empty());
    // A field that exists in only one arm reads as null on the other side, and decimals read
    // as the season file shows them rather than as widened 32-bit floats.
    let spec = compare(&s, "intake_success", 0.9, 3);
    assert_eq!(
        serde_json::to_value(spec.validate().unwrap()).unwrap(),
        json!([{"path":"/robots/0/reliability/intake_success","baseline":null,"variant":0.9}])
    );
    let record = go(&compare(&s, "speed", 2.2, 1), 1);
    assert_eq!(record.changes[0].variant, json!(2.2));
    let text = |key: &str| {
        &record
            .held_constant
            .iter()
            .find(|c| c.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
            .text
    };
    assert!(text("season").contains("Season arena revision v1") && text("season").contains("12 s"));
    assert!(text("seeds").contains("same 1 seed: 1."));
    assert_eq!(text("robots"), "Identical in both arms: robots R1, B2, R2.");
    assert_eq!(
        text("focus"),
        "Robot B1: every field except /profile/speed."
    );
    assert!(text("control").contains("No human input"));
    assert!(text("engine").contains(env!("CARGO_PKG_VERSION")));
}

// ---- Runner ----

#[test]
fn identical_spec_gives_identical_bytes_whatever_the_thread_count() {
    let s = arena();
    let mut spec = compare(&s, "speed", 1., 6);
    // Seeds may be listed in any order; trials are always ordered by seed, then arm.
    spec.seeds = vec![5, 2, 9, 1, 30, 4];
    let one = go(&spec, 1);
    let three = go(&spec, 3);
    let bytes = serde_json::to_vec_pretty(&one).unwrap();
    assert_eq!(bytes, serde_json::to_vec_pretty(&three).unwrap());
    assert_eq!(one.status, Status::Complete);
    assert!(one.failures.is_empty());
    verify(&one).unwrap();
    // Both arms saw exactly the same seeds.
    let of = |arm: ArmId| -> Vec<u32> {
        one.trials
            .iter()
            .filter(|t| t.arm == arm)
            .map(|t| t.seed)
            .collect()
    };
    assert_eq!(of(ArmId::Baseline), [1, 2, 4, 5, 9, 30]);
    assert_eq!(of(ArmId::Baseline), of(ArmId::Variant));
    assert_eq!(one.summary.seeds, [1, 2, 4, 5, 9, 30]);
    assert_eq!((one.summary.requested, one.summary.pairs), (6, 6));
    for pair in one.trials.chunks(2) {
        assert_eq!(
            (pair[0].arm, pair[1].arm),
            (ArmId::Baseline, ArmId::Variant)
        );
        assert_eq!(pair[0].seed, pair[1].seed);
    }
    // The configuration hashes are the ones the smoke command prints for each season.
    let config = |s: &Season| hash(&serde_json::to_vec(s).unwrap());
    assert_eq!(one.hashes.baseline, config(&spec.baseline.season));
    assert_eq!(one.hashes.variant, config(&spec.variant.season));
    assert_eq!(one.hashes.baseline, config(&s));
    assert!(one.trials.iter().all(|t| t.config
        == if t.arm == ArmId::Baseline {
            one.hashes.baseline.clone()
        } else {
            one.hashes.variant.clone()
        }));
    // Each trial is the authoritative engine run for that season and seed, with pieces
    // conserved on every tick.
    for t in one.trials.iter().filter(|t| t.seed == 9 || t.seed == 30) {
        let season = if t.arm == ArmId::Baseline {
            &spec.baseline.season
        } else {
            &spec.variant.season
        };
        let mut game = Game::new(season.clone(), t.seed, None).unwrap();
        while !game.done() {
            game.step(Input::default());
            assert!(game.conserved(), "tick {}", game.tick);
        }
        let m = t.metrics.as_ref().unwrap();
        assert_eq!(m.ledger, hash(&serde_json::to_vec(&game.ledger).unwrap()));
        assert_eq!(m.score, game.snapshot().score);
        assert_eq!((m.ticks, m.events), (1200, game.ledger.len()));
    }
    // A much slower robot (1 m/s) scores less: the paired summary says so. Six other sets of
    // six seeds gave the same verdict, so it does not hang on these seeds.
    let primary = one
        .summary
        .metrics
        .iter()
        .find(|m| m.key == one.summary.primary)
        .unwrap();
    assert_eq!(one.summary.primary, "focus.direct_points");
    let paired = primary.paired.as_ref().unwrap();
    assert!(paired.mean < 0. && paired.n == 6, "{paired:?}");
    assert_eq!(one.summary.verdict, paired.verdict);
    assert_eq!(one.summary.verdict, Verdict::FavorsBaseline);
    // Seeds genuinely differ in this arena, so the spread is not zero. The baseline focus
    // robot fills and empties its hopper exactly once in this 12 s match on every seed, so the
    // slower variant carries the spread.
    assert!(primary.variant.as_ref().unwrap().sd.unwrap() > 0.);
    assert_eq!(one.summary.metrics.len(), METRICS.len());
    // No NaN or infinity anywhere in the JSON.
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("NaN") && !text.contains("inf"));
    // The record stays small: metrics and hashes, no event lists.
    assert!(one.events.is_none());
    assert!(text.len() < 200_000, "{} bytes", text.len());
}

#[test]
fn timestamps_and_build_hash_enter_only_the_checksum() {
    let spec = compare(&arena(), "speed", 2., 2);
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    let plain = run(&spec, &options).unwrap();
    options.created = Some("2026-12-15T10:00:00Z".into());
    options.build = Some("b".repeat(64));
    let stamped = run(&spec, &options).unwrap();
    assert_eq!(plain.hashes, stamped.hashes);
    assert_ne!(plain.checksum, stamped.checksum);
    assert_eq!(
        stamped.engine.build.as_deref(),
        Some("b".repeat(64).as_str())
    );
    assert_eq!(stamped.engine.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(plain.engine.build, None);
    verify(&stamped).unwrap();
    let mut edited = stamped.clone();
    edited.created = Some("2027-01-01T00:00:00Z".into());
    assert!(error(verify(&edited)).contains("E_CHECKSUM"));
}

#[test]
fn metrics_follow_the_ledger_and_keep_robot_points_apart_from_alliance_totals() {
    let spec = compare(&arena(), "speed", 2., 3);
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.keep_events = Some(2);
    let record = run(&spec, &options).unwrap();
    verify(&record).unwrap();
    let kept = record.events.as_ref().unwrap();
    assert_eq!(kept.seed, 2);
    for (arm, events) in [
        (ArmId::Baseline, &kept.baseline),
        (ArmId::Variant, &kept.variant),
    ] {
        let trial = record
            .trials
            .iter()
            .find(|t| t.seed == 2 && t.arm == arm)
            .unwrap();
        let m = trial.metrics.as_ref().unwrap();
        assert_eq!(m.ledger, hash(&serde_json::to_vec(events).unwrap()));
        assert_eq!(m.events, events.len());
        // An independent recount in the style of web/metrics.ts.
        for (i, r) in m.robots.iter().enumerate() {
            let own: Vec<&LedgerEvent> = events.iter().filter(|e| e.robot == Some(i)).collect();
            let credits: Vec<&&LedgerEvent> = own
                .iter()
                .filter(|e| {
                    e.side == r.side
                        && e.delta > 0
                        && ["Entry ", "Place ", "Climb "]
                            .iter()
                            .any(|p| e.kind.starts_with(p))
                })
                .collect();
            let points: i32 = credits.iter().map(|e| e.delta).sum();
            assert_eq!(r.direct_points, points);
            assert_eq!(r.points_per_minute, f64::from(points) * 6000. / 1200.);
            assert_eq!(
                r.first_credit_s,
                credits.first().map(|e| f64::from(e.tick) / 100.)
            );
            assert_eq!(
                r.pickups as usize,
                own.iter().filter(|e| e.kind == "Pickup").count()
            );
            assert_eq!(
                r.releases as usize,
                own.iter().filter(|e| e.kind == "Release").count()
            );
            assert_eq!(r.credited_entries as usize, credits.len());
            assert_eq!(
                r.zero_point_entries as usize,
                own.iter()
                    .filter(|e| e.kind.starts_with("Entry ") && e.delta == 0)
                    .count()
            );
            assert_eq!(r.points_by_phase, [points]);
            assert_eq!(r.failures.total(), 0);
        }
        assert!(m.robots.iter().map(|r| r.releases).sum::<u32>() > 0);
        for side in 0..2 {
            let a = &m.alliances[side];
            let total: i32 = events
                .iter()
                .filter(|e| e.side == side)
                .map(|e| e.delta)
                .sum();
            assert_eq!((a.score, a.score), (total, m.score[side]));
            let direct: i32 = m
                .robots
                .iter()
                .filter(|r| r.side == side)
                .map(|r| r.direct_points)
                .sum();
            assert_eq!(a.direct_points, direct);
            assert_eq!(
                a.score,
                a.direct_points + a.awards_from_opponent + a.other_points - a.debits
            );
        }
        assert_eq!(m.margin, m.score[0] - m.score[1]);
    }
    // Asking to keep a seed that is not run is refused.
    options.keep_events = Some(77);
    assert!(error(run(&spec, &options)).contains("E_SEEDS cannot keep events for seed 77"));
}

/// SYNTHETIC ledger lines, written by hand to cover event kinds the arena does not produce:
/// penalties, opponent awards, dislodged pieces, corrections and the four reliability failure
/// kinds. They are not engine output.
#[test]
fn metrics_separate_debits_opponent_awards_and_failures_on_synthetic_events() {
    let mut v = arena_json();
    v["phases"] = json!([
        {"id":"auto","ticks":300,"control":"Drive","active":"Both","count_entries":false},
        {"id":"drive","ticks":900,"control":"Drive","active":"Both","count_entries":false}
    ]);
    let s = season(&v);
    let line = |tick, phase, kind: &'static str, robot, side, delta| Line {
        tick,
        phase,
        kind,
        robot,
        side,
        delta,
    };
    let events = vec![
        line(40, 0, "Pickup", Some(0), 0, 0),
        line(90, 0, "Release", Some(0), 0, 0),
        line(150, 0, "Entry blue-basket", Some(0), 0, 3),
        line(200, 0, "Intake miss", Some(0), 0, 0),
        line(320, 1, "Release", Some(0), 0, 0),
        line(330, 1, "Entry blue-basket", Some(0), 0, 0),
        line(340, 1, "Entry red-basket", Some(0), 1, 3),
        line(400, 1, "Feed jam", Some(0), 0, 0),
        line(410, 1, "Feed jam", Some(0), 0, 0),
        line(420, 1, "Placement failed slot-a", Some(0), 0, 0),
        line(430, 1, "Climb slip", Some(0), 0, 0),
        line(500, 1, "Place slot-a", Some(0), 0, 4),
        line(600, 1, "Climb bar", Some(0), 0, 10),
        line(610, 1, "Rule zone Penalty(2)", Some(0), 0, -2),
        line(620, 1, "Rule contact OpponentAward(5) vs R1", Some(0), 1, 5),
        line(630, 1, "Dislodged slot-a", None, 0, -4),
        line(640, 1, "Rule bonus Award(6)", None, 0, 6),
        line(650, 1, "Correction: referee", None, 1, -1),
        line(700, 1, "Entry red-basket", Some(1), 1, 3),
    ];
    let robot = |inventory, completed| FinalRobot {
        inventory,
        completed,
        timeout: false,
        stalled: false,
        missed: 0,
    };
    let end = Final {
        tick: 1200,
        score: [17, 10],
        entries: [1, 2],
        ranking: [2, 0],
        robots: vec![
            robot(1, Some(250)),
            robot(0, None),
            robot(0, None),
            robot(0, None),
        ],
    };
    let m = measure(&s, 0, events.iter().copied(), &end, "synthetic".into()).unwrap();
    let b1 = &m.robots[0];
    // Direct points are the robot's own positive credits for its own alliance: 3 + 4 + 10.
    // The entry it put in the red basket scored for red and is not its credit.
    assert_eq!(b1.direct_points, 17);
    assert_eq!(b1.points_by_phase, [3, 14]);
    assert_eq!(b1.points_per_minute, 85.);
    assert_eq!(b1.first_credit_s, Some(1.5));
    assert_eq!((b1.pickups, b1.releases), (1, 2));
    assert_eq!((b1.credited_entries, b1.placements, b1.climbs), (1, 1, 1));
    assert_eq!(b1.zero_point_entries, 1);
    let f = &b1.failures;
    assert_eq!(
        (
            f.intake_miss,
            f.feed_jam,
            f.placement_failed,
            f.climb_slip,
            f.total()
        ),
        (1, 2, 1, 1, 5)
    );
    assert_eq!((b1.final_inventory, b1.auto.completed_tick), (1, Some(250)));
    assert_eq!(m.robots[1].direct_points, 3);
    // Alliance totals: penalties and removed pieces are debits; the award blue's foul gave red
    // is kept apart and does not lower blue's score.
    let (blue, red) = (&m.alliances[0], &m.alliances[1]);
    assert_eq!((blue.score, blue.direct_points, blue.debits), (17, 17, 6));
    assert_eq!((blue.awards_from_opponent, blue.other_points), (0, 6));
    assert_eq!(blue.points_by_phase, [3, 14]);
    assert_eq!((red.score, red.direct_points, red.debits), (10, 3, 1));
    assert_eq!((red.awards_from_opponent, red.other_points), (5, 3));
    assert_eq!(
        (
            blue.ranking_points,
            blue.credited_entries,
            red.credited_entries
        ),
        (2, 1, 2)
    );
    assert_eq!((m.margin, m.result), (7, MatchResult::Win));
    let value = |key: &str| METRICS.iter().find(|x| x.key == key).unwrap().value(&m, 0);
    assert_eq!(value("alliance.debits"), Some(6.));
    assert_eq!(value("alliance.awards_to_opponent"), Some(5.));
    assert_eq!(value("opponent.score"), Some(10.));
    assert_eq!(value("focus.failures"), Some(5.));
    assert_eq!(value("focus.auto_completed_s"), Some(2.5));
    assert_eq!(
        METRICS
            .iter()
            .find(|x| x.key == "focus.first_credit_s")
            .unwrap()
            .value(&m, 2),
        None
    );
    // From red's side the same match is a loss.
    let red_view = measure(&s, 1, events.iter().copied(), &end, "synthetic".into()).unwrap();
    assert_eq!((red_view.margin, red_view.result), (-7, MatchResult::Loss));
    // A ledger that does not add up to the score is refused.
    let mut wrong = end.clone();
    wrong.score = [18, 10];
    assert!(error(measure(
        &s,
        0,
        events.iter().copied(),
        &wrong,
        String::new()
    ))
    .contains("do not match the final score"));
}

/// Finding legacy-3. A scoreless entry into the OPPONENT's target counts in the stored
/// `zero_point_entries`, which web/metrics.ts reports as an own-goal entry instead. The stored
/// count is hashed into every version 2 record and recomputed from retained events by `verify`,
/// so its meaning is kept. The label is kept too (records store it and the web checks its own
/// labels against them); the experiment views add a note that says which entries it counts
/// (web/experiments.ts `metricNotes`, tested in web/experiments.test.ts).
#[test]
fn zero_point_entries_count_either_alliance_target() {
    let s = arena();
    let line = |tick, kind: &'static str, side, delta| Line {
        tick,
        phase: 0,
        kind,
        robot: Some(0),
        side,
        delta,
    };
    // B1 (blue, side 0): one scoreless entry into each alliance's basket.
    let events = [
        line(100, "Entry blue-basket", 0, 0),
        line(200, "Entry red-basket", 1, 0),
    ];
    let still = FinalRobot {
        inventory: 0,
        completed: None,
        timeout: false,
        stalled: false,
        missed: 0,
    };
    let end = Final {
        tick: 1200,
        score: [0, 0],
        entries: [0, 0],
        ranking: [0, 0],
        robots: vec![still.clone(), still.clone(), still.clone(), still],
    };
    let m = measure(&s, 0, events.iter().copied(), &end, "synthetic".into()).unwrap();
    assert_eq!(m.robots[0].zero_point_entries, 2);
}

#[test]
fn cancellation_keeps_only_complete_pairs() {
    let spec = compare(&arena(), "speed", 2., 8);
    let cancel = AtomicBool::new(false);
    let seen = AtomicUsize::new(0);
    let report = |p: Progress| {
        assert_eq!(p.total, 16);
        // Progress rises by one per finished trial.
        assert_eq!(seen.fetch_add(1, Ordering::SeqCst) + 1, p.completed);
        // With two workers at most one other trial is in flight when the fifth finishes, so
        // at least two whole pairs are always kept and never all eight.
        if p.completed >= 5 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    options.progress = Some(&report);
    let record = run(&spec, &options).unwrap();
    assert_eq!(record.status, Status::Cancelled);
    assert!(seen.load(Ordering::SeqCst) < 16);
    let pairs = record.trials.len() / 2;
    assert!((2..8).contains(&pairs), "{pairs} pairs");
    for pair in record.trials.chunks(2) {
        assert_eq!(pair[0].seed, pair[1].seed);
        assert_eq!(
            (pair[0].arm, pair[1].arm),
            (ArmId::Baseline, ArmId::Variant)
        );
        assert!(pair.iter().all(|t| t.metrics.is_some()));
    }
    // Statistics cover the complete pairs and nothing else.
    assert_eq!((record.summary.requested, record.summary.pairs), (8, pairs));
    let kept: Vec<u32> = record.trials.chunks(2).map(|p| p[0].seed).collect();
    assert_eq!(record.summary.seeds, kept);
    let primary = &record.summary.metrics[0];
    assert_eq!(primary.paired.as_ref().unwrap().n, pairs);
    assert_eq!(primary.baseline.as_ref().unwrap().n, pairs);
    // The kept pairs are exactly what an uninterrupted run gives for those seeds.
    let full = go(&spec, 3);
    for t in &record.trials {
        assert!(full.trials.contains(t));
    }
    verify(&record).unwrap();
    assert!(
        error(reproduce(&record, &Options::new(&AtomicBool::new(false))))
            .contains("cancelled record")
    );
    // Cancelled before it starts: an honest empty record.
    let stopped = AtomicBool::new(true);
    let empty = run(&spec, &Options::new(&stopped)).unwrap();
    assert_eq!(
        (empty.status, empty.trials.len(), empty.summary.pairs),
        (Status::Cancelled, 0, 0)
    );
    assert_eq!(empty.summary.verdict, Verdict::Inconclusive);
    assert!(empty.summary.limitations[0].contains("nothing to compare"));
    assert!(empty
        .summary
        .metrics
        .iter()
        .all(|m| m.paired.is_none() && m.baseline.is_none()));
    verify(&empty).unwrap();
}

#[test]
fn a_failing_trial_is_recorded_and_does_not_take_down_the_others() {
    let s = arena();
    let spec = compare(&s, "speed", 2., 6);
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(3);
    // SYNTHETIC failures injected through the trial seam: one panic, one reported error.
    let record = run_with(&spec, &options, |season, seed, slot, cancel, keep| {
        let variant = season.robots[0].profile.speed == 2.;
        if seed == 3 && variant {
            panic!("synthetic panic injected by the test");
        }
        if seed == 5 && !variant {
            return Err(Stop::Failed(
                "synthetic failure injected by the test".into(),
            ));
        }
        simulate(season, seed, slot, cancel, keep)
    })
    .unwrap();
    assert_eq!(record.status, Status::Partial);
    assert_eq!(record.trials.len(), 12, "every trial is listed");
    assert_eq!(
        serde_json::to_value(&record.failures).unwrap(),
        json!([
            {"seed":3,"arm":"Variant","error":"Engine panic: synthetic panic injected by the test"},
            {"seed":5,"arm":"Baseline","error":"synthetic failure injected by the test"}
        ])
    );
    for t in &record.trials {
        assert_eq!(t.error.is_some(), t.metrics.is_none());
    }
    assert_eq!(
        record.trials.iter().filter(|t| t.metrics.is_some()).count(),
        10
    );
    // Only seeds that finished in both arms are compared.
    assert_eq!((record.summary.requested, record.summary.pairs), (6, 4));
    assert_eq!(record.summary.seeds, [1, 2, 4, 6]);
    verify(&record).unwrap();
    // The surviving trials are the same as in a clean run.
    let clean = go(&spec, 2);
    assert_eq!(clean.status, Status::Complete);
    for t in record.trials.iter().filter(|t| t.metrics.is_some()) {
        assert!(clean.trials.contains(t));
    }
}

#[test]
fn a_real_engine_fault_is_reported_per_trial() {
    // The relay season with 65 rules that each queue eight transitions at the start overflows
    // the engine's pending-transition limit on the first tick (see tests/engine.rs).
    let mut v: Value = serde_json::from_str(include_str!("../seasons/relay.json")).unwrap();
    let mut rule = v["rules"][0].clone();
    rule["on"] = json!("PhaseStart");
    rule["when"] = json!("Always");
    rule["effects"] = json!(vec![
        json!({"Transition":{"after":1000,"change":{"Source":{"id":"reserve","open":true}}}});
        8
    ]);
    v["rules"] = Value::Array(
        (0..65)
            .map(|i| {
                rule["id"] = json!(format!("flood{i}"));
                rule.clone()
            })
            .collect(),
    );
    let record = go(&compare(&season(&v), "speed", 2., 2), 2);
    assert_eq!(record.status, Status::Partial);
    assert_eq!(record.failures.len(), 4);
    assert!(record
        .failures
        .iter()
        .all(|f| f.error.starts_with("Engine fault at tick")
            && f.error.contains("Pending transition limit")));
    assert_eq!(record.summary.pairs, 0);
    assert_eq!(record.summary.verdict, Verdict::Inconclusive);
    verify(&record).unwrap();
}

// ---- Verification ----

#[test]
fn verify_rejects_any_edited_score_trial_or_summary() {
    let spec = compare(&arena(), "reaction_time", 0.5, 5);
    let record = go(&spec, 3);
    verify(&record).unwrap();
    // Through text and back: still valid, byte for byte.
    let text = serde_json::to_vec_pretty(&record).unwrap();
    let Record::Experiment(back) = read_record(&text).unwrap() else {
        panic!("not an experiment record")
    };
    assert_eq!(serde_json::to_vec_pretty(&*back).unwrap(), text);

    let metrics =
        |r: &mut ExperimentRecord, i: usize| r.trials[i].metrics.as_mut().unwrap().clone();
    // 1. A plain edit breaks the checksum.
    let mut edited = record.clone();
    edited.trials[0].metrics.as_mut().unwrap().score[0] += 3;
    assert!(error(verify(&edited)).contains("E_CHECKSUM"));
    let mut as_json: Value = serde_json::from_slice(&text).unwrap();
    as_json["summary"]["metrics"][0]["paired"]["mean"] = json!(99.5);
    assert!(error(read_record(&serde_json::to_vec(&as_json).unwrap())).contains("E_CHECKSUM"));
    // 2. An edited score with a recomputed checksum contradicts the trial's own arithmetic.
    let mut edited = record.clone();
    edited.trials[0].metrics.as_mut().unwrap().score[0] += 3;
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS seed 1 Baseline was edited"));
    // 3. An edited robot total with checksum and results hash recomputed still fails.
    let mut edited = record.clone();
    edited.trials[1].metrics.as_mut().unwrap().robots[0].direct_points += 3;
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS seed 1 Variant was edited"));
    // 4. An edited summary with only the checksum recomputed fails the results hash; with the
    //    results hash recomputed too it fails re-derivation from the trials.
    let mut edited = record.clone();
    edited.summary.verdict = Verdict::FavorsVariant;
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_HASH"));
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_DERIVED the stored summary"));
    let mut edited = record.clone();
    edited.summary.metrics[0].paired.as_mut().unwrap().ci95 = Some([1., 2.]);
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_DERIVED the stored summary"));
    // 5. Dropped, reordered or relabelled trials.
    let mut edited = record.clone();
    edited.trials.truncate(8);
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_STATUS"));
    let mut edited = record.clone();
    edited.trials.swap(0, 1);
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS"));
    let mut edited = record.clone();
    edited.trials[2].config = "0".repeat(64);
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS"));
    let mut edited = record.clone();
    edited.status = Status::Partial;
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_STATUS"));
    // A structurally broken trial is an error, never a panic.
    let mut edited = record.clone();
    edited.trials[0]
        .metrics
        .as_mut()
        .unwrap()
        .robots
        .truncate(1);
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS seed 1 Baseline was edited"));
    let mut edited = record.clone();
    edited.trials[0].metrics.as_mut().unwrap().robots[0].side = 5;
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS"));
    let mut edited = record.clone();
    edited.trials[0].metrics.as_mut().unwrap().robots[0]
        .points_by_phase
        .clear();
    reseal(&mut edited);
    assert!(error(verify(&edited)).contains("E_TRIALS"));
    // 6. An edited spec, change list or provenance.
    let mut edited = record.clone();
    edited.spec.seeds.push(77);
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_STATUS"));
    let mut edited = record.clone();
    edited.spec.variant.season.robots[0].profile.capacity = 9;
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_SINGLE"));
    let mut edited = record.clone();
    edited.changes[0].variant = json!(7);
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_DERIVED the stored changes"));
    let mut edited = record.clone();
    edited.provenance.inputs = Inputs::Uncertain;
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_DERIVED the stored provenance"));
    let mut edited = record.clone();
    edited.hashes.baseline = "f".repeat(64);
    resign(&mut edited);
    assert!(
        error(verify(&edited)).contains("E_TRIALS") || error(verify(&edited)).contains("E_HASH")
    );
    // 7. A forgery that keeps every stored number consistent (an unconstrained count changed,
    //    summary, hash and checksum all recomputed) passes the consistency check; only the
    //    rerun catches it. This is the stated limit of verify().
    let mut forged = record.clone();
    let mut m = metrics(&mut forged, 0);
    m.robots[0].pickups += 5;
    forged.trials[0].metrics = Some(m);
    forged.summary = summarize(&forged.spec, &forged.trials, &forged.provenance);
    reseal(&mut forged);
    verify(&forged).unwrap();
    let cancel = AtomicBool::new(false);
    assert!(error(reproduce(&forged, &Options::new(&cancel))).contains("E_REPRODUCE"));
    // The honest record reproduces.
    let again = reproduce(&record, &Options::new(&cancel)).unwrap();
    assert_eq!(again.hashes, record.hashes);
    // Unknown versions and formats are refused.
    let mut other = as_json.clone();
    other["version"] = json!(3);
    assert!(error(read_record(&serde_json::to_vec(&other).unwrap())).contains("E_VERSION"));
    assert!(error(read_record(b"{not json")).contains("E_RECORD"));
}

#[test]
fn provenance_states_calibration_inputs_driver_and_role() {
    let mut v = arena_json();
    v["robots"][1]["reliability"] = json!({"intake_success":0.9});
    v["robots"][2]["driver"] = json!({"label":"Experienced (uncalibrated)","aim_error":0.03});
    v["robots"][3]["calibration"] = json!({"id":"red-two","hash":"a".repeat(64),
        "status":"Partial","measured":2,"fitted":0,"estimated":1,"defaults":3,
        "synthetic":true,"fingerprint":"b".repeat(64)});
    v["robots"][3]["bot"] = Value::Null;
    let record = go(&compare(&season(&v), "speed", 2., 1), 1);
    let p = &record.provenance;
    assert_eq!(p.inputs, Inputs::Uncertain);
    assert_eq!((p.baseline.len(), p.variant.len()), (4, 4));
    let b = &p.baseline;
    assert_eq!(
        (b[0].inputs, b[1].inputs, b[2].inputs, b[3].inputs),
        (
            Inputs::Nominal,
            Inputs::Uncertain,
            Inputs::Uncertain,
            Inputs::Nominal
        )
    );
    assert_eq!(b[0].calibration_label, "Uncalibrated, builder values");
    assert!(b[0].calibration.is_none());
    assert_eq!(
        b[3].calibration_label,
        "Partial, profile red-two (synthetic data)"
    );
    assert_eq!(b[3].calibration.as_ref().unwrap().measured, 2);
    assert_eq!(b[2].driver.as_deref(), Some("Experienced (uncalibrated)"));
    assert_eq!(b[0].driver, None);
    assert_eq!(serde_json::to_value(b[2].role).unwrap(), json!("Hybrid"));
    assert_eq!(
        (b[3].role, b[3].control.as_str()),
        (None, "Built-in planner, no bot policy")
    );
    assert_eq!(b[0].control, "Bot policy");
    assert!(record
        .summary
        .limitations
        .iter()
        .any(|s| s.starts_with("Uncertain inputs")));
    assert!(record
        .summary
        .limitations
        .iter()
        .any(|s| s.contains("6 of 8 robots use uncalibrated")));
    assert!(record.summary.limitations[0].contains("One seed"));
    // A nominal arena says so.
    let nominal = go(&compare(&arena(), "speed", 2., 1), 1);
    assert_eq!(nominal.provenance.inputs, Inputs::Nominal);
    assert!(nominal
        .summary
        .limitations
        .iter()
        .any(|s| s.starts_with("Nominal inputs")));
    // Setting a reliability parameter makes the variant, and so the experiment, uncertain.
    let made = go(&compare(&arena(), "intake_success", 0.9, 1), 1);
    assert_eq!(made.provenance.inputs, Inputs::Uncertain);
    assert_eq!(made.provenance.baseline[0].inputs, Inputs::Nominal);
    assert_eq!(made.provenance.variant[0].inputs, Inputs::Uncertain);
}

// ---- Legacy version 1 records ----

/// The two fixtures are real version 1 records written by the existing desktop `compare()` on
/// seasons/range.json (fire_ticks 25 to 50, seed 42), one with a single lane and one with the
/// robot's `lanes` set to 3.
#[test]
fn version_1_records_read_as_legacy_with_the_true_total_shot_rate() {
    let read = |bytes: &[u8]| match read_record(bytes).unwrap() {
        Record::Legacy(r) => *r,
        _ => panic!("not read as a legacy record"),
    };
    let single = read(include_bytes!("fixtures/comparison_v1_single_lane.json"));
    assert!(single.legacy);
    assert_eq!((single.version, single.slot, single.seed), (1, 0, 42));
    assert_eq!(
        (single.robot.as_str(), single.mode.as_str()),
        ("B1", "timed bots")
    );
    let p = &single.parameter;
    assert_eq!(
        (p.key.as_str(), p.id.as_str(), p.unit.as_str()),
        ("fire_ticks", "shot_rate", "pieces/s")
    );
    assert_eq!((p.baseline_raw, p.variant_raw), (25., 50.));
    assert_eq!((p.baseline, p.variant), (4., 2.));
    assert!(single.notes[0].contains("Legacy version 1 record: one seed"));
    assert!(!single.notes.iter().any(|n| n.contains("per lane")));
    assert_eq!(
        serde_json::to_value(&single.changes).unwrap(),
        json!([{"path":"/robots/0/profile/fire_ticks","baseline":25,"variant":50}])
    );
    // Metrics recomputed from the stored events: the range cycle scores one 3-point entry.
    assert_eq!(single.trials.len(), 2);
    for (t, arm) in single.trials.iter().zip([ArmId::Baseline, ArmId::Variant]) {
        let m = t.metrics.as_ref().unwrap();
        assert_eq!((t.arm, t.seed), (arm, 42));
        assert_eq!((m.score, m.ticks, m.events), ([3, 0], 1000, 3));
        let r = &m.robots[0];
        assert_eq!(
            (r.direct_points, r.pickups, r.releases, r.credited_entries),
            (3, 1, 1, 1)
        );
        assert_eq!(r.points_per_minute, 18.);
    }
    assert_eq!(
        (single.summary.pairs, single.summary.verdict),
        (1, Verdict::Inconclusive)
    );
    assert!(single.summary.limitations[0].contains("One seed"));

    let three = read(include_bytes!("fixtures/comparison_v1_three_lane.json"));
    let p = &three.parameter;
    // Version 1 showed 4 and 2 pieces/s; with three lanes the configuration fires 12 and 6.
    assert_eq!((p.baseline_raw, p.variant_raw), (25., 50.));
    assert_eq!((p.baseline, p.variant), (12., 6.));
    let note = three.notes.iter().find(|n| n.contains("per lane")).unwrap();
    assert!(
        note.contains("3 lanes") && note.contains("showed 4 and 2 pieces/s"),
        "{note}"
    );
    assert!(note.contains("total of 12 and 6 pieces/s"), "{note}");

    // A damaged version 1 record is refused, whatever the whitespace.
    let text = include_str!("fixtures/comparison_v1_single_lane.json");
    let compact = serde_json::to_vec(&serde_json::from_str::<Value>(text).unwrap()).unwrap();
    // Re-serializing may reorder keys depending on the serde_json build, so only the original
    // bytes are required to verify; an edit must always fail.
    let _ = read_record(&compact);
    let edited = text.replacen("\"score\": [\n        3,", "\"score\": [\n        30,", 1);
    assert_ne!(edited, text, "the edit must hit the stored score");
    assert!(error(read_record(edited.as_bytes())).contains("E_CHECKSUM"));
    let no_sum = text.replacen("\"checksum\"", "\"checksun\"", 1);
    assert!(read_record(no_sum.as_bytes()).is_err());
}

// ---- Sensitivity sweeps ----

fn sweep_spec(values: &[f64], n: u32) -> SweepSpec {
    SweepSpec {
        version: VERSION,
        name: "Arena speed sweep".into(),
        question: "How do B1's direct points respond to top speed?".into(),
        season: arena(),
        slot: 0,
        parameter: "speed".into(),
        values: values.to_vec(),
        seeds: seeds(n),
        metric: "focus.direct_points".into(),
    }
}
fn sweep_with(spec: &SweepSpec, threads: usize) -> SweepRecord {
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(threads);
    run_sweep(spec, &options).unwrap()
}

#[test]
fn sweep_runs_every_value_on_matched_seeds_and_verifies() {
    let spec = sweep_spec(&[3.5, 0.6, 2.], 4);
    let record = sweep_with(&spec, 3);
    let bytes = serde_json::to_vec_pretty(&record).unwrap();
    assert_eq!(
        bytes,
        serde_json::to_vec_pretty(&sweep_with(&spec, 1)).unwrap()
    );
    assert_eq!(
        (record.status, record.kind),
        (Status::Complete, Kind::Sensitivity)
    );
    assert_eq!(record.format, sweep::FORMAT);
    assert_eq!(
        (record.parameter.robot.as_str(), record.parameter.current),
        ("B1", 3.5)
    );
    assert_eq!(record.parameter.unit, "m/s");
    assert_eq!(record.points.len(), 3);
    // The reference is the first value; here it is the unchanged season.
    assert_eq!(record.points[0].config, record.hashes.season);
    assert!(record.points[0].paired.is_none());
    for (point, value) in record.points.iter().zip([3.5, 0.6, 2.]) {
        assert_eq!((point.entered, point.effective), (value, value));
        assert_eq!(
            point.trials.iter().map(|t| t.seed).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert_eq!(point.stats.as_ref().unwrap().n, 4);
    }
    assert_eq!(record.points[1].paired.as_ref().unwrap().n, 4);
    assert_eq!(record.analysis.matched, 4);
    assert_eq!(record.analysis.gains.len(), 2);
    assert_eq!(
        (record.analysis.gains[0].from, record.analysis.gains[1].to),
        (0.6, 3.5)
    );
    // Each point is the same engine run a paired experiment makes for that season and seed.
    let pair = go(
        &single_variable(&arena(), 0, "speed", 0.6, seeds(4), None, None).unwrap(),
        2,
    );
    for (k, t) in record.points[1].trials.iter().enumerate() {
        assert_eq!(t.metrics, pair.trials[2 * k + 1].metrics);
        assert_eq!(
            record.points[0].trials[k].metrics,
            pair.trials[2 * k].metrics
        );
    }
    assert_eq!(
        record.points[1].paired,
        pair.summary
            .metrics
            .iter()
            .find(|m| m.key == "focus.direct_points")
            .unwrap()
            .paired
    );
    assert!(record
        .limitations
        .iter()
        .any(|s| s.contains("not adjusted for comparing several values")));
    verify_sweep(&record).unwrap();
    let Record::Sweep(back) = read_record(&bytes).unwrap() else {
        panic!("not a sweep record")
    };
    assert_eq!(serde_json::to_vec_pretty(&*back).unwrap(), bytes);
    // Edits are rejected.
    let reseal = |r: &mut SweepRecord| {
        r.hashes.results = hash(&serde_json::to_vec(&(r.status, &r.points)).unwrap());
        r.checksum = String::new();
        r.checksum = hash(&serde_json::to_vec(r).unwrap());
    };
    let mut edited = record.clone();
    edited.analysis.reversal = !edited.analysis.reversal;
    assert!(error(verify_sweep(&edited)).contains("E_CHECKSUM"));
    reseal(&mut edited);
    assert!(error(verify_sweep(&edited)).contains("E_DERIVED"));
    let mut edited = record.clone();
    edited.points[1].stats.as_mut().unwrap().mean += 1.;
    reseal(&mut edited);
    assert!(error(verify_sweep(&edited)).contains("E_DERIVED"));
    let mut edited = record.clone();
    edited.points[2].trials[0].metrics.as_mut().unwrap().score[1] += 1;
    reseal(&mut edited);
    assert!(error(verify_sweep(&edited)).contains("E_TRIALS"));
    let mut edited = record.clone();
    edited.points[0].trials[1]
        .metrics
        .as_mut()
        .unwrap()
        .robots
        .clear();
    reseal(&mut edited);
    assert!(error(verify_sweep(&edited)).contains("E_TRIALS"));
    let mut edited = record.clone();
    edited.points.pop();
    reseal(&mut edited);
    assert!(error(verify_sweep(&edited)).contains("E_TRIALS one point per value"));
    let mut edited = record.clone();
    edited.points[2].effective = 2.5;
    reseal(&mut edited);
    assert!(error(verify_sweep(&edited)).contains("E_DERIVED"));
}

#[test]
fn sweep_spec_limits_and_cancellation() {
    let reject = |edit: &dyn Fn(&mut SweepSpec), code: &str| {
        let mut spec = sweep_spec(&[3.5, 2.], 3);
        edit(&mut spec);
        let message = error(spec.plan());
        assert!(message.contains(code), "expected {code}, got {message}");
    };
    reject(&|s| s.values = vec![2.], "E_VALUES supply 2 to 9 values");
    reject(
        &|s| s.values = (1..=10).map(f64::from).collect(),
        "E_VALUES supply 2 to 9 values",
    );
    reject(&|s| s.seeds = seeds(31), "E_SEEDS supply 1 to 30");
    reject(&|s| s.seeds = vec![], "E_SEEDS");
    reject(
        &|s| s.metric = "focus.vibes".into(),
        "E_METRIC unknown metric",
    );
    reject(
        &|s| s.parameter = "arm_time".into(),
        "E_UNAVAILABLE arm_time: Robot B1 has no arm",
    );
    reject(&|s| s.values = vec![2., 50.], "outside 0.1 to 12");
    reject(&|s| s.slot = 8, "E_SLOT");
    reject(&|s| s.version = 1, "E_VERSION");
    reject(&|s| s.question = String::new(), "E_QUESTION");
    // Values must stay distinct after quantization: 4 and 4.05 pieces/s are both 25 ticks.
    reject(
        &|s| {
            s.parameter = "shot_rate".into();
            s.values = vec![2., 4., 4.05];
        },
        "E_VALUES values 4 and 4.05 are both simulated as 4 pieces/s",
    );
    reject(
        &|s| {
            s.season.phases[0].ticks = 60000;
            s.values = (1..=9).map(f64::from).collect();
            s.seeds = seeds(8);
        },
        "E_WORK",
    );
    // A cancelled sweep keeps whole seeds only. With two workers at most one other trial is
    // in flight when the seventh finishes, so the six trials of the first two seeds have all
    // started and at most one of them is unfinished: at least one whole seed is always kept.
    let spec = sweep_spec(&[3.5, 2., 1.], 5);
    let cancel = AtomicBool::new(false);
    let report = |p: Progress| {
        if p.completed >= 7 {
            cancel.store(true, Ordering::SeqCst);
        }
    };
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    options.progress = Some(&report);
    let record = run_sweep(&spec, &options).unwrap();
    assert_eq!(record.status, Status::Cancelled);
    let kept = record.points[0].trials.len();
    assert!((1..5).contains(&kept), "{kept} seeds kept");
    assert!(record
        .points
        .iter()
        .all(|p| p.trials.len() == kept && p.trials.iter().all(|t| t.metrics.is_some())));
    assert_eq!(record.analysis.matched, kept);
    verify_sweep(&record).unwrap();
    // Cancelled before it starts: no seeds, no statistics, still a valid record.
    let stopped = AtomicBool::new(true);
    let empty = run_sweep(&spec, &Options::new(&stopped)).unwrap();
    assert_eq!(empty.status, Status::Cancelled);
    assert!(empty
        .points
        .iter()
        .all(|p| p.trials.is_empty() && p.stats.is_none() && p.paired.is_none()));
    assert_eq!(
        (empty.analysis.matched, empty.analysis.reversal),
        (0, false)
    );
    verify_sweep(&empty).unwrap();
    // A failed trial leaves the sweep Partial and its seed out of the matched statistics.
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    let record = sweep::run_sweep_with(&spec, &options, |season, seed, slot, cancel, keep| {
        if seed == 2 && season.robots[0].profile.speed == 2. {
            return Err(Stop::Failed(
                "synthetic failure injected by the test".into(),
            ));
        }
        simulate(season, seed, slot, cancel, keep)
    })
    .unwrap();
    assert_eq!(record.status, Status::Partial);
    assert_eq!(
        serde_json::to_value(&record.failures).unwrap(),
        json!([{"entered":2.0,"seed":2,"error":"synthetic failure injected by the test"}])
    );
    assert_eq!(record.analysis.matched, 4);
    assert!(record
        .points
        .iter()
        .all(|p| p.stats.as_ref().unwrap().n == 4));
    verify_sweep(&record).unwrap();
}

/// SYNTHETIC numbers, constructed to exercise the analysis rules. Each inner list is one
/// value's metric over five matched seeds. They are not simulation output.
#[test]
fn sweep_analysis_flags_reversal_and_diminishing_returns_on_constructed_data() {
    let around =
        |mean: f64| -> Vec<f64> { [-1., 0.5, 0., -0.5, 1.].iter().map(|d| mean + d).collect() };
    // Each value shifts every seed by the same amount plus a little seed-specific wobble.
    let shifted = |base: &[f64], shift: f64, wobble: f64| -> Vec<f64> {
        base.iter()
            .enumerate()
            .map(|(k, v)| v + shift + wobble * (k as f64 - 2.))
            .collect()
    };
    let base = around(10.);
    let run = |better: bool, values: &[f64], samples: &[Vec<f64>]| {
        analyze("synthetic.metric", better, values, samples).1
    };

    // Saturating gain: +10, +4, +1 per unit. Every value beats the reference clearly.
    let a = run(
        true,
        &[1., 2., 3., 4.],
        &[
            base.clone(),
            shifted(&base, 10., 0.1),
            shifted(&base, 14., 0.1),
            shifted(&base, 15., 0.1),
        ],
    );
    assert!(a.diminishing_returns && !a.reversal, "{a:?}");
    assert!(a
        .gains
        .iter()
        .zip([10., 4., 1.])
        .all(|(g, want)| (g.change - want).abs() < 1e-9 && (g.per_unit - want).abs() < 1e-9));
    assert_eq!((a.best, a.matched), (Some(4.), 5));
    assert!(a.notes.iter().any(|n| n.starts_with("Diminishing returns")));

    // Steady gain: no diminishing returns, no reversal.
    let a = run(
        true,
        &[1., 2., 3., 4.],
        &[
            base.clone(),
            shifted(&base, 5., 0.1),
            shifted(&base, 10., 0.1),
            shifted(&base, 15., 0.1),
        ],
    );
    assert!(
        !a.diminishing_returns && !a.reversal && a.notes.is_empty(),
        "{a:?}"
    );
    // Accelerating gain is not diminishing either.
    let a = run(
        true,
        &[1., 2., 3.],
        &[
            base.clone(),
            shifted(&base, 1., 0.1),
            shifted(&base, 9., 0.1),
        ],
    );
    assert!(!a.diminishing_returns);
    // Two values cannot show a trend in the gains.
    let a = run(true, &[1., 2.], &[base.clone(), shifted(&base, 5., 0.1)]);
    assert!(!a.diminishing_returns && a.gains.len() == 1);

    // Values are analysed in ascending order whatever order they were entered in, and a
    // per-unit gain accounts for uneven spacing: +8 over 1 unit, then +8 over 4 units.
    let a = run(
        true,
        &[1., 6., 2.],
        &[
            base.clone(),
            shifted(&base, 16., 0.1),
            shifted(&base, 8., 0.1),
        ],
    );
    assert!(a
        .gains
        .iter()
        .zip([(1., 2., 8.), (2., 6., 2.)])
        .all(|(g, (from, to, rate))| g.from == from
            && g.to == to
            && (g.per_unit - rate).abs() < 1e-9));
    assert!(a.diminishing_returns);

    // Lower is better (for example time to first credit): falling 50, 30, 22, 20 saturates.
    let slow = around(50.);
    let a = run(
        false,
        &[1., 2., 3., 4.],
        &[
            slow.clone(),
            shifted(&slow, -20., 0.1),
            shifted(&slow, -28., 0.1),
            shifted(&slow, -30., 0.1),
        ],
    );
    assert!(
        a.diminishing_returns && !a.reversal && a.best == Some(4.),
        "{a:?}"
    );
    // A metric that improves as the parameter goes DOWN and saturates at the low end.
    let a = run(
        true,
        &[4., 3., 2., 1.],
        &[
            base.clone(),
            shifted(&base, 10., 0.1),
            shifted(&base, 14., 0.1),
            shifted(&base, 15., 0.1),
        ],
    );
    assert!(a.diminishing_returns && a.best == Some(1.), "{a:?}");
    assert!(a.notes[0].contains("last step down"));

    // Reversal by sign: one value helps, another hurts.
    let a = run(
        true,
        &[2., 1., 3.],
        &[
            base.clone(),
            shifted(&base, -4., 0.1),
            shifted(&base, 4., 0.1),
        ],
    );
    assert!(a.reversal, "{a:?}");
    assert!(a.notes.iter().any(
        |n| n.contains("positive for some values and negative for others")
            && n.contains("reference lies inside the swept range")
    ));
    // Reversal by interval: one value's interval contains zero, another's excludes it.
    let (stats, a) = analyze(
        "synthetic.metric",
        true,
        &[1., 2., 3.],
        &[
            base.clone(),
            shifted(&base, 0.4, 2.),
            shifted(&base, 6., 0.1),
        ],
    );
    let ci = |i: usize| stats[i].paired.as_ref().unwrap().ci95.unwrap();
    assert!(ci(1)[0] < 0. && ci(1)[1] > 0. && ci(2)[0] > 0.);
    assert!(a.reversal);
    assert!(a
        .notes
        .iter()
        .any(|n| n.contains("beyond their 95% interval while others do not")));
    assert!(!a
        .notes
        .iter()
        .any(|n| n.contains("positive for some values and negative")));
    assert!(
        stats[0].paired.is_none(),
        "the reference has no paired comparison"
    );
    // No reversal when every value is indistinguishable from the reference.
    let a = run(
        true,
        &[1., 2., 3.],
        &[
            base.clone(),
            shifted(&base, 0.2, 2.),
            shifted(&base, 0.4, 2.),
        ],
    );
    assert!(!a.reversal, "{a:?}");
    // One seed has no interval: sign changes still show, interval disagreement cannot.
    let a = run(true, &[1., 2., 3.], &[vec![10.], vec![12.], vec![15.]]);
    assert!(!a.reversal && a.matched == 1);
    let a = run(true, &[1., 2., 3.], &[vec![10.], vec![8.], vec![15.]]);
    assert!(a.reversal);
    // No matched seeds: nothing to analyse, nothing flagged, nothing NaN.
    let (stats, a) = analyze("synthetic.metric", true, &[1., 2.], &[vec![], vec![]]);
    assert!(stats
        .iter()
        .all(|s| s.stats.is_none() && s.paired.is_none()));
    assert!(a.gains.is_empty() && a.best.is_none() && !a.reversal && !a.diminishing_returns);
    assert!(!serde_json::to_string(&a).unwrap().contains("NaN"));
}

// ---- Command line ----

#[test]
fn cli_runs_verifies_and_refuses_to_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let definition = dir.path().join("arena.json");
    std::fs::write(
        &definition,
        serde_json::to_vec_pretty(&arena_json()).unwrap(),
    )
    .unwrap();
    let out = dir.path().join("record.json");
    let cli = |args: &[&str]| {
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_frc-sim"))
            .arg("experiment")
            .args(args)
            .output()
            .unwrap();
        (
            run.status.success(),
            String::from_utf8(run.stdout).unwrap(),
            String::from_utf8(run.stderr).unwrap(),
        )
    };
    let path = |p: &std::path::Path| p.to_str().unwrap().to_string();
    let compare = [
        "compare",
        "--definition",
        &path(&definition),
        "--slot",
        "0",
        "--parameter",
        "shot_rate",
        "--value",
        "6.5",
        "--seeds",
        "3",
        "--threads",
        "2",
        "--keep-events",
        "2",
        "--out",
        &path(&out),
    ];
    let (ok, stdout, stderr) = cli(&compare);
    assert!(ok, "{stderr}");
    // Progress goes to stderr; stdout is one JSON document.
    assert!(stderr.contains("trial 6/6"));
    let reply: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(reply["status"], "Complete");
    assert_eq!(
        (reply["pairs"].as_u64(), reply["requested"].as_u64()),
        (Some(3), Some(3))
    );
    assert_eq!(reply["parameter"]["variant_effective"], json!(100. / 15.));
    assert_eq!(reply["changes"][0]["path"], "/robots/0/profile/fire_ticks");
    let Record::Experiment(record) = read_record(&std::fs::read(&out).unwrap()).unwrap() else {
        panic!("not an experiment record")
    };
    assert_eq!(reply["checksum"], json!(record.checksum));
    assert_eq!(record.events.as_ref().unwrap().seed, 2);
    assert!(record.created.as_ref().unwrap().ends_with('Z'));
    assert_eq!(record.engine.build.as_ref().unwrap().len(), 64);
    // An existing output file is never overwritten.
    let (ok, _, stderr) = cli(&compare);
    assert!(!ok && stderr.contains("E_EXISTS"), "{stderr}");
    // The spec stored in a record can be run again with `run`, to the same results.
    let spec = dir.path().join("spec.json");
    std::fs::write(&spec, serde_json::to_vec(&record.spec).unwrap()).unwrap();
    let second = dir.path().join("second.json");
    let (ok, stdout, stderr) = cli(&[
        "run",
        "--spec",
        &path(&spec),
        "--out",
        &path(&second),
        "--threads",
        "1",
    ]);
    assert!(ok, "{stderr}");
    assert_eq!(
        serde_json::from_str::<Value>(&stdout).unwrap()["hashes"],
        reply["hashes"]
    );
    let (ok, _, stderr) = cli(&["run", "--spec", &path(&spec), "--out", &path(&second)]);
    assert!(!ok && stderr.contains("E_EXISTS"));
    // verify, with and without a rerun, and on an edited file.
    let (ok, stdout, _) = cli(&["verify", "--record", &path(&out), "--rerun"]);
    assert!(ok);
    let verdict: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (&verdict["valid"], &verdict["reproduced"]),
        (&json!(true), &json!(true))
    );
    let edited = dir.path().join("edited.json");
    let text = std::fs::read_to_string(&out)
        .unwrap()
        .replacen("\"pairs\": 3", "\"pairs\": 4", 1);
    std::fs::write(&edited, text).unwrap();
    let (ok, _, stderr) = cli(&["verify", "--record", &path(&edited)]);
    assert!(!ok && stderr.contains("E_CHECKSUM"), "{stderr}");
    // sweep and parameters.
    let swept = dir.path().join("sweep.json");
    let (ok, stdout, stderr) = cli(&[
        "sweep",
        "--definition",
        &path(&definition),
        "--slot",
        "0",
        "--parameter",
        "speed",
        "--values",
        "3.5,1,2",
        "--seeds",
        "4,9",
        "--out",
        &path(&swept),
    ]);
    assert!(ok, "{stderr}");
    let reply: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(reply["points"].as_array().unwrap().len(), 3);
    assert_eq!(reply["analysis"]["matched"], 2);
    let (ok, stdout, _) = cli(&["verify", "--record", &path(&swept)]);
    assert!(ok && stdout.contains("fieldlab-sweep"));
    let (ok, stdout, _) = cli(&[
        "parameters",
        "--definition",
        &path(&definition),
        "--slot",
        "0",
    ]);
    assert!(ok);
    let listing: Value = serde_json::from_str(&stdout).unwrap();
    let rows = listing["parameters"].as_array().unwrap();
    assert_eq!(rows.len(), PARAMETERS.len());
    let row = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(
        (&row("shot_rate")["value"], &row("shot_rate")["unit"]),
        (&json!(4.0), &json!("pieces/s"))
    );
    assert_eq!(row("arm_time")["available"], false);
    assert!(row("arm_time")["reason"]
        .as_str()
        .unwrap()
        .contains("no arm"));
    // An unavailable parameter fails with its reason and writes nothing.
    let nothing = dir.path().join("nothing.json");
    let (ok, _, stderr) = cli(&[
        "compare",
        "--definition",
        &path(&definition),
        "--slot",
        "0",
        "--parameter",
        "arm_time",
        "--value",
        "1",
        "--seeds",
        "2",
        "--out",
        &path(&nothing),
    ]);
    assert!(
        !ok && stderr.contains("has no arm") && !nothing.exists(),
        "{stderr}"
    );
    // The version 1 fixture verifies from the command line and is labelled legacy.
    let legacy = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/comparison_v1_three_lane.json"
    );
    let (ok, stdout, _) = cli(&["verify", "--record", legacy]);
    assert!(ok);
    let legacy: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (
            &legacy["record"]["legacy"],
            &legacy["record"]["parameter"]["variant"]
        ),
        (&json!(true), &json!(6.0))
    );
}

// ---- Review additions: edge cases around control, untrusted records and the CLI ----

/// A parameter may own secondary fields (route waypoint speeds for `speed`, the jam duration
/// for `jam_chance`). Owning them must not let a hand-written spec choose them: the variant has
/// to be exactly what the parameter writes for the entered value.
#[test]
fn single_variable_rejects_hand_chosen_values_in_secondary_fields() {
    let mut v = arena_json();
    v["robots"][0]["route"] = json!([
        {"x":2.0,"y":1.2,"heading":0.0,"speed":3.0,"wait":0,"action":"Idle"},
        {"x":2.5,"y":1.2,"heading":0.0,"speed":1.5,"wait":0,"action":"Idle"}
    ]);
    let routed = season(&v);
    // Top speed 3.5 to 2.9 clamps the first waypoint to 2.9 and leaves the second alone.
    let good = compare(&routed, "speed", 2.9, 2);
    good.validate().unwrap();
    let mut crawl = good.clone();
    for w in &mut crawl.variant.season.robots[0].route {
        w.speed = 0.2;
    }
    crawl.variant.season.validate().unwrap();
    let message = error(crawl.validate());
    assert!(
        message.contains("E_SINGLE parameter speed = 2.9 sets /route/0/speed to 2.9")
            && message.contains("variant holds 0.2"),
        "{message}"
    );
    // A waypoint the parameter would have clamped must be clamped.
    let mut unclamped = compare(&routed, "speed", 3.2, 2);
    unclamped.variant.season.robots[0].route[0].speed = 3.1;
    assert!(error(unclamped.validate())
        .contains("E_SINGLE parameter speed = 3.2 sets /route/0/speed to 3"));
    // The jam duration is the stated default, not a second variable.
    let good = compare(&arena(), "jam_chance", 0.1, 2);
    good.validate().unwrap();
    let mut long_jam = good.clone();
    long_jam.variant.season.robots[0]
        .reliability
        .as_mut()
        .unwrap()
        .jam_ticks = Some(frc_sim::model::Variation::Fixed { value: 900. });
    long_jam.variant.season.validate().unwrap();
    let message = error(long_jam.validate());
    assert!(
        message.contains("E_SINGLE parameter jam_chance = 0.1 sets /reliability/jam_ticks"),
        "{message}"
    );
    // The same two changes are legitimate as an Archetype experiment, which claims less.
    let mut archetype = long_jam.clone();
    archetype.kind = Kind::Archetype;
    archetype.parameter = None;
    assert_eq!(archetype.validate().unwrap().len(), 2);
    // Writing a default explicitly is the same setting: an absent pickup batch or lane count
    // means 1.
    let mut spelled = compare(&arena(), "intake_rate", 5., 2);
    assert_eq!(spelled.variant.season.robots[0].profile.pickup_batch, None);
    spelled.variant.season.robots[0].profile.pickup_batch = Some(1);
    spelled.validate().unwrap();
    let mut two = spelled.clone();
    two.variant.season.robots[0].profile.pickup_batch = Some(2);
    assert!(error(two.validate()).contains("E_"));
    // An intake rate that is already the current rate is a no-op even when another batch size
    // could express it.
    let mut v = arena_json();
    v["robots"][0]["profile"]["pickup_ticks"] = json!(20);
    v["robots"][0]["profile"]["pickup_batch"] = json!(2);
    assert!(error(single_variable(
        &season(&v),
        0,
        "intake_rate",
        10.,
        seeds(2),
        None,
        None
    ))
    .contains("E_NOCHANGE intake_rate"));
}

#[test]
fn default_names_and_labels_are_readable_and_exact_values_stay_in_the_parameter() {
    let spec = compare(&arena(), "shot_rate", 7., 1);
    // 100 / 14 ticks = 7.142857142857143 pieces/s.
    assert_eq!(
        spec.parameter.as_ref().unwrap().variant_effective,
        100. / 14.
    );
    assert_eq!(spec.name, "B1 Shot rate: 4 to 7.1429 pieces/s");
    assert_eq!(
        (spec.baseline.label.as_str(), spec.variant.label.as_str()),
        ("A: 4 pieces/s", "B: 7.1429 pieces/s")
    );
    assert!(spec.question.contains("from 4 to 7.1429 pieces/s"));
    let named = single_variable(
        &arena(),
        0,
        "speed",
        2.,
        seeds(1),
        Some("Slow drive".into()),
        Some("Does a 2 m/s drive cost points?".into()),
    )
    .unwrap();
    assert_eq!(
        (named.name.as_str(), named.question.as_str()),
        ("Slow drive", "Does a 2 m/s drive cost points?")
    );
}

/// Archetype and Alliance experiments run end to end, not only validate: the headline is the
/// score margin of the focus robot's alliance and no single parameter is claimed.
#[test]
fn archetype_and_alliance_experiments_run_and_verify() {
    let s = arena();
    let mut archetype = compare(&s, "speed", 2., 3);
    archetype.kind = Kind::Archetype;
    archetype.parameter = None;
    archetype.name = "Wide slow B1".into();
    {
        let r = &mut archetype.variant.season.robots[0];
        r.id = "B1-wide".into();
        r.profile.capacity = 8;
        r.profile.lanes = Some(2);
        r.bot.as_mut().unwrap().role = frc_sim::model::Role::Hybrid;
    }
    let record = go(&archetype, 2);
    verify(&record).unwrap();
    assert_eq!(record.status, Status::Complete);
    assert_eq!(record.summary.primary, "match.margin");
    assert!(record.spec.parameter.is_none());
    assert!(record.held_constant.iter().all(|c| c.key != "focus"));
    assert!(record
        .held_constant
        .iter()
        .any(|c| c.text == "Identical in both arms: robots R1, B2, R2."));
    assert!(record
        .changes
        .iter()
        .all(|c| c.path.starts_with("/robots/0/")));
    assert_eq!(record.provenance.variant[0].id, "B1-wide");
    // The focus robot is read from each arm's own season.
    for t in &record.trials {
        let m = t.metrics.as_ref().unwrap();
        let id = if t.arm == ArmId::Baseline {
            "B1"
        } else {
            "B1-wide"
        };
        assert_eq!(m.robots[0].id, id);
        assert_eq!(m.margin, m.score[0] - m.score[1]);
    }
    let margin = record
        .summary
        .metrics
        .iter()
        .find(|m| m.key == "match.margin")
        .unwrap();
    let paired = margin.paired.as_ref().unwrap();
    assert_eq!(paired.n, 3);
    // Three pairs never call a direction, whatever the numbers.
    assert_eq!(record.summary.verdict, paired.verdict);
    assert!(matches!(
        record.summary.verdict,
        Verdict::Inconclusive | Verdict::NoDifference
    ));
    // The tallies count simulated results from the focus alliance over the pairs.
    for tally in [
        record.summary.baseline_results,
        record.summary.variant_results,
    ] {
        assert_eq!(tally.wins + tally.ties + tally.losses, 3);
    }
    // Alliance: robots on both sides differ, including the focus robot's opponents.
    let mut alliance = archetype.clone();
    alliance.kind = Kind::Alliance;
    alliance.slot = 1;
    alliance.variant.season.robots[3].profile.speed = 2.;
    let record = go(&alliance, 3);
    verify(&record).unwrap();
    assert_eq!(record.summary.primary, "match.margin");
    // Focus robot 1 is on the red alliance, so its margin is red minus blue.
    for t in &record.trials {
        let m = t.metrics.as_ref().unwrap();
        assert_eq!(m.margin, m.score[1] - m.score[0]);
    }
    assert!(record
        .held_constant
        .iter()
        .any(|c| c.text == "Identical in both arms: robots R1, B2."));
    // Other robots may change alliance, the focus robot may not: the margin is read from its
    // side in both arms, so a paired difference across a side change would mean nothing.
    let mut swapped = alliance.clone();
    swapped.variant.season.robots[1].side = 0;
    swapped.variant.season.robots[2].side = 1;
    swapped.variant.season.validate().unwrap();
    assert!(error(swapped.validate()).contains("E_ALLIANCE focus robot 1 must stay"));
    swapped.slot = 0;
    swapped.validate().unwrap();
}

/// Stored numbers are untrusted. Extreme values must come back as errors, never as a panic or
/// as arithmetic that silently wraps around to a consistent-looking total.
#[test]
fn extreme_stored_values_are_rejected_without_overflow() {
    let spec = compare(&arena(), "speed", 2., 2);
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.keep_events = Some(1);
    let record = run(&spec, &options).unwrap();
    let text = serde_json::to_vec(&record).unwrap();
    let hostile = |edit: &dyn Fn(&mut Value)| -> String {
        let mut v: Value = serde_json::from_slice(&text).unwrap();
        edit(&mut v);
        v["checksum"] = json!("");
        let mut r: ExperimentRecord = serde_json::from_value(v).unwrap();
        // The forger recomputes everything derived, so only the stored numbers themselves can
        // give the record away.
        r.summary = summarize(&r.spec, &r.trials, &r.provenance);
        reseal(&mut r);
        let bytes = serde_json::to_vec(&r).unwrap();
        match std::panic::catch_unwind(|| read_record(&bytes).map(|_| ())) {
            Ok(result) => error(result),
            Err(_) => panic!("reading a stored record panicked"),
        }
    };
    // Scores whose margin, alliance parts and phase sums are all consistent only if 32-bit
    // arithmetic wraps around: MAX - MIN wraps to -1, a "loss" for the alliance far ahead.
    let message = hostile(&|v| {
        let m = &mut v["trials"][0]["metrics"];
        m["score"] = json!([i32::MAX, i32::MIN]);
        m["margin"] = json!(-1);
        m["result"] = json!("Loss");
        for (side, score) in [(0, i32::MAX), (1, i32::MIN)] {
            let a = &mut m["alliances"][side];
            let direct = a["direct_points"].as_i64().unwrap() as i32;
            let debits = a["debits"].as_i64().unwrap() as i32;
            let awards = a["awards_from_opponent"].as_i64().unwrap() as i32;
            a["score"] = json!(score);
            a["other_points"] = json!(score
                .wrapping_sub(direct)
                .wrapping_sub(awards)
                .wrapping_add(debits));
            a["points_by_phase"] = json!([score]);
        }
    });
    assert!(
        message.contains("E_TRIALS seed 1 Baseline was edited"),
        "{message}"
    );
    // Parts that only add up to the score by wrapping.
    let message = hostile(&|v| {
        let a = &mut v["trials"][0]["metrics"]["alliances"][0];
        let score = a["score"].as_i64().unwrap();
        a["debits"] = json!(i32::MIN);
        a["other_points"] =
            json!(score - a["direct_points"].as_i64().unwrap() + i64::from(i32::MIN));
    });
    assert!(message.contains("E_TRIALS"), "{message}");
    // Failure counts too large to add.
    let message = hostile(&|v| {
        let f = &mut v["trials"][0]["metrics"]["robots"][0]["failures"];
        f["feed_jam"] = json!(u32::MAX);
        f["climb_slip"] = json!(u32::MAX);
    });
    assert!(message.contains("E_TRIALS"), "{message}");
    // Retained events with deltas no engine run can log. Two of i32::MIN cancel out when the
    // sum wraps, so every total still matches; the ledger hash is recomputed to match too.
    let message = hostile(&|v| {
        v["events"]["baseline"][0]["delta"] = json!(i32::MIN);
        v["events"]["baseline"][1]["delta"] = json!(i32::MIN);
        let events: Vec<LedgerEvent> =
            serde_json::from_value(v["events"]["baseline"].clone()).unwrap();
        v["trials"][0]["metrics"]["ledger"] = json!(hash(&serde_json::to_vec(&events).unwrap()));
    });
    assert!(
        message.contains("E_EVENTS retained Baseline events are not a valid ledger")
            && message.contains("beyond what the engine can log"),
        "{message}"
    );
    // The metric code itself refuses such a line. SYNTHETIC line, not engine output.
    let s = arena();
    let end = Final {
        tick: 1200,
        score: [0, 0],
        entries: [0, 0],
        ranking: [0, 0],
        robots: vec![
            FinalRobot {
                inventory: 0,
                completed: None,
                timeout: false,
                stalled: false,
                missed: 0,
            };
            4
        ],
    };
    let huge = [Line {
        tick: 1,
        phase: 0,
        kind: "Correction: synthetic",
        robot: None,
        side: 0,
        delta: i32::MIN,
    }];
    assert!(
        error(measure(&s, 0, huge.iter().copied(), &end, String::new()))
            .contains("beyond what the engine can log")
    );
}

/// A record that covers fewer seeds than were asked for says so first, in words, because a
/// verdict over the survivors can be biased by what was left out.
#[test]
fn incomplete_runs_say_so_in_their_limitations() {
    let spec = compare(&arena(), "speed", 2., 6);
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    // SYNTHETIC failure injected through the trial seam.
    let record = run_with(&spec, &options, |season, seed, slot, cancel, keep| {
        if seed == 4 {
            return Err(Stop::Failed(
                "synthetic failure injected by the test".into(),
            ));
        }
        simulate(season, seed, slot, cancel, keep)
    })
    .unwrap();
    assert_eq!((record.status, record.summary.pairs), (Status::Partial, 5));
    let first = &record.summary.limitations[0];
    assert!(
        first.starts_with("Incomplete: the statistics cover 5 of the 6 requested seeds"),
        "{first}"
    );
    assert!(first.contains("biases the comparison"));
    verify(&record).unwrap();
    // A complete run carries no such sentence; a run with nothing to compare has its own.
    let complete = go(&spec, 2);
    assert!(!complete
        .summary
        .limitations
        .iter()
        .any(|s| s.starts_with("Incomplete")));
    let stopped = AtomicBool::new(true);
    let empty = run(&spec, &Options::new(&stopped)).unwrap();
    assert!(empty.summary.limitations[0].contains("nothing to compare"));
    // Sweeps: a failed trial removes its seed from the matched statistics for every value.
    let sweep = sweep::run_sweep_with(
        &sweep_spec(&[3.5, 2.], 3),
        &options,
        |season, seed, slot, cancel, keep| {
            if seed == 1 && season.robots[0].profile.speed == 2. {
                return Err(Stop::Failed(
                    "synthetic failure injected by the test".into(),
                ));
            }
            simulate(season, seed, slot, cancel, keep)
        },
    )
    .unwrap();
    assert_eq!((sweep.status, sweep.analysis.matched), (Status::Partial, 2));
    assert!(
        sweep.limitations[0].starts_with("Incomplete: the statistics cover 2 of the 3"),
        "{}",
        sweep.limitations[0]
    );
    verify_sweep(&sweep).unwrap();
}

/// Rewording a limitation does not change any number, so the record still verifies (wording is
/// covered by the checksum only) and still reproduces: the rerun is compared trial by trial.
#[test]
fn reproduce_compares_trials_not_wording() {
    let record = go(&compare(&arena(), "speed", 2., 2), 2);
    let mut reworded = record.clone();
    reworded.summary.limitations[0] = "Reworded by a later release.".into();
    reworded.summary.metrics[0].label = "Direct points (renamed)".into();
    reseal(&mut reworded);
    assert_ne!(reworded.hashes.results, record.hashes.results);
    verify(&reworded).unwrap();
    let cancel = AtomicBool::new(false);
    let again = reproduce(&reworded, &Options::new(&cancel)).unwrap();
    assert_eq!(again.trials, record.trials);
    // A changed ledger hash in one trial is named in the error.
    let mut forged = record.clone();
    forged.trials[3].metrics.as_mut().unwrap().ledger = "0".repeat(64);
    reseal(&mut forged);
    verify(&forged).unwrap();
    let message = error(reproduce(&forged, &Options::new(&cancel)));
    assert!(
        message.contains("E_REPRODUCE") && message.contains("seed 2 Variant differs"),
        "{message}"
    );
}

/// SYNTHETIC version 1 records, assembled by this test in the layout
/// desktop/src/experiment.rs writes (`compare()` plus the checksum). The committed fixtures are
/// the real ones; these cover the other keys version 1 offered and robots that could not use
/// the setting, which version 1 did not check.
fn v1_record(base: &Season, slot: usize, key: &str, value: Value) -> Vec<u8> {
    let trial = |s: &Season| {
        let mut game = Game::new(s.clone(), 7, None).unwrap();
        while !game.done() {
            game.step(Input::default());
        }
        json!({"project":{"season":s,"seed":7},
            "config":hash(&serde_json::to_vec(s).unwrap()),
            "snapshot":game.snapshot(),"events":game.ledger,
            "ledger":hash(&serde_json::to_vec(&game.ledger).unwrap())})
    };
    let mut b = base.clone();
    let mut profile = serde_json::to_value(&b.robots[slot].profile).unwrap();
    profile[key] = value;
    b.robots[slot].profile = serde_json::from_value(profile).unwrap();
    b.validate().unwrap();
    let mut record = json!({"version":1,"mode":"timed bots","slot":slot,"key":key,
        "build":"0".repeat(64),"baseline":trial(base),"variant":trial(&b)});
    record["checksum"] = json!(hash(&serde_json::to_vec(&record).unwrap()));
    serde_json::to_vec_pretty(&record).unwrap()
}

#[test]
fn version_1_records_of_every_key_read_even_when_the_robot_lacks_the_mechanism() {
    let read = |bytes: &[u8]| match read_record(bytes).unwrap() {
        Record::Legacy(r) => *r,
        _ => panic!("not read as a legacy record"),
    };
    let s = arena();
    for (key, value, id, from, to) in [
        ("capacity", json!(6), "capacity", 4., 6.),
        ("speed", json!(2.5), "speed", 3.5, 2.5),
        ("accel", json!(3.0), "accel", 6., 3.),
        ("fire_ticks", json!(50), "shot_rate", 4., 2.),
        (
            "pickup_ticks",
            json!(30),
            "intake_rate",
            100. / 15.,
            100. / 30.,
        ),
    ] {
        let r = read(&v1_record(&s, 0, key, value));
        let p = &r.parameter;
        assert_eq!((p.key.as_str(), p.id.as_str()), (key, id));
        assert!(
            (p.baseline - from).abs() < 1e-12 && (p.variant - to).abs() < 1e-12,
            "{key}: {p:?}"
        );
        assert!(r.legacy && r.seed == 7 && r.trials.len() == 2);
        assert_eq!(r.changes.len(), 1);
        assert_eq!(r.changes[0].path, format!("/robots/0/profile/{key}"));
        assert_eq!(r.summary.verdict, Verdict::Inconclusive);
        assert!(!r
            .notes
            .iter()
            .any(|n| n.contains("Version 1 changed the setting anyway")));
        assert_eq!(
            r.notes.iter().any(|n| n.contains("pickup time in seconds")),
            key == "pickup_ticks"
        );
        // Metrics come from the stored events of this four-robot match.
        let m = r.trials[0].metrics.as_ref().unwrap();
        assert_eq!((m.ticks, m.robots.len()), (1200, 4));
    }
    // Version 1 let the user change the shot interval of a robot with no shooter, the pickup
    // time of a robot with no intake and `accel` on a robot the force-limited drivetrain
    // drives. Such a record stays readable and says the setting could not matter.
    let mut v = arena_json();
    v["robots"][0]["equipment"]["shooter"] = json!(false);
    let r = read(&v1_record(&season(&v), 0, "fire_ticks", json!(50)));
    assert_eq!((r.parameter.baseline, r.parameter.variant), (4., 2.));
    let note = r
        .notes
        .iter()
        .find(|n| n.contains("Version 1 changed the setting anyway"))
        .unwrap();
    assert!(note.contains("Robot B1 has no shooter"), "{note}");
    let mut v = arena_json();
    v["robots"][0]["equipment"]["intake"] = json!(false);
    let r = read(&v1_record(&season(&v), 0, "pickup_ticks", json!(30)));
    assert!(r.notes.iter().any(|n| n.contains("has no intake")));
    let mut v = arena_json();
    v["robots"][0]["drivetrain"] = json!({"max_force": 300.0});
    let r = read(&v1_record(&season(&v), 0, "accel", json!(3.0)));
    assert_eq!((r.parameter.baseline, r.parameter.variant), (6., 3.));
    assert!(r
        .notes
        .iter()
        .any(|n| n.contains("force-limited drivetrain")));
    // Still checked: a stored hash that does not match its season or events is refused.
    let bytes = v1_record(&s, 0, "speed", json!(2.5));
    let mut v: Value = serde_json::from_slice(&bytes).unwrap();
    v["variant"]["ledger"] = json!("0".repeat(64));
    v.as_object_mut().unwrap().remove("checksum");
    v["checksum"] = json!(hash(&serde_json::to_vec(&v).unwrap()));
    // (Only with a sorted-map serde_json does the re-serialized text keep the checksum
    // position; either way the record must not read as valid.)
    assert!(read_record(&serde_json::to_vec_pretty(&v).unwrap()).is_err());
    let mut v: Value = serde_json::from_slice(&bytes).unwrap();
    v["key"] = json!("launch");
    assert!(read_record(&serde_json::to_vec_pretty(&v).unwrap()).is_err());
}

/// SYNTHETIC version 1 records in the layout the version 1 form writes since it shared the
/// builder's parameters (desktop/src/experiment.rs `altered` and `compare`): `key`, `changes`
/// with every engine field the setting moved, and the form's `parameter` id when given.
fn v1_shared(base: &Season, slot: usize, parameter: Option<&str>, changes: Value) -> Vec<u8> {
    let trial = |s: &Season| {
        let mut game = Game::new(s.clone(), 7, None).unwrap();
        while !game.done() {
            game.step(Input::default());
        }
        json!({"project":{"season":s,"seed":7},
            "config":hash(&serde_json::to_vec(s).unwrap()),
            "snapshot":game.snapshot(),"events":game.ledger,
            "ledger":hash(&serde_json::to_vec(&game.ledger).unwrap())})
    };
    let mut b = base.clone();
    let robot = &mut b.robots[slot];
    let mut profile = serde_json::to_value(&robot.profile).unwrap();
    let map = changes.as_object().unwrap();
    for (key, value) in map {
        match key.as_str() {
            "transfer_ticks" => {
                robot.equipment.as_mut().unwrap().transfer_ticks =
                    serde_json::from_value(value.clone()).unwrap()
            }
            "arm_ticks" => {
                robot.arm.as_mut().unwrap().ticks = serde_json::from_value(value.clone()).unwrap()
            }
            _ => profile[key.as_str()] = value.clone(),
        }
    }
    robot.profile = serde_json::from_value(profile).unwrap();
    b.validate().unwrap();
    let key = ["capacity", "speed", "accel", "fire_ticks", "pickup_ticks"]
        .into_iter()
        .find(|k| map.contains_key(*k))
        .or(map.keys().next().map(String::as_str))
        .unwrap()
        .to_string();
    let mut record = json!({"version":1,"mode":"timed bots","slot":slot,"key":key,
        "changes":changes,"build":"0".repeat(64),"baseline":trial(base),"variant":trial(&b)});
    if let Some(id) = parameter {
        record["parameter"] = json!(id);
    }
    record["checksum"] = json!(hash(&serde_json::to_vec(&record).unwrap()));
    serde_json::to_vec_pretty(&record).unwrap()
}

/// Findings legacy-1, legacy-2, experiment-1 and files-1: every setting the version 1 form
/// offers since it shared the builder's parameters reads back, described by the setting that
/// was changed and with the units it was entered in.
#[test]
fn version_1_records_of_every_shared_form_setting_read_as_entered() {
    let read = |bytes: &[u8]| match read_record(bytes) {
        Ok(Record::Legacy(r)) => *r,
        Ok(_) => panic!("not read as a legacy record"),
        Err(e) => panic!("{e:#}"),
    };
    let s = arena();
    let mut v = arena_json();
    v["robots"][0]["profile"]["lanes"] = json!(3);
    v["robots"][0]["profile"]["fire_ticks"] = json!(12);
    let three = season(&v);
    let stack = season(&serde_json::from_str(include_str!("../seasons/stack.json")).unwrap());
    // (season, form id, changes, core id, label, unit, key, A, B)
    type Case<'a> = (
        &'a Season,
        &'a str,
        Value,
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        f64,
        f64,
    );
    let cases: Vec<Case> = vec![
        (
            &s,
            "capacity",
            json!({"capacity":6}),
            "capacity",
            "Capacity",
            "count",
            "capacity",
            4.,
            6.,
        ),
        (
            &s,
            "speed",
            json!({"speed":2.5}),
            "speed",
            "Top speed",
            "m/s",
            "speed",
            3.5,
            2.5,
        ),
        (
            &s,
            "accel",
            json!({"accel":3.0}),
            "accel",
            "Acceleration",
            "m/s^2",
            "accel",
            6.,
            3.,
        ),
        (
            &s,
            "yaw_rate",
            json!({"yaw_rate":3.0}),
            "yaw_rate",
            "Turn rate",
            "rad/s",
            "yaw_rate",
            5.,
            3.,
        ),
        (
            &s,
            "grip",
            json!({"grip":0.8}),
            "grip",
            "Traction",
            "1",
            "grip",
            1.,
            0.8,
        ),
        (
            &s,
            "mass",
            json!({"mass":40.0}),
            "mass",
            "Mass",
            "kg",
            "mass",
            52.,
            40.,
        ),
        // Entered as the total rate: 25 -> 75 pieces/s on three lanes.
        (
            &three,
            "shot_rate",
            json!({"fire_ticks":4}),
            "shot_rate",
            "Shot rate",
            "pieces/s",
            "fire_ticks",
            25.,
            75.,
        ),
        (
            &three,
            "lanes",
            json!({"lanes":6,"fire_ticks":24}),
            "lanes",
            "Shooter lanes",
            "count",
            "lanes",
            3.,
            6.,
        ),
        (
            &s,
            "intake_rate",
            json!({"pickup_ticks":10}),
            "intake_rate",
            "Intake rate",
            "pieces/s",
            "pickup_ticks",
            100. / 15.,
            10.,
        ),
        (
            &s,
            "pickup_batch",
            json!({"pickup_batch":3}),
            "pickup_batch",
            "Intake batch",
            "count",
            "pickup_batch",
            1.,
            3.,
        ),
        (
            &s,
            "handoff",
            json!({"transfer_ticks":50}),
            "transfer_time",
            "Handoff time",
            "s",
            "transfer_ticks",
            0.1,
            0.5,
        ),
        (
            &stack,
            "arm_time",
            json!({"arm_ticks":150}),
            "arm_time",
            "Arm travel time",
            "s",
            "arm_ticks",
            0.4,
            1.5,
        ),
    ];
    for (base, form, changes, id, label, unit, key, from, to) in cases {
        for named in [Some(form), None] {
            let r = read(&v1_shared(base, 0, named, changes.clone()));
            let p = &r.parameter;
            assert_eq!(
                (
                    p.id.as_str(),
                    p.label.as_str(),
                    p.unit.as_str(),
                    p.key.as_str()
                ),
                (id, label, unit, key),
                "{form} {named:?}"
            );
            assert!(
                (p.baseline - from).abs() < 1e-9 && (p.variant - to).abs() < 1e-9,
                "{form}: {p:?}"
            );
            assert!(r.legacy && r.seed == 7 && r.trials.len() == 2);
            assert_eq!(
                r.changes.len(),
                changes.as_object().unwrap().len(),
                "{form}"
            );
            // The original form's unit notes are not true of these records.
            for wrong in ["per lane", "seconds", "changed the setting anyway"] {
                assert!(
                    !r.notes.iter().any(|n| n.contains(wrong)),
                    "{form}: {:?}",
                    r.notes
                );
            }
        }
    }
    // The lane count is named as the change, and the kept total rate is stated.
    let r = read(&v1_shared(
        &three,
        0,
        Some("lanes"),
        json!({"lanes":6,"fire_ticks":24}),
    ));
    let note = r.notes.iter().find(|n| n.contains("lane count")).unwrap();
    assert!(note.contains("total of 25 and 25 pieces/s"), "{note}");
    // A parameter that does not own a changed field, or an unknown one, is refused.
    let bad = v1_shared(&s, 0, Some("lanes"), json!({"capacity":6}));
    assert!(error(read_record(&bad)).contains("does not write capacity"));
    let bad = v1_shared(&s, 0, Some("launch"), json!({"capacity":6}));
    assert!(error(read_record(&bad)).contains("Unknown version 1 parameter launch"));
}

/// SYNTHETIC numbers for two analysis edge cases.
#[test]
fn sweep_analysis_names_a_peak_and_never_emits_non_finite_gains() {
    let base = [9., 10.5, 10., 9.5, 11.];
    let shifted = |shift: f64| -> Vec<f64> { base.iter().map(|v| v + shift).collect() };
    // The metric rises by 6 and then falls by 5: more of the parameter stops helping.
    let (_, a) = analyze(
        "synthetic.metric",
        true,
        &[1., 2., 3.],
        &[base.to_vec(), shifted(6.), shifted(1.)],
    );
    assert!(a.diminishing_returns && a.best == Some(2.), "{a:?}");
    assert!(
        a.notes[0].contains("makes the metric worse"),
        "{:?}",
        a.notes
    );
    // Identical means: no gain, no flag, no note.
    let (_, a) = analyze(
        "synthetic.metric",
        true,
        &[1., 2., 3.],
        &[base.to_vec(), base.to_vec(), base.to_vec()],
    );
    assert!(!a.diminishing_returns && !a.reversal && a.notes.is_empty());
    assert!(a.gains.iter().all(|g| g.change == 0. && g.per_unit == 0.));
    // Noise-level differences, in the pattern a real arena sweep of shot rate gave during
    // review (reference 4, then 1, 2 and 8 pieces/s over ten seeds): two values average 0.3
    // points more than the reference with an interval that straddles zero, one is identical.
    // The gains shrink toward the low end, but nothing here is distinguishable from noise, so
    // no diminishing-returns trend may be claimed.
    let ten = [10., 14., 12., 18., 9., 15., 13., 17., 11., 19.];
    let wobble = [1., -1., 0., 2., -1., 0., 1., -1., 1., 1.];
    let noisy: Vec<f64> = ten.iter().zip(wobble).map(|(v, d)| v + d).collect();
    let (stats, a) = analyze(
        "synthetic.metric",
        true,
        &[4., 1., 2., 8.],
        &[ten.to_vec(), noisy.clone(), noisy.clone(), ten.to_vec()],
    );
    let ci = stats[1].paired.as_ref().unwrap().ci95.unwrap();
    assert!(ci[0] < 0. && ci[1] > 0.);
    assert!(!a.diminishing_returns && !a.reversal, "{a:?}");
    assert!(
        a.notes.len() == 1 && a.notes[0].contains("no diminishing-returns trend is reported"),
        "{:?}",
        a.notes
    );
    // The same shape with a real effect (every seed gains exactly 3 at the low values) is
    // reported.
    let lifted: Vec<f64> = ten.iter().map(|v| v + 3.).collect();
    let (_, a) = analyze(
        "synthetic.metric",
        true,
        &[4., 1., 2., 8.],
        &[ten.to_vec(), lifted.clone(), lifted.clone(), ten.to_vec()],
    );
    assert!(a.diminishing_returns, "{a:?}");
    // Fewer than five matched seeds never support a direction, so never a trend either.
    let four = |shift: f64| -> Vec<f64> { base[..4].iter().map(|v| v + shift).collect() };
    let (_, a) = analyze(
        "synthetic.metric",
        true,
        &[1., 2., 3., 4.],
        &[four(0.), four(10.), four(14.), four(15.)],
    );
    assert!(
        !a.diminishing_returns && a.notes[0].contains("needs at least 5"),
        "{a:?}"
    );
    // Sign changes at noise level still raise the reversal flag, and the note says what they
    // may be.
    let other: Vec<f64> = ten.iter().zip(wobble).map(|(v, d)| v - d).collect();
    let (_, a) = analyze(
        "synthetic.metric",
        true,
        &[1., 2., 3.],
        &[ten.to_vec(), noisy, other],
    );
    assert!(a.reversal);
    assert!(
        a.notes
            .iter()
            .any(|n| n.contains("may be seed-to-seed noise")),
        "{:?}",
        a.notes
    );
    // Values so close that the slope overflows: the gain is dropped, not written as infinity.
    let (_, a) = analyze(
        "synthetic.metric",
        true,
        &[0., 5e-324],
        &[vec![-1e300, -1e300], vec![1e300, 1e300]],
    );
    let text = serde_json::to_string(&a).unwrap();
    assert!(
        a.gains.is_empty() && !text.contains("null,") && !text.contains("inf"),
        "{text}"
    );
}

#[test]
fn cli_bounds_the_seed_count_and_never_replaces_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let definition = dir.path().join("arena.json");
    std::fs::write(&definition, serde_json::to_vec(&arena_json()).unwrap()).unwrap();
    let cli = |args: &[&str]| {
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_frc-sim"))
            .arg("experiment")
            .args(args)
            .output()
            .unwrap();
        (
            run.status.code(),
            String::from_utf8(run.stdout).unwrap(),
            String::from_utf8(run.stderr).unwrap(),
        )
    };
    let path = |p: &std::path::Path| p.to_str().unwrap().to_string();
    let out = dir.path().join("record.json");
    let compare = |seeds: &str, out: &std::path::Path| {
        cli(&[
            "compare",
            "--definition",
            &path(&definition),
            "--slot",
            "0",
            "--parameter",
            "speed",
            "--value",
            "2",
            "--seeds",
            seeds,
            "--threads",
            "2",
            "--out",
            &path(out),
        ])
    };
    // A count is checked before any list is built: four billion seeds is a clean error with
    // exit code 1, not a 16 GB allocation and an abort.
    for count in ["4000000000", "101", "0"] {
        let start = std::time::Instant::now();
        let (code, stdout, stderr) = compare(count, &out);
        assert_eq!(code, Some(1), "{count}: {stderr}");
        assert!(
            stderr.contains("E_SEEDS a seed count must be 1 to 100"),
            "{stderr}"
        );
        assert!(stdout.is_empty() && !out.exists());
        assert!(start.elapsed().as_secs() < 5, "{count} took too long");
    }
    let (code, _, stderr) = compare("seven", &out);
    assert!(code == Some(1) && stderr.contains("E_SEEDS"), "{stderr}");
    let (code, _, stderr) = compare("3,3", &out);
    assert!(
        code == Some(1) && stderr.contains("E_SEEDS") && stderr.contains("1 unique"),
        "{stderr}"
    );
    let (code, _, stderr) = cli(&[
        "sweep",
        "--definition",
        &path(&definition),
        "--slot",
        "0",
        "--parameter",
        "speed",
        "--values",
        "3.5,2",
        "--seeds",
        "31",
        "--out",
        &path(&out),
    ]);
    assert!(
        code == Some(1) && stderr.contains("E_SEEDS supply 1 to 30"),
        "{stderr}"
    );
    assert!(!out.exists());
    // One explicit seed is written with a trailing comma.
    let (code, stdout, stderr) = compare("42,", &out);
    assert_eq!(code, Some(0), "{stderr}");
    let reply: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (reply["pairs"].as_u64(), reply["requested"].as_u64()),
        (Some(1), Some(1))
    );
    let written = std::fs::read(&out).unwrap();
    // Nothing at an existing path is replaced, and the file is untouched.
    let (code, _, stderr) = compare("2", &out);
    assert!(code == Some(1) && stderr.contains("E_EXISTS"), "{stderr}");
    assert_eq!(std::fs::read(&out).unwrap(), written);
    #[cfg(unix)]
    {
        // A dangling link is still something at the path.
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(dir.path().join("nowhere.json"), &link).unwrap();
        let (code, _, stderr) = compare("2", &link);
        assert!(code == Some(1) && stderr.contains("E_EXISTS"), "{stderr}");
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert!(!dir.path().join("nowhere.json").exists());
    }
    // Non-finite and out-of-range values are refused before anything runs.
    let fresh = dir.path().join("fresh.json");
    for value in ["nan", "inf", "-1"] {
        let (code, _, stderr) = cli(&[
            "compare",
            "--definition",
            &path(&definition),
            "--slot",
            "0",
            "--parameter",
            "speed",
            "--value",
            value,
            "--seeds",
            "2",
            "--out",
            &path(&fresh),
        ]);
        assert!(
            code == Some(1) && stderr.contains("E_PARAMETER"),
            "{value}: {stderr}"
        );
        assert!(!fresh.exists());
    }
}

// ---- Shared vocabulary (tests/fixtures/parameters.json, section "vocabulary") ----
//
// The same cases run in web/vocabulary.test.ts against web/parameters.ts, so the core and the
// workspace cannot drift on ids, units, bounds, availability, baselines or quantization. The
// robots are SYNTHETIC (derived from the synthetic Arena robot B1).

fn vocabulary() -> Value {
    let all: Value = serde_json::from_str(include_str!("fixtures/parameters.json")).unwrap();
    all["vocabulary"].clone()
}
fn fixture_robot(name: &str) -> frc_sim::model::Robot {
    serde_json::from_value(vocabulary()["robots"][name].clone()).unwrap()
}
/// Every leaf of a robot as a JSON pointer, read through text as the season file shows it. An
/// absent lane or batch count is the engine's 1 (the default spelling `validate` accepts).
fn leaves(robot: &frc_sim::model::Robot) -> std::collections::BTreeMap<String, Value> {
    fn walk(at: String, v: &Value, out: &mut std::collections::BTreeMap<String, Value>) {
        match v {
            Value::Object(m) => m
                .iter()
                .for_each(|(k, x)| walk(format!("{at}/{k}"), x, out)),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .for_each(|(i, x)| walk(format!("{at}/{i}"), x, out)),
            Value::Null => {}
            _ => {
                out.insert(at, v.clone());
            }
        }
    }
    let v: Value = serde_json::from_slice(&serde_json::to_vec(robot).unwrap()).unwrap();
    let mut out = std::collections::BTreeMap::new();
    walk(String::new(), &v, &mut out);
    for key in ["/profile/lanes", "/profile/pickup_batch"] {
        out.entry(key.into()).or_insert(json!(1));
    }
    out
}
fn same_number(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.)
}

#[test]
fn vocabulary_ids_units_bounds_and_owned_fields_match_the_shared_fixture() {
    let v = vocabulary();
    let listed = v["parameters"].as_array().unwrap();
    let ids: Vec<&str> = listed.iter().map(|p| p["id"].as_str().unwrap()).collect();
    // Every fidelity parameter of the core is in the shared list, and every listed id exists.
    for p in parameters::FIDELITY_PARAMETERS {
        assert!(ids.contains(&p.id), "{} is missing from the fixture", p.id);
    }
    assert_eq!(parameters::all().count(), 35);
    for row in listed {
        let id = row["id"].as_str().unwrap();
        let p = parameter(id).unwrap();
        assert_eq!(p.kind.unit(), row["unit"], "{id} unit");
        let (lo, hi) = p.range.unwrap_or_else(|| panic!("{id} has no range"));
        assert!(
            same_number(lo, row["min"].as_f64().unwrap())
                && same_number(hi, row["max"].as_f64().unwrap()),
            "{id} range {lo} to {hi}"
        );
        let owns: Vec<&str> = row["owns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.as_str().unwrap())
            .collect();
        assert_eq!(p.owns, owns.as_slice(), "{id} owns");
    }
    // The original listing keeps its 19 rows; the full listing has all 35 with their ranges.
    let robot = fixture_robot("full");
    assert_eq!(parameters::list(&robot).len(), PARAMETERS.len());
    let rows = parameters::list_all(&robot);
    assert_eq!(rows.len(), 35);
    let risk = rows.iter().find(|r| r.id == "risk").unwrap();
    assert_eq!(
        (risk.value, risk.min, risk.max, risk.unit.as_str()),
        (Some(0.5), Some(0.), Some(1.), "1")
    );
}

#[test]
fn vocabulary_availability_caveats_and_baselines_match_the_shared_fixture() {
    let v = vocabulary();
    let ids: Vec<String> = v["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect();
    let robots = v["robots"].as_object().unwrap();
    assert!(robots.len() >= 7);
    for name in robots.keys() {
        let robot = fixture_robot(name);
        let off = &v["unavailable"][name];
        let warned: Vec<&str> = v["caveat"][name]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect();
        for id in &ids {
            let p = parameter(id).unwrap();
            match (p.available(&robot), off[id].as_str()) {
                (Ok(()), None) => {
                    assert_eq!(
                        p.caveat(&robot).is_some(),
                        warned.contains(&id.as_str()),
                        "{name} {id} caveat"
                    );
                    if let Some(x) = v["baseline"][name][id].as_f64() {
                        let got = p.get(&robot).unwrap();
                        assert!(same_number(got, x), "{name} {id} baseline {got}, want {x}");
                    }
                }
                (Err(reason), Some(word)) => assert!(
                    reason.to_lowercase().contains(word),
                    "{name} {id}: {reason:?} should mention {word:?}"
                ),
                (got, want) => panic!("{name} {id}: available {got:?}, fixture says {want:?}"),
            }
        }
        // Every baseline listed is for an available parameter.
        for (id, _) in v["baseline"][name].as_object().into_iter().flatten() {
            assert!(off[id].is_null(), "{name} {id}");
        }
    }
    // Stored records are only checked for where a value is stored, so a peak force recorded
    // on a robot with a fitted curve still reads, although a new experiment refuses it.
    let fitted = fixture_robot("fitted");
    assert_eq!(parameter("max_force").unwrap().get(&fitted).unwrap(), 350.);
    let mut robot = fitted.clone();
    let refused = error(parameter("max_force").unwrap().set(&mut robot, 400.));
    assert!(refused.contains("E_UNAVAILABLE max_force") && refused.contains("fitted"));
}

#[test]
fn vocabulary_quantization_cases_build_the_same_single_variable_spec_as_the_workspace() {
    let v = vocabulary();
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.len() >= 50);
    for c in cases {
        let (name, id, value) = (
            c["robot"].as_str().unwrap(),
            c["id"].as_str().unwrap(),
            c["value"].as_f64().unwrap(),
        );
        let mut s = arena_json();
        s["robots"][0] = v["robots"][name].clone();
        let s = season(&s);
        let made = single_variable(&s, 0, id, value, seeds(2), None, None);
        match c["refused"].as_str() {
            Some(why) => {
                let e = error(made);
                let want = if why == "same" {
                    "E_NOCHANGE"
                } else {
                    "E_PARAMETER"
                };
                assert!(e.contains(want), "{name} {id} {value}: {e}");
                if why == "range" {
                    assert!(e.contains("outside"), "{e}");
                }
            }
            None => {
                let spec = made.unwrap_or_else(|e| panic!("{name} {id} {value}: {e:#}"));
                let (a, b) = (
                    leaves(&spec.baseline.season.robots[0]),
                    leaves(&spec.variant.season.robots[0]),
                );
                let mut changed: std::collections::BTreeMap<String, Value> = b
                    .iter()
                    .filter(|(k, x)| a.get(*k) != Some(x))
                    .map(|(k, x)| (k.clone(), x.clone()))
                    .collect();
                for k in a.keys().filter(|k| !b.contains_key(*k)) {
                    changed.insert(k.clone(), Value::Null);
                }
                let want = c["changes"].as_object().unwrap();
                assert_eq!(
                    changed.keys().collect::<Vec<_>>(),
                    want.keys().collect::<Vec<_>>(),
                    "{name} {id} {value}"
                );
                for (k, x) in want {
                    assert!(
                        same_number(changed[k].as_f64().unwrap(), x.as_f64().unwrap()),
                        "{name} {id} {value} {k}: {} vs {x}",
                        changed[k]
                    );
                }
                let change = spec.parameter.as_ref().unwrap();
                assert!(
                    same_number(change.variant_effective, c["effective"].as_f64().unwrap()),
                    "{name} {id} {value}: effective {}",
                    change.variant_effective
                );
            }
        }
    }
}

#[test]
fn new_sweeps_refuse_parameters_that_cannot_reach_the_simulation() {
    let mut s = arena_json();
    s["robots"][0] = vocabulary()["robots"]["fitted"].clone();
    let spec = SweepSpec {
        version: VERSION,
        name: "fitted force".into(),
        question: "Does peak force matter with a fitted curve?".into(),
        season: season(&s),
        slot: 0,
        parameter: "max_force".into(),
        values: vec![350., 500.],
        seeds: seeds(2),
        metric: "focus.direct_points".into(),
    };
    // The plan alone (what stored sweeps are verified against) still reads it.
    assert_eq!(spec.plan().unwrap().len(), 2);
    let cancel = AtomicBool::new(false);
    let e = error(run_sweep(&spec, &Options::new(&cancel)));
    assert!(e.contains("E_UNAVAILABLE max_force"), "{e}");
}

/// One match of `s` per seed, with every robot's metrics and the event list, as JSON.
fn runs(s: &Season, seeds: &[u32]) -> Vec<Value> {
    let cancel = AtomicBool::new(false);
    seeds
        .iter()
        .map(|&seed| match simulate(s, seed, 0, &cancel, true) {
            Ok(run) => json!({"metrics": run.metrics, "events": run.events}),
            Err(_) => panic!("seed {seed} did not finish"),
        })
        .collect()
}

#[test]
fn documented_baselines_of_absent_fields_are_what_the_engine_runs() {
    // Independent of how the vocabulary reads a field: write the documented "absent reads as"
    // value explicitly into the SYNTHETIC fixture robot (a profiled bot, so no driver field
    // switches the profiled behaviour on) and require the engine to run the match identically.
    // brake_decel is left out on purpose: its absent value uses the loaded mass, which the
    // vocabulary approximates with the empty robot (documented limitation).
    let v = vocabulary();
    let base_robot = v["robots"]["full"].clone();
    let mut base = arena_json();
    base["robots"][0] = base_robot.clone();
    let baseline = runs(&season(&base), &[1, 2]);
    let robot = fixture_robot("full");
    // (parameter, block, key, stored spelling of the documented value)
    let explicit: [(&str, &str, &str, Value); 15] = [
        ("yaw_accel", "drivetrain", "yaw_accel", json!(12.0)),
        ("response_delay", "drivetrain", "response_ticks", json!(0)),
        ("spinup", "equipment", "spinup_ticks", json!(0)),
        (
            "intake_retry",
            "reliability",
            "intake_retry_ticks",
            json!(0),
        ),
        ("shot_speed_sd", "reliability", "shot_speed_sd", json!(0.0)),
        ("shot_yaw_sd", "reliability", "shot_yaw_sd", json!(0.0)),
        ("place_success", "reliability", "place_success", json!(1.0)),
        ("climb_success", "reliability", "climb_success", json!(1.0)),
        ("recovery_time", "reliability", "recovery_ticks", json!(0)),
        ("aim_error", "driver", "aim_error", json!(0.0)),
        ("reconsider_time", "driver", "reconsider_ticks", json!(0)),
        (
            "congestion_awareness",
            "driver",
            "congestion_awareness",
            json!(0.0),
        ),
        ("risk", "driver", "risk", json!(0.5)),
        (
            "throttle_variation",
            "driver",
            "throttle_variation",
            json!(0.0),
        ),
        ("reaction_jitter", "driver", "reaction_jitter", json!(0)),
    ];
    for (id, block, key, stored) in explicit {
        assert!(
            base_robot[block].get(key).is_none(),
            "{id}: the fixture robot must leave {block}.{key} absent"
        );
        // The vocabulary reports the documented value for the absent field ...
        let p = parameter(id).unwrap();
        let want = if p.kind == parameters::UnitKind::Time {
            stored.as_f64().unwrap() / 100.
        } else {
            stored.as_f64().unwrap()
        };
        assert!(
            same_number(p.get(&robot).unwrap(), want),
            "{id}: vocabulary baseline {}",
            p.get(&robot).unwrap()
        );
        // ... and the engine runs that value exactly as it runs the absent field.
        let mut s = base.clone();
        s["robots"][0][block][key] = stored;
        assert_eq!(runs(&season(&s), &[1, 2]), baseline, "{id}");
    }
}

#[test]
fn a_first_driver_field_on_an_unprofiled_bot_changes_more_than_that_field() {
    // The caveat both vocabularies give: on a bot with no behavioural driver field, writing
    // even the documented baseline (risk 0.5) switches on the profiled behaviour of
    // docs/fidelity/driver-bots.md section 3. Whether that changes a match depends on the
    // season and seed: on the SYNTHETIC seasons/arena.json it changes B1's match on some seeds
    // (docs/fidelity/experiment-fidelity.md), so the parameter
    // "reads" 0.5 in both arms while the simulation differs. single_variable therefore refuses
    // risk 0.5 as no change, and the workspace warns before any other value.
    let arena: Value = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    assert!(arena["robots"][0].get("driver").is_none() && arena["robots"][0]["bot"].is_object());
    let base = season(&arena);
    let risk = parameter("risk").unwrap();
    assert_eq!(risk.get(&base.robots[0]).unwrap(), 0.5);
    assert!(risk.caveat(&base.robots[0]).is_some());
    let mut profiled = arena.clone();
    profiled["robots"][0]["driver"] = json!({"risk": 0.5});
    let profiled = season(&profiled);
    assert_eq!(risk.get(&profiled.robots[0]).unwrap(), 0.5);
    assert!(risk.caveat(&profiled.robots[0]).is_none());
    // Which seeds differ moves with the platform and with bot changes (on Linux 4 to 8, 13, 15,
    // 19 and 20 of 1-20), so any one of the range will do.
    let differs = |seed: u32| runs(&profiled, &[seed]) != runs(&base, &[seed]);
    assert!(
        (1..=20).any(differs),
        "a profile holding only risk 0.5 switches on the profiled behaviour"
    );
    let refused = error(single_variable(&base, 0, "risk", 0.5, seeds(2), None, None));
    assert!(
        refused.contains("E_NOCHANGE risk") && refused.contains("profiled bot behaviour"),
        "{refused}"
    );
    // On the profiled robot the same value is a plain no-change.
    let plain = error(single_variable(
        &profiled,
        0,
        "risk",
        0.5,
        seeds(2),
        None,
        None,
    ));
    assert!(
        plain.contains("E_NOCHANGE risk") && !plain.contains("profiled"),
        "{plain}"
    );
}

// ---- Final-review fixes (docs/fidelity/final-review-fixes.md, section fix-experiments) ----

fn sweep_on(season: Season, parameter: &str, values: &[f64], n: u32, metric: &str) -> SweepSpec {
    SweepSpec {
        version: VERSION,
        name: "Review sweep".into(),
        question: "How does the metric respond?".into(),
        season,
        slot: 0,
        parameter: parameter.into(),
        values: values.to_vec(),
        seeds: seeds(n),
        metric: metric.into(),
    }
}

/// experiment-5: the count says that it counts each arm's robots separately, and gives each
/// arm's share. (The total keeps the per-arm count earlier records and tests state.)
#[test]
fn uncalibrated_robots_are_counted_per_arm_and_say_so() {
    let record = go(&compare(&season(&range()), "speed", 2., 2), 2);
    let expected = "Counting the robots of A and B separately, 2 of 2 robots use uncalibrated builder values rather than measurements (1 of 1 in A, 1 of 1 in B).";
    assert!(
        record.summary.limitations.iter().any(|l| l == expected),
        "{:?}",
        record.summary.limitations
    );
}

/// experiment-6: an arm that neither places nor climbs makes its travel time unusable for a
/// new experiment, whether built by `single_variable` or written by hand.
#[test]
fn arm_time_is_refused_when_the_arm_neither_places_nor_climbs() {
    let mut v: Value = serde_json::from_str(include_str!("../seasons/stack.json")).unwrap();
    v["robots"][0]["equipment"] = json!({"intake":true,"shooter":false,"place":true,"climb":false,
        "intake_edge":"Front","intake_width":null,"transfer_ticks":10,"elevation_spread":0.0});
    let placing = season(&v);
    let spec = compare(&placing, "arm_time", 1.5, 2);
    v["robots"][0]["equipment"]["place"] = json!(false);
    let idle = season(&v);
    let row = parameters::list_all(&idle.robots[0])
        .into_iter()
        .find(|p| p.id == "arm_time")
        .unwrap();
    assert!(!row.available, "{row:?}");
    assert!(
        row.reason
            .as_deref()
            .unwrap()
            .contains("switched off for both placing and climbing"),
        "{row:?}"
    );
    let refused = error(single_variable(
        &idle,
        0,
        "arm_time",
        1.5,
        seeds(2),
        None,
        None,
    ));
    assert!(refused.contains("E_UNAVAILABLE arm_time"), "{refused}");
    // A hand-written spec with the same change is refused before anything runs.
    let mut by_hand = spec.clone();
    by_hand.baseline.season = idle.clone();
    by_hand.variant.season.robots[0].equipment = idle.robots[0].equipment.clone();
    by_hand.validate().unwrap();
    let cancel = AtomicBool::new(false);
    let refused = error(run(&by_hand, &Options::new(&cancel)));
    assert!(refused.contains("E_UNAVAILABLE arm_time"), "{refused}");
    // Climbing uses the arm too.
    v["robots"][0]["equipment"]["climb"] = json!(true);
    let climbing = season(&v);
    assert!(parameter("arm_time")
        .unwrap()
        .available(&climbing.robots[0])
        .is_ok());
}

/// experiment-2: a driver parameter on a bot without a driver profile names the profiled
/// behaviour it also switches on, in a one-setting record and in a sweep whose values mix
/// unprofiled and profiled runs.
#[test]
fn records_name_the_profiled_behaviour_a_first_driver_field_switches_on() {
    let s = arena();
    assert!(s.robots[0].driver.is_none() && s.robots[0].bot.is_some());
    let record = go(&compare(&s, "risk", 0.9, 2), 2);
    assert!(
        record.summary.limitations[0].contains("no driver profile yet"),
        "{:?}",
        record.summary.limitations
    );
    // 0.5 is what B1 runs without a profile, so that value stays unprofiled.
    let spec = sweep_on(s.clone(), "risk", &[0.5, 0.9], 2, "focus.direct_points");
    let record = sweep_with(&spec, 2);
    let first = &record.limitations[0];
    assert!(
        first.contains("0.5 equals what it runs now and leaves it without one")
            && first.contains("0.9 also switches on the profiled bot behaviour"),
        "{first}"
    );
    assert!(record.analysis.notes.iter().any(|n| n == first));
    verify_sweep(&record).unwrap();
    // Every value profiled: nothing mixed, nothing to say.
    let spec = sweep_on(s, "risk", &[0.9, 0.2], 2, "focus.direct_points");
    let record = sweep_with(&spec, 2);
    assert!(!record
        .limitations
        .iter()
        .any(|l| l.contains("behavioural driver profile")));
}

/// experiment-3: a new sweep refuses a metric a finished match can lack. A stored sweep over one
/// (as older builds wrote them) says why seeds are missing instead of claiming none finished.
#[test]
fn sweeps_refuse_optional_metrics_and_explain_missing_ones() {
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    for key in ["focus.first_credit_s", "focus.auto_completed_s"] {
        let spec = sweep_on(arena(), "speed", &[3.5, 2.], 2, key);
        let refused = error(run_sweep(&spec, &options));
        assert!(refused.starts_with(&format!("E_METRIC {key}")), "{refused}");
    }
    assert_eq!(
        METRICS
            .iter()
            .filter(|m| m.optional())
            .map(|m| m.key)
            .collect::<Vec<_>>(),
        ["focus.first_credit_s", "focus.auto_completed_s"]
    );
    // SYNTHETIC: the trials of a direct-points sweep, with the first credit removed at the
    // slower value as if the robot had never scored there.
    let direct = sweep_on(arena(), "speed", &[3.5, 2.], 3, "focus.direct_points");
    let record = sweep::run_sweep_with(&direct, &options, |season, seed, slot, cancel, keep| {
        let mut run = simulate(season, seed, slot, cancel, keep)?;
        if season.robots[0].profile.speed == 2. {
            run.metrics.robots[0].first_credit_s = None;
        }
        Ok(run)
    })
    .unwrap();
    let mut old = direct.clone();
    old.metric = "focus.first_credit_s".into();
    let stored = sweep::assemble(
        &old,
        record.status,
        record.points.iter().map(|p| p.trials.clone()).collect(),
        record.engine.clone(),
        None,
    )
    .unwrap();
    assert_eq!(
        (stored.status, stored.analysis.matched),
        (Status::Complete, 0)
    );
    let first = &stored.limitations[0];
    assert!(
        first.contains("Time to first credit is absent in finished trials")
            && first.contains("3 seeds at 2 m/s")
            && first.contains("only the 0 seeds where every value produced it, of 3 that finished"),
        "{first}"
    );
    assert!(!stored
        .limitations
        .iter()
        .any(|l| l.contains("No seed finished")));
    assert!(!stored
        .limitations
        .iter()
        .any(|l| l.starts_with("Incomplete")));
}

/// experiment-7: no value is best when the best mean is shared. The record's `best` field keeps
/// its rule (the first tied value) so stored records verify and the desktop list keeps its row;
/// a limitation and `unique_best`, which every view reads, say that no value is best.
#[test]
fn a_tie_for_the_best_mean_names_no_best_value() {
    // SYNTHETIC: every value gives the same trials, as a parameter the metric ignores would.
    let spec = sweep_on(arena(), "speed", &[3.5, 2., 3.], 2, "focus.direct_points");
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    let record = sweep::run_sweep_with(&spec, &options, |season, seed, slot, cancel, keep| {
        let mut same = season.clone();
        same.robots[0].profile.speed = 3.5;
        simulate(&same, seed, slot, cancel, keep)
    })
    .unwrap();
    verify_sweep(&record).unwrap();
    assert_eq!(record.analysis.best, Some(2.));
    assert_eq!(sweep::unique_best(&record), None);
    assert!(
        record.limitations.iter().any(|l| l.starts_with(
            "Values 2, 3, 3.5 m/s share the best mean, so no value is best"
        )),
        "{:?}",
        record.limitations
    );
    // A strictly better mean is the best value, and nothing is said about ties.
    let mut clear = record.clone();
    clear.points[1].stats.as_mut().unwrap().mean += 1.;
    assert_eq!(sweep::unique_best(&clear), Some(2.));
}

/// web-1 and docs-2: a calibrated robot edited after its profile was applied is recorded as
/// modified since calibration, so the two arms of a change to a calibrated field differ.
#[test]
fn provenance_says_modified_since_calibration() {
    use frc_sim::calibration::{self, apply};
    let profile = calibration::load(include_bytes!("fixtures/calibration/example-profile.json"))
        .unwrap()
        .0;
    let mut s = season(&range());
    s.robots[0] = apply::apply(&profile, &s.robots[0]).unwrap().0;
    s.validate().unwrap();
    let record = go(&compare(&s, "speed", 2., 2), 2);
    let (a, b) = (
        &record.provenance.baseline[0],
        &record.provenance.variant[0],
    );
    assert_eq!((a.modified, b.modified), (Some(false), Some(true)));
    verify(&record).unwrap();
    // A stored flag that does not follow from the season is an edit.
    let mut edited = record.clone();
    edited.provenance.variant[0].modified = Some(false);
    resign(&mut edited);
    assert!(error(verify(&edited)).contains("E_DERIVED"));
    // A record written before the flag existed has none, and still verifies.
    let mut older = record.clone();
    older.provenance.variant[0].modified = None;
    resign(&mut older);
    verify(&older).unwrap();
    // An uncalibrated robot has no flag, and the record's bytes do not mention it.
    let plain = go(&compare(&season(&range()), "speed", 2., 1), 1);
    assert_eq!(plain.provenance.baseline[0].modified, None);
    assert!(!serde_json::to_string(&plain)
        .unwrap()
        .contains("\"modified\""));
}

// ---- Adversarial review of fix-experiments ----

/// experiment-3: `Metric::optional` is a list of keys; it must name exactly the metrics a
/// finished match can lack, judged from the metric functions themselves, so a metric added
/// later that can be absent is caught here rather than silently matched away in a sweep.
#[test]
fn optional_metrics_are_exactly_those_a_finished_match_can_lack() {
    let cancel = AtomicBool::new(false);
    let Ok(run) = simulate(&arena(), 1, 0, &cancel, false) else {
        panic!("the arena match did not finish")
    };
    let mut lacking = run.metrics.clone();
    // What a match gives where the focus robot never scores and never finishes its route.
    lacking.robots[0].first_credit_s = None;
    lacking.robots[0].auto.completed_tick = None;
    for m in METRICS {
        assert_eq!(
            m.value(&lacking, 0).is_none(),
            m.optional(),
            "{}: absent without a credit or a finished route, but optional() says {}",
            m.key,
            m.optional()
        );
    }
}

/// experiment-2: a driver block with only a label has no behavioural field, so a sweep of a
/// driver parameter still mixes unprofiled and profiled runs and says so.
#[test]
fn a_label_only_driver_block_counts_as_unprofiled_in_a_sweep() {
    let mut v = arena_json();
    v["robots"][0]["driver"] = json!({"label":"Named only"});
    let s = season(&v);
    let record = sweep_with(
        &sweep_on(s, "risk", &[0.5, 0.9], 2, "focus.direct_points"),
        2,
    );
    let first = &record.limitations[0];
    assert!(
        first.contains("has no behavioural driver profile")
            && first.contains("0.5 equals what it runs now"),
        "{first}"
    );
    verify_sweep(&record).unwrap();
}

// ---- Driver differences between the arms ----

/// A comparison of two designs that also gives them different drivers must say so, because the
/// driver alone can decide it (docs/REAL_ROBOT_CHECK.md). Shown on two seasons with different
/// pieces.
#[test]
fn a_comparison_whose_arms_have_different_drivers_says_so() {
    let presets: Value = serde_json::from_str(include_str!("../data/driver-presets.json")).unwrap();
    let preset = |id: &str| {
        presets["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
            .clone()
    };
    let stack: Value = serde_json::from_str(include_str!("../seasons/stack.json")).unwrap();
    for base in [arena(), season(&stack)] {
        let slot = 0;
        let mut spec = single_variable(&base, slot, "speed", 2., seeds(2), None, None).unwrap();
        spec.kind = Kind::Archetype;
        spec.parameter = None;
        let caveat = |spec: &ExperimentSpec| {
            let trials = [];
            let record = summarize(
                spec,
                &trials,
                &Provenance {
                    inputs: Inputs::Nominal,
                    baseline: vec![],
                    variant: vec![],
                },
            );
            record
                .limitations
                .into_iter()
                .find(|l| l.contains("driver"))
                .filter(|l| l.starts_with("A and B differ"))
        };
        // Same driver, different design: nothing to say.
        assert_eq!(caveat(&spec), None, "{}", base.id);
        assert!(driver_differences(&spec).is_empty());
        // Different design and a different driver preset on the same robot.
        let elite = preset("elite");
        let r = &mut spec.variant.season.robots[slot];
        r.driver = Some(serde_json::from_value(elite["driver"].clone()).unwrap());
        let text = caveat(&spec).expect("a driver difference is reported");
        assert!(
            text.contains(&base.robots[slot].id)
                && text.contains("driver as well as the robot")
                && text.contains("does not say which design is better"),
            "{text}"
        );
        assert_eq!(
            driver_differences(&spec),
            vec![(base.robots[slot].id.clone(), true)]
        );
        // A label alone is not a different driver.
        let mut named = spec.clone();
        named.variant.season.robots[slot].driver =
            Some(serde_json::from_value(json!({"label": "Our driver"})).unwrap());
        assert_eq!(caveat(&named), None);
        // Only the driver differs: it is a driver comparison.
        let mut only = spec.clone();
        only.variant.season = only.baseline.season.clone();
        only.variant.season.robots[slot].driver =
            Some(serde_json::from_value(preset("experienced")["driver"].clone()).unwrap());
        let text = caveat(&only).expect("a driver-only difference is reported");
        assert!(text.contains("differ only in driver settings"), "{text}");
        // The other bundled seasons have one robot and no bots; the rest needs bots.
        if base.robots[slot].bot.is_none() {
            continue;
        }
        // Bot speed, reactions and steering are the driver too.
        let mut bot = only.clone();
        bot.variant.season = bot.baseline.season.clone();
        bot.variant.season.robots[slot]
            .bot
            .as_mut()
            .unwrap()
            .speed_scale *= 0.9;
        assert!(caveat(&bot).is_some_and(|t| t.contains("differ only in driver settings")));
        // A season-wide bot_driver that both arms share is no difference; one arm's is.
        let mut shared = spec.clone();
        shared.variant.season.robots[slot].driver = None;
        let developing: frc_sim::model::DriverProfile =
            serde_json::from_value(preset("developing")["driver"].clone()).unwrap();
        shared.baseline.season.bot_driver = Some(developing.clone());
        shared.variant.season.bot_driver = Some(developing);
        assert_eq!(caveat(&shared), None);
        shared.variant.season.bot_driver = None;
        assert!(caveat(&shared).is_some());
        // The record of a real run carries it first, and still verifies.
        {
            let record = go(&spec, 2);
            verify(&record).unwrap();
            assert!(record.summary.limitations[0].starts_with("A and B differ in the driver"));
        }
    }
}

#[test]
fn a_battery_in_one_arm_only_is_said_first() {
    use frc_sim::power::Power;
    let mut on = arena();
    for r in &mut on.robots {
        r.power = Some(Power::typical(r, None));
    }
    let spec = compare(&on, "speed", 2., 1);
    let said = |spec: &ExperimentSpec| {
        go(spec, 1)
            .summary
            .limitations
            .iter()
            .position(|l| l.contains("battery and motors in only one of A and B"))
    };
    assert_eq!(said(&spec), None);
    let mut mixed = spec.clone();
    mixed.kind = Kind::Archetype;
    mixed.parameter = None;
    mixed.variant.season.robots[0].power.as_mut().unwrap().off = true;
    assert_eq!(said(&mixed), Some(0));
    // Settings the motors replace are refused with the reason.
    for id in ["accel", "spinup"] {
        let e = parameter(id).unwrap().available(&on.robots[0]).unwrap_err();
        assert!(e.contains("motors"), "{id}: {e}");
    }
}
