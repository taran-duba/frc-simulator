//! Advice for season authors: things a season that validates can still get wrong, each with what
//! to add. Nothing here names a game. `season` reads the data alone (validate-season prints it);
//! `matches` reads what bots did in played matches (the seeds command prints it).
//!
//! Advice never stops a season from loading. It exists because a draft made on kickoff day from
//! kit/ alone has nobody to notice that, say, a foul zone was never given to the bots.
use crate::model::{Season, Status, Task};
use crate::rules::{Condition, Effect, Rule, Trigger};
use crate::sim::Event;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Advice {
    /// Stable code, `A_` from the data and `D_` from played matches.
    pub code: &'static str,
    /// JSON pointer to what the advice is about.
    pub path: String,
    /// What is wrong and what to add.
    pub text: String,
}
fn advice(code: &'static str, path: String, text: String) -> Advice {
    Advice { code, path, text }
}

fn penalizes(r: &Rule) -> bool {
    (r.effects.iter()).any(|e| matches!(e, Effect::Penalty(_) | Effect::OpponentAward(_)))
}
/// The alliances a rule can penalize: a `Side` or `RobotSide` that must hold names one,
/// otherwise both.
fn sides(c: &Condition) -> Vec<usize> {
    fn named(c: &Condition) -> Option<usize> {
        match c {
            Condition::Side(n) | Condition::RobotSide(n) => Some(*n),
            Condition::All(cs) => cs.iter().find_map(named),
            _ => None,
        }
    }
    named(c).map_or(vec![0, 1], |n| vec![n])
}
fn negated_boxes(c: &Condition, under_not: bool) -> bool {
    match c {
        Condition::Inside { .. } | Condition::Overlaps { .. } => under_not,
        Condition::All(cs) | Condition::Any(cs) => cs.iter().any(|c| negated_boxes(c, under_not)),
        Condition::Not(c) => negated_boxes(c, true),
        _ => false,
    }
}

/// Advice from the season data alone.
pub fn season(s: &Season) -> Vec<Advice> {
    let mut out = vec![];
    let rules = s.rules.as_deref().unwrap_or_default();
    let avoid = s.bot_avoid.as_deref().unwrap_or_default();
    let phase_ids = |r: &Rule| {
        fn phases(c: &Condition, out: &mut Vec<String>) {
            match c {
                Condition::Phase(p) => out.push(p.clone()),
                Condition::All(cs) | Condition::Any(cs) => cs.iter().for_each(|c| phases(c, out)),
                _ => {}
            }
        }
        let mut found = vec![];
        phases(&r.when, &mut found);
        found
    };
    for (i, r) in rules.iter().enumerate() {
        if !penalizes(r) {
            continue;
        }
        let zone_rule = r.on == Trigger::RobotEnter;
        let contact = matches!(
            r.on,
            Trigger::OpponentContact | Trigger::OpponentInteraction
        );
        if !zone_rule && !contact {
            continue;
        }
        let boxes = r.zones();
        let only_negated = boxes.is_empty() && negated_boxes(&r.when, false);
        // A contact foul without a positive box applies everywhere, or everywhere past a line a
        // zone rule already guards: there is no area of its own to stay out of.
        if contact && boxes.is_empty() {
            continue;
        }
        for side in sides(&r.when) {
            let bots = (s.robots.iter()).any(|x| x.side == side && x.bot.is_some());
            if !bots || avoid.iter().any(|a| a.rule == r.id && a.side == side) {
                continue;
            }
            let phases = phase_ids(r);
            let entry = if phases.is_empty() {
                format!("{{\"rule\":\"{}\",\"side\":{side}}}", r.id)
            } else {
                format!(
                    "{{\"rule\":\"{}\",\"side\":{side},\"phases\":{:?}}}",
                    r.id, phases
                )
            };
            let text = if only_negated {
                format!(
                    "Foul rule {} ({}) is written only as \"not inside\" a box, so bots of alliance {side} have no area to stay out of and will take it. Add a positive Overlaps or Inside box to its condition that covers where the foul happens (the far side of the line, the opponent's zone), then add {entry} to bot_avoid.",
                    r.id, r.source
                )
            } else if zone_rule {
                format!(
                    "Foul rule {} ({}) fires when a robot of alliance {side} enters its zone, and bot_avoid does not name it for that alliance, so bots will drive in. Add {entry} to bot_avoid, unless a real collider already keeps robots out.",
                    r.id, r.source
                )
            } else {
                format!(
                    "Contact foul rule {} ({}) applies inside a zone and bot_avoid does not name it for alliance {side}. If bots of that alliance have no business there, add {entry} to bot_avoid.",
                    r.id, r.source
                )
            };
            out.push(advice("A_AVOID", format!("/rules/{i}"), text));
        }
    }
    let unnamed = |kind: &str,
                   n: usize,
                   id: &str,
                   label: &Option<String>,
                   out: &mut Vec<Advice>| {
        if label.is_none() {
            out.push(advice(
                "A_LABEL",
                format!("/{kind}/{n}"),
                format!("{id} has no label. People see labels, not ids: add the manual's name for it as \"label\"."),
            ));
        }
    };
    for (n, t) in s.targets.iter().enumerate() {
        unnamed("targets", n, &t.id, &t.label, &mut out);
    }
    for (n, t) in s.stations.iter().flatten().enumerate() {
        unnamed("stations", n, &t.id, &t.label, &mut out);
    }
    for (n, t) in s.sources.iter().flatten().enumerate() {
        unnamed("sources", n, &t.id, &t.label, &mut out);
    }
    for (n, p) in s.pieces().enumerate() {
        let path = if n == 0 {
            "/piece".to_string()
        } else {
            format!("/extra_pieces/{}", n - 1)
        };
        if p.color.is_none() {
            out.push(advice(
                "A_COLOR",
                path.clone(),
                format!("Piece {} has no color and is drawn in the default one. Add its real \"color\" as #RRGGBB.", p.id),
            ));
        }
        if s.soft_pieces == Some(true) && p.soft.is_none() {
            out.push(advice(
                "A_SOFT",
                path,
                format!("soft_pieces is on but piece {} has no \"soft\" block, so it stays rigid. Add one (MECHANICS.md, \"Soft pieces\") or say in coverage that it is rigid.", p.id),
            ));
        } else if s.soft_pieces != Some(true) && p.soft.is_some() {
            out.push(advice(
                "A_SOFT",
                path,
                format!("Piece {} has a \"soft\" block but soft_pieces is not true, so matches play it rigid and only the bench squashes it. Set \"soft_pieces\": true if matches should too.", p.id),
            ));
        }
    }
    // A place station set back inside a structure farther than any arm of its alliance reaches:
    // a bot drives up, stands against the structure holding its piece and never places.
    for (n, t) in s.stations.iter().flatten().enumerate() {
        if t.kind != Task::Place || t.from_climb.is_some() {
            continue;
        }
        // How far inside an upright, unturned block the station's centre lies, in plan.
        let depth = (s.blocks.iter())
            .filter(|b| {
                b.hinge.is_none()
                    && b.slide.is_none()
                    && b.yaw.is_none()
                    && b.pitch.abs() < 0.01
                    && b.center[2] - b.size[2] / 2. < 0.3
            })
            .filter_map(|b| {
                let dx = b.size[0] / 2. - (t.center[0] - b.center[0]).abs();
                let dy = b.size[1] / 2. - (t.center[1] - b.center[1]).abs();
                (dx > 0. && dy > 0.).then(|| (dx.min(dy), b.id.as_str()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((depth, block)) = depth else {
            continue;
        };
        let robots: Vec<_> = (s.robots.iter())
            .filter(|r| r.side == t.side && r.can(crate::model::Action::Place))
            .collect();
        // The bot stands with its front against the block, at most 95 % of its reach away.
        let need = |r: &crate::model::Robot| depth + r.profile.size[0].min(r.profile.size[1]) / 2.;
        let reaches = |r: &crate::model::Robot| {
            r.arm.as_ref().is_some_and(|a| {
                0.95 * a.reach >= need(r)
                    && (t.center[2] - r.profile.size[2] / 2.).abs() <= a.height
            })
        };
        if !robots.is_empty() && !robots.iter().any(|r| reaches(r)) {
            let r = robots[0];
            out.push(advice(
                "A_REACH",
                format!("/stations/{n}"),
                format!(
                    "Station {} lies {depth:.2} m inside block {block}, and no robot of alliance {} can reach it: robot {} would need arm.reach of at least {:.2} m (the depth plus half its chassis, with 5 % to spare) and arm.height of at least {:.2} m, and has {} and {}. Put the station's center where the piece really rests and check it against the arm, or lengthen the arm.",
                    t.id,
                    t.side,
                    r.id,
                    need(r) / 0.95,
                    (t.center[2] - r.profile.size[2] / 2.).abs(),
                    r.arm.as_ref().map_or("no arm".to_string(), |a| format!("reach {}", a.reach)),
                    r.arm.as_ref().map_or("no arm".to_string(), |a| format!("height {}", a.height)),
                ),
            ));
        }
    }
    // A piece type no robot takes: allowed_pieces left out means the primary piece only.
    for (n, p) in s.pieces().enumerate() {
        for side in 0..2 {
            let robots: Vec<_> = s.robots.iter().filter(|r| r.side == side).collect();
            let wanted = (s.targets.iter())
                .any(|t| t.side == side && s.piece_index(t.piece_type.as_deref()) == Some(n))
                || (s.stations.iter().flatten()).any(|t| {
                    t.side == side
                        && t.kind == Task::Place
                        && s.piece_index(t.piece_type.as_deref()) == Some(n)
                });
            if wanted && !robots.is_empty() && !robots.iter().any(|r| r.accepts(s, n)) {
                out.push(advice(
                    "A_PIECE",
                    "/robots".into(),
                    format!("No robot of alliance {side} accepts piece {}, though that alliance has a goal or station for it. A robot without allowed_pieces takes the primary piece only: add allowed_pieces with every type the robot handles, for example [{}].", p.id,
                        s.pieces().map(|q| format!("\"{}\"", q.id)).collect::<Vec<_>>().join(", ")),
                ));
            }
        }
    }
    let full = s.robots.len() > 1;
    if full && s.robot_limits.is_none() {
        out.push(advice(
            "A_LIMITS",
            "/robot_limits".into(),
            "No robot_limits, so nobody is stopped from building or comparing an illegal robot. Declare every limit of the manual's robot construction section (MECHANICS.md, \"Robot construction limits\").".into(),
        ));
    }
    if full && s.start_zones.is_none() {
        out.push(advice(
            "A_START",
            "/start_zones".into(),
            "No start_zones, so a robot may start anywhere. Declare the manual's starting line or areas for each alliance.".into(),
        ));
    }
    for (n, r) in s.robots.iter().enumerate() {
        if full && r.bot.is_none() {
            out.push(advice(
                "A_BOT",
                format!("/robots/{n}"),
                format!("Robot {} has no bot policy, so it stands still (or only follows its route) whenever no person drives it, and comparisons cannot play it. Give it \"bot\" with a role.", r.id),
            ));
        }
    }
    if s.engine_rules.is_none_or(|n| n < 2) {
        out.push(advice(
            "A_ENGINE_RULES",
            "/engine_rules".into(),
            "engine_rules is not 2, so the game plays with the first rules, kept only so older games replay exactly: bots fill their hoppers with pieces that have nowhere left to score and then stand idle, and a piece crushed into the floor can drop out of the field. Set \"engine_rules\": 2 in a new game.".into(),
        ));
    }
    let ruled = |d: &crate::model::DriverProfile| {
        crate::sim::driver::behavioural(d) && d.rules.is_none_or(|n| n < 2)
    };
    let stale = "sets driver behaviour without \"rules\": 2. Under the first driver rules a bot can stand idle with a full hopper for much of a match (MECHANICS.md, bot_driver). Add \"rules\": 2.";
    if s.bot_driver.as_ref().is_some_and(ruled) {
        out.push(advice(
            "A_DRIVER_RULES",
            "/bot_driver".into(),
            format!("bot_driver {stale}"),
        ));
    }
    for (n, r) in s.robots.iter().enumerate() {
        if r.driver.as_ref().is_some_and(ruled) {
            out.push(advice(
                "A_DRIVER_RULES",
                format!("/robots/{n}/driver"),
                format!("The driver of robot {} {stale}", r.id),
            ));
        }
    }
    for (n, r) in s.robots.iter().enumerate() {
        let turret = (r.equipment.as_ref()).is_some_and(|e| e.shoot_on_move == Some(true));
        let late = (r.reliability.as_ref()).and_then(|x| x.aim_latency_ticks);
        if turret && late.is_none() {
            out.push(advice(
                "A_LEAD",
                format!("/robots/{n}"),
                format!("Robot {} shoots on the move with an exact lead, so it shoots as well driving as standing. Give it reliability.aim_latency_ticks (an estimate; MECHANICS.md, Mechanisms) and compare it with shoot_on_move off before trusting what the turret is worth.", r.id),
            ));
        }
    }
    // A structure whose top is less than a piece radius under a goal's opening stops every shot
    // on its roof before the piece crosses the opening.
    for (n, t) in s.targets.iter().enumerate() {
        let kind = s.piece_index(t.piece_type.as_deref()).unwrap_or(0);
        let radius = s.piece_at(kind).height_radius();
        for b in &s.blocks {
            if b.hinge.is_some() || b.slide.is_some() || b.pitch.abs() > 0.01 {
                continue;
            }
            let top = b.center[2] + b.size[2] / 2.;
            let gap = t.center[2] - top;
            let (dx, dy) = (
                (t.center[0] - b.center[0]).abs(),
                (t.center[1] - b.center[1]).abs(),
            );
            // In plan the opening lies over the block (yaw ignored: the block's larger half).
            let half = b.size[0].max(b.size[1]) / 2.;
            let over = if b.yaw.is_some() {
                dx < half && dy < half
            } else {
                dx < b.size[0] / 2. && dy < b.size[1] / 2.
            };
            if over && gap > -0.001 && gap < radius {
                out.push(advice(
                    "A_ROOF",
                    format!("/targets/{n}"),
                    format!(
                        "The top of block {} is {:.3} m under the opening of {}, less than the piece's {:.3} m radius, so a piece comes to rest on it before it crosses the opening and nothing scores. Lower the block's top or raise the target's center to at least one piece radius above it.",
                        b.id, gap, t.id, radius
                    ),
                ));
            }
        }
    }
    for (i, r) in rules.iter().enumerate() {
        let scores = r.effects.iter().any(|e| {
            matches!(
                e,
                Effect::Award(_) | Effect::Penalty(_) | Effect::OpponentAward(_) | Effect::Rank(_)
            )
        });
        if scores && !s.coverage.iter().any(|c| c.source == r.source) {
            out.push(advice(
                "A_COVERAGE",
                format!("/rules/{i}"),
                format!("Rule {} changes the score but no coverage entry has its source \"{}\". Add one, so the review list shows it with its status.", r.id, r.source),
            ));
        }
    }
    if full
        && s.stations.iter().flatten().any(|t| t.kind == Task::Climb)
        && !s.robots.iter().any(|r| r.arm.is_some())
    {
        out.push(advice(
            "A_ARM",
            "/robots".into(),
            "The season has climb stations but no default robot has an arm, so nobody can try the climb. Give the default robots \"arm\" and equipment.climb.".into(),
        ));
    }
    if s.coverage
        .iter()
        .any(|c| c.required && c.status == Status::Unsupported)
    {
        out.push(advice(
            "A_REQUIRED",
            "/coverage".into(),
            "A required rule is Unsupported: the game cannot be played as the manual describes. This is a blocker for review, not something to work around.".into(),
        ));
    }
    out
}

/// What one played match contributes to [`matches`].
pub struct Played<'a> {
    pub ledger: &'a [Event],
}

/// Advice from played bot matches: what the data alone cannot show.
pub fn matches(s: &Season, played: &[Played]) -> Vec<Advice> {
    let mut out = vec![];
    let n = played.len();
    if n == 0 {
        return out;
    }
    let rules = s.rules.as_deref().unwrap_or_default();
    let mut fouls: BTreeMap<(String, usize), usize> = BTreeMap::new();
    let mut fouled: BTreeMap<(String, usize), usize> = BTreeMap::new();
    let mut hits: BTreeMap<String, usize> = BTreeMap::new();
    for p in played {
        let mut seen = std::collections::BTreeSet::new();
        for e in p.ledger {
            let mut words = e.kind.split(' ');
            match (words.next(), words.next(), words.next()) {
                (Some("Rule"), Some(id), Some(effect))
                    if effect.starts_with("Penalty(") || effect.starts_with("OpponentAward(") =>
                {
                    // The fouling alliance: a penalty lands on its own side, an award on the other.
                    let side = if effect.starts_with("Penalty(") {
                        e.side
                    } else {
                        1 - e.side
                    };
                    *fouls.entry((id.to_string(), side)).or_default() += 1;
                    if seen.insert((id.to_string(), side)) {
                        *fouled.entry((id.to_string(), side)).or_default() += 1;
                    }
                }
                (Some(kind @ ("Entry" | "Place" | "Climb" | "Feed" | "Supply")), Some(id), _) => {
                    *hits.entry(format!("{kind} {id}")).or_default() += 1;
                }
                _ => {}
            }
        }
    }
    for ((id, side), count) in &fouls {
        let per = *count as f64 / n as f64;
        let Some((i, r)) = rules.iter().enumerate().find(|(_, r)| r.id == *id) else {
            continue;
        };
        let named = (s.bot_avoid.iter().flatten()).any(|a| a.rule == *id && a.side == *side);
        // More than one a match is too many for any foul. A zone foul bots were never told
        // about is reported as soon as it shows in a quarter of the matches.
        let often = fouled[&(id.clone(), *side)] * 4 >= n;
        if per <= 1. && !(r.on == Trigger::RobotEnter && !named && often) {
            continue;
        }
        let fix = if r.on == Trigger::RobotEnter && !named {
            format!("Its zone is not in bot_avoid for alliance {side}: add it (validate-season shows the entry under advice, code A_AVOID).")
        } else if named {
            "bot_avoid already names it, so bots are being pushed in or the zone seals a lane: check the boxes and the robots' routes.".to_string()
        } else {
            "Check the rule's condition and rearm against the manual: a real match rarely sees this many.".to_string()
        };
        out.push(advice(
            "D_FOUL",
            format!("/rules/{i}"),
            format!("Bots of alliance {side} took foul {id} ({}) {per:.1} times a match, in {} of {n} matches. That distorts scores and ranking points. {fix}", r.source, fouled[&(id.clone(), *side)]),
        ));
    }
    let unused = |kind: &str, what: &str, n_path: String, id: &str, out: &mut Vec<Advice>| {
        if !hits.contains_key(&format!("{kind} {id}")) {
            out.push(advice("D_UNUSED", n_path, format!("{what} {id} was never used in {n} bot matches. Check that bots can reach it and that a default robot has the mechanism for it, or it cannot be practised or compared.")));
        }
    };
    for (k, t) in s.targets.iter().enumerate() {
        // A goal nothing scores in: only if robots can shoot at all.
        if s.robots.iter().any(|r| r.side == t.side && r.bot.is_some()) {
            unused("Entry", "Target", format!("/targets/{k}"), &t.id, &mut out);
        }
    }
    let stations = s.stations.as_deref().unwrap_or_default();
    // Stations in a group or a ladder count together: one use shows the structure works.
    let used_group = |t: &crate::model::Station, kind: &str| {
        stations.iter().any(|u| {
            u.kind == t.kind
                && u.side == t.side
                && (u.id == t.id
                    || (t.group.is_some() && u.group == t.group)
                    || (t.ladder.is_some() && u.ladder == t.ladder)
                    || (t.kind == Task::Climb
                        && (u.center[0] - t.center[0]).hypot(u.center[1] - t.center[1]) < 0.1)
                    || (t.kind == Task::Place && u.piece_type == t.piece_type))
                && hits.contains_key(&format!("{kind} {}", u.id))
        })
    };
    let mut reported = std::collections::BTreeSet::new();
    for (k, t) in stations.iter().enumerate() {
        let kind = match t.kind {
            Task::Place => "Place",
            Task::Climb => "Climb",
            Task::Park => continue,
        };
        let key = (kind, t.side, t.piece_type.clone(), t.kind == Task::Climb);
        if !used_group(t, kind) && reported.insert(key) {
            let what = if t.kind == Task::Climb {
                "No climb station like"
            } else {
                "No place station like"
            };
            out.push(advice("D_UNUSED", format!("/stations/{k}"), format!("{what} {} was used by alliance {} in {n} bot matches. Check that bots can reach it, that its phases are right and that a default robot has the arm for it.", t.id, t.side)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn arena() -> Season {
        serde_json::from_str(include_str!("../seasons/arena.json")).unwrap()
    }
    fn codes(a: &[Advice]) -> Vec<&'static str> {
        a.iter().map(|a| a.code).collect()
    }
    #[test]
    fn a_foul_zone_bots_were_never_told_about_is_named_with_the_entry_to_add() {
        let good = arena();
        assert!(
            !codes(&season(&good)).contains(&"A_AVOID"),
            "{:?}",
            season(&good)
        );
        // The 2026 mistake: a zone foul with nothing in bot_avoid.
        let mut s = good.clone();
        s.bot_avoid = None;
        let found: Vec<Advice> = (season(&s).into_iter())
            .filter(|a| a.code == "A_AVOID")
            .collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found[0]
                .text
                .contains("{\"rule\":\"keep_blue\",\"side\":1}"),
            "{}",
            found[0].text
        );
        // And its second half: the condition has only a negated box.
        let rule = s.rules.as_mut().unwrap();
        let k = rule.iter().position(|r| r.id == "keep_red").unwrap();
        rule[k].when = Condition::All(vec![
            Condition::Side(0),
            Condition::Not(Box::new(Condition::Overlaps {
                min: [0., 0., 0.],
                max: [13., 8., 3.],
            })),
        ]);
        let found: Vec<Advice> = (season(&s).into_iter())
            .filter(|a| a.code == "A_AVOID" && a.path == format!("/rules/{k}"))
            .collect();
        assert_eq!(found.len(), 1);
        assert!(
            found[0]
                .text
                .contains("Add a positive Overlaps or Inside box"),
            "{}",
            found[0].text
        );
        // An alliance without bots has nobody to keep out.
        for r in s.robots.iter_mut().filter(|r| r.side == 0) {
            r.bot = None;
        }
        assert!(!season(&s)
            .iter()
            .any(|a| a.code == "A_AVOID" && a.path == format!("/rules/{k}")));
    }
    #[test]
    fn a_roof_under_an_opening_a_missing_label_and_old_driver_rules_are_named() {
        // A second game with other pieces: the bundled sorting season.
        let mut s: Season = serde_json::from_str(include_str!("../seasons/sorting.json")).unwrap();
        let before = codes(&season(&s));
        assert!(!before.contains(&"A_ROOF") && !before.contains(&"A_DRIVER_RULES"));
        let t = s.targets[0].clone();
        let radius = s
            .piece_at(s.piece_index(t.piece_type.as_deref()).unwrap())
            .height_radius();
        s.blocks.push(
            serde_json::from_value(serde_json::json!({
            "id":"roof","side":null,"center":[t.center[0],t.center[1],t.center[2]-radius/2.-0.1],
            "size":[0.5,0.5,0.2],"pitch":0.0}))
            .unwrap(),
        );
        s.targets[0].label = None;
        s.robots[0].driver = Some(serde_json::from_str(r#"{"aim_error":0.03}"#).unwrap());
        let found = season(&s);
        for code in ["A_ROOF", "A_LABEL", "A_DRIVER_RULES"] {
            assert!(codes(&found).contains(&code), "{code}: {found:?}");
        }
        s.robots[0].driver.as_mut().unwrap().rules = Some(2);
        assert!(!codes(&season(&s)).contains(&"A_DRIVER_RULES"));
    }
    fn event(kind: &str, side: usize) -> Event {
        Event {
            id: 0,
            tick: 1,
            phase: 0,
            kind: kind.into(),
            robot: Some(0),
            piece: None,
            side,
            delta: 0,
        }
    }
    #[test]
    fn played_matches_name_a_frequent_foul_and_things_nobody_used() {
        let mut s = arena();
        s.bot_avoid = None;
        // keep_red is alliance 0's zone foul; its award goes to alliance 1.
        let foul = [event("Rule keep_red OpponentAward(5)", 1)];
        let clean = [event("Entry goal_blue", 0), event("Entry goal_red", 1)];
        let games = [&foul[..], &clean[..], &clean[..], &clean[..]];
        let played: Vec<Played> = games.iter().map(|g| Played { ledger: g }).collect();
        let found = matches(&s, &played);
        let foul_advice: Vec<&Advice> = found.iter().filter(|a| a.code == "D_FOUL").collect();
        assert_eq!(foul_advice.len(), 1, "{found:?}");
        assert!(foul_advice[0]
            .text
            .contains("Bots of alliance 0 took foul keep_red"));
        assert!(foul_advice[0]
            .text
            .contains("not in bot_avoid for alliance 0"));
        // Once in eight matches is not reported for a zone foul.
        let rare: Vec<Played> = (0..8)
            .map(|k| Played {
                ledger: if k == 0 { &foul[..] } else { &clean[..] },
            })
            .collect();
        assert!(!matches(&s, &rare).iter().any(|a| a.code == "D_FOUL"));
        // Goals were used; no station was.
        assert!(!found
            .iter()
            .any(|a| a.code == "D_UNUSED" && a.path.starts_with("/targets")));
        assert!(found
            .iter()
            .any(|a| a.code == "D_UNUSED" && a.path.starts_with("/stations")));
        let only_blue = [event("Entry goal_blue", 0)];
        let one = [Played { ledger: &only_blue }];
        let unused = matches(&s, &one);
        assert!(unused
            .iter()
            .any(|a| a.code == "D_UNUSED" && a.text.contains("goal_red")));
    }
}
