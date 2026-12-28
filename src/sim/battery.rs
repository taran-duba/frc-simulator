//! The 12 V lead-acid robot battery: voltage under load, recovery and charge used.
//!
//! Three parts, each fitted to published measurements (docs/POWER.md has the comparison):
//!
//! - Charge sits in two connected wells (the kinetic battery model of Manwell and McGowan). Load
//!   draws from the available well and the bound well refills it slowly. Capacity, the size of the
//!   available well and the refill rate are fitted to the five discharge rates of the MK ES17-12
//!   data sheet. This is why a match drops the voltage more than its share of 18 Ah, and why a
//!   battery comes back when it rests.
//! - Open circuit voltage falls with the charge left, partly in the available well and partly in
//!   both together.
//! - A series resistance that grows as the whole battery empties, and two resistor-capacitor pairs
//!   for the voltage that comes back about a second and about nine seconds after a load ends.
//!
//! Three constants (`TOTAL` and the shares of `FAST` and `SLOW`) come from the logged current and
//! voltage of one 2026 swerve robot in one match. That is one battery, so they are not validated.
use crate::power::{BatterySpec, Charge};
use crate::DT;

/// 20 hour capacity, Ah, and resistance, ohm: MK ES17-12 data sheet (18 Ah, about 12 mΩ).
const CAPACITY: f32 = 18.;
const RESISTANCE: f32 = 0.012;
/// Share of the charge in the available well and the rate at which the wells level out, 1/h.
/// Fitted with the rest of this model to the data sheet's 18, 17.1, 15.3, 9.6 and 6.3 Ah at 0.9,
/// 1.71, 3.06, 18 and 54 A; it gives 17.6, 17.2, 16.5, 10.1 and 6.6 Ah.
const AVAILABLE: f32 = 0.32;
const LEVELLING: f32 = 1.;
/// Rested voltage full and empty. Medians of 16 robot batteries measured
/// by FRC team 2619: 12.9 V charged, 11.65 V after a discharge to 11 V at 10 A.
const FULL: f32 = 12.9;
const EMPTY: f32 = 11.65;
/// Growth of the resistance from full to empty. Same measurements: 13.8 to 24.8 mΩ. They were
/// taken on rested batteries, so it follows the whole charge and not the available well.
const AGEING: f32 = 0.8;
/// Weight of the whole charge in the open circuit voltage; the rest follows the available well.
/// Fitted to a robot's log: with the well alone the voltage after the match reads 0.43 V low.
const TOTAL: f32 = 0.76;
/// The two recovery parts as a share of the series resistance, and their time constants, s. The
/// times are from 10 s discharge pulses on a 12 V AGM battery (SAE 2017-01-1211). Its shares, 0.39
/// and 0.26, gave a robot's battery too much sag; these are fitted to that robot's log.
const FAST: (f32, f32) = (0.20, 1.2);
const SLOW: (f32, f32) = (0.13, 8.8);
/// Leads, connector and main breaker, ohm. Estimate: 1.5 m of 6 AWG copper is 2 mΩ, and 1 mΩ for
/// the breaker and the joints.
const WIRING: f32 = 0.003;
/// Below this fill the voltage collapses instead of following the line, so a flat battery cannot
/// go on giving power.
const KNEE: f32 = 0.08;

#[derive(Clone, Debug)]
pub struct Battery {
    /// Coulombs: full, in the available well, in the bound well.
    full: f32,
    available: f32,
    bound: f32,
    resistance: f32,
    /// Volts across the two recovery parts.
    fast: f32,
    slow: f32,
    /// Coulombs taken out since the start.
    pub used: f32,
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
        let full = s.capacity.unwrap_or(capacity) * 3600.;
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
        (self.available / (self.full * AVAILABLE)).clamp(0., 1.)
    }
    /// Charge in both wells as a share of a full battery.
    fn charge(&self) -> f32 {
        (self.available + self.bound) / self.full
    }
    /// Voltage without load once the two recovery parts have died away.
    pub fn open_circuit(&self) -> f32 {
        EMPTY + (FULL - EMPTY) * (TOTAL * self.charge() + (1. - TOTAL) * self.level())
    }
    /// Series resistance now, without the wiring.
    fn series(&self) -> f32 {
        self.resistance
            * (1. + AGEING * (1. - self.charge()))
            * (KNEE / self.level().max(1e-3)).max(1.)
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
        (volts, ohm)
    }
    /// Takes `amps` for one tick (negative charges it).
    pub fn draw(&mut self, amps: f32) {
        let r = self.series();
        for (v, (share, tau)) in [(&mut self.fast, FAST), (&mut self.slow, SLOW)] {
            *v = (*v + amps * r * share * DT / tau) / (1. + DT / tau);
        }
        let head = |charge: f32, share: f32| charge / share;
        let flow = LEVELLING / 3600.
            * (head(self.bound, 1. - AVAILABLE) - head(self.available, AVAILABLE))
            * DT;
        self.available = (self.available + flow - amps * DT).clamp(0., self.full * AVAILABLE);
        self.bound = (self.bound - flow).max(0.);
        self.used += amps * DT;
    }
}
