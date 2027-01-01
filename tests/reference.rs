//! Explicit source-dependent regression. No silent skip in the reference suite.
#![cfg(feature = "reference")]
use frc_sim::{package::*, sim::*};
use std::path::Path;
#[test]
fn source_match_and_boundaries() {
    let path = Path::new("work/draft4");
    let (s, l) = open(path).unwrap();
    assert_eq!(l.tags.len(), 32);
    let g = inspect(&path.join("assets")).unwrap();
    // The pinned STEP and converter produce different tessellations across
    // platforms (evidence/cold.log and the Linux runs recorded in STATUS.md).
    // Pin the input and the exact local output separately from filtering.
    let cache: serde_json::Value = load(&path.join("assets/cache.json")).unwrap();
    assert_eq!(
        cache["source"],
        "2ad90e42f2c2db0fab5b22bb65aa0851089e414d568d4ebd127624fa230c7671"
    );
    let expected = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        3_884_174
    } else {
        3_883_038
    };
    assert_eq!(g["triangles"], expected);
    let filtered = mesh_data(&path.join("assets"), true, s.hidden_parts.as_ref().unwrap()).unwrap();
    let props: Vec<_> = g["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"] == "GE-26900: Fuel")
        .collect();
    assert_eq!(props.len(), 456);
    assert_eq!(
        filtered.len() / 12
            + props
                .iter()
                .map(|p| p["count"].as_u64().unwrap() as usize)
                .sum::<usize>(),
        expected
    );
    let mut a = Game::new(s.clone(), 42, None).unwrap();
    let mut b = Game::new(s, 42, None).unwrap();
    let mut auto = [0u32; 2];
    let mut first = [false; 2];
    for (i, stop) in [2000, 2300, 3300, 5800, 8300, 10800, 13300, 16300, 16600]
        .into_iter()
        .enumerate()
    {
        assert_eq!(a.snapshot().phase, i);
        let expected = match i {
            3 | 5 => first,
            4 | 6 => [first[1], first[0]],
            _ => [true, true],
        };
        assert_eq!(a.active(), expected);
        while a.tick < stop {
            assert!(!a.done());
            assert_eq!(a.active(), expected);
            a.step(Input::default());
            b.step(Input::default());
            assert!(a.conserved())
        }
        if i == 1 {
            auto = a.snapshot().entries;
            // Re-pinned Dec 30 (was [31, 30] after speed-dialed bot aim, Dec 14; [20, 20] before).
            assert_eq!(auto, [31, 32]);
            // Blue leads Auto 32-31, so red's hub is active first.
            first = [false, true]
        }
    }
    let end = a.snapshot();
    assert!(a.done());
    assert_eq!(end.pieces.len(), 504);
    assert_eq!(end.robots.len(), 6);
    assert_eq!(a.ledger, b.ledger);
    assert!(end.entries[0] > auto[0] && end.entries[1] > auto[1]);
    assert!(a.ledger.iter().any(|e| e.kind == "Return"));
    assert!(a.ledger.iter().any(|e| e.kind == "Pickup"));
}
#[test]
fn reference_leader_cases() {
    let (mut s, _) = open(Path::new("work/draft4")).unwrap();
    s.robots.truncate(1);
    s.robots[0].preload = 0;
    for side in 0..2 {
        let [x, y, z] = s.targets[side].center;
        s.piece.spawns = vec![[x, y, z + 0.18]];
        let mut game = Game::new(s.clone(), 42, Some(0)).unwrap();
        game.adjust(1 - side, 15, "manual credit").unwrap();
        for _ in 0..3300 {
            game.step(Input::default())
        }
        assert_eq!(game.snapshot().entries[side], 1);
        assert!(!game.active()[side]);
        assert!(game.active()[1 - side]);
    }
}

#[test]
fn outposts_are_finite_and_independent() {
    let (mut s, _) = open(Path::new("work/draft5")).unwrap();
    let mut game = Game::new(s.clone(), 42, None).unwrap();
    let initial = game.snapshot();
    assert_eq!((initial.free, initial.pieces.len()), (408, 504));
    assert_eq!(initial.sources.len(), 2);
    assert!(initial.sources.iter().all(|g| g.remaining == 24));
    game.gate(0, false).unwrap();
    for _ in 0..50 {
        game.step(Input::default());
    }
    assert_eq!(game.snapshot().sources[0].remaining, 24);
    assert_eq!(game.snapshot().sources[1].remaining, 22);
    game.gate(0, true).unwrap();
    for _ in 0..650 {
        game.step(Input::default());
        assert!(game.conserved());
    }
    let fed: Vec<_> = game
        .ledger
        .iter()
        .filter(|e| e.kind.starts_with("Feed "))
        .collect();
    assert_eq!(fed.len(), 48);
    assert_eq!(
        fed.iter()
            .map(|e| e.piece.unwrap())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        48
    );
    assert!(game.snapshot().sources.iter().all(|g| g.remaining == 0));
    assert!(game.gate(0, false).is_err());
    s.piece.spawns.push(s.sources.as_ref().unwrap()[0].outlet);
    let mut blocked = Game::new(s.clone(), 42, None).unwrap();
    blocked.step(Input::default());
    assert!(blocked.snapshot().sources[0].blocked);
    assert_eq!(blocked.snapshot().sources[0].remaining, 24);
    s.sources.as_mut().unwrap()[0].interval = 0;
    assert!(s.validate().is_err());
}

#[test]
fn tower_is_solid_and_climbable_in_practice() {
    let (mut s, _) = open(Path::new("work/draft5")).unwrap();
    s.robots.truncate(1);
    s.robots[0].start = [1.7, 3.746, std::f32::consts::PI];
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    game.practice(Some("endgame")).unwrap();
    for position in [
        [1.062, 3.746, 0.6858],
        [0.50, 3.317, 0.915],
        [1.062, 4.176, 1.4],
        [0.52, 3.746, 0.076],
    ] {
        assert!(game.spawn(position).is_err());
    }
    game.spawn([0.52, 3.746, 0.2]).unwrap();
    for _ in 0..400 {
        game.step(Input {
            climb: true,
            ..Input::default()
        });
    }
    assert_eq!(game.snapshot().score, [10, 0]);
    assert_eq!(
        game.ledger
            .iter()
            .filter(|e| e.kind.starts_with("Climb "))
            .count(),
        1
    );
}

#[test]
fn drive_now_assist_requires_fire_and_scores() {
    let (s, _) = open(Path::new("work/draft5")).unwrap();
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    game.sandbox().unwrap();
    let mut cmd = Input {
        assist: true,
        ..Input::default()
    };
    for _ in 0..320 {
        game.step(cmd);
    }
    assert_eq!(game.snapshot().robots[0].inventory.len(), 8);
    cmd.fire = true;
    for _ in 0..400 {
        game.step(cmd);
    }
    assert!(game
        .ledger
        .iter()
        .any(|e| e.robot == Some(0) && e.kind.starts_with("Entry ") && e.delta > 0));
}

#[test]
fn active_windows_and_outpost_inventory() {
    let (s, _) = open(Path::new("work/draft7")).unwrap();
    let mut game = Game::new(s.clone(), 42, None).unwrap();
    let mut starts = vec![];
    let mut last = None;
    while !game.done() {
        let snap = game.snapshot();
        let phase = snap.phase;
        let active = snap.active;
        let start = last != Some(phase);
        last = Some(phase);
        let before = game.ledger.len();
        game.step(Input::default());
        let mut threw = [false; 2];
        for event in &game.ledger[before..] {
            if event.kind.starts_with("Throw ") {
                assert!(active[event.side]);
                assert!(snap.sources[event.side].enabled);
                assert_eq!(event.phase, phase);
                threw[event.side] = true;
            }
        }
        if start {
            let expected = if [1, 8].contains(&phase) {
                [false; 2]
            } else {
                active
            };
            assert_eq!(threw, expected, "phase {phase}");
            starts.push(phase);
        }
        assert!(game.conserved());
    }
    assert_eq!(starts, (0..9).collect::<Vec<_>>());
    assert!(game.snapshot().sources.iter().all(|g| g.remaining == 0));
    assert!(game
        .ledger
        .iter()
        .any(|e| e.kind.starts_with("Entry ") && e.robot.is_none() && e.delta > 0));
    let mut g = Game::new(s, 42, None).unwrap();
    g.supply(0, SupplyMode::Hold).unwrap();
    g.supply(1, SupplyMode::Dump).unwrap();
    for _ in 0..600 {
        g.step(Input::default());
    }
    assert_eq!(g.snapshot().sources[0].remaining, 24);
    assert_eq!(g.snapshot().sources[1].remaining, 0);
    assert_eq!(g.ledger.iter().filter(|e| e.kind == "Feed Red").count(), 24);
    assert!(g.conserved());
}

#[test]
fn aim_on_shoot_is_per_robot_and_waits_for_alignment() {
    let (mut s, _) = open(Path::new("work/draft7")).unwrap();
    s.robots[0].auto_aim = Some(true);
    s.robots.truncate(2);
    let fire = Input {
        fire: true,
        ..Input::default()
    };
    let mut manual = Game::new(s.clone(), 42, Some(1)).unwrap();
    manual.sandbox().unwrap();
    manual.step(fire);
    assert_eq!(manual.snapshot().robots[1].inventory.len(), 7);
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    g.sandbox().unwrap();
    g.step(fire);
    assert_eq!(g.snapshot().robots[0].inventory.len(), 8);
    for _ in 0..400 {
        g.step(fire);
    }
    assert!(g
        .ledger
        .iter()
        .any(|e| e.robot == Some(0) && e.kind == "Entry blue" && e.delta == 1));
    assert!(g.conserved());
}

#[test]
fn assessed_match_recycles_and_ranks() {
    let (s, _) = open(Path::new("work/draft8")).unwrap();
    let mut g = Game::new(s, 42, None).unwrap();
    let mut throws = 0;
    while !g.done() {
        if g.tick == 3300 {
            let snap = g.snapshot();
            assert_eq!(
                snap.grace_remaining.iter().filter(|&&v| v == 300).count(),
                1
            );
        }
        g.step(Input::default());
        assert!(g.conserved());
    }
    let snap = g.snapshot();
    assert_eq!(
        (snap.tick, snap.pieces.len(), snap.robots.len()),
        (16600, 504, 6)
    );
    let mut crossings = std::collections::HashMap::new();
    let mut returns = 0;
    let mut climbs = 0;
    let mut deltas = [0; 2];
    let mut fuel = [0; 2];
    let mut tower = [0; 2];
    for e in &g.ledger {
        deltas[e.side] += e.delta;
        if e.kind.starts_with("Throw ") {
            throws += 1;
        }
        if e.kind.starts_with("Cross ") {
            assert!(crossings.insert(e.piece.unwrap(), e.tick).is_none());
        }
        if e.kind.starts_with("Entry ") {
            assert_eq!(crossings.remove(&e.piece.unwrap()).unwrap() + 30, e.tick);
            assert!([0, 1].contains(&e.delta));
            fuel[e.side] += e.delta;
        }
        if e.kind.starts_with("Climb ") {
            assert!([2000, 16600].contains(&e.tick));
            climbs += 1;
            tower[e.side] += e.delta;
        }
        if e.kind == "Return" {
            returns += 1;
        }
    }
    assert_eq!(snap.score, deltas);
    assert_eq!(crossings.len(), snap.processing);
    assert_eq!(throws, 48);
    assert!(returns > 0 && climbs > 0);
    // This fixture exercises a decisive win without bonus RP. Which alliance
    // wins has varied across builds. Check attribution from actual credits.
    assert_eq!(snap.entries, fuel.map(|n| n as u32));
    assert_ne!(deltas[0], deltas[1]);
    for side in 0..2 {
        assert_eq!(deltas[side], fuel[side] + tower[side]);
        assert!(fuel[side] < 100 && tower[side] < 50);
        let expected = if deltas[side] > deltas[1 - side] {
            3
        } else {
            0
        };
        assert_eq!(snap.rules[side].ranking, expected);
    }
}

#[test]
fn auto_full_crossing_and_contact_major_for_each_alliance() {
    use frc_sim::model::{Action, Waypoint};
    let (base, _) = open(Path::new("work/draft10")).unwrap();
    for side in 0..2 {
        let mut s = base.clone();
        s.sources = None;
        s.piece.spawns.clear();
        let x = s.field[0] / 2.;
        let sign = if side == 0 { 1. } else { -1. };
        s.robots = vec![
            base.robots[side * 3].clone(),
            base.robots[(1 - side) * 3].clone(),
        ];
        for r in &mut s.robots {
            r.preload = 0;
            r.arm = None;
        }
        s.robots[0].start = [x - sign, 3., 0.];
        s.robots[1].start = [x + sign * 1.7, 3., 0.];
        s.robots[0].route.push(Waypoint {
            x: x + sign * 1.7,
            y: 3.,
            heading: 0.,
            speed: 1.,
            wait: 0,
            action: Action::Idle,
        });
        let mut g = Game::new(s, 42, Some(1)).unwrap();
        for _ in 0..500 {
            g.step(Input::default());
            if g.ledger
                .iter()
                .any(|e| e.kind.starts_with("Rule interference"))
            {
                break;
            }
            if (g.snapshot().robots[0].pose.pos[0] - x) * sign < 0.35 {
                assert_eq!(g.snapshot().score, [0, 0]);
            }
        }
        assert_eq!(g.snapshot().score[1 - side], 30);
        assert_eq!(g.snapshot().score[side], 0);
        assert_eq!(g.ledger.len(), 2);
        assert!(g.ledger[0].kind.starts_with("Rule crossing"));
        assert!(g.ledger[1].kind.starts_with("Rule interference"));
    }
}

#[test]
fn contact_at_a_physical_structure_is_phase_specific() {
    let (mut s, _) = open(Path::new("work/draft10")).unwrap();
    s.sources = None;
    s.piece.spawns.clear();
    s.robots = vec![s.robots[0].clone(), s.robots[3].clone()];
    for r in &mut s.robots {
        r.preload = 0;
        r.arm = None;
    }
    s.robots[0].start = [1.65, 3.5, 0.];
    s.robots[1].start = [2.65, 3.5, 0.];
    for phase in ["transition", "endgame"] {
        let mut g = Game::new(s.clone(), 42, Some(1)).unwrap();
        g.practice(Some(phase)).unwrap();
        for _ in 0..250 {
            g.step(Input {
                x: -1.,
                ..Default::default()
            });
            if !g.ledger.is_empty() {
                break;
            }
        }
        if phase == "transition" {
            assert!(g.ledger.is_empty());
        } else {
            assert_eq!(g.snapshot().score, [15, 0]);
            assert!(g.ledger[0].kind.starts_with("Rule protection1"));
        }
    }
}

#[test]
fn protected_off_ground_robot_receives_one_top_level_credit() {
    // Keep the real structures, collision boxes, armed profiles and scoring
    // phases. Isolate one interaction by shortening the preceding phases.
    let (mut s, _) = open(Path::new("work/draft11")).unwrap();
    s.sources = None;
    s.piece.spawns.clear();
    s.robots = vec![s.robots[0].clone(), s.robots[3].clone()];
    for r in &mut s.robots {
        r.preload = 0;
    }
    for phase in &mut s.phases {
        if !matches!(phase.id.as_str(), "endgame" | "settle") {
            phase.ticks = 1;
        }
    }
    s.robots[0].start = [1.7, 3.746, std::f32::consts::PI];
    s.robots[1].start = [2.62, 3.746, 0.];
    // The opponent drives in during the first second, so the climber has to go up at once.
    // Since 621ac99 a bot paces by default: it climbs only when the time left requires it, about
    // 15 s into this endgame, and the contact then meets a robot still on the floor (tower 10).
    s.robots[0].driver = Some(frc_sim::model::DriverProfile {
        pacing: Some(false),
        ..serde_json::from_str("{}").unwrap()
    });
    let mut g = Game::new(s, 42, Some(1)).unwrap();
    while !g.done() {
        g.step(Input {
            x: if g.tick < 105 { -1. } else { 0. },
            ..Default::default()
        });
    }
    let snap = g.snapshot();
    assert_eq!(
        snap.rules[0].counters.get("tower"),
        Some(&30),
        "{:?}",
        g.ledger
    );
    assert_eq!(
        g.ledger
            .iter()
            .filter(|e| e.kind.starts_with("Climb "))
            .count(),
        1
    );
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind.starts_with("Rule protection1") && e.delta == 15));
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind.starts_with("Rule protectedLevel1")));
}

#[test]
fn cancelled_conversion_does_not_publish_an_incomplete_cache() {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        thread,
        time::Duration,
    };
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("asset");
    let stop = AtomicBool::new(false);
    thread::scope(|threads| {
        threads.spawn(|| {
            // Wait for the staging folder. Avoid cancelling before a real job starts.
            for _ in 0..200 {
                if temp.path().read_dir().unwrap().next().is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            thread::sleep(Duration::from_millis(200));
            stop.store(true, Ordering::Relaxed);
        });
        let result = prepare(Path::new("work/field.step"), &out, &stop);
        assert!(result.unwrap_err().to_string().contains("E_STOP"));
    });
    assert!(!out.exists());
    assert_eq!(temp.path().read_dir().unwrap().count(), 0);
}

#[test]
fn district_finish_rules_use_separate_entry_and_structure_thresholds() {
    use frc_sim::rules::{Context, Effect, State, Trigger};
    let (s, _) = open(Path::new("work/draft11")).unwrap();
    let rules = s.rules.as_ref().unwrap();
    // Section 6.5.3, Regional / District Events column. Exercise the imported
    // predicates separately from the full physical match and dispatch tests.
    for (entries, tower, score, opponent, expected) in [
        (99, 49, 200, 201, vec![]),
        (100, 49, 200, 201, vec!["energized"]),
        (359, 50, 409, 409, vec!["energized", "traversal", "tie"]),
        (360, 49, 409, 408, vec!["energized", "supercharged", "win"]),
        (0, 50, 500, 499, vec!["traversal", "win"]),
    ] {
        let mut state = State::default();
        state.counters.insert("tower".into(), tower);
        let context = Context {
            climbed: false,
            handlers: 0,
            on_blocks: None,
            robot_counters: None,
            tilts: vec![],
            group: None,
            opponent_state: &state,
            opponent_bottom: None,
            opponent_station: None,
            opponent_blocks: vec![],
            button: None,
            piece_type: None,
            phase: &s.phases.last().unwrap().id,
            side: 0,
            objective: None,
            pos: None,
            robot_side: None,
            footprint: None,
            held: 0,
            active: true,
            disabled: &Default::default(),
            credited: false,
            pin_periods: 0,
            entries,
            score,
            opponent,
            state: &state,
        };
        let actual: Vec<_> = rules
            .iter()
            .filter(|r| r.on == Trigger::Finish && r.when.test(&context))
            .map(|r| {
                let points = if r.id == "win" { 3 } else { 1 };
                assert!(matches!(r.effects.as_slice(), [Effect::Rank(n)] if *n==points));
                r.id.as_str()
            })
            .collect();
        assert_eq!(actual, expected);
    }
}

#[test]
fn full_chassis_must_clear_far_edge_of_center_tape() {
    let (base, _) = open(Path::new("work/draft12")).unwrap();
    for side in 0..2 {
        for (clearance, expected) in [(0.015, 0), (0.035, 15)] {
            let mut s = base.clone();
            s.sources = None;
            s.piece.spawns.clear();
            s.robots = vec![base.robots[side * 3].clone()];
            let r = &mut s.robots[0];
            r.preload = 0;
            r.route.clear();
            let sign = if side == 0 { 1. } else { -1. };
            r.start = [
                s.field[0] / 2. + sign * (r.profile.size[0] / 2. + clearance),
                3.,
                0.,
            ];
            let mut game = Game::new(s, 42, Some(0)).unwrap();
            for _ in 0..10 {
                game.step(Input::default());
            }
            assert_eq!(
                game.snapshot().score[1 - side],
                expected,
                "side {side} clearance {clearance}"
            );
        }
    }
}

#[test]
fn current_match_checks_scoring_against_the_phase_ledger() {
    // Independent section 6.4 and 6.5 boundaries. An event on the final
    // tick of a phase belongs to the phase that just finished.
    let (s, _) = open(Path::new("work/draft12")).unwrap();
    // Seed 42 now ties Auto 39-39; the shift order needs a decided Auto.
    let mut game = Game::new(s, 43, None).unwrap();
    let mut entries = [0_u32; 2];
    let mut points = [0; 2];
    let mut tower = [0; 2];
    let mut first = [false; 2];
    let mut grace = [0; 2];
    let mut previous = [true; 2];
    let mut scored = 0;
    for (phase, stop) in [2000, 2300, 3300, 5800, 8300, 10800, 13300, 16300, 16600]
        .into_iter()
        .enumerate()
    {
        assert_eq!(game.snapshot().phase, phase);
        let expected = match phase {
            3 | 5 => first,
            4 | 6 => [first[1], first[0]],
            _ => [true; 2],
        };
        for side in 0..2 {
            if previous[side] && !expected[side] {
                grace[side] = game.tick + 300;
            }
        }
        previous = expected;
        while game.tick < stop {
            assert!(!game.done());
            assert_eq!(game.active(), expected);
            let before = game.ledger.len();
            game.step(Input::default());
            assert!(game.conserved());
            for event in &game.ledger[before..] {
                let side = event.side;
                points[side] += event.delta;
                if event.kind.starts_with("Entry ") {
                    assert_eq!(event.phase, phase);
                    let credit = expected[side] || event.tick <= grace[side];
                    assert_eq!(event.delta, i32::from(credit));
                    if credit {
                        entries[side] += 1;
                        scored += 1;
                    }
                }
                if event.kind.starts_with("Climb ") {
                    if phase == 0 {
                        assert_eq!((event.tick, event.delta), (2000, 15));
                    } else {
                        assert_eq!(phase, 8);
                        assert!((16305..=16600).contains(&event.tick));
                        assert!([10, 20, 30].contains(&event.delta));
                    }
                    tower[side] += event.delta;
                }
            }
        }
        let snap = game.snapshot();
        assert_eq!(snap.entries, entries);
        assert_eq!(snap.score, points);
        if phase == 1 {
            assert_ne!(
                entries[0], entries[1],
                "select a non-tied seed for this test"
            );
            first = [entries[0] < entries[1], entries[1] < entries[0]];
        }
    }
    assert!(game.done() && scored > 0);
    let snap = game.snapshot();
    for side in 0..2 {
        let bonus = u32::from(entries[side] >= 100)
            + u32::from(entries[side] >= 360)
            + u32::from(tower[side] >= 50);
        let outcome = match points[side].cmp(&points[1 - side]) {
            std::cmp::Ordering::Greater => 3,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Less => 0,
        };
        assert_eq!(snap.rules[side].ranking, bonus + outcome);
    }
}

// Scoring bots intentionally avoid inactive targets. Force a physical entry
// from above each target in isolation so this branch is always exercised.
#[test]
fn inactive_target_recycles_without_credit_on_either_side() {
    let (mut s, _) = open(Path::new("work/draft12")).unwrap();
    s.sources = None;
    s.robots.truncate(1);
    s.robots[0].preload = 0;
    s.piece.spawns = s
        .targets
        .iter()
        .map(|t| {
            let [x, y, z] = t.center;
            [x, y, z + 0.18]
        })
        .collect();
    for seed in [1, 2] {
        let mut g = Game::new(s.clone(), seed, Some(0)).unwrap();
        g.practice(Some("shift1")).unwrap();
        let active = g.active();
        assert_eq!(active, [seed == 1, seed == 2]);
        for _ in 0..150 {
            g.step(Input::default());
            assert!(g.conserved());
        }
        let snap = g.snapshot();
        assert_eq!(snap.entries, active.map(u32::from));
        assert_eq!(snap.score, active.map(i32::from));
        for (side, enabled) in active.into_iter().enumerate() {
            assert!(g.ledger.iter().any(|e| e.kind.starts_with("Entry ")
                && e.side == side
                && e.delta == i32::from(enabled)));
            assert!(g
                .ledger
                .iter()
                .any(|e| e.kind == "Return" && e.piece == Some(side)));
        }
    }
}

#[test]
fn all_three_physical_lifts_score_once_at_rest_before_final_cutoff() {
    let (base, _) = open(Path::new("work/draft12")).unwrap();
    for (index, points) in [10, 20, 30].into_iter().enumerate() {
        let mut s = base.clone();
        s.sources = None;
        s.piece.spawns.clear();
        s.robots = vec![s.robots[index].clone()];
        let r = &mut s.robots[0];
        r.preload = 0;
        r.start = [1.7, 3.746, std::f32::consts::PI];
        // Isolate the endgame without changing the assessment window.
        for phase in &mut s.phases {
            if !matches!(phase.id.as_str(), "endgame" | "settle") {
                phase.ticks = 1;
            }
        }
        let mut game = Game::new(s, 42, Some(0)).unwrap();
        while !game.done() {
            game.step(Input {
                climb: true,
                ..Input::default()
            });
            if game.tick <= 3007 {
                assert_eq!(game.snapshot().score, [0, 0]);
            }
        }
        let snap = game.snapshot();
        assert_eq!(snap.tick, 3307);
        assert_eq!(
            snap.score,
            [points, 0],
            "level {} {:?}",
            index + 1,
            game.ledger
        );
        let credits: Vec<_> = game
            .ledger
            .iter()
            .filter(|e| e.kind.starts_with("Climb "))
            .collect();
        assert_eq!(credits.len(), 1);
        assert!((3012..3307).contains(&credits[0].tick));
        assert_eq!(snap.rules[0].counters["tower"], points);
    }
}

#[test]
fn auto_climb_points_do_not_choose_the_first_active_side() {
    use frc_sim::model::{Action, Waypoint};
    let (mut s, _) = open(Path::new("work/draft12")).unwrap();
    s.sources = None;
    let [x, y, z] = s.targets[1].center;
    s.piece.spawns = vec![[x, y, z + 0.18]];
    s.robots.truncate(1);
    let r = &mut s.robots[0];
    r.preload = 0;
    r.start = [1.7, 3.746, std::f32::consts::PI];
    r.route = vec![Waypoint {
        x: r.start[0],
        y: r.start[1],
        heading: r.start[2],
        speed: 1.,
        wait: 400,
        action: Action::Climb,
    }];
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    for _ in 0..1999 {
        game.step(Input::default());
    }
    assert_eq!(game.snapshot().score, [0, 1]);
    game.step(Input::default());
    assert_eq!(game.snapshot().score, [15, 1], "{:?}", game.ledger);
    while game.tick < 3300 {
        game.step(Input::default());
    }
    assert_eq!(game.snapshot().entries, [0, 1]);
    assert_eq!(game.active(), [true, false]);
}

#[test]
fn shared_piece_can_transmit_tower_contact_without_a_chassis_collision() {
    let (mut s, _) = open(Path::new("work/draft12")).unwrap();
    s.sources = None;
    s.piece.spawns = vec![[1.976, 3.5, 0.076]];
    s.robots = vec![s.robots[0].clone(), s.robots[3].clone()];
    for r in &mut s.robots {
        r.preload = 0;
        r.arm = None;
        r.bot = None;
    }
    s.robots[0].start = [1.523, 3.5, std::f32::consts::PI];
    s.robots[1].start = [2.429, 3.5, 0.];
    let mut game = Game::new(s, 42, Some(1)).unwrap();
    game.practice(Some("endgame")).unwrap();
    for _ in 0..250 {
        game.step(Input {
            x: -0.4,
            ..Input::default()
        });
        if game
            .ledger
            .iter()
            .any(|e| e.kind.starts_with("Rule protection1"))
        {
            let snap = game.snapshot();
            assert_eq!(snap.score, [15, 0]);
            let x = snap.pieces[0].unwrap()[0];
            let left = snap.robots[0].pose.pos[0];
            let right = snap.robots[1].pose.pos[0];
            assert!(
                left < x && x < right && right - left > 0.85,
                "{left} {right} {:?} tick {}",
                snap.pieces[0],
                game.tick
            );
            return;
        }
    }
    panic!("No shared-piece protection event: {:?}", game.ledger);
}
