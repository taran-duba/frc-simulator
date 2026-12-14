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
    Ok(fs::read(file)?)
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
fn parent(p: &Path) -> &Path {
    p.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
fn dir(p: &Path) -> Result<()> {
    ensure!(p.symlink_metadata()?.is_dir(), "E_PATH expected directory");
    Ok(())
}
fn commit(temp: TempDir, out: &Path) -> Result<()> {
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
fn converter() -> String {
    hash(include_bytes!("../tools/convert.py"))
}
fn verify(p: &Path) -> Result<Cache> {
    dir(p)?;
    let c: Cache = load(&p.join("cache.json"))?;
    ensure!(c.converter == converter(), "E_STALE converter");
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
pub fn prepare(step: &Path, out: &Path, cancel: &AtomicBool) -> Result<serde_json::Value> {
    ensure!(
        matches!(
            step.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
                .as_str(),
            "step" | "stp"
        ),
        "E_STEP extension"
    );
    let source = hash(&read(step, 512 << 20)?);
    if out.exists() {
        ensure!(
            verify(out)?.source == source,
            "E_STALE source changed, use new output"
        );
        eprintln!("Cache hit");
        return load(&out.join(ASSETS[0]));
    }
    let tmp = TempDir::new_in(parent(out))?;
    eprintln!("Converting {source}");
    let exe = std::env::current_exe()?;
    let bin = exe.parent().context("missing executable directory")?;
    let mut command = if matches!(
        bin.file_name().and_then(|s| s.to_str()),
        Some("MacOS" | "Resources")
    ) {
        Command::new(bin.with_file_name("Resources").join("field-converter"))
    } else {
        let mut dev = Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/work/venv/bin/python"));
        dev.arg("-I")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/convert.py"));
        dev
    };
    let mut child = command
        .arg(step)
        .arg(tmp.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .context("Run npm run cad first")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "E_CAD {status}");
            break;
        }
        if cancel.load(Ordering::Relaxed) || start.elapsed().as_secs() > 600 {
            let _ = child.kill();
            child.wait()?;
            bail!("E_STOP cancelled or timed out")
        }
        thread::sleep(Duration::from_millis(100));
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
fn validation(m: &Manifest, s: &Season) -> serde_json::Value {
    let mut v = crate::validation::report(s);
    v["inputs"] = serde_json::json!({"definition":m.definition,"tags":m.tags,"cad":m.cad});
    v
}
fn checked(p: &Path) -> Result<(Manifest, Season, Layout)> {
    let stored: Manifest = load(&p.join("manifest.json"))?;
    ensure!(
        matches!(stored.version, 1 | 2),
        "E_VERSION package manifest"
    );
    let (m, s, l) = manifest(p, stored.version)?;
    ensure!(m == stored, "E_MANIFEST stale or corrupted");
    if m.version == 2 || p.join("validation.json").symlink_metadata().is_ok() {
        let saved: serde_json::Value = load(&p.join("validation.json"))?;
        ensure!(
            saved == validation(&m, &s),
            "E_REPORT stale validation.json"
        );
    }
    Ok((m, s, l))
}
pub fn open(p: &Path) -> Result<(Season, Layout)> {
    let (_, s, l) = checked(p)?;
    Ok((s, l))
}
pub fn package_report(p: &Path) -> Result<serde_json::Value> {
    let (m, s, _) = checked(p)?;
    Ok(validation(&m, &s))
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
    let (m, s, _) = manifest(p, 2)?;
    save(&p.join("validation.json"), &validation(&m, &s))?;
    read(&p.join("validation.json"), LIMIT)?;
    save(&p.join("manifest.json"), &m)?;
    commit(tmp, out)
}
pub fn home() -> Result<PathBuf> {
    let root =
        PathBuf::from(std::env::var_os("HOME").context("HOME unavailable")?).join(".fieldlab-frc");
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
