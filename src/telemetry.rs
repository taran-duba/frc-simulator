//! Neutral telemetry ingestion, fitting and model validation. Contract: docs/FIDELITY_SPEC.md
//! section 5.
//!
//! Two CSV layouts are read, both with a header row and units in the column names:
//!
//! - **drive log**: `timestamp_s` plus any of [`COLUMNS`]. A column map (JSON, [`ColumnMap`])
//!   renames, scales and offsets the columns of another export (for example an AdvantageScope
//!   CSV export of an AdvantageKit log) into these names. This module does not read WPILOG
//!   files; export to CSV first.
//! - **event log**: `timestamp_s,event[,value]` with the event names in [`EVENTS`].
//!
//! Lines starting with `#` are comments. A comment containing `SYNTHETIC` marks the file as
//! generated test data, and everything fitted from it is labeled synthetic. Every comment line
//! is scanned for that mark; only the first [`MAX_COMMENTS`] are kept, each cut to
//! [`MAX_COMMENT_BYTES`].
//!
//! Input checks: size and row limits, a header with a timestamp, no repeated columns,
//! strictly increasing timestamps. Rows with a missing or non-numeric value in a used column
//! are dropped and counted (never interpolated).
//!
//! Model validation (running the engine against measured outcomes) lives in
//! [`crate::calibration::check`].
pub mod fit;
pub mod synthetic;

use anyhow::{bail, ensure, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Largest log file read, bytes.
pub const MAX_BYTES: u64 = 64 << 20;
/// Most data rows read from one file.
pub const MAX_ROWS: usize = 1_000_000;
/// Most columns in one file.
pub const MAX_COLUMNS: usize = 1024;
/// Comment lines kept per file (all of them are scanned for `SYNTHETIC`).
pub const MAX_COMMENTS: usize = 64;
/// Longest comment kept, bytes; a longer one is cut at a character boundary.
pub const MAX_COMMENT_BYTES: usize = 256;
/// The time column every drive and event log needs.
pub const TIME: &str = "timestamp_s";
/// Neutral drive-log columns. Field frame, SI units, angles counter-clockwise.
pub const COLUMNS: [&str; 9] = [
    "x_m",
    "y_m",
    "heading_rad",
    "vx_mps",
    "vy_mps",
    "omega_radps",
    "cmd_vx_mps",
    "cmd_vy_mps",
    "cmd_omega_radps",
];
/// Event names the fitter understands. Other names are kept, counted and ignored.
pub const EVENTS: [&str; 12] = [
    "intake_attempt",
    "intake_acquired",
    "intake_miss",
    "shot",
    "jam",
    "score",
    "place_start",
    "place_done",
    "place_failed",
    "climb_start",
    "climb_done",
    "climb_failed",
];

/// How one neutral column is computed from a column of the export:
/// `neutral = raw × scale + offset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub from: String,
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default)]
    pub offset: f64,
}
fn one() -> f64 {
    1.
}
/// A column map document (`fieldlab-column-map`, version 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ColumnMap {
    pub format: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Neutral column name to the export column it is read from.
    pub columns: BTreeMap<String, Mapping>,
}
pub const MAP_FORMAT: &str = "fieldlab-column-map";

impl ColumnMap {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() <= 1 << 20,
            "E_TEL_MAP column map is larger than 1 MiB"
        );
        let map: ColumnMap = serde_json::from_slice(bytes)
            .map_err(|e| anyhow::anyhow!("E_TEL_MAP not a column map: {e}"))?;
        map.check()?;
        Ok(map)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.format == MAP_FORMAT && self.version == 1,
            "E_TEL_MAP expected format {MAP_FORMAT} version 1"
        );
        ensure!(
            !self.columns.is_empty() && self.columns.len() <= 64,
            "E_TEL_MAP map 1 to 64 columns"
        );
        for (name, m) in &self.columns {
            ensure!(
                name == TIME
                    || COLUMNS.contains(&name.as_str())
                    || name == "event"
                    || name == "value",
                "E_TEL_MAP '{name}' is not a neutral column; use {TIME}, {}, event or value",
                COLUMNS.join(", ")
            );
            ensure!(
                m.scale.is_finite() && m.scale != 0. && m.offset.is_finite(),
                "E_TEL_MAP {name}: scale must be finite and non-zero, offset finite"
            );
            ensure!(
                !m.from.is_empty() && m.from.len() <= 512,
                "E_TEL_MAP {name}: 'from' must name a column"
            );
        }
        Ok(())
    }
}

/// A CSV with its header parsed. Data rows stay as borrowed lines and are split one at a time
/// when read, and a split stops at the header width (at [`MAX_COLUMNS`] for the header), so
/// memory is the file, one row of at most that many cells and at most [`MAX_COMMENTS`] short
/// comments, whatever the file holds.
struct Table<'a> {
    header: Vec<String>,
    /// (1-based line number, line) of every data row.
    rows: Vec<(usize, &'a str)>,
    synthetic: bool,
    comments: Vec<String>,
    /// Comment lines scanned but not kept.
    comments_omitted: usize,
}
impl Table<'_> {
    /// The cells of one data row, checked against the header width.
    fn cells(&self, (n, line): (usize, &str)) -> Result<Vec<String>> {
        let width = self.header.len();
        let cells = split(line, width).map_err(|e| match e {
            Split::Wide => {
                anyhow::anyhow!("E_TEL_CSV line {n}: more than {width} cells for {width} columns")
            }
            Split::Quote => anyhow::anyhow!("E_TEL_CSV line {n}: unterminated quote"),
        })?;
        ensure!(
            cells.len() == width,
            "E_TEL_CSV line {n}: {} cells for {width} columns",
            cells.len(),
        );
        Ok(cells)
    }
}

/// Why a line could not be split.
enum Split {
    /// More than the allowed number of cells; the rest of the line was not read.
    Wide,
    Quote,
}
/// A field with surrounding whitespace removed in place (no second copy of a long cell).
fn trimmed(mut field: String) -> String {
    let end = field.trim_end().len();
    field.truncate(end);
    let start = field.len() - field.trim_start().len();
    field.drain(..start);
    field
}
/// Splits one CSV line into at most `max` cells and stops as soon as there would be more.
/// Fields may be quoted with `"`; a doubled `""` inside quotes is a literal quote. Quoted
/// fields cannot span lines.
fn split(line: &str, max: usize) -> Result<Vec<String>, Split> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    let mut started = false;
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, c) => field.push(c),
            (false, '"') if !started => {
                quoted = true;
                started = true;
            }
            (false, ',') => {
                // This comma starts cell number out.len() + 2.
                if out.len() + 1 >= max {
                    return Err(Split::Wide);
                }
                out.push(trimmed(std::mem::take(&mut field)));
                started = false;
            }
            (false, c) => {
                if !c.is_whitespace() {
                    started = true;
                }
                field.push(c)
            }
        }
    }
    if quoted {
        return Err(Split::Quote);
    }
    out.push(trimmed(field));
    Ok(out)
}

fn table(bytes: &[u8]) -> Result<Table<'_>> {
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "E_TEL_SIZE file is larger than {MAX_BYTES} bytes"
    );
    let text = std::str::from_utf8(bytes).map_err(|_| anyhow::anyhow!("E_TEL_CSV not UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines().enumerate();
    let mut comments = Vec::new();
    let mut comments_omitted = 0;
    let mut synthetic = false;
    let mut comment = |c: &str| {
        let c = c.trim();
        synthetic |= c.contains("SYNTHETIC");
        if comments.len() < MAX_COMMENTS {
            let mut end = c.len().min(MAX_COMMENT_BYTES);
            while !c.is_char_boundary(end) {
                end -= 1;
            }
            comments.push(c[..end].to_string());
        } else {
            comments_omitted += 1;
        }
    };
    let header = loop {
        let Some((_, line)) = lines.next() else {
            bail!("E_TEL_HEADER no header row");
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(c) = line.strip_prefix('#') {
            comment(c);
            continue;
        }
        break split(line, MAX_COLUMNS).map_err(|e| match e {
            Split::Wide => anyhow::anyhow!("E_TEL_HEADER at most {MAX_COLUMNS} columns"),
            Split::Quote => anyhow::anyhow!("E_TEL_CSV unterminated quote in the header"),
        })?;
    };
    let mut seen = std::collections::HashSet::new();
    for h in &header {
        ensure!(
            !h.is_empty() && seen.insert(h.as_str()),
            "E_TEL_HEADER empty or repeated column name '{h}'"
        );
    }
    let mut rows = Vec::new();
    for (n, line) in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(c) = trimmed.strip_prefix('#') {
            comment(c);
            continue;
        }
        ensure!(
            rows.len() < MAX_ROWS,
            "E_TEL_ROWS more than {MAX_ROWS} data rows"
        );
        rows.push((n + 1, line));
    }
    Ok(Table {
        header,
        rows,
        synthetic,
        comments,
        comments_omitted,
    })
}

/// Column index, scale and offset of a neutral column in a table, or None when absent.
fn locate(t: &Table, map: Option<&ColumnMap>, name: &str) -> Result<Option<(usize, f64, f64)>> {
    let index = |from: &str| t.header.iter().position(|h| h == from);
    match map {
        Some(m) => match m.columns.get(name) {
            Some(mapping) => Ok(Some((
                index(&mapping.from).ok_or_else(|| {
                    anyhow::anyhow!(
                        "E_TEL_MAP {name} is mapped from '{}', which is not a column of this file",
                        mapping.from
                    )
                })?,
                mapping.scale,
                mapping.offset,
            ))),
            None => Ok(None),
        },
        None => Ok(index(name).map(|i| (i, 1., 0.))),
    }
}

/// A drive log in neutral columns.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DriveLog {
    /// SHA-256 of the file as read.
    pub sha256: String,
    /// Marked SYNTHETIC in a comment line.
    pub synthetic: bool,
    /// The first [`MAX_COMMENTS`] comment lines, each at most [`MAX_COMMENT_BYTES`].
    pub comments: Vec<String>,
    /// Comment lines past [`MAX_COMMENTS`], scanned for SYNTHETIC but not kept.
    pub comments_omitted: usize,
    pub t: Vec<f64>,
    /// Neutral column name to values, one per kept row.
    pub columns: BTreeMap<String, Vec<f64>>,
    /// Rows dropped for a missing or non-numeric value in a used column.
    pub dropped: usize,
    /// Columns of the file that were not used.
    pub ignored: Vec<String>,
}
impl DriveLog {
    pub fn get(&self, name: &str) -> Option<&[f64]> {
        self.columns.get(name).map(Vec::as_slice)
    }
}

fn number(cell: &str) -> Option<f64> {
    let v: f64 = cell.parse().ok()?;
    v.is_finite().then_some(v)
}

/// Reads a drive log. Without a map the file must use the neutral column names.
pub fn read_drive(bytes: &[u8], map: Option<&ColumnMap>) -> Result<DriveLog> {
    let mut t = table(bytes)?;
    let Some(time) = locate(&t, map, TIME)? else {
        bail!(
            "E_TEL_HEADER missing the {TIME} column{}",
            if map.is_some() {
                " (map it in the column map)"
            } else {
                ""
            }
        );
    };
    let mut at = vec![];
    for name in COLUMNS {
        if let Some(found) = locate(&t, map, name)? {
            at.push((name, found));
        }
    }
    ensure!(
        !at.is_empty(),
        "E_TEL_HEADER no drive columns: expected some of {}",
        COLUMNS.join(", ")
    );
    let used: Vec<usize> = std::iter::once(time.0)
        .chain(at.iter().map(|(_, (i, _, _))| *i))
        .collect();
    let ignored = t
        .header
        .iter()
        .enumerate()
        .filter(|(i, _)| !used.contains(i))
        .map(|(_, h)| h.clone())
        .collect();
    let mut log = DriveLog {
        sha256: crate::package::hash(bytes),
        synthetic: t.synthetic,
        comments: std::mem::take(&mut t.comments),
        comments_omitted: t.comments_omitted,
        t: vec![],
        columns: at.iter().map(|(n, _)| (n.to_string(), vec![])).collect(),
        dropped: 0,
        ignored,
    };
    let read = |row: &[String], (i, scale, offset): (usize, f64, f64)| {
        number(&row[i]).map(|v| v * scale + offset)
    };
    for &line in &t.rows {
        let row = t.cells(line)?;
        let row = row.as_slice();
        let values: Option<Vec<f64>> = std::iter::once(time)
            .chain(at.iter().map(|(_, f)| *f))
            .map(|f| read(row, f))
            .collect();
        let Some(values) = values else {
            log.dropped += 1;
            continue;
        };
        log.t.push(values[0]);
        for ((name, _), v) in at.iter().zip(&values[1..]) {
            log.columns.get_mut(*name).expect("listed").push(*v);
        }
    }
    ensure!(
        log.t.len() >= 10,
        "E_TEL_ROWS only {} usable rows ({} dropped for missing or non-numeric values)",
        log.t.len(),
        log.dropped
    );
    if let Some(k) = log.t.windows(2).position(|w| w[1] <= w[0]) {
        bail!(
            "E_TEL_TIME timestamps must increase strictly: kept row {} at {} s follows {} s",
            k + 2,
            log.t[k + 1],
            log.t[k]
        );
    }
    Ok(log)
}

/// One logged event.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub t: f64,
    pub event: String,
    pub value: Option<f64>,
}
/// An event log.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventLog {
    pub sha256: String,
    pub synthetic: bool,
    /// The first [`MAX_COMMENTS`] comment lines, each at most [`MAX_COMMENT_BYTES`].
    pub comments: Vec<String>,
    /// Comment lines past [`MAX_COMMENTS`], scanned for SYNTHETIC but not kept.
    pub comments_omitted: usize,
    pub events: Vec<Event>,
    /// Rows dropped for a missing or non-numeric timestamp or an empty event name.
    pub dropped: usize,
    /// Event names not in [`EVENTS`], with counts.
    pub unknown: BTreeMap<String, usize>,
}
impl EventLog {
    pub fn count(&self, name: &str) -> usize {
        self.events.iter().filter(|e| e.event == name).count()
    }
}

/// Reads an event log. Timestamps must not decrease (several events may share one time).
pub fn read_events(bytes: &[u8], map: Option<&ColumnMap>) -> Result<EventLog> {
    let mut t = table(bytes)?;
    let Some(time) = locate(&t, map, TIME)? else {
        bail!("E_TEL_HEADER missing the {TIME} column");
    };
    // The event column is read by name only (a scale makes no sense for text); the value
    // column, like the time, gets the map's scale and offset.
    let column = |name: &str| {
        let from = map
            .and_then(|m| m.columns.get(name))
            .map_or(name, |m| m.from.as_str());
        t.header.iter().position(|h| h == from)
    };
    let Some(event) = column("event") else {
        bail!("E_TEL_HEADER missing the event column");
    };
    let value = column("value").map(|i| {
        map.and_then(|m| m.columns.get("value"))
            .map_or((i, 1., 0.), |m| (i, m.scale, m.offset))
    });
    let mut log = EventLog {
        sha256: crate::package::hash(bytes),
        synthetic: t.synthetic,
        comments: std::mem::take(&mut t.comments),
        comments_omitted: t.comments_omitted,
        events: vec![],
        dropped: 0,
        unknown: BTreeMap::new(),
    };
    for &line in &t.rows {
        let row = t.cells(line)?;
        let name = row[event].trim();
        let Some(at) = number(&row[time.0]).filter(|_| !name.is_empty()) else {
            log.dropped += 1;
            continue;
        };
        if !EVENTS.contains(&name) {
            *log.unknown.entry(name.to_string()).or_default() += 1;
        }
        log.events.push(Event {
            t: at * time.1 + time.2,
            event: name.to_string(),
            value: value.and_then(|(i, scale, offset)| number(&row[i]).map(|v| v * scale + offset)),
        });
    }
    ensure!(
        !log.events.is_empty(),
        "E_TEL_ROWS no usable events ({} rows dropped)",
        log.dropped
    );
    if let Some(k) = log.events.windows(2).position(|w| w[1].t < w[0].t) {
        bail!(
            "E_TEL_TIME event timestamps must not decrease: event {} at {} s follows {} s",
            k + 2,
            log.events[k + 1].t,
            log.events[k].t
        );
    }
    Ok(log)
}
