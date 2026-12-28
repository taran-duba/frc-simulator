//! The one place the bench uses the motor catalog.
use crate::cad::parts::{motor, MotorSpec};

/// Rotor inertia assumed when the catalog has none, kg m². An estimate: brushless FRC motors of
/// the 60 mm class are published at 5e-5 to 7e-5.
const ROTOR: f64 = 6e-5;

pub fn known(id: &str) -> bool {
    motor(id).is_some()
}
/// Identical motors on one shaft. Speeds and torques here are the shaft's.
pub struct Drive {
    spec: &'static MotorSpec,
    count: f64,
    /// Motor turns per shaft turn.
    ratio: f64,
    volts: f32,
    limit: Option<f32>,
    efficiency: f64,
    /// This roller's turns per turn of the shaft, and the pivot its motor rides on, if it does.
    pub gear: f64,
    pub arm: Option<usize>,
}
impl Drive {
    /// `gear` is this roller's turns per turn of the shaft it belongs to.
    pub fn new(m: &crate::bench::Motor, gear: f64) -> Self {
        Self {
            spec: motor(&m.motor).expect("checked"),
            count: m.count.into(),
            ratio: f64::from(m.ratio) * gear,
            volts: m.volts,
            limit: m.current_limit,
            // Belts, chains and gears in this class lose about a tenth. An estimate.
            efficiency: m.efficiency.unwrap_or(0.9).into(),
            gear,
            arm: None,
        }
    }
    /// Torque on the shaft, N m, and stator current per motor, A.
    pub fn torque(&self, speed: f64) -> (f64, f64) {
        let turning = speed * self.ratio;
        let (torque, amps) = self.spec.torque(self.volts, turning as f32, self.limit);
        let torque = f64::from(torque);
        // Losses always work against the direction power flows.
        let kept = if torque * turning >= 0. {
            self.efficiency
        } else {
            1. / self.efficiency
        };
        (
            torque * kept * self.ratio * self.count,
            f64::from(amps).abs(),
        )
    }
    pub fn inertia(&self) -> f64 {
        self.spec.rotor_inertia.map_or(ROTOR, f64::from) * self.ratio * self.ratio * self.count
    }
    /// Shaft speed this motor settles at with nothing to push, rad/s, ignoring its own losses.
    pub fn free(&self) -> f64 {
        f64::from(self.spec.free_speed) / self.ratio * f64::from(self.volts / self.spec.volts)
    }
}
