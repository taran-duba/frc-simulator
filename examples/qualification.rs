//! Independent checks on the locally authored qualification fixture, outside the runtime.
use frc_sim::{package::open, sim::*};
use std::path::Path;

fn main() {
    let path = std::env::args().nth(1).expect("qualification package");
    let (s, layout) = open(Path::new(&path)).unwrap();
    assert_eq!(layout.tags.len(), 22);
    let stations = s.stations.clone().unwrap();
    let mut g = Game::new(s, 42, None).unwrap();
    let mut branch = false;
    let mut stack = false;
    for tick in 1..=15600 {
        g.step(Input::default());
        assert!(g.conserved());
        if tick != 1500 && (tick < 2000 || tick % 100 != 0 || stack) {
            continue;
        }
        let before = g.snapshot();
        for &j in &before.removable {
            let st = &stations[j];
            let upper = before.removable.iter().find(|&&k| {
                stations[k].socket.as_ref().unwrap().supported_by.as_ref() == Some(&st.id)
            });
            if tick == 1500 {
                if st.group.as_deref() != Some("L4") {
                    continue;
                }
            } else if upper.is_none() {
                continue;
            }
            if g.dislodge(j).is_err() {
                continue;
            }
            let after = g.snapshot();
            let mut expected = before.score;
            expected[st.side] -= if tick == 1500 { 7 } else { 2 };
            assert_eq!(after.score, expected);
            assert_eq!(
                before.rules[st.side].counters.get("autoCount"),
                after.rules[st.side].counters.get("autoCount")
            );
            if let Some(&k) = upper {
                assert!(!after.removable.contains(&k) && after.removable.contains(&j));
                assert!(g.dislodge(k).is_err());
                stack = true;
            } else {
                assert!(!after.removable.contains(&j));
                assert!(g.dislodge(j).is_err());
                branch = true;
            }
            println!(
                "tick {tick}, removed {}, {:?} -> {:?}",
                st.id, before.score, after.score
            );
            assert!(g.conserved());
            break;
        }
    }
    assert!(branch && stack && g.done());
    let mut totals = [0; 2];
    for e in &g.ledger {
        totals[e.side] += e.delta;
    }
    assert_eq!(totals, g.snapshot().score);
    println!("15600 ticks conserved, ledger reconciles to {totals:?}");
}
