//! A later revision of a robot that is already set up.
//!
//! Every edit in the CAD system gives a new file, and a new import has a new id and an empty
//! setup. `carry` takes the setup of the earlier import over to the new one: which way is up,
//! part masses and catalog choices, what is left out, the groups that move and their joints,
//! motors and ratios. It says what it kept, what changed, what is new and what it could not
//! carry, and it never decides between two equally good answers: such a part counts as new and
//! is named.
//!
//! How parts are told to be the same, strongest first:
//! 1. the same place in the assembly tree (instance path below the robot's own name);
//! 2. the same part number or name, the nearest copy, and no further than `NEAR`;
//! 3. the same shape in the same place under another name.
//!
//! What the user changed by hand is told from what the app suggested by suggesting again for the
//! old import. A joint value the user never touched follows the new CAD; one they set stays.
use super::links::{self, vec};
use super::{parts, team, Assembly, Group, Joint, Part, PartSetup, Setup};
use crate::model::V;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Copies of one part further apart than this are not taken for each other, m.
const NEAR: f32 = 0.1;
/// A part that moved or grew by less than this is the same part in the same place, m.
const SAME: f32 = 0.0005;
/// Under another name, a part is the same only this close, m, and with this share of its volume.
const RENAMED: (f32, f32) = (0.002, 0.01);
/// Parts of one group that moved by amounts this far apart did not move as one piece, m.
const RIGID: f32 = 0.002;
/// Most lines of one kind kept in a report. The count is always exact.
const LINES: usize = 40;

record!(Origin {
    /// `Assembly.id` and name of the import the setup was taken from.
    from: String,
    name: String,
    /// 2 for the first revision of a robot, 3 for the next.
    number: u32,
    /// `Assembly.id` and name of the revisions before that one, nearest first.
    #[serde(default, skip_serializing_if="Vec::is_empty")] earlier:Vec<(String,String)>
});
/// `Assembly.id` and name of every earlier revision of the robot this setup belongs to, nearest
/// first.
pub fn ancestors(s: &Setup) -> Vec<(String, String)> {
    let Some(o) = &s.revises else { return vec![] };
    let mut out = vec![(o.from.clone(), o.name.clone())];
    out.extend(o.earlier.iter().cloned());
    out
}
/// How the parts of two imports correspond, and what became of the setup.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Carried {
    pub from: String,
    pub from_name: String,
    pub to: String,
    /// For each part of the old import, the same part in the new one.
    pub map: Vec<Option<u32>>,
    /// Parts in both, unchanged.
    pub same: usize,
    /// Parts in both that moved, changed shape or got another name: counts, then examples.
    pub moved: Lines,
    pub reshaped: Lines,
    pub renamed: Lines,
    /// Parts only in the new import, and only in the old one.
    pub added: Lines,
    pub removed: Lines,
    /// Settings that came over as they were, in plain words.
    pub kept: Vec<String>,
    /// Settings that came over but should be looked at, with the reason.
    pub check: Vec<String>,
    /// Settings that could not come over, with what they were.
    pub lost: Vec<String>,
    /// What the new CAD brought that the old setup did not have.
    pub new: Vec<String>,
}
/// A count with its first examples.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Lines {
    pub count: usize,
    pub some: Vec<String>,
}
impl Lines {
    fn add(&mut self, line: String) {
        self.count += 1;
        if self.some.len() < LINES {
            self.some.push(line);
        }
    }
}
impl Carried {
    /// Whether anything needs the user's eye before the robot is used.
    pub fn clean(&self) -> bool {
        self.check.is_empty() && self.lost.is_empty()
    }
    /// The new id of an old part.
    pub fn part(&self, old: u32) -> Option<u32> {
        self.map.get(old as usize).copied().flatten()
    }
}

fn centre(p: &Part) -> V {
    links::center(p)
}
/// The distance between two points, for tests of this module's results.
pub fn far_for_tests(a: V, b: V) -> f32 {
    far(a, b)
}
fn far(a: V, b: V) -> f32 {
    (vec(a) - vec(b)).norm()
}
fn sizes(p: &Part) -> V {
    let mut d = links::dims(p);
    d.sort_by(f32::total_cmp);
    d
}
fn bare(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
fn mm(x: f32) -> String {
    format!("{:.1} mm", x * 1000.)
}

/// A path component without its copy number: "Roller <3>" is "Roller".
fn uncounted(c: &str) -> &str {
    let t = c.trim_end();
    match t.strip_suffix('>').and_then(|x| x.rsplit_once('<')) {
        Some((head, n)) if !n.is_empty() && n.bytes().all(|d| d.is_ascii_digit()) => {
            head.trim_end()
        }
        _ => t,
    }
}
/// How parts of two imports correspond, and where that could not be told for sure.
pub struct Paired {
    /// For each part of the old import, the same part in the new one.
    pub map: Vec<Option<u32>>,
    /// One sentence for each family of like parts whose copies could not be told apart.
    pub doubts: Vec<String>,
}
/// Most old-times-new pairs of one family that are looked at one by one. Beyond it the copies
/// that did not stay in place count as gone and new, and that is said.
const PAIRS: usize = 40_000;
/// Copies that moved by the same amount to within this moved together, m.
const TOGETHER: f32 = 0.0015;

/// A grid over points, to find those near one without looking at all of them.
struct Grid {
    cell: f32,
    at: std::collections::HashMap<[i32; 3], Vec<usize>>,
}
impl Grid {
    fn key(&self, p: V) -> [i32; 3] {
        p.map(|x| (x / self.cell).floor() as i32)
    }
    fn new(cell: f32, points: impl Iterator<Item = (usize, V)>) -> Self {
        let mut g = Grid {
            cell,
            at: Default::default(),
        };
        for (i, p) in points {
            g.at.entry(g.key(p)).or_default().push(i);
        }
        g
    }
    /// Everything in the cells around `p`: all points within one cell size of it, and some more.
    fn around(&self, p: V) -> impl Iterator<Item = usize> + '_ {
        let k = self.key(p);
        (-1..=1).flat_map(move |x| {
            (-1..=1).flat_map(move |y| {
                (-1..=1).flat_map(move |z| {
                    (self.at.get(&[k[0] + x, k[1] + y, k[2] + z]).into_iter())
                        .flatten()
                        .copied()
                })
            })
        })
    }
}

/// What pairing has found so far.
struct Work {
    map: Vec<Option<u32>>,
    taken: Vec<bool>,
    doubts: Vec<String>,
}
/// Pairs the copies of one family: parts of the old and the new import that share a key. One
/// rule for copies that stayed, moved a little, moved far, were deleted or were inserted:
///
/// 1. A copy that is where one was, with its shape, is that one.
/// 2. Copies that moved by the same amount moved together: the shift that the most copies share
///    is taken first, the smallest of equally common ones before the larger. Deleting the first
///    of three rollers and lifting the other two is a shift of two, not three renumbered parts.
/// 3. What is left is paired nearest first, within `most`. That is a guess whenever the family
///    has more than one copy, and the family is then named in `doubts`.
fn family(a: &Assembly, b: &Assembly, old: &[usize], new: &[usize], most: f32, work: &mut Work) {
    let Work { map, taken, doubts } = work;
    let take = |i: usize, k: usize, map: &mut [Option<u32>], taken: &mut [bool]| {
        map[i] = Some(k as u32);
        taken[k] = true;
    };
    if let ([i], [k]) = (old, new) {
        // One of each is the same part wherever it went.
        return take(*i, *k, map, taken);
    }
    // 1. In place.
    let grid = Grid::new(2. * SAME, new.iter().map(|k| (*k, centre(&b.parts[*k]))));
    for &i in old {
        let (p, c) = (&a.parts[i], centre(&a.parts[i]));
        let mut best: Option<(f32, usize)> = None;
        for k in grid.around(c) {
            let q = &b.parts[k];
            let d = far(c, centre(q));
            let shape = (sizes(p).iter().zip(sizes(q))).all(|(x, y)| (x - y).abs() <= SAME);
            if !taken[k] && d <= SAME && shape && best.is_none_or(|x| d < x.0) {
                best = Some((d, k));
            }
        }
        if let Some((_, k)) = best {
            take(i, k, map, taken);
        }
    }
    let left = |map: &[Option<u32>], taken: &[bool]| -> (Vec<usize>, Vec<usize>) {
        (
            old.iter().copied().filter(|i| map[*i].is_none()).collect(),
            new.iter().copied().filter(|k| !taken[*k]).collect(),
        )
    };
    let (ro, rn) = left(map, taken);
    if ro.is_empty() || rn.is_empty() {
        return;
    }
    let name = &a.parts[ro[0]].name;
    if ro.len() * rn.len() > PAIRS {
        doubts.push(format!(
            "{name}: {} copies are not where they were and {} are in new places. That is too many to tell which is which, so they count as gone and new. Look at their joints, masses and whether they are left out.",
            ro.len(),
            rn.len()
        ));
        return;
    }
    // 2. Moved together.
    let shift = |i: usize, k: usize| -> V {
        let (p, q) = (centre(&a.parts[i]), centre(&b.parts[k]));
        [q[0] - p[0], q[1] - p[1], q[2] - p[2]]
    };
    loop {
        let (ro, rn) = left(map, taken);
        // Counted on two grids half a cell apart, so that equal shifts on a cell's edge still
        // meet in one cell of the other.
        let mut votes: BTreeMap<(bool, [i32; 3]), (usize, V)> = BTreeMap::new();
        for &i in &ro {
            for &k in &rn {
                let t = shift(i, k);
                for half in [false, true] {
                    let off = if half { 0.5 } else { 0. };
                    let cell = t.map(|x| (x / TOGETHER + off).round() as i32);
                    votes.entry((half, cell)).or_insert((0, t)).0 += 1;
                }
            }
        }
        // The shift most copies share; of equally common ones the smallest, then the first.
        let size = |t: &V| vec(*t).norm();
        let best = (votes.iter())
            .filter(|(_, v)| v.0 >= 2)
            .min_by(|x, y| {
                (y.1 .0.cmp(&x.1 .0))
                    .then(size(&x.1 .1).total_cmp(&size(&y.1 .1)))
                    .then(x.0.cmp(y.0))
            })
            .map(|(_, v)| v.1);
        let Some(t) = best else { break };
        // Each copy once: those that fit the shift best first.
        let mut fits: Vec<(f32, usize, usize)> = vec![];
        for &i in &ro {
            for &k in &rn {
                let d = far(shift(i, k), t);
                if d <= TOGETHER {
                    fits.push((d, i, k));
                }
            }
        }
        fits.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
        let mut made = 0;
        for (_, i, k) in fits {
            if map[i].is_none() && !taken[k] {
                take(i, k, map, taken);
                made += 1;
            }
        }
        if made == 0 {
            break;
        }
    }
    // 3. Nearest first.
    let (ro, rn) = left(map, taken);
    let mut pairs: Vec<(f32, usize, usize)> = vec![];
    for &i in &ro {
        for &k in &rn {
            let d = far(centre(&a.parts[i]), centre(&b.parts[k]));
            if d <= most {
                pairs.push((d, i, k));
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
    let (mut guessed, mut furthest) = (0, 0f32);
    for (d, i, k) in pairs {
        if map[i].is_none() && !taken[k] {
            take(i, k, map, taken);
            guessed += 1;
            furthest = furthest.max(d);
        }
    }
    if guessed > 0 {
        doubts.push(format!(
            "{name}: {guessed} of its {} could not be told apart from the others for sure. {} taken to be the nearest one left, {} away{}. If that is wrong, look at the joints, masses and left-out marks on them.",
            if old.len().max(new.len()) == 1 { "copies".to_string() } else { format!("{} copies", old.len().max(new.len())) },
            if guessed == 1 { "It was" } else { "Each was" },
            mm(furthest),
            if guessed == 1 { "" } else { " at most" }
        ));
    }
}

/// For each part of `a`, the same part in `b`.
pub fn pair(a: &Assembly, b: &Assembly) -> Vec<Option<u32>> {
    pairing(a, b).map
}
/// `pair`, with the families of like parts it had to guess in.
///
/// Parts are put into families three times over, by what is most telling first: their place in
/// the tree without copy numbers (tools/robot.py numbers copies in file order, so deleting one
/// renumbers the rest), their part number, their name. Each family is paired by `family`. A
/// part that is still alone is the same part under another name when exactly one new part has
/// its shape in its place.
pub fn pairing(a: &Assembly, b: &Assembly) -> Paired {
    let mut work = Work {
        map: vec![None; a.parts.len()],
        taken: vec![false; b.parts.len()],
        doubts: vec![],
    };
    let (ra, rb) = (links::root(a), links::root(b));
    let plain = |p: &Part, root: usize| -> String {
        (p.path[root.min(p.path.len() - 1)..].iter())
            .map(|c| uncounted(c))
            .collect::<Vec<_>>()
            .join("\u{1f}")
    };
    type Key<'a> = Box<dyn Fn(&Part, usize) -> Option<String> + 'a>;
    let keys: [(Key, f32); 3] = [
        (Box::new(|p, root| Some(plain(p, root))), f32::INFINITY),
        (
            Box::new(|p, _| p.part_number.as_deref().map(|n| format!("#{}", bare(n)))),
            NEAR,
        ),
        (Box::new(|p, _| Some(bare(uncounted(&p.name)))), NEAR),
    ];
    for (key, most) in keys {
        let mut old: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, p) in a.parts.iter().enumerate() {
            if let (true, Some(k)) = (work.map[i].is_none(), key(p, ra)) {
                old.entry(k).or_default().push(i);
            }
        }
        let mut new: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (k, p) in b.parts.iter().enumerate() {
            if let (true, Some(key)) = (!work.taken[k], key(p, rb)) {
                new.entry(key).or_default().push(k);
            }
        }
        for (k, list) in old {
            if let Some(there) = new.get(&k) {
                family(a, b, &list, there, most, &mut work);
            }
        }
    }
    let Work {
        mut map,
        mut taken,
        doubts,
    } = work;
    // Under another name: the same shape in the same place.
    let free: Vec<usize> = (0..b.parts.len()).filter(|k| !taken[*k]).collect();
    let grid = Grid::new(RENAMED.0, free.iter().map(|k| (*k, centre(&b.parts[*k]))));
    for i in 0..a.parts.len() {
        if map[i].is_some() {
            continue;
        }
        let p = &a.parts[i];
        let alike = |q: &Part| {
            far(centre(p), centre(q)) <= RENAMED.0
                && (q.volume - p.volume).abs() <= RENAMED.1 * p.volume.abs().max(1e-9)
                && (sizes(p).iter().zip(sizes(q))).all(|(x, y)| (x - y).abs() <= RENAMED.0)
        };
        let mut found: Vec<usize> = (grid.around(centre(p)))
            .filter(|k| !taken[*k] && alike(&b.parts[*k]))
            .collect();
        found.sort_unstable();
        found.dedup();
        if let [k] = found.as_slice() {
            map[i] = Some(*k as u32);
            taken[*k] = true;
        }
    }
    Paired { map, doubts }
}

/// Which old-suggested and new-suggested joint a joint of the old setup corresponds to: the one
/// of the same kind whose moving parts overlap most, at least by half.
fn twin(parts: &BTreeSet<u32>, kind: super::JointKind, of: &Setup) -> Option<usize> {
    let mut best = None;
    for (k, j) in of.joints.iter().enumerate() {
        let theirs: BTreeSet<u32> = of.groups[j.group].parts.iter().copied().collect();
        let both = parts.intersection(&theirs).count();
        let all = parts.union(&theirs).count();
        if j.kind == kind && both * 2 >= all && best.is_none_or(|(n, _)| both > n) {
            best = Some((both, k));
        }
    }
    best.map(|(_, k)| k)
}
fn close(a: V, b: V, tol: f32) -> bool {
    far(a, b) <= tol
}

/// The setup of `old` on `new`, and what became of each piece of it.
pub fn carry(old: &Assembly, setup: &Setup, new: &Assembly) -> (Setup, Carried) {
    carry_with(old, setup, new, None)
}
/// The shift most of them share: the median, axis by axis. A few parts that moved alone do not
/// pull it.
fn middle(all: &[V]) -> V {
    std::array::from_fn(|k| {
        let mut x: Vec<f32> = all.iter().map(|s| s[k]).collect();
        x.sort_by(f32::total_cmp);
        x.get(x.len() / 2).copied().unwrap_or(0.)
    })
}
/// How far a part turned about an axis between two drawings, rad, or slid along it, m. `None`
/// when its middle is on the axis, where a turn cannot be seen.
fn travelled(kind: super::JointKind, from: (V, V, V), to: (V, V, V)) -> Option<f32> {
    let (axis_a, axis_b) = (vec(from.1).normalize(), vec(to.1).normalize());
    let (a, b) = (vec(from.2) - vec(from.0), vec(to.2) - vec(to.0));
    if kind != super::JointKind::Revolute {
        return Some(b.dot(&axis_b) - a.dot(&axis_a));
    }
    let (a, b) = (a - axis_a * a.dot(&axis_a), b - axis_b * b.dot(&axis_b));
    if a.norm() < 2. * SAME || b.norm() < 2. * SAME {
        return None;
    }
    Some(a.cross(&b).dot(&axis_b).atan2(a.dot(&b)))
}
/// `carry`, with the team's parts catalog at hand: what a part number that is new in this
/// revision means is then known while the joints are worked out.
pub fn carry_with(
    old: &Assembly,
    setup: &Setup,
    new: &Assembly,
    catalog: Option<&team::TeamCatalog>,
) -> (Setup, Carried) {
    let Paired { map, doubts } = pairing(old, new);
    let mut r = Carried {
        from: old.id.clone(),
        from_name: old.source.name.clone(),
        to: new.id.clone(),
        map: map.clone(),
        // Where two copies of a part could not be told apart, that comes first.
        check: doubts,
        ..Carried::default()
    };
    let mut back = vec![None; new.parts.len()];
    for (i, k) in map.iter().enumerate() {
        let Some(k) = k else {
            r.removed.add(old.parts[i].name.clone());
            continue;
        };
        back[*k as usize] = Some(i);
        let (p, q) = (&old.parts[i], &new.parts[*k as usize]);
        let shift = far(centre(p), centre(q));
        let grown = (sizes(p).iter().zip(sizes(q))).fold(0f32, |m, (x, y)| m.max((x - y).abs()));
        let volume = (q.volume - p.volume).abs() > 0.005 * p.volume.abs().max(1e-9);
        if bare(&p.name) != bare(&q.name) {
            r.renamed.add(format!("{} is now {}", p.name, q.name));
        }
        if grown > SAME || volume {
            r.reshaped
                .add(format!("{} ({} in size)", q.name, mm(grown)));
        } else if shift > SAME {
            r.moved.add(format!("{} ({})", q.name, mm(shift)));
        } else if bare(&p.name) == bare(&q.name) {
            r.same += 1;
        }
    }
    for (k, q) in new.parts.iter().enumerate() {
        if back[k].is_none() {
            r.added.add(q.name.clone());
        }
    }

    // What the app suggested for the old CAD and suggests for the new one, each with the team's
    // parts in view as they were when the user saw the suggestion. Without the catalog file, a
    // part keeps its pick only while it is still the same part number and name.
    let before = links::suggest(&team::view(old, &setup.parts, &setup.team));
    let fresh = match catalog.map(|t| team::suggest(t, new)) {
        Some(Ok((s, _))) => s,
        _ => {
            let same = |p: &Part, q: &Part| {
                bare(&p.name) == bare(&q.name)
                    && p.part_number.as_deref().map(bare) == q.part_number.as_deref().map(bare)
            };
            let picks: Vec<PartSetup> = (setup.parts.iter())
                .filter(|p| p.team.is_some())
                .filter_map(|p| {
                    let k = map[p.part as usize]?;
                    same(&old.parts[p.part as usize], &new.parts[k as usize]).then(|| PartSetup {
                        part: k,
                        ..p.clone()
                    })
                })
                .collect();
            links::suggest(&team::view(new, &picks, &setup.team))
        }
    };
    let mut out = Setup {
        version: setup.version,
        up: setup.up,
        front: setup.front,
        bumper: setup.bumper,
        weighed: setup.weighed,
        parts: vec![],
        groups: vec![],
        joints: vec![],
        team: vec![],
        revises: Some(Origin {
            from: old.id.clone(),
            name: old.source.name.clone(),
            number: setup.revises.as_ref().map_or(2, |o| o.number + 1),
            earlier: ancestors(setup),
        }),
    };
    // Directions: the user's, unless they never changed them and the new CAD reads differently.
    if (setup.up, setup.front) == (before.up, before.front)
        && (fresh.up, fresh.front) != (setup.up, setup.front)
    {
        (out.up, out.front) = (fresh.up, fresh.front);
        r.check.push(
            "The new CAD seems to face another way than the old one. Check which side is the front and the top."
                .into(),
        );
    } else {
        r.kept.push("Which way is the front and the top.".into());
    }
    if let Some(m) = setup.weighed {
        r.check.push(format!(
            "The weighed mass of {m:.1} kg was kept. Weigh the robot again if this revision changes what it weighs."
        ));
    }
    if setup.bumper == before.bumper && fresh.bumper != setup.bumper {
        out.bumper = fresh.bumper;
        r.new.push(if fresh.bumper == 0. {
            "The new CAD has bumpers, so none are added.".into()
        } else {
            "The new CAD has no bumpers any more, so the usual ones are added.".into()
        });
    }

    // Parts: masses, catalog choices, and what is left out.
    let suggested_out: BTreeSet<u32> = (before.parts.iter())
        .filter(|p| p.ignored)
        .map(|p| p.part)
        .collect();
    let mut said: BTreeMap<u32, PartSetup> = BTreeMap::new();
    let (mut masses, mut picks, mut outs) = (0, 0, 0);
    for p in &setup.parts {
        let name = &old.parts[p.part as usize].name;
        let Some(k) = map[p.part as usize] else {
            if let Some(m) = p.mass {
                r.lost.push(format!(
                    "{name} had its mass set to {m:.3} kg. It is not in the new revision."
                ));
            } else if p.catalog.is_some() {
                r.lost.push(format!(
                    "{name} had a catalog part picked for it. It is not in the new revision."
                ));
            }
            continue;
        };
        let (was, now) = (&old.parts[p.part as usize], &new.parts[k as usize]);
        // Left out only because it stood apart: the new CAD decides again.
        let by_app =
            p.ignored && p.mass.is_none() && p.catalog.is_none() && suggested_out.contains(&p.part);
        if by_app {
            continue;
        }
        let reshaped = (now.volume - was.volume).abs() > 0.02 * was.volume.abs().max(1e-9);
        let mut next = PartSetup {
            part: k,
            ..p.clone()
        };
        match (p.mass, &p.team, reshaped) {
            (Some(m), None, true) => r.check.push(format!(
                "{} keeps the mass you typed, {m:.3} kg, but its shape changed ({:.1} to {:.1} cm³).",
                now.name,
                was.volume * 1e6,
                now.volume * 1e6
            )),
            (Some(m), Some(row), true) => {
                // A mass that is a known material's density times the old volume was worked
                // out from the shape, so it goes with the shape.
                let per = m / was.volume.abs().max(1e-12);
                let material = (parts::catalog().materials.iter())
                    .any(|x| (x.density - per).abs() <= 0.005 * x.density);
                if material && was.volume > 0. && now.volume > 0. {
                    next.mass = Some(per * now.volume);
                    r.new.push(format!(
                        "{}: its shape changed, and its mass from the material in your team catalog went from {m:.3} to {:.3} kg with it.",
                        now.name,
                        per * now.volume
                    ));
                } else {
                    r.check.push(format!(
                        "{} keeps {m:.3} kg from the row {row} of your team catalog, but its shape changed ({:.1} to {:.1} cm³). Correct the row if it weighs something else now.",
                        now.name,
                        was.volume * 1e6,
                        now.volume * 1e6
                    ));
                }
            }
            _ => {}
        }
        masses += usize::from(p.mass.is_some());
        picks += usize::from(p.catalog.is_some());
        outs += usize::from(p.ignored);
        said.insert(k, next);
    }
    // What the new CAD suggests leaving out. A part the user put back stays in, and one that was
    // in the robot until now is named, because it loses its mass and its collision.
    let was_out: BTreeSet<u32> = (setup.parts.iter())
        .filter(|p| p.ignored)
        .map(|p| p.part)
        .collect();
    let mut dropped: Vec<&str> = vec![];
    for p in fresh.parts.iter().filter(|p| p.ignored) {
        let earlier = back[p.part as usize].map(|i| i as u32);
        if earlier.is_some_and(|i| suggested_out.contains(&i) && !was_out.contains(&i)) {
            continue;
        }
        if said.contains_key(&p.part) {
            continue;
        }
        if earlier.is_some_and(|i| !was_out.contains(&i)) {
            dropped.push(&new.parts[p.part as usize].name);
        }
        said.insert(
            p.part,
            PartSetup {
                part: p.part,
                mass: None,
                catalog: None,
                ignored: true,
                team: None,
                team_out: p.team_out,
                team_in: false,
            },
        );
    }
    if !dropped.is_empty() {
        dropped.sort_unstable();
        dropped.dedup();
        r.check.push(format!(
            "Left out now, and in the robot before: {}. In this revision {} apart from the rest. Put {} back in step 2 if that is wrong.",
            dropped.join(", "),
            if dropped.len() == 1 { "it stands" } else { "they stand" },
            if dropped.len() == 1 { "it" } else { "them" }
        ));
    }
    out.parts = said.into_values().collect();
    for (n, what) in [
        (masses, "part masses"),
        (picks, "catalog choices"),
        (outs, "parts left out"),
    ] {
        if n > 0 {
            r.kept.push(format!("{n} {what}."));
        }
    }
    let used: BTreeSet<&str> = (out.parts.iter())
        .filter_map(|p| p.catalog.as_deref())
        .collect();
    out.team = (setup.team.iter())
        .filter(|e| used.contains(e.id.as_str()))
        .cloned()
        .collect();

    // Groups: the user's, with every part that is still there.
    let mut owner: BTreeMap<u32, usize> = BTreeMap::new();
    let mut index = vec![None; setup.groups.len()];
    for (g, group) in setup.groups.iter().enumerate() {
        let parts: Vec<u32> = (group.parts.iter())
            .filter_map(|p| map[*p as usize])
            .collect();
        let gone = group.parts.len() - parts.len();
        if parts.is_empty() {
            continue;
        }
        if gone > 0 {
            r.check.push(format!(
                "{} lost {gone} of its {} parts in the new revision.",
                group.name,
                group.parts.len()
            ));
        }
        index[g] = Some(out.groups.len());
        for p in &parts {
            owner.insert(*p, out.groups.len());
        }
        out.groups.push(Group {
            name: group.name.clone(),
            parts,
        });
    }
    // New parts go where everything else in their subassembly is. Mixed company decides nothing.
    let root = links::root(new);
    let mut adopted: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    let mut loose: Vec<u32> = vec![];
    for (k, q) in new.parts.iter().enumerate() {
        if back[k].is_some() {
            continue;
        }
        let mut home = None;
        // What the new CAD's mates say comes first: the parts it moves with, when those that
        // were there before all belong to one group.
        if let Some(g) = fresh.groups.iter().find(|g| g.parts.contains(&(k as u32))) {
            let kin: BTreeSet<Option<usize>> = (g.parts.iter())
                .filter(|p| back[**p as usize].is_some())
                .map(|p| owner.get(p).copied())
                .collect();
            if kin.len() == 1 {
                home = kin.into_iter().next();
            }
        }
        for depth in (root + 1..q.path.len()).rev() {
            if home.is_some() {
                break;
            }
            let kin: BTreeSet<Option<usize>> = (new.parts.iter().enumerate())
                .filter(|(i, o)| {
                    back[*i].is_some() && o.path.len() > depth && o.path[..depth] == q.path[..depth]
                })
                .map(|(i, _)| owner.get(&(i as u32)).copied())
                .collect();
            if kin.len() == 1 {
                home = kin.into_iter().next();
                break;
            }
            if kin.len() > 1 {
                home = Some(None);
                loose.push(k as u32);
                break;
            }
        }
        if let Some(Some(g)) = home {
            adopted.entry(g).or_default().push(k as u32);
        }
    }
    for (g, parts) in adopted {
        r.new.push(format!(
            "{} new {} with {}, like the rest of {} subassembly.",
            parts.len(),
            if parts.len() == 1 {
                "part moves"
            } else {
                "parts move"
            },
            out.groups[g].name,
            if parts.len() == 1 { "its" } else { "their" }
        ));
        for p in &parts {
            owner.insert(*p, g);
        }
        out.groups[g].parts.extend(parts);
        out.groups[g].parts.sort_unstable();
    }
    if !loose.is_empty() {
        let names: BTreeSet<&str> = loose
            .iter()
            .map(|p| new.parts[*p as usize].name.as_str())
            .collect();
        r.check.push(format!(
            "{} new {} in a subassembly where some parts move and others do not, so {} fixed to the frame: {}.",
            loose.len(),
            if loose.len() == 1 { "part sits" } else { "parts sit" },
            if loose.len() == 1 { "it is" } else { "they are" },
            names.into_iter().take(6).collect::<Vec<_>>().join(", ")
        ));
    }

    // Joints.
    if !old.mates.is_empty() && new.mates.is_empty() && !setup.joints.is_empty() {
        r.check.push(
            "This revision came without mates, so the joints were carried over by where their parts are. Look at each once."
                .into(),
        );
    }
    let members =
        |s: &Setup, g: usize| -> BTreeSet<u32> { s.groups[g].parts.iter().copied().collect() };
    let mut matched_fresh = BTreeSet::new();
    let mut kept = 0;
    // How far the frame itself moved in the assembly: the parts that are in no group.
    let grouped: BTreeSet<u32> = (setup.groups.iter())
        .flat_map(|g| g.parts.iter().copied())
        .collect();
    let frame_shift = middle(
        &(old.parts.iter())
            .filter(|p| !grouped.contains(&p.id))
            .filter_map(|p| {
                let (a, b) = (centre(p), centre(&new.parts[map[p.id as usize]? as usize]));
                Some([b[0] - a[0], b[1] - a[1], b[2] - a[2]])
            })
            .collect::<Vec<V>>(),
    );
    for j in &setup.joints {
        let Some(group) = index[j.group] else {
            r.lost.push(format!(
                "The joint {} is gone, because none of its parts is in the new revision.",
                j.name
            ));
            continue;
        };
        let parent = match j.parent {
            None => None,
            Some(p) => match index[p] {
                Some(p) => Some(p),
                None => {
                    r.check.push(format!(
                        "{} rode on a group that is gone. It now moves on the frame.",
                        j.name
                    ));
                    None
                }
            },
        };
        let was = twin(&members(setup, j.group), j.kind, &before).map(|k| &before.joints[k]);
        let then = twin(&members(&out, group), j.kind, &fresh);
        let now = then.map(|k| &fresh.joints[k]);
        if let Some(k) = then {
            matched_fresh.insert(k);
        }
        let mut next = Joint {
            group,
            parent,
            ..j.clone()
        };
        // Where the axis is. Untouched by the user, it follows the CAD; set by hand, it moves
        // with its parts when they moved as one piece, and stays when they turned about it.
        let untouched =
            was.is_some_and(|w| close(w.origin, j.origin, 1e-5) && close(w.axis, j.axis, 1e-4));
        let pairs: Vec<(&Part, &Part)> = (setup.groups[j.group].parts.iter())
            .filter_map(|p| {
                Some((
                    &old.parts[*p as usize],
                    &new.parts[map[*p as usize]? as usize],
                ))
            })
            .collect();
        let shifts: Vec<V> = (pairs.iter())
            .map(|(a, b)| {
                let (a, b) = (centre(a), centre(b));
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
            })
            .collect();
        let mean: V = std::array::from_fn(|k| {
            shifts.iter().map(|s| s[k]).sum::<f32>() / shifts.len().max(1) as f32
        });
        let rigid = shifts.iter().all(|s| far(*s, mean) <= RIGID);
        // What the joint rides on, and how far that moved: travel is counted against it.
        let base: V = match j.parent {
            Some(p) => {
                let all: Vec<V> = (setup.groups[p].parts.iter())
                    .filter_map(|q| {
                        let (a, b) = (
                            centre(&old.parts[*q as usize]),
                            centre(&new.parts[map[*q as usize]? as usize]),
                        );
                        Some([b[0] - a[0], b[1] - a[1], b[2] - a[2]])
                    })
                    .collect();
                middle(&all)
            }
            None => frame_shift,
        };
        // The travel is the user's own when it is not what the old CAD gave.
        let own_limits = j.limits.is_some() && was.is_none_or(|w| j.limits != w.limits);
        // Whether the travel will be the new CAD's own. Then its direction is the CAD's too.
        let cad_limits = matches!((was, now), (Some(w), Some(n))
            if n.limits.is_some() && n.limits != w.limits && j.limits == w.limits);
        // A revolute joint set by hand whose parts turned about it: the same pivot, another pose.
        let about = |origin: V, c: V| vec(c) - vec(origin);
        let pivot: V = std::array::from_fn(|k| j.origin[k] + base[k]);
        let swung: Option<f32> = (j.kind == super::JointKind::Revolute && !pairs.is_empty())
            .then(|| {
                let axis = rapier3d::na::Unit::new_normalize(vec(j.axis));
                let angles: Vec<f32> = (pairs.iter())
                    .filter_map(|(a, b)| {
                        travelled(
                            j.kind,
                            (j.origin, j.axis, centre(a)),
                            (pivot, j.axis, centre(b)),
                        )
                    })
                    .collect();
                let turn = angles.first().copied()?;
                let fits = pairs.iter().all(|(a, b)| {
                    let was = about(j.origin, centre(a));
                    let now = rapier3d::na::UnitQuaternion::from_axis_angle(&axis, turn) * was;
                    (now - about(pivot, centre(b))).norm() <= 3. * RIGID
                });
                // A turn shows in the box of a part, which keeps its sizes and swaps their order.
                let boxes = pairs.iter().any(|(a, b)| {
                    let (x, y) = (links::dims(a), links::dims(b));
                    (0..3).any(|k| (x[k] - y[k]).abs() > 4. * SAME)
                });
                (fits && turn.abs() > 0.01 && (boxes || !rigid)).then_some(turn)
            })
            .flatten();
        match (untouched, now) {
            (true, Some(n)) => {
                // The same line pointing the other way is the same axis. Travel the user set
                // counts from the old direction, so that is kept. Everything else is the CAD's,
                // as a fresh setup of the same CAD would have it.
                let flipped = vec(n.axis).dot(&vec(j.axis)) < 0.;
                let axis: V = if flipped && own_limits && !cad_limits {
                    std::array::from_fn(|k| -n.axis[k])
                } else {
                    n.axis
                };
                let turned = vec(axis).dot(&vec(j.axis)).clamp(-1., 1.).acos();
                let shifted = far(n.origin, j.origin);
                if shifted > SAME || turned > 1e-3 {
                    r.new.push(if shifted > SAME {
                        format!(
                            "{}: its axis moved {} in the CAD and was followed.",
                            j.name,
                            mm(shifted)
                        )
                    } else if turned > 3. {
                        format!(
                            "{}: its axis points the other way in the CAD now and was followed, so it turns the other way for the same numbers.",
                            j.name
                        )
                    } else {
                        format!(
                            "{}: its axis turned {:.0} degrees in the CAD and was followed.",
                            j.name,
                            turned.to_degrees()
                        )
                    });
                }
                (next.origin, next.axis) = (n.origin, axis);
            }
            _ if swung.is_some() => {
                if vec(base).norm() > SAME {
                    next.origin = pivot;
                }
            }
            _ if rigid => {
                if vec(mean).norm() > SAME {
                    next.origin = std::array::from_fn(|k| j.origin[k] + mean[k]);
                    r.new.push(format!(
                        "{}: its parts moved {} together, and its axis went with them.",
                        j.name,
                        mm(vec(mean).norm())
                    ));
                }
            }
            _ => r.check.push(format!(
                "{}: its parts moved by different amounts, so its axis may be in the wrong place. Check it.",
                j.name
            )),
        }
        // Travel is counted from the drawn pose. When the travel is kept and the parts were
        // drawn somewhere else along it, the same stops are other numbers. How far is read off
        // the parts themselves against what the joint rides on, not off where its axis is put:
        // a slider's origin may ride on the carriage, on the frame, or half way.
        if let (Some(limits), false) = (j.limits, cad_limits) {
            let moves: Vec<Option<f32>> = (pairs.iter().zip(&shifts))
                .map(|((a, b), s)| match j.kind {
                    super::JointKind::Slider => {
                        let along = vec(next.axis).normalize();
                        Some((vec(*s) - vec(base)).dot(&along))
                    }
                    super::JointKind::Revolute => travelled(
                        j.kind,
                        (j.origin, j.axis, centre(a)),
                        (next.origin, next.axis, centre(b)),
                    ),
                })
                .collect();
            let mut known: Vec<f32> = moves.iter().flatten().copied().collect();
            // A hub, shaft or bearing on the axis says nothing about a turn. With nothing else
            // to go by, the boxes do: unchanged boxes are an unchanged pose.
            let on_axis_only = known.is_empty() && !moves.is_empty();
            if on_axis_only {
                let still = pairs.iter().all(|(a, b)| {
                    (0..2).all(|e| {
                        (0..3).all(|x| {
                            let shift = next.origin[x] - j.origin[x];
                            (b.r#box[e][x] - a.r#box[e][x] - shift).abs() <= 2. * SAME
                        })
                    })
                });
                if still {
                    known.push(0.);
                }
            }
            let tol = if j.kind == super::JointKind::Revolute {
                0.01
            } else {
                2. * SAME
            };
            let mean = known.iter().sum::<f32>() / known.len().max(1) as f32;
            let agree = !known.is_empty() && known.iter().all(|m| (m - mean).abs() <= tol);
            let amount = |x: f32| {
                if j.kind == super::JointKind::Revolute {
                    format!("{:.0} degrees", x.abs().to_degrees())
                } else {
                    mm(x.abs())
                }
            };
            if !agree && !moves.is_empty() {
                r.check.push(format!(
                    "{}: its parts are drawn in another position than before, and how far cannot be told. Its travel is counted from the drawn position, so set it again.",
                    j.name
                ));
            } else if mean.abs() > tol {
                next.limits = Some([limits[0] - mean, limits[1] - mean]);
                r.check.push(format!(
                    "{}: it is drawn {} further along its travel than before. The travel you set was shifted by that much so the stops stay where they were. Check it.",
                    j.name,
                    amount(mean)
                ));
            }
        }
        // Travel, motor and ratio: the same rule, value by value.
        let follow = |mine: bool, what: &str, r: &mut Carried| -> bool {
            if mine {
                r.check.push(format!(
                    "{}: the CAD's {what} changed, and the one you set was kept.",
                    j.name
                ));
            }
            !mine
        };
        // A new CAD that says nothing about a value, as a plain STEP file does, changes nothing.
        if let (Some(w), Some(n)) = (was, now) {
            if n.limits.is_some()
                && n.limits != w.limits
                && follow(j.limits != w.limits, "travel", &mut r)
            {
                next.limits = n.limits;
                r.new.push(format!(
                    "{}: its travel changed in the CAD and was followed.",
                    j.name
                ));
            }
            if n.ratio.is_some()
                && n.ratio != w.ratio
                && follow(j.ratio != w.ratio, "gear ratio", &mut r)
            {
                next.ratio = n.ratio;
                r.new.push(format!(
                    "{}: its gear ratio changed in the CAD and was followed.",
                    j.name
                ));
            }
            if !new.mates.is_empty() && w.motor.is_some() && n.motor.is_none() && j.motor == w.motor
            {
                r.check.push(format!(
                    "{}: the new CAD no longer shows which motor drives it, so the one from before was kept. Check it. If the motor has one of your part numbers, load your team catalog: it then says what it makes of this joint, and you set it in step 2.",
                    j.name
                ));
            }
            if n.motor.is_some()
                && (n.motor.as_ref(), n.motors) != (w.motor.as_ref(), w.motors)
                && follow(
                    (j.motor.as_ref(), j.motors) != (w.motor.as_ref(), w.motors),
                    "motor",
                    &mut r,
                )
            {
                (next.motor, next.motors) = (n.motor.clone(), n.motors);
                r.new.push(format!(
                    "{}: its motor changed in the CAD and was followed.",
                    j.name
                ));
            }
        }
        out.joints.push(next);
        kept += 1;
    }
    if kept > 0 {
        r.kept.push(format!(
            "{kept} {} with {} role, motor and ratio.",
            if kept == 1 { "joint" } else { "joints" },
            if kept == 1 { "its" } else { "their" }
        ));
    }
    // Joints the new CAD has that the old one could not have had: all their parts are new. One
    // between parts that were there before is not made, because the user's groups stand, but it
    // is named unless the old CAD suggested it too and the user took it out.
    for (k, j) in fresh.joints.iter().enumerate() {
        let parts = &fresh.groups[j.group].parts;
        if matched_fresh.contains(&k) {
            continue;
        }
        if out.joints.len() >= links::JOINTS
            || parts
                .iter()
                .any(|p| back[*p as usize].is_some() || owner.contains_key(p))
            || j.parent.is_some()
        {
            let earlier: BTreeSet<u32> = (parts.iter())
                .filter_map(|p| back[*p as usize].map(|i| i as u32))
                .collect();
            if twin(&earlier, j.kind, &before).is_none() {
                r.check.push(format!(
                    "The new CAD lets {} move, and your setup has it fixed. Add the joint in step 2 if the robot has it.",
                    j.name
                ));
            }
            continue;
        }
        for p in parts {
            owner.insert(*p, out.groups.len());
        }
        out.joints.push(Joint {
            group: out.groups.len(),
            ..j.clone()
        });
        out.groups.push(fresh.groups[j.group].clone());
        r.new.push(format!("A new joint from the CAD: {}.", j.name));
    }
    // Whatever went wrong above must not cost the user the import: fall back to a fresh start
    // and say so.
    if let Err(e) = links::check(new, &out) {
        let mut plain = fresh;
        plain.revises = out.revises.clone();
        r.kept.clear();
        r.new.clear();
        r.check.clear();
        r.lost = vec![format!(
            "The old setup does not fit the new revision ({e:#}), so this one starts from the CAD again. The old import still has its setup."
        )];
        return (plain, r);
    }
    (out, r)
}

/// The report in a few lines, for a terminal.
pub fn summary(r: &Carried) -> Vec<String> {
    let mut out = vec![format!(
        "{} parts unchanged, {} moved, {} changed shape, {} renamed, {} new, {} gone.",
        r.same, r.moved.count, r.reshaped.count, r.renamed.count, r.added.count, r.removed.count
    )];
    for (title, list) in [
        ("Kept", &r.kept),
        ("New", &r.new),
        ("Check", &r.check),
        ("Lost", &r.lost),
    ] {
        out.extend(list.iter().map(|l| format!("{title}: {l}")));
    }
    out
}

/// Name of the record of a revision in a robot's folder, written once when the setup is carried.
pub const RECORD: &str = "revision.json";
/// The record of how this import came from the one before, when it did.
pub fn record(dir: &std::path::Path) -> Option<Carried> {
    crate::package::load(&dir.join(RECORD)).ok()
}
/// Carries the setup of the robot in `old` over to the import in `new`, saves it there with its
/// record, and returns the record. The old folder is not changed.
pub fn adopt(old: &std::path::Path, new: &std::path::Path) -> anyhow::Result<Carried> {
    adopt_with(old, new, None)
}
/// `adopt`, with the team's parts catalog when one is loaded.
pub fn adopt_with(
    old: &std::path::Path,
    new: &std::path::Path,
    catalog: Option<&team::TeamCatalog>,
) -> anyhow::Result<Carried> {
    let (a, s) = super::import::open(old)?;
    let (b, _) = super::import::open(new)?;
    anyhow::ensure!(
        a.id != b.id,
        "E_REVISION this is the same import, not a later revision of it"
    );
    let (setup, carried) = carry_with(&a, &s, &b, catalog);
    super::import::save_setup(new, &setup)?;
    crate::package::save(&new.join(RECORD), &carried)?;
    Ok(carried)
}
