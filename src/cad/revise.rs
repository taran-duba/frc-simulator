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

/// Pairs `old` with `new` inside one bucket of parts that share a key: nearest first, and each
/// part once. A pair further apart than `most` is not made.
fn nearest(
    a: &Assembly,
    b: &Assembly,
    old: &[usize],
    new: &[usize],
    most: f32,
    map: &mut [Option<u32>],
    taken: &mut [bool],
) {
    let mut pairs: Vec<(f32, usize, usize)> = vec![];
    for &i in old {
        for &k in new {
            let d = far(centre(&a.parts[i]), centre(&b.parts[k]));
            if d <= most {
                pairs.push((d, i, k));
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
    for (_, i, k) in pairs {
        if map[i].is_none() && !taken[k] {
            map[i] = Some(k as u32);
            taken[k] = true;
        }
    }
}
fn buckets<K: Ord>(
    a: &Assembly,
    open: impl Fn(usize) -> bool,
    key: impl Fn(&Part) -> Option<K>,
) -> BTreeMap<K, Vec<usize>> {
    let mut out: BTreeMap<K, Vec<usize>> = BTreeMap::new();
    for (i, p) in a.parts.iter().enumerate() {
        if let (true, Some(k)) = (open(i), key(p)) {
            out.entry(k).or_default().push(i);
        }
    }
    out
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
/// For each part of `a`, the same part in `b`.
pub fn pair(a: &Assembly, b: &Assembly) -> Vec<Option<u32>> {
    let mut map = vec![None; a.parts.len()];
    let mut taken = vec![false; b.parts.len()];
    let (ra, rb) = (links::root(a), links::root(b));
    // First what has not changed at all: the same part in the same place with the same shape.
    // A numbered path is not trusted before this, because deleting one copy of a part renumbers
    // every later copy (tools/robot.py numbers copies in file order).
    let alike = |p: &Part, q: &Part| {
        let named = bare(&p.name) == bare(&q.name)
            || matches!((&p.part_number, &q.part_number), (Some(x), Some(y)) if bare(x) == bare(y));
        named
            && far(centre(p), centre(q)) <= SAME
            && (sizes(p).iter().zip(sizes(q))).all(|(x, y)| (x - y).abs() <= SAME)
    };
    let mut claims: Vec<Vec<usize>> = vec![vec![]; b.parts.len()];
    for (i, p) in a.parts.iter().enumerate() {
        let found: Vec<usize> = (0..b.parts.len())
            .filter(|k| alike(p, &b.parts[*k]))
            .collect();
        if let [k] = found.as_slice() {
            claims[*k].push(i);
        }
    }
    for (k, from) in claims.iter().enumerate() {
        if let [i] = from.as_slice() {
            map[*i] = Some(k as u32);
            taken[k] = true;
        }
    }
    // A path with a copy number is one of a family, and so is its first copy, which has none.
    let plain = |p: &Part, root: usize| -> String {
        (p.path[root.min(p.path.len() - 1)..].iter())
            .map(|c| uncounted(c))
            .collect::<Vec<_>>()
            .join("\u{1f}")
    };
    let mut families: BTreeMap<String, usize> = BTreeMap::new();
    for (x, root) in [(a, ra), (b, rb)] {
        let mut here: BTreeMap<String, usize> = BTreeMap::new();
        for p in &x.parts {
            *here.entry(plain(p, root)).or_default() += 1;
        }
        for (k, n) in here {
            let most = families.entry(k).or_default();
            *most = (*most).max(n);
        }
    }
    let counted = |p: &Part, root: usize| families.get(&plain(p, root)).is_some_and(|n| *n > 1);
    type Key = Box<dyn Fn(&Part, usize) -> Option<String>>;
    let keys: [(Key, f32); 3] = [
        // The tree below the robot's own name, which often carries a revision number.
        (
            Box::new(|p, root| Some(p.path[root.min(p.path.len() - 1)..].join("\u{1f}"))),
            f32::INFINITY,
        ),
        (
            Box::new(|p, _| p.part_number.as_deref().map(|n| format!("#{}", bare(n)))),
            NEAR,
        ),
        (Box::new(|p, _| Some(bare(&p.name))), NEAR),
    ];
    for (key, most) in keys {
        let old = buckets(a, |i| map[i].is_none(), |p| key(p, ra));
        let new = buckets(b, |k| !taken[k], |p| key(p, rb));
        for (k, list) in old {
            if let Some(there) = new.get(&k) {
                // One of each is the same part wherever it went: a unique name that moved. One
                // of several copies is only itself near where it was.
                let lone = list.len() == 1
                    && there.len() == 1
                    && !counted(&a.parts[list[0]], ra)
                    && !counted(&b.parts[there[0]], rb);
                let most = if lone { f32::INFINITY } else { NEAR.min(most) };
                nearest(a, b, &list, there, most, &mut map, &mut taken);
            }
        }
    }
    // Under another name: the same shape in the same place.
    let left: Vec<usize> = (0..a.parts.len()).filter(|i| map[*i].is_none()).collect();
    for i in left {
        let p = &a.parts[i];
        let alike = |q: &Part| {
            far(centre(p), centre(q)) <= RENAMED.0
                && (q.volume - p.volume).abs() <= RENAMED.1 * p.volume.abs().max(1e-9)
                && (sizes(p).iter().zip(sizes(q))).all(|(x, y)| (x - y).abs() <= RENAMED.0)
        };
        let found: Vec<usize> = (0..b.parts.len())
            .filter(|k| !taken[*k] && alike(&b.parts[*k]))
            .collect();
        if let [k] = found.as_slice() {
            map[i] = Some(*k as u32);
            taken[*k] = true;
        }
    }
    map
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
    let map = pair(old, new);
    let mut r = Carried {
        from: old.id.clone(),
        from_name: old.source.name.clone(),
        to: new.id.clone(),
        map: map.clone(),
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
        // with its parts when they moved as one piece.
        let untouched =
            was.is_some_and(|w| close(w.origin, j.origin, 1e-5) && close(w.axis, j.axis, 1e-4));
        let shifts: Vec<V> = (setup.groups[j.group].parts.iter())
            .filter_map(|p| {
                let k = map[*p as usize]?;
                let (a, b) = (
                    centre(&old.parts[*p as usize]),
                    centre(&new.parts[k as usize]),
                );
                Some([b[0] - a[0], b[1] - a[1], b[2] - a[2]])
            })
            .collect();
        let mean: V = std::array::from_fn(|k| {
            shifts.iter().map(|s| s[k]).sum::<f32>() / shifts.len().max(1) as f32
        });
        let rigid = shifts.iter().all(|s| far(*s, mean) <= RIGID);
        // Whether the travel will be the new CAD's own. Then its direction is the CAD's too.
        let cad_limits = matches!((was, now), (Some(w), Some(n))
            if n.limits.is_some() && n.limits != w.limits && j.limits == w.limits);
        match (untouched, now) {
            (true, Some(n)) => {
                // The same line pointing the other way is the same axis. The travel, the motor's
                // direction and everything else the user set count from the old direction, so it
                // is kept unless the travel comes from the new CAD as well.
                let flipped = vec(n.axis).dot(&vec(j.axis)) < 0.;
                let axis: V = if flipped && !cad_limits {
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
        // drawn somewhere else along it, the same stops are other numbers.
        if let (Some(limits), false) = (j.limits, cad_limits) {
            let moves: Vec<Option<f32>> = (setup.groups[j.group].parts.iter())
                .filter_map(|p| {
                    let k = map[*p as usize]?;
                    let (a, b) = (&old.parts[*p as usize], &new.parts[k as usize]);
                    let seen = travelled(
                        j.kind,
                        (j.origin, j.axis, centre(a)),
                        (next.origin, next.axis, centre(b)),
                    );
                    // On the axis a turn shows only in the box around the part.
                    let still = (0..2).all(|e| {
                        (0..3).all(|x| {
                            let shift = next.origin[x] - j.origin[x];
                            (b.r#box[e][x] - a.r#box[e][x] - shift).abs() <= 2. * SAME
                        })
                    });
                    Some(seen.or(still.then_some(0.)))
                })
                .collect();
            let known: Vec<f32> = moves.iter().flatten().copied().collect();
            let tol = if j.kind == super::JointKind::Revolute {
                0.01
            } else {
                2. * SAME
            };
            let mean = known.iter().sum::<f32>() / known.len().max(1) as f32;
            let agree = known.len() == moves.len() && known.iter().all(|m| (m - mean).abs() <= tol);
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
                    "{}: the new CAD no longer shows which motor drives it, so the one from before was kept. Check it, and load your team catalog if the motor has one of your part numbers.",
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
