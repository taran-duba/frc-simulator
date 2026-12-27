//! Anything that turns and grips: a roller, or a belt around two pulleys. The compliant tread is
//! an elastic foundation: each bit of surface pushes back in proportion to how far it is squashed,
//! on its own, down to the hub, and gives back a little less than it took. The dents kept here
//! travel round with it and fade; they are what is drawn and reported.
use super::V2;
use crate::bench::{Belt, Roller, Tread};
use std::f64::consts::TAU;

/// Dents around the rim, and slices across the width.
pub const CELLS: usize = 64;
pub const SLICES: usize = 8;
/// Time for an unloaded dent to fade to 37 %, s. An estimate: rubber and urethane springs back in
/// a few milliseconds.
pub const RECOVERY: f64 = 0.004;
/// Where a point is against a ring.
pub struct Near {
    /// Distance outside the unsquashed surface, m, and the direction out of it.
    pub gap: f64,
    pub out: V2,
    /// From the axis the surface turns about to the point.
    pub arm: V2,
    /// Distance along the surface, in the frame that turns with it, m.
    pub along: f64,
    /// On the straight run of a belt, not round a pulley.
    pub straight: bool,
}
pub struct Ring {
    /// Pulley centres with every pivot at its starting angle. Both the same for a roller.
    pub from: V2,
    pub to: V2,
    pub radius: f64,
    /// Covered part of the width.
    pub span: [f64; 2],
    pub friction: f64,
    /// Stiffness (Pa per m) and depth of the tread. None: a bare hard surface.
    pub layer: Option<(f64, f64)>,
    /// Which shaft turns it, and its turns per turn of that shaft.
    pub shaft: usize,
    pub gear: f64,
    pub pivot: Option<usize>,
    /// Turned so far, rad (belts: pulley turn).
    pub angle: f64,
    dents: Vec<f64>,
    dented: bool,
    slice: f64,
    pub touched: bool,
    /// Worst seen while touching a piece.
    pub amps: f64,
    pub slowest: f64,
    pub deepest: f64,
}
fn v2([x, z]: [f32; 2]) -> V2 {
    V2::new(x.into(), z.into())
}
impl Ring {
    pub fn roller(r: &Roller, width: f64, pivot: Option<usize>) -> Self {
        let span = r.span.map_or([-width / 2., width / 2.], |[a, b]| {
            [f64::from(a), f64::from(b)]
        });
        Self::new(v2(r.center), v2(r.center), r.radius, &r.tread, span, pivot)
    }
    pub fn belt(b: &Belt, width: f64, pivot: Option<usize>) -> Self {
        let span = [-width / 2., width / 2.];
        Self::new(v2(b.from), v2(b.to), b.radius, &b.tread, span, pivot)
    }
    fn new(from: V2, to: V2, radius: f32, t: &Tread, span: [f64; 2], pivot: Option<usize>) -> Self {
        Self {
            from,
            to,
            radius: radius.into(),
            span,
            friction: t.friction.into(),
            layer: (t.depth > 0.).then_some((t.stiffness.into(), t.depth.into())),
            shaft: 0,
            gear: 1.,
            pivot,
            angle: 0.,
            dents: vec![0.; CELLS * SLICES],
            dented: false,
            slice: (span[1] - span[0]) / SLICES as f64,
            touched: false,
            amps: 0.,
            slowest: 1.,
            deepest: 0.,
        }
    }
    /// Distance around the surface, m.
    pub fn perimeter(&self) -> f64 {
        TAU * self.radius + 2. * (self.to - self.from).norm()
    }
    /// `from` and `to` as they stand now.
    #[inline]
    pub fn near(&self, p: V2, from: V2, to: V2) -> Near {
        let axis = to - from;
        let length = axis.norm();
        if length < 1e-9 {
            let arm = p - from;
            let (out, distance) = direction(arm);
            let turn = arm.y.atan2(arm.x) - self.angle;
            return Near {
                gap: distance - self.radius,
                out,
                arm: out * self.radius,
                along: turn.rem_euclid(TAU) * self.radius,
                straight: false,
            };
        }
        let u = axis / length;
        let t = (p - from).dot(&u);
        let left = V2::new(-u.y, u.x);
        let foot = from + u * t.clamp(0., length);
        let arm = p - foot;
        let (out, distance) = direction(arm);
        // Around the belt counter-clockwise from the right side of `from`: the right run forward,
        // the far pulley, the left run back, the near pulley.
        let quarter = TAU / 4. * self.radius;
        let round = |a: V2| (a.dot(&left)).atan2(a.dot(&u)) * self.radius;
        let place = if t <= 0. {
            2. * length + 2. * quarter + (round(-arm) + quarter)
        } else if t >= length {
            length + round(arm) + quarter
        } else if arm.dot(&left) < 0. {
            t
        } else {
            2. * length + 2. * quarter - t
        };
        Near {
            gap: distance - self.radius,
            out,
            arm: out * self.radius,
            along: (place - self.angle * self.radius).rem_euclid(self.perimeter()),
            straight: t > 0. && t < length,
        }
    }
    fn cell(&self, along: f64) -> usize {
        ((along / self.perimeter() * CELLS as f64) as usize).min(CELLS - 1)
    }
    fn across(&self, y: f64) -> usize {
        (((y - self.span[0]) / self.slice).max(0.) as usize).min(SLICES - 1)
    }
    /// Lets every dent fade for one substep.
    pub fn fade(&mut self, keep: f64) {
        if self.dented {
            let mut most = 0f64;
            for d in &mut self.dents {
                *d *= keep;
                most = most.max(*d);
            }
            self.dented = most > 1e-7;
        }
    }
    /// Records that the tread is squashed by `depth` here. Between surface points of the piece
    /// the dent follows a round piece of radius `piece`.
    pub fn dent(&mut self, along: f64, y: f64, depth: f64, piece: f64) {
        let Some((_, most)) = self.layer else { return };
        let depth = depth.min(most);
        self.deepest = self.deepest.max(depth);
        self.dented = true;
        let bend = if self.from == self.to {
            0.5 / piece + 0.5 / self.radius
        } else {
            0.5 / piece
        };
        let step = self.perimeter() / CELLS as f64;
        let reach = (depth / bend).sqrt();
        let around = ((reach / step) as i64).min(CELLS as i64 / 4);
        let middle = self.cell(along) as i64;
        let low = self.across(y - (depth * 2. * piece).sqrt());
        let high = self.across(y + (depth * 2. * piece).sqrt());
        for c in -around..=around {
            let cell = (middle + c).rem_euclid(CELLS as i64) as usize;
            let off = c as f64 * step;
            for s in low..=high {
                let edge = self.span[0] + s as f64 * self.slice;
                let side = y - y.clamp(edge, edge + self.slice);
                let d = depth - off * off * bend - side * side / (2. * piece);
                let at = &mut self.dents[cell * SLICES + s];
                *at = at.max(d);
            }
        }
    }
    /// Radius of the tread around the rim at even angles in the side view, as the mean over the
    /// slices that are squashed there.
    pub fn outline(&self) -> Vec<f32> {
        (0..CELLS)
            .map(|k| {
                let world = (k as f64 + 0.5) / CELLS as f64 * TAU;
                let along = (world - self.angle).rem_euclid(TAU) * self.radius;
                let c = self.cell(along) * SLICES;
                let (sum, count) = self.dents[c..c + SLICES]
                    .iter()
                    .filter(|d| **d > 1e-6)
                    .fold((0., 0), |(s, n), d| (s + d, n + 1));
                (self.radius - sum / f64::from(count.max(1))) as f32
            })
            .collect()
    }
}
fn direction(arm: V2) -> (V2, f64) {
    let d = arm.norm();
    if d > 1e-9 {
        (arm / d, d)
    } else {
        (V2::new(0., 1.), 0.)
    }
}
