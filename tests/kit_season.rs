//! A game made from the kit text alone (kit/AGENT_PROMPT.md, kit/MECHANICS.md and the schema), as
//! a coding agent would on kickoff day: SYNTHETIC "Crate Yard", two piece types (a ball that is
//! shot and a foam crate that is placed), a parking pad, an autonomous centre line foul and a
//! protected zone. tests/fixtures/kit/crate-yard.json is the final draft. Every mistake made on
//! the way is replayed here and must be named by the advice list with what to add.
use frc_sim::advice::{self, Advice, Played};
use frc_sim::model::Season;
use frc_sim::sim::{Game, Input};
use serde_json::{json, Value};

fn yard() -> Value {
    serde_json::from_str(include_str!("fixtures/kit/crate-yard.json")).unwrap()
}
fn season(v: &Value) -> Season {
    serde_json::from_value(v.clone()).unwrap()
}
fn play(s: &Season, seed: u32) -> Game {
    let mut g = Game::new(s.clone(), seed, None).unwrap();
    while !g.done() {
        g.step(Input::default());
        assert!(g.conserved());
    }
    g
}
fn after(s: &Season, seeds: std::ops::RangeInclusive<u32>) -> (Vec<Game>, Vec<Advice>) {
    let games: Vec<Game> = seeds.map(|seed| play(s, seed)).collect();
    let played: Vec<Played> = (games.iter())
        .map(|g| Played { ledger: &g.ledger })
        .collect();
    let found = advice::matches(s, &played);
    (games, found)
}
fn codes(a: &[Advice]) -> Vec<&'static str> {
    a.iter().map(|a| a.code).collect()
}
/// Ticks of the last pickup, release or placement of each robot.
fn last_action(g: &Game) -> Vec<u32> {
    (0..g.season.robots.len())
        .map(|i| {
            (g.ledger.iter())
                .filter(|e| {
                    e.robot == Some(i)
                        && ["Pickup", "Release", "Place"]
                            .contains(&e.kind.split(' ').next().unwrap_or(""))
                })
                .map(|e| e.tick)
                .max()
                .unwrap_or(0)
        })
        .collect()
}

#[test]
fn the_final_draft_validates_with_no_advice_and_every_robot_plays_to_the_end() {
    let s = season(&yard());
    s.validate().unwrap();
    assert_eq!(advice::season(&s), vec![], "advice from the data");
    let (games, found) = after(&s, 1..=3);
    assert_eq!(found, vec![], "advice from the matches");
    let duration = s.duration();
    for g in &games {
        let snap = g.snapshot();
        assert!(snap.fault.is_none());
        // Everybody still works in the last third, both pieces score, the pads fill.
        assert!(
            last_action(g).iter().all(|&t| t > duration - duration / 3),
            "{:?}",
            last_action(g)
        );
        let count = |prefix: &str| {
            g.ledger
                .iter()
                .filter(|e| e.kind.starts_with(prefix))
                .count()
        };
        assert!(
            count("Entry goal_") > 100 && count("Place dock_") == 6,
            "{}",
            count("Place dock_")
        );
        assert_eq!(
            count("Rule parked_"),
            12,
            "an award and a counter for each of six robots"
        );
        assert_eq!(
            count("Rule cross_") + count("Rule dockzone_"),
            0,
            "no bot fouls"
        );
        // Point-symmetric field and robots: neither alliance runs away with it.
        let [a, b] = snap.score;
        assert!((a - b).abs() * 4 < a + b, "{a} {b}");
    }
    // Same seed, same match.
    let again = play(&s, 1);
    assert_eq!(
        serde_json::to_string(&again.ledger).unwrap(),
        serde_json::to_string(&games[0].ledger).unwrap()
    );
}

/// Each mistake of the drafts before the final one, put back one at a time.
#[test]
fn every_mistake_made_on_the_way_is_named_with_what_to_add() {
    let good = yard();
    let with = |edit: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        edit(&mut v);
        v
    };
    let has = |v: &Value, code: &str, needle: &str| {
        let s = season(v);
        s.validate().unwrap();
        let found = advice::season(&s);
        assert!(
            found
                .iter()
                .any(|a| a.code == code && a.text.contains(needle)),
            "{code} with {needle:?}: {found:?}"
        );
    };
    // 1. The 2026 mistake: a centre line foul bots were never told about.
    let v = with(&|v| {
        let all = v["bot_avoid"].as_array().unwrap().clone();
        v["bot_avoid"] = all
            .into_iter()
            .filter(|a| a["rule"] != "cross_blue")
            .collect();
    });
    has(
        &v,
        "A_AVOID",
        r#"{"rule":"cross_blue","side":0,"phases":["auto"]}"#,
    );
    // ... and written the way 2026 wrote it, as "not on my own half".
    let v = with(&|v| {
        v["bot_avoid"] = json!([]);
        for r in v["rules"].as_array_mut().unwrap() {
            if r["id"] == "cross_blue" {
                r["when"] = json!({"All":[{"Side":0},{"Phase":"auto"},
                    {"Not":{"Overlaps":{"min":[0,0,0],"max":[8.4,8,2]}}}]});
            }
        }
    });
    has(&v, "A_AVOID", "Add a positive Overlaps or Inside box");
    // 2. Robots that never took the second piece: allowed_pieces left out.
    let v = with(&|v| {
        for r in v["robots"].as_array_mut().unwrap() {
            r.as_object_mut().unwrap().remove("allowed_pieces");
        }
    });
    has(&v, "A_PIECE", "accepts piece crate");
    let (_, found) = after(&season(&v), 1..=1);
    assert!(codes(&found).contains(&"D_UNUSED"), "{found:?}");
    // 3. Dock bays set back farther than the arm reaches.
    let v = with(&|v| {
        for r in v["robots"].as_array_mut().unwrap() {
            r["arm"]["reach"] = json!(0.7);
        }
    });
    has(&v, "A_REACH", "arm.reach of at least 0.82 m");
    // 4. The first bot rules: hoppers fill with crates that have no bay left.
    let v = with(&|v| {
        v.as_object_mut().unwrap().remove("engine_rules");
    });
    has(&v, "A_ENGINE_RULES", "\"engine_rules\": 2");
    let first = play(&season(&v), 1);
    let duration = first.season.duration();
    assert!(
        last_action(&first).iter().all(|&t| t < duration / 3),
        "under the first rules every robot stops early: {:?}",
        last_action(&first)
    );
    // 5. Labels, colors, limits and starting zones left out.
    let v = with(&|v| {
        let o = v.as_object_mut().unwrap();
        o.remove("robot_limits");
        o.remove("start_zones");
        v["targets"][0].as_object_mut().unwrap().remove("label");
        v["piece"].as_object_mut().unwrap().remove("color");
    });
    for (code, needle) in [
        ("A_LIMITS", "robot_limits"),
        ("A_START", "start_zones"),
        ("A_LABEL", "goal_blue"),
        ("A_COLOR", "ball"),
    ] {
        has(&v, code, needle);
    }
    // 6. A shooter outlet too low for the crate: the error says which number and why.
    let v = with(&|v| v["robots"][0]["profile"]["outlet"] = json!([0.2, 0, 0.45]));
    let e = season(&v).validate().unwrap_err().to_string();
    assert!(
        e.starts_with("E_PROFILE /robots/0 (B1)") && e.contains("outlet z 0.45 is under 0.510"),
        "{e}"
    );
}

/// Engine rules 2 on a game whose pieces always have a goal: the deeper floor moves the
/// arithmetic, so matches are not the same to the byte, but the game plays the same way.
#[test]
fn engine_rules_2_do_not_change_how_a_game_with_open_goals_plays() {
    let arena: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    let mut second = arena.clone();
    second.engine_rules = Some(2);
    second.validate().unwrap();
    // Over 48 seeds on Linux the totals are 0.5 % apart. A single match differs by 49 points of
    // 1038, so three matches missed 5 % by chance in 7 of 100 draws; sixteen in fewer than 1 of 1000.
    let total = |s: &Season| -> i32 {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..4u32)
                .map(|k| {
                    scope.spawn(move || {
                        let one = |n| {
                            let g = play(s, 4 * k + n);
                            assert!(g.snapshot().fault.is_none());
                            g.snapshot().score.iter().sum::<i32>()
                        };
                        (1..=4).map(one).sum::<i32>()
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).sum()
        })
    };
    let (a, b) = (total(&arena), total(&second));
    assert!(
        (a - b).abs() * 20 < a,
        "within 5 % over sixteen matches: {a} and {b}"
    );
    let mut bad = arena;
    bad.engine_rules = Some(3);
    assert!(bad
        .validate()
        .unwrap_err()
        .to_string()
        .starts_with("E_RULES /engine_rules"));
}

/// Seed 6: two blue robots stood parked in a row and the third came to rest behind them, since
/// the planning grid knows no robots, and pushed against a teammate to the end. Under engine
/// rules 2 a bot that stands still short of its spot backs out once and goes round.
#[test]
fn a_bot_behind_parked_teammates_goes_round_them_to_its_spot() {
    let s = season(&yard());
    let g = play(&s, 6);
    let parked = |side: usize| {
        (g.ledger.iter())
            .filter(|e| e.side == side && e.kind.ends_with("Award(4)"))
            .filter(|e| e.kind.contains("parked_"))
            .count()
    };
    assert_eq!([parked(0), parked(1)], [3, 3]);
}

/// Seed 26: a crate no dock had room for came to lie on the red goal's return outlet. Nobody
/// took it, the goal held back every ball that went in, and both alliances ran dry at about
/// 170 points. Under engine rules 2 a bot takes such a piece out of the way and sets it down
/// clear of outlets, stations and parking spots.
#[test]
fn a_piece_with_nowhere_to_score_is_taken_off_an_outlet_and_never_set_down_on_one() {
    let s = season(&yard());
    let widest = s.pieces().map(|p| p.extent()).fold(0., f32::max);
    let keep: Vec<[f32; 2]> = (s.targets.iter())
        .filter_map(|t| t.return_to)
        .chain(s.sources.iter().flatten().map(|f| f.outlet))
        .map(|v| [v[0], v[1]])
        .collect();
    for seed in [22, 26] {
        let mut g = Game::new(s.clone(), seed, None).unwrap();
        let mut seen = 0;
        while !g.done() {
            g.step(Input::default());
            for e in &g.ledger[seen..] {
                if e.kind != "Put down" {
                    continue;
                }
                let id = e.piece.unwrap();
                let at = g.snapshot().pieces[id].unwrap();
                let kind = g.snapshot().piece_types.map_or(0, |t| t[id]);
                let room = 2. * s.piece_at(kind).extent() + widest + 0.1;
                for k in &keep {
                    let gap = (k[0] - at[0]).hypot(k[1] - at[1]);
                    assert!(gap >= room, "seed {seed}: set down {gap} m from an outlet");
                }
            }
            seen = g.ledger.len();
        }
        let snap = g.snapshot();
        assert!(
            snap.score.iter().all(|p| *p > 350) && snap.queued < 10,
            "seed {seed}: {:?} with {} pieces held back by a goal",
            snap.score,
            snap.queued
        );
    }
}

/// Seeds 253 and 329: a red bot stood inside the parking zone, short of its own spot, backed
/// out to go round a teammate and did not get back in before the end. A bot that already earns
/// what the end of the phase gives a robot stays where it is.
#[test]
fn a_bot_that_already_counts_as_parked_does_not_back_out_of_the_zone() {
    let s = season(&yard());
    for seed in [253, 329] {
        let g = play(&s, seed);
        let parked = (g.ledger.iter())
            .filter(|e| e.kind.contains("parked_") && e.kind.ends_with("Award(4)"))
            .count();
        assert_eq!(parked, 6, "seed {seed}");
    }
}

/// The same when the parking rule is judged in the phase after the endgame, in which the
/// robots only coast, as games that wait for everything to come to rest do. Seeds 253 and 159
/// each lost an award: the bot was only held where the rule of the running phase applied.
#[test]
fn a_bot_parked_for_a_rule_of_the_next_phase_does_not_back_out_either() {
    let mut v = yard();
    for rule in v["rules"].as_array_mut().unwrap() {
        if rule["id"].as_str().unwrap().starts_with("parked_") {
            let text = rule["when"]
                .to_string()
                .replace("\"endgame\"", "\"settle\"");
            rule["when"] = serde_json::from_str(&text).unwrap();
        }
    }
    let s = season(&v);
    s.validate().unwrap();
    for seed in [253, 159] {
        let g = play(&s, seed);
        let parked = (g.ledger.iter())
            .filter(|e| e.kind.contains("parked_") && e.kind.ends_with("Award(4)"))
            .count();
        assert_eq!(parked, 6, "seed {seed}");
    }
}
