//! Seasons that validate must also play: spots resting on the floor, low sockets, stations that
//! close mid-placement and fields barely wider than the robot.
use frc_sim::{model::*, sim::*};
use serde_json::{json, Value};

fn season(text: &str, edit: impl Fn(&mut Value)) -> Season {
    let mut v: Value = serde_json::from_str(text).unwrap();
    edit(&mut v);
    let s: Season = serde_json::from_value(v).unwrap();
    s.validate().unwrap();
    s
}
const RANGE: &str = include_str!("../seasons/range.json");
fn count(g: &Game, kind: &str) -> usize {
    g.ledger.iter().filter(|e| e.kind.starts_with(kind)).count()
}
fn play(s: Season, human: Option<usize>, input: Input, ticks: u32) -> Game {
    let mut g = Game::new(s, 1, human).unwrap();
    for _ in 0..ticks {
        g.step(input);
    }
    g
}

/// The range ball has a 0.09 m radius, so z 0.09 is "on the floor".
#[test]
fn a_return_point_on_the_floor_gives_the_piece_back() {
    for z in [0.09, 0.1] {
        let g = play(
            season(RANGE, |v| {
                v["targets"][0]["return_to"] = json!([9, 1, z]);
                v["targets"][0]["delay"] = json!(10);
                v["piece"]["spawns"] = json!([[7, 2.5, 1.5]]);
            }),
            None,
            Input::default(),
            600,
        );
        // A returned ball may roll back to the robot and score again.
        assert!(count(&g, "Entry") > 0 && count(&g, "Return") > 0, "z {z}");
    }
}

#[test]
fn a_feed_point_on_the_floor_feeds() {
    for z in [0.09, 0.1] {
        let g = play(
            season(RANGE, |v| {
                v["sources"] = json!([{"id": "hp", "side": 0, "stock": 1, "outlet": [8, 4, z],
                    "velocity": [0, 0, 0], "interval": 20, "phases": ["practice"], "open": true}]);
            }),
            None,
            Input::default(),
            100,
        );
        assert_eq!(count(&g, "Feed"), 1, "z {z}");
    }
}

#[test]
fn a_piece_comes_off_a_socket_near_the_floor() {
    for z in [0.42, 0.08] {
        let s = season(include_str!("../seasons/stack.json"), |v| {
            v["stations"].as_array_mut().unwrap().truncate(1);
            v["stations"][0]["center"][2] = json!(z);
            v["robots"][0]["preload"] = json!(1);
        });
        let mut g = Game::new(s, 1, Some(0)).unwrap();
        g.practice(None).unwrap();
        for _ in 0..60 {
            g.step(Input {
                place: true,
                ..Default::default()
            });
        }
        for _ in 0..200 {
            g.step(Input {
                y: -1.,
                movement: Movement::Robot,
                ..Default::default()
            });
        }
        g.dislodge(0).unwrap_or_else(|e| panic!("z {z}: {e}"));
    }
}

#[test]
fn a_station_that_closes_mid_placement_takes_nothing() {
    for (closes, placed) in [(100, 0), (400, 1)] {
        let s = season(include_str!("../seasons/slots.json"), |v| {
            let r = &mut v["robots"][0];
            r["preload"] = json!(1);
            r["start"] = json!([3.9, 2, 0]);
            r["arm"]["ticks"] = json!(200);
            v["rules"] = json!([{"id": "c", "source": "Shelf 1", "on": "PhaseStart", "when": {"Side": 0},
                "effects": [{"Transition": {"after": closes, "change":
                    {"Station": {"id": "shelf", "enabled": false}}}}]}]);
        });
        let place = Input {
            place: true,
            ..Default::default()
        };
        let g = play(s, Some(0), place, 900);
        assert_eq!(count(&g, "Place shelf"), placed, "closes at {closes}");
    }
}

/// A 1.4 m robot turning on a 2 m field has no room to stage beside both walls.
#[test]
fn a_bot_on_a_narrow_field_does_not_panic() {
    let s = season(RANGE, |v| {
        v["field"] = json!([10, 2]);
        v["blocks"] = json!([]);
        v["targets"][0]["center"] = json!([7, 1, 1]);
        v["piece"]["spawns"] = json!([[9.5, 1, 0.091]]);
        let r = &mut v["robots"][0];
        r["start"] = json!([1, 1, 0]);
        r["profile"]["size"] = json!([1.4, 1.4, 0.45]);
        r["bot"] = json!({"role": "Scorer", "speed_scale": 1.0, "reaction_ticks": 5, "steering_noise": 0.0});
        r["driver"] = json!({"risk": 0.5});
    });
    assert_eq!(play(s, None, Input::default(), 1000).tick, 1000);
}

/// A robot part way up a staggered ladder when time runs out scores the rung it holds, at every
/// tick from its first full pull to the top. Rungs and robot are the Rapid React probe's.
#[test]
fn time_running_out_on_a_ladder_scores_the_rung_held() {
    let probe: Value =
        serde_json::from_str(include_str!("fixtures/stress/rapid-react-probe.json")).unwrap();
    let mut last = 0;
    for ticks in (175..=640).step_by(15) {
        let s = season(RANGE, |v| {
            v["robots"][0] = probe["robots"][1].clone();
            let robot = v["robots"][0].as_object_mut().unwrap();
            for key in ["bot", "allowed_pieces", "preload_type"] {
                robot.remove(key);
            }
            robot["preload"] = json!(0);
            robot["start"] = json!([1.0, 2.5, 0.]);
            let phase = |id: &str, ticks: u32, control: &str| {
                json!({"id": id, "ticks": ticks, "control": control, "active": "Both",
                    "count_entries": false})
            };
            v["phases"] = json!([
                phase("endgame", ticks, "Drive"),
                phase("settle", 300, "Coast")
            ]);
            let mut rungs = probe["stations"].as_array().unwrap().clone();
            rungs.retain(|r| r["side"] == 0);
            for r in &mut rungs {
                r["center"][1] = json!(2.5);
            }
            v["stations"] = rungs.into();
            v["blocks"] = json!([]);
            v["targets"][0]["center"] = json!([9., 4.4, 3.]);
        });
        let mut g = Game::new(s, 1, Some(0)).unwrap();
        while !g.done() {
            g.step(Input {
                climb: true,
                ..Default::default()
            });
        }
        let score = g.snapshot().score[0];
        assert!(
            score >= 10 && score >= last,
            "time up at tick {ticks}: {score} after {last}"
        );
        last = score;
    }
    assert_eq!(last, 15, "the full climb");
}
