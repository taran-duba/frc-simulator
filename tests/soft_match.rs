//! Deforming pieces in whole matches (docs/PROTOTYPING_SPEC.md section 6). The physics on its own is
//! tested beside src/physics/soften.rs.
use frc_sim::{
    bench::{materials::fill_soft, SoftPiece},
    cad,
    model::*,
    sim::*,
};
use std::time::Instant;

#[path = "support/cad.rs"]
mod support;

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
    // Robots pick pieces up while they are squashed, which has to take the soft body away. That
    // happens in about two matches of three, and which ones differs between platforms.
    let (seed, g, _) = (7..19)
        .map(|seed| {
            let mut g = Game::new(s.clone(), seed, None).unwrap();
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
                taken += last.iter().filter(|k| now.pieces[**k].is_none()).count();
                last = now.deformed.iter().map(|d| d.0).collect();
                squashed += last.len();
            }
            println!("seed {seed}: {squashed} piece-steps squashed, {taken} taken while squashed");
            assert!(squashed > 100, "{squashed}");
            (seed, g, taken)
        })
        .find(|m| m.2 > 0)
        .expect("no robot took a squashed piece in 12 matches");
    // The same match again, alone and beside others.
    let mine = serde_json::to_string(&(&g.ledger, g.snapshot())).unwrap();
    std::thread::scope(|t| {
        for h in [0; 2].map(|_| t.spawn(|| record(&s, seed))) {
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
/// Every robot of the season carrying the CAD body of the made-up robot in tests/support/cad.rs,
/// applied the way the app does it: its outline, weight and collision parts.
fn with_cad(s: &Season) -> Season {
    let dir = std::env::temp_dir().join(format!("fieldlab-soft-cad-{}", std::process::id()));
    let (folder, a) = support::robot("bench").write(&dir);
    let d = cad::derive::derive(&folder, &a, &cad::links::suggest(&a)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let mut out = s.clone();
    // All of them move before any is checked, so that none stands in another's way.
    for r in &mut out.robots {
        // It is longer than most, so it starts that much farther back.
        let new = cad::derive::apply(r, &d, &[]).unwrap();
        let back = (new.profile.size[0] - r.profile.size[0]) / 2. + 0.01;
        (r.start[0], r.start[1]) = (
            r.start[0] - back * r.start[2].cos(),
            r.start[1] - back * r.start[2].sin(),
        );
    }
    for slot in 0..s.robots.len() {
        out = cad::derive::apply_in(&out, slot, &d, &[]).unwrap();
        assert!(out.robots[slot].cad.is_some());
    }
    out
}
/// Whole number in an environment variable, or what to use without it.
fn number(name: &str, or: u32) -> u32 {
    std::env::var(name).map_or(or, |v| v.parse().unwrap())
}
/// Plays the season with the switch off and on, and prints how long the steps took over all seeds.
///
/// Each match is played three times and every step counts at its fastest: the matches are the same
/// to the bit, so what differs is what else the machine was doing.
fn time(name: &str, base: &Season) {
    for on in [false, true] {
        let s = with_soft(base.clone(), Some(on));
        let (mut steps, mut counts, mut late) = (vec![], vec![], vec![]);
        for seed in 1..=number("SOFT_SEEDS", 1) {
            let first = steps.len();
            for run in 0..number("SOFT_RUNS", 3) {
                let mut g = Game::new(s.clone(), seed, None).unwrap();
                let mut k = first;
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
                assert!(g.conserved() && g.snapshot().fault.is_none());
            }
            // Longest stretch of a match that a steady clock would be behind in, s.
            let (mut behind, mut most) = (0f64, 0f64);
            for ms in &steps[first..] {
                behind = (behind + ms - 10.).max(0.);
                most = most.max(behind);
            }
            late.push(most);
        }
        let n = steps.len();
        let total: f64 = steps.iter().sum();
        // How the cost goes up with what is soft.
        let mut by: Vec<(usize, usize, f64, f64)> = vec![];
        for (c, ms) in counts.iter().zip(&steps) {
            let band = [0, 1, 3, 6, 12, 18, 24]
                .into_iter()
                .find(|b| c <= b)
                .unwrap();
            match by.iter_mut().find(|b| b.0 == band) {
                Some(b) => (b.1, b.2, b.3) = (b.1 + 1, b.2 + ms, b.3.max(*ms)),
                None => by.push((band, 1, *ms, *ms)),
            }
        }
        by.sort_by_key(|b| b.0);
        steps.sort_by(f64::total_cmp);
        let over = steps.iter().filter(|t| **t > 10.).count();
        println!(
            "{name}, {}: {n} steps in {:.1} s, mean {:.2} ms, 99 % under {:.2} ms, worst {:.2} ms, {over} over 10 ms, at most {:.0} ms behind a steady clock; soft: some in {:.1} % of steps, mean {:.2}, most {}",
            if on { "soft" } else { "rigid" },
            total / 1e3,
            total / n as f64,
            steps[n * 99 / 100],
            steps[n - 1],
            late.iter().copied().fold(0., f64::max),
            100. * counts.iter().filter(|c| **c > 0).count() as f64 / n as f64,
            counts.iter().sum::<usize>() as f64 / n as f64,
            counts.iter().max().unwrap(),
        );
        if on {
            for (band, n, sum, worst) in by {
                println!(
                    "    up to {band:2} soft: {n:6} steps, mean {:5.2} ms, worst {worst:5.2} ms",
                    sum / n as f64
                );
            }
        }
    }
}
/// `cargo test --release --locked -p frc-sim --test soft_match -- --ignored --nocapture bench_`
///
/// `SOFT_SEASON` names prepared season packages to play instead, separated as in `PATH`, such as
/// `SOFT_SEASON=work/draft14`. `SOFT_SEEDS` is how many seeds to play (1) and `SOFT_RUNS` how often
/// each (3). Packages are played with their own robots and again with the CAD body of a small made-up
/// robot on all of them. A real robot's CAD has many more solids and costs more: put it on the robots
/// with `frc-sim robot apply` and give the season file it writes, which is played as it is.
#[test]
#[ignore = "benchmark, run on demand"]
fn bench_soft_pieces_in_matches() {
    let Some(list) = std::env::var_os("SOFT_SEASON") else {
        time("arena", &season("arena"));
        time("400 pieces", &crowded());
        return;
    };
    for dir in std::env::split_paths(&list) {
        if dir.is_file() {
            let s: Season = serde_json::from_slice(&std::fs::read(&dir).unwrap()).unwrap();
            s.validate().unwrap();
            time(&dir.display().to_string(), &s);
            continue;
        }
        let (s, _) = frc_sim::package::open(&dir).unwrap();
        println!(
            "{} {}: {} robots, {} pieces placed at the start",
            s.id,
            s.revision,
            s.robots.len(),
            s.pieces().map(|p| p.spawns.len()).sum::<usize>()
        );
        time("as shipped", &s);
        time("with CAD bodies", &with_cad(&s));
    }
}

/// `max_squash` in matches: under engine rules 2 a piece squashed past it is logged as
/// `Crushed`, once per squeeze, and stays in play. Without engine rules 2 the ledger has no
/// such line. Shown on two bundled seasons with different pieces.
#[test]
fn a_piece_squashed_past_its_limit_is_logged_under_engine_rules_2() {
    for name in ["arena", "sorting"] {
        let mut s = with_soft(season(name), Some(true));
        for p in std::iter::once(&mut s.piece).chain(s.extra_pieces.iter_mut().flatten()) {
            // A limit low enough that any real squeeze passes it.
            p.soft.as_mut().unwrap().max_squash = Some(0.02);
        }
        let crushed = |s: &Season| {
            let mut g = Game::new(s.clone(), 1, None).unwrap();
            let mut squeezed = false;
            // Sorting has one robot and no bot: push it into its piece by hand.
            while !g.done() {
                g.step(Input {
                    x: if name == "sorting" { 1. } else { 0. },
                    ..Default::default()
                });
                squeezed |= !g.snapshot().deformed.is_empty();
            }
            assert!(g.conserved());
            let n = (g.ledger.iter())
                .filter(|e| e.kind.starts_with("Crushed "))
                .count();
            (n, squeezed)
        };
        let (first, _) = crushed(&s);
        assert_eq!(first, 0, "{name}: the first rules log nothing");
        s.engine_rules = Some(2);
        s.validate().unwrap();
        let (second, squeezed) = crushed(&s);
        if squeezed {
            assert!(
                second > 0,
                "{name}: something was squeezed and nothing logged"
            );
        } else {
            assert_eq!(name, "sorting", "arena squeezes a ball in every match");
            assert_eq!(second, 0);
        }
    }
}
