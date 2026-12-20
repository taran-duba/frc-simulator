//! Simulator polish (docs/fidelity/sim-polish.md): the multi-lane handoff fix, the remaining
//! driver-bot items, and determinism hardening of the full-fidelity arena.
//!
//! Every fixture here is SYNTHETIC: an empty floor built from `seasons/range.json`, matches
//! assembled in code, and `seasons/arena.json` (itself a synthetic test game) with fidelity
//! fields added in code. Nothing here is a claim about a real robot, driver or game.
//!
//! Expectations are derived in the test: a closed-form model of the feed with the documented
//! draws `random::…(seed, stream, robot, attempt)`, a comparison with the same fixture without
//! the field, or an invariant. Every tick of every engine run checks piece conservation.
use frc_sim::{
    model::*,
    package::hash,
    sim::{random, *},
};
use serde_json::{json, Value};

const RANGE: &str = include_str!("../seasons/range.json");
const ARENA: &str = include_str!("../seasons/arena.json");
const PRESETS: &str = include_str!("../data/driver-presets.json");

fn range() -> Season {
    serde_json::from_str(RANGE).unwrap()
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
/// Points only ever come from credit events, and the score is their sum.
fn audit(g: &Game) {
    let snap = g.snapshot();
    assert_eq!(snap.fault, None);
    for (side, &score) in snap.score.iter().enumerate() {
        let sum: i32 = g
            .ledger
            .iter()
            .filter(|e| e.side == side)
            .map(|e| e.delta)
            .sum();
        assert_eq!(sum, score, "side {side}");
    }
    for e in &g.ledger {
        if e.delta != 0 {
            assert!(
                ["Entry ", "Place ", "Climb ", "Rule "]
                    .iter()
                    .any(|p| e.kind.starts_with(p)),
                "{e:?}"
            );
        }
    }
}
fn ledger_hash(g: &Game) -> String {
    hash(&serde_json::to_vec(&g.ledger).unwrap())
}
fn rel(v: Value) -> Option<Reliability> {
    let r: Reliability = serde_json::from_value(v).unwrap();
    assert!(r.valid());
    Some(r)
}
fn driver(v: Value) -> Option<DriverProfile> {
    let p: DriverProfile = serde_json::from_value(v).unwrap();
    assert!(p.valid(), "{p:?}");
    Some(p)
}

// ---------------------------------------------------------------------------------------------
// 1. Multi-lane handoff.

/// Synthetic empty floor, 40 m by 20 m, with one stationary wide shooter driven by the test:
/// three lanes, `fire_ticks` 1, so up to three pieces leave on one tick (gaps 0, 0, 1).
fn burst_floor(edit: impl FnOnce(&mut Robot)) -> Season {
    let mut s = range();
    s.id = "synthetic-multi-lane-burst".into();
    s.field = [40., 20.];
    s.blocks.clear();
    s.targets[0].center = [38., 18., 1.];
    s.piece.spawns.clear();
    s.phases[0].ticks = 6000;
    let r = &mut s.robots[0];
    r.start = [3., 10., 0.];
    r.auto_aim = Some(false);
    r.profile.lanes = Some(3);
    r.profile.fire_ticks = 1;
    r.profile.pickup_ticks = 1;
    r.profile.capacity = 9;
    edit(r);
    s.validate().unwrap();
    s
}
fn equipment(transfer_ticks: u32) -> Equipment {
    serde_json::from_value(json!({
        "intake": true, "shooter": true, "place": false, "climb": false,
        "intake_edge": "Front", "intake_width": null,
        "transfer_ticks": transfer_ticks, "elevation_spread": 0.0
    }))
    .unwrap()
}
/// Feed `pieces` pieces one at a time into the intake (sandbox spawns at the feed spot), then
/// hold fire for `fire` ticks. Returns the game, the pickup tick per piece id and the release
/// tick per piece id, in ledger order.
fn burst(seed: u32, pieces: usize, fire: usize, s: Season) -> (Game, Vec<(usize, u32)>) {
    let r = &s.robots[0];
    let spot = [r.start[0] + r.profile.size[0] / 2. + 0.15, r.start[1], 0.12];
    let mut g = Game::new(s, seed, Some(0)).unwrap();
    g.sandbox().unwrap();
    run(&mut g, 50, Input::default());
    let intake = Input {
        intake: true,
        ..Default::default()
    };
    while g.ledger.iter().filter(|e| e.kind == "Pickup").count() < pieces {
        // Refused while the previous piece still occupies the spot.
        let _ = g.spawn(spot);
        step(&mut g, intake);
        assert!(g.tick < 1000, "intake stalled");
    }
    let fire_cmd = Input {
        fire: true,
        ..Default::default()
    };
    run(&mut g, fire, fire_cmd);
    audit(&g);
    let pickups = g
        .ledger
        .iter()
        .filter(|e| e.kind == "Pickup")
        .map(|e| (e.piece.unwrap(), e.tick))
        .collect();
    (g, pickups)
}
fn releases(g: &Game) -> Vec<(usize, u32)> {
    g.ledger
        .iter()
        .filter(|e| e.kind == "Release")
        .map(|e| (e.piece.unwrap(), e.tick))
        .collect()
}
/// The documented feed: a release tick needs the front piece's handoff over and the cooldown
/// over; the lanes then release in turn while their gap is 0. With `each`, every piece of a
/// burst must also be past its own handoff (the opt-in rule); without it only the first is
/// checked (the legacy rule). `ready` is in inventory order. No jams.
fn feed_model(ready: &[u32], lanes: u32, fire_ticks: u32, start: u32, each: bool) -> Vec<u32> {
    feed_model_jams(ready, lanes, fire_ticks, start, each, |_| None).0
}
/// `feed_model` with jams: `jam(n)` is the block (ticks) of the n-th shot attempt (a tick on
/// which the feed would release), or None when that attempt does not jam. Returns the release
/// ticks and the number of attempts.
fn feed_model_jams(
    ready: &[u32],
    lanes: u32,
    fire_ticks: u32,
    start: u32,
    each: bool,
    jam: impl Fn(u32) -> Option<u32>,
) -> (Vec<u32>, u32) {
    let mut out = Vec::new();
    let (mut next, mut shot, mut k, mut attempts) = (0, 0, 0, 0);
    let mut tick = start;
    while k < ready.len() {
        if ready[k] <= tick && tick >= next {
            attempts += 1;
            if let Some(block) = jam(attempts - 1) {
                next = tick + block;
                tick += 1;
                continue;
            }
            let first = k;
            while k < ready.len() {
                if each && k > first && ready[k] > tick {
                    break;
                }
                let lane = shot % lanes;
                shot += 1;
                out.push(tick);
                k += 1;
                let gap = ((lane + 1) * fire_ticks) / lanes - (lane * fire_ticks) / lanes;
                next = tick + gap;
                if gap > 0 {
                    break;
                }
            }
        }
        tick += 1;
    }
    (out, attempts)
}

// A legacy wide shooter (no transfer_delay) keeps the legacy burst: when its first piece is
// ready, the lanes behind it fire on the same tick whatever their own handoff. Pieces picked up
// on consecutive ticks with `transfer_ticks` 40 therefore leave in bursts of three before the
// later two are handed off. The ledger is also pinned against the engine before the fix, and
// reliability fields other than transfer_delay leave it alone.
#[test]
fn a_legacy_multi_lane_burst_is_unchanged() {
    let legacy = |r: &mut Robot| r.equipment = Some(equipment(40));
    let (g, pickups) = burst(42, 9, 200, burst_floor(legacy));
    let fire_from = g.tick - 200;
    let ready: Vec<u32> = pickups.iter().map(|(_, t)| t + 40).collect();
    let out = releases(&g);
    assert_eq!(out.len(), 9);
    assert_eq!(
        out.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        pickups.iter().map(|(id, _)| *id).collect::<Vec<_>>()
    );
    let ticks: Vec<u32> = out.iter().map(|(_, t)| *t).collect();
    assert_eq!(ticks, feed_model(&ready, 3, 1, fire_from, false));
    // The legacy gap is still there: some piece leaves before its own handoff is over.
    assert!(
        ticks.iter().zip(&ready).any(|(t, r)| t < r),
        "{ticks:?} {ready:?}"
    );
    assert_ne!(ticks, feed_model(&ready, 3, 1, fire_from, true));
    // Pinned with the engine at dc09ec9 (before the fix), same fixture and seed.
    assert_eq!(
        ledger_hash(&g),
        LEGACY_BURST,
        "legacy multi-lane ledger moved"
    );
    // Reliability without transfer_delay leaves the burst exactly as it was.
    let (other, _) = burst(
        42,
        9,
        200,
        burst_floor(|r| {
            legacy(r);
            r.reliability = rel(json!({
                "intake_success": 1.0, "jam_chance": 0.0, "jam_ticks": {"Fixed": {"value": 1.0}},
                "shot_speed_sd": 0.0, "shot_yaw_sd": 0.0, "recovery_ticks": 5
            }));
        }),
    );
    assert_eq!(other.ledger, g.ledger);
}
/// Ledger hash of `a_legacy_multi_lane_burst_is_unchanged`'s first run, recorded by running
/// this test against the engine at commit dc09ec9 (before the multi-lane handoff fix).
const LEGACY_BURST: &str = "9a4f6e76bd768bdbca68da0eeae4105b4728711b5eb669903972a6d1e907228f";

// With reliability.transfer_delay every piece of a burst waits for its own drawn handoff: no
// piece is released before `pickup + transfer_ticks + draw_k`, and the release ticks are those
// of the documented feed with the per-piece check. The fixture is chosen so the legacy rule
// would release some piece early (checked with the model), on three seeds and with and without
// an equipment block.
#[test]
fn an_opt_in_multi_lane_burst_honours_every_pieces_handoff() {
    let spread = Variation::Uniform { min: 0., max: 30. };
    let mut exercised = 0;
    for (seed, transfer) in [(42, None), (7, Some(10)), (2026, Some(0))] {
        let s = burst_floor(|r| {
            r.equipment = transfer.map(equipment);
            r.reliability = rel(json!({"transfer_delay": {"Uniform": {"min": 0.0, "max": 30.0}}}));
        });
        let (g, pickups) = burst(seed, 9, 300, s);
        let fire_from = g.tick - 300;
        let ready: Vec<u32> = pickups
            .iter()
            .enumerate()
            .map(|(k, (_, t))| {
                t + transfer.unwrap_or(0)
                    + random::ticks(&spread, seed, random::TRANSFER, 0, k as u32)
            })
            .collect();
        let out = releases(&g);
        assert_eq!(out.len(), 9, "seed {seed}");
        for ((id, t), ((picked, _), r)) in out.iter().zip(pickups.iter().zip(&ready)) {
            assert_eq!(id, picked, "seed {seed}: release order");
            assert!(
                t >= r,
                "seed {seed}: piece {id} released at {t}, handoff ends {r}"
            );
        }
        let ticks: Vec<u32> = out.iter().map(|(_, t)| *t).collect();
        assert_eq!(
            ticks,
            feed_model(&ready, 3, 1, fire_from, true),
            "seed {seed}"
        );
        if feed_model(&ready, 3, 1, fire_from, false) != ticks {
            exercised += 1;
        }
    }
    assert!(
        exercised >= 2,
        "the fixture must exercise the multi-lane gap"
    );
}

// A burst split by a later piece's handoff makes that later release a new shot attempt, so with
// `jam_chance` it takes the next JAM draw. The release ticks, the jam count and the number of
// attempts equal the feed model driven by the documented draws `random::chance(p, seed, JAM, 0,
// n)` (jam_ticks Fixed 15, so the block is exactly 15 ticks), and the model has more attempts
// than bursts would give without the split.
#[test]
fn a_split_burst_takes_one_jam_draw_per_attempt() {
    let spread = Variation::Uniform { min: 0., max: 30. };
    let (p, block) = (0.3, 15);
    let (mut split, mut jammed) = (0, 0);
    for seed in [42, 7, 2026] {
        let s = burst_floor(|r| {
            r.equipment = None;
            r.reliability = rel(json!({
                "transfer_delay": {"Uniform": {"min": 0.0, "max": 30.0}},
                "jam_chance": p, "jam_ticks": {"Fixed": {"value": block as f32}}
            }));
        });
        let (g, pickups) = burst(seed, 9, 600, s);
        let fire_from = g.tick - 600;
        let ready: Vec<u32> = pickups
            .iter()
            .enumerate()
            .map(|(k, (_, t))| t + random::ticks(&spread, seed, random::TRANSFER, 0, k as u32))
            .collect();
        let jam = |n: u32| random::chance(p, seed, random::JAM, 0, n).then_some(block);
        let (model, attempts) = feed_model_jams(&ready, 3, 1, fire_from, true, jam);
        let ticks: Vec<u32> = releases(&g).iter().map(|(_, t)| *t).collect();
        assert_eq!(ticks, model, "seed {seed}");
        let jams = (0..attempts).filter(|&n| jam(n).is_some()).count();
        assert_eq!(count(&g, "Feed jam"), jams, "seed {seed}");
        jammed += jams;
        // Without the split the same releases would need fewer attempts.
        let (_, legacy_attempts) = feed_model_jams(&ready, 3, 1, fire_from, false, |_| None);
        if attempts - jams as u32 > legacy_attempts {
            split += 1;
        }
    }
    assert!(split >= 2, "the fixture must split bursts");
    assert!(jammed > 0, "the fixture must jam");
}

// The per-piece check is keyed on the presence of `transfer_delay`, not on a nonzero draw:
// with `transfer_delay` Fixed 0 the burst honours every piece's `equipment.transfer_ticks`
// (pickup + 40, no draw), which the legacy rule of the identical robot without the field does
// not. Documented in docs/fidelity/sim-polish.md section 1.
#[test]
fn a_zero_transfer_delay_still_opts_into_the_per_piece_handoff() {
    let (g, pickups) = burst(
        42,
        9,
        200,
        burst_floor(|r| {
            r.equipment = Some(equipment(40));
            r.reliability = rel(json!({"transfer_delay": {"Fixed": {"value": 0.0}}}));
        }),
    );
    let fire_from = g.tick - 200;
    let ready: Vec<u32> = pickups.iter().map(|(_, t)| t + 40).collect();
    let ticks: Vec<u32> = releases(&g).iter().map(|(_, t)| *t).collect();
    assert_eq!(ticks, feed_model(&ready, 3, 1, fire_from, true));
    assert!(ticks.iter().zip(&ready).all(|(t, r)| t >= r));
    assert_ne!(ticks, feed_model(&ready, 3, 1, fire_from, false));
}

// ---------------------------------------------------------------------------------------------
// 2. Driver-bot items left open by the driver-bots stage.

fn bot(reaction: u32) -> Option<Bot> {
    Some(Bot {
        role: Role::Scorer,
        speed_scale: 0.9,
        reaction_ticks: reaction,
        steering_noise: 0.0,
    })
}
fn objective(g: &Game, i: usize) -> Option<String> {
    g.snapshot().robots[i]
        .driver
        .as_ref()
        .and_then(|d| d.objective.clone())
}
fn count(g: &Game, prefix: &str) -> usize {
    g.ledger
        .iter()
        .filter(|e| e.kind.starts_with(prefix))
        .count()
}

/// Synthetic socket floor from the bundled `stack` exercise: two tube sockets facing −x, `A`
/// low and near, `B` high and farther. Robot 0 (profiled, `reconsider_ticks` 1000) can work
/// both; robot 1 (a legacy bot) only reaches `A` (its arm height is 0.3 m).
fn sockets() -> Season {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/stack.json")).unwrap();
    s.id = "synthetic-kept-socket".into();
    s.field = [8., 6.];
    let socket = |id: &str, center: [f32; 3]| -> Station {
        serde_json::from_value(
            json!({"id": id, "kind": "Place", "side": 0, "center": center,
            "tolerance": 0.35, "lift": 0.0, "points": 7, "phases": ["practice"],
            "socket": {"yaw": std::f32::consts::PI, "tilt": 0.0, "peg_radius": 0.0,
                "blocked_by": null}}),
        )
        .unwrap()
    };
    s.stations = Some(vec![
        socket("A", [4.5, 2.0, 0.42]),
        socket("B", [4.5, 4.4, 0.9]),
    ]);
    s.phases[0].ticks = 1500;
    let mut other = s.robots[0].clone();
    let r = &mut s.robots[0];
    r.start = [1.0, 2.0, 0.];
    r.bot = bot(8);
    r.driver = driver(json!({"reconsider_ticks": 1000}));
    other.id = "B2".into();
    other.start = [2.2, 0.6, 0.];
    other.preload = 1;
    other.bot = bot(8);
    other.arm.as_mut().unwrap().height = 0.3;
    s.robots.push(other);
    s.validate().unwrap();
    s
}

// A kept socket is given up as soon as a teammate heads for it, even inside reconsider_ticks.
// Robot 1 is held by a (motionless) human until tick 30 in one run and for the whole window in
// the other: robot 0 keeps `A` while robot 1 stays put and switches to `B` within two decisions
// of robot 1 committing to `A`.
#[test]
fn a_kept_socket_is_released_when_a_teammate_heads_for_it() {
    let window = 90;
    let trace = |release: Option<u32>| {
        let mut g = Game::new(sockets(), 42, Some(1)).unwrap();
        let mut seen = Vec::new();
        for _ in 0..window {
            if release == Some(g.tick) {
                g.human = None;
            }
            step(&mut g, Input::default());
            seen.push(objective(&g, 0));
        }
        assert_eq!(
            count(&g, "Place "),
            0,
            "the window ends before any placement"
        );
        audit(&g);
        seen
    };
    let a = Some("Station A".to_string());
    let b = Some("Station B".to_string());
    let alone = trace(None);
    assert!(alone.iter().all(|o| *o == a), "{alone:?}");
    let shared = trace(Some(30));
    assert!(shared[..30].iter().all(|o| *o == a), "{shared:?}");
    // Robot 1 decides at tick 30; robot 0's next decision is at most one hold (8 ticks) later.
    let switched = shared.iter().position(|o| *o == b).expect("switched to B");
    assert!(
        (30..=30 + 2 * 8).contains(&switched),
        "{switched}: {shared:?}"
    );
    assert!(shared[switched..].iter().all(|o| *o == b), "{shared:?}");
}

/// Synthetic climbing floor: climb sites `X` (near robot 0), `Y` (near robot 1, walled in so
/// it can never be reached) and optionally `Z`, all for side 0. Robot 0 is a legacy bot;
/// robot 1 is profiled with `abandon_ticks` 150.
fn climbs(with_z: bool) -> Season {
    let mut s = range();
    s.id = "synthetic-climb-fallback".into();
    s.field = [12., 9.];
    s.blocks = walls(3., 7., 1.0);
    s.piece.spawns.clear();
    s.targets.clear();
    s.phases[0].ticks = 2000;
    let site = |id: &str, x: f32, y: f32| -> Station {
        serde_json::from_value(json!({"id": id, "kind": "Climb", "side": 0,
            "center": [x, y, 0.8], "tolerance": 0.4, "lift": 0.45, "points": 9,
            "phases": ["practice"]}))
        .unwrap()
    };
    let mut sites = vec![site("X", 3., 1.6), site("Y", 3., 7.)];
    if with_z {
        // Near enough to latch well inside the 300 ticks that Y stays abandoned.
        sites.push(site("Z", 9., 2.));
    }
    s.stations = Some(sites);
    let arm = Arm {
        reach: 0.8,
        height: 1.5,
        lift: 0.7,
        ticks: 60,
        stroke: None,
        place_ticks: None,
    };
    let mut other = s.robots[0].clone();
    let r = &mut s.robots[0];
    r.start = [1.2, 1.6, 0.];
    r.preload = 0;
    r.arm = Some(arm.clone());
    r.bot = bot(8);
    other.id = "B2".into();
    other.start = [6.0, 4.5, std::f32::consts::PI];
    other.preload = 0;
    other.arm = Some(arm);
    other.bot = bot(8);
    other.driver = driver(json!({"abandon_ticks": 150}));
    s.robots.push(other);
    s.validate().unwrap();
    s
}
/// A square of walls around (cx, cy) with inner half-size `h`: nothing inside can be reached.
fn walls(cx: f32, cy: f32, h: f32) -> Vec<Block> {
    let t = 0.2;
    let block = |id: &str, center: [f32; 2], size: [f32; 2]| {
        serde_json::from_value(json!({"id": id, "center": [center[0], center[1], 0.4],
            "size": [size[0], size[1], 0.8], "pitch": 0.0}))
        .unwrap()
    };
    let side = 2. * (h + t);
    vec![
        block("wall-w", [cx - h - t / 2., cy], [t, side]),
        block("wall-e", [cx + h + t / 2., cy], [t, side]),
        block("wall-s", [cx, cy - h - t / 2.], [side, t]),
        block("wall-n", [cx, cy + h + t / 2.], [side, t]),
    ]
}

// After abandoning its assigned climb site, a profiled bot does not fall back onto the site a
// teammate is assigned to. With only the teammate's site left it climbs nowhere; with a free
// third site it climbs there.
#[test]
fn climb_fallback_skips_the_site_a_teammate_is_assigned_to() {
    for with_z in [false, true] {
        let mut g = Game::new(climbs(with_z), 42, None).unwrap();
        let mut goals = Vec::new();
        while !g.done() {
            step(&mut g, Input::default());
            if let Some(o) = objective(&g, 1) {
                if goals.last() != Some(&o) {
                    goals.push(o);
                }
            }
        }
        audit(&g);
        let abandoned = g.snapshot().robots[1].driver.clone().unwrap();
        assert_eq!(
            goals.first().map(String::as_str),
            Some("Station Y"),
            "{goals:?}"
        );
        assert!(
            !goals.iter().any(|o| o == "Station X"),
            "z {with_z}: {goals:?} {abandoned:?}"
        );
        // Robot 0 climbs its own site either way.
        assert_eq!(
            g.ledger
                .iter()
                .filter(|e| e.kind == "Climb X" && e.robot == Some(0))
                .count(),
            1,
            "{:?}",
            g.ledger
        );
        let robot1_climbs = g
            .ledger
            .iter()
            .filter(|e| e.kind.starts_with("Climb ") && e.robot == Some(1) && e.delta > 0)
            .map(|e| e.kind.clone())
            .collect::<Vec<_>>();
        if with_z {
            assert!(goals.iter().any(|o| o == "Station Z"), "{goals:?}");
            assert_eq!(robot1_climbs, ["Climb Z"]);
        } else {
            assert!(robot1_climbs.is_empty(), "{robot1_climbs:?}");
        }
    }
}

// A hook that reaches only 7.5 cm past the bumper still finishes its climb: the robot is held
// inside the arm's reach, not at the usual half length plus 12 cm.
#[test]
fn a_short_reach_climber_stays_on_the_bar_it_took() {
    let mut s = climbs(false);
    s.id = "synthetic-climb-short-reach".into();
    s.blocks.clear();
    let mut sites = s.stations.take().unwrap();
    sites.truncate(1);
    s.stations = Some(sites);
    s.robots.truncate(1);
    let half = s.robots[0].profile.size[0] / 2.;
    s.robots[0].arm.as_mut().unwrap().reach = half + 0.075;
    s.validate().unwrap();
    let mut g = Game::new(s, 42, None).unwrap();
    while !g.done() {
        step(&mut g, Input::default());
    }
    audit(&g);
    let climbs = g.ledger.iter().filter(|e| e.kind == "Climb X").count();
    assert_eq!(climbs, 1, "{:?}", g.snapshot().robots[0].pose.pos);
}

// B2 starts within reach of X, the site B1 is assigned, on its way to its own site W. It leaves
// X to B1 and climbs W.
#[test]
fn a_bot_passing_a_teammates_climb_site_does_not_take_it() {
    let mut s = climbs(false);
    s.id = "synthetic-climb-passing".into();
    s.blocks.clear();
    let mut sites = s.stations.take().unwrap();
    sites[1].id = "W".into();
    sites[1].center = [3., 3.6, 0.8];
    s.stations = Some(sites);
    s.robots[1].start = [2.4, 1.6, 0.];
    s.robots[1].driver = None;
    s.validate().unwrap();
    let mut g = Game::new(s, 42, None).unwrap();
    while !g.done() {
        step(&mut g, Input::default());
    }
    audit(&g);
    let climbs: Vec<_> = (g.ledger.iter())
        .filter(|e| e.kind.starts_with("Climb ") && e.delta > 0)
        .map(|e| (e.kind.as_str(), e.robot))
        .collect();
    assert_eq!(climbs.len(), 2, "{climbs:?}");
    assert!(climbs.contains(&("Climb X", Some(0))) && climbs.contains(&("Climb W", Some(1))));
}

// A rung between two posts closer together than the chassis is wide can only be worked from in
// front. A bot arriving from the side stands there, not against a post out of its arm's reach.
#[test]
fn a_climber_arriving_beside_the_posts_stands_where_its_chassis_fits() {
    let mut s = range();
    s.id = "synthetic-climb-posts".into();
    s.field = [12., 9.];
    let post = |id: &str, y: f32| -> Block {
        serde_json::from_value(json!({"id": id, "center": [6., y, 0.9],
            "size": [0.1, 0.1, 1.8], "pitch": 0.0}))
        .unwrap()
    };
    s.blocks = vec![post("post-s", 4.2), post("post-n", 4.8)];
    s.piece.spawns.clear();
    s.targets.clear();
    s.phases[0].ticks = 2000;
    s.stations = Some(vec![serde_json::from_value(
        json!({"id": "X", "kind": "Climb",
        "side": 0, "center": [6., 4.5, 0.8], "tolerance": 0.4, "lift": 0.45, "points": 9,
        "phases": ["practice"]}),
    )
    .unwrap()]);
    let r = &mut s.robots[0];
    r.start = [6., 7.5, -std::f32::consts::FRAC_PI_2];
    r.preload = 0;
    r.arm = Some(Arm {
        reach: 0.6,
        height: 1.5,
        lift: 0.7,
        ticks: 60,
        stroke: None,
        place_ticks: None,
    });
    r.bot = bot(8);
    s.validate().unwrap();
    let mut g = Game::new(s, 42, None).unwrap();
    while !g.done() {
        step(&mut g, Input::default());
    }
    audit(&g);
    let climbs = g.ledger.iter().filter(|e| e.kind == "Climb X").count();
    assert_eq!(climbs, 1, "{:?}", g.snapshot().robots[0].pose.pos);
}

/// Synthetic range floor with a declared penalty box around the shooting stand-off on the
/// direct line to the goal (the goal is 2.85 m beyond it). `driver` profiles robot 0.
fn standoff_zone(driver: Option<Value>, declared: bool) -> Season {
    let mut s = range();
    s.id = "synthetic-standoff-zone".into();
    s.field = [10., 8.];
    s.targets[0].center = [7., 4., 1.];
    s.blocks.clear();
    s.piece.spawns.clear();
    s.phases[0].ticks = 1500;
    s.rules = Some(
        serde_json::from_value(
            json!([{"id": "foul", "on": "RobotEnter", "source": "Exercise 1",
            "when": {"All": [{"Side": 0}, {"Overlaps": {"min": [3.4, 2.6, 0], "max": [4.9, 5.4, 3]}}]},
            "effects": [{"OpponentAward": 5}]}]),
        )
        .unwrap(),
    );
    if declared {
        s.bot_avoid = serde_json::from_value(json!([{"rule": "foul", "side": 0}])).unwrap();
    }
    let r = &mut s.robots[0];
    r.start = [1., 4., 0.];
    r.preload = 3;
    r.bot = bot(8);
    r.driver = driver.map(|v| self::driver(v).unwrap());
    s.validate().unwrap();
    s
}
fn play(s: Season, seed: u32) -> Game {
    let mut g = Game::new(s, seed, None).unwrap();
    while !g.done() {
        step(&mut g, Input::default());
    }
    audit(&g);
    g
}

// A target whose stand-off on the bearing lies in a declared zone: the legacy bot (and, before
// this stage, a profiled one) holds at the zone boundary and never shoots. A profiled bot
// takes the nearest free firing pose at the same range, never enters the zone, and scores.
#[test]
fn a_profiled_bot_shoots_from_a_free_pose_when_its_stand_off_is_in_a_zone() {
    let legacy = play(standoff_zone(None, true), 42);
    assert_eq!(count(&legacy, "Rule foul"), 0);
    assert_eq!(count(&legacy, "Release"), 0, "{:?}", legacy.ledger);
    let profiled = play(standoff_zone(Some(json!({"risk": 0.5})), true), 42);
    assert_eq!(count(&profiled, "Rule foul"), 0, "{:?}", profiled.ledger);
    assert_eq!(count(&profiled, "Release"), 3, "{:?}", profiled.ledger);
    assert!(
        count(&profiled, "Entry basket") >= 2,
        "{:?}",
        profiled.ledger
    );
    // Undeclared, the zone is not a navigation constraint: the same profile shoots from the
    // bearing stand-off and fouls on the way.
    let undeclared = play(standoff_zone(Some(json!({"risk": 0.5})), false), 42);
    assert!(count(&undeclared, "Rule foul") > 0);
}

/// Synthetic 10 m × 10 m floor with two goals and a declared penalty box over everything from
/// x = 2.5 m: `basket` (5, 4) is 4 m from the robot's start (1, 4) and every firing pose at its
/// 2.85 m stand-off lies in the closed band (the box grows by about 0.64 m, to x ≈ 1.86, and
/// the stand-off ring reaches only x = 2.15); `hoop` (1, 9.2) is 5.2 m away and its bearing
/// stand-off (1, 6.35) is free. With `hoop_open` false `hoop` is moved into the box as well.
fn no_free_pose(driver: Option<Value>, hoop_open: bool) -> Season {
    let mut s = range();
    s.id = "synthetic-no-free-pose".into();
    s.field = [10., 10.];
    s.blocks.clear();
    s.piece.spawns.clear();
    s.phases[0].ticks = 1500;
    s.targets[0].center = [5., 4., 1.];
    let mut hoop = s.targets[0].clone();
    hoop.id = "hoop".into();
    hoop.center = if hoop_open {
        [1., 9.2, 1.]
    } else {
        [6.5, 9., 1.]
    };
    s.targets.push(hoop);
    s.rules = Some(
        serde_json::from_value(
            json!([{"id": "foul", "on": "RobotEnter", "source": "Exercise 1",
            "when": {"All": [{"Side": 0}, {"Overlaps": {"min": [2.5, 0, 0], "max": [10, 10, 3]}}]},
            "effects": [{"OpponentAward": 5}]}]),
        )
        .unwrap(),
    );
    s.bot_avoid = serde_json::from_value(json!([{"rule": "foul", "side": 0}])).unwrap();
    let r = &mut s.robots[0];
    r.start = [1., 4., 0.];
    r.preload = 3;
    r.bot = bot(8);
    r.driver = driver.map(|v| self::driver(v).unwrap());
    s.validate().unwrap();
    s
}

// A target with no free firing pose at its stand-off range is not chosen by a profiled bot:
// it shoots at the farther goal that has one, and never enters the zone. The legacy bot picks
// the nearer, unworkable goal and never shoots. With no workable goal at all the profiled bot
// does not shoot and still never enters the zone.
#[test]
fn a_profiled_bot_skips_a_target_with_no_free_firing_pose() {
    let legacy = play(no_free_pose(None, true), 42);
    assert_eq!(count(&legacy, "Rule foul"), 0, "{:?}", legacy.ledger);
    assert_eq!(count(&legacy, "Release"), 0, "{:?}", legacy.ledger);
    let profiled = play(no_free_pose(Some(json!({"risk": 0.5})), true), 42);
    assert_eq!(count(&profiled, "Rule foul"), 0, "{:?}", profiled.ledger);
    assert_eq!(count(&profiled, "Release"), 3, "{:?}", profiled.ledger);
    assert!(count(&profiled, "Entry hoop") >= 1, "{:?}", profiled.ledger);
    assert_eq!(count(&profiled, "Entry basket"), 0, "{:?}", profiled.ledger);
    assert!(
        stays_out_of_zone(&no_free_pose(Some(json!({"risk": 0.5})), true)),
        "entered the closed band"
    );
    let nowhere = play(no_free_pose(Some(json!({"risk": 0.5})), false), 42);
    assert_eq!(count(&nowhere, "Rule foul"), 0, "{:?}", nowhere.ledger);
    assert_eq!(count(&nowhere, "Release"), 0, "{:?}", nowhere.ledger);
}
/// Runs the match and checks that robot 0's centre never comes within 0.36 m (its half width)
/// of the box edge x = 2.5 m on any tick.
fn stays_out_of_zone(s: &Season) -> bool {
    let mut g = Game::new(s.clone(), 42, None).unwrap();
    while !g.done() {
        step(&mut g, Input::default());
        if g.snapshot().robots[0].pose.pos[0] > 2.5 - 0.36 {
            return false;
        }
    }
    true
}

/// Synthetic defence floor: robot 0 (side 0) defends, robot 1 (side 1, no mechanisms) stands
/// still at (6, 4), so the defence point is (4.32, 4) (72% of the way from the own wall). A
/// declared penalty box covers that point.
fn defence(driver: Option<Value>) -> Season {
    let mut s = range();
    s.id = "synthetic-defence-zone".into();
    s.field = [10., 8.];
    s.blocks.clear();
    s.piece.spawns.clear();
    s.targets[0].center = [9., 7., 1.];
    s.phases[0].ticks = 800;
    s.rules = Some(
        serde_json::from_value(
            json!([{"id": "foul", "on": "RobotEnter", "source": "Exercise 1",
            "when": {"All": [{"Side": 0}, {"Overlaps": {"min": [3.8, 3.5, 0], "max": [4.8, 4.5, 3]}}]},
            "effects": [{"OpponentAward": 5}]}]),
        )
        .unwrap(),
    );
    s.bot_avoid = serde_json::from_value(json!([{"rule": "foul", "side": 0}])).unwrap();
    let mut post = s.robots[0].clone();
    let r = &mut s.robots[0];
    r.start = [1., 4., 0.];
    r.preload = 0;
    r.bot = Some(Bot {
        role: Role::Defender,
        speed_scale: 0.9,
        reaction_ticks: 8,
        steering_noise: 0.0,
    });
    r.driver = driver.map(|v| self::driver(v).unwrap());
    post.id = "R1".into();
    post.side = 1;
    post.start = [6., 4., std::f32::consts::PI];
    post.preload = 0;
    post.equipment = Some(
        serde_json::from_value(json!({"intake": false, "shooter": false, "place": false,
            "climb": false, "intake_edge": "Front", "intake_width": null, "transfer_ticks": 0,
            "elevation_spread": 0.0}))
        .unwrap(),
    );
    s.robots.push(post);
    s.validate().unwrap();
    s
}

// A defence point inside a declared zone. Checked, no engine change: grid steering already
// stops a legacy or profiled defender at the reachable cell nearest the point, outside the
// zone. This pins that no foul occurs and that it still defends close to the point.
#[test]
fn a_defender_holds_outside_a_declared_zone() {
    for d in [None, Some(json!({"risk": 0.5}))] {
        let g = play(defence(d.clone()), 42);
        assert_eq!(count(&g, "Rule foul"), 0, "{d:?}");
        let at = g.snapshot().robots[0].pose.pos;
        let off = (at[0] - 4.32).hypot(at[1] - 4.);
        // The footprint (half width 0.36 m) is outside the box, so at least 0.5 + 0.36 m from
        // the point; the grown zone band ends 0.64 m outside the box plus a 0.24 m cell.
        assert!((0.86..2.0).contains(&off), "{d:?}: {at:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// 3. Full-fidelity arena: determinism, conservation and the speed benchmark.

const PRESET_IDS: [&str; 3] = ["developing", "experienced", "elite"];

fn arena() -> Season {
    serde_json::from_str(ARENA).unwrap()
}
/// Every reliability field, with failure chances well above anything plausible so every
/// failure path runs often. Synthetic, not a claim about any mechanism.
fn every_reliability() -> Option<Reliability> {
    rel(json!({
        "intake_success": 0.7, "intake_retry_ticks": 10,
        "transfer_delay": {"Uniform": {"min": 0.0, "max": 12.0}},
        "jam_chance": 0.15,
        "jam_ticks": {"Normal": {"mean": 40.0, "sd": 15.0, "min": 5.0, "max": 100.0}},
        "shot_speed_sd": 0.03, "shot_yaw_sd": 0.02,
        "place_success": 0.5, "arm_delay": {"Uniform": {"min": 0.0, "max": 20.0}},
        "climb_success": 0.5, "recovery_ticks": 25
    }))
}
/// Force-model drivetrain migrated from the robot's legacy profile (`max_force = accel × mass`)
/// with a force line, braking, yaw limit and short response delays. Synthetic.
fn force_model(r: &Robot) -> Drivetrain {
    let p = &r.profile;
    serde_json::from_value(json!({
        "max_force": p.accel * p.mass,
        "free_speed": (p.speed * 1.3).min(20.),
        "brake_decel": (p.accel * 1.5).min(30.),
        "yaw_accel": 10.0,
        "response_ticks": 2,
        "yaw_response_ticks": 2
    }))
    .unwrap()
}
/// The bundled (uncalibrated) driver preset `id` applied to a robot's bot and driver.
fn apply_preset(r: &mut Robot, id: &str) {
    let all: Value = serde_json::from_str(PRESETS).unwrap();
    assert_eq!(all["provenance"], "Uncalibrated");
    let p = all["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap();
    let b = r.bot.as_mut().expect("arena robots are bots");
    b.speed_scale = p["bot"]["speed_scale"].as_f64().unwrap() as f32;
    b.reaction_ticks = p["bot"]["reaction_ticks"].as_u64().unwrap() as u32;
    b.steering_noise = p["bot"]["steering_noise"].as_f64().unwrap() as f32;
    r.driver = driver(p["driver"].clone());
}
/// Which fidelity features `arena_variant` adds.
#[derive(Clone, Copy)]
struct Features {
    drivetrain: bool,
    reliability: bool,
    driver: bool,
}
const FULL: Features = Features {
    drivetrain: true,
    reliability: true,
    driver: true,
};
/// SYNTHETIC: `seasons/arena.json` (a synthetic six-robot test game) with fidelity fields added
/// to every robot. Full fidelity: force-model drivetrain, every reliability field, the three
/// bundled driver presets in turn (robot k gets preset k mod 3), a 20-tick shooter spin-up, a
/// slightly worn carpet and piece damping. Not an FRC season and not calibrated.
fn arena_variant(f: Features) -> Season {
    let mut s = arena();
    s.id = "synthetic-arena-fidelity".into();
    if f.drivetrain {
        s.surface_grip = Some(0.95);
        s.piece.linear_damping = Some(0.05);
        s.piece.angular_damping = Some(1.5);
    }
    for (k, r) in s.robots.iter_mut().enumerate() {
        if f.drivetrain {
            r.drivetrain = Some(force_model(r));
            if let Some(e) = r.equipment.as_mut().filter(|e| e.shooter) {
                e.spinup_ticks = Some(20);
            }
        }
        if f.reliability {
            r.reliability = every_reliability();
        }
        if f.driver {
            apply_preset(r, PRESET_IDS[k % 3]);
        }
    }
    s.validate().unwrap();
    s
}
fn full_fidelity() -> Season {
    arena_variant(FULL)
}
/// One whole unattended match: ledger bytes and final snapshot bytes.
fn replay(s: Season, seed: u32) -> (Vec<u8>, Vec<u8>) {
    let g = play(s, seed);
    (
        serde_json::to_vec(&g.ledger).unwrap(),
        serde_json::to_vec(&g.snapshot()).unwrap(),
    )
}

// Identical configuration and seed give an identical ledger and final snapshot, byte for byte:
// twice in a row in this process and twice concurrently on two threads.
#[test]
fn the_full_fidelity_arena_replays_byte_for_byte_in_sequence_and_in_parallel() {
    let s = full_fidelity();
    assert!(s.robots.iter().all(|r| r.uncertain()));
    let first = replay(s.clone(), 42);
    let second = replay(s.clone(), 42);
    assert!(first.0 == second.0, "sequential ledgers differ");
    assert!(first.1 == second.1, "sequential snapshots differ");
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| replay(s.clone(), 42));
        let b = scope.spawn(|| replay(s.clone(), 42));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert!(a.0 == first.0 && b.0 == first.0, "parallel ledgers differ");
    assert!(
        a.1 == first.1 && b.1 == first.1,
        "parallel snapshots differ"
    );
    // And the seed matters.
    assert!(replay(s, 43).0 != first.0);
    println!(
        "full-fidelity arena seed 42: ledger {} bytes, sha256 {}",
        first.0.len(),
        hash(&first.0)
    );
}

// The six-robot full-fidelity match conserves every piece on every tick (checked by `step`)
// over five seeds, runs to the end without a fault, scores only through credit events, keeps
// the piece count, and actually exercises every failure path and every robot's profile.
#[test]
fn the_full_fidelity_arena_conserves_pieces_on_every_tick_over_five_seeds() {
    let mut failures = [0usize; 4];
    for seed in 1..=5 {
        let mut g = Game::new(full_fidelity(), seed, None).unwrap();
        let pieces = g.snapshot().pieces.len();
        while !g.done() {
            step(&mut g, Input::default());
        }
        audit(&g);
        let snap = g.snapshot();
        assert_eq!(snap.pieces.len(), pieces, "seed {seed}");
        assert_eq!(g.tick, g.season.phases.iter().map(|p| p.ticks).sum::<u32>());
        assert!(snap.robots.iter().all(|r| r.driver.is_some()));
        for (n, kind) in ["Intake miss", "Feed jam", "Placement failed", "Climb slip"]
            .iter()
            .enumerate()
        {
            failures[n] += g.ledger.iter().filter(|e| e.kind == *kind).count();
        }
        assert!(count(&g, "Entry ") > 0, "seed {seed}");
    }
    println!("failures over seeds 1-5 (miss, jam, place, climb): {failures:?}");
    assert!(failures.iter().all(|n| *n > 0), "{failures:?}");
}

/// Wall-clock speed of whole unattended matches on one thread: median over `runs` matches of
/// the same seed. Returns (ticks per match, median ticks/s, min, max).
fn speed(s: &Season, seed: u32, runs: usize) -> (u32, f64, f64, f64) {
    let mut rates = Vec::new();
    let mut ticks = 0;
    for _ in 0..runs {
        let mut g = Game::new(s.clone(), seed, None).unwrap();
        let start = std::time::Instant::now();
        while !g.done() {
            g.step(Input::default());
        }
        let wall = start.elapsed().as_secs_f64();
        ticks = g.tick;
        rates.push(g.tick as f64 / wall);
    }
    rates.sort_by(f64::total_cmp);
    (ticks, rates[runs / 2], rates[0], rates[runs - 1])
}
/// Mean number of free (dynamic) pieces over a match, sampled every 50 ticks in a separate,
/// untimed run: the main workload driver of the physics step.
fn mean_free(s: &Season, seed: u32) -> f64 {
    let mut g = Game::new(s.clone(), seed, None).unwrap();
    let (mut sum, mut n) = (0usize, 0usize);
    while !g.done() {
        if g.tick.is_multiple_of(50) {
            sum += g.snapshot().free;
            n += 1;
        }
        g.step(Input::default());
    }
    sum as f64 / n as f64
}

// Benchmark, run on demand by tools/bench_fidelity.sh:
// `cargo test --release --locked -p frc-sim --test fidelity_polish -- --ignored --nocapture bench_`
// FIELDLAB_BENCH_RUNS sets the runs per row (default 5). FIELDLAB_BENCH_OUT, when set, is a
// directory the synthetic full-fidelity arena definition is written to for the CLI.
#[test]
#[ignore = "benchmark, run on demand by tools/bench_fidelity.sh"]
fn bench_simulation_speed() {
    let runs: usize = std::env::var("FIELDLAB_BENCH_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5)
        .max(1);
    if let Ok(dir) = std::env::var("FIELDLAB_BENCH_OUT") {
        let path = std::path::Path::new(&dir).join("arena-full-fidelity.json");
        std::fs::write(&path, serde_json::to_vec_pretty(&full_fidelity()).unwrap()).unwrap();
        println!("wrote {}", path.display());
    }
    let bundled = ["range", "relay", "slots", "sorting", "stack"].map(|id| {
        let text =
            std::fs::read_to_string(format!("{}/seasons/{id}.json", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
        (
            format!("{id} (legacy)"),
            serde_json::from_str::<Season>(&text).unwrap(),
        )
    });
    let none = Features {
        drivetrain: false,
        reliability: false,
        driver: false,
    };
    let mut rows: Vec<(String, Season)> = bundled.into_iter().collect();
    rows.push(("arena (legacy)".into(), arena()));
    // Every reliability field at its cannot-fail value: the hooks and draws run, the match is
    // the legacy one (checked here), so this row isolates their cost.
    let mut certain = arena();
    for r in &mut certain.robots {
        r.reliability = rel(json!({
            "intake_success": 1.0, "intake_retry_ticks": 0,
            "transfer_delay": {"Fixed": {"value": 0.0}},
            "jam_chance": 0.0, "jam_ticks": {"Fixed": {"value": 1.0}},
            "shot_speed_sd": 0.0, "shot_yaw_sd": 0.0,
            "place_success": 1.0, "arm_delay": {"Fixed": {"value": 0.0}},
            "climb_success": 1.0, "recovery_ticks": 0
        }));
    }
    assert_eq!(play(certain.clone(), 42).ledger, play(arena(), 42).ledger);
    rows.push(("arena + certain reliability (legacy match)".into(), certain));
    rows.push((
        "arena + drivetrain".into(),
        arena_variant(Features {
            drivetrain: true,
            ..none
        }),
    ));
    rows.push((
        "arena + reliability".into(),
        arena_variant(Features {
            reliability: true,
            ..none
        }),
    ));
    rows.push((
        "arena + driver presets".into(),
        arena_variant(Features {
            driver: true,
            ..none
        }),
    ));
    rows.push(("arena full fidelity".into(), full_fidelity()));
    // The season-level fields the drivetrain variant adds (surface grip, piece damping), on
    // their own and removed from the full variant: separates their effect on the piece
    // simulation from the cost of the per-robot hooks.
    let mut floor = arena();
    floor.surface_grip = Some(0.95);
    floor.piece.linear_damping = Some(0.05);
    floor.piece.angular_damping = Some(1.5);
    rows.push(("arena + surface grip and piece damping only".into(), floor));
    let mut undamped = full_fidelity();
    undamped.surface_grip = None;
    undamped.piece.linear_damping = None;
    undamped.piece.angular_damping = None;
    rows.push((
        "arena full fidelity without surface grip and piece damping".into(),
        undamped,
    ));
    println!("| Season, seed 42 | Ticks | Median ticks/s | Min | Max | Simulated s per wall s | Mean free pieces |");
    println!("|---|---|---|---|---|---|---|");
    for (name, s) in rows {
        let (ticks, median, lo, hi) = speed(&s, 42, runs);
        println!(
            "| {name} | {ticks} | {median:.0} | {lo:.0} | {hi:.0} | {:.1} | {:.1} |",
            median * frc_sim::DT as f64,
            mean_free(&s, 42)
        );
    }
}

// ---------------------------------------------------------------------------------------------
// 4. Controller-delay figures for docs/fidelity/drivetrain-physics.md section 6, re-measured
// after the driver stage's loop-gain limit (driver::gain). Run on demand:
// `cargo test --release --locked -p frc-sim --test fidelity_polish -- --ignored --nocapture measure_`

/// Force-model drivetrain (`max_force` 312 N = accel 6 × mass 52, the range robot) with both
/// response delays set to `delay` ticks.
fn delayed(delay: u32) -> Option<Drivetrain> {
    Some(
        serde_json::from_value(json!({"max_force": 312.0, "response_ticks": delay,
            "yaw_response_ticks": delay}))
        .unwrap(),
    )
}

#[test]
#[ignore = "measurement for the notes, run on demand"]
fn measure_controller_delay_figures() {
    // Authored 1.5 rad turn on the spot (an Auto route whose only waypoint is the start).
    for delay in [0, 10, 20, 30, 40, 50] {
        let mut s = range();
        s.blocks.clear();
        s.piece.spawns.clear();
        s.phases[0].control = Control::Auto;
        s.phases[0].ticks = 900;
        let r = &mut s.robots[0];
        r.start = [3., 2.5, 0.];
        r.drivetrain = delayed(delay);
        r.route = vec![Waypoint {
            x: 3.,
            y: 2.5,
            heading: 1.5,
            speed: 2.,
            wait: 850,
            action: Action::Idle,
        }];
        let mut g = Game::new(s, 42, None).unwrap();
        let trace: Vec<f32> = (0..850)
            .map(|_| {
                step(&mut g, Input::default());
                let h = g.snapshot().robots[0].pose.heading;
                h.sin().atan2(h.cos())
            })
            .collect();
        let peak = trace.iter().cloned().fold(f32::MIN, f32::max);
        let settle = trace
            .iter()
            .rposition(|h| (h - 1.5).abs() > 0.02)
            .map_or(0, |k| k + 1);
        let tail = trace[650..]
            .iter()
            .fold(0f32, |a, h| a.max((h - 1.5).abs()));
        println!(
            "authored turn, delay {delay}/{delay}: peak heading {peak:.3} rad, settled (0.02 rad) at tick {settle}, max |error| after 6.5 s {tail:.4}"
        );
    }
    // A legacy bot (no driver profile) on the range exercise: first release tick.
    // Reaction 10 reproduces the 0-delay figure (tick 200) the drivetrain stage quoted.
    for delay in [0, 30, 50] {
        let mut s = range();
        s.robots[0].bot = bot(10);
        s.robots[0].drivetrain = delayed(delay);
        let g = play(s, 42);
        let first = g
            .ledger
            .iter()
            .find(|e| e.kind == "Release")
            .map(|e| e.tick);
        println!(
            "range bot (reaction 10, speed_scale 0.9), delay {delay}/{delay}: first release {first:?}, entries {}",
            count(&g, "Entry ")
        );
    }
}
