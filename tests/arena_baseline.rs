//! Legacy anchor for seasons/arena.json, a SYNTHETIC six-robot test game (not an FRC season).
//! The season uses only fields that existed before the fidelity extension, so its ledgers
//! must not move when opt-in fidelity fields are added to the engine.
//! See docs/fidelity/arena-season.md.
use frc_sim::{model::*, package::hash, sim::*};
use serde_json::Value;
use std::collections::BTreeMap;

const ARENA: &str = include_str!("../seasons/arena.json");

/// (seed, ledger hash, final score, ledger length).
///
/// Provenance: recorded on 2026-12-19 with this engine by running
/// `frc-sim smoke --definition seasons/arena.json --seed N` (fields `ledger`, `score` and
/// `events`) on macOS 27.0.1 arm64, rustc 1.99.1. seasons/arena.json had SHA-256
/// ec4cbfe276abde05dcbcd8e7a88fb1d23000554a307956eb1a837879ef8374ec at the time.
///
/// They replace the pins taken from the pre-extension 812fab1 binary on linux x86_64. The
/// owner chose to re-record them when two bot corrections moved every bot's routes: the
/// navigation grid is centred on the field, and a climber stands where its chassis fits
/// (STATUS.md, December 19). The old values could not be checked: 812fab1 itself gives other
/// ledgers in an emulated x86_64 container with rustc 1.99.
///
/// Re-recorded the same day with the owner's approval when bots began pacing the match by
/// default (fill the hopper before shooting; `driver.pacing: false` turns it off).
/// Re-recorded again the same day with the owner's approval for bot sweeping (piles before lone
/// pieces), the lane-aware refill budget and stealing while the alliance cannot score.
///
/// Re-recorded on 2026-12-21 with the owner's approval on macOS 27.3.1 arm64, rustc 1.99.1, at
/// commit 29784ae, after the thin-wall, narrow-gap and jam fixes for bots (STATUS.md). Each
/// seed gave the same ledger twice. seasons/arena.json is unchanged.
///
/// Re-recorded again with the owner's approval on the same machine and toolchain, at commit
/// c8280c2, after bots without a driver profile took the mirrored dodge rule (STATUS.md).
/// The previous pins still passed on main at f01182d, just before that change. Each seed gave
/// the same ledger twice.
///
/// Do not re-pin to make an engine change pass. A mismatch means a season without fidelity
/// fields no longer replays as recorded: fix the engine, or have the owner accept the change.
const PINS: [(u32, &str, [i32; 2], usize); 5] = [
    (
        1,
        "369e31ee0b870a85c37e370cd3a52ad3694ca31bc432fe742e129b5e2edf8867",
        [512, 490],
        2141,
    ),
    (
        2,
        "6a9e34f78490c558a392529afdf0c77a9dfac89af70ed5a87003548ec57e6a92",
        [477, 526],
        2159,
    ),
    (
        3,
        "6f6859072239e50097b2ad4ce664d5bda15aa51403f777f0a4abcca9dbf45435",
        [501, 539],
        2254,
    ),
    (
        42,
        "9980ee01d7a62aa09c367e02798d5ba35146e32d5800718c511ab75d55beb160",
        [532, 550],
        2337,
    ),
    (
        43,
        "3f1032c96103bf26eb7146366882ff3450da06142672f63be3071d6ce2d18af1",
        [516, 528],
        2227,
    ),
];

/// SHA-256 of seasons/arena.json when the pins were recorded.
const ARENA_SHA256: &str = "ec4cbfe276abde05dcbcd8e7a88fb1d23000554a307956eb1a837879ef8374ec";

/// Keys added by the fidelity extension (docs/FIDELITY_SPEC.md section 2).
const EXTENSION_KEYS: [&str; 8] = [
    "drivetrain",
    "reliability",
    "driver",
    "calibration",
    "surface_grip",
    "angular_damping",
    "linear_damping",
    "spinup_ticks",
];

fn arena() -> Season {
    serde_json::from_str(ARENA).unwrap()
}

/// Per-robot observations taken from poses while a match runs.
#[derive(Default, Clone)]
struct Watch {
    travel: f32,
    last: [f32; 2],
    anchor: [f32; 2],
    since: u32,
    held: usize,
    /// Longest stretch within 0.5 m with no inventory change while the bot was expected to
    /// act: (ticks, end tick, controller mode at the end).
    idle: (u32, u32, String),
    defend_ticks: u32,
    defend_gap: f32,
}

/// Runs one bot-only match to the end, checking piece conservation every 50 ticks.
/// `observe` also samples every pose each tick, which the pin test does not need.
fn play(seed: u32, observe: bool) -> (Game, Vec<Watch>) {
    let season = arena();
    let sides: Vec<usize> = season.robots.iter().map(|r| r.side).collect();
    let mut g = Game::new(season, seed, None).unwrap();
    let mut watch = vec![Watch::default(); sides.len()];
    while !g.done() {
        g.step(Input::default());
        if g.tick.is_multiple_of(50) {
            assert!(g.conserved(), "seed {seed} lost a piece at tick {}", g.tick);
        }
        if !observe {
            continue;
        }
        let snap = g.snapshot();
        for (i, r) in snap.robots.iter().enumerate() {
            let p = [r.pose.pos[0], r.pose.pos[1]];
            let w = &mut watch[i];
            if g.tick > 1 {
                w.travel += (p[0] - w.last[0]).hypot(p[1] - w.last[1]);
            }
            w.last = p;
            if r.controller == "Defend" {
                w.defend_ticks += 1;
                w.defend_gap += snap
                    .robots
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| sides[*j] != sides[i])
                    .map(|(_, o)| (o.pose.pos[0] - p[0]).hypot(o.pose.pos[1] - p[1]))
                    .fold(f32::INFINITY, f32::min);
            }
            // Waiting for a goal to open, shadowing, hanging and working a station are not idling.
            let excused = matches!(r.controller.as_str(), "Stage" | "Defend" | "Disabled")
                || r.station.is_some();
            let changed = w.held != r.inventory.len();
            w.held = r.inventory.len();
            if excused || changed || (p[0] - w.anchor[0]).hypot(p[1] - w.anchor[1]) > 0.5 {
                w.anchor = p;
                w.since = g.tick;
            } else if g.tick - w.since > w.idle.0 {
                w.idle = (g.tick - w.since, g.tick, r.controller.clone());
            }
        }
    }
    let end = g.snapshot();
    assert!(g.conserved(), "seed {seed} final conservation");
    assert!(end.fault.is_none(), "seed {seed} fault {:?}", end.fault);
    assert_eq!(end.tick, g.season.duration(), "seed {seed} incomplete");
    (g, watch)
}

fn ledger_hash(g: &Game) -> String {
    hash(&serde_json::to_vec(&g.ledger).unwrap())
}

fn keys(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                out.push(k.clone());
                keys(child, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|child| keys(child, out)),
        _ => {}
    }
}

#[test]
fn arena_is_a_labeled_synthetic_legacy_season_driven_only_by_bots() {
    let s = arena();
    s.validate().unwrap();
    assert_eq!(s.id, "synthetic-arena");
    let label = format!("{} {}", s.manual, s.variant).to_lowercase();
    assert!(label.contains("synthetic") && label.contains("not an frc season"));
    // Neither the file nor its round trip through the current model carries an extension key.
    for doc in [
        serde_json::from_str::<Value>(ARENA).unwrap(),
        serde_json::to_value(&s).unwrap(),
    ] {
        let mut found = vec![];
        keys(&doc, &mut found);
        for key in EXTENSION_KEYS {
            assert!(!found.iter().any(|k| k == key), "arena uses {key}");
        }
    }
    assert_eq!(s.robots.len(), 6);
    for side in 0..2 {
        assert_eq!(s.robots.iter().filter(|r| r.side == side).count(), 3);
    }
    for r in &s.robots {
        assert!(r.bot.is_some(), "{} has no bot policy", r.id);
        assert!(r.route.is_empty(), "{} has an authored route", r.id);
    }
    let roles: Vec<Role> = s
        .robots
        .iter()
        .map(|r| r.bot.as_ref().unwrap().role)
        .collect();
    assert!(roles.contains(&Role::Defender) && roles.contains(&Role::Hybrid));
    let drives: Vec<Drive> = s.robots.iter().map(|r| r.profile.drive).collect();
    assert!(drives.contains(&Drive::Swerve) && drives.contains(&Drive::Differential));
    // 15 s auto, 105 s teleop, 30 s endgame, then a 3 s coast for the hang assessment.
    let ticks: BTreeMap<&str, u32> = s.phases.iter().map(|p| (p.id.as_str(), p.ticks)).collect();
    assert_eq!(ticks["auto"], 1500);
    assert_eq!(ticks["endgame"], 3000);
    assert_eq!(s.duration(), 15300);
    assert_eq!(s.duration() - ticks["settle"], 15000);
    let total: usize = s.piece.spawns.len()
        + s.robots.iter().map(|r| r.preload).sum::<usize>()
        + s.sources.iter().flatten().map(|g| g.stock).sum::<usize>();
    assert_eq!(total, 134);
}

fn raw() -> Value {
    serde_json::from_str(ARENA).unwrap()
}

fn list<'a>(v: &'a Value, key: &str) -> &'a Vec<Value> {
    v[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} is not a list"))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

/// True when `b` is `a` turned half a turn about the field center (16.5 x 8 m): positions map
/// to (16.5 - x, 8 - y, z), directions to (-x, -y, z).
fn turned(a: &Value, b: &Value, position: bool) -> bool {
    let (ox, oy) = if position { (16.5, 8.0) } else { (0., 0.) };
    (num(&a[0]) + num(&b[0]) - ox).abs() < 1e-6
        && (num(&a[1]) + num(&b[1]) - oy).abs() < 1e-6
        && a.get(2).map(num) == b.get(2).map(num)
}

/// The requirements a comparison between robot concepts leans on, read from the file itself
/// so they do not depend on how the engine models them.
#[test]
fn arena_declares_the_scoring_elements_an_experiment_needs() {
    let s = raw();
    for doc in ["manual", "variant"] {
        let text = s[doc].as_str().unwrap().to_lowercase();
        assert!(text.contains("synthetic"), "{doc} is not labeled synthetic");
    }
    assert!(!list(&s, "coverage").is_empty());
    assert!(
        s.get("evidence").is_none(),
        "a synthetic game has no manual"
    );
    assert_eq!(s["field"], serde_json::json!([16.5, 8.0]));

    // Match-shaped phases: auto, 105 s of Drive teleop, a 30 s Drive endgame, a Coast tail.
    let phases = list(&s, "phases");
    assert_eq!(phases[0]["control"], "Auto");
    let drive: u64 = phases
        .iter()
        .filter(|p| p["control"] == "Drive")
        .map(|p| p["ticks"].as_u64().unwrap())
        .sum();
    assert_eq!(drive, 10500 + 3000);
    assert_eq!(phases[phases.len() - 1]["control"], "Coast");

    let robots = list(&s, "robots");
    let stations = list(&s, "stations");
    let rules = list(&s, "rules");
    let side_of = |v: &Value| v["side"].as_u64().unwrap();
    for side in 0..2u64 {
        // One shot target that hands its pieces back, and one timed source.
        let targets: Vec<&Value> = list(&s, "targets")
            .iter()
            .filter(|t| side_of(t) == side)
            .collect();
        assert_eq!(targets.len(), 1);
        assert!(!list(targets[0], "outlets").is_empty());
        let sources: Vec<&Value> = list(&s, "sources")
            .iter()
            .filter(|g| side_of(g) == side)
            .collect();
        assert_eq!(sources.len(), 1);
        assert!(sources[0]["stock"].as_u64().unwrap() > 0);

        // A placement group, and a climb that only opens in the endgame.
        let mine = |kind: &str| -> Vec<&Value> {
            stations
                .iter()
                .filter(|st| side_of(st) == side && st["kind"] == kind)
                .collect()
        };
        assert!(mine("Place").iter().any(|st| st["group"] == "shelf"));
        let climbs = mine("Climb");
        assert!(!climbs.is_empty());
        for c in climbs {
            assert_eq!(c["phases"], serde_json::json!(["endgame"]));
        }

        // Three archetypes: a three-lane batch shooter, a single-lane shooter, an arm robot
        // that places and climbs and cannot shoot.
        let team: Vec<&Value> = robots.iter().filter(|r| side_of(r) == side).collect();
        let lanes = |r: &Value| r["profile"].get("lanes").and_then(Value::as_u64);
        let hopper = team.iter().find(|r| lanes(r) == Some(3)).unwrap();
        assert!(hopper["profile"]["pickup_batch"].as_u64().unwrap() > 1);
        assert_eq!(hopper["equipment"]["shooter"], true);
        let sprinter = team
            .iter()
            .find(|r| r["equipment"]["shooter"] == true && lanes(r).is_none())
            .unwrap();
        assert!(num(&sprinter["profile"]["speed"]) > num(&hopper["profile"]["speed"]));
        assert!(sprinter["profile"]["capacity"].as_u64() < hopper["profile"]["capacity"].as_u64());
        let lifter = team.iter().find(|r| r.get("arm").is_some()).unwrap();
        assert_eq!(lifter["equipment"]["shooter"], false);
        assert_eq!(lifter["equipment"]["place"], true);
        assert_eq!(lifter["equipment"]["climb"], true);

        // The opposing alliance is fouled for entering this side's keep, and its bots are
        // told to stay out of exactly that rule's zone.
        let keep = rules
            .iter()
            .find(|r| {
                r["on"] == "RobotEnter"
                    && r["when"]["All"][0]["Side"] == 1 - side
                    && r["effects"][0].get("OpponentAward").is_some()
            })
            .expect("no RobotEnter foul protects this side");
        assert!(keep["when"]["All"][1]["Overlaps"]["min"].is_array());
        assert!(list(&s, "bot_avoid").iter().any(|a| a["rule"] == keep["id"]
            && a["side"] == 1 - side
            && a.get("phases").is_none()));
    }

    // Ranking points: at least one tied to a counted threshold, so they vary between matches.
    let ranked = |r: &&Value| {
        r["on"] == "Finish" && list(r, "effects").iter().any(|e| e.get("Rank").is_some())
    };
    assert!(rules.iter().filter(ranked).any(|r| {
        let when = r["when"].to_string();
        when.contains("CounterAtLeast") || when.contains("EntriesAtLeast")
    }));
    // Every counter a ranking rule reads is written by some rule.
    let text = s["rules"].to_string();
    for key in ["auto_goals", "shelved", "hung"] {
        assert!(text.contains(&format!("{{\"Add\":{{\"key\":\"{key}\"")));
        assert!(text.contains(&format!("{{\"CounterAtLeast\":{{\"key\":\"{key}\"")));
    }
}

/// The notes call the field point-symmetric and the two alliances' hardware equal apart from
/// bot role and the lifters' arm lift. An asymmetric field would bias every comparison.
#[test]
fn arena_field_and_hardware_are_point_symmetric() {
    let s = raw();
    let red = |id: &Value| id.as_str().unwrap().replace("blue", "red");
    let find = |key: &str, id: &str| -> Value {
        list(&s, key)
            .iter()
            .find(|v| v["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {key}"))
            .clone()
    };
    let mut pairs = 0;
    for key in ["blocks", "targets", "sources", "stations"] {
        assert_eq!(list(&s, key).len() % 2, 0, "{key} is not paired");
        for a in list(&s, key).iter().filter(|v| red(&v["id"]) != v["id"]) {
            let b = find(key, &red(&a["id"]));
            let at = if key == "sources" { "outlet" } else { "center" };
            assert!(turned(&a[at], &b[at], true), "{} position", a["id"]);
            assert_eq!(a["side"].as_u64().map(|x| 1 - x), b["side"].as_u64());
            for same in [
                "size",
                "radius",
                "points",
                "phase_points",
                "stock",
                "interval",
                "phases",
                "tolerance",
                "lift",
                "kind",
                "group",
                "assessment",
                "delay",
                "sensor_ticks",
                "grace_ticks",
                "pitch",
            ] {
                assert_eq!(a.get(same), b.get(same), "{} {same}", a["id"]);
            }
            if key == "sources" {
                assert!(turned(&a["velocity"], &b["velocity"], false));
            }
            if key == "targets" {
                let (ao, bo) = (list(a, "outlets"), list(&b, "outlets"));
                assert_eq!(ao.len(), bo.len());
                for o in ao {
                    assert!(
                        bo.iter()
                            .any(|p| turned(&o["position"], &p["position"], true)
                                && turned(&o["velocity"], &p["velocity"], false)),
                        "{} outlet",
                        a["id"]
                    );
                }
                for (x, y) in list(a, "approach").iter().zip(list(&b, "approach")) {
                    assert!((num(y) - num(x) - std::f64::consts::PI).abs() < 1e-4);
                }
            }
            pairs += 1;
        }
    }
    // 4 blocks, 1 goal, 1 chute, 6 shelf seats, 1 recycler and 2 rungs per alliance.
    assert_eq!(pairs, 15);

    let spawns = list(&s["piece"], "spawns");
    assert!(spawns.len() < 1024);
    for a in spawns {
        assert!(spawns.iter().any(|b| turned(a, b, true)), "spawn {a}");
    }
    let zone = |id: &str| find("rules", id)["when"]["All"][1]["Overlaps"].clone();
    let (za, zb) = (zone("keep_blue"), zone("keep_red"));
    for axis in 0..2 {
        let size = [16.5, 8.0][axis];
        assert!((num(&za["min"][axis]) + num(&zb["max"][axis]) - size).abs() < 1e-6);
        assert!((num(&za["max"][axis]) + num(&zb["min"][axis]) - size).abs() < 1e-6);
    }
    assert_eq!(
        (&za["min"][2], &za["max"][2]),
        (&zb["min"][2], &zb["max"][2])
    );

    let robots = list(&s, "robots");
    for (a, b) in [(0, 3), (1, 4), (2, 5)] {
        let (a, b) = (&robots[a], &robots[b]);
        // start is x, y, yaw.
        assert!((num(&a["start"][0]) + num(&b["start"][0]) - 16.5).abs() < 1e-6);
        assert!((num(&a["start"][1]) + num(&b["start"][1]) - 8.0).abs() < 1e-6);
        assert!((num(&b["start"][2]) - num(&a["start"][2]) - std::f64::consts::PI).abs() < 1e-4);
        for same in ["profile", "equipment", "preload"] {
            assert_eq!(a[same], b[same], "{} and {} {same}", a["id"], b["id"]);
        }
    }
    // The documented exceptions, and nothing else in the arm.
    let (mut blue_arm, red_arm) = (robots[2]["arm"].clone(), robots[5]["arm"].clone());
    assert_eq!((num(&blue_arm["lift"]), num(&red_arm["lift"])), (0.3, 0.7));
    blue_arm["lift"] = red_arm["lift"].clone();
    assert_eq!(blue_arm, red_arm);
}

// The engine calls the platform's libm outside Rapier and PRD.md does not promise bitwise
// equality across platforms, so the recorded hashes are only compared where they were recorded.
// Elsewhere this test is reported as ignored, never as passed; run it with `-- --ignored` to
// try it. `arena_replays_identically_and_seeds_differ` runs everywhere.
#[test]
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    ignore = "pins were recorded on macOS arm64"
)]
fn arena_ledgers_match_the_recorded_engine() {
    // Tells a season edit apart from engine drift: the pins belong to exactly this file.
    assert_eq!(
        hash(ARENA.as_bytes()),
        ARENA_SHA256,
        "seasons/arena.json changed: record new pins before changing the engine"
    );
    for (seed, ledger, score, events) in PINS {
        let (g, _) = play(seed, false);
        assert_eq!(g.snapshot().score, score, "seed {seed} score moved");
        assert_eq!(g.ledger.len(), events, "seed {seed} event count moved");
        assert_eq!(ledger_hash(&g), ledger, "seed {seed} ledger moved");
    }
}

#[test]
fn arena_replays_identically_and_seeds_differ() {
    let (first, _) = play(7, false);
    let (again, _) = play(7, false);
    assert_eq!(ledger_hash(&first), ledger_hash(&again));
    assert_eq!(first.snapshot().score, again.snapshot().score);
    let (other, _) = play(8, false);
    assert_ne!(ledger_hash(&first), ledger_hash(&other));
    for g in [&first, &other] {
        let score = g.snapshot().score;
        assert!(score[0] > 0 && score[1] > 0, "{score:?}");
    }
}

/// Experiment-bed health for seeds 1 to 10. Prints one block per match and fails if a robot
/// stops contributing. Takes about half a minute, so it is opt-in:
/// `cargo test --release --locked -p frc-sim --test arena_baseline -- --ignored --nocapture arena_health`
#[test]
#[ignore = "diagnostic report, run on demand"]
fn arena_health_report_for_seeds_1_to_10() {
    let season = arena();
    let total = season.duration();
    let mut ledgers = vec![];
    let mut winners = [0; 3];
    let mut climbs = 0;
    for seed in 1..=10 {
        let (g, watch) = play(seed, true);
        let end = g.snapshot();
        ledgers.push(ledger_hash(&g));
        winners[match end.score[0].cmp(&end.score[1]) {
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
            std::cmp::Ordering::Equal => 2,
        }] += 1;
        println!(
            "seed {seed}: score {:?} ranking {:?} entries {:?} events {} ledger {}",
            end.score,
            [end.rules[0].ranking, end.rules[1].ranking],
            end.entries,
            g.ledger.len(),
            &ledgers[ledgers.len() - 1][..12]
        );
        for (side, rules) in end.rules.iter().enumerate() {
            println!("  side {side} counters {:?}", rules.counters);
        }
        assert!(end.score[0] > 0 && end.score[1] > 0);
        for (i, r) in season.robots.iter().enumerate() {
            let count = |prefix: &str, late: bool| {
                g.ledger
                    .iter()
                    .filter(|e| {
                        e.robot == Some(i)
                            && e.kind.starts_with(prefix)
                            && (!late || e.tick > total * 2 / 3)
                    })
                    .count()
            };
            let points: i32 = g
                .ledger
                .iter()
                .filter(|e| e.robot == Some(i) && e.side == r.side)
                .map(|e| e.delta)
                .sum();
            let fouls = count("Rule keep_", false);
            let w = &watch[i];
            let late = count("Pickup", true) + count("Release", true) + count("Place ", true);
            println!(
                "  {} {:?} {:?}: pickups {} releases {} placements {} climbs {} keep fouls {} \
                 points {} | last third actions {} | travel {:.0} m | longest idle {} ticks \
                 ending {} in {} | defending {} ticks, mean gap {:.1} m",
                r.id,
                r.profile.drive,
                r.bot.as_ref().unwrap().role,
                count("Pickup", false),
                count("Release", false),
                count("Place ", false),
                count("Climb ", false),
                fouls,
                points,
                late,
                w.travel,
                w.idle.0,
                w.idle.1,
                w.idle.2,
                w.defend_ticks,
                if w.defend_ticks > 0 {
                    w.defend_gap / w.defend_ticks as f32
                } else {
                    0.
                }
            );
            assert_eq!(fouls, 0, "{} entered a keep its bot is told to avoid", r.id);
            assert!(w.travel > 40., "{} barely moved", r.id);
            // Ten times the longest stretch measured when the season was written (567 ticks)
            // would still be a robot lost for over a third of the match.
            assert!(w.idle.0 < 1500, "{} sat idle for over 15 s", r.id);
            if r.can(Action::Fire) {
                assert!(count("Pickup", false) >= 10 && count("Release", false) >= 10);
                assert!(late >= 5, "{} stopped scoring in the last third", r.id);
            } else {
                assert!(count("Place ", false) >= 3, "{} placed too little", r.id);
                climbs += count("Climb ", false);
            }
            if r.bot.as_ref().unwrap().role == Role::Defender {
                assert!(w.defend_ticks > 5000 && w.defend_gap / (w.defend_ticks as f32) < 6.);
            }
        }
    }
    assert!(
        climbs > 0,
        "no arm robot was credited a hang in ten matches"
    );
    ledgers.sort();
    ledgers.dedup();
    assert_eq!(ledgers.len(), 10, "seeds must give different ledgers");
    println!(
        "blue wins {} red wins {} ties {}",
        winners[0], winners[1], winners[2]
    );
}
