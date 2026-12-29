//! Faults an independent check found in moving parts (work/agents/engine-check.md at 5c2ab84),
//! each replayed with the input that showed it. Robots are made up from boxes. The import's
//! share of them is in tests/robot_derive.rs.
use frc_sim::{cad::*, model::*, sim::*};
use serde_json::{json, Value};

fn game(name: &str) -> Season {
    let text = match name {
        "range" => include_str!("../seasons/range.json"),
        "slots" => include_str!("../seasons/slots.json"),
        "yard" => include_str!("fixtures/kit/crate-yard.json"),
        _ => include_str!("../seasons/arena.json"),
    };
    serde_json::from_str(text).unwrap()
}
fn brick(lo: V, hi: V) -> Value {
    let points: Vec<V> = (0..8)
        .map(|k| std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
        .collect();
    json!(points)
}
/// The robot with a CAD of its own size and these moving parts.
fn fitted(r: &Robot, moving: Value) -> Robot {
    let mut r = r.clone();
    r.cad = serde_json::from_value(json!({
        "id": "0123456789abcdef", "name": "Boxes", "base": r.profile.size[2], "solids": [],
        "placement": {"position": [0, 0, 0], "rotation": [0, 0, 0, 1]}, "moving": moving
    }))
    .unwrap();
    r
}
fn slide(name: &str, role: &str, axis: V, out: f32, solid: Value) -> Value {
    json!({"name": name, "kind": "Slider", "role": role, "origin": [0, 0, 0], "axis": axis,
        "stowed": 0, "extended": out, "solids": [solid]})
}
/// The checker's swing-down intake: a panel that stands in the front of the robot and swings
/// 1.5 rad forward and down about a hinge near the floor.
fn panel(r: &Robot) -> Value {
    let [l, w, h] = r.profile.size;
    json!([{"name": "Intake", "kind": "Revolute", "role": "IntakeDeploy",
        "origin": [l / 2. - 0.05, 0, 0.08 - h / 2.], "axis": [0, 1, 0], "stowed": 0, "extended": 1.5,
        "solids": [brick([l / 2. - 0.10, 0.06 - w / 2., 0.06 - h / 2.], [l / 2. - 0.01, w / 2. - 0.06, h / 2. - 0.01])]}])
}
/// One robot on a field without blocks or pieces, facing +X, driven by hand.
fn lane(name: &str, at: V, moving: Value) -> Season {
    let mut s = game(name);
    s.blocks.clear();
    s.piece.spawns.clear();
    s.robots.truncate(1);
    s.robots[0].start = at;
    s.robots[0] = fitted(&s.robots[0], moving);
    s
}
fn start(s: &Season) -> Game {
    s.validate().unwrap();
    let mut g = Game::new(s.clone(), 1, Some(0)).unwrap();
    g.sandbox().unwrap();
    g
}
fn held(intake: bool, place: bool, x: f32) -> Input {
    Input {
        x,
        intake,
        place,
        ..Input::default()
    }
}
/// How far a robot leans from upright, rad.
fn tilt(g: &Game, i: usize) -> f32 {
    let [x, y, _, _] = g.snapshot().robots[i].pose.rotation;
    (1. - 2. * (x * x + y * y)).clamp(-1., 1.).acos()
}
/// Steps the game and returns the fastest any piece moved, m/s, from its places tick to tick.
fn fastest(g: &mut Game, ticks: usize, input: Input) -> f32 {
    let mut most = 0f32;
    let mut before = g.snapshot().pieces;
    for _ in 0..ticks {
        g.step(input);
        assert!(g.conserved());
        let now = g.snapshot().pieces;
        for (a, b) in before.iter().zip(&now) {
            if let (Some(a), Some(b)) = (a, b) {
                let d = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                assert!(d.is_finite());
                most = most.max(d / 0.01);
            }
        }
        before = now;
    }
    most
}

/// A bot whose intake rides on an elevator, or on a stage on an elevator, ran out of memory or
/// panicked: its reach was worked out on a slice of the list that its `parent` pointed out of.
#[test]
fn a_bot_with_an_intake_that_rides_on_an_elevator_plays() {
    for stages in [1, 2] {
        let mut s = game("arena");
        for i in 0..s.robots.len() {
            let [l, w, h] = s.robots[i].profile.size;
            let mast = |name: &str, up: f32, parent: Option<usize>| {
                let mut m = slide(
                    name,
                    "Elevator",
                    [0., 0., 1.],
                    up,
                    brick([-0.05, -0.05, 0.1 - h / 2.], [0.05, 0.05, h / 2. - 0.02]),
                );
                if let Some(p) = parent {
                    m["parent"] = json!(p);
                }
                m
            };
            let mut list = vec![mast("Lift", 0.2, None)];
            if stages == 2 {
                list.push(mast("Stage", 0.2, Some(0)));
            }
            let mut intake = slide(
                "Intake",
                "IntakeDeploy",
                [1., 0., 0.],
                0.3,
                brick(
                    [l / 2. - 0.25, 0.06 - w / 2., 0.03 - h / 2.],
                    [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.],
                ),
            );
            intake["parent"] = json!(stages - 1);
            list.push(intake);
            s.robots[i] = fitted(&s.robots[i], json!(list));
        }
        s.validate().unwrap();
        let mut g = Game::new(s, 1, None).unwrap();
        let mut out = 0f32;
        for _ in 0..3000 {
            g.step(Input::default());
            out = out.max(g.snapshot().robots[0].moving[stages]);
        }
        assert!(g.conserved());
        assert_eq!(out, 0.3, "{stages} stages: the intake came out");
        let pickups = g.ledger.iter().filter(|e| e.kind == "Pickup").count();
        assert!(pickups > 10, "{stages} stages: {pickups} pickups");
    }
}

fn limit(s: &Season, height: f32) -> Result<(), String> {
    let mut s = s.clone();
    s.robot_limits =
        Some(serde_json::from_value(json!({"height": {"max": height, "source": "R1"}})).unwrap());
    s.validate().map_err(|e| e.to_string())
}
/// A telescope on a swinging arm is highest with the arm half way round, which the check did
/// not look at: it took what a part rides on at its two ends only.
#[test]
fn limits_count_a_parent_at_mid_travel() {
    for name in ["slots", "range"] {
        let mut s = lane(
            name,
            [1., 1., 0.],
            json!([
            {"name": "Arm", "kind": "Revolute", "role": "Arm", "origin": [0, 0, 0], "axis": [0, -1, 0],
                "stowed": 0, "extended": 3.1,
                "solids": [brick([0., -0.02, -0.02], [0.25, 0.02, 0.02])]},
            {"name": "Telescope", "kind": "Slider", "role": "Arm", "origin": [0, 0, 0], "axis": [1, 0, 0],
                "stowed": 0, "extended": 0.5, "parent": 0,
                "solids": [brick([0., -0.02, -0.02], [0.25, 0.02, 0.02])]}]),
        );
        if let Some(arm) = &mut s.robots[0].arm {
            arm.height = 0.2;
        }
        // Straight up, the telescope's tip is 0.25 + 0.5 m over the middle, which is 0.225 m up.
        let e = limit(&s, 0.9).unwrap_err();
        assert!(
            e.contains("moving/1 (Telescope) reaches 0.9") && e.contains("(R1)"),
            "{name}: {e}"
        );
        assert!(limit(&s, 0.97).is_err(), "{name}");
        limit(&s, 0.985).unwrap();
        // And in a match it does not get higher than the check said.
        let mut g = start(&s);
        let mut top = 0f32;
        for _ in 0..300 {
            g.step(held(false, true, 0.));
            let at = g.snapshot().robots[0].moving.clone();
            let cad = s.robots[0].cad.as_ref().unwrap();
            let shares: Vec<f32> = (cad.moving.iter().zip(&at))
                .map(|(m, q)| (q - m.stowed) / (m.extended - m.stowed))
                .collect();
            let pose = moving_poses(&cad.moving, &shares)[1];
            for p in cad.moving[1].solids.iter().flatten() {
                top = top.max((pose * rapier3d::na::Point3::from(*p)).z + 0.225);
            }
        }
        assert!(top > 0.7 && top < 0.985, "{name}: {top}");
    }
}
/// A hinge is highest between two of the nine positions the check used to try.
#[test]
fn limits_find_the_top_of_a_swing_exactly() {
    for name in ["slots", "range"] {
        let mut s = lane(
            name,
            [1., 1., 0.],
            json!([
            {"name": "Arm", "kind": "Revolute", "role": "Arm", "origin": [0, 0, 0], "axis": [0, -1, 0],
                "stowed": 0, "extended": 3.6,
                "solids": [brick([0., -0.02, -0.01], [0.25, 0.02, 0.01])]}]),
        );
        if let Some(arm) = &mut s.robots[0].arm {
            arm.height = 0.2;
        }
        // The far corners are 0.25 m out and 1 cm off the beam's line: 0.225 + hypot(0.25, 0.01),
        // 0.4752 m, reached at an angle none of nine even steps falls on.
        assert!(limit(&s, 0.4745).is_err(), "{name}");
        limit(&s, 0.4758).unwrap();
        let e = moving_extent(&s.robots[0].cad.as_ref().unwrap().moving, 0);
        assert!((e.top - 0.25f32.hypot(0.01)).abs() < 1e-4, "{name}: {e:?}");
    }
}

/// A name is counted in characters, and a name that is too long is told so.
#[test]
fn a_long_name_is_named_as_the_fault() {
    let name_of = |name: &str| {
        let mut s = lane(
            "range",
            [1., 1., 0.],
            json!([slide(
                name,
                "Arm",
                [0., 0., 1.],
                0.3,
                brick([-0.05, -0.05, -0.1], [0.05, 0.05, 0.1])
            )]),
        );
        s.robots[0].profile.size[2] = 0.45;
        s.validate().map_err(|e| e.to_string())
    };
    // 38 characters, 83 bytes.
    name_of(&format!("Braço pivotante {}", "臂".repeat(22))).unwrap();
    let e = name_of(&"a".repeat(65)).unwrap_err();
    assert_eq!(
        e,
        "E_CAD /robots/0/cad moving/0 has a name of 65 characters: shorten it to 64"
    );
}

/// A sliding intake whose underside is level with the robot's underside met the floor at once,
/// because a robot at rest sits about a millimetre into the carpet, and never came out.
#[test]
fn an_intake_level_with_the_floor_comes_out() {
    for (name, ticks) in [("range", 10), ("range", 100), ("slots", 15)] {
        let probe = game(name);
        let [l, w, h] = probe.robots[0].profile.size;
        let mut s = lane(
            name,
            [1., 1., 0.],
            json!([slide(
                "Intake",
                "IntakeDeploy",
                [1., 0., 0.],
                0.3,
                brick(
                    [l / 2. - 0.25, 0.06 - w / 2., -h / 2.],
                    [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.]
                )
            )]),
        );
        s.robots[0].profile.pickup_ticks = ticks;
        let radius = s.piece.radius;
        s.piece.spawns = vec![[3., 1., radius]];
        let mut g = start(&s);
        for _ in 0..150 {
            g.step(held(true, false, 0.));
        }
        assert_eq!(
            g.snapshot().robots[0].moving,
            vec![0.3],
            "{name}, {ticks} ticks"
        );
        for _ in 0..300 {
            g.step(held(true, false, 0.4));
        }
        assert_eq!(
            g.snapshot().robots[0].inventory.len(),
            1,
            "{name}, {ticks} ticks"
        );
    }
    // Lower than the carpet gives way, it is refused with what to change.
    let probe = game("range");
    let [l, w, h] = probe.robots[0].profile.size;
    let s = lane(
        "range",
        [1., 1., 0.],
        json!([slide(
            "Intake",
            "IntakeDeploy",
            [1., 0., 0.],
            0.3,
            brick(
                [l / 2. - 0.25, 0.06 - w / 2., -h / 2. - 0.015],
                [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.]
            )
        )]),
    );
    let e = s.validate().unwrap_err().to_string();
    assert!(e.contains("goes 0.015 m under the floor"), "{e}");
}

/// The way of a step was tested only at its end, so a part fast enough to clear a thin wall in
/// one tick ended on its far side.
#[test]
fn a_fast_part_does_not_step_over_a_thin_wall_or_bar() {
    // A slide of 0.6 m in one tick, and a wall 0.05 m thick 0.2 m ahead of the robot's front.
    for name in ["range", "slots"] {
        let probe = game(name);
        let [l, w, h] = probe.robots[0].profile.size;
        let mut s = lane(
            name,
            [1., 1., 0.],
            json!([slide(
                "Intake",
                "IntakeDeploy",
                [1., 0., 0.],
                0.6,
                brick(
                    [l / 2. - 0.25, 0.06 - w / 2., 0.03 - h / 2.],
                    [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.]
                )
            )]),
        );
        s.robots[0].profile.pickup_ticks = 1;
        let face = 1. + l / 2. + 0.2;
        s.blocks = serde_json::from_value(json!([{"id": "wall", "center": [face + 0.025, 1., 0.3],
            "size": [0.05, 1.5, 0.6], "pitch": 0.0}]))
        .unwrap();
        let mut g = start(&s);
        for _ in 0..50 {
            g.step(held(true, false, 0.));
        }
        let out = g.snapshot().robots[0].moving[0];
        // Its front starts 0.02 m inside the box.
        assert!(
            (0.2..=0.225).contains(&out),
            "{name}: the intake is {out} m out"
        );
    }
    // A plate 0.03 m thick on a mast that rises 0.1 m a tick, under a bar 0.04 m thick.
    for k in 0..10 {
        let probe = game("slots");
        let h = probe.robots[0].profile.size[2];
        let mut s = lane(
            "slots",
            [1., 1., 0.],
            json!([slide(
                "Mast",
                "Elevator",
                [0., 0., 1.],
                1.5,
                brick([-0.1, -0.1, h / 2. - 0.05], [0.1, 0.1, h / 2. - 0.02])
            )]),
        );
        let arm = s.robots[0].arm.as_mut().unwrap();
        (arm.place_ticks, arm.height) = (Some(30), 1.6);
        let under = 0.62 + 0.05 * k as f32;
        s.blocks = serde_json::from_value(json!([{"id": "bar", "center": [1., 1., under + 0.02],
            "size": [0.6, 0.6, 0.04], "pitch": 0.0}]))
        .unwrap();
        let mut g = start(&s);
        for _ in 0..80 {
            g.step(held(false, true, 0.));
        }
        let up = g.snapshot().robots[0].moving[0];
        // The plate's top starts 0.02 m under the robot's top.
        let room = under - (h - 0.02);
        assert!(
            up <= room + 0.005 && up > room - 0.02,
            "bar at {under}: up {up}, room {room}"
        );
    }
}

/// A swing-down intake threw soft pieces at up to 31 m/s and out of the field: the panel was
/// put at its next pose inside the piece, and the overlap came back as speed.
#[test]
fn a_swinging_intake_does_not_throw_pieces() {
    for soft in [true, false] {
        for ticks in [10, 15, 30] {
            let mut worst = 0f32;
            for k in 0..20 {
                let probe = game("range");
                let mut s = lane("range", [3., 2., 0.], panel(&probe.robots[0]));
                // A piece of a type the robot does not take: the pieces it takes pass through
                // the mouth of its intake, this one is hit by the panel.
                s.robots[0].profile.pickup_ticks = ticks;
                let mut other = s.piece.clone();
                (other.id, other.spawns) =
                    ("other".into(), vec![[3.47 + 0.015 * k as f32, 2.05, 0.09]]);
                if soft {
                    other.soft = serde_json::from_value(
                        json!({"squash": 70, "damping": 0.1, "max_squash": 0.5}),
                    )
                    .unwrap();
                    s.soft_pieces = Some(true);
                }
                s.extra_pieces = Some(vec![other]);
                let mut g = start(&s);
                fastest(&mut g, 20, Input::default());
                worst = worst.max(fastest(&mut g, 150, held(true, false, 0.)));
                assert!(
                    !g.ledger.iter().any(|e| e.kind == "Out"),
                    "soft {soft}, {ticks} ticks, ball {k}: left the field"
                );
            }
            // The panel's edge moves at up to 1.5 rad in 0.1 s on a 0.4 m radius, 6 m/s, and
            // pushes with 60 N. A piece gets no more than its speed.
            let edge = 1.5 / (ticks as f32 * 0.01) * 0.4;
            assert!(
                worst <= edge.min(3.) + 0.5,
                "soft {soft}, {ticks} ticks: {worst} m/s"
            );
        }
    }
}

/// A swing-down intake that came down on a neighbour lifted and tipped its own robot: nothing
/// but the field stopped a part, so it pushed with all the force the contact solver has.
#[test]
fn a_swinging_intake_does_not_lift_its_robot_off_a_neighbour() {
    // Two robots standing 0.02 m apart, nose to tail.
    for (name, ticks) in [("range", 50), ("range", 15), ("slots", 50)] {
        let mut s = game(name);
        s.blocks.clear();
        s.piece.spawns.clear();
        s.robots.truncate(1);
        let l = s.robots[0].profile.size[0];
        s.robots[0].start = [2., 1., 0.];
        s.robots[0] = fitted(&s.robots[0], panel(&s.robots[0]));
        s.robots[0].profile.pickup_ticks = ticks;
        let mut other = s.robots[0].clone();
        (other.id, other.start, other.cad) = ("N".into(), [2. + l + 0.02, 1., 0.], None);
        s.robots.push(other);
        let rest = s.robots[0].profile.size[2] / 2.;
        let mut g = start(&s);
        let (mut lean, mut rise) = (0f32, 0f32);
        for _ in 0..300 {
            g.step(held(true, false, 0.));
            for i in 0..2 {
                lean = lean.max(tilt(&g, i));
                rise = rise.max(g.snapshot().robots[i].pose.pos[2] - rest);
            }
        }
        assert!(
            lean < 0.03 && rise < 0.01,
            "{name}, {ticks} ticks: lean {lean}, rise {rise}"
        );
        // It stopped on the neighbour instead: not all the way down.
        let out = g.snapshot().robots[0].moving[0];
        assert!(out > 0. && out < 1.5, "{name}: {out}");
    }
}
/// The same in whole matches of six bots with swing-down intakes: no robot ends on its side,
/// and pieces leave the field no more often than without the intakes.
#[test]
fn bots_with_swinging_intakes_stay_on_their_wheels() {
    for (soft, seeds) in [(false, [1u32, 2]), (true, [4, 5])] {
        for seed in seeds {
            let play = |parts: bool| {
                let mut s = game("yard");
                s.soft_pieces = Some(soft);
                for i in 0..s.robots.len() {
                    let list = if parts {
                        panel(&s.robots[i])
                    } else {
                        json!([])
                    };
                    s.robots[i] = fitted(&s.robots[i], list);
                }
                s.validate().unwrap();
                let mut g = Game::new(s, seed, None).unwrap();
                let mut lean = 0f32;
                while !g.done() {
                    g.step(Input::default());
                    if g.snapshot().tick.is_multiple_of(25) {
                        lean = (0..6).map(|i| tilt(&g, i)).fold(lean, f32::max);
                    }
                }
                assert!(g.conserved());
                (lean, g.ledger.iter().filter(|e| e.kind == "Out").count())
            };
            let ((lean, out), (_, plain)) = (play(true), play(false));
            assert!(
                lean < 0.98,
                "soft {soft}, seed {seed}: a robot leaned {lean} rad"
            );
            assert!(
                out <= plain + 1,
                "soft {soft}, seed {seed}: {out} pieces out, {plain} without"
            );
        }
    }
}

/// With its own arm over the seat, a robot whose placement failed kept the piece every time:
/// the arm filled every spot the piece could be let go at.
#[test]
fn a_failed_placement_drops_the_piece_past_the_robots_own_arm() {
    let probe = game("slots");
    let h = probe.robots[0].profile.size[2];
    let mut arm = slide(
        "Arm",
        "Arm",
        [1., 0., 0.],
        0.45,
        // From behind the robot's middle, so it covers every spot between the seat and the robot.
        brick([-0.2, -0.05, h / 2. - 0.1], [0.3, 0.05, h / 2. - 0.02]),
    );
    arm["parent"] = json!(0);
    let mut s = lane(
        "slots",
        [3.84, 2., 0.],
        json!([
            slide(
                "Mast",
                "Elevator",
                [0., 0., 1.],
                0.5,
                brick([-0.05, -0.05, 0.1 - h / 2.], [0.05, 0.05, h / 2. - 0.02])
            ),
            arm
        ]),
    );
    s.robots[0].preload = 1;
    s.robots[0].reliability = serde_json::from_value(json!({"place_success": 0.0})).unwrap();
    let mut g = start(&s);
    let fast = fastest(&mut g, 400, held(false, true, 0.));
    let failed = g
        .ledger
        .iter()
        .filter(|e| e.kind == "Placement failed")
        .count();
    let v = g.snapshot();
    assert_eq!((failed, v.robots[0].inventory.len()), (1, 0));
    let at = v.pieces.iter().flatten().next().unwrap();
    assert!(at[2] < 0.2, "the piece lies on the floor: {at:?}");
    // It falls 0.88 m: 4.2 m/s. The arm it started in did not shoot it away.
    assert!(fast < 5., "{fast} m/s");
}

/// A real intake is open where pieces enter. The solid of a moving intake used to fill that
/// mouth: a second piece that arrived while the first was being taken in was knocked away by
/// the slab's front, and a bot scored about 8 percent less than the same robot as a box. The
/// pieces a robot takes now pass into its intake; everything else still meets it.
#[test]
fn pieces_a_robot_takes_enter_the_mouth_of_its_intake() {
    for (name, soft) in [("range", false), ("slots", false), ("range", true)] {
        let probe = game(name);
        let [l, w, h] = probe.robots[0].profile.size;
        let mut s = lane(
            name,
            [1., 1., 0.],
            json!([slide(
                "Intake",
                "IntakeDeploy",
                [1., 0., 0.],
                0.28,
                brick(
                    [l / 2. - 0.25, 0.06 - w / 2., 0.03 - h / 2.],
                    [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.]
                )
            )]),
        );
        // A long pause between pickups, and two pieces 0.25 m apart in its way.
        (
            s.robots[0].profile.pickup_ticks,
            s.robots[0].profile.capacity,
        ) = (130, 4);
        let radius = s.piece.radius;
        s.piece.spawns = vec![[2.5, 1., radius], [2.75, 1., radius]];
        if soft {
            s.piece.soft =
                serde_json::from_value(json!({"squash": 70, "damping": 0.1, "max_squash": 0.5}))
                    .unwrap();
            s.soft_pieces = Some(true);
        }
        let mut g = start(&s);
        for _ in 0..80 {
            g.step(held(true, false, 0.));
        }
        // It drives on at about 0.35 m/s, so its front passes the second piece by about 0.2 m
        // before the pause ends, less than the intake is deep. The piece is inside the intake by then and is taken from
        // there: it was never pushed ahead.
        let mut ahead = 0f32;
        for _ in 0..500 {
            g.step(held(true, false, 0.1));
            if let Some(at) = g.snapshot().pieces[1] {
                ahead = ahead.max(at[0] - 2.75);
            }
        }
        let v = g.snapshot();
        assert_eq!(v.robots[0].inventory.len(), 2, "{name}, soft {soft}");
        assert!(
            ahead < 0.02,
            "{name}, soft {soft}: the second piece was pushed {ahead} m"
        );
    }
}

/// An intake that meets a piece it does not take pushes it at its own speed. The speed used to
/// be taken from one 1 cm stretch of the way, so no intake moved such a piece faster than
/// 1 m/s and a 0.3 m slide took 32 ticks instead of 10.
#[test]
fn an_intake_pushes_a_piece_it_does_not_take_at_its_own_speed() {
    for (name, ticks) in [("range", 10), ("slots", 15)] {
        let probe = game(name);
        let [l, w, h] = probe.robots[0].profile.size;
        let mut s = lane(
            name,
            [3., 2., 0.],
            json!([slide(
                "Intake",
                "IntakeDeploy",
                [1., 0., 0.],
                0.3,
                brick(
                    [l / 2. - 0.25, 0.06 - w / 2., 0.03 - h / 2.],
                    [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.]
                )
            )]),
        );
        s.robots[0].profile.pickup_ticks = ticks;
        let mut other = s.piece.clone();
        (other.id, other.spawns) = ("other".into(), vec![[3. + l / 2. + 0.12, 2., 0.09]]);
        s.extra_pieces = Some(vec![other]);
        let mut g = start(&s);
        let mut took = 0;
        while g.snapshot().robots[0].moving[0] < 0.3 && took < 100 {
            g.step(held(true, false, 0.));
            took += 1;
        }
        // The piece is light and 60 N brings it up to speed within a tick or two.
        assert!(
            took <= ticks + 4,
            "{name}: out after {took} ticks, {ticks} asked"
        );
    }
}

/// `moving_extent` is never short of the truth and, for an arm of several hinges, close to it:
/// within 3 mm for a link on two hinges and 4 cm for one on three, where it was 14 cm.
#[test]
fn the_reach_of_a_part_on_several_hinges_is_close() {
    let link = |name: &str, at: f32, travel: f32, parent: Option<usize>| {
        let mut m = json!({"name": name, "kind": "Revolute", "role": "Arm", "origin": [at, 0, 0],
            "axis": [0, -1, 0], "stowed": 0, "extended": travel,
            "solids": [brick([at, -0.1, -0.02], [at + 0.25, 0.1, 0.02])]});
        if let Some(p) = parent {
            m["parent"] = json!(p);
        }
        m
    };
    let list: Vec<CadMoving> = serde_json::from_value(json!([
        link("Shoulder", 0., 1.6, None),
        link("Elbow", 0.25, 2.4, Some(0)),
        link("Wrist", 0.5, 2.4, Some(1)),
        link("Finger", 0.75, 2.4, Some(2)),
    ]))
    .unwrap();
    for (k, close) in [(0, 0.0005), (1, 0.002), (2, 0.003), (3, 0.04)] {
        let e = moving_extent(&list, k);
        // The truth from a grid of 25 positions of every joint below and at the part.
        let n = 24usize;
        let (mut x, mut top, mut low) = (0f32, f32::MIN, f32::MAX);
        for combo in 0..(n + 1).pow(k as u32 + 1) {
            let mut shares = vec![0.; 4];
            let mut c = combo;
            for share in shares.iter_mut().take(k + 1) {
                *share = (c % (n + 1)) as f32 / n as f32;
                c /= n + 1;
            }
            let pose = moving_poses(&list, &shares)[k];
            for p in list[k].solids.iter().flatten() {
                let v = pose * rapier3d::na::Point3::from(*p);
                (x, top, low) = (x.max(v.x.abs()), top.max(v.z), low.min(v.z));
            }
        }
        assert!(
            e.x >= x && e.top >= top && e.low <= low,
            "part {k}: short of the truth"
        );
        // The grid itself misses up to 0.75 m (1 - cos(0.05)), 1 mm, per joint.
        let off = (e.x - x).max(e.top - top).max(low - e.low);
        assert!(
            off <= close + 0.001 * (k + 1) as f32,
            "part {k}: {off} m too large"
        );
        assert!(e.slack <= close, "part {k}: slack {}", e.slack);
    }
}

/// Intakes of three shapes for the tests below: a slab that slides out, the swing-down panel,
/// and a frame of two plates and a bar that swings down.
fn intakes(r: &Robot) -> [(&'static str, Value); 3] {
    let [l, w, h] = r.profile.size;
    let slab = slide(
        "Intake",
        "IntakeDeploy",
        [1., 0., 0.],
        0.3,
        brick(
            [l / 2. - 0.25, 0.06 - w / 2., 0.03 - h / 2.],
            [l / 2. - 0.02, w / 2. - 0.06, 0.15 - h / 2.],
        ),
    );
    let (x0, x1, z0, z1) = (l / 2. - 0.08, l / 2. - 0.02, 0.09 - h / 2., h / 2. - 0.02);
    let frame = json!([{"name": "Intake", "kind": "Revolute", "role": "IntakeDeploy",
        "origin": [l / 2. - 0.05, 0, 0.11 - h / 2.], "axis": [0, 1, 0], "stowed": 0, "extended": 1.2,
        "solids": [brick([x0, 0.06 - w / 2., z0], [x1, 0.07 - w / 2., z1]),
            brick([x0, w / 2. - 0.07, z0], [x1, w / 2. - 0.06, z1]),
            brick([x0, 0.06 - w / 2., z1 - 0.04], [x1, w / 2. - 0.06, z1])]}]);
    [
        ("slide", json!([slab])),
        ("panel", panel(r)),
        ("frame", frame),
    ]
}
/// An intake on a hinge that has stopped is held by its motor, not welded: a robot that drives on
/// pushes it back in. The force limit used to count only while the part moved, so a robot at
/// full speed was stopped by its own intake well short of the wall.
#[test]
fn a_stopped_intake_gives_way_to_more_than_its_force() {
    for (name, wall) in [("range", 10.), ("slots", 6.)] {
        let l = game(name).robots[0].profile.size[0];
        let run = |moving: Value| {
            let s = lane(name, [wall - 2., 2., 0.], moving);
            let mut g = start(&s);
            for _ in 0..60 {
                g.step(held(true, false, 0.));
            }
            let mut arrived = None;
            for t in 0..400 {
                g.step(held(true, false, 1.));
                if g.snapshot().robots[0].pose.pos[0] + l / 2. > wall - 0.02 {
                    arrived = arrived.or(Some(t));
                }
            }
            (arrived, g)
        };
        let frame = intakes(&game(name).robots[0])[2].1.clone();
        let (plain, _) = run(json!([]));
        let (with, g) = run(frame);
        let (plain, with) = (plain.unwrap(), with.expect("the bumper reaches the wall"));
        // 60 N over the 0.3 m it is pressed back takes about 20 J of the robot's 300.
        assert!(
            with <= plain + 10,
            "{name}: {with} ticks, {plain} without the intake"
        );
        let at = g.snapshot().robots[0].moving[0];
        assert!(at < 0.3, "{name}: folded in against the wall, at {at} rad");
    }
}
/// The bump of a light piece is less than the motor holds.
#[test]
fn an_intake_that_is_out_holds_against_a_light_piece() {
    for name in ["range", "slots"] {
        let probe = game(name);
        for (shape, list) in intakes(&probe.robots[0]) {
            let mut s = lane(name, [2., 2., 0.], list);
            let l = s.robots[0].profile.size[0];
            let mut other = s.piece.clone();
            (other.id, other.spawns) = ("other".into(), vec![[2. + l / 2. + 0.9, 2., 0.09]]);
            s.extra_pieces = Some(vec![other]);
            let full = s.robots[0].cad.as_ref().unwrap().moving[0].extended;
            let mut g = start(&s);
            let mut least = full;
            for t in 0..300 {
                g.step(held(true, false, if t < 100 { 0. } else { 0.2 }));
                if t > 80 {
                    least = least.min(g.snapshot().robots[0].moving[0]);
                }
            }
            let x = g.snapshot().pieces.iter().flatten().last().unwrap()[0];
            assert!(
                x > 2. + l / 2. + 0.95,
                "{name}, {shape}: it met the piece, at {x}"
            );
            assert!(least > full - 0.02, "{name}, {shape}: {least} of {full}");
        }
    }
}
/// A robot that drives at a low step with its intake coming down on it ends with its wheels on
/// the floor. It used to climb over its own intake and stay there, up to 0.29 rad up: a part that
/// has stopped was as rigid as the chassis. At full speed it may nod when the end of the intake
/// meets the step, by up to 0.11 rad here, because a push along the plate does not fold it.
#[test]
fn a_robot_does_not_climb_over_its_own_intake() {
    for name in ["range", "slots"] {
        let run = |list: &Value, h: f32, gap: f32| {
            let mut s = lane(name, [2., 2., 0.], list.clone());
            let face = 2. + s.robots[0].profile.size[0] / 2. + gap;
            s.blocks =
                serde_json::from_value(json!([{"id": "step", "center": [face + 0.15, 2., h / 2.],
                "size": [0.3, 1.0, h], "pitch": 0.0}]))
                .unwrap();
            let mut g = start(&s);
            let mut lean = 0f32;
            for t in 0..400 {
                g.step(held(true, false, if t < 30 { 0. } else { 1. }));
                lean = lean.max(tilt(&g, 0));
            }
            (lean, tilt(&g, 0))
        };
        for (shape, list) in intakes(&game(name).robots[0]) {
            for h in [0.1, 0.2, 0.25, 0.3] {
                for gap in [0.1, 0.15, 0.2, 0.25] {
                    let (plain, with) = (run(&json!([]), h, gap), run(&list, h, gap));
                    assert!(
                        with.0 < plain.0 + 0.15 && with.1 < 0.03,
                        "{name}, {shape}, step {h} m high {gap} m ahead: most and last {with:?} rad, {plain:?} without"
                    );
                }
            }
        }
    }
}
/// Five of 272 whole matches with swing-down intakes ended with a robot on its side at 456c94a,
/// none without intakes. These are four of the five. In the fifth (soft pieces, seed 44) a robot
/// still ends there: a neighbour's level intake slides under it while it stands on a soft ball.
#[test]
fn no_robot_ends_on_its_side_in_the_matches_where_one_did() {
    // Soft pieces, each robot kept to one piece type, seed.
    let found = [
        (false, true, 65),
        (true, false, 32),
        (true, false, 46),
        (true, true, 41),
    ];
    for (soft, one, seed) in found {
        let mut s = game("yard");
        s.soft_pieces = Some(soft);
        for i in 0..s.robots.len() {
            s.robots[i] = fitted(&s.robots[i], panel(&s.robots[i]));
            if one {
                let kind = ["ball", "crate"][i % 2];
                s.robots[i].allowed_pieces = Some(vec![kind.into()]);
                if kind != "ball" {
                    s.robots[i].preload = 0;
                    s.robots[i].preload_type = None;
                }
            }
        }
        s.validate().unwrap();
        let mut g = Game::new(s, seed, None).unwrap();
        let mut lean = 0f32;
        while !g.done() {
            g.step(Input::default());
            if g.snapshot().tick.is_multiple_of(25) {
                lean = (0..6).map(|i| tilt(&g, i)).fold(lean, f32::max);
            }
        }
        assert!(
            lean < 0.98,
            "soft {soft}, one type {one}, seed {seed}: a robot leaned {lean} rad"
        );
    }
}
