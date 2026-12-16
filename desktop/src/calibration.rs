//! Calibration and model-validation commands for the desktop app. The core work is in
//! `frc_sim::calibration`; this module reads files, picks dialogs and never saves a project:
//! `calibration_apply` returns the changed project and the UI decides whether to load it with
//! the existing `apply` command.
use super::*;
use frc_sim::calibration::{self as cal, apply, check};

/// The profile in `data.profile`, or one the person picks.
fn profile_from(data: &Value) -> Result<(cal::Profile, cal::Checked)> {
    if data["profile"].is_object() {
        return cal::load(&serde_json::to_vec(&data["profile"])?);
    }
    let path = project_path("calibration.json", || {
        select("Open calibration profile", &["json"])
    })?;
    cal::load(&read(&path, cal::MAX_BYTES)?)
}
/// An optional profile in `data[key]`: absent or null means none.
fn optional_profile(data: &Value, key: &str) -> Result<Option<cal::Profile>> {
    match &data[key] {
        Value::Null => Ok(None),
        v => Ok(Some(cal::load(&serde_json::to_vec(v)?)?.0)),
    }
}
fn slot(data: &Value) -> Result<usize> {
    serde_json::from_value(data["slot"].clone()).context("Choose a robot")
}
/// Writes a document through a save dialog when the request asks for it.
fn offer(data: &Value, name: &str, body: &impl serde::Serialize) -> Result<bool> {
    if data["save"] != true {
        return Ok(false);
    }
    let dest = project_path(name, || {
        rfd::FileDialog::new()
            .set_file_name(name)
            .save_file()
            .context("Cancelled")
    })?;
    save(&dest, body)?;
    Ok(true)
}

/// Pure part of `calibration_apply`: the project with one robot calibrated, and the report.
fn applied(mut project: Project, slot: usize, profile: &cal::Profile) -> Result<Value> {
    let robot = project
        .season
        .robots
        .get(slot)
        .context("Choose a robot")?
        .clone();
    let (r, report) = apply::apply(profile, &robot)?;
    let label = apply::label(&r);
    project.season.robots[slot] = r;
    project.season.validate()?;
    Ok(json!({"project":project,"report":report,"label":label,"saved":false}))
}

pub(super) fn operation(shared: &Shared, op: &str, data: Value) -> Result<Value> {
    let project = || shared.lock().unwrap().project();
    match op {
        "calibration_template" => {
            let t = cal::template();
            let saved = offer(&data, "calibration-template.json", &t)?;
            Ok(json!({"profile":t,"saved":saved}))
        }
        "calibration_import" => {
            let (p, report) = profile_from(&data)?;
            Ok(json!({"profile":p,"report":report}))
        }
        "calibration_apply" => {
            ensure!(
                data["profile"].is_object(),
                "Import a calibration profile first"
            );
            let (p, _) = profile_from(&data)?;
            applied(project(), slot(&data)?, &p)
        }
        "calibration_export" => {
            let season = project().season;
            let robot = season.robots.get(slot(&data)?).context("Choose a robot")?;
            let p = apply::export(robot, optional_profile(&data, "origin")?.as_ref())?;
            let report = cal::check(&p)?;
            let saved = offer(&data, &format!("{}.json", p.id), &p)?;
            Ok(json!({"profile":p,"report":report,"label":apply::label(robot),"saved":saved}))
        }
        "model_validate" => {
            let dataset = if data["dataset"].is_object() {
                check::Dataset::parse(&serde_json::to_vec(&data["dataset"])?)?
            } else {
                let path = project_path("validation.json", || {
                    select("Open validation dataset", &["json"])
                })?;
                check::Dataset::parse(&read(&path, cal::MAX_BYTES)?)?
            };
            let profile = optional_profile(&data, "profile")?;
            let report =
                check::validate(&project().season, slot(&data)?, profile.as_ref(), &dataset)?;
            Ok(json!(report))
        }
        _ => anyhow::bail!("Unknown calibration command"),
    }
}

#[cfg(test)]
fn fixture(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures/calibration")
        .join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn template_import_and_export() -> Result<()> {
    let s = new_session(false);
    let t = operation(&s, "calibration_template", Value::Null)?;
    assert_eq!(t["saved"], false);
    let e = operation(&s, "calibration_import", json!({"profile": t["profile"]})).unwrap_err();
    assert!(e.to_string().starts_with("E_CAL_EMPTY"), "{e}");
    let ok = operation(
        &s,
        "calibration_import",
        json!({"profile": fixture("example-profile.json")}),
    )?;
    assert_eq!(ok["report"]["synthetic"], true);
    assert_eq!(ok["report"]["conversions"][0]["unit"], "lb");
    let out = operation(&s, "calibration_export", json!({"slot":0}))?;
    assert_eq!(
        out["report"]["defaults"], out["report"]["quantities"],
        "builder values export as Default"
    );
    assert_eq!(out["label"], "Uncalibrated · builder values");
    assert!(operation(&s, "calibration_export", json!({"slot":9})).is_err());
    assert!(operation(&s, "calibration_nope", Value::Null).is_err());
    Ok(())
}

#[test]
fn apply_returns_a_project_and_does_not_change_the_session() -> Result<()> {
    let s = new_session(false);
    let before = json!(s.lock().unwrap().project());
    assert!(operation(&s, "calibration_apply", json!({"slot":0})).is_err());
    let out = operation(
        &s,
        "calibration_apply",
        json!({"slot":0,"profile": fixture("fitted-profile.json")}),
    )?;
    assert_eq!(out["saved"], false);
    let robot = &out["project"]["season"]["robots"][0];
    assert_eq!(robot["calibration"]["id"], "synthetic-fitted");
    assert_eq!(robot["calibration"]["synthetic"], true);
    assert!(robot["drivetrain"]["accel_curve"].is_array());
    assert!(out["report"]["applied"].as_array().unwrap().len() > 5);
    assert!(out["label"].as_str().unwrap().contains("synthetic"));
    // Nothing changed in the running session until the UI loads the project.
    assert_eq!(json!(s.lock().unwrap().project()), before);
    // Loading it through the existing apply command works.
    crate::operation(&s, "apply", out["project"].clone())?;
    assert_eq!(
        s.lock().unwrap().game.season.robots[0]
            .calibration
            .as_ref()
            .unwrap()
            .id,
        "synthetic-fitted"
    );
    // Export with the origin keeps its provenance.
    let exported = operation(
        &s,
        "calibration_export",
        json!({"slot":0,"origin": fixture("fitted-profile.json")}),
    )?;
    assert_eq!(
        exported["profile"]["drivetrain"]["max_speed"]["provenance"],
        "Fitted"
    );
    Ok(())
}

#[test]
fn model_validate_reports_holdout_only_for_independent_data() -> Result<()> {
    let s = new_session(false);
    let profile = fixture("fitted-profile.json");
    let holdout = operation(
        &s,
        "model_validate",
        json!({"slot":0,"profile":profile,"dataset":fixture("validation-holdout.json")}),
    )?;
    assert_eq!(holdout["holdout"], true);
    assert_eq!(holdout["synthetic"], true);
    let fit_check = operation(
        &s,
        "model_validate",
        json!({"slot":0,"profile":profile,"dataset":fixture("validation-calibration.json")}),
    )?;
    assert_eq!(fit_check["holdout"], false);
    assert!(fit_check["conclusion"]
        .as_str()
        .unwrap()
        .contains("not a holdout validation"));
    let none = operation(
        &s,
        "model_validate",
        json!({"slot":0,"dataset":fixture("validation-holdout.json")}),
    )?;
    assert_eq!(none["holdout"], false);
    Ok(())
}
