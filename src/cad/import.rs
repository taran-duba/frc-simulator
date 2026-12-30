//! Turns a robot STEP file, and what the CAD system said about it, into an `Assembly` folder.
//!
//! tools/robot.py reads the STEP file. This joins its parts to the `Definition`, weighs them and
//! writes the folder: assembly.json, positions.bin, indices.bin and manifest.json, which never
//! change afterwards, and setup.json once the user has saved one.
use super::*;
use crate::package::{
    commit, converter_command, dir, hash, load, parent, read, run_converter, save,
};
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use tempfile::TempDir;
mod pair;
use pair::{pair, Leaf};

const VERSION: u32 = 1;
const STEP_LIMIT: u64 = 512 << 20;
const JSON_LIMIT: u64 = 64 << 20;
const MESH_LIMIT: u64 = 192_000_000;
/// As in tools/robot.py.
pub(crate) const PARTS: usize = 20_000;
const TRIANGLES: u64 = 8_000_000;
/// A large robot takes minutes to read. The user can cancel at any time.
const SECONDS: u64 = 1800;
/// kg/m³ for a part nobody names a material for: aluminium, the most common on a robot.
const ASSUMED_DENSITY: f64 = 2700.;
/// A solid block this large, m³, that fills this much of its box is more likely a stand-in for
/// something hollow (a battery, a gearbox, an electronics box) than machined from solid. Both,
/// and the fill assumed for it, are estimates.
const BLOCK: (f64, f64) = (5e-4, 0.5);
const BLOCK_FILL: f64 = 0.5;
/// Densities, kg/m³, that tell a product from a piece of one. Nothing outweighs its own box in
/// steel. A lighter box can still be wrong when the solid in it would have to be denser than lead.
/// The solid alone proves nothing, because vendors draw some motors as thin shells: their boxes
/// come to 500 to 2000. The middle figure is an estimate between those and steel.
const STEEL: f32 = 8500.;
const CROWDED: f32 = 5000.;
const LEAD: f32 = 12000.;
/// Denser than any wood, foam or cloth, kg/m³.
const WOOD: f32 = 1500.;
const FILES: [&str; 3] = ["assembly.json", "positions.bin", "indices.bin"];

record!(Manifest {
    version: u32,
    /// Hash of the STEP file.
    source: String,
    /// `converter()` at import. Recorded only: a later converter must not lock anyone out.
    converter: String,
    /// SHA-256 of `FILES`.
    files: [String; 3]
});
/// geometry.json from tools/robot.py, in metres and the assembly frame.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Geometry {
    unit: String,
    name: String,
    vertices: u64,
    triangles: u64,
    parts: Vec<Solid>,
    notes: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Solid {
    name: String,
    path: Vec<String>,
    first: u64,
    count: u64,
    position: [f64; 3],
    rotation: [f64; 4],
    r#box: [V; 2],
    /// Sides of the tightest box around the part itself, in no fixed order.
    size: [f32; 3],
    volume: f64,
    com: [f64; 3],
    /// About `com` for a density of 1 kg/m³.
    inertia: [f64; 6],
    color: Option<String>,
    material: Option<String>,
}

/// Identity hash of the robot converter.
pub fn converter() -> String {
    hash(
        concat!(
            include_str!("../../tools/robot.py"),
            include_str!("../../tools/convert.py"),
            include_str!("../../tools/requirements.txt"),
        )
        .as_bytes(),
    )
}
/// Imports a STEP file into the new folder `out`. Without a definition the assembly has no mates
/// and its masses come from the catalog, the materials the file names, or an assumption.
pub fn import(
    step: &Path,
    def: Option<Definition>,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Assembly> {
    import_saying(step, def, out, &|_| (), cancel)
}
/// `import`, telling `say` in a few words what it is doing as it goes.
pub fn import_saying(
    step: &Path,
    def: Option<Definition>,
    out: &Path,
    say: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<Assembly> {
    ensure!(
        out.symlink_metadata().is_err(),
        "E_EXISTS {} is already there. Choose a new folder.",
        out.display()
    );
    let (tmp, a) = build(step, def, parent(out), say, cancel)?;
    commit(tmp, out)?;
    Ok(a)
}
/// Imports into `parent/<id>`. The same robot again gives the folder already there, so the
/// user's setup is kept. A folder that no longer opens is replaced, with its setup if that is
/// still readable.
pub fn import_into(
    step: &Path,
    def: Option<Definition>,
    parent: &Path,
    cancel: &AtomicBool,
) -> Result<Assembly> {
    import_into_saying(step, def, parent, &|_| (), cancel)
}
/// `import_into`, telling `say` in a few words what it is doing as it goes.
pub fn import_into_saying(
    step: &Path,
    def: Option<Definition>,
    parent: &Path,
    say: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<Assembly> {
    fs::create_dir_all(parent)?;
    let (tmp, a) = build(step, def, parent, say, cancel)?;
    let out = parent.join(&a.id);
    if out.symlink_metadata().is_ok() {
        if let Ok((kept, _)) = open(&out) {
            return Ok(kept);
        }
        return replace(tmp, a, &out);
    }
    match commit(tmp, &out) {
        Ok(()) => Ok(a),
        // Another import of the same robot got there first.
        Err(e) => open(&out).map(|(first, _)| first).map_err(|_| e),
    }
}
/// Puts a new import where a damaged one is.
fn replace(tmp: TempDir, a: Assembly, out: &Path) -> Result<Assembly> {
    dir(out)?;
    if let Ok(setup) = load::<Setup>(&out.join("setup.json")) {
        save(&tmp.path().join("setup.json"), &setup)?;
    }
    let old = TempDir::new_in(parent(out))?;
    let aside = old.path().join("old");
    fs::rename(out, &aside)?;
    if let Err(e) = commit(tmp, out) {
        let _ = fs::rename(aside, out);
        return Err(e);
    }
    Ok(a)
}
/// Imports a `.fieldlab-robot` file into `out_parent/<id>`.
pub fn import_bundle(zip: &Path, out_parent: &Path, cancel: &AtomicBool) -> Result<Assembly> {
    import_bundle_saying(zip, out_parent, &|_| (), cancel)
}
/// `import_bundle`, telling `say` in a few words what it is doing as it goes.
pub fn import_bundle_saying(
    zip: &Path,
    out_parent: &Path,
    say: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<Assembly> {
    fs::create_dir_all(out_parent)?;
    let tmp = TempDir::new_in(out_parent)?;
    let (step, def) = unbundle(zip, tmp.path())?;
    import_into_saying(&step, Some(def), out_parent, say, cancel)
}
/// Unpacks a `.fieldlab-robot` file, a zip of exactly robot.json and robot.step, into `to`.
pub fn unbundle(zip: &Path, to: &Path) -> Result<(PathBuf, Definition)> {
    ensure!(
        zip.symlink_metadata()?.is_file(),
        "E_BUNDLE expected a file"
    );
    let mut ar = zip::ZipArchive::new(fs::File::open(zip)?)
        .context("E_BUNDLE this is not a readable .fieldlab-robot file")?;
    ensure!(
        ar.len() == 2,
        "E_BUNDLE the file must hold robot.json and robot.step and nothing else"
    );
    for i in 0..ar.len() {
        let mut f = ar.by_index(i)?;
        let (name, max) = match &*f.name()? {
            "robot.json" => ("robot.json", JSON_LIMIT),
            "robot.step" => ("robot.step", STEP_LIMIT),
            other => bail!("E_BUNDLE unexpected entry {other:?}"),
        };
        ensure!(
            f.unix_mode()
                .is_none_or(|m| matches!(m & 0o170000, 0 | 0o100000)),
            "E_BUNDLE {name} is not a regular file"
        );
        let mut out = fs::File::create_new(to.join(name)).context("E_BUNDLE repeated entry")?;
        // Counts real bytes: a zip's own size fields can lie.
        let n = std::io::copy(&mut (&mut f).take(max + 1), &mut out)?;
        ensure!(n <= max, "E_BUNDLE {name} is over {} MB", max >> 20);
    }
    let def = serde_json::from_slice(&read(&to.join("robot.json"), JSON_LIMIT)?)
        .context("E_DEFINITION robot.json")?;
    Ok((to.join("robot.step"), def))
}
fn digest(file: &Path, max: u64) -> Result<String> {
    let m = file
        .symlink_metadata()
        .with_context(|| file.display().to_string())?;
    ensure!(m.is_file(), "E_FILE expected a file: {}", file.display());
    ensure!(
        m.len() <= max,
        "E_FILE the STEP file is {} MB and the limit is {} MB",
        m.len() >> 20,
        max >> 20
    );
    let mut h = Sha256::new();
    std::io::copy(&mut fs::File::open(file)?.take(max + 1), &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
/// The CAD system that wrote a STEP file, from the file's own first lines, as in "SolidWorks 2025".
/// FILE_NAME( name, time, (authors), (organizations), preprocessor, originating system, ...
fn written_by(step: &Path) -> Option<String> {
    let mut head = Vec::new();
    fs::File::open(step)
        .and_then(|f| f.take(1 << 16).read_to_end(&mut head))
        .ok()?;
    let text = String::from_utf8_lossy(&head);
    let mut rest = text.split_once("FILE_NAME")?.1;
    let (mut depth, mut commas) = (0, 0);
    while let Some(c) = rest.chars().next() {
        match c {
            // Quoted text can hold commas and brackets. A quote inside it is doubled, which reads
            // here as two texts in a row.
            '\'' => {
                let end = rest[1..].find('\'')? + 1;
                if depth == 1 && commas == 5 {
                    let name = rest[1..end].trim();
                    return (!name.is_empty()).then(|| name.chars().take(100).collect());
                }
                rest = &rest[end..];
            }
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 1 => commas += 1,
            ';' => return None,
            _ => {}
        }
        rest = &rest[rest.chars().next()?.len_utf8()..];
    }
    None
}
/// Why the converter failed, for the user.
fn reason(raw: &Path, e: &anyhow::Error) -> String {
    // It leaves its reason here. Without one it was stopped, or Open CASCADE crashed.
    if let Ok(text) = read(&raw.join("error.txt"), 4096) {
        return String::from_utf8_lossy(&text).into_owned();
    }
    let e = format!("{e:#}");
    if !e.starts_with("E_CAD") {
        return e;
    }
    format!(
        "{e}: the STEP reader crashed on this file. The file may be damaged, or too large for this \
         computer's memory. Export it again."
    )
}
/// Everything but the final rename.
fn build(
    step: &Path,
    def: Option<Definition>,
    parent: &Path,
    say: &dyn Fn(&str),
    cancel: &AtomicBool,
) -> Result<(TempDir, Assembly)> {
    let ext = step.extension().and_then(|e| e.to_str()).unwrap_or("");
    ensure!(
        ["step", "stp"].contains(&ext.to_lowercase().as_str()),
        "E_STEP choose a .step or .stp file"
    );
    let def = def.map(checked).transpose()?;
    let source = digest(step, STEP_LIMIT)?;
    let tmp = TempDir::new_in(parent)?;
    let raw = tmp.path().join("raw");
    fs::create_dir(&raw)?;
    let mut command = converter_command("cad.py")?;
    command.arg("--robot").arg(step).arg(&raw);
    if let Err(e) = run_converter(command, SECONDS, cancel, say) {
        bail!(reason(&raw, &e));
    }
    ensure!(
        source == digest(step, STEP_LIMIT)?,
        "E_STALE the STEP file changed while it was read"
    );
    let text = read(&raw.join("geometry.json"), JSON_LIMIT)?;
    let mut geometry: Geometry = serde_json::from_slice(&text).context("E_MESH")?;
    ensure!(
        geometry.unit == "m"
            && (1..=PARTS).contains(&geometry.parts.len())
            && geometry.triangles <= TRIANGLES
            && raw.join(FILES[1]).metadata()?.len() == geometry.vertices * 12,
        "E_MESH converter output"
    );
    if geometry.name.trim().is_empty() {
        let stem = step.file_stem().unwrap_or_default().to_string_lossy();
        geometry.name = stem.into_owned();
    }
    let mut files: [String; 3] = Default::default();
    for i in [1, 2] {
        files[i] = digest(&raw.join(FILES[i]), MESH_LIMIT)?;
        fs::rename(raw.join(FILES[i]), tmp.path().join(FILES[i]))?;
    }
    fs::remove_dir_all(&raw)?;
    let mut id = hash(
        [
            files[1].as_str(),
            &files[2],
            &hash(&text),
            // Without the exporter's notes: the same robot is the same import however it was
            // described to the user.
            &hash(&serde_json::to_vec(&def.clone().map(|mut d| {
                d.notes.clear();
                d
            }))?),
        ]
        .concat()
        .as_bytes(),
    );
    id.truncate(16);
    let mut a = assemble(id, geometry, def);
    if a.source.kind == SourceKind::Step && a.source.exporter.is_none() {
        a.source.exporter = written_by(step);
    }
    let text = serde_json::to_vec(&a)?;
    files[0] = hash(&text);
    fs::write(tmp.path().join(FILES[0]), text)?;
    let converter = converter();
    save(
        &tmp.path().join("manifest.json"),
        &Manifest {
            version: VERSION,
            source,
            converter,
            files,
        },
    )?;
    verify(tmp.path())?;
    Ok((tmp, a))
}

/// Every exporter note starts with this, so the app can show them apart from its own.
pub const FROM_EXPORTER: &str = "The exporter says: ";
/// The exporter's notes as one line each: a sentence with the names it is about after it.
fn exporter_notes(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut names = 0;
    for l in lines {
        let text: String = l.chars().filter(|c| !c.is_control()).take(600).collect();
        let text = text.trim_end();
        if text.trim().is_empty() {
            continue;
        }
        match out.last_mut() {
            // A line that starts with spaces is a name the sentence before it is about.
            Some(last) if l.starts_with(' ') => {
                *last += if names == 0 { " " } else { ", " };
                *last += text.trim();
                names += 1;
            }
            _ => {
                out.push(format!("{FROM_EXPORTER}{}", text.trim()));
                names = 0;
            }
        }
    }
    out
}
/// A definition whose numbers and references can be used, with unit axes and rotations.
fn checked(mut d: Definition) -> Result<Definition> {
    // Notes are text for a person. Too many are cut, never a reason to refuse the robot.
    d.notes.truncate(400);
    ensure!(
        d.version == VERSION,
        "E_DEFINITION version {} is not supported. Update the exporter or the app.",
        d.version
    );
    ensure!(
        d.components.len() <= PARTS && d.mates.len() <= 4 * PARTS && d.relations.len() <= PARTS,
        "E_DEFINITION more than {PARTS} parts"
    );
    let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
    fn unit<const N: usize>(v: &mut [f32; N]) -> bool {
        let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.iter_mut().for_each(|x| *x /= n);
        n.is_finite() && n > 1e-6
    }
    for (i, c) in d.components.iter_mut().enumerate() {
        ensure!(
            finite(&c.placement.position)
                && unit(&mut c.placement.rotation)
                && c.mass.is_none_or(f32::is_finite)
                && c.com.is_none_or(|v| finite(&v))
                && c.inertia.is_none_or(|v| finite(&v)),
            "E_DEFINITION component {i} ({}) has an unusable number",
            c.name
        );
    }
    for (i, m) in d.mates.iter_mut().enumerate() {
        let n = d.components.len();
        ensure!(
            m.a < n && m.b.is_none_or(|b| b < n),
            "E_DEFINITION mate {i} ({}) names a component that is not listed",
            m.name
        );
        ensure!(
            finite(&m.origin)
                && unit(&mut m.axis)
                && m.limits.is_none_or(|l| finite(&l) && l[0] <= l[1]),
            "E_DEFINITION mate {i} ({}) has an unusable number",
            m.name
        );
    }
    for (i, r) in d.relations.iter().enumerate() {
        ensure!(
            r.a < d.mates.len() && r.b < d.mates.len() && r.ratio.is_finite(),
            "E_DEFINITION relation {i} ({}) is not usable",
            r.name
        );
    }
    Ok(d)
}

fn are(n: usize, word: &str) -> String {
    match n {
        1 => format!("1 {word} is"),
        n => format!("{n} {word}s are"),
    }
}
/// Up to five different names, for a note.
fn some<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut seen = Vec::new();
    for n in names {
        if !seen.contains(&n) {
            seen.push(n);
        }
        if seen.len() > 5 {
            seen[5] = "and others";
            break;
        }
    }
    seen.join(", ")
}
fn assemble(id: String, geometry: Geometry, def: Option<Definition>) -> Assembly {
    let mut notes = geometry.notes;
    let described = def.is_some();
    let def = def.unwrap_or(Definition {
        version: VERSION,
        source: Source {
            kind: SourceKind::Step,
            name: geometry.name,
            document: None,
            exporter: None,
        },
        components: Vec::new(),
        mates: Vec::new(),
        relations: Vec::new(),
        notes: Vec::new(),
    });
    // What the exporter said comes first: a guessed direction or a joint it gave up on looks
    // like ordinary data everywhere else.
    notes.splice(0..0, exporter_notes(&def.notes));
    let leaves: Vec<_> = geometry
        .parts
        .iter()
        .map(|p| Leaf {
            name: &p.name,
            path: &p.path,
            position: p.position,
            rotation: p.rotation,
            com: p.com,
        })
        .collect();
    let pairs = pair(&leaves, &def.components);
    // The part that carries each component, when its place agreed as well.
    let mut part_of = vec![None; def.components.len()];
    let mut carried = vec![false; def.components.len()];
    for (i, p) in pairs.iter().enumerate() {
        if let Some(p) = p {
            carried[p.component] = true;
            if p.placed {
                part_of[p.component] = Some(i);
            }
        }
    }
    if described {
        let lost: Vec<_> = (0..carried.len()).filter(|i| !carried[*i]).collect();
        if !lost.is_empty() {
            notes.push(format!(
                "{} in the CAD description but matched no shape in the STEP file: {}.",
                are(lost.len(), "part"),
                some(lost.iter().map(|&i| def.components[i].name.as_str()))
            ));
        }
        let extra: Vec<_> = (0..pairs.len()).filter(|i| pairs[*i].is_none()).collect();
        if !extra.is_empty() {
            notes.push(format!(
                "{} in the STEP file but matched nothing in the CAD description: {}.",
                are(extra.len(), "part"),
                some(extra.iter().map(|&i| geometry.parts[i].name.as_str()))
            ));
        }
        let moved: Vec<_> = (0..pairs.len())
            .filter(|i| pairs[*i].is_some_and(|p| !p.placed))
            .collect();
        if !moved.is_empty() {
            notes.push(format!(
                "{} in a different place in the STEP file than in the CAD description, so mates on them are left out: {}.",
                are(moved.len(), "part"),
                some(moved.iter().map(|&i| geometry.parts[i].name.as_str()))
            ));
        }
    }

    let mut mates = Vec::new();
    let mut mate_at = vec![None; def.mates.len()];
    for (i, m) in def.mates.iter().enumerate() {
        let b = m.b.map(|b| part_of[b]);
        if let (Some(a), None | Some(Some(_))) = (part_of[m.a], b) {
            mate_at[i] = Some(mates.len());
            mates.push(Mate {
                a,
                b: b.flatten(),
                ..m.clone()
            });
        }
    }
    let relations: Vec<_> = def
        .relations
        .iter()
        .filter_map(|r| {
            Some(Relation {
                a: mate_at[r.a]?,
                b: mate_at[r.b]?,
                ..r.clone()
            })
        })
        .collect();
    for (what, had, kept) in [
        ("mate", def.mates.len(), mates.len()),
        ("mate relation", def.relations.len(), relations.len()),
    ] {
        if kept < had {
            notes.push(format!(
                "{} left out of {had} because a part they join was not matched.",
                are(had - kept, what)
            ));
        }
    }

    let mut parts = Vec::with_capacity(geometry.parts.len());
    let (mut blocks, mut centres) = (0, 0);
    for (i, (s, p)) in geometry.parts.into_iter().zip(&pairs).enumerate() {
        let c = p.map(|p| &def.components[p.component]);
        let name = c.map_or(s.name.clone(), |c| c.name.clone());
        let part_number = c.and_then(|c| c.part_number.clone());
        let material = c.and_then(|c| c.material.clone()).or(s.material.clone());
        // A piece of a product often carries the product's number. Its weight would then count
        // once per piece, so an entry too heavy for the part is not what the part is.
        let entry = parts::recognize(&name, part_number.as_deref(), s.size, s.volume as f32)
            .filter(|e| e.mass.is_none_or(|m| fits(m, s.size, s.volume as f32)));
        let (mass, mass_from) = weigh(&s, c, entry, material.as_deref());
        // A part without a solid weighs nothing here, and the converter's notes name it.
        if mass_from == MassFrom::Assumed && mass > 0. {
            blocks += usize::from(block(&s));
        }
        let (mut com, mut inertia) = (s.com.map(|v| v as f32), spread(&s, mass));
        // The CAD's own centre and inertia hold only for its own mass, in the same place. An
        // inertia is about the centre, so it is nothing without one.
        if let (Some(c), MassFrom::Cad, true) = (c, mass_from, p.is_some_and(|p| p.placed)) {
            let at = c.com.filter(|at| inside(*at, s.r#box));
            let about = (c.inertia).filter(|i| at.is_some() && possible(*i, mass, s.r#box));
            com = at.unwrap_or(com);
            inertia = about.unwrap_or(inertia);
            let refused = at.is_none() || (c.inertia.is_some() && about.is_none());
            centres += usize::from(c.com.is_some() && refused);
        }
        parts.push(Part {
            id: i as u32,
            name,
            path: s.path,
            part_number,
            material,
            component: p.map(|p| p.component),
            r#box: s.r#box,
            first: s.first,
            count: s.count,
            color: s.color,
            volume: s.volume as f32,
            mass: mass as f32,
            mass_from,
            com,
            inertia,
            catalog: entry.map(|e| e.id.clone()),
        });
    }
    share(&mut parts);
    products(&mut parts);
    pad(&mut parts, &mut notes);
    default_material(&parts, &mut notes);
    let guessed: Vec<_> = (parts.iter())
        .filter(|p| p.mass_from == MassFrom::Assumed && p.mass > 0.)
        .collect();
    let guess: f32 = guessed.iter().map(|p| p.mass).sum();
    if !guessed.is_empty() {
        notes.push(format!(
            "{} weighed at an assumed density because the CAD gives no mass or material: {guess:.2} kg in all{}.",
            are(guessed.len(), "part"),
            if blocks > 0 {
                format!(", with {blocks} large solid blocks taken as half hollow")
            } else {
                String::new()
            }
        ));
    }
    if centres > 0 {
        notes.push(format!(
            "{} given an impossible centre of mass or inertia by the CAD, so the shape's own is used.",
            are(centres, "part")
        ));
    }
    let mut bounds = parts[0].r#box;
    for p in &parts {
        #[allow(clippy::needless_range_loop)]
        for k in 0..3 {
            bounds[0][k] = bounds[0][k].min(p.r#box[0][k]);
            bounds[1][k] = bounds[1][k].max(p.r#box[1][k]);
        }
    }
    Assembly {
        version: VERSION,
        id,
        source: def.source,
        parts,
        mates,
        relations,
        bounds,
        triangles: geometry.triangles,
        notes,
    }
}
fn extent(b: [V; 2]) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(b[1][k] - b[0][k]))
}
/// Whether a part of this size can weigh `mass`. A flat part has no box to judge by.
fn fits(mass: f32, size: [f32; 3], volume: f32) -> bool {
    let full: f32 = size.iter().product();
    let hollow = volume > 0. && mass > LEAD * volume;
    full <= 0. || mass <= if hollow { CROWDED } else { STEEL } * full
}
fn block(s: &Solid) -> bool {
    let full: f64 = s.size.iter().map(|&v| f64::from(v)).product();
    s.volume > BLOCK.0 && s.volume > BLOCK.1 * full
}
fn weigh(
    s: &Solid,
    c: Option<&Component>,
    entry: Option<&parts::Entry>,
    material: Option<&str>,
) -> (f64, MassFrom) {
    let known = |m: Option<f32>| m.filter(|m| *m > 0.).map(f64::from);
    if let Some(m) = known(c.and_then(|c| c.mass)) {
        return (m, MassFrom::Cad);
    }
    if let Some(m) = known(entry.and_then(|e| e.mass)) {
        return (m, MassFrom::Catalog);
    }
    if let Some(d) = known(material.and_then(parts::density)).filter(|_| s.volume > 0.) {
        return (d * s.volume, MassFrom::Material);
    }
    let fill = if block(s) { BLOCK_FILL } else { 1. };
    (ASSUMED_DENSITY * fill * s.volume, MassFrom::Assumed)
}
/// Gives a part another mass, spread the way it was.
fn reweigh(p: &mut Part, mass: f32) {
    let by = mass / p.mass;
    p.inertia = p.inertia.map(|v| v * by);
    p.mass = mass;
}
/// A motor or a battery is often a subassembly of nameless solids. When the subassembly has the
/// product's name and its size, the vendor's weight replaces what the solids would weigh.
fn products(parts: &mut [Part]) {
    let root = links::root_of(parts);
    let mut inside: BTreeMap<Vec<String>, Vec<usize>> = BTreeMap::new();
    for (i, p) in parts.iter().enumerate() {
        for depth in root + 1..p.path.len() {
            inside.entry(p.path[..depth].to_vec()).or_default().push(i);
        }
    }
    // Outer subassemblies come first, so a motor drawn inside a motor counts once.
    for (path, list) in inside {
        if list
            .iter()
            .any(|&i| parts[i].mass_from < MassFrom::Material || parts[i].component.is_some())
        {
            continue;
        }
        let all = links::hull(parts, &list);
        let size = extent(all).map(|x| x as f32);
        let volume: f32 = list.iter().map(|&i| parts[i].volume).sum();
        let Some((entry, mass)) = parts::recognize(&path[path.len() - 1], None, size, volume)
            .filter(|e| volume > 0. && e.is_size(size))
            .and_then(|e| Some((e, e.mass?)))
        else {
            continue;
        };
        for i in list {
            let p = &mut parts[i];
            if p.mass > 0. && p.volume > 0. {
                reweigh(p, mass * p.volume / volume);
                p.mass_from = MassFrom::Catalog;
                p.catalog = Some(entry.id.clone());
            }
        }
    }
}
/// A product drawn as several parts can carry its number on each: a case, a lid and a shaft. The
/// vendor's weight is then for all of them together, so they share it by volume. They count as
/// one product when they sit in the same subassembly and the others fit in the largest one's box,
/// or nearly. Two of the same motor side by side do not.
fn share(parts: &mut [Part]) {
    let mut alike: BTreeMap<(Vec<String>, String), Vec<usize>> = BTreeMap::new();
    for (i, p) in parts.iter().enumerate() {
        if let (MassFrom::Catalog, Some(id)) = (p.mass_from, &p.catalog) {
            let within = p.path[..p.path.len().saturating_sub(1)].to_vec();
            alike.entry((within, id.clone())).or_default().push(i);
        }
    }
    let size = |b: [V; 2]| {
        let d = extent(b);
        (d[0].max(d[1]).max(d[2]), d.iter().product::<f64>())
    };
    for mut list in alike.into_values().filter(|l| l.len() > 1) {
        list.sort_by(|x, y| {
            size(parts[*y].r#box)
                .1
                .total_cmp(&size(parts[*x].r#box).1)
                .then(x.cmp(y))
        });
        while !list.is_empty() {
            let first = list.remove(0);
            let (long, full) = size(parts[first].r#box);
            let mut hull = parts[first].r#box;
            let mut one = vec![first];
            list.retain(|&i| {
                let b = parts[i].r#box;
                let both: [V; 2] = [
                    std::array::from_fn(|k| hull[0][k].min(b[0][k])),
                    std::array::from_fn(|k| hull[1][k].max(b[1][k])),
                ];
                let (l, f) = size(both);
                let fits = l <= 1.25 * long && f <= 1.5 * full;
                if fits {
                    hull = both;
                    one.push(i);
                }
                !fits
            });
            let volume: f32 = one.iter().map(|&i| parts[i].volume).sum();
            for &i in one.iter().filter(|_| one.len() > 1) {
                let p = &mut parts[i];
                let part = if volume > 0. {
                    p.volume / volume
                } else {
                    1. / one.len() as f32
                };
                reweigh(p, p.mass * part);
            }
        }
    }
}
/// Bumpers are foam, plywood and cloth, and CAD draws them as solid blocks. At the density of
/// aluminium they would outweigh the robot, so bumper parts without a material, or with the metal
/// a CAD system writes by default, together weigh at most what a typical set does.
fn pad(parts: &mut [Part], notes: &mut Vec<String>) {
    let root = links::root_of(parts);
    let set: Vec<usize> = (0..parts.len())
        .filter(|&i| {
            let p = &parts[i];
            p.volume > 2e-4
                && match p.mass_from {
                    MassFrom::Assumed => true,
                    MassFrom::Material => p.mass > WOOD * p.volume,
                    _ => false,
                }
                && links::of_bumper(p, root)
        })
        .collect();
    let solid: f32 = set.iter().map(|&i| parts[i].mass).sum();
    let usual = crate::limits::Build::default().bumper_mass;
    if solid <= usual {
        return;
    }
    for &i in &set {
        let p = &mut parts[i];
        reweigh(p, p.mass * usual / solid);
        p.mass_from = MassFrom::Assumed;
    }
    notes.push(format!(
        "{} solid, with no foam, wood or cloth as material. As solid metal they would weigh {solid:.1} kg, so together they are taken to weigh {usual} kg, a typical set.",
        are(set.len(), "bumper part")
    ));
}
/// Fusion and others write a material for every part, whether anyone chose it or not.
fn default_material(parts: &[Part], notes: &mut Vec<String>) {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for p in parts.iter().filter(|p| p.component.is_none()) {
        if let Some(m) = &p.material {
            *count.entry(m).or_default() += 1;
        }
    }
    let all: usize = count.values().sum();
    let Some((most, n)) = count.into_iter().max_by_key(|(_, n)| *n) else {
        return;
    };
    if n >= 20 && n * 20 >= all * 19 {
        notes.push(format!(
            "{n} of the {all} parts with a material in the STEP file say {most}. A CAD system can write that for every part nobody chose a material for, so check it before trusting the weight."
        ));
    }
}
/// Inertia of `mass` spread evenly through the solid, or through the box of a part without one.
fn spread(s: &Solid, mass: f64) -> [f32; 6] {
    if s.volume > 0. {
        return s.inertia.map(|v| (v / s.volume * mass) as f32);
    }
    let [x, y, z] = extent(s.r#box).map(|v| v * v * mass / 12.);
    [y + z, x + z, x + y, 0., 0., 0.].map(|v| v as f32)
}
/// Room for a CAD part that is not quite its solid, m: a coarse mesh, a hidden body.
fn slack(b: [V; 2]) -> f64 {
    1e-3 + 0.05 * extent(b).iter().sum::<f64>()
}
/// Whether a centre of mass is within the part. One from another frame or in millimetres is not.
fn inside(com: V, b: [V; 2]) -> bool {
    let slack = slack(b);
    (0..3).all(|k| {
        let c = f64::from(com[k]);
        c >= f64::from(b[0][k]) - slack && c <= f64::from(b[1][k]) + slack
    })
}
/// Whether a body of this mass inside this box can have an inertia tensor. Wrong units fail here.
fn possible(i: [f32; 6], mass: f64, b: [V; 2]) -> bool {
    let i = i.map(f64::from);
    let half = (i[0] + i[1] + i[2]) / 2.;
    if half <= 0. {
        return false;
    }
    // The second moments along the axes, sum of m x x and so on. Unlike the inertia itself they
    // must only be positive semidefinite, and mass within a width w gives at most m w²/4.
    let [x, y, z] = [half - i[0], half - i[1], half - i[2]];
    let slack = slack(b);
    let most = extent(b).map(|w| mass * (w / 2. + slack).powi(2));
    let [x, y, z, xy, xz, yz] = [x, y, z, -i[3], -i[4], -i[5]].map(|v| v / half);
    let minors = [
        x,
        y,
        z,
        x * y - xy * xy,
        x * z - xz * xz,
        y * z - yz * yz,
        x * (y * z - yz * yz) - xy * (xy * z - yz * xz) + xz * (xy * yz - y * xz),
    ];
    minors.iter().all(|m| *m >= -1e-3) && (0..3).all(|k| [x, y, z][k] * half <= most[k])
}

fn manifest(p: &Path) -> Result<Manifest> {
    dir(p)?;
    let m: Manifest = load(&p.join("manifest.json")).context("E_CAD not a robot CAD folder")?;
    ensure!(
        m.version == VERSION,
        "E_VERSION this CAD was imported by another version of the app"
    );
    Ok(m)
}
fn file(p: &Path, m: &Manifest, i: usize) -> Result<Vec<u8>> {
    let bytes = read(
        &p.join(FILES[i]),
        if i == 0 { JSON_LIMIT } else { MESH_LIMIT },
    )?;
    ensure!(
        hash(&bytes) == m.files[i],
        "E_HASH {} has changed since the import. Import the robot again.",
        FILES[i]
    );
    Ok(bytes)
}
fn verify(p: &Path) -> Result<Assembly> {
    let m = manifest(p)?;
    let a: Assembly = serde_json::from_slice(&file(p, &m, 0)?).context("E_CAD assembly.json")?;
    let (xyz, idx) = (file(p, &m, 1)?, file(p, &m, 2)?);
    ensure!(
        a.version == VERSION
            && a.id.len() == 16
            && a.id.bytes().all(|b| b.is_ascii_hexdigit())
            && (1..=PARTS).contains(&a.parts.len()),
        "E_CAD assembly.json"
    );
    let mut next = 0;
    for (i, p) in a.parts.iter().enumerate() {
        ensure!(
            p.id as usize == i && p.first == next && (1..=TRIANGLES).contains(&p.count),
            "E_MESH part {i}"
        );
        next += p.count;
    }
    let vertices = xyz.len() / 12;
    ensure!(
        next == a.triangles
            && idx.len() as u64 == next * 12
            && xyz.len() % 12 == 0
            && (xyz.as_chunks::<4>().0.iter()).all(|b| f32::from_le_bytes(*b).is_finite())
            && (idx.as_chunks::<4>().0.iter())
                .all(|b| (u32::from_le_bytes(*b) as usize) < vertices),
        "E_MESH geometry does not fit assembly.json"
    );
    let n = a.parts.len();
    ensure!(
        a.mates.iter().all(|m| m.a < n && m.b.is_none_or(|b| b < n))
            && (a.relations.iter()).all(|r| r.a.max(r.b) < a.mates.len()),
        "E_CAD mates"
    );
    Ok(a)
}
/// Opens an imported robot, checking every file against its hash. Until the user saves a setup it
/// is the suggested one.
pub fn open(dir: &Path) -> Result<(Assembly, Setup)> {
    let a = verify(dir)?;
    let file = dir.join("setup.json");
    let setup = if file.symlink_metadata().is_ok() {
        load(&file).context("E_SETUP setup.json")?
    } else {
        links::suggest(&a)
    };
    Ok((a, setup))
}
/// Saves the user's choices. They may still be incomplete: `links::check` says so on use.
pub fn save_setup(dir: &Path, s: &Setup) -> Result<()> {
    manifest(dir)?;
    save(&dir.join("setup.json"), s)
}
/// positions.bin or indices.bin, checked against its hash.
pub fn mesh(dir: &Path, indices: bool) -> Result<Vec<u8>> {
    file(dir, &manifest(dir)?, 1 + usize::from(indices))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_piece_of_a_product_does_not_get_the_weight_of_the_product() {
        // Sizes from vendor STEP files: a NEO, then a plate of a REV MAXSwerve module that
        // carries the module's number and so its 1.72 kg.
        let motor = [0.0678, 0.0599, 0.0933];
        assert!(fits(0.4255, motor, 1.62e-4));
        assert!(fits(0.4255, motor, 2e-5), "a motor drawn as a thin shell");
        assert!(!fits(1.72, [0.1331, 0.0127, 0.1331], 5.12e-5));
        assert!(!fits(1.72, [0.05, 0.05, 0.05], 1.25e-4), "over solid steel");
        assert!(fits(1.72, [0.1, 0.1, 0.], 0.), "no box to judge by");
    }
    /// One solid as the converter reports it: a box `size` at `at`, its volume a share of that.
    fn solid(path: &str, at: V, size: V, fill: f64, material: Option<&str>) -> serde_json::Value {
        let lo: V = std::array::from_fn(|k| at[k] - size[k] / 2.);
        let hi: V = std::array::from_fn(|k| at[k] + size[k] / 2.);
        let path: Vec<&str> = path.split('/').collect();
        let volume = size.iter().map(|&v| f64::from(v)).product::<f64>() * fill;
        serde_json::json!({"name": path.last(), "path": path, "first": 0, "count": 1,
            "position": [0, 0, 0], "rotation": [0, 0, 0, 1], "box": [lo, hi], "size": size,
            "volume": volume, "com": at, "inertia": [volume, volume, volume, 0, 0, 0],
            "color": null, "material": material})
    }
    fn weighed(parts: Vec<serde_json::Value>) -> Assembly {
        let g = serde_json::json!({"unit": "m", "name": "Bot", "vertices": 3, "triangles": 1,
            "parts": parts, "notes": []});
        assemble("0".into(), serde_json::from_value(g).unwrap(), None)
    }
    fn total(a: &Assembly) -> f32 {
        a.parts.iter().map(|p| p.mass).sum()
    }
    #[test]
    fn bumpers_drawn_solid_weigh_what_bumpers_weigh() {
        // Sizes from a real robot: two noodle blocks and two boards, 26 litres in all.
        let set = |board: Option<&str>| {
            vec![
                solid("Bot/Frame <1>/Rail", [0.; 3], [0.7, 0.05, 0.05], 0.3, None),
                solid(
                    "Bot/Bumpers <1>/02-004",
                    [0., 0.4, 0.],
                    [0.86, 0.06, 0.127],
                    0.9,
                    None,
                ),
                solid(
                    "Bot/Bumpers <1>/02-005",
                    [0., -0.4, 0.],
                    [0.86, 0.06, 0.127],
                    0.9,
                    None,
                ),
                solid(
                    "Bot/Bumpers <1>/02-002",
                    [0.4, 0., 0.],
                    [0.02, 0.7, 0.127],
                    1.,
                    board,
                ),
                solid(
                    "Bot/Bumpers <1>/bolt",
                    [0.4, 0., 0.],
                    [0.01, 0.01, 0.03],
                    0.7,
                    None,
                ),
            ]
        };
        let usual = crate::limits::Build::default().bumper_mass;
        for board in [None, Some("Aluminum 6061"), Some("Steel")] {
            let a = weighed(set(board));
            let bumpers: f32 = a.parts[1..4].iter().map(|p| p.mass).sum();
            assert!((bumpers - usual).abs() < 1e-3, "{board:?} {bumpers}");
            assert!(a.parts[1..4]
                .iter()
                .all(|p| p.mass_from == MassFrom::Assumed));
            assert!(
                a.notes.iter().any(|n| n.contains("typical set")),
                "{:?}",
                a.notes
            );
            // The frame and the bolts are metal and stay so. Inertia follows the mass.
            assert!((a.parts[0].mass - 2700. * a.parts[0].volume).abs() < 1e-3);
            assert!((a.parts[4].mass - 2700. * a.parts[4].volume).abs() < 1e-6);
            let p = &a.parts[1];
            assert!((p.inertia[0] / p.mass - 1.).abs() < 1e-3, "{:?}", p.inertia);
        }
        // A user who chose wood for the board is believed.
        let a = weighed(set(Some("Plywood")));
        assert_eq!(a.parts[3].mass_from, MassFrom::Material);
    }
    #[test]
    fn a_vendor_weight_counts_once_however_the_product_is_drawn() {
        let entry = |id| parts::catalog().entry(id).unwrap().mass.unwrap();
        let near = |a: &Assembly, m: f32| {
            assert!((total(a) - m).abs() < 1e-4, "{} {m}", total(a));
        };
        // An encoder as a case, a lid and a shaft that all carry the number.
        let encoder = |n: usize, at: f32| {
            let of = |leaf: &str| format!("Bot/Arm <1>/Encoder <{n}>/{leaf}");
            vec![
                solid(
                    &of("REV-11-1271-1"),
                    [at, 0., 0.],
                    [0.061, 0.047, 0.011],
                    0.2,
                    None,
                ),
                solid(
                    &of("REV-11-1271-2"),
                    [at, 0., 0.004],
                    [0.047, 0.044, 0.005],
                    0.2,
                    None,
                ),
                solid(
                    &of("REV-11-1271-3"),
                    [at, 0., 0.],
                    [0.02, 0.02, 0.012],
                    0.2,
                    None,
                ),
            ]
        };
        near(&weighed(encoder(1, 0.)), entry("rev-through-bore"));
        near(
            &weighed([encoder(1, 0.), encoder(2, 0.2)].concat()),
            2. * entry("rev-through-bore"),
        );
        // Two motors bolted next to each other in one gearbox are two motors.
        let motor = |at: f32| {
            solid(
                "Bot/Gearbox <1>/Kraken X60",
                [at, 0., 0.],
                [0.06, 0.0635, 0.11],
                0.5,
                None,
            )
        };
        near(
            &weighed(vec![motor(0.), motor(0.061)]),
            2. * entry("kraken-x60"),
        );
        // A motor whose name is only on the subassembly, with nameless steel solids in it.
        let inside = |size: V| {
            let of = "Bot/Gear Stage <1>/Falcon 500, Powered by Talon FX (217-6515) v2:1";
            vec![
                solid("Bot/Frame <1>/Rail", [0.5, 0., 0.], [0.1; 3], 0., None),
                solid(&format!("{of}/SOLID"), [0.; 3], size, 0.4, Some("Steel")),
                solid(
                    &format!("{of}/Shaft"),
                    [0., 0., 0.04],
                    [0.01, 0.01, 0.02],
                    0.8,
                    Some("Steel"),
                ),
            ]
        };
        let a = weighed(inside([0.06, 0.06, 0.11]));
        near(&a, entry("falcon-500"));
        assert!(a.parts[1..]
            .iter()
            .all(|p| p.mass_from == MassFrom::Catalog));
        // The name on something else, a mount as large as a plate, changes nothing.
        let a = weighed(inside([0.2, 0.2, 0.006]));
        assert!(a.parts[1..]
            .iter()
            .all(|p| p.mass_from == MassFrom::Material));
    }
    #[test]
    fn one_material_on_everything_is_pointed_out() {
        let parts = |n: usize, other: &str| -> Vec<_> {
            (0..30)
                .map(|i| {
                    let of = if i < n { "Steel" } else { other };
                    solid(&format!("Bot/Part {i}"), [0.; 3], [0.1; 3], 0.1, Some(of))
                })
                .collect()
        };
        let said = |a: &Assembly| a.notes.iter().any(|n| n.contains("say Steel"));
        assert!(said(&weighed(parts(30, ""))) && said(&weighed(parts(29, "Nylon"))));
        assert!(!said(&weighed(parts(20, "Aluminum 6061"))));
    }
    #[test]
    fn the_file_says_which_system_wrote_it() -> Result<()> {
        let dir = TempDir::new()?;
        let step = dir.path().join("a.step");
        let by = |text: &str| -> Result<Option<String>> {
            fs::write(&step, text)?;
            Ok(written_by(&step))
        };
        // As SolidWorks writes it, then as Autodesk does, with comments and lists.
        let one = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION (( 'STEP AP214' ),'1' );\nFILE_NAME ('Bob''s, (robot).STEP','2026-01-08T17:05:55',( '' ),( '' ),'SwSTEP 2.0','SolidWorks 2025','' );\n";
        assert_eq!(by(one)?.as_deref(), Some("SolidWorks 2025"));
        let two = "FILE_NAME(\n/* name */ 'x',\n/* time_stamp */ 't',\n/* author */ ('a','b'),\n/* organization */ (''),\n/* preprocessor_version */ 'ST-DEVELOPER v19.2',\n/* originating_system */ 'Autodesk Translation Framework v12.4.0.73',\n/* authorisation */ '');";
        assert_eq!(
            by(two)?.as_deref(),
            Some("Autodesk Translation Framework v12.4.0.73")
        );
        for text in [
            "",
            "FILE_NAME(",
            "FILE_NAME('a",
            "FILE_NAME('','',(''),(''),'','','');",
            "FILE_NAME('\u{fffd}é','',(''),",
        ] {
            assert_eq!(by(text)?, None, "{text}");
        }
        Ok(())
    }
    #[test]
    fn a_crash_is_explained_and_a_reason_or_a_cancel_is_passed_on() -> Result<()> {
        let raw = TempDir::new()?;
        let crash = anyhow::anyhow!("E_CAD signal: 11 (SIGSEGV)");
        let text = reason(raw.path(), &crash);
        assert!(text.contains("SIGSEGV") && text.contains("Export it again"));
        let stop = anyhow::anyhow!("E_STOP cancelled or timed out");
        assert_eq!(reason(raw.path(), &stop), stop.to_string());
        fs::write(raw.path().join("error.txt"), "E_CAD too many parts")?;
        assert_eq!(reason(raw.path(), &crash), "E_CAD too many parts");
        Ok(())
    }
    #[test]
    fn centres_outside_the_part_and_impossible_tensors_are_refused() {
        let b = [[0.; 3], [0.1, 0.1, 0.1]];
        assert!(inside([0.05; 3], b) && !inside([50.; 3], b), "millimetres");
        // A 1 kg cube of 0.1 m, then turned so that it has products of inertia.
        let i = 1. / 600.;
        assert!(possible([i, i, i, 0., 0., 0.], 1., b));
        assert!(possible([i, 2. * i, 2. * i, 0.4 * i, 0., 0.], 1., b));
        for (bad, why) in [
            ([0.; 6], "nothing"),
            ([i, i, 3. * i, 0., 0., 0.], "one axis over the other two"),
            ([i, i, i, 2. * i, 0., 0.], "products no body has"),
            ([i, i, i, 0.6 * i, 0.6 * i, 0.6 * i], "nor these together"),
            ([1e6 * i, 1e6 * i, 1e6 * i, 0., 0., 0.], "kg mm²"),
        ] {
            assert!(!possible(bad, 1., b), "{why}");
        }
        // A plate and a rod have no moment across themselves.
        let flat = [[0.; 3], [0.2, 0.1, 0.]];
        let (x, y) = (0.01 / 12., 0.04 / 12.);
        assert!(possible([x, y, x + y, 0., 0., 0.], 1., flat));
        assert!(possible(
            [0., y, y, 0., 0., 0.],
            1.,
            [[0.; 3], [0.2, 0., 0.]]
        ));
    }
}
