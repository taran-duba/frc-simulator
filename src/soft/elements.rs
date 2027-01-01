//! The element solve, four at a time. Elements in a batch share no node, so solving them together
//! is the same as solving them one after another. A hub is the exception, see `Elements::new`.
//! Positions are taken about the body's centre in single precision, which resolves nanometres on a
//! game piece.
use super::{Tet, CRUSHED, LAMBDA, V3};
use rapier3d::{
    na::{SimdComplexField, SimdPartialOrd},
    parry::simba::simd::WideF32x4,
};

const LANES: usize = 4;
type F = WideF32x4;
type F3 = [F; 3];

/// Four elements. A lane without one holds the spare node past the end and moves nothing.
#[derive(Debug, Clone)]
struct Batch {
    nodes: [[u32; LANES]; 4],
    weight: [F; 4],
    metric: [F; 6],
    determinant: F,
    /// Inverse of rest volume times shear modulus.
    soft: F,
    /// How many of these elements have the hub as their first node, or 0 without one.
    hub: usize,
}
#[derive(Debug, Clone, Default)]
pub struct Elements(Vec<Batch>);

fn all(v: f32) -> F {
    F::from([v; LANES])
}
#[inline(always)]
fn dot(a: &F3, b: &F3) -> F {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline(always)]
fn cross(a: &F3, b: &F3) -> F3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline(always)]
fn sum(a: &F3, x: F, b: &F3, y: F, c: &F3, z: F) -> F3 {
    [0, 1, 2].map(|k| a[k] * x + b[k] * y + c[k] * z)
}
#[inline(always)]
fn minus(a: &F3, b: &F3, c: &F3) -> F3 {
    [0, 1, 2].map(|k| -(a[k] + b[k] + c[k]))
}

impl Elements {
    /// A node that every element has as its first, such as the middle of the light ball, would leave
    /// each batch with one element. Such a hub is split instead: every element of a batch gets an
    /// equal share of its mass, moves that, and the hub ends up at their middle. No momentum is made
    /// or lost, and a share is never moved further than the element wants.
    pub(super) fn new(tets: &[Tet], inverse: &[f64]) -> Self {
        let spare = inverse.len() as u32;
        let hub = (tets.first().map(|t| t.n[0])).filter(|n| tets.iter().all(|t| t.n[0] == *n));
        let mut left: Vec<&Tet> = tets.iter().collect();
        let mut out = vec![];
        while !left.is_empty() {
            let mut pick: Vec<&Tet> = vec![];
            left.retain(|t| {
                let apart = |p: &Tet| (p.n.iter()).all(|n| Some(*n) == hub || !t.n.contains(n));
                let free = pick.len() < LANES && pick.iter().all(|p| apart(p));
                if free {
                    pick.push(t);
                }
                !free
            });
            let lane = |f: &dyn Fn(&Tet) -> f64, empty: f32| -> F {
                F::from(std::array::from_fn::<f32, LANES, _>(|l| {
                    pick.get(l).map_or(empty, |t| f(t) as f32)
                }))
            };
            out.push(Batch {
                nodes: std::array::from_fn(|k| {
                    std::array::from_fn(|l| pick.get(l).map_or(spare, |t| t.n[k]))
                }),
                weight: std::array::from_fn(|k| {
                    let split = if hub.is_some() && k == 0 {
                        pick.len()
                    } else {
                        1
                    };
                    lane(&|t| inverse[t.n[k] as usize] * split as f64, 0.)
                }),
                metric: std::array::from_fn(|k| lane(&|t| t.metric[k], 0.)),
                determinant: lane(&|t| t.determinant, 0.),
                soft: lane(&|t| 1. / (t.shear * t.volume), 1.),
                hub: hub.map_or(0, |_| pick.len()),
            });
        }
        Self(out)
    }
    /// One pass over every element, taken once in each order and averaged. A single order leaves
    /// the elements solved last with the last word, and under a hard squeeze friction turns that
    /// bias into a slow crawl. `x` is about any nearby centre; `scratch` is reused memory.
    pub(super) fn solve(&self, x: &mut [V3], centre: &V3, h: f64, scratch: &mut Vec<[f32; 3]>) {
        scratch.clear();
        scratch.extend(x.iter().map(|p| {
            let r = p - centre;
            [r.x as f32, r.y as f32, r.z as f32]
        }));
        scratch.push([0.; 3]);
        scratch.extend_from_within(..);
        let (one, two) = scratch.split_at_mut(x.len() + 1);
        let step = (1. / (h * h)) as f32;
        self.0.iter().for_each(|b| b.solve(one, step));
        self.0.iter().rev().for_each(|b| b.solve(two, step));
        for ((p, a), b) in x.iter_mut().zip(one.iter()).zip(two.iter()) {
            let mean = |k: usize| (f64::from(a[k]) + f64::from(b[k])) / 2.;
            *p = centre + V3::new(mean(0), mean(1), mean(2));
        }
    }
}
impl Batch {
    /// Two constraints per element, |F| for shape and det F for volume, solved together so they
    /// cancel exactly at rest. With D the edge matrix and B its rest inverse, F = D B, so
    /// |F|² = D : D B Bᵀ and det F = det D det B, and both gradients come straight from D.
    #[inline(always)]
    fn solve(&self, x: &mut [[f32; 3]], step: f32) {
        let node = |k: usize| -> F3 {
            let [a, b, c, d] = self.nodes[k].map(|n| x[n as usize]);
            [0, 1, 2].map(|k| F::from([a[k], b[k], c[k], d[k]]))
        };
        let nodes = [node(0), node(1), node(2), node(3)];
        let edge = |k: usize| -> F3 { [0, 1, 2].map(|c| nodes[k][c] - nodes[0][c]) };
        let (a, b, c) = (edge(1), edge(2), edge(3));
        let g = &self.metric;
        let sa = sum(&a, g[0], &b, g[1], &c, g[2]);
        let sb = sum(&a, g[1], &b, g[3], &c, g[4]);
        let sc = sum(&a, g[2], &b, g[4], &c, g[5]);
        let so = minus(&sa, &sb, &sc);
        // The floor keeps an empty lane, or an element crushed to a point, finite.
        let square = (dot(&a, &sa) + dot(&b, &sb) + dot(&c, &sc)).simd_max(all(1e-12));
        let (va, vb, vc) = (cross(&b, &c), cross(&c, &a), cross(&a, &b));
        let vo = minus(&va, &vb, &vc);
        let w = &self.weight;
        let four = |a: F, b: F, c: F, d: F| w[0] * a + w[1] * b + w[2] * c + w[3] * d;
        let ss = four(dot(&so, &so), dot(&sa, &sa), dot(&sb, &sb), dot(&sc, &sc));
        let vv = four(dot(&vo, &vo), dot(&va, &va), dot(&vb, &vb), dot(&vc, &vc));
        let sv = four(dot(&so, &vo), dot(&sa, &va), dot(&sb, &vb), dot(&sc, &vc));
        let lambda = all(LAMBDA as f32);
        let one = all(1.);
        let size = square.simd_sqrt();
        let k = self.determinant;
        let soft = all(step) * self.soft;
        let ss = ss / square + soft;
        // The volume force stiffens as the element is crushed (see `volume_law`). It is taken as
        // its tangent here: a linear constraint of this stiffness that starts from this value.
        let volume = dot(&a, &va) * k;
        let crushed = volume.simd_max(all(CRUSHED as f32)).simd_min(one);
        let gamma = one + one / lambda;
        let room = gamma + gamma - crushed;
        let tangent = lambda * room / (crushed * crushed * crushed);
        let vv = vv * k * k + soft / tangent;
        let sv = sv * k / size;
        let (rs, rv) = (
            -size,
            crushed * (gamma - crushed) / room - (volume - crushed),
        );
        let det = one / (ss * vv - sv * sv);
        let ls = (rs * vv - rv * sv) * det / size;
        let lv = (rv * ss - rs * sv) * det * k;
        for (k, (s, v)) in [(&so, &vo), (&sa, &va), (&sb, &vb), (&sc, &vc)]
            .into_iter()
            .enumerate()
        {
            let (fs, fv) = (ls * w[k], lv * w[k]);
            let moved: [[f32; LANES]; 3] =
                [0, 1, 2].map(|c| (nodes[k][c] + s[c] * fs + v[c] * fv).0.to_array());
            if k == 0 && self.hub > 0 {
                let mean = |c: usize| moved[c][..self.hub].iter().sum::<f32>() / self.hub as f32;
                x[self.nodes[0][0] as usize] = [mean(0), mean(1), mean(2)];
                continue;
            }
            for l in 0..LANES {
                x[self.nodes[k][l] as usize] = [moved[0][l], moved[1][l], moved[2][l]];
            }
        }
    }
}
