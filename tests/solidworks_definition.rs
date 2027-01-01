//! The SolidWorks exporter (tools/solidworks, C#) writes `Definition` by hand. This reads what it
//! wrote with the app's own type, which refuses unknown fields. The fixture is the exporter test
//! `The_whole_export`'s output for a synthetic robot; that test fails when the two differ.
use frc_sim::cad::{Definition, MateKind, RelationKind, SourceKind};

#[test]
fn exporter_output_is_a_definition() {
    let d: Definition =
        serde_json::from_str(include_str!("fixtures/solidworks/robot.json")).unwrap();
    assert_eq!(d.version, 1);
    assert_eq!(d.source.kind, SourceKind::SolidWorks);
    assert!(d.source.document.is_none(), "no local path leaves the PC");
    let at = |n: &str| d.components.iter().position(|c| c.name == n).unwrap();
    for m in &d.mates {
        assert!(m.a < d.components.len() && m.b.is_none_or(|b| b < d.components.len()));
        assert!((m.axis.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-5);
    }
    let joint = |n: &str| d.mates.iter().position(|m| m.a == at(n)).unwrap();
    let arm = &d.mates[joint("Arm")];
    assert_eq!(arm.kind, MateKind::Revolute);
    // Exported at 30 degrees of a 0 to 90 degree range about +Y.
    let limits = arm.limits.unwrap().map(f32::to_degrees);
    assert!((limits[0] + 30.).abs() < 1e-3 && (limits[1] - 60.).abs() < 1e-3);
    assert_eq!(d.mates[joint("Carriage")].kind, MateKind::Slider);
    assert_eq!(d.mates[joint("Motor")].kind, MateKind::Fastened);
    let gear = &d.relations[0];
    assert_eq!(gear.kind, RelationKind::Gear);
    assert_eq!((gear.a, gear.b), (joint("Pinion"), joint("Wheel")));
    assert!((gear.ratio + 0.2).abs() < 1e-6);
    assert!(d.components[at("Wheel")].mass.is_none(), "no material");
    assert_eq!(d.components[at("Motor")].mass, Some(0.5));
    let q = d.components[at("Arm")].placement.rotation;
    assert!((q[1] - 15f32.to_radians().sin()).abs() < 1e-6);
    // What the exporter told the user is in the file too, so the app can show it.
    assert!(
        d.notes.iter().any(|n| n.contains("Belt and chain")),
        "{:?}",
        d.notes
    );
}
