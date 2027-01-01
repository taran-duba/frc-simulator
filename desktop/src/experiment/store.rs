//! Saved experiments: one record file per experiment in the app's experiments directory, with a
//! small sidecar for the editable display name and the cached list entry.
//!
//! Layout, under `~/.fieldlab-frc/experiments/`:
//! - `<id>.json`: the record exactly as the core engine serialized it (version 2 experiment or
//!   sweep, or an imported version 1 comparison). Never rewritten after it is saved.
//! - `<id>.meta.json`: `{format, version, entry}`, where `entry` is the list row, including the
//!   display name. Renaming rewrites only this file.
//!
//! The record's `checksum` covers the whole record, `spec.name` included, so a rename that
//! edited the record would fail `verify`. The display name therefore lives in the sidecar and
//! the record keeps the name it was run with. A missing or unreadable sidecar is rebuilt from the
//! verified record, which resets the display name to the record's own name. A sidecar whose
//! recorded size differs from the record file's is stale and is rebuilt the same way, keeping
//! the display name.
//!
//! Ids are `YYYYMMDD-HHMMSS-mmm-xxxxxxxx` (UTC save time, then 8 hex digits of a SHA-256 over the
//! record, the clock and a process counter). A record is linked into place without clobbering,
//! so even a colliding id can never replace an existing file; the save retries with a new id.
use super::*;
use anyhow::bail;
use frc_sim::experiment::{
    legacy::{read_record, Record},
    range::Order,
    Inputs, Kind, Status,
};
use frc_sim::stats::Verdict;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicU64;

/// Largest record file the library reads, imports or writes.
pub(crate) const MAX_RECORD: u64 = 64 << 20;
const META_FORMAT: &str = "fieldlab-experiment-meta";
/// `format` of an imported version 1 comparison in list rows.
pub(crate) const LEGACY_FORMAT: &str = "comparison-v1";
/// Longest display name.
pub(crate) const MAX_NAME: usize = 120;

/// One row of `experiment_list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub id: String,
    /// Display name. Starts as the record's own name; `experiment_rename` changes only this.
    pub name: String,
    /// `fieldlab-experiment`, `fieldlab-sweep`, `fieldlab-range` or `comparison-v1`.
    pub format: String,
    pub kind: Kind,
    /// A version 1 single-seed comparison, read through the legacy path.
    pub legacy: bool,
    pub question: String,
    /// When the job started running, as recorded in the record. Absent on version 1 records.
    pub created: Option<String>,
    /// When this copy was saved to the library (UTC, from the id).
    pub saved: String,
    pub status: Status,
    /// Seeds requested.
    pub seeds: usize,
    /// Seeds the statistics cover: complete pairs (experiments) or matched seeds (sweeps).
    pub covered: usize,
    /// Metric key of the headline.
    pub primary: String,
    /// Verdict on `primary`. Sweeps and ranges have none; see `best` and `order`.
    pub verdict: Option<Verdict>,
    /// Sweeps only: the value with the best mean on the metric (no significance claim), as the
    /// record's `best` field holds it.
    pub best: Option<f64>,
    /// Sweeps only: another value shares the best mean, so no value is best and `best` names
    /// the first of them by convention (`sweep::unique_best`). Absent when false, and in rows
    /// cached before it was recorded.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub best_shared: bool,
    /// Ranges only: what the levels say about the order of two designs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Order>,
    /// Nominal or Uncertain inputs. Absent on version 1 records and ranges, which do not say.
    pub inputs: Option<Inputs>,
    /// The `run` of the job that saved this record (`experiment_start` returns it). Unlike a job
    /// id it is unique across launches. Absent on imports, and in rows cached before it existed
    /// or rebuilt without a sidecar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// SHA-256 of the record file.
    pub sha256: String,
    /// Size of the record file in bytes.
    pub bytes: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Meta {
    format: String,
    version: u32,
    entry: Entry,
    /// What the run's own matches showed about the game (`frc_sim::advice::matches`). Absent when
    /// nobody looked: an import, a robot alone, or a sweep. Lost with the sidecar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    advice: Option<Value>,
}

/// A verified record, described for the list and for `experiment_open`.
pub(crate) struct Described {
    pub entry: Entry,
    /// The record (version 2), or the converted version 1 summary.
    pub record: Value,
    /// Version 1 only: the stored comparison as written.
    pub original: Option<Value>,
}

/// Reads and verifies record bytes with the core reader and describes them. The entry has an
/// empty `id` and `saved`.
pub(crate) fn describe(bytes: &[u8]) -> Result<Described> {
    let sha256 = hash(bytes);
    let row = |name: String, format: &str, kind: Kind, question: String| Entry {
        id: String::new(),
        name,
        format: format.into(),
        kind,
        legacy: false,
        question,
        created: None,
        saved: String::new(),
        status: Status::Complete,
        seeds: 0,
        covered: 0,
        primary: String::new(),
        verdict: None,
        best: None,
        best_shared: false,
        order: None,
        inputs: None,
        run: None,
        sha256: sha256.clone(),
        bytes: bytes.len() as u64,
    };
    Ok(match read_record(bytes)? {
        Record::Experiment(r) => {
            let s = &r.summary;
            let entry = Entry {
                created: r.created.clone(),
                status: r.status,
                seeds: s.requested,
                covered: s.pairs,
                primary: s.primary.clone(),
                verdict: Some(s.verdict),
                inputs: Some(r.provenance.inputs),
                ..row(
                    r.spec.name.clone(),
                    &r.format,
                    r.spec.kind,
                    r.spec.question.clone(),
                )
            };
            Described {
                entry,
                record: serde_json::to_value(&r)?,
                original: None,
            }
        }
        Record::Sweep(r) => {
            let entry = Entry {
                created: r.created.clone(),
                status: r.status,
                seeds: r.spec.seeds.len(),
                covered: r.analysis.matched,
                primary: r.spec.metric.clone(),
                best: r.analysis.best,
                best_shared: r.analysis.best.is_some()
                    && frc_sim::experiment::sweep::unique_best(&r).is_none(),
                inputs: Some(r.inputs),
                ..row(
                    r.spec.name.clone(),
                    &r.format,
                    Kind::Sensitivity,
                    r.spec.question.clone(),
                )
            };
            Described {
                entry,
                record: serde_json::to_value(&r)?,
                original: None,
            }
        }
        Record::Range(r) => {
            let entry = Entry {
                created: r.created.clone(),
                status: r.status,
                seeds: r.spec.seeds.len(),
                covered: r.seeds.len(),
                primary: r.metric.clone(),
                order: Some(r.order),
                ..row(
                    r.spec.name.clone(),
                    &r.format,
                    Kind::Range,
                    r.spec.question.clone(),
                )
            };
            Described {
                entry,
                record: serde_json::to_value(&r)?,
                original: None,
            }
        }
        Record::Legacy(r) => {
            let entry = Entry {
                legacy: true,
                seeds: 1,
                covered: r.summary.pairs,
                primary: r.summary.primary.clone(),
                verdict: Some(r.summary.verdict),
                ..row(
                    format!(
                        "Legacy comparison: {} on {}",
                        r.parameter.label.to_lowercase(),
                        r.robot
                    ),
                    LEGACY_FORMAT,
                    Kind::SingleVariable,
                    "Version 1 single-seed comparison (legacy record)".into(),
                )
            };
            Described {
                entry,
                record: serde_json::to_value(&r)?,
                original: Some(serde_json::from_slice(bytes)?),
            }
        }
    })
}

/// Civil UTC date and time from the system clock.
fn civil_now() -> (i64, u64, u64, u64, u64, u64, u32) {
    civil(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default(),
    )
}
/// Civil UTC date and time of a time since 1970-01-01T00:00:00Z: (year, month, day, hour,
/// minute, second, millisecond).
fn civil(now: Duration) -> (i64, u64, u64, u64, u64, u64, u32) {
    let secs = now.as_secs();
    let (days, rest) = (secs / 86400, secs % 86400);
    // Days since 1970-01-01 to a proleptic Gregorian date (the CLI's `timestamp` algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        year,
        month as u64,
        day as u64,
        rest / 3600,
        rest % 3600 / 60,
        rest % 60,
        now.subsec_millis(),
    )
}
/// UTC time as RFC 3339 text, recorded as a record's `created` (taken when the job starts
/// running, because the core receives it in `Options` before the trials run).
pub(crate) fn timestamp() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    stamp(now.unwrap_or_default())
}
/// A time since 1970 as RFC 3339 text.
pub(crate) fn stamp(at: Duration) -> String {
    let (y, mo, d, h, mi, s, _) = civil(at);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}
static COUNTER: AtomicU64 = AtomicU64::new(0);
/// An id no other call returns: time, clock, counter and process. Names records and runs.
pub(crate) fn new_id(bytes: &[u8]) -> String {
    let (y, mo, d, h, mi, s, ms) = civil_now();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut seed = bytes.to_vec();
    seed.extend_from_slice(format!("{nanos}/{n}/{}", std::process::id()).as_bytes());
    format!(
        "{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}-{ms:03}-{}",
        &hash(&seed)[..8]
    )
}
/// True for an id this library creates. Nothing else names a file, so a path built from a
/// checked id cannot leave the experiments directory.
pub(crate) fn valid_record_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 28
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 15 | 19 => *c == b'-',
            0..=18 => c.is_ascii_digit(),
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(c),
        })
}
/// "2026-12-16T15:30:12.345Z" from an id.
fn saved_at(id: &str) -> String {
    format!(
        "{}-{}-{}T{}:{}:{}.{}Z",
        &id[0..4],
        &id[4..6],
        &id[6..8],
        &id[9..11],
        &id[11..13],
        &id[13..15],
        &id[16..19]
    )
}
/// A display name: 1 to 120 characters after trimming, no control characters.
pub(crate) fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    ensure!(
        !name.is_empty() && name.chars().count() <= MAX_NAME && !name.chars().any(char::is_control),
        "E_NAME use 1 to {MAX_NAME} characters without line breaks or control characters"
    );
    Ok(name.into())
}
/// Writes `bytes` to a temporary file next to `dest`, then links it into place: never replacing
/// an existing file unless `replace` is set.
fn write_file(dest: &Path, bytes: &[u8], replace: bool) -> Result<(), std::io::Error> {
    let folder = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if replace {
        return temp.persist(dest).map(drop).map_err(|e| e.error);
    }
    match temp.persist_noclobber(dest) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Err(e.error),
        // FAT and exFAT drives and some network shares support neither an exclusive rename
        // (macOS answers ENOTSUP) nor hard links, so a no-clobber persist fails there even for
        // a new name. Fall back to creating the file exclusively: still never replacing an
        // existing file, though not atomic (a crash can leave a partial file, which fails
        // verification on import).
        Err(e) => {
            drop(e.file);
            write_new(dest, bytes)
        }
    }
}
/// Creates `dest`, failing if anything already exists there, and writes `bytes` to it. A
/// partial file is removed when the write fails.
fn write_new(dest: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(file);
        let _ = fs::remove_file(dest);
    }
    written
}

#[derive(Clone)]
pub(crate) struct Store {
    dir: PathBuf,
}
impl Store {
    /// Opens (creating it if needed) a library directory. It must be a real directory, not a
    /// link.
    pub(crate) fn open(dir: PathBuf) -> Result<Store> {
        fs::create_dir_all(&dir)
            .with_context(|| format!("E_LIBRARY cannot create {}", dir.display()))?;
        ensure!(
            dir.symlink_metadata()?.is_dir(),
            "E_LIBRARY {} must be a folder, not a link",
            dir.display()
        );
        Ok(Store { dir })
    }
    /// Brings back a folder deleted while the app runs, so a finished experiment is not lost.
    fn present(&self) -> Result<()> {
        fs::create_dir_all(&self.dir).with_context(|| {
            format!(
                "E_WRITE cannot use the experiment library {}",
                self.dir.display()
            )
        })
    }
    #[cfg(test)]
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }
    fn record_path(&self, id: &str) -> Result<PathBuf> {
        ensure!(
            valid_record_id(id),
            "E_ID {id:?} is not a saved experiment id. Use an id from the experiment list"
        );
        Ok(self.dir.join(format!("{id}.json")))
    }
    fn meta_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.meta.json"))
    }
    /// The stored record file of `id`, which must be a regular file inside the library.
    fn existing(&self, id: &str) -> Result<PathBuf> {
        let path = self.record_path(id)?;
        match path.symlink_metadata() {
            Ok(m) if m.is_file() => Ok(path),
            Ok(_) => bail!("E_ID saved experiment {id} is not a regular file; it was left alone"),
            Err(_) => {
                bail!("E_MISSING saved experiment {id} does not exist. Refresh the experiment list")
            }
        }
    }
    fn write_meta(&self, entry: &Entry, advice: Option<Value>) -> Result<()> {
        let meta = Meta {
            format: META_FORMAT.into(),
            version: 1,
            entry: entry.clone(),
            advice,
        };
        write_file(
            &self.meta_path(&entry.id),
            &serde_json::to_vec_pretty(&meta)?,
            true,
        )
        .with_context(|| format!("E_WRITE could not save the name of {}", entry.id))
    }
    /// The sidecar when it is readable and belongs to `id`: the entry and the matches' advice.
    fn read_meta(&self, id: &str) -> Option<(Entry, Option<Value>)> {
        let meta: Meta = load(&self.meta_path(id)).ok()?;
        (meta.format == META_FORMAT && meta.version == 1 && meta.entry.id == id)
            .then_some((meta.entry, meta.advice))
    }
    /// Saves verified record bytes under a new id and returns its list row. `run` names the job
    /// that produced them and `advice` is what its matches showed; an import has neither.
    pub(crate) fn save(
        &self,
        bytes: &[u8],
        run: Option<&str>,
        advice: Option<Value>,
    ) -> Result<Entry> {
        self.present()?;
        ensure!(
            bytes.len() as u64 <= MAX_RECORD,
            "E_SIZE the record is {} MiB, above the {} MiB limit. Use fewer seeds",
            bytes.len() >> 20,
            MAX_RECORD >> 20
        );
        let described = describe(bytes)?;
        for _ in 0..8 {
            let id = new_id(bytes);
            match write_file(&self.record_path(&id)?, bytes, false) {
                Ok(()) => {
                    let entry = Entry {
                        saved: saved_at(&id),
                        id,
                        run: run.map(Into::into),
                        ..described.entry
                    };
                    // The record is saved; a failed sidecar write is rebuilt by the next list.
                    if let Err(e) = self.write_meta(&entry, advice) {
                        eprintln!("Experiment name not saved: {e:#}");
                    }
                    return Ok(entry);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => bail!(
                    "E_WRITE could not save the experiment in {}: {e}. Check free disk space and folder permissions",
                    self.dir.display()
                ),
            }
        }
        bail!("E_WRITE could not find a free experiment id; try again")
    }
    /// The list row of a stored record, from its sidecar or, failing that, from the verified
    /// record (and the sidecar is rewritten). A sidecar whose recorded size differs from the
    /// file's is stale (the record was replaced or edited), so the row is rebuilt from the
    /// verified record, keeping the display name.
    fn entry(&self, id: &str, path: &Path) -> Result<Entry> {
        let size = path.symlink_metadata()?.len();
        let cached = match self.read_meta(id) {
            Some((entry, _)) if entry.bytes == size => return Ok(entry),
            stale => stale.map(|(entry, _)| entry),
        };
        let d = describe(&read(path, MAX_RECORD)?)?;
        let entry = Entry {
            id: id.into(),
            saved: saved_at(id),
            bytes: size,
            run: cached.as_ref().and_then(|e| e.run.clone()),
            name: cached.map_or(d.entry.name.clone(), |e| e.name),
            ..d.entry
        };
        // Another record's matches say nothing about this one, so their advice goes.
        if let Err(e) = self.write_meta(&entry, None) {
            eprintln!("Experiment list entry not cached: {e:#}");
        }
        Ok(entry)
    }
    /// Every saved experiment, newest saved first. A record that cannot be read is listed with
    /// `damaged: true` and the reason, so it can be deleted. Listing does not verify records
    /// that have a sidecar; opening does.
    pub(crate) fn list(&self) -> Result<Vec<Value>> {
        self.present()?;
        let mut rows = vec![];
        for item in fs::read_dir(&self.dir)? {
            let item = item?;
            let Ok(file) = item.file_name().into_string() else {
                continue;
            };
            let Some(id) = file.strip_suffix(".json") else {
                continue;
            };
            if !valid_record_id(id) || !item.file_type()?.is_file() {
                continue;
            }
            let path = item.path();
            rows.push(match self.entry(id, &path) {
                Ok(entry) => serde_json::to_value(entry)?,
                Err(e) => json!({"id":id,"damaged":true,"saved":saved_at(id),
                    "bytes":path.symlink_metadata().map(|m|m.len()).unwrap_or(0),
                    "error":format!("{e:#}")}),
            });
        }
        rows.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
        Ok(rows)
    }
    /// The full verified record. Version 1 records come through the legacy reader and are
    /// labelled `legacy: true`.
    pub(crate) fn open_record(&self, id: &str) -> Result<Value> {
        let path = self.existing(id)?;
        let d = describe(&read(&path, MAX_RECORD)?).with_context(|| {
            format!(
                "E_VERIFY saved experiment {id} failed verification and was not opened. It was edited or damaged after it was saved; delete it, or import an intact exported copy"
            )
        })?;
        let (name, advice) = self
            .read_meta(id)
            .map_or((d.entry.name.clone(), None), |(e, advice)| (e.name, advice));
        let mut reply = json!({"id":id,"name":name,"format":d.entry.format,"kind":d.entry.kind,
            "legacy":d.entry.legacy,"verified":true,"record":d.record});
        if let Some(advice) = advice {
            reply["advice"] = advice;
        }
        if let Some(original) = d.original {
            reply["original"] = original;
        }
        Ok(reply)
    }
    /// Changes the display name. The record file is not touched, so its checksum and
    /// `verify` are unaffected.
    pub(crate) fn rename(&self, id: &str, name: &str) -> Result<Entry> {
        let name = clean_name(name)?;
        let path = self.existing(id)?;
        let entry = Entry {
            name,
            ..self.entry(id, &path)?
        };
        let advice = self.read_meta(id).and_then(|(_, advice)| advice);
        self.write_meta(&entry, advice)?;
        Ok(entry)
    }
    /// Deletes a saved experiment and its sidecar. Only ids of this library are accepted.
    pub(crate) fn delete(&self, id: &str) -> Result<()> {
        let path = self.existing(id)?;
        ensure!(
            path.parent() == Some(self.dir.as_path()),
            "E_ID refusing to delete outside the experiments folder"
        );
        fs::remove_file(&path).with_context(|| format!("E_DELETE could not delete {id}"))?;
        match fs::remove_file(self.meta_path(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                eprintln!("Experiment sidecar of {id} not removed: {e}")
            }
            _ => {}
        }
        Ok(())
    }
    /// Copies a verified record to `dest`. An existing file is replaced only with `overwrite`.
    pub(crate) fn export(&self, id: &str, dest: &Path, overwrite: bool) -> Result<()> {
        let path = self.existing(id)?;
        let bytes = read(&path, MAX_RECORD)?;
        describe(&bytes).with_context(|| {
            format!("E_VERIFY saved experiment {id} failed verification and was not exported")
        })?;
        let folder = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let inside = fs::canonicalize(folder)
            .ok()
            .zip(fs::canonicalize(&self.dir).ok())
            .is_some_and(|(a, b)| a == b);
        ensure!(
            !inside,
            "E_EXPORT choose a folder outside the app's experiment library"
        );
        if let Ok(m) = dest.symlink_metadata() {
            ensure!(
                m.is_file(),
                "E_EXPORT {} is not a regular file and was left alone",
                dest.display()
            );
            ensure!(
                overwrite,
                "E_EXISTS {} already exists and was not replaced. Choose another name, or confirm replacing it",
                dest.display()
            );
        }
        write_file(dest, &bytes, overwrite).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                anyhow::anyhow!(
                    "E_EXISTS {} appeared during the export and was not replaced. Choose another name",
                    dest.display()
                )
            } else {
                anyhow::anyhow!("E_WRITE could not write {}: {e}", dest.display())
            }
        })
    }
    /// Verifies a record file and stores a copy under a new id. Never replaces a saved record.
    /// Also returns the ids of saved records with identical bytes.
    pub(crate) fn import(&self, src: &Path) -> Result<(Entry, Vec<String>)> {
        let bytes = read(src, MAX_RECORD).with_context(|| {
            format!(
                "E_IMPORT could not read {} (a regular file up to {} MiB is required)",
                src.display(),
                MAX_RECORD >> 20
            )
        })?;
        describe(&bytes).with_context(|| {
            format!(
                "E_IMPORT {} is not a valid experiment record and was not imported",
                src.display()
            )
        })?;
        let sha = hash(&bytes);
        let duplicates = self
            .list()?
            .iter()
            .filter(|r| r["sha256"] == sha.as_str())
            .filter_map(|r| r["id"].as_str().map(String::from))
            .collect();
        Ok((self.save(&bytes, None, None)?, duplicates))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates_match_known_utc_times() {
        // Expected values from `date -u -d @<seconds>`, independent of this algorithm.
        let at = |secs: u64, ms: u32| civil(Duration::new(secs, ms * 1_000_000));
        assert_eq!(at(0, 0), (1970, 1, 1, 0, 0, 0, 0));
        assert_eq!(at(951_782_400, 7), (2000, 2, 29, 0, 0, 0, 7));
        assert_eq!(at(1_709_251_199, 999), (2024, 2, 29, 23, 59, 59, 999));
        assert_eq!(at(1_798_416_000, 0), (2026, 12, 28, 0, 0, 0, 0));
        assert_eq!(at(4_107_542_399, 0), (2100, 2, 28, 23, 59, 59, 0));
        assert_eq!(at(4_107_542_400, 0), (2100, 3, 1, 0, 0, 0, 0));
    }

    #[test]
    fn exclusive_fallback_write_never_replaces() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dest = dir.path().join("out.json");
        write_new(&dest, b"first")?;
        assert_eq!(fs::read(&dest)?, b"first");
        let e = write_new(&dest, b"second").unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dest)?, b"first");
        // The normal path refuses an existing file the same way, and replaces only on request.
        let e = write_file(&dest, b"third", false).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dest)?, b"first");
        write_file(&dest, b"fourth", true)?;
        assert_eq!(fs::read(&dest)?, b"fourth");
        // No temporary files are left behind.
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}
