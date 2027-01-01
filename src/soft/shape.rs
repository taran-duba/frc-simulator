//! Meshes for deformable pieces: a coarse cage of tetrahedra that carries mass and stiffness, and
//! a finer skin of surface points that touches things.
//!
//! The cage of a ball is symmetric under every rotation of an icosahedron, so its stiffness hardly
//! depends on which way it is squashed and it rolls straight. Boxes, tubes and frustums use regular
//! grids; hull pieces are cut out of a lattice.
use super::{M3, V3};
use crate::model::{PieceShape, Tube};
use anyhow::{ensure, Result};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

/// The nominal shape a piece is built from.
#[derive(Debug, Clone)]
pub enum Form {
    Ball { radius: f64 },
    Tube { radius: f64, bore: f64, length: f64 },
    Box { size: V3 },
    Frustum { base: f64, top: f64, height: f64 },
    Ellipsoid { half: V3 },
    Hull { parts: Vec<Convex> },
}
#[derive(Debug, Clone)]
pub struct Convex {
    points: Vec<V3>,
    faces: Vec<[usize; 3]>,
}
impl Convex {
    fn inside(&self, p: &V3, margin: f64) -> bool {
        self.faces.iter().all(|f| {
            let [a, b, c] = f.map(|i| self.points[i]);
            let n = (b - a).cross(&(c - a));
            n.dot(&(p - a)) <= margin * n.norm()
        })
    }
}
impl Form {
    pub fn new(shape: Option<&PieceShape>, tube: Option<&Tube>, radius: f32) -> Result<Self> {
        let v = |[x, y, z]: [f32; 3]| V3::new(x.into(), y.into(), z.into());
        let radius = f64::from(radius);
        Ok(match (shape, tube) {
            (Some(PieceShape::Box { size }), _) => Self::Box { size: v(*size) },
            (Some(PieceShape::Frustum { height, top_radius }), _) => Self::Frustum {
                base: radius,
                top: f64::from(*top_radius),
                height: f64::from(*height),
            },
            (Some(PieceShape::Ellipsoid { size }), _) => Self::Ellipsoid {
                half: v(*size) / 2.,
            },
            (Some(PieceShape::Hull { parts }), _) => Self::Hull {
                parts: parts.iter().map(|q| convex(q)).collect::<Result<_>>()?,
            },
            (None, Some(t)) => Self::Tube {
                radius,
                bore: f64::from(t.bore),
                length: f64::from(t.length),
            },
            (None, None) => Self::Ball { radius },
        })
    }
    fn inside(&self, p: &V3) -> bool {
        match self {
            Self::Ball { radius } => p.norm() <= *radius,
            Self::Tube {
                radius,
                bore,
                length,
            } => (*bore..=*radius).contains(&p.xy().norm()) && p.z.abs() <= length / 2.,
            Self::Box { size } => (0..3).all(|k| p[k].abs() <= size[k] / 2.),
            Self::Frustum { base, top, height } => {
                let t = p.z / height + 0.5;
                (0.0..=1.).contains(&t) && p.xy().norm() <= base + (top - base) * t
            }
            Self::Ellipsoid { half } => p.component_div(half).norm() <= 1.,
            Self::Hull { parts } => parts.iter().any(|c| c.inside(p, 0.)),
        }
    }
    /// Direction the declared squash force is measured along: across the smallest size of the
    /// piece, which is how a mechanism usually grips it. Off the mesh axes where the shape is
    /// round, so the figure is a typical direction and not a stiff or soft one.
    pub fn squash_axis(&self, bounds: &V3) -> V3 {
        let round = |angle: f64| V3::new(angle.cos(), angle.sin(), 0.);
        let least = bounds.imin();
        match self {
            Self::Ball { .. } => V3::new(0.36, 0.48, 0.8),
            Self::Tube { .. } | Self::Frustum { .. } if least != 2 => round(PI / 24.),
            _ => V3::ith(least, 1.),
        }
    }
}
fn convex(points: &[[f32; 3]]) -> Result<Convex> {
    use rapier3d::{na::Point3, parry::shape::ConvexPolyhedron};
    let p: Vec<_> = points.iter().map(|v| Point3::from(*v)).collect();
    let (points, faces) = ConvexPolyhedron::from_convex_hull(&p)
        .ok_or_else(|| anyhow::anyhow!("E_SOFT a hull part is flat"))?
        .to_trimesh();
    let points: Vec<V3> = points.iter().map(|q| q.coords.cast::<f64>()).collect();
    let middle = points.iter().sum::<V3>() / points.len() as f64;
    let faces = faces
        .into_iter()
        .map(|f| f.map(|i| i as usize))
        .map(|[a, b, c]| {
            let n = (points[b] - points[a]).cross(&(points[c] - points[a]));
            if n.dot(&(points[a] - middle)) < 0. {
                [a, c, b]
            } else {
                [a, b, c]
            }
        })
        .collect();
    Ok(Convex { points, faces })
}

/// Tetrahedra with, for each, how much of it the piece fills.
pub struct Cage {
    pub nodes: Vec<V3>,
    pub tets: Vec<[usize; 4]>,
    pub fill: Vec<f64>,
}
pub struct Surface {
    pub points: Vec<V3>,
    /// Outward, unit.
    pub normals: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
}
/// Volume properties of the true shape: volume, centre of mass and second moment about it (the
/// integral of distance squared).
pub struct Solid {
    pub volume: f64,
    pub centre: V3,
    pub second: f64,
}

/// Points shared between triangles built separately, keyed to a hundredth of a millimetre.
#[derive(Default)]
struct Weld {
    points: Vec<V3>,
    index: BTreeMap<[i64; 3], usize>,
}
impl Weld {
    fn add(&mut self, p: V3) -> usize {
        let key = [p.x, p.y, p.z].map(|v| (v * 1e5).round() as i64);
        *self.index.entry(key).or_insert_with(|| {
            self.points.push(p);
            self.points.len() - 1
        })
    }
}
fn icosahedron() -> (Vec<V3>, Vec<[usize; 3]>) {
    let g = (1. + 5f64.sqrt()) / 2.;
    let mut p = vec![];
    for a in [-1., 1.] {
        for b in [-g, g] {
            p.push(V3::new(0., a, b).normalize());
            p.push(V3::new(a, b, 0.).normalize());
            p.push(V3::new(b, 0., a).normalize());
        }
    }
    let edge = 2. / (1. + g * g).sqrt();
    let near = |i: usize, j: usize| (p[i] - p[j]).norm() < edge * 1.01;
    let mut faces = vec![];
    for i in 0..12 {
        for j in i + 1..12 {
            for k in j + 1..12 {
                if near(i, j) && near(j, k) && near(i, k) {
                    let out = (p[j] - p[i]).cross(&(p[k] - p[i])).dot(&p[i]) > 0.;
                    faces.push(if out { [i, j, k] } else { [i, k, j] });
                }
            }
        }
    }
    (p, faces)
}
/// Splits a triangle into `n * n`, adding corners to `weld` after `map`.
fn split(
    weld: &mut Weld,
    [a, b, c]: [V3; 3],
    n: usize,
    map: &dyn Fn(V3) -> V3,
    out: &mut Vec<[u32; 3]>,
) {
    let at = |i: usize, j: usize| {
        let (s, t) = (i as f64 / n as f64, j as f64 / n as f64);
        map(a * (1. - s - t) + b * s + c * t)
    };
    for i in 0..n {
        for j in 0..n - i {
            let mut tri = |corners: [(usize, usize); 3]| {
                out.push(corners.map(|(i, j)| weld.add(at(i, j)) as u32))
            };
            tri([(i, j), (i + 1, j), (i, j + 1)]);
            if i + j + 1 < n {
                tri([(i + 1, j), (i + 1, j + 1), (i, j + 1)]);
            }
        }
    }
}
/// Subdivision of a ball's skin: 10 n² + 2 points.
const BALL_SKIN: usize = 6;
const LIGHT_SKIN: usize = 4;
/// How much farther apart a light skin's points are on the other shapes.
const SPARSE: f64 = 1.7;

/// `light` is the mesh a match uses: about a quarter of the nodes, so many pieces can deform at
/// once, and bigger elements, so a longer substep still holds their stiffness.
pub fn build(form: &Form, light: bool) -> Result<(Cage, Surface, Solid)> {
    let cage = match form {
        Form::Ball { radius } if light => rough_ball(V3::repeat(*radius)),
        Form::Ellipsoid { half } if light => rough_ball(*half),
        Form::Ball { radius } => ball(V3::repeat(*radius)),
        Form::Ellipsoid { half } => ball(*half),
        Form::Box { size } => {
            let cell = (size.product() / 64.).cbrt();
            // Even counts: then all eight corners can be shared by four tetrahedra. One held by a
            // single one is so light that a touch crumples it.
            let (cell, most) = if light { (2. * cell, 45) } else { (cell, 150) };
            let mut n = [0, 1, 2].map(|k| ((size[k] / cell / 2.).round() as usize).clamp(1, 3) * 2);
            while n.iter().map(|k| k + 1).product::<usize>() > most {
                let most = (0..3).max_by_key(|k| n[*k]).unwrap();
                n[most] -= 2;
            }
            grid(n, false, &|s| (s - V3::repeat(0.5)).component_mul(size))
        }
        Form::Tube {
            radius,
            bore,
            length,
        } => {
            // Thin walls are carried by a thicker cage filled to the same volume: elements as thin
            // as the wall would be too light to hold any stiffness.
            let inner = bore.min(0.68 * radius);
            let around = if light { 8 } else { 12 };
            let along = (length / (TAU * radius / around as f64)).round() as usize;
            let along = if light {
                along.clamp(1, 2)
            } else {
                along.clamp(2, 5)
            };
            let mut cage = grid([around, 1, along], true, &|s| {
                let (sin, cos) = (s.x * TAU).sin_cos();
                let r = inner + (radius - inner) * s.y;
                V3::new(r * cos, r * sin, (s.z - 0.5) * length)
            });
            let fill = (radius * radius - bore * bore) / (radius * radius - inner * inner);
            cage.fill.iter_mut().for_each(|f| *f = fill);
            cage
        }
        Form::Frustum { base, top, height } => {
            // The same for a point: the cage stays wide and is filled less and less toward it.
            let wide = top.max(0.5 * base);
            let up = (height / (0.6 * base)).round() as usize;
            let up = if light { 2 } else { up.clamp(2, 5) };
            let mut cage = stack(*base, wide, *height, up);
            for (t, fill) in cage.tets.iter().zip(&mut cage.fill) {
                let z = t.iter().map(|i| cage.nodes[*i].z).sum::<f64>() / 4. / height + 0.5;
                let (is, held) = (base + (top - base) * z, base + (wide - base) * z);
                *fill = (is / held).powi(2).max(0.1);
            }
            cage
        }
        Form::Hull { .. } => lattice(form, if light { 50 } else { 150 })?,
    };
    let surface = skin(form, light);
    let solid = measure(form, &surface);
    ensure!(
        solid.volume > 0. && cage.tets.len() >= 4,
        "E_SOFT the piece has no volume"
    );
    Ok((cage, surface, solid))
}
/// The same cage with every element cut in eight. A ball stays round: a new node between two others
/// goes as far out as they are on average.
pub fn finer(form: &Form, cage: &Cage) -> Result<Cage> {
    let round = match form {
        Form::Ball { .. } => true,
        Form::Box { .. } => false,
        _ => anyhow::bail!("E_SOFT only a ball or a box has a finer mesh"),
    };
    let mut w = Weld::default();
    let (mut tets, mut fill) = (vec![], vec![]);
    for (t, part) in cage.tets.iter().zip(&cage.fill) {
        let p = t.map(|i| cage.nodes[i]);
        let [a, b, c, d] = p.map(|p| w.add(p));
        let mut half = |i: usize, j: usize| {
            let middle = (p[i] + p[j]) / 2.;
            let far = (p[i].norm() + p[j].norm()) / 2.;
            let centre = p[i].norm().min(p[j].norm()) < 1e-9;
            w.add(if round && !centre {
                middle.normalize() * far
            } else {
                middle
            })
        };
        let [ab, ac, ad] = [half(0, 1), half(0, 2), half(0, 3)];
        let [bc, bd, cd] = [half(1, 2), half(1, 3), half(2, 3)];
        tets.extend([
            [a, ab, ac, ad],
            [b, ab, bc, bd],
            [c, ac, bc, cd],
            [d, ad, bd, cd],
        ]);
        // What is left in the middle is an octahedron, cut round one of its diagonals.
        for [i, j] in [[ac, bc], [bc, bd], [bd, ad], [ad, ac]] {
            tets.push([ab, cd, i, j]);
        }
        fill.extend([*part; 8]);
    }
    Ok(Cage {
        nodes: w.points,
        tets,
        fill,
    })
}
/// A centre node, 32 nodes on an inner shell (under the corners and faces of an icosahedron) and 92
/// on the surface. Every tetrahedron belongs to a family that all twenty faces share alike.
fn ball(half: V3) -> Cage {
    const INNER: f64 = 0.6;
    let (corner, faces) = icosahedron();
    let mut w = Weld::default();
    let scale = |v: V3, r: f64| v.normalize().component_mul(&half) * r;
    let centre = w.add(V3::zeros());
    let mut tets = vec![];
    for f in &faces {
        let p = f.map(|i| corner[i]);
        let middle = p[0] + p[1] + p[2];
        let (top, deep) = (w.add(scale(middle, 1.)), w.add(scale(middle, INNER)));
        for k in 0..3 {
            let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            let third = |from: V3, to: V3| scale(from * 2. + to, 1.);
            let (inner, outer) = (w.add(scale(a, INNER)), w.add(scale(a, 1.)));
            // The surface points a third of the way from this corner to the next two, and the
            // one a third back from the next.
            let (near, far) = (w.add(third(a, b)), w.add(third(a, c)));
            let next = w.add(third(b, a));
            // The middle of the face across the edge from here to the next corner.
            let mirror = faces
                .iter()
                .map(|g| g.map(|i| corner[i]))
                .find(|g| g.contains(&a) && g.contains(&b) && !g.contains(&c))
                .map(|g| w.add(scale(g[0] + g[1] + g[2], INNER)))
                .unwrap();
            tets.extend([
                [inner, outer, near, far],
                [deep, top, near, far],
                [deep, top, near, next],
                [inner, deep, near, far],
                [inner, deep, mirror, near],
                [centre, inner, deep, mirror],
            ]);
            // Shared by the two faces at this edge, so only one of them adds it.
            if deep < mirror {
                tets.push([deep, mirror, near, next]);
            }
        }
    }
    let fill = vec![1.; tets.len()];
    Cage {
        nodes: w.points,
        tets,
        fill,
    }
}
/// A centre node and 32 on the surface, under the corners and faces of an icosahedron.
fn rough_ball(half: V3) -> Cage {
    let (corner, faces) = icosahedron();
    let mut w = Weld::default();
    let centre = w.add(V3::zeros());
    let mut tets = vec![];
    for f in &faces {
        let p = f.map(|i| corner[i]);
        let mut at = |v: V3| w.add(v.normalize().component_mul(&half));
        let top = at(p[0] + p[1] + p[2]);
        for k in 0..3 {
            tets.push([centre, top, at(p[k]), at(p[(k + 1) % 3])]);
        }
    }
    let fill = vec![1.; tets.len()];
    Cage {
        nodes: w.points,
        tets,
        fill,
    }
}
/// Five tetrahedra per cell, mirrored in neighbouring cells so faces match and no diagonal
/// direction is favoured. `wrap` closes the first axis into a ring (an even count). Otherwise the
/// mirroring starts so that, with even counts, four of them share each of the eight outer corners.
fn grid(n: [usize; 3], wrap: bool, map: &dyn Fn(V3) -> V3) -> Cage {
    let mut w = Weld::default();
    let mut tets = vec![];
    let at = |i: usize, j: usize, k: usize| {
        let i = if wrap { i % n[0] } else { i };
        map(V3::new(
            i as f64 / n[0] as f64,
            j as f64 / n[1] as f64,
            k as f64 / n[2] as f64,
        ))
    };
    for i in 0..n[0] {
        for j in 0..n[1] {
            for k in 0..n[2] {
                let c: Vec<usize> = (0..8)
                    .map(|c| w.add(at(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2))))
                    .collect();
                tets.extend(five(&c, (i + j + k) % 2 == usize::from(wrap)));
            }
        }
    }
    let fill = vec![1.; tets.len()];
    Cage {
        nodes: w.points,
        tets,
        fill,
    }
}
fn five(c: &[usize], odd: bool) -> [[usize; 4]; 5] {
    let t = if odd {
        [
            [0, 3, 5, 6],
            [1, 0, 3, 5],
            [2, 0, 3, 6],
            [4, 0, 5, 6],
            [7, 3, 5, 6],
        ]
    } else {
        [
            [1, 2, 4, 7],
            [0, 1, 2, 4],
            [3, 1, 2, 7],
            [5, 1, 4, 7],
            [6, 2, 4, 7],
        ]
    };
    t.map(|t| t.map(|i| c[i]))
}
/// Layers of a centre, a ring of 6 and a ring of 12, joined by prisms.
fn stack(base: f64, top: f64, height: f64, layers: usize) -> Cage {
    let mut nodes = vec![];
    for layer in 0..=layers {
        let z = layer as f64 / layers as f64;
        let r = base + (top - base) * z;
        let at = |share: f64, turn: f64| {
            V3::new(
                r * share * turn.cos(),
                r * share * turn.sin(),
                (z - 0.5) * height,
            )
        };
        nodes.push(at(0., 0.));
        nodes.extend((0..6).map(|k| at(0.55, f64::from(k) * TAU / 6.)));
        nodes.extend((0..12).map(|k| at(1., f64::from(k) * TAU / 12.)));
    }
    let mut flat = vec![];
    for k in 0..6 {
        let (a, b) = (1 + k, 1 + (k + 1) % 6);
        let (p, q, r) = (7 + 2 * k, 8 + 2 * k, 7 + (2 * k + 2) % 12);
        flat.extend([[0, a, b], [a, p, q], [a, q, b], [b, q, r]]);
    }
    let mut tets = vec![];
    for layer in 0..layers {
        for f in &flat {
            // Cutting every prism from its lowest numbered corner up makes neighbours agree on the
            // diagonal they share. Turning alternate layers over keeps one from being favoured.
            let mut f = *f;
            f.sort_unstable();
            let (mut low, mut high) = (f.map(|i| i + 19 * layer), f.map(|i| i + 19 * layer + 19));
            if layer % 2 == 1 {
                std::mem::swap(&mut low, &mut high);
            }
            let ([a, b, c], [d, e, g]) = (low, high);
            tets.extend([[a, b, c, g], [a, b, e, g], [a, d, e, g]]);
        }
    }
    let fill = vec![1.; tets.len()];
    Cage { nodes, tets, fill }
}
fn bounds(points: impl Iterator<Item = V3>) -> (V3, V3) {
    points.fold(
        (V3::repeat(f64::INFINITY), V3::repeat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.inf(&p), hi.sup(&p)),
    )
}
fn lattice(form: &Form, budget: usize) -> Result<Cage> {
    let Form::Hull { parts } = form else {
        unreachable!()
    };
    let (lo, hi) = bounds(parts.iter().flat_map(|c| c.points.iter().copied()));
    let size = hi - lo;
    // The finest lattice that stays within the node budget.
    let mut best = None;
    for step in 0..40 {
        let cell = size.max() / 2. * 0.94f64.powi(step);
        let n = [0, 1, 2].map(|k| ((size[k] / cell).round() as usize).max(1));
        let each = V3::new(
            size.x / n[0] as f64,
            size.y / n[1] as f64,
            size.z / n[2] as f64,
        );
        let mut w = Weld::default();
        let (mut tets, mut fill, mut cells) = (vec![], vec![], vec![]);
        for i in 0..n[0] {
            for j in 0..n[1] {
                for k in 0..n[2] {
                    let base = lo + V3::new(i as f64, j as f64, k as f64).component_mul(&each);
                    const S: usize = 4;
                    let hits = (0..S * S * S)
                        .filter(|q| {
                            let s = V3::new(
                                (q % S) as f64 + 0.5,
                                (q / S % S) as f64 + 0.5,
                                (q / S / S) as f64 + 0.5,
                            ) / S as f64;
                            form.inside(&(base + s.component_mul(&each)))
                        })
                        .count();
                    if hits == 0 {
                        continue;
                    }
                    let c: Vec<usize> = (0..8)
                        .map(|c| {
                            let s = V3::new((c & 1) as f64, (c >> 1 & 1) as f64, (c >> 2) as f64);
                            w.add(base + s.component_mul(&each))
                        })
                        .collect();
                    tets.extend(five(&c, (i + j + k) % 2 == 1));
                    // A cell the piece barely enters still needs some stiffness to hold its nodes.
                    fill.extend([(hits as f64 / (S * S * S) as f64).max(0.1); 5]);
                    cells.push(c);
                }
            }
        }
        if w.points.len() > budget && best.is_some() {
            break;
        }
        best = Some((
            Cage {
                nodes: w.points,
                tets,
                fill,
            },
            cells,
        ));
    }
    let (cage, cells) = best.unwrap();
    // One body: every cell must be reachable from the first through shared faces or corners.
    let mut seen = vec![false; cage.nodes.len()];
    cells[0].iter().for_each(|i| seen[*i] = true);
    for _ in 0..cells.len() {
        for c in &cells {
            if c.iter().any(|i| seen[*i]) {
                c.iter().for_each(|i| seen[*i] = true);
            }
        }
    }
    ensure!(
        seen.iter().all(|s| *s),
        "E_SOFT the parts of this piece do not touch, so it cannot be one deformable body"
    );
    Ok(cage)
}
pub fn skin(form: &Form, light: bool) -> Surface {
    let apart = if light { SPARSE } else { 1. };
    let mut w = Weld::default();
    let mut tris = vec![];
    let plain = |p: V3| p;
    match form {
        Form::Ball { .. } | Form::Ellipsoid { .. } => {
            let half = match form {
                Form::Ellipsoid { half } => *half,
                Form::Ball { radius } => V3::repeat(*radius),
                _ => unreachable!(),
            };
            let (p, faces) = icosahedron();
            for f in faces {
                split(
                    &mut w,
                    f.map(|i| p[i]),
                    if light { LIGHT_SKIN } else { BALL_SKIN },
                    &|v| v.normalize().component_mul(&half),
                    &mut tris,
                );
            }
        }
        Form::Hull { parts } => {
            let (lo, hi) = bounds(parts.iter().flat_map(|c| c.points.iter().copied()));
            let spacing = apart * ((hi - lo).max() / 14.).max((hi - lo).min() / 8.);
            for (i, part) in parts.iter().enumerate() {
                for f in &part.faces {
                    let t = f.map(|i| part.points[i]);
                    let edge = (0..3)
                        .map(|k| (t[k] - t[(k + 1) % 3]).norm())
                        .fold(0., f64::max);
                    let mut own = vec![];
                    let n = ((edge / spacing).round() as usize).clamp(1, 16);
                    split(&mut w, t, n, &plain, &mut own);
                    // Where parts overlap, the buried surface touches nothing.
                    tris.extend(own.into_iter().filter(|t| {
                        !parts.iter().enumerate().any(|(j, other)| {
                            j != i
                                && t.iter()
                                    .all(|k| other.inside(&w.points[*k as usize], -1e-5))
                        })
                    }));
                }
            }
        }
        _ => {
            for (map, n) in patches(form, apart) {
                let at = |i: usize, j: usize| map(i as f64 / n[0] as f64, j as f64 / n[1] as f64);
                for i in 0..n[0] {
                    for j in 0..n[1] {
                        let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]
                            .map(|p| w.add(p) as u32);
                        // Alternating diagonals, so the skin favours neither.
                        let pair = if (i + j) % 2 == 0 {
                            [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
                        } else {
                            [[q[0], q[1], q[3]], [q[1], q[2], q[3]]]
                        };
                        tris.extend(
                            pair.into_iter()
                                .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]),
                        );
                    }
                }
            }
        }
    }
    let mut points = w.points;
    let mut normals = vec![V3::zeros(); points.len()];
    for t in &tris {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let n = (b - a).cross(&(c - a));
        t.iter().for_each(|i| normals[*i as usize] += n);
    }
    // Drop points no triangle kept.
    let mut used = vec![u32::MAX; points.len()];
    let mut kept = 0;
    for t in &tris {
        for i in t {
            if used[*i as usize] == u32::MAX {
                used[*i as usize] = 0;
                kept += 1;
            }
        }
    }
    let mut next = 0;
    for (i, u) in used.iter_mut().enumerate() {
        if *u != u32::MAX {
            *u = next;
            points[next as usize] = points[i];
            normals[next as usize] = normals[i];
            next += 1;
        }
    }
    points.truncate(kept);
    normals.truncate(kept);
    normals
        .iter_mut()
        .for_each(|n| *n = n.try_normalize(1e-18).unwrap_or_else(V3::z));
    Surface {
        points,
        normals,
        triangles: tris
            .into_iter()
            .map(|t| t.map(|i| used[i as usize]))
            .collect(),
    }
}
type Patch<'a> = (Box<dyn Fn(f64, f64) -> V3 + 'a>, [usize; 2]);
/// Rectangular patches covering a box, tube or frustum, each turning outward.
fn patches(form: &Form, apart: f64) -> Vec<Patch<'_>> {
    let count = |length: f64, spacing: f64| ((length / spacing).round() as usize).clamp(2, 16);
    match form {
        Form::Box { size } => {
            let spacing = apart * (size.max() / 12.).max(size.min() / 6.);
            let mut out: Vec<Patch> = vec![];
            for axis in 0..3 {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                for side in [-1., 1.] {
                    out.push((
                        Box::new(move |s, t| {
                            let (s, t) = if side > 0. { (s, t) } else { (t, s) };
                            let mut p = V3::zeros();
                            p[axis] = side * size[axis] / 2.;
                            p[u] = (s - 0.5) * size[u];
                            p[v] = (t - 0.5) * size[v];
                            p
                        }),
                        if side > 0. {
                            [count(size[u], spacing), count(size[v], spacing)]
                        } else {
                            [count(size[v], spacing), count(size[u], spacing)]
                        },
                    ));
                }
            }
            out
        }
        Form::Tube {
            radius,
            bore,
            length,
        } => {
            let around = (32. / apart / 2.).round() as i32 * 2;
            let spacing = TAU * radius / f64::from(around);
            let ring =
                move |r: f64, s: f64, z: f64| V3::new(r * (s * TAU).cos(), r * (s * TAU).sin(), z);
            let (radius, bore, half) = (*radius, *bore, length / 2.);
            let along = count(*length, spacing);
            let across = ((radius - bore) / spacing).round().max(1.) as usize;
            let n = around as usize;
            vec![
                (
                    Box::new(move |s, t| ring(radius, s, (2. * t - 1.) * half)),
                    [n, along],
                ),
                (
                    Box::new(move |s, t| ring(bore, 1. - s, (2. * t - 1.) * half)),
                    [n, along],
                ),
                (
                    Box::new(move |s, t| ring(radius + (bore - radius) * t, s, half)),
                    [n, across],
                ),
                (
                    Box::new(move |s, t| ring(radius + (bore - radius) * t, 1. - s, -half)),
                    [n, across],
                ),
            ]
        }
        Form::Frustum { base, top, height } => {
            let (base, top, half) = (*base, *top, height / 2.);
            let n = (28. / apart / 2.).round() as usize * 2;
            let spacing = TAU * base / n as f64;
            let ring =
                move |r: f64, s: f64, z: f64| V3::new(r * (s * TAU).cos(), r * (s * TAU).sin(), z);
            let mut out: Vec<Patch> = vec![
                (
                    Box::new(move |s, t| ring(base + (top - base) * t, s, (2. * t - 1.) * half)),
                    [n, count(*height, spacing)],
                ),
                (
                    Box::new(move |s, t| ring(base * (1. - t), 1. - s, -half)),
                    [n, count(base, spacing)],
                ),
            ];
            if top > 1e-4 {
                out.push((
                    Box::new(move |s, t| ring(top * (1. - t), s, half)),
                    [n, count(top, spacing)],
                ));
            }
            out
        }
        _ => vec![],
    }
}
/// Fine sampling: the shapes are simple, and a common method leaves no formula to get wrong.
fn measure(form: &Form, s: &Surface) -> Solid {
    const N: usize = 40;
    let (lo, hi) = bounds(s.points.iter().copied());
    let cell = (hi - lo) / N as f64;
    let (mut count, mut first, mut square) = (0usize, V3::zeros(), 0.);
    for i in 0..N * N * N {
        let k = V3::new(
            (i % N) as f64 + 0.5,
            (i / N % N) as f64 + 0.5,
            (i / N / N) as f64 + 0.5,
        );
        let p = lo + k.component_mul(&cell);
        if form.inside(&p) {
            count += 1;
            first += p;
            square += p.norm_squared();
        }
    }
    let n = count.max(1) as f64;
    let centre = first / n;
    Solid {
        volume: count as f64 * cell.product(),
        centre,
        second: (square / n - centre.norm_squared()) * count as f64 * cell.product(),
    }
}
/// Weights of `p` in a tetrahedron. They add up to one and extrapolate outside it.
pub fn barycentric(corner: [V3; 4], p: V3) -> Option<[f64; 4]> {
    let m = M3::from_columns(&[
        corner[1] - corner[0],
        corner[2] - corner[0],
        corner[3] - corner[0],
    ]);
    let b = m.try_inverse()? * (p - corner[0]);
    Some([1. - b.sum(), b.x, b.y, b.z])
}
