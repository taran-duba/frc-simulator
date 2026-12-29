//! The 12 V lead-acid robot battery: voltage under load, recovery and charge used.
//!
//! - Charge sits in two connected wells (the kinetic battery model of Manwell and McGowan). Load
//!   draws from the available well and the bound well refills it slowly.
//! - Open circuit voltage falls in a straight line with the charge left in both wells. Under load
//!   it loses more, by how much emptier the available well is than the whole. The loss grows
//!   without a corner, so a battery gives less and less and never stops at once.
//! - A series resistance that grows as the whole battery empties, and two resistor-capacitor pairs
//!   for the voltage that comes back about a second and about nine seconds after a load ends.
//!
//! The wells keep the data sheet's capacities. What a match does to the voltage comes from three
//! match logs of one 2026 swerve robot (docs/POWER.md has the comparison and its limits).
use crate::power::{BatterySpec, Charge};
use crate::DT;

/// 20 hour capacity, Ah: MK ES17-12 data sheet.
const CAPACITY: f32 = 18.;
/// Resistance of a full battery, ohm. The data sheet says about 12 mΩ, FRC team 2619 measured
/// 13.8 (median of 16), and three match logs fit best at 12.9 but cannot tell 12 from 13.8.
const RESISTANCE: f32 = 0.013;
/// Share of the charge in the available well and the rate at which the wells level out, 1/h.
/// Fitted with the rest of this model to three match logs and to the data sheet's 18, 17.1, 15.3
/// and 9.6 Ah at 0.9, 1.71, 3.06 and 18 A; it gives 17.3, 16.6, 15.5 and 9.8 Ah. At 54 A it gives
/// 8.3 Ah and the data sheet 6.3: the logged batteries gave more than that at a higher current.
const AVAILABLE: f64 = 0.46;
const LEVELLING: f64 = 0.4;
/// Voltage lost per unit of (fill of both wells / fill of the available well - 1). Same fit; only
/// the hardest of the three matches says much about it (0.08 to 0.35 V).
const DEPLETION: f32 = 0.16;
/// The available well's fill is taken to be at least this, so that the loss stays finite.
const LEAST: f32 = 1e-3;
/// Rested voltage full and empty. Medians of 16 robot batteries measured
/// by FRC team 2619: 12.9 V charged, 11.65 V after a discharge to 11 V at 10 A.
const FULL: f32 = 12.9;
const EMPTY: f32 = 11.65;
/// Growth of the resistance from full to empty, from the three logs. 2619's batteries went from
/// 13.8 to 24.8 mΩ at a discharge that left charge in them, 1.8 times; this gives 2 times with a
/// fifth left.
const AGEING: f32 = 1.28;
/// The two recovery parts as a share of the series resistance, and their time constants, s. The
/// times are from 10 s discharge pulses on a 12 V AGM battery (SAE 2017-01-1211). Its shares, 0.39
/// and 0.26, gave a robot's battery too much sag; these are fitted to the three logs.
const FAST: (f32, f32) = (0.13, 1.2);
const SLOW: (f32, f32) = (0.125, 8.8);
/// Leads, connector and main breaker, ohm. Estimate: 1.5 m of 6 AWG copper is 2 mΩ, and 1 mΩ for
/// the breaker and the joints.
const WIRING: f32 = 0.003;

/// Highest bus voltage the model answers with, V. A guard, not a measurement: nothing on a robot
/// charges its battery.
pub const MOST: f32 = 16.;

#[derive(Clone, Debug)]
pub struct Battery {
    /// Coulombs: full, in the available well, in the bound well. In f64, because a tick of a few
    /// amps is too small a step for an f32 of this size.
    full: f64,
    available: f64,
    bound: f64,
    resistance: f32,
    /// Volts across the two recovery parts.
    fast: f32,
    slow: f32,
    /// Coulombs taken out since the start.
    pub used: f64,
}
impl Battery {
    pub fn new(s: &BatterySpec) -> Self {
        // Used: about one match (2.6 Ah) taken out, then rested. Estimate.
        // Tired: like 2619's three year old battery 2012-1, which lasted 0.58 times as long as
        // their best one at 10 A, with the 18 mΩ their older charged batteries read.
        let (capacity, resistance, charge) = match s.charge {
            Charge::Fresh => (CAPACITY, RESISTANCE, 1.),
            Charge::Used => (CAPACITY, RESISTANCE, 0.85),
            Charge::Tired => (CAPACITY * 0.58, 0.018, 1.),
        };
        let full = f64::from(s.capacity.unwrap_or(capacity)) * 3600.;
        let charge = f64::from(charge);
        Self {
            full,
            available: full * AVAILABLE * charge,
            bound: full * (1. - AVAILABLE) * charge,
            resistance: s.resistance.unwrap_or(resistance),
            fast: 0.,
            slow: 0.,
            used: 0.,
        }
    }
    /// How full the available well is, 0 to 1.
    pub fn level(&self) -> f32 {
        (self.available / (self.full * AVAILABLE)).clamp(0., 1.) as f32
    }
    /// Charge in both wells as a share of a full battery.
    fn charge(&self) -> f32 {
        ((self.available + self.bound) / self.full) as f32
    }
    /// Voltage without load once the two recovery parts have died away. Never below zero: an
    /// empty battery gives nothing, it does not push back.
    pub fn open_circuit(&self) -> f32 {
        let charge = self.charge();
        let lost = DEPLETION * (charge / self.level().max(LEAST) - 1.);
        (EMPTY + (FULL - EMPTY) * charge - lost).max(0.)
    }
    /// Series resistance now, without the wiring.
    fn series(&self) -> f32 {
        self.resistance * (1. + AGEING * (1. - self.charge()))
    }
    /// The straight line the robot's bus follows over the next tick: volts without load, and ohm.
    pub fn line(&self) -> (f32, f32) {
        let r = self.series();
        let (mut volts, mut ohm) = (self.open_circuit(), r + WIRING);
        for (v, (share, tau)) in [(self.fast, FAST), (self.slow, SLOW)] {
            let keep = 1. / (1. + DT / tau);
            volts -= v * keep;
            ohm += r * share * keep * DT / tau;
        }
        (volts.clamp(0., MOST), ohm)
    }
    /// Voltage at the bus while the robot takes `amps`, never below zero or above `MOST`.
    pub fn bus(&self, amps: f32) -> f32 {
        let (open, ohm) = self.line();
        (open - amps * ohm).clamp(0., MOST)
    }
    /// Takes `amps` for one tick (negative charges it).
    pub fn draw(&mut self, amps: f32) {
        let r = self.series();
        for (v, (share, tau)) in [(&mut self.fast, FAST), (&mut self.slow, SLOW)] {
            *v = (*v + amps * r * share * DT / tau) / (1. + DT / tau);
        }
        let (dt, taken) = (f64::from(DT), f64::from(amps * DT));
        let head = |charge: f64, share: f64| charge / share;
        let flow = LEVELLING / 3600.
            * (head(self.bound, 1. - AVAILABLE) - head(self.available, AVAILABLE))
            * dt;
        self.available = (self.available + flow - taken).clamp(0., self.full * AVAILABLE);
        self.bound = (self.bound - flow).max(0.);
        self.used += taken;
    }
}
