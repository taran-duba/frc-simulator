//! `reliability.aim_latency_ticks`: a turret that shoots on the move leads with a chassis velocity
//! that is some ticks old. Without it the lead is exact, so a turret shoots as well driving as
//! standing. Shown on the bundled arena (balls, tank drive) and the bundled sorting season.
use frc_sim::model::{Bot, Role, Season};
use frc_sim::sim::{Game, Input};

fn arena() -> Season {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/arena.json")).unwrap();
    s.robots[0].equipment.as_mut().unwrap().shoot_on_move = Some(true);
    s
}
fn with(s: &Season, latency: Option<u32>) -> Season {
    let mut s = s.clone();
    s.robots[0].reliability = latency
        .map(|n| serde_json::from_value(serde_json::json!({ "aim_latency_ticks": n })).unwrap());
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
/// Shots and goals of robot 0.
fn tally(g: &Game) -> (usize, usize) {
    let mine = || g.ledger.iter().filter(|e| e.robot == Some(0));
    (
        mine().filter(|e| e.kind == "Release").count(),
        mine().filter(|e| e.kind.starts_with("Entry ")).count(),
    )
}

#[test]
fn a_turret_with_aim_latency_misses_while_its_velocity_changes() {
    let s = arena();
    let ledger = |s: &Season| serde_json::to_string(&play(s, 1).ledger).unwrap();
    // Absent and 0 are the exact lead, to the byte.
    assert_eq!(ledger(&with(&s, None)), ledger(&with(&s, Some(0))));
    let (shots, goals) = tally(&play(&with(&s, None), 1));
    let (late_shots, late_goals) = tally(&play(&with(&s, Some(20)), 1));
    assert!(
        shots > 200 && goals * 10 > shots * 7,
        "exact lead: {goals} of {shots}"
    );
    assert!(
        late_goals * 2 < late_shots,
        "0.2 s late on a tank drive that keeps turning: {late_goals} of {late_shots}"
    );
    // More than half a second is refused.
    let mut bad = with(&s, Some(50));
    bad.robots[0]
        .reliability
        .as_mut()
        .unwrap()
        .aim_latency_ticks = Some(51);
    assert!(bad.validate().is_err());
}

#[test]
fn aim_latency_is_accepted_on_a_second_game_and_ignored_without_a_turret() {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/sorting.json")).unwrap();
    s.robots[0].bot = Some(Bot {
        role: Role::Scorer,
        speed_scale: 0.9,
        reaction_ticks: 8,
        steering_noise: 0.02,
    });
    s.phases[0].ticks = 2000;
    // A fixed shooter stands still to shoot: the setting changes nothing for it.
    let ledger = |s: &Season| serde_json::to_string(&play(s, 1).ledger).unwrap();
    assert_eq!(ledger(&with(&s, None)), ledger(&with(&s, Some(30))));
    assert!(tally(&play(&with(&s, Some(30)), 1)).1 > 0);
}
