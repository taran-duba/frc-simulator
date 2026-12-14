use super::*;
use std::io::Write;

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
pub(super) fn write(name: &str, p: &Project, replace: bool) -> Result<()> {
    let file = path(name)?;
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
