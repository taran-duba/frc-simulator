//! Tread materials, game pieces and starting mechanisms for the bench. The numbers and where they
//! come from are data (`data/materials.json`); nothing here knows about a particular game.
use super::*;
use crate::model::Season;
use std::sync::LazyLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreadMaterial {
    pub name: String,
    /// Hardness, Shore A.
    pub shore: f32,
    /// Young's modulus from the hardness, Pa.
    #[serde(default)]
    pub modulus: f32,
    /// Share of the tread that is rubber rather than gap.
    pub fill: f32,
    /// A usual depth, m, and the foundation stiffness at that depth, Pa/m. Stiffness goes as one
    /// over depth.
    pub depth: f32,
    #[serde(default)]
    pub stiffness: f32,
    pub friction: f32,
    /// What it is, and which of these numbers are estimates.
    pub note: String,
}
impl TreadMaterial {
    /// Foundation stiffness of a layer this deep, Pa/m. The rubber can spread round the wheel but
    /// hardly across it, which makes it a third stiffer than a free block (plane strain, no
    /// change of volume).
    pub fn stiffness_at(&self, depth: f32) -> f32 {
        4. / 3. * self.modulus * self.fill / depth
    }
    pub fn tread(&self) -> Tread {
        Tread {
            material: self.name.clone(),
            depth: self.depth,
            stiffness: self.stiffness,
            friction: self.friction,
        }
    }
}
/// Young's modulus from Shore A hardness, Pa: A. N. Gent, "On the Relation between Indentation
/// Hardness and Young's Modulus", 1958. Good to about 20 % between 30A and 90A.
pub fn modulus(shore: f32) -> f32 {
    98_100. * (56. + 7.62336 * shore) / (0.137505 * (254. - 2.54 * shore))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PiecePreset {
    pub id: String,
    pub season: String,
    pub piece: BenchPiece,
    /// Which numbers come from a source, and which.
    pub measured: String,
    /// Which are estimates, and how they were made.
    pub estimated: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    treads: Vec<TreadMaterial>,
    pieces: Vec<PiecePreset>,
}
static DATA: LazyLock<Data> = LazyLock::new(|| {
    let mut data: Data = serde_json::from_str(include_str!("../../data/materials.json"))
        .expect("materials.json is checked by a test");
    for t in &mut data.treads {
        t.modulus = modulus(t.shore);
        t.stiffness = t.stiffness_at(t.depth);
    }
    data
});
pub fn treads() -> &'static [TreadMaterial] {
    &DATA.treads
}
pub fn pieces() -> &'static [PiecePreset] {
    &DATA.pieces
}

/// Length, width and height of a piece, m, and the kind of shape it is.
fn form(shape: Option<&PieceShape>, tube: Option<&Tube>, radius: f32) -> ([f32; 3], u8) {
    let across = 2. * radius;
    match (shape, tube) {
        (Some(s), _) => {
            let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for p in s.points(radius) {
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
            let kind = match s {
                PieceShape::Ellipsoid { .. } => 0,
                PieceShape::Box { .. } | PieceShape::Hull { .. } => 2,
                PieceShape::Frustum { .. } => 3,
            };
            ([0, 1, 2].map(|k| high[k] - low[k]), kind)
        }
        (None, Some(t)) => ([across, across, t.length], 1),
        (None, None) => ([across; 3], 0),
    }
}
/// Gives every piece without a `soft` block one from the preset closest to it in shape, size and
/// mass. A bigger piece of the same material takes more force for the same share of squash, in
/// proportion to its area, so the force is scaled by that. Returns a sentence
/// about each guess, and about each piece it leaves alone because it cannot deform.
pub fn fill_soft(s: &mut Season) -> Vec<String> {
    let mut notes = vec![];
    let extra = s.extra_pieces.iter_mut().flatten();
    for p in std::iter::once(&mut s.piece).chain(extra) {
        if p.soft.is_some() {
            continue;
        }
        // A season would be refused with a soft block on such a piece.
        if crate::soft::whole(p.shape.as_ref(), p.tube.as_ref(), p.radius).is_err() {
            notes.push(format!(
                "{}: it stays rigid, because its shape cannot be made into one deformable body.",
                p.id
            ));
            continue;
        }
        let (mine, kind) = form(p.shape.as_ref(), p.tube.as_ref(), p.radius);
        let apart = |q: &BenchPiece| -> f32 {
            let (theirs, other) = form(q.shape.as_ref(), q.tube.as_ref(), q.radius);
            let size: f32 = (0..3).map(|k| (mine[k] / theirs[k]).ln().abs()).sum();
            size + 0.5 * (p.mass / q.mass).ln().abs() + if kind == other { 0. } else { 2. }
        };
        let near = pieces()
            .iter()
            .min_by(|a, b| apart(&a.piece).total_cmp(&apart(&b.piece)))
            .expect("materials.json lists pieces");
        let q = &near.piece;
        let theirs = form(q.shape.as_ref(), q.tube.as_ref(), q.radius).0;
        let scale = (mine.iter().product::<f32>() / theirs.iter().product::<f32>()).powf(2. / 3.);
        // Two figures: any more would look measured.
        let force = (q.soft.squash * scale).clamp(0.5, 20_000.);
        let unit = 10f32.powf(force.log10().floor() - 1.);
        let squash = (force / unit).round() * unit;
        p.soft = Some(SoftPiece {
            squash,
            ..q.soft.clone()
        });
        let rigid = match crate::physics::soft_body(p) {
            Ok(_) => String::new(),
            Err(why) => format!(" In matches {why}."),
        };
        notes.push(format!(
            "{}: it takes about {squash} N to squash it by 10%. This is an estimate, scaled from {}, the most similar piece on file.{rigid}",
            p.id, q.name
        ));
    }
    notes
}

/// The pieces of a game as the bench takes them, so a mechanism can be tried with the piece it is
/// for, whatever the season. A piece the game gives no squash force gets one from the most similar
/// piece on file, and `estimated` says so. A piece that cannot deform as one body is left out.
pub fn of_season(s: &Season) -> Vec<PiecePreset> {
    let mut filled = s.clone();
    let notes = fill_soft(&mut filled);
    (filled.pieces().zip(s.pieces()))
        .filter_map(|(p, given)| {
            let soft = p.soft.clone()?;
            let note = notes.iter().find(|n| n.starts_with(&format!("{}:", p.id)));
            Some(PiecePreset {
                id: format!("game:{}", p.id),
                season: s.id.clone(),
                piece: BenchPiece {
                    // Told apart from the pieces on file, which carry their year.
                    name: format!("{} ({})", p.id, s.id),
                    radius: p.radius,
                    mass: p.mass,
                    friction: p.friction,
                    tube: p.tube.clone(),
                    shape: p.shape.clone(),
                    soft,
                },
                measured: "Size, mass and friction as this game defines them.".into(),
                estimated: match (given.soft.is_some(), note) {
                    (true, _) => String::new(),
                    (false, Some(n)) => n.split_once(": ").map_or(n.clone(), |x| x.1.to_string()),
                    (false, None) => "How it squashes is an estimate.".into(),
                },
            })
        })
        .collect()
}

fn tread(name: &str) -> Tread {
    treads()
        .iter()
        .find(|t| t.name == name)
        .expect("the examples use materials that are listed")
        .tread()
}
const SOFT: &str = "Compliant wheel, 35A";
const GRIP: &str = "Silicone sleeve, 30A";
const FIRM: &str = "Solid tread on a hub, 60A";
const BELT: &str = "Soft-topped conveyor belt, 40A";
/// Rough guesses for the friction of carpet, clear plastic sheet and bumper cloth.
const CARPET: f32 = 0.8;
const SHEET: f32 = 0.25;
const CLOTH: f32 = 0.5;

fn motor(name: &str, ratio: f32, volts: f32, limit: f32) -> Option<Motor> {
    Some(Motor {
        motor: name.into(),
        count: 1,
        ratio,
        volts,
        current_limit: Some(limit),
        efficiency: Some(0.9),
        on_arm: None,
    })
}
fn roller(id: &str, center: P, radius: f32, material: &str, drive: Option<Motor>) -> Roller {
    Roller {
        id: id.into(),
        center,
        radius,
        span: None,
        tread: tread(material),
        // A light tube with wheels or a sleeve on it: about 0.3 kg at two thirds of the radius.
        inertia: 0.3 * (radius * 0.67).powi(2),
        drive,
        follows: None,
        on: None,
    }
}
fn wall(id: &str, points: Vec<P>, friction: f32) -> Wall {
    Wall {
        id: id.into(),
        points,
        thickness: 0.006,
        friction,
        closed: false,
        on: None,
    }
}
/// Mechanisms to start from. Each does what its name says; tests hold them to it.
pub fn examples() -> Vec<Bench> {
    let base = |name: &str, feed: Feed, goal: Goal| Bench {
        version: 1,
        name: name.into(),
        width: 0.3,
        side_friction: SHEET,
        piece: pieces()[0].piece.clone(),
        rollers: vec![],
        belts: vec![],
        walls: vec![],
        pivots: vec![],
        floor: None,
        feed,
        goal,
        seconds: 3.,
    };
    let feed = |at: P, velocity: P, count: u32, interval: f32| Feed {
        at,
        velocity,
        count,
        interval,
        across: 0.06,
        along: 0.01,
        tilt: 0.5,
    };
    let carpet = |speed: f32| {
        Some(Floor {
            friction: CARPET,
            speed,
        })
    };

    // The robot is on the left and drives right, at the pieces.
    let over = Bench {
        floor: carpet(1.),
        walls: vec![wall(
            "bumper",
            vec![[-0.171, 0.03], [-0.171, 0.165], [-0.6, 0.165]],
            CLOTH,
        )],
        rollers: vec![
            roller(
                "front",
                [0., 0.168],
                0.03,
                GRIP,
                motor("kraken-x60", 3., -10., 60.),
            ),
            Roller {
                follows: Some(("front".into(), 1.)),
                ..roller("top", [-0.12, 0.335], 0.03, GRIP, None)
            },
        ],
        ..base(
            "Two-roller intake over the bumper",
            feed([0.3, 0.08], [0., 0.], 2, 0.4),
            Goal {
                from: [-0.42, 0.165],
                to: [-0.42, 0.5],
            },
        )
    };
    let tunnel = Bench {
        belts: vec![Belt {
            id: "belt".into(),
            from: [0., 0.],
            to: [0.6, 0.],
            radius: 0.02,
            tread: tread(BELT),
            drive: motor("neo", 5., -8., 40.),
            follows: None,
            inertia: 2e-4,
            on: None,
        }],
        walls: vec![
            wall("lead-in", vec![[-0.3, 0.015], [-0.03, 0.015]], SHEET),
            wall(
                "roof",
                vec![[-0.06, 0.2], [0.08, 0.163], [0.62, 0.163]],
                SHEET,
            ),
        ],
        ..base(
            "Belt indexer tunnel",
            feed([-0.15, 0.1], [1.5, 0.], 3, 0.25),
            Goal {
                from: [0.66, -0.1],
                to: [0.66, 0.3],
            },
        )
    };
    let arc = |from: f32, to: f32, radius: f32| -> Vec<P> {
        (0..=14)
            .map(|k| {
                let a = (from + (to - from) * k as f32 / 14.).to_radians();
                [radius * a.cos(), radius * a.sin()]
            })
            .collect()
    };
    let mut hood = vec![[-0.189, -0.3]];
    hood.extend(arc(180., 125., 0.189));
    let shooter = Bench {
        walls: vec![
            wall("hood", hood, 0.5),
            wall("guide", vec![[-0.03, -0.3], [-0.03, -0.08]], SHEET),
        ],
        rollers: vec![Roller {
            inertia: 1.5e-3,
            ..roller(
                "flywheel",
                [0., 0.],
                0.0508,
                FIRM,
                motor("kraken-x60", 1., -8., 80.),
            )
        }],
        seconds: 2.,
        ..base(
            "Hooded flywheel shooter",
            feed([-0.109, -0.2], [0., 3.], 3, 0.4),
            Goal {
                from: [-0.1, 0.45],
                to: [0.35, 0.],
            },
        )
    };
    let sprung = Bench {
        floor: carpet(1.5),
        walls: vec![wall("ramp", vec![[-0.02, 0.004], [-0.4, 0.06]], SHEET)],
        pivots: vec![Pivot {
            id: "arm".into(),
            at: [-0.2, 0.32],
            limits: [0., 0.6],
            inertia: 0.06,
            gravity: -3.,
            spring: 0.,
            preload: -4.,
            damping: 0.3,
        }],
        rollers: vec![Roller {
            on: Some("arm".into()),
            ..roller(
                "wheels",
                [0.05, 0.165],
                0.0508,
                SOFT,
                motor("neo", 5., -10., 40.),
            )
        }],
        ..base(
            "Sprung arm intake",
            feed([0.4, 0.08], [0., 0.], 2, 0.5),
            Goal {
                from: [-0.25, 0.],
                to: [-0.25, 0.3],
            },
        )
    };
    // The same tunnel with a roof that sags to half the size of the piece, and a small motor.
    let mut tight = Bench {
        name: "Indexer with a roof set too low (stalls)".into(),
        ..tunnel.clone()
    };
    tight.belts[0].drive = motor("neo-550", 2., -2.5, 40.);
    tight.walls[1].points = vec![[-0.06, 0.2], [0.08, 0.163], [0.62, 0.085]];
    tight.walls[1].friction = CLOTH;
    tight.feed.count = 1;
    vec![over, tunnel, shooter, sprung, tight]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardness_to_modulus_matches_published_values() {
        // Gent's relation puts 50A near 2.5 MPa and 70A near 5.5 MPa.
        assert!(
            (modulus(50.) / 2.45e6 - 1.).abs() < 0.03,
            "{}",
            modulus(50.)
        );
        assert!((modulus(70.) / 5.5e6 - 1.).abs() < 0.03, "{}", modulus(70.));
    }
    #[test]
    fn missing_soft_blocks_come_from_the_closest_preset_and_say_so() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/arena.json")).unwrap();
        // The 2022 cargo itself, as a season would write it.
        (s.piece.radius, s.piece.mass) = (0.1207, 0.27);
        s.piece.spawns.clear();
        let mut cube = s.piece.clone();
        cube.id = "cube".into();
        cube.shape = Some(PieceShape::Box { size: [0.3; 3] });
        cube.mass = 0.1;
        let mut given = s.piece.clone();
        given.id = "given".into();
        let own = SoftPiece {
            squash: 33.,
            damping: 0.3,
            max_squash: None,
        };
        given.soft = Some(own.clone());
        s.extra_pieces = Some(vec![cube, given]);
        let notes = fill_soft(&mut s);
        assert_eq!(notes.len(), 2, "{notes:?}");
        let preset = |id: &str| &pieces().iter().find(|p| p.id == id).unwrap().piece.soft;
        let got = |k: usize| s.piece_at(k).soft.as_ref().unwrap();
        assert_eq!(got(0).squash, preset("2022-cargo").squash);
        // A bigger cube of the same stuff, by area.
        let want = preset("2023-cube").squash * (0.3f32 / 0.2413).powi(2);
        assert!(
            (got(1).squash / want - 1.).abs() < 0.05,
            "{}",
            got(1).squash
        );
        assert_eq!(got(2).squash, own.squash);
        assert!(notes.iter().all(|n| n.contains("estimate")), "{notes:?}");
        assert!(notes[0].contains("2022"), "{notes:?}");
        s.soft_pieces = Some(true);
        s.validate().unwrap();
        assert!(fill_soft(&mut s).is_empty());
    }
    #[test]
    fn a_piece_in_two_parts_is_left_rigid_and_the_season_still_loads() {
        let mut s: Season = serde_json::from_str(include_str!("../../seasons/arena.json")).unwrap();
        let cube = |at: f32| -> Vec<[f32; 3]> {
            (0..8)
                .map(|k| [0, 1, 2].map(|c| if k >> c & 1 == 1 { 0.03 } else { -0.03 }))
                .map(|[x, y, z]| [x + at, y, z])
                .collect()
        };
        let mut two = s.piece.clone();
        (two.id, two.radius, two.soft) = ("two".into(), 0.1, None);
        two.shape = Some(PieceShape::Hull {
            parts: vec![cube(-0.1), cube(0.1)],
        });
        two.spawns.clear();
        s.extra_pieces = Some(vec![two]);
        let notes = fill_soft(&mut s);
        assert!(s.piece_at(1).soft.is_none());
        assert!(notes[1].contains("two: it stays rigid"), "{notes:?}");
        assert!(notes.iter().all(|n| !n.contains("E_")), "{notes:?}");
        s.soft_pieces = Some(true);
        s.validate().unwrap();
    }
    #[test]
    fn every_preset_can_be_used_and_says_what_is_guessed() {
        assert!(treads().len() >= 8 && pieces().len() >= 9);
        for t in treads() {
            assert!(
                t.stiffness > 1e5 && t.note.to_lowercase().contains("estimate"),
                "{}",
                t.name
            );
        }
        for p in pieces() {
            assert!(
                !p.measured.is_empty() && p.estimated.contains("estimate"),
                "{}",
                p.id
            );
            let mut b = examples()[1].clone();
            b.piece = p.piece.clone();
            // Room for the largest, and nothing to run into.
            (b.width, b.walls, b.belts) = (0.6, vec![], vec![]);
            b.rollers = vec![roller("far", [9., 9.], 0.03, SOFT, None)];
            solve::check(&b).unwrap();
            let body = solve::piece(&b, solve::SUBSTEPS).unwrap();
            let off = body.held / f64::from(p.piece.soft.squash) - 1.;
            assert!(off.abs() < 0.1, "{} takes {} N", p.id, body.held);
        }
    }
}
