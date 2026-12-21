//! Stress probes: games the engine was not shaped around (docs/STRESS_TESTS.md).
//!
//! The fixtures in tests/fixtures/stress are SYNTHETIC probes written by tools/stress/*.py,
//! shaped like FRC 2022 Rapid React and 2023 Charged Up with rough, unchecked dimensions. They
//! are not official seasons and say nothing about those games. They test that the vocabulary
//! can express them, that the gaps are refused where they should be, and that bots keep
//! playing. Thresholds are floors well under what the probes score, not pinned results.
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
fn a_rapid_react_shaped_probe_validates_scores_both_hubs_and_climbs() {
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
    assert!(
        g.ledger.iter().any(|e| e.kind.starts_with("Climb")),
        "no climb"
    );
    let again = play(&s, 1);
    assert_eq!(
        serde_json::to_string(&g.ledger).unwrap(),
        serde_json::to_string(&again.ledger).unwrap()
    );
}

#[test]
fn a_tilting_charge_station_and_links_declared_unsupported_are_refused() {
    let s = season(include_str!("fixtures/stress/charged-up-strict.json"));
    let e = s.validate().unwrap_err().to_string();
    assert!(
        e.contains("E_UNSUPPORTED") && e.contains("Charge station"),
        "{e}"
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
