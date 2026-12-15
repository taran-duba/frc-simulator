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
/// Provenance: recorded on 2026-12-15 with the pre-extension engine, the release binary built
/// from commit 812fab1, by running
/// `frc-sim-812fab1 smoke --definition seasons/arena.json --seed N`
/// (fields `ledger`, `score` and `events`) on linux x86_64 (glibc 2.39, rustc 1.97.0).
/// seasons/arena.json had SHA-256
/// ec4cbfe276abde05dcbcd8e7a88fb1d23000554a307956eb1a837879ef8374ec at the time.
///
/// These values must never be re-pinned to make an engine change pass. A mismatch on the
/// recording platform means a season without fidelity fields no longer replays as it did
/// before the extension: fix the engine. Only a deliberate edit of seasons/arena.json
/// justifies new pins, and those must again come from the 812fab1 binary.
const PINS: [(u32, &str, [i32; 2], usize); 5] = [
    (
        1,
        "2602cb4527283e0ca8bf1160dc93162cbbcfee31d24eb10ec93b0c44b960af6b",
        [322, 309],
        1240,
    ),
    (
        2,
        "714efeeb47197adb2a7038ee711ede9fcf4c4dd6161f96e1f4f553b5abf1ae92",
        [305, 299],
        1176,
    ),
    (
        3,
        "a8a760ad48a714846ad0f6927dc106ec3cc66cad0201de9481211a2367b5d059",
        [294, 307],
        1167,
    ),
    (
        42,
        "ca40bc1760d4f0aa7a0578912c8034179b31514a163488e877c23d0dcc1620df",
        [302, 297],
        1162,
    ),
    (
        43,
        "dcd9495245a0e432129e8e2aee3976c83b9bed8575cbb3682b4a62ce111fe9d6",
        [292, 311],
        1178,
    ),
];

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

// The engine calls the platform's libm outside Rapier and PRD.md does not promise bitwise
// equality across platforms, so the recorded hashes are only compared where they were recorded.
// Elsewhere this test is reported as ignored, never as passed; run it with `-- --ignored` to
// try it. `arena_replays_identically_and_seeds_differ` runs everywhere.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "pins were recorded on linux x86_64 with the 812fab1 binary"
)]
fn arena_ledgers_match_the_pre_extension_engine() {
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
        for side in 0..2 {
            println!("  side {side} counters {:?}", end.rules[side].counters);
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
            assert!(
                w.idle.0 < total / 2,
                "{} sat idle for most of the match",
                r.id
            );
            if r.can(Action::Fire) {
                assert!(count("Pickup", false) >= 10 && count("Release", false) >= 10);
                assert!(late >= 5, "{} stopped scoring in the last third", r.id);
            } else {
                assert!(count("Place ", false) >= 3, "{} placed too little", r.id);
            }
            if r.bot.as_ref().unwrap().role == Role::Defender {
                assert!(w.defend_ticks > 5000 && w.defend_gap / (w.defend_ticks as f32) < 6.);
            }
        }
    }
    ledgers.sort();
    ledgers.dedup();
    assert_eq!(ledgers.len(), 10, "seeds must give different ledgers");
    println!(
        "blue wins {} red wins {} ties {}",
        winners[0], winners[1], winners[2]
    );
}
