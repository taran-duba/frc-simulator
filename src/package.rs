use crate::model::*;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tempfile::{NamedTempFile, TempDir};
pub const LIMIT: u64 = 8 << 20;
pub fn read(file: &Path, max: u64) -> Result<Vec<u8>> {
    let m = file
        .symlink_metadata()
        .with_context(|| file.display().to_string())?;
    ensure!(
        m.is_file() && m.len() <= max,
        "E_FILE expected regular file <= {max} bytes: {}",
        file.display()
    );
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(file)?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= max,
        "E_FILE input grew beyond size limit"
    );
    Ok(bytes)
}
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_slice(&read(path, LIMIT)?).with_context(|| path.display().to_string())
}
pub fn save(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut f = NamedTempFile::new_in(parent(path))?;
    f.write_all(&serde_json::to_vec_pretty(data)?)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}
pub(crate) fn parent(p: &Path) -> &Path {
    p.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
pub(crate) fn dir(p: &Path) -> Result<()> {
    ensure!(p.symlink_metadata()?.is_dir(), "E_PATH expected directory");
    Ok(())
}
pub(crate) fn commit(temp: TempDir, out: &Path) -> Result<()> {
    ensure!(
        out.symlink_metadata().is_err(),
        "E_EXISTS {}",
        out.display()
    );
    fs::rename(temp.path(), out)?;
    Ok(())
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Cache {
    source: String,
    converter: String,
    files: [String; 3],
}
const ASSETS: [&str; 3] = ["geometry.json", "positions.bin", "indices.bin"];
pub fn converter() -> String {
    hash(
        concat!(
            include_str!("../tools/convert.py"),
            include_str!("../tools/requirements.txt"),
            "3mm/0.6rad"
        )
        .as_bytes(),
    )
}
fn verify(p: &Path) -> Result<Cache> {
    dir(p)?;
    let c: Cache = load(&p.join("cache.json"))?;
    let g: serde_json::Value = load(&p.join(ASSETS[0]))?;
    let count = |k: &str| {
        g[k].as_u64()
            .filter(|n| (1..=16000000).contains(n))
            .context("E_MESH count")
    };
    let v = count("vertices")?;
    let t = count("triangles")?;
    let parts = g["parts"].as_array().context("E_MESH parts")?;
    ensure!(
        g["unit"] == "m"
            && g["backend"] == "cadquery-ocp-novtk 7.9.3.1.1"
            && g["deflection_mm"] == 3
            && g["angular"] == 0.6
            && g["unmeshed_faces"]
                .as_object()
                .is_some_and(|m| m.is_empty())
            && (1..=30000).contains(&parts.len()),
        "E_MESH units, missing faces or invalid parts"
    );
    let mut offset = 0;
    for (index, part) in parts.iter().enumerate() {
        let n = part["count"].as_u64().context("E_MESH part count")?;
        ensure!(
            part["id"] == index
                && part["first"] == offset
                && n > 0
                && n <= t
                && part["name"].is_string(),
            "E_MESH part {index}"
        );
        offset += n;
    }
    ensure!(offset == t, "E_MESH part coverage");
    for (i, file) in ASSETS.iter().enumerate() {
        let bytes = read(&p.join(file), 192000000)?;
        ensure!(hash(&bytes) == c.files[i], "E_HASH {file}");
        if i == 1 {
            ensure!(
                bytes.len() as u64 == v * 12
                    && bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|b| f32::from_le_bytes(*b).is_finite()),
                "E_MESH positions"
            )
        }
        if i == 2 {
            ensure!(
                bytes.len() as u64 == t * 12
                    && bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|b| (u32::from_le_bytes(*b) as u64) < v),
                "E_MESH indices"
            )
        }
    }
    Ok(c)
}
/// Whether a cached conversion can stand in for a new one. Installed packages do not need this:
/// their mesh is bound by hash, so a converter change must not lock them out.
fn converts_alike(c: &Cache) -> bool {
    // Earlier converters whose mesh output matches the current one: adef80 predates the
    // current requirements, 16fa20 differs only in the CPU limit Windows cannot set.
    c.converter == converter()
        || [
            "adef80dc7676d0011c368022457ea60567e47c0e8cab4dda72d65013cff9aa47",
            "16fa2061aca2c4aa2a0dcfbdc90cb147abe760c2f8043783442a0ed38b2e2a7b",
        ]
        .contains(&c.converter.as_str())
}
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;
/// Ends the converter and the process doing its work. The packaged converter is a launcher that
/// runs itself again as a child: killing only the launcher leaves the conversion running.
fn stop(child: &mut std::process::Child) -> Result<()> {
    let id = child.id().to_string();
    #[cfg(windows)]
    let mut end = {
        let mut end = Command::new("taskkill");
        std::os::windows::process::CommandExt::creation_flags(&mut end, NO_WINDOW);
        end.args(["/T", "/F", "/PID", &id]);
        end
    };
    // The launcher passes SIGTERM on to its child and then removes its unpacked files.
    #[cfg(not(windows))]
    let mut end = {
        let mut end = Command::new("kill");
        end.args(["-TERM", &id]);
        end
    };
    let _ = end
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let asked = Instant::now();
    while child.try_wait()?.is_none() {
        if asked.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            child.wait()?;
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
pub fn prepare(step: &Path, out: &Path, cancel: &AtomicBool) -> Result<serde_json::Value> {
    ensure!(
        matches!(
            step.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
                .as_str(),
            // txt: browsers can add it when they save FIRST's file, which is served as text.
            "step" | "stp" | "txt"
        ),
        "E_STEP extension"
    );
    let source = hash(&read(step, 512 << 20)?);
    if out.exists() {
        let cached = verify(out)?;
        ensure!(
            cached.source == source,
            "E_STALE source changed, use new output"
        );
        ensure!(
            converts_alike(&cached),
            "E_STALE converter changed, use new output"
        );
        eprintln!("Cache hit");
        return load(&out.join(ASSETS[0]));
    }
    let tmp = TempDir::new_in(parent(out))?;
    eprintln!("Converting {source}");
    // cad.py runs convert.py after it has made sure that the file opens no other.
    let mut command = converter_command("cad.py")?;
    command.arg(step).arg(tmp.path());
    if let Err(e) = run_converter(command, 600, cancel, &|_| ()) {
        if let Ok(text) = read(&tmp.path().join("error.txt"), 4096) {
            bail!(String::from_utf8_lossy(&text).into_owned())
        }
        return Err(e);
    }
    ensure!(
        source == hash(&read(step, 512 << 20)?),
        "E_STALE source changed while reading"
    );
    let mut files: [String; 3] = Default::default();
    let cache = Cache {
        source,
        converter: converter(),
        files: {
            for (i, f) in ASSETS.iter().enumerate() {
                files[i] = hash(&read(&tmp.path().join(f), 192000000)?)
            }
            files
        },
    };
    save(&tmp.path().join("cache.json"), &cache)?;
    verify(tmp.path())?;
    commit(tmp, out)?;
    load(&out.join(ASSETS[0]))
}
/// The packaged converter, or in a checkout the live `tools/` script it is built from.
pub(crate) fn converter_command(script: &str) -> Result<Command> {
    let exe = std::env::current_exe()?;
    let bin = exe.parent().context("missing executable directory")?;
    let name = format!("field-converter{}", std::env::consts::EXE_SUFFIX);
    // Windows NSIS installs resources beside the executable, and a saved season kit
    // keeps the converter beside its CLI.
    let bundled = if matches!(
        bin.file_name().and_then(|s| s.to_str()),
        Some("MacOS" | "Resources")
    ) {
        Some(bin.with_file_name("Resources").join(&name))
    } else {
        // A CLI run from the checkout converts with the live script: the copy a bundle leaves
        // in target/release goes stale.
        Some(bin.join(&name)).filter(|p| {
            p.is_file() && !exe.starts_with(concat!(env!("CARGO_MANIFEST_DIR"), "/target"))
        })
    };
    Ok(if let Some(path) = bundled {
        Command::new(path)
    } else {
        let python = if cfg!(windows) {
            "Scripts/python.exe"
        } else {
            "bin/python"
        };
        let mut dev = Command::new(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("work/venv")
                .join(python),
        );
        dev.arg("-I").arg(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tools")
                .join(script),
        );
        dev
    })
}
/// Runs a converter to its end, killing it when cancelled or after `seconds`. What it writes
/// after the word PROGRESS goes to `say`, the rest to our own error output.
pub(crate) fn run_converter(
    mut command: Command,
    seconds: u64,
    cancel: &AtomicBool,
    say: &dyn Fn(&str),
) -> Result<()> {
    // The packaged converter unpacks itself, about 300 MB, and cleans up only when it ends by itself.
    let unpacked = TempDir::new()?;
    // A windowed app has no console to share, so Windows would open one for the converter.
    #[cfg(windows)]
    if !std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW);
    }
    let mut child = command
        .env("TMPDIR", unpacked.path())
        .env("TEMP", unpacked.path())
        .env("TMP", unpacked.path())
        // It reads files from anywhere, so it is not given what the command line reads keys from.
        .env_remove("ONSHAPE_ACCESS_KEY")
        .env_remove("ONSHAPE_SECRET_KEY")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("Run npm run cad first")?;
    let (send, lines) = std::sync::mpsc::channel();
    if let Some(text) = child.stderr.take() {
        // Ends with the pipe. Nobody waits for it: a process the converter started can hold the
        // pipe for a while after the converter was killed.
        thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(text)
                .split(b'\n')
                .map_while(Result::ok)
            {
                let line = String::from_utf8_lossy(&line);
                match line.trim_end().strip_prefix("PROGRESS ") {
                    Some(text) => drop(send.send(text.to_owned())),
                    None => eprintln!("{}", line.trim_end()),
                }
            }
        });
    }
    let start = Instant::now();
    loop {
        for text in lines.try_iter() {
            say(&text);
        }
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "E_CAD {status}");
            return Ok(());
        }
        if cancel.load(Ordering::Relaxed) || start.elapsed().as_secs() > seconds {
            stop(&mut child)?;
            ensure!(
                cancel.load(Ordering::Relaxed),
                "E_STOP reading the CAD took longer than {} minutes, so it was stopped",
                seconds / 60
            );
            bail!("E_STOP cancelled")
        }
        thread::sleep(Duration::from_millis(100));
    }
}
pub fn inspect(path: &Path) -> Result<serde_json::Value> {
    verify(path)?;
    load(&path.join(ASSETS[0]))
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    id: String,
    revision: String,
    draft: bool,
    definition: String,
    tags: String,
    cad: Cache,
}
fn manifest(p: &Path, version: u32) -> Result<(Manifest, Season, Layout)> {
    dir(p)?;
    let def = read(&p.join("season.json"), LIMIT)?;
    let tags = read(&p.join("apriltags.json"), LIMIT)?;
    let s: Season = serde_json::from_slice(&def)?;
    let l: Layout = serde_json::from_slice(&tags)?;
    s.validate()?;
    s.check_tags(&l)?;
    Ok((
        Manifest {
            version,
            id: s.id.clone(),
            revision: s.revision.clone(),
            draft: true,
            definition: hash(&def),
            tags: hash(&tags),
            cad: verify(&p.join("assets"))?,
        },
        s,
        l,
    ))
}
fn inputs(m: &Manifest) -> serde_json::Value {
    serde_json::json!({"definition":m.definition,"tags":m.tags,"cad":m.cad})
}
/// The saved report must be the one written for this package: same season and same input hashes.
/// The rest of it records what the installing version found. A later version may word or
/// measure a report differently, and that must not lock anyone out of an installed game, so
/// the app reads a fresh report (`full_report`) and never the saved text.
fn describes(saved: &serde_json::Value, m: &Manifest) -> Result<()> {
    ensure!(
        saved["validation_version"].is_u64()
            && saved["id"] == m.id
            && saved["revision"] == m.revision
            && saved["inputs"] == inputs(m),
        "E_REPORT validation.json does not describe this package"
    );
    Ok(())
}
fn checked(p: &Path) -> Result<(Manifest, Season, Layout)> {
    let stored: Manifest = load(&p.join("manifest.json"))?;
    ensure!(
        matches!(stored.version, 1..=3),
        "E_VERSION package manifest"
    );
    let (m, s, l) = manifest(p, stored.version)?;
    ensure!(m == stored, "E_MANIFEST stale or corrupted");
    if m.version >= 2 || p.join("validation.json").symlink_metadata().is_ok() {
        describes(&load(&p.join("validation.json"))?, &m)?;
    }
    Ok((m, s, l))
}
pub fn open(p: &Path) -> Result<(Season, Layout)> {
    let (m, s, l) = checked(p)?;
    require_alignment(&full_report(p, &m, &s, &l)?)?;
    Ok((s, l))
}
pub fn package_report(p: &Path) -> Result<serde_json::Value> {
    let (m, s, l) = checked(p)?;
    full_report(p, &m, &s, &l)
}
fn require_alignment(v: &serde_json::Value) -> Result<()> {
    ensure!(
        v["registration"]["state"] != "failed",
        "E_REGISTRATION {}",
        v["registration"]["issues"]
    );
    Ok(())
}
pub fn registration(
    s: &Season,
    l: &Layout,
    cad: &Path,
    tag_hash: &str,
) -> Result<serde_json::Value> {
    s.validate()?;
    alignment(&s.into(), l, cad, tag_hash)
}
pub fn alignment(
    s: &crate::registration::Alignment,
    l: &Layout,
    cad: &Path,
    tag_hash: &str,
) -> Result<serde_json::Value> {
    let c = verify(cad)?;
    let geom = load(&cad.join("geometry.json"))?;
    crate::registration::check(s, l, &geom, &c.source, tag_hash, &c.files[0])
}
/// A tag layout derived from the prepared CAD and the alignment's landmarks, for a kickoff
/// where the official layout is not yet released. See `registration::provisional_layout`.
pub fn provisional(s: &crate::registration::Alignment, cad: &Path) -> Result<Layout> {
    let c = verify(cad)?;
    let geom = load(&cad.join("geometry.json"))?;
    crate::registration::provisional_layout(s, &geom, &c.source, &c.files[0])
}
fn full_report(p: &Path, m: &Manifest, s: &Season, l: &Layout) -> Result<serde_json::Value> {
    let mut v = crate::validation::report(s);
    v["inputs"] = inputs(m);
    let geom = load(&p.join("assets/geometry.json"))?;
    v["registration"] =
        crate::registration::check(&s.into(), l, &geom, &m.cad.source, &m.tags, &m.cad.files[0])?;
    if v["registration"]["state"] == "failed" {
        v["playable"] = false.into();
    }
    if v["registration"]["state"] == "provisional" {
        v["review_status"] =
            "Provisional tag layout derived from CAD · recheck against the official layout".into();
    }
    Ok(v)
}
pub fn working_report(p: &Path, s: &Season) -> Result<serde_json::Value> {
    let (m, base, l) = checked(p)?;
    s.check_tags(&l)?;
    let mut v = full_report(p, &m, s, &l)?;
    v["modified"] = (serde_json::to_vec(&base)? != serde_json::to_vec(s)?).into();
    Ok(v)
}
pub fn import(def: &Path, tags: &Path, cad: &Path, out: &Path) -> Result<()> {
    ensure!(!out.exists(), "E_EXISTS choose new revision");
    verify(cad)?;
    let tmp = TempDir::new_in(parent(out))?;
    let p = tmp.path();
    fs::write(p.join("season.json"), read(def, LIMIT)?)?;
    fs::write(p.join("apriltags.json"), read(tags, LIMIT)?)?;
    fs::create_dir(p.join("assets"))?;
    for file in ASSETS.into_iter().chain(["cache.json"]) {
        fs::write(
            p.join("assets").join(file),
            read(&cad.join(file), 192000000)?,
        )?;
    }
    let (m, s, l) = manifest(p, 3)?;
    let report = full_report(p, &m, &s, &l)?;
    require_alignment(&report)?;
    save(&p.join("validation.json"), &report)?;
    read(&p.join("validation.json"), LIMIT)?;
    save(&p.join("manifest.json"), &m)?;
    commit(tmp, out)
}
pub fn home() -> Result<PathBuf> {
    let user = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .context("HOME unavailable")?;
    let root = PathBuf::from(user).join(".fieldlab-frc");
    fs::create_dir_all(&root)?;
    dir(&root)?;
    Ok(root)
}
pub fn install(p: &Path) -> Result<PathBuf> {
    let (s, _) = open(p)?;
    let out = home()?.join(format!("{}@{}", s.id, s.revision));
    import(
        &p.join("season.json"),
        &p.join("apriltags.json"),
        &p.join("assets"),
        &out,
    )?;
    Ok(out)
}

/// Omit dynamic props from the static mesh without changing the source cache.
pub fn mesh_data(cad: &Path, indices: bool, hidden: &[String]) -> Result<Vec<u8>> {
    dir(cad)?;
    let file = usize::from(indices) + 1;
    let bytes = read(&cad.join(ASSETS[file]), 192000000)?;
    let cache: Cache = load(&cad.join("cache.json"))?;
    ensure!(hash(&bytes) == cache.files[file], "E_HASH mesh");
    if !indices || hidden.is_empty() {
        return Ok(bytes);
    }
    let g: serde_json::Value = load(&cad.join(ASSETS[0]))?;
    let mut out = Vec::with_capacity(bytes.len());
    let mut offset = 0;
    for p in g["parts"].as_array().context("E_MESH parts")? {
        let n = p["count"]
            .as_u64()
            .filter(|&n| n <= 16000000)
            .context("E_MESH invalid count")? as usize;
        let end = offset + n * 12;
        ensure!(end <= bytes.len(), "E_MESH invalid range");
        let name = p["name"].as_str().context("E_MESH name")?;
        if !hidden.iter().any(|h| h == name) {
            out.extend_from_slice(&bytes[offset..end])
        }
        offset = end;
    }
    ensure!(offset == bytes.len(), "E_MESH invalid range");
    Ok(out)
}

/// Triangle count and CAD color of each visible part, in mesh order, so a view can tint
/// the index buffer `mesh_data` returns. Parts converted without color give None.
pub fn mesh_tints(cad: &Path, hidden: &[String]) -> Result<Vec<(u32, Option<String>)>> {
    dir(cad)?;
    let g: serde_json::Value = load(&cad.join(ASSETS[0]))?;
    g["parts"]
        .as_array()
        .context("E_MESH parts")?
        .iter()
        .filter(|p| {
            !hidden
                .iter()
                .any(|h| Some(h.as_str()) == p["name"].as_str())
        })
        .map(|p| {
            let n = p["count"].as_u64().filter(|&n| n <= 16000000);
            let color = p["color"].as_str().filter(|c| {
                c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
            });
            Ok((
                n.context("E_MESH invalid count")? as u32,
                color.map(str::to_owned),
            ))
        })
        .collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    /// What the packaged converter unpacked goes away however it ended, and it gets no keys.
    #[test]
    fn a_stopped_converter_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        for (wait, stop) in [("0", false), ("30", true)] {
            let said = dir.path().join(format!("said{wait}"));
            let mut c = Command::new("/bin/sh");
            c.arg("-c")
                .arg(format!("mkdir \"$TMPDIR/_MEI1\"; echo \"$TMPDIR|$ONSHAPE_SECRET_KEY\" > \"$0.new\"; mv \"$0.new\" \"$0\"; exec sleep {wait}"))
                .arg(&said)
                .env("ONSHAPE_SECRET_KEY", "not for you");
            let cancel = AtomicBool::new(false);
            let ended = thread::scope(|s| {
                let run = s.spawn(|| run_converter(c, 60, &cancel, &|_| ()));
                while !said.exists() {
                    thread::sleep(Duration::from_millis(5));
                }
                cancel.store(stop, Ordering::Relaxed);
                run.join().unwrap()
            });
            assert_eq!(ended.is_err(), stop);
            let text = fs::read_to_string(&said).unwrap();
            let (place, key) = text.trim_end().split_once('|').unwrap();
            assert_eq!(key, "");
            assert!(place.len() > 1 && !Path::new(place).exists(), "{place}");
        }
    }
}
