//! Physical dimensions of calibration quantities and the unit spellings accepted for each.
//!
//! Engine fields use SI and ticks of 0.01 s (docs/FIDELITY_SPEC.md section 1, principle 6).
//! A calibration document names its unit per quantity. The SI spelling is taken as is; the
//! alternates listed in section 4 (`lb`, `ft/s`, `ft/s^2`, `in`, `ft`, `deg`, `deg/s`, `ms`,
//! `%`) are converted on load and every conversion is reported. Any other spelling is refused.
use serde::Serialize;

/// What a quantity measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Dim {
    Mass,
    Length,
    Speed,
    Accel,
    Angle,
    AngularRate,
    AngularAccel,
    Time,
    Force,
    /// A chance between 0 and 1.
    Probability,
    /// A dimensionless ratio, such as a standard deviation as a fraction of a speed.
    Fraction,
    /// A friction-like coefficient.
    Coefficient,
    /// A whole number of game pieces.
    Count,
    /// Game pieces per second.
    Rate,
}

/// Exact conversion factors. The inch and the pound are defined exactly in SI.
pub const LB: f64 = 0.453_592_37;
pub const INCH: f64 = 0.0254;
pub const FOOT: f64 = 0.3048;
pub const DEGREE: f64 = std::f64::consts::PI / 180.;

impl Dim {
    /// The SI spelling a converted value is reported in.
    pub fn si(self) -> &'static str {
        match self {
            Dim::Mass => "kg",
            Dim::Length => "m",
            Dim::Speed => "m/s",
            Dim::Accel => "m/s^2",
            Dim::Angle => "rad",
            Dim::AngularRate => "rad/s",
            Dim::AngularAccel => "rad/s^2",
            Dim::Time => "s",
            Dim::Force => "N",
            Dim::Probability | Dim::Fraction | Dim::Coefficient => "1",
            Dim::Count => "pieces",
            Dim::Rate => "pieces/s",
        }
    }
    /// Multiplier from `unit` to SI, or None when the spelling is not accepted for this
    /// dimension. No accepted unit has an offset.
    pub fn factor(self, unit: &str) -> Option<f64> {
        let unit = unit.trim();
        if unit == self.si() {
            return Some(1.);
        }
        Some(match (self, unit) {
            (Dim::Accel, "m/s²") | (Dim::AngularAccel, "rad/s²") => 1.,
            (Dim::Mass, "lb") => LB,
            (Dim::Length, "in") => INCH,
            (Dim::Length, "ft") => FOOT,
            (Dim::Speed, "ft/s") => FOOT,
            (Dim::Accel, "ft/s^2" | "ft/s²") => FOOT,
            (Dim::Angle, "deg") => DEGREE,
            (Dim::AngularRate, "deg/s") => DEGREE,
            (Dim::Time, "ms") => 0.001,
            (Dim::Probability | Dim::Fraction, "%") => 0.01,
            _ => return None,
        })
    }
    /// Every spelling accepted for this dimension, for error messages.
    pub fn accepted(self) -> Vec<&'static str> {
        let mut out = vec![self.si()];
        out.extend(match self {
            Dim::Mass => &["lb"][..],
            Dim::Length => &["in", "ft"],
            Dim::Speed => &["ft/s"],
            Dim::Accel => &["m/s²", "ft/s^2", "ft/s²"],
            Dim::AngularAccel => &["rad/s²"],
            Dim::Angle => &["deg"],
            Dim::AngularRate => &["deg/s"],
            Dim::Time => &["ms"],
            Dim::Probability | Dim::Fraction => &["%"],
            _ => &[],
        });
        out
    }
}

/// An f32 engine value as the f64 a person would type: 0.85f32 becomes 0.85, not
/// 0.8500000238418579.
pub fn widen(v: f32) -> f64 {
    format!("{v}").parse().unwrap_or(f64::from(v))
}

/// Ticks per second of the engine clock (DT = 0.01 s).
pub const HZ: f64 = 100.;
const _: () = assert!(crate::DT == 0.01);

/// Seconds to whole engine ticks, rounding half away from zero.
///
/// A decimal half tick is often not exact in binary (0.145 s × 100 is 14.499999999999998), so a
/// value within 1e-9 tick of a half tick counts as the half tick and rounds away from zero.
pub fn ticks(seconds: f64) -> f64 {
    let x = seconds * HZ;
    let whole = x.abs().floor();
    if (x.abs() - whole - 0.5).abs() <= 1e-9 {
        (whole + 1.).copysign(x)
    } else {
        x.round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hand_computed_factors() {
        // 1 lb = 0.45359237 kg, 1 in = 0.0254 m, 1 ft = 0.3048 m exactly.
        assert_eq!(Dim::Mass.factor("lb"), Some(0.453_592_37));
        assert_eq!(Dim::Length.factor("in"), Some(0.0254));
        assert_eq!(Dim::Speed.factor("ft/s"), Some(0.3048));
        assert_eq!(Dim::Time.factor("ms"), Some(0.001));
        assert_eq!(Dim::Probability.factor("%"), Some(0.01));
        assert!((Dim::Angle.factor("deg").unwrap() * 180. - std::f64::consts::PI).abs() < 1e-15);
        // A unit of the wrong dimension is refused, not guessed.
        assert_eq!(Dim::Mass.factor("ft"), None);
        assert_eq!(Dim::Coefficient.factor("%"), None);
        assert_eq!(Dim::Count.factor("1"), None);
        assert_eq!(widen(0.85), 0.85);
        assert_eq!(ticks(0.063), 6.);
        assert_eq!(ticks(0.005), 1.); // half a tick rounds away from zero
        assert_eq!(ticks(0.25), 25.);
    }
    #[test]
    fn decimal_half_ticks_round_away_from_zero() {
        // 0.145 × 100 is 14.499999999999998 in binary; the documented rule gives 15.
        for (s, t) in [
            (0.145, 15.),
            (0.285, 29.),
            (0.015, 2.),
            (0.005, 1.),
            (1.005, 101.),
        ] {
            assert_eq!(ticks(s), t, "{s} s");
            assert_eq!(ticks(-s), -t, "-{s} s");
        }
        assert_eq!(ticks(145. * 0.001), 15.);
        assert_eq!(ticks(0.1449), 14.);
        assert_eq!(ticks(0.1451), 15.);
        assert_eq!(ticks(0.0), 0.);
    }
}
