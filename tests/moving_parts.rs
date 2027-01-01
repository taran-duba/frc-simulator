//! Moving parts of a CAD robot collide where they are (`Robot.cad.moving`). Every robot here is
//! made up from boxes so the right answers are known: an intake that slides 0.3 m out of the
//! front and a mast that slides 0.5 m up. Shown on two bundled games with different pieces and
//! robots: the range (a shooter, balls) and the slots (an arm robot, orbs), and with bots on
//! the arena.
use frc_sim::{cad::*, model::*, sim::*};
use serde_json::json;

const OUT: f32 = 0.3;
const UP: f32 = 0.5;
const LANE: f32 = 1.;

fn game(name: &str) -> Season {
    let text = match name {
        "range" => include_str!("../seasons/range.json"),
        "slots" => include_str!("../seasons/slots.json"),
        _ => include_str!("../seasons/arena.json"),
    };
    serde_json::from_str(text).unwrap()
}
fn brick(lo: V, hi: V) -> Vec<V> {
    (0..8)
        .map(|k| std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
        .collect()
}
/// The robot with a CAD of its own size and, when asked, the two moving parts.
fn fitted(r: &Robot, parts: bool) -> Robot {
    let [l, w, h] = r.profile.size;
    let mut r = r.clone();
    let slide = |name: &str, role, axis, extended, solid| CadMoving {
        name: name.into(),
        kind: JointKind::Slider,
        role,
        origin: [0.; 3],
        axis,
        stowed: 0.,
        extended,
        parent: None,
        joint: None,
        solids: vec![solid],
    };
    r.cad = Some(RobotCad {
        id: "0123456789abcdef".into(),
        name: "Boxes".into(),
        placement: Placement::default(),
        base: h,
        solids: vec![],
        inertia: None,
        joints: vec![],
        hidden: vec![],
        moving: if parts {
            vec![
                slide(
                    "Intake",
                    JointRole::IntakeDeploy,
                    [1., 0., 0.],
                    OUT,
                    brick(
                        [l / 2. - 0.25, 0.06 - w / 2., 0.03 - h / 2.],
                        [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.],
                    ),
                ),
                slide(
                    "Mast",
                    JointRole::Elevator,
                    [0., 0., 1.],
                    UP,
                    brick([-0.05, -0.05, 0.1 - h / 2.], [0.05, 0.05, h / 2. - 0.02]),
                ),
            ]
        } else {
            vec![]
        },
    });
    r
}
/// A field without blocks or pieces and one robot facing along +X, 1 m from the side wall and
/// clear of the game's own goals, driven by hand.
fn lane(name: &str, parts: bool, blocks: serde_json::Value) -> Season {
    let mut s = game(name);
    s.blocks = serde_json::from_value(blocks).unwrap();
    s.piece.spawns.clear();
    s.robots.truncate(1);
    s.robots[0].start = [1., LANE, 0.];
    s.robots[0] = fitted(&s.robots[0], parts);
    s.validate().unwrap();
    s
}
fn start(s: &Season) -> Game {
    let mut g = Game::new(s.clone(), 1, Some(0)).unwrap();
    g.sandbox().unwrap();
    g
}
fn run(g: &mut Game, ticks: usize, input: Input) {
    for _ in 0..ticks {
        g.step(input);
        assert!(g.conserved());
    }
}
fn x_of(g: &Game) -> f32 {
    g.snapshot().robots[0].pose.pos[0]
}
fn parts_of(g: &Game) -> Vec<f32> {
    g.snapshot().robots[0].moving.clone()
}
fn ahead(intake: bool, place: bool) -> Input {
    Input {
        x: 1.,
        intake,
        place,
        ..Input::default()
    }
}

/// Driving at the far wall with the intake out, the robot stops with its chassis the intake's
/// length short of where it stops with the intake in. Without the list the intake is only a
/// number and the chassis reaches the wall either way.
#[test]
fn an_extended_intake_meets_the_wall_before_the_chassis_does() {
    for name in ["range", "slots"] {
        let reach = |parts: bool, intake: bool| {
            let s = lane(name, parts, json!([]));
            let mut g = start(&s);
            run(&mut g, 600, ahead(intake, false));
            (
                x_of(&g),
                parts_of(&g),
                s.field[0] - s.robots[0].profile.size[0] / 2.,
            )
        };
        let (stowed, at, wall) = reach(true, false);
        assert!((stowed - wall).abs() < 0.03, "{name}: {stowed} of {wall}");
        assert_eq!(at, vec![0., 0.], "{name}: nothing asked for, nothing out");
        let (out, at, _) = reach(true, true);
        assert!(
            (stowed - out - OUT).abs() < 0.03,
            "{name}: stopped at {out} with the intake out and {stowed} with it in"
        );
        assert_eq!(at, vec![OUT, 0.], "{name}");
        let (plain, at, _) = reach(false, true);
        assert!((plain - wall).abs() < 0.03, "{name}: {plain}");
        assert!(at.is_empty(), "{name}: no list, no joint state");
    }
}

/// A robot already against the wall cannot put its intake through it: the intake stays in, and
/// the robot is not thrown back. It goes out once there is room.
#[test]
fn an_intake_with_a_wall_in_the_way_is_blocked_until_there_is_room() {
    for name in ["range", "slots"] {
        let s = lane(name, true, json!([]));
        let mut g = start(&s);
        run(&mut g, 600, ahead(false, false));
        let before = x_of(&g);
        run(&mut g, 200, ahead(true, false));
        let at = parts_of(&g);
        // Its front stands 0.02 m inside the box, so that much it can move.
        assert!(
            at[0] < 0.05,
            "{name}: the intake went {} m into the wall",
            at[0]
        );
        assert!(
            (x_of(&g) - before).abs() < 0.02,
            "{name}: {before} to {}",
            x_of(&g)
        );
        let back = Input {
            x: -1.,
            intake: true,
            ..Input::default()
        };
        run(&mut g, 150, back);
        assert_eq!(parts_of(&g)[0], OUT, "{name}: room now");
    }
}

/// A bar across the lane, 0.4 m deep, higher than the robot and lower than its raised mast. With the mast
/// up the robot stops at the bar; lowered, it passes. A mast asked up under the bar rises until it touches it.
#[test]
fn a_raised_mast_stops_at_a_bar_that_a_lowered_one_passes() {
    for name in ["range", "slots"] {
        let probe = game(name);
        let h = probe.robots[0].profile.size[2];
        let (bar, width) = (3., probe.field[1]);
        let blocks = json!([{"id": "bar", "center": [bar, width / 2., h + 0.25],
            "size": [0.4, width - 0.4, 0.1], "pitch": 0.0}]);
        // Up before the bar: stopped by it. The mast meets the bar's near face and the wheels
        // push on a little under it, so the robot leans back against the bar. (At walking
        // pace: a rigid mast driven into a rigid bar at full speed tips the robot over.)
        let s = lane(name, true, blocks.clone());
        let mut g = start(&s);
        let slow = |place: bool| Input {
            x: 0.4,
            place,
            ..Input::default()
        };
        run(&mut g, 600, slow(true));
        assert_eq!(parts_of(&g), vec![0., UP], "{name}");
        let x = x_of(&g);
        assert!((bar - 0.45..bar).contains(&x), "{name}: stopped at {x}");
        // Lowered, it goes on under the bar.
        run(&mut g, 400, slow(false));
        assert_eq!(parts_of(&g), vec![0., 0.], "{name}");
        assert!(x_of(&g) > bar + 1., "{name}: {}", x_of(&g));
        // Asked up while standing under the bar, the mast stops at it and the robot stays put.
        let mut g = start(&s);
        while x_of(&g) < bar - 0.1 {
            run(&mut g, 1, slow(false));
        }
        let hold = Input {
            place: true,
            ..Input::default()
        };
        run(&mut g, 300, hold);
        let (up, z) = (parts_of(&g)[1], g.snapshot().robots[0].pose.pos[2]);
        // The bar's underside is 0.22 m over the top of the lowered mast.
        assert!((0.2..0.225).contains(&up), "{name}: the mast rose {up} m");
        assert!((z - h / 2.).abs() < 0.02, "{name}: pushed to {z}");
        // Without the list the same robot holds place and drives straight under.
        let s = lane(name, false, blocks);
        let mut g = start(&s);
        run(&mut g, 1000, slow(true));
        assert!(x_of(&g) > bar + 1., "{name}");
    }
}

/// The intake takes a piece where its front is, not at the reach the profile states: a piece
/// lying further out than the folded intake is left until the intake is out.
#[test]
fn the_intake_collects_where_it_is() {
    for name in ["range", "slots"] {
        let mut s = lane(name, true, json!([]));
        let r = &s.robots[0];
        let (front, radius) = (1. + r.profile.size[0] / 2., s.piece.radius);
        // Within the 0.28 m the profile states, and beyond a touch of the folded intake.
        s.piece.spawns = vec![[front + radius + 0.1, LANE, radius]];
        s.validate().unwrap();
        let mut g = start(&s);
        let held = |g: &Game| g.snapshot().robots[0].inventory.len();
        run(&mut g, 2, Input::default());
        assert_eq!(held(&g), 0);
        let intake = Input {
            intake: true,
            ..Input::default()
        };
        // The intake needs pickup_ticks to come out, and pushes the piece along as it does.
        run(&mut g, 3, intake);
        assert_eq!(held(&g), 0, "{name}: taken by an intake still folded in");
        run(&mut g, 60, intake);
        assert_eq!(held(&g), 1, "{name}");
    }
}

/// A piece the robot may not take is pushed along by the front of the extended intake, rigid
/// or soft: it stays ahead of where the intake is, not of where the box ends.
#[test]
fn an_extended_intake_pushes_a_piece_it_cannot_take() {
    for (name, soft) in [
        ("range", false),
        ("range", true),
        ("slots", false),
        ("slots", true),
    ] {
        let mut s = lane(name, true, json!([]));
        let (front, radius) = (s.robots[0].profile.size[0] / 2., s.piece.radius);
        // A second piece type: a robot takes only the first unless it is allowed more.
        let mut other = s.piece.clone();
        (other.id, other.spawns) = ("other".into(), vec![[3., LANE, radius]]);
        if soft {
            other.soft =
                serde_json::from_value(json!({"squash": 70, "damping": 0.1, "max_squash": 0.5}))
                    .unwrap();
            s.soft_pieces = Some(true);
        }
        s.extra_pieces = Some(vec![other]);
        s.validate().unwrap();
        let mut g = start(&s);
        let slow = Input {
            x: 0.3,
            intake: true,
            ..Input::default()
        };
        run(&mut g, 300, slow);
        let v = g.snapshot();
        let gap = v.pieces.iter().flatten().next().unwrap()[0] - v.robots[0].pose.pos[0];
        assert!(v.robots[0].pose.pos[0] > 3.2 && v.robots[0].inventory.is_empty());
        assert!(
            gap > front + OUT + radius * 0.6,
            "{name}, soft {soft}: the piece is {gap} m ahead of the middle"
        );
    }
}

fn arena(parts: bool) -> Season {
    let mut s = game("arena");
    for i in 0..s.robots.len() {
        s.robots[i] = fitted(&s.robots[i], parts);
    }
    s.validate().unwrap();
    s
}
/// Six bots with moving intakes and masts play a whole match twice, the same to the last event
/// and pose, and they go on collecting and scoring.
#[test]
fn a_match_with_moving_parts_repeats_and_the_bots_keep_playing() {
    let s = arena(true);
    let play = || {
        let mut g = Game::new(s.clone(), 7, None).unwrap();
        let mut out = 0f32;
        while !g.done() {
            g.step(Input::default());
            if g.snapshot().tick.is_multiple_of(20) {
                out = (g.snapshot().robots.iter()).fold(out, |m, r| m.max(r.moving[0]));
            }
        }
        assert!(g.conserved());
        (g, out)
    };
    let ((a, out), (b, _)) = (play(), play());
    assert_eq!(a.ledger, b.ledger);
    assert_eq!(
        serde_json::to_string(&a.snapshot()).unwrap(),
        serde_json::to_string(&b.snapshot()).unwrap()
    );
    assert_eq!(out, OUT, "the intakes came out");
    let count = |kind: &str| a.ledger.iter().filter(|e| e.kind.starts_with(kind)).count();
    assert!(
        count("Pickup") > 100 && count("Entry") > 100,
        "{}",
        count("Pickup")
    );
}

/// A robot without the list is the robot it was: its snapshot carries no joint state, and the
/// season reads back the same with an empty list written out.
#[test]
fn a_robot_without_the_list_is_unchanged() {
    let s = arena(false);
    let text = serde_json::to_string(&s).unwrap();
    assert!(!text.contains("\"moving\""));
    let mut g = Game::new(s.clone(), 3, None).unwrap();
    let mut written: serde_json::Value = serde_json::from_str(&text).unwrap();
    for r in written["robots"].as_array_mut().unwrap() {
        r["cad"]["moving"] = json!([]);
    }
    let mut h = Game::new(serde_json::from_value(written).unwrap(), 3, None).unwrap();
    for _ in 0..3000 {
        g.step(Input::default());
        h.step(Input::default());
    }
    assert_eq!(g.ledger, h.ledger);
    assert!(!serde_json::to_string(&g.snapshot())
        .unwrap()
        .contains("\"moving\""));
}

/// What the validator says about a list that cannot be right, with what to change.
#[test]
fn a_moving_part_that_cannot_be_right_is_refused_with_what_to_change() {
    let s = lane("range", true, json!([]));
    let broken = |edit: &dyn Fn(&mut Season)| {
        let mut s = s.clone();
        edit(&mut s);
        s.validate().unwrap_err().to_string()
    };
    fn parts(s: &mut Season) -> &mut Vec<CadMoving> {
        &mut s.robots[0].cad.as_mut().unwrap().moving
    }
    let e = broken(&|s| parts(s)[0].stowed = 0.2);
    assert!(
        e.starts_with("E_CAD /robots/0/cad moving/0 (Intake) is outside the robot's size")
            && e.contains("set `stowed`"),
        "{e}"
    );
    let e = broken(&|s| parts(s)[0].role = JointRole::Hood);
    assert!(
        e.contains("does not move in a match: use IntakeDeploy, Elevator, Arm or Climber"),
        "{e}"
    );
    let e = broken(&|s| parts(s)[0].extended = 2.5);
    assert!(
        e.contains("reaches 2.480 m past the robot's box") && e.contains("at most 2 m"),
        "{e}"
    );
    let e = broken(&|s| parts(s)[1].extended = -0.3);
    assert!(
        e.contains("moving/1 (Mast) goes 0.200 m under the floor"),
        "{e}"
    );
    let e = broken(&|s| parts(s)[1].parent = Some(1));
    assert!(e.contains("parent must be an earlier moving entry"), "{e}");
    // A season that declares limits holds the moving parts to them, by its own rule numbers.
    let limits = |s: &mut Season, v: serde_json::Value| {
        s.robot_limits = Some(serde_json::from_value(v).unwrap())
    };
    let e = broken(&|s| limits(s, json!({"extension": {"max": 0.3, "source": "R105"}})));
    assert!(
        e.contains("reaches 0.280 m past the robot's box when extended and this game allows 0.217 m past the bumpers (R105)")
            && e.contains("shorten its travel"),
        "{e}"
    );
    let e = broken(&|s| limits(s, json!({"height": {"max": 0.8, "source": "R104"}})));
    assert!(
        e.contains("moving/1 (Mast) reaches 0.930 m above the floor")
            && e.contains("0.800 m (R104)"),
        "{e}"
    );
    let mut fine = s.clone();
    limits(
        &mut fine,
        json!({"extension": {"max": 0.4, "source": "R105"}, "height": {"max": 1.0, "source": "R104"}}),
    );
    fine.validate().unwrap();
}
