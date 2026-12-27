//! Joins STEP part occurrences to the components of a `Definition`.
//!
//! The two come from different exporters of one assembly, so neither a name nor a position is
//! enough: repeated parts share a name, parts in one sketch share an origin, and STEP writers
//! change characters. A pair needs a name in common and the same place. A name that occurs once
//! on each side pairs without the place, and is marked so that nothing relies on its position.
use super::super::Component;
use std::collections::{BTreeMap, BTreeSet};

/// Same place: origins this close, m, and axes this close, as a quaternion difference (0.5°).
const NEAR: f64 = 5e-4;
const TURN: f64 = 0.0044;
/// Centres of mass this close confirm a pair, m; this far apart contradict it. Between the two,
/// CAD and solid can differ because the CAD part is not uniform.
const COM: f64 = 1e-3;
const FAR: f64 = 5e-3;
/// Two candidates closer in cost than this are a tie, m.
const TIE: f64 = 1e-4;
/// Candidates kept per leaf. More than this many parts in one place are a tie anyway.
const MANY: usize = 64;

pub struct Leaf<'a> {
    pub name: &'a str,
    pub path: &'a [String],
    pub position: [f64; 3],
    pub rotation: [f64; 4],
    pub com: [f64; 3],
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub component: usize,
    /// The place agreed as well as the name.
    pub placed: bool,
}

/// An instance name without its number: `Arm-2` (SolidWorks), `Arm <2>` (Onshape), `Arm:2`, `Arm (2)`.
fn part_of(instance: &str) -> &str {
    let t = instance.trim_end();
    let open = match t.chars().last() {
        Some('>') => '<',
        Some(')') => '(',
        _ => {
            let stem = t.trim_end_matches(|c: char| c.is_ascii_digit());
            return match stem.strip_suffix(['-', ':']) {
                Some(s) if stem.len() < t.len() && !s.is_empty() => s,
                _ => t,
            };
        }
    };
    match t[..t.len() - 1].rsplit_once(open) {
        Some((s, n)) if !s.trim().is_empty() && n.parse::<u32>().is_ok() => s,
        _ => t,
    }
}
fn plain(name: &str) -> String {
    let words: Vec<_> = name
        .split(|c: char| c.is_whitespace() || c == '_')
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ").to_lowercase()
}
/// What survives any STEP writer: letters outside ASCII come out escaped, replaced or doubled.
/// Empty when that is too little to go by: 板1 and 轴1 are not both "1".
fn bare(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let all = name.chars().filter(|c| c.is_alphanumeric()).count();
    if kept.len() < 3 || kept.len() * 3 < all * 2 {
        return String::new();
    }
    kept
}
/// Names an item can go by, from the strictest reading to the loosest. True marks a part name cut
/// at its last number, which may be the part's own: Plate-1 and Plate-2 can be two parts. It
/// meets only names that were not cut.
fn keys(name: &str, path: &[String], loose: usize) -> BTreeMap<String, bool> {
    let read = if loose < 2 { plain } else { bare };
    let mut keys = BTreeMap::new();
    if loose > 0 {
        let instance = path.last().map_or("", |s| s);
        keys.insert(read(part_of(name)), true);
        // An instance written like the part has no number of its own.
        keys.insert(read(part_of(instance)), instance.trim() == name.trim());
    }
    keys.insert(read(name), false);
    keys.remove("");
    keys
}
fn wide<const N: usize>(v: [f32; N]) -> [f64; N] {
    v.map(f64::from)
}
fn dist<const N: usize>(a: [f64; N], b: [f64; N], sign: f64) -> f64 {
    let sum: f64 = a.iter().zip(b).map(|(a, b)| (a - sign * b).powi(2)).sum();
    sum.sqrt()
}
/// How far two placements are apart, or None when they are not the same place.
fn place(l: &Leaf, c: &Component) -> Option<f64> {
    let (p, q) = (wide(c.placement.position), wide(c.placement.rotation));
    let (d, turn) = (
        dist(l.position, p, 1.),
        dist(l.rotation, q, 1.).min(dist(l.rotation, q, -1.)),
    );
    // A turn moves the part's far end, so weigh it as if at 0.1 m.
    (d <= NEAR && turn <= TURN).then_some(d + turn * 0.1)
}
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// The placement, with the centre of mass not against it.
    Both,
    /// The centre of mass alone: some STEP writers bake the placement into the shape.
    Centre,
    /// The placement alone, for a CAD part whose centre is far from its solid's.
    Place,
}

/// For each leaf, its component.
pub fn pair(leaves: &[Leaf], components: &[Component]) -> Vec<Option<Pair>> {
    let mut found = vec![None; leaves.len()];
    let mut taken = vec![false; components.len()];
    for loose in 0..3 {
        for by in [By::Both, By::Centre, By::Place] {
            near(leaves, components, loose, by, &mut found, &mut taken);
        }
    }
    for read in [plain, bare] {
        let mut names = BTreeMap::<String, [Vec<usize>; 2]>::new();
        for (i, l) in leaves.iter().enumerate() {
            names.entry(read(l.name)).or_default()[0].push(i);
        }
        for (i, c) in components.iter().enumerate() {
            names.entry(read(&c.name)).or_default()[1].push(i);
        }
        for (name, [l, c]) in names {
            if let ([l], [c], false) = (l.as_slice(), c.as_slice(), name.is_empty()) {
                if found[*l].is_none() && !taken[*c] {
                    taken[*c] = true;
                    found[*l] = Some(Pair {
                        component: *c,
                        placed: false,
                    });
                }
            }
        }
    }
    found
}
fn near(
    leaves: &[Leaf],
    components: &[Component],
    loose: usize,
    by: By,
    found: &mut [Option<Pair>],
    taken: &mut [bool],
) {
    let at = |c: &Component| match by {
        By::Centre => c.com.map(|p| f64::from(p[0])),
        _ => Some(f64::from(c.placement.position[0])),
    };
    // Components under each name, along X, so a leaf only meets the ones beside it.
    // With only the placement to go by, a cut name is not enough.
    let mut named = BTreeMap::<(String, bool), Vec<(f64, usize)>>::new();
    let usable = |cut: bool| !cut || by != By::Place;
    for (i, c) in components.iter().enumerate().filter(|(i, _)| !taken[*i]) {
        if let Some(x) = at(c) {
            for (key, cut) in keys(&c.name, &c.path, loose) {
                if usable(cut) {
                    named.entry((key, cut)).or_default().push((x, i));
                }
            }
        }
    }
    for list in named.values_mut() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let cost = |l: &Leaf, c: &Component| {
        let apart = c.com.map(|com| dist(l.com, wide(com), 1.));
        match by {
            By::Both => place(l, c)
                .filter(|_| apart.is_none_or(|d| d <= FAR))
                .map(|d| d + apart.unwrap_or(0.)),
            By::Centre => apart.filter(|d| *d <= COM),
            By::Place => place(l, c),
        }
    };
    let mut pairs = Vec::new();
    for (i, l) in leaves
        .iter()
        .enumerate()
        .filter(|(i, _)| found[*i].is_none())
    {
        let (x, tol) = match by {
            By::Centre => (l.com[0], COM),
            _ => (l.position[0], NEAR),
        };
        for (key, cut) in keys(l.name, l.path, loose) {
            for other in [false, true] {
                let list = named.get(&(key.clone(), other));
                let Some(list) = list.filter(|_| usable(cut) && !(cut && other)) else {
                    continue;
                };
                let from = list.partition_point(|c| c.0 < x - tol);
                pairs.extend(
                    list[from..]
                        .iter()
                        .take_while(|c| c.0 <= x + tol)
                        .filter_map(|&(_, c)| Some((cost(l, &components[c])?, i, c)))
                        .take(MANY),
                );
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    // Two keys can name the same pair.
    pairs.dedup();
    // Parts drawn in one place share an origin. When only the placement speaks for a component
    // and leaves with different centres fit it equally well, any choice would be a guess.
    // So it is with more components than leaves: which one has no shape is not known.
    let silent = |c: usize| by == By::Place || (by == By::Both && components[c].com.is_none());
    let mut best = BTreeMap::<usize, (f64, usize)>::new();
    let mut tied = BTreeSet::new();
    let mut alike = BTreeMap::<usize, (f64, Vec<usize>)>::new();
    let mut fit = BTreeMap::<usize, usize>::new();
    for &(d, l, c) in pairs.iter().filter(|p| silent(p.2)) {
        let first = *best.entry(c).or_insert((d, l));
        if d - first.0 <= TIE {
            *fit.entry(c).or_default() += 1;
            if dist(leaves[l].com, leaves[first.1].com, 1.) > COM {
                tied.insert(c);
            }
        }
        let rivals = alike.entry(l).or_insert((d, Vec::new()));
        if d - rivals.0 <= TIE {
            rivals.1.push(c);
        }
    }
    for (_, rivals) in alike.values() {
        if rivals.iter().any(|c| rivals.len() > fit[c]) {
            tied.extend(rivals);
        }
    }
    for (_, l, c) in pairs {
        if found[l].is_none() && !taken[c] && !tied.contains(&c) {
            taken[c] = true;
            found[l] = Some(Pair {
                component: c,
                placed: true,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::Placement;
    use super::*;

    fn part(name: &str, instance: &str, at: [f32; 3], com: Option<[f32; 3]>) -> Component {
        Component {
            path: vec!["Arm-1".into(), instance.into()],
            name: name.into(),
            part_number: None,
            material: None,
            mass: None,
            com,
            inertia: None,
            placement: Placement {
                position: at,
                ..Default::default()
            },
            fixed: false,
        }
    }
    /// The leaf a STEP writer would give for a component, under another name.
    fn run(parts: &[Component], leaves: &[(&str, &str, [f64; 3], [f64; 3])]) -> Vec<Option<Pair>> {
        let paths: Vec<_> = leaves.iter().map(|l| [l.1.to_string()]).collect();
        let leaves: Vec<_> = leaves
            .iter()
            .zip(&paths)
            .map(|(l, path)| Leaf {
                name: l.0,
                path,
                position: l.2,
                rotation: [0., 0., 0., 1.],
                com: l.3,
            })
            .collect();
        pair(&leaves, parts)
    }
    const fn at(component: usize) -> Option<Pair> {
        Some(Pair {
            component,
            placed: true,
        })
    }
    #[test]
    fn instance_numbers_are_dropped_and_part_numbers_kept() {
        for (given, want) in [
            ("Bracket-1", "Bracket"),
            ("Bracket <12>", "Bracket "),
            ("Bracket<2>", "Bracket"),
            ("Bracket:3", "Bracket"),
            ("Bracket (4)", "Bracket "),
            ("Bracket", "Bracket"),
            ("-3", "-3"),
            ("Tube 2x1", "Tube 2x1"),
            ("Plate (left)", "Plate (left)"),
            ("Wheel é<1>", "Wheel é"),
        ] {
            assert_eq!(part_of(given), want, "{given}");
        }
    }
    #[test]
    fn names_from_each_exporter_and_mangled_ones_meet_at_the_same_place() {
        let o = [0.; 3];
        for (name, instance, leaf, step) in [
            ("Bracket", "Bracket-1", "Bracket", "Bracket-1"),
            ("Bracket", "Bracket <1>", "Bracket <1>", ""),
            ("Bracket", "Bracket-1", "NAUO12", "Bracket<1>"),
            ("Plate-1", "Plate-1-1", "0", "Plate-1 <3>"),
            ("Plaque d'été", "x", "Plaque d'?t?", "NAUO3"),
            ("Front_Rail", "x", "FRONT RAIL", "y"),
        ] {
            let found = run(
                &[part(name, instance, o.map(|v| v as f32), None)],
                &[(leaf, step, o, o)],
            );
            assert_eq!(found, [at(0)], "{name} and {leaf}");
        }
        let found = run(
            &[part("Bracket", "a", [0.; 3], None)],
            &[("Gusset", "b", o, o)],
        );
        assert_eq!(
            found,
            [None],
            "the same place with another name is not a pair"
        );
    }
    #[test]
    fn repeated_parts_need_the_place_and_a_single_one_does_not() {
        let bolts = [
            part("Bolt", "Bolt-1", [0.; 3], None),
            part("Bolt", "Bolt-2", [0.1, 0., 0.], None),
        ];
        let leaf = |x: f64| ("Bolt", "q", [x, 0., 0.], [x, 0., 0.]);
        assert_eq!(run(&bolts, &[leaf(0.1), leaf(0.)]), [at(1), at(0)]);
        assert_eq!(run(&bolts, &[leaf(0.05), leaf(0.1)]), [None, at(1)]);
        let alone = Some(Pair {
            component: 0,
            placed: false,
        });
        assert_eq!(run(&bolts[..1], &[leaf(0.05)]), [alone]);
        // WCP-0941 and WCP-0942 are different parts, not two instances of "WCP".
        let gear = [part("WCP-0941", "g", [0.; 3], None)];
        assert_eq!(run(&gear, &[("WCP-0942", "h", [1.; 3], [1.; 3])]), [None]);
    }
    #[test]
    fn parts_drawn_at_one_origin_are_told_apart_by_centre_or_left_alone() {
        let o = [0.; 3];
        let leaves = [
            ("Tab", "q", o, [0.2, 0., 0.]),
            ("Tab", "q", o, [0.1, 0., 0.]),
        ];
        let known = [
            part("Tab", "a", [0.; 3], Some([0.1, 0., 0.])),
            part("Tab", "b", [0.; 3], Some([0.2, 0., 0.])),
        ];
        assert_eq!(run(&known, &leaves), [at(1), at(0)]);
        let silent = [
            part("Tab", "a", [0.; 3], None),
            part("Tab", "b", [0.; 3], None),
        ];
        assert_eq!(run(&silent, &leaves), [None, None]);
        // A writer that bakes the placement in leaves only the centre to go by.
        let moved = [
            part("Tab", "a", [0.1, 0., 0.], Some([0.1, 0., 0.])),
            part("Tab", "b", [0.2, 0., 0.], Some([0.2, 0., 0.])),
        ];
        assert_eq!(run(&moved, &leaves), [at(1), at(0)]);
    }
    #[test]
    fn names_that_differ_by_a_part_number_are_different_parts() {
        let o = [0.; 3];
        // Parts drawn in one Onshape studio all sit at the origin. Each of these is in only one of
        // the two files.
        let far = Some([0.3, 0., 0.]);
        for (name, instance, leaf, step, com) in [
            ("Plate-1", "Plate-1 <1>", "Plate-2", "Plate-2 <1>", None),
            ("WCP-0941", "WCP-0941-1", "WCP-0942", "NAUO3", None),
            ("Plate-1", "Plate-1 <1>", "Plate-2", "Plate-2", None),
            ("Plate", "Plate <1>", "Plate-2", "Plate-2 <1>", far),
            ("板1", "板1 <1>", "轴1", "轴1 <1>", None),
        ] {
            let found = run(&[part(name, instance, [0.; 3], com)], &[(leaf, step, o, o)]);
            assert_eq!(found, [None], "{name} and {leaf}");
        }
    }
    #[test]
    fn one_shape_for_two_alike_components_is_not_guessed() {
        let o = [0.; 3];
        let two = [
            part("Tab", "a", [0.; 3], None),
            part("Tab", "b", [0.; 3], None),
        ];
        assert_eq!(run(&two, &[("Tab", "q", o, o)]), [None]);
        // Two copies in one place are the same thing twice.
        let both = run(&two, &[("Tab", "q", o, o), ("Tab", "r", o, o)]);
        assert_eq!(both, [at(0), at(1)]);
    }
}
