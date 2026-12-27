//! Turns Onshape's assembly definition into components, mates and relations. No network here.
//!
//! Onshape lists each distinct subassembly once and every occurrence with its position in the
//! root assembly. A subassembly's mates are therefore written out again for each occurrence of
//! it, in root coordinates.
//!
//! The published API description types an assembly feature's `featureData` only as an object with
//! a name. The fields read below (`matedEntities`, `mateType`, `relationRatio` and so on) and the
//! limit parameter ids are what open-source clients of this endpoint read, not a documented
//! promise. A feature that does not fit is counted in the notes, never guessed at.
use super::quantity::quantity;
use crate::cad::{Component, Mate, MateKind, Placement, Relation, RelationKind};
use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::TAU,
};

/// Most parts read from one assembly, and how deep subassemblies may nest.
const PARTS: usize = 50_000;
const DEPTH: usize = 64;

fn null<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}
/// Fields of an answer. Every one may be missing or null, and unknown ones are ignored.
macro_rules! answer {
 ($name:ident {$($(#[$attr:meta])* $field:ident:$ty:ty),* $(,)?})=>{
 #[derive(Debug,Clone,Default,Deserialize)]
 #[serde(rename_all="camelCase")]
 pub struct $name {$($(#[$attr])* #[serde(default,deserialize_with="null")] pub $field:$ty),*}
 }
}
// BTAssemblyDefinitionInfo
answer!(Answer {
    root_assembly: Asm,
    sub_assemblies: Vec<Asm>
});
// BTRootAssemblyInfo and BTSubAssemblyInfo; only the root has occurrences.
answer!(Asm {
    document_id: String,
    element_id: String,
    document_microversion: String,
    document_version: Option<String>,
    configuration: String,
    is_rigid: bool,
    instances: Vec<Instance>,
    features: Vec<Feature>,
    patterns: Vec<Pattern>,
    occurrences: Vec<Occurrence>
});
// BTAssemblyInstanceInfo
answer!(Instance {
    id: String,
    name: String,
    r#type: String,
    suppressed: bool,
    document_id: String,
    element_id: String,
    document_microversion: String,
    document_version: Option<String>,
    configuration: String,
    part_id: String,
    part_number: Option<String>,
    is_standard_content: bool
});
// BTAssemblyOccurrenceInfo: `transform` is 4x4, row by row, metres, relative to the root.
answer!(Occurrence {
    path: Vec<String>,
    transform: Vec<f64>,
    fixed: bool
});
// BTAssemblyFeatureInfo
answer!(Feature {
    id: String,
    feature_type: String,
    suppressed: bool,
    status: String,
    feature_data: Value
});
// BTAssemblyPatternInfo
answer!(Pattern {
    suppressed: bool,
    seed_to_pattern_instances: BTreeMap<String, Vec<String>>
});
answer!(MateData {
    name: String,
    mate_type: String,
    mated_entities: Vec<Mated>
});
answer!(Mated {
    mated_occurrence: Vec<String>,
    #[serde(rename = "matedCS")]
    mated_cs: Axes
});
answer!(Axes {
    x_axis: Vec<f64>,
    y_axis: Vec<f64>,
    z_axis: Vec<f64>,
    origin: Vec<f64>
});
answer!(GroupData {
    name: String,
    occurrences: Vec<Member>
});
answer!(Member {
    occurrence: Vec<String>
});
answer!(RelationData {
    name: String,
    relation_type: String,
    mates: Vec<Related>,
    reverse_direction: bool,
    relation_ratio: Option<f64>,
    relation_length: Option<f64>
});
answer!(Related {
    feature_id: String,
    occurrence: Vec<String>
});
// BTAssemblyFeatureListResponse-1174, BTMMate-64 and its parameters.
answer!(FeatureList {
    features: Vec<FeatureDetail>
});
answer!(FeatureDetail {
    feature_id: String,
    parameters: Vec<Parameter>
});
answer!(Parameter {
    parameter_id: String,
    /// BTMParameterBoolean-144
    value: Value,
    /// BTMParameterQuantity-147
    expression: Option<String>,
    is_null: bool
});
// BTAssemblyMateValuesInfo
answer!(MateValues {
    mate_values: Vec<MateValue>
});
answer!(MateValue {
    feature_id: String,
    owner_occurrence_path: Vec<String>,
    rotation_z: Option<f64>,
    translation_z: Option<f64>
});
// BTMassPropertiesBulkInfo
answer!(Masses {
    bodies: BTreeMap<String, MassInfo>
});
answer!(MassInfo {
    has_mass: Option<bool>,
    mass: Vec<f64>,
    centroid: Vec<f64>,
    inertia: Vec<f64>
});
// BTBillOfMaterialsInfo
answer!(Bom {
    headers: Vec<Header>,
    rows: Vec<Row>,
    bom_source: BomSource
});
answer!(BomSource { element: Named });
answer!(Named { name: String });
answer!(Header {
    id: String,
    property_name: String
});
answer!(Row {
    item_source: ItemSource,
    header_id_to_value: BTreeMap<String, Value>
});
answer!(ItemSource {
    document_id: String,
    element_id: String,
    part_id: String,
    configuration: String
});

/// A rigid transform in the precision Onshape sends.
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// Rows of the rotation.
    r: [[f64; 3]; 3],
    t: [f64; 3],
}
type D3 = [f64; 3];
fn dot(a: D3, b: D3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn narrow(v: D3) -> [f32; 3] {
    v.map(|x| x as f32)
}
impl Frame {
    /// None unless this is a rotation and a shift: no scale, no mirror.
    fn new(r: [[f64; 3]; 3], t: D3) -> Option<Self> {
        let [x, y, z] = r;
        let unit = |v| (dot(v, v) - 1.).abs() < 1e-4;
        let square = |a, b| dot(a, b).abs() < 1e-4;
        let cross = [
            x[1] * y[2] - x[2] * y[1],
            x[2] * y[0] - x[0] * y[2],
            x[0] * y[1] - x[1] * y[0],
        ];
        // Comparisons are false for NaN, so a bad number fails here too.
        (unit(x)
            && unit(y)
            && unit(z)
            && square(x, y)
            && square(x, z)
            && square(y, z)
            && dot(cross, z) > 0.
            && t.iter().all(|v| v.abs() < 1e5))
        .then_some(Self { r, t })
    }
    /// From 16 numbers, row by row.
    fn matrix(m: &[f64]) -> Option<Self> {
        let m: &[f64; 16] = m.try_into().ok()?;
        let last = [m[12], m[13], m[14], m[15] - 1.];
        last.iter().all(|v| v.abs() < 1e-6).then_some(())?;
        Self::new(
            [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]],
            [m[3], m[7], m[11]],
        )
    }
    /// From a coordinate system: its axes are the columns of the rotation.
    fn axes(a: &Axes) -> Option<Self> {
        let read = |v: &[f64]| <D3>::try_from(v).ok();
        let (x, y, z) = (read(&a.x_axis)?, read(&a.y_axis)?, read(&a.z_axis)?);
        Self::new(
            std::array::from_fn(|i| [x[i], y[i], z[i]]),
            read(&a.origin)?,
        )
    }
    fn turn(&self, v: D3) -> D3 {
        self.r.map(|row| dot(row, v))
    }
    fn point(&self, p: D3) -> D3 {
        let v = self.turn(p);
        std::array::from_fn(|i| v[i] + self.t[i])
    }
    fn then(&self, inner: &Frame) -> Frame {
        Frame {
            r: std::array::from_fn(|i| {
                std::array::from_fn(|j| (0..3).map(|k| self.r[i][k] * inner.r[k][j]).sum())
            }),
            t: self.point(inner.t),
        }
    }
    fn back(&self) -> Frame {
        let r: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| self.r[j][i]));
        let t = r.map(|row| -dot(row, self.t));
        Frame { r, t }
    }
    fn z(&self) -> D3 {
        self.r.map(|row| row[2])
    }
    fn placement(&self) -> Placement {
        let m = &self.r;
        // Shepperd: divide by the largest of the four, so nothing small ends up below the line.
        let trace = m[0][0] + m[1][1] + m[2][2];
        let q = if trace > 0. {
            [
                m[2][1] - m[1][2],
                m[0][2] - m[2][0],
                m[1][0] - m[0][1],
                1. + trace,
            ]
        } else {
            let i = (0..3)
                .max_by(|&a, &b| m[a][a].total_cmp(&m[b][b]))
                .unwrap_or(0);
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let mut q = [0.; 4];
            q[i] = 1. + m[i][i] - m[j][j] - m[k][k];
            q[j] = m[j][i] + m[i][j];
            q[k] = m[k][i] + m[i][k];
            q[3] = m[k][j] - m[j][k];
            q
        };
        let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        Placement {
            position: narrow(self.t),
            rotation: q.map(|v| (v / n) as f32),
        }
    }
}

/// Which subassembly definition an instance shows.
type Key<'a> = (&'a str, &'a str, &'a str, &'a str);
impl Asm {
    fn key(&self) -> Key<'_> {
        (
            &self.document_id,
            &self.document_microversion,
            &self.element_id,
            &self.configuration,
        )
    }
}
impl Instance {
    fn key(&self) -> Key<'_> {
        (
            &self.document_id,
            &self.document_microversion,
            &self.element_id,
            &self.configuration,
        )
    }
}
/// A Part Studio at one version and configuration: everything one mass request covers.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Studio {
    pub document: String,
    pub version: Option<String>,
    pub microversion: String,
    pub element: String,
    pub configuration: String,
}

/// What an occurrence path leads to.
#[derive(Clone, Copy)]
enum Node {
    Part(usize),
    Asm(usize),
    /// A layout sketch: no geometry of its own. Holds the assembly whose origin it is held to,
    /// when it is fixed there or fastened to it.
    Sketch(Option<usize>),
}
/// One occurrence of an assembly, the root first.
struct Place<'a> {
    asm: usize,
    path: Vec<&'a str>,
    /// Instance names down to here, for mate names. Empty for the root.
    label: String,
    frame: Frame,
    /// Components inside, which are consecutive.
    parts: std::ops::Range<usize>,
    /// The part that stands for this assembly when a mate names the assembly itself: the one
    /// fastened to its origin.
    base: Option<usize>,
}
/// Where one side of a mate ends up.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Part(usize),
    Ground,
    Lost,
}
/// Where a mate came from, for limits and relations.
struct Origin {
    place: usize,
    feature: String,
    /// The first connector seen from the second, for reading how far the mate has moved.
    relative: Option<Frame>,
    /// The mate this one repeats, for pattern copies.
    copy_of: Option<usize>,
}
#[derive(Default)]
struct Dropped {
    parts: usize,
    broken: usize,
    kinds: usize,
    ends: usize,
    relations: usize,
    limits: usize,
    copies: usize,
}

pub struct Model<'a> {
    asms: Vec<&'a Asm>,
    places: Vec<Place<'a>>,
    nodes: BTreeMap<Vec<&'a str>, (Node, Frame)>,
    instances: Vec<&'a Instance>,
    frames: Vec<Frame>,
    /// Paths of the occurrences Onshape holds in place.
    fixed: BTreeSet<Vec<&'a str>>,
    pub components: Vec<Component>,
    pub mates: Vec<Mate>,
    origins: Vec<Origin>,
    pub relations: Vec<Relation>,
    dropped: Dropped,
    pub notes: Vec<String>,
}

fn moves(kind: MateKind) -> bool {
    kind != MateKind::Fastened
}
/// Some(true) for a mate whose limits are an angle, Some(false) for a length.
fn turning(kind: MateKind) -> Option<bool> {
    match kind {
        MateKind::Revolute | MateKind::Cylindrical | MateKind::PinSlot => Some(true),
        MateKind::Slider => Some(false),
        _ => None,
    }
}
// GBTMateType
fn mate_kind(name: &str) -> Option<MateKind> {
    Some(match name {
        "FASTENED" => MateKind::Fastened,
        "REVOLUTE" => MateKind::Revolute,
        "SLIDER" => MateKind::Slider,
        "CYLINDRICAL" => MateKind::Cylindrical,
        "PIN_SLOT" => MateKind::PinSlot,
        "PLANAR" => MateKind::Planar,
        "BALL" => MateKind::Ball,
        "PARALLEL" => MateKind::Parallel,
        _ => return None,
    })
}
/// "Wheel <2>" is the second copy of the part "Wheel".
fn part_name(instance: &str) -> &str {
    instance
        .strip_suffix('>')
        .and_then(|s| s.rsplit_once(" <"))
        .filter(|(name, n)| !name.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(instance, |(name, _)| name)
}
/// Features of one type that are switched on and that Onshape could solve.
fn active<'a>(asm: &'a Asm, kind: &'static str) -> impl Iterator<Item = &'a Feature> {
    asm.features
        .iter()
        .filter(move |f| f.feature_type == kind && !f.suppressed && f.status != "ERROR")
}
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl<'a> Model<'a> {
    pub fn new(answer: &'a Answer) -> Result<Self> {
        let root = &answer.root_assembly;
        let mut asms = vec![root];
        asms.extend(&answer.sub_assemblies);
        let mut m = Self {
            asms,
            places: vec![],
            nodes: BTreeMap::new(),
            instances: vec![],
            frames: vec![],
            fixed: BTreeSet::new(),
            components: vec![],
            mates: vec![],
            origins: vec![],
            relations: vec![],
            dropped: Dropped::default(),
            notes: vec![],
        };
        let found: BTreeMap<Key, usize> = (1..m.asms.len()).map(|i| (m.asms[i].key(), i)).collect();
        let occurrences: BTreeMap<Vec<&str>, &Occurrence> = root
            .occurrences
            .iter()
            .map(|o| (o.path.iter().map(String::as_str).collect(), o))
            .collect();
        m.fixed = occurrences
            .iter()
            .filter(|(_, o)| o.fixed)
            .map(|(path, _)| path.clone())
            .collect();
        let identity = Frame {
            r: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            t: [0.; 3],
        };
        m.walk(0, vec![], &mut vec![], identity, &found, &occurrences)?;
        ensure!(
            !m.components.is_empty(),
            "E_ONSHAPE_EMPTY this assembly has no parts to import. Check that the link opens the full robot assembly and that its parts are not suppressed"
        );
        m.hold_sketches();
        m.find_bases();
        for place in 0..m.places.len() {
            m.read_mates(place);
        }
        m.repeat_patterns();
        m.ground();
        m.tie_rigid();
        m.read_relations();
        Ok(m)
    }

    fn walk(
        &mut self,
        asm: usize,
        path: Vec<&'a str>,
        names: &mut Vec<String>,
        frame: Frame,
        found: &BTreeMap<Key<'a>, usize>,
        occurrences: &BTreeMap<Vec<&'a str>, &'a Occurrence>,
    ) -> Result<()> {
        ensure!(
            path.len() < DEPTH,
            "E_ONSHAPE_SIZE subassemblies are nested more than {DEPTH} deep"
        );
        let index = self.places.len();
        let first = self.components.len();
        self.places.push(Place {
            asm,
            path: path.clone(),
            label: names.join(" / "),
            frame,
            parts: first..first,
            base: None,
        });
        for instance in self.asms[asm].instances.iter() {
            if instance.suppressed {
                continue;
            }
            let mut at = path.clone();
            at.push(&instance.id);
            // An instance of something deleted has no type and no occurrence.
            let Some(occurrence) = occurrences.get(&at) else {
                self.dropped.parts += 1;
                continue;
            };
            let Some(frame) = Frame::matrix(&occurrence.transform) else {
                bail!(
                    "E_ONSHAPE_REPLY the position of {} is not a plain turn and shift, so it cannot be placed",
                    instance.name
                )
            };
            names.push(instance.name.clone());
            match instance.r#type.as_str() {
                "Part" => {
                    ensure!(
                        self.components.len() < PARTS,
                        "E_ONSHAPE_SIZE the assembly has more than {PARTS} parts. Import a smaller assembly, such as one mechanism"
                    );
                    self.nodes
                        .insert(at, (Node::Part(self.components.len()), frame));
                    self.components.push(Component {
                        path: names.clone(),
                        name: part_name(&instance.name).into(),
                        part_number: instance.part_number.clone().filter(|n| !n.is_empty()),
                        material: None,
                        mass: None,
                        com: None,
                        inertia: None,
                        placement: frame.placement(),
                        fixed: false,
                    });
                    self.instances.push(instance);
                    self.frames.push(frame);
                }
                "Assembly" => match found.get(&instance.key()) {
                    Some(&sub) => {
                        self.nodes
                            .insert(at.clone(), (Node::Asm(self.places.len()), frame));
                        self.walk(sub, at, names, frame, found, occurrences)?;
                    }
                    None => self.dropped.parts += 1,
                },
                "Feature" => {
                    let held = occurrence.fixed.then_some(index);
                    self.nodes.insert(at, (Node::Sketch(held), frame));
                }
                _ => self.dropped.parts += 1,
            }
            names.pop();
        }
        self.places[index].parts = first..self.components.len();
        Ok(())
    }

    fn full<'b>(&self, place: usize, rest: &'b [String]) -> Vec<&'b str>
    where
        'a: 'b,
    {
        let mut path: Vec<&'b str> = self.places[place].path.clone();
        path.extend(rest.iter().map(String::as_str));
        path
    }
    /// The component that stands for a path, and the frame its coordinates are in.
    fn end(&self, path: &[&str]) -> (Side, Option<Frame>) {
        if path.is_empty() {
            return (Side::Ground, Some(self.places[0].frame));
        }
        match self.nodes.get(path) {
            Some(&(Node::Part(i), f)) => (Side::Part(i), Some(f)),
            Some(&(Node::Asm(i), f)) => (self.stand_in(i).map_or(Side::Lost, Side::Part), Some(f)),
            Some(&(Node::Sketch(held), f)) => {
                (held.map_or(Side::Lost, |p| self.anchor(p)), Some(f))
            }
            None => (Side::Lost, None),
        }
    }
    fn stand_in(&self, place: usize) -> Option<usize> {
        let p = &self.places[place];
        p.base
            .or_else(|| (!p.parts.is_empty()).then_some(p.parts.start))
    }

    /// What an assembly's own origin moves with: the ground for the root, otherwise whatever is
    /// fastened to it.
    fn anchor(&self, place: usize) -> Side {
        match place {
            0 => Side::Ground,
            _ => self.places[place].base.map_or(Side::Lost, Side::Part),
        }
    }
    /// Whether an end of a mate in `place` is that assembly's origin, or a sketch held to it.
    fn at_origin(&self, place: usize, rest: &[String]) -> bool {
        rest.is_empty()
            || matches!(self.nodes.get(self.full(place, rest).as_slice()),
                Some((Node::Sketch(Some(p)), _)) if *p == place)
    }
    /// A layout sketch fastened to its assembly's origin is held there, as if it were fixed.
    fn hold_sketches(&mut self) {
        for place in 0..self.places.len() {
            let fastened: Vec<MateData> = active(self.asms[self.places[place].asm], "mate")
                .filter_map(|f| MateData::deserialize(&f.feature_data).ok())
                .filter(|d| d.mate_type == "FASTENED" && d.mated_entities.len() == 2)
                .collect();
            // Again after each find, because a sketch can be fastened to another one.
            while let Some(path) = fastened.iter().find_map(|d| {
                let [a, b] = [0, 1].map(|i| &d.mated_entities[i].mated_occurrence);
                [(a, b), (b, a)].into_iter().find_map(|(sketch, to)| {
                    let path = self.full(place, sketch);
                    let node = &self.nodes.get(path.as_slice())?.0;
                    (matches!(node, Node::Sketch(None)) && self.at_origin(place, to))
                        .then_some(path)
                })
            }) {
                for (_, (node, _)) in self.nodes.iter_mut().filter(|(at, _)| **at == path) {
                    *node = Node::Sketch(Some(place));
                }
            }
        }
    }

    /// A part fastened to its subassembly's origin, or fixed in it, stands for that subassembly.
    fn find_bases(&mut self) {
        // Deepest first, so a subassembly fastened to an origin already knows its own base.
        for place in (1..self.places.len()).rev() {
            let own = &self.places[place].path;
            let fixed = self.fixed.iter().find_map(|path| {
                (path.len() == own.len() + 1 && path.starts_with(own)).then_some(())?;
                match self.end(path).0 {
                    Side::Part(i) => Some(i),
                    _ => None,
                }
            });
            if fixed.is_some() {
                self.places[place].base = fixed;
                continue;
            }
            let base = active(self.asms[self.places[place].asm], "mate").find_map(|f| {
                let d = MateData::deserialize(&f.feature_data).ok()?;
                (d.mate_type == "FASTENED").then_some(())?;
                let named: Vec<_> = d
                    .mated_entities
                    .iter()
                    .filter(|e| !self.at_origin(place, &e.mated_occurrence))
                    .collect();
                let [only] = named[..] else { return None };
                match self.end(&self.full(place, &only.mated_occurrence)).0 {
                    Side::Part(i) => Some(i),
                    _ => None,
                }
            });
            self.places[place].base = base;
        }
    }

    fn read_mates(&mut self, place: usize) {
        let asm = self.asms[self.places[place].asm];
        for f in asm.features.iter().filter(|f| !f.suppressed) {
            match f.feature_type.as_str() {
                "mate" if f.status == "ERROR" => self.dropped.broken += 1,
                "mate" => self.read_mate(place, f),
                "mateGroup" if f.status == "ERROR" => self.dropped.broken += 1,
                "mateGroup" => self.read_group(place, f),
                // Relations need every mate first; connectors carry no motion of their own.
                "mateRelation" | "mateConnector" => {}
                // Tangent and width mates among others.
                kind if kind.to_ascii_lowercase().contains("mate") => self.dropped.kinds += 1,
                _ => {}
            }
        }
    }
    fn read_mate(&mut self, place: usize, f: &'a Feature) {
        let Ok(data) = MateData::deserialize(&f.feature_data) else {
            self.dropped.kinds += 1;
            return;
        };
        let Some(kind) = mate_kind(&data.mate_type) else {
            self.dropped.kinds += 1;
            return;
        };
        // A side that is not named is the origin of the assembly the mate is in.
        let mut sides = [self.anchor(place); 2];
        let mut frames = [None; 2];
        if data.mated_entities.is_empty() || data.mated_entities.len() > 2 {
            self.dropped.ends += 1;
            return;
        }
        for (i, entity) in data.mated_entities.iter().enumerate() {
            let (side, frame) = self.entity(place, &entity.mated_occurrence);
            sides[i] = side;
            frames[i] = frame
                .zip(Frame::axes(&entity.mated_cs))
                .map(|(f, cs)| f.then(&cs));
        }
        let Some(world) = frames[0].or(frames[1]) else {
            self.dropped.ends += 1;
            return;
        };
        let relative = frames[1].zip(frames[0]).map(|(b, a)| b.back().then(&a));
        let origin = Origin {
            place,
            feature: f.id.clone(),
            relative,
            copy_of: None,
        };
        self.add(place, &data.name, kind, sides, &world, origin);
    }
    fn entity(&self, place: usize, rest: &[String]) -> (Side, Option<Frame>) {
        let p = &self.places[place];
        if rest.is_empty() && place != 0 {
            return (self.anchor(place), Some(p.frame));
        }
        self.end(&self.full(place, rest))
    }
    fn label(&self, place: usize, name: &str) -> String {
        let label = &self.places[place].label;
        if label.is_empty() {
            name.into()
        } else {
            format!("{label} / {name}")
        }
    }
    /// Records a mate between two sides. Travel is measured as Onshape does: the first side
    /// seen from the second, positive along or about the axis.
    fn add(
        &mut self,
        place: usize,
        name: &str,
        kind: MateKind,
        sides: [Side; 2],
        world: &Frame,
        origin: Origin,
    ) {
        let mut axis = world.z();
        let (a, b) = match sides {
            [Side::Lost, _] | [_, Side::Lost] => {
                self.dropped.ends += 1;
                return;
            }
            [Side::Ground, Side::Ground] => return,
            [Side::Part(a), Side::Part(b)] if a == b => {
                // Both sides on one part: nothing for a fastened mate to add, but a moving one
                // is motion inside something that has no parts of its own here.
                self.dropped.ends += usize::from(moves(kind));
                return;
            }
            [Side::Part(a), Side::Part(b)] => (a, Some(b)),
            [Side::Part(a), Side::Ground] => (a, None),
            [Side::Ground, Side::Part(b)] => {
                // The moving side comes first, so the axis turns round to keep the sign.
                axis = axis.map(|v| -v);
                (b, None)
            }
        };
        self.mates.push(Mate {
            name: self.label(place, name),
            kind,
            a,
            b,
            origin: narrow(world.t),
            axis: narrow(axis),
            limits: None,
        });
        self.origins.push(origin);
    }
    fn fasten(&mut self, place: usize, name: &str, a: usize, b: usize) {
        let frame = self.frames[a];
        self.add(
            place,
            name,
            MateKind::Fastened,
            [Side::Part(a), Side::Part(b)],
            &frame,
            Origin {
                place,
                feature: String::new(),
                relative: None,
                copy_of: None,
            },
        );
    }
    /// Everything in a mate group moves together.
    fn read_group(&mut self, place: usize, f: &Feature) {
        let Ok(data) = GroupData::deserialize(&f.feature_data) else {
            self.dropped.kinds += 1;
            return;
        };
        let mut first = None;
        for member in &data.occurrences {
            let Side::Part(i) = self.entity(place, &member.occurrence).0 else {
                self.dropped.ends += 1;
                continue;
            };
            match first {
                None => first = Some(i),
                Some(a) => self.fasten(place, &data.name, i, a),
            }
        }
    }

    /// Onshape gives a patterned copy no mates; it follows its seed. Each mate of the seed is
    /// repeated for the copy at the copy's position, so four patterned wheels get four axles.
    fn repeat_patterns(&mut self) {
        for place in 0..self.places.len() {
            let asm = self.asms[self.places[place].asm];
            if asm.patterns.is_empty() {
                continue;
            }
            // Read once: a pattern can have hundreds of copies.
            let grouped: BTreeSet<String> = active(asm, "mateGroup")
                .filter_map(|f| GroupData::deserialize(&f.feature_data).ok())
                .flat_map(|d| d.occurrences)
                .filter_map(|m| m.occurrence.into_iter().next())
                .collect();
            let mated: Vec<(&Feature, MateData)> = active(asm, "mate")
                .filter_map(|f| Some((f, MateData::deserialize(&f.feature_data).ok()?)))
                .collect();
            for pattern in asm.patterns.iter().filter(|p| !p.suppressed) {
                for (seed, copies) in &pattern.seed_to_pattern_instances {
                    // A copy of a copy: its seed has no mates of its own to repeat.
                    let mut others = asm.patterns.iter().filter(|p| !p.suppressed);
                    if others.any(|p| {
                        p.seed_to_pattern_instances
                            .values()
                            .flatten()
                            .any(|c| c == seed)
                    }) {
                        self.dropped.copies += copies.len();
                    }
                    for (n, copy) in copies.iter().enumerate() {
                        self.repeat(place, &grouped, &mated, pattern, (seed, copy, n));
                    }
                }
            }
        }
    }
    fn repeat(
        &mut self,
        place: usize,
        grouped: &BTreeSet<String>,
        mated: &[(&'a Feature, MateData)],
        pattern: &'a Pattern,
        (seed, copy, n): (&'a String, &'a String, usize),
    ) {
        let at = |m: &Self, id: &'a String| {
            let path = m.full(place, std::slice::from_ref(id));
            m.nodes.get(&path).map(|n| n.1)
        };
        let (Some(from), Some(to)) = (at(self, seed), at(self, copy)) else {
            return;
        };
        // Grouped or fixed with the seed: the copy holds still against it.
        if grouped.contains(seed)
            || self
                .fixed
                .contains(&self.full(place, std::slice::from_ref(seed)))
        {
            let end = |id: &String| self.entity(place, std::slice::from_ref(id)).0;
            if let (Side::Part(a), Side::Part(b)) = (end(copy), end(seed)) {
                self.fasten(place, "pattern", a, b);
            }
        }
        let shift = to.then(&from.back());
        let own = |d: &MateData| {
            let mut ends = d.mated_entities.iter();
            ends.any(|e| e.mated_occurrence.first() == Some(copy))
        };
        if mated.iter().any(|(_, d)| own(d)) {
            return;
        }
        for (f, data) in mated {
            let ends: Vec<_> = data
                .mated_entities
                .iter()
                .map(|e| &e.mated_occurrence)
                .collect();
            // The lowest patterned end leads, so a mate between two seeds is repeated once.
            let lead = ends
                .iter()
                .filter_map(|p| p.first())
                .find(|p| pattern.seed_to_pattern_instances.contains_key(*p));
            if lead != Some(seed) {
                continue;
            }
            let Some(source) = self
                .origins
                .iter()
                .position(|o| o.place == place && o.feature == f.id && o.copy_of.is_none())
            else {
                continue;
            };
            let mut sides = [self.anchor(place); 2];
            for (i, end) in ends.iter().enumerate().take(2) {
                let mut path = (*end).clone();
                if let Some(id) = path.first_mut() {
                    let copies = pattern.seed_to_pattern_instances.get(id.as_str());
                    if let Some(other) = copies.and_then(|c| c.get(n)) {
                        *id = other.clone();
                    }
                }
                sides[i] = self.entity(place, &path).0;
            }
            let mate = self.mates[source].clone();
            let (a, b) = match sides {
                [Side::Part(a), Side::Part(b)] if a != b => (a, Some(b)),
                [Side::Part(a), Side::Ground] | [Side::Ground, Side::Part(a)] => (a, None),
                _ => {
                    self.dropped.ends += 1;
                    continue;
                }
            };
            self.mates.push(Mate {
                name: format!("{} (copy {})", mate.name, n + 1),
                kind: mate.kind,
                a,
                b,
                origin: narrow(shift.point(mate.origin.map(f64::from))),
                axis: narrow(shift.turn(mate.axis.map(f64::from))),
                limits: None,
            });
            self.origins.push(Origin {
                place,
                feature: f.id.clone(),
                relative: None,
                copy_of: Some(source),
            });
        }
    }

    /// A fixed subassembly grounds the part that stands for it, or all of it when it is rigid.
    /// Only the root's own instances can be fixed to the ground: one fixed inside a subassembly
    /// is held to that subassembly, which itself may move.
    fn ground(&mut self) {
        let inner: Vec<_> = self.fixed.iter().filter(|p| p.len() > 1).cloned().collect();
        for path in inner {
            let Some(&(Node::Asm(p), _)) = self.nodes.get(&path[..path.len() - 1]) else {
                continue;
            };
            if let (Side::Part(i), Side::Part(base)) = (self.end(&path).0, self.anchor(p)) {
                self.fasten(p, "fixed in subassembly", i, base);
            }
        }
        for path in self.fixed.iter().filter(|p| p.len() == 1) {
            let parts = match self.nodes.get(path) {
                Some(&(Node::Part(i), _)) => i..i + 1,
                Some(&(Node::Asm(p), _)) if self.asms[self.places[p].asm].is_rigid => {
                    self.places[p].parts.clone()
                }
                Some(&(Node::Asm(p), _)) => self.stand_in(p).map_or(0..0, |i| i..i + 1),
                _ => 0..0,
            };
            for i in parts {
                self.components[i].fixed = true;
            }
        }
    }

    /// A rigid subassembly moves as one. Parts of it that no mate inside it connects to the part
    /// that stands for it are fastened to that part, one for each set that is connected among
    /// itself; mates inside it stay, so a roller can still be driven.
    fn tie_rigid(&mut self) {
        let (mut covered, mut kept) = (0, 0);
        for p in 1..self.places.len() {
            let parts = self.places[p].parts.clone();
            if !self.asms[self.places[p].asm].is_rigid || parts.len() < 2 || parts.start < covered {
                continue;
            }
            covered = parts.end;
            // Which set of connected parts each one is in, by the lowest part of the set.
            let mut set: Vec<usize> = parts.clone().collect();
            let join = |set: &mut Vec<usize>, a: usize, b: usize| {
                let (a, b) = (set[a - parts.start], set[b - parts.start]);
                let (low, high) = (a.min(b), a.max(b));
                set.iter_mut()
                    .filter(|s| **s == high)
                    .for_each(|s| *s = low);
            };
            for (mate, origin) in self.mates.iter().zip(&self.origins) {
                if self.places[origin.place]
                    .path
                    .starts_with(&self.places[p].path)
                {
                    kept += usize::from(moves(mate.kind));
                    if let Some(b) = mate.b {
                        join(&mut set, mate.a, b);
                    }
                }
            }
            let Some(base) = self.stand_in(p) else {
                continue;
            };
            for i in parts.clone() {
                if set[i - parts.start] != set[base - parts.start] {
                    self.fasten(p, "rigid subassembly", i, base);
                    join(&mut set, i, base);
                }
            }
        }
        if kept > 0 {
            self.notes.push(format!(
                "{} inside a rigid subassembly. Onshape holds such a subassembly still; here the mates stay available as joints.",
                plural(kept, "moving mate is", "moving mates are")
            ));
        }
    }

    fn read_relations(&mut self) {
        for place in 0..self.places.len() {
            for f in active(self.asms[self.places[place].asm], "mateRelation") {
                match self.relation(place, f) {
                    Some(r) => self.relations.push(r),
                    None => self.dropped.relations += 1,
                }
            }
        }
    }
    fn relation(&self, place: usize, f: &'a Feature) -> Option<Relation> {
        let data = RelationData::deserialize(&f.feature_data).ok()?;
        let mates: Vec<usize> = data
            .mates
            .iter()
            .filter_map(|m| {
                let path = self.full(place, &m.occurrence);
                self.origins.iter().position(|o| {
                    o.copy_of.is_none()
                        && o.feature == m.feature_id
                        && self.places[o.place].path == path
                })
            })
            .collect();
        (mates.len() == data.mates.len()).then_some(())?;
        // Distance per revolution, as metres per radian.
        let per_turn = data.relation_length.map(|l| l / TAU);
        let turns = |i: usize| turning(self.mates[i].kind) == Some(true);
        let (kind, a, b, ratio) = match (data.relation_type.as_str(), &mates[..]) {
            ("GEAR", &[a, b]) => (RelationKind::Gear, a, b, data.relation_ratio?),
            ("LINEAR", &[a, b]) => (RelationKind::Linear, a, b, data.relation_ratio?),
            ("RACK_AND_PINION", &[a, b]) if turns(a) => (RelationKind::RackPinion, a, b, per_turn?),
            ("RACK_AND_PINION", &[a, b]) if turns(b) => (RelationKind::RackPinion, b, a, per_turn?),
            // One cylindrical mate turns and slides: it is related to itself.
            ("SCREW", &[a]) => (RelationKind::Screw, a, a, per_turn?),
            ("SCREW", &[a, b]) if turns(a) => (RelationKind::Screw, a, b, per_turn?),
            ("SCREW", &[a, b]) if turns(b) => (RelationKind::Screw, b, a, per_turn?),
            _ => return None,
        };
        (ratio.is_finite() && ratio != 0.).then_some(())?;
        Some(Relation {
            name: self.label(place, &data.name),
            kind,
            a,
            b,
            // Two meshed gears turn opposite ways, and Onshape's unticked "Reverse" means that.
            ratio: (if data.reverse_direction {
                ratio
            } else {
                -ratio
            }) as f32,
        })
    }

    /// Assemblies with a mate that can have limits, the root (0) first, then by first use.
    pub fn limit_sources(&self) -> Vec<(usize, &'a Asm)> {
        let mut out: Vec<(usize, &Asm)> = vec![];
        for (mate, origin) in self.mates.iter().zip(&self.origins) {
            let i = self.places[origin.place].asm;
            if turning(mate.kind).is_some() && !out.iter().any(|(j, _)| *j == i) {
                out.push((i, self.asms[i]));
            }
        }
        out.sort_by_key(|(i, _)| *i != 0);
        out
    }
    /// Reads the raw limits of every mate that comes from assembly `asm`, still measured from the
    /// mate's own zero. `zero` moves them. Returns how many it found.
    pub fn read_limits(&mut self, asm: usize, list: &FeatureList) -> usize {
        let mut count = 0;
        let by_id: BTreeMap<&str, &FeatureDetail> = list
            .features
            .iter()
            .map(|f| (f.feature_id.as_str(), f))
            .collect();
        for i in 0..self.mates.len() {
            let origin = &self.origins[i];
            let (Some(turn), Some(detail)) = (
                turning(self.mates[i].kind),
                by_id.get(origin.feature.as_str()),
            ) else {
                continue;
            };
            if self.places[origin.place].asm != asm {
                continue;
            }
            match limits(detail, turn) {
                Ok(Some(l)) => {
                    self.mates[i].limits = Some(l.map(|v| v as f32));
                    count += 1;
                }
                Ok(None) => {}
                // Counted once per feature, not once per occurrence of its subassembly.
                Err(()) if origin.copy_of.is_none() => self.dropped.limits += 1,
                Err(()) => {}
            }
        }
        count
    }
    /// Onshape measures limits from where the two connectors coincide. Everything here measures
    /// from the pose the robot was drawn in, so the drawn value comes off both ends.
    pub fn zero(&mut self, values: &MateValues) {
        let known: BTreeMap<(Vec<&str>, &str), &MateValue> = values
            .mate_values
            .iter()
            .map(|v| {
                let path = v.owner_occurrence_path.iter().map(String::as_str).collect();
                ((path, v.feature_id.as_str()), v)
            })
            .collect();
        for i in 0..self.mates.len() {
            let Some([lo, hi]) = self.mates[i].limits else {
                continue;
            };
            let turn = turning(self.mates[i].kind) == Some(true);
            let origin = &self.origins[i];
            let source = origin.copy_of.map_or(origin, |s| &self.origins[s]);
            let sent = known
                .get(&(
                    self.places[source.place].path.clone(),
                    source.feature.as_str(),
                ))
                .and_then(|v| if turn { v.rotation_z } else { v.translation_z });
            let drawn = sent.or_else(|| {
                // The same number from the two connectors, when they face the same way.
                let f = source.relative.filter(|f| f.r[2][2] > 0.999)?;
                Some(if turn {
                    f.r[1][0].atan2(f.r[0][0])
                } else {
                    f.t[2]
                })
            });
            let (lo, hi) = (f64::from(lo), f64::from(hi));
            let slack = 1e-3;
            let inside = |v: &f64| *v >= lo - slack && *v <= hi + slack;
            let drawn = drawn.and_then(|v| {
                // An angle may be told a whole turn away from the range it lies in.
                let turns: &[f64] = if turn { &[0., TAU, -TAU] } else { &[0.] };
                turns.iter().map(|t| v + t).find(inside)
            });
            self.mates[i].limits =
                drawn.map(|v| [(lo - v).min(0.) as f32, (hi - v).max(0.) as f32]);
            self.dropped.limits += usize::from(drawn.is_none());
        }
    }

    /// Part Studios to ask for masses, those holding the most parts first. Fasteners and other
    /// standard content are left out: each size would cost a call for a few grams.
    pub fn studios(&self) -> Vec<(Studio, Vec<usize>)> {
        let mut out: BTreeMap<Studio, Vec<usize>> = BTreeMap::new();
        for (i, p) in self.instances.iter().enumerate() {
            if !p.is_standard_content && !p.part_id.is_empty() {
                out.entry(Studio {
                    document: p.document_id.clone(),
                    version: p.document_version.clone().filter(|v| !v.is_empty()),
                    microversion: p.document_microversion.clone(),
                    element: p.element_id.clone(),
                    configuration: p.configuration.clone(),
                })
                .or_default()
                .push(i);
            }
        }
        let mut out: Vec<_> = out.into_iter().collect();
        out.sort_by_key(|(_, parts)| std::cmp::Reverse(parts.len()));
        out
    }
    /// Fills in mass, centre and inertia for `parts` from their Part Studio's answer.
    pub fn weigh(&mut self, parts: &[usize], masses: &Masses) {
        for &i in parts {
            let Some(m) = masses.bodies.get(&self.instances[i].part_id) else {
                continue;
            };
            // Nominal value first, then the least and greatest the tolerances allow.
            let Some(&mass) = m.mass.first() else {
                continue;
            };
            if m.has_mass == Some(false) || !mass.is_finite() || mass <= 0. {
                continue;
            }
            let (c, frame) = (&mut self.components[i], &self.frames[i]);
            c.mass = Some(mass as f32);
            let Some(Ok(com)) = m.centroid.get(..3).map(D3::try_from) else {
                continue;
            };
            if !com.iter().all(|v| v.is_finite()) {
                continue;
            }
            c.com = Some(narrow(frame.point(com)));
            // A full 3x3 tensor about the centre of mass on the part's axes.
            let Some(t) = m
                .inertia
                .get(..9)
                .filter(|t| t.iter().all(|v| v.is_finite()))
            else {
                continue;
            };
            let part = [[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]];
            // R I Rᵀ, entry by entry.
            let at = |a: usize, b: usize| -> f32 {
                dot(frame.r[a], part.map(|row| dot(row, frame.r[b]))) as f32
            };
            c.inertia = Some([at(0, 0), at(1, 1), at(2, 2), at(0, 1), at(0, 2), at(1, 2)]);
        }
    }
    /// Materials and part numbers from the bill of materials.
    pub fn describe(&mut self, bom: &Bom) {
        let column = |name: &str| {
            bom.headers
                .iter()
                .find(|h| h.property_name.eq_ignore_ascii_case(name))
                .map(|h| h.id.as_str())
        };
        let (material, number) = (column("material"), column("partNumber"));
        type Part<'b> = (&'b str, &'b str, &'b str);
        let mut exact: BTreeMap<(Part, &str), &Row> = BTreeMap::new();
        // For a part whose configuration is written differently in the table: used only when
        // every configuration of it says the same.
        let mut any: BTreeMap<Part, Option<&Row>> = BTreeMap::new();
        let cells = |r: &'_ Row| [material, number].map(|id| text(r.header_id_to_value.get(id?)?));
        for row in &bom.rows {
            let s = &row.item_source;
            let part = (&*s.document_id, &*s.element_id, &*s.part_id);
            if !s.part_id.is_empty() {
                exact.entry((part, &s.configuration)).or_insert(row);
                let first = any.entry(part).or_insert(Some(row));
                *first = first.filter(|r| cells(r) == cells(row));
            }
        }
        for (c, p) in self.components.iter_mut().zip(&self.instances) {
            let part = (&*p.document_id, &*p.element_id, &*p.part_id);
            let row = exact.get(&(part, &p.configuration)).copied();
            let Some(row) = row.or_else(|| *any.get(&part)?) else {
                continue;
            };
            let [material, number] = cells(row);
            c.material = material;
            c.part_number = c.part_number.take().or(number);
        }
    }

    /// Plain sentences on what did not come across.
    pub fn finish(mut self) -> (Vec<Component>, Vec<Mate>, Vec<Relation>, Vec<String>) {
        let d = &self.dropped;
        for (n, one, many, why) in [
            (d.parts, "instance was", "instances were", "left out because Onshape could not resolve them"),
            (d.broken, "mate was", "mates were", "left out because Onshape shows them with an error"),
            (d.kinds, "mate was", "mates were", "left out: tangent, width and similar kinds have no match here"),
            (d.ends, "mate was", "mates were", "left out because one side is not a part in this assembly"),
            (d.copies, "pattern copy was", "pattern copies were", "left without mates because what it copies is itself a copy. Give it its own mates in Onshape"),
            (d.relations, "relation was", "relations were", "left out: the mates named in it did not all come across, or its kind is unknown"),
            (d.limits, "mate has limits", "mates have limits", "that could not be read (a variable, one side only, or drawn outside them). Set them by hand"),
        ] {
            if n > 0 {
                self.notes.push(format!("{} {why}.", plural(n, one, many)));
            }
        }
        (self.components, self.mates, self.relations, self.notes)
    }
}

/// A cell of the bill of materials: text, or an object with a name to show.
fn text(v: &Value) -> Option<String> {
    let s = v
        .as_str()
        .or_else(|| v.get("displayName")?.as_str())?
        .trim();
    (!s.is_empty()).then(|| s.to_owned())
}
/// Low and high ends of a mate's travel. Ok(None) without limits, Err when they cannot be read.
fn limits(f: &FeatureDetail, turn: bool) -> Result<Option<[f64; 2]>, ()> {
    let find = |id: &str| f.parameters.iter().find(|p| p.parameter_id == id);
    match find("limitsEnabled") {
        None => return Ok(None),
        Some(p) => match p.value.as_bool() {
            Some(false) => return Ok(None),
            Some(true) => {}
            // Switched by a configuration.
            None => return Err(()),
        },
    }
    let ids = if turn {
        ["limitAxialZMin", "limitAxialZMax"]
    } else {
        ["limitZMin", "limitZMax"]
    };
    let ends = ids.map(|id| find(id).filter(|p| !p.is_null));
    // Limits may be on for another direction of this mate only.
    if ends.iter().all(Option::is_none) {
        return Ok(None);
    }
    let read = |p: Option<&Parameter>| quantity(p?.expression.as_deref()?, turn);
    match [read(ends[0]), read(ends[1])] {
        [Some(lo), Some(hi)] if lo <= hi => Ok(Some([lo, hi])),
        _ => Err(()),
    }
}
