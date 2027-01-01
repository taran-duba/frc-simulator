//! General pieces for unusual game mechanics, on synthetic seasons: sliding blocks, stations
//! that open and close, timed rules, zone counts, per-robot counters, assists, random draws,
//! a carry limit and ellipsoid pieces.
use frc_sim::{model::*, sim::*};
use serde_json::{json, Value};

/// The bundled range with one robot, no bot, 1000 ticks and these changes.
fn range(edit: impl Fn(&mut Value)) -> Season {
    let mut v: Value = serde_json::from_str(include_str!("../seasons/range.json")).unwrap();
    v["blocks"] = json!([]);
    edit(&mut v);
    serde_json::from_value(v).unwrap()
}
fn rule(id: &str, on: &str, when: Value, effects: Value) -> Value {
    json!({"id": id, "source": "Exercise 1", "on": on, "when": when, "effects": effects})
}
fn run(s: &Season, ticks: u32, seed: u32) -> Game {
    s.validate().unwrap();
    // A robot without a bot stands still, as if its driver let go of the controls.
    let driver = s.robots[0].bot.is_none().then_some(0);
    let mut g = Game::new(s.clone(), seed, driver).unwrap();
    for _ in 0..ticks {
        g.step(Input::default());
    }
    g
}
fn refused(s: Season, code: &str) {
    let e = s.validate().unwrap_err().to_string();
    assert!(e.contains(code), "wanted {code}: {e}");
}
fn height(g: &Game) -> f32 {
    g.snapshot().blocks[0].position[2]
}
fn fired(g: &Game, rule: &str) -> usize {
    let name = format!("Rule {rule} ");
    g.ledger
        .iter()
        .filter(|e| e.kind.starts_with(&name))
        .count()
}
/// A 1 m plate over (x, 2.5) that a rule sends out at tick `after`.
fn plate(x: f32, z: f32, travel: V, after: u32) -> Season {
    range(|v| {
        v["piece"]["spawns"] = json!([]);
        v["blocks"] = json!([{"id": "plate", "center": [x, 2.5, z], "size": [1.2, 1.2, 0.04],
            "pitch": 0, "slide": {"travel": travel, "ticks": 200}}]);
        v["rules"] = json!([rule(
            "go",
            "PhaseStart",
            json!("Always"),
            json!([{"Transition": {"after": after, "change": {"Block": {"id": "plate", "at": 1}}}}])
        )]);
    })
}

#[test]
fn a_block_slides_out_at_its_speed_and_stops_exactly_there() {
    let s = plate(5., 0.5, [0., 0., 1.], 100);
    assert!((height(&run(&s, 100, 1)) - 0.5).abs() < 1e-4);
    assert!((height(&run(&s, 200, 1)) - 1.0).abs() < 0.02);
    assert!((height(&run(&s, 400, 1)) - 1.5).abs() < 1e-4);
}

#[test]
fn a_rising_block_lifts_a_robot_and_a_falling_one_stops_on_it() {
    // The robot drives onto a thin plate and stops there: it goes up with it and stays on.
    let mut lift = plate(2.5, 0., [0., 0., 0.5], 300);
    lift.blocks[0].size = [1.4, 1.4, 0.01];
    lift.validate().unwrap();
    let mut g = Game::new(lift, 1, Some(0)).unwrap();
    while g.snapshot().robots[0].pose.pos[0] < 2.4 {
        assert!(g.tick < 300);
        g.step(Input {
            movement: Movement::Field,
            x: 0.6,
            ..Default::default()
        });
    }
    for _ in 0..600 {
        g.step(Input::default());
    }
    let z = g.snapshot().robots[0].pose.pos[2];
    assert!((z - 0.73).abs() < 0.03, "lifted to {z}");
    // A plate coming down on a 0.45 m tall robot stops on its roof instead of crushing it.
    let g = run(&plate(1., 1.0, [0., 0., -0.9], 50), 900, 1);
    let (roof, robot) = (height(&g), g.snapshot().robots[0].pose.pos[2]);
    assert!((0.44..0.52).contains(&roof), "{roof}");
    assert!((robot - 0.226).abs() < 0.03, "{robot}");
}

#[test]
fn bots_drive_through_a_gate_only_once_it_is_up() {
    // A wall across the field with a gate; the only piece is behind it.
    let season = |open: bool| {
        range(|v| {
            v["piece"]["spawns"] = json!([[7.5, 2.5, 0.091]]);
            v["targets"][0]["center"] = json!([2.5, 1.0, 1.0]);
            v["blocks"] = json!([
                {"id": "low", "center": [5, 0.7, 0.4], "size": [0.2, 1.4, 0.8], "pitch": 0},
                {"id": "high", "center": [5, 4.3, 0.4], "size": [0.2, 1.4, 0.8], "pitch": 0},
                {"id": "gate", "center": [5, 2.5, 0.41], "size": [0.1, 2.1, 0.8], "pitch": 0,
                 "slide": {"travel": [0, 0, 1.2], "ticks": 100}}]);
            v["robots"][0]["bot"] = json!({"role": "Scorer", "speed_scale": 1, "reaction_ticks": 5, "steering_noise": 0});
            if open {
                v["rules"] = json!([rule(
                    "go",
                    "PhaseStart",
                    json!("Always"),
                    json!([{"Transition": {"after": 200, "change": {"Block": {"id": "gate", "at": 1}}}}])
                )]);
            }
        })
    };
    let picked = |g: &Game| g.ledger.iter().find(|e| e.kind == "Pickup").map(|e| e.tick);
    assert_eq!(picked(&run(&season(false), 1000, 1)), None);
    let at = picked(&run(&season(true), 1000, 1)).expect("the bot went through");
    assert!(at > 250, "{at}");
}

#[test]
fn a_closed_station_takes_nothing_until_a_rule_opens_it() {
    let s = range(|v| {
        v["piece"]["spawns"] = json!([]);
        v["stations"] = json!([{"id": "nook", "side": 0, "kind": "Place", "center": [1.6, 2.5, 0.6],
            "tolerance": 0.5, "lift": 0, "points": 4, "phases": ["practice"]}]);
        v["robots"][0]["preload"] = json!(1);
        v["robots"][0]["arm"] = json!({"reach": 0.9, "height": 1, "lift": 0, "ticks": 50});
        let open = |on: bool, after: u32| json!({"Transition": {"after": after, "change": {"Station": {"id": "nook", "enabled": on}}}});
        v["rules"] = json!([rule(
            "shut",
            "PhaseStart",
            json!("Always"),
            json!([open(false, 0), open(true, 300)])
        )]);
    });
    s.validate().unwrap();
    let mut g = Game::new(s, 1, Some(0)).unwrap();
    for _ in 0..600 {
        g.step(Input {
            place: true,
            ..Default::default()
        });
    }
    let at = g
        .ledger
        .iter()
        .find(|e| e.kind == "Place nook")
        .expect("placed")
        .tick;
    assert!((345..=365).contains(&at), "{at}");
}

#[test]
fn intervals_pay_the_leader_for_time_held() {
    let s = range(|v| {
        // Two pieces lie in the box from the start; blue counts them, red has none.
        v["piece"]["spawns"] = json!([[3, 1, 0.091], [3.5, 1, 0.091], [8, 4, 0.091]]);
        let mut lead = rule(
            "lead",
            "Interval",
            json!({"CounterLeads": "held"}),
            json!([{"Award": 1}]),
        );
        lead["every"] = json!(100);
        let mut count = rule(
            "count",
            "Interval",
            json!({"Side": 0}),
            json!([{"PiecesIn": {"min": [2, 0, 0], "max": [4, 2, 1], "points": 0, "key": "held"}}]),
        );
        count["every"] = json!(50);
        v["rules"] = json!([count, lead]);
    });
    let g = run(&s, 1000, 1);
    assert_eq!(g.snapshot().rules[0].counters["held"], 2);
    assert_eq!(g.snapshot().score, [10, 0]);
    assert_eq!((fired(&g, "count"), fired(&g, "lead")), (20, 10));
}

#[test]
fn a_robot_interval_and_a_robot_counter_follow_one_robot() {
    let s = range(|v| {
        v["piece"]["spawns"] = json!([]);
        let mut second = v["robots"][0].clone();
        second["id"] = json!("B2");
        second["start"] = json!([1, 4, 0]);
        v["robots"].as_array_mut().unwrap().push(second);
        // Only B1 stands in the box; it is paid three times and then its own cap stops it.
        let mut hold = rule(
            "hold",
            "RobotInterval",
            json!({"All": [{"Inside": {"min": [0, 2, 0], "max": [2, 3, 1]}},
                {"Not": {"RobotCounterAtLeast": {"key": "paid", "value": 3}}}]}),
            json!([{"Award": 5}, {"RobotAdd": {"key": "paid", "value": 1}}]),
        );
        hold["every"] = json!(100);
        v["rules"] = json!([hold]);
    });
    let g = run(&s, 1000, 1);
    assert_eq!(g.snapshot().score, [15, 0]);
    assert!(g
        .ledger
        .iter()
        .filter(|e| e.delta > 0)
        .all(|e| e.robot == Some(0)));
}

#[test]
fn an_assist_needs_a_second_robot_to_have_held_the_piece() {
    // B1 drops its preload in front of B2, which picks it up.
    let s = range(|v| {
        v["piece"]["spawns"] = json!([]);
        v["piece"]["bounce"] = json!(0);
        v["robots"][0]["preload"] = json!(1);
        v["robots"][0]["profile"]["launch"] = json!(3);
        v["robots"][0]["auto_aim"] = json!(false);
        let mut b2 = v["robots"][0].clone();
        b2["id"] = json!("B2");
        b2["start"] = json!([4, 2.5, std::f32::consts::PI]);
        b2["preload"] = json!(0);
        b2["bot"] =
            json!({"role": "Scorer", "speed_scale": 1, "reaction_ticks": 5, "steering_noise": 0});
        v["robots"].as_array_mut().unwrap().push(b2);
        v["targets"][0]["center"] = json!([8, 0.7, 3]);
        v["rules"] = json!([
            rule(
                "pass",
                "Pickup",
                json!({"HandledByAtLeast": 2}),
                json!([{"Award": 7}])
            ),
            rule(
                "alone",
                "Release",
                json!({"Not": {"HandledByAtLeast": 2}}),
                json!([{"Award": 1}])
            )
        ]);
    });
    s.validate().unwrap();
    let mut g = Game::new(s, 1, Some(0)).unwrap();
    for t in 0..600 {
        g.step(Input {
            fire: (5..60).contains(&t),
            ..Default::default()
        });
    }
    assert_eq!(fired(&g, "alone"), 1, "{:?}", g.ledger);
    assert!(fired(&g, "pass") >= 1, "{:?}", g.ledger);
}

#[test]
fn a_draw_is_the_same_for_both_alliances_and_changes_with_the_seed() {
    let s = range(|v| {
        v["rules"] = json!([rule(
            "roll",
            "PhaseStart",
            json!("Always"),
            json!([{"Draw": {"key": "side", "options": 3}}])
        )]);
    });
    let mut seen = [0; 3];
    for seed in 0..60 {
        let r = run(&s, 1, seed).snapshot().rules;
        assert_eq!(r[0].counters["side"], r[1].counters["side"]);
        seen[r[0].counters["side"] as usize] += 1;
        assert_eq!(run(&s, 1, seed).snapshot().rules[0].counters, r[0].counters);
    }
    assert!(seen.iter().all(|n| *n >= 10), "{seen:?}");
}

#[test]
fn an_ellipsoid_rests_on_its_flat_side_and_a_carry_limit_is_checked() {
    let egg = |v: &mut Value| {
        v["piece"]["radius"] = json!(0.07);
        v["piece"]["shape"] = json!({"Ellipsoid": {"size": [0.24, 0.16, 0.14]}});
        v["piece"]["spawns"] = json!([[3, 1, 0.3]]);
    };
    let g = run(&range(egg), 800, 1);
    let z = g.snapshot().pieces[0].unwrap()[2];
    assert!((0.06..0.09).contains(&z), "{z}");
    let limited =
        |max: f32| range(|v| v["robot_limits"] = json!({"pieces": {"max": max, "source": "G1"}}));
    limited(4.).validate().unwrap();
    refused(limited(3.), "pieces held is 4, limit 3 (G1)");
}

#[test]
fn bad_uses_are_refused() {
    let with = |r: Value| range(|v| v["rules"] = json!([r.clone()]));
    let award = json!([{"Award": 1}]);
    refused(
        with(rule("r", "Interval", json!("Always"), award.clone())),
        "E_INTERVAL",
    );
    let mut every = rule("r", "PhaseEnd", json!("Always"), award.clone());
    every["every"] = json!(100);
    refused(with(every), "E_INTERVAL");
    refused(
        with(rule(
            "r",
            "PhaseEnd",
            json!({"RobotCounterAtLeast": {"key": "k", "value": 1}}),
            award.clone(),
        )),
        "E_CONTEXT",
    );
    refused(
        with(rule(
            "r",
            "PhaseEnd",
            json!("Always"),
            json!([{"RobotAdd": {"key": "k", "value": 1}}]),
        )),
        "E_COUNTER",
    );
    refused(
        with(rule(
            "r",
            "RobotEnter",
            json!({"HandledByAtLeast": 2}),
            award,
        )),
        "E_CONTEXT",
    );
    refused(
        with(rule(
            "r",
            "PhaseEnd",
            json!("Always"),
            json!([{"PiecesIn": {"min": [0, 0, 0], "max": [1, 1, 1], "points": 0}}]),
        )),
        "E_PIECES",
    );
    refused(
        with(rule(
            "r",
            "PhaseEnd",
            json!("Always"),
            json!([{"Transition": {"after": 0, "change": {"Block": {"id": "basket", "at": 1}}}}]),
        )),
        "E_SLIDE",
    );
    refused(
        with(rule(
            "r",
            "PhaseEnd",
            json!("Always"),
            json!([{"Transition": {"after": 0, "change": {"Station": {"id": "basket", "enabled": true}}}}]),
        )),
        "E_STATION",
    );
    refused(plate(5., 0.5, [0., 0., -1.], 0), "E_SLIDE");
    let mut fast = plate(5., 0.5, [0., 0., 7.], 0);
    fast.blocks[0].slide.as_mut().unwrap().ticks = 100;
    refused(fast, "E_SLIDE");
}

/// An invented game that uses all of it at once (tools/stress/odd_mechanics.py).
#[test]
fn the_odd_mechanics_probe_plays_every_mechanic() {
    let s: Season =
        serde_json::from_str(include_str!("fixtures/stress/odd-mechanics-probe.json")).unwrap();
    s.validate().unwrap();
    let play = |seed| {
        let mut g = Game::new(s.clone(), seed, None).unwrap();
        while !g.done() {
            g.step(Input::default());
            assert!(g.conserved());
        }
        assert!(g.snapshot().fault.is_none());
        g
    };
    let games: Vec<_> = std::thread::scope(|t| {
        let jobs: Vec<_> = (1..=3).map(|k| t.spawn(move || play(k))).collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let total = |rule: &str| games.iter().map(|g| fired(g, rule)).sum::<usize>();
    for rule in [
        "grow_blue",
        "grow_red",
        "gate_open",
        "wind",
        "lead",
        "rover",
        "weeds_blue",
    ] {
        assert!(total(rule) > 0, "{rule} never fired");
    }
    let climbs = games
        .iter()
        .flat_map(|g| &g.ledger)
        .filter(|e| e.kind.starts_with("Climb canopy"))
        .count();
    assert!(climbs > 0, "nobody climbed the grown canopy");
    assert_eq!(
        serde_json::to_string(&games[0].ledger).unwrap(),
        serde_json::to_string(&play(1).ledger).unwrap()
    );
}

#[test]
fn a_bot_caught_behind_a_goal_near_a_wall_goes_round_to_shoot() {
    // The goal floats 1 m from the wall and the loaded bot starts in the corner behind it.
    let s = range(|v| {
        v["piece"]["spawns"] = json!([]);
        v["targets"][0]["center"] = json!([1.0, 2.5, 1.3]);
        v["robots"][0]["start"] = json!([0.6, 0.6, 0]);
        v["robots"][0]["preload"] = json!(1);
        v["robots"][0]["bot"] =
            json!({"role": "Scorer", "speed_scale": 1, "reaction_ticks": 5, "steering_noise": 0});
    });
    let g = run(&s, 1000, 1);
    assert_eq!(g.snapshot().score, [3, 0], "{:?}", g.ledger);
}

#[test]
fn a_lift_stops_when_the_robot_on_it_meets_a_block_overhead() {
    let mut lift = plate(2.5, 0., [0., 0., 1.2], 300);
    lift.blocks[0].size = [1.4, 1.4, 0.01];
    let mut roof = lift.blocks[0].clone();
    roof.id = "roof".into();
    roof.slide = None;
    roof.center[2] = 1.0;
    lift.blocks.push(roof);
    lift.validate().unwrap();
    let mut g = Game::new(lift, 1, Some(0)).unwrap();
    while g.snapshot().robots[0].pose.pos[0] < 2.4 {
        assert!(g.tick < 300);
        g.step(Input {
            movement: Movement::Field,
            x: 0.6,
            ..Default::default()
        });
    }
    for _ in 0..600 {
        g.step(Input::default());
    }
    // 0.995 m under the roof less a 0.45 m robot.
    let z = height(&g);
    assert!((0.5..0.56).contains(&z), "{z}");
    // Once the robot drives off, the lift finishes its travel up to the roof and beyond.
    for _ in 0..400 {
        g.step(Input {
            movement: Movement::Field,
            x: 1.,
            ..Default::default()
        });
    }
    assert!((height(&g) - 1.2).abs() < 1e-3, "{}", height(&g));
}

#[test]
fn a_piece_the_human_player_feeds_back_starts_a_new_assist_count() {
    // B1 hands its preload to the human player, who feeds it back to B2.
    let s = range(|v| {
        v["piece"]["spawns"] = json!([]);
        v["piece"]["bounce"] = json!(0);
        v["targets"][0]["center"] = json!([8, 0.7, 3]);
        v["stations"] = json!([{"id": "slot", "side": 0, "kind": "Place", "center": [1.6, 2.5, 0.6],
            "tolerance": 0.5, "lift": 0, "points": 0, "phases": ["practice"], "transfer_to": "reserve"}]);
        v["sources"] = json!([{"id": "reserve", "side": 0, "stock": 0, "outlet": [6, 4, 0.3],
            "velocity": [0, 0, 0], "interval": 10, "phases": ["practice"], "open": true}]);
        v["robots"][0]["preload"] = json!(1);
        v["robots"][0]["arm"] = json!({"reach": 0.9, "height": 1, "lift": 0, "ticks": 50});
        let mut b2 = v["robots"][0].clone();
        b2["id"] = json!("B2");
        b2["start"] = json!([4.5, 4, 0]);
        b2["preload"] = json!(0);
        b2["arm"] = json!(null);
        b2["bot"] =
            json!({"role": "Scorer", "speed_scale": 1, "reaction_ticks": 5, "steering_noise": 0});
        v["robots"].as_array_mut().unwrap().push(b2);
        v["rules"] = json!([
            rule("any", "Pickup", json!("Always"), json!([{"Award": 1}])),
            rule(
                "pass",
                "Pickup",
                json!({"HandledByAtLeast": 2}),
                json!([{"Award": 7}])
            )
        ]);
    });
    s.validate().unwrap();
    let mut g = Game::new(s, 1, Some(0)).unwrap();
    for _ in 0..800 {
        g.step(Input {
            place: true,
            ..Default::default()
        });
    }
    assert!(fired(&g, "any") >= 1, "{:?}", g.ledger);
    assert_eq!(fired(&g, "pass"), 0, "{:?}", g.ledger);
}

#[test]
fn intervals_start_over_at_every_phase() {
    let s = range(|v| {
        v["phases"] = json!([
            {"id": "a", "ticks": 150, "control": "Drive", "active": "Both", "count_entries": false},
            {"id": "b", "ticks": 850, "control": "Drive", "active": "Both", "count_entries": false}]);
        let mut beat = rule(
            "beat",
            "Interval",
            json!({"Side": 0}),
            json!([{"Award": 1}]),
        );
        beat["every"] = json!(100);
        v["rules"] = json!([beat]);
    });
    let g = run(&s, 400, 1);
    let at: Vec<_> = (g.ledger.iter().filter(|e| e.delta > 0))
        .map(|e| e.tick)
        .collect();
    assert_eq!(at, [100, 250, 350]);
}

/// A robot standing still on a plate that slides sideways rides with it. Under the first rules
/// the drive holds the robot's speed against the field, so it brakes itself off the plate.
/// Engine rules 2 hold it against the surface under it. With and without a battery and motors.
#[test]
fn a_block_that_slides_sideways_carries_a_robot_under_engine_rules_2() {
    for power in [false, true] {
        let ride = |rules: Option<u32>| {
            // A 1.6 m plate flush with the floor under the robot, sent 2 m along y in 4 s.
            let mut s = plate(2.5, 0., [0., 2., 0.], 600);
            s.blocks[0].size = [1.6, 1.6, 0.01];
            s.blocks[0].slide.as_mut().unwrap().ticks = 400;
            s.engine_rules = rules;
            s.phases[0].ticks = 1200;
            if power {
                s.robots[0].power = Some(
                    serde_json::from_value(json!({
                        "battery": {"charge": "Fresh"},
                        "drive": {"motor": "kraken-x60", "count": 4, "ratio": 6.12,
                            "wheel_diameter": 0.1016}}))
                    .unwrap(),
                );
            }
            s.validate().unwrap();
            let mut g = Game::new(s, 1, Some(0)).unwrap();
            // Drive onto the plate and let go before it sets off at tick 600.
            while g.snapshot().robots[0].pose.pos[0] < 2.4 {
                assert!(g.tick < 580, "power {power}");
                g.step(Input {
                    movement: Movement::Field,
                    x: 0.6,
                    ..Default::default()
                });
            }
            while g.tick < 1100 {
                g.step(Input::default());
            }
            let snap = g.snapshot();
            // How far the robot ended from the middle of the plate, along its travel.
            (snap.blocks[0].position[1] - snap.robots[0].pose.pos[1]).abs()
        };
        let (first, second) = (ride(None), ride(Some(2)));
        assert!(
            first > 0.8,
            "power {power}: the first rules leave it behind by {first} m"
        );
        assert!(
            second < 0.1,
            "power {power}: rules 2 carry it within {second} m"
        );
    }
}
