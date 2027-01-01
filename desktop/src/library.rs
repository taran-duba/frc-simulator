use super::*;
use std::{io::Write, path::Path};

fn directory() -> Result<PathBuf> {
    let path = home()?.join("projects");
    fs::create_dir_all(&path)?;
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "Expected local projects directory"
    );
    Ok(path)
}
pub(super) fn path(name: &str) -> Result<PathBuf> {
    ensure!(
        valid_id(name),
        "Use 1–64 letters, digits, underscores or hyphens"
    );
    Ok(directory()?.join(format!("{name}.json")))
}
/// CON, NUL, COM1 and so on: Windows opens a device for these, whatever extension follows.
fn device(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    matches!(name.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(name.as_bytes(), [b'C', b'O', b'M', d] | [b'L', b'P', b'T', d] if d.is_ascii_digit())
}
pub(super) fn list() -> Result<Vec<String>> {
    let mut items: Vec<_> = fs::read_dir(directory()?)?
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let name = file.strip_suffix(".json")?;
            if !entry.file_type().ok()?.is_file() || !valid_id(name) {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, name.to_owned()))
        })
        .collect();
    items.sort_unstable_by(|a, b| b.cmp(a));
    Ok(items.into_iter().map(|(_, name)| name).collect())
}
/// Every saved project, newest first, with the game it belongs to, for grouping saves by game.
pub(super) fn entries() -> Result<Vec<Value>> {
    list()?
        .into_iter()
        .map(|name| Ok(summary(&name, &path(&name)?)))
        .collect()
}
/// Name, installed package (`null` for the built-in practice field), season id and modification
/// time in Unix seconds. A file that cannot be read still lists, with its game unknown.
pub(super) fn summary(name: &str, file: &Path) -> Value {
    let modified = file
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let doc: Option<Value> = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let text = |at: &str| {
        doc.as_ref()
            .and_then(|d| d.pointer(at))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    json!({"name":name,"package":text("/package"),"season":text("/season/id"),"readable":doc.is_some(),"modified":modified})
}
pub(super) fn write(name: &str, p: &Project, replace: bool) -> Result<()> {
    let file = path(name)?;
    ensure!(
        replace || !device(name),
        "Windows keeps the name {name} for itself. Choose another name"
    );
    let bytes = serde_json::to_vec_pretty(&json!(p))?;
    ensure!(
        bytes.len() as u64 <= LIMIT,
        "Project exceeds file size limit"
    );
    let mut temp = tempfile::NamedTempFile::new_in(directory()?)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    if replace {
        ensure!(file.symlink_metadata()?.is_file(), "Missing local project");
        temp.persist(file)?;
    } else {
        temp.persist_noclobber(file)
            .context("Choose a new name or confirm replacement from the project list")?;
    }
    Ok(())
}
pub(super) fn delete(name: &str) -> Result<()> {
    let file = path(name)?;
    ensure!(file.symlink_metadata()?.is_file(), "Missing local project");
    fs::remove_file(file)?;
    Ok(())
}
/// Advice on an installed game, from its definition alone, without opening it. A game that no
/// longer validates says why and has no advice.
pub(super) fn advice(name: &str) -> Result<Value> {
    advice_in(&installed(name)?)
}
fn advice_in(package: &Path) -> Result<Value> {
    let season: Season = load(&package.join("season.json"))?;
    let v = report(&season);
    Ok(json!({"valid":v["valid"],"error":v["error"],"advice":v["advice"]}))
}
pub(super) fn revision(mut project: Project, revision: &str) -> Result<Project> {
    ensure!(valid_id(revision), "Invalid revision");
    let base = installed(
        project
            .package
            .as_deref()
            .context("An imported season is required")?,
    )?;
    let (_, tags) = open(&base)?;
    project.season.revision = revision.into();
    project.season.validate()?;
    project.season.check_tags(&tags)?;
    let name = format!("{}@{}", project.season.id, revision);
    let tmp = tempfile::tempdir()?;
    let def = tmp.path().join("season.json");
    save(&def, &project.season)?;
    import(
        &def,
        &base.join("apriltags.json"),
        &base.join("assets"),
        &installed(&name)?,
    )?;
    project.package = Some(name);
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_names_are_not_projects() {
        for name in ["CON", "nul", "Com1", "LPT9", "aux", "prn"] {
            assert!(device(name), "{name}");
            let e = write(name, &range(), false).unwrap_err().to_string();
            assert!(e.contains("Choose another name"), "{e}");
        }
        for name in ["CONE", "COM10", "COM", "null", "comb", "robot-1"] {
            assert!(!device(name), "{name}");
        }
    }
    #[test]
    fn an_installed_game_gives_the_advice_validation_prints() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut season = range().season;
        let put = |s: &Season| fs::write(dir.path().join("season.json"), json!(s).to_string());
        put(&season)?;
        let v = advice_in(dir.path())?;
        assert_eq!(v["valid"], true);
        assert_eq!(v["advice"], json!(frc_sim::advice::season(&season)));
        assert!(!v["advice"].as_array().unwrap().is_empty(), "{v}");
        season.phases.clear();
        put(&season)?;
        let v = advice_in(dir.path())?;
        assert_eq!(v["valid"], false);
        assert!(v["error"].is_string());
        assert_eq!(v["advice"], json!([]));
        for name in ["../x@y", "no-revision"] {
            assert!(advice(name).is_err(), "{name}");
        }
        Ok(())
    }
    #[test]
    fn summary_names_the_game_and_survives_unreadable_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let good = dir.path().join("worlds.json");
        fs::write(
            &good,
            r#"{"package":"reefscape-study@study1","season":{"id":"reefscape-study"}}"#,
        )?;
        let s = summary("worlds", &good);
        assert_eq!(s["name"], "worlds");
        assert_eq!(s["package"], "reefscape-study@study1");
        assert_eq!(s["season"], "reefscape-study");
        assert_eq!(s["readable"], true);
        assert!(s["modified"].as_u64().is_some());
        let range = dir.path().join("range.json");
        fs::write(&range, r#"{"package":null,"season":{"id":"range"}}"#)?;
        assert_eq!(summary("range", &range)["package"], Value::Null);
        let bad = dir.path().join("bad.json");
        fs::write(&bad, b"not json")?;
        let s = summary("bad", &bad);
        assert_eq!(s["readable"], false);
        assert_eq!(s["package"], Value::Null);
        Ok(())
    }
}
