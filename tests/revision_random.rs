//! Random revisions of small robots where the true pairing of parts is known, because each part
//! is made with an identity that the revision keeps. Rows of copies at 20 to 200 mm pitch are
//! deleted from, inserted into, nudged, moved, renamed, and the whole robot is turned.
//!
//! The pass rule: no part is paired with a part that is not itself unless the pairing is named
//! as not certain, and no setting of a joint lands on another part's joint without a line under
//! Check. How often the user is asked is printed. A copy that is exactly where another one was
//! cannot be told from it by its place: there the joint must be named by its mate.
#[path = "support/cad.rs"]
mod support;
use frc_sim::cad::{links, revise, Assembly, MateKind};
use std::collections::BTreeMap;
use support::{Cad, Y};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = (self.0.wrapping_mul(6364136223846793005)).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
    fn unit(&mut self) -> f32 {
        (self.next() % 1_000_000) as f32 / 1_000_000.
    }
    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    fn way(&mut self) -> [f32; 3] {
        loop {
            let v = [
                self.between(-1., 1.),
                self.between(-1., 1.),
                self.between(-1., 1.),
            ];
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if n > 0.2 && n <= 1. {
                return v.map(|x| x / n);
            }
        }
    }
}
/// The cases are the same on every run. RANDOM_SEED gives other ones.
fn seed(usual: u64) -> u64 {
    std::env::var("RANDOM_SEED")
        .map_or(usual, |s| s.parse().expect("RANDOM_SEED is a whole number"))
}
/// One copy in a row: who it is, where, and under which name.
#[derive(Clone)]
struct Copy {
    who: usize,
    at: [f32; 3],
    name: String,
}
#[derive(Clone)]
struct Robot {
    rows: Vec<Vec<Copy>>,
    /// The turn about Z and the shift of the whole drawing.
    placed: (f32, [f32; 3]),
}
const FRAME: [[f32; 3]; 6] = [
    [0., 0., 0.05],
    [0.4, 0.1, 0.1],
    [-0.3, 0.35, 0.2],
    [0.2, -0.4, 0.4],
    [-0.35, -0.2, 0.6],
    [0.1, 0.3, 0.8],
];
fn add(a: [f32; 3], b: [f32; 3], by: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + b[k] * by)
}
/// The drawing, and for each identity the id of its part.
fn draw(name: &str, r: &Robot, dir: &std::path::Path) -> (Assembly, BTreeMap<usize, u32>) {
    let mut c = Cad::new(name);
    let frame = c.brick("Bot/Frame/Rail", FRAME[0], [0.7, 0.6, 0.05], 5.);
    for (k, at) in FRAME.iter().enumerate().skip(1) {
        let size = [0.03 + 0.01 * k as f32, 0.05, 0.02 + 0.005 * k as f32];
        let p = c.brick(&format!("Bot/Frame/Post {k}"), *at, size, 0.5);
        c.fasten(p, frame);
    }
    let mut ids = BTreeMap::new();
    for (n, row) in r.rows.iter().enumerate() {
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for copy in row {
            // Numbered in file order, as tools/robot.py numbers the copies of a part.
            let k = seen.entry(&copy.name).or_default();
            *k += 1;
            let path = if *k == 1 {
                format!("Bot/Row {n}/{}", copy.name)
            } else {
                format!("Bot/Row {n}/{} <{k}>", copy.name)
            };
            let part = c.drum(&path, copy.at, 0.008, 0.03, 0.1);
            c.parts[part].name.clone_from(&copy.name);
            c.mate(
                &format!("J{}", copy.who),
                MateKind::Revolute,
                part,
                frame,
                copy.at,
                Y,
            );
            ids.insert(copy.who, part as u32);
        }
    }
    let (_, a) = c.turned(r.placed.0, r.placed.1).write(dir);
    (a, ids)
}

#[derive(Default, Debug)]
struct Tally {
    cases: usize,
    /// Cases in which something was not carried and the user is asked which part is which.
    asked: usize,
    /// Cases in which copies that moved were carried and named, and nothing else was in doubt.
    named: usize,
    /// Parts that are in both revisions, and how many of them were paired with themselves.
    parts: usize,
    right: usize,
    /// Paired with another part, and named as not certain.
    wrong_named: usize,
    /// The same name and shape exactly where another copy was: the two drawings do not differ.
    same_place: usize,
}
const KINDS: [&str; 7] = [
    "delete", "insert", "nudge", "move", "turn", "rename", "mixed",
];
const CASES: usize = 2_800;

#[test]
fn no_part_is_paired_with_another_without_a_word() {
    let mut rng = Rng(seed(0x5EED_2026));
    let tmp = tempfile::tempdir().unwrap();
    let mut tallies: Vec<Tally> = KINDS.iter().map(|_| Tally::default()).collect();
    let mut bad: Vec<String> = vec![];
    for case in 0..CASES {
        let kind = case % KINDS.len();
        // The old robot: one to three rows of two to six copies.
        let mut who = 0;
        let mut old = Robot {
            rows: vec![],
            placed: (0., [0.; 3]),
        };
        let mut pitches = vec![];
        for n in 0..1 + rng.pick(3) {
            let (pitch, along) = (rng.between(0.02, 0.2), rng.way());
            let start = [
                rng.between(-0.3, 0.3),
                rng.between(-0.3, 0.3),
                1. + n as f32,
            ];
            let row = (0..2 + rng.pick(5))
                .map(|k| {
                    who += 1;
                    Copy {
                        who,
                        at: add(start, along, pitch * k as f32),
                        name: format!("Roller {n}"),
                    }
                })
                .collect();
            old.rows.push(row);
            pitches.push((pitch, along));
        }
        let mut new = old.clone();
        let mut edit = |kind: usize, new: &mut Robot, rng: &mut Rng| {
            let n = rng.pick(new.rows.len());
            let (pitch, along) = pitches[n];
            let row = &mut new.rows[n];
            match kind {
                0 if row.len() > 1 => {
                    row.remove(rng.pick(row.len()));
                }
                1 => {
                    who += 1;
                    // On the row's own pitch past an end, between two, or anywhere.
                    let at = match rng.pick(4) {
                        0 => add(row[row.len() - 1].at, along, pitch),
                        1 => add(row[0].at, along, -pitch),
                        2 => add(
                            row[rng.pick(row.len())].at,
                            along,
                            pitch * rng.between(0.2, 0.8),
                        ),
                        _ => add(row[0].at, rng.way(), rng.between(0.01, 0.4)),
                    };
                    let copy = Copy {
                        who,
                        at,
                        name: row[0].name.clone(),
                    };
                    row.insert(rng.pick(row.len() + 1), copy);
                }
                2 => {
                    // Each copy a little, on its own, or all of them by the same.
                    let all = add([0.; 3], rng.way(), rng.between(0.0006, 0.006));
                    let each = rng.pick(2) == 0;
                    for c in row.iter_mut() {
                        c.at = if each {
                            add(c.at, rng.way(), rng.between(0.0006, 0.006))
                        } else {
                            add(c.at, all, 1.)
                        };
                    }
                }
                3 => {
                    // The whole row: along itself by any part of a pitch or more, or anywhere.
                    let by = if rng.pick(2) == 0 {
                        add([0.; 3], along, pitch * rng.between(-1.6, 1.6))
                    } else {
                        add([0.; 3], rng.way(), rng.between(0.005, 0.3))
                    };
                    let from = rng.pick(row.len());
                    let some = rng.pick(3) == 0;
                    for (k, c) in row.iter_mut().enumerate() {
                        if !some || k >= from {
                            c.at = add(c.at, by, 1.);
                        }
                    }
                }
                4 => {
                    new.placed = (
                        if rng.pick(3) == 0 {
                            std::f32::consts::FRAC_PI_2 * (1 + rng.pick(3)) as f32
                        } else {
                            rng.between(-3.1, 3.1)
                        },
                        [
                            rng.between(-0.5, 0.5),
                            rng.between(-0.5, 0.5),
                            rng.between(0., 0.2),
                        ],
                    );
                }
                5 => {
                    let k = rng.pick(row.len());
                    row[k].name = format!("Idler {n}");
                    if rng.pick(3) == 0 {
                        row[k].at = add(row[k].at, rng.way(), rng.between(0.001, 0.05));
                    }
                }
                _ => {}
            }
        };
        if kind == 6 {
            for _ in 0..2 + rng.pick(3) {
                let k = rng.pick(6);
                edit(k, &mut new, &mut rng);
            }
        } else {
            edit(kind, &mut new, &mut rng);
        }
        let dir = tmp.path().join(format!("{case}"));
        let (a, ia) = draw("Robot", &old, &dir);
        let (b, ib) = draw("Robot rev B", &new, &dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let said = |what: String| format!("case {case} ({}): {what}", KINDS[kind]);

        // The parts.
        let p = revise::pairing(&a, &b);
        let (sin, cos) = new.placed.0.sin_cos();
        let placed = |v: [f32; 3]| {
            add(
                [cos * v[0] - sin * v[1], sin * v[0] + cos * v[1], v[2]],
                new.placed.1,
                1.,
            )
        };
        let t = &mut tallies[kind];
        t.cases += 1;
        let mut same_place = vec![];
        for row in &old.rows {
            for c in row {
                let i = ia[&c.who];
                let truth = ib.get(&c.who).copied();
                let got = p.map[i as usize];
                let named = p.unsure.iter().any(|u| u.part == i);
                t.parts += usize::from(truth.is_some());
                if got == truth {
                    t.right += usize::from(truth.is_some());
                    continue;
                }
                let Some(k) = got else { continue };
                // Exactly where this copy was, with its name and shape: nothing in the two
                // drawings tells it from this copy.
                let there = b.parts[k as usize].com;
                let here = placed(c.at);
                let far = (0..3)
                    .map(|x| (there[x] - here[x]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                if far <= 0.0005 && b.parts[k as usize].name == c.name {
                    t.same_place += 1;
                    same_place.push(k);
                } else if named {
                    t.wrong_named += 1;
                } else {
                    bad.push(said(format!(
                        "part {} was paired with {} and not named; the truth is {truth:?}",
                        a.parts[i as usize].name, b.parts[k as usize].name
                    )));
                }
            }
        }
        let open = p.unsure.iter().any(|u| !u.carried);
        t.asked += usize::from(open);
        t.named += usize::from(!open && !p.unsure.is_empty());

        // The settings: every joint of the old robot gets a ratio of its own, and after the
        // carry each ratio is on the part it was set on, or the list names the part's kind.
        let mut s = links::suggest(&a);
        for j in &mut s.joints {
            j.ratio = Some(j.name[1..].parse::<f32>().unwrap() + 1.5);
        }
        let (next, r) = revise::carry(&a, &s, &b);
        links::check(&b, &next).unwrap();
        for j in &next.joints {
            let Some(ratio) = j.ratio else { continue };
            let whose = (ratio - 1.5).round() as usize;
            let parts = &next.groups[j.group].parts;
            // The joint is still on the part it was set on. Parts that joined its group are
            // another matter, and are named under New.
            if parts.iter().any(|k| ib.get(&whose) == Some(k)) {
                continue;
            }
            if parts.iter().any(|k| same_place.contains(k)) {
                // The drawings do not tell these copies apart, and the names of the mates do.
                let word = format!("but the mate J{whose} that held it is on");
                if ib.contains_key(&whose) && !r.check.iter().any(|l| l.contains(&word)) {
                    bad.push(said(format!(
                        "joint J{whose} is on another copy than its mate, and Check does not say so: {:#?}",
                        revise::summary(&r)
                    )));
                }
                continue;
            }
            let name = &b.parts[parts[0] as usize].name;
            let kinds: Vec<&str> = (old.rows.iter().flatten())
                .filter(|c| c.who == whose)
                .map(|c| c.name.as_str())
                .collect();
            if !r.check.iter().any(|l| {
                kinds.iter().any(|k| l.starts_with(&format!("{k}: ")))
                    || l.starts_with(&format!("{name}: "))
            }) {
                bad.push(said(format!(
                    "the ratio of joint J{whose} is on {name}, which is another part, and Check does not say so: {:#?}",
                    revise::summary(&r)
                )));
            }
        }
    }
    let mut all = Tally::default();
    println!(
        "{:<8} {:>6} {:>7} {:>7} {:>9} {:>12} {:>11}",
        "kind", "cases", "asked", "named", "right", "wrong,named", "same place"
    );
    for (k, t) in tallies.iter().enumerate() {
        println!(
            "{:<8} {:>6} {:>7} {:>7} {:>4}/{:<4} {:>12} {:>11}",
            KINDS[k], t.cases, t.asked, t.named, t.right, t.parts, t.wrong_named, t.same_place
        );
        all.cases += t.cases;
        all.asked += t.asked;
        all.named += t.named;
        all.parts += t.parts;
        all.right += t.right;
        all.wrong_named += t.wrong_named;
        all.same_place += t.same_place;
    }
    println!(
        "{} cases: the user is asked in {} ({:.0}%), told of a carried pairing in {} more ({:.0}%). {} of {} parts paired with themselves, {} paired with another and named, {} not told apart because they are exactly where another copy was, {} wrong without a word.",
        all.cases,
        all.asked,
        100. * all.asked as f32 / all.cases as f32,
        all.named,
        100. * all.named as f32 / all.cases as f32,
        all.right,
        all.parts,
        all.wrong_named,
        all.same_place,
        bad.len()
    );
    assert!(
        bad.is_empty(),
        "{} wrong without a word:\n{}",
        bad.len(),
        bad[..bad.len().min(12)].join("\n")
    );
    assert!(all.cases >= 2_000);
}
