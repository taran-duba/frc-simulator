//! Deforming pieces in whole matches (docs/PROTOTYPING_SPEC.md section 6). The physics on its own is
//! tested beside src/physics/soften.rs.
use frc_sim::{
    bench::{materials::fill_soft, SoftPiece},
    model::*,
    sim::*,
};
use std::time::Instant;

const SEASONS: [(&str, &str); 6] = [
    ("arena", include_str!("../seasons/arena.json")),
    ("range", include_str!("../seasons/range.json")),
    ("relay", include_str!("../seasons/relay.json")),
    ("slots", include_str!("../seasons/slots.json")),
    ("sorting", include_str!("../seasons/sorting.json")),
    ("stack", include_str!("../seasons/stack.json")),
];
fn season(name: &str) -> Season {
    let raw = SEASONS.iter().find(|s| s.0 == name).unwrap().1;
    serde_json::from_str(raw).unwrap()
}
/// The same season with its pieces described as deforming, and the switch as given.
fn with_soft(mut s: Season, on: Option<bool>) -> Season {
    fill_soft(&mut s);
    s.soft_pieces = on;
    s.validate().unwrap();
    s
}
/// Everything a match leaves behind: its ledger and last snapshot.
fn record(s: &Season, seed: u32) -> String {
    let mut g = Game::new(s.clone(), seed, None).unwrap();
    while !g.done() {
        g.step(Input::default());
    }
    assert!(g.conserved());
    serde_json::to_string(&(&g.ledger, g.snapshot())).unwrap()
}

#[test]
fn soft_blocks_change_nothing_until_the_switch_is_on() {
    for (name, raw) in SEASONS {
        let plain: Season = serde_json::from_str(raw).unwrap();
        let before = record(&plain, 42);
        for off in [None, Some(false)] {
            assert_eq!(record(&with_soft(plain.clone(), off), 42), before, "{name}");
        }
        assert!(!before.contains("\"deformed\""), "{name}");
    }
}
#[test]
fn a_match_with_soft_pieces_plays_and_repeats() {
    let s = with_soft(season("arena"), Some(true));
    let mut g = Game::new(s.clone(), 7, None).unwrap();
    let (mut squashed, mut taken) = (0, 0);
    let mut last: Vec<usize> = vec![];
    while !g.done() {
        g.step(Input::default());
        assert!(g.conserved());
        let now = g.snapshot();
        assert!(now.fault.is_none(), "{:?}", now.fault);
        for (k, m) in &now.deformed {
            assert!(now.pieces[*k].is_some(), "a squashed piece is on the field");
            assert!(m.iter().all(|v| v.is_finite() && v.abs() < 3.), "{m:?}");
        }
        // Robots pick pieces up while they are squashed, which has to take the soft body away.
        taken += last.iter().filter(|k| now.pieces[**k].is_none()).count();
        last = now.deformed.iter().map(|d| d.0).collect();
        squashed += last.len();
    }
    println!("{squashed} piece-steps squashed, {taken} taken while squashed");
    assert!(squashed > 100, "{squashed}");
    assert!(taken > 0);
    // The same match again, alone and beside others.
    let mine = serde_json::to_string(&(&g.ledger, g.snapshot())).unwrap();
    std::thread::scope(|t| {
        for h in [0; 2].map(|_| t.spawn(|| record(&s, 7))) {
            assert!(
                h.join().unwrap() == mine,
                "another thread plays another match"
            );
        }
    });
}
#[test]
fn every_season_plays_with_soft_pieces_and_keeps_all_of_them() {
    for (name, _) in SEASONS {
        let mut total = [0, 0];
        for on in [false, true] {
            let s = with_soft(season(name), Some(on));
            for seed in 1..=4 {
                let mut g = Game::new(s.clone(), seed, None).unwrap();
                while !g.done() {
                    g.step(Input::default());
                    assert!(g.conserved(), "{name} {seed}");
                    let now = g.snapshot();
                    assert!(now.fault.is_none(), "{name} {seed}: {:?}", now.fault);
                    let mut seen: Vec<usize> = now.deformed.iter().map(|d| d.0).collect();
                    let count = seen.len();
                    seen.sort_unstable();
                    seen.dedup();
                    assert_eq!(seen.len(), count, "{name}: each piece once");
                    // The entry belongs to a piece that is on the field, inside it or above it.
                    for k in seen {
                        let at = now.pieces[k].unwrap();
                        assert!(at[2] > 0. && at[0] > -0.3, "{name} {seed} {k}: {at:?}");
                    }
                }
                total[usize::from(on)] += g.snapshot().score.iter().map(|v| *v as i64).sum::<i64>();
            }
        }
        println!(
            "{name}: {} points rigid, {} soft, in 4 matches",
            total[0], total[1]
        );
        // Squashing a few pieces may change who gets one, not how the game is scored.
        let [rigid, soft] = total.map(|v| v as f64);
        assert!(
            (soft - rigid).abs() <= 0.25 * rigid + 10.,
            "{name}: {total:?}"
        );
    }
}
#[test]
fn a_snapshot_says_which_pieces_are_squashed() {
    let mut g = Game::new(with_soft(season("arena"), Some(true)), 1, None).unwrap();
    while g.snapshot().deformed.is_empty() {
        assert!(!g.done(), "something is squashed in every arena match");
        g.step(Input::default());
    }
    let shown = serde_json::to_value(g.snapshot()).unwrap();
    let first = &shown["deformed"][0];
    assert!(first[0].is_u64());
    assert_eq!(first[1].as_array().unwrap().len(), 9);
}
#[test]
fn impossible_soft_blocks_are_refused() {
    let base = with_soft(season("range"), None);
    let refuse = |edit: fn(&mut SoftPiece)| {
        let mut s = base.clone();
        edit(s.piece.soft.as_mut().unwrap());
        let e = s.validate().unwrap_err().to_string();
        assert!(e.starts_with("E_SOFT"), "{e}");
    };
    refuse(|p| p.squash = 0.);
    refuse(|p| p.squash = f32::NAN);
    refuse(|p| p.squash = 1e6);
    refuse(|p| p.damping = -0.1);
    refuse(|p| p.damping = 1.1);
    refuse(|p| p.max_squash = Some(0.));
    refuse(|p| p.max_squash = Some(0.95));
    // The switch alone is fine: pieces without a block stay rigid.
    let mut s = season("range");
    s.soft_pieces = Some(true);
    s.validate().unwrap();
    assert!(record(&s, 1) == record(&season("range"), 1));
}

/// SYNTHETIC: the arena with 400 pieces on its floor. No real game looks like this.
fn crowded() -> Season {
    let mut s = season("arena");
    let [l, w] = s.field;
    let (gap, height) = (2.1 * s.piece.radius, s.piece.radius + 0.001);
    s.piece.spawns.clear();
    let mut y = 0.2;
    while y < w - 0.2 {
        let mut x = 0.2;
        while x < l - 0.2 && s.piece.spawns.len() < 400 {
            s.piece.spawns.push([x, y, height]);
            if s.validate().is_err() {
                s.piece.spawns.pop();
            }
            x += gap;
        }
        y += gap;
    }
    assert_eq!(s.piece.spawns.len(), 400);
    s
}
/// `cargo test --release --locked -p frc-sim --test soft_match -- --ignored --nocapture bench_`
///
/// Each match is played three times and every step counts at its fastest: the matches are the same
/// to the bit, so what differs is what else the machine was doing.
#[test]
#[ignore = "benchmark, run on demand"]
fn bench_soft_pieces_in_matches() {
    for (name, base) in [("arena", season("arena")), ("400 pieces", crowded())] {
        for on in [false, true] {
            let s = with_soft(base.clone(), Some(on));
            let (mut steps, mut counts) = (vec![], vec![]);
            for run in 0..3 {
                let mut g = Game::new(s.clone(), 1, None).unwrap();
                let mut k = 0;
                while !g.done() {
                    let from = Instant::now();
                    g.step(Input::default());
                    let ms = from.elapsed().as_secs_f64() * 1e3;
                    if run == 0 {
                        steps.push(ms);
                        counts.push(g.snapshot().deformed.len());
                    } else {
                        steps[k] = ms.min(steps[k]);
                    }
                    k += 1;
                }
            }
            let n = steps.len();
            let total: f64 = steps.iter().sum();
            steps.sort_by(f64::total_cmp);
            let late = steps.iter().filter(|t| **t > 10.).count();
            println!(
                "{name}, {}: {n} steps in {:.1} s, mean {:.2} ms, 99 % under {:.2} ms, worst {:.2} ms, {late} over 10 ms; soft: some in {:.0} % of steps, mean {:.2}, most {}",
                if on { "soft" } else { "rigid" },
                total / 1e3,
                total / n as f64,
                steps[n * 99 / 100],
                steps[n - 1],
                100. * counts.iter().filter(|c| **c > 0).count() as f64 / n as f64,
                counts.iter().sum::<usize>() as f64 / n as f64,
                counts.iter().max().unwrap(),
            );
        }
    }
}
