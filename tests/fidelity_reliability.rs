//! Seeded mechanism reliability and variability (docs/FIDELITY_SPEC.md 2.2 and 3,
//! docs/fidelity/reliability.md).
//!
//! Every fixture here is SYNTHETIC: the bundled `seasons/*.json` exercises, an empty floor built
//! from `seasons/range.json`, and stations, robots and a six-robot match assembled in code.
//! Nothing is a claim about a real robot or a real game.
//!
//! Expectations are derived next to the assertion: exact tick arithmetic from the configured
//! durations, the documented draw `random::…(seed, stream, robot, attempt)` evaluated by the
//! test itself, or a sampling interval computed from the configured probability or deviation.
//! No number is read back from the engine and pinned.
//!
//! Every tick of every test checks piece conservation, and every test ends with `audit`: the
//! score equals the sum of ledger deltas, and no failure event carries points.
use frc_sim::{
    model::*,
    package::hash,
    sim::{random, *},
    DT,
};
use serde_json::{json, Value};

const SEASONS: [(&str, &str); 5] = [
    ("range", include_str!("../seasons/range.json")),
    ("relay", include_str!("../seasons/relay.json")),
    ("slots", include_str!("../seasons/slots.json")),
    ("sorting", include_str!("../seasons/sorting.json")),
    ("stack", include_str!("../seasons/stack.json")),
];
const FAILURES: [&str; 4] = ["Intake miss", "Feed jam", "Placement failed", "Climb slip"];
/// Two-sided 99.9% point of the standard normal.
const Z999: f64 = 3.2905;

fn season(name: &str) -> Season {
    let text = SEASONS.iter().find(|(n, _)| *n == name).unwrap().1;
    serde_json::from_str(text).unwrap()
}
fn range() -> Season {
    season("range")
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
/// Every field present at the value that can never fail, delay or scatter.
fn certain() -> Option<Reliability> {
    rel(json!({
        "intake_success": 1.0, "intake_retry_ticks": 0,
        "transfer_delay": {"Fixed": {"value": 0.0}},
        "jam_chance": 0.0, "jam_ticks": {"Fixed": {"value": 1.0}},
        "shot_speed_sd": 0.0, "shot_yaw_sd": 0.0,
        "place_success": 1.0, "arm_delay": {"Fixed": {"value": 0.0}},
        "climb_success": 1.0, "recovery_ticks": 0
    }))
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
/// Points only ever come from ledger events, and never from a failure.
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
        if FAILURES.contains(&e.kind.as_str()) {
            assert_eq!(e.delta, 0, "{e:?}");
            assert!(e.robot.is_some(), "{e:?}");
        }
    }
}
fn ledger_hash(g: &Game) -> String {
    hash(&serde_json::to_vec(&g.ledger).unwrap())
}
/// A whole unattended match: ledger hash and final snapshot JSON.
fn play(s: Season, seed: u32) -> (String, String, Game) {
    let mut g = Game::new(s, seed, None).unwrap();
    while !g.done() {
        step(&mut g, Input::default());
    }
    audit(&g);
    (
        ledger_hash(&g),
        serde_json::to_string(&g.snapshot()).unwrap(),
        g,
    )
}
fn ticks_of(g: &Game, kind: &str) -> Vec<u32> {
    g.ledger
        .iter()
        .filter(|e| e.kind == kind)
        .map(|e| e.tick)
        .collect()
}
fn count(g: &Game, kind: &str) -> usize {
    g.ledger.iter().filter(|e| e.kind == kind).count()
}
fn held(cmd: fn(&mut Input)) -> Input {
    let mut input = Input::default();
    cmd(&mut input);
    input
}

// (a) A robot without `reliability`, one with an empty block and one whose every field is set
// to its cannot-fail value replay the bundled seasons identically. The empty block also leaves
// the snapshot JSON byte-identical; the cannot-fail block only adds its two status fields.
#[test]
fn absent_empty_and_certain_reliability_replay_the_bundled_seasons_exactly() {
    for (name, _) in SEASONS {
        let base = season(name);
        let (ledger, snapshot, _) = play(base.clone(), 42);
        let mut empty = base.clone();
        for r in &mut empty.robots {
            r.reliability = rel(json!({}));
            assert!(r.uncertain());
        }
        let (l, s, _) = play(empty, 42);
        assert_eq!(l, ledger, "{name}: empty reliability moved the ledger");
        assert_eq!(s, snapshot, "{name}: empty reliability moved the snapshot");
        let mut sure = base.clone();
        for r in &mut sure.robots {
            r.reliability = certain();
        }
        let (l, s, g) = play(sure, 42);
        assert_eq!(l, ledger, "{name}: certain reliability moved the ledger");
        assert!(FAILURES.iter().all(|k| count(&g, k) == 0));
        // Same state; the snapshot only gains the two mechanism status fields, both at rest.
        let mut with: Value = serde_json::from_str(&s).unwrap();
        for robot in with["robots"].as_array_mut().unwrap() {
            let fields = robot.as_object_mut().unwrap();
            assert_eq!(fields.remove("jam_remaining"), Some(json!(0)));
            assert_eq!(fields.remove("recovery_remaining"), Some(json!(0)));
        }
        assert_eq!(with, serde_json::from_str::<Value>(&snapshot).unwrap());
        assert!(!snapshot.contains("jam_remaining") && !snapshot.contains("recovery_remaining"));
        assert!(!base.robots[0].uncertain());
    }
}

/// Sandbox on the empty floor with the intake held. A fresh piece is dropped into the intake
/// zone of each listed robot whenever its spot is free, so the intake always has work.
struct Feeder {
    game: Game,
    spots: Vec<V>,
}
/// Centre of the feed spot: 0.15 m ahead of the front edge, inside the 0.28 m intake depth.
fn spot(r: &Robot) -> V {
    [r.start[0] + r.profile.size[0] / 2. + 0.15, r.start[1], 0.12]
}
fn feeder(seed: u32, edit: impl FnOnce(&mut Season)) -> Feeder {
    let mut s = arena();
    s.robots[0].profile.capacity = 200;
    edit(&mut s);
    let spots = s.robots.iter().map(spot).collect();
    let mut game = Game::new(s, seed, Some(0)).unwrap();
    game.sandbox().unwrap();
    run(&mut game, 50, Input::default());
    Feeder { game, spots }
}
impl Feeder {
    fn tick(&mut self, cmd: Input) {
        for at in &self.spots {
            // Refused while the previous piece still occupies the spot.
            let _ = self.game.spawn(*at);
        }
        step(&mut self.game, cmd);
    }
    /// Outcomes of robot `i`'s intake attempts in order: true for a pickup, false for a miss.
    fn attempts(&self, i: usize) -> Vec<bool> {
        self.game
            .ledger
            .iter()
            .filter(|e| e.robot == Some(i) && (e.kind == "Pickup" || e.kind == "Intake miss"))
            .map(|e| e.kind == "Pickup")
            .collect()
    }
}
fn intake() -> Input {
    held(|c| c.intake = true)
}

// (b) intake_success 0: nothing is ever acquired, every attempt is logged as a miss, and the
// missed piece stays a free body that is pushed off the intake edge.
#[test]
fn an_intake_that_always_misses_acquires_nothing_and_leaves_the_piece_free() {
    // pickup_ticks 15 + intake_retry_ticks 7 + recovery_ticks 5: 27 ticks between attempts.
    let mut f = feeder(42, |s| {
        s.robots[0].reliability = rel(json!({
            "intake_success": 0.0, "intake_retry_ticks": 7, "recovery_ticks": 5
        }));
    });
    f.tick(intake());
    let first = f.game.ledger.last().unwrap().clone();
    assert_eq!(first.kind, "Intake miss");
    assert_eq!(first.robot, Some(0));
    let id = first.piece.unwrap();
    let at = f.game.snapshot().pieces[id].expect("a missed piece stays on the field");
    // The cooldown is visible to a UI through the existing pickup timer.
    assert_eq!(f.game.snapshot().robots[0].pickup_remaining, 27 - 1);
    for _ in 0..9 {
        f.tick(intake());
    }
    // One impulse of at most NUDGE = 0.5 m/s straight off the front edge (+X here): ten ticks
    // later the piece has moved forward, by no more than 0.5 × 0.1 s. A sphere pushed through
    // its centre keeps 5/7 of that speed once it rolls, so it covers well over 2 cm.
    let later = f.game.snapshot().pieces[id].unwrap();
    let moved = later[0] - at[0];
    let limit = reliability::NUDGE * 10. * DT + 1e-3;
    assert!(moved > 0.02 && moved <= limit, "moved {moved}");
    assert!((later[1] - at[1]).abs() < 0.01);
    for _ in 0..600 {
        f.tick(intake());
    }
    let snap = f.game.snapshot();
    assert_eq!(count(&f.game, "Pickup"), 0);
    assert!(snap.robots[0].inventory.is_empty());
    let misses = ticks_of(&f.game, "Intake miss");
    assert!(misses.len() >= 10, "{misses:?}");
    // 0.15 m into a 0.37 m deep zone at no more than 0.5 m/s: the piece is still there 27
    // ticks later, so the second attempt comes exactly when the cooldown ends.
    assert_eq!(misses[1] - misses[0], 27);
    assert!(misses.windows(2).all(|w| w[1] - w[0] >= 27), "{misses:?}");
    // Every piece that was ever missed is still a free physical body.
    for e in f.game.ledger.iter().filter(|e| e.kind == "Intake miss") {
        assert!(snap.pieces[e.piece.unwrap()].is_some());
    }
    assert_eq!(snap.free, snap.pieces.len());
    audit(&f.game);
}

// (b) intake_success 1 is the legacy intake; 0.5 follows its stream and a binomial interval.
#[test]
fn intake_success_follows_its_stream_and_the_configured_rate() {
    let script = |reliability: Option<Reliability>| {
        let mut f = feeder(42, |s| {
            s.robots[0].profile.pickup_ticks = 2;
            s.robots[0].reliability = reliability;
        });
        for _ in 0..150 {
            f.tick(intake());
        }
        audit(&f.game);
        ledger_hash(&f.game)
    };
    assert_eq!(script(None), script(rel(json!({"intake_success": 1.0}))));

    // Exactly N attempts at p = 0.5. Hits are binomial(N, p): mean Np, sd sqrt(Np(1-p)).
    // The 99.9% interval is Np ± 3.2905 sd = 150 ± 28.5, so the 200-piece hopper cannot fill
    // inside it and every attempt is a real one.
    const N: usize = 300;
    let p = 0.5_f64;
    for seed in [1, 42, 2026] {
        let mut f = feeder(seed, |s| {
            s.robots[0].profile.pickup_ticks = 2;
            s.robots[0].reliability = rel(json!({"intake_success": p}));
        });
        for _ in 0..4000 {
            if f.attempts(0).len() >= N {
                break;
            }
            f.tick(intake());
        }
        let outcome = f.attempts(0);
        assert!(outcome.len() >= N);
        let outcome = &outcome[..N];
        // The k-th attempt is the k-th draw of this robot's intake stream.
        for (k, hit) in outcome.iter().enumerate() {
            let expected = random::chance(p as f32, seed, random::INTAKE, 0, k as u32);
            assert_eq!(*hit, expected, "seed {seed} attempt {k}");
        }
        let hits = outcome.iter().filter(|h| **h).count() as f64;
        let (mean, sd) = (N as f64 * p, (N as f64 * p * (1. - p)).sqrt());
        println!(
            "seed {seed}: {hits} of {N} acquired, expected {mean} ± {:.1}",
            Z999 * sd
        );
        assert!((hits - mean).abs() <= Z999 * sd, "seed {seed}: {hits}");
        // Each acquired piece is held; each missed one is free or was acquired later.
        let snap = f.game.snapshot();
        for e in f.game.ledger.iter().filter(|e| e.kind == "Intake miss") {
            let piece = e.piece.unwrap();
            assert!(snap.pieces[piece].is_some() || snap.robots[0].inventory.contains(&piece));
        }
        audit(&f.game);
    }
}

// (b) One attempt is one piece. A three-wide intake facing three pieces makes three attempts
// on the same tick, each taking one place of the batch whether it succeeds or not.
#[test]
fn a_wide_intake_makes_one_attempt_per_piece_of_its_batch() {
    for seed in 0..12 {
        let mut s = arena();
        s.robots[0].profile.pickup_batch = Some(3);
        s.robots[0].profile.pickup_ticks = 50;
        s.robots[0].reliability = rel(json!({"intake_success": 0.5, "intake_retry_ticks": 20}));
        let x = 3. + 0.375 + 0.15;
        s.piece.spawns = vec![[x, 9.8, 0.1], [x, 10., 0.1], [x, 10.2, 0.1]];
        let mut g = Game::new(s, seed, Some(0)).unwrap();
        step(&mut g, intake());
        let events: Vec<_> = g.ledger.iter().filter(|e| e.robot == Some(0)).collect();
        assert_eq!(events.len(), 3, "seed {seed}");
        for (k, e) in events.iter().enumerate() {
            assert_eq!(e.piece, Some(k));
            let hit = random::chance(0.5, seed, random::INTAKE, 0, k as u32);
            assert_eq!(e.kind, if hit { "Pickup" } else { "Intake miss" });
        }
        // Any miss in the batch costs the whole intake its retry delay: 50 + 20 ticks.
        let missed = events.iter().any(|e| e.kind == "Intake miss");
        let wait = if missed { 70 } else { 50 };
        assert_eq!(g.snapshot().robots[0].pickup_remaining, wait - 1);
        audit(&g);
    }
}

/// Pieces in a row ahead of a robot that drives over them with intake and fire held, one piece
/// in the hopper at a time and no shooter cooldown to speak of. Each pickup is then released
/// on the first tick its handoff is over.
fn handoffs(seed: u32, edit: impl FnOnce(&mut Robot)) -> Vec<(u32, u32)> {
    let mut s = arena();
    s.piece.spawns = (0..8).map(|k| [5. + k as f32, 10., 0.1]).collect();
    let r = &mut s.robots[0];
    r.profile.capacity = 1;
    r.profile.fire_ticks = 1;
    r.profile.pickup_ticks = 1;
    edit(r);
    let mut g = Game::new(s, seed, Some(0)).unwrap();
    let cmd = Input {
        x: 0.4,
        intake: true,
        fire: true,
        ..Default::default()
    };
    run(&mut g, 1500, cmd);
    audit(&g);
    let mut pairs = Vec::new();
    for (n, e) in g.ledger.iter().enumerate() {
        if e.kind != "Pickup" {
            continue;
        }
        let out = g.ledger[n..]
            .iter()
            .find(|o| o.kind == "Release" && o.piece == e.piece);
        if let Some(out) = out {
            pairs.push((e.tick, out.tick));
        }
    }
    assert!(pairs.len() >= 6, "{pairs:?}");
    pairs
}

// (c) transfer_delay adds its drawn ticks to the handoff, with or without an equipment block.
#[test]
fn transfer_delay_shifts_readiness_by_exactly_the_drawn_ticks() {
    // Legacy: a piece picked up on tick t is released on t + 1, the next actuation.
    for (taken, out) in handoffs(42, |_| {}) {
        assert_eq!(out, taken + 1);
    }
    // Fixed 30 with no equipment block: ready 30 ticks after the pickup, released that tick.
    for (taken, out) in handoffs(42, |r| {
        r.reliability = rel(json!({"transfer_delay": {"Fixed": {"value": 30.0}}}))
    }) {
        assert_eq!(out, taken + 30);
    }
    // It adds to equipment.transfer_ticks: 12 + 30.
    let equipment: Equipment = serde_json::from_value(json!({
        "intake": true, "shooter": true, "place": false, "climb": false,
        "intake_edge": "Front", "intake_width": null,
        "transfer_ticks": 12, "elevation_spread": 0.0
    }))
    .unwrap();
    for (taken, out) in handoffs(42, |r| {
        r.equipment = Some(equipment.clone());
        r.reliability = rel(json!({"transfer_delay": {"Fixed": {"value": 30.0}}}))
    }) {
        assert_eq!(out, taken + 42);
    }
    // Uniform 5..=25: inside the bounds, not constant, and the k-th pickup's delay is the
    // k-th draw of the robot's transfer stream.
    let spread = Variation::Uniform { min: 5., max: 25. };
    for seed in [3, 42] {
        let pairs = handoffs(seed, |r| {
            r.reliability = rel(json!({"transfer_delay": {"Uniform": {"min": 5.0, "max": 25.0}}}))
        });
        let delays: Vec<u32> = pairs.iter().map(|(taken, out)| out - taken).collect();
        for (k, delay) in delays.iter().enumerate() {
            assert!((5..=25).contains(delay));
            let drawn = random::ticks(&spread, seed, random::TRANSFER, 0, k as u32);
            assert_eq!(*delay, drawn, "seed {seed} pickup {k}");
        }
        assert!(delays.iter().any(|d| *d != delays[0]), "{delays:?}");
    }
    // The handoff timer a UI shows counts the drawn ticks down.
    let mut s = arena();
    s.piece.spawns = vec![spot(&s.robots[0])];
    s.robots[0].reliability = rel(json!({"transfer_delay": {"Fixed": {"value": 30.0}}}));
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    step(&mut g, intake());
    assert_eq!(count(&g, "Pickup"), 1);
    assert_eq!(g.snapshot().robots[0].transfer_remaining, 30 - 1);
}

/// A stationary shooter with a full hopper and fire held from tick 0.
fn shooter(seed: u32, preload: usize, edit: impl FnOnce(&mut Robot)) -> Game {
    let mut s = arena();
    let r = &mut s.robots[0];
    r.profile.capacity = preload;
    r.preload = preload;
    edit(r);
    Game::new(s, seed, Some(0)).unwrap()
}
fn fire() -> Input {
    held(|c| c.fire = true)
}
/// Release and jam ticks the documented model predicts: attempt k jams when the k-th draw of
/// the jam stream is below the chance, which blocks every lane for `block` ticks; otherwise
/// the next lane releases and the feed waits that lane's share of `fire_ticks`.
fn feed_timeline(
    seed: u32,
    start: u32,
    shots: usize,
    lanes: u32,
    fire_ticks: u32,
    chance: f32,
    block: impl Fn(u32) -> u32,
) -> (Vec<u32>, Vec<u32>) {
    let (mut releases, mut jams) = (Vec::new(), Vec::new());
    let (mut tick, mut attempt) = (start, 0);
    while releases.len() < shots {
        if random::chance(chance, seed, random::JAM, 0, attempt) {
            jams.push(tick);
            tick += block(attempt);
        } else {
            let lane = releases.len() as u32 % lanes;
            releases.push(tick);
            tick += ((lane + 1) * fire_ticks) / lanes - (lane * fire_ticks) / lanes;
        }
        attempt += 1;
    }
    (releases, jams)
}

// (d) Jams: nothing is released, the piece stays, and the shooter is blocked for exactly
// jam_ticks + recovery_ticks. One lane and three lanes.
#[test]
fn a_jam_blocks_every_lane_for_the_drawn_time_and_keeps_the_piece() {
    for (lanes, seed) in [(1, 42), (1, 7), (3, 42), (3, 11)] {
        let mut g = shooter(seed, 12, |r| {
            r.profile.lanes = Some(lanes);
            r.reliability = rel(json!({
                "jam_chance": 0.5, "jam_ticks": {"Fixed": {"value": 40.0}}, "recovery_ticks": 3
            }));
        });
        // fire_ticks 25; a jam blocks 40 + 3 ticks. The first attempt is on tick 0.
        let (releases, jams) = feed_timeline(seed, 0, 12, lanes, 25, 0.5, |_| 43);
        assert!(!jams.is_empty());
        let y0 = g.snapshot().robots[0].pose.pos[1];
        let mut out = 0;
        for _ in 0..=*releases.last().unwrap() {
            let before = g.snapshot().robots[0].inventory.clone();
            step(&mut g, fire());
            let snap = g.snapshot();
            let last = g.ledger.last().unwrap();
            if last.tick + 1 == g.tick && last.kind == "Feed jam" {
                // The jammed piece is the one at the feed, and it is still there.
                assert_eq!(last.piece, before.front().copied());
                assert_eq!(snap.robots[0].inventory, before);
                assert_eq!(snap.robots[0].jam_remaining, Some(43 - 1));
                assert_eq!(snap.robots[0].fire_remaining, 43 - 1);
            }
            if last.tick + 1 == g.tick && last.kind == "Release" {
                // Lanes keep taking turns across a jam: release n leaves from lane n mod lanes,
                // 2.1 piece radii apart and centred on the outlet.
                let lane = (out % lanes) as f32;
                let offset = (lane - (lanes - 1) as f32 / 2.) * 2.1 * 0.09;
                let y = snap.pieces[last.piece.unwrap()].unwrap()[1];
                assert!((y - y0 - offset).abs() < 0.01, "release {out}: {y}");
                out += 1;
            }
            // Pieces are either in the hopper or released, never anywhere else.
            assert_eq!(snap.robots[0].inventory.len() + count(&g, "Release"), 12);
        }
        assert_eq!(
            ticks_of(&g, "Release"),
            releases,
            "lanes {lanes} seed {seed}"
        );
        assert_eq!(ticks_of(&g, "Feed jam"), jams, "lanes {lanes} seed {seed}");
        assert_eq!(g.snapshot().robots[0].jam_remaining, Some(0));
        audit(&g);
    }
}

// (d) Variable jam durations come from the same attempt as the jam, as a separate number.
#[test]
fn jam_durations_follow_their_distribution() {
    let seed = 5;
    let mut g = shooter(seed, 20, |r| {
        r.profile.fire_ticks = 5;
        r.reliability = rel(json!({
            "jam_chance": 0.5, "jam_ticks": {"Uniform": {"min": 10.0, "max": 60.0}}
        }));
    });
    run(&mut g, 2500, fire());
    assert_eq!(count(&g, "Release"), 20);
    let events: Vec<_> = g
        .ledger
        .iter()
        .filter(|e| e.kind == "Release" || e.kind == "Feed jam")
        .collect();
    let mut blocks = Vec::new();
    for pair in events.windows(2) {
        let gap = pair[1].tick - pair[0].tick;
        if pair[0].kind == "Feed jam" {
            assert!((10..=60).contains(&gap), "{gap}");
            blocks.push(gap);
        } else {
            assert_eq!(gap, 5);
        }
    }
    // Were the duration computed from the number that decided the jam (a uniform below 0.5)
    // none could exceed 10 + 0.5 × 50 = 35 ticks.
    assert!(
        blocks.len() >= 8 && blocks.iter().any(|b| *b > 35),
        "{blocks:?}"
    );
    assert!(blocks.iter().any(|b| *b < 35));
    audit(&g);
}

// (d) Spin-up and jams. A held fire command keeps the wheel at speed through a jam, so the
// retry comes the tick the jam clears. Letting go for longer than the spin-up means spinning
// up again, and the jam must also have cleared.
#[test]
fn spinup_is_kept_through_a_jam_while_fire_is_held_and_paid_again_after_letting_go() {
    let equipment: Equipment = serde_json::from_value(json!({
        "intake": true, "shooter": true, "place": false, "climb": false,
        "intake_edge": "Front", "intake_width": null,
        "transfer_ticks": 0, "elevation_spread": 0.0, "spinup_ticks": 20
    }))
    .unwrap();
    // A seed whose first attempt jams and whose second does not, found from the stream itself.
    let jam = |seed, k| random::chance(0.5, seed, random::JAM, 0, k);
    let seed = (0..).find(|s| jam(*s, 0) && !jam(*s, 1)).unwrap();
    let build = || {
        shooter(seed, 3, |r| {
            r.equipment = Some(equipment.clone());
            r.reliability =
                rel(json!({"jam_chance": 0.5, "jam_ticks": {"Fixed": {"value": 40.0}}}));
        })
    };
    // Held: spin-up ends at tick 20, attempt 0 jams there, attempt 1 releases at 20 + 40.
    let mut g = build();
    run(&mut g, 61, fire());
    assert_eq!(ticks_of(&g, "Feed jam"), [20]);
    assert_eq!(ticks_of(&g, "Release"), [60]);
    audit(&g);
    // Let go from tick 21 to 99 (longer than 20 idle ticks, and past the jam), fire again at
    // 100: the wheel spins up for 20 ticks and attempt 1 releases at 120.
    let mut g = build();
    run(&mut g, 21, fire());
    assert_eq!(ticks_of(&g, "Feed jam"), [20]);
    run(&mut g, 79, Input::default());
    assert_eq!(g.snapshot().robots[0].spinup_remaining, Some(20));
    assert_eq!(g.snapshot().robots[0].jam_remaining, Some(0));
    run(&mut g, 21, fire());
    assert_eq!(ticks_of(&g, "Release"), [120]);
    // Re-commanding inside the jam: fire again at tick 30, spun up at 50, but blocked to 60.
    let mut g = build();
    run(&mut g, 21, fire());
    run(&mut g, 9, Input::default());
    run(&mut g, 31, fire());
    assert_eq!(ticks_of(&g, "Release"), [60]);
    audit(&g);
}

// (d) An authored route issues its fire command once, on arrival. Like a spin-up, a jam keeps
// that command alive until the feed clears, so the shot leaves late instead of being lost;
// a waypoint that does not wait long enough moves on with the piece still on board.
#[test]
fn a_route_shot_waits_out_a_jam_or_is_missed_when_the_waypoint_moves_on() {
    let jam = |seed, k| random::chance(0.5, seed, random::JAM, 0, k);
    let seed = (0..).find(|s| jam(*s, 0) && !jam(*s, 1)).unwrap();
    let route = |wait: u32| {
        let mut s = arena();
        s.phases[0].control = Control::Auto;
        s.robots[0].preload = 1;
        s.robots[0].reliability =
            rel(json!({"jam_chance": 0.5, "jam_ticks": {"Fixed": {"value": 30.0}}}));
        s.robots[0].route.push(Waypoint {
            x: 3.,
            y: 10.,
            heading: 0.,
            speed: 1.,
            wait,
            action: Action::Fire,
        });
        let mut g = Game::new(s, seed, None).unwrap();
        run(&mut g, 200, Input::default());
        audit(&g);
        g
    };
    // The robot starts on the waypoint: it arrives, and jams, on tick 0. Cleared at tick 30.
    let g = route(60);
    assert_eq!(ticks_of(&g, "Feed jam"), [0]);
    assert_eq!(ticks_of(&g, "Release"), [30]);
    assert_eq!(g.snapshot().robots[0].auto.missed, 0);
    // A 10-tick wait is over before the jam clears: the action is reported missed.
    let g = route(10);
    assert_eq!(ticks_of(&g, "Feed jam"), [0]);
    assert_eq!(count(&g, "Release"), 0);
    assert_eq!(g.snapshot().robots[0].auto.missed, 1);
    assert_eq!(g.snapshot().robots[0].inventory.len(), 1);
}

/// Each shot of a stationary shooter, reconstructed from the piece's first two positions in
/// flight: the horizontal exit velocity (constant in flight, so exact) and the height gained
/// over that second flight tick divided by DT. The latter is the launch climb rate less a
/// fixed gravity term that is the same for every shot, so differences between shots are
/// differences of launch climb rate.
fn exits(seed: u32, shots: usize, reliability: Option<Reliability>) -> (Vec<[f64; 3]>, Game) {
    let mut g = shooter(seed, shots, |r| {
        // 6 ticks apart: 0.38 m between consecutive pieces at 6.4 m/s, clear of each other.
        r.profile.fire_ticks = 6;
        r.reliability = reliability;
    });
    run(&mut g, 50, Input::default());
    let mut flights: Vec<(usize, Vec<V>)> = Vec::new();
    let mut seen = 0;
    while count(&g, "Release") < shots || flights.iter().any(|f| f.1.len() < 2) {
        step(&mut g, fire());
        let snap = g.snapshot();
        for f in flights.iter_mut().filter(|f| f.1.len() < 2) {
            f.1.push(snap.pieces[f.0].unwrap());
        }
        for e in g.ledger[seen..].iter().filter(|e| e.kind == "Release") {
            let id = e.piece.unwrap();
            flights.push((id, vec![snap.pieces[id].unwrap()]));
        }
        seen = g.ledger.len();
    }
    let dt = f64::from(DT);
    let out = flights
        .iter()
        .map(|(_, p)| std::array::from_fn(|k| (f64::from(p[1][k]) - f64::from(p[0][k])) / dt))
        .collect();
    audit(&g);
    (out, g)
}
fn moments(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.);
    (mean, var.sqrt())
}

// (e) Shot scatter: speed is multiplied by 1 + sd × normal and the horizontal direction is
// turned by sd × normal. Zero deviation is exactly the nominal shot.
#[test]
fn shot_scatter_matches_the_configured_deviations_and_zero_is_nominal() {
    let (launch, elevation) = (6.4_f64, 0.85_f64);
    // The horizontal exit speed of a shot at speed factor f is f × launch × cos(elevation).
    let level = launch * elevation.cos();
    let factor = |v: &[f64; 3]| v[0].hypot(v[1]) / level;
    let yaw = |v: &[f64; 3]| v[1].atan2(v[0]);
    // Nominal: every shot leaves along +X at the profile's speed.
    let (nominal, plain) = exits(42, 40, None);
    for v in &nominal {
        assert!((factor(v) - 1.).abs() < 1e-3, "{}", factor(v));
        assert!(yaw(v).abs() < 1e-3);
        assert!((v[2] - nominal[0][2]).abs() < 1e-3);
    }
    let climb = nominal[0][2];
    // Present but zero: bit-identical ledger and piece positions.
    let (_, zero) = exits(
        42,
        40,
        rel(json!({"shot_speed_sd": 0.0, "shot_yaw_sd": 0.0})),
    );
    assert_eq!(ledger_hash(&plain), ledger_hash(&zero));
    assert_eq!(plain.snapshot().pieces, zero.snapshot().pieces);

    let (speed_sd, yaw_sd) = (0.05_f64, 0.03_f64);
    let mut factors = Vec::new();
    let mut yaws = Vec::new();
    for seed in [1, 2, 3, 4, 5] {
        let scatter = rel(json!({"shot_speed_sd": speed_sd, "shot_yaw_sd": yaw_sd}));
        let (shots, _) = exits(seed, 200, scatter);
        for v in &shots {
            let f = factor(v);
            // Scatter scales the whole exit velocity and turns it about the vertical: the
            // launch climb rate changes by (f − 1) × launch × sin(elevation), so the
            // elevation itself is untouched.
            let rise = (f - 1.) * launch * elevation.sin();
            assert!(
                (v[2] - climb - rise).abs() < 5e-3,
                "{} {rise}",
                v[2] - climb
            );
            // The generator is bounded to 4.25 deviations.
            assert!((f - 1.).abs() <= 4.25 * speed_sd + 1e-3);
            assert!(yaw(v).abs() <= 4.25 * yaw_sd + 1e-3);
            factors.push(f);
            yaws.push(yaw(v));
        }
    }
    let n = factors.len() as f64;
    assert_eq!(n, 1000.);
    let (mean, sd) = moments(&factors);
    let (yaw_mean, yaw_spread) = moments(&yaws);
    println!("speed factor mean {mean:.5} sd {sd:.5}; yaw mean {yaw_mean:.5} sd {yaw_spread:.5}");
    // Mean of n draws: within 3.2905 × sd / sqrt(n) of the nominal, 99.9% of the time.
    assert!((mean - 1.).abs() <= Z999 * speed_sd / n.sqrt(), "{mean}");
    assert!(yaw_mean.abs() <= Z999 * yaw_sd / n.sqrt(), "{yaw_mean}");
    // Sample deviation of n near-normal draws: relative standard error 1 / sqrt(2n) (the
    // bounded generator has slightly lighter tails, which only narrows it).
    let tolerance = Z999 / (2. * n).sqrt();
    assert!((sd / speed_sd - 1.).abs() <= tolerance, "{sd}");
    assert!(
        (yaw_spread / yaw_sd - 1.).abs() <= tolerance,
        "{yaw_spread}"
    );
    // Speed and direction are separate numbers of the same attempt: the correlation of n
    // independent pairs is within 3.2905 / sqrt(n) of zero.
    let covariance = factors
        .iter()
        .zip(&yaws)
        .map(|(a, b)| (a - mean) * (b - yaw_mean))
        .sum::<f64>()
        / (n - 1.);
    let correlation = covariance / (sd * yaw_spread);
    println!("correlation {correlation:.4}");
    assert!(correlation.abs() <= Z999 / n.sqrt(), "{correlation}");
    // One field alone leaves the other quantity nominal.
    let (only_speed, _) = exits(9, 60, rel(json!({"shot_speed_sd": 0.05})));
    assert!(only_speed.iter().all(|v| yaw(v).abs() < 1e-3));
    assert!(moments(&only_speed.iter().map(factor).collect::<Vec<_>>()).1 > 0.025);
    let (only_yaw, _) = exits(9, 60, rel(json!({"shot_yaw_sd": 0.03})));
    assert!(only_yaw.iter().all(|v| (factor(v) - 1.).abs() < 1e-3));
    assert!(moments(&only_yaw.iter().map(yaw).collect::<Vec<_>>()).1 > 0.015);
}

/// Synthetic station 0.5 m ahead of the range robot, within its arm's reach from the start.
fn station_fixture(kind: Task) -> Season {
    let mut s = range();
    s.piece.spawns.clear();
    s.robots[0].arm = Some(Arm {
        reach: 0.8,
        height: 1.5,
        lift: 0.7,
        ticks: 60,
        stroke: None,
        place_ticks: None,
    });
    s.stations = Some(vec![Station {
        label: None,
        bot_phases: None,
        transfer_to: None,
        from_climb: None,
        socket: None,
        phase_points: None,
        group: None,
        ladder: None,
        spots: None,
        piece_type: None,
        assessment: None,
        id: "slot".into(),
        kind,
        side: 0,
        center: [1.5, 2.5, 0.8],
        tolerance: 0.4,
        lift: if kind == Task::Place { 0. } else { 0.45 },
        points: 9,
        phases: vec!["practice".into()],
    }]);
    s
}
fn place() -> Input {
    held(|c| c.place = true)
}
fn climb() -> Input {
    held(|c| c.climb = true)
}
fn planar(a: V, b: V) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// (f) place_success 0: the piece leaves the gripper at the seat as a free body and falls, no
// credit is given, and the arm tries again after its recovery.
#[test]
fn a_failed_placement_drops_the_piece_at_the_seat_and_the_arm_retries_after_recovery() {
    let mut s = station_fixture(Task::Place);
    s.robots[0].preload = 2;
    s.robots[0].reliability = rel(json!({"place_success": 0.0, "recovery_ticks": 30}));
    let seat = s.stations.as_ref().unwrap()[0].center;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    // The arm is on the station from tick 0 and travels arm.ticks = 60.
    run(&mut g, 61, place());
    assert_eq!(ticks_of(&g, "Placement failed"), [60]);
    let event = g.ledger.last().unwrap().clone();
    assert_eq!((event.robot, event.delta), (Some(0), 0));
    let id = event.piece.unwrap();
    let snap = g.snapshot();
    assert_eq!(snap.robots[0].inventory.len(), 1);
    assert_eq!(snap.robots[0].recovery_remaining, Some(30 - 1));
    assert_eq!(snap.free, 1);
    // One tick of free fall from rest at the seat: directly under it, by no more than
    // g DT² = 1 mm.
    let at = snap.pieces[id].unwrap();
    let fallen = seat[2] - at[2];
    assert!(planar(at, seat) < 1e-3 && fallen > 0. && fallen <= 9.81 * DT * DT + 1e-5);
    // Falling 0.71 m to rest on the floor takes sqrt(2 × 0.71 / 9.81) = 0.38 s.
    let mut height = at[2];
    for _ in 0..60 {
        step(&mut g, place());
        let now = g.snapshot().pieces[id].unwrap()[2];
        // No teleport: at most the free-fall speed sqrt(2 g h) = 3.8 m/s, 4 cm a tick.
        assert!((now - height).abs() < 0.04);
        height = now;
    }
    assert!(height < 0.2, "{height}");
    // Recovery 30 then another 60 of arm travel: the second attempt fails at 60 + 90.
    run(&mut g, 200, place());
    assert_eq!(ticks_of(&g, "Placement failed"), [60, 150]);
    let snap = g.snapshot();
    assert!(snap.robots[0].inventory.is_empty());
    assert_eq!(snap.free, 2);
    assert_eq!(snap.score, [0, 0]);
    assert!(!g.ledger.iter().any(|e| e.kind.starts_with("Place ")));
    for e in g.ledger.iter().filter(|e| e.kind == "Placement failed") {
        let rest = snap.pieces[e.piece.unwrap()].unwrap();
        assert!(planar(rest, seat) < 1. && rest[2] < 0.3, "{rest:?}");
    }
    assert_eq!(snap.robots[0].recovery_remaining, Some(0));
    audit(&g);
}

// (f) place_success 1 is the legacy placement, and arm_delay extends the arm travel by the
// drawn ticks.
#[test]
fn certain_placement_is_legacy_and_arm_delay_extends_travel_by_the_draw() {
    let placed = |seed: u32, reliability: Option<Reliability>| {
        let mut s = station_fixture(Task::Place);
        s.robots[0].preload = 2;
        s.robots[0].reliability = reliability;
        let mut g = Game::new(s, seed, Some(0)).unwrap();
        run(&mut g, 300, place());
        audit(&g);
        (
            ticks_of(&g, "Place slot"),
            ledger_hash(&g),
            g.snapshot().score,
        )
    };
    let (legacy, ledger, score) = placed(42, None);
    assert_eq!(legacy, [60]);
    assert_eq!(score, [9, 0]);
    let sure = placed(42, rel(json!({"place_success": 1.0})));
    assert_eq!((sure.0, sure.1, sure.2), (legacy, ledger, score));
    let fixed = placed(42, rel(json!({"arm_delay": {"Fixed": {"value": 25.0}}})));
    assert_eq!(fixed.0, [60 + 25]);
    let spread = Variation::Uniform { min: 0., max: 40. };
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..=20 {
        let delayed = placed(
            seed,
            rel(json!({"arm_delay": {"Uniform": {"min": 0.0, "max": 40.0}}})),
        );
        let extra = random::ticks(&spread, seed, random::ARM, 0, 0);
        assert!(extra <= 40);
        assert_eq!(delayed.0, [60 + extra], "seed {seed}");
        seen.insert(extra);
    }
    assert!(seen.len() > 5, "{seen:?}");
}

// (f) A seat with something solid in it and no free spot in front: the gripper cannot let go.
// The piece stays held, nothing is credited, and nothing is lost or duplicated.
#[test]
fn a_failed_placement_into_a_blocked_seat_keeps_the_piece_in_the_gripper() {
    let mut s = station_fixture(Task::Place);
    s.robots[0].preload = 1;
    s.robots[0].reliability = rel(json!({"place_success": 0.0, "recovery_ticks": 10}));
    // A synthetic slab above the robot's front edge covering the seat and the three fallback
    // spots (0.09, 0.18 and 0.27 m back toward the robot).
    let mut slab = s.blocks[0].clone();
    slab.id = "slab".into();
    slab.center = [1.5, 2.5, 0.8];
    slab.size = [0.6, 0.6, 0.3];
    slab.pitch = 0.;
    s.blocks.push(slab);
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 300, place());
    let failures = ticks_of(&g, "Placement failed");
    // 60 of travel, then 10 of recovery and 60 of travel again.
    assert_eq!(failures[..3], [60, 130, 200]);
    let snap = g.snapshot();
    assert_eq!(snap.robots[0].inventory.len(), 1);
    assert_eq!((snap.free, snap.score), (0, [0, 0]));
    audit(&g);
}

// (f) A seat with a small solid in it: the piece is let go at the first free spot stepping back
// from the seat toward the robot in steps of one piece extent, and falls from there.
#[test]
fn a_failed_placement_into_a_partly_blocked_seat_drops_the_piece_beside_it() {
    let mut s = station_fixture(Task::Place);
    s.robots[0].preload = 1;
    s.robots[0].reliability = rel(json!({"place_success": 0.0, "recovery_ticks": 10}));
    let seat = s.stations.as_ref().unwrap()[0].center;
    // A synthetic 0.1 m cube centred on the seat. The range piece is a 0.09 m sphere, so a
    // sphere 0.09 m back (spans 0.00 to 0.18 m back) still overlaps the cube's 0.05 m half
    // width, and 0.18 m back (0.09 to 0.27 m) is the first clear spot. The robot sits on -X.
    let mut cube = s.blocks[0].clone();
    cube.id = "cube".into();
    cube.center = seat;
    cube.size = [0.1, 0.1, 0.1];
    cube.pitch = 0.;
    s.blocks.push(cube);
    let radius = s.piece.radius;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 61, place());
    assert_eq!(ticks_of(&g, "Placement failed"), [60]);
    let id = g.ledger.last().unwrap().piece.unwrap();
    let snap = g.snapshot();
    assert!(snap.robots[0].inventory.is_empty());
    assert_eq!(snap.free, 1);
    let at = snap.pieces[id].unwrap();
    let robot = snap.robots[0].pose.pos;
    let back = planar(seat, robot);
    // On the line from the seat to the robot, two extents back, one tick of fall below it.
    assert!((planar(at, seat) - 2. * radius).abs() < 2e-3, "{at:?}");
    assert!(
        (planar(at, robot) - (back - 2. * radius)).abs() < 2e-3,
        "{at:?}"
    );
    assert!(seat[2] - at[2] > 0. && seat[2] - at[2] <= 9.81 * DT * DT + 1e-5);
    // Straight down from 0.18 m behind the seat is inside the chassis footprint (front edge
    // 0.375 m ahead of the robot centre, 0.5 m behind the seat): the piece comes to rest on
    // the 0.45 m tall chassis top, centre one radius above it, still a free body.
    run(&mut g, 120, Input::default());
    let rest = g.snapshot().pieces[id].unwrap();
    assert!((rest[2] - (0.45 + radius)).abs() < 0.01, "{rest:?}");
    assert!(planar(rest, at) < 0.05, "{rest:?}");
    assert_eq!(g.snapshot().score, [0, 0]);
    audit(&g);
}

// (f) Socketed tube station (bundled synthetic `stack` exercise, driven by its own controller).
#[test]
fn a_failed_socket_placement_frees_the_tube_and_never_credits() {
    let mut s = season("stack");
    s.robots[0].reliability = rel(json!({"place_success": 0.0, "recovery_ticks": 20}));
    let seat = s.stations.as_ref().unwrap()[0].center;
    let mut g = Game::new(s, 42, None).unwrap();
    let mut dropped = None;
    while !g.done() {
        step(&mut g, Input::default());
        let Some(last) = g.ledger.last() else {
            continue;
        };
        if dropped.is_none() && last.kind == "Placement failed" {
            let at = g.snapshot().pieces[last.piece.unwrap()].unwrap();
            // Released at the seat, one tick of fall below it.
            assert!(
                planar(at, seat) < 1e-3 && (seat[2] - at[2]).abs() < 2e-3,
                "{at:?}"
            );
            dropped = last.piece;
        }
    }
    let snap = g.snapshot();
    assert!(count(&g, "Placement failed") >= 2);
    assert!(!g.ledger.iter().any(|e| e.kind.starts_with("Place ")));
    assert_eq!(snap.score, [0, 0]);
    // Both rings exist exactly once: on the floor or back in the hopper after a re-pickup.
    assert_eq!(snap.free + snap.robots[0].inventory.len(), 2);
    let rest = snap.pieces[dropped.unwrap()];
    assert!(rest.is_none_or(|p| p[2] < 0.3));
    audit(&g);
    // The legacy run of the same exercise does place.
    let (_, _, legacy) = play(season("stack"), 42);
    assert!(legacy.ledger.iter().any(|e| e.kind.starts_with("Place ")));
}

// (f) A station that hands the piece to a source. On failure the piece is on the floor and
// the source's stock does not grow.
#[test]
fn a_failed_handoff_station_does_not_stock_its_source() {
    let build = |reliability: Option<Reliability>| {
        let mut s = season("relay");
        // No loose pieces: nothing scores, so the exercise's rules never open the source.
        s.piece.spawns.clear();
        let fixture = station_fixture(Task::Place);
        s.robots[0].arm = fixture.robots[0].arm.clone();
        s.robots[0].preload = 1;
        s.robots[0].reliability = reliability;
        let mut station = fixture.stations.unwrap().remove(0);
        station.transfer_to = Some("reserve".into());
        s.stations = Some(vec![station]);
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        let stock = g.snapshot().sources[0].remaining;
        run(&mut g, 100, place());
        audit(&g);
        (g, stock)
    };
    let (g, stock) = build(None);
    assert_eq!(g.snapshot().sources[0].remaining, stock + 1);
    assert_eq!(ticks_of(&g, "Place slot"), [60]);
    let (g, stock) = build(rel(json!({"place_success": 0.0})));
    let snap = g.snapshot();
    assert_eq!(snap.sources[0].remaining, stock);
    assert_eq!(ticks_of(&g, "Placement failed")[0], 60);
    assert!(!g.ledger.iter().any(|e| e.kind.starts_with("Place ")));
    assert_eq!(snap.score, [0, 0]);
}

// (g) climb_success 0: the robot lifts, the hook lets go, it comes back down under gravity
// and tries again. It never latches and never scores. 1 is the legacy climb.
#[test]
fn a_climb_that_always_slips_never_latches_and_the_robot_comes_back_down() {
    let legacy = {
        let mut g = Game::new(station_fixture(Task::Climb), 42, Some(0)).unwrap();
        run(&mut g, 900, climb());
        audit(&g);
        g
    };
    assert_eq!(legacy.snapshot().score, [9, 0]);
    let mut sure = station_fixture(Task::Climb);
    sure.robots[0].reliability = rel(json!({"climb_success": 1.0}));
    let mut g = Game::new(sure, 42, Some(0)).unwrap();
    run(&mut g, 900, climb());
    assert_eq!(ledger_hash(&g), ledger_hash(&legacy));

    let mut s = station_fixture(Task::Climb);
    s.robots[0].reliability = rel(json!({"climb_success": 0.0, "recovery_ticks": 50}));
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    let mut heights = Vec::new();
    for _ in 0..900 {
        step(&mut g, climb());
        heights.push(g.snapshot().robots[0].pose.pos[2]);
    }
    let slips = ticks_of(&g, "Climb slip");
    assert!(slips.len() >= 3, "{slips:?}");
    assert!(!g.ledger.iter().any(|e| e.kind.starts_with("Climb slot")));
    assert!(!g.ledger.iter().any(|e| e.kind.starts_with("Latch")));
    assert_eq!(g.snapshot().score, [0, 0]);
    // Recovery 50 and at least arm.ticks = 60 of lift between attempts.
    assert!(slips.windows(2).all(|w| w[1] - w[0] >= 110), "{slips:?}");
    for &slip in &slips[..slips.len() - 1] {
        let t = slip as usize;
        // Lifted 0.45 m at the slip (to within the 0.03 m latch tolerance) from a chassis
        // centre resting at 0.225 m.
        assert!(heights[t] > 0.225 + 0.45 - 0.05, "{}", heights[t]);
        // Free fall from 0.45 m takes sqrt(2 × 0.45 / 9.81) = 0.30 s: within the 50-tick
        // recovery the chassis is back on the carpet.
        assert!(heights[t + 49] < 0.225 + 0.04, "{}", heights[t + 49]);
    }
    // Never teleported: no tick moves it more than free-fall speed allows (3 m/s, 3 cm).
    assert!(heights.windows(2).all(|w| (w[1] - w[0]).abs() < 0.04));
    audit(&g);
}

/// Synthetic six-robot match: three bots a side with shooters and arms, loose pieces at
/// midfield, one shelf and three climb sites per alliance, and two driver-controlled periods.
fn match_season(reliability: impl Fn(usize) -> Option<Reliability>) -> Season {
    let mut s = range();
    s.id = "synthetic-reliability-match".into();
    s.field = [14., 8.];
    s.blocks.clear();
    let mut far = s.targets[0].clone();
    s.targets[0].center = [10., 4., 1.];
    far.id = "basket-b".into();
    far.side = 1;
    far.center = [4., 4., 1.];
    s.targets.push(far);
    s.piece.spawns = (0..24)
        .map(|k| [6. + (k % 4) as f32 * 0.7, 1.2 + (k / 4) as f32 * 1.1, 0.1])
        .collect();
    let mut teleop = s.phases[0].clone();
    teleop.id = "teleop".into();
    teleop.ticks = 2400;
    let mut endgame = teleop.clone();
    endgame.id = "endgame".into();
    endgame.ticks = 900;
    s.phases = vec![teleop, endgame];
    let template = station_fixture(Task::Climb);
    let arm = template.robots[0].arm.clone();
    let site = template.stations.unwrap().remove(0);
    let mut stations = Vec::new();
    let mut robots = Vec::new();
    for side in 0..2 {
        let (x, wall, heading) = if side == 0 {
            (2., 0.9, 0.)
        } else {
            (12., 13.1, std::f32::consts::PI)
        };
        let mut shelf = site.clone();
        shelf.id = format!("shelf-{side}");
        shelf.kind = Task::Place;
        shelf.side = side;
        shelf.lift = 0.;
        shelf.center = [7., if side == 0 { 0.5 } else { 7.5 }, 0.8];
        shelf.phases = vec!["teleop".into(), "endgame".into()];
        stations.push(shelf);
        for k in 0..3 {
            let y = 2. + 2. * k as f32;
            let mut rung = site.clone();
            rung.id = format!("rung-{side}-{k}");
            rung.side = side;
            rung.center = [wall, y, 0.8];
            rung.phases = vec!["endgame".into()];
            stations.push(rung);
            let mut r = s.robots[0].clone();
            r.id = format!("R{side}{k}");
            r.side = side;
            r.start = [x, y, heading];
            r.arm = arm.clone();
            r.preload = 1;
            r.bot = Some(Bot {
                role: Role::Scorer,
                speed_scale: 0.85,
                reaction_ticks: 7,
                steering_noise: 0.01,
            });
            r.reliability = reliability(robots.len());
            robots.push(r);
        }
    }
    s.stations = Some(stations);
    s.robots = robots;
    s
}
fn everything() -> Option<Reliability> {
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

// (h), (k) Every field on every robot of a full match: it runs to the end without a fault,
// conserves pieces on every tick, repeats exactly for a seed and differs between seeds.
#[test]
fn a_full_uncertain_match_completes_conserves_and_is_deterministic() {
    let (first, snapshot, g) = play(match_season(|_| everything()), 42);
    assert!(g.done() && g.tick == 3300);
    assert!(g.season.robots.iter().all(Robot::uncertain));
    let (again, same, _) = play(match_season(|_| everything()), 42);
    assert_eq!((&first, &snapshot), (&again, &same));
    let (nominal, _, plain) = play(match_season(|_| None), 42);
    assert_ne!(first, nominal);
    assert!(FAILURES.iter().all(|k| count(&plain, k) == 0));
    assert!(!plain.season.robots.iter().any(Robot::uncertain));
    // Other seeds give other matches, and between them every kind of failure happens.
    let mut totals = FAILURES.map(|kind| count(&g, kind));
    for seed in [43, 44, 45] {
        let (other, _, game) = play(match_season(|_| everything()), seed);
        assert_ne!(first, other);
        for (total, kind) in totals.iter_mut().zip(FAILURES) {
            *total += count(&game, kind);
        }
    }
    println!("failures over four seeds {FAILURES:?}: {totals:?}");
    assert!(totals.iter().all(|n| *n > 0), "{totals:?}");
}

// (i) Stream independence inside one robot. With intake and fire both held the robot shoots
// what it picks up, so adding scatter, jams and handoff delays changes when and where
// everything happens. The outcome of its k-th intake attempt still does not change.
#[test]
fn other_mechanisms_do_not_change_which_intake_attempts_miss() {
    let seed = 42;
    let attempts = |extra: Value| {
        let mut fields = json!({"intake_success": 0.5});
        for (k, v) in extra.as_object().unwrap() {
            fields[k] = v.clone();
        }
        let mut f = feeder(seed, |s| {
            s.robots[0].profile.pickup_ticks = 2;
            s.robots[0].profile.fire_ticks = 4;
            s.robots[0].reliability = rel(fields);
        });
        let cmd = Input {
            intake: true,
            fire: true,
            ..Default::default()
        };
        for _ in 0..1500 {
            f.tick(cmd);
        }
        audit(&f.game);
        (f.attempts(0), ticks_of(&f.game, "Release"))
    };
    let (plain, plain_shots) = attempts(json!({}));
    let (noisy, noisy_shots) = attempts(json!({
        "shot_speed_sd": 0.1, "shot_yaw_sd": 0.1,
        "jam_chance": 0.3, "jam_ticks": {"Uniform": {"min": 5.0, "max": 30.0}},
        "transfer_delay": {"Uniform": {"min": 0.0, "max": 9.0}}, "recovery_ticks": 4
    }));
    // The two runs really did diverge in time.
    assert_ne!(plain_shots, noisy_shots);
    let n = plain.len().min(noisy.len());
    assert!(n >= 100, "{n}");
    assert_eq!(plain[..n], noisy[..n]);
    for (k, hit) in plain.iter().enumerate() {
        assert_eq!(*hit, random::chance(0.5, seed, random::INTAKE, 0, k as u32));
    }
}

// (i) Independence between robots. Two robots 12 m apart on the empty floor, each fed at its
// own intake, never touch. Changing robot B's reliability changes what B does and leaves
// every event of robot A on the same tick.
#[test]
fn another_robots_reliability_does_not_change_this_robots_draws() {
    let events = |other: Value| {
        let mut f = feeder(42, |s| {
            s.robots[0].profile.pickup_ticks = 2;
            s.robots[0].reliability = rel(json!({
                "intake_success": 0.5, "intake_retry_ticks": 3,
                "transfer_delay": {"Uniform": {"min": 0.0, "max": 9.0}}
            }));
            let mut b = s.robots[0].clone();
            b.id = "B2".into();
            b.start = [15., 10., 0.];
            b.reliability = rel(other);
            s.robots.push(b);
        });
        for _ in 0..800 {
            f.tick(intake());
        }
        audit(&f.game);
        let of = |i: usize| -> Vec<(u32, String)> {
            f.game
                .ledger
                .iter()
                .filter(|e| e.robot == Some(i))
                .map(|e| (e.tick, e.kind.clone()))
                .collect()
        };
        (of(0), of(1))
    };
    let (a, b) = events(json!({"intake_success": 0.5}));
    let (a_again, b_changed) = events(json!({
        "intake_success": 0.2, "intake_retry_ticks": 11, "recovery_ticks": 6,
        "transfer_delay": {"Fixed": {"value": 40.0}}
    }));
    assert!(a.len() > 100);
    assert_eq!(a, a_again);
    assert_ne!(b, b_changed);
    // Robot B draws from its own index: with the same settings as A it still gets its own luck.
    let (a_twin, b_twin) = events(json!({
        "intake_success": 0.5, "intake_retry_ticks": 3,
        "transfer_delay": {"Uniform": {"min": 0.0, "max": 9.0}}
    }));
    assert_eq!(a, a_twin);
    assert_ne!(a, b_twin);
}

// Validation already rejects out-of-range reliability; the engine never sees it.
#[test]
fn invalid_reliability_is_rejected_before_the_engine_runs() {
    for bad in [
        json!({"intake_success": 1.2}),
        json!({"jam_chance": 0.6, "jam_ticks": {"Fixed": {"value": 5.0}}}),
        json!({"jam_chance": 0.2}),
        json!({"shot_speed_sd": 0.3}),
        json!({"recovery_ticks": 5000}),
        json!({"arm_delay": {"Uniform": {"min": 9.0, "max": 2.0}}}),
    ] {
        let mut s = range();
        s.robots[0].reliability = Some(serde_json::from_value(bad.clone()).unwrap());
        let error = Game::new(s, 1, None).err().map(|e| e.to_string());
        assert!(error.is_some_and(|e| e.contains("E_RELIABILITY")), "{bad}");
    }
}

// (a) Fields that only shape what happens after a failure, with nothing that can fail: no draw
// is made and nothing waits, so every bundled season replays byte for byte, ledger and snapshot
// (neither status field is reported, because no probability that drives it is configured).
#[test]
fn failure_only_settings_without_a_failure_chance_change_nothing() {
    for (name, _) in SEASONS {
        let base = season(name);
        let (ledger, snapshot, _) = play(base.clone(), 7);
        let mut quiet = base.clone();
        for r in &mut quiet.robots {
            r.reliability = rel(json!({
                "intake_retry_ticks": 600, "recovery_ticks": 1000,
                "jam_ticks": {"Fixed": {"value": 1000.0}}
            }));
        }
        let (l, s, _) = play(quiet, 7);
        assert_eq!(l, ledger, "{name}");
        assert_eq!(s, snapshot, "{name}");
    }
}

// (f) The k-th placement attempt is the k-th draw of the robot's PLACE stream. A station that
// hands its piece to a source never fills, so one robot can make many attempts at it.
// With recovery_ticks 0 and arm.ticks 60: attempt 0 starts on tick 0 and resolves on tick 60;
// whatever the outcome the task ends on that tick, the next one starts on the following tick and
// resolves 60 later, so attempt k resolves on tick 60 + 61 k.
#[test]
fn placement_attempts_follow_the_place_stream() {
    let seed = 42;
    let mut s = season("relay");
    s.piece.spawns.clear();
    let fixture = station_fixture(Task::Place);
    s.robots[0].arm = fixture.robots[0].arm.clone();
    s.robots[0].preload = 8;
    s.robots[0].profile.capacity = 8;
    s.robots[0].reliability = rel(json!({"place_success": 0.5}));
    let mut station = fixture.stations.unwrap().remove(0);
    station.transfer_to = Some("reserve".into());
    s.stations = Some(vec![station]);
    let mut g = Game::new(s, seed, Some(0)).unwrap();
    let stock = g.snapshot().sources[0].remaining;
    run(&mut g, 60 + 61 * 7 + 1, place());
    let outcome: Vec<(u32, bool)> = g
        .ledger
        .iter()
        .filter(|e| e.kind == "Place slot" || e.kind == "Placement failed")
        .map(|e| (e.tick, e.kind == "Place slot"))
        .collect();
    assert_eq!(outcome.len(), 8, "{outcome:?}");
    for (k, (tick, seated)) in outcome.iter().enumerate() {
        assert_eq!(*tick, 60 + 61 * k as u32, "attempt {k}");
        let expected = random::chance(0.5, seed, random::PLACE, 0, k as u32);
        assert_eq!(*seated, expected, "attempt {k}");
    }
    let seated = outcome.iter().filter(|o| o.1).count();
    assert!(seated > 0 && seated < 8, "{outcome:?}");
    // Each seated piece went to the source; each failed one is a free body on the field.
    let snap = g.snapshot();
    assert_eq!(snap.sources[0].remaining, stock + seated);
    assert_eq!(snap.free, 8 - seated);
    assert!(snap.robots[0].inventory.is_empty());
    audit(&g);
}

// (g) The k-th climb attempt is the k-th draw of the CLIMB stream: the robot slips exactly as
// many times as the stream's first success is far in, then latches once and stays latched.
// arm_delay lengthens the lift: no latch before arm.ticks + the fixed delay of travel.
#[test]
fn climb_attempts_follow_the_climb_stream_and_arm_delay_slows_the_lift() {
    let hold = |seed, k| random::chance(0.5, seed, random::CLIMB, 0, k);
    // A seed whose first two attempts slip and third holds, found from the stream itself.
    let seed = (0..)
        .find(|s| !hold(*s, 0) && !hold(*s, 1) && hold(*s, 2))
        .unwrap();
    let mut s = station_fixture(Task::Climb);
    s.robots[0].reliability = rel(json!({
        "climb_success": 0.5, "recovery_ticks": 40, "arm_delay": {"Fixed": {"value": 30.0}}
    }));
    let mut g = Game::new(s, seed, Some(0)).unwrap();
    run(&mut g, 900, climb());
    let slips = ticks_of(&g, "Climb slip");
    let latched = ticks_of(&g, "Climb slot");
    assert_eq!(slips.len(), 2, "{slips:?}");
    assert_eq!(latched.len(), 1, "{latched:?}");
    assert!(slips[1] < latched[0]);
    // Every attempt needs at least 60 + 30 ticks of travel; after a slip, 40 of recovery first.
    assert!(slips[0] >= 90, "{slips:?}");
    assert!(slips[1] - slips[0] >= 40 + 90, "{slips:?}");
    assert!(latched[0] - slips[1] >= 40 + 90, "{latched:?}");
    assert_eq!(g.snapshot().score, [9, 0]);
    audit(&g);
}

// (g) A climb judged at a later assessment: a slip happens before the hook would latch, so no
// `Latch …` is logged and the assessment finds nothing to credit. climb_success 1 is legacy.
#[test]
fn an_assessed_climb_that_slips_is_never_latched_or_credited() {
    let build = |reliability: Option<Reliability>| {
        let mut s = station_fixture(Task::Climb);
        s.phases[0].ticks = 300;
        let mut assess = s.phases[0].clone();
        assess.id = "assess".into();
        assess.ticks = 80;
        assess.control = Control::Coast;
        s.phases.push(assess);
        s.stations.as_mut().unwrap()[0].assessment = Some(Assessment {
            phase: "assess".into(),
            slots: 1,
            clearance: 0.35,
        });
        s.robots[0].reliability = reliability;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(&mut g, 300, climb());
        run(&mut g, 80, Input::default());
        assert!(g.done());
        audit(&g);
        g
    };
    let legacy = build(None);
    assert!(legacy.ledger.iter().any(|e| e.kind == "Latch slot"));
    assert_eq!(legacy.snapshot().score, [9, 0]);
    let sure = build(rel(json!({"climb_success": 1.0})));
    assert_eq!(ledger_hash(&sure), ledger_hash(&legacy));
    let slipping = build(rel(json!({"climb_success": 0.0, "recovery_ticks": 20})));
    assert!(count(&slipping, "Climb slip") >= 2);
    assert!(!slipping.ledger.iter().any(|e| e.kind == "Latch slot"));
    assert!(!slipping.ledger.iter().any(|e| e.kind == "Climb slot"));
    assert_eq!(slipping.snapshot().score, [0, 0]);
}
