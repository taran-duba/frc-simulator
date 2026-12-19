//! Contract tests for the opt-in fidelity fields (docs/FIDELITY_SPEC.md section 2).
use frc_sim::{model::*, package::hash, sim::*};
use serde_json::{json, Value};

const SEASONS: [(&str, &str); 5] = [
    ("range", include_str!("../seasons/range.json")),
    ("relay", include_str!("../seasons/relay.json")),
    ("slots", include_str!("../seasons/slots.json")),
    ("sorting", include_str!("../seasons/sorting.json")),
    ("stack", include_str!("../seasons/stack.json")),
];
/// Ledger and configuration hashes recorded with the pre-extension engine (commit 812fab1,
/// `frc-sim smoke --definition seasons/<name>.json`, seed 42). They must never move for seasons
/// that do not use the new fields.
const LEGACY: [(&str, &str); 5] = [
    (
        "range",
        "f7cad422f2a717a0ff2c6ff430ea7fc60e59e3b8467a4dad128bef73f7469d4c",
    ),
    (
        "relay",
        "389344aab37df6567602424fb01d052371690760ad6ddd2e122b0ee204929249",
    ),
    (
        "slots",
        "0662852946e4e87a61f375f8bbfb258db2e2cdddddcaa00920a1aa7075ef4480",
    ),
    (
        "sorting",
        "e3a2147a61ccb94250bd43cc549248d3fc7ba64ed0360d73169c4ee4efc6ec16",
    ),
    (
        "stack",
        "49d225ef486aec7bc9bec71805009a3dbe631e6f74fa45312476c347ec6439a0",
    ),
];
fn season(name: &str) -> Season {
    let text = SEASONS.iter().find(|(n, _)| *n == name).unwrap().1;
    serde_json::from_str(text).unwrap()
}
fn ledger(s: Season, seed: u32) -> String {
    let mut g = Game::new(s, seed, None).unwrap();
    while !g.done() {
        g.step(Input::default());
        assert!(g.conserved());
    }
    hash(&serde_json::to_vec(&g.ledger).unwrap())
}

#[test]
fn legacy_seasons_replay_and_serialize_exactly_as_before() {
    for (name, expected) in LEGACY {
        let s = season(name);
        assert_eq!(ledger(s.clone(), 42), expected, "{name} ledger moved");
        // No new key may appear in a season that does not use the extension.
        let out = serde_json::to_value(&s).unwrap();
        let source: Value =
            serde_json::from_str(SEASONS.iter().find(|(n, _)| *n == name).unwrap().1).unwrap();
        let text = out.to_string();
        for key in [
            "drivetrain",
            "reliability",
            "\"driver\"",
            "calibration",
            "surface_grip",
            "angular_damping",
            "linear_damping",
            "spinup_ticks",
        ] {
            assert!(!text.contains(key), "{name} gained {key}");
        }
        // Everything the source file states survives the round trip unchanged.
        fn covers(a: &Value, b: &Value) -> bool {
            match (a, b) {
                (Value::Object(x), Value::Object(y)) => y
                    .iter()
                    .all(|(k, v)| x.get(k).is_some_and(|w| covers(w, v))),
                (Value::Array(x), Value::Array(y)) => {
                    x.len() == y.len() && x.iter().zip(y).all(|(p, q)| covers(p, q))
                }
                (Value::Number(x), Value::Number(y)) => {
                    (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-6
                }
                _ => a == b,
            }
        }
        assert!(covers(&out, &source), "{name} lost source content");
    }
}

fn with(patch: impl FnOnce(&mut Value)) -> anyhow::Result<Season> {
    let mut v = serde_json::to_value(season("range")).unwrap();
    v["robots"][0]["bot"] =
        json!({"role":"Scorer","speed_scale":0.9,"reaction_ticks":10,"steering_noise":0.02});
    patch(&mut v);
    let s: Season = serde_json::from_value(v)?;
    s.validate()?;
    Ok(s)
}
fn rejects(code: &str, patch: impl FnOnce(&mut Value)) {
    let err = with(patch).unwrap_err().to_string();
    assert!(err.contains(code), "expected {code}, got {err}");
}

#[test]
fn drivetrain_contract_accepts_valid_and_rejects_out_of_range() {
    with(|v| v["robots"][0]["drivetrain"] = json!({"max_force":300.0})).unwrap();
    with(|v| {
        v["robots"][0]["drivetrain"] = json!({"max_force":300.0,"free_speed":5.5,
        "brake_decel":8.0,"yaw_accel":20.0,"response_ticks":4,"yaw_response_ticks":3})
    })
    .unwrap();
    with(|v| {
        v["robots"][0]["drivetrain"] = json!({"max_force":300.0,
        "accel_curve":[[0.0,6.0],[2.0,4.0],[4.0,0.5]],"reference_mass":50.0})
    })
    .unwrap();
    let bad = [
        json!({"max_force":5.0}),
        json!({"max_force":f32::MAX}),
        json!({"max_force":300.0,"free_speed":0.0}),
        json!({"max_force":300.0,"accel_curve":[[0.0,6.0],[2.0,4.0]]}),
        json!({"max_force":300.0,"reference_mass":50.0}),
        json!({"max_force":300.0,"accel_curve":[[0.5,6.0],[2.0,4.0]],"reference_mass":50.0}),
        json!({"max_force":300.0,"accel_curve":[[0.0,6.0],[2.0,4.0],[2.0,1.0]],"reference_mass":50.0}),
        json!({"max_force":300.0,"accel_curve":[[0.0,6.0]],"reference_mass":50.0}),
        json!({"max_force":300.0,"accel_curve":[[0.0,-1.0],[1.0,1.0]],"reference_mass":50.0}),
        json!({"max_force":300.0,"brake_decel":0.0}),
        json!({"max_force":300.0,"yaw_accel":1000.0}),
        json!({"max_force":300.0,"response_ticks":51}),
    ];
    for d in bad {
        rejects("E_DRIVETRAIN", |v| v["robots"][0]["drivetrain"] = d);
    }
    // Unknown keys are rejected like everywhere else in the season contract.
    assert!(
        with(|v| v["robots"][0]["drivetrain"] = json!({"max_force":300.0,"torque":1})).is_err()
    );
    rejects("E_RANGE /surface_grip", |v| v["surface_grip"] = json!(3.0));
    with(|v| v["surface_grip"] = json!(0.8)).unwrap();
}

#[test]
fn reliability_contract_accepts_valid_and_rejects_out_of_range() {
    with(|v| {
        v["robots"][0]["reliability"] = json!({"intake_success":0.9,"intake_retry_ticks":20,
        "transfer_delay":{"Uniform":{"min":0.0,"max":15.0}},"jam_chance":0.02,
        "jam_ticks":{"Normal":{"mean":80.0,"sd":20.0,"min":20.0,"max":200.0}},
        "shot_speed_sd":0.03,"shot_yaw_sd":0.01,"place_success":0.95,
        "arm_delay":{"Fixed":{"value":10.0}},"climb_success":0.9,"recovery_ticks":50})
    })
    .unwrap();
    let bad = [
        json!({"intake_success":1.2}),
        json!({"intake_success":-0.1}),
        json!({"jam_chance":0.6,"jam_ticks":{"Fixed":{"value":50.0}}}),
        json!({"jam_chance":0.1}),
        json!({"jam_ticks":{"Fixed":{"value":0.0}}}),
        json!({"transfer_delay":{"Uniform":{"min":10.0,"max":5.0}}}),
        json!({"transfer_delay":{"Uniform":{"min":0.0,"max":601.0}}}),
        json!({"arm_delay":{"Normal":{"mean":50.0,"sd":-1.0,"min":0.0,"max":100.0}}}),
        json!({"arm_delay":{"Normal":{"mean":150.0,"sd":5.0,"min":0.0,"max":100.0}}}),
        json!({"shot_speed_sd":0.5}),
        json!({"recovery_ticks":5000}),
    ];
    for r in bad {
        rejects("E_RELIABILITY", |v| v["robots"][0]["reliability"] = r);
    }
    rejects("E_EQUIPMENT", |v| {
        v["robots"][0]["equipment"] = json!({"intake":true,"shooter":true,"place":false,
        "climb":false,"intake_edge":"Front","intake_width":null,"transfer_ticks":0,
        "elevation_spread":0.0,"spinup_ticks":601})
    });
}

#[test]
fn driver_contract_needs_a_bot_and_valid_ranges() {
    let presets: Value = serde_json::from_str(include_str!("../data/driver-presets.json")).unwrap();
    assert_eq!(presets["provenance"], "Uncalibrated");
    for p in presets["presets"].as_array().unwrap() {
        assert!(p["label"].as_str().unwrap().contains("(uncalibrated)"));
        let s = with(|v| {
            v["robots"][0]["driver"] = p["driver"].clone();
            let bot = v["robots"][0]["bot"].as_object_mut().unwrap();
            for (k, x) in p["bot"].as_object().unwrap() {
                bot.insert(k.clone(), x.clone());
            }
        })
        .unwrap();
        assert!(s.robots[0].driver.is_some());
    }
    rejects("E_DRIVER", |v| {
        v["robots"][0]["driver"] = json!({"aim_error":0.02});
        v["robots"][0]["bot"] = Value::Null;
    });
    for d in [
        json!({"aim_error":0.5}),
        json!({"execution":0.0}),
        json!({"reaction_jitter":80}),
        json!({"abandon_ticks":10}),
        json!({"risk":1.5}),
        json!({"label":""}),
        json!({"align_delay":{"Uniform":{"min":0.0,"max":900.0}}}),
    ] {
        rejects("E_DRIVER", |v| v["robots"][0]["driver"] = d);
    }
}

#[test]
fn calibration_reference_status_is_computed_not_declared() {
    let digest = "a".repeat(64);
    let make = |status: &str, measured: u32, fitted: u32, estimated: u32, defaults: u32| {
        json!({"id":"example","hash":digest,"status":status,"measured":measured,"fitted":fitted,
        "estimated":estimated,"defaults":defaults,"fingerprint":digest})
    };
    with(|v| v["robots"][0]["calibration"] = make("Calibrated", 3, 2, 0, 0)).unwrap();
    with(|v| v["robots"][0]["calibration"] = make("Partial", 1, 0, 2, 4)).unwrap();
    with(|v| v["robots"][0]["calibration"] = make("Estimated", 0, 0, 2, 4)).unwrap();
    with(|v| v["robots"][0]["calibration"] = make("Uncalibrated", 0, 0, 0, 6)).unwrap();
    // An estimated or default profile can never carry the Calibrated label.
    rejects("E_CALIBRATION", |v| {
        v["robots"][0]["calibration"] = make("Calibrated", 0, 0, 5, 0)
    });
    rejects("E_CALIBRATION", |v| {
        v["robots"][0]["calibration"] = make("Calibrated", 2, 0, 1, 0)
    });
    rejects("E_CALIBRATION", |v| {
        v["robots"][0]["calibration"] = make("Partial", 0, 0, 0, 3)
    });
    rejects("E_CALIBRATION", |v| {
        let mut c = make("Uncalibrated", 0, 0, 0, 1);
        c["hash"] = json!("short");
        v["robots"][0]["calibration"] = c
    });
}

#[test]
fn piece_damping_is_bounded() {
    with(|v| {
        v["piece"]["angular_damping"] = json!(0.4);
        v["piece"]["linear_damping"] = json!(0.1)
    })
    .unwrap();
    rejects("E_RANGE /piece", |v| {
        v["piece"]["angular_damping"] = json!(11.0)
    });
    rejects("E_RANGE /piece", |v| {
        v["piece"]["linear_damping"] = json!(-0.1)
    });
}
