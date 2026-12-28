//! Analytical validation of the opt-in physics fidelity fields: the force-limited drivetrain
//! (docs/FIDELITY_SPEC.md 2.1), piece damping (2.5) and shooter spin-up (2.2).
//!
//! Every expectation is a closed form stated next to the assertion, not a number read back from
//! the engine. All fields are SYNTHETIC: `seasons/range.json` is a synthetic exercise and the
//! arena below is an empty synthetic floor. Nothing here is a claim about a real robot.
//!
//! Tolerances. The engine advances in ticks of DT = 0.01 s and integrates position after
//! velocity (semi-implicit Euler). Under a constant acceleration `a` that makes velocity exact,
//! `v_n = a n DT`, and puts distance ahead of the continuous closed form by `a t DT / 2`, a
//! relative lead of `DT / t`. Braking distance trails by `v DT / 2` for the same reason. So:
//! - velocities and tick counts are held to 0.5% and one tick;
//! - distances and angles are held to 2% (3% for braking) against the continuous closed form,
//!   plus `DT / t` where the sample is early, and to 0.5% once that stated first-order term is
//!   added;
//! - exponential approaches are held to 2%: Euler replaces `exp(-t/tau)` by `(1 - DT/tau)^n`,
//!   a relative error of about `t DT / (2 tau²)` in the decaying term.
use frc_sim::{model::*, package::hash, sim::*, DT};
use serde_json::{json, Value};

const G: f64 = 9.81;
const TICK: f64 = DT as f64;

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
    s.phases[0].ticks = 6000;
    s
}
fn model(v: Value) -> Option<Drivetrain> {
    Some(serde_json::from_value(v).unwrap())
}
/// A human-driven game on the arena, edited by the caller and settled on the floor.
fn drive(edit: impl FnOnce(&mut Season)) -> Game {
    let mut s = arena();
    edit(&mut s);
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 50, Input::default());
    g
}
fn run(g: &mut Game, ticks: usize, cmd: Input) {
    for _ in 0..ticks {
        g.step(cmd);
        assert!(g.conserved())
    }
}
fn ahead() -> Input {
    Input {
        x: 1.,
        ..Default::default()
    }
}
fn pos(g: &Game, i: usize) -> [f64; 3] {
    g.snapshot().robots[i].pose.pos.map(f64::from)
}
fn vel(g: &Game, i: usize) -> [f64; 3] {
    g.snapshot().robots[i].pose.vel.map(f64::from)
}
fn heading(g: &Game) -> f64 {
    f64::from(g.snapshot().robots[0].pose.heading)
}
fn wrap(a: f64) -> f64 {
    a.sin().atan2(a.cos())
}
#[track_caller]
fn close(what: &str, actual: f64, expected: f64, rel: f64) {
    println!("{what}: measured {actual:.5}, expected {expected:.5}");
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: measured {actual}, expected {expected} within {}%",
        rel * 100.
    );
}
/// Mean acceleration along +X over `ticks` of full command.
fn accelerate(g: &mut Game, ticks: usize) -> f64 {
    let before = vel(g, 0)[0];
    run(g, ticks, ahead());
    (vel(g, 0)[0] - before) / (ticks as f64 * TICK)
}

// (a) Constant force. v(t) = (F/m) t until the commanded top speed, reached at t = v/a after
// covering v²/(2a).
#[test]
fn constant_force_gives_linear_velocity_time_to_speed_and_distance() {
    let (force, mass, top) = (156., 52., 3.5);
    let a = force / mass; // 3 m/s², far below the traction cap of 9.81
    let mut g = drive(|s| s.robots[0].drivetrain = model(json!({"max_force": force})));
    let x0 = pos(&g, 0)[0];
    let mut reached = None;
    for n in 1..=200 {
        g.step(ahead());
        let t = n as f64 * TICK;
        let v = vel(&g, 0)[0];
        if t < top / a - TICK {
            if n % 20 == 0 {
                close(&format!("v({t:.2})"), v, a * t, 0.005);
                // x = a t²/2, with the integrator's stated lead of a t DT/2.
                let x = pos(&g, 0)[0] - x0;
                close(&format!("x({t:.2})"), x, a * t * t / 2., 0.02 + TICK / t);
                close(
                    &format!("x({t:.2}) Euler"),
                    x,
                    a * t * (t + TICK) / 2.,
                    0.005,
                );
            }
        } else if reached.is_none() && v >= top * 0.999 {
            reached = Some((n, pos(&g, 0)[0] - x0));
        }
        assert!(v <= top + 1e-4, "overshoot {v}");
    }
    let (n, x) = reached.unwrap();
    // Time to speed v/a = 1.1667 s: the first tick at or past it.
    assert!((n as f64 - top / a / TICK).abs() <= 1., "reached at {n}");
    // Distance at that tick: v²/(2a) plus top speed for the remainder of the tick.
    let t = n as f64 * TICK;
    close(
        "distance to speed",
        x,
        top * top / (2. * a) + top * (t - top / a),
        0.02,
    );
    // Top speed is then held exactly: the skid friction that cost legacy robots 6 mm/s is gone.
    close("top speed", vel(&g, 0)[0], top, 0.001);
}

// (b) Force falling linearly to zero at v_free: m dv/dt = F (1 - v/v_free), so
// v(t) = v_free (1 - exp(-t/tau)) with tau = m v_free / F, and
// x(t) = v_free (t - tau (1 - exp(-t/tau))).
#[test]
fn linear_force_drop_follows_the_exponential_approach() {
    let (force, mass, free) = (300., 52., 4.);
    let tau = mass * free / force;
    let mut g = drive(|s| {
        // Commanded top speed above the free speed, so only the force line limits the run.
        s.robots[0].profile.speed = 6.;
        s.robots[0].drivetrain = model(json!({"max_force": force, "free_speed": free}));
    });
    let x0 = pos(&g, 0)[0];
    for n in 1..=600 {
        g.step(ahead());
        let t = n as f64 * TICK;
        let v = vel(&g, 0)[0];
        assert!(v <= free + 1e-4, "passed the free speed: {v}");
        if [20, 50, 100, 200, 300].contains(&n) {
            close(&format!("v({t})"), v, free * (1. - (-t / tau).exp()), 0.02);
            let x = pos(&g, 0)[0] - x0;
            let expected = free * (t - tau * (1. - (-t / tau).exp()));
            close(&format!("x({t})"), x, expected, 0.02 + TICK / t);
        }
    }
    close("asymptote", vel(&g, 0)[0], free, 0.005);
}

// (c) a = F/m while traction is not binding: doubling the mass halves the acceleration. With a
// large force the cap grip × surface_grip × g binds and mass no longer matters.
#[test]
fn mass_halves_acceleration_until_traction_binds() {
    let measure = |mass: f32, force: f32, grip: f32, surface: Option<f32>| {
        let mut g = drive(|s| {
            s.surface_grip = surface;
            s.robots[0].profile.mass = mass;
            s.robots[0].profile.grip = grip;
            s.robots[0].drivetrain = model(json!({"max_force": force}));
        });
        accelerate(&mut g, 40)
    };
    let light = measure(40., 200., 1., None);
    let heavy = measure(80., 200., 1., None);
    close("40 kg", light, 200. / 40., 0.005);
    close("80 kg", heavy, 200. / 80., 0.005);
    close("ratio", light / heavy, 2., 0.005);
    // 4000 N on 50 kg would be 80 m/s². Traction allows grip × surface_grip × g.
    for (grip, surface) in [
        (0.8, None),
        (0.4, None),
        (0.8, Some(0.5)),
        (1.2, Some(0.25)),
    ] {
        let cap = f64::from(grip) * f64::from(surface.unwrap_or(1.)) * G;
        for mass in [50., 100.] {
            close(
                &format!("traction grip {grip} surface {surface:?} at {mass} kg"),
                measure(mass, 4000., grip, surface),
                cap,
                0.005,
            );
        }
    }
}

/// Closed-form v(t) from rest for dv/dt = scale × curve(v), curve piecewise linear. On a segment
/// from (v0, a0) with slope k: v(t) = v0 + (a0/k)(exp(scale k t) - 1), reaching (v1, a1) after
/// ln(a1/a0)/(scale k). Past the last point the acceleration stays at its last value.
fn fitted(points: &[[f64; 2]], scale: f64, top: f64, mut t: f64) -> f64 {
    for pair in points.windows(2) {
        let ([v0, a0], [v1, a1]) = (pair[0], pair[1]);
        let k = (a1 - a0) / (v1 - v0);
        let span = if k == 0. {
            (v1 - v0) / (scale * a0)
        } else {
            (a1 / a0).ln() / (scale * k)
        };
        if t <= span {
            let v = if k == 0. {
                v0 + scale * a0 * t
            } else {
                v0 + a0 / k * ((scale * k * t).exp() - 1.)
            };
            return v.min(top);
        }
        t -= span;
    }
    let [v, a] = points[points.len() - 1];
    (v + scale * a * t).min(top)
}

// (d) A fitted acceleration curve is reproduced by linear interpolation, clamped past its last
// point, and scaled by reference_mass / mass.
#[test]
fn fitted_curve_is_reproduced_and_scaled_by_reference_mass() {
    let points = [[0., 6.], [2., 4.], [4., 1.]];
    let (reference, top) = (50., 5.);
    let mut traces = vec![];
    for mass in [50., 100.] {
        let scale = reference / mass;
        let mut g = drive(|s| {
            s.robots[0].profile.mass = mass as f32;
            s.robots[0].profile.speed = top as f32;
            // max_force is required by the contract but the curve replaces the force line.
            s.robots[0].drivetrain = model(json!({"max_force": 10.0,
                "accel_curve": points, "reference_mass": reference}));
        });
        let mut trace = vec![];
        for n in 1..=440 {
            g.step(ahead());
            let t = n as f64 * TICK;
            let v = vel(&g, 0)[0];
            trace.push(v);
            // Samples in every segment and in the clamped tail above 4 m/s.
            if n % 40 == 0 {
                close(
                    &format!("{mass} kg v({t})"),
                    v,
                    fitted(&points, scale, top, t),
                    0.02,
                );
            }
        }
        traces.push(trace);
    }
    // Twice the reference mass is the same run in slow motion: v_100(2t) = v_50(t).
    for n in (20..=220).step_by(20) {
        close(
            &format!("scaling at tick {n}"),
            traces[1][2 * n - 1],
            traces[0][n - 1],
            0.01,
        );
    }
}

// (e) Stopping from speed v with deceleration a takes v/a and v²/(2a). The deceleration is
// brake_decel, or the standstill drive acceleration F/m when absent, never above traction.
#[test]
fn stopping_distance_follows_brake_decel_and_traction() {
    let (force, mass, top) = (260., 52., 3.5);
    let cases: [(Value, f32, Option<f32>, f64); 4] = [
        (
            json!({"max_force": force, "brake_decel": 4.0}),
            1.,
            None,
            4.,
        ),
        (json!({"max_force": force}), 1., None, force / mass),
        // 20 m/s² asked, traction allows 0.5 g.
        (
            json!({"max_force": force, "brake_decel": 20.0}),
            0.5,
            None,
            0.5 * G,
        ),
        // Worn carpet: surface_grip 0.6 on grip 1.
        (
            json!({"max_force": force, "brake_decel": 20.0}),
            1.,
            Some(0.6),
            0.6 * G,
        ),
    ];
    for (drivetrain, grip, surface, a) in cases {
        let mut g = drive(|s| {
            s.surface_grip = surface;
            s.robots[0].profile.grip = grip;
            s.robots[0].drivetrain = model(drivetrain);
        });
        run(&mut g, 200, ahead());
        let (x0, v0) = (pos(&g, 0)[0], vel(&g, 0)[0]);
        close("cruise", v0, top, 0.001);
        let mut stopped = None;
        for n in 1..=300 {
            g.step(Input::default());
            let v = vel(&g, 0)[0];
            assert!(v > -1e-3, "reversed while braking: {v}");
            if stopped.is_none() && v.abs() < 1e-3 {
                stopped = Some(n);
            }
        }
        let n = stopped.unwrap();
        assert!(
            (n as f64 - v0 / a / TICK).abs() <= 1.,
            "stopped after {n} ticks at {a} m/s²"
        );
        let d = pos(&g, 0)[0] - x0;
        close(&format!("stop at {a:.3} m/s²"), d, v0 * v0 / (2. * a), 0.03);
        close(
            &format!("stop at {a:.3} m/s², Euler"),
            d,
            v0 * v0 / (2. * a) - v0 * TICK / 2.,
            0.005,
        );
        // Zero command holds position: no creep on the frictionless floor contact.
        let rest = pos(&g, 0);
        run(&mut g, 200, Input::default());
        let after = pos(&g, 0);
        assert!((after[0] - rest[0]).hypot(after[1] - rest[1]) < 1e-3);
    }
}

// (f) The drivetrain moves the chassis and everything it holds: a = F/(m + N m_piece).
#[test]
fn held_pieces_slow_acceleration() {
    let (force, mass, piece) = (208., 52., 4.);
    let loaded = |count: usize| {
        drive(move |s| {
            s.piece.mass = piece as f32;
            s.robots[0].preload = count;
            s.robots[0].auto_aim = Some(false);
            s.robots[0].drivetrain = model(json!({"max_force": force}));
        })
    };
    for count in [0, 2, 4] {
        let mut g = loaded(count);
        let total = mass + count as f64 * piece;
        close("drive mass", f64::from(g.drive_mass(0)), total, 1e-6);
        close(
            &format!("{count} held"),
            accelerate(&mut g, 40),
            force / total,
            0.005,
        );
    }
    // Emptying the hopper restores the unloaded response.
    let mut g = loaded(4);
    run(
        &mut g,
        110,
        Input {
            fire: true,
            ..Default::default()
        },
    );
    assert!(g.snapshot().robots[0].inventory.is_empty());
    close("drive mass", f64::from(g.drive_mass(0)), mass, 1e-6);
    // Sideways, away from the pieces just launched down the field.
    let before = vel(&g, 0)[1];
    run(
        &mut g,
        40,
        Input {
            y: 1.,
            ..Default::default()
        },
    );
    close(
        "emptied",
        (vel(&g, 0)[1] - before) / (40. * TICK),
        force / mass,
        0.005,
    );
}

// (g) response_ticks and yaw_response_ticks are pure delays: the same motion, exactly N ticks
// later, each on its own channel.
#[test]
fn response_delays_shift_onset_by_exactly_their_ticks() {
    let trace = |drivetrain: Value| {
        let mut g = drive(|s| s.robots[0].drivetrain = model(drivetrain));
        let start = heading(&g);
        (0..80)
            .map(|_| {
                g.step(Input {
                    x: 1.,
                    turn: 1.,
                    ..Default::default()
                });
                (vel(&g, 0)[0], wrap(heading(&g) - start))
            })
            .collect::<Vec<_>>()
    };
    let prompt = trace(json!({"max_force": 208.0}));
    let delayed = trace(json!({"max_force": 208.0, "response_ticks": 7, "yaw_response_ticks": 4}));
    let onset = |t: &[(f64, f64)], f: fn(&(f64, f64)) -> f64| {
        t.iter().position(|s| f(s).abs() > 1e-3).unwrap()
    };
    assert_eq!(onset(&prompt, |s| s.0), 0);
    assert_eq!(onset(&delayed, |s| s.0), 7);
    assert_eq!(onset(&prompt, |s| s.1), 0);
    assert_eq!(onset(&delayed, |s| s.1), 4);
    for n in 0..70 {
        assert!((delayed[n + 7].0 - prompt[n].0).abs() < 1e-4, "speed {n}");
        assert!((delayed[n + 4].1 - prompt[n].1).abs() < 1e-4, "heading {n}");
    }
    // Releasing the stick is delayed too: the robot keeps accelerating for N more ticks.
    let mut g =
        drive(|s| s.robots[0].drivetrain = model(json!({"max_force": 208.0, "response_ticks": 7})));
    run(&mut g, 30, ahead());
    let after: Vec<_> = (0..20)
        .map(|_| {
            g.step(Input::default());
            vel(&g, 0)[0]
        })
        .collect();
    let peak = after.iter().cloned().fold(0., f64::max);
    assert_eq!(after.iter().position(|v| *v == peak), Some(6));
}

// (h) Yaw: the rate ramps at yaw_accel, reaches yaw_rate after yaw_rate/yaw_accel and has then
// turned yaw_rate²/(2 yaw_accel).
#[test]
fn yaw_acceleration_time_and_angle() {
    let rate = 5.; // profile.yaw_rate of the range robot
    for (drivetrain, alpha) in [
        (json!({"max_force": 208.0, "yaw_accel": 4.0}), 4.),
        (json!({"max_force": 208.0, "yaw_accel": 8.0}), 8.),
        // Absent keeps the legacy constant, now without the floor friction torque.
        (json!({"max_force": 208.0}), 12.),
    ] {
        let mut g = drive(|s| s.robots[0].drivetrain = model(drivetrain));
        let (mut last, mut angle, mut reached) = (heading(&g), 0., None);
        for n in 1..=200 {
            g.step(Input {
                turn: 1.,
                ..Default::default()
            });
            let now = heading(&g);
            let omega = wrap(now - last) / TICK;
            angle += wrap(now - last);
            last = now;
            let t = n as f64 * TICK;
            if t < rate / alpha - TICK {
                if n % 10 == 0 {
                    close(
                        &format!("omega({t:.2}) at {alpha}"),
                        omega,
                        alpha * t,
                        0.005,
                    );
                }
            } else if reached.is_none() && omega >= rate * 0.999 {
                reached = Some((n, angle));
            }
            assert!(omega <= rate * 1.001, "overshoot {omega}");
        }
        let (n, turned) = reached.unwrap();
        assert!(
            (n as f64 - rate / alpha / TICK).abs() <= 1.,
            "reached at {n}"
        );
        let t = n as f64 * TICK;
        let expected = rate * rate / (2. * alpha) + rate * (t - rate / alpha);
        close(
            &format!("angle at {alpha}"),
            turned,
            expected,
            0.02 + TICK / t,
        );
        close(
            &format!("angle at {alpha}, Euler"),
            turned,
            expected + rate * TICK / 2.,
            0.005,
        );
        // Spinning in place does not walk the robot across the floor.
        let p = pos(&g, 0);
        assert!((p[0] - 3.).hypot(p[1] - 10.) < 0.01, "{p:?}");
    }
}

// (e) brake_decel only ever slows the robot. With a brake far stronger than the drive
// (25 m/s² against F/m = 2 m/s², traction 3 g above both):
// - a start from rest gains (F/m) DT on its first tick in every direction, whatever residual
//   velocity the resting chassis carries;
// - a full reversal from v0 follows v(t) = v0 - b t until t* = v0/b, then v(t) = -(F/m)(t - t*).
//   The tick that contains t* brakes for part of it and speeds up for the rest.
// Tolerance: 2 mm/s absolute, twenty times the solver noise seen on the cruise speed.
#[test]
fn braking_stops_at_zero_and_never_accelerates_the_robot() {
    let (force, mass, brake, top) = (104., 52., 25., 3.4);
    let a = force / mass;
    let strong = |s: &mut Season| {
        s.robots[0].start = [20., 10., 0.];
        s.robots[0].profile.grip = 3.;
        s.robots[0].profile.speed = top as f32;
        s.robots[0].drivetrain = model(json!({"max_force": force, "brake_decel": brake}));
    };
    let mut g = drive(strong);
    for k in 0..8 {
        let angle = f64::from(k) * std::f64::consts::FRAC_PI_4;
        let (x, y) = (angle.cos(), angle.sin());
        run(&mut g, 150, Input::default());
        let before = vel(&g, 0);
        assert!(before[0].hypot(before[1]) < 1e-4, "at rest: {before:?}");
        g.step(Input {
            x: x as f32,
            y: y as f32,
            ..Default::default()
        });
        let v = vel(&g, 0);
        let gained = v[0] * x + v[1] * y;
        println!(
            "start toward {:.0} deg: {gained:.5} m/s",
            angle.to_degrees()
        );
        assert!((gained - a * TICK).abs() < 1e-4, "{gained}");
        assert!(v[0].hypot(v[1]) < a * TICK + 1e-4, "{v:?}");
    }
    let mut g = drive(strong);
    run(&mut g, 260, ahead());
    let v0 = vel(&g, 0)[0];
    close("cruise", v0, top, 0.001);
    let crossing = v0 / brake;
    for n in 1..=60 {
        g.step(Input {
            x: -1.,
            ..Default::default()
        });
        let t = n as f64 * TICK;
        let expected = if t <= crossing {
            v0 - brake * t
        } else {
            -a * (t - crossing)
        };
        let v = vel(&g, 0)[0];
        assert!(
            (v - expected).abs() < 2e-3,
            "tick {n}: measured {v}, expected {expected}"
        );
    }
    // The tick holding t* = 0.136 s is the fourteenth: 4 ms of drive after 6 ms of braking.
    assert_eq!((crossing / TICK).ceil(), 14.);
}

// Validation added by this stage: a fitted curve with no acceleration at standstill describes a
// robot that can never start (and, without brake_decel, never stop). It is rejected.
#[test]
fn a_curve_without_standstill_acceleration_is_rejected() {
    let check = |first: f64| {
        let mut s = arena();
        s.robots[0].drivetrain = model(json!({"max_force": 300.0,
            "accel_curve": [[0.0, first], [2.0, 4.0]], "reference_mass": 50.0}));
        s.validate()
    };
    check(0.5).unwrap();
    let error = check(0.).unwrap_err().to_string();
    assert!(error.contains("E_DRIVETRAIN"), "{error}");
}

// (i) Legacy robots are untouched: the cap is an acceleration, independent of mass, and the
// chassis skid takes 0.06 g back. The documented migration max_force = accel × mass gives the
// same nominal acceleration without that deficit.
#[test]
fn legacy_acceleration_is_unchanged_and_migration_removes_the_skid_deficit() {
    let accel = 4.;
    let mut legacy = vec![];
    for mass in [35., 65.] {
        let mut g = drive(|s| {
            s.robots[0].profile.mass = mass as f32;
            s.robots[0].profile.accel = accel as f32;
        });
        let a = accelerate(&mut g, 40);
        // Same bound as the existing engine test: 0.02 m/s over 0.4 s.
        assert!((a - (accel - 0.06 * G)).abs() < 0.05, "legacy {a}");
        legacy.push(a);
        let mut g = drive(|s| {
            s.robots[0].profile.mass = mass as f32;
            s.robots[0].profile.accel = accel as f32;
            s.robots[0].drivetrain = model(json!({"max_force": accel * mass}));
        });
        let migrated = accelerate(&mut g, 40);
        close(&format!("migrated {mass} kg"), migrated, accel, 0.005);
        // The deficit is 0.59 m/s²; the migrated robot is not within reach of it.
        assert!(migrated - a > 0.5);
    }
    assert!((legacy[0] - legacy[1]).abs() < 0.0025);
    // A legacy robot ignores surface_grip entirely.
    let mut g = drive(|s| {
        s.surface_grip = Some(0.2);
        s.robots[0].profile.mass = 35.;
        s.robots[0].profile.accel = accel as f32;
    });
    assert_eq!(accelerate(&mut g, 40), legacy[0]);
}

// A differential force-model robot still cannot strafe, and accelerates along its heading at F/m.
#[test]
fn differential_force_model_drives_only_along_its_heading() {
    let mut g = drive(|s| {
        s.robots[0].profile.drive = Drive::Differential;
        s.robots[0].drivetrain = model(json!({"max_force": 208.0}));
    });
    run(
        &mut g,
        60,
        Input {
            y: 1.,
            ..Default::default()
        },
    );
    let p = pos(&g, 0);
    assert!((p[0] - 3.).hypot(p[1] - 10.) < 0.005, "{p:?}");
    close("forward", accelerate(&mut g, 40), 208. / 52., 0.005);
}

// Steering at speed. The contract states a(v) for a straight line. This engine takes v as the
// robot's speed along the commanded velocity change (documented deviation), so a robot at its
// free speed, where F(v) = 0, still has force to change direction. Closed form for the first
// tick of a turn from cruise at u = (u, 0) toward target w: the change points along
// d = (w - u)/|w - u|, the speed along it is u.d, and the velocity moves by
// (F/m)(1 - u.d/v_free) DT along d.
#[test]
fn steering_keeps_authority_at_free_speed_and_never_exceeds_it() {
    let (force, mass, free) = (260., 52., 3.);
    let mut g = drive(|s| {
        // Commanded top speed above the free speed: the drivetrain can only reach v_free.
        s.robots[0].profile.speed = 6.;
        s.robots[0].drivetrain = model(json!({"max_force": force, "free_speed": free}));
    });
    run(&mut g, 600, ahead());
    let u = vel(&g, 0);
    close("cruise at free speed", u[0], free, 0.005);
    let diagonal = Input {
        x: 1.,
        y: 1.,
        ..Default::default()
    };
    g.step(diagonal);
    // The command (6, 6) is capped at the reachable speed: w = v_free (1, 1)/sqrt 2.
    let w = [free / 2f64.sqrt(), free / 2f64.sqrt()];
    let d = [w[0] - u[0], w[1] - u[1]];
    let norm = d[0].hypot(d[1]);
    let along = (u[0] * d[0] + u[1] * d[1]) / norm;
    // w - u opposes u here (the robot must shed forward speed to turn), so it is a braking
    // change at the default brake limit a(0) = F/m.
    assert!(along < 0.);
    let step = force / mass * TICK;
    let v = vel(&g, 0);
    close("first tick, lateral", v[1] - u[1], step * d[1] / norm, 0.01);
    close("first tick, forward", v[0] - u[0], step * d[0] / norm, 0.01);
    // The velocity moves along the chord of the v_free circle from u to w, length L, so the
    // speed never passes the free speed. The speed along the chord runs from -L/2 to +L/2:
    // the first half is braking at F/m, taking (L/2)/(F/m); the second half speeds up under
    // dv/dt = (F/m)(1 - v/v_free) from 0 to L/2, taking (m v_free/F) ln(1/(1 - L/(2 v_free))).
    let a0 = force / mass;
    let expected = norm / 2. / a0 + free / a0 * (1. / (1. - norm / (2. * free))).ln();
    let mut arrived = None;
    for n in 1..=100 {
        g.step(diagonal);
        let v = vel(&g, 0);
        assert!(v[0].hypot(v[1]) <= free + 1e-3, "{v:?}");
        if arrived.is_none() && (v[0] - w[0]).hypot(v[1] - w[1]) < 1e-3 {
            arrived = Some(n + 1);
        }
    }
    // Counted from the first turning tick above; within two ticks of the closed form.
    let ticks = arrived.unwrap() as f64;
    println!("turn took {ticks} ticks, expected {:.1}", expected / TICK);
    assert!((ticks - expected / TICK).abs() <= 2., "{ticks}");
    let v = vel(&g, 0);
    close("turned, x", v[0], w[0], 0.01);
    close("turned, y", v[1], w[1], 0.01);

    // While still accelerating, a steering demand is limited by the speed along the change, not
    // by the total speed. At u = (0.9 v_free, 0) the force line has 10% of F left for going
    // faster, but a change that points mostly sideways meets little speed along itself.
    let mut g = drive(|s| {
        s.robots[0].profile.speed = free as f32;
        s.robots[0].drivetrain = model(json!({"max_force": force, "free_speed": free}));
    });
    while vel(&g, 0)[0] < 0.9 * free {
        g.step(ahead());
    }
    let u = vel(&g, 0);
    let cmd = Input {
        x: 1.,
        y: 0.3,
        ..Default::default()
    };
    g.step(cmd);
    let v = vel(&g, 0);
    // Target: (1, 0.3) × speed, capped to the commanded top speed v_free.
    let scale = free / 1f64.hypot(0.3);
    let w = [scale, 0.3 * scale];
    let d = [w[0] - u[0], w[1] - u[1]];
    let norm = d[0].hypot(d[1]);
    let along = (u[0] * d[0] + u[1] * d[1]) / norm;
    assert!(along > 0. && along < 0.25 * free, "{along}");
    let a = a0 * (1. - along / free);
    close(
        "steering, lateral",
        v[1] - u[1],
        a * TICK * d[1] / norm,
        0.01,
    );
    close(
        "steering, forward",
        v[0] - u[0],
        a * TICK * d[0] / norm,
        0.01,
    );
    // Several times the F(|u|)/m a total-speed reading would leave.
    assert!(a > 5. * a0 * (1. - u[0] / free));
}

// A fitted curve that reaches zero acceleration caps the speed the same way a free speed does.
#[test]
fn a_curve_that_reaches_zero_caps_the_top_speed() {
    let mut g = drive(|s| {
        s.robots[0].profile.speed = 6.;
        s.robots[0].drivetrain = model(json!({"max_force": 10.0,
            "accel_curve": [[0.0, 5.0], [2.5, 0.0], [4.0, 0.0]], "reference_mass": 52.0}));
    });
    // dv/dt = 5 (1 - v/2.5): v(t) = 2.5 (1 - exp(-2 t)).
    for n in 1..=300 {
        g.step(ahead());
        if n % 50 == 0 {
            let t = n as f64 * TICK;
            close(
                &format!("v({t})"),
                vel(&g, 0)[0],
                2.5 * (1. - (-2. * t).exp()),
                0.02,
            );
        }
    }
    assert!(vel(&g, 0)[0] <= 2.5 + 1e-4);
}

// (j) Contacts still govern a force-model robot. A wall stops it.
#[test]
fn a_wall_stops_a_force_model_robot() {
    let mut s = range();
    s.piece.spawns.clear();
    s.robots[0].drivetrain = model(json!({"max_force": 312.0}));
    let half = f64::from(s.robots[0].profile.size[0]) / 2.;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 500, ahead());
    let (p, v) = (pos(&g, 0), vel(&g, 0));
    // Front bumper on the perimeter at x = 10, not through it, and at rest while still pushing.
    assert!((p[0] - (10. - half)).abs() < 0.02, "{p:?}");
    assert!(v[0].abs() < 0.02 && v[1].abs() < 0.02, "{v:?}");
    let [x, y, _, _] = g.snapshot().robots[0].pose.rotation;
    assert!(1. - 2. * (x * x + y * y) > 0.99, "tipped");
    let held = pos(&g, 0);
    run(&mut g, 100, ahead());
    assert!((pos(&g, 0)[0] - held[0]).abs() < 0.005);
}

// (j) Pushing, direction only. Two robots meet head on under authored routes and keep pushing.
// Each can push with at most min(F, grip m g): its drive force, or what its tyres transmit.
// - Same 1500 N drivetrain, 90 kg against 45 kg: both are traction-limited (883 N and 441 N), so
//   the heavier robot, which also arrives with more momentum, drives the pair its way.
// - Same 60 kg, 450 N against 200 N: neither reaches the 589 N traction limit, so the stronger
//   drivetrain wins. Under the legacy model (an acceleration cap scaled by mass) equal masses
//   with equal `accel` would stall; here the outcome follows the configured force.
#[test]
fn the_robot_that_can_push_harder_wins_a_head_on_push() {
    // (left mass, left force, right mass, right force, direction the pair must move)
    for (left, right, push) in [
        ((90., 1500.), (45., 1500.), 1.),
        ((45., 1500.), (90., 1500.), -1.),
        ((60., 450.), (60., 200.), 1.),
        ((60., 200.), (60., 450.), -1.),
    ] {
        let mut s = range();
        s.blocks.clear();
        s.piece.spawns.clear();
        s.phases[0].control = Control::Auto;
        s.phases[0].ticks = 600;
        let mut other = s.robots[0].clone();
        other.id = "B2".into();
        other.side = 1;
        s.robots.push(other);
        for (i, (x, goal, (mass, force))) in [(2.5, 8.5, left), (7.5, 1.5, right)]
            .into_iter()
            .enumerate()
        {
            let r = &mut s.robots[i];
            r.start = [x, 2.5, 0.];
            r.profile.speed = 2.5;
            r.profile.mass = mass;
            r.drivetrain = model(json!({"max_force": force}));
            r.route = vec![Waypoint {
                x: goal,
                y: 2.5,
                heading: 0.,
                speed: 2.5,
                wait: 0,
                action: Action::Idle,
            }];
        }
        let mut g = Game::new(s, 42, None).unwrap();
        let mut contact = None;
        let mut checked = false;
        for n in 0..500 {
            g.step(Input::default());
            assert!(g.conserved());
            let (a, b) = (pos(&g, 0)[0], pos(&g, 1)[0]);
            if contact.is_none() && b - a < 0.75 + 0.03 {
                contact = Some((n, a, b));
            }
            if let Some((at, a0, b0)) = contact {
                if n == at + 150 {
                    println!(
                        "{left:?} against {right:?}: pair moved {:.2} and {:.2}",
                        a - a0,
                        b - b0
                    );
                    assert!((a - a0) * push > 0.3 && (b - b0) * push > 0.3);
                    checked = true;
                }
            }
            // They never pass through each other.
            assert!(b - a > 0.70, "overlap at tick {n}: {a} {b}");
        }
        assert!(checked);
    }
}

/// A robot that launches its one preloaded piece level, straight down the arena.
fn launcher(height: f32, speed: f32, edit: impl FnOnce(&mut Piece)) -> Game {
    let mut s = arena();
    let r = &mut s.robots[0];
    r.preload = 1;
    r.auto_aim = Some(false);
    r.profile.elevation = 0.;
    r.profile.launch = speed;
    r.profile.outlet = [0.25, 0., height];
    edit(&mut s.piece);
    Game::new(s, 42, Some(0)).unwrap()
}
/// Piece 0 position after each of `ticks` steps, fire held from the first.
fn flight(g: &mut Game, ticks: usize) -> Vec<[f64; 3]> {
    (0..ticks)
        .map(|_| {
            g.step(Input {
                fire: true,
                ..Default::default()
            });
            g.snapshot().pieces[0].unwrap().map(f64::from)
        })
        .collect()
}

// (k) Linear damping. Rapier 0.23 damps the stored velocity once per step in
// `VelocitySolver::writeback_bodies` with `RigidBodyVelocity::apply_damping`:
// v <- v / (1 + dt c), dt the full step. So free-flight horizontal speed falls by
// q = 1/(1 + c DT) per tick, and so does the distance covered per tick. Positions integrate over
// four substeps with the same formula at dt/4, so the first tick covers v0 DT / (1 + c DT/4).
// In the limit this is the linear drag law v(t) = v0 exp(-c t).
#[test]
fn piece_linear_damping_decays_free_flight_speed_as_rapier_predicts() {
    let (v0, n) = (5., 25usize);
    for c in [None, Some(0.5), Some(2.0)] {
        let mut g = launcher(1.6, v0 as f32, |p| p.linear_damping = c);
        let origin = pos(&g, 0)[0] + 0.25;
        let path = flight(&mut g, 2 * n);
        assert!(path[2 * n - 1][2] > 0.3, "still in free flight");
        let c = f64::from(c.unwrap_or(0.));
        let q = 1. / (1. + c * TICK);
        let (first, second) = (path[n - 1][0] - origin, path[2 * n - 1][0] - path[n - 1][0]);
        close(
            &format!("decay over {n} ticks, c={c}"),
            second / first,
            q.powi(n as i32),
            1e-3,
        );
        let sum = if c == 0. {
            n as f64
        } else {
            (1. - q.powi(n as i32)) / (1. - q)
        };
        close(
            &format!("distance, c={c}"),
            first,
            v0 * TICK / (1. + c * TICK / 4.) * sum,
            1e-3,
        );
        // Against the continuous drag law, to first order in DT.
        if c > 0. {
            let t = n as f64 * TICK;
            close(
                &format!("drag law, c={c}"),
                first,
                v0 / c * (1. - (-c * t).exp()),
                0.01,
            );
        }
        // Lateral drift stays zero.
        assert!((path[2 * n - 1][1] - 10.).abs() < 1e-4);
    }
}

// (k) Angular damping. A ball rolling without slip carries its spin; damping the spin at rate c
// drains the roll through floor friction, so more damping means a shorter roll-out.
#[test]
fn piece_angular_damping_shortens_roll_out_monotonically() {
    let mut distances = vec![];
    for c in [Some(0.), Some(0.6), None, Some(3.), Some(8.)] {
        let mut g = launcher(0.32, 3., |p| p.angular_damping = c);
        let origin = pos(&g, 0)[0] + 0.25;
        let path = flight(&mut g, 400);
        let end = path[399];
        assert!(end[2] < 0.12, "on the floor: {end:?}");
        println!("angular damping {c:?}: rolled {:.3} m", end[0] - origin);
        distances.push(end[0] - origin);
    }
    assert!(
        distances.windows(2).all(|w| w[0] > w[1] + 0.05),
        "{distances:?}"
    );
}

// (k) Angular damping, closed form. Rapier damps spin as dw/dt = -c w. For a solid sphere
// rolling without slip (v = w r, I = 2/5 m r²) floor friction f keeps the contact point at rest:
// I dw/dt = -c I w + f r and m dv/dt = -f give dv/dt = -c v (I/mr²)/(1 + I/mr²) = -(2/7) c v.
// Sampled once rolling is established: the piece is released without spin and first skids.
#[test]
fn rolling_speed_decays_at_two_sevenths_of_the_angular_damping() {
    for c in [None, Some(0.6), Some(3.)] {
        let mut g = launcher(0.32, 3., |p| p.angular_damping = c);
        let path = flight(&mut g, 400);
        let speed = |n: usize| (path[n][0] - path[n - 1][0]) / TICK;
        let rate = 2. / 7. * f64::from(c.unwrap_or(1.2));
        // Two one-second windows after 1.5 s on the floor.
        // Tolerance 2%: Rapier's implicit factor 1/(1 + c DT) per tick is exp(-c DT) to first
        // order, so the realized rate is low by about c DT/2, 1.5% at c = 3.
        for start in [150, 250] {
            assert!(path[start][2] < 0.0915, "rolling on the floor");
            close(
                &format!("c={c:?} decay from tick {start}"),
                speed(start + 100) / speed(start),
                (-rate).exp(),
                0.02,
            );
        }
    }
}

// (k) Stating the legacy values is the legacy behaviour, bit for bit.
#[test]
fn piece_damping_defaults_are_identical_to_legacy() {
    let roll = |angular: Option<f32>, linear: Option<f32>| {
        let mut g = launcher(0.32, 3., |p| {
            p.angular_damping = angular;
            p.linear_damping = linear;
        });
        flight(&mut g, 300)
    };
    assert_eq!(roll(None, None), roll(Some(1.2), Some(0.)));
    assert_ne!(roll(None, None), roll(Some(1.2), Some(0.1)));
    let cycle = |angular: Option<f32>, linear: Option<f32>| {
        let mut s = range();
        s.piece.angular_damping = angular;
        s.piece.linear_damping = linear;
        let mut g = Game::new(s, 42, None).unwrap();
        run(&mut g, 1000, Input::default());
        g.ledger
    };
    let legacy = cycle(None, None);
    assert!(legacy.iter().any(|e| e.kind == "Entry basket"));
    assert_eq!(legacy, cycle(Some(1.2), Some(0.)));
}

fn shooter(spinup: Option<u32>) -> Season {
    let mut s = arena();
    let r = &mut s.robots[0];
    r.preload = 6;
    r.profile.capacity = 6;
    r.auto_aim = Some(false);
    r.equipment = Some(
        serde_json::from_value(json!({"intake": true, "shooter": true, "place": false,
            "climb": false, "intake_edge": "Front", "intake_width": null, "transfer_ticks": 0,
            "elevation_spread": 0.0, "spinup_ticks": spinup}))
        .unwrap(),
    );
    s
}
fn releases(g: &Game) -> Vec<u32> {
    g.ledger
        .iter()
        .filter(|e| e.kind == "Release")
        .map(|e| e.tick)
        .collect()
}

// (l) Spin-up delays the first release after fire is commanded from idle by exactly
// spinup_ticks. Releases that follow while fire is held keep the fire_ticks cadence (25 here).
// After more than spinup_ticks ticks without a command the shooter is idle and waits again.
#[test]
fn spinup_delays_the_first_release_only_and_reapplies_after_idling() {
    // Fire held on ticks 0-59, 80-105 and from 137. Pauses: 20 ticks (still spinning) and 31.
    let script = |g: &mut Game| {
        for tick in 0..230 {
            let fire = matches!(tick, 0..=59 | 80..=105 | 137..);
            g.step(Input {
                fire,
                ..Default::default()
            });
            assert!(g.conserved());
        }
    };
    // Without spin-up six preloaded pieces leave on the first commanded tick at or after each
    // 25-tick interval: 0, 25, 50, then 80 (allowed from 75, commanded from 80), 105, and 137
    // (allowed from 130, commanded from 137).
    let mut plain = Game::new(shooter(None), 42, Some(0)).unwrap();
    script(&mut plain);
    assert_eq!(releases(&plain), [0, 25, 50, 80, 105, 137]);
    let mut spun = Game::new(shooter(Some(30)), 42, Some(0)).unwrap();
    script(&mut spun);
    // From idle at 0: 0 + 30, then 25 later. The next is allowed from 80 and the command
    // resumes at 80 after only 20 idle ticks, inside the 30-tick window: no new wait.
    // Last commanded at 105, commanded again at 137 after 31 idle ticks: 137 + 30, then 25 later.
    assert_eq!(releases(&spun), [30, 55, 80, 105, 167, 192]);

    // The snapshot reports the wait only for robots that have a spin-up.
    let mut g = Game::new(shooter(Some(30)), 42, Some(0)).unwrap();
    assert_eq!(g.snapshot().robots[0].spinup_remaining, Some(30));
    let fire = Input {
        fire: true,
        ..Default::default()
    };
    run(&mut g, 10, fire);
    assert_eq!(g.snapshot().robots[0].spinup_remaining, Some(20));
    run(&mut g, 30, fire);
    assert_eq!(g.snapshot().robots[0].spinup_remaining, Some(0));
    run(&mut g, 31, Input::default());
    assert_eq!(g.snapshot().robots[0].spinup_remaining, Some(30));
    let plain = Game::new(shooter(None), 42, Some(0)).unwrap();
    assert_eq!(plain.snapshot().robots[0].spinup_remaining, None);
    let text = serde_json::to_string(&plain.snapshot()).unwrap();
    assert!(!text.contains("spinup_remaining"));
}

// (l) The idle threshold is exact: "idle again after spinup_ticks ticks without a fire command".
// Fire is held on ticks 0-40 (first release at 30, the next allowed from 55), then paused.
// - 29 ticks without a command (41-69), resumed at 70: still spinning, releases at 70, 95, 120.
// - 30 ticks without a command (41-70), resumed at 71: idle, releases at 71 + 30 = 101, 126.
#[test]
fn spinup_is_idle_after_exactly_spinup_ticks_without_a_command() {
    let shots = |resume: u32| {
        let mut g = Game::new(shooter(Some(30)), 42, Some(0)).unwrap();
        for tick in 0..140 {
            g.step(Input {
                fire: tick <= 40 || tick >= resume,
                ..Default::default()
            });
            assert!(g.conserved());
        }
        releases(&g)
    };
    assert_eq!(shots(70), [30, 70, 95, 120]);
    assert_eq!(shots(71), [30, 101, 126]);
}

// (l) An authored Fire waypoint issues its command once, on arrival. With a spin-up the shot
// leaves spinup_ticks later, still exactly once.
#[test]
fn route_fire_waits_for_spinup_and_releases_once() {
    let shots = |spinup: Option<u32>| {
        let mut s = shooter(spinup);
        s.phases[0].control = Control::Auto;
        s.phases[0].ticks = 300;
        let [x, y, heading] = s.robots[0].start;
        s.robots[0].route = vec![Waypoint {
            x,
            y,
            heading,
            speed: 1.,
            wait: 100,
            action: Action::Fire,
        }];
        let mut g = Game::new(s, 42, None).unwrap();
        run(&mut g, 300, Input::default());
        let auto = &g.snapshot().robots[0].auto;
        assert_eq!((auto.missed, auto.completed.is_some()), (0, true));
        releases(&g)
    };
    let plain = shots(None);
    assert_eq!(plain.len(), 1);
    assert_eq!(shots(Some(40)), [plain[0] + 40]);
}

fn bot_season() -> Season {
    let mut s = range();
    let r = &mut s.robots[0];
    r.bot = Some(
        serde_json::from_value(json!({"role": "Scorer", "speed_scale": 0.9,
            "reaction_ticks": 10, "steering_noise": 0.02}))
        .unwrap(),
    );
    r.drivetrain = model(
        json!({"max_force": 312.0, "free_speed": 5.0, "brake_decel": 6.0,
        "yaw_accel": 14.0, "response_ticks": 2, "yaw_response_ticks": 2}),
    );
    // A shooter that needs 0.3 s from idle before its first release.
    r.equipment = Some(
        serde_json::from_value(json!({"intake": true, "shooter": true, "place": false,
            "climb": false, "intake_edge": "Front", "intake_width": null, "transfer_ticks": 0,
            "elevation_spread": 0.0, "spinup_ticks": 30}))
        .unwrap(),
    );
    s.surface_grip = Some(0.9);
    s.piece.linear_damping = Some(0.05);
    s.piece.angular_damping = Some(1.5);
    s.validate().unwrap();
    s
}

/// Synthetic two-against-two match on a 12 m by 6 m floor: every robot is bot-driven with a
/// different force-model drivetrain, and ten loose balls sit between the alliances.
fn skirmish() -> Season {
    let mut s = range();
    s.field = [12., 6.];
    s.blocks.clear();
    s.phases[0].ticks = 1500;
    s.targets[0].center = [9., 3., 1.];
    let mut far = s.targets[0].clone();
    far.id = "far-basket".into();
    far.side = 1;
    far.center = [3., 3., 1.];
    s.targets.push(far);
    s.piece.spawns = (0..10)
        .map(|k| [5. + 0.5 * (k % 5) as f32, 1.5 + 3. * (k / 5) as f32, 0.091])
        .collect();
    let template = s.robots[0].clone();
    let drivetrains = [
        json!({"max_force": 312.0}),
        json!({"max_force": 400.0, "free_speed": 4.2, "brake_decel": 7.0, "response_ticks": 3,
            "yaw_response_ticks": 2, "yaw_accel": 16.0}),
        json!({"max_force": 10.0, "accel_curve": [[0.0, 5.5], [2.0, 4.0], [4.5, 0.5]],
            "reference_mass": 50.0, "brake_decel": 6.0}),
        json!({"max_force": 250.0, "free_speed": 5.0, "response_ticks": 1}),
    ];
    s.robots = drivetrains
        .into_iter()
        .enumerate()
        .map(|(k, drivetrain)| {
            let mut r = template.clone();
            let side = k / 2;
            r.id = format!("{}{}", if side == 0 { "B" } else { "R" }, k % 2 + 1);
            r.side = side;
            r.start = if side == 0 {
                [1., 2. + 2. * (k % 2) as f32, 0.]
            } else {
                [11., 2. + 2. * (k % 2) as f32, std::f32::consts::PI]
            };
            r.profile.mass = 40. + 12. * k as f32;
            r.bot = Some(
                serde_json::from_value(json!({"role": "Scorer", "speed_scale": 0.9,
                    "reaction_ticks": 8 + 2 * k, "steering_noise": 0.03}))
                .unwrap(),
            );
            r.drivetrain = model(drivetrain);
            r
        })
        .collect();
    s.surface_grip = Some(0.95);
    s.piece.linear_damping = Some(0.05);
    s.validate().unwrap();
    s
}

// (m) Same configuration and seed, same ledger. Pieces are conserved on every tick.
#[test]
fn force_model_matches_are_deterministic_and_conserve_pieces() {
    let play = |season: fn() -> Season, seed: u32| {
        let mut g = Game::new(season(), seed, None).unwrap();
        while !g.done() {
            g.step(Input::default());
            assert!(g.conserved());
        }
        assert!(!g.ledger.is_empty());
        (
            hash(&serde_json::to_vec(&g.ledger).unwrap()),
            serde_json::to_string(&g.snapshot()).unwrap(),
            g.ledger.len(),
            g.snapshot().score,
        )
    };
    for season in [bot_season, skirmish] {
        for seed in [42, 7] {
            let first = play(season, seed);
            println!("seed {seed}: {} events, score {:?}", first.2, first.3);
            assert_eq!(first, play(season, seed));
        }
    }
    // The two-against-two match is a real contest: both alliances pick up and score, and the
    // seed matters (bot steering noise), so the equality above is not vacuous.
    let (a, b) = (play(skirmish, 42), play(skirmish, 7));
    assert!(a.3[0] > 0 && a.3[1] > 0, "{:?}", a.3);
    assert_ne!(a.0, b.0);
}

fn station_fixture(kind: Task) -> Season {
    let mut s = range();
    s.robots[0].arm = Some(Arm {
        reach: 0.8,
        height: 1.5,
        lift: 0.7,
        ticks: 60,
        stroke: None,
        place_ticks: None,
    });
    s.stations = Some(
        serde_json::from_value(json!([{"id": "slot", "kind": kind, "side": 0,
            "center": [1.5, 2.5, 0.8], "tolerance": 0.4,
            "lift": if kind == Task::Place { 0.0 } else { 0.45 }, "points": 9,
            "phases": ["practice"]}]))
        .unwrap(),
    );
    s
}

// Placement and climbing still work for a force-model robot with command delay. The arm timer
// does not depend on the drivetrain, so a placement from rest lands on the same tick. The climb
// controller applies its own impulses (documented approximation): the lift is unchanged.
#[test]
fn force_model_robot_places_and_climbs_like_a_legacy_robot() {
    let drivetrain = || {
        model(
            json!({"max_force": 312.0, "free_speed": 4.5, "brake_decel": 7.0,
            "response_ticks": 4, "yaw_response_ticks": 4}),
        )
    };
    let placed = |force: bool| {
        let mut s = station_fixture(Task::Place);
        s.robots[0].preload = 2;
        if force {
            s.robots[0].drivetrain = drivetrain();
        }
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(
            &mut g,
            255,
            Input {
                place: true,
                ..Default::default()
            },
        );
        assert_eq!(g.snapshot().score, [9, 0]);
        g.ledger
            .iter()
            .map(|e| (e.tick, e.kind.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(placed(true), placed(false));
    let climbed = |force: bool| {
        let mut s = station_fixture(Task::Climb);
        if force {
            s.robots[0].drivetrain = drivetrain();
        }
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(
            &mut g,
            210,
            Input {
                climb: true,
                ..Default::default()
            },
        );
        assert_eq!(g.snapshot().score, [9, 0]);
        (
            g.ledger.iter().map(|e| e.tick).collect::<Vec<_>>(),
            pos(&g, 0)[2],
        )
    };
    let (legacy, force) = (climbed(false), climbed(true));
    assert!(force.1 > 0.63, "{force:?}");
    assert!((force.1 - legacy.1).abs() < 0.01);
    // Within a few ticks of the legacy climb: only the floor friction during the approach differs.
    assert!(
        (i64::from(force.0[0]) - i64::from(legacy.0[0])).abs() <= 5,
        "{force:?} {legacy:?}"
    );
}

// (n) Functional sanity on the shipped synthetic range: a bot driving a force-model robot with
// command delay still collects the ball, shoots it and scores.
#[test]
fn bot_with_force_model_completes_a_cycle_on_the_range() {
    let mut g = Game::new(bot_season(), 42, None).unwrap();
    run(&mut g, 1001, Input::default());
    let kinds: Vec<_> = g.ledger.iter().map(|e| e.kind.as_str()).collect();
    println!(
        "{kinds:?} at {:?}",
        g.ledger.iter().map(|e| e.tick).collect::<Vec<_>>()
    );
    let at = |kind: &str| kinds.iter().position(|k| *k == kind);
    let (pickup, release, entry) = (at("Pickup"), at("Release"), at("Entry basket"));
    assert!(
        pickup.is_some() && pickup < release && release < entry,
        "{kinds:?}"
    );
    // One ball exists, so one entry is the whole score.
    assert_eq!(g.snapshot().score, [3, 0]);
}

// A disabled (Coast phase) force-model robot brakes at its brake limit, v²/(2a). A legacy robot
// keeps today's behaviour: only the 0.06 g chassis skid slows it, v²/(2 × 0.06 g).
#[test]
fn disabled_force_model_robot_brakes_and_legacy_robot_still_slides() {
    let coast = |drivetrain: Option<Drivetrain>| {
        let mut s = arena();
        s.phases[0].ticks = 200;
        s.phases.push(Phase {
            assess_at_rest: None,
            id: "disabled".into(),
            label: None,
            ticks: 1500,
            control: Control::Coast,
            active: Active::Both,
            count_entries: false,
        });
        s.robots[0].drivetrain = drivetrain;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(&mut g, 200, ahead());
        let (x0, v0) = (pos(&g, 0)[0], vel(&g, 0)[0]);
        run(&mut g, 1500, ahead());
        assert!(vel(&g, 0)[0].abs() < 1e-3);
        (pos(&g, 0)[0] - x0, v0)
    };
    let (d, v) = coast(model(json!({"max_force": 260.0, "brake_decel": 5.0})));
    close("disabled force model", d, v * v / (2. * 5.), 0.03);
    let (d, v) = coast(None);
    close("disabled legacy", d, v * v / (2. * 0.06 * G), 0.03);
}

// (g) A disabled robot does not act on commands still inside its response delay. With
// response_ticks = 50 and a = F/m = 4 m/s², full command from tick 0:
// - enabled ticks 0-99: the command of tick k acts on tick k + 50, so v = a (n - 50) DT after n
//   ticks, 2 m/s at the buzzer;
// - disabled ticks 100-249: the fifty commands still in the delay line are dropped. The robot
//   brakes at once at a(0) = 4 m/s²: it never goes faster than at the buzzer, stops within
//   v/a = 0.5 s and v²/(2a) = 0.5 m (less v DT/2 for the integrator);
// - enabled again from tick 250: the delay is a full fifty ticks again, motion resumes on
//   tick 300.
#[test]
fn a_disabled_robot_drops_commands_still_in_its_response_delay() {
    let (force, mass, delay) = (208., 52., 50usize);
    let a = force / mass;
    let mut s = arena();
    s.phases[0].ticks = 100;
    let mut disabled = s.phases[0].clone();
    disabled.id = "disabled".into();
    disabled.ticks = 150;
    disabled.control = Control::Coast;
    let mut again = s.phases[0].clone();
    again.id = "again".into();
    again.ticks = 200;
    s.phases.extend([disabled, again]);
    s.robots[0].drivetrain = model(json!({"max_force": force, "response_ticks": delay}));
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, delay, ahead());
    assert!(vel(&g, 0)[0].abs() < 1e-4);
    run(&mut g, 100 - delay, ahead());
    assert_eq!(g.snapshot().phase, 1);
    let (x0, v0) = (pos(&g, 0)[0], vel(&g, 0)[0]);
    close(
        "speed at the buzzer",
        v0,
        a * (100 - delay) as f64 * TICK,
        0.005,
    );
    let mut stopped = None;
    for n in 1..=150 {
        g.step(ahead());
        let v = vel(&g, 0)[0];
        assert!(v <= v0 + 1e-4, "sped up while disabled: {v} at tick {n}");
        if n <= 40 {
            assert!(
                (v - (v0 - a * n as f64 * TICK)).abs() < 2e-3,
                "tick {n}: {v}"
            );
        }
        if stopped.is_none() && v.abs() < 1e-3 {
            stopped = Some(n);
        }
    }
    assert!((stopped.unwrap() as f64 - v0 / a / TICK).abs() <= 1.);
    let d = pos(&g, 0)[0] - x0;
    close("disabled stop", d, v0 * v0 / (2. * a), 0.03);
    close(
        "disabled stop, Euler",
        d,
        v0 * v0 / (2. * a) - v0 * TICK / 2.,
        0.005,
    );
    // Re-enabled: nothing moves for exactly `delay` ticks, then the first command acts.
    assert_eq!(g.snapshot().phase, 2);
    run(&mut g, delay, ahead());
    assert!(vel(&g, 0)[0].abs() < 1e-4);
    g.step(ahead());
    close("first tick after the delay", vel(&g, 0)[0], a * TICK, 0.01);
}

// (i) A legacy robot sharing the field with a force-model robot is untouched, bit for bit: the
// contact hook only acts on colliders that opted in. Both robots drive authored routes 20 m
// apart; the legacy robot's pose trace must not depend on which model the other one uses.
#[test]
fn a_legacy_robot_is_bit_identical_beside_a_force_model_robot() {
    let traces = |drivetrain: Option<Drivetrain>| {
        let mut s = arena();
        s.phases[0].control = Control::Auto;
        s.robots[0].start = [8., 10., 0.];
        let mut other = s.robots[0].clone();
        other.id = "B2".into();
        other.start = [30., 5., 0.];
        other.drivetrain = drivetrain;
        s.robots.push(other);
        for (r, goal) in s.robots.iter_mut().zip([[14., 13.], [34., 8.]]) {
            r.route = vec![Waypoint {
                x: goal[0],
                y: goal[1],
                heading: 1.,
                speed: 3.,
                wait: 0,
                action: Action::Idle,
            }];
        }
        let mut g = Game::new(s, 42, None).unwrap();
        let mut trace = (vec![], vec![]);
        for _ in 0..600 {
            g.step(Input::default());
            let robots = g.snapshot().robots;
            for (out, r) in [&mut trace.0, &mut trace.1].into_iter().zip(&robots) {
                out.push((r.pose.pos, r.pose.vel, r.pose.rotation));
            }
        }
        trace
    };
    let legacy = traces(None);
    let mixed = traces(model(json!({"max_force": 208.0, "brake_decel": 5.0})));
    assert_eq!(legacy.0, mixed.0);
    // The comparison is not vacuous: the other robot did drive differently, and both arrived.
    assert_ne!(legacy.1, mixed.1);
    for trace in [&legacy.0, &mixed.0] {
        let end = trace[599].0;
        assert!((end[0] - 14.).hypot(end[1] - 13.) < 0.15, "{end:?}");
    }
    let end = mixed.1[599].0;
    assert!((end[0] - 34.).hypot(end[1] - 8.) < 0.15, "{end:?}");
}

// ---------------------------------------------------------------------------------------------
// Characterization of approximations that remain (docs/fidelity/drivetrain-physics.md, section
// "Approximations that remain"). These assert what the engine does, with the closed form of the
// approximation, so the documented numbers are measured rather than asserted from reading code.
// They are not claims that a real robot or game piece behaves this way.
// ---------------------------------------------------------------------------------------------

// Piece restitution is averaged with the floor's zero restitution (Rapier's default Average
// rule), so a piece configured with bounce e rebounds with e/2: the apex above the resting
// height is (e/2)² of the drop, not e². Tolerance 10%: contact is detected on a 10 ms grid, so
// the impact speed is off by up to g DT in about 4 m/s (2.5%, 5% in height).
#[test]
fn approximation_piece_rebound_uses_half_the_configured_bounce() {
    for bounce in [0.3, 0.8] {
        let mut g = launcher(1.0, 1., |p| p.bounce = bounce);
        let radius = 0.09;
        let drop = pos(&g, 0)[2] + 1.0 - radius;
        let path = flight(&mut g, 150);
        let impact = (1..path.len() - 1)
            .find(|&n| path[n][2] < path[n - 1][2] && path[n][2] <= path[n + 1][2])
            .unwrap();
        let apex = path[impact..]
            .iter()
            .take_while(|p| p[2] > radius - 0.02)
            .map(|p| p[2])
            .fold(0., f64::max)
            - radius;
        let e = f64::from(bounce);
        close(
            &format!("rebound at bounce {bounce}"),
            apex,
            (e / 2.).powi(2) * drop,
            0.10,
        );
        assert!(apex < 0.5 * e * e * drop, "nowhere near e² h");
    }
}

// The drive impulse acts at the centre of mass, so acceleration produces no pitch moment. A
// 1.4 m tall robot with its centre of mass 1.25 m above the floor on a 0.55 m wheelbase would
// tip at a > g (L/2)/h = 2.2 m/s²; here it accelerates at 20 m/s² and stays flat.
#[test]
fn approximation_drive_force_produces_no_pitch_moment() {
    for force_model in [false, true] {
        let mut g = drive(|s| {
            let r = &mut s.robots[0];
            r.profile.size = [0.55, 0.7, 1.4];
            r.profile.com = Some([0., 0., 0.55]);
            r.profile.outlet = [0.25, 0., 0.8];
            r.profile.grip = 3.;
            r.profile.accel = 20.;
            if force_model {
                r.drivetrain = model(json!({"max_force": 20.0 * 52.0}));
            }
        });
        let mut least: f64 = 1.;
        let before = vel(&g, 0)[0];
        for _ in 0..15 {
            g.step(ahead());
            let [x, y, _, _] = g.snapshot().robots[0].pose.rotation.map(f64::from);
            least = least.min(1. - 2. * (x * x + y * y));
        }
        let a = (vel(&g, 0)[0] - before) / (15. * TICK);
        println!("force model {force_model}: {a:.2} m/s², least up.z {least:.6}");
        assert!(a > 19., "{a}");
        assert!(least > 0.9995, "{least}");
    }
}

// Legacy robots keep the chassis skid in every direction of motion. Braking: the cap plus
// 0.06 g, so from v the stop takes v²/(2 (accel + 0.06 g)), less v DT/2 for the integrator. Yaw:
// the 12 rad/s² slew loses to the same friction, a footprint-dependent amount.
#[test]
fn approximation_legacy_braking_and_yaw_include_the_chassis_skid() {
    let mut g = drive(|_| {});
    run(&mut g, 200, ahead());
    let (x0, v0) = (pos(&g, 0)[0], vel(&g, 0)[0]);
    // Steady speed sits one tick of skid below the commanded 3.5 m/s.
    close("legacy cruise", v0, 3.5 - 0.06 * G * TICK, 0.001);
    run(&mut g, 150, Input::default());
    assert!(vel(&g, 0)[0].abs() < 1e-3);
    let a = 6. + 0.06 * G;
    close(
        "legacy stop",
        pos(&g, 0)[0] - x0,
        v0 * v0 / (2. * a) - v0 * TICK / 2.,
        0.01,
    );
    let spin = |drivetrain: Option<Drivetrain>| {
        let mut g = drive(|s| s.robots[0].drivetrain = drivetrain);
        let turn = Input {
            turn: 1.,
            ..Default::default()
        };
        run(&mut g, 10, turn);
        let before = heading(&g);
        g.step(turn);
        let first = wrap(heading(&g) - before);
        run(&mut g, 19, turn);
        let before = heading(&g);
        g.step(turn);
        (wrap(heading(&g) - before) - first) / (20. * TICK * TICK)
    };
    let (legacy, modeled) = (spin(None), spin(model(json!({"max_force": 312.0}))));
    println!("net yaw acceleration: legacy {legacy:.2}, force model {modeled:.2} rad/s²");
    close("force model yaw", modeled, 12., 0.005);
    assert!((7.0..11.0).contains(&legacy), "{legacy}");
}

// The drive needs a floor contact found by the previous physics step, and a match starts with
// none (the chassis spawns 1 mm above the floor). The first commanded tick of a match is
// therefore lost, for legacy and force-model robots alike; every later tick acts. This is the
// one residual between the modeled and realized response from a standing start at tick 0:
// v_n = a (n - 1) DT.
#[test]
fn approximation_first_tick_of_a_match_has_no_floor_support() {
    let mut s = arena();
    s.robots[0].drivetrain = model(json!({"max_force": 208.0}));
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    g.step(ahead());
    assert_eq!(vel(&g, 0)[0], 0.);
    for n in 2..=40 {
        g.step(ahead());
        if n % 10 == 0 {
            let expected = 208. / 52. * (n - 1) as f64 * TICK;
            close(
                &format!("v after {n} ticks"),
                vel(&g, 0)[0],
                expected,
                0.005,
            );
        }
    }
}
