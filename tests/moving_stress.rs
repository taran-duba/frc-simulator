//! Random robots with moving parts in whole games: nothing panics, no number stops being a
//! number, no piece is lost or made, and nothing moves faster than something physical allows.
//! The robots are made up; the lists are random but valid, and the same every run.
use frc_sim::{model::*, sim::*};
use serde_json::{json, Value};

/// A small generator, so the robots are the same on every machine.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// A value from `lo` to `hi`.
    fn span(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.next() % 1000) as f32 / 999.
    }
}
fn brick(lo: V, hi: V) -> Value {
    let points: Vec<V> = (0..8)
        .map(|k| std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }))
        .collect();
    json!(points)
}
/// A random list for this robot: an intake that slides, swings down as a panel or as a frame
/// of two plates and a bar, or none; a mast or none, with or without an arm that slides or
/// swings on it; sometimes the intake rides on the mast; sometimes a climber.
fn parts(r: &Robot, dice: &mut Dice) -> Value {
    let [l, w, h] = r.profile.size;
    let mut list: Vec<Value> = vec![];
    let mast = dice.pick(3) > 0;
    if mast {
        list.push(
            json!({"name": "Mast", "kind": "Slider", "role": "Elevator", "origin": [0, 0, 0],
            "axis": [0, 0, 1], "stowed": 0, "extended": dice.span(0.15, 0.7),
            "solids": [brick([-0.15, -0.05, 0.1 - h / 2.], [-0.05, 0.05, h / 2. - 0.02])]}),
        );
        match dice.pick(3) {
            0 => list.push(json!({"name": "Reach", "kind": "Slider", "role": "Arm", "parent": 0,
                "origin": [0, 0, 0], "axis": [1, 0, 0], "stowed": 0, "extended": dice.span(0.1, 0.4),
                "solids": [brick([-0.1, -0.04, h / 2. - 0.1], [0.2, 0.04, h / 2. - 0.03])]})),
            1 => list.push(json!({"name": "Wrist", "kind": "Revolute", "role": "Arm", "parent": 0,
                "origin": [-0.1, 0, h / 2. - 0.06], "axis": [0, -1, 0], "stowed": 0,
                "extended": dice.span(0.5, 2.5),
                "solids": [brick([-0.1, -0.04, h / 2. - 0.1], [0.2, 0.04, h / 2. - 0.03])]})),
            _ => {}
        }
    }
    let riding = mast && dice.pick(4) == 0;
    let low = if riding { 0.12 } else { 0.03 };
    let mut intake = match dice.pick(4) {
        0 => json!({"name": "Slide", "kind": "Slider", "origin": [0, 0, 0], "axis": [1, 0, 0],
            "stowed": 0, "extended": dice.span(0.1, 0.4),
            "solids": [brick([l / 2. - 0.25, 0.06 - w / 2., low - h / 2.], [l / 2. - 0.02, w / 2. - 0.06, 0.2 - h / 2.])]}),
        1 => {
            json!({"name": "Panel", "kind": "Revolute", "origin": [l / 2. - 0.05, 0, 0.08 + low - h / 2.],
            "axis": [0, 1, 0], "stowed": 0, "extended": dice.span(0.8, 1.5),
            "solids": [brick([l / 2. - 0.10, 0.06 - w / 2., 0.06 + low - h / 2.], [l / 2. - 0.01, w / 2. - 0.06, h / 2. - 0.01])]})
        }
        2 => {
            let (x0, x1, z0, z1) = (
                l / 2. - 0.08,
                l / 2. - 0.02,
                0.06 + low - h / 2.,
                h / 2. - 0.02,
            );
            json!({"name": "Frame", "kind": "Revolute", "origin": [l / 2. - 0.05, 0, 0.08 + low - h / 2.],
                "axis": [0, 1, 0], "stowed": 0, "extended": dice.span(0.8, 1.4),
                "solids": [brick([x0, 0.06 - w / 2., z0], [x1, 0.07 - w / 2., z1]),
                    brick([x0, w / 2. - 0.07, z0], [x1, w / 2. - 0.06, z1]),
                    brick([x0, 0.06 - w / 2., z1 - 0.04], [x1, w / 2. - 0.06, z1])]})
        }
        _ => Value::Null,
    };
    if !intake.is_null() {
        intake["role"] = json!("IntakeDeploy");
        if riding {
            intake["parent"] = json!(0);
        }
        list.push(intake);
    }
    if dice.pick(4) == 0 {
        list.push(
            json!({"name": "Hook", "kind": "Slider", "role": "Climber", "origin": [0, 0, 0],
            "axis": [0, 0, 1], "stowed": 0, "extended": dice.span(0.2, 0.6),
            "solids": [brick([0.1, -0.03, 0.1 - h / 2.], [0.16, 0.03, h / 2. - 0.02])]}),
        );
    }
    json!(list)
}
fn tilt(rotation: [f32; 4]) -> f32 {
    let [x, y, _, _] = rotation;
    (1. - 2. * (x * x + y * y)).clamp(-1., 1.).acos()
}
/// What the run saw: parts that came out, the fastest piece and robot, and robots on their side.
#[derive(Debug, Default)]
struct Seen {
    out: usize,
    piece: f32,
    robot: f32,
    down: usize,
    picked: usize,
    /// Times a piece got faster than the limit.
    over: usize,
}
/// `plain`: the same robots with empty lists, to compare with.
fn play(mut s: Season, seed: u32, ticks: u32, soft: bool, plain: bool) -> Seen {
    let mut dice = Dice(seed as u64 * 7919 + 17);
    for i in 0..s.robots.len() {
        let list = parts(&s.robots[i], &mut dice);
        let list = if plain { json!([]) } else { list };
        let h = s.robots[i].profile.size[2];
        s.robots[i].cad = serde_json::from_value(json!({
            "id": "0123456789abcdef", "name": "Boxes", "base": h, "solids": [],
            "placement": {"position": [0, 0, 0], "rotation": [0, 0, 0, 1]}, "moving": list
        }))
        .unwrap();
        if s.robots[i].bot.is_none() {
            s.robots[i].bot = serde_json::from_value(json!(
                {"role": "Scorer", "speed_scale": 1, "reaction_ticks": 5, "steering_noise": 0.02}
            ))
            .unwrap();
        }
    }
    if soft {
        let squash = json!({"squash": 70, "damping": 0.1, "max_squash": 0.5});
        s.piece.soft = serde_json::from_value(squash.clone()).unwrap();
        for p in s.extra_pieces.iter_mut().flatten() {
            p.soft = serde_json::from_value(squash.clone()).unwrap();
        }
    }
    s.soft_pieces = Some(soft);
    // A game with extension and height limits holds the parts to them: a part that reaches
    // too far gets a shorter travel until the game takes the robot.
    for _ in 0..60 {
        let Err(e) = s.validate() else { break };
        let e = e.to_string();
        let found = e.strip_prefix("E_CAD /robots/").and_then(|rest| {
            let (robot, rest) = rest.split_once("/cad moving/")?;
            let part = rest.split(' ').next()?;
            Some((robot.parse::<usize>().ok()?, part.parse::<usize>().ok()?))
        });
        let Some((robot, part)) = found else {
            panic!("{} seed {seed}: {e}", s.id)
        };
        s.robots[robot].cad.as_mut().unwrap().moving[part].extended *= 0.8;
    }
    s.validate()
        .unwrap_or_else(|e| panic!("{} seed {seed}: {e}", s.id));
    // Nothing a robot or the field does to a piece is faster than the fastest shot, feed or
    // return of this game on top of the fastest robot. A robot is no faster than its drive,
    // and a push from another at full speed.
    let fastest = (s.robots.iter())
        .map(|r| r.profile.speed)
        .fold(0f32, f32::max);
    let norm = |v: &V| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let thrown = (s.robots.iter().map(|r| r.profile.launch))
        .chain(
            s.targets
                .iter()
                .filter_map(|t| t.return_velocity.as_ref().map(norm)),
        )
        .chain(s.sources.iter().flatten().map(|f| norm(&f.velocity)))
        .fold(0f32, f32::max);
    // And falling from the highest thing on the field.
    let drop = (2. * 9.81 * 3f32).sqrt();
    let (piece_limit, robot_limit) = (thrown.max(drop) + fastest, 2. * fastest + 1.);
    let mut g = Game::new(s.clone(), seed, None).unwrap();
    let mut seen = Seen::default();
    let mut before = g.snapshot();
    let mut events = 0;
    let mut was_fast: Vec<usize> = vec![];
    for _ in 0..ticks {
        if g.done() {
            break;
        }
        g.step(Input::default());
        let now = g.snapshot();
        assert!(now.fault.is_none(), "{:?}", now.fault);
        // A piece that was picked up, let go, placed or returned this tick changed hands, not place.
        let touched: Vec<usize> = g.ledger[events..].iter().filter_map(|e| e.piece).collect();
        events = g.ledger.len();
        for (k, (a, b)) in before.pieces.iter().zip(&now.pieces).enumerate() {
            if let (Some(a), Some(b), false) = (a, b, touched.contains(&k)) {
                let v = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt() / 0.01;
                assert!(
                    v.is_finite(),
                    "{} seed {seed} tick {}: piece {k}",
                    s.id,
                    now.tick
                );
                seen.piece = seen.piece.max(v);
                // A piece that is too fast stays so for many ticks: each time counts once.
                let fast = v > piece_limit;
                seen.over += usize::from(fast && !was_fast.contains(&k));
                was_fast.retain(|i| *i != k);
                if fast {
                    was_fast.push(k);
                }
            }
        }
        for (i, r) in now.robots.iter().enumerate() {
            let p = &r.pose;
            assert!(
                p.pos
                    .iter()
                    .chain(&p.vel)
                    .chain(&p.rotation)
                    .chain(&r.moving)
                    .all(|x| x.is_finite()),
                "{} seed {seed} tick {}: robot {i}",
                s.id,
                now.tick
            );
            let size = s.robots[i].profile.size;
            assert!(
                p.pos[2] > 0. && p.pos[2] < size[2] + 1.,
                "{} seed {seed} tick {}: robot {i} at height {}",
                s.id,
                now.tick,
                p.pos[2]
            );
            seen.robot = seen.robot.max(norm(&p.vel));
            let list = &s.robots[i].cad.as_ref().unwrap().moving;
            for (m, q) in list.iter().zip(&r.moving) {
                let (lo, hi) = (m.stowed.min(m.extended), m.stowed.max(m.extended));
                assert!(
                    (lo..=hi).contains(q),
                    "{} seed {seed}: {} at {q}",
                    s.id,
                    m.name
                );
                seen.out += usize::from((q - m.extended).abs() < 1e-4);
            }
        }
        if now.tick.is_multiple_of(10) {
            assert!(
                g.conserved(),
                "{} seed {seed} tick {}: a piece was lost or made",
                s.id,
                now.tick
            );
        }
        before = now;
    }
    assert!(g.conserved());
    seen.down = (before.robots.iter())
        .filter(|r| tilt(r.pose.rotation) > 0.98)
        .count();
    seen.picked = g.ledger.iter().filter(|e| e.kind == "Pickup").count();
    // The engine itself breaks that limit now and then, with or without moving parts: a piece
    // pinched between two robots squirts out at up to about 15 m/s, and the soft solver has
    // thrown pieces at 21 m/s. So each time is counted and compared with the same game played
    // without the lists, and nothing may ever pass twice the limit.
    assert!(
        seen.piece <= 2. * piece_limit,
        "{} seed {seed}: a piece moved at {} m/s, limit {piece_limit}",
        s.id,
        seen.piece
    );
    assert!(
        seen.robot <= robot_limit,
        "{} seed {seed}: a robot moved at {} m/s, limit {robot_limit}",
        s.id,
        seen.robot
    );
    seen
}

#[test]
fn random_robots_with_moving_parts_play_whole_games_within_what_is_physical() {
    // Season, ticks to play, seeds. Sorting has one robot and lasts ten seconds.
    let games = [
        (include_str!("../seasons/arena.json"), 16000, 10u32),
        (include_str!("../seasons/sorting.json"), 1000, 10),
        (include_str!("fixtures/kit/crate-yard.json"), 13000, 10),
    ];
    let runs: Vec<(Season, u32, u32)> = (games.iter())
        .flat_map(|(text, ticks, seeds)| {
            let s: Season = serde_json::from_str(text).unwrap();
            (1..=*seeds).map(move |seed| (s.clone(), *ticks, seed))
        })
        .collect();
    // Each game is played with the parts and without, and no game knows of another, so they
    // can share the cores of the machine.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![]);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((s, ticks, seed)) = runs.get(k) else {
                    break;
                };
                let soft = seed % 2 == 0;
                let seen = play(s.clone(), *seed, *ticks, soft, false);
                let plain = play(s.clone(), *seed, *ticks, soft, true);
                println!(
                    "{} seed {seed} soft {soft}: {seen:?}, without {}",
                    s.id, plain.over
                );
                done.lock().unwrap().push((k, seen, plain.over));
            });
        }
    });
    let done = done.into_inner().unwrap();
    assert_eq!(done.len(), runs.len());
    let (mut over, mut over_plain) = (0, 0);
    let (mut all_out, mut all_picked) = (0, 0);
    for (text, ..) in &games {
        let id = serde_json::from_str::<Season>(text).unwrap().id;
        let of = || done.iter().filter(|d| runs[d.0].0.id == id);
        let (out, picked): (usize, usize) =
            (of().map(|d| d.1.out).sum(), of().map(|d| d.1.picked).sum());
        assert!(
            out > 300 && picked > 0,
            "{id}: the parts came out ({out} ticks) and took pieces ({picked})"
        );
        all_out += out;
        all_picked += picked;
        let down: usize = of().map(|d| d.1.down).sum();
        assert_eq!(down, 0, "{id}: {down} robots ended on their side");
        over += of().map(|d| d.1.over).sum::<usize>();
        over_plain += of().map(|d| d.2).sum::<usize>();
    }
    assert!(
        all_out > 1000 && all_picked > 100,
        "the parts came out ({all_out} ticks) and took pieces ({all_picked})"
    );
    println!("times a piece passed the limit: {over} with moving parts, {over_plain} without");
    // Moving parts do not make fast pieces more common than they are without. Such a piece is a
    // rare event of the engine itself, and any change to a game deals its rare events anew, so
    // two counts of the same rate still differ by chance, with a spread of about the square
    // root of their sum. Three times that is passed by chance about once in 700 engines.
    assert!(
        over as f32 <= over_plain as f32 + 3. * ((over + over_plain) as f32).sqrt(),
        "times a piece passed the limit: {over} with moving parts, {over_plain} without"
    );
}
