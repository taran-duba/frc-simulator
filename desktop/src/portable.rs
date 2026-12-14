//! Portable directories contain a working project and its unchanged base season.
use super::*;
use std::path::Path;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    project_sha256: String,
    season_manifest_sha256: Option<String>,
}

fn digest(path: &Path) -> Result<String> {
    Ok(hash(&read(path, LIMIT)?))
}

pub(super) fn write(p: &Project, out: &Path) -> Result<()> {
    ensure!(
        out.symlink_metadata().is_err(),
        "Choose a new project folder"
    );
    let staging = tempfile::tempdir_in(out.parent().context("Missing destination")?)?;
    let root = staging.path();
    let file = root.join("project.json");
    save(&file, &json!(p))?;
    let season_manifest_sha256 = if let Some(name) = &p.package {
        let base = installed(name)?;
        let expected = package_report(&base)?;
        let copy = root.join("season");
        import(
            &base.join("season.json"),
            &base.join("apriltags.json"),
            &base.join("assets"),
            &copy,
        )?;
        ensure!(
            package_report(&copy)?["inputs"] == expected["inputs"],
            "Season changed while copying"
        );
        Some(digest(&copy.join("manifest.json"))?)
    } else {
        None
    };
    save(
        &root.join("manifest.json"),
        &Manifest {
            version: 1,
            project_sha256: digest(&file)?,
            season_manifest_sha256,
        },
    )?;
    ensure!(out.symlink_metadata().is_err(), "Destination exists");
    fs::rename(root, out)?;
    Ok(())
}

pub(super) fn restore(root: &Path) -> Result<Project> {
    ensure!(
        root.symlink_metadata()?.is_dir(),
        "Expected project directory"
    );
    let m: Manifest = load(&root.join("manifest.json"))?;
    ensure!(m.version == 1, "Unsupported project bundle");
    let bytes = read(&root.join("project.json"), LIMIT)?;
    ensure!(hash(&bytes) == m.project_sha256, "Damaged project file");
    let project: Project = serde_json::from_slice(&bytes)?;
    // Validate edits, driver and practice mode before installing anything.
    let mut check = Game::new(project.season.clone(), project.seed, project.human)?;
    if project.sandbox {
        check.practice(project.practice_phase.as_deref())?;
    }
    ensure!(
        project.package.is_some() == m.season_manifest_sha256.is_some(),
        "Missing season reference"
    );
    if let Some(name) = &project.package {
        let dest = installed(name)?;
        let base = root.join("season");
        let (season, tags) = open(&base)?;
        ensure!(
            Some(digest(&base.join("manifest.json"))?) == m.season_manifest_sha256,
            "Damaged season manifest"
        );
        ensure!(
            name == &format!("{}@{}", season.id, season.revision)
                && project.season.id == season.id
                && project.season.revision == season.revision
                && project.season.variant == season.variant,
            "Mismatched base season"
        );
        project.season.check_tags(&tags)?;
        if dest.symlink_metadata().is_ok() {
            ensure!(
                package_report(&dest)?["inputs"] == package_report(&base)?["inputs"],
                "A different season already uses this revision"
            );
        } else {
            install(&base)?;
        }
    }
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_bundle_roundtrip_and_corruption() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let folder = tmp.path().join("test project");
        let p = range();
        write(&p, &folder)?;
        assert!(write(&p, &folder).is_err());
        assert_eq!(json!(restore(&folder)?), json!(p));
        fs::write(folder.join("project.json"), b"{}")?;
        assert!(restore(&folder).is_err());
        Ok(())
    }
}
