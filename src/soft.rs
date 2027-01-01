//! Deformable bodies: the one solver behind the mechanism bench and squashed pieces in a match.
//!
//! A `Body` is a coarse mesh of tetrahedra of a neo-Hookean solid (after Macklin and Müller,
//! "A Constraint-based Formulation of Stable Neo-Hookean Materials", 2021) stepped with extended
//! position-based dynamics (Macklin, Müller and Chentanez, "XPBD", 2016) at a small fixed substep.
//! A finer skin of surface points, each tied to one tetrahedron, does all the touching.
//!
//! One substep, always in this order:
//! 1. `advance`: gravity and damping, then the internal forces. Positions are now predicted.
//! 2. Contacts change velocities only: `press` against a moving surface, or a caller's own loop
//!    over `point`, `speed`, `mobility` and `push`.
//! 3. `settle`: carries what the contacts did into the positions.
//!
//! Internal forces and damping keep linear and angular momentum to rounding, so whatever a body
//! gains came through a contact or gravity. See docs/BENCH_MODEL.md for equations and accuracy.
use crate::bench::SoftPiece;
use crate::model::{PieceShape, Tube};
use anyhow::{ensure, Result};
use rapier3d::na::{Matrix3, Matrix5, UnitQuaternion, Vector3, Vector5};
use std::sync::Arc;

mod elements;
pub mod shape;
use elements::Elements;
use shape::Form;

pub type V3 = Vector3<f64>;
pub type M3 = Matrix3<f64>;
pub type Turn = UnitQuaternion<f64>;

/// Volume stiffness over shear stiffness. 2 acts like a Poisson ratio of 0.375 for small squash:
/// squashing one way bulges the others, and the volume changes by a few percent in normal use.
const LAMBDA: f64 = 2.;
/// Share of its volume below which an element stops stiffening.
const CRUSHED: f64 = 0.1;
/// Stiffest an element may be, as its elastic stiffness against the inertia of its nodes over one
/// substep. Beyond about one the step overshoots and the mesh buzzes, so smaller or stiffer
/// elements are softened to this and the calibration makes up for it elsewhere.
const STIFFEST: f64 = 0.2;
/// Internal damping is slow against a substep, so it is applied this often, in proportion.
const DAMPED: u32 = 4;
/// Squash the declared force is given at.
pub const RATED: f64 = 0.1;

#[derive(Debug, Clone)]
struct Tet {
    n: [u32; 4],
    /// Inverse of the rest edge matrix, its determinant, and its product with its transpose
    /// (xx, xy, xz, yy, yz, zz).
    inverse: M3,
    determinant: f64,
    metric: [f64; 6],
    /// Rest volume, scaled by how much of it the piece fills.
    volume: f64,
    /// Largest shear modulus this element can carry at the substep (see `STIFFEST`), and the one
    /// it has, Pa.
    most: f64,
    shear: f64,
}
/// A surface point: four nodes and their weights.
#[derive(Debug, Clone, Copy)]
pub struct Tie {
    pub n: [u32; 4],
    pub w: [f64; 4],
}
/// Everything about a body that does not change while it moves.
#[derive(Debug)]
pub struct Mesh {
    /// Node positions about the centre of mass, unstrained.
    pub rest: Vec<V3>,
    pub mass: Vec<f64>,
    tets: Vec<Tet>,
    elements: Elements,
    /// Edges as node pairs.
    edges: Vec<[u32; 2]>,
    pub ties: Vec<Tie>,
    /// Per surface point: rest position, outward normal, and its share of the area as a vector
    /// along the normals of the faces around it, so that a point on an edge offers each face its
    /// own part.
    pub skin: Vec<V3>,
    pub normals: Vec<V3>,
    pub area: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
    /// Per surface point: the point across the body from it, and how far that is.
    across: Vec<(u32, f64)>,
    /// Inverse of the mass-weighted rest spread, for the best-fit frame.
    spread: M3,
    pub total: f64,
    /// Centre of mass in the piece's own frame. Everything else here is measured from it.
    pub centre: V3,
    /// Farthest surface point from the centre.
    pub reach: f64,
    /// Smallest thickness of the piece, m.
    pub thickness: f64,
    /// Direction and size the squash force is declared along.
    axis: V3,
    pub size: f64,
    /// Shear modulus, Pa.
    pub shear: f64,
    /// Share of the deformation taken out every substep, for pieces stiffer than the elements can
    /// be. 0 for soft ones.
    firm: f64,
    /// Pair damping along every edge, N s/m.
    damp: f64,
}
/// One deformable piece in motion.
#[derive(Debug, Clone)]
pub struct Body {
    pub mesh: Arc<Mesh>,
    /// Node positions and velocities, world space.
    pub x: Vec<V3>,
    pub v: Vec<V3>,
    /// Velocities before this substep's contacts, for `settle`.
    before: Vec<V3>,
    inverse: Vec<f64>,
    /// Substep the stiffness was calibrated for, s.
    pub h: f64,
    /// Force this body really takes to squash by `RATED`, N. Below the declared force only for a
    /// piece too stiff for its weight at this substep.
    pub held: f64,
    turn: Turn,
    count: u32,
    scratch: Vec<[f32; 3]>,
}
/// The best-fit frame of a body: `x = centre + affine * rest`, with `rotation` its rigid part.
#[derive(Debug, Clone, Copy)]
pub struct Fit {
    pub centre: V3,
    pub rotation: Turn,
    pub affine: M3,
}
/// How coarse a mesh a body is made on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grain {
    Light,
    Normal,
    Fine,
}
/// What a surface point meets, from `press`'s callback.
#[derive(Debug, Clone, Copy)]
pub struct Touch {
    /// Distance outside the unloaded surface, m. Negative inside.
    pub gap: f64,
    /// Out of the surface, toward the body.
    pub normal: V3,
    /// Of the surface at that point, m/s.
    pub velocity: V3,
    pub friction: f64,
    /// Compliant layer: stiffness (Pa per m) and depth (m). None is a rigid surface.
    pub layer: Option<(f64, f64)>,
}
/// What the body did to the surface in one substep.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reaction {
    pub impulse: V3,
    /// About the point given to `press`.
    pub torque: V3,
    pub touches: usize,
}

/// The skin of a piece in its own frame, without building a body.
pub fn outline(shape: Option<&PieceShape>, tube: Option<&Tube>, radius: f32) -> Result<Vec<V3>> {
    Ok(shape::skin(&Form::new(shape, tube, radius)?, false).points)
}
/// Whether this piece is one solid body a mesh can be made for, without building it.
pub fn whole(shape: Option<&PieceShape>, tube: Option<&Tube>, radius: f32) -> Result<()> {
    shape::build(&Form::new(shape, tube, radius)?, false).map(|_| ())
}

impl Mesh {
    /// Rest volume of the cage, m³.
    pub fn volume(&self) -> f64 {
        self.tets.iter().map(|t| t.volume).sum()
    }
}
impl Body {
    /// A body at rest, centred on its centre of mass, calibrated so that squashing it by 10 % of
    /// its smallest size between flat plates takes `soft.squash` newtons at this substep.
    pub fn new(
        shape: Option<&PieceShape>,
        tube: Option<&Tube>,
        radius: f32,
        mass: f32,
        soft: &SoftPiece,
        h: f64,
    ) -> Result<Self> {
        Self::made(shape, tube, radius, mass, soft, h, Grain::Normal)
    }
    /// The same piece on a mesh with about a quarter of the nodes, for matches.
    pub fn light(
        shape: Option<&PieceShape>,
        tube: Option<&Tube>,
        radius: f32,
        mass: f32,
        soft: &SoftPiece,
        h: f64,
    ) -> Result<Self> {
        Self::made(shape, tube, radius, mass, soft, h, Grain::Light)
    }
    /// A ball or box with every element cut in eight, to see how much a result owes to the mesh. It
    /// needs a shorter substep and is far too slow for anything but that.
    pub fn fine(
        shape: Option<&PieceShape>,
        radius: f32,
        mass: f32,
        soft: &SoftPiece,
        h: f64,
    ) -> Result<Self> {
        Self::made(shape, None, radius, mass, soft, h, Grain::Fine)
    }
    fn made(
        shape: Option<&PieceShape>,
        tube: Option<&Tube>,
        radius: f32,
        mass: f32,
        soft: &SoftPiece,
        h: f64,
        grain: Grain,
    ) -> Result<Self> {
        ensure!(
            radius.is_finite() && radius > 0. && mass.is_finite() && mass > 0.,
            "E_SOFT a piece needs a positive size and mass"
        );
        ensure!(
            soft.squash.is_finite() && soft.squash > 0. && (0.0..=1.).contains(&soft.damping),
            "E_SOFT a piece needs a positive squash force and damping from 0 to 1"
        );
        let form = Form::new(shape, tube, radius)?;
        let mut body = Self::build(&form, mass.into(), h, grain)?;
        body.calibrate(soft.squash.into())?;
        body.damping(soft.damping.into());
        Ok(body)
    }
    fn build(form: &Form, total: f64, h: f64, grain: Grain) -> Result<Self> {
        let (mut cage, surface, solid) = shape::build(form, grain == Grain::Light)?;
        if grain == Grain::Fine {
            cage = shape::finer(form, &cage)?;
        }
        let mut rest: Vec<V3> = cage.nodes.iter().map(|p| p - solid.centre).collect();
        let skin: Vec<V3> = surface.points.iter().map(|p| p - solid.centre).collect();
        let mut tets = vec![];
        let mut mass = vec![0.; rest.len()];
        for (t, fill) in cage.tets.iter().zip(&cage.fill) {
            let mut n = *t;
            let edges = |n: [usize; 4]| {
                M3::from_columns(&[
                    rest[n[1]] - rest[n[0]],
                    rest[n[2]] - rest[n[0]],
                    rest[n[3]] - rest[n[0]],
                ])
            };
            if edges(n).determinant() < 0. {
                n.swap(2, 3);
            }
            let e = edges(n);
            let volume = e.determinant() / 6. * fill;
            let inverse = e
                .try_inverse()
                .ok_or_else(|| anyhow::anyhow!("E_SOFT the piece is too thin to deform"))?;
            n.iter().for_each(|i| mass[*i] += volume / 4.);
            tets.push(Tet {
                n: n.map(|i| i as u32),
                inverse,
                determinant: inverse.determinant(),
                metric: {
                    let g = inverse * inverse.transpose();
                    [g.m11, g.m12, g.m13, g.m22, g.m23, g.m33]
                },
                volume,
                most: 0.,
                shear: 0.,
            });
        }
        balance(&mut mass, &mut rest, total, solid.second / solid.volume);
        for t in &mut tets {
            let turned = t.inverse.transpose() / 3f64.sqrt();
            let mut give = (turned.column(0) + turned.column(1) + turned.column(2)).norm_squared()
                / mass[t.n[0] as usize];
            for k in 0..3 {
                give += turned.column(k).norm_squared() / mass[t.n[k + 1] as usize];
            }
            t.most = STIFFEST / (give * h * h * t.volume);
        }
        let mut edges: Vec<[u32; 2]> = tets
            .iter()
            .flat_map(|t| {
                [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]
                    .map(|(a, b)| [t.n[a].min(t.n[b]), t.n[a].max(t.n[b])])
            })
            .collect();
        edges.sort_unstable();
        edges.dedup();
        let ties = skin
            .iter()
            .map(|p| {
                tets.iter()
                    .filter_map(|t| {
                        let w = shape::barycentric(t.n.map(|i| rest[i as usize]), *p)?;
                        // The tetrahedron that holds the point, or needs the least stretching
                        // to reach it.
                        Some((w.iter().copied().fold(f64::INFINITY, f64::min), t.n, w))
                    })
                    .fold(None, |best: Option<(f64, _, _)>, next| match best {
                        Some(b) if b.0 >= next.0 - 1e-12 => Some(b),
                        _ => Some(next),
                    })
                    .map(|(_, n, w)| Tie { n, w })
                    .unwrap()
            })
            .collect();
        let mut area = vec![V3::zeros(); skin.len()];
        for t in &surface.triangles {
            let [a, b, c] = t.map(|i| skin[i as usize]);
            let third = (b - a).cross(&(c - a)) / 6.;
            t.iter().for_each(|i| area[*i as usize] += third);
        }
        let mut spread = M3::zeros();
        for (m, r) in mass.iter().zip(&rest) {
            spread += *m * r * r.transpose();
        }
        let extent = |axis: &V3| {
            let along = skin.iter().map(|p| p.dot(axis));
            along.clone().fold(f64::NEG_INFINITY, f64::max) - along.fold(f64::INFINITY, f64::min)
        };
        let bounds = V3::new(extent(&V3::x()), extent(&V3::y()), extent(&V3::z()));
        let axis = form.squash_axis(&bounds);
        let size = extent(&axis);
        let mesh = Mesh {
            spread: spread
                .try_inverse()
                .ok_or_else(|| anyhow::anyhow!("E_SOFT the piece is too thin to deform"))?,
            total,
            centre: solid.centre,
            reach: skin.iter().map(|p| p.norm()).fold(0., f64::max),
            thickness: match form {
                Form::Tube { radius, bore, .. } => bounds.min().min(radius - bore),
                _ => bounds.min(),
            },
            size,
            axis,
            shear: 1.,
            firm: 0.,
            damp: 0.,
            elements: Elements::default(),
            tets,
            edges,
            ties,
            across: across(&skin, &surface.normals, size),
            skin,
            normals: surface.normals,
            area,
            triangles: surface.triangles,
            rest,
            mass,
        };
        Ok(Self {
            x: mesh.rest.clone(),
            v: vec![V3::zeros(); mesh.rest.len()],
            before: vec![V3::zeros(); mesh.rest.len()],
            inverse: mesh.mass.iter().map(|m| 1. / m).collect(),
            mesh: Arc::new(mesh),
            h,
            held: 0.,
            turn: Turn::identity(),
            count: 0,
            scratch: vec![],
        })
    }
    /// Finds the shear modulus that gives the declared plate force, by running the plate test. A
    /// piece stiffer than its elements can be at this substep (hard plastic) is also drawn toward
    /// its rigid shape every substep, by a share found the same way. The very stiffest stay below
    /// the declared force; `held` says where they ended up.
    fn calibrate(&mut self, force: f64) -> Result<()> {
        let mut limits: Vec<f64> = self.mesh.tets.iter().map(|t| t.most).collect();
        limits.sort_by(f64::total_cmp);
        let most = limits[limits.len() / 2];
        let test = |body: &mut Self, shear: f64, firm: f64| {
            let mut mesh = body.take();
            mesh.shear = shear;
            mesh.firm = firm;
            mesh.tets
                .iter_mut()
                .for_each(|t| t.shear = shear.min(t.most));
            mesh.elements = Elements::new(&mesh.tets, &body.inverse);
            body.mesh = Arc::new(mesh);
            body.held = body.plates(RATED);
            ensure!(
                body.held.is_finite() && body.held > 0.,
                "E_SOFT the piece could not be squashed"
            );
            Ok((body.held / force - 1.).abs() < 0.01)
        };
        // Force grows in proportion to the modulus until elements reach their limit.
        let mut shear = (force / (RATED * self.mesh.size * self.mesh.size)).min(most);
        for _ in 0..10 {
            if test(self, shear, 0.)? {
                return Ok(());
            }
            if shear == most && self.held < force {
                break;
            }
            shear = (shear * (force / self.held).powf(1.1)).min(most);
        }
        // Force grows as share / (1 - share), so the search halves in that measure.
        let (mut low, mut high) = (1e-3, 1e3);
        for _ in 0..12 {
            if self.held < force && low >= 0.9e3 {
                break;
            }
            let ratio = f64::sqrt(low * high);
            if test(self, shear, ratio / (1. + ratio))? {
                break;
            }
            if self.held < force {
                low = ratio;
            } else {
                high = ratio;
            }
        }
        Ok(())
    }
    fn take(&self) -> Mesh {
        let m = &self.mesh;
        Mesh {
            rest: m.rest.clone(),
            mass: m.mass.clone(),
            tets: m.tets.clone(),
            elements: m.elements.clone(),
            edges: m.edges.clone(),
            ties: m.ties.clone(),
            skin: m.skin.clone(),
            normals: m.normals.clone(),
            area: m.area.clone(),
            triangles: m.triangles.clone(),
            across: m.across.clone(),
            ..**m
        }
    }
    /// Edge damping that gives the main squash mode this fraction of critical damping. The
    /// implicit step already damps it by half the substep times its frequency, so only the rest is
    /// added, and a piece can never ring more than that.
    fn damping(&mut self, ratio: f64) {
        let m = &self.mesh;
        let along = m.axis;
        let field = |p: &V3| p * 0.5 - along * along.dot(p) * 1.5;
        let modal: f64 = m
            .mass
            .iter()
            .zip(&m.rest)
            .map(|(m, p)| m * field(p).norm_squared())
            .sum();
        let stiffness: f64 = m.tets.iter().map(|t| t.shear * t.volume).sum();
        let frequency = (3. * stiffness / modal).sqrt();
        let ratio = (ratio - frequency * self.h / 2.).max(0.);
        let through: f64 = m
            .edges
            .iter()
            .map(|[a, b]| {
                let d = m.rest[*b as usize] - m.rest[*a as usize];
                field(&d).dot(&d.normalize()).powi(2)
            })
            .sum();
        let damp = 2. * ratio * frequency * modal / through;
        let mut mesh = self.take();
        mesh.damp = damp;
        self.mesh = Arc::new(mesh);
    }
    /// Force to hold a copy of this body between two frictionless flat plates, squashed by
    /// `strain` of its size, N.
    pub fn plates(&self, strain: f64) -> f64 {
        self.plates_along(&self.mesh.axis, strain)
    }
    /// The same squashed along any direction of the piece's own frame.
    pub fn plates_along(&self, axis: &V3, strain: f64) -> f64 {
        let m = &self.mesh;
        let mut b = self.clone();
        b.x.copy_from_slice(&m.rest);
        b.v.iter_mut().for_each(|v| *v = V3::zeros());
        let along = m.skin.iter().map(|p| p.dot(axis));
        let low = along.clone().fold(f64::INFINITY, f64::min);
        let size = along.fold(f64::NEG_INFINITY, f64::max) - low;
        // Close, then hold until the average force stops changing.
        const CLOSE: usize = 60;
        const BLOCK: usize = 40;
        let mut last = f64::INFINITY;
        for block in 0..30 {
            let mut sum = 0.;
            for k in 0..BLOCK {
                let part = ((block * BLOCK + k + 1) as f64 / CLOSE as f64).min(1.);
                let travel = strain * size * part / 2.;
                b.advance(&V3::zeros());
                for (sign, level) in [(1., low + travel), (-1., low + size - travel)] {
                    let r = b.press(&V3::zeros(), |p, _| {
                        Some(Touch {
                            gap: sign * (p.dot(axis) - level),
                            normal: *axis * sign,
                            velocity: V3::zeros(),
                            friction: 0.,
                            layer: None,
                        })
                    });
                    sum += r.impulse.norm();
                }
                b.settle();
                b.calm(0.05);
            }
            let force = sum / (2. * BLOCK as f64 * self.h);
            if block > 2 && (force / last - 1.).abs() < 0.001 {
                return force;
            }
            last = force;
        }
        last
    }
    /// Takes away the rigid motion and this much of the rest, for settling a test.
    fn calm(&mut self, share: f64) {
        let (centre, linear, angular) = self.motion();
        for (x, v) in self.x.iter().zip(&mut self.v) {
            *v = (*v - linear - angular.cross(&(x - centre))) * (1. - share);
        }
    }

    /// Gravity, damping and internal forces for one substep. Contacts follow, then `settle`.
    pub fn advance(&mut self, gravity: &V3) {
        let h = self.h;
        let mesh = self.mesh.clone();
        for v in &mut self.v {
            *v += gravity * h;
        }
        self.count = self.count.wrapping_add(1);
        if mesh.damp > 0. && self.count.is_multiple_of(DAMPED) {
            for [a, b] in &mesh.edges {
                let (a, b) = (*a as usize, *b as usize);
                let along = self.x[b] - self.x[a];
                let length = along.norm_squared();
                if length > 1e-12 {
                    let w = self.inverse[a] + self.inverse[b];
                    // Implicit, so it can only slow the pair down.
                    let c = h * mesh.damp * f64::from(DAMPED);
                    let j = (self.v[b] - self.v[a]).dot(&along) * c / (1. + c * w) / length;
                    self.v[a] += along * (j * self.inverse[a]);
                    self.v[b] -= along * (j * self.inverse[b]);
                }
            }
        }
        let (centre, linear, spin) = self.momentum();
        self.before.copy_from_slice(&self.x);
        for (x, v) in self.x.iter_mut().zip(&self.v) {
            *x += v * h;
        }
        mesh.elements
            .solve(&mut self.x, &centre, h, &mut self.scratch);
        let fit = self.fit();
        if mesh.firm > 0. {
            for (x, r) in self.x.iter_mut().zip(&mesh.rest) {
                *x += (fit.centre + fit.rotation * r - *x) * mesh.firm;
            }
        }
        for ((x, v), old) in self.x.iter().zip(&mut self.v).zip(&self.before) {
            *v = (x - old) / h;
        }
        // The position solve bleeds angular momentum in proportion to spin times substep. Internal
        // forces cannot change it, so it is given back as a rigid turn, and single-precision
        // rounding of the rest with it.
        let (now, kept, left) = self.momentum();
        let lost = spin - left;
        let drift = centre + linear * (h / mesh.total) - now;
        let slip = (linear - kept) / mesh.total;
        if let Some(extra) = self
            .inertia(&now)
            .try_inverse()
            .map(|i| i * lost)
            .filter(|w| w.iter().all(|v| v.is_finite()))
        {
            for (x, v) in self.x.iter_mut().zip(&mut self.v) {
                let add = extra.cross(&(*x - now));
                *v += add + slip;
                *x += add * h + drift;
            }
            // Turning the positions as well changes it once more, by a little that adds up when a
            // firm piece loses much every step.
            if mesh.firm > 0. {
                let (now, _, left) = self.momentum();
                let extra = self.inertia(&now).try_inverse().map(|i| i * (spin - left));
                for (x, v) in self.x.iter().zip(&mut self.v) {
                    *v += extra.map_or(V3::zeros(), |w| w.cross(&(x - now)));
                }
            }
        }
        self.before.copy_from_slice(&self.v);
    }
    /// Carries the velocity changes made by contacts into the positions.
    pub fn settle(&mut self) {
        let h = self.h;
        for ((x, v), old) in self.x.iter_mut().zip(&self.v).zip(&self.before) {
            *x += (v - old) * h;
        }
    }

    /// A surface point's position.
    #[inline]
    pub fn point(&self, i: usize) -> V3 {
        blend(&self.x, &self.mesh.ties[i])
    }
    #[inline]
    pub fn speed(&self, i: usize) -> V3 {
        blend(&self.v, &self.mesh.ties[i])
    }
    /// Area this point offers to a surface with this normal, m². A little is kept at any angle, so
    /// a glancing contact still has something to push on.
    #[inline]
    pub fn facing(&self, i: usize, normal: &V3) -> f64 {
        let area = self.mesh.area[i];
        (-(self.turn * area).dot(normal)).max(0.05 * area.norm())
    }
    /// Velocity the contacts of this substep have given a surface point so far.
    #[inline]
    pub fn moved(&self, i: usize) -> V3 {
        let t = &self.mesh.ties[i];
        blend(&self.v, t) - blend(&self.before, t)
    }
    /// Velocity a unit impulse at this point gives that same point, 1/kg.
    #[inline]
    pub fn mobility(&self, i: usize) -> f64 {
        let t = &self.mesh.ties[i];
        (0..4)
            .map(|k| t.w[k] * t.w[k] * self.inverse[t.n[k] as usize])
            .sum()
    }
    /// The same for a point held by several surface points with these weights.
    pub fn mobility_of(&self, points: &[(u32, f64); 3]) -> f64 {
        let mut shares: [(u32, f64); 12] = [(u32::MAX, 0.); 12];
        for (i, share) in points {
            let t = &self.mesh.ties[*i as usize];
            for k in 0..4 {
                let slot = shares
                    .iter_mut()
                    .find(|s| s.0 == t.n[k] || s.0 == u32::MAX)
                    .unwrap();
                slot.0 = t.n[k];
                slot.1 += share * t.w[k];
            }
        }
        shares
            .iter()
            .take_while(|s| s.0 != u32::MAX)
            .map(|(n, w)| w * w * self.inverse[*n as usize])
            .sum()
    }
    #[inline]
    pub fn push(&mut self, i: usize, impulse: &V3) {
        let t = self.mesh.ties[i];
        for k in 0..4 {
            let n = t.n[k] as usize;
            self.v[n] += impulse * (t.w[k] * self.inverse[n]);
        }
    }

    /// The middle of the material behind a surface point: halfway to the point across from it.
    pub fn inside(&self, i: usize) -> V3 {
        (self.point(i) + self.point(self.mesh.across[i].0 as usize)) / 2.
    }
    /// Stops the two ends of every line through the body from closing past this share of its rest
    /// length, between `advance` and `settle`. The pushes are equal and opposite along the line.
    pub fn keep_open(&mut self, share: f64) {
        let mesh = self.mesh.clone();
        for (i, (j, d)) in mesh.across.iter().enumerate() {
            let j = *j as usize;
            let apart = self.point(j) - self.point(i);
            let long = apart.norm();
            // Each line is worked out from where this substep has taken it so far.
            let line = apart / long.max(1e-12);
            let left = long + self.h * (self.moved(j) - self.moved(i)).dot(&line) - share * d;
            if left < 0. {
                let closing = (self.speed(i) - self.speed(j)).dot(&line).max(0.);
                let j1 = line * (closing / (self.mobility(i) + self.mobility(j)));
                self.push(i, &-j1);
                self.push(j, &j1);
            }
        }
    }

    /// Contact with one moving surface for this substep, between `advance` and `settle`. `meet` is
    /// given a surface point and its outward normal and says what is there. The surface is not
    /// moved: apply the returned impulse and torque (about `about`) to whatever carries it.
    pub fn press(
        &mut self,
        about: &V3,
        mut meet: impl FnMut(&V3, &V3) -> Option<Touch>,
    ) -> Reaction {
        let h = self.h;
        let turn = self.turn;
        let mesh = self.mesh.clone();
        let mut rows = vec![];
        for (i, rest) in mesh.normals.iter().enumerate() {
            let p = self.point(i);
            if let Some(t) = meet(&p, &(turn * rest)) {
                // Anything this far off cannot be reached within the substep.
                let speed = self.speed(i) - t.velocity;
                if t.gap < h * speed.norm() * 2. + 1e-4 {
                    rows.push((i, p, t, returned(speed.dot(&t.normal)), 0., V3::zeros()));
                }
            }
        }
        for pass in 0..PASSES {
            for k in 0..rows.len() {
                let k = if (pass % 2 == 0) == self.count.is_multiple_of(2) {
                    rows.len() - 1 - k
                } else {
                    k
                };
                let (i, _, t, kept, normal, slip) = &mut rows[k];
                let w = self.mobility(*i);
                let gap = t.gap + h * self.moved(*i).dot(&t.normal) - h * w * *normal;
                let layer = t
                    .layer
                    .map(|(k, d)| (k * self.facing(*i, &t.normal) * *kept, d));
                let next = push_out(gap, w, h, layer);
                self.push(*i, &(t.normal * (next - *normal)));
                *normal = next;
                let sliding = self.speed(*i) - t.velocity;
                let sliding = sliding - t.normal * sliding.dot(&t.normal);
                let want = cap(*slip - sliding / w, t.friction * next);
                self.push(*i, &(want - *slip));
                *slip = want;
            }
        }
        let mut out = Reaction::default();
        for (_, p, t, _, normal, slip) in &rows {
            if *normal > 0. {
                let on = -(t.normal * *normal + slip);
                out.impulse += on;
                out.torque += (p - about).cross(&on);
                out.touches += 1;
            }
        }
        out
    }

    /// Centre of mass, momentum and angular momentum about the centre.
    pub fn momentum(&self) -> (V3, V3, V3) {
        let m = &self.mesh.mass;
        let (mut centre, mut linear) = (V3::zeros(), V3::zeros());
        for ((x, v), m) in self.x.iter().zip(&self.v).zip(m) {
            centre += x * *m;
            linear += v * *m;
        }
        centre /= self.mesh.total;
        let mut spin = V3::zeros();
        for ((x, v), m) in self.x.iter().zip(&self.v).zip(m) {
            spin += (x - centre).cross(v) * *m;
        }
        (centre, linear, spin)
    }
    /// Inertia about `centre` as it is now.
    pub fn inertia(&self, centre: &V3) -> M3 {
        let mut out = M3::zeros();
        for (x, m) in self.x.iter().zip(&self.mesh.mass) {
            let r = x - centre;
            out += (M3::identity() * r.norm_squared() - r * r.transpose()) * *m;
        }
        out
    }
    /// Centre, velocity and spin (rad/s) of the rigid body with the same momentum.
    pub fn motion(&self) -> (V3, V3, V3) {
        let (centre, linear, spin) = self.momentum();
        let turning = self
            .inertia(&centre)
            .try_inverse()
            .map_or(V3::zeros(), |i| i * spin);
        (centre, linear / self.mesh.total, turning)
    }
    pub fn kinetic(&self) -> f64 {
        self.v
            .iter()
            .zip(&self.mesh.mass)
            .map(|(v, m)| v.norm_squared() * m / 2.)
            .sum()
    }
    /// Energy the material law gives for this shape, J, zero at rest. A figure to look at, not one to
    /// decide by: a substep lets a light, stiff element give more than the law says, and the
    /// calibration makes up for it with a stiffer law, so this reads more than the work that was
    /// done. On the bench's mesh that is up to a quarter more at 20 % squash and up to three
    /// quarters at half; on the light mesh of a match it can be many times the work.
    /// Use `strain` to ask whether a body is deformed.
    pub fn elastic(&self) -> f64 {
        self.mesh
            .tets
            .iter()
            .map(|t| {
                let f = gradient(t, &self.x);
                let shape = (f.norm_squared() - 3.) / 2.;
                t.shear * t.volume * (shape + LAMBDA * volume_law(f.determinant()))
            })
            .sum()
    }
    /// The best-fit frame. Keeps the rotation for the next call and for contact normals.
    pub fn fit(&mut self) -> Fit {
        let m = &self.mesh;
        let mut centre = V3::zeros();
        for (x, m) in self.x.iter().zip(&m.mass) {
            centre += x * *m;
        }
        centre /= m.total;
        let mut a = M3::zeros();
        for ((x, r), m) in self.x.iter().zip(&m.rest).zip(&m.mass) {
            a += (x - centre) * r.transpose() * *m;
        }
        let affine = a * m.spread;
        // Müller et al., "A Robust Method to Extract the Rotational Part of Deformations", 2016,
        // started from the last answer.
        let mut q = self.turn;
        for _ in 0..12 {
            let r = q.to_rotation_matrix();
            let (mut turn, mut size) = (V3::zeros(), 1e-9);
            for k in 0..3 {
                turn += r.matrix().column(k).cross(&affine.column(k));
                size += r.matrix().column(k).dot(&affine.column(k)).abs();
            }
            let turn = turn / size;
            q = Turn::from_scaled_axis(turn) * q;
            if turn.norm_squared() < 1e-14 {
                break;
            }
        }
        self.turn = Turn::new_normalize(q.into_inner());
        Fit {
            centre,
            rotation: self.turn,
            affine,
        }
    }
    /// The rotation found by the last `fit` or `place`.
    pub fn turn(&self) -> &Turn {
        &self.turn
    }
    /// How strained the material is: the root mean square over the volume of the size of its strain
    /// tensor. Only the shape counts, not how stiff it is, and a ring that sags a little hardly
    /// shows.
    pub fn strain(&self) -> f64 {
        let (mut sum, mut all) = (0., 0.);
        for t in &self.mesh.tets {
            let f = gradient(t, &self.x);
            let strain = (f.transpose() * f - M3::identity()) / 2.;
            sum += t.volume * strain.norm_squared();
            all += t.volume;
        }
        (sum / all).sqrt()
    }
    /// Largest squash of any line through the body, as a fraction of its rest length.
    pub fn squash(&self) -> f64 {
        let points: Vec<V3> = (0..self.mesh.ties.len()).map(|i| self.point(i)).collect();
        self.mesh
            .across
            .iter()
            .enumerate()
            .map(|(i, (j, d))| 1. - (points[i] - points[*j as usize]).norm() / d)
            .fold(0., f64::max)
    }
    /// Puts the body somewhere, unstrained, moving as a rigid body.
    pub fn place(&mut self, centre: V3, turn: Turn, velocity: V3, spin: V3) {
        for ((x, v), r) in self.x.iter_mut().zip(&mut self.v).zip(&self.mesh.rest) {
            let r = turn * r;
            *x = centre + r;
            *v = velocity + spin.cross(&r);
        }
        self.before.copy_from_slice(&self.v);
        self.turn = turn;
    }
    /// True when it is so little deformed, and moving so nearly as a rigid body, that a caller may
    /// swap it for one.
    pub fn relaxed(&self) -> bool {
        let (centre, linear, spin) = self.motion();
        let m = &self.mesh;
        let still = self
            .x
            .iter()
            .zip(&self.v)
            .zip(&m.mass)
            .map(|((x, v), m)| (v - linear - spin.cross(&(x - centre))).norm_squared() * m / 2.)
            .sum::<f64>();
        // Energy that would move the whole surface by a thousandth of the size.
        let little = m.shear * m.size.powi(3) * 1e-6;
        still < little && self.strain() < 1e-3
    }
    /// One substep of free flight as a rigid body, keeping whatever tiny deformation it has.
    /// Exact for a ball; for other shapes the spin axis is held within the substep.
    pub fn coast(&mut self, gravity: &V3) {
        let h = self.h;
        let (centre, linear, spin) = self.motion();
        let turn = Turn::from_scaled_axis(spin * h);
        let velocity = linear + gravity * h;
        for (x, v) in self.x.iter_mut().zip(&mut self.v) {
            let r = turn * (*x - centre);
            *x = centre + velocity * h + r;
            *v = velocity + spin.cross(&r);
        }
        self.turn = turn * self.turn;
        self.before.copy_from_slice(&self.v);
    }
}
/// Contact passes per substep.
pub const PASSES: usize = 3;

/// Normal impulse that keeps a point out of a surface. `gap` is the predicted distance outside it
/// without this contact, `w` the inverse mass, `layer` a compliant layer (N/m for this point, and
/// its depth) in front of a rigid core.
#[inline]
pub fn push_out(gap: f64, w: f64, h: f64, layer: Option<(f64, f64)>) -> f64 {
    let Some((stiffness, depth)) = layer else {
        return (-gap / (h * w)).max(0.);
    };
    let spring = (-gap * stiffness * h / (1. + h * h * stiffness * w)).max(0.);
    if gap + h * w * spring < -depth {
        (-depth - gap) / (h * w)
    } else {
        spring
    }
}
/// Share of its squash force a compliant layer gives back while the surfaces part at this speed,
/// m/s. `LOSS` is the energy lost per squeeze; coming on over the first `EASE` m/s, it also settles
/// anything resting on a tread.
#[inline]
pub fn returned(parting: f64) -> f64 {
    1. - LOSS * (parting / EASE).clamp(0., 1.)
}
/// An estimate for wheel elastomers, which give back 70 to 85 % of the energy put into them.
pub const LOSS: f64 = 0.25;
const EASE: f64 = 0.05;
/// Shortens a friction impulse to its Coulomb limit.
#[inline]
pub fn cap(j: V3, limit: f64) -> V3 {
    let size = j.norm_squared();
    if size > limit * limit {
        j * (limit / size.sqrt())
    } else {
        j
    }
}
#[inline]
fn blend(of: &[V3], t: &Tie) -> V3 {
    of[t.n[0] as usize] * t.w[0]
        + of[t.n[1] as usize] * t.w[1]
        + of[t.n[2] as usize] * t.w[2]
        + of[t.n[3] as usize] * t.w[3]
}
/// Stored energy of an element squeezed to `j` of its volume, per unit of volume stiffness and
/// zero at 1: ln j + g / j with g = 1 + 1 / `LAMBDA`, so the pressure climbs without limit as foam
/// or a filled ball is crushed flat, and nothing turns inside out. Past either end of the range
/// it carries on as a parabola.
fn volume_law(j: f64) -> f64 {
    let g = 1. + 1. / LAMBDA;
    let k = j.clamp(CRUSHED, 1.);
    let slope = (k - g) / (k * k);
    let bend = (2. * g - k) / (k * k * k);
    k.ln() + g / k - g + slope * (j - k) + bend * (j - k) * (j - k) / 2.
}
#[inline]
fn gradient(t: &Tet, x: &[V3]) -> M3 {
    let o = x[t.n[0] as usize];
    M3::from_columns(&[
        x[t.n[1] as usize] - o,
        x[t.n[2] as usize] - o,
        x[t.n[3] as usize] - o,
    ]) * t.inverse
}
/// Adjusts node masses so the total, the centre of mass and the spin inertia match the true solid
/// (`second` is its mean squared distance from the centre). A mesh this coarse is otherwise off by
/// ten percent or more.
fn balance(mass: &mut [f64], rest: &mut [V3], total: f64, second: f64) {
    // A feather of a node would limit how stiff its elements can be.
    let sum: f64 = mass.iter().sum();
    let least = 0.25 * sum / mass.len() as f64;
    let sum: f64 = mass
        .iter_mut()
        .map(|m| {
            *m = m.max(least);
            *m
        })
        .sum();
    mass.iter_mut().for_each(|m| *m *= total / sum);
    let basis = |r: &V3| Vector5::new(1., r.x, r.y, r.z, r.norm_squared());
    let mut a = Matrix5::zeros();
    for (m, r) in mass.iter().zip(rest.iter()) {
        let b = basis(r);
        a += b * b.transpose() * *m;
    }
    let want = Vector5::new(total, 0., 0., 0., total * second);
    if let Some(k) = a.try_inverse().map(|i| i * want) {
        // Never below a fifth of its own share.
        for (m, r) in mass.iter_mut().zip(rest.iter()) {
            *m *= basis(r).dot(&k).max(0.2);
        }
    }
    let sum: f64 = mass.iter().sum();
    mass.iter_mut().for_each(|m| *m *= total / sum);
}
/// For each surface point, the one on the far side of the body straight behind it.
fn across(skin: &[V3], normals: &[V3], size: f64) -> Vec<(u32, f64)> {
    skin.iter()
        .zip(normals)
        .map(|(p, n)| {
            let (mut j, _) = skin
                .iter()
                .enumerate()
                .map(|(j, q)| {
                    let d = p - q;
                    let depth = d.dot(n);
                    // Deep and straight behind beats merely far.
                    (j, depth - 3. * (d - n * depth).norm())
                })
                .fold((0, f64::NEG_INFINITY), |a, b| if b.1 > a.1 { b } else { a });
            // At a rim there may be nothing straight behind; the farthest point then stands in.
            if (p - skin[j]).norm() < size / 2. {
                j = (0..skin.len())
                    .max_by(|a, b| (p - skin[*a]).norm().total_cmp(&(p - skin[*b]).norm()))
                    .unwrap();
            }
            (j as u32, (p - skin[j]).norm())
        })
        .collect()
}
