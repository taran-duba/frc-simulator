//! Writing a calibration profile into a robot, and reading a robot back out as a profile.
//!
//! `apply` touches only the engine fields of the quantities the profile lists (plus
//! `robot.calibration`, and the derived fields it reports when a robot moves to the
//! force-limited drivetrain). Every quantity is either applied, with its entered, SI and
//! effective engine value, or skipped with a reason. Durations are rounded to whole ticks of
//! 0.01 s and the rounding is reported.
use super::units::{ticks, widen, HZ};
use super::*;
use crate::model::{Action, CalibrationRef, Drivetrain, Reliability, Robot, Variation};
use crate::power::Power;
use serde_json::json;

/// One quantity written into the robot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Applied {
    pub quantity: String,
    /// Value and unit as entered in the profile (the curve lists its points).
    pub entered: Value,
    pub unit: String,
    /// The value converted to SI.
    pub si: Value,
    pub si_unit: String,
    /// Engine field written.
    pub field: String,
    /// What the engine now holds: a number, ticks, or a distribution in ticks.
    pub effective: Value,
    /// The engine value back in SI after rounding to ticks or to an interval.
    pub effective_si: Value,
    /// True when rounding changed the value.
    pub quantized: bool,
    pub provenance: Provenance,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// How the stated uncertainty was used, if there was one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
/// A quantity the profile lists that was not written, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skipped {
    pub quantity: String,
    pub reason: String,
}
/// A field written because the engine requires it, not because the profile lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Derived {
    pub field: String,
    pub value: Value,
    pub reason: String,
}
/// Everything `apply` did.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    pub profile: String,
    pub hash: String,
    pub robot: String,
    pub synthetic: bool,
    pub applied: Vec<Applied>,
    pub skipped: Vec<Skipped>,
    pub derived: Vec<Derived>,
    pub notes: Vec<String>,
    /// The reference written to the robot. None when nothing could be applied, in which case
    /// the robot is returned unchanged.
    pub calibration: Option<CalibrationRef>,
    /// The robot's earlier calibration reference when the new one keeps its counts and
    /// synthetic mark (see [`apply`]). None when the robot had none, or had a reference to this
    /// same profile alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub earlier: Option<CalibrationRef>,
    pub summary: String,
}

/// SHA-256 over every robot field a calibration quantity can write (and the shooter lane
/// count, which `shooter.rate` depends on). A robot edited after calibration has a different
/// fingerprint from the one stored in `robot.calibration`.
pub fn fingerprint(r: &Robot) -> String {
    let p = &r.profile;
    let e = r.equipment.as_ref();
    let mut fields = json!({
        "mass": p.mass, "com": p.com, "speed": p.speed, "yaw_rate": p.yaw_rate, "grip": p.grip,
        "capacity": p.capacity, "pickup_ticks": p.pickup_ticks, "fire_ticks": p.fire_ticks,
        "lanes": p.lanes, "launch": p.launch, "elevation": p.elevation,
        "drivetrain": r.drivetrain, "reliability": r.reliability,
        "transfer_ticks": e.map(|e| e.transfer_ticks),
        "elevation_spread": e.map(|e| e.elevation_spread),
        "spinup_ticks": e.and_then(|e| e.spinup_ticks),
        "arm_ticks": r.arm.as_ref().map(|a| a.ticks),
    });
    // The battery and motor model replaces the calibrated drive. Robots without it keep the
    // fingerprint they always had.
    if let Some(p) = Power::of(r) {
        fields["power"] = json!(p);
    }
    canonical_hash(&fields).expect("plain JSON always serializes")
}
/// None for a robot with no calibration; Some(true) when its calibrated fields were edited
/// after the profile was applied ("modified since calibration").
pub fn modified(r: &Robot) -> Option<bool> {
    r.calibration
        .as_ref()
        .map(|c| c.fingerprint != fingerprint(r))
}
/// The plain-language label for a robot's calibration state.
pub fn label(r: &Robot) -> String {
    match &r.calibration {
        None => "Uncalibrated · builder values".into(),
        Some(c) => format!(
            "{:?} · profile {}{}{}",
            c.status,
            c.id,
            if c.synthetic {
                " · synthetic data"
            } else {
                ""
            },
            if modified(r) == Some(true) {
                " · modified since calibration"
            } else {
                ""
            }
        ),
    }
}

/// A duration with an optional spread, in ticks, split into a fixed part written to a tick
/// field and a per-attempt distribution written to a `Variation` field.
///
/// - no spread: everything in the fixed part (or a `Fixed` distribution when there is no
///   fixed field);
/// - `Range`: the fixed part is the low end, the distribution `Uniform` over the rest;
/// - `Sd`: the fixed part is `max(floor, mean − 2 sd)`, the distribution `Normal` with the
///   remaining mean and the stated sd, clamped at two standard deviations (and at 0). When the
///   floor or 0 raises the lower bound the clamp is uneven and the engine's mean is above the
///   stated one; [`engine_mean`] gives it and the report says so.
fn split(
    mean: f64,
    spread: Option<&Uncertainty>,
    fixed_field: bool,
    floor: f64,
) -> (f64, Option<Variation>) {
    let f = |x: f64| x as f32;
    match spread {
        Some(Uncertainty::Range { low, high }) if ticks(*high) > ticks(*low) => {
            let (lo, hi) = (ticks(*low), ticks(*high));
            if fixed_field {
                let base = lo.max(floor);
                (
                    base,
                    (hi > base).then(|| Variation::Uniform {
                        min: 0.,
                        max: f(hi - base),
                    }),
                )
            } else {
                (
                    0.,
                    Some(Variation::Uniform {
                        min: f(lo.max(floor)),
                        max: f(hi),
                    }),
                )
            }
        }
        Some(Uncertainty::Sd { sd }) if *sd * HZ > 0. => {
            let (m, s) = (mean * HZ, sd * HZ);
            let base = if fixed_field {
                (m - 2. * s).round().max(floor)
            } else {
                0.
            };
            let rest = m - base;
            let min = (rest - 2. * s).max(if fixed_field { 0. } else { floor });
            (
                base,
                Some(Variation::Normal {
                    mean: f(rest.max(min)),
                    sd: f(s),
                    min: f(min),
                    max: f((rest + 2. * s).max(min)),
                }),
            )
        }
        _ if fixed_field => (ticks(mean).max(floor), None),
        _ => (
            0.,
            Some(Variation::Fixed {
                value: f(ticks(mean)),
            }),
        ),
    }
}
fn spread_text(u: &Uncertainty) -> String {
    match u {
        Uncertainty::Range { .. } => {
            "range used as a uniform per-attempt draw between low and high".into()
        }
        Uncertainty::Sd { .. } => {
            "sd used as a normal per-attempt draw clamped at two standard deviations".into()
        }
    }
}
const RECORDED: &str = "recorded only: this engine field holds a single value";

struct Ctx<'a> {
    p: &'a Profile,
    r: Robot,
    applied: Vec<Applied>,
    skipped: Vec<Skipped>,
    derived: Vec<Derived>,
    notes: Vec<String>,
}
impl Ctx<'_> {
    fn get(&self, name: &str) -> Option<(Quantity, Si)> {
        let q = self.p.get(name)?.clone();
        let si = to_si(name, &q).ok()?;
        Some((q, si))
    }
    fn skip(&mut self, name: &str, reason: impl Into<String>) {
        if self.p.get(name).is_some() || (name == "accel_curve" && self.p.curve().is_some()) {
            self.skipped.push(Skipped {
                quantity: name.into(),
                reason: reason.into(),
            });
        }
    }
    /// Records a scalar quantity as applied.
    #[allow(clippy::too_many_arguments)]
    fn applied(
        &mut self,
        name: &str,
        q: &Quantity,
        si: f64,
        field: &str,
        effective: Value,
        effective_si: f64,
        uncertainty: Option<String>,
        note: Option<String>,
    ) {
        let spec = spec_of(name).expect("known quantity");
        self.applied.push(Applied {
            quantity: name.into(),
            entered: json!(q.value),
            unit: q.unit.clone(),
            si: json!(si),
            si_unit: spec.dim.si().into(),
            field: field.into(),
            effective,
            effective_si: json!(effective_si),
            quantized: (effective_si - si).abs() > 1e-9 * si.abs().max(1.),
            provenance: q.provenance,
            source: q.source.clone(),
            uncertainty: uncertainty.or_else(|| q.uncertainty.as_ref().map(|_| RECORDED.into())),
            note,
        });
    }
    /// Writes a plain scalar after a robot-dependent check. `write` returns the effective
    /// engine value in SI.
    fn scalar(
        &mut self,
        name: &str,
        field: &str,
        check: impl FnOnce(&Robot, f64) -> Option<String>,
        write: impl FnOnce(&mut Robot, f64) -> (Value, f64),
    ) {
        let Some((q, si)) = self.get(name) else {
            return;
        };
        let spec = spec_of(name).expect("known quantity");
        let engine = if spec.ticks {
            ticks(si.value)
        } else {
            si.value
        };
        if let Some(reason) = check(&self.r, engine) {
            return self.skip(name, reason);
        }
        let (effective, effective_si) = write(&mut self.r, engine);
        self.applied(
            name,
            &q,
            si.value,
            field,
            effective,
            effective_si,
            None,
            None,
        );
    }
    fn reliability(&mut self) -> &mut Reliability {
        self.r.reliability.get_or_insert_with(|| {
            serde_json::from_value(json!({})).expect("every reliability field is optional")
        })
    }
}

fn missing(r: &Robot, action: Action, part: &str) -> Option<String> {
    (!r.can(action)).then(|| {
        format!(
            "{} has no {part} (equipment switched off or no arm), so the engine would never use this value",
            r.id
        )
    })
}
const NO_EQUIPMENT: &str =
    "the robot has no equipment block, which is where the engine keeps this field; add equipment in the builder first";

/// Writes a validated profile into a copy of `robot`. Refuses an invalid profile. Applying the
/// same profile twice gives the same robot.
pub fn apply(profile: &Profile, robot: &Robot) -> Result<(Robot, ApplyReport)> {
    let checked = check(profile)?;
    let mut c = Ctx {
        p: profile,
        r: robot.clone(),
        applied: vec![],
        skipped: vec![],
        derived: vec![],
        notes: vec![],
    };
    let hz = |n: f64| n / HZ;

    // Chassis and drive limits.
    c.scalar(
        "mass",
        "profile.mass",
        |_, _| None,
        |r, v| {
            r.profile.mass = v as f32;
            (json!(r.profile.mass), widen(r.profile.mass))
        },
    );
    for (k, name) in ["com_x", "com_y", "com_z"].into_iter().enumerate() {
        c.scalar(
            name,
            &format!("profile.com[{k}]"),
            |r, v| {
                (v.abs() >= f64::from(r.profile.size[k]) / 2.).then(|| {
                    format!(
                        "{v} m is not inside the frame: the engine requires |com| < size/2 = {} m",
                        r.profile.size[k] / 2.
                    )
                })
            },
            |r, v| {
                // An absent centre of mass is the frame centre, so the other components keep
                // their effective value of 0.
                let com = r.profile.com.get_or_insert([0.; 3]);
                com[k] = v as f32;
                (json!(com[k]), widen(com[k]))
            },
        );
    }
    c.scalar(
        "max_speed",
        "profile.speed",
        |r, v| {
            r.route
                .iter()
                .position(|w| f64::from(w.speed) > v)
                .map(|j| {
                    format!(
                        "route waypoint {j} drives at {} m/s, above the new top speed; edit the route first",
                        r.route[j].speed
                    )
                })
        },
        |r, v| {
            r.profile.speed = v as f32;
            (json!(r.profile.speed), widen(r.profile.speed))
        },
    );
    c.scalar(
        "max_yaw_rate",
        "profile.yaw_rate",
        |_, _| None,
        |r, v| {
            r.profile.yaw_rate = v as f32;
            (json!(r.profile.yaw_rate), widen(r.profile.yaw_rate))
        },
    );
    c.scalar(
        "traction",
        "profile.grip",
        |_, _| None,
        |r, v| {
            r.profile.grip = v as f32;
            (json!(r.profile.grip), widen(r.profile.grip))
        },
    );
    drivetrain(&mut c);

    // Mechanisms.
    c.scalar(
        "storage.capacity",
        "profile.capacity",
        |r, v| {
            (v < r.preload as f64).then(|| {
                format!(
                    "the robot starts with {} preloaded pieces, more than {v}",
                    r.preload
                )
            })
        },
        |r, v| {
            r.profile.capacity = v as usize;
            (json!(r.profile.capacity), v)
        },
    );
    c.scalar(
        "intake.acquire_time",
        "profile.pickup_ticks",
        |r, _| missing(r, Action::Intake, "intake"),
        |r, n| {
            r.profile.pickup_ticks = n as u32;
            (json!(n), hz(n))
        },
    );
    let batch = c.r.profile.pickup_batch.unwrap_or(1);
    if batch > 1 {
        if let Some(a) = c
            .applied
            .iter_mut()
            .find(|a| a.quantity == "intake.acquire_time")
        {
            a.note = Some(format!(
                "the robot picks up to {batch} pieces per interval (profile.pickup_batch), so the \
                 engine's intake is busy this long per batch, not per piece"
            ));
        }
    }
    c.scalar(
        "intake.success",
        "reliability.intake_success",
        |r, _| missing(r, Action::Intake, "intake"),
        |r, v| set_reliability(r, |x| x.intake_success = Some(v as f32), v),
    );
    c.scalar(
        "intake.retry_delay",
        "reliability.intake_retry_ticks",
        |r, _| missing(r, Action::Intake, "intake"),
        |r, n| {
            set_reliability(r, |x| x.intake_retry_ticks = Some(n as u32), n);
            (json!(n), hz(n))
        },
    );
    transfer(&mut c);
    shooter(&mut c);
    arm(&mut c);
    c.scalar(
        "placement.success",
        "reliability.place_success",
        |r, _| missing(r, Action::Place, "placement arm"),
        |r, v| set_reliability(r, |x| x.place_success = Some(v as f32), v),
    );
    c.scalar(
        "climb.success",
        "reliability.climb_success",
        |r, _| missing(r, Action::Climb, "climber"),
        |r, v| set_reliability(r, |x| x.climb_success = Some(v as f32), v),
    );
    c.scalar(
        "recovery.time",
        "reliability.recovery_ticks",
        |_, _| None,
        |r, n| {
            set_reliability(r, |x| x.recovery_ticks = Some(n as u32), n);
            (json!(n), hz(n))
        },
    );
    jam_recovery(&mut c);

    // Order the report as the profile lists its quantities.
    let order: Vec<&str> = profile
        .entries()
        .into_iter()
        .map(|(n, _)| n)
        .chain(std::iter::once("accel_curve"))
        .collect();
    let rank = |name: &str| order.iter().position(|n| *n == name).unwrap_or(usize::MAX);
    c.applied.sort_by_key(|a| rank(&a.quantity));
    c.skipped.sort_by_key(|s| rank(&s.quantity));

    if let Some(d) = &c.r.drivetrain {
        anyhow::ensure!(
            d.valid(),
            "E_CAL_APPLY the drivetrain block would be invalid"
        );
    }
    if let Some(x) = &c.r.reliability {
        anyhow::ensure!(
            x.valid(),
            "E_CAL_APPLY the reliability block would be invalid"
        );
    }
    let mut tally = [0u32; 4];
    for a in &c.applied {
        tally[a.provenance as usize] += 1;
    }
    let [measured, fitted, estimated, defaults] = tally;
    let own = [measured, fitted, estimated, defaults];
    let mut earlier = None;
    let calibration = if c.applied.is_empty() {
        c.r = robot.clone();
        c.derived.clear();
        c.notes
            .push("Nothing could be applied, so the robot was left unchanged.".into());
        None
    } else {
        c.r.calibration = None;
        let (counts, synthetic) = merge(robot.calibration.as_ref(), &checked.hash, own);
        let synthetic = synthetic || checked.synthetic;
        if counts != own || synthetic != checked.synthetic {
            earlier = robot.calibration.clone();
        }
        let [measured, fitted, estimated, defaults] = counts;
        let reference = CalibrationRef {
            id: profile.id.clone(),
            hash: checked.hash.clone(),
            status: status(measured, fitted, estimated, defaults),
            measured,
            fitted,
            estimated,
            defaults,
            synthetic,
            fingerprint: fingerprint(&c.r),
        };
        debug_assert!(reference.valid());
        c.r.calibration = Some(reference.clone());
        if let Some(e) = &earlier {
            c.notes.push(format!(
                "{} already carried calibration reference {} ({}). Values this profile does not \
                 write may still come from it, so the new reference also counts its quantities \
                 and keeps its synthetic mark: the robot is {:?}{}. To calibrate from this \
                 profile alone, apply it to a robot with builder values.",
                robot.id,
                e.id,
                label(robot),
                reference.status,
                if reference.synthetic {
                    " · synthetic data"
                } else {
                    ""
                }
            ));
        }
        Some(reference)
    };
    let synthetic_text = "; SYNTHETIC test data, not a real robot";
    let summary = match (&calibration, &earlier) {
        (None, _) => format!(
            "Nothing from profile {} applies to {}.",
            profile.id, robot.id
        ),
        (Some(cal), None) => format!(
            "{} of {} quantities applied to {} ({:?}: {measured} measured, {fitted} fitted, \
             {estimated} estimated, {defaults} default){}. A calibration status describes where \
             the numbers came from, not how accurate the simulation is.",
            c.applied.len(),
            c.applied.len() + c.skipped.len(),
            robot.id,
            cal.status,
            if cal.synthetic { synthetic_text } else { "" }
        ),
        (Some(cal), Some(e)) => format!(
            "{} of {} quantities applied to {} ({measured} measured, {fitted} fitted, \
             {estimated} estimated, {defaults} default); with {} still counted for its other \
             values the robot is {:?} ({} measured, {} fitted, {} estimated, {} default){}. A \
             calibration status describes where the numbers came from, not how accurate the \
             simulation is.",
            c.applied.len(),
            c.applied.len() + c.skipped.len(),
            robot.id,
            if e.hash == checked.hash {
                "the earlier calibration already counted in its reference".to_string()
            } else {
                format!("the earlier calibration {}", e.id)
            },
            cal.status,
            cal.measured,
            cal.fitted,
            cal.estimated,
            cal.defaults,
            if cal.synthetic { synthetic_text } else { "" }
        ),
    };
    let report = ApplyReport {
        profile: profile.id.clone(),
        hash: checked.hash,
        robot: robot.id.clone(),
        synthetic: checked.synthetic,
        applied: c.applied,
        skipped: c.skipped,
        derived: c.derived,
        notes: c.notes,
        calibration,
        earlier,
        summary,
    };
    Ok((c.r, report))
}

/// Counts and synthetic mark of the reference written over `prior`, from this profile's own
/// counts.
///
/// A robot's values that a profile does not write keep whatever an earlier calibration put
/// there, and a `CalibrationRef` lists counts only, not which fields they cover. So:
/// - no earlier reference: this profile's counts;
/// - a reference to this same profile (same hash): the larger of each count, so applying a
///   profile again changes nothing and an earlier calibration already counted stays counted;
/// - a reference to another profile: the sum of each count.
///
/// Each count is capped at 64, so four categories stay within the 256 `CalibrationRef::valid`
/// allows (one profile has at most 35 quantities, so the cap never hides a category).
///
/// The synthetic mark is kept in both cases. The status computed from these counts has every
/// provenance either reference had, so a later Measured value never hides earlier synthetic,
/// Estimated or Default ones. Counts may overstate (an earlier value may since have been
/// overwritten); they never understate.
fn merge(prior: Option<&CalibrationRef>, hash: &str, own: [u32; 4]) -> ([u32; 4], bool) {
    let Some(p) = prior else {
        return (own, false);
    };
    let before = [p.measured, p.fitted, p.estimated, p.defaults];
    let same = p.hash == hash;
    let counts = std::array::from_fn(|k| {
        if same {
            own[k].max(before[k])
        } else {
            own[k].saturating_add(before[k])
        }
        .min(64)
    });
    (counts, p.synthetic)
}

/// The engine blocks the shooter for the jam time plus `recovery.time` after every feed jam
/// (`sim::reliability`), so a jam time timed until the next shot was possible would count the
/// recovery twice. Says so on whichever of the two this profile wrote.
fn jam_recovery(c: &mut Ctx) {
    let Some(x) = c.r.reliability.as_ref() else {
        return;
    };
    let (Some(jam), Some(n)) = (x.jam_ticks.as_ref(), x.recovery_ticks.filter(|n| *n > 0)) else {
        return;
    };
    let total = (engine_mean(jam) + f64::from(n)) / HZ;
    let recovery = f64::from(n) / HZ;
    let add = |a: &mut Applied, text: String| {
        a.note = Some(match a.note.take() {
            Some(before) => format!("{before}; {text}"),
            None => text,
        });
    };
    for a in &mut c.applied {
        match a.quantity.as_str() {
            "shooter.jam_time" => add(
                a,
                format!(
                    "the engine adds recovery.time ({recovery} s) after every jam, so a jam blocks \
                     the shooter about {total} s in all; if this jam time was timed until the \
                     next shot was possible, it already includes the recovery: subtract \
                     recovery.time from it"
                ),
            ),
            "recovery.time" => add(
                a,
                format!(
                    "also added after every feed jam, on top of the jam time: a jam blocks the \
                     shooter about {total} s in all"
                ),
            ),
            _ => {}
        }
    }
}

fn set_reliability(r: &mut Robot, edit: impl FnOnce(&mut Reliability), si: f64) -> (Value, f64) {
    let x = r.reliability.get_or_insert_with(|| {
        serde_json::from_value(json!({})).expect("every reliability field is optional")
    });
    edit(x);
    (json!(si as f32), widen(si as f32))
}

fn drivetrain(c: &mut Ctx) {
    if Power::of(&c.r).is_some() {
        c.notes.push(format!(
            "{} drives on its battery and motors, so the calibrated drive figures are stored but not used until that is switched off",
            c.r.id
        ));
    }
    let curve = c.p.curve().cloned();
    let curve_points = curve.as_ref().and_then(|k| curve_si(k).ok());
    let has_force = c.p.get("max_force").is_some();
    let created = c.r.drivetrain.is_none() && (has_force || curve_points.is_some());
    if created {
        let a0 = curve_points.as_ref().map_or(0., |p| p[0][1]);
        let mass = f64::from(c.r.profile.mass);
        // max_force is required by the model even when a curve replaces it.
        let placeholder = (a0 * mass).round().clamp(10., 5000.);
        c.r.drivetrain = Some(Drivetrain {
            max_force: placeholder as f32,
            free_speed: None,
            accel_curve: None,
            reference_mass: None,
            brake_decel: None,
            yaw_accel: None,
            response_ticks: None,
            yaw_response_ticks: None,
        });
        if !has_force {
            c.derived.push(Derived {
                field: "drivetrain.max_force".into(),
                value: json!(placeholder),
                reason: "required by the force-limited model; not read while accel_curve is \
                         present. Standstill acceleration times the robot's mass"
                    .into(),
            });
        }
        c.notes.push(format!(
            "{} now uses the force-limited drivetrain (FIDELITY_SPEC 2.1): profile.accel ({} m/s^2) \
             is no longer read, and unmentioned drivetrain fields keep the model's defaults \
             (constant force, brake at the standstill acceleration, yaw acceleration 12 rad/s^2, \
             no delay).",
            c.r.id, c.r.profile.accel
        ));
    }
    let legacy = "the robot uses the legacy drivetrain, which has no such field; supply max_force \
                  or accel_curve in the same profile to move it to the force-limited model";
    if let (Some(k), Some(points)) = (&curve, &curve_points) {
        match c.r.drivetrain.as_mut() {
            None => c.skip("accel_curve", legacy),
            Some(d) => {
                let reference = c.r.profile.mass;
                let mut next = d.clone();
                next.accel_curve =
                    Some(points.iter().map(|[v, a]| [*v as f32, *a as f32]).collect());
                next.reference_mass = Some(reference);
                if next.valid() {
                    *d = next;
                    c.derived.push(Derived {
                        field: "drivetrain.reference_mass".into(),
                        value: json!(reference),
                        reason: if c.p.get("mass").is_some() {
                            "the profile's mass: the curve is taken as measured at that mass"
                        } else {
                            "the robot's mass: the profile lists no mass, so the curve is taken as \
                             measured at the mass the robot model already has"
                        }
                        .into(),
                    });
                    c.applied.push(Applied {
                        quantity: "accel_curve".into(),
                        entered: json!(k.points),
                        unit: format!("{}, {}", k.unit[0], k.unit[1]),
                        si: json!(points),
                        si_unit: "m/s, m/s^2".into(),
                        field: "drivetrain.accel_curve".into(),
                        effective: json!(d.accel_curve),
                        effective_si: json!(d.accel_curve),
                        quantized: false,
                        provenance: k.provenance,
                        source: k.source.clone(),
                        uncertainty: None,
                        note: Some(
                            "replaces the force line; max_force and free_speed are not read while it is present"
                                .into(),
                        ),
                    });
                } else {
                    c.skip(
                        "accel_curve",
                        "the curve would make the drivetrain block invalid",
                    );
                }
            }
        }
    }
    if created && !has_force && !c.applied.iter().any(|a| a.quantity == "accel_curve") {
        // Nothing the profile lists moves the robot to the force model after all.
        c.r.drivetrain = None;
        c.derived.clear();
        c.notes.clear();
    }
    let force = |name: &'static str, field: &'static str| (name, field);
    for (name, field) in [
        force("max_force", "drivetrain.max_force"),
        force("free_speed", "drivetrain.free_speed"),
        force("brake_decel", "drivetrain.brake_decel"),
        force("yaw_accel", "drivetrain.yaw_accel"),
        force("response_delay", "drivetrain.response_ticks"),
        force("yaw_response_delay", "drivetrain.yaw_response_ticks"),
    ] {
        if c.r.drivetrain.is_none() {
            c.skip(name, legacy);
            continue;
        }
        let curve_kept =
            c.r.drivetrain
                .as_ref()
                .is_some_and(|d| d.accel_curve.is_some());
        c.scalar(
            name,
            field,
            |_, _| None,
            |r, v| {
                let d = r.drivetrain.as_mut().expect("checked above");
                let f = v as f32;
                match name {
                    "max_force" => d.max_force = f,
                    "free_speed" => d.free_speed = Some(f),
                    "brake_decel" => d.brake_decel = Some(f),
                    "yaw_accel" => d.yaw_accel = Some(f),
                    "response_delay" => d.response_ticks = Some(v as u32),
                    _ => d.yaw_response_ticks = Some(v as u32),
                }
                if name.ends_with("delay") {
                    (json!(v), v / HZ)
                } else {
                    (json!(f), widen(f))
                }
            },
        );
        if curve_kept && matches!(name, "max_force" | "free_speed") {
            if let Some(a) = c.applied.iter_mut().find(|a| a.quantity == name) {
                a.note = Some(
                    "written, but the robot's accel_curve replaces the force line, so the engine does not read it"
                        .into(),
                );
            }
        }
    }
}

fn transfer(c: &mut Ctx) {
    let Some((q, si)) = c.get("transfer.delay") else {
        c.skip(
            "transfer.delay_sd",
            "needs transfer.delay in the same profile",
        );
        return;
    };
    if let Some(reason) = missing(&c.r, Action::Intake, "intake") {
        c.skip("transfer.delay", reason.clone());
        c.skip("transfer.delay_sd", reason);
        return;
    }
    let sd = c.get("transfer.delay_sd");
    let spread = match &sd {
        Some((_, s)) => Some(Uncertainty::Sd { sd: s.value }),
        None => si.uncertainty.clone(),
    };
    let with_base = c.r.equipment.is_some();
    let (base, variation) = split(si.value, spread.as_ref(), with_base, 0.);
    if variation.as_ref().is_some_and(|v| !v.within(0., 600.)) || base > 6000. {
        let reason = "the handoff time and its spread do not fit the engine's ranges (fixed part \
                      at most 6000 ticks, per-piece extra 0 to 600 ticks)";
        c.skip("transfer.delay", reason);
        c.skip("transfer.delay_sd", reason);
        return;
    }
    let effective = base + variation.as_ref().map_or(0., engine_mean);
    let mut fields = vec![];
    if let Some(e) = c.r.equipment.as_mut() {
        e.transfer_ticks = base as u32;
        fields.push("equipment.transfer_ticks");
    }
    let cleared = variation.is_none()
        && c.r
            .reliability
            .as_ref()
            .is_some_and(|x| x.transfer_delay.is_some());
    if variation.is_some() || cleared {
        c.reliability().transfer_delay = variation.clone();
        fields.push("reliability.transfer_delay");
    }
    let how = spread.as_ref().map(|u| {
        format!(
            "{}{}",
            spread_text(u),
            if sd.is_some() {
                " (sd from transfer.delay_sd)"
            } else {
                ""
            }
        )
    });
    let note = Some(format!(
        "fixed {base} ticks{}{}{}",
        variation
            .as_ref()
            .map_or(String::new(), |v| format!(" plus per-piece {}", json!(v))),
        if cleared {
            "; the robot's earlier per-piece extra delay was removed because this profile states the whole handoff time"
        } else {
            ""
        },
        mean_note(si.value, effective, spread.as_ref(), variation.as_ref())
            .map_or(String::new(), |m| format!("; {m}"))
    ));
    c.applied(
        "transfer.delay",
        &q,
        si.value,
        &fields.join(" + "),
        json!({"transfer_ticks": with_base.then_some(base), "transfer_delay": variation}),
        effective / HZ,
        how,
        note,
    );
    if let Some((qs, s)) = sd {
        c.applied(
            "transfer.delay_sd",
            &qs,
            s.value,
            "reliability.transfer_delay",
            json!(variation),
            s.value,
            None,
            Some("used as the sd of transfer.delay".into()),
        );
    }
}

fn shooter(c: &mut Ctx) {
    let no_shooter = missing(&c.r, Action::Fire, "shooter");
    if let Some(reason) = no_shooter {
        for name in Shooter::NAMES {
            c.skip(name, reason.clone());
        }
        return;
    }
    if let Some((q, si)) = c.get("shooter.rate") {
        let lanes = c.r.profile.lanes.unwrap_or(1);
        match crate::experiment::parameters::shot_setting(lanes, si.value) {
            Err(e) => c.skip("shooter.rate", format!("{e:#}")),
            Ok((n, effective)) => {
                c.r.profile.fire_ticks = n;
                c.applied(
                    "shooter.rate",
                    &q,
                    si.value,
                    "profile.fire_ticks",
                    json!(n),
                    effective,
                    None,
                    Some(format!(
                        "{lanes} lane(s) per volley every {n} ticks (100 × lanes ÷ rate, rounded)"
                    )),
                );
            }
        }
    }
    c.scalar(
        "shooter.exit_speed",
        "profile.launch",
        |_, _| None,
        |r, v| {
            r.profile.launch = v as f32;
            (json!(r.profile.launch), widen(r.profile.launch))
        },
    );
    c.scalar(
        "shooter.elevation",
        "profile.elevation",
        |_, _| None,
        |r, v| {
            r.profile.elevation = v as f32;
            (json!(r.profile.elevation), widen(r.profile.elevation))
        },
    );
    c.scalar(
        "shooter.speed_sd",
        "reliability.shot_speed_sd",
        |_, _| None,
        |r, v| set_reliability(r, |x| x.shot_speed_sd = Some(v as f32), v),
    );
    c.scalar(
        "shooter.yaw_sd",
        "reliability.shot_yaw_sd",
        |_, _| None,
        |r, v| set_reliability(r, |x| x.shot_yaw_sd = Some(v as f32), v),
    );
    c.scalar(
        "shooter.elevation_spread",
        "equipment.elevation_spread",
        |r, _| r.equipment.is_none().then(|| NO_EQUIPMENT.into()),
        |r, v| {
            let e = r.equipment.as_mut().expect("checked");
            e.elevation_spread = v as f32;
            (json!(e.elevation_spread), widen(e.elevation_spread))
        },
    );
    c.scalar(
        "shooter.spinup",
        "equipment.spinup_ticks",
        |r, _| r.equipment.is_none().then(|| NO_EQUIPMENT.into()),
        |r, n| {
            r.equipment.as_mut().expect("checked").spinup_ticks = Some(n as u32);
            (json!(n), n / HZ)
        },
    );
    if let Some((q, si)) = c.get("shooter.jam_time") {
        let (_, v) = split(si.value, si.uncertainty.as_ref(), false, 1.);
        let v = v.expect("no fixed field gives a distribution");
        if v.within(1., 1000.) {
            let how = si.uncertainty.as_ref().map(spread_text);
            c.reliability().jam_ticks = Some(v.clone());
            c.applied(
                "shooter.jam_time",
                &q,
                si.value,
                "reliability.jam_ticks",
                json!(v),
                engine_mean(&v) / HZ,
                how,
                mean_note(si.value, engine_mean(&v), si.uncertainty.as_ref(), Some(&v)),
            );
        } else {
            c.skip(
                "shooter.jam_time",
                "the jam time and its spread do not fit the engine range of 1 to 1000 ticks",
            );
        }
    }
    if let Some((_, si)) = c.get("shooter.jam_chance") {
        let blocked = si.value > 0.
            && c.r
                .reliability
                .as_ref()
                .is_none_or(|x| x.jam_ticks.is_none());
        c.scalar(
            "shooter.jam_chance",
            "reliability.jam_chance",
            |_, _| {
                blocked.then(|| {
                    "a jam chance above 0 needs a jam time: add shooter.jam_time to the profile"
                        .into()
                })
            },
            |r, v| set_reliability(r, |x| x.jam_chance = Some(v as f32), v),
        );
    }
}

/// Writes the shared arm time: `arm.ticks` plus the per-attempt `reliability.arm_delay`. A time
/// stated without spread owns the whole arm time, so an earlier extra delay is removed.
/// Returns the field description and whether an earlier extra was removed.
fn arm_write(c: &mut Ctx, base: f64, variation: &Option<Variation>) -> (String, bool) {
    c.r.arm.as_mut().expect("checked by the caller").ticks = base as u32;
    let cleared = variation.is_none()
        && c.r
            .reliability
            .as_ref()
            .is_some_and(|x| x.arm_delay.is_some());
    let mut field = "arm.ticks".to_string();
    if variation.is_some() || cleared {
        c.reliability().arm_delay = variation.clone();
        field.push_str(" + reliability.arm_delay");
    }
    (field, cleared)
}
/// Nominal arm time in ticks: the fixed part plus the stated mean of the extra.
fn arm_nominal(base: f64, variation: &Option<Variation>) -> f64 {
    base + variation.as_ref().map_or(0., |v| f64::from(v.nominal()))
}
/// The engine's mean arm time in ticks: the fixed part plus [`engine_mean`] of the extra.
fn arm_effective(base: f64, variation: &Option<Variation>) -> f64 {
    base + variation.as_ref().map_or(0., engine_mean)
}
const ARM_RANGE: &str = "the arm time and its spread do not fit the engine's ranges (arm 1 to \
                         6000 ticks, per-attempt extra 0 to 600 ticks)";

/// Placement and climb share one arm time in the engine (`arm.ticks`, and `reliability.arm_delay`
/// which applies to every placement and climb attempt). `placement.time` is written first;
/// `climb.time` is then applied only when it states the same nominal time, otherwise skipped.
/// Without `placement.time`, `climb.time` owns the arm time the same way.
fn arm(c: &mut Ctx) {
    let mut written: Option<(f64, Option<Variation>)> = None;
    if let Some((q, si)) = c.get("placement.time") {
        if let Some(reason) = missing(&c.r, Action::Place, "placement arm") {
            c.skip("placement.time", reason.clone());
            c.skip("placement.time_sd", reason);
        } else {
            let sd = c.get("placement.time_sd");
            let spread = match &sd {
                Some((_, s)) => Some(Uncertainty::Sd { sd: s.value }),
                None => si.uncertainty.clone(),
            };
            let (base, variation) = split(si.value, spread.as_ref(), true, 1.);
            if base > 6000. || variation.as_ref().is_some_and(|v| !v.within(0., 600.)) {
                c.skip("placement.time", ARM_RANGE);
                c.skip("placement.time_sd", ARM_RANGE);
            } else {
                let (field, cleared) = arm_write(c, base, &variation);
                let effective = arm_effective(base, &variation);
                let how = spread.as_ref().map(spread_text);
                let note = [
                    Some("the engine has one arm time for placing and climbing".to_string()),
                    cleared.then(|| {
                        "the robot's earlier per-attempt extra arm delay was removed".to_string()
                    }),
                    mean_note(si.value, effective, spread.as_ref(), variation.as_ref()),
                ];
                c.applied(
                    "placement.time",
                    &q,
                    si.value,
                    &field,
                    json!({"arm_ticks": base, "arm_delay": variation}),
                    effective / HZ,
                    how,
                    Some(note.into_iter().flatten().collect::<Vec<_>>().join("; ")),
                );
                if let Some((qs, s)) = sd {
                    c.applied(
                        "placement.time_sd",
                        &qs,
                        s.value,
                        "reliability.arm_delay",
                        json!(variation),
                        s.value,
                        None,
                        Some("used as the sd of placement.time".into()),
                    );
                }
                written = Some((base, variation));
            }
        }
    } else {
        c.skip(
            "placement.time_sd",
            "needs placement.time in the same profile",
        );
    }
    let Some((q, si)) = c.get("climb.time") else {
        return;
    };
    if let Some(reason) = missing(&c.r, Action::Climb, "climber") {
        return c.skip("climb.time", reason);
    }
    match written {
        Some((base, variation)) => {
            let nominal = arm_nominal(base, &variation);
            if (ticks(si.value) - nominal).abs() > 0.5 {
                return c.skip(
                    "climb.time",
                    format!(
                        "the engine has one arm time for placing and climbing; placement.time \
                         already set it to a nominal {} s and climb.time is {} s",
                        nominal / HZ,
                        si.value
                    ),
                );
            }
            c.applied(
                "climb.time",
                &q,
                si.value,
                "arm.ticks + reliability.arm_delay (already written by placement.time)",
                json!({"arm_ticks": base, "arm_delay": variation}),
                arm_effective(base, &variation) / HZ,
                None,
                Some(
                    "the engine has one arm time for placing and climbing; placement.time already \
                     set it to this nominal time, so nothing more was written"
                        .into(),
                ),
            );
        }
        None => {
            let spread = si.uncertainty.clone();
            let (base, variation) = split(si.value, spread.as_ref(), true, 1.);
            if base > 6000. || variation.as_ref().is_some_and(|v| !v.within(0., 600.)) {
                return c.skip("climb.time", ARM_RANGE);
            }
            let (field, cleared) = arm_write(c, base, &variation);
            let effective = arm_effective(base, &variation);
            let note = [
                Some(
                    "the engine has one arm time for placing and climbing, so this also sets the \
                     placement time"
                        .to_string(),
                ),
                cleared.then(|| {
                    "the robot's earlier per-attempt extra arm delay was removed".to_string()
                }),
                mean_note(si.value, effective, spread.as_ref(), variation.as_ref()),
            ];
            c.applied(
                "climb.time",
                &q,
                si.value,
                &field,
                json!({"arm_ticks": base, "arm_delay": variation}),
                effective / HZ,
                spread.as_ref().map(spread_text),
                Some(note.into_iter().flatten().collect::<Vec<_>>().join("; ")),
            );
        }
    }
}

/// Mean of the engine's per-attempt draw from `v`, in ticks, before each draw is rounded to a
/// whole tick: the value of a `Fixed`, the midpoint of a `Uniform`, and for a `Normal` the mean
/// of the clamped draw. The engine clamps (it does not truncate) a normal at `min` and `max`,
/// so bounds that are not symmetric about the mean move the mean toward the farther bound. The
/// engine's normal is the sum of six uniforms (`sim::random::normal`), so that mean is
/// integrated over the same (Irwin-Hall) density. Symmetric bounds give the stated mean exactly.
pub fn engine_mean(v: &Variation) -> f64 {
    let Variation::Normal { mean, sd, min, max } = *v else {
        return f64::from(v.nominal());
    };
    let (m, s, lo, hi) = (
        f64::from(mean),
        f64::from(sd),
        f64::from(min),
        f64::from(max),
    );
    if s == 0. || ((m - lo) - (hi - m)).abs() <= 1e-4 * s.max(1.) {
        return m;
    }
    // Irwin-Hall density of the sum of six uniforms on [0, 6].
    const C6: [f64; 7] = [1., 6., 15., 20., 15., 6., 1.];
    let density = |x: f64| -> f64 {
        (0..=(x.floor() as usize).min(6))
            .map(|k| {
                let sign = if k % 2 == 0 { 1. } else { -1. };
                sign * C6[k] * (x - k as f64).powi(5)
            })
            .sum::<f64>()
            / 120.
    };
    let n = 60_000;
    let h = 6. / f64::from(n);
    (0..n)
        .map(|i| {
            let x = (f64::from(i) + 0.5) * h;
            density(x) * (m + s * std::f64::consts::SQRT_2 * (x - 3.)).clamp(lo, hi)
        })
        .sum::<f64>()
        * h
}

/// A note when the engine's mean time differs from the stated value: a `Range` draws
/// uniformly, so its mean is the range midpoint (noted beyond half a tick); an `Sd` clamped
/// unevenly has the mean of [`engine_mean`] (noted beyond 0.05 tick).
fn mean_note(
    stated: f64,
    effective_ticks: f64,
    spread: Option<&Uncertainty>,
    v: Option<&Variation>,
) -> Option<String> {
    let off = (effective_ticks - stated * HZ).abs();
    match (spread, v) {
        (Some(Uncertainty::Range { .. }), _) if off > 0.5 => Some(format!(
            "the engine draws uniformly over the range, so its mean time is the range midpoint \
             {} s, not the stated value {stated} s",
            effective_ticks / HZ
        )),
        (Some(Uncertainty::Sd { .. }), Some(Variation::Normal { mean, min, max, .. }))
            if off > 0.05 =>
        {
            Some(format!(
                "the engine clamps each draw to {min} to {max} ticks, which is not symmetric about \
                 the mean of {mean} ticks (a time cannot go below {min}), so the engine's mean \
                 time is {:.4} s, not the stated value {stated} s",
                effective_ticks / HZ
            ))
        }
        _ => None,
    }
}

fn quantity(value: f64, unit: &str, provenance: Provenance) -> Quantity {
    Quantity {
        value: Some(value),
        unit: unit.into(),
        provenance,
        source: None,
        uncertainty: None,
        samples: None,
        conditions: None,
        notes: None,
    }
}
fn spread_of(v: &Variation, base: f64) -> Option<Uncertainty> {
    match *v {
        Variation::Fixed { .. } => None,
        Variation::Uniform { min, max } => Some(Uncertainty::Range {
            low: (base + widen(min)) / HZ,
            high: (base + widen(max)) / HZ,
        }),
        Variation::Normal { sd, .. } => Some(Uncertainty::Sd { sd: widen(sd) / HZ }),
    }
}

/// Id of the source [`export`] adds for a calibration reference the origin does not account
/// for (with `_` appended while the id is taken).
pub const ROBOT_CALIBRATION: &str = "robot-calibration";
/// True for the source [`export`] adds for an unaccounted calibration reference: kind Other, no
/// file hash, id [`ROBOT_CALIBRATION`]. Its values may have been fitted on any file, so
/// `check::independence` cannot show a profile with it independent of a holdout dataset.
pub fn stands_for_calibration(s: &Source) -> bool {
    matches!(s.kind, SourceKind::Other)
        && s.file_sha256.is_none()
        && s.id.trim_end_matches('_') == ROBOT_CALIBRATION
}

/// The robot's current engine values as a profile. Every value is labeled Default unless
/// `origin` is the profile the robot was calibrated with and the robot has not been edited
/// since: then each quantity that profile wrote keeps its provenance, source, samples and
/// notes, with the value as the engine now holds it (after rounding to ticks).
///
/// Default values are builder values only on a robot with no calibration reference. When the
/// robot carries one that the origin does not fully account for (no origin, another profile, an
/// edited robot, or a reference that also counts an earlier calibration), the notes say the
/// values may come from that calibration, and a source `robot-calibration` describes the
/// reference and carries its synthetic mark, so values fitted on synthetic data stay labeled
/// synthetic wherever the export is applied.
///
/// Quantities with no engine field on this robot (a shooter rate on a robot with no shooter,
/// force-model fields on a legacy drivetrain) are left out. `profile.accel` is not a profile
/// quantity and is not exported.
pub fn export(robot: &Robot, origin: Option<&Profile>) -> Result<Profile> {
    // The origin vouches only for the quantities it actually wrote. The robot is unedited since
    // it was calibrated with `o` and apply is idempotent, so applying `o` again reproduces the
    // robot and its report lists exactly those quantities. A quantity the origin listed but that
    // was skipped (a top speed below a route speed, a conflicting climb time, a missing
    // mechanism) is exported as the builder value it is: Default.
    // `earlier` is true when the origin's reapply reports a reference that also counts an
    // earlier calibration: the values it did not write are then not builder values either.
    let mut earlier = false;
    let origin = match origin {
        Some(o) => {
            let reference = robot.calibration.as_ref();
            let same = reference.is_some_and(|c| Some(&c.hash) == hash(o).ok().as_ref())
                && modified(robot) == Some(false);
            match same.then(|| apply(o, robot)) {
                Some(Ok((again, report))) if json!(again) == json!(robot) => {
                    earlier = report.earlier.is_some();
                    let wrote: HashSet<String> =
                        report.applied.into_iter().map(|a| a.quantity).collect();
                    Some((o, wrote))
                }
                _ => None,
            }
        }
        None => None,
    };
    // The robot's reference, when the origin does not account for every value it describes.
    let unexplained = robot
        .calibration
        .as_ref()
        .filter(|_| origin.is_none() || earlier);
    let id: String = format!("{}-export", robot.id).chars().take(64).collect();
    let marked = |c: &CalibrationRef| {
        if c.synthetic {
            " The export is marked synthetic (source robot-calibration) because that reference is."
        } else {
            ""
        }
    };
    let notes = match (&origin, unexplained) {
        (Some((o, _)), None) => format!(
            "Exported from the robot's engine values. Quantities profile {} wrote keep its \
             provenance; the rest are builder values (Default).",
            o.id
        ),
        (Some((o, _)), Some(c)) => format!(
            "Exported from the robot's engine values. Quantities profile {} wrote keep its \
             provenance. The robot's calibration reference also counts an earlier calibration, \
             so the other values may come from it rather than from the builder; their \
             provenance is not known here, so they are labeled Default.{}",
            o.id,
            marked(c)
        ),
        (None, Some(c)) => format!(
            "Exported from the robot's engine values. The robot carries calibration reference {} \
             ({}); without that profile as an unedited origin it is not known which values it \
             wrote, so every value is labeled Default. They are the robot's current engine \
             values, which may come from that calibration: not builder defaults, and not \
             measurements.{}",
            c.id,
            label(robot),
            marked(c)
        ),
        (None, None) => "Exported from the robot's engine values. Every value is a builder value \
                         (provenance Default), not a measurement."
            .into(),
    };
    let mut p = Profile {
        format: FORMAT.into(),
        version: VERSION,
        id,
        name: format!("Engine values of {}", robot.id),
        robot: Some(robot.id.clone()),
        created: None,
        notes: Some(notes),
        sources: vec![],
        drivetrain: None,
        mechanisms: None,
    };
    let r = robot;
    let q = &r.profile;
    let s = |n: u32| f64::from(n) / HZ;
    let mut put = |name: &str, value: f64, spread: Option<Uncertainty>| -> Result<()> {
        let spec = spec_of(name).expect("known");
        let mut quantity = quantity(value, spec.dim.si(), Provenance::Default);
        quantity.uncertainty = spread;
        p.set(name, quantity)
    };
    put("mass", widen(q.mass), None)?;
    if let Some(com) = q.com {
        for (k, name) in ["com_x", "com_y", "com_z"].into_iter().enumerate() {
            put(name, widen(com[k]), None)?;
        }
    }
    put("max_speed", widen(q.speed), None)?;
    put("max_yaw_rate", widen(q.yaw_rate), None)?;
    put("traction", widen(q.grip), None)?;
    if let Some(d) = &r.drivetrain {
        if d.accel_curve.is_none() {
            put("max_force", widen(d.max_force), None)?;
            if let Some(v) = d.free_speed {
                put("free_speed", widen(v), None)?;
            }
        }
        if let Some(v) = d.brake_decel {
            put("brake_decel", widen(v), None)?;
        }
        if let Some(v) = d.yaw_accel {
            put("yaw_accel", widen(v), None)?;
        }
        if let Some(n) = d.response_ticks {
            put("response_delay", s(n), None)?;
        }
        if let Some(n) = d.yaw_response_ticks {
            put("yaw_response_delay", s(n), None)?;
        }
    }
    put("storage.capacity", q.capacity as f64, None)?;
    let x = r.reliability.as_ref();
    if r.can(Action::Intake) {
        put("intake.acquire_time", s(q.pickup_ticks), None)?;
        if let Some(v) = x.and_then(|x| x.intake_success) {
            put("intake.success", widen(v), None)?;
        }
        if let Some(n) = x.and_then(|x| x.intake_retry_ticks) {
            put("intake.retry_delay", s(n), None)?;
        }
        let base = r.equipment.as_ref().map_or(0, |e| e.transfer_ticks);
        let extra = x.and_then(|x| x.transfer_delay.as_ref());
        if r.equipment.is_some() || extra.is_some() {
            let nominal = f64::from(base) + extra.map_or(0., |v| widen(v.nominal()));
            put(
                "transfer.delay",
                nominal / HZ,
                extra.and_then(|v| spread_of(v, f64::from(base))),
            )?;
        }
    }
    if r.can(Action::Fire) {
        let lanes = f64::from(q.lanes.unwrap_or(1));
        put("shooter.rate", lanes * HZ / f64::from(q.fire_ticks), None)?;
        put("shooter.exit_speed", widen(q.launch), None)?;
        put("shooter.elevation", widen(q.elevation), None)?;
        if let Some(e) = &r.equipment {
            put("shooter.elevation_spread", widen(e.elevation_spread), None)?;
            if let Some(n) = e.spinup_ticks {
                put("shooter.spinup", s(n), None)?;
            }
        }
        if let Some(x) = x {
            if let Some(v) = x.shot_speed_sd {
                put("shooter.speed_sd", widen(v), None)?;
            }
            if let Some(v) = x.shot_yaw_sd {
                put("shooter.yaw_sd", widen(v), None)?;
            }
            if let Some(v) = &x.jam_ticks {
                put(
                    "shooter.jam_time",
                    widen(v.nominal()) / HZ,
                    spread_of(v, 0.),
                )?;
            }
            if let Some(v) = x.jam_chance {
                put("shooter.jam_chance", widen(v), None)?;
            }
        }
    }
    if let Some(arm) = &r.arm {
        let extra = x.and_then(|x| x.arm_delay.as_ref());
        if r.can(Action::Place) {
            let nominal = f64::from(arm.ticks) + extra.map_or(0., |v| widen(v.nominal()));
            put(
                "placement.time",
                nominal / HZ,
                extra.and_then(|v| spread_of(v, f64::from(arm.ticks))),
            )?;
            if let Some(v) = x.and_then(|x| x.place_success) {
                put("placement.success", widen(v), None)?;
            }
        }
        if r.can(Action::Climb) {
            // The extra arm delay applies to climb attempts too.
            let nominal = f64::from(arm.ticks) + extra.map_or(0., |v| widen(v.nominal()));
            put(
                "climb.time",
                nominal / HZ,
                extra.and_then(|v| spread_of(v, f64::from(arm.ticks))),
            )?;
            if let Some(v) = x.and_then(|x| x.climb_success) {
                put("climb.success", widen(v), None)?;
            }
        }
    }
    if let Some(n) = x.and_then(|x| x.recovery_ticks) {
        put("recovery.time", s(n), None)?;
    }
    if let Some(d) = &r.drivetrain {
        if let Some(curve) = &d.accel_curve {
            p.drivetrain
                .get_or_insert_with(Default::default)
                .accel_curve = Some(Curve {
                points: curve.iter().map(|[v, a]| [widen(*v), widen(*a)]).collect(),
                unit: ["m/s".into(), "m/s^2".into()],
                provenance: Provenance::Default,
                source: None,
                samples: None,
                conditions: None,
                notes: d
                    .reference_mass
                    .map(|m| format!("measured at a reference mass of {m} kg")),
            });
        }
    }
    if let Some((o, wrote)) = origin {
        let names: Vec<&'static str> = p.entries().into_iter().map(|(n, _)| n).collect();
        let mut used = HashSet::new();
        for name in names {
            if let Some(from) = o.get(name).filter(|_| wrote.contains(name)) {
                let value = p.get(name).and_then(|q| q.value);
                let mut kept = from.clone();
                // The engine value in SI, with the uncertainty as the engine now holds it.
                kept.value = value;
                kept.unit = spec_of(name).expect("known").dim.si().into();
                kept.uncertainty = p
                    .get(name)
                    .and_then(|q| q.uncertainty.clone())
                    .or_else(|| to_si(name, from).ok().and_then(|s| s.uncertainty));
                if !quantity_issues(name, &kept).is_empty() {
                    kept.uncertainty = None;
                }
                if let Some(id) = &kept.source {
                    used.insert(id.clone());
                }
                p.set(name, kept)?;
            }
        }
        if let (Some(from), Some(c)) = (
            o.curve().filter(|_| wrote.contains("accel_curve")),
            p.drivetrain.as_mut().and_then(|d| d.accel_curve.as_mut()),
        ) {
            c.provenance = from.provenance;
            c.source = from.source.clone();
            c.samples = from.samples;
            c.conditions = from.conditions.clone();
            c.notes = from.notes.clone();
            if let Some(id) = &from.source {
                used.insert(id.clone());
            }
        }
        p.sources = o
            .sources
            .iter()
            .filter(|s| used.contains(&s.id))
            .cloned()
            .collect();
    }
    // The reference the origin does not account for, or a synthetic mark the kept sources lost.
    let lost = robot
        .calibration
        .as_ref()
        .filter(|c| c.synthetic && !p.synthetic());
    if let Some(c) = unexplained.or(lost) {
        let mut id = ROBOT_CALIBRATION.to_string();
        while p.sources.iter().any(|s| s.id == id) {
            id.push('_');
        }
        p.sources.push(Source {
            id,
            kind: SourceKind::Other,
            description: Some(format!(
                "Calibration reference {} on robot {} (profile sha256 {}): {:?}, {} measured, \
                 {} fitted, {} estimated, {} default{}{}. Exported values the origin profile \
                 does not vouch for may come from it.",
                c.id,
                robot.id,
                c.hash,
                c.status,
                c.measured,
                c.fitted,
                c.estimated,
                c.defaults,
                if c.synthetic { ", synthetic data" } else { "" },
                if modified(robot) == Some(true) {
                    ", modified since calibration"
                } else {
                    ""
                }
            )),
            conditions: None,
            date: None,
            file_sha256: None,
            samples: None,
            synthetic: c.synthetic,
        });
    }
    check(&p)?;
    Ok(p)
}
