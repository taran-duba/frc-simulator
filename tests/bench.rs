//! The mechanism bench against results that can be worked out by hand, and its own promises:
//! nothing gains energy for free, nothing blows up, and the same seed gives the same trial.
use frc_sim::bench::{report::Stage, solve::*, *};
use frc_sim::cad::Basis;
use frc_sim::model::{PieceShape, Robot, Season, Tube};
use frc_sim::sim::random;
use frc_sim::soft::{Body, Touch, Turn, V3};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn soft(squash: f32) -> SoftPiece {
    SoftPiece {
        squash,
        damping: 0.1,
        max_squash: None,
    }
}
fn ball() -> BenchPiece {
    BenchPiece {
        name: "ball".into(),
        radius: 0.075,
        mass: 0.2,
        friction: 1.,
        tube: None,
        shape: None,
        soft: soft(60.),
    }
}
fn block(size: [f32; 3], mass: f32) -> BenchPiece {
    BenchPiece {
        name: "block".into(),
        radius: size[0].min(size[1]) / 2.,
        mass,
        shape: Some(PieceShape::Box { size }),
        soft: soft(200.),
        ..ball()
    }
}
fn tread() -> Tread {
    Tread {
        material: "test".into(),
        depth: 0.006,
        stiffness: 3e8,
        friction: 1.,
    }
}
fn motor(volts: f32, ratio: f32, limit: Option<f32>) -> Option<Motor> {
    Some(Motor {
        motor: "neo".into(),
        count: 1,
        ratio,
        volts,
        current_limit: limit,
        efficiency: Some(1.),
    })
}
fn roller(id: &str, center: P, radius: f32, drive: Option<Motor>) -> Roller {
    Roller {
        id: id.into(),
        center,
        radius,
        span: None,
        tread: tread(),
        inertia: 1e-4,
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
/// A bench with nothing in it: the goal is far overhead.
fn empty(piece: BenchPiece, at: P, velocity: P) -> Bench {
    Bench {
        version: 1,
        name: "test".into(),
        width: 0.5,
        side_friction: 0.,
        piece,
        rollers: vec![],
        belts: vec![],
        walls: vec![],
        pivots: vec![],
        floor: None,
        feed: Feed {
            at,
            velocity,
            count: 1,
            interval: 0.,
            across: 0.,
            along: 0.,
            tilt: 0.,
        },
        goal: Goal {
            from: [-9., 9.],
            to: [9., 9.],
        },
        seconds: 5.,
    }
}
fn run(b: &Bench, seconds: f64) -> Run {
    let mut r = Run::new(b, 1).unwrap();
    while r.time() < seconds - 1e-6 && !r.done() {
        r.step();
    }
    r
}

#[test]
fn a_squashed_piece_pushes_back_with_its_declared_force() {
    let cone = PieceShape::Frustum {
        height: 0.33,
        top_radius: 0.02,
    };
    let egg = PieceShape::Ellipsoid {
        size: [0.28, 0.17, 0.17],
    };
    let cube = PieceShape::Box { size: [0.24; 3] };
    let pipe = Tube {
        length: 0.3,
        bore: 0.05,
    };
    let ring = Tube {
        length: 0.05,
        bore: 0.127,
    };
    for (shape, tube, radius, mass, force) in [
        (None, None, 0.075, 0.2, 60.),
        (None, None, 0.2, 0.7, 40.),
        (Some(&cone), None, 0.1, 0.65, 100.),
        (Some(&egg), None, 0.085, 0.3, 80.),
        (Some(&cube), None, 0.12, 1.5, 150.),
        (None, Some(&pipe), 0.057, 0.6, 2000.),
        (None, Some(&ring), 0.178, 0.235, 100.),
    ] {
        let h = 0.01 / SUBSTEPS as f64;
        let mut b = Body::new(shape, tube, radius, mass, &soft(force), h).unwrap();
        // Not the calibration's own test: this one closes evenly and slower, on a body that was
        // moved and turned first. The plates are frictionless, which is how `squash` is defined:
        // grip on a flat face stops it spreading and makes a thin ring up to 30 % stiffer.
        let turn = Turn::from_euler_angles(0.3, -0.7, 1.1);
        b.place(V3::new(1., 2., 3.), turn, V3::zeros(), V3::zeros());
        let axis = turn * squeeze(shape, tube);
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..b.mesh.skin.len() {
            let at = b.point(i).dot(&axis);
            (low, high) = (low.min(at), high.max(at));
        }
        let size = high - low;
        let (mut below, mut above) = (0., 0.);
        for k in 0..2400 {
            let travel = 0.05 * size * (f64::from(k) / 800.).min(1.);
            b.advance(&V3::zeros());
            // A cone would tip over between plates; hold its attitude.
            let (c, v, w) = b.motion();
            for (x, u) in b.x.iter().zip(&mut b.v) {
                *u -= v + w.cross(&(x - c));
            }
            let mut push = |sign: f64, level: f64| {
                b.press(&V3::zeros(), |p, _| {
                    Some(Touch {
                        gap: sign * (p.dot(&axis) - level),
                        normal: axis * sign,
                        velocity: V3::zeros(),
                        friction: 0.,
                        layer: None,
                    })
                })
                .impulse
                .dot(&axis)
                    / h
            };
            let (p, q) = (push(1., low + travel), push(-1., high - travel));
            b.settle();
            if k >= 2000 {
                below -= p / 400.;
                above += q / 400.;
            }
        }
        println!("{shape:?} {tube:?}: {below:.1} and {above:.1} N for {force}");
        assert!((below / above - 1.).abs() < 0.02, "{below} {above}");
        assert!(
            (below / f64::from(force) - 1.).abs() < 0.1,
            "{shape:?} {tube:?}: {below} N, declared {force}"
        );
    }
}
fn squeeze(shape: Option<&PieceShape>, tube: Option<&Tube>) -> V3 {
    match (shape, tube) {
        (Some(PieceShape::Ellipsoid { .. }), _) => V3::y(),
        (_, Some(t)) if t.length < 0.1 => V3::z(),
        // Round shapes are built from flats, so the force varies with the direction round the
        // axis, by up to a fifth for a cone's thin rim. This is a middling one.
        (Some(PieceShape::Frustum { .. }), _) | (_, Some(_)) => {
            let angle = std::f64::consts::PI / 24.;
            V3::new(angle.cos(), angle.sin(), 0.)
        }
        _ => V3::x(),
    }
}

#[test]
fn a_free_piece_falls_at_g_and_spins_forever() {
    let b = empty(ball(), [0., 5.], [1.5, 2.]);
    let mut r = Run::new(&b, 1).unwrap();
    for _ in 0..50 {
        r.step();
    }
    let (c, v, _) = r.motion(0).unwrap();
    assert!((v.z - (2. - 9.81 * 0.5)).abs() < 1e-6, "{v}");
    assert!((c.x - 0.75).abs() < 1e-6);
    // The step is first order in time: half a substep of g over the flight.
    assert!((c.z - (5. + 1. - 9.81 * 0.125)).abs() < 1e-3, "{c}");
    // Solved in full, not as a rigid body: spin and energy.
    let h = 0.01 / SUBSTEPS as f64;
    let mut b = Body::new(None, None, 0.075, 0.2, &soft(60.), h).unwrap();
    b.place(
        V3::zeros(),
        Turn::identity(),
        V3::new(3., 0., 0.),
        V3::new(20., 60., -30.),
    );
    let (_, p0, l0) = b.momentum();
    let e0 = b.kinetic() + b.elastic();
    for _ in 0..4000 {
        b.advance(&V3::zeros());
        b.settle();
    }
    let (c, p, l) = b.momentum();
    println!(
        "momentum off by {:.1e}, angular by {:.1e}, energy {e0:.4} to {:.4}",
        (p - p0).norm() / p0.norm(),
        (l - l0).norm() / l0.norm(),
        b.kinetic() + b.elastic()
    );
    assert!((p - p0).norm() < 1e-4 * p0.norm());
    assert!((l - l0).norm() < 1e-3 * l0.norm());
    assert!((c.x - 3.).abs() < 1e-3);
    assert!(b.kinetic() + b.elastic() < e0 * 1.001);
}

#[test]
fn a_sliding_ball_ends_up_rolling_straight_at_five_sevenths() {
    let mut b = empty(ball(), [-2., 0.0755], [3., 0.]);
    b.floor = Some(Floor {
        friction: 0.25,
        speed: 0.,
    });
    b.goal = Goal {
        from: [8., 0.],
        to: [8., 1.],
    };
    let r = run(&b, 1.);
    let (c, v, w) = r.motion(0).unwrap();
    println!(
        "rolls at {:.3} m/s, spin {:.2}, sideways {:.4} m",
        v.x, w.y, c.y
    );
    // The textbook result for a solid sphere, whatever the friction. A soft one loses a little
    // more to rolling.
    assert!((v.x / (3. * 5. / 7.) - 1.).abs() < 0.05, "{v}");
    assert!((w.y * 0.075 / v.x - 1.).abs() < 0.05, "{w}");
    assert!(c.y.abs() < 0.01, "{c}");
}

#[test]
fn a_sliding_block_slows_at_friction_times_g() {
    let mut b = empty(block([0.2, 0.2, 0.1], 1.), [0., 0.0505], [2., 0.]);
    // Friction pairs combine as the geometric mean: sqrt(1 * 0.09) = 0.3.
    b.floor = Some(Floor {
        friction: 0.09,
        speed: 0.,
    });
    let r = run(&b, 0.4);
    let v = r.motion(0).unwrap().1;
    println!("{:.3} m/s, expected {:.3}", v.x, 2. - 0.3 * 9.81 * 0.4);
    assert!((v.x - (2. - 0.3 * 9.81 * 0.4)).abs() < 0.03, "{v}");
}

#[test]
fn a_tread_sinks_under_a_weight_by_its_stiffness() {
    let mut b = empty(block([0.1, 0.1, 0.1], 2.), [0., 0.0801], [0., 0.]);
    b.piece.soft = soft(3000.);
    let mut soft_tread = tread();
    (soft_tread.stiffness, soft_tread.depth) = (1e6, 0.02);
    b.belts = vec![Belt {
        id: "bed".into(),
        from: [-0.3, 0.],
        to: [0.3, 0.],
        radius: 0.03,
        tread: soft_tread,
        drive: None,
        follows: None,
        inertia: 1.,
        on: None,
    }];
    // It bobs on the tread for a while, so take the average.
    b.seconds = 1.;
    let mut r = Run::new(&b, 1).unwrap();
    let mut sunk = 0.;
    for k in 0..45 {
        r.step();
        if k >= 5 {
            sunk += (0.08 - r.motion(0).unwrap().0.z) / 40.;
        }
    }
    // Weight over stiffness times area.
    let expected = 2. * 9.81 / (1e6 * 0.01);
    println!("sinks {:.3} mm, expected {:.3}", sunk * 1e3, expected * 1e3);
    assert!((sunk / expected - 1.).abs() < 0.1);
    assert!((f64::from(r.trial().loads[0].tread) / expected) > 0.95);
}

/// A ball against a stop, with a roller pressed into its top.
fn wedged(drive: Option<Motor>) -> Bench {
    let mut b = empty(ball(), [0., 0.079], [0., 0.]);
    // Pressed 12 mm into the ball, which then cannot leave: walls ahead, behind and below.
    b.walls = vec![
        wall("under", vec![[-0.2, 0.], [0.2, 0.]], 1.),
        wall("ahead", vec![[0.079, 0.], [0.079, 0.3]], 1.),
        wall("behind", vec![[-0.079, 0.], [-0.079, 0.3]], 1.),
    ];
    b.pivots = vec![Pivot {
        id: "arm".into(),
        at: [0.3, 0.185],
        limits: [0., 0.5],
        inertia: 0.02,
        gravity: 0.,
        spring: 0.,
        preload: 0.,
        damping: 0.5,
    }];
    b.rollers = vec![Roller {
        on: Some("arm".into()),
        ..roller("wheel", [0., 0.1805], 0.025, drive)
    }];
    b
}

#[test]
fn a_roller_that_cannot_turn_draws_stall_or_limit_current() {
    // The arm turns counter-clockwise, which swings the roller at its left end down into the ball.
    let press = |mut b: Bench, torque: f32| {
        b.pivots[0].preload = torque;
        b.seconds = 1.5;
        b
    };
    for (limit, amps) in [(None, 105. / 12.), (Some(6.), 6.)] {
        // One volt at the motor: the tread holds, so the shaft stops.
        let b = press(wedged(motor(1., 1., limit)), 15.);
        let mut r = Run::new(&b, 1).unwrap();
        while !r.done() {
            r.step();
        }
        let t = r.trial();
        assert_eq!(t.pieces[0].outcome, Outcome::Stalled, "{t:?}");
        // The peak is higher: the ball springs back under the tread as it is caught.
        let now = r.frame().rollers[0][2];
        println!("{now:.2} A at the end, {:.2} at worst", t.loads[0].amps);
        assert!((now / amps - 1.).abs() < 0.05, "{now} A");
        assert!(t.loads[0].slowest < 0.02);
    }
    // Ten times the torque breaks the grip: the roller keeps turning on a piece that stays put.
    let t = run(&press(wedged(motor(12., 12., None)), 10.), 1.5).trial();
    println!("{t:?}");
    assert_eq!(t.pieces[0].outcome, Outcome::Jammed);
}

#[test]
fn a_geared_roller_loads_the_motor_by_its_ratio() {
    // A block of known weight held still on top of a turning roller, so the drag is known too.
    let load = |geared: Option<f32>| {
        let mut b = empty(block([0.1, 0.1, 0.1], 3.), [0., 0.0755], [0., 0.]);
        b.piece.soft = soft(3000.);
        b.walls = vec![
            wall("left", vec![[-0.0535, 0.], [-0.0535, 0.3]], 0.),
            wall("right", vec![[0.0535, 0.], [0.0535, 0.3]], 0.),
        ];
        b.rollers = vec![roller("wheel", [0., 0.], 0.025, motor(6., 6., None))];
        if let Some(ratio) = geared {
            b.rollers[0].drive = None;
            b.rollers[0].follows = Some(("source".into(), ratio));
            // Same surface speed at the piece.
            b.rollers.push(roller(
                "source",
                [0.3, 0.6],
                0.02,
                motor(6. * ratio.signum(), 6. * ratio.abs(), None),
            ));
        }
        b.seconds = 3.;
        let k = usize::from(geared.is_some());
        let mut r = Run::new(&b, 1).unwrap();
        let (mut amps, mut speed) = (0., 0.);
        for n in 0..45 {
            r.step();
            let f = r.frame();
            let own = f.rollers[k][1];
            assert!((f.rollers[0][1] - geared.unwrap_or(1.) * own).abs() < 1e-3);
            if n >= 15 {
                amps += f64::from(f.rollers[k][2]) / 30.;
                speed += f64::from(f.rollers[0][1]) / 30.;
            }
        }
        (amps, speed)
    };
    // A motor slows in proportion to its load: drag times radius over the ratio, against half the
    // stall torque at half the voltage.
    let drop = 3. * 9.81 * 0.025 / 6. / (2.6 / 2.);
    let free = 594.4 / 2. / 6.;
    let own = load(None);
    for (name, (amps, speed)) in [
        ("own motor", own),
        ("three to one", load(Some(3.))),
        ("one to two", load(Some(0.5))),
        ("turned round", load(Some(-1.))),
    ] {
        let slower = 1. - speed / free;
        println!("{name}: {amps:.2} A, {slower:.4} slower, expected {drop:.4}");
        assert!((slower / drop - 1.).abs() < 0.08, "{name}: {slower}");
        // The motor turns at the same speed and gives the same power in every case.
        assert!((amps / own.0 - 1.).abs() < 0.03, "{name}: {amps} A");
    }
}

#[test]
fn a_belt_carries_a_box_at_belt_speed_and_rolls_a_ball_at_half() {
    let belt = |drive| Belt {
        id: "belt".into(),
        from: [-0.5, 0.],
        to: [1.5, 0.],
        radius: 0.02,
        tread: tread(),
        drive,
        follows: None,
        inertia: 0.01,
        on: None,
    };
    let mut b = empty(block([0.1, 0.1, 0.08], 0.5), [-0.3, 0.0605], [0.5, 0.]);
    b.piece.friction = 0.2;
    // Clockwise, so the top run goes forward.
    b.belts = vec![belt(motor(-6., 4., None))];
    b.goal = Goal {
        from: [1.2, 0.],
        to: [1.2, 0.5],
    };
    let mut r = Run::new(&b, 1).unwrap();
    for _ in 0..70 {
        r.step();
    }
    let speed = -f64::from(r.frame().belts[0][1]) * 0.02;
    let v = r.motion(0).unwrap().1.x;
    println!("box {v:.3} m/s on a belt at {speed:.3}");
    assert!((v / speed - 1.).abs() < 0.02);
    // Under a fixed plate it has to roll between the two.
    let mut b = empty(ball(), [-0.3, 0.0955], [0.5, 0.]);
    b.belts = vec![belt(motor(-6., 4., None))];
    b.walls = vec![wall("lid", vec![[-0.2, 0.166], [1.6, 0.166]], 1.)];
    b.goal = Goal {
        from: [1.2, 0.],
        to: [1.2, 0.5],
    };
    b.seconds = 3.;
    let mut r = Run::new(&b, 1).unwrap();
    let mut at = vec![];
    for _ in 0..150 {
        r.step();
        at.push(r.motion(0).unwrap().0.x);
    }
    while !r.done() {
        r.step();
    }
    assert_eq!(r.trial().pieces[0].outcome, Outcome::Fed);
    let v = (at[149] - at[49]) / 1.;
    let speed = -f64::from(r.frame().belts[0][1]) * 0.02;
    println!("ball {v:.3} m/s under a lid, belt {speed:.3}");
    assert!((v / (speed / 2.) - 1.).abs() < 0.06);
}

#[test]
fn a_free_idler_is_spun_up_by_a_passing_piece() {
    let mut b = empty(ball(), [-0.3, 0.0785], [2., 0.]);
    b.walls = vec![wall("deck", vec![[-0.6, 0.], [0.6, 0.]], 0.5)];
    b.rollers = vec![Roller {
        inertia: 2e-6,
        ..roller("idler", [0., 0.17], 0.02, None)
    }];
    b.goal = Goal {
        from: [0.3, 0.],
        to: [0.3, 0.4],
    };
    let r = run(&b, 2.);
    let t = r.trial();
    assert_eq!(t.pieces[0].outcome, Outcome::Fed, "{t:?}");
    let spin = r.frame().rollers[0][1];
    println!("{t:?} idler {spin} rad/s");
    // The top of a rolling ball goes forward, which turns a roller above it counter-clockwise.
    // It cannot outrun the surface that drives it.
    assert!(spin > 20. && spin * 0.02 < 4.2, "{spin}");
    assert_eq!(t.loads[0].amps, 0.);
}

#[test]
fn wheels_set_the_exit_speed_of_a_shot() {
    // Two wheels turning opposite ways, 15 mm of squash between them.
    let mut b = empty(ball(), [-0.12, 0.], [3., 0.]);
    let wheel = |id: &str, z: f32, volts: f32| Roller {
        inertia: 0.01,
        ..roller(id, [0., z], 0.05, motor(volts, 1., None))
    };
    b.rollers = vec![wheel("top", 0.1175, 3.), wheel("bottom", -0.1175, -3.)];
    b.goal = Goal {
        from: [0.3, -0.3],
        to: [0.3, 0.3],
    };
    let mut r = Run::new(&b, 1).unwrap();
    let surface = r.frame().rollers[0][1].abs() * 0.05;
    while !r.done() {
        r.step();
    }
    let two = r.trial().pieces[0].exit.unwrap();
    println!("two wheels at {surface:.2} m/s: exit {two:?}");
    assert!((two[0] / surface - 1.).abs() < 0.12 && two[1].abs() < 1.);
    // One wheel against a fixed plate rolls the ball along at half the speed.
    b.rollers.pop();
    b.walls = vec![wall("hood", vec![[-0.3, -0.0705], [0.2, -0.0705]], 1.)];
    b.feed.at = [-0.12, 0.008];
    let t = run(&b, 2.).trial();
    let one = t.pieces[0].exit.unwrap();
    println!("one wheel: exit {one:?}");
    assert!((one[0] / (surface / 2.) - 1.).abs() < 0.12, "{one:?}");
}

#[test]
fn nothing_gains_energy_without_a_motor() {
    let mut b = empty(ball(), [-0.35, 0.35], [2.5, 0.]);
    b.feed.count = 3;
    b.feed.interval = 0.25;
    b.walls = vec![
        wall("slope", vec![[-0.6, 0.25], [0., 0.05], [0.4, 0.05]], 0.4),
        wall("stop", vec![[0.4, 0.05], [0.4, 0.6]], 0.4),
    ];
    b.rollers = vec![
        roller("free", [0.1, 0.24], 0.03, None),
        Roller {
            on: Some("arm".into()),
            ..roller("sprung", [0.3, 0.2], 0.03, None)
        },
    ];
    b.pivots = vec![Pivot {
        id: "arm".into(),
        at: [0.3, 0.5],
        limits: [-0.8, 0.8],
        inertia: 0.05,
        gravity: 0.,
        spring: 30.,
        preload: 0.,
        damping: 0.,
    }];
    let mut r = Run::new(&b, 3).unwrap();
    // Each piece brings its own energy when it enters; otherwise the total may only fall, apart
    // from what one substep of a collision gets wrong.
    let mut low = r.energy();
    let mut live = 1;
    let mut most = 0f64;
    while !r.done() {
        r.step();
        let now = r.energy();
        let here = (0..3).filter(|k| r.motion(*k).is_some()).count();
        if here == live {
            most = most.max(now - low);
            low = low.min(now);
        } else {
            low = now;
        }
        live = here;
    }
    println!("largest rise above the least so far {most:.2e} J, one ball at 2.5 m/s has 0.63 J");
    assert!(most < 0.02, "{most}");
}

#[test]
fn the_same_seed_gives_the_same_trial() {
    let mut b = wedged(motor(6., 6., None));
    b.pivots[0].preload = 5.;
    b.feed.across = 0.05;
    b.feed.tilt = 0.4;
    b.seconds = 0.6;
    let play = |seed| {
        let mut r = Run::new(&b, seed).unwrap();
        let mut out = vec![];
        while !r.done() {
            r.step();
            out.push(serde_json::to_string(&r.frame()).unwrap());
        }
        (serde_json::to_string(&r.trial()).unwrap(), out)
    };
    let (a, c, d) = (play(5), play(5), play(6));
    assert!(a == c);
    assert!(a.1 != d.1);
}

#[test]
fn frames_and_shape_agree() {
    let mut b = empty(ball(), [0., 1.], [3., 0.]);
    b.feed.count = 2;
    b.feed.interval = 0.1;
    b.rollers = vec![roller("r", [2., 0.], 0.03, None)];
    let mut r = Run::new(&b, 1).unwrap();
    let shape = r.shape();
    assert!(shape
        .triangles
        .iter()
        .flatten()
        .all(|i| (*i as usize) < shape.nodes));
    let f = r.frame();
    assert_eq!(f.pieces[0].len(), shape.nodes * 3);
    assert!(f.pieces[1].is_empty(), "the second has not entered");
    assert_eq!((f.rollers.len(), f.treads[0].len()), (1, 64));
    assert!((f.treads[0][0] - 0.03).abs() < 1e-6);
    for _ in 0..12 {
        r.step();
    }
    assert_eq!(r.frame().pieces[1].len(), shape.nodes * 3);
}

/// Valid but absurd: random sizes, stiffness, speeds and places over the whole allowed range.
fn absurd(n: u32) -> Bench {
    let mut k = 0;
    let mut pick = |low: f32, high: f32| {
        k += 1;
        low + (high - low) * random::unit(n, 77, 0, k)
    };
    let mut wild = |low: f32, high: f32| (low.ln() + (high / low).ln() * pick(0., 1.)).exp();
    let radius = wild(0.01, 0.3);
    let piece = BenchPiece {
        name: "x".into(),
        radius,
        mass: wild(0.005, 20.),
        friction: wild(0.01, 3.),
        tube: None,
        shape: None,
        soft: SoftPiece {
            squash: wild(0.5, 20000.),
            damping: wild(0.01, 1.),
            max_squash: None,
        },
    };
    let mut b = empty(piece, [0., 0.], [0., 0.]);
    b.width = (radius * 2.) * wild(1.01, 2.);
    b.side_friction = wild(0.01, 3.);
    b.feed.count = 1 + (wild(1., 4.) as u32).min(3);
    b.feed.interval = wild(0.01, 0.2);
    b.feed.tilt = wild(0.01, 3.);
    b.feed.across = wild(0.01, 1.);
    b.seconds = 0.15;
    let kinds = ["neo", "neo-550", "kraken-x60"];
    for i in 0..4 {
        let r = wild(0.004, 0.2);
        let far = (radius + r) * wild(1.001, 1.3);
        let (sin, cos) = (i as f32 * 1.57 + wild(0.1, 1.)).sin_cos();
        let mut one = roller(&format!("r{i}"), [far * cos, far * sin], r, None);
        one.tread.depth = r * wild(0.001, 0.9);
        one.tread.stiffness = wild(1e4, 1e12);
        one.tread.friction = wild(0.01, 3.);
        one.inertia = wild(1e-7, 1.);
        one.drive = Some(Motor {
            motor: kinds[i % 3].into(),
            count: 1 + i as u32,
            ratio: wild(0.05, 1000.),
            volts: if i % 2 == 0 { 12. } else { -12. },
            current_limit: None,
            efficiency: None,
        });
        if i == 3 {
            one.drive = None;
            one.follows = Some(("r0".into(), -wild(0.01, 100.)));
        }
        if i == 2 {
            one.on = Some("p".into());
        }
        b.rollers.push(one);
    }
    let speed = wild(0.1, 30.);
    b.feed.velocity = [speed, -speed / 3.];
    b.walls = vec![wall(
        "w",
        vec![[-1., -radius * 1.2], [1., -radius * 1.1]],
        wild(0.01, 3.),
    )];
    b.pivots = vec![Pivot {
        id: "p".into(),
        at: [0., radius * 2.],
        limits: [-0.5, 0.7],
        inertia: wild(1e-5, 50.),
        gravity: -wild(0.1, 500.),
        spring: wild(0.1, 5000.),
        preload: wild(0.1, 500.),
        damping: wild(0.01, 500.),
    }];
    b
}
#[test]
fn absurd_benches_stay_finite() {
    let mut ran = 0;
    for n in 0..260 {
        let b = absurd(n);
        let Ok(mut r) = Run::new(&b, n) else {
            continue;
        };
        ran += 1;
        while !r.done() {
            r.step();
        }
        let f = r.frame();
        let finite = f
            .pieces
            .iter()
            .flatten()
            .chain(f.rollers.iter().flatten())
            .chain(&f.pivots)
            .chain(f.treads.iter().flatten())
            .all(|v| v.is_finite());
        assert!(finite && r.energy().is_finite(), "bench {n} blew up");
        for (l, r) in r.trial().loads.iter().zip(&b.rollers) {
            assert!(l.amps.is_finite() && l.slowest.is_finite());
            assert!(l.tread <= r.tread.depth, "bench {n}: {l:?}");
        }
    }
    println!("{ran} benches ran");
    assert!(ran >= 150, "only {ran} were valid");
}

#[test]
fn impossible_benches_are_refused_in_plain_words() {
    let base = wedged(motor(6., 6., None));
    check(&base).unwrap();
    let refuse = |words: &str, change: &dyn Fn(&mut Bench)| {
        let mut b = base.clone();
        change(&mut b);
        let e = check(&b).unwrap_err().to_string();
        assert!(
            e.starts_with("E_BENCH ") && e.contains(words),
            "{words}: {e}"
        );
    };
    refuse("overlap", &|b| {
        b.rollers.push(roller("second", [0.02, 0.19], 0.02, None))
    });
    refuse("loop", &|b| {
        b.rollers[0].follows = Some(("b".into(), 1.));
        let mut other = roller("b", [0.5, 0.5], 0.02, None);
        other.follows = Some(("wheel".into(), 1.));
        b.rollers.push(other);
    });
    refuse("not a roller or belt", &|b| {
        b.rollers[0].follows = Some(("nobody".into(), 1.))
    });
    refuse("not a pivot", &|b| b.rollers[0].on = Some("nobody".into()));
    refuse("parts catalog", &|b| {
        b.rollers[0].drive.as_mut().unwrap().motor = "warp".into()
    });
    refuse("inside width", &|b| b.width = 0.14);
    refuse("feed start overlaps wall", &|b| b.feed.at = [0.05, 0.079]);
    refuse("feed start overlaps roller", &|b| b.feed.at = [0., 0.1]);
    refuse("spread", &|b| b.feed.along = 0.05);
    refuse("two parts are named", &|b| b.walls[1].id = "under".into());
    refuse("piece mass", &|b| b.piece.mass = f32::NAN);
    refuse("at most 32 rollers", &|b| {
        b.rollers = (0..33)
            .map(|k| roller(&format!("{k}"), [k as f32 * 0.1, 3.], 0.02, None))
            .collect()
    });
    refuse("1 to 12 pieces", &|b| b.feed.count = 13);
    refuse("thinner", &|b| b.rollers[0].tread.depth = 0.03);
    refuse("time limit", &|b| b.seconds = f32::INFINITY);
}

fn example(k: usize) -> Bench {
    materials::examples()[k].clone()
}
fn finish(b: &Bench, body: &Body, seed: u32) -> Run {
    let mut r = Run::prepared(b, seed, body);
    while !r.done() {
        r.step();
    }
    r
}

/// An intake cut off just as the piece gets in, so that some pieces make it and some do not.
fn late() -> Bench {
    let mut b = example(0);
    b.piece.friction = 0.6;
    b.walls[0].friction = 0.9;
    b.feed.count = 1;
    b.seconds = 0.55;
    b
}

#[test]
fn halving_the_substep_changes_outcomes_less_than_the_seed_does() {
    // Two benches where some pieces get through and some do not: an intake cut off just as the
    // piece gets in, and a roof so low that the motor is close to stalling.
    let mut low = example(4);
    low.belts[0].drive = motor(-6., 4., Some(8.)).map(|m| Motor {
        motor: "neo-550".into(),
        ..m
    });
    low.walls[1].points[2] = [0.62, 0.1];
    low.seconds = 1.5;
    for b in [late(), low] {
        let count = |substeps: usize| -> f64 {
            let body = piece(&b, substeps).unwrap();
            let fed = (0..24)
                .filter(|s| finish(&b, &body, *s).trial().pieces[0].outcome == Outcome::Fed)
                .count();
            fed as f64 / 24.
        };
        let (normal, fine) = (count(SUBSTEPS), count(SUBSTEPS * 2));
        // Two sample shares of 24 differ by less than this by seed alone, 95 % of the time.
        let p = (normal + fine) / 2.;
        let spread = 1.96 * (2. * p * (1. - p) / 24.).sqrt();
        println!("fed {normal:.2} at the normal substep, {fine:.2} at half, spread {spread:.2}");
        assert!(normal > 0. && normal < 1., "this bench is not marginal");
        assert!((normal - fine).abs() <= spread);
    }
}

#[test]
fn a_squeezed_ball_rolls_at_half_the_belt_speed_at_any_substep() {
    let mut b = example(1);
    b.walls[1].points = vec![[-0.12, 0.2], [0., 0.17], [0.2, 0.13], [0.62, 0.13]];
    b.feed = Feed {
        count: 1,
        across: 0.,
        along: 0.,
        ..b.feed
    };
    b.belts[0].drive = motor(-6., 6., None);
    let mut amps = vec![];
    for substeps in [SUBSTEPS, SUBSTEPS * 2] {
        let mut r = Run::with_substeps(&b, 1, substeps).unwrap();
        let (mut from, mut to, mut travel, mut drawn) = (None, None, [0f64; 2], vec![]);
        while !r.done() {
            r.step();
            let f = r.frame();
            let Some((c, _, _)) = r.motion(0) else {
                continue;
            };
            if c.x > 0.25 && c.x < 0.5 {
                let now = (r.time(), c.x);
                if from.is_none() {
                    from = Some(now);
                    travel[0] = f.belts[0][0].into();
                }
                to = Some(now);
                travel[1] = f.belts[0][0].into();
                drawn.push(f64::from(f.belts[0][2]));
            }
        }
        let share = (to.unwrap().1 - from.unwrap().1) / (travel[1] - travel[0]).abs();
        let mean = drawn.iter().sum::<f64>() / drawn.len() as f64;
        println!("rolls {share:.3} of the belt's travel, {mean:.2} A");
        assert!((share - 0.5).abs() < 0.02);
        amps.push(mean);
    }
    assert!((amps[0] / amps[1] - 1.).abs() < 0.2);
}

#[test]
fn the_examples_do_what_their_names_say() {
    let all = materials::examples();
    assert_eq!(all.len(), 5);
    let seeds: Vec<u32> = (1..=12).collect();
    for (k, b) in all.iter().enumerate() {
        let r = report::run(b, &seeds, &AtomicBool::new(false), &|_| {}).unwrap();
        println!(
            "{}: {} fed, {} stalled, {} jammed, {} lost, {} missed, squash {:.2}, {:?}",
            b.name, r.fed, r.stalled, r.jammed, r.lost, r.missed, r.squash, r.warnings
        );
        if k == 4 {
            assert_eq!(r.fed, 0);
            assert!(r.stalled >= r.pieces * 3 / 4);
            assert!(r
                .warnings
                .iter()
                .any(|w| w.contains("is stopped by a piece")));
        } else {
            assert!(r.fed * 10 >= r.pieces * 9);
        }
        if k == 2 {
            let (speed, angle) = (r.speed.unwrap(), r.angle.unwrap());
            assert!(speed.mean > 6. && speed.mean < 11.);
            assert!(angle.mean > 0.2 && angle.mean < 1.2);
        }
    }
}

fn robot() -> Robot {
    let season: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    season.robots[0].clone()
}

#[test]
fn a_report_warns_in_plain_words() {
    let mut b = example(2);
    b.piece.soft.max_squash = Some(0.05);
    b.rollers[0].drive.as_mut().unwrap().current_limit = Some(10.);
    let r = report::run(&b, &[1, 2], &AtomicBool::new(false), &|_| {}).unwrap();
    println!("{:#?}", r.warnings);
    let has = |text: &str| r.warnings.iter().any(|w| w.contains(text));
    assert!(has("squash, above the 5 % this piece is rated for."));
    assert!(has("The motor on flywheel reaches its 10 A current limit."));
    assert!(has("Only 2 trials were run."));
}

#[test]
fn a_report_adds_up_and_survives_a_file() {
    let b = example(1);
    let seeds: Vec<u32> = (1..=12).collect();
    let done = AtomicUsize::new(0);
    let go = || {
        report::run(&b, &seeds, &AtomicBool::new(false), &|n| {
            done.fetch_max(n, Ordering::Relaxed);
        })
        .unwrap()
    };
    let r = go();
    assert_eq!(done.load(Ordering::Relaxed), 12);
    assert_eq!(r.pieces, 36);
    assert_eq!(r.fed + r.stalled + r.jammed + r.lost + r.missed, r.pieces);
    assert_eq!(r.runs.iter().map(|t| t.seed).collect::<Vec<_>>(), seeds);
    assert!(r.low <= r.success && r.success <= r.high && r.low < 1.);
    // Fed every 0.25 s, so about four a second come out.
    assert!((r.per_second.unwrap() - 4.).abs() < 0.8);
    let text = serde_json::to_string(&r).unwrap();
    assert_eq!(text, serde_json::to_string(&go()).unwrap());
    let back: report::Report = serde_json::from_str(&text).unwrap();
    assert_eq!(text, serde_json::to_string(&back).unwrap());

    let refuse = |code: &str, seeds: &[u32], stop: bool| {
        let e = report::run(&b, seeds, &AtomicBool::new(stop), &|_| {}).unwrap_err();
        assert!(e.to_string().starts_with(code), "{e}");
    };
    refuse("E_BENCH_TRIALS", &[], false);
    refuse("E_BENCH_TRIALS", &[1, 2, 1], false);
    refuse("E_BENCH_TRIALS", &(0..101).collect::<Vec<_>>(), false);
    refuse("E_BENCH_CANCELLED", &[1, 2, 3], true);
}

#[test]
fn results_go_into_fields_the_robot_already_has() {
    let seeds: Vec<u32> = (1..=10).collect();
    let run = |b: &Bench, n: usize| {
        report::run(b, &seeds[..n], &AtomicBool::new(false), &|_| {}).unwrap()
    };
    let robot = robot();
    let patch = |b: &Bench, stage: Stage| {
        let r = run(b, 10);
        let found = report::robot_patch(b, &r, &robot, stage).unwrap();
        for f in &found {
            println!("{} = {} ({:?}) {}", f.field, f.value, f.basis, f.from);
            assert!(f.basis == Basis::Assumed || f.from.contains(&b.name));
            assert!(f.basis == Basis::Assumed || f.from.contains("10 trials"));
        }
        (r, report::write(&robot, &found, &[]).unwrap())
    };
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;

    let (r, new) = patch(&example(0), Stage::Intake);
    let kept = new.reliability.unwrap();
    assert!(near(kept.intake_success.unwrap(), r.success));
    let ticks = new.profile.pickup_ticks as f32;
    assert!((ticks - r.feed.unwrap().median * 100.).abs() <= 0.51);

    let (r, new) = patch(&example(2), Stage::Shooter);
    assert!(near(new.profile.launch, r.speed.clone().unwrap().mean));
    assert!(near(new.profile.elevation, r.angle.unwrap().mean));
    let sd = r.speed.as_ref().unwrap().sd.unwrap() / r.speed.unwrap().mean;
    assert!(near(new.reliability.unwrap().shot_speed_sd.unwrap(), sd));

    // One that feeds only some of the time, for the jam chance.
    let b = late();
    let (r, new) = patch(&b, Stage::Feed);
    assert!(r.fed > 0 && r.fed < r.pieces);
    let kept = new.reliability.unwrap();
    assert!(near(kept.jam_chance.unwrap(), (1. - r.success).min(0.5)));
    assert!(kept.jam_ticks.is_some() && kept.transfer_delay.is_some() && kept.valid());

    // Too few trials, another bench's report, and a bench nothing gets through.
    let refused = |b: &Bench, r: &report::Report| {
        report::robot_patch(b, r, &robot, Stage::Feed)
            .unwrap_err()
            .to_string()
    };
    assert!(refused(&example(1), &run(&example(1), 9)).starts_with("E_BENCH_TRIALS"));
    assert!(refused(&example(1), &r).starts_with("E_BENCH_REPORT"));
    assert!(refused(&example(4), &run(&example(4), 10)).starts_with("E_BENCH_NONE"));
}
