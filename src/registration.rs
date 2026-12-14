//! Compare explicit, source-bound correspondences in the canonical field frame.
use crate::model::{Layout, Season, V};
use anyhow::{ensure, Result};
use rapier3d::na::{Quaternion, UnitQuaternion as Rot, Vector3 as Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub manual_sha256: String,
    pub manual_ref: String,
    pub updates: Vec<String>,
    pub event_profile: String,
    pub builtins: BTreeMap<String, Builtin>,
    pub registration: Option<Registration>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub enum Builtin {
    Phases,
    Entry,
    Placement,
    Climb,
    Supply,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub variant: String,
    pub step_sha256: String,
    pub layout_sha256: String,
    pub geometry_sha256: String,
    pub landmarks: Vec<Landmark>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub part: usize,
    pub name: String,
    pub tag: u32,
    pub point: Option<V>,
    pub normal: Option<V>,
    pub back: Option<usize>,
}
pub fn validate(s: &Season) -> Result<()> {
    let Some(e) = &s.evidence else { return Ok(()) };
    let digest = |v: &str| v.len() == 64 && v.bytes().all(|c| c.is_ascii_hexdigit());
    ensure!(
        digest(&e.manual_sha256)
            && !e.manual_ref.trim().is_empty()
            && !e.event_profile.trim().is_empty()
            && e.updates.len() <= 128,
        "E_SOURCE /evidence"
    );
    if let Some(r) = &e.registration {
        ensure!(
            r.landmarks.len() <= 512
                && digest(&r.step_sha256)
                && digest(&r.layout_sha256)
                && digest(&r.geometry_sha256),
            "E_SOURCE /evidence/registration"
        );
    }
    let mut seen = HashSet::new();
    for (i, c) in s.coverage.iter().enumerate() {
        ensure!(seen.insert(&c.source), "E_COVERAGE duplicate /coverage/{i}");
        if c.status == crate::model::Status::Automatic {
            ensure!(
                e.builtins.contains_key(&c.source)
                    || s.rules.iter().flatten().any(|r| r.source == c.source),
                "E_EVIDENCE /coverage/{i} link an implemented rule or builtin"
            );
        }
    }
    for (key, b) in &e.builtins {
        let supported = match b {
            Builtin::Phases => !s.phases.is_empty(),
            Builtin::Entry => !s.targets.is_empty(),
            Builtin::Placement => s
                .stations
                .iter()
                .flatten()
                .any(|v| v.kind == crate::model::Task::Place),
            Builtin::Climb => s
                .stations
                .iter()
                .flatten()
                .any(|v| v.kind == crate::model::Task::Climb),
            Builtin::Supply => s.sources.iter().flatten().next().is_some(),
        };
        ensure!(
            supported
                && s.coverage.iter().any(|c| c.source == *key
                    && matches!(
                        c.status,
                        crate::model::Status::Automatic | crate::model::Status::Approximate
                    )),
            "E_EVIDENCE /evidence/builtins/{key}"
        );
    }
    Ok(())
}

/// Registration can be tested before any game mechanics are declared.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alignment {
    field: [f32; 2],
    variant: String,
    cad_offset: V,
    cad_rotation: V,
    hidden_parts: Option<Vec<String>>,
    registration: Option<Registration>,
}
impl From<&Season> for Alignment {
    fn from(s: &Season) -> Self {
        Self {
            field: s.field,
            variant: s.variant.clone(),
            cad_offset: s.cad_offset,
            cad_rotation: s.cad_rotation,
            hidden_parts: s.hidden_parts.clone(),
            registration: s.evidence.as_ref().and_then(|e| e.registration.clone()),
        }
    }
}

pub fn check(
    s: &Alignment,
    layout: &Layout,
    geometry: &Value,
    step: &str,
    tags: &str,
    mesh: &str,
) -> Result<Value> {
    layout.check_field(s.field)?;
    ensure!(
        (2.0..=50.).contains(&s.field[0])
            && (2.0..=30.).contains(&s.field[1])
            && !s.variant.trim().is_empty()
            && s.cad_offset.iter().all(|v| v.abs() < 100.)
            && s.cad_rotation.iter().all(|v| v.abs() < 7.)
            && s.registration
                .as_ref()
                .is_none_or(|r| r.landmarks.len() <= 512)
            && s.hidden_parts.as_ref().is_none_or(|v| v.len() <= 512),
        "E_RANGE field, transform or correspondences"
    );
    let parts = geometry["parts"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("E_MESH missing parts"))?;
    let hidden: Vec<_> = s
        .hidden_parts
        .iter()
        .flatten()
        .map(|name| json!({"name":name,"matches":parts.iter().filter(|p|p["name"]==*name).count()}))
        .collect();
    let mut issues = vec![];
    for h in &hidden {
        if h["matches"] == 0 {
            issues.push(format!("No CAD parts match {}", h["name"]));
        }
    }
    let mut rows = vec![];
    let mut points = vec![];
    let mut ids = HashSet::new();
    let mut used = HashSet::new();
    let mut max = 0f32;
    let mut angular = 0f32;
    let mut squares = 0f32;
    let [x, y, z] = s.cad_rotation;
    // Three.js Euler XYZ is intrinsic, i.e. Rx * Ry * Rz.
    let rotation = Rot::from_axis_angle(&Vec3::x_axis(), x)
        * Rot::from_axis_angle(&Vec3::y_axis(), y)
        * Rot::from_axis_angle(&Vec3::z_axis(), z);
    let bounds = |id: usize| -> Result<[Vec3<f32>; 2]> {
        let b: [V; 2] = serde_json::from_value(
            parts
                .get(id)
                .ok_or_else(|| anyhow::anyhow!("unknown CAD part {id}"))?["box"]
                .clone(),
        )?;
        Ok(b.map(Vec3::from))
    };
    let reg = s.registration.as_ref();
    if let Some(r) = reg {
        if r.variant != s.variant
            || step != r.step_sha256
            || tags != r.layout_sha256
            || mesh != r.geometry_sha256
        {
            issues
                .push("Source, geometry or layout variant changed. Recheck correspondences.".into())
        }
        for a in &r.landmarks {
            let result = (|| -> Result<_> {
                ensure!(
                    ids.insert(a.tag) && used.insert(a.part),
                    "ambiguous repeated tag or part"
                );
                let t = layout
                    .tags
                    .iter()
                    .find(|t| t.ID == a.tag)
                    .ok_or_else(|| anyhow::anyhow!("unknown tag"))?;
                let [lo, hi] = bounds(a.part)?;
                ensure!(parts[a.part]["name"] == a.name, "CAD name mismatch");
                let point = a.point.map_or((lo + hi) * 0.5, Vec3::from);
                ensure!(
                    (0..3).all(|i| point[i] >= lo[i] - 0.0001 && point[i] <= hi[i] + 0.0001),
                    "point outside CAD part"
                );
                let direction = match (a.normal, a.back) {
                    (Some(n), None) => Vec3::from(n),
                    (None, Some(id)) => {
                        let [l, h] = bounds(id)?;
                        point - (l + h) * 0.5
                    }
                    _ => anyhow::bail!("specify normal or back part"),
                }
                .try_normalize(1e-6)
                .ok_or_else(|| anyhow::anyhow!("invalid normal"))?;
                let p = &t.pose.translation;
                let expected = Vec3::new(p.x, p.y, p.z);
                let q = &t.pose.rotation.quaternion;
                let normal = Rot::new_normalize(Quaternion::new(q.W, q.X, q.Y, q.Z)) * Vec3::x();
                let mm = (rotation * point + Vec3::from(s.cad_offset) - expected).norm() * 1000.;
                let deg = (rotation * direction).angle(&normal).to_degrees();
                ensure!(mm.is_finite() && deg.is_finite(), "nonfinite residual");
                Ok((expected, mm, deg))
            })();
            match result {
                Ok((p, mm, deg)) => {
                    points.push(p);
                    max = max.max(mm);
                    angular = angular.max(deg);
                    squares += mm * mm;
                    rows.push(json!({"tag":a.tag,"part":a.part,"mm":mm,"degrees":deg}));
                    if mm > 20. || deg > 2. {
                        issues.push(format!("Tag {} exceeds 20 mm or 2°", a.tag));
                    }
                }
                Err(e) => issues.push(format!("Tag {} · {e}", a.tag)),
            }
        }
        let [length, width] = s.field;
        if points.len() < 3
            || !points.iter().any(|p| {
                points.iter().any(|q| {
                    ((p - points[0]).cross(&(q - points[0]))).z.abs() > length * width * 0.05
                })
            })
        {
            issues.push("Need three non-collinear landmarks spanning the field".into());
        }
    }
    let n = points.len();
    Ok(
        json!({"state":if !issues.is_empty(){"failed"}else if reg.is_none(){"missing"}else{"aligned"},
 "field":s.field,"variant":s.variant,"count":n,"max_mm":(n>0).then_some(max),"rms_mm":(n>0).then(||(squares/n as f32).sqrt()),"max_degrees":(n>0).then_some(angular),"landmarks":rows,"issues":issues,"hidden":hidden,"unmatched_tags":layout.tags.iter().filter(|t|!ids.contains(&t.ID)).map(|t|t.ID).collect::<Vec<_>>() }),
    )
}
