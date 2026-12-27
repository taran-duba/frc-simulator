//! Portable directories contain a working project, its unchanged base season and the CAD its robots
//! were made from.
use super::*;
use frc_sim::cad::import as cad;
use std::path::Path;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    project_sha256: String,
    season_manifest_sha256: Option<String>,
    /// Absent in bundles without robot CAD, which older versions of the app can open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    robots: Vec<RobotFolder>,
}
/// One imported robot, in `robots/<id>`.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RobotFolder {
    id: String,
    manifest_sha256: String,
}
/// Everything a robot folder may hold. The last one is there once the user saved it.
const ROBOT_FILES: [&str; 5] = [
    "manifest.json",
    "assembly.json",
    "positions.bin",
    "indices.bin",
    "setup.json",
];
/// The most the core opens, so that nothing larger is copied first.
const ROBOT_FILE: u64 = 192_000_000;

fn digest(path: &Path) -> Result<String> {
    Ok(hash(&read(path, LIMIT)?))
}

/// Copies an imported robot file by file and checks the copy against its own hashes.
fn copy_robot(from: &Path, to: &Path, id: &str) -> Result<()> {
    ensure!(
        from.symlink_metadata()?.is_dir(),
        "Expected a robot CAD folder"
    );
    fs::create_dir(to)?;
    for name in ROBOT_FILES {
        let file = from.join(name);
        match file.symlink_metadata() {
            Err(_) if name == "setup.json" => continue,
            m => ensure!(
                m?.is_file() && file.metadata()?.len() <= ROBOT_FILE,
                "{name} is not a regular file of a robot's size"
            ),
        }
        let mut source = std::io::Read::take(fs::File::open(&file)?, ROBOT_FILE);
        std::io::copy(&mut source, &mut fs::File::create_new(to.join(name))?)?;
    }
    ensure!(
        cad::open(to)?.0.id == id,
        "The robot CAD has another robot's id"
    );
    Ok(())
}
/// Ids of the CAD the robots carry, each once.
fn robot_ids(season: &Season) -> std::collections::BTreeSet<&str> {
    (season.robots.iter())
        .filter_map(|r| Some(&*r.cad.as_ref()?.id))
        .collect()
}

/// Returns a sentence for each robot whose CAD could not come along.
pub(super) fn write(p: &Project, out: &Path) -> Result<Vec<String>> {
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
    let (mut robots, mut notes) = (vec![], vec![]);
    for id in robot_ids(&p.season) {
        let to = root.join("robots").join(id);
        let copied = robot_cad::folder(id).and_then(|from| {
            fs::create_dir_all(root.join("robots"))?;
            copy_robot(&from, &to, id)?;
            digest(&to.join("manifest.json"))
        });
        match copied {
            Ok(manifest_sha256) => robots.push(RobotFolder {
                id: id.into(),
                manifest_sha256,
            }),
            Err(e) => {
                eprintln!("Robot CAD {id} left out of the bundle: {e:#}");
                if robot_cad::valid(id) && to.exists() {
                    fs::remove_dir_all(&to)?;
                }
                let name = (p.season.robots.iter())
                    .find(|r| r.cad.as_ref().is_some_and(|c| c.id == id))
                    .map_or("A robot", |r| &r.id);
                notes.push(format!(
                    "The imported CAD of {name} is not on this computer or is damaged, so it was left out. On another computer the robot drives the same but is drawn from its simple solids."
                ));
            }
        }
    }
    save(
        &root.join("manifest.json"),
        &Manifest {
            version: 1,
            project_sha256: digest(&file)?,
            season_manifest_sha256,
            robots,
        },
    )?;
    ensure!(out.symlink_metadata().is_err(), "Destination exists");
    fs::rename(root, out)?;
    Ok(notes)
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
    // Robots are copied and checked first, and only put in the library when everything else is fine.
    let used = robot_ids(&project.season);
    let place = if m.robots.is_empty() {
        None
    } else {
        let library = robot_cad::library()?;
        Some((tempfile::tempdir_in(&library)?, library))
    };
    let mut robots = vec![];
    for (r, (staging, _)) in m.robots.iter().zip(place.iter().cycle()) {
        ensure!(
            robot_cad::valid(&r.id) && used.contains(&*r.id) && !robots.contains(&&r.id),
            "This project folder lists a robot its project does not use"
        );
        let from = root.join("robots").join(&r.id);
        ensure!(
            root.join("robots").symlink_metadata()?.is_dir()
                && digest(&from.join("manifest.json"))? == r.manifest_sha256,
            "Damaged robot CAD in the project folder"
        );
        copy_robot(&from, &staging.path().join(&r.id), &r.id)
            .context("Damaged robot CAD in the project folder")?;
        robots.push(&r.id);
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
    for (id, (staging, library)) in robots.into_iter().zip(place.iter().cycle()) {
        let to = library.join(id);
        // A copy that works stays, with the setup the user gave it here.
        if cad::open(&to).is_ok() {
            continue;
        }
        if to.symlink_metadata().is_ok() {
            fs::rename(&to, staging.path().join(format!("old-{id}")))?;
        }
        fs::rename(staging.path().join(id), to)?;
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
