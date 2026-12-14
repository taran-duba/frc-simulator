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
        3883038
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
            assert_eq!(auto, [20, 20]);
            first = [true, false]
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
