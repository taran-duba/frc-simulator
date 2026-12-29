use super::*;
use crate::bench::materials::pieces;

/// An empty carpet and a piece like the 2026 fuel ball.
fn season() -> Season {
    let mut s: Season = serde_json::from_str(include_str!("../../../seasons/range.json")).unwrap();
    s.soft_pieces = Some(true);
    s.blocks.clear();
    s.piece = piece(&s, "2026-fuel");
    s
}
/// A preset as a season would write it.
fn piece(s: &Season, id: &str) -> Piece {
    let q = &pieces().iter().find(|p| p.id == id).unwrap().piece;
    let mut p = s.piece.clone();
    p.id = id.into();
    (p.radius, p.mass, p.friction) = (q.radius, q.mass, q.friction);
    (p.shape, p.tube) = (q.shape.clone(), q.tube.clone());
    p.soft = Some(q.soft.clone());
    p
}
/// How far below its middle a piece reaches, standing on its base.
fn half(p: &Piece) -> f32 {
    match (&p.shape, &p.tube) {
        (Some(PieceShape::Box { size }), _) => size[2] / 2.,
        (Some(PieceShape::Frustum { height, .. }), _) => height / 2.,
        (_, Some(t)) => t.length / 2.,
        _ => p.radius,
    }
}
/// A robot facing the low x wall, its front `gap` from it, driving at it.
fn charge(w: &mut Physics, r: &Robot, gap: f32, speed: f32) -> RigidBodyHandle {
    let id = w.robot(r);
    let z = w.bodies[id].translation().z;
    w.bodies[id].set_translation(vector![gap + r.profile.size[0] / 2., 4., z], true);
    w.bodies[id].set_linvel(vector![-speed, 0., 0.], true);
    id
}
fn soft(w: &Physics) -> &[Soft] {
    &w.soften.as_ref().unwrap().soft
}
/// Settings Rapier has for a piece, which have to come back when it is rigid again.
fn settings(w: &Physics, id: RigidBodyHandle) -> (f32, f32, f32, InteractionGroups) {
    let b = &w.bodies[id];
    let own = &w.colliders[b.colliders()[0]];
    (
        b.gravity_scale(),
        b.linear_damping(),
        b.angular_damping(),
        own.solver_groups(),
    )
}

#[test]
fn a_press_squashes_a_piece_as_far_as_the_closed_form_says() {
    let s = season();
    for load in [70f32, 150., 300., 600.] {
        let mut w = Physics::field(&s);
        let mut plate = s.piece.clone();
        plate.id = "plate".into();
        plate.soft = None;
        plate.mass = load / 9.81;
        plate.bounce = 0.;
        plate.shape = Some(PieceShape::Box {
            size: [0.5, 0.5, 0.1],
        });
        w.ball(&s.piece, [4., 4., 0.075], [0.; 3]);
        let top = w.ball(&plate, [4., 4., 0.2], [0.; 3]);
        w.bodies[top].set_enabled_translations(false, false, true, true);
        w.bodies[top].lock_rotations(true, true);
        w.bodies[top].set_linear_damping(5.);
        for _ in 0..800 {
            w.step();
        }
        let squash = 1. - f64::from(w.bodies[top].translation().z - 0.05) / 0.15;
        // Hertz, through the declared 70 N at 10 %.
        let force = 70. * (squash / 0.1).powf(1.5);
        let share = force / f64::from(load);
        println!("{load} N squashes it {squash:.3}, where the curve says {force:.0} N");
        assert!((0.75..1.25).contains(&share), "{load} N: {share}");
        assert!(w.bodies[top].linvel().norm() < 0.01, "it comes to rest");
        // The ball holds the plate up, and nothing else does.
        let held = pinch(&soft(&w)[0].pushes).0;
        assert!((held / f64::from(load) - 1.).abs() < 0.03, "{held}");
        // The shape sent to the screen is squashed as much, straight up.
        let m = w.deformed().next().unwrap().1;
        // One matrix is the average over the piece, so it shows less than the flattened ends do.
        let flat = 1. - f64::from(m[6].hypot(m[7]).hypot(m[8]));
        assert!(flat < squash && flat > 0.5 * squash, "{flat} {squash}");
    }
}
#[test]
fn momentum_is_kept_between_two_robots_and_the_piece_they_crush() {
    let s = season();
    let mut w = Physics::field(&s);
    // High above the carpet, so that they are all there is.
    let ball = w.ball(&s.piece, [5., 4., 3.], [0.; 3]);
    let half = s.robots[0].profile.size[0] / 2.;
    let mut other = s.robots[0].clone();
    other.profile.mass = 30.;
    let robots = [(&s.robots[0], -1f32, 2f32), (&other, 1., -1.)].map(|(r, side, speed)| {
        let id = w.robot(r);
        w.bodies[id].set_translation(vector![5. + side * (half + 0.12), 4., 3.], true);
        w.bodies[id].set_linvel(vector![speed, 0., 0.], true);
        id
    });
    let all = [ball, robots[0], robots[1]];
    let tally = |w: &Physics| {
        let bodies = all.map(|id| &w.bodies[id]);
        let total: f64 = bodies.iter().map(|b| f64::from(b.mass())).sum();
        let centre = (bodies.iter())
            .map(|b| middle(b) * f64::from(b.mass()))
            .sum::<V3>()
            / total;
        let shared = (bodies.iter())
            .map(|b| v(b.linvel()) * f64::from(b.mass()))
            .sum::<V3>()
            / total;
        let mut turn = V3::zeros();
        let mut energy = 0.;
        for b in bodies {
            let mass = f64::from(b.mass());
            // Apart from the motion they share, the fall included.
            let linear = v(b.linvel()) - shared;
            energy += linear.norm_squared() * mass / 2.;
            let spin = v(b.angvel());
            let inertia = lightness(b).try_inverse().unwrap();
            turn += (middle(b) - centre).cross(&(linear * mass)) + inertia * spin;
            energy += spin.dot(&(inertia * spin)) / 2.;
        }
        (shared, turn, energy)
    };
    let start = tally(&w);
    let (mut most, mut was_soft) = (0f64, 0);
    for t in 0..40 {
        w.step();
        let now = tally(&w);
        let fall = GRAVITY * H * f64::from(t + 1);
        assert!((now.0 - start.0 - fall).norm() < 1e-4, "{t}: {now:?}");
        assert!(now.2 < start.2 * 1.001, "{t}: {} J of {}", now.2, start.2);
        assert!((now.1 - start.1).norm() < 0.5, "{t}: {now:?}");
        if let Some(s) = soft(&w).first() {
            most = most.max(s.body.squash());
            was_soft += 1;
        }
    }
    assert!(was_soft > 3 && most > 0.3, "{was_soft} steps, {most}");
    // Both felt it: they meet head on at 3 m/s and part again.
    let [a, b] = robots.map(|id| w.bodies[id].linvel().x);
    assert!(b - a > 0.3, "{a} {b}");
    assert!(soft(&w).is_empty(), "relaxed");
}
#[test]
fn a_piece_crushed_against_the_wall_never_leaves_the_field_or_gives_energy() {
    let s = season();
    for speed in [0.5f32, 1., 2., 3., 4., 5.] {
        let mut w = Physics::field(&s);
        let ball = w.ball(&s.piece, [0.076, 4., 0.075], [0.; 3]);
        let before = settings(&w, ball);
        let id = charge(&mut w, &s.robots[0], 0.25, speed);
        let half = s.robots[0].profile.size[0] / 2.;
        let (mut most, mut nearest, mut rebound) = (0f64, 1f32, 0f32);
        for t in 0..150 {
            w.step();
            let at = *w.bodies[ball].translation();
            assert!(at.x > 0.01 && at.z > 0.01, "{speed} m/s, step {t}: {at}");
            if let Some(s) = soft(&w).first() {
                most = most.max(s.body.squash());
                assert_eq!(w.bodies[ball].gravity_scale(), 0.);
            }
            nearest = nearest.min(w.bodies[id].translation().x - half);
            rebound = rebound.max(w.bodies[id].linvel().x);
        }
        println!("{speed} m/s: squash {most:.2}, gap {nearest:.3} m, back at {rebound:.2} m/s");
        assert!(rebound < speed, "{speed}: {rebound}");
        assert!(
            nearest > 0.045,
            "the robot stops short of the wall: {nearest}"
        );
        assert!(most > 0.15 && most < 0.75, "{speed}: {most}");
        assert!(soft(&w).is_empty(), "{speed}: relaxed");
        assert_eq!(settings(&w, ball), before);
    }
}
#[test]
fn a_bounce_and_a_resting_heap_stay_rigid() {
    let s = season();
    let mut w = Physics::field(&s);
    w.ball(&s.piece, [4., 4., 3.], [0.; 3]);
    w.ball(&s.piece, [2., 4., 1.], [-12., 0., 0.]);
    // Three in a row and one on top.
    for x in [0., 0.151, 0.302] {
        w.ball(&s.piece, [6. + x, 2., 0.076], [0.; 3]);
    }
    w.ball(&s.piece, [6.0755, 2., 0.21], [0.; 3]);
    for t in 0..300 {
        w.step();
        assert!(soft(&w).is_empty(), "step {t}");
    }
}
#[test]
fn a_dropped_piece_comes_to_rest_where_the_rigid_one_does() {
    let mut s = season();
    for id in ["2026-fuel", "2019-cargo", "2023-cube", "2024-note"] {
        s.piece = piece(&s, id);
        let run = |on: bool, forced: bool| {
            let mut s = s.clone();
            s.soft_pieces = Some(on);
            let mut w = Physics::field(&s);
            let b = w.ball(&s.piece, [4., 4., half(&s.piece) + 0.3], [0.; 3]);
            for t in 0..400 {
                // Kept soft for the whole fall and the bounces.
                if forced && t < 200 {
                    let mut soft = w.soften.take().unwrap();
                    soft.soft.iter_mut().for_each(|s| s.calm = 0);
                    if soft.soft.is_empty() {
                        soft.soften(&mut w, b, 0);
                    }
                    w.soften = Some(soft);
                }
                w.step();
            }
            assert_eq!(w.deformed().count(), 0);
            (*w.bodies[b].translation(), w.bodies[b].linvel().norm())
        };
        let rigid = run(false, false).0;
        // Nothing squeezes it, so it never turns soft.
        assert_eq!(run(true, false).0, rigid);
        let (soft, speed) = run(true, true);
        println!("{id}: rigid {rigid:.4?} soft {soft:.4?}");
        assert!((rigid.z - soft.z).abs() < 0.001, "{id}: {rigid} {soft}");
        let aside = (rigid - soft).norm();
        if s.piece.shape.is_some() || s.piece.tube.is_some() {
            assert!(aside < 0.03, "{id}: {rigid} {soft}");
            assert!(speed < 0.02, "{id}: {speed}");
        } else {
            // The mesh of a ball is not quite round, so a bounce sends it slowly rolling.
            assert!(aside < 0.8 && speed < 0.3, "{id}: {rigid} {soft} {speed}");
        }
    }
}
#[test]
fn every_shape_can_be_crushed_and_let_go() {
    let mut s = season();
    for id in [
        "2024-note",
        "2023-cube",
        "2023-cone",
        "2022-cargo",
        "2025-algae",
    ] {
        s.piece = piece(&s, id);
        let mut w = Physics::field(&s);
        let wide = s.piece.radius.max(0.1);
        let b = w.ball(&s.piece, [wide + 0.03, 4., half(&s.piece) + 0.001], [0.; 3]);
        let r = charge(&mut w, &s.robots[0], 2. * wide + 0.1, 2.5);
        let (mut most, mut steps, mut fastest) = (0f64, 0, 0f32);
        for t in 0..200 {
            w.step();
            let at = *w.bodies[b].translation();
            assert!(
                at.iter().all(|v| v.is_finite()) && at.x > 0. && at.z > 0.,
                "{id} {t}: {at}"
            );
            if let Some(s) = soft(&w).first() {
                most = most.max(s.body.squash());
                steps += 1;
            }
            fastest = fastest.max(w.bodies[b].linvel().norm());
        }
        println!("{id}: squash {most:.2} for {steps} steps, piece up to {fastest:.1} m/s");
        assert!(most > 0.1 && most < 0.8, "{id}: {most}");
        assert!(
            w.bodies[r].linvel().norm() < 2.5 && fastest < 12.,
            "{id}: {fastest}"
        );
    }
}
#[test]
fn a_hard_piece_stays_rigid() {
    let mut s = season();
    s.piece = piece(&s, "2025-coral");
    assert!(body(&s.piece).unwrap_err().contains("stays rigid"));
    let w = Physics::field(&s);
    assert!(w.soften.is_none());
}
#[test]
fn soft_pieces_squash_each_other() {
    let s = season();
    let mut w = Physics::field(&s);
    let balls = [0.076, 0.228, 0.38].map(|x| w.ball(&s.piece, [x, 4., 0.075], [0.; 3]));
    let id = charge(&mut w, &s.robots[0], 0.5, 2.);
    let mut most = 0;
    for t in 0..150 {
        w.step();
        most = most.max(soft(&w).len());
        let at = balls.map(|b| *w.bodies[b].translation());
        for (i, a) in at.iter().enumerate() {
            assert!(a.x > 0. && a.z > 0.01, "step {t}: ball {i} at {a}");
            for b in &at[i + 1..] {
                assert!((a - b).norm() > 0.05, "step {t}: {a} is inside {b}");
            }
        }
    }
    assert!(most >= 2, "{most}");
    assert!(w.bodies[id].linvel().x > 0., "thrown back");
    assert!(soft(&w).is_empty());
}
#[test]
fn pieces_under_a_robot_carry_it() {
    let s = season();
    let mut w = Physics::field(&s);
    let balls = [
        [-0.25f32, -0.25f32],
        [0.25, -0.25],
        [-0.25, 0.25],
        [0.25, 0.25],
    ]
    .map(|[x, y]| w.ball(&s.piece, [5. + x, 4. + y, 0.076], [0.; 3]));
    let id = w.robot(&s.robots[0]);
    let half = s.robots[0].profile.size[2] / 2.;
    w.bodies[id].set_translation(vector![5., 4., 0.16 + half], true);
    let (mut mean, mut low) = (0., 1f32);
    for t in 0..100 {
        w.step();
        let under = w.bodies[id].translation().z - half;
        low = low.min(under);
        if t >= 60 {
            mean += f64::from(under) / 40.;
        }
        for b in balls {
            let at = w.bodies[b].translation();
            assert!(at.z > 0.03, "step {t}: {at}");
        }
    }
    println!("lowest {low:.3} m, then {mean:.3} m");
    // 510 N on four balls is 128 N each, which squashes one by 15 %, to 0.128 m.
    assert!(low > 0.08 && (0.115..0.14).contains(&mean), "{low} {mean}");
}
#[test]
fn a_soft_piece_can_be_taken_off_the_field() {
    let s = season();
    let mut w = Physics::field(&s);
    let ball = w.ball(&s.piece, [0.076, 4., 0.075], [0.; 3]);
    let id = charge(&mut w, &s.robots[0], 0.2, 1.);
    while soft(&w).is_empty() {
        w.step();
    }
    w.step();
    assert!(w.contacts(id).pieces.contains(&ball) || w.deformed().count() == 1);
    w.remove(ball);
    assert_eq!(w.deformed().count(), 0);
    // Its slot goes to the next piece, which starts out rigid.
    let next = w.ball(&s.piece, [6., 2., 0.075], [0.; 3]);
    assert_eq!(slot(next), slot(ball));
    for _ in 0..50 {
        w.step();
    }
    assert!(soft(&w).is_empty());
    assert_eq!(settings(&w, next).0, 1.);
}
#[test]
fn an_intake_nudge_moves_a_soft_piece() {
    let s = season();
    let mut w = Physics::field(&s);
    let ball = w.ball(&s.piece, [5., 4., 1.], [0.; 3]);
    let mut own = w.soften.take().unwrap();
    own.soften(&mut w, ball, 0);
    w.soften = Some(own);
    w.step();
    let push = vector![0., 0.5, 0.] * w.bodies[ball].mass();
    w.bodies[ball].apply_impulse(push, true);
    w.step();
    assert!((w.bodies[ball].linvel().y - 0.5).abs() < 0.01);
}
#[test]
fn a_robot_made_of_cad_parts_squashes_pieces() {
    let mut s = season();
    // A base and a wide plate on the front of it: two convex parts on one body.
    let slab: Vec<[f32; 3]> = (0..8)
        .map(|k| {
            [
                [-0.41, -0.35][k & 1],
                [-0.3, 0.3][k >> 1 & 1],
                [-0.2, 0.1][k >> 2],
            ]
        })
        .collect();
    let mut r = s.robots[0].clone();
    r.cad = Some(
        serde_json::from_value(serde_json::json!({
            "id": "0", "name": "plate", "base": 0.2, "joints": [],
            "placement": {"position": [0., 0., 0.], "rotation": [0., 0., 0., 1.]},
            "solids": [slab]
        }))
        .unwrap(),
    );
    s.robots[0] = r.clone();
    let mut w = Physics::field(&s);
    let ball = w.ball(&s.piece, [0.076, 4., 0.075], [0.; 3]);
    let id = charge(&mut w, &r, 0.25, 1.5);
    assert_eq!(
        w.colliders[w.bodies[id].colliders()[0]]
            .shape()
            .as_compound()
            .unwrap()
            .shapes()
            .len(),
        2
    );
    let (mut most, mut nearest) = (0f64, 1f32);
    for _ in 0..150 {
        w.step();
        if let Some(s) = soft(&w).first() {
            most = most.max(s.body.squash());
        }
        nearest = nearest.min(w.bodies[id].translation().x - 0.41);
        let at = w.bodies[ball].translation();
        assert!(at.x > 0.01 && at.z > 0.01, "{at}");
    }
    assert!(most > 0.3 && most < 0.75, "{most}");
    assert!(
        nearest > 0.05,
        "the plate stopped short of the wall: {nearest}"
    );
    assert!(w.bodies[id].linvel().x > 0.);
}
#[test]
fn no_more_than_the_limit_are_soft_and_every_run_is_the_same() {
    let s = season();
    let run = || {
        let mut w = Physics::field(&s);
        // SYNTHETIC: a heap against the wall, three deep, four high and wider than the robot.
        let mut balls = vec![];
        for (x, z) in (0..3).flat_map(|x| (0..4).map(move |z| (x, z))) {
            for y in 0..6 {
                let at = [0.077, 3.6, 0.077].iter().zip([x, y, z]);
                let at: Vec<f32> = at.map(|(a, k)| a + 0.154 * k as f32).collect();
                balls.push(w.ball(&s.piece, [at[0], at[1], at[2]], [0.; 3]));
            }
        }
        charge(&mut w, &s.robots[0], 0.55, 3.5);
        let mut most = 0;
        for t in 0..150 {
            w.step();
            most = most.max(soft(&w).len());
            for s in soft(&w) {
                let at = w.bodies[s.handle].translation();
                assert!(at.x > 0. && at.z > 0.01, "step {t}: {at}");
            }
        }
        let out: Vec<[u32; 3]> = balls
            .iter()
            .map(|b| {
                let at = w.bodies[*b].translation();
                [at.x, at.y, at.z].map(f32::to_bits)
            })
            .collect();
        (most, out)
    };
    let first = run();
    assert!((6..=MOST).contains(&first.0), "{}", first.0);
    std::thread::scope(|t| {
        for h in [0; 3].map(|_| t.spawn(run)) {
            assert!(h.join().unwrap() == first);
        }
    });
}

/// Energy of everything that moves, J: speed and height. What a squashed piece holds is left out,
/// because `Body::elastic` reads several times the work done on it at a hard squash. It shows here
/// as soon as the piece gives it back.
fn total(w: &Physics) -> f64 {
    (w.bodies.iter())
        .filter(|(_, b)| b.is_dynamic())
        .map(|(_, b)| {
            let inertia = lightness(b).try_inverse().unwrap_or_else(M3::zeros);
            let spin = v(b.angvel());
            f64::from(b.mass()) * (v(b.linvel()).norm_squared() / 2. + 9.81 * middle(b).z)
                + spin.dot(&(inertia * spin)) / 2.
        })
        .sum()
}
/// What went wrong while a robot hit pieces: squash, energy gained as a share, and pieces that
/// went through the wall or the floor within `x` and below `z`.
fn hit(w: &mut Physics, balls: &[RigidBodyHandle], x: f32, z: f32) -> (f64, f64, usize) {
    let start = total(w);
    let (mut squash, mut gain, mut gone) = (0f64, 0f64, vec![false; balls.len()]);
    for _ in 0..80 {
        w.step();
        gain = gain.max(total(w) / start - 1.);
        squash = soft(w)
            .iter()
            .map(|s| s.body.squash())
            .fold(squash, f64::max);
        for (gone, b) in gone.iter_mut().zip(balls) {
            let at = w.bodies[*b].translation();
            assert!(at.iter().all(|v| v.is_finite()));
            // Steps over the top are fair.
            *gone |= at.x < x && at.z < z;
        }
    }
    (squash, gain, gone.iter().filter(|g| **g).count())
}
#[test]
fn a_row_crushed_at_speed_never_merges_or_gives_energy() {
    let mut s = season();
    for (id, count) in [
        ("2026-fuel", 2),
        ("2026-fuel", 4),
        ("2019-cargo", 3),
        ("2022-cargo", 3),
        ("2024-note", 1),
        ("2024-note", 3),
        ("2023-cone", 2),
    ] {
        s.piece = piece(&s, id);
        let r = s.piece.radius.max(half(&s.piece));
        for speed in [3., 5.3] {
            let mut w = Physics::field(&s);
            let at = |k: usize| [r * 1.01 + 2.03 * r * k as f32, 4., half(&s.piece) + 0.001];
            let balls: Vec<_> = (0..count)
                .map(|k| w.ball(&s.piece, at(k), [0.; 3]))
                .collect();
            charge(&mut w, &s.robots[0], 2.03 * r * count as f32 + 0.03, speed);
            let (squash, gain, gone) = hit(&mut w, &balls, 0., 0.45);
            println!("{id} x{count} at {speed} m/s: squash {squash:.2}, energy {gain:+.3}");
            assert!(squash < 0.8, "{id} x{count} {speed}: {squash}");
            assert!(gain < 0.02, "{id} x{count} {speed}: {gain}");
            assert_eq!(gone, 0, "{id} x{count} {speed}");
        }
    }
}
#[test]
fn a_heap_against_the_wall_stays_on_the_field() {
    let s = season();
    for k in [3, 16, 17] {
        let mut w = Physics::field(&s);
        let mut balls = vec![];
        for n in 0..72 {
            let [x, z, y] = [n / 24, n / 6 % 4, n % 6].map(|v| 0.077 + 0.154 * v as f32);
            balls.push(w.ball(&s.piece, [x, 3.538 + y, z], [0.; 3]));
        }
        charge(
            &mut w,
            &s.robots[0],
            0.5 + 0.01 * k as f32,
            2.5 + 0.15 * k as f32,
        );
        let (squash, gain, gone) = hit(&mut w, &balls, 0., 0.45);
        println!("heap {k}: squash {squash:.2}, energy {gain:+.3}, {gone} gone");
        assert_eq!(gone, 0, "{k}");
        assert!(squash < 0.8 && gain < 0.02, "{k}: {squash} {gain}");
    }
}
/// The pairs of a heap are searched on several threads. One thread or four, every body ends in
/// the same place to the bit.
#[test]
fn a_heap_ends_the_same_on_one_thread_and_on_four() {
    let s = season();
    let run = |threads: usize| {
        super::THREADS.store(threads, std::sync::atomic::Ordering::Relaxed);
        let mut w = Physics::field(&s);
        for n in 0..72 {
            let [x, z, y] = [n / 24, n / 6 % 4, n % 6].map(|v| 0.077 + 0.154 * v as f32);
            w.ball(&s.piece, [x, 3.538 + y, z], [0.; 3]);
        }
        charge(&mut w, &s.robots[0], 0.57, 3.55);
        let mut soft = 0;
        for _ in 0..45 {
            w.step();
            soft = soft.max(w.deformed().count());
        }
        super::THREADS.store(0, std::sync::atomic::Ordering::Relaxed);
        let ends: Vec<[u32; 7]> = (w.bodies.iter())
            .map(|(_, b)| {
                let (t, r) = (b.translation(), b.rotation().coords);
                [t.x, t.y, t.z, r.x, r.y, r.z, r.w].map(f32::to_bits)
            })
            .collect();
        (soft, ends)
    };
    let (one, four) = (run(1), run(4));
    assert!(one.0 >= 20, "only {} pieces turned soft", one.0);
    assert_eq!(one, four);
}
/// `cargo test --release --locked -p frc-sim --lib -- --ignored --nocapture bench_a_heap`
#[test]
#[ignore = "benchmark, run on demand"]
fn bench_a_heap_against_the_wall() {
    let s = season();
    for count in [72, 96] {
        let (mut n, mut late, mut worst, mut sum, mut most) = (0, 0, 0f64, 0., 0);
        let mut behind = 0f64;
        for k in 3..18 {
            // Each step at its fastest of three runs, as something else may be using the machine.
            let mut best = vec![(f64::INFINITY, 0); 45];
            for _ in 0..3 {
                let mut w = Physics::field(&s);
                for n in 0..count {
                    let [x, z, y] = [n / 24, n / 6 % 4, n % 6].map(|v| 0.077 + 0.154 * v as f32);
                    w.ball(&s.piece, [x, 3.538 + y, z], [0.; 3]);
                }
                let from = 0.5 + 0.154 * (count / 24 - 3) as f32 + 0.01 * k as f32;
                charge(&mut w, &s.robots[0], from, 2.5 + 0.15 * k as f32);
                for b in &mut best {
                    let start = std::time::Instant::now();
                    w.step();
                    let ms = start.elapsed().as_secs_f64() * 1e3;
                    *b = (b.0.min(ms), w.deformed().count());
                }
            }
            // What a clock that never stops would be ahead by.
            let mut lag = 0f64;
            for (ms, _) in &best {
                lag = (lag + ms - 10.).max(0.);
                behind = behind.max(lag);
            }
            for (ms, soft) in best.into_iter().filter(|b| b.1 > 0) {
                n += 1;
                late += usize::from(ms > 10.);
                worst = worst.max(ms);
                sum += ms;
                most = most.max(soft);
            }
        }
        println!(
            "{count} balls: {n} steps with something soft, most {most}, mean {:.1} ms, worst \
             {worst:.1} ms, {late} over 10 ms, at most {behind:.0} ms behind a steady clock",
            sum / n as f64
        );
    }
}
#[test]
fn a_soft_piece_does_not_pass_a_thin_plate() {
    let mut s = season();
    for id in ["2026-fuel", "2023-cube", "2025-algae"] {
        s.piece = piece(&s, id);
        let plate = r#"{"id":"plate","center":[2,4,0.5],"size":[0.01,3,1],"yaw":0,"pitch":0}"#;
        s.blocks = vec![serde_json::from_str(plate).unwrap()];
        let r = s.piece.radius.max(half(&s.piece));
        for k in 0..6 {
            let mut w = Physics::field(&s);
            let b = w.ball(
                &s.piece,
                [2.015 + r, 4. + 0.06 * k as f32, r + 0.002],
                [0.; 3],
            );
            charge(&mut w, &s.robots[0], 2.05 + 2. * r, 1. + 0.8 * k as f32);
            assert_eq!(hit(&mut w, &[b], 2., 0.95).2, 0, "{id} {k}");
        }
    }
}
#[test]
fn a_hard_piece_between_soft_ones_stays_on_the_field() {
    let mut s = season();
    let mut hard = s.piece.clone();
    (hard.id, hard.soft, hard.mass) = ("hard".into(), None, 0.6);
    s.extra_pieces = Some(vec![hard.clone()]);
    for k in 0..12 {
        let mut w = Physics::field(&s);
        let row = [&s.piece, &hard, &s.piece];
        let balls: Vec<_> = (0..3)
            .map(|i| w.ball(row[i], [0.077 + 0.154 * i as f32, 4., 0.077], [0.; 3]))
            .collect();
        charge(&mut w, &s.robots[0], 0.5, 1. + 0.4 * k as f32);
        let (squash, gain, gone) = hit(&mut w, &balls, 0., 0.45);
        // The hard one dents a soft one further than flat sides do.
        assert!(
            gone == 0 && squash < 0.9 && gain < 0.02,
            "{k}: {squash} {gain} {gone}"
        );
    }
}
#[test]
fn a_piece_too_soft_for_its_weight_stays_rigid() {
    let mut p = season().piece;
    p.mass = 2.;
    p.soft.as_mut().unwrap().squash = 20.;
    assert!(body(&p).err().unwrap().contains("under its own weight"));
    p.mass = 0.2;
    assert!(body(&p).is_ok());
}
/// Most points are passed over because one plane of a part shows them to be clear. That has to be so.
#[test]
fn a_point_that_one_plane_shows_to_be_clear_is_clear() {
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 8) / f64::from(1 << 24) * 2. - 1.
    };
    let (mut clear, mut through) = (0, 0);
    for _ in 0..200 {
        let mut planes = vec![];
        while planes.len() < 24 {
            let n = V3::new(next(), next(), next());
            planes.extend((n.norm() > 0.1).then(|| (n.normalize(), 0.03 + 0.05 * next().abs())));
        }
        let form = Form::Planes(planes);
        for _ in 0..200 {
            let [p, m] = [0; 2].map(|_| V3::new(next(), next(), next()) * 0.2);
            let gap = form.gap(&p).0;
            assert_eq!(form.beyond(form.clearest(&p, None), &p, None), gap);
            for k in 0..24 {
                assert!(form.beyond(k, &p, None) <= gap);
                assert!(form.beyond(k, &p, Some(&m)) <= gap);
            }
            let passes = form.between(&p, &m).is_some();
            let shown = form.beyond(form.clearest(&p, Some(&m)), &p, Some(&m)) >= 0.;
            assert!(!(passes && shown), "{p:?} {m:?}");
            clear += usize::from(shown);
            through += usize::from(passes);
        }
    }
    assert!(clear > 5000 && through > 1000, "{clear} {through}");
}

#[test]
fn a_new_deep_contact_cannot_turn_penetration_into_launch_speed() {
    for h in [0.001, 0.0005] {
        for closing in [0., 2., 15.] {
            // A point discovered 30 mm inside a moving face would otherwise
            // be pushed out at 30 or 60 m/s, depending on the substep.
            let gap = -0.03;
            let left = remaining_overlap(gap, 0., -closing, h);
            let impulse = push_out(gap + left, 1., h, None);
            assert!((impulse - closing - TAKEN_UP).abs() < 1e-10);
            // A first touch needs only the actual stopping impulse.
            assert_eq!(remaining_overlap(-h * closing, 0., -closing, h), 0.);
            assert_eq!(remaining_overlap(0., 0.002, -closing, h), 0.002);
        }
    }
}
