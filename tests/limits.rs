//! Construction limits and rung-by-rung climbing, on synthetic games.
use frc_sim::{limits, model::*, sim::*};
use serde_json::{json, Value};

fn range() -> Value {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}

/// The cases web/limits.test.ts also runs, so the builder and the engine cannot disagree.
#[test]
fn measures_match_the_shared_cases() {
    let file: Value = serde_json::from_str(include_str!("fixtures/limits.json")).unwrap();
    for case in file["cases"].as_array().unwrap() {
        let (name, want) = (&case["name"], &case["robot"]);
        let mut v = range()["robots"][0].clone();
        for k in ["size", "mass", "intake"] {
            v["profile"][k] = want[k].clone();
        }
        if !want["capacity"].is_null() {
            v["profile"]["capacity"] = want["capacity"].clone();
        }
        v["equipment"] = json!({"intake":true,"shooter":true,"place":!want["arm"].is_null(),"climb":false,
            "intake_edge":"Front","intake_height":want["intake_height"],"transfer_ticks":0,"elevation_spread":0});
        if !want["arm"].is_null() {
            v["arm"] = want["arm"].clone();
            v["arm"]["lift"] = json!(0);
            v["arm"]["ticks"] = json!(100);
        }
        if !want["build"].is_null() {
            v["build"] = want["build"].clone();
        }
        let robot: Robot = serde_json::from_value(v).unwrap();
        let all: limits::RobotLimits =
            serde_json::from_value(file["limits"][case["limits"].as_str().unwrap()].clone())
                .unwrap();
        let over: Vec<_> = limits::measure(&all, &robot)
            .iter()
            .filter(|m| m.over())
            .map(|m| m.limit.source.clone())
            .collect();
        assert_eq!(json!(over), case["over"], "{name}");
    }
}

#[test]
fn a_season_refuses_a_robot_over_its_limits() {
    let mut v = range();
    v["robot_limits"] = json!({"start_height":{"max":0.3,"source":"S1"}});
    let e = serde_json::from_value::<Season>(v.clone())
        .unwrap()
        .validate()
        .unwrap_err()
        .to_string();
    assert!(
        e.starts_with("E_ILLEGAL /robots/0") && e.contains("(S1)") && e.contains(" in)"),
        "{e}"
    );
    v["robot_limits"]["start_height"]["max"] = json!(2);
    serde_json::from_value::<Season>(v)
        .unwrap()
        .validate()
        .unwrap();
}

/// Three bars 0.45 m apart over a robot whose hook tops out just above the first.
fn ladder(stroke: Option<f32>, lift: f32, ticks: u32) -> Season {
    let mut v = range();
    v["blocks"] = json!([]);
    v["piece"]["spawns"] = json!([]);
    v["phases"] = json!([
        {"id":"climb","ticks":ticks,"control":"Drive","active":"Both","count_entries":false},
        {"id":"judge","ticks":100,"control":"Coast","active":"Both","count_entries":false}]);
    v["stations"] = (0..3)
        .map(|k| {
            let z = 0.65 + 0.45 * k as f32;
            json!({"id":format!("bar{}", k + 1),"side":0,"center":[2.5,2.5,z],"lift":z - 0.5,
                "kind":"Climb","points":10 * (k + 1),"tolerance":0.6,"phases":["climb"],
                "assessment":{"phase":"judge","clearance":z - 0.6,"slots":1}})
        })
        .collect();
    let r = &mut v["robots"][0];
    r["side"] = json!(0);
    r["start"] = json!([1.95, 2.5, 0]);
    r["preload"] = json!(0);
    r["profile"]["size"] = json!([0.8, 0.7, 0.4]);
    r["equipment"] = json!({"intake":false,"shooter":false,"place":false,"climb":true,
        "intake_edge":"Front","transfer_ticks":0,"elevation_spread":0});
    r["auto_aim"] = json!(false);
    r["arm"] = json!({"reach":0.7,"height":0.5,"lift":lift,"ticks":100});
    if let Some(s) = stroke {
        r["arm"]["stroke"] = json!(s);
    }
    v["robots"] = json!([r.clone()]);
    let s: Season = serde_json::from_value(v).unwrap();
    s.validate().unwrap();
    s
}
fn climb(s: Season) -> (Vec<String>, u32) {
    let mut g = Game::new(s, 1, Some(0)).unwrap();
    let mut latched = 0;
    while !g.done() {
        g.step(Input {
            climb: true,
            ..Default::default()
        });
        if latched == 0 && g.ledger.iter().any(|e| e.kind.starts_with("Latch")) {
            latched = g.tick;
        }
    }
    let names = g
        .ledger
        .iter()
        .filter(|e| e.kind.starts_with("Climb"))
        .map(|e| e.kind.clone())
        .collect();
    (names, latched)
}

#[test]
fn a_short_hook_reaches_the_top_bar_only_rung_by_rung() {
    // In one lift the hook cannot touch the top bar from the floor, so it takes the first.
    assert_eq!(climb(ladder(None, 2., 1500)).0, ["Climb bar1"]);
    let (names, top) = climb(ladder(Some(0.48), 2., 1500));
    assert_eq!(names, ["Climb bar3"]);
    // Three pulls and two reaches take longer than one pull.
    let (_, first) = climb(ladder(Some(0.48), 0.2, 1500));
    assert!(top >= first + 280, "{first} {top}");
    // A pull shorter than the gap between bars never gets past the first.
    assert_eq!(climb(ladder(Some(0.4), 2., 1500)).0, ["Climb bar1"]);
}

#[test]
fn a_climb_cut_short_earns_the_level_it_reached() {
    assert_eq!(climb(ladder(Some(0.48), 2., 330)).0, ["Climb bar2"]);
    assert_eq!(climb(ladder(Some(0.48), 2., 5)).0, [""; 0]);
}
