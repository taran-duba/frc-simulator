//! Compare explicit, source-bound correspondences in the canonical field frame.
use crate::model::{
    Dimensions, Layout, Pose, Provisional, Quaternion as TagQuaternion, Rotation, Season, Tag,
    Translation, V,
};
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

/// Why a field STEP other than the reviewed one is refused.
pub const OTHER_STEP: &str = "This is not the field STEP file the game was reviewed with. Use the exact file it names (step_sha256); a new export of the same CAD is a different file.";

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
    let rotation = cad_rotation(s.cad_rotation);
    let reg = s.registration.as_ref();
    if let Some(r) = reg {
        if step != r.step_sha256 {
            issues.push(OTHER_STEP.into());
        }
        // `geometry_sha256` is not compared: the same STEP converts to slightly different mesh
        // bytes on each platform (arm64 macOS, x86-64 Windows), so it would refuse a season on
        // every machine but the author's. The STEP hash binds the source, the landmark names
        // and residuals below bind the part order and alignment, and the package manifest binds
        // the installed mesh.
        if r.variant != s.variant || tags != r.layout_sha256 {
            issues.push("Layout or layout variant changed. Recheck correspondences.".into())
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
                let (point, direction) = landmark(a, parts)?;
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
    if let Some(p) = &layout.provisional {
        if p.step_sha256 != step || p.geometry_sha256 != mesh {
            issues.push(
                "The provisional layout was derived from other field geometry. Derive it again."
                    .into(),
            )
        }
    }
    // A layout derived from the CAD agrees with the CAD by construction, so it can never
    // count as aligned: it only lets a draft be built until the official layout is out.
    let state = if !issues.is_empty() {
        "failed"
    } else if reg.is_none() {
        "missing"
    } else if layout.provisional.is_some() {
        "provisional"
    } else {
        "aligned"
    };
    let n = points.len();
    Ok(json!({"state":state,"provisional":layout.provisional,
 "field":s.field,"variant":s.variant,"count":n,"max_mm":(n>0).then_some(max),"rms_mm":(n>0).then(||(squares/n as f32).sqrt()),"max_degrees":(n>0).then_some(angular),"landmarks":rows,"issues":issues,"hidden":hidden,"unmatched_tags":layout.tags.iter().filter(|t|!ids.contains(&t.ID)).map(|t|t.ID).collect::<Vec<_>>() }))
}

/// Three.js Euler XYZ is intrinsic, i.e. Rx * Ry * Rz.
fn cad_rotation([x, y, z]: V) -> Rot<f32> {
    Rot::from_axis_angle(&Vec3::x_axis(), x)
        * Rot::from_axis_angle(&Vec3::y_axis(), y)
        * Rot::from_axis_angle(&Vec3::z_axis(), z)
}

fn bounds(parts: &[Value], id: usize) -> Result<[Vec3<f32>; 2]> {
    let b: [V; 2] = serde_json::from_value(
        parts
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("unknown CAD part {id}"))?["box"]
            .clone(),
    )?;
    Ok(b.map(Vec3::from))
}

/// A landmark's point and facing direction in CAD coordinates.
fn landmark(a: &Landmark, parts: &[Value]) -> Result<(Vec3<f32>, Vec3<f32>)> {
    let [lo, hi] = bounds(parts, a.part)?;
    ensure!(parts[a.part]["name"] == a.name, "CAD name mismatch");
    let point = a.point.map_or((lo + hi) * 0.5, Vec3::from);
    ensure!(
        (0..3).all(|i| point[i] >= lo[i] - 0.0001 && point[i] <= hi[i] + 0.0001),
        "point outside CAD part"
    );
    let direction = match (a.normal, a.back) {
        (Some(n), None) => Vec3::from(n),
        (None, Some(id)) => {
            let [l, h] = bounds(parts, id)?;
            point - (l + h) * 0.5
        }
        _ => anyhow::bail!("specify normal or back part"),
    }
    .try_normalize(1e-6)
    .ok_or_else(|| anyhow::anyhow!("invalid normal"))?;
    Ok((point, direction))
}

/// Fallback for a kickoff where FIRST has not yet published the tag layout: computes each
/// tag's pose from the registration landmarks (CAD part, facing and the CAD transform), so a
/// draft can be imported and played. The result is marked provisional, registration against
/// it reports `provisional` instead of `aligned`, and a draft built on it cannot be recorded
/// as reviewed. Check the draft again against the official layout once it is released.
pub fn provisional_layout(
    s: &Alignment,
    geometry: &Value,
    step: &str,
    mesh: &str,
) -> Result<Layout> {
    let r = s.registration.as_ref().ok_or_else(|| {
        anyhow::anyhow!("E_REGISTRATION a provisional layout needs registration landmarks")
    })?;
    ensure!(
        r.step_sha256 == step && r.geometry_sha256 == mesh,
        "E_REGISTRATION the landmarks name other field geometry: set step_sha256 and geometry_sha256 from cache.json"
    );
    ensure!(
        (3..=512).contains(&r.landmarks.len()),
        "E_REGISTRATION give 3 to 512 landmarks"
    );
    let parts = geometry["parts"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("E_MESH missing parts"))?;
    let rotation = cad_rotation(s.cad_rotation);
    let offset = Vec3::from(s.cad_offset);
    let mut ids = HashSet::new();
    let mut tags = vec![];
    for a in &r.landmarks {
        ensure!(
            a.tag > 0 && ids.insert(a.tag),
            "E_REGISTRATION tag {} is zero or repeated",
            a.tag
        );
        let (point, direction) = landmark(a, parts)
            .map_err(|e| anyhow::anyhow!("E_REGISTRATION tag {} · {e}", a.tag))?;
        let p = rotation * point + offset;
        let n = rotation * direction;
        // Tag +X faces out of the tag: yaw about Z, then pitch about Y, no roll.
        let q = Rot::from_euler_angles(0., (-n.z).clamp(-1., 1.).asin(), n.y.atan2(n.x));
        tags.push(Tag {
            ID: a.tag,
            pose: Pose {
                translation: Translation {
                    x: p.x,
                    y: p.y,
                    z: p.z,
                },
                rotation: Rotation {
                    quaternion: TagQuaternion {
                        W: q.w,
                        X: q.i,
                        Y: q.j,
                        Z: q.k,
                    },
                },
            },
        });
    }
    tags.sort_by_key(|t| t.ID);
    let layout = Layout {
        field: Dimensions { length: s.field[0], width: s.field[1] },
        tags,
        provisional: Some(Provisional {
            source: "cad".into(),
            step_sha256: step.into(),
            geometry_sha256: mesh.into(),
            note: format!(
                "Derived from the field CAD ({} variant) because the official tag layout was not supplied. Not an official layout. Check the draft again against the official file once it is released.",
                s.variant
            ),
        }),
    };
    layout.check_field(s.field)?;
    Ok(layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const MESH: &str = "2222222222222222222222222222222222222222222222222222222222222222";

    /// Three synthetic tag plates on a 16 x 8 m field, with a CAD frame turned a quarter turn
    /// and shifted, so the derived poses exercise the transform. Not a real field.
    fn inputs() -> (Alignment, Value) {
        let geometry = json!({"parts":[
            {"name":"tag-a","box":[[0.99,-1.01,0.4],[1.01,-0.99,0.6]]},
            {"name":"tag-b","box":[[4.99,-14.01,1.0],[5.01,-13.99,1.2]]},
            {"name":"tag-c","box":[[6.99,-8.01,0.2],[7.01,-7.99,0.4]]}
        ]});
        let alignment = serde_json::from_value(json!({
            "field":[16.0,8.0],"variant":"synthetic","cad_offset":[0.0,0.0,0.0],
            "cad_rotation":[0.0,0.0,std::f32::consts::FRAC_PI_2],
            "registration":{"variant":"synthetic","step_sha256":STEP,"geometry_sha256":MESH,
              "layout_sha256":"0".repeat(64),
              "landmarks":[
                {"part":0,"name":"tag-a","tag":1,"normal":[0.0,-1.0,0.0]},
                {"part":1,"name":"tag-b","tag":2,"normal":[0.0,1.0,0.0]},
                {"part":2,"name":"tag-c","tag":3,"normal":[-1.0,0.0,0.3]}
              ]}
        }))
        .unwrap();
        (alignment, geometry)
    }

    #[test]
    fn a_layout_derived_from_cad_registers_as_provisional_never_aligned() {
        let (mut s, geometry) = inputs();
        let layout = provisional_layout(&s, &geometry, STEP, MESH).unwrap();
        assert_eq!(layout.tags.len(), 3);
        // CAD (1, -1) turned a quarter turn is field (1, 1); its -Y normal faces field +X.
        let t = &layout.tags[0].pose;
        assert!((t.translation.x - 1.0).abs() < 1e-4 && (t.translation.y - 1.0).abs() < 1e-4);
        let q = &t.rotation.quaternion;
        let n = Rot::new_normalize(Quaternion::new(q.W, q.X, q.Y, q.Z)) * Vec3::x();
        assert!((n - Vec3::x()).norm() < 1e-4, "{n:?}");
        let bytes = serde_json::to_vec(&layout).unwrap();
        let layout_hash = crate::package::hash(&bytes);
        s.registration.as_mut().unwrap().layout_sha256 = layout_hash.clone();
        let r = check(&s, &layout, &geometry, STEP, &layout_hash, MESH).unwrap();
        assert_eq!(r["state"], "provisional", "{r}");
        assert!(r["max_mm"].as_f64().unwrap() < 0.01 && r["max_degrees"].as_f64().unwrap() < 0.05);
        assert_eq!(r["provisional"]["source"], "cad");
        // The same file without the provisional mark would be called aligned.
        let mut official = layout.clone();
        official.provisional = None;
        assert_eq!(
            check(&s, &official, &geometry, STEP, &layout_hash, MESH).unwrap()["state"],
            "aligned"
        );
    }

    #[test]
    fn the_same_step_converted_on_another_platform_stays_aligned() {
        let (mut s, geometry) = inputs();
        let mut layout = provisional_layout(&s, &geometry, STEP, MESH).unwrap();
        layout.provisional = None;
        let tags = "0".repeat(64);
        let r = check(&s, &layout, &geometry, STEP, &tags, &"9".repeat(64)).unwrap();
        assert_eq!(r["state"], "aligned", "{r}");
        // Another STEP is still refused, even when every landmark agrees.
        let r = check(&s, &layout, &geometry, &"9".repeat(64), &tags, MESH).unwrap();
        assert_eq!(r["state"], "failed");
        assert_eq!(r["issues"], json!([OTHER_STEP]));
        // So is a mesh whose parts are not the named ones.
        s.registration.as_mut().unwrap().landmarks[0].name = "tag-z".into();
        let r = check(&s, &layout, &geometry, STEP, &tags, &"9".repeat(64)).unwrap();
        assert_eq!(r["state"], "failed");
    }

    #[test]
    fn a_provisional_layout_from_other_geometry_fails() {
        let (mut s, geometry) = inputs();
        let layout = provisional_layout(&s, &geometry, STEP, MESH).unwrap();
        let other = "3".repeat(64);
        s.registration.as_mut().unwrap().geometry_sha256 = other.clone();
        let r = check(&s, &layout, &geometry, STEP, "0", &other).unwrap();
        assert_eq!(r["state"], "failed");
        assert!(
            r["issues"].to_string().contains("other field geometry"),
            "{r}"
        );
    }

    #[test]
    fn a_provisional_layout_needs_three_landmarks_on_the_named_geometry() {
        let (mut s, geometry) = inputs();
        let err = provisional_layout(&s, &geometry, STEP, &"9".repeat(64)).unwrap_err();
        assert!(err.to_string().contains("other field geometry"), "{err}");
        s.registration.as_mut().unwrap().landmarks.truncate(2);
        assert!(provisional_layout(&s, &geometry, STEP, MESH).is_err());
        s.registration = None;
        assert!(provisional_layout(&s, &geometry, STEP, MESH).is_err());
    }
}
