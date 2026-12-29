//! Robot CAD folders made in code from boxes and drums, for tests that need one on disk. None is
//! a real robot. Robot axes are used as they are: X forward, Y left, Z up, floor at 0.
#![allow(dead_code)]
use frc_sim::{cad::*, model::V};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const Y: V = [0., 1., 0.];

pub struct Cad {
    pub name: String,
    pub parts: Vec<Part>,
    pub mates: Vec<Mate>,
    pub relations: Vec<Relation>,
    positions: Vec<f32>,
    indices: Vec<u32>,
}
impl Cad {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            parts: vec![],
            mates: vec![],
            relations: vec![],
            positions: vec![],
            indices: vec![],
        }
    }
    fn part(&mut self, path: &str, points: &[V], faces: &[[u32; 3]], mass: f32) -> usize {
        let base = (self.positions.len() / 3) as u32;
        let first = (self.indices.len() / 3) as u64;
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in points {
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
            }
            self.positions.extend(p);
        }
        self.indices
            .extend(faces.iter().flatten().map(|i| i + base));
        let d: V = std::array::from_fn(|k| hi[k] - lo[k]);
        let own = |a: f32, b: f32| (a * a + b * b) * mass / 12.;
        let path: Vec<String> = path.split('/').map(String::from).collect();
        let id = self.parts.len();
        self.parts.push(Part {
            id: id as u32,
            name: path.last().unwrap().clone(),
            path,
            part_number: None,
            material: None,
            component: Some(id),
            r#box: [lo, hi],
            first,
            count: faces.len() as u64,
            color: None,
            volume: d.iter().product(),
            mass,
            mass_from: MassFrom::Cad,
            com: std::array::from_fn(|k| (lo[k] + hi[k]) / 2.),
            inertia: [
                own(d[1], d[2]),
                own(d[0], d[2]),
                own(d[0], d[1]),
                0.,
                0.,
                0.,
            ],
            catalog: None,
        });
        id
    }
    pub fn brick(&mut self, path: &str, at: V, size: V, mass: f32) -> usize {
        self.beam(path, at, size, 0., mass)
    }
    /// A box whose top is moved along X by `lean` times its height.
    pub fn beam(&mut self, path: &str, at: V, size: V, lean: f32, mass: f32) -> usize {
        let points: Vec<V> = (0..8)
            .map(|k| {
                let s = |bit: usize, v: f32| if k & bit == 0 { -v / 2. } else { v / 2. };
                let z = s(4, size[2]);
                [
                    at[0] + s(1, size[0]) + lean * z,
                    at[1] + s(2, size[1]),
                    at[2] + z,
                ]
            })
            .collect();
        let faces = [
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ];
        self.part(path, &points, &faces, mass)
    }
    /// A drum along Y.
    pub fn drum(&mut self, path: &str, at: V, radius: f32, width: f32, mass: f32) -> usize {
        self.run(path, [at, at], radius, width, mass)
    }
    /// The space inside a belt round two pulleys, or a drum when both are in one place.
    pub fn run(&mut self, path: &str, ends: [V; 2], radius: f32, width: f32, mass: f32) -> usize {
        let n = 48u32;
        let [a, b] = ends;
        let lean = (b[2] - a[2]).atan2(b[0] - a[0]);
        let mut points = vec![];
        for y in [-width / 2., width / 2.] {
            for k in 0..n {
                let angle = k as f32 / n as f32 * std::f32::consts::TAU;
                let at = if (n / 4..3 * n / 4).contains(&k) {
                    a
                } else {
                    b
                };
                let (sin, cos) = (angle + lean).sin_cos();
                points.push([at[0] + radius * cos, at[1] + y, at[2] + radius * sin]);
            }
        }
        let mut faces = vec![];
        for k in 0..n {
            let j = (k + 1) % n;
            faces.extend([[k, j, n + k], [j, n + j, n + k]]);
            if k > 0 && j > 0 {
                faces.extend([[0, k, j], [n, n + j, n + k]]);
            }
        }
        self.part(path, &points, &faces, mass)
    }
    pub fn mate(
        &mut self,
        name: &str,
        kind: MateKind,
        a: usize,
        b: usize,
        at: V,
        axis: V,
    ) -> usize {
        self.mates.push(Mate {
            name: name.into(),
            kind,
            a,
            b: Some(b),
            origin: at,
            axis,
            limits: None,
        });
        self.mates.len() - 1
    }
    pub fn fasten(&mut self, a: usize, b: usize) {
        self.mate("Fastened", MateKind::Fastened, a, b, [0.; 3], [0., 0., 1.]);
    }
    /// The same robot drawn somewhere else: turned about Z by `yaw` and then moved by `by`.
    /// Every part keeps its shape, so its volume and mass, and gets the box of where it is now.
    pub fn turned(mut self, yaw: f32, by: V) -> Self {
        let (sin, cos) = yaw.sin_cos();
        let spin = |v: V| -> V { [cos * v[0] - sin * v[1], sin * v[0] + cos * v[1], v[2]] };
        let place = |v: V| -> V { std::array::from_fn(|k| spin(v)[k] + by[k]) };
        for p in self.positions.chunks_mut(3) {
            p.copy_from_slice(&place([p[0], p[1], p[2]]));
        }
        for part in &mut self.parts {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            let corners =
                &self.indices[part.first as usize * 3..(part.first + part.count) as usize * 3];
            for i in corners {
                for k in 0..3 {
                    let x = self.positions[*i as usize * 3 + k];
                    (lo[k], hi[k]) = (lo[k].min(x), hi[k].max(x));
                }
            }
            (part.r#box, part.com) = ([lo, hi], place(part.com));
        }
        for m in &mut self.mates {
            (m.origin, m.axis) = (place(m.origin), spin(m.axis));
        }
        self
    }
    /// Writes the folder the importer would, under its own id.
    pub fn write(self, parent: &Path) -> (PathBuf, Assembly) {
        let le = |v: &[f32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let positions = le(&self.positions);
        let indices: Vec<u8> = self.indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        let hash = frc_sim::package::hash;
        let bounds = self
            .parts
            .iter()
            .fold([[f32::MAX; 3], [f32::MIN; 3]], |[lo, hi], p| {
                [
                    std::array::from_fn(|k| lo[k].min(p.r#box[0][k])),
                    std::array::from_fn(|k| hi[k].max(p.r#box[1][k])),
                ]
            });
        let a = Assembly {
            version: 1,
            id: hash(&[&positions[..], self.name.as_bytes()].concat())[..16].into(),
            source: Source {
                kind: SourceKind::Onshape,
                name: self.name,
                document: None,
                exporter: None,
            },
            triangles: (self.indices.len() / 3) as u64,
            parts: self.parts,
            mates: self.mates,
            relations: self.relations,
            bounds,
            notes: vec![],
        };
        let dir = parent.join(&a.id);
        std::fs::create_dir_all(&dir).unwrap();
        let text = serde_json::to_vec(&a).unwrap();
        let manifest = json!({"version": 1, "source": hash(b"test"), "converter": hash(b"test"),
            "files": [hash(&text), hash(&positions), hash(&indices)]});
        for (name, bytes) in [
            ("assembly.json", text),
            ("positions.bin", positions),
            ("indices.bin", indices),
            ("manifest.json", serde_json::to_vec(&manifest).unwrap()),
        ] {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        (dir, a)
    }
}

/// A tank-drive robot, 0.86 by 0.82 m with its bumpers, and an intake that reaches over the
/// front one: two side plates 0.5 m apart, a front roller, an upper roller, a shelf and its motor.
pub fn robot(name: &str) -> Cad {
    robot_at(name, [0.48, 0., 0.335])
}
/// `robot` with its upper intake roller somewhere else: a later revision of the same drawing.
pub fn robot_at(name: &str, upper: V) -> Cad {
    let mut c = Cad::new(name);
    let frame = c.brick(
        "Bot/Frame/Rail left",
        [0., 0.3175, 0.075],
        [0.7, 0.025, 0.05],
        2.,
    );
    for (name, at, size) in [
        ("Frame/Rail right", [0., -0.3175, 0.075], [0.7, 0.025, 0.05]),
        ("Frame/Rail front", [0.3375, 0., 0.075], [0.025, 0.61, 0.05]),
        ("Frame/Rail back", [-0.3375, 0., 0.075], [0.025, 0.61, 0.05]),
        ("Bumpers/Bumper left", [0., 0.37, 0.1], [0.86, 0.08, 0.13]),
        ("Bumpers/Bumper right", [0., -0.37, 0.1], [0.86, 0.08, 0.13]),
        ("Bumpers/Bumper front", [0.39, 0., 0.1], [0.08, 0.66, 0.13]),
        ("Bumpers/Bumper back", [-0.39, 0., 0.1], [0.08, 0.66, 0.13]),
        ("Battery", [-0.1, 0., 0.12], [0.18, 0.08, 0.17]),
        ("Tower", [-0.2, 0., 0.4], [0.05, 0.6, 0.6]),
    ] {
        let i = c.brick(&format!("Bot/{name}"), at, size, 3.);
        c.fasten(i, frame);
    }
    for x in [-0.25, 0.25] {
        for y in [-0.27, 0.27] {
            let at = [x, y, 0.0508];
            let w = c.drum("Bot/Drive/Wheel", at, 0.0508, 0.03, 0.2);
            c.mate("Revolute 1", MateKind::Revolute, w, frame, at, Y);
        }
    }
    for y in [-0.253, 0.253] {
        let i = c.brick(
            "Bot/Intake/Side plate",
            [0.45, y, 0.27],
            [0.4, 0.006, 0.36],
            0.5,
        );
        c.fasten(i, frame);
    }
    let shelf = c.brick(
        "Bot/Intake/Shelf",
        [0.28, 0., 0.162],
        [0.14, 0.49, 0.006],
        0.4,
    );
    c.fasten(shelf, frame);
    let front = [0.6, 0., 0.168];
    let motor = c.brick(
        "Bot/Intake/Motor",
        [0.6, 0.3, 0.25],
        [0.06, 0.09, 0.06],
        0.4,
    );
    c.parts[motor].catalog = Some("neo".into());
    c.fasten(motor, frame);
    let pinion = c.drum("Bot/Intake/Pinion", [0.6, 0.262, 0.25], 0.01, 0.01, 0.05);
    let shaft = c.mate(
        "Shaft",
        MateKind::Revolute,
        pinion,
        motor,
        [0.6, 0.3, 0.25],
        Y,
    );
    for (name, at) in [("Front roller", front), ("Upper roller", upper)] {
        let r = c.drum(&format!("Bot/Intake/{name}"), at, 0.03, 0.48, 0.3);
        let m = c.mate(name, MateKind::Revolute, r, frame, at, Y);
        c.relations.push(Relation {
            name: "Belt".into(),
            kind: RelationKind::Belt,
            a: m,
            b: shaft,
            ratio: 3.,
        });
    }
    c
}
