//! CAD to robot: links, derivation, and how the engine runs the result. Every assembly here is
//! built in code from boxes and drums, so the right answers are known. None is a real robot.
use frc_sim::{
    cad::{self, derive, links, *},
    model::*,
    sim::*,
};
use std::path::Path;

/// Builds an assembly in robot axes (X forward, Y left, Z up, floor at 0, middle at x = y = 0)
/// and writes it out in the axes of a CAD system.
struct Cad {
    parts: Vec<Part>,
    mates: Vec<Mate>,
    relations: Vec<Relation>,
    positions: Vec<f32>,
    indices: Vec<u32>,
    kind: SourceKind,
    /// Robot axes to assembly axes.
    to: fn(V) -> V,
}
fn same(v: V) -> V {
    v
}
/// Up is Y and forward is X, with an offset origin.
fn y_up([x, y, z]: V) -> V {
    [x + 3., z - 1., -y + 0.5]
}
impl Cad {
    fn new(kind: SourceKind, to: fn(V) -> V) -> Self {
        Self {
            parts: vec![],
            mates: vec![],
            relations: vec![],
            positions: vec![],
            indices: vec![],
            kind,
            to,
        }
    }
    fn dir(&self, v: V) -> V {
        let (o, p) = ((self.to)([0.; 3]), (self.to)(v));
        std::array::from_fn(|k| p[k] - o[k])
    }
    fn part(&mut self, path: &str, points: &[V], faces: &[[u32; 3]], mass: f32) -> usize {
        let base = (self.positions.len() / 3) as u32;
        let first = (self.indices.len() / 3) as u64;
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let (mut a, mut b) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in points {
            let q = (self.to)(*p);
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(q[k]), hi[k].max(q[k]));
                (a[k], b[k]) = (a[k].min(p[k]), b[k].max(p[k]));
            }
            self.positions.extend(q);
        }
        self.indices
            .extend(faces.iter().flatten().map(|i| i + base));
        let d: V = std::array::from_fn(|k| b[k] - a[k]);
        // A solid box about its centre. The turns used here only swap axes.
        let own = [
            d[1] * d[1] + d[2] * d[2],
            d[0] * d[0] + d[2] * d[2],
            d[0] * d[0] + d[1] * d[1],
        ]
        .map(|v| v * mass / 12.);
        let mut turned = [0.; 3];
        for (k, i) in own.into_iter().enumerate() {
            let mut unit = [0.; 3];
            unit[k] = 1.;
            let at = self.dir(unit).iter().position(|x| x.abs() > 0.5).unwrap();
            turned[at] = i;
        }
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
            com: (self.to)(std::array::from_fn(|k| (a[k] + b[k]) / 2.)),
            inertia: [turned[0], turned[1], turned[2], 0., 0., 0.],
            catalog: None,
        });
        id
    }
    fn brick(&mut self, path: &str, at: V, size: V, mass: f32) -> usize {
        self.beam(path, at, size, 0., mass)
    }
    /// A box leaning about Y, sheared so its ends stay level.
    fn beam(&mut self, path: &str, at: V, size: V, lean: f32, mass: f32) -> usize {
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
    fn drum(&mut self, path: &str, at: V, radius: f32, width: f32, mass: f32) -> usize {
        let n = 24u32;
        let mut points = vec![];
        for y in [-width / 2., width / 2.] {
            for k in 0..n {
                let (sin, cos) = (k as f32 / n as f32 * std::f32::consts::TAU).sin_cos();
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
    fn mate(&mut self, name: &str, kind: MateKind, a: usize, b: usize, at: V, axis: V) -> usize {
        self.mates.push(Mate {
            name: name.into(),
            kind,
            a,
            b: Some(b),
            origin: (self.to)(at),
            axis: self.dir(axis),
            limits: None,
        });
        self.mates.len() - 1
    }
    fn fasten(&mut self, a: usize, b: usize) {
        self.mate("Fastened", MateKind::Fastened, a, b, [0.; 3], [0., 0., 1.]);
    }
    fn write(self, dir: &Path) -> Assembly {
        let bytes: Vec<u8> = self
            .positions
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        std::fs::write(dir.join("positions.bin"), bytes).unwrap();
        let bytes: Vec<u8> = self.indices.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join("indices.bin"), bytes).unwrap();
        let bounds = self
            .parts
            .iter()
            .fold([[f32::MAX; 3], [f32::MIN; 3]], |[lo, hi], p| {
                [
                    std::array::from_fn(|k| lo[k].min(p.r#box[0][k])),
                    std::array::from_fn(|k| hi[k].max(p.r#box[1][k])),
                ]
            });
        Assembly {
            version: 1,
            id: "0123456789abcdef".into(),
            source: cad::Source {
                kind: self.kind,
                name: "Test robot".into(),
                document: None,
                exporter: None,
            },
            triangles: (self.indices.len() / 3) as u64,
            parts: self.parts,
            mates: self.mates,
            relations: self.relations,
            bounds,
            notes: vec![],
        }
    }
}
const Y: V = [0., 1., 0.];
const Z: V = [0., 0., 1.];
/// A tank-drive robot: 0.70 by 0.66 m frame inside 0.86 by 0.82 m bumpers, an open frame of two
/// masts and a beam, an intake deployed 0.25 m past the front, a shooter and an elevator.
fn robot(kind: SourceKind, to: fn(V) -> V) -> Cad {
    let mut c = Cad::new(kind, to);
    let left = c.brick(
        "Bot/Frame/Rail left",
        [0., 0.3175, 0.075],
        [0.7, 0.025, 0.05],
        2.,
    );
    for (name, at, size) in [
        (
            "Bot/Frame/Rail right",
            [0., -0.3175, 0.075],
            [0.7, 0.025, 0.05],
        ),
        (
            "Bot/Frame/Rail front",
            [0.3375, 0., 0.075],
            [0.025, 0.61, 0.05],
        ),
        (
            "Bot/Frame/Rail back",
            [-0.3375, 0., 0.075],
            [0.025, 0.61, 0.05],
        ),
        (
            "Bot/Bumpers/Bumper left",
            [0., 0.37, 0.125],
            [0.86, 0.08, 0.13],
        ),
        (
            "Bot/Bumpers/Bumper right",
            [0., -0.37, 0.125],
            [0.86, 0.08, 0.13],
        ),
        (
            "Bot/Bumpers/Bumper front",
            [0.39, 0., 0.125],
            [0.08, 0.66, 0.13],
        ),
        (
            "Bot/Bumpers/Bumper back",
            [-0.39, 0., 0.125],
            [0.08, 0.66, 0.13],
        ),
        ("Bot/Battery", [-0.1, 0., 0.12], [0.18, 0.08, 0.17]),
        ("Bot/Frame/Belly pan", [0., 0., 0.052], [0.65, 0.61, 0.003]),
    ] {
        let mass = if name.ends_with("Battery") { 6. } else { 2. };
        let i = c.brick(name, at, size, mass);
        c.fasten(i, left);
    }
    for y in [-0.3, 0.3] {
        let i = c.beam(
            "Bot/Tower/Mast",
            [-0.1, y, 0.5],
            [0.05, 0.05, 0.8],
            0.15,
            1.5,
        );
        c.fasten(left, i);
    }
    let beam = c.brick("Bot/Tower/Beam", [-0.04, 0., 0.875], [0.05, 0.65, 0.05], 1.);
    c.fasten(beam, left);
    for x in [-0.25, 0.25] {
        for y in [-0.27, 0.27] {
            let at = [x, y, 0.0508];
            let w = c.drum("Bot/Drive/Wheel", at, 0.0508, 0.03, 0.2);
            c.mate("Revolute 1", MateKind::Revolute, w, left, at, Y);
        }
    }
    let arm = c.brick(
        "Bot/Intake/Intake plate",
        [0.45, 0., 0.25],
        [0.3, 0.55, 0.01],
        2.,
    );
    let pivot = c.mate(
        "Revolute 5",
        MateKind::Revolute,
        arm,
        left,
        [0.3, 0., 0.25],
        Y,
    );
    c.mates[pivot].limits = Some([-1.5, 0.]);
    let at = [0.65, 0., 0.15];
    let roller = c.drum("Bot/Intake/Roller", at, 0.03, 0.55, 0.8);
    c.mate("Revolute 6", MateKind::Revolute, roller, arm, at, Y);
    let at = [0.1, 0., 0.6];
    let fly = c.drum("Bot/Shooter/Flywheel", at, 0.05, 0.4, 1.);
    c.mate("Revolute 7", MateKind::Revolute, left, fly, at, Y);
    let stage = c.brick(
        "Bot/Elevator/Carriage",
        [-0.2, 0., 0.4],
        [0.05, 0.3, 0.2],
        2.,
    );
    let slide = c.mate(
        "Slider 1",
        MateKind::Slider,
        stage,
        left,
        [-0.2, 0., 0.4],
        Z,
    );
    c.mates[slide].limits = Some([0., 0.7]);
    // Not mated, but in the elevator's own subassembly: it rides along.
    c.brick(
        "Bot/Elevator/Hook",
        [-0.2, 0., 0.52],
        [0.02, 0.1, 0.04],
        0.1,
    );
    c
}
fn range() -> Season {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}
fn value(d: &Derived, field: &str) -> serde_json::Value {
    d.findings
        .iter()
        .find(|f| f.field == field)
        .unwrap_or_else(|| panic!("no finding for {field}: {:?}", d.findings))
        .value
        .clone()
}
fn number(d: &Derived, field: &str) -> f32 {
    value(d, field).as_f64().unwrap() as f32
}
fn numbers(d: &Derived, field: &str) -> V {
    serde_json::from_value(value(d, field)).unwrap()
}
fn close(a: V, b: V, by: f32) {
    assert!(
        (0..3).all(|k| (a[k] - b[k]).abs() <= by),
        "{a:?} is not {b:?}"
    );
}
fn joint(s: &Setup, role: JointRole) -> &Joint {
    s.joints.iter().find(|j| j.role == role).unwrap()
}

#[test]
fn links_find_the_chassis_the_mechanisms_and_which_way_is_up() {
    for (kind, to, up) in [
        (SourceKind::Onshape, same as fn(V) -> V, Axis::ZPlus),
        (SourceKind::SolidWorks, y_up, Axis::YPlus),
        // Wheels beat the usual axis of the CAD system.
        (SourceKind::SolidWorks, same, Axis::ZPlus),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let a = robot(kind, to).write(dir.path());
        let s = links::suggest(&a);
        links::check(&a, &s).unwrap();
        assert_eq!((s.up, s.front, s.bumper), (up, Axis::XPlus, 0.));
        let count = |r| s.joints.iter().filter(|j| j.role == r).count();
        assert_eq!(count(JointRole::DriveWheel), 4, "{:?}", s.joints);
        for role in [
            JointRole::IntakeRoller,
            JointRole::IntakeDeploy,
            JointRole::ShooterWheel,
            JointRole::Elevator,
        ] {
            assert_eq!(count(role), 1, "{role:?} {:?}", s.joints);
        }
        assert_eq!(s.joints.len(), 8);
        let roller = joint(&s, JointRole::IntakeRoller);
        assert_eq!(
            roller.parent,
            Some(joint(&s, JointRole::IntakeDeploy).group)
        );
        assert_eq!(joint(&s, JointRole::Elevator).parent, None);
        // The unmated hook went with its subassembly.
        let lift = &s.groups[joint(&s, JointRole::Elevator).group];
        assert_eq!(lift.name, "Elevator");
        assert_eq!(lift.parts.len(), 2);
        // The flywheel is the mate's second side, so its axis is turned round.
        assert_eq!(
            joint(&s, JointRole::ShooterWheel).axis,
            Cad::new(kind, to).dir([0., -1., 0.])
        );
    }
}
#[test]
fn gear_relations_become_motor_ratios() {
    let dir = tempfile::tempdir().unwrap();
    let Some(motor) = parts::catalog()
        .entries
        .iter()
        .find(|e| e.kind == parts::Kind::Motor)
    else {
        panic!("the catalog has no motor");
    };
    let mut c = robot(SourceKind::Onshape, same);
    let fly = c.mates.iter().position(|m| m.name == "Revolute 7").unwrap();
    let body = c.brick(
        "Bot/Shooter/Motor",
        [0.1, 0.25, 0.7],
        [0.06, 0.1, 0.06],
        0.5,
    );
    c.parts[body].catalog = Some(motor.id.clone());
    c.fasten(body, 0);
    let pinion = c.drum("Bot/Shooter/Pinion", [0.1, 0.19, 0.7], 0.02, 0.01, 0.05);
    let shaft = c.mate(
        "Motor shaft",
        MateKind::Revolute,
        pinion,
        body,
        [0.1, 0.19, 0.7],
        Y,
    );
    let idler = c.drum("Bot/Shooter/Idler", [0.1, 0.19, 0.65], 0.02, 0.01, 0.05);
    let middle = c.mate("Idler", MateKind::Revolute, idler, 0, [0.1, 0.19, 0.65], Y);
    for (a, b, ratio) in [(shaft, middle, -0.5), (fly, middle, 1.5)] {
        c.relations.push(Relation {
            name: "Gear".into(),
            kind: RelationKind::Gear,
            a,
            b,
            ratio,
        });
    }
    let a = c.write(dir.path());
    let s = links::suggest(&a);
    links::check(&a, &s).unwrap();
    let fly = joint(&s, JointRole::ShooterWheel);
    // The flywheel turns once while the idler turns 1.5 times and the motor three times.
    assert!((fly.ratio.unwrap() - 3.).abs() < 1e-4, "{fly:?}");
    assert_eq!(
        (fly.motor.as_deref(), fly.motors),
        (Some(motor.id.as_str()), Some(1))
    );
}
#[test]
fn the_derived_robot_matches_the_drawing() {
    for (kind, to) in [
        (SourceKind::Onshape, same as fn(V) -> V),
        (SourceKind::SolidWorks, y_up),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let a = robot(kind, to).write(dir.path());
        let s = links::suggest(&a);
        let d = derive::derive(dir.path(), &a, &s).unwrap();
        // The bumpers are the footprint, although the intake reaches 0.25 m past them.
        close(numbers(&d, "/profile/size"), [0.86, 0.82, 0.9], 0.001);
        assert!(
            (number(&d, "/profile/mass") - a.parts.iter().map(|p| p.mass).sum::<f32>()).abs()
                < 0.001
        );
        let total: f32 = a.parts.iter().map(|p| p.mass).sum();
        // By hand, in the assembly's own axes, then through the placement.
        let com: V =
            std::array::from_fn(|k| a.parts.iter().map(|p| p.com[k] * p.mass).sum::<f32>() / total);
        close(
            place(&d.cad.placement, com),
            numbers(&d, "/profile/com"),
            0.001,
        );
        close(place(&d.cad.placement, to([0.; 3])), [0., 0., -0.45], 0.001);
        close(
            place(&d.cad.placement, to([0.43, 0.41, 0.9])),
            [0.43, 0.41, 0.45],
            0.001,
        );
        assert_eq!(value(&d, "/profile/drive"), "Differential");
        assert_eq!(value(&d, "/equipment/intake_edge"), "Front");
        assert!((number(&d, "/equipment/intake_width") - 0.55).abs() < 0.001);
        assert!((number(&d, "/profile/intake") - 0.25).abs() < 0.002);
        close(numbers(&d, "/profile/outlet"), [0.1, 0., 0.15], 0.001);
        // The hook ends at 0.54 m and rises 0.7 m: 1.24 m up, 0.79 m above the middle.
        assert!((number(&d, "/arm/height") - 0.79).abs() < 0.002);
        assert!((d.cad.base - 0.19).abs() < 0.001);
        assert!((1..=48).contains(&d.cad.solids.len()));
        let build = value(&d, "/build");
        assert!((build["bumper"].as_f64().unwrap() - 0.08).abs() < 0.001);
        assert_eq!(
            (&build["bumper_mass"], &build["battery_mass"]),
            (&serde_json::json!(8.0), &serde_json::json!(6.0))
        );
        // The intake reaches past the front, but it moves in a match and collides where it
        // is: no note may say that walls pass through it.
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("Intake plate is stowed at -1.50 rad"))
                && !d.notes.iter().any(|n| n.contains("walls pass through")),
            "{:?}",
            d.notes
        );
        assert!(!d.findings.iter().any(|f| f.from.contains('\u{2014}')));

        // Inertia by hand about the centre of mass, in robot axes.
        let mut want = [0f32; 3];
        for p in &a.parts {
            let at = place(&d.cad.placement, p.com);
            let com = place(&d.cad.placement, com);
            let o: V = std::array::from_fn(|k| at[k] - com[k]);
            for k in 0..3 {
                let mut unit = [0.; 3];
                unit[k] = 1.;
                let own = Cad::new(kind, to).dir(unit);
                let j = own.iter().position(|x| x.abs() > 0.5).unwrap();
                let far: f32 = (0..3).filter(|n| *n != k).map(|n| o[n] * o[n]).sum();
                want[k] += p.inertia[j] + p.mass * far;
            }
        }
        close(d.cad.inertia.unwrap(), want, 0.01);

        // Joints arrive in the robot frame, each after its parent.
        let roller = d
            .cad
            .joints
            .iter()
            .find(|j| j.role == JointRole::IntakeRoller)
            .unwrap();
        close(roller.origin, [0.65, 0., 0.15 - 0.45], 0.001);
        assert_eq!(
            d.cad.joints[roller.parent.unwrap()].role,
            JointRole::IntakeDeploy
        );

        let season = range();
        let r = derive::apply(&season.robots[0], &d, &[]).unwrap();
        assert_eq!(r.id, season.robots[0].id);
        assert_eq!(r.profile.capacity, season.robots[0].profile.capacity);
        assert!(r.profile.outlet[2] >= 0.45 + season.piece.radius);
        let out = derive::apply_in(
            &season,
            0,
            &d,
            &["/profile/mass".into(), "/arm/reach".into()],
        )
        .unwrap();
        assert_eq!(out.robots[0].profile.mass, season.robots[0].profile.mass);
        assert!((out.robots[0].profile.outlet[2] - (0.45 + 0.09)).abs() < 0.002);
        let text = serde_json::to_string(&out).unwrap();
        serde_json::from_str::<Season>(&text)
            .unwrap()
            .validate()
            .unwrap();
        let all = derive::apply(&season.robots[0], &d, &["/profile/size".into()]);
        assert!(all.unwrap_err().to_string().starts_with("E_CAD"));
    }
}
fn place(p: &Placement, v: V) -> V {
    let [x, y, z, w] = p.rotation;
    // v + 2 q × (q × v + w v)
    let cross = |a: V, b: V| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let q = [x, y, z];
    let inner = cross(q, v);
    let outer = cross(q, std::array::from_fn(|k| inner[k] + w * v[k]));
    std::array::from_fn(|k| v[k] + 2. * outer[k] + p.position[k])
}
#[test]
fn recognized_swerve_modules_give_the_drive_and_its_speed() {
    let catalog = parts::catalog();
    let module = catalog
        .entries
        .iter()
        .find(|e| {
            e.kind == parts::Kind::Swerve
                && e.wheel_diameter.is_some()
                && e.ratios.iter().filter(|r| r.label != "steer").count() > 1
        })
        .unwrap();
    let gear = module
        .ratios
        .iter()
        .filter(|r| r.label != "steer")
        .nth(1)
        .unwrap();
    let motor = &catalog.motors[0];
    let build = |named: bool| {
        let dir = tempfile::tempdir().unwrap();
        let mut c = robot(SourceKind::Step, same);
        c.mates.clear();
        for x in [-0.28, 0.28] {
            for y in [-0.25, 0.25] {
                let name = if named {
                    format!("Bot/Module {}", gear.label)
                } else {
                    "Bot/Module".into()
                };
                for (name, at, size, id) in [
                    (name, [x, y, 0.1], [0.12, 0.12, 0.2], &module.id),
                    (
                        "Bot/Drive motor".into(),
                        [x, y, 0.25],
                        [0.06, 0.06, 0.1],
                        &motor.id,
                    ),
                ] {
                    let i = c.brick(&name, at, size, 1.);
                    c.parts[i].catalog = Some(id.clone());
                }
            }
        }
        let a = c.write(dir.path());
        derive::derive(dir.path(), &a, &links::suggest(&a)).unwrap()
    };
    let d = build(true);
    assert_eq!(value(&d, "/profile/drive"), "Swerve");
    let free = motor.free_speed / gear.ratio * module.wheel_diameter.unwrap() / 2.;
    let speed = number(&d, "/profile/speed");
    assert!((speed - 0.8 * free).abs() < 0.001, "{speed} {free}");
    // The same motors run off the battery, and the robot gets the parts the CAD cannot show.
    let r = derive::apply(&range().robots[0], &d, &[]).unwrap();
    let p = r.power.unwrap();
    assert_eq!(
        (p.drive.motor.as_str(), p.drive.count),
        (motor.id.as_str(), 4)
    );
    assert!((p.free_speed() - free).abs() < 0.01);
    assert!(p.guessed.contains(&"battery".into()) && !p.guessed.contains(&"drive".into()));
    // Nobody draws current limits, so they are named as a guess.
    assert!(p.guessed.contains(&"limits".into()));
    assert!(p.shooter.is_some() && p.intake.is_some());
    let r = derive::apply(&range().robots[0], &d, &["/power".into()]).unwrap();
    assert!(r.power.is_none());
    // A module whose gearing is not named has no known speed, and the notes say so.
    let d = build(false);
    assert!(d.findings.iter().all(|f| f.field != "/profile/speed"));
    assert!(
        d.notes.iter().any(|n| n.contains("gearing")),
        "{:?}",
        d.notes
    );
}
#[test]
fn a_weighed_robot_and_left_out_parts_scale_the_masses() {
    let dir = tempfile::tempdir().unwrap();
    let a = robot(SourceKind::Onshape, same).write(dir.path());
    let mut s = links::suggest(&a);
    let tall = a.parts.iter().position(|p| p.name == "Beam").unwrap() as u32;
    s.parts.push(PartSetup {
        part: tall,
        mass: None,
        catalog: None,
        ignored: true,
        team: None,
        team_out: false,
        team_in: false,
    });
    s.weighed = Some(55.);
    let d = derive::derive(dir.path(), &a, &s).unwrap();
    assert_eq!(number(&d, "/profile/mass"), 55.);
    assert_eq!(d.cad.hidden, vec![[tall, tall]]);
    assert_eq!(value(&d, "/build")["estimated"], false);
    let r = derive::apply(&range().robots[0], &d, &[]).unwrap();
    assert_eq!(r.profile.mass, 55.);
}
#[test]
fn a_robot_without_bumpers_battery_or_joints_still_becomes_one() {
    // STEP: names and geometry only, and the drawing has a deployed intake.
    let dir = tempfile::tempdir().unwrap();
    let mut c = robot(SourceKind::Step, same);
    c.mates.clear();
    let gone = |n: &str| n.contains("Bumper") || n.contains("Battery");
    c.parts.retain(|p| !gone(&p.name));
    for (i, p) in c.parts.iter_mut().enumerate() {
        p.id = i as u32;
    }
    let a = c.write(dir.path());
    let s = links::suggest(&a);
    links::check(&a, &s).unwrap();
    // Named wheels are the only thing a file without mates gives away.
    let roles: Vec<_> = s.joints.iter().map(|j| j.role).collect();
    assert_eq!(
        roles
            .iter()
            .filter(|r| **r == JointRole::DriveWheel)
            .count(),
        4
    );
    assert!(roles.contains(&JointRole::IntakeRoller) && roles.contains(&JointRole::ShooterWheel));
    assert!(s.joints.iter().all(|j| j.parent.is_none()));
    let d = derive::derive(dir.path(), &a, &s).unwrap();
    let b = s.bumper;
    assert!(b > 0.05);
    close(
        numbers(&d, "/profile/size"),
        [0.7 + 2. * b, 0.66 + 2. * b, 0.9],
        0.001,
    );
    assert!(d.notes.iter().any(|n| n.contains("no battery")));
    assert!(d.findings.iter().all(|f| f.field != "/profile/drive"));
    let mass: f32 = a.parts.iter().map(|p| p.mass).sum();
    assert!((number(&d, "/profile/mass") - mass - 6.8 - 5.85).abs() < 0.001);
    derive::apply_in(&range(), 0, &d, &[]).unwrap();
}
/// The shape of real files from SolidWorks and Creo: Y is up, parts carry only numbers, and what
/// they are is in the names of the subassemblies around them.
fn numbered(to: fn(V) -> V, modules: bool, bumpers: bool) -> Cad {
    let mut c = Cad::new(SourceKind::Step, to);
    c.brick("Bot/Drivetrain/P-01", [0., 0., 0.12], [0.6, 0.6, 0.05], 8.);
    for (k, (x, y)) in [(0.25, 0.25), (0.25, -0.25), (-0.25, 0.25), (-0.25, -0.25)]
        .into_iter()
        .enumerate()
    {
        let of = if modules {
            format!("Bot/Drivetrain/WCP-2091 Rev1 - Swerve X2c (Tube Mount, Left) <{k}>")
        } else {
            format!("Bot/Drivetrain/Corner <{k}>")
        };
        // Steered half way, so the wheel's box is square and does not show its axle.
        c.brick(
            &format!("{of}/Wheel Module <1>/WCP-1728"),
            [x, y, 0.05],
            [0.1, 0.1, 0.1],
            0.3,
        );
        c.brick(
            &format!("{of}/WCP-1533"),
            [x, y, 0.12],
            [0.1, 0.1, 0.04],
            0.6,
        );
        c.brick(
            &format!("{of}/WCP-0077"),
            [x, y, 0.18],
            [0.12, 0.12, 0.01],
            0.2,
        );
    }
    if bumpers {
        for (n, y) in [(4, 0.36), (5, -0.36)] {
            let name = format!("Bot/CC2026 - Bumpers <1>/CC2026-02-00{n}");
            c.brick(&name, [0., y, 0.1], [0.84, 0.06, 0.12], 2.);
        }
        for (n, x) in [(6, 0.39), (7, -0.39)] {
            let name = format!("Bot/CC2026 - Bumpers <1>/CC2026-02-00{n}");
            c.brick(&name, [x, 0., 0.1], [0.06, 0.78, 0.12], 2.);
        }
    }
    c.brick(
        "Bot/CC2026 - Intake <1>/P-05",
        [0.45, 0., 0.3],
        [0.2, 0.5, 0.05],
        2.,
    );
    c.brick("Bot/Column <1>/P-06", [-0.1, 0., 0.4], [0.2, 0.4, 0.5], 9.);
    c
}
#[test]
fn a_robot_named_by_its_subassemblies_stands_the_right_way_up() {
    for (modules, bumpers) in [(true, true), (true, false), (false, true)] {
        for (to, up) in [(y_up as fn(V) -> V, Axis::YPlus), (same, Axis::ZPlus)] {
            let dir = tempfile::tempdir().unwrap();
            let a = numbered(to, modules, bumpers).write(dir.path());
            let s = links::suggest(&a);
            assert_eq!((s.up, s.front), (up, Axis::XPlus), "{modules} {bumpers}");
            let d = derive::derive(dir.path(), &a, &s).unwrap();
            let size = numbers(&d, "/profile/size");
            assert!((size[2] - 0.65).abs() < 0.001, "{size:?}");
            if bumpers {
                close(size, [0.84, 0.78, 0.65], 0.001);
            }
            let drive = d.findings.iter().find(|f| f.field == "/profile/drive");
            assert_eq!(drive.map(|f| f.value == "Swerve"), modules.then_some(true));
        }
    }
    // Nothing named at all: the file says which system wrote it, and each has its habit.
    let bare = |by: Option<&str>| {
        let dir = tempfile::tempdir().unwrap();
        let mut a = numbered(same, false, false).write(dir.path());
        a.source.exporter = by.map(Into::into);
        links::suggest(&a).up
    };
    assert_eq!(bare(None), Axis::ZPlus);
    assert_eq!(
        bare(Some("Autodesk Translation Framework v11")),
        Axis::ZPlus
    );
    assert_eq!(bare(Some("SolidWorks 2025")), Axis::YPlus);
}
/// The robot turned by 20 degrees about up, as when it was placed on a field.
fn askew([x, y, z]: V) -> V {
    let (sin, cos) = 20f32.to_radians().sin_cos();
    [x * cos - y * sin, x * sin + y * cos, z]
}
#[test]
fn a_robot_turned_in_the_cad_is_pointed_out() {
    let said = |to: fn(V) -> V| {
        let dir = tempfile::tempdir().unwrap();
        let mut c = numbered(same, true, true);
        // Only the places turn: enough for the check, and the boxes stay boxes.
        for p in &mut c.parts {
            let mid: V = std::array::from_fn(|k| (p.r#box[0][k] + p.r#box[1][k]) / 2.);
            let by = to(mid);
            for corner in &mut p.r#box {
                *corner = std::array::from_fn(|k| corner[k] + by[k] - mid[k]);
            }
        }
        let a = c.write(dir.path());
        let d = derive::derive(dir.path(), &a, &links::suggest(&a)).unwrap();
        d.notes
            .iter()
            .find(|n| n.contains("stands turned"))
            .cloned()
    };
    assert_eq!(said(same), None);
    assert!(said(askew).unwrap().contains("by 20 degrees"));
}
#[test]
fn a_game_piece_drawn_next_to_the_robot_is_left_out_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = robot(SourceKind::Step, same);
    c.mates.clear();
    // The heaviest thing in the file, as a solid block.
    c.brick(
        "Shooterbot/Cube v3",
        [1.2, 0., 0.12],
        [0.24, 0.24, 0.24],
        40.,
    );
    let cube = c.parts.len() as u32 - 1;
    let a = c.write(dir.path());
    let s = links::suggest(&a);
    let out: Vec<u32> = (s.parts.iter())
        .filter(|p| p.ignored)
        .map(|p| p.part)
        .collect();
    assert_eq!(out, [cube]);
    let d = derive::derive(dir.path(), &a, &s).unwrap();
    assert_eq!(d.cad.hidden, vec![[cube, cube]]);
    assert!(
        (number(&d, "/profile/mass") - a.parts.iter().map(|p| p.mass).sum::<f32>() + 40.).abs()
            < 0.001
    );
    assert!(
        d.notes
            .iter()
            .any(|n| n.contains("apart from the robot") && n.contains("Cube v3")),
        "{:?}",
        d.notes
    );
    // Taken back in by the user, it is a part like any other.
    let mut all = s.clone();
    all.parts.clear();
    let d = derive::derive(dir.path(), &a, &all).unwrap();
    assert!(d.notes.iter().all(|n| !n.contains("apart from the robot")));
}
#[test]
fn a_robot_too_large_for_its_starting_place_is_moved_a_little_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let a = robot(SourceKind::Onshape, same).write(dir.path());
    let d = derive::derive(dir.path(), &a, &links::suggest(&a)).unwrap();
    let mut s = range();
    let r = &s.robots[0];
    let ([x, y, h], [l, ..]) = (r.start, r.profile.size);
    // A wall a centimetre in front of the smaller robot that was there.
    assert!(l < 0.86, "{l}");
    assert_eq!(h, 0.);
    let wall = serde_json::json!({"id": "wall", "side": null, "pitch": 0,
        "center": [x + l / 2. + 0.03, y, 0.2], "size": [0.04, 0.5, 0.4]});
    let wall = serde_json::from_value(wall).unwrap();
    s.blocks.push(wall);
    s.validate().unwrap();
    let out = derive::apply_in(&s, 0, &d, &[]).unwrap();
    let start = out.robots[0].start;
    let by = (start[0] - x).hypot(start[1] - y);
    assert!(by > 0.01 && by <= 0.5, "{by}");
    assert_eq!(start[2], h);
    let said = derive::moved(&s, &out, 0).unwrap();
    assert!(said.contains("too large"), "{said}");
    assert!(derive::moved(&s, &s, 0).is_none());
}
#[test]
fn one_solid_part_is_a_robot_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Cad::new(SourceKind::Step, same);
    c.brick("robot", [0., 0., 0.3], [0.7, 0.6, 0.6], 40.);
    let a = c.write(dir.path());
    let s = links::suggest(&a);
    assert!(s.groups.is_empty() && s.joints.is_empty());
    let d = derive::derive(dir.path(), &a, &s).unwrap();
    derive::apply_in(&range(), 0, &d, &[]).unwrap();
}
#[test]
fn odd_mate_graphs_never_break_the_guess() {
    let dir = tempfile::tempdir().unwrap();
    let all = [
        MateKind::Fastened,
        MateKind::Revolute,
        MateKind::Slider,
        MateKind::Cylindrical,
        MateKind::Planar,
        MateKind::Ball,
    ];
    for seed in 0..60usize {
        let mut c = robot(SourceKind::Onshape, same);
        let n = c.parts.len();
        let pick = |k: usize| (seed * 7919 + k * 104_729 + k * k * 31) % 9973;
        for k in 0..seed * 3 {
            // Loops, parts mated to themselves, to nothing and to parts that are not there.
            let kind = all[pick(k) % all.len()];
            let axis = [[1., 0., 0.], Y, Z, [0.; 3], [f32::NAN, 0., 0.]][pick(k + 5) % 5];
            let m = c.mate(
                "Mate",
                kind,
                pick(k + 1) % (n + 1),
                pick(k + 2) % (n + 2),
                [0.1; 3],
                axis,
            );
            if pick(k + 3) % 5 == 0 {
                c.mates[m].b = None;
            }
            c.mates[m].limits = Some([1., -1.]);
            c.relations.push(Relation {
                name: String::new(),
                kind: RelationKind::Belt,
                a: m,
                b: pick(k + 4) % (c.mates.len() + 3),
                ratio: [0., 2., f32::NAN][pick(k + 6) % 3],
            });
        }
        let a = c.write(dir.path());
        let s = links::suggest(&a);
        links::check(&a, &s).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            serde_json::to_string(&links::suggest(&a)).unwrap()
        );
        let d = derive::derive(dir.path(), &a, &s).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        derive::apply(&range().robots[0], &d, &[]).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
}
#[test]
fn five_thousand_parts_are_quick() {
    let dir = tempfile::tempdir().unwrap();
    for loose in [false, true] {
        let mut c = robot(SourceKind::Onshape, same);
        for k in 0..5000 {
            let f = |m: usize| ((k * m) % 4999) as f32 / 4999. - 0.5;
            let at = [f(31) * 0.6, f(57) * 0.6, 0.1 + (f(101) + 0.5) * 0.7];
            // Every part has the same name, and either is bolted down or can turn.
            let i = c.brick("Bot/Plate", at, [0.02, 0.02, 0.004], 0.002);
            if loose {
                c.mate("Revolute", MateKind::Revolute, i, i - 1, at, [1., 0., 0.]);
            } else {
                c.fasten(i, i - 1);
            }
        }
        let a = c.write(dir.path());
        let now = std::time::Instant::now();
        let s = links::suggest(&a);
        links::check(&a, &s).unwrap();
        let d = derive::derive(dir.path(), &a, &s).unwrap();
        assert!(now.elapsed().as_secs_f32() < 10.);
        assert!(
            s.joints
                .iter()
                .filter(|j| j.role == JointRole::DriveWheel)
                .count()
                == 4
        );
        assert!(d.cad.solids.len() <= 48);
        derive::apply(&range().robots[0], &d, &[]).unwrap();
    }
}
#[test]
fn a_setup_that_does_not_hold_together_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let a = robot(SourceKind::Onshape, same).write(dir.path());
    let good = links::suggest(&a);
    let part = |part, mass| PartSetup {
        part,
        mass,
        catalog: None,
        ignored: false,
        team: None,
        team_out: false,
        team_in: false,
    };
    type Break = Box<dyn Fn(&mut Setup)>;
    let cases: Vec<(&str, Break)> = vec![
        ("up and front", Box::new(|s| s.front = Axis::ZMinus)),
        ("bumper", Box::new(|s| s.bumper = f32::NAN)),
        ("weighed", Box::new(|s| s.weighed = Some(0.))),
        (
            "does not exist",
            Box::new(move |s| s.parts.push(part(9999, None))),
        ),
        (
            "listed twice",
            Box::new(move |s| s.parts.extend([part(1, None), part(1, None)])),
        ),
        ("mass", Box::new(move |s| s.parts.push(part(1, Some(-1.))))),
        (
            "catalog",
            Box::new(move |s| {
                s.parts.push(PartSetup {
                    catalog: Some("no such part".into()),
                    ..part(1, None)
                })
            }),
        ),
        ("no parts", Box::new(|s| s.groups[0].parts.clear())),
        (
            "two groups",
            Box::new(|s| {
                let p = s.groups[0].parts[0];
                s.groups[1].parts.push(p)
            }),
        ),
        (
            "two joints",
            Box::new(|s| s.joints[1].group = s.joints[0].group),
        ),
        (
            "on itself",
            Box::new(|s| s.joints[0].parent = Some(s.joints[0].group)),
        ),
        (
            "loop",
            Box::new(|s| {
                s.joints[0].parent = Some(s.joints[1].group);
                s.joints[1].parent = Some(s.joints[0].group);
            }),
        ),
        (
            "group that does not exist",
            Box::new(|s| s.joints[0].group = 500),
        ),
        ("axis", Box::new(|s| s.joints[0].axis = [0.; 3])),
        (
            "lower limit",
            Box::new(|s| s.joints[0].limits = Some([1., 0.])),
        ),
        (
            "motor",
            Box::new(|s| s.joints[0].motor = Some("no such motor".into())),
        ),
        ("ratio", Box::new(|s| s.joints[0].ratio = Some(0.))),
        (
            "left out",
            Box::new(|s| {
                s.parts = (0..200)
                    .map(|p| PartSetup {
                        part: p,
                        mass: None,
                        catalog: None,
                        ignored: true,
                        team: None,
                        team_out: false,
                        team_in: false,
                    })
                    .collect()
            }),
        ),
    ];
    let n = a.parts.len();
    for (what, change) in cases {
        let mut s = good.clone();
        change(&mut s);
        if what == "left out" {
            s.parts.truncate(n);
        }
        let e = links::check(&a, &s).unwrap_err().to_string();
        assert!(e.starts_with("E_SETUP") && e.contains(what), "{what}: {e}");
        assert!(derive::derive(dir.path(), &a, &s).is_err());
    }
}

// ---- The engine. ----

/// The range robot, 0.9 m tall, with these boxes above a 0.2 m base.
fn topped(boxes: &[(V, V)]) -> Robot {
    let mut r = range().robots[0].clone();
    r.profile.size[2] = 0.9;
    r.profile.outlet[2] = 0.6;
    r.cad = Some(RobotCad {
        id: "0123456789abcdef".into(),
        name: "Boxes".into(),
        placement: Placement::default(),
        base: 0.2,
        solids: boxes
            .iter()
            .map(|(lo, hi)| {
                (0..8)
                    .map(|k| std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
                    .collect()
            })
            .collect(),
        inertia: None,
        joints: vec![],
        hidden: vec![],
        moving: vec![],
    });
    r
}
fn two_masts() -> Robot {
    topped(&[
        ([-0.05, 0.28, -0.27], [0.05, 0.33, 0.45]),
        ([-0.05, -0.33, -0.27], [0.05, -0.28, 0.45]),
    ])
}
fn drive(s: &Season, seconds: f32) -> Game {
    let mut g = Game::new(s.clone(), 1, Some(0)).unwrap();
    g.sandbox().unwrap();
    for _ in 0..(seconds / 0.01) as usize {
        g.step(Input {
            x: 1.,
            ..Input::default()
        });
        assert!(g.conserved());
    }
    g
}
fn x_of(g: &Game) -> f32 {
    g.snapshot().robots[0].pose.pos[0]
}
/// A bar hangs across the middle of the lane, 0.4 m up and 0.4 m wide.
fn lane(r: Robot) -> Season {
    let mut s = range();
    s.blocks = vec![serde_json::from_value(serde_json::json!(
        {"id":"bar","center":[4.,2.5,0.45],"size":[0.1,0.4,0.1],"pitch":0.}
    ))
    .unwrap()];
    s.piece.spawns.clear();
    s.robots[0] = r;
    s.validate().unwrap();
    s
}
/// A piece that falls into the robot's open top stays there and no intake can reach it. A bot
/// that took it for the nearest piece stood still, turning after something it carried.
#[test]
fn a_bot_leaves_the_piece_in_its_own_open_top_and_fetches_the_next() {
    let mut s = range();
    s.blocks.clear();
    // Four walls round a hollow, 0.35 m deep.
    s.robots[0] = topped(&[
        ([0.2, -0.3, -0.27], [0.25, 0.3, 0.1]),
        ([-0.25, -0.3, -0.27], [-0.2, 0.3, 0.1]),
        ([-0.25, 0.25, -0.27], [0.25, 0.3, 0.1]),
        ([-0.25, -0.3, -0.27], [0.25, -0.25, 0.1]),
    ]);
    s.robots[0].bot = serde_json::from_value(serde_json::json!(
        {"role": "Scorer", "speed_scale": 1, "reaction_ticks": 1, "steering_noise": 0}
    ))
    .unwrap();
    // Time for the piece to fall in before the robot moves off.
    let mut still = s.phases[0].clone();
    (still.id, still.ticks, still.control) = ("still".into(), 100, Control::Coast);
    s.phases.insert(0, still);
    let [x, y, _] = s.robots[0].start;
    s.piece.spawns = vec![[x, y, 1.], [6., 1., 0.091]];
    s.validate().unwrap();
    let mut g = Game::new(s, 1, None).unwrap();
    for _ in 0..250 {
        g.step(Input::default());
        assert!(g.conserved());
    }
    let v = g.snapshot();
    let (robot, inside) = (v.robots[0].pose.pos, v.pieces[0].unwrap());
    let off = (inside[0] - robot[0]).hypot(inside[1] - robot[1]);
    assert!(off < 0.3 && inside[2] > 0.25, "{inside:?} {robot:?}");
    assert!(
        robot[0] > 4.,
        "it went for the piece on the floor: {robot:?}"
    );
}
#[test]
fn an_open_top_passes_under_a_bar_that_stops_a_box_and_a_mast() {
    assert!(x_of(&drive(&lane(two_masts()), 2.5)) > 5.);
    let mut boxed = two_masts();
    boxed.cad = None;
    assert!(x_of(&drive(&lane(boxed), 2.5)) < 4.);
    let mast = topped(&[([-0.03, -0.03, -0.27], [0.03, 0.03, 0.45])]);
    let g = drive(&lane(mast), 2.5);
    let x = x_of(&g);
    // The mast met the bar's near face at x = 3.95.
    assert!((3.5..=3.97).contains(&x), "{x}");
}
#[test]
fn a_cad_robot_drives_exactly_like_a_box_of_the_same_size() {
    // Same mass, centre of mass and inertia: only the shape above the bumpers differs, so on an
    // open floor nothing may.
    for force in [false, true] {
        let run = |cad: bool| {
            let mut r = two_masts();
            if force {
                r.drivetrain = Some(
                    serde_json::from_value(serde_json::json!({"max_force":380.,"free_speed":4.5}))
                        .unwrap(),
                );
            }
            if !cad {
                r.cad = None;
            }
            let mut s = lane(r);
            s.blocks.clear();
            let mut g = Game::new(s, 1, Some(0)).unwrap();
            g.sandbox().unwrap();
            let mut path = vec![];
            for t in 0..250 {
                g.step(Input {
                    x: if t < 150 { 1. } else { 0. },
                    turn: if t > 60 { 0.4 } else { 0. },
                    ..Input::default()
                });
                let p = &g.snapshot().robots[0].pose;
                path.push([p.pos[0], p.pos[1], p.pos[2], p.heading, p.vel[0]]);
            }
            path
        };
        let (cad, plain) = (run(true), run(false));
        assert!(
            plain[149][4] > 2.,
            "it must have been driving: {:?}",
            plain[149]
        );
        for (t, (a, b)) in cad.iter().zip(&plain).enumerate() {
            for k in 0..5 {
                assert!(
                    (a[k] - b[k]).abs() < if k == 4 { 0.01 } else { 0.002 },
                    "tick {t}: {a:?} {b:?}"
                );
            }
        }
    }
}
#[test]
fn a_cad_robot_climbs_a_ramp_and_holds_on_it() {
    for force in [false, true] {
        let run = |cad: bool| {
            let mut r = two_masts();
            if force {
                r.drivetrain = Some(
                    serde_json::from_value(serde_json::json!({"max_force":380.,"free_speed":4.5}))
                        .unwrap(),
                );
            }
            if !cad {
                r.cad = None;
            }
            let mut s = lane(r);
            s.blocks = vec![serde_json::from_value(serde_json::json!(
                {"id":"ramp","center":[4.5,2.5,0.19],"size":[4.,3.,0.02],"pitch":-0.1}
            ))
            .unwrap()];
            let mut g = Game::new(s, 1, Some(0)).unwrap();
            g.sandbox().unwrap();
            for t in 0..250 {
                g.step(Input {
                    x: if t < 120 { 1. } else { 0. },
                    ..Input::default()
                });
            }
            g.snapshot().robots.remove(0).pose
        };
        let (cad, plain) = (run(true), run(false));
        assert!(
            plain.pos[2] > 0.5,
            "it must be up the ramp: {:?}",
            plain.pos
        );
        assert!(
            (cad.pos[0] - plain.pos[0]).abs() < 0.03,
            "{:?} {:?}",
            cad.pos,
            plain.pos
        );
        assert!((cad.vel[0] - plain.vel[0]).abs() < 0.02);
    }
}
#[test]
fn a_bigger_robot_moves_to_the_nearest_place_it_fits() {
    let dir = tempfile::tempdir().unwrap();
    let a = robot(SourceKind::Onshape, same).write(dir.path());
    let d = derive::derive(dir.path(), &a, &links::suggest(&a)).unwrap();
    let size = d.findings.iter().find(|f| f.field == "/profile/size");
    let size: [f32; 3] = serde_json::from_value(size.unwrap().value.clone()).unwrap();
    let mut s = range();
    s.robots.truncate(1);
    let r = &mut s.robots[0];
    r.profile.size = [0.5, 0.5, 0.4];
    r.start = [5., 2.5, 0.];
    let start = r.start;
    s.piece.spawns.clear();
    // A post the small robot clears and the one from the CAD does not.
    let gap = (0.25 + size[0] / 2.) / 2.;
    let post = |x: f32, y: f32, id: &str| {
        serde_json::from_value(serde_json::json!(
            {"id": id, "center": [start[0] + x, start[1] + y, 0.25], "size": [0.02, 0.02, 0.5], "pitch": 0.}
        ))
        .unwrap()
    };
    s.blocks = vec![post(gap + 0.01, 0., "post")];
    s.validate().unwrap();
    let out = derive::apply_in(&s, 0, &d, &[]).unwrap();
    let to = out.robots[0].start;
    let moved = (to[0] - start[0]).hypot(to[1] - start[1]);
    assert!((0.01..0.4).contains(&moved), "{start:?} {to:?}");
    assert_eq!(to[2], start[2]);
    // Where it fits, it stays.
    s.blocks.clear();
    let out = derive::apply_in(&s, 0, &d, &[]).unwrap();
    assert_eq!(out.robots[0].start, start);
    // Fenced in, it says so in words.
    for (i, x) in (-3..=3).enumerate() {
        for (j, y) in (-3..=3).enumerate() {
            if (x, y) != (0, 0) {
                let at = |k: i32| k as f32 * 0.42;
                s.blocks.push(post(at(x), at(y), &format!("p{i}{j}")));
            }
        }
    }
    s.validate().unwrap();
    let why = derive::apply_in(&s, 0, &d, &[]).unwrap_err().to_string();
    assert!(why.contains("does not fit where it starts"), "{why}");
}

#[test]
fn an_arena_match_with_cad_robots_repeats_and_loses_no_piece() {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let a = robot(SourceKind::Onshape, same).write(dir.path());
    let d = derive::derive(dir.path(), &a, &links::suggest(&a)).unwrap();
    for slot in 0..s.robots.len() {
        s = derive::apply_in(&s, slot, &d, &[]).unwrap_or_else(|e| panic!("slot {slot}: {e}"));
    }
    let play = || {
        let mut g = Game::new(s.clone(), 7, None).unwrap();
        while !g.done() {
            g.step(Input::default());
            assert!(g.conserved());
        }
        let snap = g.snapshot();
        assert!(snap.fault.is_none(), "{:?}", snap.fault);
        for r in &snap.robots {
            assert!(r.pose.pos.iter().all(|v| v.is_finite()) && r.pose.pos[2] < 1.2);
        }
        (snap.score, g.ledger.clone())
    };
    let (a, b) = (play(), play());
    assert!(
        a.0[0] > 0 && a.0[1] > 0,
        "the robots must have played: {:?}",
        a.0
    );
    assert_eq!(a, b);
}
#[test]
fn a_cad_block_that_cannot_collide_is_refused() {
    type Break = fn(&mut RobotCad);
    let cases: [(&str, Break); 12] = [
        ("base", |c| c.base = 0.02),
        ("base", |c| c.base = 1.5),
        ("solids/0 needs", |c| c.solids[0].truncate(3)),
        ("solids/1 needs", |c| c.solids[1][0][2] = 0.6),
        ("solids/1 needs", |c| c.solids[1][0][2] = f32::NAN),
        ("solids/0 is flat", |c| {
            c.solids[0].iter_mut().for_each(|v| v[0] = 0.)
        }),
        ("48", |c| c.solids = vec![c.solids[0].clone(); 49]),
        ("inertia", |c| c.inertia = Some([1., 1., 30.])),
        ("parent", |c| {
            c.joints.push(CadJoint {
                name: "j".into(),
                kind: JointKind::Revolute,
                role: JointRole::Other,
                origin: [0.; 3],
                axis: Z,
                limits: None,
                parent: Some(0),
                parts: vec![],
            })
        }),
        // The app writes these out part by part, so one that never ends would freeze it.
        ("part ranges", |c| c.hidden = vec![[0, u32::MAX]]),
        ("part ranges", |c| c.hidden = vec![[0, 9]; 2]),
        ("joints/0", |c| {
            c.joints.push(CadJoint {
                name: "j".into(),
                kind: JointKind::Revolute,
                role: JointRole::Other,
                origin: [0.; 3],
                axis: Z,
                limits: None,
                parent: None,
                parts: vec![[0, 20_000]],
            })
        }),
    ];
    for (what, change) in cases {
        let mut s = lane(two_masts());
        change(s.robots[0].cad.as_mut().unwrap());
        let e = s.validate().unwrap_err().to_string();
        assert!(
            e.starts_with("E_CAD /robots/0/cad") && e.contains(what),
            "{what}: {e}"
        );
    }
}

/// The made-up robot's intake swings on a pivot with travel limits and is drawn folded out,
/// 0.25 m past the front; its elevator slides 0.7 m up. The import makes both moving parts:
/// stowed is the end of the travel where the part fits the robot's size. On the field the
/// intake then meets a wall where it is, and a pivot without limits stays stowed and is named.
#[test]
fn an_imported_robot_gets_its_moving_parts() {
    for (kind, to) in [
        (SourceKind::Onshape, same as fn(V) -> V),
        (SourceKind::SolidWorks, y_up),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let a = robot(kind, to).write(dir.path());
        let s = links::suggest(&a);
        let d = derive::derive(dir.path(), &a, &s).unwrap();
        let m = &d.cad.moving;
        assert_eq!(m.len(), 2, "{m:?}");
        let (intake, lift) = (&m[0], &m[1]);
        assert_eq!(
            (intake.role, intake.kind, intake.stowed, intake.extended),
            (JointRole::IntakeDeploy, JointKind::Revolute, -1.5, 0.)
        );
        assert_eq!(
            (lift.role, lift.kind, lift.stowed, lift.extended),
            (JointRole::Elevator, JointKind::Slider, 0., 0.7)
        );
        for part in m {
            let j = &d.cad.joints[part.joint.unwrap()];
            assert_eq!((j.role, &j.name), (part.role, &part.name));
            assert!((1..=8).contains(&part.solids.len()));
        }
        // On its way out the roller swings 0.364 m round the pivot at x = 0.3, so it passes
        // 0.694 m from the middle before it comes to rest 0.25 m past the bumper. Up, the hook
        // is 1.24 m high.
        let far = cad::moving_reach(m);
        assert!((far[0] - 0.694).abs() < 0.01, "{far:?}");
        assert!((far[2] + 0.45 - 1.24).abs() < 0.01, "{far:?}");
        assert!(
            d.notes
                .iter()
                .any(|n| n.starts_with("Parts that move in a match and collide where they are")),
            "{:?}",
            d.notes
        );

        // In a game: it validates, and the intake meets the far wall before the bumper does.
        let mut lane = range();
        lane.blocks.clear();
        lane.piece.spawns.clear();
        lane.robots[0].start = [1., 1., 0.];
        let lane = derive::apply_in(&lane, 0, &d, &[]).unwrap();
        lane.validate().unwrap();
        let reach = |intake: bool| {
            let mut g = Game::new(lane.clone(), 1, Some(0)).unwrap();
            g.sandbox().unwrap();
            for _ in 0..700 {
                g.step(Input {
                    x: 1.,
                    intake,
                    ..Input::default()
                });
            }
            let v = g.snapshot();
            (v.robots[0].pose.pos[0], v.robots[0].moving.clone())
        };
        let ((stowed, folded), (out, open)) = (reach(false), reach(true));
        assert_eq!((folded, open), (vec![-1.5, 0.], vec![0., 0.]));
        assert!((stowed - (10. - 0.43)).abs() < 0.03, "{stowed}");
        assert!((stowed - out - 0.25).abs() < 0.03, "{stowed} and {out}");

        // Without travel limits on the pivot the intake stays stowed, and a note says so.
        let mut s = s;
        s.joints
            .iter_mut()
            .find(|j| j.role == JointRole::IntakeDeploy)
            .unwrap()
            .limits = None;
        let d = derive::derive(dir.path(), &a, &s).unwrap();
        assert_eq!(d.cad.moving.len(), 1);
        assert_eq!(d.cad.moving[0].role, JointRole::Elevator);
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("no travel limits in the CAD, so it stays stowed in matches")),
            "{:?}",
            d.notes
        );
    }
}

/// A frame with bumpers (0.86 by 0.82 m) on four wheels and a post of this height at the back,
/// for the cases an independent check found in the import of moving parts. Returns the frame.
fn cart(c: &mut Cad, post: f32) -> usize {
    let frame = c.brick(
        "Bot/Frame/Rail left",
        [0., 0.3175, 0.075],
        [0.7, 0.025, 0.05],
        2.,
    );
    for (name, at, size) in [
        (
            "Bot/Frame/Rail right",
            [0., -0.3175, 0.075],
            [0.7, 0.025, 0.05],
        ),
        (
            "Bot/Frame/Rail front",
            [0.3375, 0., 0.075],
            [0.025, 0.61, 0.05],
        ),
        (
            "Bot/Frame/Rail back",
            [-0.3375, 0., 0.075],
            [0.025, 0.61, 0.05],
        ),
        (
            "Bot/Bumpers/Bumper left",
            [0., 0.37, 0.125],
            [0.86, 0.08, 0.13],
        ),
        (
            "Bot/Bumpers/Bumper right",
            [0., -0.37, 0.125],
            [0.86, 0.08, 0.13],
        ),
        (
            "Bot/Bumpers/Bumper front",
            [0.39, 0., 0.125],
            [0.08, 0.66, 0.13],
        ),
        (
            "Bot/Bumpers/Bumper back",
            [-0.39, 0., 0.125],
            [0.08, 0.66, 0.13],
        ),
        (
            "Bot/Frame/Post",
            [-0.25, 0., post / 2. + 0.025],
            [0.05, 0.05, post - 0.05],
        ),
    ] {
        let i = c.brick(name, at, size, 2.);
        c.fasten(i, frame);
    }
    for x in [-0.25, 0.25] {
        for y in [-0.27, 0.27] {
            let at = [x, y, 0.0508];
            let w = c.drum("Bot/Drive/Wheel", at, 0.0508, 0.03, 0.2);
            c.mate("Revolute 1", MateKind::Revolute, w, frame, at, Y);
        }
    }
    frame
}
/// The cart with one more part on a limited mate, imported with that joint given `role`.
#[allow(clippy::too_many_arguments)]
fn carted(
    post: f32,
    path: &str,
    at: V,
    size: V,
    kind: MateKind,
    origin: V,
    axis: V,
    limits: [f32; 2],
    role: JointRole,
    stowed: Option<f32>,
) -> (tempfile::TempDir, Assembly, Setup, Derived) {
    leaning(
        post, path, at, size, 0., kind, origin, axis, limits, role, stowed,
    )
}
/// The same with the part leaning about Y by `lean` (1 is 45 degrees), for a part drawn at mid
/// travel.
#[allow(clippy::too_many_arguments)]
fn leaning(
    post: f32,
    path: &str,
    at: V,
    size: V,
    lean: f32,
    kind: MateKind,
    origin: V,
    axis: V,
    limits: [f32; 2],
    role: JointRole,
    stowed: Option<f32>,
) -> (tempfile::TempDir, Assembly, Setup, Derived) {
    let mut c = Cad::new(SourceKind::Onshape, same);
    let frame = cart(&mut c, post);
    let part = c.beam(path, at, size, lean, 1.);
    let mate = c.mate("Moves", kind, part, frame, origin, axis);
    c.mates[mate].limits = Some(limits);
    let dir = tempfile::tempdir().unwrap();
    let a = c.write(dir.path());
    let mut s = links::suggest(&a);
    let j = s.joints.iter_mut().find(|j| j.limits.is_some()).unwrap();
    (j.role, j.stowed) = (role, stowed);
    let d = derive::derive(dir.path(), &a, &s).unwrap();
    (dir, a, s, d)
}
fn applies_everywhere(d: &Derived) {
    for text in [
        include_str!("../seasons/range.json"),
        include_str!("../seasons/arena.json"),
        include_str!("../seasons/slots.json"),
    ] {
        let s: Season = serde_json::from_str(text).unwrap();
        derive::apply_in(&s, 0, d, &[]).unwrap().validate().unwrap();
    }
}

/// An elevator drawn raised was imported upside down, and one drawn at mid travel lost the
/// lower half of its travel: a tie on size went to the position drawn. The stowed end now
/// comes from the role (an elevator is stowed where it is lowest), and the robot is measured
/// with it stowed. The setup can say the end outright.
#[test]
fn an_elevator_is_stowed_low_however_it_is_drawn() {
    let carriage = |post: f32, z: f32, limits: [f32; 2], stowed: Option<f32>| {
        carted(
            post,
            "Bot/Elevator/Carriage",
            [-0.2, 0., z],
            [0.05, 0.3, 0.1],
            MateKind::Slider,
            [-0.2, 0., z],
            Z,
            limits,
            JointRole::Elevator,
            stowed,
        )
    };
    for (post, z, limits, want, tall) in [
        (0.9, 0.85, [-0.6, 0.], (-0.6, 0.), 0.9),
        // The robot is 0.95 m tall as drawn only because the carriage is up.
        (0.5, 0.9, [-0.6, 0.], (-0.6, 0.), 0.5),
        (0.9, 0.55, [-0.3, 0.3], (-0.3, 0.3), 0.9),
        (0.9, 0.25, [0., 0.6], (0., 0.6), 0.9),
    ] {
        let (_dir, _, _, d) = carriage(post, z, limits, None);
        let m = &d.cad.moving[0];
        assert_eq!((m.stowed, m.extended), want, "post {post}, drawn at {z}");
        assert!(
            (numbers(&d, "/profile/size")[2] - tall).abs() < 0.002,
            "post {post}"
        );
        assert!(
            d.notes.iter().any(|n| n.contains("(where it is lowest)")),
            "{:?}",
            d.notes
        );
        applies_everywhere(&d);
    }
    // A carriage that is stowed up, because the setup says so.
    let (_dir, _, _, d) = carriage(0.9, 0.85, [-0.6, 0.], Some(0.));
    let m = &d.cad.moving[0];
    assert_eq!((m.stowed, m.extended), (0., -0.6));
    assert!(d.notes.iter().any(|n| n.contains("(as the setup says)")));
    // And a stowed position outside the travel is refused by the setup's own check.
    let (dir, a, mut s, _) = carriage(0.9, 0.85, [-0.6, 0.], None);
    s.joints
        .iter_mut()
        .find(|j| j.limits.is_some())
        .unwrap()
        .stowed = Some(0.2);
    let e = derive::derive(dir.path(), &a, &s).unwrap_err().to_string();
    assert!(
        e.contains("stowed position outside its travel limits"),
        "{e}"
    );
}

/// An intake drawn out on a robot lower than the folded intake was imported inside out, or
/// with its tip cut off at the drawn height, so it never reached past the bumper. The stowed
/// end of an intake now comes from its reach past the frame alone, and the robot is as tall as
/// its folded intake.
#[test]
fn an_intake_drawn_out_on_a_low_robot_is_stowed_folded_and_keeps_its_reach() {
    for post in [0.3, 0.35, 0.45, 0.9] {
        let (_dir, _, _, d) = carted(
            post,
            "Bot/Intake/Intake plate",
            [0.5, 0., 0.2],
            [0.4, 0.5, 0.02],
            MateKind::Revolute,
            [0.3, 0., 0.2],
            Y,
            [-1.55, 0.],
            JointRole::IntakeDeploy,
            None,
        );
        let m = &d.cad.moving[0];
        assert_eq!((m.stowed, m.extended), (-1.55, 0.), "post {post}");
        // Folded, the plate stands 0.4 m over its hinge at 0.2 m.
        let tall = numbers(&d, "/profile/size")[2];
        assert!(
            (tall - post.max(0.6)).abs() < 0.012,
            "post {post}: {tall} m tall"
        );
        // Out, its tip is 0.7 m from the middle: 0.27 m past the bumper.
        let far = cad::moving_reach(&d.cad.moving)[0];
        assert!((far - 0.705).abs() < 0.01, "post {post}: reaches {far}");
        assert!(d
            .notes
            .iter()
            .any(|n| n.contains("(where it reaches least past the frame)")));
        applies_everywhere(&d);

        // On the field the intake meets the wall 0.27 m before the bumper would.
        let mut lane = range();
        lane.blocks.clear();
        lane.piece.spawns.clear();
        lane.robots[0].start = [1., 1., 0.];
        let lane = derive::apply_in(&lane, 0, &d, &[]).unwrap();
        let mut g = Game::new(lane, 1, Some(0)).unwrap();
        g.sandbox().unwrap();
        for _ in 0..700 {
            g.step(Input {
                x: 1.,
                intake: true,
                ..Input::default()
            });
        }
        let gap = 10. - 0.43 - g.snapshot().robots[0].pose.pos[0];
        assert!(
            (gap - 0.27).abs() < 0.03,
            "post {post}: {gap} m from the wall"
        );
    }
}

/// A part that moves does not also stay in the chassis where it was drawn: an intake drawn
/// folded up to 0.6 m on a 0.3 m robot left a solid at 0.6 m that stopped the robot at a bar
/// with the intake down.
#[test]
fn a_moving_part_leaves_the_chassis_solids() {
    let (_dir, _, _, d) = carted(
        0.3,
        "Bot/Intake/Intake plate",
        [0.36, 0., 0.4],
        [0.02, 0.5, 0.4],
        MateKind::Revolute,
        [0.36, 0., 0.2],
        Y,
        [0., 1.55],
        JointRole::IntakeDeploy,
        None,
    );
    let m = &d.cad.moving[0];
    assert_eq!((m.stowed, m.extended), (0., 1.55));
    let tall = numbers(&d, "/profile/size")[2];
    assert!((tall - 0.6).abs() < 0.012, "{tall}");
    // No chassis solid reaches above the post any more.
    let top = (d.cad.solids.iter().flatten())
        .map(|p| p[2] + tall / 2.)
        .fold(0f32, f32::max);
    assert!(top < 0.32, "a chassis solid reaches {top} m");
    // A bar 0.42 m up: with the intake down the robot passes, folded up it is stopped.
    let mut lane = range();
    lane.blocks = vec![serde_json::from_value(serde_json::json!(
        {"id": "bar", "center": [4., 1., 0.47], "size": [0.1, 1.6, 0.1], "pitch": 0.0}
    ))
    .unwrap()];
    lane.piece.spawns.clear();
    lane.robots[0].start = [1., 1., 0.];
    let lane = derive::apply_in(&lane, 0, &d, &[]).unwrap();
    let run = |intake: bool| {
        let mut g = Game::new(lane.clone(), 1, Some(0)).unwrap();
        g.sandbox().unwrap();
        for _ in 0..600 {
            g.step(Input {
                x: 0.4,
                intake,
                ..Input::default()
            });
        }
        g.snapshot().robots[0].pose.pos[0]
    };
    let (down, up) = (run(true), run(false));
    assert!(down > 5. && up < 4., "down {down}, folded {up}");
}

/// One joint that cannot be right as a moving part does not fail the import. An intake whose
/// end stop is under the floor stops at the floor; travel limits beyond a full turn are cut;
/// each with a note that names the joint.
#[test]
fn a_joint_that_cannot_be_right_does_not_fail_the_import() {
    // The plate's tip would be 0.07 m under the floor at 0.4 rad.
    let (_dir, _, _, d) = carted(
        0.9,
        "Bot/Intake/Intake plate",
        [0.5, 0., 0.1],
        [0.4, 0.5, 0.02],
        MateKind::Revolute,
        [0.3, 0., 0.1],
        Y,
        [-1.55, 0.4],
        JointRole::IntakeDeploy,
        None,
    );
    let m = &d.cad.moving[0];
    assert!(
        m.stowed == -1.55 && (0.15..0.26).contains(&m.extended),
        "{m:?}"
    );
    assert!(
        d.notes.iter().any(|n| n
            .starts_with("Moves would go under the floor before the end of its travel (0.40 rad)")),
        "{:?}",
        d.notes
    );
    applies_everywhere(&d);
    // Limits of ten radians either way.
    let (_dir, _, _, d) = carted(
        0.9,
        "Bot/Arm/Arm tube",
        [0.1, 0., 0.5],
        [0.3, 0.04, 0.04],
        MateKind::Revolute,
        [-0.05, 0., 0.5],
        Y,
        [-10., 10.],
        JointRole::Arm,
        None,
    );
    let m = &d.cad.moving[0];
    assert!(m.stowed.abs() <= 6.3 && m.extended.abs() <= 6.3, "{m:?}");
    assert!(
        d.notes.iter().any(|n| n.starts_with(
            "Moves has travel limits of -10 to 10 rad. In matches it moves from -6.29 to 6.29"
        )),
        "{:?}",
        d.notes
    );
    applies_everywhere(&d);
    // A slide of 3.2 m.
    let (_dir, _, _, d) = carted(
        0.9,
        "Bot/Elevator/Carriage",
        [-0.2, 0., 0.3],
        [0.05, 0.3, 0.1],
        MateKind::Slider,
        [-0.2, 0., 0.3],
        Z,
        [0., 3.2],
        JointRole::Elevator,
        None,
    );
    assert_eq!(d.cad.moving[0].extended, 3.);
    applies_everywhere(&d);
    // A name of 38 characters and 83 bytes.
    let mut c = Cad::new(SourceKind::Onshape, same);
    let frame = cart(&mut c, 0.9);
    let part = c.brick("Bot/Arm/Arm tube", [0.1, 0., 0.5], [0.3, 0.04, 0.04], 1.);
    let name = format!("Braço pivotante {}", "臂".repeat(22));
    let mate = c.mate(&name, MateKind::Revolute, part, frame, [-0.05, 0., 0.5], Y);
    c.mates[mate].limits = Some([-1.5, 1.]);
    let dir = tempfile::tempdir().unwrap();
    let a = c.write(dir.path());
    let mut s = links::suggest(&a);
    s.joints
        .iter_mut()
        .find(|j| j.limits.is_some())
        .unwrap()
        .role = JointRole::Arm;
    let d = derive::derive(dir.path(), &a, &s).unwrap();
    assert_eq!(d.cad.moving.len(), 1);
    applies_everywhere(&d);
}

/// An arm or climber on a hinge may stow upright, level or hanging, so its height says nothing
/// about which end is stowed: the end that stays inside the frame is. Taking the lowest end
/// imported an upright arm inside out, cut it off at the bumper and measured the robot at the
/// height of its post.
#[test]
fn a_hinged_arm_is_stowed_at_the_end_inside_the_frame() {
    let tube = "Bot/Arm/Arm tube";
    let hinge = MateKind::Revolute;
    // Stowed upright over a hinge at x 0.2, z 0.25; out, level through the front. Drawn
    // upright, out, and half way; and once as a climber.
    for (at, size, lean, limits, want, role) in [
        (
            [0.2, 0., 0.5],
            [0.04, 0.04, 0.5],
            0.,
            [0., 1.57],
            (0., 1.57),
            JointRole::Arm,
        ),
        (
            [0.45, 0., 0.25],
            [0.5, 0.04, 0.04],
            0.,
            [-1.57, 0.],
            (-1.57, 0.),
            JointRole::Arm,
        ),
        (
            [0.377, 0., 0.427],
            [0.04, 0.04, 0.354],
            1.,
            [-0.785, 0.785],
            (-0.785, 0.785),
            JointRole::Arm,
        ),
        (
            [0.2, 0., 0.5],
            [0.04, 0.04, 0.5],
            0.,
            [0., 1.57],
            (0., 1.57),
            JointRole::Climber,
        ),
    ] {
        let (_dir, _, _, d) = leaning(
            0.3,
            tube,
            at,
            size,
            lean,
            hinge,
            [0.2, 0., 0.25],
            Y,
            limits,
            role,
            None,
        );
        let m = &d.cad.moving[0];
        assert_eq!((m.stowed, m.extended), want, "drawn at {at:?}");
        let tall = numbers(&d, "/profile/size")[2];
        assert!((tall - 0.75).abs() < 0.03, "drawn at {at:?}: {tall} m tall");
        let far = cad::moving_reach(&d.cad.moving)[0];
        assert!((far - 0.7).abs() < 0.03, "drawn at {at:?}: reaches {far}");
        assert!(
            d.notes
                .iter()
                .any(|n| n.contains("(the end that stays inside the frame)"))
                && !d
                    .notes
                    .iter()
                    .any(|n| n.contains("could not tell") || n.contains("cut off")),
            "{:?}",
            d.notes
        );
        applies_everywhere(&d);
    }
    // Stowed hanging from a hinge at x 0.2, z 0.6 on a taller post; out, level through the
    // front. Drawn hanging and drawn out.
    for (at, size, limits, want) in [
        ([0.2, 0., 0.35], [0.04, 0.04, 0.5], [-1.57, 0.], (0., -1.57)),
        ([0.45, 0., 0.6], [0.5, 0.04, 0.04], [0., 1.57], (1.57, 0.)),
    ] {
        let (_dir, _, _, d) = carted(
            0.65,
            tube,
            at,
            size,
            hinge,
            [0.2, 0., 0.6],
            Y,
            limits,
            JointRole::Arm,
            None,
        );
        let m = &d.cad.moving[0];
        assert_eq!((m.stowed, m.extended), want, "drawn at {at:?}");
        assert!((numbers(&d, "/profile/size")[2] - 0.65).abs() < 0.03);
        assert!((cad::moving_reach(&d.cad.moving)[0] - 0.7).abs() < 0.03);
        applies_everywhere(&d);
    }
    // Level inside the frame at one end and upright at the other: both ends are inside, so
    // the import cannot tell. It follows the drawing and says so, until the setup says.
    for (at, size, limits, want) in [
        (
            [-0.05, 0., 0.25],
            [0.5, 0.04, 0.04],
            [-1.57, 0.],
            (0., -1.57),
        ),
        ([-0.3, 0., 0.5], [0.04, 0.04, 0.5], [0., 1.57], (0., 1.57)),
    ] {
        let case = |stowed: Option<f32>| {
            carted(
                0.3,
                tube,
                at,
                size,
                hinge,
                [-0.3, 0., 0.25],
                Y,
                limits,
                JointRole::Arm,
                stowed,
            )
            .3
        };
        let d = case(None);
        let m = &d.cad.moving[0];
        assert_eq!((m.stowed, m.extended), want, "drawn at {at:?}");
        assert!(
            d.notes.iter().any(|n| n
                .starts_with("The import could not tell which end of the travel of Moves")
                && n.contains("set `stowed` on the joint")),
            "{:?}",
            d.notes
        );
        applies_everywhere(&d);
        let d = case(Some(want.1));
        assert_eq!(
            (d.cad.moving[0].stowed, d.cad.moving[0].extended),
            (want.1, want.0)
        );
        assert!(!d.notes.iter().any(|n| n.contains("could not tell")));
    }
    // An arm drawn upright whose far end is under the floor is stowed upright, keeps its
    // height, and its travel ends at the floor.
    let (_dir, _, _, d) = carted(
        0.3,
        tube,
        [0.2, 0., 0.65],
        [0.04, 0.04, 0.6],
        hinge,
        [0.2, 0., 0.35],
        Y,
        [0., std::f32::consts::PI],
        JointRole::Arm,
        None,
    );
    let m = &d.cad.moving[0];
    assert!(m.stowed == 0. && (1.9..2.3).contains(&m.extended), "{m:?}");
    assert!((numbers(&d, "/profile/size")[2] - 0.95).abs() < 0.03);
    applies_everywhere(&d);
}

/// A part that cannot be a moving part is measured and collides as it is drawn. The height
/// used to be taken with it folded, before it was decided that it stays: a carriage drawn at
/// 1.5 m on a 1 m post left a robot 1 m tall, and two notes that contradicted each other.
#[test]
fn a_part_that_stays_stowed_is_measured_as_drawn() {
    // It could slide 3 m up from where it is drawn, to 4.5 m: no robot is that tall.
    let (_dir, _, _, d) = carted(
        1.,
        "Bot/Elevator/Carriage",
        [-0.2, 0., 1.4],
        [0.05, 0.3, 0.2],
        MateKind::Slider,
        [-0.2, 0., 1.4],
        Z,
        [-0.5, 3.],
        JointRole::Elevator,
        None,
    );
    assert!(d.cad.moving.is_empty());
    let tall = numbers(&d, "/profile/size")[2];
    assert!((tall - 1.5).abs() < 0.01, "{tall}");
    let top = (d.cad.solids.iter().flatten())
        .map(|p| p[2] + tall / 2.)
        .fold(0f32, f32::max);
    assert!(
        (top - 1.5).abs() < 0.02,
        "the chassis solids end at {top} m"
    );
    assert!(
        d.notes.iter().any(|n| n.starts_with(
            "Moves stays stowed in matches, because as a moving part it would be refused"
        )) && !d.notes.iter().any(|n| n.contains("Moves is stowed at")),
        "{:?}",
        d.notes
    );
    applies_everywhere(&d);
}
