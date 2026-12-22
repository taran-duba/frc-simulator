//! Seeded random streams for opt-in variability. See docs/FIDELITY_SPEC.md section 3.
//!
//! Every draw is a pure function of (seed, stream, actor, n): no shared generator state, so one
//! subsystem or robot never consumes another's numbers. `actor` is the stable robot index (or
//! piece id) and `n` that actor's own attempt counter for the stream. The legacy draws in sim.rs
//! and bot.rs keep their original formulas so existing ledgers do not move.
use crate::model::Variation;

pub const INTAKE: u32 = 1;
pub const TRANSFER: u32 = 2;
pub const JAM: u32 = 3;
pub const SHOT: u32 = 4;
pub const PLACE: u32 = 5;
pub const CLIMB: u32 = 6;
pub const ARM: u32 = 7;
pub const DRIVER_REACTION: u32 = 8;
pub const DRIVER_THROTTLE: u32 = 9;
pub const DRIVER_AIM: u32 = 10;
pub const DRIVER_ALIGN: u32 = 11;
pub const DRIVER_EXECUTION: u32 = 12;
pub const DRIVER_LINE_UP: u32 = 13;
/// Rule draws (`Effect::Draw`), apart from the per-robot streams and their counters.
const RULE: u32 = 0x100;
/// Number of streams, for per-actor attempt counters indexed by stream id.
pub const STREAMS: usize = 14;

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
/// One 32-bit draw. Identical inputs always give the identical value on every platform.
pub fn draw(seed: u32, stream: u32, actor: u32, n: u32) -> u32 {
    let a = mix(u64::from(seed) ^ 0x9E37_79B9_7F4A_7C15);
    let b = mix(a ^ (u64::from(stream) << 32 | u64::from(actor)));
    (mix(b ^ u64::from(n).wrapping_mul(0xD6E8_FEB8_6659_FD93)) >> 32) as u32
}
/// Uniform in [0, 1) with 24 bits of resolution, exactly representable in f32.
pub fn unit(seed: u32, stream: u32, actor: u32, n: u32) -> f32 {
    (draw(seed, stream, actor, n) >> 8) as f32 / 16_777_216.
}
/// True with probability `p`. `p` of 1 or more always succeeds and consumes the same draw.
pub fn chance(p: f32, seed: u32, stream: u32, actor: u32, n: u32) -> bool {
    unit(seed, stream, actor, n) < p
}
/// Approximately standard normal, arithmetic only (sum of six uniforms), bounded to ±4.25.
pub fn normal(seed: u32, stream: u32, actor: u32, n: u32) -> f32 {
    let sum: f32 = (0..6u32)
        .map(|k| unit(seed, stream ^ ((k + 1) << 16), actor, n))
        .sum();
    (sum - 3.) * std::f32::consts::SQRT_2
}
/// One value from a validated distribution.
pub fn sample(v: &Variation, seed: u32, stream: u32, actor: u32, n: u32) -> f32 {
    match *v {
        Variation::Fixed { value } => value,
        Variation::Uniform { min, max } => min + (max - min) * unit(seed, stream, actor, n),
        Variation::Normal { mean, sd, min, max } => {
            (mean + sd * normal(seed, stream, actor, n)).clamp(min, max)
        }
    }
}
/// A duration draw rounded to whole ticks.
pub fn ticks(v: &Variation, seed: u32, stream: u32, actor: u32, n: u32) -> u32 {
    sample(v, seed, stream, actor, n).round().max(0.) as u32
}
/// A rule's draw from 0 up to `options`: the same for one key, tick and seed.
pub fn pick(seed: u32, tick: u32, key: &str, options: u32) -> u32 {
    let name = key.bytes().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    ((u64::from(draw(seed, RULE, name, tick)) * u64::from(options)) >> 32) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draws_are_reproducible_and_streams_are_separate() {
        assert_eq!(draw(42, INTAKE, 0, 0), draw(42, INTAKE, 0, 0));
        // Pinned so an accidental change to the generator is caught: it would move every
        // uncertain experiment.
        assert_eq!(
            [
                draw(42, INTAKE, 0, 0),
                draw(42, SHOT, 3, 7),
                draw(0, CLIMB, 5, 1)
            ],
            [PIN[0], PIN[1], PIN[2]]
        );
        let mut seen = std::collections::HashSet::new();
        for seed in [0, 1, 42] {
            for stream in 1..STREAMS as u32 {
                for actor in 0..6 {
                    for n in 0..4 {
                        assert!(seen.insert(draw(seed, stream, actor, n)));
                    }
                }
            }
        }
    }
    const PIN: [u32; 3] = [885_555_750, 929_218_636, 4_242_254_883];
    #[test]
    fn uniform_and_normal_have_the_expected_moments() {
        let n = 20000;
        let u: Vec<f32> = (0..n).map(|k| unit(7, SHOT, 2, k)).collect();
        let mean = u.iter().sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.01, "{mean}");
        assert!(u.iter().all(|v| (0.0..1.).contains(v)));
        let z: Vec<f32> = (0..n).map(|k| normal(7, SHOT, 2, k)).collect();
        let m = z.iter().sum::<f32>() / n as f32;
        let var = z.iter().map(|v| (v - m).powi(2)).sum::<f32>() / n as f32;
        assert!(m.abs() < 0.03, "{m}");
        assert!((var - 1.).abs() < 0.05, "{var}");
        assert!(z.iter().all(|v| v.abs() <= 4.25));
        let hits = (0..n).filter(|&k| chance(0.3, 9, PLACE, 1, k)).count();
        assert!((hits as f32 / n as f32 - 0.3).abs() < 0.015, "{hits}");
        assert!((0..100).all(|k| chance(1., 9, PLACE, 1, k)));
        assert!((0..100).all(|k| !chance(0., 9, PLACE, 1, k)));
    }
    #[test]
    fn samples_respect_their_bounds() {
        let v = Variation::Normal {
            mean: 10.,
            sd: 50.,
            min: 0.,
            max: 20.,
        };
        assert!((0..2000).all(|k| (0.0..=20.).contains(&sample(&v, 1, ARM, 0, k))));
        let u = Variation::Uniform { min: 3., max: 9. };
        assert!((0..2000).all(|k| (3..=9).contains(&ticks(&u, 1, ARM, 0, k))));
        assert_eq!(ticks(&Variation::Fixed { value: 12.4 }, 1, ARM, 0, 0), 12);
    }
}
