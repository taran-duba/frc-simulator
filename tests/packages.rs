//! An installed game keeps opening after FieldLab is updated.
//! tests/fixtures/package-v1.0.2 was written by the released v1.0.2 CLI from the synthetic
//! seasons/range.json, one made-up tag and a one-triangle mesh. Never regenerate it with a
//! newer version: being old is its purpose.
use anyhow::Result;
use frc_sim::package::{import, open, package_report};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/package-v1.0.2")
}
fn copy() -> Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join("assets"))?;
    for f in [
        "season.json",
        "apriltags.json",
        "manifest.json",
        "validation.json",
        "assets/cache.json",
        "assets/geometry.json",
        "assets/positions.bin",
        "assets/indices.bin",
    ] {
        fs::write(dir.path().join(f), fs::read(fixture().join(f))?)?;
    }
    Ok(dir)
}
fn edit(file: &Path, change: impl Fn(&mut Value)) -> Result<()> {
    let mut v: Value = serde_json::from_slice(&fs::read(file)?)?;
    change(&mut v);
    Ok(fs::write(file, serde_json::to_vec_pretty(&v)?)?)
}
fn refused(dir: &Path) -> String {
    open(dir)
        .expect_err("the package must be refused")
        .to_string()
}

#[test]
fn a_game_installed_by_an_older_version_still_opens() -> Result<()> {
    let (season, _) = open(&fixture())?;
    assert_eq!(season.id, "range");
    // It can also be copied into a project folder or installed from a shared .zip.
    let out = tempfile::tempdir()?;
    let p = fixture();
    let new = out.path().join("copy");
    import(
        &p.join("season.json"),
        &p.join("apriltags.json"),
        &p.join("assets"),
        &new,
    )?;
    assert_eq!(package_report(&new)?, package_report(&p)?);
    Ok(())
}

#[test]
fn the_report_shown_is_measured_now_not_read_from_the_package() -> Result<()> {
    let dir = copy()?;
    edit(&dir.path().join("validation.json"), |v| {
        v["playable"] = json!(false);
        v["review_status"] = json!("Worded differently by another version");
    })?;
    let report = package_report(dir.path())?;
    assert_eq!(report["playable"], true);
    assert_eq!(report, package_report(&fixture())?);
    Ok(())
}

#[test]
fn a_converter_change_does_not_lock_out_an_installed_game() -> Result<()> {
    let dir = copy()?;
    let other = json!("a".repeat(64));
    edit(&dir.path().join("assets/cache.json"), |v| {
        v["converter"] = other.clone()
    })?;
    edit(&dir.path().join("manifest.json"), |v| {
        v["cad"]["converter"] = other.clone()
    })?;
    edit(&dir.path().join("validation.json"), |v| {
        v["inputs"]["cad"]["converter"] = other.clone()
    })?;
    open(dir.path())?;
    Ok(())
}

#[test]
fn changed_files_and_foreign_reports_are_still_refused() -> Result<()> {
    for (key, value) in [
        ("id", json!("another-game")),
        ("revision", json!("r99")),
        ("inputs", json!({})),
        ("validation_version", Value::Null),
    ] {
        let dir = copy()?;
        edit(&dir.path().join("validation.json"), |v| {
            v[key] = value.clone()
        })?;
        assert!(refused(dir.path()).contains("E_REPORT"), "{key}");
    }
    let dir = copy()?;
    fs::remove_file(dir.path().join("validation.json"))?;
    refused(dir.path());

    let dir = copy()?;
    let season = dir.path().join("season.json");
    let mut bytes = fs::read(&season)?;
    bytes.push(b' ');
    fs::write(&season, bytes)?;
    assert!(refused(dir.path()).contains("E_MANIFEST"));

    let dir = copy()?;
    let mesh = dir.path().join("assets/indices.bin");
    let mut bytes = fs::read(&mesh)?;
    bytes[0] = 2;
    fs::write(&mesh, bytes)?;
    assert!(refused(dir.path()).contains("E_HASH"));
    Ok(())
}
