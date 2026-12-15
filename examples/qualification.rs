//! Independent removal and ledger checks on any installed package, outside the runtime.
//! Expectations come from the package's own Place ledger entries, not from engine state.
use frc_sim::{model::Restore, package::open, sim::*};
use std::path::Path;

fn main() {
    let path = std::env::args().nth(1).expect("qualification package");
    let (s, layout) = open(Path::new(&path)).unwrap();
    let stations = s.stations.clone().unwrap();
    let total: u32 = s.phases.iter().map(|p| p.ticks).sum();
    let first = s.phases[0].ticks;
    let mut g = Game::new(s, 42, None).unwrap();
    let (mut slot, mut group, mut stack) = (0, 0, 0);
    for tick in 1..=total {
        g.step(Input::default());
        assert!(g.conserved());
        // Once at the end of the first phase, then every second until each kind is seen.
        if tick != first && (tick < first || tick % 100 != 0 || (group > 0 && slot > 1)) {
            continue;
        }
        let before = g.snapshot();
        // Credit currently carried by each seated station, from its latest Place entry.
        let mut placed = std::collections::HashMap::new();
        for e in &g.ledger {
            if let Some(id) = e.kind.strip_prefix("Place ") {
                placed.insert(id.to_string(), e.delta);
            }
        }
        let credit = |id: &str| placed.get(id).copied();
        for &j in &before.removable {
            let st = &stations[j];
            let restore = st.socket.as_ref().unwrap().restore.unwrap();
            let upper = before.removable.iter().copied().find(|&k| {
                stations[k].socket.as_ref().unwrap().supported_by.as_ref() == Some(&st.id)
            });
            let expected = match restore {
                Restore::Slot => credit(&st.id).unwrap(),
                // A pool pays its lowest occupied credit.
                Restore::Group => before
                    .removable
                    .iter()
                    .map(|&k| &stations[k])
                    .filter(|t| t.side == st.side && t.group == st.group)
                    .filter_map(|t| credit(&t.id))
                    .min()
                    .unwrap(),
            };
            if (restore == Restore::Slot && slot > 1 && tick != first)
                || (restore == Restore::Group && group > 0)
                || g.dislodge(j).is_err()
            {
                continue;
            }
            let after = g.snapshot();
            let mut score = before.score;
            score[st.side] -= expected;
            assert_eq!(after.score, score, "{} at {tick}", st.id);
            assert!(g
                .ledger
                .iter()
                .rev()
                .take(2)
                .any(|e| e.kind == format!("Dislodged {}", st.id) && e.delta == -expected));
            if let Some(k) = upper {
                // The survivor settles into the base seat with its own identity.
                assert!(!after.removable.contains(&k) && after.removable.contains(&j));
                assert!(g.dislodge(k).is_err());
                stack += 1;
            } else {
                assert!(!after.removable.contains(&j));
                assert!(g.dislodge(j).is_err());
            }
            match restore {
                Restore::Slot => slot += 1,
                Restore::Group => group += 1,
            }
            println!(
                "tick {tick}, removed {} ({restore:?}), {:?} -> {:?}, counters {:?} -> {:?}",
                st.id,
                before.score,
                after.score,
                before.rules[st.side].counters,
                after.rules[st.side].counters
            );
            assert!(g.conserved());
            break;
        }
    }
    let declared = |kind| {
        stations
            .iter()
            .filter_map(|t| t.socket.as_ref()?.restore)
            .any(|r| r == kind)
    };
    assert!(slot > 0 || !declared(Restore::Slot), "no slot removal seen");
    assert!(
        group > 0 || !declared(Restore::Group),
        "no pooled removal seen"
    );
    assert!(g.done());
    let mut totals = [0; 2];
    for e in &g.ledger {
        totals[e.side] += e.delta;
    }
    assert_eq!(totals, g.snapshot().score);
    println!(
        "{} tags, {total} ticks conserved, {slot} slot, {group} pooled and {stack} stacked removals, ledger reconciles to {totals:?}",
        layout.tags.len()
    );
}
