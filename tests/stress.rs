//! Stress probes: games the engine was not shaped around (docs/STRESS_TESTS.md).
//!
//! The fixtures in tests/fixtures/stress are SYNTHETIC probes written by tools/stress/*.py,
//! shaped like FRC 2022 Rapid React and 2023 Charged Up with rough, unchecked dimensions. They
//! are not official seasons and say nothing about those games. They test that the vocabulary
//! can express them, that the gaps are refused where they should be, and that bots keep
//! playing. charged-up-cad.json is the strict probe's rules on geometry measured from FIRST's
//! official 2023 field CAD (the CAD is not in the repository); it is still not an official
//! season. Thresholds are floors well under what the probes score, not pinned results.
//! The engine is not bit-identical across platforms, so floors are summed over seeds where a
//! single seed could sit near one.
use frc_sim::{model::*, sim::*};

fn season(raw: &str) -> Season {
    let s: Season = serde_json::from_str(raw).unwrap();
    s
}
fn play(s: &Season, seed: u32) -> Game {
    let mut g = Game::new(s.clone(), seed, None).unwrap();
    while !g.snapshot().done {
        g.step(Input::default());
        assert!(g.conserved(), "conservation broke at tick {}", g.tick);
    }
    g
}
fn count(g: &Game, side: usize, prefix: &str) -> usize {
    g.ledger
        .iter()
        .filter(|e| e.side == side && e.kind.starts_with(prefix))
        .count()
}

#[test]
fn a_rapid_react_shaped_probe_validates_scores_both_hubs_and_climbs_its_staggered_ladder() {
    let s = season(include_str!("fixtures/stress/rapid-react-probe.json"));
    s.validate().unwrap();
    let g = play(&s, 1);
    for side in 0..2 {
        assert!(
            count(&g, side, "Entry upper") >= 20,
            "side {side} upper entries"
        );
        assert!(count(&g, side, "Rule taxi") >= 1, "side {side} taxi");
    }
    // The traversal rung is 1.8 m across from the low one and out of reach from the floor:
    // only bar-to-bar climbing along the ladder gets there.
    for colour in ["blue", "red"] {
        assert!(
            g.ledger
                .iter()
                .any(|e| e.kind == format!("Climb traversal_{colour}")),
            "no traversal climb for {colour}"
        );
    }
    let again = play(&s, 1);
    assert_eq!(
        serde_json::to_string(&g.ledger).unwrap(),
        serde_json::to_string(&again.ledger).unwrap()
    );
}

/// The probe sets `bot_driver` (the uncalibrated Developing preset) for every bot. It changes
/// play without writing a driver into any robot, and a robot's own driver fields still win.
#[test]
fn a_season_bot_driver_slows_every_bot_without_editing_robots() {
    let s = season(include_str!("fixtures/stress/rapid-react-probe.json"));
    assert!(s.bot_driver.is_some());
    let mut plain = s.clone();
    plain.bot_driver = None;
    let (a, b) = (play(&s, 1), play(&plain, 1));
    assert!(a.season.robots.iter().all(|r| r.driver.is_none()));
    let total = |g: &Game| g.snapshot().score.iter().sum::<i32>();
    assert!(
        total(&a) < total(&b),
        "bot_driver {} vs none {}",
        total(&a),
        total(&b)
    );
    // Robots that bring a whole driver profile play exactly that: their fields win.
    let mut own = s.clone();
    for r in &mut own.robots {
        r.driver = s.bot_driver.clone().map(|mut d| {
            d.label = Some("own".into());
            d.aim_error = Some(0.);
            d
        });
    }
    let mut own_plain = own.clone();
    own_plain.bot_driver = None;
    assert_eq!(
        serde_json::to_string(&play(&own, 1).ledger).unwrap(),
        serde_json::to_string(&play(&own_plain, 1).ledger).unwrap()
    );
}

/// A bot's own driver fields sit over the season's `bot_driver`, so a Compare that changes one
/// driver setting changes only that. It used to create an otherwise empty profile that replaced
/// the whole season profile: setting B1's aim error to the value it already played with moved
/// blue from 224.7 to 267.3 over seeds 1-10.
#[test]
fn one_driver_setting_on_a_bot_keeps_the_rest_of_the_season_driver() {
    use frc_sim::experiment::{self as xp, Inputs};
    let s = season(include_str!("fixtures/stress/rapid-react-probe.json"));
    let base = s.bot_driver.clone().unwrap();
    let slot = s.robots.iter().position(|r| r.bot.is_some()).unwrap();
    let aim = base.aim_error.unwrap() as f64;
    // The value the bot already plays with is no change.
    let same = xp::single_variable(&s, slot, "aim_error", aim, vec![1], None, None);
    assert!(same.unwrap_err().to_string().contains("E_NOCHANGE"));
    // Another value changes only that field.
    let spec = xp::single_variable(&s, slot, "aim_error", 0.12, vec![1], None, None).unwrap();
    spec.validate().unwrap();
    let driver = spec.variant.season.robots[slot].driver.clone().unwrap();
    assert_eq!(driver.aim_error, Some(0.12));
    assert_eq!(driver.reaction_jitter, base.reaction_jitter);
    assert_eq!(driver.execution, base.execution);
    // Provenance names the profile the bot plays with.
    let p = &xp::robot_provenance(&s)[slot];
    assert_eq!(p.inputs, Inputs::Uncertain);
    assert_eq!(p.driver, base.label);
    // In play, a profile with one field set to the season's value is the season's profile.
    let mut one = s.clone();
    one.robots[slot].driver =
        Some(serde_json::from_value(serde_json::json!({"aim_error": aim})).unwrap());
    assert_eq!(
        serde_json::to_string(&play(&one, 1).ledger).unwrap(),
        serde_json::to_string(&play(&s, 1).ledger).unwrap()
    );
}

/// Charged Up modelled with general pieces: a hinged deck with ramp flaps pinned to it (the
/// charge station), Park stations for bots, OnBlock and Level rules for docked and engaged, and
/// a Runs effect for links. It validates strictly and plays; bots dock and balance it, links
/// are counted, and no robot goes over.
#[test]
fn a_charged_up_shaped_probe_with_a_tilting_station_and_links_validates_and_plays() {
    let s = season(include_str!("fixtures/stress/charged-up-strict.json"));
    s.validate().unwrap();
    assert!(s
        .coverage
        .iter()
        .all(|c| c.status != Status::Unsupported || !c.required));
    // Odd-shaped pieces: the cone is a frustum standing on its base, the cube a box.
    assert!(matches!(s.piece.shape, Some(PieceShape::Frustum { .. })));
    assert!(matches!(
        s.extra_pieces.as_ref().unwrap()[0].shape,
        Some(PieceShape::Box { .. })
    ));
    let takes = |id: &str| {
        s.stations
            .iter()
            .flatten()
            .find(|st| st.id == id)
            .and_then(|st| st.piece_type.clone())
    };
    let (mut engaged, mut docked, mut links, mut cones, mut cubes) = (0, 0, 0, 0, 0);
    for seed in 1..=3 {
        let mut g = Game::new(s.clone(), seed, None).unwrap();
        while !g.snapshot().done {
            g.step(Input::default());
            assert!(g.conserved(), "conservation broke at tick {}", g.tick);
            if g.tick.is_multiple_of(50) {
                for (k, r) in g.snapshot().robots.iter().enumerate() {
                    let [x, y, _, _] = r.pose.rotation;
                    assert!(
                        1. - 2. * (x * x + y * y) > 0.7,
                        "seed {seed} robot {k} tipped over at tick {}",
                        g.tick
                    );
                }
            }
        }
        engaged += g
            .ledger
            .iter()
            .filter(|e| e.kind.contains("engaged_") && e.delta > 0)
            .count();
        docked += g
            .ledger
            .iter()
            .filter(|e| e.kind.contains("docked_") && e.delta > 0)
            .count();
        links += g
            .ledger
            .iter()
            .filter(|e| e.kind.contains("Runs(") && e.delta > 0)
            .count();
        for e in g.ledger.iter().filter(|e| e.kind.starts_with("Place ")) {
            match takes(e.kind.split(' ').nth(1).unwrap()).as_deref() {
                Some("cone") => cones += 1,
                Some("cube") => cubes += 1,
                other => panic!("placed at a station taking {other:?}"),
            }
        }
        // The deck moves, and the snapshot carries its pose.
        assert!(!g.snapshot().blocks.is_empty());
    }
    assert!(engaged >= 3, "engaged {engaged} over seeds 1-3");
    assert!(engaged + docked >= 6, "docked {docked} over seeds 1-3");
    assert!(links >= 3, "links awarded {links} times over seeds 1-3");
    // Bots pick up, carry and place both shapes (Linux: 55 cones and 43 cubes over seeds 1-3).
    assert!(
        cones >= 15 && cubes >= 15,
        "placed {cones} cones and {cubes} cubes"
    );
}

/// Charged Up's nodes sit over the grid's base, so the usual stand-off (half a chassis plus
/// 0.14 m from the node) is inside a fixed part. Bots used to drive at that point all match
/// holding their piece: exactly 4 placements an alliance in every seed, 12 over three seeds.
/// They now stand farther out within the arm's reach. The engine is not bit-identical across
/// platforms (Linux gave 34 and 46 over seeds 1-3, Windows fewer), so the floor is summed over
/// three seeds and sits well above the frozen behaviour rather than near a measured result.
#[test]
fn bots_work_nodes_set_back_behind_a_low_base() {
    let s = season(include_str!("fixtures/stress/charged-up-sandbox.json"));
    s.validate().unwrap();
    let mut placed = [0; 2];
    for seed in 1..=3 {
        let g = play(&s, seed);
        for (side, n) in placed.iter_mut().enumerate() {
            *n += count(&g, side, "Place ");
        }
    }
    for (side, n) in placed.iter().enumerate() {
        assert!(*n >= 20, "side {side} placed {n} over seeds 1-3");
    }
}

/// Charged Up's geometry as measured on FIRST's official 2023 field CAD (charged-up-cad.json,
/// written by tools/stress/charged_up_cad.py; the CAD itself is not in the repository): a
/// 2 cm barrier that meets the grid's base with a 1 cm gap, and a 1.5 m lane between it and
/// the charge station. Bots used to press into the barrier, plan their way out through the
/// gap, and jam head on in the lane while carrying a piece: 25 and 16 placements over seeds
/// 1-3 and every robot idle in the last third. Linux now gives 66 and 58, every robot still
/// working at the end. Its robots have force-model drivetrains, so the ones on the charge
/// station at the buzzer brake and stay on through the settle period: 12 on it over
/// seeds 1-3, where coasting legacy robots slid off (none). Its deck has centering springs
/// and sliding ramps, as the manual describes, so bots can level it: 8 of the 12 engaged,
/// none when the ramps propped the raised end up. Floors sit well clear of both.
#[test]
fn bots_keep_working_on_the_official_charged_up_field_geometry() {
    let s = season(include_str!("fixtures/stress/charged-up-cad.json"));
    s.validate().unwrap();
    let duration: u32 = s.phases.iter().map(|p| p.ticks).sum();
    let mut placed = [0; 2];
    let mut late = vec![0; s.robots.len()];
    let (mut on_station, mut level) = (0, 0);
    for seed in 1..=3 {
        let g = play(&s, seed);
        level += g
            .ledger
            .iter()
            .filter(|e| e.kind.contains("engaged_settle") && e.kind.contains("Award"))
            .count();
        on_station += g
            .ledger
            .iter()
            .filter(|e| {
                (e.kind.contains("docked_settle") || e.kind.contains("engaged_settle"))
                    && e.kind.contains("Award")
            })
            .count();
        for (side, n) in placed.iter_mut().enumerate() {
            *n += count(&g, side, "Place ");
        }
        for (i, n) in late.iter_mut().enumerate() {
            let acts = g.ledger.iter().any(|e| {
                e.robot == Some(i)
                    && e.tick > duration - duration / 3
                    && ["Pickup ", "Place ", "Release "]
                        .iter()
                        .any(|k| e.kind.starts_with(k))
            });
            *n += usize::from(acts);
        }
    }
    for (side, n) in placed.iter().enumerate() {
        assert!(*n >= 38, "side {side} placed {n} over seeds 1-3");
    }
    for (i, n) in late.iter().enumerate() {
        assert!(
            *n >= 2,
            "robot {i} worked in the last third of only {n} of 3 seeds"
        );
    }
    assert!(
        on_station >= 5,
        "{on_station} robots on the station at the end of seeds 1-3"
    );
    assert!(
        level >= 3,
        "{level} robots on a level station at the end of seeds 1-3"
    );
}

/// Bots of the strict Charged Up probe went idle with the grid a fifth empty: each held a cube
/// (capacity 1) after the last cube node had been taken, so it could neither place nor collect.
/// With engine rules 2 a bot sets such a piece down and its intake leaves that type alone, and
/// the grids fill. Rules absent: the fixture plays as before.
#[test]
fn bots_stuck_with_a_piece_that_has_no_node_left_set_it_down_under_engine_rules_2() {
    let first: Season =
        serde_json::from_str(include_str!("fixtures/stress/charged-up-strict.json")).unwrap();
    let mut second = first.clone();
    second.engine_rules = Some(2);
    second.validate().unwrap();
    let placed = |s: &Season| {
        let mut g = Game::new(s.clone(), 1, None).unwrap();
        while !g.done() {
            g.step(Input::default());
        }
        let kinds = g.snapshot().piece_types.unwrap();
        let mut filled = std::collections::HashSet::new();
        let mut put = 0;
        for event in &g.ledger {
            if let Some(id) = event.kind.strip_prefix("Place ") {
                assert!(filled.insert(id), "node {id} scored twice");
            } else if event.kind == "Put down" {
                put += 1;
                let kind = kinds[event.piece.unwrap()];
                for node in s.stations.iter().flatten().filter(|t| {
                    t.side == event.side
                        && t.kind == Task::Place
                        && s.piece_index(t.piece_type.as_deref()) == Some(kind)
                }) {
                    assert!(
                        filled.contains(node.id.as_str()),
                        "put down before {} filled",
                        node.id
                    );
                }
            }
        }
        (filled.len(), put)
    };
    let (before, none) = placed(&first);
    let (after, put) = placed(&second);
    assert_eq!(none, 0);
    assert!(put > 0, "a stuck piece is set down");
    // The old rules can already fill 53 of 54 nodes. Requiring four more
    // then demands 57 distinct placements in a 54-node grid.
    let nodes = second
        .stations
        .iter()
        .flatten()
        .filter(|t| t.kind == Task::Place)
        .count();
    assert_eq!(nodes, 54);
    assert_eq!(after, nodes);
    assert!(
        after > before,
        "the first rules already filled {before} nodes"
    );
}

/// Under engine rules 2 bots took pieces with nowhere to score off every outlet, the other
/// alliance's feeders included, and each feeder then dropped the next one: about 47 pieces
/// picked up and put down again per match. A bot now clears an outlet only if something it can
/// still score comes out there. The grids still fill.
///
/// "Fill" is judged over eight matches, not by an exact count: a match is chaotic, and the same
/// seed ends a few pieces short on one platform (Windows seed 2: 51; macOS seed 4: 52) where
/// another fills all 54 nodes, because libm differs in the last digit. Every match must stay
/// near full and most must be full; the put-down limit is what the fix is about.
#[test]
fn bots_do_not_pick_up_and_put_down_useless_pieces_at_feeders_for_ever() {
    let mut s: Season =
        serde_json::from_str(include_str!("fixtures/stress/charged-up-strict.json")).unwrap();
    s.engine_rules = Some(2);
    let mut placed_per_seed = Vec::new();
    for seed in 1..=8 {
        let mut g = Game::new(s.clone(), seed, None).unwrap();
        while !g.done() {
            g.step(Input::default());
        }
        let count = |kind: &str| g.ledger.iter().filter(|e| e.kind.starts_with(kind)).count();
        let (put, placed) = (count("Put down"), count("Place "));
        assert!(put <= 10, "seed {seed}: {put} pieces put down");
        assert!((45..=54).contains(&placed), "seed {seed}: {placed} placed");
        placed_per_seed.push(placed);
    }
    placed_per_seed.sort_unstable();
    assert_eq!(
        placed_per_seed[placed_per_seed.len() / 2],
        54,
        "{placed_per_seed:?}"
    );
}
