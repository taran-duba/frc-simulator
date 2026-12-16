//! Regression tests for the confirmed final-review findings on the simulation core
//! (docs/fidelity/final-review-fixes.md, section "fix-sim": sim-1 to sim-5).
//!
//! Every fixture here is SYNTHETIC: `seasons/range.json` is a synthetic exercise, the empty
//! floor, the ramp, the stations and the robots below are assembled in code. Nothing is a claim
//! about a real robot, field or game. Expectations are closed forms or geometric facts stated
//! next to the assertion, not numbers read back from the engine.
use frc_sim::{
    model::*,
    sim::{random, *},
    DT,
};
use serde_json::{json, Value};

const G: f32 = 9.81;

fn range() -> Season {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}
/// Synthetic empty floor, 40 m by 20 m: no obstacles, no loose pieces, the goal in a far corner.
fn arena() -> Season {
    let mut s = range();
    s.field = [40., 20.];
    s.blocks.clear();
    s.targets[0].center = [38., 18., 1.];
    s.piece.spawns.clear();
    s.robots[0].start = [3., 10., 0.];
    s.robots[0].auto_aim = Some(false);
    s.phases[0].ticks = 6000;
    s
}
fn rel(v: Value) -> Option<Reliability> {
    let r: Reliability = serde_json::from_value(v).unwrap();
    assert!(r.valid());
    Some(r)
}
fn model(v: Value) -> Option<Drivetrain> {
    let d: Drivetrain = serde_json::from_value(v).unwrap();
    Some(d)
}
fn step(g: &mut Game, cmd: Input) {
    g.step(cmd);
    assert!(g.conserved(), "conservation broke at tick {}", g.tick);
}
fn run(g: &mut Game, ticks: usize, cmd: Input) {
    for _ in 0..ticks {
        step(g, cmd);
    }
}
fn ticks_of(g: &Game, kind: &str) -> Vec<u32> {
    g.ledger
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| e.tick)
        .collect()
}
fn planar(a: V, b: V) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn wrap(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}

/// Synthetic station 0.5 m ahead of the range robot, within its arm's reach from the start.
fn station_fixture(kind: Task, z: f32) -> Season {
    let mut s = range();
    s.piece.spawns.clear();
    s.robots[0].arm = Some(Arm {
        reach: 0.8,
        height: 1.5,
        lift: 0.7,
        ticks: 60,
    });
    s.stations = Some(vec![Station {
        bot_phases: None,
        transfer_to: None,
        socket: None,
        phase_points: None,
        group: None,
        piece_type: None,
        assessment: None,
        id: "slot".into(),
        kind,
        side: 0,
        center: [1.5, 2.5, z],
        tolerance: 0.4,
        lift: if kind == Task::Place { 0. } else { 0.45 },
        points: 9,
        phases: vec!["practice".into()],
    }]);
    s
}

// sim-1: a seat at floor level. The first release spot is the seat itself, lifted to one piece
// extent so the piece rests on the carpet. Before the fix that sphere exactly touched the floor
// top, the clearance test counted touching as overlap, every spot was rejected and the piece
// stayed in the gripper. A piece resting on the carpet (centre z = radius) is the natural way
// to author a floor seat, and z = 0 or z = radius / 2 are lifted to the same spot.
#[test]
fn a_failed_placement_at_a_floor_level_seat_drops_the_piece_on_the_carpet() {
    let radius = range().piece.radius;
    for z in [0., radius / 2., radius] {
        let mut s = station_fixture(Task::Place, z);
        s.robots[0].preload = 1;
        s.robots[0].reliability = rel(json!({"place_success": 0.0, "recovery_ticks": 50}));
        let seat = s.stations.as_ref().unwrap()[0].center;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        // The arm is on the station from tick 0 and travels arm.ticks = 60.
        run(
            &mut g,
            61,
            Input {
                place: true,
                ..Default::default()
            },
        );
        assert_eq!(ticks_of(&g, "Placement failed"), [60], "seat z {z}");
        let id = g.ledger.last().unwrap().piece.unwrap();
        let snap = g.snapshot();
        assert!(
            snap.robots[0].inventory.is_empty(),
            "seat z {z}: the piece stayed in the gripper"
        );
        assert_eq!(snap.free, 1, "seat z {z}");
        // Released at the seat, at most 2 mm above resting height (one radius).
        let at = snap.pieces[id].unwrap();
        assert!(planar(at, seat) < 1e-3, "seat z {z}: {at:?}");
        assert!(at[2] >= radius - 1e-3 && at[2] <= radius + 2e-3, "{at:?}");
        // It settles on the carpet beside the robot and is not lost.
        run(&mut g, 100, Input::default());
        let rest = g.snapshot().pieces[id].unwrap();
        assert!((rest[2] - radius).abs() < 0.01, "seat z {z}: {rest:?}");
        assert_eq!(g.snapshot().score, [0, 0]);
    }
}

/// Synthetic ramp on the empty floor: a 6 m long, 3 m wide slab pitched up toward +X by
/// `slope` rad, its top surface meeting the carpet at x = `foot`.
fn ramp(s: &mut Season, slope: f32, foot: f32) {
    let mut b = range().blocks[0].clone();
    b.id = "ramp".into();
    let (length, thick) = (6., 0.2);
    // Top surface at the centre is length/2 sin(slope) above the carpet.
    let cx = foot + length / 2. * slope.cos();
    let top = length / 2. * slope.sin();
    b.center = [cx, 10., top - thick / 2. / slope.cos()];
    b.size = [length, 3., thick];
    b.pitch = -slope;
    s.blocks.push(b);
}

/// Drives the robot (from x = 3) toward a ramp at `foot` for `ticks` at command `x`, holds a
/// zero command for 1.5 s to stop, then for 10 s more. Returns (drift over the last 10 s,
/// chassis height at the start of those 10 s).
fn slope_drift(
    slope: f32,
    foot: f32,
    x: f32,
    ticks: usize,
    edit: impl FnOnce(&mut Robot),
) -> (f32, f32) {
    let mut s = arena();
    ramp(&mut s, slope, foot);
    s.robots[0].profile.grip = 1.2;
    edit(&mut s.robots[0]);
    s.validate().unwrap();
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 50, Input::default());
    run(
        &mut g,
        ticks,
        Input {
            x,
            ..Default::default()
        },
    );
    run(&mut g, 150, Input::default());
    let before = g.snapshot().robots[0].pose.pos;
    run(&mut g, 1000, Input::default());
    let after = g.snapshot().robots[0].pose.pos;
    let d = [
        after[0] - before[0],
        after[1] - before[1],
        after[2] - before[2],
    ];
    ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(), before[2])
}

// sim-2: a force-model robot whose standstill force and traction exceed the slope's g sin θ
// holds its position on the slope with a zero command, whatever its brake strength. Before the
// fix the zero command cancelled only the horizontal velocity before the step, gravity added
// g sin θ DT along the frictionless slope every tick, and both brakes crept the same 0.13 m.
#[test]
fn a_force_model_robot_holds_on_a_slope_within_its_force_and_traction() {
    let slope = 0.2_f32;
    let needed = G * slope.sin();
    let mass = range().robots[0].profile.mass;
    // Every standstill force and the traction 1.2 g are above the 1.95 m/s² the slope needs.
    // The brake only sheds motion: once stopped, even a brake of half what the slope needs
    // holds, because holding from rest uses the standstill force (drivetrain::step).
    for drivetrain in [
        json!({"max_force": 400.0, "brake_decel": 8.0}),
        json!({"max_force": 2000.0, "brake_decel": 30.0}),
        json!({"max_force": 312.0}),
        json!({"max_force": 400.0, "brake_decel": 0.5 * needed}),
        // Just enough: 2.5 m/s² standstill drive and, with brake_decel absent, braking.
        json!({ "max_force": 2.5 * mass }),
    ] {
        let (drift, z) = slope_drift(slope, 4., 0.6, 220, |r| {
            r.drivetrain = model(drivetrain.clone())
        });
        // On the ramp: the chassis centre is well above its 0.225 m floor height.
        assert!(z > 0.4, "{drivetrain}: not on the ramp, z {z}");
        assert!(drift < 2e-3, "{drivetrain}: crept {drift} m in 10 s");
    }
    // A standstill force below what the slope needs cannot hold it. The robot reaches the ramp
    // at speed from 5 m away, coasts up it, stops and slides back down at about
    // g sin θ − 1 m/s² = 0.95 m/s²: off the 6 m ramp well within 10 s.
    let (drift, z) = slope_drift(slope, 8., 1., 400, |r| {
        r.drivetrain = model(json!({ "max_force": 1.0 * mass }))
    });
    assert!(z > 0.3, "weak: never reached the ramp, z {z}");
    assert!(
        drift > 1.,
        "weak: a 1 m/s² drive held a {needed} m/s² slope: {drift}"
    );
}

// sim-3: the documented Normal variation is clamped (censored) to [min, max], not truncated:
// a draw beyond a bound lands exactly on it. The contract, the model doc comment and the
// season schema say so.
#[test]
fn normal_variation_is_documented_as_clamped_and_draws_land_on_the_bounds() {
    let v = Variation::Normal {
        mean: 10.,
        sd: 10.,
        min: 0.,
        max: 30.,
    };
    let draws: Vec<f32> = (0..4000)
        .map(|n| random::sample(&v, 42, random::TRANSFER, 0, n))
        .collect();
    assert!(draws.iter().all(|x| (0. ..=30.).contains(x)));
    // P(N < -1) is about 16%: well above 10% of draws sit exactly on the lower bound.
    let at_min = draws.iter().filter(|x| **x == 0.).count();
    assert!(at_min > 400, "{at_min}");
    let schema = include_str!("../kit/season.schema.json");
    assert!(
        schema.contains("Clamped to [min, max]"),
        "schema does not document the clamp"
    );
    assert!(!schema.contains("Truncated to [min, max]"));
    let spec = include_str!("../docs/FIDELITY_SPEC.md");
    assert!(spec.contains("(clamped to `[min, max]`"));
    assert!(!spec.contains("(truncated to `[min, max]`)"));
}

// sim-4: a climb that slips lets the robot fall under gravity alone. The climb controller never
// pulls it down harder than gravity, and a new attempt starts only once the robot is back on
// the floor. Before the fix, with no recovery the next attempt started at once with its goal
// at rest height and drove the robot down at about 0.38 m/s per tick, 3.8 g.
#[test]
fn a_slipped_climb_falls_under_gravity_and_retries_only_from_the_floor() {
    let mut s = station_fixture(Task::Climb, 0.8);
    s.robots[0].reliability = rel(json!({"climb_success": 0.0, "recovery_ticks": 0}));
    let rest = s.robots[0].profile.size[2] / 2.;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    let mut track = Vec::new();
    for _ in 0..900 {
        step(
            &mut g,
            Input {
                climb: true,
                ..Default::default()
            },
        );
        let r = &g.snapshot().robots[0];
        track.push((r.pose.pos[2], r.pose.vel[2]));
    }
    let slips = ticks_of(&g, "Climb slip");
    assert!(slips.len() >= 3, "{slips:?}");
    assert_eq!(g.snapshot().score, [0, 0]);
    for (k, &slip) in slips.iter().enumerate() {
        let t = slip as usize;
        // Lifted 0.45 m at the slip, as the reliability notes describe.
        assert!(track[t].0 > rest + 0.45 - 0.05, "{:?}", track[t]);
        // From the slip until the chassis is back down, no tick removes more vertical speed
        // than gravity does (plus 1 mm/s of solver slack).
        let mut n = t + 1;
        while n < track.len() && track[n].0 > rest + 0.02 {
            let dv = track[n].1 - track[n - 1].1;
            assert!(
                dv >= -G * DT - 1e-3,
                "slip {k}: tick {n} accelerated down by {} m/s² at z {}",
                dv / DT,
                track[n].0
            );
            n += 1;
        }
        // Free fall from 0.45 m takes sqrt(2 × 0.45 / 9.81) = 0.30 s, so the fall lasts at
        // least 28 ticks.
        assert!(n - t >= 28, "slip {k}: down after {} ticks", n - t);
        // The next slip is a whole new lift from the floor: at least arm.ticks = 60 later.
        if let Some(&next) = slips.get(k + 1) {
            assert!(
                next as usize >= n + 60,
                "slip {k} at {t}: next at {next}, down at {n}"
            );
        }
    }
}

/// Synthetic authored turn on the spot: the range robot with a force-model drivetrain follows a
/// one-waypoint Auto route at its start position with its heading turned by `turn` rad.
/// Returns the largest heading reached past the start and the heading after `ticks`.
fn authored_turn(turn: f32, drivetrain: Value, ticks: usize) -> (f32, f32) {
    let mut s = range();
    s.piece.spawns.clear();
    s.phases[0].control = Control::Auto;
    s.phases[0].ticks = ticks as u32 + 10;
    s.robots[0].drivetrain = model(drivetrain);
    let [x, y, heading] = s.robots[0].start;
    s.robots[0].route = vec![Waypoint {
        x,
        y,
        heading: heading + turn,
        speed: 1.,
        wait: ticks as u32,
        action: Action::Idle,
    }];
    s.validate().unwrap();
    let mut g = Game::new(s, 42, None).unwrap();
    let mut peak = 0_f32;
    for _ in 0..ticks {
        step(&mut g, Input::default());
        peak = peak.max(wrap(g.snapshot().robots[0].pose.heading - heading));
    }
    (peak, wrap(g.snapshot().robots[0].pose.heading - heading))
}

// sim-5: the heading loop respects the yaw acceleration limit. A robot that can only slow its
// turn gently is never commanded a turn rate it cannot brake from before the heading. Before
// the fix, with no delay, yaw_accel 0.5 peaked at 2.442 rad (0.94 past) and 2 at 2.000.
#[test]
fn heading_loop_does_not_overshoot_at_low_yaw_acceleration() {
    let turn = 1.5;
    for alpha in [0.5, 1., 2., 4., 12.] {
        let d = json!({"max_force": 312.0, "yaw_accel": alpha});
        let (peak, end) = authored_turn(turn, d, 1500);
        println!("yaw_accel {alpha} no delay: peak {peak:.4}, end {end:.4}");
        // Within 0.01 rad of the heading at the peak, and on it after 15 s.
        assert!(peak <= turn + 0.01, "yaw_accel {alpha}: peak {peak}");
        assert!(
            (end - turn).abs() < 0.01,
            "yaw_accel {alpha}: ended at {end}"
        );
    }
    // With a turn response delay the loop lag is left to the gain bound (driver::gain). At a
    // low yaw_accel some overshoot remains (recorded in drivetrain-physics.md), but the turn
    // converges and stays well under the 0.94 rad the no-delay loop overshot by before.
    for (alpha, delay) in [(0.5, 10), (0.5, 25), (2., 10), (2., 25)] {
        let d = json!({"max_force": 312.0, "yaw_accel": alpha, "yaw_response_ticks": delay});
        let (peak, end) = authored_turn(turn, d, 1500);
        println!("yaw_accel {alpha} delay {delay}: peak {peak:.4}, end {end:.4}");
        assert!(
            peak <= turn + 0.45,
            "yaw_accel {alpha} delay {delay}: peak {peak}"
        );
        assert!(
            (end - turn).abs() < 0.01,
            "yaw_accel {alpha} delay {delay}: ended at {end}"
        );
    }
}
