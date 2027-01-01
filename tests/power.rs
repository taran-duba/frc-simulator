//! Battery and motor model (`Robot.power`) against closed forms and published figures.
//!
//! Expectations are worked out next to the assertion from the motor's published constants, never
//! read back from the engine. The arena is an empty synthetic floor.
use frc_sim::{
    cad::parts,
    model::*,
    power::*,
    sim::{battery::Battery, electrics::*, wheels::*, *},
    DT,
};
use serde_json::json;

const G: f32 = 9.81;
/// Constants the model states (src/sim/wheels.rs), repeated so a silent change shows here.
const ETA: f32 = 0.9;
const ROLL: f32 = 0.08;
const WHEEL: f32 = 0.4;

fn range() -> Season {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}
fn block(limits: bool) -> Power {
    let mut v = json!({
        "battery": {"charge": "Fresh"},
        "drive": {"motor": "kraken-x60", "count": 4, "ratio": 6.12, "wheel_diameter": 0.1016}});
    if limits {
        v["drive"]["stator_limit"] = json!(120.);
        v["drive"]["supply_limit"] = json!(70.);
    }
    serde_json::from_value(v).unwrap()
}
/// A 60 kg swerve robot on a 40 m by 20 m empty floor.
fn arena(edit: impl FnOnce(&mut Season)) -> Game {
    let mut s = range();
    s.field = [40., 20.];
    s.blocks.clear();
    s.targets[0].center = [38., 18., 1.];
    s.piece.spawns.clear();
    s.robots[0].start = [3., 10., 0.];
    s.phases[0].ticks = 20000;
    let p = &mut s.robots[0].profile;
    (p.mass, p.speed, p.grip) = (60., 6., 1.1);
    (p.size[0], p.size[1]) = (0.8, 0.8);
    s.robots[0].power = Some(block(true));
    edit(&mut s);
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 50, Input::default());
    g
}
fn run(g: &mut Game, ticks: usize, cmd: Input) {
    for _ in 0..ticks {
        g.step(cmd);
        assert!(g.conserved());
    }
}
fn go(x: f32, y: f32, turn: f32) -> Input {
    Input {
        x,
        y,
        turn,
        ..Default::default()
    }
}
fn state(g: &Game) -> PowerState {
    g.snapshot().robots[0].power.clone().unwrap()
}
fn speed(g: &Game) -> f32 {
    let v = g.snapshot().robots[0].pose.vel;
    v[0].hypot(v[1])
}
#[track_caller]
fn close(what: &str, actual: f32, expected: f32, rel: f32) {
    println!("{what}: measured {actual:.4}, expected {expected:.4}");
    assert!(
        (actual - expected).abs() <= rel * expected.abs(),
        "{what}: measured {actual}, expected {expected} within {}%",
        rel * 100.
    );
}
fn wheels(d: &DriveMotors) -> Wheels {
    let mut p = range().robots[0].profile.clone();
    (p.size, p.mass, p.speed) = ([0.8, 0.8, 0.5], 60., 15.);
    Wheels::new(&p, d, parts::motor(&d.motor).unwrap())
}
fn still(grip: f32) -> Chassis {
    Chassis {
        v: [0.; 2],
        spin: 0.,
        mass: 60.,
        inertia: 6.4,
        com: [0., 0., 0.2],
        grip,
        press: 1.,
        lean: [0.; 2],
    }
}
/// Drives `w` ahead at a constant bus voltage for `ticks`; speed and distance after each.
fn track(w: &mut Wheels, volts: f32, grip: f32, ticks: usize) -> Vec<[f32; 2]> {
    let mut c = still(grip);
    let mut out = vec![];
    let mut x = 0.;
    for _ in 0..ticks {
        let want = Command {
            v: [30., 0.],
            spin: 0.,
        };
        w.aim(want, &c, false);
        let s = w.solve(volts, false, &c);
        w.accept(&s, c.mass);
        c.v[0] += s.force[0] / c.mass * DT;
        c.v[1] += s.force[1] / c.mass * DT;
        x += c.v[0] * DT;
        out.push([c.v[0], x]);
    }
    out
}

#[test]
fn speeding_up_at_a_steady_voltage_follows_the_motor_equation() {
    // No current limits and grip to spare: m' dv/dt = F0 (1 - v / vf) - drag, an exponential.
    let d = block(false).drive;
    let m = parts::motor(&d.motor).unwrap();
    let lever = d.wheel_diameter / 2. / d.ratio;
    let volts = 6.;
    // The drive code stops asking for more at 95% of free speed, far above what 6 V reaches.
    let stall = 4. * m.kt() * volts / m.resistance() * ETA / lever;
    let slope = 4. * ETA / lever / lever
        * m.kt()
        * (1. / (m.kv() * m.resistance()) + m.free_current / m.free_speed);
    let net = stall - ROLL * 60. * G;
    let top = net / slope;
    let rolling = 4. * (WHEEL + m.rotor_inertia.unwrap() / lever / lever);
    let tau = (60. + rolling) / slope;
    let mut w = wheels(&d);
    let run = track(&mut w, volts, 9., 300);
    close("top speed", run[299][0], top, 0.005);
    for n in [5usize, 10, 20, 40] {
        let t = n as f32 * DT;
        close(
            &format!("speed at {t} s"),
            run[n - 1][0],
            top * (1. - (-t / tau).exp()),
            0.05,
        );
        let x = top * (t - tau * (1. - (-t / tau).exp()));
        // Speed is stepped before distance, which leads by half a tick of speed.
        close(
            &format!("distance at {t} s"),
            run[n - 1][1] - run[n - 1][0] * DT / 2.,
            x,
            0.06,
        );
    }
}
#[test]
fn a_wall_is_pushed_with_the_least_of_motor_and_grip() {
    let d = block(true).drive;
    let m = parts::motor(&d.motor).unwrap();
    let lever = d.wheel_diameter / 2. / d.ratio;
    let push = |grip: f32, stator: f32, height: f32| {
        let mut d = d.clone();
        d.stator_limit = Some(stator);
        let mut w = wheels(&d);
        let mut out = 0.;
        // The wall holds the robot still, so the chassis never moves.
        for _ in 0..100 {
            let mut c = still(grip);
            c.com[2] = height;
            w.aim(
                Command {
                    v: [30., 0.],
                    spin: 0.,
                },
                &c,
                false,
            );
            let s = w.solve(12., false, &c);
            w.accept(&s, c.mass);
            out = s.force[0];
        }
        out
    };
    let motor = |amps: f32| 4. * m.kt() * amps * ETA / lever - ROLL * 60. * G;
    close("motor limited", push(3., 40., 0.2), motor(40.), 0.002);
    close("motor limited", push(3., 80., 0.2), motor(80.), 0.002);
    // At 120 A the motors make 1034 N; tyres at 1.1 g hold 647 N and spin.
    assert!(motor(120.) > 1.1 * 60. * G);
    close("grip limited", push(1.1, 120., 0.01), 1.1 * 60. * G, 0.002);
    // With the mass higher up, the load moves to the back wheels, whose motors cannot use it all.
    let high = push(1.1, 120., 0.2);
    println!("grip limited with the mass 0.2 m up: {high:.0} N");
    assert!(high < 0.95 * 1.1 * 60. * G && high > motor(80.) / 2.);
}
#[test]
fn driving_and_turning_share_one_grip_budget() {
    let turn = |ahead: f32| {
        let mut w = wheels(&block(true).drive);
        // Wheels already point the right way: let them steer first.
        let want = Command {
            v: [ahead, 0.],
            spin: 40.,
        };
        let mut c = still(1.);
        // Mass at the floor: no load shift between the wheels.
        c.com[2] = 0.;
        for _ in 0..30 {
            w.aim(want, &c, false);
        }
        // Held in place until the tyres spin well past the carpet.
        for _ in 0..30 {
            let s = w.solve(12., false, &c);
            w.accept(&s, c.mass);
        }
        let s = w.solve(12., false, &c);
        (s.force[0].hypot(s.force[1]), s.torque)
    };
    let (none, spin) = turn(0.);
    let (some, less) = turn(12.);
    println!("turn only {none:.0} N {spin:.0} N m, both {some:.0} N {less:.0} N m");
    // Every tyre spins and pushes with its whole grip along the way it was asked to go.
    let at = 0.8f32 / 2. - 0.07;
    let sum = |ahead: f32| {
        let (mut force, mut torque) = ([0f32; 2], 0.);
        for [x, y] in [[at, at], [at, -at], [-at, at], [-at, -at]] {
            let v = [ahead - 40. * y, 40. * x];
            let n = 60. * G / 4. / v[0].hypot(v[1]);
            (force[0], force[1]) = (force[0] + n * v[0], force[1] + n * v[1]);
            torque += n * (x * v[1] - y * v[0]);
        }
        (force[0].hypot(force[1]), torque)
    };
    assert!(none.abs() < 1.);
    close("yaw torque alone", spin, sum(0.).1, 0.01);
    // The solve lets the chassis start to turn within its tick, which bends the slide a little.
    close("yaw torque while driving", less, sum(12.).1, 0.02);
    close("force while turning", some, sum(12.).0, 0.05);
}
#[test]
fn load_moves_back_when_speeding_up() {
    // With grip that depends on the load alone the sum stays; a tall robot loses its front wheels
    // first, and the acceleration then shows as less pull from the motors of the lifted wheels.
    let d = block(false).drive;
    let go = |height: f32| {
        let mut w = wheels(&d);
        let mut c = still(1.1);
        c.com[2] = height;
        let mut last = Solved::default();
        for _ in 0..12 {
            w.aim(
                Command {
                    v: [30., 0.],
                    spin: 0.,
                },
                &c,
                false,
            );
            last = w.solve(12., false, &c);
            w.accept(&last, c.mass);
            c.v[0] += last.force[0] / c.mass * DT;
        }
        last
    };
    assert!(go(0.2).slipping);
    close("all grip used low", go(0.2).force[0], 1.1 * 60. * G, 0.01);
}
#[test]
fn free_speed_and_battery_agree_in_a_match() {
    let mut g = arena(|_| {});
    run(&mut g, 400, go(1., 0., 0.));
    let s = state(&g);
    let p = block(true).drive;
    let m = parts::motor(&p.motor).unwrap();
    let lever = p.wheel_diameter / 2. / p.ratio;
    let slope = 4. * ETA / lever / lever
        * m.kt()
        * (1. / (m.kv() * m.resistance()) + m.free_current / m.free_speed);
    let stall = 4. * m.kt() * s.volts / m.resistance() * ETA / lever;
    let top = ((stall - ROLL * 60. * G) / slope).min(m.free_speed * lever * 0.95);
    close("top speed on this bus", speed(&g), top, 0.01);
    println!("{s:?}");
}
#[test]
fn energy_from_the_battery_ends_up_somewhere() {
    // Battery energy into the drive = heat in the windings + work at the tyres with gear losses.
    let mut w = wheels(&block(true).drive);
    let mut c = still(3.);
    // Low enough that no wheel lifts.
    c.com[2] = 0.05;
    let (mut bus, mut heat, mut shaft, mut drag, mut late) = (0., 0., 0., 0., 0.);
    for _ in 0..60 {
        let before = c.v[0];
        w.aim(
            Command {
                v: [30., 0.],
                spin: 0.,
            },
            &c,
            false,
        );
        let s = w.solve(11., false, &c);
        w.accept(&s, c.mass);
        c.v[0] += s.force[0] / c.mass * DT;
        bus += s.amps * 11. * DT;
        heat += s.heat * DT;
        shaft += s.shaft * DT;
        drag += ROLL * c.mass * G * before * DT;
        // The work of a tick is counted at the speed it starts with.
        late += (c.v[0] - before).powi(2) / 2.;
    }
    let m = parts::motor("kraken-x60").unwrap();
    let lever = 0.0508 / 6.12;
    let rolling = 4. * (WHEEL + m.rotor_inertia.unwrap() / lever / lever);
    let moving = (c.mass + rolling) * (c.v[0] * c.v[0] / 2. - late);
    println!(
        "bus {bus:.0} J, heat {heat:.0}, tyres {shaft:.0}, motion {moving:.0}, drag {drag:.0}"
    );
    // Gears lose a tenth, and the free current of the motors a little more.
    assert!(bus > heat + shaft / ETA && bus < 1.04 * (heat + shaft / ETA));
    // What reaches the tyres speeds the robot up and rolls it: nothing slides here.
    close("work at the tyres", shaft, moving + drag, 0.01);
}
#[test]
fn the_battery_matches_its_data_sheet() {
    let spec = |charge| BatterySpec {
        charge,
        resistance: None,
        capacity: None,
    };
    // Ah until the voltage limit at a steady current: MK ES17-12 data sheet.
    let last = |charge, amps: f32, volts: f32| {
        let mut b = Battery::new(&spec(charge));
        loop {
            b.draw(amps);
            let (open, ohm) = b.line();
            // The data sheet measures at the terminals, without the robot's leads.
            if open - amps * (ohm - 0.003) < volts {
                break;
            }
        }
        (b.used / 3600.) as f32
    };
    for (amps, volts, ah) in [
        (0.9, 10.5, 18.),
        (1.71, 10.5, 17.1),
        (3.06, 10.2, 15.3),
        (18., 9.6, 9.6),
    ] {
        close(
            &format!("{amps} A"),
            last(Charge::Fresh, amps, volts),
            ah,
            0.1,
        );
    }
    // At 54 A the sheet says 6.3 Ah to 9.6 V. A robot's battery gave 6.4 Ah at 147 A on average and
    // then read 11.7 V without load, which is 1 V better than that allows. So it is a lower bound
    // here, and the test below holds the model to what those batteries gave.
    let most = last(Charge::Fresh, 54., 9.6);
    println!("54 A: {most:.2} Ah, data sheet 6.3");
    assert!((6.3..9.).contains(&most));
    // FRC team 2619 loaded 16 batteries with 50 A until 10.5 V: 1.3 to 12 minutes.
    let minutes = |charge| last(charge, 50., 10.5) * 60. / 50.;
    println!(
        "50 A: fresh {:.1} min, used {:.1}, tired {:.1}",
        minutes(Charge::Fresh),
        minutes(Charge::Used),
        minutes(Charge::Tired)
    );
    assert!((4.7..12.).contains(&minutes(Charge::Fresh)));
    assert!((1.3..4.8).contains(&minutes(Charge::Tired)));
    assert!(minutes(Charge::Used) < minutes(Charge::Fresh));
    assert!(minutes(Charge::Tired) < minutes(Charge::Used));
}
#[test]
fn a_match_long_load_leaves_the_voltage_a_real_robot_showed() {
    // Averages of three matches of one 2026 swerve robot: amp hours used before driving, seconds
    // and amps of driving before its last 30 s, the amps and volts in those 30 s, and the volts 0.5, 15 and 60 s after the end.
    // The battery read `start` before the match. A lower reading then is mostly the battery's own
    // level and not charge that is missing (docs/POWER.md), so it shifts all that follows.
    for (start, before, seconds, amps, last, volts, after) in [
        (12.88, 0., 96.8, 135., 139., 9.11, [11.96, 12.23, 12.34]),
        (12.81, 0.29, 110., 124., 117., 9.39, [11.83, 12.05, 12.14]),
        (12.72, 0.74, 110., 150., 135., 8.57, [11.73, 11.98, 12.09]),
    ] {
        let mut b = Battery::new(&block(true).battery);
        let shift = start - b.line().0;
        let mut read = |amps: f32, seconds: f32| {
            let ticks = (seconds / DT) as usize;
            let mut sum = 0.;
            for _ in 0..ticks {
                sum += b.bus(amps);
                b.draw(amps);
            }
            (sum / ticks as f32 + shift, b.bus(amps) + shift)
        };
        read(20., before * 180.);
        read(2.3, 8.);
        read(amps, seconds);
        close("last 30 s", read(last, 30.).0, volts, 0.04);
        for (wait, volts) in [0.5, 14.5, 45.].into_iter().zip(after) {
            close("after", read(2.3, wait).1, volts, 0.03);
        }
    }
}
#[test]
fn a_battery_at_rest_comes_back_to_the_charge_it_has_left() {
    // Two and a half minutes of a hard match, then the robot stands still. In three logs a battery
    // rests at a steady level within a minute; the rested line is 11.65 V empty to 12.9 V full.
    for charge in [Charge::Fresh, Charge::Used, Charge::Tired] {
        let mut b = Battery::new(&BatterySpec {
            charge,
            capacity: None,
            resistance: None,
        });
        let start = b.line().0;
        // The motors of a robot let go when the bus gets low, so a weak battery gives less.
        for _ in 0..150 * 100 {
            let (open, ohm) = b.line();
            b.draw(123f32.min(((open - 6.75) / ohm).max(0.)));
        }
        let used = b.used as f32 / 3600.;
        let mut volts = vec![];
        for _ in 0..120 * 100 {
            b.draw(3.);
            volts.push(b.bus(3.));
        }
        let full = if charge == Charge::Tired { 10.44 } else { 18. };
        let rested = start - 1.25 * used / full;
        println!(
            "{charge:?}: {used:.1} Ah, rested line {rested:.2}, after 1, 30, 120 s {:.2} {:.2} {:.2}",
            volts[99], volts[2999], volts[11999]
        );
        assert!(used > 4. && volts[2999] > rested - 0.75 && volts[11999] > rested - 0.35);
    }
}
#[test]
fn an_empty_battery_stays_empty() {
    for amps in [3., 60., 300.] {
        let mut b = Battery::new(&block(true).battery);
        let (mut energy, mut empty) = (0., false);
        for _ in 0..12 * 3600 * 100 {
            let volts = b.bus(amps);
            energy += volts * amps * DT / 1000.;
            b.draw(amps);
            empty |= b.used > 1.05 * 18. * 3600.;
            assert!(
                !empty || volts == 0.,
                "{amps} A: {volts} V from an empty battery"
            );
        }
        println!("{amps} A for twelve hours: {energy:.0} kJ");
        // 18 Ah at the 12.9 V of a full battery.
        assert!(energy < 836. && empty);
    }
}
#[test]
fn no_load_makes_the_battery_read_nonsense() {
    // Five hours each: steady, in bursts, growing, and with current pushed back in.
    let loads: [fn(usize) -> f32; 6] = [
        |_| 60.,
        |_| 300.,
        |_| 2000.,
        |t| if t % 700 < 400 { 400. } else { 0. },
        |t| t as f32 / 1000.,
        |t| if t % 90_000 < 60_000 { 250. } else { -200. },
    ];
    for charge in [Charge::Fresh, Charge::Used, Charge::Tired] {
        for (capacity, resistance) in [
            (None, None),
            (Some(1.), Some(0.1)),
            (Some(40.), Some(0.004)),
        ] {
            for load in loads {
                let mut b = Battery::new(&BatterySpec {
                    charge,
                    capacity,
                    resistance,
                });
                for t in 0..5 * 3600 * 100 {
                    let amps = load(t);
                    b.draw(amps);
                    let (open, ohm) = b.line();
                    let volts = b.bus(amps);
                    assert!((0. ..=16.).contains(&volts), "{volts} V after {t} ticks");
                    assert!(
                        (0. ..=16.).contains(&open) && ohm > 0. && ohm < 2.6,
                        "{open} {ohm}"
                    );
                }
            }
        }
    }
    // A robot on an empty battery does not divide by zero.
    let mut g = arena(|s| {
        let p = s.robots[0].power.as_mut().unwrap();
        p.battery.capacity = Some(1.);
        p.base_current = Some(40.);
    });
    let mut least = 13f32;
    for _ in 0..15000 {
        g.step(go(1., 0., 1.));
        let s = state(&g);
        assert!(
            (0. ..=16.).contains(&s.volts) && s.amps.is_finite(),
            "{s:?}"
        );
        least = least.min(s.volts);
    }
    println!("a 1 Ah battery: down to {least:.2} V");
    assert!(least < 6.);
}
#[test]
fn steering_takes_what_a_real_robot_logged() {
    // Same log: current of the four steering motors by the rate of the wheel turning fastest.
    let w = wheels(&block(true).drive);
    for (rate, amps) in [(3.9, 14.1), (8.4, 21.7), (16.4, 33.3)] {
        close("steering", STEERING * w.steering(rate * DT), amps, 0.12);
    }
}
#[test]
fn voltage_comes_back_after_a_load() {
    let mut b = Battery::new(&block(true).battery);
    let at_rest = b.line().0;
    for _ in 0..200 {
        b.draw(200.);
    }
    let (open, ohm) = b.line();
    let loaded = open - 200. * ohm;
    let mut after = vec![];
    for _ in 0..3000 {
        b.draw(0.);
        after.push(b.line().0);
    }
    println!(
        "rest {at_rest:.2} V, 200 A {loaded:.2} V, then {:.2} {:.2} {:.2}",
        after[0], after[200], after[2999]
    );
    // Series part at once, the rest over seconds, and never quite to where it started.
    assert!(after[0] - loaded > 200. * 0.012);
    assert!(after[200] > after[0] + 0.2 && after[2999] > after[200] + 0.1);
    assert!(after[2999] < at_rest);
}

#[test]
fn a_tank_drive_scrubs_to_turn() {
    // Turning in place at rate w the tyres slide sideways at w times their distance ahead of the
    // middle, and along at the difference between wheel and carpet. The carpet pushes against
    // that slide, and the turn settles where both parts of the push cancel about the middle:
    // x (w x) = y (v - w y), so w = v y / (x² + y²).
    let mut g = arena(|s| {
        s.robots[0].profile.drive = Drive::Differential;
        s.robots[0].profile.yaw_rate = 9.;
    });
    run(&mut g, 200, go(0., 0., 1.));
    let before = g.snapshot().robots[0].pose.heading;
    run(&mut g, 10, go(0., 0., 1.));
    let a = g.snapshot().robots[0].pose.heading - before;
    let rate = a.sin().atan2(a.cos()) / (10. * DT);
    let (x, y) = (0.33f32 / 2., 0.33f32);
    // Rolling drag of the tyres is a small part of this.
    close("turn rate", rate, 9. * y * y / (x * x + y * y), 0.03);
    // The same command turns a swerve drive as fast as it is asked, for far less current.
    let mut s = arena(|s| s.robots[0].profile.yaw_rate = 9.);
    run(&mut s, 200, go(0., 0., 1.));
    println!(
        "tank {:.0} A, swerve {:.0} A",
        state(&g).amps,
        state(&s).amps
    );
    assert!(state(&g).amps > 3. * state(&s).amps);
}
#[test]
fn a_tall_robot_tips_and_a_low_one_does_not() {
    // It tips once acceleration times height passes gravity times half its length.
    let up = |height: f32, accel: f32| {
        let mut g = arena(|s| {
            let r = &mut s.robots[0];
            r.profile.grip = 2.;
            r.profile.size[2] = 1.;
            r.profile.outlet[2] = 0.75;
            r.profile.com = Some([0., 0., height - 0.5]);
            let d = &mut r.power.as_mut().unwrap().drive;
            d.max_accel = Some(accel);
            d.stator_limit = None;
        });
        run(&mut g, 60, go(1., 0., 0.));
        let q = g.snapshot().robots[0].pose.rotation;
        1. - 2. * (q[0] * q[0] + q[1] * q[1])
    };
    let limit = G * 0.4 / 0.6;
    assert!(up(0.6, 0.9 * limit) > 0.999, "{}", up(0.6, 0.9 * limit));
    assert!(up(0.6, 1.15 * limit) < 0.99, "{}", up(0.6, 1.15 * limit));
}
#[test]
fn a_guarded_robot_sets_off_while_it_turns() {
    // Bots drive with an acceleration limit that keeps them from tipping. It held back the speed
    // they asked for but not the turn, so the wheels turned the robot on the spot first.
    let after = |spin: f32, swerve: bool| {
        let d = block(true).drive;
        let mut p = range().robots[0].profile.clone();
        (p.size, p.speed) = ([0.8, 0.8, 0.5], 15.);
        p.drive = if swerve {
            Drive::Swerve
        } else {
            Drive::Differential
        };
        let mut w = Wheels::new(&p, &d, parts::motor(&d.motor).unwrap());
        let mut c = still(1.1);
        for _ in 0..40 {
            let want = Command { v: [4.5, 0.], spin };
            w.aim(want, &c, true);
            let s = w.solve(11., false, &c);
            w.accept(&s, c.mass);
            c.v = [0, 1].map(|k| c.v[k] + s.force[k] / c.mass * DT);
            c.spin += s.torque / c.inertia * DT;
        }
        (c.v[0].hypot(c.v[1]), c.spin)
    };
    let (straight, turning) = (after(0., true), after(7., true));
    println!("after 0.4 s: straight {straight:?}, turning {turning:?}");
    assert!(turning.0 > 0.75 * straight.0 && turning.1 > 3.);
    // A tank's wheels need not turn first, so its limit must not hold back the turn as well. The
    // scrubbing of the turn takes grip, and it still has to get going.
    let (straight, tank) = (after(0., false), after(7., false));
    println!("tank: straight {straight:?}, turning {tank:?}");
    assert!(tank.0 > 0.3 * straight.0 && tank.1 > 3.);
}
#[test]
fn a_ramped_tank_drives_off_while_it_turns() {
    // A driver's robot: full stick ahead for two seconds, with and without half a turn.
    let far = |turn: f32| {
        let mut g = arena(|s| {
            let r = &mut s.robots[0];
            r.profile.drive = Drive::Differential;
            r.profile.yaw_rate = 9.;
            r.power.as_mut().unwrap().drive.max_accel = Some(8.);
        });
        let mut far = 0.;
        for _ in 0..200 {
            g.step(go(1., 0., turn));
            far += speed(&g) * DT;
        }
        far
    };
    let (straight, half) = (far(0.), far(0.5));
    println!("2 s with a ramp: straight {straight:.2} m, half turn {half:.2} m");
    // 0.56 of 8.25 m when the ramp started again from the measured speed every tick.
    assert!(half > 0.4 * straight);
}
#[test]
fn a_ramp_is_still_a_ramp() {
    // Straight ahead a limit of 3 m/s² gives 3 m/s², and 1.5 m/s after half a second.
    for drive in [Drive::Differential, Drive::Swerve] {
        let mut g = arena(|s| {
            s.robots[0].profile.drive = drive;
            s.robots[0].power.as_mut().unwrap().drive.max_accel = Some(3.);
        });
        run(&mut g, 50, go(1., 0., 0.));
        close("ramp", speed(&g), 1.5, 0.05);
    }
}
#[test]
fn bots_with_a_tall_tank_drive_do_not_tip_in_turns() {
    // Six robots 0.9 m tall with the balance point at 0.4 m, in arena. A turn at speed pulls them
    // sideways by speed times turn rate, and the guard used to watch only the speeding up.
    let mut down = vec![];
    for seed in 1..=3 {
        let mut s: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
        for r in &mut s.robots {
            let p = &mut r.profile;
            (p.mass, p.grip, p.drive) = (58., 1.1, Drive::Differential);
            p.size[2] = 0.9;
            p.com = Some([0., 0., -0.05]);
            p.outlet[2] = 0.6;
            let mut power = Power::typical(r, None);
            power.drive.supply_limit = Some(40.);
            r.power = Some(power);
        }
        let mut g = Game::new(s, seed, None).unwrap();
        while !g.done() {
            g.step(Input::default());
        }
        for r in &g.snapshot().robots {
            let q = r.pose.rotation;
            if 1. - 2. * (q[0] * q[0] + q[1] * q[1]) < 0.4 {
                down.push(seed);
            }
        }
    }
    println!("tipped over, by seed: {down:?}");
    assert!(down.is_empty());
}
#[test]
fn a_weak_battery_browns_out_and_recovers() {
    let weak = |s: &mut Season| {
        let p = s.robots[0].power.as_mut().unwrap();
        p.battery.resistance = Some(0.03);
        p.drive.stator_limit = None;
        p.drive.supply_limit = None;
    };
    let mut g = arena(weak);
    let (mut off, mut back, mut low, mut gone) = (None, None, None, 0);
    for t in 0..200 {
        let before = state(&g);
        g.step(go(1., 0., 0.));
        let s = state(&g);
        if s.volts < BROWNOUT {
            low = low.or(Some(t));
        }
        if s.brownout && off.is_none() {
            // The motors run on for a moment after the bus falls below the cutoff.
            assert_eq!(low, Some(t - 7), "80 ms in the middle of 43 real ones");
            off = Some(t);
        }
        // While it is out the motors take nothing, and it stays out until 7.5 V. The bus is back
        // there at once without its load, and the enable signal takes its time to come back.
        if before.brownout {
            assert!(s.amps <= 3.01, "{s:?}");
            assert!(s.brownout || s.volts > 7.5);
            gone += 1;
            if !s.brownout {
                back = back.or(Some(t));
                assert_eq!(gone, 8, "ticks out, 80 ms in the middle of 43 real ones");
                gone = 0;
            }
        }
    }
    println!("out at {off:?}, back at {back:?}, {:?}", state(&g));
    assert!(off.is_some() && back > off);
    // Cutting out and back many times in one launch is one brownout to the driver.
    assert_eq!(state(&g).brownouts, 1);
    // The same robot with sensible limits never does.
    let mut g = arena(|s| s.robots[0].power.as_mut().unwrap().battery.resistance = Some(0.012));
    run(&mut g, 300, go(1., 0., 0.));
    assert_eq!(state(&g).brownouts, 0);
}
#[test]
fn braking_does_not_push_the_bus_up() {
    // In three logs the voltage under braking stayed below 12.9 V.
    let mut g = arena(|_| {});
    let mut most = 0f32;
    for stick in [1., -1., 0., 1., 0.] {
        for _ in 0..90 {
            g.step(go(stick, 0., 0.));
            let s = state(&g);
            assert!(s.amps >= 0., "{s:?}");
            most = most.max(s.volts);
        }
    }
    println!("highest bus {most:.2} V");
    assert!(most <= 12.9);
}
#[test]
fn a_tired_battery_makes_a_slower_robot() {
    let time = |charge| {
        let mut g = arena(|s| s.robots[0].power.as_mut().unwrap().battery.charge = charge);
        let mut n = 0;
        while speed(&g) < 4. {
            g.step(go(1., 0., 0.));
            n += 1;
            assert!(n < 1000);
        }
        (n, state(&g).lowest)
    };
    let (fresh, used, tired) = (time(Charge::Fresh), time(Charge::Used), time(Charge::Tired));
    println!("ticks to 4 m/s and lowest voltage: fresh {fresh:?} used {used:?} tired {tired:?}");
    // A used battery has given 5.4 Ah and a tired one starts charged, so at the start of a match
    // either can be the weaker one. Over a match the tired one is (the_battery_matches_its_data_sheet).
    assert!(fresh.0 < used.0 && fresh.0 < tired.0);
    assert!(fresh.1 > used.1 && fresh.1 > tired.1);
}
#[test]
fn coast_rolls_and_brake_stops() {
    let after = |neutral| {
        let mut g = arena(|s| s.robots[0].power.as_mut().unwrap().drive.neutral = Some(neutral));
        run(&mut g, 200, go(1., 0., 0.));
        // Grip alone needs 5 m/s / 1.1 g = 0.46 s.
        run(&mut g, 70, Input::default());
        speed(&g)
    };
    let (brake, coast) = (after(Neutral::Brake), after(Neutral::Coast));
    println!("0.7 s after letting go: brake {brake:.2} m/s, coast {coast:.2} m/s");
    assert!(brake < 0.1 && coast > 4.);
}
/// A robot that stands still and shoots, on a 10 m field with the goal in reach.
fn shooter(edit: impl FnOnce(&mut Season)) -> Game {
    arena(|s| {
        s.targets[0].center = [6., 10., 1.];
        s.robots[0].preload = 8;
        s.robots[0].profile.capacity = 8;
        s.robots[0].profile.fire_ticks = 12;
        s.robots[0].power = Some(Power::typical(&s.robots[0], None));
        edit(s);
    })
}
#[test]
fn the_shooter_spins_up_dips_and_recovers() {
    let mut g = shooter(|_| {});
    let fire = Input {
        fire: true,
        ..Default::default()
    };
    let (mut first, mut dips) = (None, vec![]);
    for t in 0..400 {
        let had = g.ledger.iter().filter(|e| e.kind == "Release").count();
        g.step(fire);
        let s = state(&g);
        if g.ledger.iter().filter(|e| e.kind == "Release").count() > had {
            first = first.or(Some(t));
            dips.push(s.shooter);
        }
    }
    println!("first shot after {first:?} ticks, speed just after each shot {dips:?}");
    assert_eq!(dips.len(), 8);
    assert!(first.unwrap() > 10);
    let r = g.run_report(0).unwrap();
    let (power, scored) = (r.power.unwrap(), r.counts[0].scored);
    println!("shooter {:.0} J, scored {scored}", power.energy[1]);
    assert!(scored >= 6);
    // The work the wheel does on a ball is 1.4 m v² (0.7 m v at twice the exit speed).
    let m = g.season.piece.mass;
    let launch = 6.; // at least this fast at 3 m
    assert!(power.energy[1] > 8. * 1.4 * m * launch * launch);
}
#[test]
fn two_lanes_share_the_wheel_in_one_tick() {
    let mut g = shooter(|s| {
        let r = &mut s.robots[0];
        r.auto_aim = Some(false);
        r.profile.fire_ticks = 1;
        r.profile.lanes = Some(2);
        r.profile.outlet = [0.5, 0., 0.7];
    });
    for _ in 0..300 {
        g.step(Input {
            fire: true,
            ..Default::default()
        });
        let ids: Vec<_> = g
            .ledger
            .iter()
            .filter(|e| e.kind == "Release")
            .map(|e| e.piece.unwrap())
            .collect();
        if !ids.is_empty() {
            assert_eq!(ids.len(), 2);
            let before = g.snapshot().pieces;
            g.step(Input::default());
            let after = g.snapshot().pieces;
            let dx = |id: usize| after[id].unwrap()[0] - before[id].unwrap()[0];
            assert!(dx(ids[0]) > dx(ids[1]) && dx(ids[1]) > 0.);
            return;
        }
    }
    panic!("no release");
}

#[test]
fn low_voltage_slows_mechanisms() {
    let ready = |edit: fn(&mut Power)| {
        let mut g = shooter(|s| edit(s.robots[0].power.as_mut().unwrap()));
        let mut n = 0;
        while !g.ledger.iter().any(|e| e.kind == "Release") {
            g.step(Input {
                fire: true,
                ..Default::default()
            });
            n += 1;
            assert!(n < 2000);
        }
        n
    };
    let fresh = ready(|_| {});
    let tired = ready(|p| {
        p.battery.charge = Charge::Tired;
        p.battery.resistance = Some(0.06);
    });
    println!("first shot: fresh {fresh} ticks, very weak {tired}");
    assert!(tired > fresh);
}
#[test]
fn the_same_run_twice_is_the_same_and_off_is_the_old_robot() {
    let go = |edit: &dyn Fn(&mut Season)| {
        let mut g = arena(edit);
        for t in 0..600u32 {
            let a = t as f32 / 40.;
            g.step(go(a.cos(), a.sin(), (a * 0.7).sin()));
        }
        let s = g.snapshot();
        (
            serde_json::to_string(&s.robots[0].pose).unwrap(),
            s.robots[0].power.is_some(),
        )
    };
    let on = go(&|_| {});
    assert_eq!(on, go(&|_| {}));
    assert!(on.1);
    let none = go(&|s| s.robots[0].power = None);
    let off = go(&|s| s.robots[0].power.as_mut().unwrap().off = true);
    assert_eq!(none, off);
    assert!(!off.1 && off.0 != on.0);
}
#[test]
fn typical_motors_fit_every_bundled_robot_and_errors_say_what_to_change() {
    for file in std::fs::read_dir("seasons").unwrap() {
        let mut s: Season =
            serde_json::from_slice(&std::fs::read(file.unwrap().path()).unwrap()).unwrap();
        for r in &mut s.robots {
            let p = Power::typical(r, None);
            assert!(p.guessed.contains(&"drive".to_string()));
            assert!((p.free_speed() * REACHED - r.profile.speed).abs() < 1e-3);
            r.power = Some(p);
        }
        s.validate().unwrap();
    }
    let mut s = range();
    let bad = |s: &mut Season, edit: fn(&mut Power)| {
        let mut p = block(true);
        edit(&mut p);
        s.robots[0].power = Some(p);
        s.validate().unwrap_err().to_string()
    };
    let e = bad(&mut s, |p| p.drive.motor = "kraken".into());
    assert!(
        e.starts_with("E_POWER /robots/0/power drive.motor \"kraken\"") && e.contains("kraken-x60"),
        "{e}"
    );
    let e = bad(&mut s, |p| p.drive.count = 6);
    assert!(e.contains("multiple of 4"), "{e}");
    let e = bad(&mut s, |p| p.battery.capacity = Some(400.));
    assert!(e.contains("battery.capacity must be 1 to 40 Ah"), "{e}");
}

#[test]
fn a_long_push_drops_to_the_lower_supply_limit() {
    let mut d = block(true).drive;
    // Pushing something that moves at 2 m/s, where the battery current is what limits.
    d.sustained_limit = Some(40.);
    d.stator_limit = None;
    let mut w = wheels(&d);
    let mut c = still(3.);
    c.v[0] = 2.;
    let mut amps = vec![];
    for _ in 0..200 {
        w.aim(
            Command {
                v: [30., 0.],
                spin: 0.,
            },
            &c,
            false,
        );
        let s = w.solve(12., false, &c);
        w.accept(&s, c.mass);
        amps.push(s.supply);
    }
    println!("{:.1} {:.1} {:.1}", amps[50], amps[90], amps[199]);
    close("first second", amps[90], 70., 0.01);
    close("after it", amps[199], 40., 0.01);
}

/// Six robots on typical motors through a whole match.
fn match_of_six(mut s: Season, seed: u32) -> Game {
    for r in &mut s.robots {
        r.power = Some(Power::typical(r, None));
    }
    let mut g = Game::new(s, seed, None).unwrap();
    let place =
        |g: &Game| -> Vec<[f32; 3]> { g.snapshot().robots.iter().map(|r| r.pose.pos).collect() };
    let (mut old, mut moved) = (place(&g), vec![0f32; g.season.robots.len()]);
    let mut stood = vec![0; moved.len()];
    while !g.done() {
        g.step(Input::default());
        if g.tick.is_multiple_of(100) {
            for (i, p) in place(&g).into_iter().enumerate() {
                let d = (p[0] - old[i][0]).hypot(p[1] - old[i][1]);
                moved[i] += d;
                stood[i] = if d < 0.03 { stood[i] + 1 } else { 0 };
                assert!(stood[i] < 30, "robot {i} stood for 30 s at tick {}", g.tick);
                old[i] = p;
            }
        }
    }
    assert!(g.conserved());
    for (i, r) in g.snapshot().robots.iter().enumerate() {
        let q = r.pose.rotation;
        assert!(
            1. - 2. * (q[0] * q[0] + q[1] * q[1]) > 0.98,
            "robot {i} tipped"
        );
        let p = g.run_report(i).unwrap().power.unwrap();
        println!(
            "{} {:.0} m, {:.2} Ah, lowest {:.2} V, {} brownouts",
            g.season.robots[i].id, moved[i], p.charge, p.lowest, p.brownouts
        );
        assert!(moved[i] > 20. && p.charge > 0.3 && p.charge < 4.);
    }
    g
}
#[test]
fn bots_play_whole_matches_on_batteries_in_two_seasons() {
    let arena: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    let g = match_of_six(arena.clone(), 1);
    assert!(g.snapshot().score.iter().all(|n| *n > 100));
    let again = match_of_six(arena, 1);
    assert_eq!(
        serde_json::to_string(&g.ledger).unwrap(),
        serde_json::to_string(&again.ledger).unwrap()
    );
    // The two piece season with three of its robots a side.
    let mut s: Season = serde_json::from_str(include_str!("../seasons/sorting.json")).unwrap();
    let r = s.robots[0].clone();
    s.robots = (0..6)
        .map(|k| {
            let mut r = r.clone();
            let far = k / 3;
            r.id = format!("{}{}", ["B", "R"][far], k % 3 + 1);
            r.side = far;
            r.start = [
                1. + far as f32 * (s.field[0] - 2.),
                0.9 + (k % 3) as f32 * (s.field[1] - 1.8) / 2.,
                far as f32 * std::f32::consts::PI,
            ];
            r
        })
        .collect();
    // Goals for the other side too, and more pieces, so that everyone has something to do.
    let far: Vec<_> = (s.targets.iter().cloned())
        .map(|mut t| {
            (t.id, t.side) = (t.id + "-far", 1);
            t.center[0] = s.field[0] - t.center[0];
            t
        })
        .collect();
    s.targets.extend(far);
    let more: Vec<_> = (s.piece.spawns.iter())
        .flat_map(|p| (1..4).map(move |k| [p[0], (p[1] + 0.8 * k as f32) % 4.2 + 0.4, p[2]]))
        .collect();
    s.piece.spawns.extend(more);
    s.phases[0].ticks = 9000;
    match_of_six(s, 1);
}

#[test]
fn the_driver_view_comes_from_season_and_robot() {
    // The arena opens goals in turns; the two alliances see opposite states.
    let mut s: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    s.phases[2].label = Some("Shift 1".into());
    let mut g = Game::new(s.clone(), 1, Some(0)).unwrap();
    let v = g.driver_view(0).unwrap();
    // No label: the id, made readable.
    assert_eq!(v.phase, "Auto");
    let goal = v.goal.unwrap();
    assert!(goal.open);
    // Who loses the first shift depends on entries still being counted.
    assert_eq!((goal.changes_in, goal.unsure), (Some(4000), true));
    run(&mut g, 4000, Input::default());
    let [a, b] = [0, 5].map(|i| g.driver_view(i).unwrap());
    assert_eq!((a.phase.as_str(), a.remaining), ("Shift 1", Some(2000)));
    // B3 (2) and R3 (5) have no shooter: no goal and no aim entry for them.
    assert!(b.goal.is_none() && b.aim.is_none() && a.aim.is_some());
    let [a, b] = [0, 3].map(|i| g.driver_view(i).unwrap().goal.unwrap());
    assert_ne!(a.open, b.open);
    assert_eq!((a.changes_in, a.unsure), (Some(2000), false));
    // A label has rules, and the message says them.
    s.phases[0].label = Some(" x".into());
    let e = s.validate().unwrap_err().to_string();
    assert!(e.starts_with("E_LABEL /phases/0/label"), "{e}");
    assert_eq!(
        frc_sim::validation::missing_names(&s).len(),
        s.phases.len() - 2
    );
    // A season with places instead of goals: slots counts pieces, has no goal or aim.
    let s: Season = serde_json::from_str(include_str!("../seasons/slots.json")).unwrap();
    let mut g = Game::new(s, 1, None).unwrap();
    assert!(g.driver_view(0).unwrap().aim.is_none());
    while !g.done() {
        g.step(Input::default());
    }
    let v = g.driver_view(0).unwrap();
    let r = g.run_report(0).unwrap();
    println!("{v:?}\n{r:?}");
    assert_eq!(v.counts[0].scored, 1);
    assert!(r.power.is_none());
}

#[test]
fn reading_the_cad_again_keeps_what_was_set_in_software() {
    let r = &range().robots[0];
    let found = |ratio: f32| -> Power {
        serde_json::from_value(frc_sim::power::from_drive("neo-vortex", 4, ratio, 0.1)).unwrap()
    };
    let mut p = found(6.).complete(r, None);
    assert!(p.guessed.contains(&"limits".to_string()) && !p.guessed.contains(&"drive".into()));
    p.drive.supply_limit = Some(55.);
    p.drive.neutral = Some(Neutral::Coast);
    p.guessed.retain(|g| g != "limits");
    let again = found(7.).complete(r, Some(&p));
    assert_eq!(
        (again.drive.ratio, again.drive.supply_limit),
        (7., Some(55.))
    );
    assert_eq!(again.drive.neutral, Some(Neutral::Coast));
    assert!(!again.guessed.contains(&"limits".to_string()));
}
