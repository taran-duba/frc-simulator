//! A later revision of a robot that is already set up.
//!
//! Every edit in the CAD system gives a new file, and a new import has a new id and an empty
//! setup. `carry` takes the setup of the earlier import over to the new one: which way is up,
//! part masses and catalog choices, what is left out, the groups that move and their joints,
//! motors and ratios. It says what it kept, what changed, what is new and what it could not
//! carry, and it never decides between two equally good answers: such a part counts as new and
//! is named.
//!
//! How parts are told to be the same (`pairing`): the one motion of the whole robot between the
//! drawings is undone first. Then a part is the same when it is the only one of its name, or a
//! copy that is where one was with its shape. Copies that moved are paired only when one reading
//! is clearly the best, and are then named. Where a copy was added or taken away while others
//! moved, or two readings are about as good, nothing is paired and the candidates are named.
//!
//! What the user changed by hand is told from what the app suggested by suggesting again for the
//! old import. A joint value the user never touched follows the new CAD; one they set stays.
use super::links::{self, vec};
use super::{parts, team, Assembly, Group, Joint, Mate, Part, PartSetup, Setup};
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
type Iso = rapier3d::na::Isometry3<f32>;
fn point(v: V) -> rapier3d::na::Point3<f32> {
    rapier3d::na::Point3::new(v[0], v[1], v[2])
}
fn put(m: &Iso, v: V) -> V {
    let p = m * point(v);
    [p.x, p.y, p.z]
}
fn turn(m: &Iso, v: V) -> V {
    let p = m.rotation * vec(v);
    [p.x, p.y, p.z]
}
fn sub(b: V, a: V) -> V {
    [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
}
/// Where a part is: its centre of mass, which turns with it. The middle of its box does not.
fn at(p: &Part) -> V {
    p.com
}

/// The rigid motion that takes three or more points onto their partners with the least error.
/// `None` for points on one line, where a turn about the line cannot be seen.
fn kabsch(pairs: &[(V, V)]) -> Option<Iso> {
    use rapier3d::na::{Matrix3, Rotation3, Translation3, UnitQuaternion, Vector3};
    if pairs.len() < 3 {
        return None;
    }
    let n = pairs.len() as f32;
    let ca = pairs.iter().fold(Vector3::zeros(), |s, p| s + vec(p.0)) / n;
    let cb = pairs.iter().fold(Vector3::zeros(), |s, p| s + vec(p.1)) / n;
    let mut h = Matrix3::zeros();
    for (a, b) in pairs {
        h += (vec(*a) - ca) * (vec(*b) - cb).transpose();
    }
    let svd = h.svd(true, true);
    let (u, vt) = (svd.u?, svd.v_t?);
    // The second largest spread: under about 3 mm the points are as good as on a line.
    let mut s: Vec<f32> = svd.singular_values.iter().copied().collect();
    s.sort_by(|x, y| y.total_cmp(x));
    if s[1] < n * 1e-5 {
        return None;
    }
    let v = vt.transpose();
    let mut d = Matrix3::identity();
    if (v * u.transpose()).determinant() < 0. {
        d[(2, 2)] = -1.;
    }
    let r = UnitQuaternion::from_rotation_matrix(&Rotation3::from_matrix_unchecked(
        v * d * u.transpose(),
    ));
    Some(Iso::from_parts(Translation3::from(cb - r * ca), r))
}
/// The one rigid motion that more than half of the pairs share to within `tol`, and whether
/// enough of them are off one line for a turn to have been seen.
fn rigid(pairs: &[(V, V)], tol: f32) -> Option<(Iso, bool)> {
    let fits = |m: &Iso| -> Vec<(V, V)> {
        (pairs.iter().copied())
            .filter(|(a, b)| far(put(m, *a), *b) <= tol)
            .collect()
    };
    let most = |n: usize| n > 0 && n * 2 > pairs.len();
    // Nothing moved, or everything by the same amount.
    let shifts: Vec<V> = pairs.iter().map(|(a, b)| sub(*b, *a)).collect();
    let t = middle(&shifts);
    for m in [Iso::identity(), Iso::translation(t[0], t[1], t[2])] {
        let in_it = fits(&m);
        if most(in_it.len()) {
            return Some((m, kabsch(&in_it).is_some()));
        }
    }
    // A turn: tried on threes of pairs that kept their distances, and kept when most agree.
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut pick = || {
        seed = (seed.wrapping_mul(6364136223846793005)).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % pairs.len()
    };
    let mut best: Option<(usize, Iso)> = None;
    for _ in 0..if pairs.len() < 3 { 0 } else { 300 } {
        let three = [pairs[pick()], pairs[pick()], pairs[pick()]];
        let kept = |x: usize, y: usize| {
            (far(three[x].0, three[y].0) - far(three[x].1, three[y].1)).abs() <= 2. * tol
        };
        if !(kept(0, 1) && kept(1, 2) && kept(0, 2)) {
            continue;
        }
        let Some(m) = kabsch(&three) else { continue };
        let n = fits(&m).len();
        if best.as_ref().is_none_or(|b| n > b.0) {
            best = Some((n, m));
            if most(n) {
                break;
            }
        }
    }
    let (_, m) = best?;
    let in_it = fits(&m);
    // Fitted again on all that agree.
    let m = (kabsch(&in_it).filter(|x| fits(x).len() >= in_it.len())).unwrap_or(m);
    most(fits(&m).len()).then_some((m, true))
}
/// Whether a motion keeps the robot's axes on axes: a shift, or turns by quarter turns. Only
/// then do the boxes of parts say anything after it.
fn square(m: &Iso) -> bool {
    let r = m.rotation.to_rotation_matrix();
    r.matrix()
        .iter()
        .all(|x| x.abs() < 1e-3 || (x.abs() - 1.).abs() < 1e-3)
}
/// The old import as it would be drawn where the new one is.
fn moved(a: &Assembly, m: &Iso) -> Assembly {
    let mut out = a.clone();
    if *m == Iso::identity() {
        return out;
    }
    for p in &mut out.parts {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for corner in 0..8 {
            let c = put(m, std::array::from_fn(|k| p.r#box[(corner >> k) & 1][k]));
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(c[k]), hi[k].max(c[k]));
            }
        }
        (p.r#box, p.com) = ([lo, hi], put(m, p.com));
    }
    out
}

/// A part of the old import whose counterpart in the new one is not certain.
#[derive(Debug, Clone)]
pub struct Unsure {
    pub part: u32,
    /// The parts of the new import it may be, nearest first.
    pub could: Vec<u32>,
    /// Whether it was paired with the first of them all the same, because that reading is
    /// clearly the best one. Otherwise it is not paired at all.
    pub carried: bool,
}
/// How parts of two imports correspond, and where that could not be told for sure.
pub struct Paired {
    /// For each part of the old import, the same part in the new one.
    pub map: Vec<Option<u32>>,
    /// Every pairing that is not certain, carried or not. A pairing that is not in this list is
    /// one of: the only part of its name in both, a copy that is where one was, or the same
    /// shape in the same place under another name.
    pub unsure: Vec<Unsure>,
    /// The one motion of the whole robot between the drawings, which was undone first.
    pub turn: Iso,
}
/// Copies that moved by the same amount to within this moved together, m.
const TOGETHER: f32 = 0.0015;
/// Copies that all moved by one shift are not taken to have moved together when a shift at most
/// this much of it pairs all but one of them.
const HALF: f32 = 0.5;
/// A copy that moved alone is taken for itself only when it moved less than this much of the
/// way to the nearest other copy.
const CLEAR: f32 = 0.4;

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
/// For each of `from`, the nearest of `to` that `ok` allows and how far it is. Points are looked
/// at in order along the direction they are spread most, so a row of thousands is quick.
fn nearest(from: &[V], to: &[V], ok: impl Fn(usize, usize) -> bool) -> Vec<Option<(usize, f32)>> {
    let wide = |k: usize| {
        let x = to.iter().map(|p| p[k]);
        x.clone().fold(f32::MIN, f32::max) - x.fold(f32::MAX, f32::min)
    };
    let k = (0..3).max_by(|x, y| wide(*x).total_cmp(&wide(*y))).unwrap();
    let mut order: Vec<usize> = (0..to.len()).collect();
    order.sort_by(|x, y| to[*x][k].total_cmp(&to[*y][k]));
    (from.iter().enumerate())
        .map(|(i, p)| {
            let start = order.partition_point(|j| to[*j][k] < p[k]);
            let mut best: Option<(usize, f32)> = None;
            let look = |j: usize, best: &mut Option<(usize, f32)>| -> bool {
                if best.is_some_and(|b| (to[j][k] - p[k]).abs() >= b.1) {
                    return false;
                }
                let d = far(*p, to[j]);
                if ok(i, j) && best.is_none_or(|b| d < b.1) {
                    *best = Some((j, d));
                }
                true
            };
            for j in order[start..].iter() {
                if !look(*j, &mut best) {
                    break;
                }
            }
            for j in order[..start].iter().rev() {
                if !look(*j, &mut best) {
                    break;
                }
            }
            best
        })
        .collect()
}

/// What pairing has found so far.
struct Work<'a> {
    a: &'a Assembly,
    b: &'a Assembly,
    /// Whether boxes can be compared (see `square`).
    boxes: bool,
    map: Vec<Option<u32>>,
    taken: Vec<bool>,
    unsure: Vec<Unsure>,
}
impl Work<'_> {
    /// The same shape: the volume, and the sizes of the box where they can be compared.
    fn alike(&self, i: usize, k: usize) -> bool {
        let (p, q) = (&self.a.parts[i], &self.b.parts[k]);
        (q.volume - p.volume).abs() <= RENAMED.1 * p.volume.abs().max(1e-9)
            && (!self.boxes
                || (sizes(p).iter().zip(sizes(q))).all(|(x, y)| (x - y).abs() <= 2. * SAME))
    }
    fn take(&mut self, i: usize, k: usize) {
        self.map[i] = Some(k as u32);
        self.taken[k] = true;
    }
    fn far(&self, i: usize, k: usize) -> f32 {
        far(at(&self.a.parts[i]), at(&self.b.parts[k]))
    }
}
/// Pairs the parts of one family: those of the old and the new import that share a key. `old`
/// and `new` are the ones not paired yet, `all` every part with the key. The rules, and nothing
/// is ever taken for the nearest one just because it is the nearest:
///
/// 1. The only part with the key in both imports is the same part, wherever it went.
/// 2. A copy that is where one was, with its shape, is that one.
/// 3. Of the copies that are left, as many old as new: when all moved by one shift, they moved
///    together, unless a shift at most half as large pairs all but one of them. When each moved
///    less than `CLEAR` of the way to its nearest sibling, each is itself. Both are named,
///    because a copy that moved may also be one that went and one that came.
/// 4. Anything else is not paired. A copy was added or taken away while others moved, or two
///    readings are about as good: the old copies are named with the new ones they may be.
fn family(w: &mut Work, old: &[usize], new: &[usize], all: (&[usize], &[usize]), most: f32) {
    if all.0.len() == 1 && all.1.len() == 1 {
        if let ([i], [k]) = (old, new) {
            if w.far(*i, *k) <= most {
                w.take(*i, *k);
            }
        }
        return;
    }
    // 2. In place.
    let grid = Grid::new(2. * SAME, new.iter().map(|k| (*k, at(&w.b.parts[*k]))));
    for &i in old {
        let near = (grid.around(at(&w.a.parts[i])))
            .filter(|k| !w.taken[*k] && w.alike(i, *k) && w.far(i, *k) <= SAME)
            .min_by(|x, y| w.far(i, *x).total_cmp(&w.far(i, *y)).then(x.cmp(y)));
        if let Some(k) = near {
            w.take(i, k);
        }
    }
    let o: Vec<usize> = (old.iter().copied())
        .filter(|i| w.map[*i].is_none())
        .collect();
    let n: Vec<usize> = new.iter().copied().filter(|k| !w.taken[*k]).collect();
    if o.is_empty() || n.is_empty() {
        return;
    }
    let (po, pn): (Vec<V>, Vec<V>) = (
        o.iter().map(|i| at(&w.a.parts[*i])).collect(),
        n.iter().map(|k| at(&w.b.parts[*k])).collect(),
    );
    let ok = |x: usize, y: usize| w.alike(o[x], n[y]) && far(po[x], pn[y]) <= most;
    let mut pairs: Option<Vec<usize>> = None;
    if o.len() == n.len() {
        // 3a. One shift for all of them.
        let cells = Grid::new(2. * TOGETHER, pn.iter().copied().enumerate());
        // How many of the old copies a shift puts on a new one each, giving up after `miss`.
        let lands = |t: V, miss: usize| -> Option<Vec<Option<usize>>> {
            let mut used = std::collections::HashSet::new();
            let mut got = vec![None; o.len()];
            let mut missed = 0;
            for x in 0..o.len() {
                let to: V = std::array::from_fn(|k| po[x][k] + t[k]);
                let hit = (cells.around(to))
                    .filter(|y| !used.contains(y) && ok(x, *y) && far(to, pn[*y]) <= TOGETHER)
                    .min_by(|p, q| far(to, pn[*p]).total_cmp(&far(to, pn[*q])).then(p.cmp(q)));
                match hit {
                    Some(y) => {
                        used.insert(y);
                        got[x] = Some(y);
                    }
                    None => {
                        missed += 1;
                        if missed > miss {
                            return None;
                        }
                    }
                }
            }
            Some(got)
        };
        let size = |t: V| vec(t).norm();
        if o.len() >= 2 {
            let whole = (0..n.len())
                .filter(|y| ok(0, *y))
                .find_map(|y| Some((sub(pn[y], po[0]), lands(sub(pn[y], po[0]), 0)?)));
            if let Some((t, got)) = whole {
                // Another reading: a shift at most half as large that pairs all but one, as
                // when the first of a row went, a new last one came and the rest moved a
                // little. It goes through the first or the second old copy, since it misses
                // at most one.
                let other = (0..2).any(|x| {
                    (0..n.len()).any(|y| {
                        let s = sub(pn[y], po[x]);
                        ok(x, y)
                            && far(s, t) > TOGETHER
                            && size(s) <= HALF * size(t)
                            && lands(s, 1).is_some()
                    })
                });
                if !other {
                    pairs = Some(got.into_iter().flatten().collect());
                }
            }
        }
        // 3b. Each one near where it was, and nothing else near.
        if pairs.is_none() {
            // Clear of its siblings, no two can be nearest to the same new one.
            let sibling: Vec<V> = all.0.iter().map(|i| at(&w.a.parts[*i])).collect();
            let gap = nearest(&po, &sibling, |x, y| o[x] != all.0[y]);
            let there = nearest(&po, &pn, ok);
            let each: Option<Vec<usize>> = (0..o.len())
                .map(|x| {
                    let (y, d) = there[x]?;
                    gap[x].is_none_or(|g| d < CLEAR * g.1).then_some(y)
                })
                .collect();
            pairs = each;
        }
    }
    match pairs {
        Some(pairs) => {
            for (x, y) in pairs.into_iter().enumerate() {
                w.take(o[x], n[y]);
                w.unsure.push(Unsure {
                    part: o[x] as u32,
                    could: vec![n[y] as u32],
                    carried: true,
                });
            }
        }
        None => {
            let open: Vec<Unsure> = (0..o.len())
                .filter_map(|x| {
                    let mut could: Vec<usize> = (0..n.len()).filter(|y| ok(x, *y)).collect();
                    could.sort_by(|p, q| {
                        (far(po[x], pn[*p]).total_cmp(&far(po[x], pn[*q]))).then(p.cmp(q))
                    });
                    could.truncate(3);
                    (!could.is_empty()).then(|| Unsure {
                        part: o[x] as u32,
                        could: could.into_iter().map(|y| n[y] as u32).collect(),
                        carried: false,
                    })
                })
                .collect();
            w.unsure.extend(open);
        }
    }
}

/// For each part of `a`, the same part in `b`.
pub fn pair(a: &Assembly, b: &Assembly) -> Vec<Option<u32>> {
    pairing(a, b).map
}
/// `pair`, with what it was not sure of.
///
/// First the one rigid motion of the whole robot between the two drawings is found, from the
/// parts that are the only ones of their name in both, and undone: a robot that was turned or
/// moved in the CAD is the same robot. Then parts are put into families three times over, by
/// what is most telling first: their place in the tree without copy numbers (tools/robot.py
/// numbers copies in file order, so deleting one renumbers the rest), their part number, their
/// name. Each family is paired by `family`. A part that is still alone is the same part under
/// another name when exactly one new part has its shape in its place.
pub fn pairing(a: &Assembly, b: &Assembly) -> Paired {
    let (ra, rb) = (links::root(a), links::root(b));
    let plain = |p: &Part, root: usize| -> String {
        (p.path[root.min(p.path.len() - 1)..].iter())
            .map(|c| uncounted(c))
            .collect::<Vec<_>>()
            .join("\u{1f}")
    };
    // The whole robot.
    let mut alone: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, p) in a.parts.iter().enumerate() {
        alone.entry(plain(p, ra)).or_default().0.push(i);
    }
    for (k, p) in b.parts.iter().enumerate() {
        alone.entry(plain(p, rb)).or_default().1.push(k);
    }
    let anchors: Vec<(V, V)> = (alone.values())
        .filter_map(|(x, y)| match (x.as_slice(), y.as_slice()) {
            ([i], [k]) => Some((&a.parts[*i], &b.parts[*k])),
            _ => None,
        })
        .filter(|(p, q)| (q.volume - p.volume).abs() <= RENAMED.1 * p.volume.abs().max(1e-9))
        .map(|(p, q)| (at(p), at(q)))
        .collect();
    let turn = rigid(&anchors, RIGID).map_or(Iso::identity(), |m| m.0);
    let turned = moved(a, &turn);
    let a = &turned;

    let mut work = Work {
        a,
        b,
        boxes: square(&turn),
        map: vec![None; a.parts.len()],
        taken: vec![false; b.parts.len()],
        unsure: vec![],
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
        // Every part with the key, and after the slash those that are not paired yet.
        let mut old: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for (i, p) in a.parts.iter().enumerate() {
            if let Some(k) = key(p, ra) {
                let e = old.entry(k).or_default();
                e.0.push(i);
                if work.map[i].is_none() {
                    e.1.push(i);
                }
            }
        }
        let mut new: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for (k, p) in b.parts.iter().enumerate() {
            if let Some(key) = key(p, rb) {
                let e = new.entry(key).or_default();
                e.0.push(k);
                if !work.taken[k] {
                    e.1.push(k);
                }
            }
        }
        for (k, (all, left)) in old {
            if let Some((there, free)) = new.get(&k) {
                // A part that an earlier, more telling key was not sure of stays that way.
                let open: Vec<usize> = (left.into_iter())
                    .filter(|i| !work.unsure.iter().any(|u| u.part == *i as u32))
                    .collect();
                family(&mut work, &open, free, (&all, there), most);
            }
        }
    }
    let Work {
        mut map,
        mut taken,
        unsure,
        ..
    } = work;
    // Under another name: the same shape in the same place.
    let free: Vec<usize> = (0..b.parts.len()).filter(|k| !taken[*k]).collect();
    let grid = Grid::new(RENAMED.0, free.iter().map(|k| (*k, at(&b.parts[*k]))));
    let boxes = square(&turn);
    #[allow(clippy::needless_range_loop)]
    for i in 0..a.parts.len() {
        // A copy that was in doubt among its own kind stays in doubt.
        if map[i].is_some() || unsure.iter().any(|u| u.part == i as u32) {
            continue;
        }
        let p = &a.parts[i];
        let alike = |q: &Part| {
            far(at(p), at(q)) <= RENAMED.0
                && (q.volume - p.volume).abs() <= RENAMED.1 * p.volume.abs().max(1e-9)
                && (!boxes
                    || (sizes(p).iter().zip(sizes(q))).all(|(x, y)| (x - y).abs() <= RENAMED.0))
        };
        let mut found: Vec<usize> = (grid.around(at(p)))
            .filter(|k| !taken[*k] && alike(&b.parts[*k]))
            .collect();
        found.sort_unstable();
        found.dedup();
        if let [k] = found.as_slice() {
            map[i] = Some(*k as u32);
            taken[*k] = true;
        }
    }
    Paired { map, unsure, turn }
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
/// The mates of an import whose name no other mate has. Such a name stays with its mate from file
/// to file, whatever becomes of the numbers of the parts.
fn named_mates(a: &Assembly) -> BTreeMap<&str, &Mate> {
    let mut all: BTreeMap<&str, Vec<&Mate>> = BTreeMap::new();
    for m in &a.mates {
        all.entry(m.name.trim()).or_default().push(m);
    }
    (all.into_iter())
        .filter(|(name, of)| !name.is_empty() && of.len() == 1)
        .map(|(name, of)| (name, of[0]))
        .collect()
}
/// What a joint's parts did between two drawings, seen from what the joint rides on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Went {
    /// Along the joint by this much, rad or m. Zero when they did not move.
    Along(f32),
    /// As one piece and off the joint: the mechanism was put somewhere else.
    Aside(V),
    /// It cannot be told.
    Unknown,
}
/// `from` and `to` are the joint's origin and axis in the two drawings, `from` as it would be had
/// the joint only ridden along on its parent. Each part is where it would be had it ridden
/// along, where it is, and whether its box kept its sizes when that is known.
///
/// A turn is believed only when every part kept its distance from the axis and all that are off
/// the axis turned by the same angle. Parts that all moved by one shift with their boxes
/// unchanged did not turn. A part on the axis says nothing about a turn, so with only such
/// parts and a changed box it is not known.
fn went(kind: super::JointKind, from: (V, V), to: (V, V), parts: &[(V, V, Option<bool>)]) -> Went {
    if parts.is_empty() {
        return Went::Unknown;
    }
    let (u, w) = (vec(from.1).normalize(), vec(to.1).normalize());
    let boxes = parts.iter().all(|p| p.2 == Some(true));
    let shifts: Vec<V> = parts.iter().map(|p| sub(p.1, p.0)).collect();
    let t = middle(&shifts);
    if boxes && shifts.iter().all(|s| far(*s, t) <= RIGID) {
        let along = vec(t).dot(&w);
        return if vec(t).norm() <= SAME {
            Went::Along(0.)
        } else if kind == super::JointKind::Slider && (vec(t) - w * along).norm() <= RIGID {
            Went::Along(along)
        } else {
            Went::Aside(t)
        };
    }
    if kind != super::JointKind::Revolute {
        return Went::Unknown;
    }
    let mut angles: Vec<f32> = vec![];
    let mut slid: Vec<f32> = vec![];
    for (a, b, _) in parts {
        let (a, b) = (vec(*a) - vec(from.0), vec(*b) - vec(to.0));
        slid.push(b.dot(&w) - a.dot(&u));
        let (a, b) = (a - u * a.dot(&u), b - w * b.dot(&w));
        if (a.norm() - b.norm()).abs() > 3. * RIGID {
            return Went::Unknown;
        }
        if a.norm() >= 2. * SAME {
            angles.push(a.cross(&b).dot(&w).atan2(a.dot(&b)));
        }
    }
    // Along the axis they must have stayed as they were to each other.
    if slid.iter().any(|x| (x - slid[0]).abs() > 3. * RIGID) {
        return Went::Unknown;
    }
    let Some(first) = angles.first().copied() else {
        return Went::Unknown;
    };
    let apart = |x: f32| {
        let d = (x - first).rem_euclid(std::f32::consts::TAU);
        d.min(std::f32::consts::TAU - d)
    };
    if angles.iter().all(|x| apart(*x) <= 0.01) {
        Went::Along(first)
    } else {
        Went::Unknown
    }
}
/// `carry`, with the team's parts catalog at hand: what a part number that is new in this
/// revision means is then known while the joints are worked out.
pub fn carry_with(
    old: &Assembly,
    setup: &Setup,
    new: &Assembly,
    catalog: Option<&team::TeamCatalog>,
) -> (Setup, Carried) {
    let Paired {
        map,
        unsure,
        turn: whole,
    } = pairing(old, new);
    // From here on the old import and its setup are as they would be drawn where the new one
    // is: a robot that was turned or moved in the CAD is the same robot.
    let (drawn, boxes) = (old, square(&whole));
    let turned = moved(old, &whole);
    let old = &turned;
    let placed = |s: &Setup| -> Setup {
        let mut s = s.clone();
        for j in &mut s.joints {
            (j.origin, j.axis) = (put(&whole, j.origin), turn(&whole, j.axis));
        }
        s
    };
    let as_drawn = placed(setup);
    let setup = &as_drawn;
    let mut r = Carried {
        from: old.id.clone(),
        from_name: old.source.name.clone(),
        to: new.id.clone(),
        map: map.clone(),
        ..Carried::default()
    };
    if whole != Iso::identity() {
        let (angle, shift) = (
            whole.rotation.angle().to_degrees(),
            whole.translation.vector.norm(),
        );
        r.new.push(format!(
            "The whole robot is drawn {} in this revision. That was undone before its parts were compared, so it counts as the same robot.",
            if angle > 0.05 {
                format!("turned by {angle:.0} degrees")
            } else {
                format!("{} from where it was", mm(shift))
            }
        ));
    }
    // What a part of the old import may be in the new one, when that could not be told.
    let place = |k: u32| {
        let q = &new.parts[k as usize];
        let c = at(q);
        format!(
            "{} at ({:.0}, {:.0}, {:.0}) mm",
            q.name,
            c[0] * 1000.,
            c[1] * 1000.,
            c[2] * 1000.
        )
    };
    let doubts: BTreeMap<u32, String> = (unsure.iter())
        .filter(|u| !u.carried)
        .map(|u| {
            let could: Vec<String> = u.could.iter().map(|k| place(*k)).collect();
            (
                u.part,
                if could.len() == 1 {
                    format!("{}, or that is a new part and this one is gone", could[0])
                } else {
                    could.join(" or ")
                },
            )
        })
        .collect();
    let doubt = |part: u32| doubts.get(&part);
    // Where copies of a part could not be told apart for sure, that comes first: one line for
    // each kind of part.
    let mut kinds: BTreeMap<(bool, String), (usize, f32)> = BTreeMap::new();
    for u in &unsure {
        let p = &old.parts[u.part as usize];
        let e = (kinds.entry((u.carried, uncounted(&p.name).to_string()))).or_default();
        e.0 += 1;
        e.1 = e.1.max(far(at(p), at(&new.parts[u.could[0] as usize])));
    }
    for (n, ((carried, name), (count, most))) in kinds.iter().enumerate() {
        if n == LINES {
            r.check.push(format!(
                "And {} more kinds of part whose copies could not be told apart for sure.",
                kinds.len() - LINES
            ));
            break;
        }
        let one = *count == 1;
        r.check.push(if *carried {
            format!(
                "{name}: {count} {} moved, by {}{}, and {} taken to be the same {} because that is clearly the best fit. If one is a new part instead, look at its joint, mass and left-out mark.",
                if one { "copy" } else { "copies" },
                if one { "" } else { "up to " },
                mm(*most),
                if one { "was" } else { "were" },
                if one { "copy" } else { "copies" }
            )
        } else {
            format!(
                "{name}: {count} {} not where {} before, and which of the new ones is which cannot be told. {} as gone and new, and nothing that was set on {} was carried.",
                if one { "copy is" } else { "copies are" },
                if one { "it was" } else { "they were" },
                if one { "It counts" } else { "They count" },
                if one { "it" } else { "them" }
            )
        });
    }
    let mut back = vec![None; new.parts.len()];
    for (i, k) in map.iter().enumerate() {
        let Some(k) = k else {
            r.removed.add(old.parts[i].name.clone());
            continue;
        };
        back[*k as usize] = Some(i);
        let (p, q) = (&old.parts[i], &new.parts[*k as usize]);
        let shift = far(at(p), at(q));
        // After a turn that is not by quarter turns, the boxes say nothing about the shape.
        let grown = if boxes {
            (sizes(p).iter().zip(sizes(q))).fold(0f32, |m, (x, y)| m.max((x - y).abs()))
        } else {
            0.
        };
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
    let before = placed(&links::suggest(&team::view(
        drawn,
        &setup.parts,
        &setup.team,
    )));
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
    // In a robot that was turned they are read from the new CAD in any case.
    if whole.rotation.angle() > 1e-3 {
        (out.up, out.front) = (fresh.up, fresh.front);
        r.check.push(
            "The robot is turned in this revision's CAD, so which side is the front and the top was read from the new CAD. Check them."
                .into(),
        );
    } else if (setup.up, setup.front) == (before.up, before.front)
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
            if let Some(could) = doubt(p.part) {
                let what = match (p.mass, &p.catalog, p.ignored) {
                    (Some(m), _, _) => format!("had its mass set to {m:.3} kg"),
                    (_, Some(_), _) => "had a catalog part picked for it".into(),
                    (_, _, true) if !suggested_out.contains(&p.part) => "was left out".into(),
                    _ => continue,
                };
                r.check.push(format!(
                    "{name} {what}. In the new revision it may be {could}, so this was not carried. Set it again in step 2 on the right one."
                ));
            } else if let Some(m) = p.mass {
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
            let open: Vec<String> = (group.parts.iter())
                .filter_map(|p| {
                    Some(format!(
                        "{} may be {}",
                        old.parts[*p as usize].name,
                        doubt(*p)?
                    ))
                })
                .take(3)
                .collect();
            r.check.push(format!(
                "{} lost {gone} of its {} parts in the new revision.{}",
                group.name,
                group.parts.len(),
                if open.is_empty() {
                    String::new()
                } else {
                    format!(" Which is which could not be told: {}. Put the right one in the group in step 2.", open.join("; "))
                }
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
            } else if kin.is_empty() {
                // Everything it moves with is new: a mechanism of its own, which gets the
                // CAD's own joint below and joins nothing that was there before.
                continue;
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
    let mates = (named_mates(old), named_mates(new));
    let mut matched_fresh = BTreeSet::new();
    let mut kept = 0;
    // How each rigid piece of the robot went between the drawings, as one motion. The frame is
    // the parts that are in no group.
    let grouped: BTreeSet<u32> = (setup.groups.iter())
        .flat_map(|g| g.parts.iter().copied())
        .collect();
    let same_box = |a: &Part, b: &Part| -> Option<bool> {
        boxes.then(|| {
            let (x, y) = (links::dims(a), links::dims(b));
            (0..3).all(|k| (x[k] - y[k]).abs() <= 4. * SAME)
        })
    };
    let both = |parts: &mut dyn Iterator<Item = u32>| -> Vec<(&Part, &Part)> {
        parts
            .filter_map(|p| {
                Some((
                    &old.parts[p as usize],
                    &new.parts[map[p as usize]? as usize],
                ))
            })
            .collect()
    };
    // The motion most of a set of parts share. Too few parts to show a turn are believed only
    // when none of their boxes changed.
    let motion = |pairs: &[(&Part, &Part)]| -> Option<Iso> {
        let points: Vec<(V, V)> = pairs.iter().map(|(a, b)| (at(a), at(b))).collect();
        let (m, seen) = rigid(&points, RIGID)?;
        (seen || pairs.iter().all(|(a, b)| same_box(a, b) == Some(true))).then_some(m)
    };
    let frame = {
        let parts = both(&mut (old.parts.iter().map(|p| p.id)).filter(|p| !grouped.contains(p)));
        if parts.is_empty() {
            Some(Iso::identity())
        } else {
            motion(&parts)
        }
    };
    // Parents before what rides on them, so that each joint is measured against where its
    // parent went.
    let mover = |g: usize| setup.joints.iter().position(|x| x.group == g);
    let depth = |mut k: usize| {
        let mut d = 0;
        while let Some(p) = setup.joints[k].parent.and_then(mover) {
            (d, k) = (d + 1, p);
            if d > setup.joints.len() {
                break;
            }
        }
        d
    };
    let mut order: Vec<usize> = (0..setup.joints.len()).collect();
    order.sort_by_key(|k| (depth(*k), *k));
    let mut pose: Vec<Option<Option<Iso>>> = vec![None; setup.groups.len()];
    let mut made: Vec<(usize, Joint)> = vec![];
    for k in order {
        let j = &setup.joints[k];
        let Some(group) = index[j.group] else {
            let open = (setup.groups[j.group].parts.iter()).find_map(|p| {
                Some(format!(
                    "its part {} may be {}",
                    old.parts[*p as usize].name,
                    doubt(*p)?
                ))
            });
            match open {
                Some(open) => {
                    let mut was = vec![];
                    if let Some(m) = &j.motor {
                        was.push(format!("{} × {m}", j.motors.unwrap_or(1)));
                    }
                    if let Some(x) = j.ratio {
                        was.push(format!("{x} : 1"));
                    }
                    if let Some([lo, hi]) = j.limits {
                        was.push(format!("travel {lo} to {hi}"));
                    }
                    r.check.push(format!(
                        "The joint {} was not carried, because {open}. Add it again in step 2 on the right one.{}",
                        j.name,
                        if was.is_empty() {
                            String::new()
                        } else {
                            format!(" It had: {}.", was.join(", "))
                        }
                    ));
                }
                None => r.lost.push(format!(
                    "The joint {} is gone, because none of its parts is in the new revision.",
                    j.name
                )),
            }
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
        // The CAD's own word on which copy is which. Parts are told by place, so a row that moved
        // by just its spacing looks like one that lost its first and gained a last. When the
        // mates that held this joint hold other parts now, that is said.
        let holds = |m: &Mate, g: &[u32]| {
            g.contains(&(m.a as u32)) || m.b.is_some_and(|b| g.contains(&(b as u32)))
        };
        let (mine, theirs) = (&setup.groups[j.group].parts, &out.groups[group].parts);
        let still: Vec<(&str, &Mate, &Mate)> = (mates.0.iter())
            .filter(|(_, m)| holds(m, mine))
            .filter_map(|(name, m)| Some((*name, *m, *mates.1.get(name)?)))
            .collect();
        if let (Some((name, m, n)), false) = (
            still.first(),
            still.iter().any(|(_, _, n)| holds(n, theirs)),
        ) {
            // The side of the mate that this joint moved.
            let part = match n.b {
                Some(b) if !mine.contains(&(m.a as u32)) => b,
                _ => n.a,
            };
            r.check.push(format!(
                "{}: it was carried to {}, but the mate {name} that held it is on {} in the new CAD. Look at which is which: its motor, ratio and travel may belong there.",
                j.name,
                place(theirs[0]),
                place(part as u32)
            ));
        }
        let untouched =
            was.is_some_and(|w| close(w.origin, j.origin, 1e-5) && close(w.axis, j.axis, 1e-4));
        let pairs = both(&mut setup.groups[j.group].parts.iter().copied());
        // Where what the joint rides on went, and the joint with it had it only ridden along.
        let base: Option<Iso> = match j.parent {
            None => frame,
            Some(p) => match pose[p] {
                Some(m) => m,
                None => motion(&both(&mut setup.groups[p].parts.iter().copied())),
            },
        };
        let rode: Option<(V, V)> = base.map(|m| (put(&m, j.origin), turn(&m, j.axis)));
        // The travel is the user's own when it is not what the old CAD gave.
        let own_limits = j.limits.is_some() && was.is_none_or(|w| j.limits != w.limits);
        // Whether the travel is the CAD's own and the new CAD gives one. Then the new CAD's
        // numbers stand as they are, counted from its own drawn pose, and nothing is shifted.
        let cad_limits = matches!((was, now), (Some(w), Some(n))
            if n.limits.is_some() && j.limits == w.limits);
        // Where the axis is. Untouched by the user, it follows the CAD. Set by hand, it rides
        // on what the joint rides on, and goes with its parts when they were put elsewhere.
        let from_cad = untouched && now.is_some();
        let target: (V, V) = match (untouched, now) {
            (true, Some(n)) => {
                // The same line pointing the other way is the same axis. Travel the user set
                // counts from the old direction, so that is kept. Everything else is the CAD's,
                // as a fresh setup of the same CAD would have it.
                let flipped = vec(n.axis).dot(&vec(j.axis)) < 0.;
                let axis: V = if flipped && own_limits {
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
                (n.origin, axis)
            }
            _ => rode.unwrap_or((j.origin, j.axis)),
        };
        // After a turn of the parent the boxes of what rides on it say nothing.
        let straight = base.is_some_and(|m| m.rotation.angle() < 1e-4);
        let how = match (base, rode) {
            (Some(m), Some(rode)) => went(
                j.kind,
                rode,
                target,
                &(pairs.iter())
                    .map(|(a, b)| (put(&m, at(a)), at(b), same_box(a, b).filter(|_| straight)))
                    .collect::<Vec<_>>(),
            ),
            _ => Went::Unknown,
        };
        (next.origin, next.axis) = target;
        if !from_cad {
            match how {
                Went::Aside(t) => {
                    next.origin = std::array::from_fn(|k| target.0[k] + t[k]);
                    r.new.push(format!(
                        "{}: its parts moved {} together, and its axis went with them.",
                        j.name,
                        mm(vec(t).norm())
                    ));
                }
                Went::Along(_) => {
                    if far(target.0, j.origin) > SAME {
                        r.new.push(format!(
                            "{}: what it rides on moved, and its axis went with it.",
                            j.name
                        ));
                    }
                }
                Went::Unknown => r.check.push(format!(
                    "{}: its parts moved by different amounts, so its axis may be in the wrong place. Check it.",
                    j.name
                )),
            }
        }
        // Where this group went, for what rides on it: read off its parts when there are
        // enough of them, and worked out from the joint otherwise.
        pose[j.group] = Some(motion(&pairs).or_else(|| {
            use rapier3d::na::{Translation3, Unit, UnitQuaternion};
            let b = base?;
            let axis = Unit::new_normalize(vec(next.axis));
            match (how, j.kind) {
                (Went::Along(x), super::JointKind::Revolute) => Some(
                    Iso::rotation_wrt_point(
                        UnitQuaternion::from_axis_angle(&axis, x),
                        point(next.origin),
                    ) * b,
                ),
                (Went::Along(x), _) => Some(
                    Iso::from_parts(
                        Translation3::from(axis.into_inner() * x),
                        Default::default(),
                    ) * b,
                ),
                (Went::Aside(t), _) => Some(Iso::translation(t[0], t[1], t[2]) * b),
                (Went::Unknown, _) => None,
            }
        }));
        // Travel is counted from the drawn pose. When the travel is kept and the parts are
        // drawn somewhere else along it, the same stops are other numbers. They are shifted
        // only when how far the joint went against what it rides on was measured and nothing
        // speaks against it. Otherwise the numbers stay and the joint is named.
        if let (Some(limits), false) = (j.limits, cad_limits) {
            let turns = j.kind == super::JointKind::Revolute;
            let tol = if turns { 0.01 } else { 2. * SAME };
            let amount = |x: f32| {
                if turns {
                    format!("{:.0} degrees", x.abs().to_degrees())
                } else {
                    mm(x.abs())
                }
            };
            match how {
                Went::Along(x) if x.abs() > tol => {
                    next.limits = Some([limits[0] - x, limits[1] - x]);
                    next.stowed = j.stowed.map(|q| (q - x).clamp(limits[0] - x, limits[1] - x));
                    r.check.push(format!(
                        "{}: it is drawn {} further along its travel than before. Its travel was shifted by that much so the stops stay where they were. Check it.",
                        j.name,
                        amount(x)
                    ));
                }
                Went::Aside(t) if !turns && vec(t).dot(&vec(next.axis).normalize()).abs() > tol => {
                    r.check.push(format!(
                        "{}: it was moved as one piece, partly along its own travel. Its travel was kept as it was and is counted from the drawn position. Check it.",
                        j.name
                    ));
                }
                Went::Unknown => r.check.push(format!(
                    "{}: its parts are drawn in another position than before, and how far cannot be told. Its travel was kept as it was and is counted from the drawn position, so set it again.",
                    j.name
                )),
                _ => {}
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
            // Where it stands folded in was counted along the old travel. With another travel or
            // the axis pointing the other way it may be the wrong end, so the import decides again.
            let flipped = untouched && !own_limits && vec(n.axis).dot(&vec(j.axis)) < 0.;
            if next.stowed.is_some() && cad_limits && (n.limits != w.limits || flipped) {
                next.stowed = None;
                r.check.push(format!(
                    "{}: its travel changed in the CAD, so the folded position you set was dropped. Set it again if the import picks the wrong end.",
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
        made.push((k, next));
        kept += 1;
    }
    made.sort_by_key(|m| m.0);
    out.joints.extend(made.into_iter().map(|m| m.1));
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
