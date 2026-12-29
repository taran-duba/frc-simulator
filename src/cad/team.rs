//! A team's own parts list: what their part numbers and names mean.
//!
//! A team that draws with its own library names parts its own way, and the built-in catalog
//! (`parts`) cannot know them. The team writes one plain file, CSV or JSON, that says for each of
//! its numbers or names what the part is: an entry of the built-in catalog, or its own kind, mass,
//! material, ratio, wheel size and hardness. `apply` writes what the file says into a robot's
//! `Setup`, so the robot folder carries everything it needs and opens the same on a computer that
//! does not have the file.
//!
//! Nothing here guesses. A part that two rows claim equally is left alone and named, a row the
//! file cannot mean is refused with its line, and a value the user typed for a part wins over
//! the file.
use super::parts::{self, Entry, Kind, Ratio, WheelSpec};
use super::{Assembly, MassFrom, Part, PartSetup, Setup};
use crate::package::hash;
use anyhow::{bail, ensure, Context, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const VERSION: u32 = 1;
/// Most rows a file may have, and its size. A team library has a few thousand parts.
const ROWS: usize = 20_000;
pub const BYTES: u64 = 8 << 20;
const INCH: f32 = 0.0254;
const POUND: f32 = 0.453_592_37;
/// Ids of team entries start with this, so they can never be taken for a built-in one.
pub const PREFIX: &str = "team:";

record!(TeamPart {
    /// What the team calls it. Shown in the app.
    label: String,
    /// Part numbers that mean this row. Case and punctuation do not matter.
    #[serde(default, skip_serializing_if="Vec::is_empty")] part_numbers:Vec<String>,
    /// Part or file names that mean this row. `*` stands for any run of characters; case,
    /// punctuation and a copy mark such as "<2>" do not matter.
    #[serde(default, skip_serializing_if="Vec::is_empty")] names:Vec<String>,
    /// Id of the built-in catalog entry this part is, for example "kraken-x60".
    #[serde(default, skip_serializing_if="Option::is_none")] catalog:Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] kind:Option<Kind>,
    /// kg, each.
    #[serde(default, skip_serializing_if="Option::is_none")] mass:Option<f32>,
    /// A material the app knows ("6061", "polycarbonate", "steel"). The mass is then the part's
    /// own volume times its density.
    #[serde(default, skip_serializing_if="Option::is_none")] material:Option<String>,
    /// Motor turns per output turn, for a gearbox or a swerve module.
    #[serde(default, skip_serializing_if="Option::is_none")] ratio:Option<f32>,
    /// m
    #[serde(default, skip_serializing_if="Option::is_none")] wheel_diameter:Option<f32>,
    /// m
    #[serde(default, skip_serializing_if="Option::is_none")] wheel_width:Option<f32>,
    /// Shore A hardness of a wheel or roller tread.
    #[serde(default, skip_serializing_if="Option::is_none")] hardness:Option<f32>,
    #[serde(default, skip_serializing_if="Option::is_none")] teeth:Option<u32>,
    /// Not part of the robot: a game piece, a fixture, a drawing aid.
    #[serde(default, skip_serializing_if="std::ops::Not::not")] leave_out:bool,
    #[serde(default, skip_serializing_if="Option::is_none")] note:Option<String>
});
record!(TeamCatalog {
    version: u32,
    /// The team's name for the list, for example "Team 99999 library".
    name: String,
    parts: Vec<TeamPart>,
    /// Lines of a CSV file that start with # and look like a row: they were skipped as comments.
    /// A part whose name starts with # needs its name in quotes, or in another column.
    #[serde(default, skip_serializing_if="Vec::is_empty")] skipped:Vec<String>
});

/// What applying a team catalog to one robot did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Applied {
    /// Parts that now follow a row, and how many rows that took.
    pub parts: usize,
    pub rows: usize,
    /// Guessed mass before and after, kg.
    pub guessed_before: f32,
    pub guessed_after: f32,
    /// Parts whose own setting was kept instead of the row's.
    pub kept: usize,
    /// Parts that two or more rows claim equally, with those rows. Left alone.
    pub unclear: Vec<Unclear>,
    /// Rows that name a material for a part without a solid, so no mass could be worked out.
    pub hollow: Vec<String>,
    /// Parts a row says to leave out that the user put back. They stay in.
    pub put_back: Vec<String>,
    /// Joints that had no motor and got one, because the catalog says which part is a motor.
    pub joints_set: Vec<String>,
    /// Joints whose motor or ratio is not what the catalog and the CAD's gearing give, each with
    /// both. They are left as they are: the user may have set them.
    pub joints_differ: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Unclear {
    pub part: String,
    pub rows: Vec<String>,
}
/// One line of the list of parts nobody has a figure for.
#[derive(Debug, Clone, Serialize)]
pub struct Unknown {
    pub name: String,
    pub part_number: Option<String>,
    pub count: usize,
    /// kg for all copies together, at the assumed density.
    pub guessed: f32,
    /// cm³, one copy.
    pub volume: f32,
    pub parts: Vec<u32>,
}

/// A name as rows and parts are compared: lower case letters and digits only, copy mark removed.
fn bare(s: &str) -> String {
    let s = s.trim();
    let mut s = s;
    for (open, close) in [("<", ">"), ("(", ")"), (":", "")] {
        if let Some((head, n)) = s.strip_suffix(close).and_then(|x| x.rsplit_once(open)) {
            if (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) {
                s = head.trim();
                break;
            }
        }
    }
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
/// A name pattern in pieces between its `*`.
fn pattern(p: &str) -> Vec<String> {
    p.split('*').map(bare).collect()
}
fn fits(pieces: &[String], name: &str) -> bool {
    if pieces.len() == 1 {
        return pieces[0] == name;
    }
    let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
    if !name.starts_with(first.as_str()) || name.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    if !name[first.len()..].ends_with(last.as_str()) {
        return false;
    }
    for mid in &pieces[1..pieces.len() - 1] {
        match rest.find(mid.as_str()) {
            Some(at) => rest = &rest[at + mid.len()..],
            None => return false,
        }
    }
    true
}

impl TeamCatalog {
    /// Reads a team catalog from a file's bytes: JSON when it starts with `{`, otherwise CSV.
    pub fn read(bytes: &[u8], name: &str) -> Result<Self> {
        ensure!(
            bytes.len() as u64 <= BYTES,
            "E_TEAM the file is over {} MB. A parts list is a few thousand short lines",
            BYTES >> 20
        );
        let text = std::str::from_utf8(bytes).ok().context(
            "E_TEAM the file is not plain text (UTF-8). In Excel choose Save As, CSV UTF-8",
        )?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let out = if text.trim_start().starts_with('{') {
            serde_json::from_str::<TeamCatalog>(text).map_err(|e| {
                anyhow::anyhow!(
                    "E_TEAM the JSON file does not read: {e}. Compare it with the template"
                )
            })?
        } else {
            csv(text, name)?
        };
        out.check()?;
        Ok(out)
    }
    /// Refuses what cannot be used, naming the row.
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.version == VERSION,
            "E_TEAM version {} is not supported; this app reads version {VERSION}",
            self.version
        );
        ensure!(
            !self.name.trim().is_empty() && self.name.len() <= 100,
            "E_TEAM the catalog needs a name of up to 100 characters"
        );
        ensure!(
            self.parts.len() <= ROWS,
            "E_TEAM at most {ROWS} rows, this file has {}",
            self.parts.len()
        );
        let mut numbers: BTreeMap<String, &str> = BTreeMap::new();
        let mut names: BTreeMap<String, &str> = BTreeMap::new();
        for (i, p) in self.parts.iter().enumerate() {
            let row = format!("row {} ({})", i + 1, p.label);
            ensure!(
                !p.label.trim().is_empty() && p.label.len() <= 200,
                "E_TEAM row {} needs a label of up to 200 characters",
                i + 1
            );
            ensure!(
                !p.part_numbers.is_empty() || !p.names.is_empty(),
                "E_TEAM {row} has no part number and no name, so it can never match a part. Fill in part_number or name"
            );
            for n in &p.part_numbers {
                let key = bare(n);
                ensure!(
                    key.len() >= 2,
                    "E_TEAM {row}: part number {n:?} is too short to tell parts apart"
                );
                if let Some(other) = numbers.insert(key, &p.label) {
                    bail!("E_TEAM {row}: part number {n:?} is also on the row {other:?}. A number may mean one thing only");
                }
            }
            for n in &p.names {
                let pieces = pattern(n);
                ensure!(
                    pieces.iter().map(String::len).sum::<usize>() >= 2,
                    "E_TEAM {row}: name {n:?} would match almost anything. Write more of the name"
                );
                if let Some(other) = names.insert(pieces.join("*"), &p.label) {
                    bail!("E_TEAM {row}: name {n:?} is also on the row {other:?}. A name may mean one thing only");
                }
            }
            let base = match p.catalog.as_deref() {
                Some(id) => Some(parts::catalog().entry(id).with_context(|| {
                    format!(
                        "E_TEAM {row}: {id:?} is not an id of the built-in catalog.{} Search it with `frc-sim robot parts WORDS` or in the app's part picker",
                        nearest(id)
                    )
                })?),
                None => None,
            };
            if let Some(m) = &p.material {
                ensure!(
                    parts::density(m).is_some(),
                    "E_TEAM {row}: material {m:?} is not one the app knows. Known: {}",
                    materials().join(", ")
                );
            }
            let positive = |v: Option<f32>, what: &str, most: f32| -> Result<()> {
                ensure!(
                    v.is_none_or(|v| v > 0. && v <= most),
                    "E_TEAM {row}: {what} must be above 0 and at most {most}, not {}",
                    v.unwrap_or_default()
                );
                Ok(())
            };
            ensure!(
                p.mass.is_none_or(|m| (0.0..=100.).contains(&m)),
                "E_TEAM {row}: the mass must be 0 to 100 kg, not {}",
                p.mass.unwrap_or_default()
            );
            positive(p.ratio, "the ratio", 1000.)?;
            positive(p.wheel_diameter, "the wheel diameter in metres", 1.)?;
            positive(p.wheel_width, "the wheel width in metres", 1.)?;
            positive(p.hardness, "the hardness (Shore A)", 100.)?;
            ensure!(
                p.teeth.is_none_or(|t| (4..=500).contains(&t)),
                "E_TEAM {row}: teeth must be 4 to 500"
            );
            ensure!(
                p.mass.is_none() || p.material.is_none(),
                "E_TEAM {row} gives both a mass and a material. Keep the one you trust"
            );
            let says = base.is_some()
                || p.kind.is_some()
                || p.mass.is_some()
                || p.material.is_some()
                || p.leave_out;
            ensure!(
                says,
                "E_TEAM {row} says nothing about the part. Fill in at least one of catalog, kind, mass, material or leave_out"
            );
            let kind = p.kind.or(base.map(|b| b.kind));
            let wheel =
                p.wheel_diameter.is_some() || p.wheel_width.is_some() || p.hardness.is_some();
            ensure!(
                !wheel || matches!(kind, Some(Kind::Wheel | Kind::Swerve)),
                "E_TEAM {row} gives a wheel size or hardness, so its kind must be Wheel (or Swerve for a module)"
            );
            ensure!(
                !(kind == Some(Kind::Motor) && base.is_none()),
                "E_TEAM {row}: a motor needs the catalog id of the motor it is, for example kraken-x60, because that is where its speed and torque come from"
            );
            let motor = p.kind == Some(Kind::Motor) || base.is_some_and(|b| b.kind == Kind::Motor);
            ensure!(
                !motor || p.kind.is_none_or(|k| k == Kind::Motor) && base.is_some_and(|b| b.kind == Kind::Motor),
                "E_TEAM {row}: the kind and the catalog entry do not agree on whether this is a motor. A motor row names a built-in motor in catalog and needs no kind"
            );
            ensure!(
                !motor || p.ratio.is_none() && p.teeth.is_none(),
                "E_TEAM {row} is a motor, and a motor has no ratio or teeth of its own. Put the ratio on the gearbox row, or set it on the joint"
            );
            let built_in_wheel =
                base.is_some_and(|b| b.wheel.is_some() || b.wheel_diameter.is_some());
            ensure!(
                p.wheel_diameter.is_some() || built_in_wheel || p.hardness.is_none() && p.wheel_width.is_none(),
                "E_TEAM {row} gives a hardness or a width without a wheel diameter, so they would not be used. Fill in wheel_diameter_mm or wheel_diameter_in"
            );
            ensure!(
                kind.is_some() || p.ratio.is_none() && p.teeth.is_none(),
                "E_TEAM {row} gives a ratio or teeth but not what the part is, so they would not be used. Fill in kind or catalog"
            );
        }
        Ok(())
    }
    /// The rows that claim a part, strongest claim first: its part number, then its name.
    fn rows_for(&self, index: &Index, p: &Part) -> Vec<usize> {
        if let Some(i) = (p.part_number.as_deref())
            .map(bare)
            .and_then(|n| index.numbers.get(&n))
        {
            return vec![*i];
        }
        // A part number typed into the name counts as a name.
        let name = bare(&p.name);
        if let Some(i) = index.numbers.get(&name) {
            return vec![*i];
        }
        if let Some(i) = index.exact.get(&name) {
            return vec![*i];
        }
        let mut out: Vec<usize> = (index.wild.iter())
            .filter(|(pieces, _)| fits(pieces, &name))
            .map(|(_, i)| *i)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
    fn index(&self) -> Index {
        let mut x = Index::default();
        for (i, p) in self.parts.iter().enumerate() {
            for n in &p.part_numbers {
                x.numbers.insert(bare(n), i);
            }
            for n in &p.names {
                let pieces = pattern(n);
                if pieces.len() == 1 {
                    x.exact.insert(pieces[0].clone(), i);
                } else {
                    x.wild.push((pieces, i));
                }
            }
        }
        x
    }
}
#[derive(Default)]
struct Index {
    numbers: BTreeMap<String, usize>,
    exact: BTreeMap<String, usize>,
    wild: Vec<(Vec<String>, usize)>,
}

fn materials() -> Vec<String> {
    (parts::catalog().materials.iter())
        .map(|m| m.label.clone())
        .collect()
}
/// " Did you mean X?" for a catalog id that is nearly right.
fn nearest(id: &str) -> String {
    let want = bare(id);
    let found: Vec<&str> = (parts::catalog().entries.iter())
        .filter(|e| {
            let have = bare(&e.id);
            want.len() >= 3 && (have.contains(&want) || want.contains(&have) && have.len() >= 4)
        })
        .map(|e| e.id.as_str())
        .take(4)
        .collect();
    if found.is_empty() {
        String::new()
    } else {
        format!(" Close ones: {}.", found.join(", "))
    }
}

// ---- CSV

/// Columns of the CSV form. The first name of each is the one the template uses.
const COLUMNS: &[(&[&str], &str)] = &[
    (&["label", "description", "what"], "what the team calls the part"),
    (&["part_number", "partno", "part_no", "number", "pn"], "the team's part number; several separated by |"),
    (&["name", "file_name", "filename", "part_name"], "the part or file name, * for any text; several separated by |"),
    (&["catalog", "catalog_id", "fieldlab_id"], "id of the built-in part it is, for example kraken-x60"),
    (&["kind", "type"], "Motor, Wheel, Swerve, Gearbox, Gear, Pulley, Sprocket, Belt, Chain, Bearing, Shaft, Hub, Electronics, Battery, Pneumatic, Structure or Fastener"),
    (&["mass_kg", "kg"], "mass of one, kg"),
    (&["mass_g", "g", "grams"], "mass of one, g"),
    (&["mass_lb", "lb", "lbs", "weight_lb"], "mass of one, lb"),
    (&["material"], "a material the app knows; the mass is then volume times density"),
    (&["ratio", "gear_ratio"], "motor turns per output turn"),
    (&["wheel_diameter_mm"], "wheel or roller diameter, mm"),
    (&["wheel_diameter_in"], "wheel or roller diameter, inches"),
    (&["wheel_width_mm"], "wheel or roller width, mm"),
    (&["wheel_width_in"], "wheel or roller width, inches"),
    (&["hardness_shore_a", "durometer", "hardness"], "tread hardness, Shore A"),
    (&["teeth"], "tooth count"),
    (&["leave_out", "ignore"], "yes when it is not part of the robot"),
    (&["note", "notes", "comment"], "anything worth knowing"),
];
/// Columns the list of unknown parts adds for the reader. They are read past.
const INFO: &[&str] = &["count", "guessed_mass_kg", "volume_cm3"];

/// An empty catalog to fill in, with what each column means.
pub fn template() -> String {
    let mut out = String::from(
        "# Team parts catalog for Fieldlab FRC. One row for each of your part numbers or names.\n\
         # Fill in part_number or name, then what the part is: catalog, or kind with mass_kg or material.\n\
         # Lines that start with # are skipped. Leave a cell empty when you do not know.\n",
    );
    for (names, says) in COLUMNS {
        out += &format!("#   {}: {says}\n", names[0]);
    }
    out += &(COLUMNS.iter().map(|c| c.0[0]).collect::<Vec<_>>().join(",") + "\n");
    out += "# Examples (delete the # to use one):\n\
            #Drive motor,TM-0001,,kraken-x60,,,,,,,,,,,,,,\n\
            #Intake roller 2 in,TM-0420,,,Wheel,,180,,,,,2,,,35,,,measured on our scale\n\
            #Side plate,,Side Plate*,,Structure,,,,polycarbonate,,,,,,,,,\n\
            #Field element,,Game Piece*,,,,,,,,,,,,,,yes,\n";
    out
}
/// Splits one CSV line. A quoted cell may hold the separator and doubled quotes.
fn split(line: &str, by: char) -> Option<Vec<String>> {
    let (mut out, mut cell, mut quoted) = (vec![], String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if c == by && !quoted => out.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    if quoted {
        return None;
    }
    out.push(cell.trim().to_string());
    Some(out)
}
fn csv(text: &str, name: &str) -> Result<TeamCatalog> {
    // A line is split as it stands: a row may begin with empty cells, and in a tab file those are
    // spaces to trim. A line that starts with # is a comment, always, as the template says.
    let comment = |l: &str| {
        let l = l.trim();
        l.is_empty() || l.starts_with('#') || l.chars().all(|c| matches!(c, ',' | ';' | '\t' | ' '))
    };
    // A comment that looks like a row is named, because a part called "#10 spacer" would be lost
    // without a word: # and a digit at once, with more cells after it.
    let skipped: Vec<String> = (text.lines())
        .map(str::trim)
        .filter(|l| {
            let digit = l
                .strip_prefix('#')
                .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
            digit && l.contains([',', ';', '\t'])
        })
        .map(|l| l.chars().take(80).collect())
        .take(20)
        .collect();
    let mut lines = (text.lines().enumerate())
        .map(|(i, l)| (i + 1, l))
        .filter(|(_, l)| !comment(l));
    let (at, header) = lines
        .next()
        .context("E_TEAM the file has no header row. Start from the template")?;
    // Excel writes semicolons where a comma is the decimal mark, and tabs when asked for text.
    let by = [',', ';', '\t']
        .into_iter()
        .max_by_key(|c| header.matches(*c).count())
        .unwrap_or(',');
    let head = split(header, by)
        .with_context(|| format!("E_TEAM line {at}: a quote in the header is never closed"))?;
    let mut column: Vec<Option<usize>> = vec![];
    for h in &head {
        let key: String = h.to_lowercase().replace([' ', '-'], "_");
        let known = COLUMNS.iter().position(|c| c.0.contains(&key.as_str()));
        ensure!(
            known.is_some() || INFO.contains(&key.as_str()) || key.is_empty(),
            "E_TEAM line {at}: there is no column called {h:?}. The columns are: {}",
            COLUMNS
                .iter()
                .map(|c| c.0[0])
                .collect::<Vec<_>>()
                .join(", ")
        );
        ensure!(
            known.is_none() || !column.contains(&known),
            "E_TEAM line {at}: the column {h:?} is there twice"
        );
        column.push(known);
    }
    let has = |n: &str| column.contains(&COLUMNS.iter().position(|c| c.0[0] == n));
    ensure!(
        has("part_number") || has("name"),
        "E_TEAM line {at}: the file needs a part_number or a name column, or no part can be matched"
    );
    let mut parts = vec![];
    for (at, line) in lines {
        let cells = split(line, by)
            .with_context(|| format!("E_TEAM line {at}: a quote is never closed"))?;
        ensure!(
            cells.len() <= column.len() || cells[column.len()..].iter().all(String::is_empty),
            "E_TEAM line {at} has {} cells but the header has {} columns. A cell with a comma in it needs quotes",
            cells.len(),
            column.len()
        );
        let mut get: BTreeMap<&str, &str> = BTreeMap::new();
        for (c, k) in cells.iter().zip(&column) {
            if let (Some(k), false) = (k, c.is_empty()) {
                get.insert(COLUMNS[*k].0[0], c);
            }
        }
        if get.is_empty() {
            continue;
        }
        // A decimal comma, as a semicolon file has it, is a decimal point.
        let number = |k: &str| -> Result<Option<f32>> {
            let Some(raw) = get.get(k) else {
                return Ok(None);
            };
            let text = if by == ';' {
                raw.replace(',', ".")
            } else {
                raw.to_string()
            };
            let v: f32 = text.parse().ok().filter(|v: &f32| v.is_finite()).with_context(|| {
                format!("E_TEAM line {at}: {k} is {raw:?}, which is not a number. Write it without a unit")
            })?;
            Ok(Some(v))
        };
        let list = |k: &str| -> Vec<String> {
            get.get(k).map_or(vec![], |v| {
                v.split('|')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
        };
        let masses = [("mass_kg", 1.), ("mass_g", 0.001), ("mass_lb", POUND)];
        let mut mass = None;
        for (k, by) in masses {
            if let Some(v) = number(k)? {
                ensure!(
                    mass.is_none(),
                    "E_TEAM line {at} gives the mass in two units. Keep one"
                );
                mass = Some(v * by);
            }
        }
        let length = |mm: &str, inch: &str| -> Result<Option<f32>> {
            let (a, b) = (number(mm)?, number(inch)?);
            ensure!(
                a.is_none() || b.is_none(),
                "E_TEAM line {at} gives {mm} and {inch}. Keep one"
            );
            Ok(a.map(|v| v / 1000.).or(b.map(|v| v * INCH)))
        };
        let kind = match get.get("kind") {
            None => None,
            Some(k) => Some(
                serde_json::from_value::<Kind>(serde_json::json!(capital(k)))
                    .ok()
                    .with_context(|| {
                        format!(
                            "E_TEAM line {at}: {k:?} is not a kind. Kinds: {}",
                            COLUMNS[4].1
                        )
                    })?,
            ),
        };
        let leave_out = match get.get("leave_out").map(|v| v.to_lowercase()) {
            None => false,
            Some(v) if ["yes", "y", "true", "1", "x"].contains(&v.as_str()) => true,
            Some(v) if ["no", "n", "false", "0"].contains(&v.as_str()) => false,
            Some(v) => bail!("E_TEAM line {at}: leave_out is {v:?}. Write yes or leave it empty"),
        };
        let (part_numbers, names) = (list("part_number"), list("name"));
        let teeth = match number("teeth")? {
            None => None,
            Some(t) if t.fract() == 0. && t >= 0. => Some(t as u32),
            Some(t) => bail!("E_TEAM line {at}: teeth is {t}, which is not a whole number"),
        };
        let label = get.get("label").map(|s| s.to_string());
        parts.push(TeamPart {
            label: label
                .or(part_numbers.first().cloned())
                .or(names.first().cloned())
                .with_context(|| {
                    format!("E_TEAM line {at} has no part number and no name, so it can never match a part")
                })?,
            part_numbers,
            names,
            catalog: get.get("catalog").map(|s| s.to_string()),
            kind,
            mass,
            material: get.get("material").map(|s| s.to_string()),
            ratio: number("ratio")?,
            wheel_diameter: length("wheel_diameter_mm", "wheel_diameter_in")?,
            wheel_width: length("wheel_width_mm", "wheel_width_in")?,
            hardness: number("hardness_shore_a")?,
            teeth,
            leave_out,
            note: get.get("note").map(|s| s.to_string()),
        });
    }
    Ok(TeamCatalog {
        version: VERSION,
        name: name.trim().chars().take(100).collect(),
        parts,
        skipped,
    })
}
fn capital(s: &str) -> String {
    let s = s.trim().to_lowercase();
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

// ---- entries

/// The catalog entry a row stands for when it is more than a built-in entry as it is. Its id
/// holds a hash of its own content, so the same id always means the same figures.
fn entry(catalog: &str, p: &TeamPart) -> Option<Entry> {
    let base = p
        .catalog
        .as_deref()
        .and_then(|id| parts::catalog().entry(id));
    let own = p.kind.is_some()
        || p.ratio.is_some()
        || p.wheel_diameter.is_some()
        || p.wheel_width.is_some()
        || p.hardness.is_some()
        || p.teeth.is_some();
    if !own {
        return None;
    }
    let kind = p.kind.or(base.map(|b| b.kind))?;
    // A motor is always the built-in one: that id is where its speed and torque are looked up.
    if kind == Kind::Motor {
        return None;
    }
    let wheel = match (kind, base.and_then(|b| b.wheel.clone()), p.wheel_diameter) {
        (Kind::Wheel, Some(w), d) => Some(WheelSpec {
            diameter: d.unwrap_or(w.diameter),
            width: p.wheel_width.or(w.width),
            durometer: p.hardness.or(w.durometer),
            ..w
        }),
        (Kind::Wheel, None, Some(d)) => Some(WheelSpec {
            diameter: d,
            width: p.wheel_width,
            durometer: p.hardness,
            tread_depth: None,
            material: None,
        }),
        _ => None,
    };
    let mut e = Entry {
        id: String::new(),
        kind,
        vendor: "team".into(),
        label: p.label.clone(),
        patterns: vec![],
        part_numbers: vec![],
        mass: p
            .mass
            .or(base.and_then(|b| b.mass))
            .filter(|_| p.material.is_none()),
        wheel,
        teeth: p.teeth.or(base.and_then(|b| b.teeth)),
        ratios: match p.ratio {
            Some(ratio) => vec![Ratio {
                label: "team".into(),
                ratio,
            }],
            None => base.map(|b| b.ratios.clone()).unwrap_or_default(),
        },
        wheel_diameter: (p.wheel_diameter.filter(|_| kind == Kind::Swerve))
            .or(base.and_then(|b| b.wheel_diameter)),
        size: None,
        source: format!("Team catalog {catalog}"),
        basis: parts::Basis::Team,
        note: p.note.clone(),
    };
    e.id = id_of(&e);
    Some(e)
}
fn id_of(e: &Entry) -> String {
    let mut plain = e.clone();
    plain.id.clear();
    let slug: String = bare(&e.label).chars().take(24).collect();
    let digest = hash(&serde_json::to_vec(&plain).unwrap_or_default());
    format!("{PREFIX}{slug}-{}", &digest[..8])
}
/// Whether a team entry in a setup is what its id says. An edited one is refused, because two
/// robots would then mean different things by one id.
pub fn sound(e: &Entry) -> bool {
    e.id.starts_with(PREFIX) && e.id == id_of(e)
}

/// The mass of the parts that are still a guess, kg, and how many.
pub fn guessed(a: &Assembly, s: &Setup) -> (f32, usize) {
    let said: BTreeMap<u32, &PartSetup> = s.parts.iter().map(|p| (p.part, p)).collect();
    let mut out = (0., 0);
    for p in &a.parts {
        let o = said.get(&p.id);
        if p.mass_from == MassFrom::Assumed
            && p.mass > 0.
            && o.is_none_or(|o| !o.ignored && o.mass.is_none())
        {
            out = (out.0 + p.mass, out.1 + 1);
        }
    }
    out
}

/// Writes what the catalog says about this robot's parts into its setup. A part the user set by
/// hand keeps that; a part set by an earlier catalog follows the new one.
pub fn apply(t: &TeamCatalog, a: &Assembly, s: &Setup) -> Result<(Setup, Applied)> {
    t.check()?;
    let index = t.index();
    let mut out = s.clone();
    let mut done = Applied {
        guessed_before: guessed(a, s).0,
        ..Applied::default()
    };
    // What an earlier catalog wrote goes first, so a row that was removed stops counting.
    for p in &mut out.parts {
        if p.team.take().is_some() {
            p.mass = None;
            p.catalog = None;
        }
        if std::mem::take(&mut p.team_out) {
            p.ignored = false;
        }
    }
    // `team_in` is the user's own decision and outlives the row's values.
    out.parts
        .retain(|p| p.mass.is_some() || p.catalog.is_some() || p.ignored || p.team_in);
    // Entries of the catalog before. One that a part the user set by hand still names is kept.
    let earlier = std::mem::take(&mut out.team);
    let mut said: BTreeMap<u32, PartSetup> = out.parts.drain(..).map(|p| (p.part, p)).collect();
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut rows = BTreeSet::new();
    let mut hollow = BTreeSet::new();
    for p in &a.parts {
        let found = t.rows_for(&index, p);
        let row = match found.as_slice() {
            [] => continue,
            [one] => *one,
            many => {
                done.unclear.push(Unclear {
                    part: p.name.clone(),
                    rows: many.iter().map(|i| t.parts[*i].label.clone()).collect(),
                });
                continue;
            }
        };
        let r = &t.parts[row];
        let old = said.get(&p.id);
        if old.is_some_and(|o| o.mass.is_some() || o.catalog.is_some()) {
            done.kept += 1;
            continue;
        }
        let back = r.leave_out && old.is_some_and(|o| o.team_in);
        if back {
            done.put_back.push(p.name.clone());
        }
        let own = entry(&t.name, r);
        let base = r
            .catalog
            .as_deref()
            .and_then(|id| parts::catalog().entry(id));
        let mass = match (&r.material, r.mass) {
            (Some(m), _) if p.volume > 0. => parts::density(m).map(|d| d * p.volume),
            (Some(_), _) => {
                hollow.insert(r.label.clone());
                None
            }
            (None, Some(m)) => Some(m),
            (None, None) => base.and_then(|b| b.mass),
        };
        let catalog = match (&own, &r.catalog) {
            (Some(e), _) => Some(e.id.clone()),
            (None, Some(id)) => Some(id.clone()),
            (None, None) => None,
        };
        if let Some(e) = own {
            entries.insert(e.id.clone(), e);
        }
        said.insert(
            p.id,
            PartSetup {
                part: p.id,
                mass,
                catalog,
                // A part the user put back stays in, whatever the row says.
                ignored: (r.leave_out && !back) || old.is_some_and(|o| o.ignored),
                team: Some(r.label.clone()),
                team_out: r.leave_out && !back && !old.is_some_and(|o| o.ignored),
                team_in: back,
            },
        );
        rows.insert(row);
        done.parts += 1;
    }
    done.unclear
        .dedup_by(|x, y| x.part == y.part && x.rows == y.rows);
    done.rows = rows.len();
    done.hollow = hollow.into_iter().collect();
    out.parts = said.into_values().collect();
    for e in earlier {
        let named = out
            .parts
            .iter()
            .any(|p| p.catalog.as_deref() == Some(e.id.as_str()));
        if named && !entries.contains_key(&e.id) {
            entries.insert(e.id.clone(), e);
        }
    }
    out.team = entries.into_values().collect();
    // A part left with nothing but a put-back mark whose row is gone means nothing any more.
    out.parts
        .retain(|p| p.mass.is_some() || p.catalog.is_some() || p.ignored || p.team.is_some());
    done.put_back.sort();
    done.put_back.dedup();
    // With the catalog in view a team's motor is a motor. A joint that has none gets the one the
    // CAD's gearing leads to; a joint that has another is named, not changed.
    let hint = super::links::suggest(&view(a, &out.parts, &out.team));
    let moving = |s: &Setup, g: usize| -> BTreeSet<u32> {
        s.groups
            .get(g)
            .map(|g| g.parts.iter().copied().collect())
            .unwrap_or_default()
    };
    let label = |id: &str| parts::motor(id).map_or(id.to_string(), |m| m.label.clone());
    for k in 0..out.joints.len() {
        let mine = moving(&out, out.joints[k].group);
        let Some(h) = (hint.joints.iter())
            .find(|h| h.kind == out.joints[k].kind && moving(&hint, h.group) == mine)
        else {
            continue;
        };
        let Some(motor) = &h.motor else { continue };
        // Only a motor the catalog made known is the catalog's business.
        let known = a.parts.iter().any(|p| {
            p.catalog.as_deref() != Some(motor.as_str())
                && out.parts.iter().any(|o| {
                    o.part == p.id
                        && o.team.is_some()
                        && o.catalog.as_deref() == Some(motor.as_str())
                })
        });
        if !known {
            continue;
        }
        let j = &mut out.joints[k];
        if j.motor.is_none() && j.ratio.is_none() {
            (j.motor, j.motors, j.ratio) = (h.motor.clone(), h.motors, h.ratio);
            done.joints_set.push(j.name.clone());
        } else if j.motor.as_ref() != Some(motor)
            || matches!((j.ratio, h.ratio), (Some(x), Some(y)) if (x - y).abs() > 0.02 * y.abs())
        {
            let said = |m: Option<&String>, r: Option<f32>| {
                format!(
                    "{}{}",
                    m.map_or("no motor".to_string(), |m| label(m)),
                    r.map_or(String::new(), |r| format!(" at {r} : 1"))
                )
            };
            done.joints_differ.push(format!(
                "{}: the joint has {}, and your catalog with the CAD's gearing gives {}",
                j.name,
                said(j.motor.as_ref(), j.ratio),
                said(h.motor.as_ref(), h.ratio)
            ));
        }
    }
    done.guessed_after = guessed(a, &out).0;
    Ok((out, done))
}
/// The setup the app suggests for a new import, with the team catalog in view while joints are
/// worked out: a team motor is a motor and a team wheel is a wheel there too.
pub fn suggest(t: &TeamCatalog, a: &Assembly) -> Result<(Setup, Applied)> {
    let (first, _) = apply(t, a, &super::links::suggest(a))?;
    apply(
        t,
        a,
        &super::links::suggest(&view(a, &first.parts, &first.team)),
    )
}
/// The assembly as the joints are worked out from it once parts have been picked: each part
/// carries the catalog entry and mass its setup gives it, so a team motor is a motor.
pub fn view(a: &Assembly, picks: &[PartSetup], entries: &[Entry]) -> Assembly {
    let mut view = a.clone();
    for e in entries {
        parts::team(e);
    }
    for p in picks {
        let Some(part) = view.parts.get_mut(p.part as usize) else {
            continue;
        };
        match p.catalog.as_deref() {
            Some("") => part.catalog = None,
            Some(id) => part.catalog = Some(id.to_string()),
            None => {}
        }
        if let Some(m) = p.mass {
            (part.mass, part.mass_from) = (m, MassFrom::Catalog);
        }
    }
    view
}

/// The parts nobody has a figure for, heaviest first: copies of one part on one line.
pub fn unknown(a: &Assembly, s: &Setup) -> Vec<Unknown> {
    let said: BTreeMap<u32, &PartSetup> = s.parts.iter().map(|p| (p.part, p)).collect();
    let mut rows: BTreeMap<(String, Option<String>), Unknown> = BTreeMap::new();
    for p in &a.parts {
        let o = said.get(&p.id);
        let open = p.mass_from == MassFrom::Assumed
            && p.mass > 0.
            && o.is_none_or(|o| !o.ignored && o.mass.is_none());
        if !open {
            continue;
        }
        // A part number is what a row matches by, so parts that share one are one line.
        let number = p.part_number.as_deref().map(bare).filter(|n| n.len() >= 2);
        let key = (
            if number.is_some() {
                String::new()
            } else {
                bare(&p.name)
            },
            number,
        );
        let row = rows.entry(key).or_insert_with(|| Unknown {
            name: p.name.clone(),
            part_number: p.part_number.clone(),
            count: 0,
            guessed: 0.,
            volume: p.volume * 1e6,
            parts: vec![],
        });
        row.count += 1;
        row.guessed += p.mass;
        row.parts.push(p.id);
    }
    let mut out: Vec<Unknown> = rows.into_values().collect();
    out.sort_by(|x, y| y.guessed.total_cmp(&x.guessed).then(x.name.cmp(&y.name)));
    out
}
fn cell(s: &str) -> String {
    if s.contains([',', '"', '\n', ';']) || s.starts_with('#') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
/// `unknown` as a catalog file ready to fill in: one row for each part, heaviest first, with what
/// the app guessed beside it. The file reads back as it is once a row has a kind, mass or material.
pub fn unknown_csv(list: &[Unknown], robot: &str) -> String {
    let mut out = format!(
        "# Parts of {robot} that have no mass yet, heaviest first. Fill in catalog, or kind with mass_kg or material,\n\
         # and delete the rows you do not need.\n\
         # If you already have a team catalog, copy these rows into that file and load it again:\n\
         # a catalog that is loaded replaces the one before, so this file alone would drop its rows.\n\
         # With no catalog yet, load this file as your team catalog.\n\
         # guessed_mass_kg is all copies together at the density of aluminium. It is only there to sort by.\n"
    );
    out += &(COLUMNS.iter().map(|c| c.0[0]).chain(INFO.iter().copied()))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');
    for u in list {
        let mut cells = vec![String::new(); COLUMNS.len()];
        // Never # first on a line: that is a comment, and a spreadsheet drops the quotes that
        // would say otherwise.
        cells[0] = cell(&u.name.trim_start_matches('#').trim_start().to_string());
        if u.name.trim_start().starts_with('#') && cells[0].is_empty() {
            cells[0] = "Part".into();
        }
        cells[1] = cell(u.part_number.as_deref().unwrap_or_default());
        // With a part number the number is what matches; the name would only make a second claim.
        if u.part_number.is_none() {
            cells[2] = cell(&u.name);
        }
        cells.push(u.count.to_string());
        cells.push(format!("{:.3}", u.guessed));
        cells.push(format!("{:.1}", u.volume));
        out += &cells.join(",");
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_whole_or_by_star() {
        assert!(fits(&pattern("Side Plate*"), &bare("side_plate-left<2>")));
        assert!(fits(
            &pattern("*roller*2in*"),
            &bare("Intake Roller 2in v3")
        ));
        assert!(!fits(&pattern("Side Plate"), &bare("Side Plate Left")));
        assert!(!fits(&pattern("ab*ab"), &bare("ab")));
        assert_eq!(bare("TM-0420 (2)"), "tm0420");
    }
    #[test]
    fn the_template_reads_back_empty() {
        let t = TeamCatalog::read(template().as_bytes(), "x").unwrap();
        assert!(t.parts.is_empty());
        // Every example line of the template is a valid row once its mark is gone.
        let live: String = (template().lines())
            .map(|l| {
                if l.starts_with('#') && l.matches(',').count() >= COLUMNS.len() - 1 {
                    &l[1..]
                } else {
                    l
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let t = TeamCatalog::read(live.as_bytes(), "x").unwrap();
        assert_eq!(t.parts.len(), 4);
        assert_eq!(t.parts[1].wheel_diameter, Some(2. * INCH));
        assert_eq!(t.parts[1].mass, Some(0.18));
        assert!(t.parts[3].leave_out);
    }
    #[test]
    fn mistakes_name_their_line() {
        let bad =
            |text: &str| format!("{:#}", TeamCatalog::read(text.as_bytes(), "x").unwrap_err());
        assert!(bad("part_number,mass_kg\nA-1,heavy").contains("line 2: mass_kg is \"heavy\""));
        assert!(bad("part_number,weight\nA-1,2").contains("no column called \"weight\""));
        assert!(bad("part_number,catalog\nA-1,kraken").contains("Close ones"));
        assert!(bad("part_number,mass_kg\nA-1,1\nA 1,2").contains("is also on the row"));
        assert!(bad("part_number,kind\nA-1,Motor").contains("a motor needs the catalog id"));
        assert!(bad("part_number,material\nA-1,unobtainium").contains("Known:"));
        assert!(bad("label,mass_kg\nPlate,1").contains("needs a part_number or a name column"));
        assert!(bad("part_number,label\nA-1,Plate").contains("says nothing about the part"));
        // A semicolon file with decimal commas, as Excel writes it in much of Europe.
        let t = TeamCatalog::read("part_number;mass_kg\nA-1;0,25".as_bytes(), "x").unwrap();
        assert_eq!(t.parts[0].mass, Some(0.25));
    }
    #[test]
    fn a_team_entry_is_what_its_id_says() {
        let t = TeamCatalog::read(
            "part_number,kind,wheel_diameter_in,hardness_shore_a,mass_g\nR-2,Wheel,2,35,180"
                .as_bytes(),
            "lib",
        )
        .unwrap();
        let mut e = entry(&t.name, &t.parts[0]).unwrap();
        assert!(sound(&e) && e.id.starts_with("team:r2-"));
        e.mass = Some(9.);
        assert!(!sound(&e));
    }
}
