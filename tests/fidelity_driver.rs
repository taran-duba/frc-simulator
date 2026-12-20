//! Opt-in driver behaviour for bot-controlled robots (docs/FIDELITY_SPEC.md 2.3 and 3,
//! docs/fidelity/driver-bots.md).
//!
//! Every fixture here is SYNTHETIC: the bundled `seasons/*.json` exercises and floors, targets,
//! stations, walls and matches assembled in code from `seasons/range.json`. The presets come
//! from `data/driver-presets.json`, which is itself labeled uncalibrated. Nothing here is a claim
//! about real drivers or a real game.
//!
//! Expectations are derived next to each assertion: the documented draw
//! `random::…(seed, DRIVER_*, robot, attempt)` evaluated by the test itself, a comparison with
//! the same fixture driven by the legacy bot, or a bound derived from the configured value.
//! Every tick of every match checks piece conservation, and every match ends with `audit`:
//! the score is the sum of ledger deltas and every point comes from a credit event.
use frc_sim::{
    model::*,
    package::hash,
    sim::{driver, random, *},
};
use serde_json::{json, Value};

const SEASONS: [(&str, &str); 5] = [
    ("range", include_str!("../seasons/range.json")),
    ("relay", include_str!("../seasons/relay.json")),
    ("slots", include_str!("../seasons/slots.json")),
    ("sorting", include_str!("../seasons/sorting.json")),
    ("stack", include_str!("../seasons/stack.json")),
];
const PRESETS: &str = include_str!("../data/driver-presets.json");

fn season(name: &str) -> Season {
    let text = SEASONS.iter().find(|(n, _)| *n == name).unwrap().1;
    serde_json::from_str(text).unwrap()
}
fn range() -> Season {
    season("range")
}
fn policy(reaction: u32) -> Option<Bot> {
    Some(Bot {
        role: Role::Scorer,
        speed_scale: 0.9,
        reaction_ticks: reaction,
        steering_noise: 0.0,
    })
}
fn profile(v: Value) -> Option<DriverProfile> {
    let p: DriverProfile = serde_json::from_value(v).unwrap();
    assert!(p.valid(), "{p:?}");
    Some(p)
}
fn step(g: &mut Game) {
    g.step(Input::default());
    assert!(g.conserved(), "conservation broke at tick {}", g.tick);
}
fn run(g: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        step(g);
    }
}
fn play(s: Season, seed: u32) -> Game {
    let mut g = Game::new(s, seed, None).unwrap();
    while !g.done() {
        step(&mut g);
    }
    audit(&g);
    g
}
/// Points only ever come from credit events, and the score is their sum.
fn audit(g: &Game) {
    let snap = g.snapshot();
    assert_eq!(snap.fault, None);
    for (side, &score) in snap.score.iter().enumerate() {
        let sum: i32 = g
            .ledger
            .iter()
            .filter(|e| e.side == side)
            .map(|e| e.delta)
            .sum();
        assert_eq!(sum, score, "side {side}");
    }
    for e in &g.ledger {
        if e.delta != 0 {
            assert!(
                ["Entry ", "Place ", "Climb ", "Rule "]
                    .iter()
                    .any(|p| e.kind.starts_with(p)),
                "{e:?}"
            );
        }
    }
}
fn ledger(g: &Game) -> String {
    hash(&serde_json::to_vec(&g.ledger).unwrap())
}
fn ticks_of(g: &Game, kind: &str) -> Vec<u32> {
    g.ledger
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| e.tick)
        .collect()
}
fn count(g: &Game, prefix: &str) -> usize {
    g.ledger
        .iter()
        .filter(|e| e.kind.starts_with(prefix))
        .count()
}
fn report(g: &Game, i: usize) -> DriverReport {
    g.snapshot().robots[i].driver.clone().unwrap()
}
fn yaw(g: &Game, i: usize) -> f32 {
    g.snapshot().robots[i].pose.heading
}
fn pos(g: &Game, i: usize) -> [f32; 3] {
    g.snapshot().robots[i].pose.pos
}
fn wrap(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}

/// The range exercise with a bot on its robot and more balls: a synthetic shooting cycle.
fn cycle(pieces: usize) -> Season {
    let mut s = range();
    s.id = "synthetic-driver-cycle".into();
    s.blocks.clear();
    s.robots[0].bot = policy(10);
    s.piece.spawns = (0..pieces)
        .map(|k| {
            [
                2.2 + 0.5 * (k % 4) as f32,
                1.0 + 1.0 * (k / 4) as f32,
                0.091,
            ]
        })
        .collect();
    s.phases[0].ticks = 4000;
    s
}

// (1) Without a driver block, with an empty one and with only a label, every bundled season
// replays exactly: ledger and final snapshot. Every robot gets a legacy bot policy so the
// controller path the profile would hook is the one exercised.
#[test]
fn absent_empty_and_label_only_profiles_replay_the_bundled_seasons_exactly() {
    let mut changed_seasons = vec![];
    for (name, _) in SEASONS {
        let with = |driver: Option<Value>| {
            let mut s = season(name);
            for r in &mut s.robots {
                r.bot.get_or_insert(Bot {
                    role: Role::Scorer,
                    speed_scale: 0.85,
                    reaction_ticks: 9,
                    steering_noise: 0.02,
                });
                r.driver = driver.clone().and_then(profile);
            }
            let g = play(s, 42);
            (ledger(&g), serde_json::to_string(&g.snapshot()).unwrap())
        };
        let legacy = with(None);
        assert_eq!(legacy, with(Some(json!({}))), "{name}: empty profile");
        assert_eq!(
            legacy,
            with(Some(json!({"label": "Display only"}))),
            "{name}: label"
        );
        let changed = with(Some(
            json!({"reaction_jitter": 12, "throttle_variation": 0.2}),
        ));
        if legacy.0 != changed.0 {
            changed_seasons.push(name);
        }
    }
    // A real profile does change the matches where a bot drives (so the equalities above are
    // not vacuous). In stack.json no ledger event depends on the bot's timing: its ledger is the
    // same under the legacy bot and the jittered, throttled one.
    assert_eq!(changed_seasons, ["range", "relay", "slots", "sorting"]);
}

// (2) reaction_jitter: decision k holds for reaction_ticks + floor(U_k × (jitter + 1)) ticks,
// U_k being the robot's k-th DRIVER_REACTION draw.
#[test]
fn reaction_jitter_spaces_decisions_by_the_drawn_hold() {
    for seed in [42, 7] {
        let mut s = cycle(4);
        s.robots[0].driver = profile(json!({"reaction_jitter": 6}));
        let mut g = Game::new(s, seed, None).unwrap();
        let mut decisions = vec![];
        for _ in 0..1500 {
            let r = report(&g, 0);
            if decisions.last() != Some(&r.decided) && (g.tick == 0 || r.decided == g.tick - 1) {
                decisions.push(r.decided);
            }
            step(&mut g);
        }
        let gaps: Vec<u32> = decisions.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.len() > 80, "{}", gaps.len());
        for (k, gap) in gaps.iter().enumerate() {
            let u = random::unit(seed, random::DRIVER_REACTION, 0, k as u32);
            let expect = 10 + ((u * 7.) as u32).min(6);
            assert_eq!(*gap, expect, "seed {seed} decision {k}");
        }
        assert!(gaps.iter().all(|g| (10..=16).contains(g)));
        assert!(gaps.iter().min() < gaps.iter().max(), "{gaps:?}");
        audit(&g);
    }
}

// (3) throttle_variation lowers the speed cap per decision: 1 − U(0, x) times speed_scale.
#[test]
fn throttle_variation_caps_travel_speed_per_decision() {
    let top = |driver: Option<Value>| {
        let mut s = cycle(0);
        s.piece.spawns = vec![[9., 4.5, 0.091]];
        s.robots[0].start = [1., 1., 0.];
        s.robots[0].driver = driver.and_then(profile);
        let mut g = Game::new(s, 42, None).unwrap();
        let mut speeds = vec![];
        for _ in 0..250 {
            step(&mut g);
            let [vx, vy, _] = g.snapshot().robots[0].pose.vel;
            speeds.push(vx.hypot(vy));
        }
        speeds
    };
    let legacy = top(None);
    let slow = top(Some(json!({"throttle_variation": 0.5})));
    let peak = |v: &[f32]| v.iter().cloned().fold(0., f32::max);
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    // The legacy bot cruises at speed_scale × profile.speed = 0.9 × 3.5.
    assert!((peak(&legacy) - 3.15).abs() < 0.05, "{}", peak(&legacy));
    // Never above the legacy cap, and on average clearly below it.
    assert!(peak(&slow) <= peak(&legacy) + 0.01);
    assert!(
        mean(&slow) < 0.9 * mean(&legacy),
        "{} {}",
        mean(&slow),
        mean(&legacy)
    );
    // The cap of any decision is at least (1 − 0.5) × the legacy cap.
    assert!(peak(&slow) > 0.5 * 3.15);
}

// (4) aim_error: each aim attempt draws a heading offset and the bot lines up on it, so the
// heading at release scatters with the configured spread. Legacy bots release within the
// 0.05 rad gate.
#[test]
fn aim_error_scatters_the_heading_at_release() {
    let errors = |driver: Option<Value>, seed: u32| {
        let mut s = cycle(16);
        s.robots[0].driver = driver.and_then(profile);
        let target = s.targets[0].center;
        let mut g = Game::new(s, seed, None).unwrap();
        let mut out = vec![];
        let mut seen = 0;
        while !g.done() {
            let before = g.snapshot();
            step(&mut g);
            for e in &g.ledger[seen..] {
                if e.kind == "Release" {
                    let [x, y, _] = before.robots[0].pose.pos;
                    let bearing = (target[1] - y).atan2(target[0] - x);
                    let offset = before.robots[0].driver.as_ref().and_then(|d| d.aim_offset);
                    out.push((wrap(before.robots[0].pose.heading - bearing), offset));
                }
            }
            seen = g.ledger.len();
        }
        audit(&g);
        let entries = count(&g, "Entry basket");
        (out, entries)
    };
    let sd = |v: &[f32]| {
        let m = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
    };
    let mut legacy_all = vec![];
    let mut noisy_all = vec![];
    let (mut legacy_in, mut noisy_in, mut legacy_n, mut noisy_n) = (0, 0, 0, 0);
    for seed in [42, 43, 44] {
        let (legacy, a) = errors(None, seed);
        let (noisy, b) = errors(Some(json!({"aim_error": 0.12})), seed);
        legacy_in += a;
        noisy_in += b;
        legacy_n += legacy.len();
        noisy_n += noisy.len();
        // The bot fires once lined up on its own offset: the error at release is that
        // attempt's offset, within the 0.05 rad gate and one tick of turning.
        for (error, offset) in &noisy {
            assert!((error - offset.unwrap()).abs() < 0.07, "{error} {offset:?}");
        }
        legacy_all.extend(legacy.iter().map(|e| e.0));
        noisy_all.extend(noisy.iter().map(|e| e.0));
    }
    assert!(noisy_all.len() >= 30, "{}", noisy_all.len());
    let (a, b) = (sd(&legacy_all), sd(&noisy_all));
    println!("release heading sd: legacy {a:.4} rad over {legacy_n}, aim_error 0.12: {b:.4} rad over {noisy_n}; entries {legacy_in} and {noisy_in}");
    assert!(a < 0.03, "{a}");
    // Configured spread 0.12 plus a gate residual of at most 0.05: a sample sd between
    // 0.07 and 0.17 rad.
    assert!((0.07..0.17).contains(&b), "{b}");
    // A real physical error: fewer of the released balls go in.
    assert!(
        (noisy_in as f32 / noisy_n as f32) < (legacy_in as f32 / legacy_n as f32),
        "{noisy_in}/{noisy_n} vs {legacy_in}/{legacy_n}"
    );
}

/// First tick a ball leaves robot 0 in the one-ball range cycle under `driver`.
fn first_release(driver: Option<Value>, seed: u32) -> (u32, Game) {
    let mut s = cycle(1);
    s.robots[0].driver = driver.and_then(profile);
    let mut g = Game::new(s, seed, None).unwrap();
    run(&mut g, 1500);
    audit(&g);
    (ticks_of(&g, "Release")[0], g)
}

// (5) align_delay: once lined up, the driver waits the drawn dwell before triggering. The first
// shot leaves exactly that many ticks after the legacy bot's, which fires on the first decision
// it is lined up.
#[test]
fn align_delay_holds_the_first_trigger_for_the_drawn_dwell() {
    let dwell = json!({"Uniform": {"min": 20.0, "max": 90.0}});
    for seed in [42, 7, 1234] {
        let (legacy, _) = first_release(None, seed);
        let (fixed, _) = first_release(
            Some(json!({"align_delay": {"Fixed": {"value": 45.0}}})),
            seed,
        );
        assert_eq!(fixed, legacy + 45, "seed {seed}");
        let (drawn, g) = first_release(Some(json!({"align_delay": dwell})), seed);
        let v: Variation = serde_json::from_value(dwell.clone()).unwrap();
        let expect = random::ticks(&v, seed, random::DRIVER_ALIGN, 0, 0);
        assert!((20..=90).contains(&expect));
        assert_eq!(drawn, legacy + expect, "seed {seed}");
        assert_eq!(count(&g, "Entry basket"), 1);
    }
}

// (6) execution: each decision that finds the shot ready triggers it with this probability,
// else retries at the next decision. With a fixed hold of 10 ticks the first shot is delayed
// by 10 ticks per failed DRIVER_EXECUTION draw before the first success.
#[test]
fn execution_below_one_retries_the_trigger_at_later_decisions() {
    let mut delayed = 0;
    for seed in [42, 7, 1234, 99] {
        let (legacy, _) = first_release(None, seed);
        let (late, _) = first_release(Some(json!({"execution": 0.4})), seed);
        let failures = (0..)
            .position(|n| random::chance(0.4, seed, random::DRIVER_EXECUTION, 0, n))
            .unwrap() as u32;
        assert_eq!(late, legacy + 10 * failures, "seed {seed}");
        delayed += failures;
        let (sure, _) = first_release(Some(json!({"execution": 1.0})), seed);
        assert_eq!(sure, legacy, "seed {seed}");
    }
    assert!(delayed > 0);
    // Over a longer run the trigger rate drops: the same bot shoots fewer balls in 20 s.
    let releases = |driver: Option<Value>| {
        let mut s = cycle(16);
        s.phases[0].ticks = 2000;
        s.robots[0].driver = driver.and_then(profile);
        count(&play(s, 42), "Release")
    };
    let (sure, sloppy) = (releases(None), releases(Some(json!({"execution": 0.15}))));
    println!("releases in 2000 ticks: legacy {sure}, execution 0.15 {sloppy}");
    assert!(sloppy < sure, "{sloppy} {sure}");
}

// (7) risk scales the trigger tolerances around the legacy thresholds: 0.5 is exactly the
// legacy gate (same ledger and snapshot as the same profile without risk), 1 accepts twice the
// error and fires no later, 0 accepts half and fires no earlier.
#[test]
fn risk_half_is_the_legacy_gate_and_scales_tolerance_either_way() {
    assert_eq!(driver::tolerance(None), 1.);
    assert_eq!(driver::tolerance(Some(0.5)), 1.);
    assert_eq!(driver::tolerance(Some(0.)), 0.5);
    assert_eq!(driver::tolerance(Some(1.)), 2.);
    let both = |extra: Value| {
        let mut base = json!({"reaction_jitter": 4});
        for (k, v) in extra.as_object().unwrap() {
            base[k] = v.clone();
        }
        let mut s = cycle(8);
        s.robots[0].driver = profile(base);
        let g = play(s, 42);
        (ledger(&g), serde_json::to_string(&g.snapshot()).unwrap())
    };
    assert_eq!(both(json!({})), both(json!({"risk": 0.5})));
    let mut later = 0;
    for seed in [42, 7, 1234] {
        let (legacy, _) = first_release(None, seed);
        let (bold, _) = first_release(Some(json!({"risk": 1.0})), seed);
        let (careful, _) = first_release(Some(json!({"risk": 0.0})), seed);
        assert!(
            bold <= legacy && legacy <= careful,
            "{bold} {legacy} {careful}"
        );
        later += careful - bold;
    }
    assert!(later > 0);
}

// (8) reconsider_ticks: a committed piece is kept while it stays collectable. A ball dropped
// beside the bot's path halfway pulls the legacy bot (nearest piece at every decision) away;
// the committed driver fetches the far ball first.
#[test]
fn reconsider_keeps_the_committed_piece_when_a_nearer_one_appears() {
    let first_pickup = |driver: Option<Value>| {
        let mut s = cycle(0);
        s.piece.spawns = vec![[8.5, 4.0, 0.091]];
        s.robots[0].start = [1., 1., 0.];
        s.robots[0].driver = driver.and_then(profile);
        let mut g = Game::new(s, 42, None).unwrap();
        g.sandbox().unwrap();
        run(&mut g, 60);
        let [x, y, _] = pos(&g, 0);
        // Beside the path toward the far ball, outside the intake's sweep.
        g.spawn([x + 0.3, y - 0.9, 0.091]).unwrap();
        run(&mut g, 900);
        audit(&g);
        let pickups: Vec<_> = g
            .ledger
            .iter()
            .filter(|e| e.kind == "Pickup")
            .map(|e| e.piece.unwrap())
            .collect();
        (pickups, g)
    };
    let (legacy, _) = first_pickup(None);
    assert_eq!(legacy.first(), Some(&1), "{legacy:?}");
    let (kept, g) = first_pickup(Some(json!({"reconsider_ticks": 1000})));
    assert_eq!(kept.first(), Some(&0), "{kept:?}");
    // It then comes back for the other one.
    assert_eq!(kept, [0, 1]);
    assert_eq!(report(&g, 0).objective, None);
    // A short commitment lets the new ball win once it runs out.
    let (short, _) = first_pickup(Some(json!({"reconsider_ticks": 5})));
    assert_eq!(short.first(), Some(&1), "{short:?}");
}

/// A square of walls around (cx, cy) with inner half-size `h`: nothing inside can be reached.
fn walls(cx: f32, cy: f32, h: f32) -> Vec<Block> {
    let t = 0.2;
    let block = |id: &str, center: [f32; 2], size: [f32; 2]| {
        serde_json::from_value(json!({"id": id, "center": [center[0], center[1], 0.4],
            "size": [size[0], size[1], 0.8], "pitch": 0.0}))
        .unwrap()
    };
    let side = 2. * (h + t);
    vec![
        block("wall-w", [cx - h - t / 2., cy], [t, side]),
        block("wall-e", [cx + h + t / 2., cy], [t, side]),
        block("wall-s", [cx, cy - h - t / 2.], [side, t]),
        block("wall-n", [cx, cy + h + t / 2.], [side, t]),
    ]
}

// (9a) abandon_ticks on a target. The nearest goal stands inside a closed pen of walls wider
// than the shooting range, so no firing pose exists. The legacy bot drives to it forever (its
// stall wiggle returns to the same spot); the driver abandons it and scores at the far goal.
#[test]
fn abandon_frees_a_bot_from_an_unreachable_nearest_target() {
    let pen = |driver: Option<Value>| {
        let mut s = range();
        s.id = "synthetic-pen".into();
        s.field = [20., 10.];
        s.blocks = walls(6., 5., 3.3);
        s.targets[0].center = [6., 5., 1.];
        let mut far = s.targets[0].clone();
        far.id = "far".into();
        far.center = [18.6, 5., 1.];
        s.targets.push(far);
        s.piece.spawns.clear();
        s.phases[0].ticks = 3000;
        s.robots[0].start = [11.5, 5., std::f32::consts::PI];
        s.robots[0].preload = 2;
        s.robots[0].bot = policy(10);
        s.robots[0].driver = driver.and_then(profile);
        play(s, 42)
    };
    let legacy = pen(None);
    assert_eq!(count(&legacy, "Release"), 0);
    assert_eq!(legacy.snapshot().score, [0, 0]);
    let driven = pen(Some(json!({"abandon_ticks": 200})));
    assert_eq!(count(&driven, "Entry far"), 2, "{:?}", driven.ledger);
    assert_eq!(count(&driven, "Entry basket"), 0);
    assert_eq!(driven.snapshot().score, [6, 0]);
}

/// A bot with an arm and one preloaded piece, two shelves: `high` (9 points) and `low`
/// (4 points), and walls around `high` when `pen` is set.
fn shelves(pen: bool, driver: Option<Value>) -> Season {
    let mut s = range();
    s.id = "synthetic-shelves".into();
    s.field = [14., 8.];
    s.blocks = if pen { walls(4., 4., 1.6) } else { vec![] };
    s.piece.spawns.clear();
    s.phases[0].ticks = 2500;
    let r = &mut s.robots[0];
    r.start = [9., 4., std::f32::consts::PI];
    r.preload = 1;
    r.bot = policy(10);
    r.driver = driver.and_then(profile);
    r.arm = Some(Arm {
        reach: 0.8,
        height: 1.5,
        lift: 0.7,
        ticks: 60,
        stroke: None,
        place_ticks: None,
    });
    r.equipment = Some(
        serde_json::from_value(json!({"intake": true, "shooter": false, "place": true,
            "climb": false, "intake_edge": "Front", "intake_width": null, "transfer_ticks": 0,
            "elevation_spread": 0.0}))
        .unwrap(),
    );
    let shelf = |id: &str, x: f32, points: i32| -> Station {
        serde_json::from_value(json!({"id": id, "kind": "Place", "side": 0,
            "center": [x, 4.0, 0.8], "tolerance": 0.4, "lift": 0.0, "points": points,
            "phases": ["practice"]}))
        .unwrap()
    };
    s.stations = Some(vec![shelf("high", 4., 9), shelf("low", 12.5, 4)]);
    s
}

// (9b) abandon_ticks on a station. The higher-value shelf is walled in; the legacy bot keeps
// choosing it (stations have no stall detection) and never places. The driver abandons it and
// places on the other shelf. Without walls both take the high shelf.
#[test]
fn abandon_frees_a_bot_from_an_unreachable_station() {
    let legacy = play(shelves(true, None), 42);
    assert_eq!(count(&legacy, "Place "), 0);
    let driven = play(shelves(true, Some(json!({"abandon_ticks": 150}))), 42);
    assert_eq!(
        ticks_of(&driven, "Place low").len(),
        1,
        "{:?}",
        driven.ledger
    );
    assert_eq!(driven.snapshot().score, [4, 0]);
    for driver in [None, Some(json!({"abandon_ticks": 150}))] {
        let open = play(shelves(false, driver), 42);
        assert_eq!(ticks_of(&open, "Place high").len(), 1);
    }
}

/// Two teammates with three balls each and two equal goals; both start nearer `left`.
fn split(driver: Option<Value>) -> Season {
    let mut s = range();
    s.id = "synthetic-split".into();
    s.blocks.clear();
    s.piece.spawns.clear();
    s.phases[0].ticks = 1500;
    s.targets[0].id = "left".into();
    s.targets[0].center = [7.5, 1.4, 1.];
    let mut right = s.targets[0].clone();
    right.id = "right".into();
    right.center = [7.5, 3.6, 1.];
    s.targets.push(right);
    let mut b = s.robots[0].clone();
    for (r, (id, y)) in [(&mut s.robots[0], ("B1", 1.0)), (&mut b, ("B2", 1.9))] {
        r.id = id.into();
        r.start = [1.0, y, 0.];
        r.preload = 3;
        r.bot = policy(8);
        r.driver = driver.clone().and_then(profile);
    }
    s.robots.push(b);
    s
}
fn shots_by(g: &Game) -> [[usize; 2]; 2] {
    let mut n = [[0; 2]; 2];
    for e in &g.ledger {
        if let (Some(i), Some(t)) = (e.robot, e.kind.strip_prefix("Entry ")) {
            n[i][usize::from(t == "right")] += 1;
        }
    }
    n
}

// (10) congestion_awareness: both bots start nearer the left goal. The legacy bots both go
// there; with traffic awareness the one that is behind takes the equal goal on the right.
#[test]
fn congestion_awareness_splits_two_bots_between_equal_goals() {
    let legacy = shots_by(&play(split(None), 42));
    assert_eq!(legacy[0][1] + legacy[1][1], 0, "{legacy:?}");
    let aware = shots_by(&play(split(Some(json!({"congestion_awareness": 0.8}))), 42));
    println!("entries [robot][left, right]: legacy {legacy:?}, aware {aware:?}");
    assert!(aware[0][0] > 0 && aware[1][1] > 0, "{aware:?}");
    assert_eq!(aware[0][1] + aware[1][0], 0, "{aware:?}");
    // 0 is no traffic cost and the legacy push: the same match as the profile without it.
    let neutral = |extra: Value| {
        let mut base = json!({"reaction_jitter": 0});
        for (k, v) in extra.as_object().unwrap() {
            base[k] = v.clone();
        }
        ledger(&play(split(Some(base)), 42))
    };
    assert_eq!(
        neutral(json!({})),
        neutral(json!({"congestion_awareness": 0.0}))
    );
}

/// Heading trace of an authored turn on the spot: an Auto route whose only waypoint is the
/// start, facing 1.5 rad left. `delay` is both response delays of a force-model drivetrain.
fn turn_trace(delay: u32) -> Vec<f32> {
    let mut s = range();
    s.blocks.clear();
    s.piece.spawns.clear();
    s.phases[0].control = Control::Auto;
    s.phases[0].ticks = 900;
    let r = &mut s.robots[0];
    r.start = [3., 2.5, 0.];
    r.drivetrain = Some(
        serde_json::from_value(json!({"max_force": 312.0, "response_ticks": delay,
            "yaw_response_ticks": delay}))
        .unwrap(),
    );
    r.route = vec![Waypoint {
        x: 3.,
        y: 2.5,
        heading: 1.5,
        speed: 2.,
        wait: 850,
        action: Action::Idle,
    }];
    let mut g = Game::new(s, 42, None).unwrap();
    (0..850)
        .map(|_| {
            step(&mut g);
            wrap(yaw(&g, 0) - 1.5)
        })
        .collect()
}

// (11) Part 3: heading convergence with command delay. Each loop gain is limited so that
// gain × lag ≤ 0.5 (driver::LOOP_LAG; the bound for a proportional loop on an integrator behind a
// pure delay is π/2). Measured before this limit on the same turn (docs/fidelity/driver-bots.md):
// overshoot 0.82 rad at 25 ticks, and a sustained oscillation of ±1.7 and ±2.3 rad at 40 and 50.
#[test]
fn heading_converges_without_sustained_oscillation_at_any_validated_delay() {
    for delay in [0, 10, 25, 50] {
        let t = turn_trace(delay);
        let overshoot = t.iter().cloned().fold(f32::MIN, f32::max);
        let tail = t[650..].iter().fold(0f32, |a, e| a.max(e.abs()));
        let settle = t.iter().rposition(|e| e.abs() > 0.02).map_or(0, |k| k + 1);
        println!("delay {delay}: overshoot {overshoot:.3} rad, |error| after 6.5 s {tail:.5}, settled (0.02 rad) at tick {settle}");
        assert!(overshoot < 0.15, "delay {delay}: {overshoot}");
        assert!(tail < 0.005, "delay {delay}: {tail}");
        assert!(settle < 500, "delay {delay}: {settle}");
    }
    // A drivetrain without delays, or with delays of 0, keeps the legacy gains exactly.
    assert_eq!(turn_trace(0), {
        let mut s = range();
        s.blocks.clear();
        s.piece.spawns.clear();
        s.phases[0].control = Control::Auto;
        s.phases[0].ticks = 900;
        let r = &mut s.robots[0];
        r.start = [3., 2.5, 0.];
        r.drivetrain = Some(serde_json::from_value(json!({"max_force": 312.0})).unwrap());
        r.route = vec![Waypoint {
            x: 3.,
            y: 2.5,
            heading: 1.5,
            speed: 2.,
            wait: 850,
            action: Action::Idle,
        }];
        let mut g = Game::new(s, 42, None).unwrap();
        (0..850)
            .map(|_| {
                step(&mut g);
                wrap(yaw(&g, 0) - 1.5)
            })
            .collect::<Vec<_>>()
    });
    // A bot with long delays and a jittered hold still lines up and scores: every shot leaves
    // within the 0.05 rad gate (plus one tick of turning). Forty-odd seeds, so the bound does not
    // rest on one lucky trajectory (platform libm differences pick another). Seeds 32 and 84
    // once lost pieces pushed along a wall and a firing pose too close to one.
    let seeds = [42, 84].into_iter().chain(0..40);
    for (delay, seed) in seeds.flat_map(|k| [(25, k), (50, k)]) {
        let mut s = cycle(4);
        s.robots[0].drivetrain = Some(
            serde_json::from_value(json!({"max_force": 312.0, "response_ticks": delay,
                "yaw_response_ticks": delay}))
            .unwrap(),
        );
        s.robots[0].driver = profile(json!({"reaction_jitter": 20}));
        let target = s.targets[0].center;
        let mut g = Game::new(s, seed, None).unwrap();
        let mut errors = vec![];
        while !g.done() {
            let [x, y, _] = pos(&g, 0);
            let heading = yaw(&g, 0);
            let seen = g.ledger.len();
            step(&mut g);
            if g.ledger[seen..].iter().any(|e| e.kind == "Release") {
                errors.push(wrap(heading - (target[1] - y).atan2(target[0] - x)));
            }
        }
        audit(&g);
        println!("delay {delay} seed {seed}: release heading errors {errors:?}");
        // Slower with half a second of delay: at least three of the four balls in 40 s.
        assert!(errors.len() >= 3, "seed {seed}: {errors:?}");
        assert!(
            errors.iter().all(|e| e.abs() < 0.06),
            "seed {seed}: {errors:?}"
        );
        assert!(g.snapshot().score[0] >= 9, "seed {seed}");
    }
}

/// A profiled bot drives along the edge of a declared penalty band while an opponent stands
/// one metre to the side of its path, so its strong separation push points into the band.
fn band(declared: bool) -> Season {
    let mut s = range();
    s.id = "synthetic-band".into();
    s.blocks.clear();
    s.piece.spawns = vec![[0.6, 2.55, 0.091]];
    s.phases[0].ticks = 600;
    s.rules = Some(
        serde_json::from_value(
            json!([{"id": "foul", "on": "RobotEnter", "source": "Exercise 1",
            "when": {"All": [{"Side": 0}, {"Overlaps": {"min": [3, 3.3, 0], "max": [6, 5, 3]}}]},
            "effects": [{"OpponentAward": 5}]}]),
        )
        .unwrap(),
    );
    if declared {
        s.bot_avoid = serde_json::from_value(json!([{"rule": "foul", "side": 0}])).unwrap();
    }
    let mut post = s.robots[0].clone();
    let r = &mut s.robots[0];
    r.start = [9., 2.55, std::f32::consts::PI];
    r.bot = policy(6);
    r.driver = profile(json!({"congestion_awareness": 1.0}));
    // A robot that can do nothing stands still for the whole match.
    post.id = "R1".into();
    post.side = 1;
    post.start = [4.5, 1.55, 0.];
    post.equipment = Some(
        serde_json::from_value(json!({"intake": false, "shooter": false, "place": false,
            "climb": false, "intake_edge": "Front", "intake_width": null, "transfer_ticks": 0,
            "elevation_spread": 0.0}))
        .unwrap(),
    );
    s.robots.push(post);
    s
}

// (12) bot_avoid in the separation move. Undeclared, the profiled bot's yield push carries it
// into the band and the rule fires; declared, the push is dropped whenever it heads for a closed
// cell, the planned path along the edge is unchanged, and the bot never enters.
#[test]
fn a_profiled_bot_is_never_pushed_into_a_declared_zone() {
    let fouls = |g: &Game| count(g, "Rule foul");
    let probe = |declared: bool| {
        let mut g = Game::new(band(declared), 42, None).unwrap();
        let mut top = 0f32;
        while !g.done() {
            step(&mut g);
            top = top.max(pos(&g, 0)[1]);
        }
        audit(&g);
        (fouls(&g), top, count(&g, "Pickup"))
    };
    let (open, open_top, _) = probe(false);
    let (closed, closed_top, picked) = probe(true);
    println!("undeclared: {open} fouls, highest y {open_top:.3}; declared: {closed} fouls, highest y {closed_top:.3}");
    assert!(open > 0, "the push must reach the band undeclared");
    assert_eq!(closed, 0);
    // The footprint (half width 0.36 m) stays below the band at y = 3.3.
    assert!(closed_top < 3.3 - 0.36, "{closed_top}");
    // It still does its job.
    assert_eq!(picked, 1);
}

/// Range floor with goals `ids` at the given y, and a rule that closes `near` after its first
/// entry.
fn closing(ids: &[(&str, f32)], driver: Option<Value>) -> Season {
    let mut s = range();
    s.id = "synthetic-closing".into();
    s.blocks.clear();
    s.phases[0].ticks = 2500;
    let template = s.targets[0].clone();
    s.targets = ids
        .iter()
        .map(|(id, y)| {
            let mut t = template.clone();
            t.id = (*id).into();
            t.center = [7., *y, 1.];
            t
        })
        .collect();
    s.rules = Some(
        serde_json::from_value(
            json!([{"id": "close", "on": "Entry", "source": "Exercise 1",
            "when": {"Objective": "near"},
            "effects": [{"Transition": {"after": 0,
                "change": {"Target": {"id": "near", "enabled": false}}}}]}]),
        )
        .unwrap(),
    );
    let r = &mut s.robots[0];
    r.bot = policy(8);
    r.driver = driver.and_then(profile);
    s
}

// (13) Availability changes. A committed goal that closes is dropped at once, even inside
// reconsider_ticks, and the bot shoots at the other goal.
#[test]
fn a_closed_goal_is_dropped_even_while_committed() {
    let mut s = closing(
        &[("near", 1.6), ("other", 3.6)],
        Some(json!({"reconsider_ticks": 1000})),
    );
    s.robots[0].start = [1., 1.6, 0.];
    s.piece.spawns.clear();
    s.robots[0].preload = 3;
    // One shot every 1.5 s, so each ball lands before the next leaves.
    s.robots[0].profile.fire_ticks = 150;
    let g = play(s, 42);
    assert_eq!(count(&g, "Entry near"), 1, "{:?}", g.ledger);
    assert_eq!(count(&g, "Entry other"), 2);
}

// (13) Holding balls with no open goal. The legacy bot stands still with its balls (audit O6);
// the profiled bot collects more while it has room, then waits near the closed goal.
#[test]
fn with_no_open_goal_a_profiled_bot_collects_then_stages() {
    let run_with = |driver: Option<Value>| {
        let mut s = closing(&[("near", 2.5)], driver);
        s.robots[0].preload = 2;
        s.piece.spawns = vec![
            [2.5, 1.0, 0.091],
            [2.5, 4.0, 0.091],
            [4.0, 1.0, 0.091],
            [4.0, 4.0, 0.091],
        ];
        let g = play(s, 42);
        let closed = ticks_of(&g, "Entry near")[0];
        let later = g
            .ledger
            .iter()
            .filter(|e| e.kind == "Pickup" && e.tick > closed)
            .count();
        let snap = g.snapshot();
        (
            later,
            snap.robots[0].inventory.len(),
            snap.robots[0].controller.clone(),
        )
    };
    // The profiled (non-pacing) bot's preloads leave before the first entry closes the goal; it then
    // collects with an empty hopper. The unprofiled bot fills before it shoots (pacing is the
    // default), so the goal closes on it still holding a ball, and it stands with it.
    let legacy = run_with(None);
    println!("pickups after the goal closed, final load, mode: legacy {legacy:?}");
    assert_eq!((legacy.0, legacy.1), (0, 1), "{legacy:?}");
    // Pacing off, so the preloads leave first and the closed-goal case is reached.
    let profiled = run_with(Some(json!({"reaction_jitter": 0, "pacing": false})));
    println!("profiled {profiled:?}");
    assert_eq!(profiled, (4, 4, "Stage".to_string()));
}

// (14) recovery_ticks: after a failed action of its own robot the driver pauses. With a 50%
// intake, no intake attempt follows a miss sooner than the hesitation; the legacy bot retries
// sooner. Without any failure source, a ball that comes to rest without an entry (a missed shot)
// also starts a pause.
#[test]
fn recovery_ticks_pause_the_driver_after_a_failure() {
    let gaps = |driver: Option<Value>| {
        let mut s = cycle(12);
        s.robots[0].reliability =
            Some(serde_json::from_value(json!({"intake_success": 0.5})).unwrap());
        s.robots[0].driver = driver.and_then(profile);
        let g = play(s, 42);
        let attempts: Vec<_> = g
            .ledger
            .iter()
            .filter(|e| e.robot == Some(0) && (e.kind == "Pickup" || e.kind == "Intake miss"))
            .map(|e| (e.tick, e.kind == "Pickup"))
            .collect();
        let gaps: Vec<u32> = attempts
            .windows(2)
            .filter(|w| !w[0].1)
            .map(|w| w[1].0 - w[0].0)
            .collect();
        gaps
    };
    let legacy = gaps(None);
    let paused = gaps(Some(json!({"recovery_ticks": 90})));
    println!("ticks from a miss to the next attempt: legacy {legacy:?}, recovery 90 {paused:?}");
    assert!(legacy.iter().any(|g| *g < 90), "{legacy:?}");
    assert!(paused.len() >= 3, "{paused:?}");
    assert!(paused.iter().all(|g| *g >= 90), "{paused:?}");
    // A missed shot, with no reliability block: wide aim error, then a pause.
    let mut s = cycle(12);
    s.robots[0].driver = profile(json!({"aim_error": 0.2, "recovery_ticks": 120}));
    let mut g = Game::new(s, 42, None).unwrap();
    let mut paused_ticks = 0;
    while !g.done() {
        step(&mut g);
        paused_ticks += usize::from(report(&g, 0).hesitation_remaining > 0);
    }
    audit(&g);
    let misses = count(&g, "Release") - count(&g, "Entry ");
    println!("missed shots {misses}, ticks paused {paused_ticks}");
    assert!(misses > 0 && paused_ticks >= 120, "{misses} {paused_ticks}");
}

/// Synthetic three-against-three shooting match on a 14 m by 8 m floor with 24 loose balls.
/// Every robot is a legacy bot; `edit` changes robot 0.
fn skirmish(edit: impl Fn(&mut Robot)) -> Season {
    let mut s = range();
    s.id = "synthetic-driver-match".into();
    s.field = [14., 8.];
    s.blocks.clear();
    s.phases[0].ticks = 3000;
    let mut far = s.targets[0].clone();
    s.targets[0].center = [10., 4., 1.];
    far.id = "basket-b".into();
    far.side = 1;
    far.center = [4., 4., 1.];
    s.targets.push(far);
    s.piece.spawns = (0..24)
        .map(|k| {
            [
                5.5 + (k % 4) as f32 * 1.0,
                1.0 + (k / 4) as f32 * 1.2,
                0.091,
            ]
        })
        .collect();
    let template = s.robots[0].clone();
    s.robots = (0..6)
        .map(|k| {
            let side = k / 3;
            let mut r = template.clone();
            r.id = format!("{}{}", if side == 0 { "B" } else { "R" }, k % 3 + 1);
            r.side = side;
            let y = 2. + 2. * (k % 3) as f32;
            r.start = if side == 0 {
                [1.5, y, 0.]
            } else {
                [12.5, y, std::f32::consts::PI]
            };
            r.bot = Some(Bot {
                role: Role::Scorer,
                speed_scale: 0.85,
                reaction_ticks: 7 + k as u32,
                steering_noise: 0.02,
            });
            r
        })
        .collect();
    edit(&mut s.robots[0]);
    s.validate().unwrap();
    s
}
fn preset(id: &str) -> (Value, Value) {
    let all: Value = serde_json::from_str(PRESETS).unwrap();
    assert_eq!(all["provenance"], "Uncalibrated");
    let p = all["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap();
    (p["bot"].clone(), p["driver"].clone())
}
fn with_preset(id: &str) -> impl Fn(&mut Robot) {
    let (bot, driver) = preset(id);
    move |r: &mut Robot| {
        let b = r.bot.as_mut().unwrap();
        b.speed_scale = bot["speed_scale"].as_f64().unwrap() as f32;
        b.reaction_ticks = bot["reaction_ticks"].as_u64().unwrap() as u32;
        b.steering_noise = bot["steering_noise"].as_f64().unwrap() as f32;
        r.driver = profile(driver.clone());
    }
}
fn robot_events(g: &Game, i: usize) -> Vec<(u32, String)> {
    g.ledger
        .iter()
        .filter(|e| e.robot == Some(i))
        .map(|e| (e.tick, e.kind.clone()))
        .collect()
}

// (15) The three bundled presets on the same robot of the same synthetic match, over several
// seeds: every match completes without fault, conserves pieces on every tick, scores only
// through credit events, and the preset robot behaves differently under each preset and under
// the legacy bot. No ordering between presets is asserted; the measured one is printed.
#[test]
fn the_bundled_presets_complete_conserve_and_differ() {
    let ids = ["developing", "experienced", "elite"];
    for seed in [42, 43, 44] {
        let legacy = play(skirmish(|_| {}), seed);
        let mut seen = vec![(ledger(&legacy), robot_events(&legacy, 0))];
        let mut line = format!(
            "seed {seed}: legacy robot 0 entries {} (alliance {:?})",
            count_robot(&legacy, 0, "Entry "),
            legacy.snapshot().score
        );
        for id in ids {
            let g = play(skirmish(with_preset(id)), seed);
            assert_eq!(g.tick, 3000);
            assert!(g.season.robots[0].uncertain());
            let mine = (ledger(&g), robot_events(&g, 0));
            assert!(
                seen.iter()
                    .all(|other| other.0 != mine.0 && other.1 != mine.1),
                "seed {seed} {id}"
            );
            seen.push(mine);
            line += &format!(
                ", {id} {} ({:?})",
                count_robot(&g, 0, "Entry "),
                g.snapshot().score
            );
        }
        println!("{line}");
    }
    // Same configuration and seed, same match.
    let a = play(skirmish(with_preset("developing")), 43);
    let b = play(skirmish(with_preset("developing")), 43);
    assert_eq!(a.ledger, b.ledger);
    assert_eq!(
        serde_json::to_string(&a.snapshot()).unwrap(),
        serde_json::to_string(&b.snapshot()).unwrap()
    );
}
fn count_robot(g: &Game, i: usize, prefix: &str) -> usize {
    g.ledger
        .iter()
        .filter(|e| e.robot == Some(i) && e.kind.starts_with(prefix))
        .count()
}

// (16) Driver streams and reliability streams are separate: with a 50% intake and a jittered,
// sloppy driver on the same robot, the k-th intake attempt is still the k-th INTAKE draw and
// the k-th decision hold is still the k-th DRIVER_REACTION draw.
#[test]
fn driver_and_reliability_streams_are_independent() {
    for seed in [42, 9] {
        let mut s = cycle(12);
        s.robots[0].reliability =
            Some(serde_json::from_value(json!({"intake_success": 0.5})).unwrap());
        s.robots[0].driver = profile(json!({"reaction_jitter": 5, "execution": 0.6}));
        let mut g = Game::new(s, seed, None).unwrap();
        let mut decisions = vec![];
        while !g.done() {
            let r = report(&g, 0);
            if decisions.last() != Some(&r.decided) {
                decisions.push(r.decided);
            }
            step(&mut g);
        }
        audit(&g);
        let attempts: Vec<bool> = g
            .ledger
            .iter()
            .filter(|e| e.kind == "Pickup" || e.kind == "Intake miss")
            .map(|e| e.kind == "Pickup")
            .collect();
        assert!(attempts.len() >= 12, "{}", attempts.len());
        for (k, hit) in attempts.iter().enumerate() {
            assert_eq!(*hit, random::chance(0.5, seed, random::INTAKE, 0, k as u32));
        }
        for (k, w) in decisions.windows(2).enumerate() {
            let u = random::unit(seed, random::DRIVER_REACTION, 0, k as u32);
            assert_eq!(w[1] - w[0], 10 + ((u * 6.) as u32).min(5), "decision {k}");
        }
        assert!(decisions.len() > 200);
    }
}

// (17) A human driving a robot that has a driver profile is never affected by it, with or
// without the shoot assist.
#[test]
fn a_human_on_a_profiled_robot_drives_exactly_as_before() {
    let drive = |driver: Option<Value>, cmd: Input| {
        let mut s = cycle(6);
        s.robots[0].driver = driver.and_then(profile);
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        for t in 0..1500 {
            let mut c = cmd;
            c.x = if t < 300 { 0.6 } else { 0. };
            g.step(c);
            assert!(g.conserved());
        }
        audit(&g);
        (ledger(&g), g.snapshot().robots[0].pose.pos)
    };
    let full = json!({"reaction_jitter": 9, "throttle_variation": 0.3, "aim_error": 0.1,
        "align_delay": {"Fixed": {"value": 40.0}}, "execution": 0.5, "reconsider_ticks": 300,
        "abandon_ticks": 200, "recovery_ticks": 80, "congestion_awareness": 0.9, "risk": 0.1});
    for cmd in [
        Input {
            intake: true,
            ..Default::default()
        },
        Input {
            intake: true,
            fire: true,
            assist: true,
            ..Default::default()
        },
    ] {
        assert_eq!(drive(None, cmd), drive(Some(full.clone()), cmd));
    }
}

// (18) Driver attempt counters survive phase boundaries (the bot memory does not): across two
// Drive phases the k-th decision still uses the k-th DRIVER_REACTION draw. The decision the
// boundary forces early is the only gap that differs.
#[test]
fn driver_draws_continue_across_phases() {
    let mut s = cycle(8);
    s.phases[0].ticks = 700;
    let mut second = s.phases[0].clone();
    second.id = "second".into();
    s.phases.push(second);
    s.robots[0].driver = profile(json!({"reaction_jitter": 6}));
    let mut g = Game::new(s, 42, None).unwrap();
    let mut decisions = vec![];
    while !g.done() {
        let r = report(&g, 0);
        if decisions.last() != Some(&r.decided) {
            decisions.push(r.decided);
        }
        step(&mut g);
    }
    audit(&g);
    let boundary = decisions.iter().position(|&t| t == 700).unwrap();
    assert!(boundary > 40);
    for (k, w) in decisions.windows(2).enumerate() {
        let u = random::unit(42, random::DRIVER_REACTION, 0, k as u32);
        let hold = 10 + ((u * 7.) as u32).min(6);
        if k + 1 == boundary {
            assert!(w[1] - w[0] <= hold, "the boundary only cuts a hold short");
        } else {
            assert_eq!(w[1] - w[0], hold, "decision {k}");
        }
    }
    assert!(decisions.len() > boundary + 40);
}

// Reviewer additions (adversarial review of the driver-bots stage).

/// Every objective robot 0's driver abandoned during the match, with the tick it was seen.
fn abandon_log(g: &mut Game) -> Vec<(u32, String)> {
    let mut log = vec![];
    let mut last: Vec<(String, u32)> = vec![];
    while !g.done() {
        step(g);
        let now = report(g, 0).abandoned;
        for a in &now {
            if !last.contains(a) {
                log.push((g.tick, a.0.clone()));
            }
        }
        last = now;
    }
    audit(g);
    log
}

// (19) A pause after a failure is the driver's own hesitation, not a stalled objective: with
// recovery_ticks longer than abandon_ticks and a 50% intake on an open floor, nothing is
// abandoned during a pause and the match is exactly the one without abandon_ticks. A missed
// piece can be nudged against a wall; an objective given up after the bot then really stalls
// there (it backs out, "Recover") is a real stall, as in (20).
#[test]
fn a_recovery_pause_never_counts_as_a_stalled_objective() {
    let mk = |extra: Option<u32>| {
        let mut s = cycle(12);
        s.robots[0].reliability =
            Some(serde_json::from_value(json!({"intake_success": 0.5})).unwrap());
        let mut v = json!({"recovery_ticks": 300});
        if let Some(n) = extra {
            v["abandon_ticks"] = json!(n);
        }
        s.robots[0].driver = profile(v);
        Game::new(s, 42, None).unwrap()
    };
    let mut plain = mk(None);
    assert!(abandon_log(&mut plain).is_empty());
    let mut both = mk(Some(100));
    let (mut stalled, mut paused_abandons) = (None, vec![]);
    let mut last: Vec<(String, u32)> = vec![];
    while !both.done() {
        step(&mut both);
        if both.snapshot().robots[0].controller == "Recover" {
            stalled = Some(both.tick);
        }
        let now = report(&both, 0).abandoned;
        for a in now.iter().filter(|a| !last.contains(a)) {
            if stalled.is_none_or(|s| both.tick > s + 100) {
                paused_abandons.push((both.tick, a.0.clone()));
            }
        }
        last = now;
    }
    audit(&both);
    assert_eq!(paused_abandons, vec![]);
    assert!(
        count(&both, "Intake miss") >= 2,
        "the pause must actually happen"
    );
    assert_eq!(ledger(&plain), ledger(&both));
}

// (20) Progress is only observed at decisions. A hold as long as abandon_ticks (reaction 50
// plus up to 50 of jitter against abandon_ticks 50) must not abandon objectives the bot is
// closing on: the match is the one without the field. (Before the review fix the bot dropped
// its goal between two decisions while it was still driving to it.)
// The only abandonment is a real stall: near the end the bot overshoots past the goal to a
// stand-off at the field edge, where it is pinned against the wall and cannot turn.
#[test]
fn a_hold_longer_than_abandon_ticks_does_not_abandon_reachable_objectives() {
    let mk = |abandon: bool| {
        let mut s = cycle(8);
        s.phases[0].ticks = 2500;
        s.robots[0].bot = policy(50);
        let mut v = json!({"reaction_jitter": 50});
        if abandon {
            v["abandon_ticks"] = json!(50);
        }
        s.robots[0].driver = profile(v);
        Game::new(s, 42, None).unwrap()
    };
    let mut plain = mk(false);
    abandon_log(&mut plain);
    let mut short = mk(true);
    let log = abandon_log(&mut short);
    assert!(
        log.len() <= 1 && log.iter().all(|(t, _)| *t > 2400),
        "{log:?}"
    );
    assert!(count(&short, "Entry basket") >= 3);
    assert_eq!(ledger(&plain), ledger(&short));
}

// (21) reaction_jitter 0 adds nothing to the hold, so it is the same as an absent jitter, also
// for the controller gains (which a profiled bot limits by its hold, section 4 of the notes).
// With reaction 35 the hold lag does limit the heading gain, so this is not vacuous.
#[test]
fn zero_reaction_jitter_is_the_same_as_none() {
    let run_with = |v: Value| {
        let mut s = cycle(8);
        s.robots[0].bot = policy(35);
        s.robots[0].driver = profile(v);
        let g = play(s, 42);
        (ledger(&g), count(&g, "Entry basket"))
    };
    let base = run_with(json!({"risk": 0.5}));
    assert_eq!(base, run_with(json!({"risk": 0.5, "reaction_jitter": 0})));
    assert_ne!(
        base.0,
        run_with(json!({"risk": 0.5, "reaction_jitter": 10})).0
    );
    assert!(base.1 >= 4, "{base:?}");
}

// (22) Failures that happen while a human (or a route, or a Coast phase) drives the robot are
// not the driver's: when the profile takes over it does not start with a hesitation.
#[test]
fn failures_before_the_profile_drives_do_not_start_a_pause() {
    let mut s = cycle(4);
    s.robots[0].reliability = Some(serde_json::from_value(json!({"intake_success": 0.0})).unwrap());
    s.robots[0].driver = profile(json!({"recovery_ticks": 300}));
    s.robots[0].start = [1.2, 1.0, 0.];
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    // The human drives over the first ball with the intake on: every attempt misses.
    for _ in 0..120 {
        g.step(Input {
            x: 0.5,
            intake: true,
            ..Default::default()
        });
        assert!(g.conserved());
    }
    assert!(count(&g, "Intake miss") > 0, "{:?}", g.ledger);
    let misses = count(&g, "Intake miss");
    g.human = None;
    // The first decision of the bot: no pause carried over from the human's misses.
    step(&mut g);
    let r = report(&g, 0);
    assert_eq!(r.decided, g.tick - 1);
    assert_eq!(r.hesitation_remaining, 0, "{r:?}");
    // Its own misses do pause it.
    while count(&g, "Intake miss") == misses && g.tick < 1500 {
        step(&mut g);
    }
    run(&mut g, 15);
    assert!(report(&g, 0).hesitation_remaining > 0);
}

// Automation off: a profiled bot lines each station up by hand, a dwell drawn before the usual
// one (the driver's align_delay, or the uncalibrated fallback when it has none). On is unchanged.
#[test]
fn a_bot_without_auto_align_lines_up_its_first_placement_by_hand() {
    let first = |align: Option<bool>| {
        let mut s = season("stack");
        for r in s.robots.iter_mut() {
            r.bot = policy(10);
            r.driver = profile(json!({"aim_error": 0.0}));
            if r.equipment.as_ref().is_none_or(|e| e.place) {
                r.auto_align = align;
            }
        }
        let g = play(s, 42);
        let tick = g
            .ledger
            .iter()
            .find(|e| e.kind.starts_with("Place"))
            .map(|e| e.tick);
        (tick, hash(&serde_json::to_vec(&g.ledger).unwrap()))
    };
    let (on, ledger) = first(None);
    let (off, _) = first(Some(false));
    let (on, off) = (
        on.expect("a placement with automation"),
        off.expect("a placement without"),
    );
    // The fallback dwell is at least 15 ticks.
    assert!(off >= on + 15, "on {on}, off {off}");
    // Switched on explicitly is the default.
    assert_eq!(first(Some(true)).1, ledger);
}

// (15) pacing: while its goal is open the driver tops up the hopper before shooting and then
// empties it, instead of shooting each ball as it is picked up. Pacing is the default; the same
// profile with pacing false: the legacy single-ball cycle.
#[test]
fn pacing_fills_the_hopper_before_shooting_and_then_empties_it() {
    let run_with = |pacing: Option<bool>| {
        let mut s = cycle(16);
        s.robots[0].driver = profile(match pacing {
            Some(p) => json!({"reaction_jitter": 0, "pacing": p}),
            None => json!({"reaction_jitter": 0}),
        });
        let mut g = Game::new(s, 42, None).unwrap();
        let mut most = 0;
        while !g.done() {
            step(&mut g);
            most = most.max(g.snapshot().robots[0].inventory.len());
        }
        audit(&g);
        (most, count(&g, "Entry basket"), count(&g, "Pickup"))
    };
    let (single, paced) = (run_with(Some(false)), run_with(Some(true)));
    println!("most held, entries, pickups: without {single:?}, pacing {paced:?}");
    assert_eq!(single.0, 1, "{single:?}");
    assert_eq!(paced.0, 4, "{paced:?}");
    assert!(paced.1 > single.1, "{paced:?} {single:?}");
    assert_eq!(run_with(None), paced, "unset paces");
}

// (16) pacing: the driver keeps scoring until the time left is what the drive to the bar and
// the pull need (twice over, plus 5 s), instead of leaving when the climb phase opens. It
// still finishes the climb.
#[test]
fn pacing_leaves_for_the_climb_late_and_still_finishes_it() {
    let run_with = |pacing: bool| {
        let mut s: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
        s.robots[2].driver = profile(json!({"reaction_jitter": 0, "pacing": pacing}));
        let endgame: u32 = s.phases.iter().take(6).map(|p| p.ticks).sum();
        let g = play(s, 42);
        let after = |kind: &str| {
            g.ledger
                .iter()
                .filter(|e| e.robot == Some(2) && e.tick > endgame && e.kind.starts_with(kind))
                .count()
        };
        let latch = g
            .ledger
            .iter()
            .find(|e| e.robot == Some(2) && e.tick > endgame && e.kind.starts_with("Latch "))
            .map(|e| e.tick - endgame);
        (latch, after("Climb "), after("Pickup"))
    };
    let (early, late) = (run_with(false), run_with(true));
    println!(
        "latch tick into endgame, climbs, pickups in endgame: without {early:?}, pacing {late:?}"
    );
    assert_eq!((early.1, late.1), (1, 1));
    assert!(
        late.0.unwrap() > early.0.unwrap() + 500,
        "{late:?} {early:?}"
    );
    assert!(late.2 > early.2, "{late:?} {early:?}");
}
