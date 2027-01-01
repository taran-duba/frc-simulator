//! The FRC parts catalog: what a named CAD component is, what it weighs and what it can do.
//!
//! The data is `data/parts.json`, built into the program. It holds single parts and three kinds of
//! family that are expanded once at load: wheels (diameter, width, durometer), toothed parts (one
//! entry per tooth count) and plain names. A mass is present only when a page states it; a part
//! without one is weighed from its CAD volume and `density`. docs/PARTS_CATALOG.md has the format.
//!
//! `recognize` works on names people type into CAD, so it errs towards `None`: a phrase has to
//! start and end on a word boundary, a word such as "mount" outside brackets says the part is not
//! the motor it mentions, and the box of the part has to fit.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const DATA: &str = include_str!("../../data/parts.json");
const INCH: f32 = 0.0254;

/// What a part is. Decides which words and which sizes rule a match out.
#[derive(
    Debug, Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Kind {
    Motor,
    Wheel,
    Swerve,
    Gearbox,
    Gear,
    Pulley,
    Sprocket,
    Belt,
    Chain,
    Bearing,
    Shaft,
    Hub,
    Electronics,
    Battery,
    Pneumatic,
    Structure,
    Fastener,
}
/// Where the figures of an entry come from. `Vendor` needs a page that states them.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    Vendor,
    Estimate,
    /// The team's own figure, from its parts catalog (`team`).
    Team,
}
record!(WheelSpec {
    /// m
    diameter: f32,
    /// m
    #[serde(default, skip_serializing_if="Option::is_none")] width:Option<f32>,
    /// Shore A
    #[serde(default, skip_serializing_if="Option::is_none")] durometer:Option<f32>,
    /// Depth of the soft layer, m.
    #[serde(default, skip_serializing_if="Option::is_none")] tread_depth:Option<f32>,
    #[serde(default, skip_serializing_if="Option::is_none")] material:Option<String>
});
record!(Ratio {
    /// The vendor's name for it, for example "L2". "steer" is the azimuth ratio.
    label: String,
    /// Motor turns per output turn.
    ratio: f32,
});
record!(Entry {
    id: String,
    kind: Kind,
    vendor: String,
    label: String,
    /// Phrases that name the part. `&` joins phrases that all have to appear, `?` is any digit.
    patterns: Vec<String>,
    #[serde(default, skip_serializing_if="Vec::is_empty")] part_numbers:Vec<String>,
    /// kg
    #[serde(default, skip_serializing_if="Option::is_none")] mass:Option<f32>,
    #[serde(default, skip_serializing_if="Option::is_none")] wheel:Option<WheelSpec>,
    #[serde(default, skip_serializing_if="Option::is_none")] teeth:Option<u32>,
    #[serde(default, skip_serializing_if="Vec::is_empty")] ratios:Vec<Ratio>,
    /// Wheel of a swerve module, m.
    #[serde(default, skip_serializing_if="Option::is_none")] wheel_diameter:Option<f32>,
    /// Outside box with the shaft, m, longest side first. Rough: it only checks and ranks matches.
    #[serde(default, skip_serializing_if="Option::is_none")] size:Option<[f32;3]>,
    source: String,
    basis: Basis,
    /// What to know before relying on the figures.
    #[serde(default, skip_serializing_if="Option::is_none")] note:Option<String>
});
record!(MotorSpec {
    id: String,
    label: String,
    /// rad/s at `volts`
    free_speed: f32,
    /// N m
    stall_torque: f32,
    /// A
    stall_current: f32,
    /// A
    free_current: f32,
    volts: f32,
    /// kg m²
    #[serde(default, skip_serializing_if="Option::is_none")] rotor_inertia:Option<f32>,
    /// kg
    #[serde(default, skip_serializing_if="Option::is_none")] mass:Option<f32>,
    /// Published peak output, W. Kept to check the other figures, not used by the model.
    #[serde(default, skip_serializing_if="Option::is_none")] peak_power:Option<f32>,
    source: String,
    basis: Basis,
    #[serde(default, skip_serializing_if="Option::is_none")] note:Option<String>
});
impl MotorSpec {
    /// Winding resistance, ohm.
    pub fn resistance(&self) -> f32 {
        self.volts / self.stall_current
    }
    /// N m per A at stall.
    pub fn kt(&self) -> f32 {
        self.stall_torque / self.stall_current
    }
    /// rad/s per volt of back EMF.
    pub fn kv(&self) -> f32 {
        self.free_speed / (self.volts - self.resistance() * self.free_current)
    }
    /// Shaft torque (N m) and stator current (A) at `volts` and `speed` (rad/s), with the current
    /// held to `current_limit`, if any. The free current is taken as drag that grows with speed, so the
    /// stall point and the free point both come out exactly as published.
    pub fn torque(
        &self,
        volts: f32,
        speed: f32,
        current_limit: impl Into<Option<f32>>,
    ) -> (f32, f32) {
        let limit = current_limit.into().unwrap_or(f32::INFINITY).max(0.);
        let amps = ((volts - speed / self.kv()) / self.resistance()).clamp(-limit, limit);
        let drag = self.free_current * speed / self.free_speed;
        (self.kt() * (amps - drag), amps)
    }
}
record!(Material {
    names: Vec<String>,
    /// kg/m³
    density: f32,
    label: String,
});

/// The expanded catalog. `entries` are in order of preference: the earlier one wins a tie.
pub struct Catalog {
    pub version: u32,
    pub motors: Vec<MotorSpec>,
    pub entries: Vec<Entry>,
    pub materials: Vec<Material>,
    index: Index,
}
impl Catalog {
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.index.ids.get(id).map(|&i| &self.entries[i])
    }
}

/// The parsed catalog. Tests load it, so a broken file does not reach a build that ships.
pub fn catalog() -> &'static Catalog {
    static CATALOG: LazyLock<Catalog> =
        LazyLock::new(|| load(DATA).expect("data/parts.json is checked by tests/parts.rs"));
    &CATALOG
}
/// A team catalog entry, kept for as long as the program runs so that it can be handed out like a
/// built-in one. Its id holds a hash of its content (`team::sound`), so one id is one entry.
pub(crate) fn team(e: &Entry) -> Option<&'static Entry> {
    if !super::team::sound(e) {
        return None;
    }
    let mut all = TEAM.lock().unwrap_or_else(|x| x.into_inner());
    Some(
        all.entry(e.id.clone())
            .or_insert_with(|| Box::leak(Box::new(e.clone()))),
    )
}
pub(crate) fn team_by_id(id: &str) -> Option<&'static Entry> {
    (TEAM.lock().unwrap_or_else(|x| x.into_inner()))
        .get(id)
        .copied()
}
static TEAM: LazyLock<std::sync::Mutex<HashMap<String, &'static Entry>>> =
    LazyLock::new(Default::default);
pub fn motor(id: &str) -> Option<&'static MotorSpec> {
    catalog().motors.iter().find(|m| m.id == id)
}

// ---- the file and its families

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    motors: Vec<MotorSpec>,
    entries: Vec<Entry>,
    wheels: Vec<Wheels>,
    toothed: Vec<Toothed>,
    /// Further part numbers by entry id, separated by spaces.
    part_numbers: HashMap<String, String>,
    exclude: HashMap<Kind, Vec<String>>,
    materials: Vec<Material>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wheels {
    id: String,
    vendor: String,
    label: String,
    patterns: Vec<String>,
    #[serde(default)]
    material: Option<String>,
    sizes: Vec<WheelSize>,
    source: String,
    basis: Basis,
    #[serde(default)]
    note: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WheelSize {
    /// Diameter and, when known, width, in inches.
    r#in: Vec<f32>,
    /// Grams by durometer, or under "any" when the vendor lists one figure for all.
    #[serde(default)]
    grams: HashMap<String, f32>,
    /// Page that states each of `grams`, where the vendor lists every durometer on its own.
    #[serde(default)]
    pages: HashMap<String, String>,
    /// Where this size differs from the family.
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    basis: Option<Basis>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Toothed {
    id: String,
    kind: Kind,
    label: String,
    patterns: Vec<String>,
    /// First and last tooth count.
    teeth: [u32; 2],
    #[serde(default)]
    diametral_pitch: Option<f32>,
    #[serde(default)]
    pitch_mm: Option<f32>,
    source: String,
    basis: Basis,
}

/// One way in to the catalog: the phrases, and how a name picks between the members.
struct Family {
    kind: Kind,
    vendor: String,
    members: Members,
}
enum Members {
    One(usize),
    /// Entry without a tooth count, first tooth count, how many, and the pitch.
    Teeth {
        base: usize,
        first: u32,
        count: u32,
        diametral_pitch: Option<f32>,
        pitch: Option<f32>,
    },
    /// Entry without a size, then every size: index, diameter and width in inches, durometer.
    Wheels {
        base: usize,
        sizes: Vec<WheelMember>,
    },
}
struct WheelMember {
    entry: usize,
    diameter: f32,
    width: Option<f32>,
    durometer: Option<f32>,
}
struct Index {
    ids: HashMap<String, usize>,
    families: Vec<Family>,
    /// Which family an entry belongs to.
    family_of: Vec<usize>,
    /// First two bytes of the first phrase of a pattern, to every pattern that starts so.
    phrases: HashMap<[u8; 2], Vec<Pattern>>,
    /// Part numbers with punctuation removed.
    numbers: HashMap<String, usize>,
    exclude: HashMap<Kind, HashSet<String>>,
    materials: Vec<(Vec<String>, usize)>,
}
struct Pattern {
    all: Vec<String>,
    family: usize,
}

fn load(text: &str) -> serde_json::Result<Catalog> {
    let file: File = serde_json::from_str(text)?;
    let mut entries = Vec::new();
    let mut families = Vec::new();
    let mut family_of = Vec::new();
    for e in file.entries {
        families.push(Family {
            kind: e.kind,
            vendor: e.vendor.clone(),
            members: Members::One(entries.len()),
        });
        entries.push(e);
        family_of.push(families.len() - 1);
    }
    for w in file.wheels {
        let members = wheel_family(&w, &mut entries);
        family_of.resize(entries.len(), families.len());
        families.push(Family {
            kind: Kind::Wheel,
            vendor: w.vendor,
            members,
        });
    }
    for t in file.toothed {
        let base = entries.len();
        for teeth in std::iter::once(None).chain((t.teeth[0]..=t.teeth[1]).map(Some)) {
            let id = teeth.map_or(t.id.clone(), |n| format!("{}-{n}t", t.id));
            let label = teeth.map_or(t.label.clone(), |n| format!("{}, {n} teeth", t.label));
            entries.push(Entry {
                id,
                kind: t.kind,
                vendor: "generic".into(),
                label,
                patterns: t.patterns.clone(),
                part_numbers: vec![],
                mass: None,
                wheel: None,
                teeth,
                ratios: vec![],
                wheel_diameter: None,
                size: None,
                source: t.source.clone(),
                basis: t.basis,
                note: None,
            });
        }
        family_of.resize(entries.len(), families.len());
        families.push(Family {
            kind: t.kind,
            vendor: "generic".into(),
            members: Members::Teeth {
                base,
                first: t.teeth[0],
                count: t.teeth[1] - t.teeth[0] + 1,
                diametral_pitch: t.diametral_pitch,
                pitch: t.pitch_mm.map(|p| p / 1000.),
            },
        });
    }
    let mut phrases: HashMap<[u8; 2], Vec<Pattern>> = HashMap::new();
    for (family, f) in families.iter().enumerate() {
        let entry = match &f.members {
            Members::One(i) => *i,
            Members::Teeth { base, .. } | Members::Wheels { base, .. } => *base,
        };
        for p in &entries[entry].patterns {
            let all: Vec<String> = p.split('&').map(|x| Name::new(x).text).collect();
            let mut key = [
                all[0].as_bytes()[0],
                *all[0].as_bytes().get(1).unwrap_or(&0),
            ];
            // A wildcard cannot be a key, so such a pattern is filed under every digit.
            let wild = key[1] == b'?';
            for d in b'0'..=b'9' {
                if wild {
                    key[1] = d;
                }
                phrases.entry(key).or_default().push(Pattern {
                    all: all.clone(),
                    family,
                });
                if !wild {
                    break;
                }
            }
        }
    }
    let ids: HashMap<String, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.clone(), i))
        .collect();
    let mut numbers = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        for n in &e.part_numbers {
            numbers.entry(bare(n)).or_insert(i);
        }
    }
    for (id, list) in &file.part_numbers {
        for n in list.split(' ') {
            if let Some(&i) = ids.get(id) {
                numbers.entry(bare(n)).or_insert(i);
            }
        }
    }
    let materials = file
        .materials
        .iter()
        .enumerate()
        .flat_map(|(i, m)| m.names.iter().map(move |n| (n, i)))
        .map(|(n, i)| (n.split('&').map(|x| Name::new(x).text).collect(), i))
        .collect();
    Ok(Catalog {
        version: file.version,
        motors: file.motors,
        entries,
        materials: file.materials,
        index: Index {
            ids,
            families,
            family_of,
            phrases,
            numbers,
            exclude: file
                .exclude
                .into_iter()
                .map(|(k, v)| (k, v.into_iter().collect()))
                .collect(),
            materials,
        },
    })
}

/// Source, basis and note of an entry.
type Origin = (String, Basis, Option<String>);

/// Adds the family without a size, then for each size: the plain size, and one entry per
/// durometer. A diameter sold in several widths also gets an entry that claims no width.
fn wheel_family(w: &Wheels, entries: &mut Vec<Entry>) -> Members {
    let base = entries.len();
    let entry = |id: String, label: String, wheel, grams: Option<f32>, from: Origin| Entry {
        id,
        kind: Kind::Wheel,
        vendor: w.vendor.clone(),
        label,
        patterns: w.patterns.clone(),
        part_numbers: vec![],
        mass: grams.map(|g| g / 1000.),
        wheel,
        teeth: None,
        ratios: vec![],
        wheel_diameter: None,
        size: None,
        source: from.0,
        basis: from.1,
        note: from.2,
    };
    let unknown = || (w.source.clone(), Basis::Estimate, None);
    let e = entry(w.id.clone(), w.label.clone(), None, None, unknown());
    entries.push(e);
    let mut sizes = Vec::new();
    let mut add = |d: f32, width: Option<f32>, durometer: Option<f32>, grams, from: Origin| {
        let mut id = format!("{}-{d}", w.id);
        let mut label = format!("{}, {d} in", w.label);
        if let Some(x) = width {
            id += &format!("x{x}");
            label += &format!(" x {x} in");
        }
        if let Some(a) = durometer {
            id += &format!("-{a}a");
            label += &format!(", {a}A");
        }
        sizes.push(WheelMember {
            entry: entries.len(),
            diameter: d,
            width,
            durometer,
        });
        let spec = WheelSpec {
            diameter: d * INCH,
            width: width.map(|x| x * INCH),
            durometer,
            tread_depth: None,
            material: w.material.clone(),
        };
        entries.push(entry(id, label, Some(spec), grams, from));
    };
    for (i, s) in w.sizes.iter().enumerate() {
        let (d, width) = (s.r#in[0], s.r#in.get(1).copied());
        let first = w.sizes.iter().position(|o| o.r#in[0] == d) == Some(i);
        if first && w.sizes.iter().filter(|o| o.r#in[0] == d).count() > 1 {
            add(d, None, None, None, unknown());
        }
        let basis = s.basis.unwrap_or(w.basis);
        let page = |durometer: &str| {
            let page = s.pages.get(durometer).or(s.source.as_ref());
            page.unwrap_or(&w.source).clone()
        };
        let mut by: Vec<(f32, f32)> = s
            .grams
            .iter()
            .filter_map(|(k, g)| k.parse().ok().map(|a| (a, *g)))
            .collect();
        by.sort_by(|a, b| a.0.total_cmp(&b.0));
        let middle = by.get(by.len() / 2).map(|x| x.1);
        let one = s.grams.get("any").copied();
        let from = match (one, middle) {
            (Some(_), _) => (page("any"), basis, w.note.clone()),
            (None, Some(_)) => (
                page("any"),
                Basis::Estimate,
                Some("Durometer not in the name: mass of the middle one.".into()),
            ),
            (None, None) => (page("any"), Basis::Estimate, w.note.clone()),
        };
        add(d, width, None, one.or(middle), from);
        for (a, g) in by {
            let from = (page(&a.to_string()), basis, w.note.clone());
            add(d, width, Some(a), Some(g), from);
        }
    }
    Members::Wheels { base, sizes }
}

// ---- names

/// A name as the matcher sees it: lower case letters and digits run together, with the places
/// where a word starts or ends. "NEO-550", "neo 550" and "NEO550" are the same text.
struct Name {
    text: String,
    starts: Vec<bool>,
    ends: Vec<bool>,
    /// True inside brackets and after "with": such text describes the part, it does not name it.
    aside: Vec<bool>,
    /// Words as start and end in `text`.
    words: Vec<(usize, usize)>,
    /// Numbers: value, start, end, and whether an inch mark followed.
    numbers: Vec<(f32, usize, usize, bool)>,
}
impl Name {
    fn new(raw: &str) -> Name {
        #[derive(PartialEq, Clone, Copy)]
        enum C {
            Gap,
            Digit,
            Lower,
            Upper,
        }
        let mut n = Name {
            text: String::with_capacity(raw.len()),
            starts: vec![],
            ends: vec![],
            aside: vec![],
            words: vec![],
            numbers: vec![],
        };
        let c: Vec<char> = raw.chars().collect();
        let (mut i, mut depth, mut with, mut last) = (0, 0i32, false, C::Gap);
        let mut from = 0;
        while i < c.len() {
            let ch = c[i];
            let number = ch.is_ascii_digit()
                || (ch == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit));
            let now = match ch {
                _ if number => C::Digit,
                'a'..='z' | '?' => C::Lower,
                'A'..='Z' => C::Upper,
                '+' | '#' => C::Lower,
                _ => C::Gap,
            };
            if now != last && !(last == C::Upper && now == C::Lower) && n.text.len() > from {
                with |= n.word(from);
                from = n.text.len();
            }
            last = now;
            match now {
                C::Digit => {
                    let (value, text, next) = number_at(&c, i);
                    let inch = inch_at(&c, next);
                    // "2.0" is a version until an inch mark says it is a length.
                    let text = if inch.is_some() || !text.contains('.') {
                        text.trim_end_matches(".0").to_string()
                    } else {
                        text
                    };
                    let start = n.text.len();
                    n.push(&text, depth > 0 || with);
                    n.numbers.push((value, start, n.text.len(), inch.is_some()));
                    i = inch.unwrap_or(next);
                    if inch.is_some() {
                        n.word(start);
                        from = n.text.len();
                        last = C::Gap;
                    }
                    continue;
                }
                C::Lower if ch == '+' => n.push("plus", depth > 0 || with),
                // "#35" is a chain or screw size, "35" could be anything.
                C::Lower if ch == '#' => n.push("no", depth > 0 || with),
                C::Lower | C::Upper => n.push(
                    ch.to_ascii_lowercase().encode_utf8(&mut [0; 4]),
                    depth > 0 || with,
                ),
                C::Gap => {
                    depth += (ch == '(' || ch == '[') as i32 - (ch == ')' || ch == ']') as i32;
                    // "w/" is short for with.
                    with |= ch == '/' && n.text.ends_with('w') && i >= 1 && c[i - 1] == 'w';
                }
            }
            i += 1;
        }
        if n.text.len() > from {
            n.word(from);
        }
        n.starts = vec![false; n.text.len() + 1];
        n.ends = vec![false; n.text.len() + 1];
        for &(a, b) in &n.words {
            n.starts[a] = true;
            n.ends[b] = true;
            // A plural is the same part.
            if b - a > 3 && n.text.as_bytes()[b - 1] == b's' {
                n.ends[b - 1] = true;
            }
        }
        n
    }
    fn push(&mut self, s: &str, aside: bool) {
        self.text.push_str(s);
        self.aside.resize(self.text.len(), aside);
    }
    /// Closes the word that began at `from`. True when it means "with".
    fn word(&mut self, from: usize) -> bool {
        self.words.push((from, self.text.len()));
        matches!(&self.text[from..], "with" | "for")
    }
    fn at(&self, phrase: &str, start: usize) -> bool {
        let (t, p) = (self.text.as_bytes(), phrase.as_bytes());
        start + p.len() <= t.len()
            && self.starts[start]
            && self.ends[start + p.len()]
            && p.iter()
                .zip(&t[start..])
                .all(|(p, t)| p == t || (*p == b'?' && t.is_ascii_digit()))
    }
    /// Where the phrase occurs, preferring a place outside brackets.
    fn find(&self, phrase: &str) -> Option<usize> {
        let mut hits = self
            .words
            .iter()
            .map(|w| w.0)
            .filter(|&s| self.at(phrase, s));
        let first = hits.next()?;
        if self.aside[first] {
            return hits.find(|&s| !self.aside[s]).or(Some(first));
        }
        Some(first)
    }
    fn word_after(&self, end: usize) -> &str {
        self.words
            .iter()
            .find(|w| w.0 == end)
            .map_or("", |w| &self.text[w.0..w.1])
    }
    /// The tooth count, when the name gives exactly one.
    fn teeth(&self) -> Option<u32> {
        let mut found = None;
        for &(value, _, end, inch) in &self.numbers {
            let unit = self.word_after(end);
            if inch || value.fract() != 0. || !matches!(unit, "t" | "tooth" | "teeth") {
                continue;
            }
            // "15T SplineXS bore" and "24T center distance" are about something else.
            let next = self.word_after(end + unit.len());
            if matches!(next, "center" | "cd" | "servo" | "input") || next.starts_with("spline") {
                continue;
            }
            if found.is_some_and(|f| f != value as u32) {
                return None;
            }
            found = Some(value as u32);
        }
        found
    }
    fn durometer(&self) -> Option<f32> {
        self.numbers
            .iter()
            .find(|n| (20. ..=99.).contains(&n.0) && self.word_after(n.2) == "a")
            .map(|n| n.0)
    }
    /// Diameter and width in inches as the name gives them. `at` is where the wheel is named: a
    /// bare number counts only right before it.
    fn wheel_size(&self, at: usize) -> (Option<f32>, Option<f32>) {
        let (mut d, mut w) = (None, None);
        for (i, &(value, start, end, inch)) in self.numbers.iter().enumerate() {
            let after = self.word_after(end);
            let value = if after == "mm" { value / 25.4 } else { value };
            let length = inch || after == "mm";
            let crossed =
                i > 0 && &self.text[self.numbers[i - 1].2.min(start)..start] == "x" && d.is_some();
            if crossed || (length && matches!(after, "wide" | "wd" | "w" | "width")) {
                w = w.or(Some(value));
            } else if d.is_none()
                && ((length && !self.aside[start]) || after == "x" || end == at)
                && (0.5..=12.).contains(&value)
            {
                d = Some(value);
            }
        }
        (d, w)
    }
}

/// Reads a number at `i`: decimals, fractions ("1/2", "1-1/8", "1 1/8"). Gives its value, its
/// text without spare zeros, and where it ends.
fn number_at(c: &[char], i: usize) -> (f32, String, usize) {
    let digits = |mut j: usize| {
        let from = j;
        while c.get(j).is_some_and(char::is_ascii_digit) {
            j += 1;
        }
        (c[from..j].iter().collect::<String>(), j)
    };
    let fraction = |j: usize| -> Option<(f32, usize)> {
        let (top, j) = digits(j);
        if top.is_empty() || c.get(j) != Some(&'/') {
            return None;
        }
        let (bottom, j) = digits(j + 1);
        let (a, b): (f32, f32) = (top.parse().ok()?, bottom.parse().ok()?);
        ([2., 4., 8., 16., 32., 64.].contains(&b) && a < b * 4.).then_some((a / b, j))
    };
    if let Some((v, j)) = fraction(i) {
        return (v, v.to_string(), j);
    }
    let (whole, mut j) = digits(i);
    let small: f32 = whole.parse().unwrap_or(0.);
    if (1. ..=12.).contains(&small) && matches!(c.get(j), Some('-' | ' ')) {
        if let Some((v, k)) = fraction(j + 1).filter(|f| f.0 < 1.) {
            return (small + v, (small + v).to_string(), k);
        }
    }
    let mut text = whole;
    if c.get(j) == Some(&'.') && c.get(j + 1).is_some_and(char::is_ascii_digit) {
        let (part, k) = digits(j + 1);
        j = k;
        let part = part.trim_end_matches('0');
        text = format!(
            "{}.{}",
            if text.is_empty() { "0" } else { &text },
            if part.is_empty() { "0" } else { part }
        );
    }
    (text.parse().unwrap_or(0.), text, j)
}
/// Where the inch mark after a number ends, if there is one.
fn inch_at(c: &[char], j: usize) -> Option<usize> {
    if matches!(c.get(j), Some('"' | '\u{201d}' | '\u{2033}')) {
        return Some(j + 1);
    }
    let j = j + matches!(c.get(j), Some(' ' | '-')) as usize;
    let word: String = c[j.min(c.len())..]
        .iter()
        .take_while(|x| x.is_ascii_alphabetic())
        .map(char::to_ascii_lowercase)
        .collect();
    matches!(word.as_str(), "in" | "inch" | "inches").then_some(j + word.len())
}
/// A part number without its punctuation.
fn bare(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
/// Drops what CAD systems add to tell copies apart: "<2>", "(2)", ":1".
fn without_instance(name: &str) -> &str {
    let name = name.trim();
    for (open, close) in [("<", ">"), ("(", ")"), (":", "")] {
        if let Some((head, n)) = name.strip_suffix(close).and_then(|x| x.rsplit_once(open)) {
            if (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) {
                return head.trim();
            }
        }
    }
    name
}

// ---- recognition

/// What the box says. A box or volume of zero means it is not known.
struct Shape {
    /// Sides, longest first, m.
    side: [f32; 3],
    known: bool,
    /// Material in the part, m³. Zero when not known.
    volume: f32,
}
impl Shape {
    /// Whether the longest side can belong to a part with these sides. A box is square to the
    /// assembly, not to the part, so a part at an angle looks longer, up to its diagonal.
    fn fits(&self, sides: [f32; 3], less: f32, more: f32) -> bool {
        let longest = sides.iter().fold(0f32, |a, b| a.max(*b));
        let diagonal = sides.iter().map(|x| x * x).sum::<f32>().sqrt();
        !self.known || (longest * less..=diagonal * more).contains(&self.side[0])
    }
    /// Whether the box is these sides, give or take a tenth, with room for a longer shaft. Too
    /// close to be a cover or a mount for the thing.
    fn matches(&self, mut sides: [f32; 3]) -> bool {
        sides.sort_by(|a, b| b.total_cmp(a));
        let near = |k: usize, more: f32| (sides[k] * 0.9..=sides[k] * more).contains(&self.side[k]);
        self.known && near(0, 1.25) && near(1, 1.1) && near(2, 1.1)
    }
    /// Diameter of a round part that is square to the assembly: two of its sides are equal.
    fn round(&self) -> Option<f32> {
        let [a, b, c] = self.side;
        if a - b < 0.05 * a {
            Some(a)
        } else {
            (b - c < 0.05 * b).then_some(b)
        }
    }
}
/// Longest side a part of this kind can have, m. Wide on purpose: this only rejects the absurd.
fn plausible(kind: Kind) -> [f32; 2] {
    match kind {
        Kind::Motor => [0.03, 0.25],
        Kind::Swerve => [0.08, 0.6],
        Kind::Wheel => [0.012, 0.4],
        Kind::Gearbox => [0.02, 0.6],
        Kind::Battery => [0.1, 0.35],
        Kind::Gear | Kind::Pulley | Kind::Sprocket | Kind::Hub => [0.004, 0.5],
        Kind::Belt | Kind::Chain | Kind::Shaft | Kind::Pneumatic => [0.004, 3.],
        Kind::Bearing => [0.002, 0.5],
        Kind::Electronics => [0.003, 1.],
        Kind::Structure => [0.0005, 5.],
        Kind::Fastener => [0.0005, 1.5],
    }
}
impl Catalog {
    fn plausible(&self, e: &Entry, s: &Shape) -> bool {
        if !s.known {
            return true;
        }
        let [low, high] = plausible(e.kind);
        let box_volume = s.side.iter().product::<f32>();
        // Nothing in the catalog is denser than brass, and no motor is lighter than cork.
        let dense = e.mass.map_or(300., |m| m / box_volume.max(1e-12));
        (low..=high).contains(&s.side[0])
            && dense < 9500.
            && (e.kind != Kind::Motor || dense > 60.)
            && e.size.is_none_or(|x| {
                let thinnest = x.iter().fold(f32::MAX, |a, b| a.min(*b));
                // However a part is turned, its box is never thinner than the part.
                // Nor is its second side longer than the part's diagonal. The first may be, by a
                // long shaft.
                let diagonal = x.iter().map(|x| x * x).sum::<f32>().sqrt();
                s.fits(x, 0.6, 1.4) && s.side[2] > thinnest * 0.5 && s.side[1] <= diagonal * 1.1
            })
            // A whole swerve module is a hand wide every way. A thin part named after one is a
            // plate of it, and one with too little material for the weight is its bare body.
            // Neither may weigh as much as the module.
            && (e.kind != Kind::Swerve
                || e.mass.is_none_or(|m| {
                    s.side[2] >= 0.06 && (s.volume == 0. || m / s.volume < 9500.)
                }))
            && e.wheel.as_ref().is_none_or(|w| {
                let d = w.diameter;
                s.fits([d, d, w.width.unwrap_or(d * 0.6)], 0.85, 1.1)
            })
    }
    fn excluded(&self, kind: Kind, n: &Name) -> bool {
        let Some(words) = self.index.exclude.get(&kind) else {
            return false;
        };
        n.words.iter().any(|&(a, b)| {
            let w = &n.text[a..b];
            // "1.125 bearing bore" describes the hole. For a motor or a shaft it names what fits it.
            let hole = !matches!(kind, Kind::Motor | Kind::Shaft)
                && (w == "bore" || n.word_after(b) == "bore");
            !n.aside[a]
                && !hole
                && (words.contains(w)
                    || w.strip_suffix("ing").is_some_and(|x| words.contains(x))
                    || w.strip_suffix('s').is_some_and(|x| words.contains(x))
                    || (w.len() > 7
                        && words.iter().any(|x| x.len() > 4 && w.ends_with(x.as_str()))))
        })
    }
    /// The longest catalog part number that starts at a word of the name.
    fn numbered(&self, n: &Name) -> Option<usize> {
        n.words
            .iter()
            .enumerate()
            .flat_map(|(i, a)| n.words[i..].iter().take(5).map(move |b| (a.0, b.1)))
            .filter(|(a, b)| b - a >= 5)
            .filter_map(|(a, b)| Some((b - a, *self.index.numbers.get(&n.text[a..b])?)))
            .max_by_key(|(len, i)| (*len, usize::MAX - i))
            .map(|x| x.1)
    }
    /// The member of a family that the name and the box point to, with the number of details that
    /// agree. `None` when the name asks for something the family does not have.
    fn member(&self, f: &Family, n: &Name, at: usize, s: &Shape) -> Option<(usize, i32)> {
        match &f.members {
            Members::One(i) => Some((*i, 0)),
            Members::Teeth {
                base,
                first,
                count,
                diametral_pitch,
                pitch,
            } => {
                let Some(t) = n.teeth() else {
                    return Some((*base, 0));
                };
                if !(*first..first + count).contains(&t) {
                    return None;
                }
                // A belt is a loop, so only round parts have a diameter to check.
                let round = match (diametral_pitch, pitch) {
                    (Some(p), _) => Some((t as f32 + 2.) / p * INCH),
                    (_, Some(p)) if f.kind != Kind::Belt => {
                        Some(t as f32 * p / std::f32::consts::PI)
                    }
                    _ => None,
                };
                // Flanges stand out over the teeth of a small pulley by a few millimetres.
                if let (true, Some(d)) = (s.known, round) {
                    let across = s.round().unwrap_or(s.side[0].min(d));
                    if across < 0.75 * d || across > 1.25 * d + 0.006 {
                        return None;
                    }
                }
                Some((base + 1 + (t - first) as usize, 1))
            }
            Members::Wheels { base, sizes } => {
                let (d, w) = n.wheel_size(at);
                let a = n.durometer();
                let mut best: Option<(i32, f32, usize)> = None;
                for m in sizes {
                    let off = match d {
                        Some(d) => {
                            if (d - m.diameter).abs() > 0.07 {
                                continue;
                            }
                            0.
                        }
                        None => match s.round().filter(|_| s.known) {
                            Some(x) => (x / INCH - m.diameter).abs() / m.diameter,
                            None => continue,
                        },
                    };
                    if off > 0.08 {
                        continue;
                    }
                    if a.is_some() && m.durometer.is_some() && a != m.durometer
                        || a.is_none() && m.durometer.is_some()
                    {
                        continue;
                    }
                    let mut agree = d.is_some() as i32 + m.durometer.is_some() as i32;
                    let mut gap = off;
                    let measured = (s.known && d.is_none()).then(|| s.side[2] / INCH);
                    match (w.or(measured), m.width) {
                        (Some(w), Some(x)) if (w - x).abs() < 0.15 => {
                            agree += 1;
                            gap += (w - x).abs();
                        }
                        (Some(_), Some(_)) if d.is_some() && w.is_some() => continue,
                        (_, Some(_)) => gap += 0.5,
                        _ => gap += 0.4,
                    }
                    if best.is_none_or(|b| agree > b.0 || (agree == b.0 && gap < b.1)) {
                        best = Some((agree, gap, m.entry));
                    }
                }
                match best {
                    Some((agree, _, i)) => Some((i, agree)),
                    None if d.is_some() => None,
                    None => Some((*base, 0)),
                }
            }
        }
    }
    fn by_name(&self, n: &Name, s: &Shape) -> Option<usize> {
        let mut best: Option<(i32, usize)> = None;
        // Whether a kind is ruled out by a word does not depend on the pattern.
        let mut ruled: Vec<(Kind, bool)> = Vec::new();
        for &(start, _) in &n.words {
            let t = n.text.as_bytes();
            let key = [t[start], *t.get(start + 1).unwrap_or(&0)];
            for p in self.index.phrases.get(&key).into_iter().flatten() {
                if !n.at(&p.all[0], start) {
                    continue;
                }
                let mut length = p.all[0].len();
                let mut named = !n.aside[start];
                let mut whole = true;
                for q in &p.all[1..] {
                    match n.find(q) {
                        Some(at) => {
                            length += q.len();
                            named |= !n.aside[at];
                        }
                        None => whole = false,
                    }
                }
                if !whole {
                    continue;
                }
                let f = &self.index.families[p.family];
                let generic = f.vendor == "generic";
                // "Assembly (1/2 hex)" is not a hex shaft.
                if generic && !named {
                    continue;
                }
                // Two motors under one name are an assembly, and "minions" are not motors at all.
                if f.kind == Kind::Motor && t.get(start + p.all[0].len()) == Some(&b's') {
                    continue;
                }
                let out = match ruled.iter().find(|r| r.0 == f.kind) {
                    Some(r) => r.1,
                    None => {
                        let out = self.excluded(f.kind, n);
                        ruled.push((f.kind, out));
                        out
                    }
                };
                if out {
                    continue;
                }
                let Some((i, agree)) = self.member(f, n, start, s) else {
                    continue;
                };
                let e = &self.entries[i];
                if !self.plausible(e, s) {
                    continue;
                }
                // What the name says outside brackets decides first, then a product name over a
                // plain word ("MK4i swerve module"), then the longest phrase.
                let mut score = named as i32 * 1000 + length as i32 * 10 + agree * 10;
                score += (!generic) as i32 * 100 + vendor_score(&f.vendor, n);
                if let Some(x) = e.size.filter(|_| s.known) {
                    let off = (s.side[0] / x[0] - 1.).abs();
                    score += (9. * (1. - off).max(0.)) as i32;
                }
                if best.is_none_or(|b| score > b.0 || (score == b.0 && i < b.1)) {
                    best = Some((score, i));
                }
            }
        }
        best.map(|b| b.1)
    }
}
/// A maker named in the text counts for its own parts and a little against everyone else's.
fn vendor_score(vendor: &str, n: &Name) -> i32 {
    const SHORT: [(&str, &[&str]); 7] = [
        ("AndyMark", &["am", "andymark"]),
        ("West Coast Products", &["wcp"]),
        ("REV Robotics", &["rev"]),
        ("The Thrifty Bot", &["ttb", "thrifty"]),
        ("Swerve Drive Specialties", &["sds"]),
        ("VEXpro", &["vex", "vexpro"]),
        ("SWYFT Robotics", &["swyft"]),
    ];
    let says = |names: &[&str]| n.words.iter().any(|w| names.contains(&&n.text[w.0..w.1]));
    match SHORT.iter().find(|s| says(s.1)) {
        Some(s) if s.0 == vendor => 45,
        Some(_) if vendor != "generic" => -25,
        _ => 0,
    }
}

/// The catalog entry a component is, or `None`. `size` is its box in m in any order and `volume`
/// its volume in m³; zeros mean unknown. The same input always gives the same entry.
pub fn recognize(
    name: &str,
    part_number: Option<&str>,
    size: [f32; 3],
    volume: f32,
) -> Option<&'static Entry> {
    let c = catalog();
    let mut side = size.map(|x| if x.is_finite() { x.abs() } else { 0. });
    side.sort_by(|a, b| b.total_cmp(a));
    // A flat or empty box carries no information, unless the volume says the part is real.
    let shape = Shape {
        side,
        known: side[0] > 0. && (side[2] > 0. || volume > 0.),
        volume: if volume.is_finite() {
            volume.max(0.)
        } else {
            0.
        },
    };
    let number = part_number.map(|p| Name::new(without_instance(p)));
    let n = Name::new(without_instance(name));
    let fits = |i: &usize| c.plausible(&c.entries[*i], &shape);
    let named = || c.by_name(&n, &shape);
    let sku = number
        .as_ref()
        .and_then(|n| c.numbered(n))
        .filter(fits)
        .or_else(|| {
            // Inside a name a number can be what the part goes on, so the other words count.
            // A box that is the product's own says it is the product, whatever the CAD file is
            // called: "WCP-0940_Terminal Cover" is a motor drawn with its terminal cover.
            c.numbered(&n).filter(|&i| {
                let e = &c.entries[i];
                fits(&i) && (e.size.is_some_and(|x| shape.matches(x)) || !c.excluded(e.kind, &n))
            })
        });
    let found = match sku {
        // Vendors sell whole families under one number; the name and the box pick the member.
        Some(i) if c.entries[i].wheel.is_none() && c.entries[i].teeth.is_none() => {
            let family = c.index.family_of[i];
            named()
                .filter(|&j| c.index.family_of[j] == family)
                .or_else(|| {
                    let m = c.member(&c.index.families[family], &n, usize::MAX, &shape)?;
                    fits(&m.0).then_some(m.0)
                })
                .or(Some(i))
        }
        Some(i) => Some(i),
        None => named().or_else(|| c.by_name(number.as_ref()?, &shape)),
    };
    found.map(|i| &c.entries[i])
}

impl Entry {
    /// Whether a box is this product's own size, give or take a tenth. False when the catalog has
    /// no size for it.
    pub fn is_size(&self, size: [f32; 3]) -> bool {
        let mut side = size;
        side.sort_by(|a, b| b.total_cmp(a));
        let shape = Shape {
            side,
            known: side[2] > 0.,
            volume: 0.,
        };
        self.size.is_some_and(|x| shape.matches(x))
    }
}
/// Density of a CAD material, kg/m³. Names from Onshape, SolidWorks and people are understood;
/// an unknown one gives `None`.
/// Catalog entries that match every word of `query`, best first: the whole query as the label,
/// then how early and how fully the words match. `kind` keeps one kind only.
pub fn search(query: &str, kind: Option<&str>, limit: usize) -> Vec<&'static Entry> {
    let lower = |s: &str| s.to_lowercase();
    let query = lower(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<_> = (catalog().entries.iter().enumerate())
        .filter_map(|(k, e)| {
            let of = format!("{:?}", e.kind);
            if kind.is_some_and(|k| !k.eq_ignore_ascii_case(&of)) {
                return None;
            }
            let label = lower(&e.label);
            let all = lower(&format!(
                "{} {} {} {of} {}",
                e.vendor,
                e.label,
                e.id,
                e.part_numbers.join(" ")
            ));
            if !words.iter().all(|w| all.contains(w)) {
                return None;
            }
            let exact = label == query.trim() || e.id == query.trim();
            let starts = |text: &str, w: &str| {
                text.split(|c: char| !c.is_alphanumeric() && c != '.')
                    .any(|t| t.starts_with(w))
            };
            let score = words.iter().filter(|w| starts(&label, w)).count() * 2
                + words.iter().filter(|w| starts(&all, w)).count()
                + if exact { 100 } else { 0 }
                + if label.starts_with(query.trim()) {
                    3
                } else {
                    0
                };
            Some((score, k, e))
        })
        .collect();
    found.sort_by_key(|(score, k, ..)| (std::cmp::Reverse(*score), *k));
    found.into_iter().take(limit).map(|(_, _, e)| e).collect()
}
pub fn density(material: &str) -> Option<f32> {
    let c = catalog();
    let n = Name::new(material);
    let mut best = None;
    for (all, i) in &c.index.materials {
        if !all.iter().all(|p| n.find(p).is_some()) {
            continue;
        }
        // A grade such as 5052 says more than the word aluminum.
        let grade = all.iter().any(|p| p.bytes().any(|b| b.is_ascii_digit()));
        let score = all.iter().map(String::len).sum::<usize>() + grade as usize * 20;
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, *i));
        }
    }
    best.map(|(_, i)| c.materials[i].density)
}
