//! The execution range (`frc-sim experiment range`) and the corrected driver rules it uses.
//! Shown on two bundled seasons with different pieces: arena (balls, six bots, goals that take
//! turns) and sorting (a ball and a pearl, one robot, given a bot here).
use frc_sim::experiment::range::{at_level, levels, order, run_range, Order, RangeSpec};
use frc_sim::experiment::Options;
use frc_sim::model::{Bot, DriverProfile, Role, Season};
use frc_sim::sim::{Game, Input};
use std::sync::atomic::AtomicBool;

fn arena() -> Season {
    serde_json::from_str(include_str!("../seasons/arena.json")).unwrap()
}
/// SYNTHETIC: the bundled sorting season with a bot on its robot and a longer period.
fn sorting() -> Season {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/sorting.json")).unwrap();
    s.robots[0].bot = Some(Bot {
        role: Role::Scorer,
        speed_scale: 0.9,
        reaction_ticks: 8,
        steering_noise: 0.02,
    });
    s.phases[0].ticks = 3000;
    s.validate().unwrap();
    s
}
fn play(s: &Season, seed: u32) -> Game {
    let mut g = Game::new(s.clone(), seed, None).unwrap();
    while !g.done() {
        g.step(Input::default());
    }
    g
}
fn points(g: &Game, robot: usize) -> i32 {
    let side = g.season.robots[robot].side;
    (g.ledger.iter())
        .filter(|e| e.robot == Some(robot) && e.side == side && e.kind.starts_with("Entry "))
        .map(|e| e.delta)
        .sum()
}
fn run(spec: &RangeSpec) -> frc_sim::experiment::range::RangeRecord {
    let cancel = AtomicBool::new(false);
    let mut options = Options::new(&cancel);
    options.threads = Some(2);
    run_range(spec, &options).unwrap()
}

#[test]
fn levels_start_as_designed_and_only_touch_the_focus_robots_driver() {
    let all = levels().unwrap();
    assert_eq!(all[0].id, "designed");
    assert!(
        all.len() >= 3,
        "as designed and at least two driver presets"
    );
    // Most skilled first, and every preset says it is not measured.
    let pace: Vec<f32> = all[1..].iter().map(|l| l.pace.unwrap()[0]).collect();
    assert!(pace.windows(2).all(|w| w[0] >= w[1]), "{pace:?}");
    assert!(all[1..].iter().all(|l| l.basis.contains("not measured")));
    for season in [arena(), sorting()] {
        let json = |s: &Season| serde_json::to_value(s).unwrap();
        // As designed is the season itself, as played.
        assert_eq!(
            json(&at_level(&season, 0, &all[0]).unwrap()),
            json(&season.resolved())
        );
        for level in &all[1..] {
            let mut at = at_level(&season, 0, level).unwrap();
            let r = &at.robots[0];
            assert_eq!(r.driver.as_ref().unwrap().rules, Some(2));
            assert_eq!(
                r.bot.as_ref().unwrap().role,
                Role::Scorer,
                "the role is kept"
            );
            // Putting the driver back gives the season back: nothing else changed.
            at.robots[0].driver = season.resolved().robots[0].driver.clone();
            at.robots[0].bot = season.robots[0].bot.clone();
            assert_eq!(json(&at), json(&season.resolved()));
        }
    }
    // A robot nobody drives by bot has no execution level to change.
    let plain: Season = serde_json::from_str(include_str!("../seasons/sorting.json")).unwrap();
    let e = at_level(&plain, 0, &all[1]).unwrap_err().to_string();
    assert!(
        e.starts_with("E_RANGE the focus robot needs a bot policy"),
        "{e}"
    );
}

#[test]
fn one_design_gets_a_range_on_two_games() {
    for (k, (season, seeds)) in [(arena(), vec![1, 2, 3]), (sorting(), vec![1, 2, 3, 4, 5])]
        .into_iter()
        .enumerate()
    {
        let id = season.id.clone();
        let record = run(&RangeSpec {
            name: "range".into(),
            slot: 0,
            baseline: season,
            variant: None,
            seeds,
        });
        assert_eq!(record.order, Order::Single);
        assert_eq!(record.levels.len(), levels().unwrap().len());
        let span = &record.range[0];
        assert!(
            span.low <= span.designed && span.designed <= span.high,
            "{id} {span:?}"
        );
        assert!(record.statements.iter().any(|s| s.contains("as designed")));
        assert!(record
            .limitations
            .iter()
            .any(|l| l.contains("uncalibrated")));
        // Same spec, same record.
        if k == 1 {
            let again = run(&RangeSpec {
                name: "range".into(),
                slot: 0,
                baseline: sorting(),
                variant: None,
                seeds: vec![1, 2, 3, 4, 5],
            });
            assert_eq!(
                serde_json::to_string(&again.levels).unwrap(),
                serde_json::to_string(&record.levels).unwrap()
            );
        }
    }
}

#[test]
fn two_designs_are_compared_at_every_level_and_the_order_is_named() {
    let a = arena();
    let mut b = a.clone();
    b.robots[0].id = "B1-small".into();
    b.robots[0].profile.capacity = 4;
    b.robots[0].preload = b.robots[0].preload.min(4);
    b.robots[0].profile.lanes = None;
    b.robots[0].profile.pickup_batch = None;
    let record = run(&RangeSpec {
        name: "hopper".into(),
        slot: 0,
        baseline: a.clone(),
        variant: Some(b),
        seeds: (1..=5).collect(),
    });
    assert_eq!(record.robot, ["B1".to_string(), "B1-small".to_string()]);
    assert!(record.levels.iter().all(|l| l.paired.is_some()));
    assert_eq!(order(&record.levels), record.order);
    // A hopper a quarter the size loses at every level: the order does not depend on the driver.
    assert_eq!(record.order, Order::Holds, "{:?}", record.statements);
    assert!(record.statements[0].starts_with("The order holds at every execution level"));
    // The same design against itself shows no difference anywhere.
    let same = run(&RangeSpec {
        name: "same".into(),
        slot: 0,
        baseline: a.clone(),
        variant: Some(a),
        seeds: (1..=5).collect(),
    });
    assert_eq!(same.order, Order::NoClearDifference);
    assert_eq!(same.robot, ["A (B1)".to_string(), "B (B1)".to_string()]);
}

/// Driver rules 2 (model.rs). Under the first rules a preset stalled a bot for most of a match:
/// its dodge carried it past its shooting spot at full speed, and waiting for a goal that was
/// closed counted as a stall that banned the goal after it opened. Arena seed 3 with the Elite
/// preset collected nothing between 20 s and 120 s.
#[test]
fn driver_rules_2_keep_a_preset_bot_scoring_and_rules_1_stay_as_they_were() {
    let all = levels().unwrap();
    let elite = all.iter().find(|l| l.id == "elite").unwrap();
    let season = arena();
    let second = at_level(&season, 0, elite).unwrap();
    let with = |rules: Option<u32>| {
        let mut s = second.clone();
        s.robots[0].driver.as_mut().unwrap().rules = rules;
        s
    };
    let sum = |s: &Season| (1..=3).map(|seed| points(&play(s, seed), 0)).sum::<i32>();
    let (designed, first, fixed) = (sum(&season), sum(&with(None)), sum(&second));
    // Absent and 1 are the same rules, to the byte.
    let ledger = |s: &Season| serde_json::to_string(&play(s, 3).ledger).unwrap();
    assert_eq!(ledger(&with(None)), ledger(&with(Some(1))));
    assert!(
        first * 3 < designed * 2,
        "the first rules lose over a third to stalls: {first} of {designed}"
    );
    assert!(
        fixed * 10 > designed * 8,
        "an elite driver stays within a fifth of the unprofiled bot: {fixed} of {designed}"
    );
    // The longest time without a pickup while the match is on, seed 3.
    let gap = |s: &Season| {
        let g = play(s, 3);
        let mut ticks: Vec<u32> = (g.ledger.iter())
            .filter(|e| e.robot == Some(0) && e.kind.starts_with("Pickup"))
            .map(|e| e.tick)
            .collect();
        ticks.push(g.tick);
        ticks.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0)
    };
    assert!(gap(&with(None)) > 6000, "{}", gap(&with(None)));
    assert!(gap(&second) < 3000, "{}", gap(&second));
    // A value the engine does not know is refused.
    let mut bad = second.clone();
    bad.robots[0].driver.as_mut().unwrap().rules = Some(3);
    assert!(bad.validate().is_err());
    // The second game: the rules field is accepted and the bot still scores there.
    let mut other = sorting();
    other.robots[0].driver = Some(DriverProfile {
        rules: Some(2),
        ..serde_json::from_str(r#"{"congestion_awareness":0.85,"abandon_ticks":250}"#).unwrap()
    });
    other.validate().unwrap();
    assert!(points(&play(&other, 1), 0) > 0);
}
