//! Robot construction limits a season declares (weight, size and extension), and what they say
//! about a robot. Nothing here names a game: every number and rule reference comes from the season.
//! web/limits.ts mirrors these measurements for the builder; tests/fixtures/limits.json checks both.
use crate::model::*;
use anyhow::{ensure, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

record!(Limit {
    max: f32,
    /// The manual rule this comes from, shown when a robot breaks it.
    source: String
});
record!(RobotLimits {
    /// Heaviest robot without bumpers and battery, kg.
    #[serde(default, skip_serializing_if="Option::is_none")] weight:Option<Limit>,
    /// Heaviest robot with bumpers and without battery, kg.
    #[serde(default, skip_serializing_if="Option::is_none")] weight_with_bumpers:Option<Limit>,
    /// Longest way round the frame, without bumpers, m.
    #[serde(default, skip_serializing_if="Option::is_none")] perimeter:Option<Limit>,
    /// Tallest starting configuration, m from the floor.
    #[serde(default, skip_serializing_if="Option::is_none")] start_height:Option<Limit>,
    /// Tallest the robot may ever be, m from the floor it stands on.
    #[serde(default, skip_serializing_if="Option::is_none")] height:Option<Limit>,
    /// Farthest anything may reach past the frame, without bumpers, m.
    #[serde(default, skip_serializing_if="Option::is_none")] extension:Option<Limit>,
    /// Farthest bumpers may stick out from the frame, m.
    #[serde(default, skip_serializing_if="Option::is_none")] bumper:Option<Limit>,
    /// Most pieces a robot may hold at once (`profile.capacity`).
    #[serde(default, skip_serializing_if="Option::is_none")] pieces:Option<Limit>,
    /// Rule that only one side may be extended at a time. Shown to builders, not checked.
    #[serde(default, skip_serializing_if="Option::is_none")] one_side:Option<String>
});
record!(Build {
    /// How far the bumpers stick out from the frame on each side, m.
    bumper: f32,
    bumper_mass: f32,
    battery_mass: f32,
    /// True when profile.mass is a library estimate from the fitted parts, not a weighed robot.
    #[serde(default, skip_serializing_if="Option::is_none")] estimated:Option<bool>
});
impl Default for Build {
    /// What a robot without a build block is taken to carry: 3.25 in bumpers (2.5 in padding on
    /// 3/4 in plywood) of about 15 lb, and the 12.9 lb MK ES17-12 battery.
    fn default() -> Self {
        Self {
            bumper: 0.0826,
            bumper_mass: 6.8,
            battery_mass: 5.85,
            estimated: None,
        }
    }
}

/// One limit and where a robot stands against it.
pub struct Measure<'a> {
    pub what: &'static str,
    pub value: f32,
    pub limit: &'a Limit,
    pub unit: Unit,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Mass,
    Length,
    Count,
}
impl Measure<'_> {
    /// Over by more than rounding: 0.5 mm or 5 g. A count has no rounding.
    pub fn over(&self) -> bool {
        self.value
            > self.limit.max
                + match self.unit {
                    Unit::Mass => 0.005,
                    Unit::Length => 0.0005,
                    Unit::Count => 0.,
                }
    }
}

/// Every limit the season declares, measured on this robot. `profile.size` includes bumpers and
/// `profile.mass` includes bumpers and battery.
pub fn measure<'a>(limits: &'a RobotLimits, r: &Robot) -> Vec<Measure<'a>> {
    let b = r.build.clone().unwrap_or_default();
    let [l, w, h] = r.profile.size;
    let bare = r.profile.mass - b.battery_mass;
    let intake = r.can(Action::Intake);
    let mut top = h;
    let mut out = if intake { r.profile.intake } else { 0. };
    if let Some(arm) = &r.arm {
        top = top.max(h / 2. + arm.height);
        out = out.max(arm.reach - l / 2.);
    }
    if let (true, Some(z)) = (intake, r.equipment.as_ref().and_then(|e| e.intake_height)) {
        top = top.max(z);
    }
    // A mechanism that stays behind the bumper face still has the bumper, which is exempt.
    let extension = if out > 0. { out + b.bumper } else { 0. };
    [
        (
            "weight without bumpers and battery",
            bare - b.bumper_mass,
            &limits.weight,
            Unit::Mass,
        ),
        (
            "weight with bumpers, without battery",
            bare,
            &limits.weight_with_bumpers,
            Unit::Mass,
        ),
        (
            "frame perimeter",
            2. * (l + w) - 8. * b.bumper,
            &limits.perimeter,
            Unit::Length,
        ),
        ("starting height", h, &limits.start_height, Unit::Length),
        ("height when extended", top, &limits.height, Unit::Length),
        (
            "reach past the frame",
            extension,
            &limits.extension,
            Unit::Length,
        ),
        ("bumper thickness", b.bumper, &limits.bumper, Unit::Length),
        (
            "pieces held",
            r.profile.capacity as f32,
            &limits.pieces,
            Unit::Count,
        ),
    ]
    .into_iter()
    .filter_map(|(what, value, limit, unit)| {
        limit.as_ref().map(|limit| Measure {
            what,
            value,
            limit,
            unit,
        })
    })
    .collect()
}

pub fn validate(s: &Season) -> Result<()> {
    for (i, r) in s.robots.iter().enumerate() {
        if let Some(b) = &r.build {
            let [l, w, _] = r.profile.size;
            ensure!(
                (0.0..=0.3).contains(&b.bumper)
                    && l.min(w) > 2. * b.bumper + 0.05
                    && b.bumper_mass >= 0.
                    && b.battery_mass >= 0.
                    && b.bumper_mass + b.battery_mass < r.profile.mass,
                "E_BUILD /robots/{i}/build bumpers and battery must fit inside the robot's size and weight"
            );
        }
    }
    let Some(limits) = &s.robot_limits else {
        return Ok(());
    };
    for l in [
        &limits.weight,
        &limits.weight_with_bumpers,
        &limits.perimeter,
        &limits.start_height,
        &limits.height,
        &limits.extension,
        &limits.bumper,
        &limits.pieces,
    ]
    .into_iter()
    .flatten()
    {
        ensure!(
            l.max > 0. && l.max <= 500. && (1..=64).contains(&l.source.len()),
            "E_RANGE /robot_limits needs a positive max and a rule source"
        );
    }
    for (i, r) in s.robots.iter().enumerate() {
        if let Some(m) = measure(limits, r).iter().find(|m| m.over()) {
            let show = |v: f32| match m.unit {
                Unit::Mass => format!("{v:.1} kg ({:.1} lb)", v * 2.20462),
                Unit::Length => format!("{v:.3} m ({:.1} in)", v / 0.0254),
                Unit::Count => format!("{v}"),
            };
            anyhow::bail!(
                "E_ILLEGAL /robots/{i} {} is over this game's limit: {} is {}, limit {} ({})",
                r.id,
                m.what,
                show(m.value),
                show(m.limit.max),
                m.limit.source
            );
        }
    }
    Ok(())
}
