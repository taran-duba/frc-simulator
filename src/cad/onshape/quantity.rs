//! Mate limits come as the text the designer typed, "-1/2 in" or "90 deg". This works out plain
//! arithmetic with units; variables and functions are left to the caller to report.

/// A value in SI units with its powers of length and angle.
#[derive(Clone, Copy)]
struct Amount(f64, i32, i32);

/// Radians when `turning`, otherwise metres. None when the text is not plain arithmetic, or is
/// not that kind of quantity. A bare number other than 0 has no unit, so it is not guessed.
pub fn quantity(text: &str, turning: bool) -> Option<f64> {
    let mut p = Parser {
        rest: text.trim(),
        depth: 0,
    };
    let Amount(v, length, angle) = p.sum()?;
    let kind = if turning { (0, 1) } else { (1, 0) };
    (p.rest.is_empty() && v.is_finite() && (v == 0. || (length, angle) == kind)).then_some(v)
}

struct Parser<'a> {
    rest: &'a str,
    depth: u32,
}
impl Parser<'_> {
    fn eat(&mut self, c: char) -> bool {
        let Some(rest) = self.rest.strip_prefix(c) else {
            return false;
        };
        self.rest = rest.trim_start();
        true
    }
    fn sum(&mut self) -> Option<Amount> {
        let mut a = self.product()?;
        loop {
            let sign = if self.eat('+') {
                1.
            } else if self.eat('-') {
                -1.
            } else {
                return Some(a);
            };
            let b = self.product()?;
            ((a.1, a.2) == (b.1, b.2)).then_some(())?;
            a.0 += sign * b.0;
        }
    }
    fn product(&mut self) -> Option<Amount> {
        let mut a = self.factor()?;
        loop {
            if self.eat('*') {
                let b = self.factor()?;
                a = Amount(a.0 * b.0, a.1 + b.1, a.2 + b.2);
            } else if self.eat('/') {
                let b = self.factor()?;
                a = Amount(a.0 / b.0, a.1 - b.1, a.2 - b.2);
            } else if self.rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
                // A unit after a number or a bracket: "90 deg", "1/2 in".
                let b = self.unit()?;
                a = Amount(a.0 * b.0, a.1 + b.1, a.2 + b.2);
            } else {
                return Some(a);
            }
        }
    }
    fn factor(&mut self) -> Option<Amount> {
        self.depth += 1;
        (self.depth < 32).then_some(())?;
        let v = if self.eat('-') {
            let a = self.factor()?;
            Amount(-a.0, a.1, a.2)
        } else if self.eat('+') {
            self.factor()?
        } else if self.eat('(') {
            let a = self.sum()?;
            self.eat(')').then_some(a)?
        } else {
            let end = self
                .rest
                .find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(self.rest.len());
            let v = self.rest[..end].parse().ok()?;
            self.rest = self.rest[end..].trim_start();
            Amount(v, 0, 0)
        };
        self.depth -= 1;
        Some(v)
    }
    fn unit(&mut self) -> Option<Amount> {
        let end = self
            .rest
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(self.rest.len());
        let unit = match &self.rest[..end] {
            "m" | "meter" => Amount(1., 1, 0),
            "cm" | "centimeter" => Amount(0.01, 1, 0),
            "mm" | "millimeter" => Amount(0.001, 1, 0),
            "in" | "inch" => Amount(0.0254, 1, 0),
            "ft" | "foot" => Amount(0.3048, 1, 0),
            "yd" | "yard" => Amount(0.9144, 1, 0),
            "rad" | "radian" => Amount(1., 0, 1),
            "deg" | "degree" => Amount(std::f64::consts::PI / 180., 0, 1),
            _ => return None,
        };
        self.rest = self.rest[end..].trim_start();
        Some(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::quantity;
    fn near(text: &str, turning: bool, want: f64) {
        let got = quantity(text, turning).unwrap_or_else(|| panic!("{text} was not read"));
        assert!((got - want).abs() < 1e-9, "{text}: {got} is not {want}");
    }
    #[test]
    fn reads_what_a_designer_types() {
        near("90 deg", true, std::f64::consts::FRAC_PI_2);
        near("-90 degree", true, -std::f64::consts::FRAC_PI_2);
        near("0.5*90 deg + 1 rad", true, std::f64::consts::FRAC_PI_4 + 1.);
        near("1.5 in", false, 0.0381);
        near("-1/2 in", false, -0.0127);
        near("(3 + 1/4) in - 6mm", false, 0.07655);
        near("0", true, 0.);
        near("0", false, 0.);
        near("- (2 in)", false, -0.0508);
    }
    #[test]
    fn leaves_out_what_it_would_have_to_guess() {
        for text in [
            "#travel",
            "max(1 in, 2 in)",
            "12",
            "90 deg",
            "1 in + 1 deg",
            "1 in^2",
            "",
            "1 in)",
            "1/0 in",
            "3 furlong",
            "2 in * 3 in",
        ] {
            assert!(quantity(text, false).is_none(), "{text}");
        }
        assert!(quantity(&"(".repeat(10_000), false).is_none());
    }
}
