//! Opt-in integration tests against the locally imported 2025 study.
#![cfg(feature = "reefscape")]
use frc_sim::{model::*, package::open, sim::*};
use std::{f32::consts::PI, path::Path};
fn season() -> Season {
    let (s, l) = open(Path::new("work/reef/study1")).unwrap();
    assert_eq!(l.tags.len(), 22);
    s
}
fn single() -> Season {
    let mut s = season();
    s.robots.truncate(1);
    s.piece.spawns.clear();
    s.extra_pieces.as_mut().unwrap()[0].spawns.clear();
    s
}
fn practice(s: Season) -> Game {
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    g.practice(Some("drive")).unwrap();
    g
}
fn run(g: &mut Game, n: usize, cmd: Input) {
    for _ in 0..n {
        g.step(cmd);
        assert!(g.conserved());
    }
    assert!(g.snapshot().fault.is_none());
}
#[test]
fn driver_can_choose_each_level_and_must_face_the_peg() {
    let mut s = single();
    for (level, points) in [(1, 2), (2, 3), (3, 4), (4, 5)] {
        let idx = s
            .stations
            .as_ref()
            .unwrap()
            .iter()
            .position(|t| t.id == format!("B0_0_L{level}"))
            .unwrap();
        let t = &s.stations.as_ref().unwrap()[idx];
        let [x, y, _] = t.center;
        let cmd = Input {
            place: true,
            placement: Some(idx),
            ..Default::default()
        };
        s.robots[0].start = [x + 0.9, y, 0.];
        let mut wrong = practice(s.clone());
        run(&mut wrong, 80, cmd);
        assert_eq!(wrong.snapshot().score, [0, 0]);
        s.robots[0].start[2] = PI;
        let mut g = practice(s.clone());
        run(&mut g, 64, cmd);
        assert_eq!(g.snapshot().score, [0, 0]);
        run(&mut g, 10, cmd);
        let f = g.snapshot();
        assert_eq!(f.score, [points, 0]);
        assert_eq!(f.pieces[0], Some(t.center));
        assert!(f.piece_rotations.unwrap()[0].is_some());
        assert_eq!(f.rules[0].counters[&format!("L{level}")], 1);
    }
}
#[test]
fn opposing_return_preserves_identity_and_does_not_consume_level_selection() {
    let mut s = single();
    s.robots[0].start = [5.99, 1., -PI / 2.];
    s.robots[0].preload_type = Some("algae".into());
    let mut g = practice(s);
    run(
        &mut g,
        66,
        Input {
            place: true,
            placement: Some(3),
            ..Default::default()
        },
    );
    assert_eq!(g.snapshot().score, [6, 0]);
    assert_eq!(g.snapshot().sources[2].remaining, 1);
    run(&mut g, 122, Input::default());
    let events: Vec<_> = g
        .ledger
        .iter()
        .filter(|e| e.piece == Some(0))
        .map(|e| (e.kind.as_str(), e.side))
        .collect();
    assert!(events.starts_with(&[("Place processorB", 0)]));
    assert!(events.contains(&("Throw returnB", 1)));
    assert!(events.contains(&("Entry netR", 1)), "{events:?}");
    assert_eq!(g.snapshot().score, [6, 4]);
}
#[test]
fn net_requires_downward_crossing_inside_both_edges() {
    let s = single();
    let t = &s.targets[0];
    let [x, y, z] = t.center;
    let above = [x, y + 1.7, z + 0.1];
    let below = [x, y + 1.7, z - 0.1];
    assert!(crossed(above, below, t));
    assert!(!crossed(below, above, t));
    for (a, b) in [(0.62, 0.), (0., 1.84)] {
        assert!(!crossed(
            [x + a, y + b, z + 0.1],
            [x + a, y + b, z - 0.1],
            t
        ));
    }
}
#[test]
fn full_game_matches_table_and_preserves_slot_occupancy() {
    let mut g = Game::new(season(), 42, None).unwrap();
    run(&mut g, 15600, Input::default());
    let f = g.snapshot();
    assert!(f.done);
    assert_eq!(f.pieces.len(), 144);
    let mut occupied = std::collections::HashSet::new();
    let mut sums = [0; 2];
    let mut levels = [[0; 4]; 2];
    let mut processors = [0; 2];
    let mut auto = [0; 2];
    let mut leave = [0; 2];
    let mut barge = [0; 2];
    for e in &g.ledger {
        let i = e.side;
        let points = if e.kind.starts_with("Place processor") {
            processors[i] += 1;
            6
        } else if e.kind.starts_with("Place ") {
            assert!(occupied.insert(&e.kind));
            let l = e.kind.chars().last().unwrap().to_digit(10).unwrap() as usize - 1;
            levels[i][l] += 1;
            if e.phase == 0 {
                auto[i] += 1;
                [3, 4, 6, 7][l]
            } else {
                [2, 3, 4, 5][l]
            }
        } else if e.kind.starts_with("Entry ") {
            4
        } else if e.kind.starts_with("Climb ") {
            barge[i] += 12;
            12
        } else if e.kind.starts_with("Rule leave") && e.kind.contains("Award") {
            leave[i] += 1;
            3
        } else if e.kind.starts_with("Rule park") && e.kind.contains("Award") {
            barge[i] += 2;
            2
        } else {
            0
        };
        assert_eq!(e.delta, points, "{}", e.kind);
        sums[i] += points;
    }
    assert_eq!(sums, f.score);
    let coop = processors.iter().all(|n| *n >= 2);
    for i in 0..2 {
        let rank = if sums[i] > sums[1 - i] {
            3
        } else {
            i32::from(sums[i] == sums[1 - i])
        } + i32::from(leave[i] == 3 && auto[i] > 0)
            + i32::from(barge[i] >= 16)
            + i32::from(levels[i].iter().filter(|n| **n >= 7).count() >= if coop { 3 } else { 4 });
        assert_eq!(f.rules[i].ranking, rank as u32);
        assert_eq!(
            f.rules[i].counters.get("coop").copied().unwrap_or(0),
            i32::from(coop)
        );
        assert!(barge[i] <= 36);
    }
}

#[test]
fn raised_piece_obstructs_only_the_intersected_level_and_can_be_collected() {
    let mut s = single();
    let spawn = season().extra_pieces.unwrap()[0].spawns[4];
    s.extra_pieces.as_mut().unwrap()[0].spawns.push(spawn);
    s.robots[0].start = [6.17, 3.861, PI];
    let g = practice(s.clone());
    let ready = g.snapshot().ready_stations.unwrap();
    assert!(!ready.contains(&1));
    assert!(ready.contains(&3));
    s.robots[0].start = [5.87, 4.026, PI];
    s.robots[0].preload = 0;
    let mut g = practice(s);
    run(
        &mut g,
        4,
        Input {
            intake: true,
            ..Default::default()
        },
    );
    assert_eq!(g.snapshot().robots[0].inventory, vec![0]);
}
#[test]
fn rejects_invalid_slot_and_return_contracts() {
    let s = single();
    let mut invalid = s.clone();
    invalid.stations.as_mut().unwrap()[1]
        .socket
        .as_mut()
        .unwrap()
        .peg_radius = 0.055;
    assert!(invalid
        .validate()
        .unwrap_err()
        .to_string()
        .contains("E_SOCKET"));
    let mut invalid = s.clone();
    invalid
        .stations
        .as_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t.transfer_to.is_some())
        .unwrap()
        .transfer_to = Some("feedB0".into());
    assert!(invalid
        .validate()
        .unwrap_err()
        .to_string()
        .contains("E_TRANSFER"));
    let mut invalid = s.clone();
    invalid.targets[0].rectangle = Some([2., -1.]);
    assert!(invalid.validate().is_err());
    let mut invalid = s;
    invalid.stations.as_mut().unwrap()[0]
        .phase_points
        .as_mut()
        .unwrap()
        .insert("absent".into(), 4);
    assert!(invalid.validate().is_err());
}
#[test]
fn fifth_level_is_selectable_without_invalidating_the_season() {
    let mut s = single();
    s.validate().unwrap();
    let stations = s.stations.as_mut().unwrap();
    let mut extra = stations
        .iter()
        .find(|t| t.socket.is_some() && t.side == 0)
        .unwrap()
        .clone();
    extra.id = "extra_level".into();
    extra.group = Some("L5".into());
    // Midway between the two columns, clear of every existing seated tube.
    extra.center[1] += 0.1651;
    let [x, y, _] = extra.center;
    extra.center[2] += 0.2;
    let idx = stations.len();
    stations.push(extra);
    s.robots[0].start = [x + 0.9, y, PI];
    let mut g = practice(s);
    run(
        &mut g,
        80,
        Input {
            place: true,
            placement: Some(idx),
            ..Default::default()
        },
    );
    assert!(g.ledger.iter().any(|e| e.kind == "Place extra_level"));
}
fn station(s: &Season, id: &str) -> usize {
    s.stations
        .as_ref()
        .unwrap()
        .iter()
        .position(|t| t.id == id)
        .unwrap()
}
fn ledger_total(g: &Game) -> [i32; 2] {
    let mut sum = [0; 2];
    for e in &g.ledger {
        sum[e.side] += e.delta;
    }
    sum
}
#[test]
fn paused_removal_debits_lowest_pooled_credit_and_restores_in_reverse_order() {
    let mut s = single();
    s.robots[0].profile.capacity = 3;
    s.robots[0].preload = 3;
    let (a, b) = (station(&s, "B0_0_L1"), station(&s, "B0_1_L1"));
    s.stations.as_mut().unwrap()[b].points = 9;
    let processor = station(&s, "processorB");
    let [x, _, _] = s.stations.as_ref().unwrap()[a].center;
    s.robots[0].start = [x + 0.9, s.field[1] / 2., PI];
    let mut g = practice(s.clone());
    let place = Input {
        place: true,
        placement: Some(a),
        ..Default::default()
    };
    // Release place once both slots are filled; holding it with the third piece
    // would auto align the robot to the next open slot in the pooled trough.
    run(&mut g, 140, place);
    run(&mut g, 60, Input::default());
    let f = g.snapshot();
    assert_eq!(f.score, [11, 0]);
    assert_eq!(f.rules[0].counters["L1"], 2);
    assert_eq!(f.robots[0].inventory.len(), 1);
    let mut removable = f.removable.clone();
    removable.sort();
    assert_eq!(removable, [a, b]);
    // Fixed and unknown slots cannot be dislodged.
    assert!(g.dislodge(processor).is_err());
    assert!(g.dislodge(9999).is_err());
    // Removing the nine-point piece from a pooled trough debits the lowest credit.
    g.dislodge(b).unwrap();
    assert_eq!(g.snapshot().score, [9, 0]);
    assert_eq!(g.snapshot().rules[0].counters["L1"], 1);
    assert!(g.dislodge(b).is_err(), "duplicate removal");
    g.dislodge(a).unwrap();
    let f = g.snapshot();
    assert_eq!(f.score, [0, 0]);
    assert_eq!(f.rules[0].counters["L1"], 0);
    assert!(f.removable.is_empty());
    assert!(f.pieces[..2].iter().all(|p| p.is_some_and(|p| p[2] > 0.)));
    assert_eq!(f.robots[0].inventory.len(), 1, "inventory unaffected");
    assert!(g.conserved());
    // A different instance takes the most recently removed credit.
    run(&mut g, 120, place);
    let f = g.snapshot();
    let center = s.stations.as_ref().unwrap()[b].center;
    assert_eq!(f.pieces[2], Some(center));
    assert_eq!(f.score, [9, 0]);
    assert_eq!(f.rules[0].counters["L1"], 1);
    assert_eq!(ledger_total(&g), f.score);
    let kinds: Vec<_> = g
        .ledger
        .iter()
        .filter(|e| e.kind.starts_with("Dislodged"))
        .map(|e| (e.kind.as_str(), e.delta))
        .collect();
    assert_eq!(
        kinds,
        [("Dislodged B0_1_L1", -2), ("Dislodged B0_0_L1", -9)]
    );
}
#[test]
fn removal_requires_clear_release_space() {
    let mut s = single();
    let j = station(&s, "B0_0_L2");
    let t = s.stations.as_ref().unwrap()[j].clone();
    let [x, y, _] = t.center;
    s.robots[0].start = [x + 0.9, y, PI];
    let mut g = practice(s);
    let cmd = Input {
        place: true,
        placement: Some(j),
        ..Default::default()
    };
    run(&mut g, 90, cmd);
    assert_eq!(g.snapshot().score, [3, 0]);
    let [x, y, z] = t.center;
    let socket = t.socket.unwrap();
    g.spawn_type(
        [x + socket.yaw.cos() * 0.25, y + socket.yaw.sin() * 0.25, z],
        Some("algae"),
    )
    .unwrap();
    let err = g.dislodge(j).unwrap_err().to_string();
    assert!(err.contains("Clear the space"), "{err}");
    assert_eq!(g.snapshot().score, [3, 0]);
    assert_eq!(g.snapshot().removable, [j]);
}
#[test]
fn removing_auto_branch_keeps_auto_bonus_counters_and_slot_value() {
    let mut g = Game::new(season(), 42, None).unwrap();
    while g.snapshot().phase == 0 {
        g.step(Input::default());
    }
    let stations = g.season.stations.clone().unwrap();
    // Auto credits for branch slots (L2-L4) that retain their own value.
    let auto: Vec<(usize, i32, usize)> = g
        .snapshot()
        .removable
        .iter()
        .filter(|&&j| stations[j].group.as_deref() != Some("L1"))
        .map(|&j| {
            let e = g
                .ledger
                .iter()
                .rev()
                .find(|e| e.kind == format!("Place {}", stations[j].id))
                .unwrap();
            assert_eq!(e.phase, 0);
            (j, e.delta, e.side)
        })
        .collect();
    assert!(!auto.is_empty(), "seed 42 places a branch in Auto");
    let before = g.snapshot();
    let mut score = before.score;
    for &(j, delta, side) in &auto {
        g.dislodge(j).unwrap();
        score[side] -= delta;
        assert_eq!(g.snapshot().score, score);
    }
    let after = g.snapshot();
    for side in 0..2 {
        let c = &after.rules[side].counters;
        assert_eq!(
            c.get("autoPieces"),
            before.rules[side].counters.get("autoPieces")
        );
        assert_eq!(c.get("left"), before.rules[side].counters.get("left"));
        for level in 2..5 {
            let key = format!("L{level}");
            let removed = auto
                .iter()
                .filter(|(j, _, s)| *s == side && stations[*j].group.as_deref() == Some(&key))
                .count() as i32;
            assert_eq!(
                c.get(&key).copied().unwrap_or(0),
                before.rules[side].counters.get(&key).copied().unwrap_or(0) - removed
            );
        }
    }
    run(&mut g, 15600, Input::default());
    let f = g.snapshot();
    assert!(f.done);
    assert_eq!(ledger_total(&g), f.score);
    // A teleop refill of a dislodged branch retains the Auto value it lost.
    for &(j, delta, _) in &auto {
        let label = format!("Place {}", stations[j].id);
        for e in g.ledger.iter().filter(|e| e.kind == label && e.phase > 0) {
            assert_eq!(e.delta, delta, "{label}");
        }
    }
    for (side, rules) in f.rules.iter().enumerate() {
        let c = &rules.counters;
        let auto_rp = c.get("left").copied().unwrap_or(0) >= 3
            && c.get("autoPieces").copied().unwrap_or(0) >= 1;
        assert_eq!(
            g.ledger
                .iter()
                .any(|e| e.side == side && e.kind.starts_with("Rule autoRP")),
            auto_rp
        );
    }
}
