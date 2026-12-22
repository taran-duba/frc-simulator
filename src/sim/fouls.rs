//! Fouls that need memory across ticks (pins, catches) and the bots' side of keeping rules.
//! What each one costs is season data; nothing here knows a year's game.
use super::*;
use crate::rules::Effect;

/// Ticks of continuous holding before a referee starts counting. An estimate: the count should
/// start on a pin, not on a bump against a wall.
const NOTICE: u32 = 50;
/// A robot slower than this (m/s) is held, not driven along.
const HELD_SPEED: f32 = 0.3;
/// A catch this many ticks after the last one is the same instance (estimated pause in the flow).
pub(super) const CATCH_GAP: u32 = 100;

pub(super) struct Pin {
    origin: [Vector<f32>; 2],
    notice: u32,
    count: u32,
    free: u32,
}

impl Game {
    /// Per target: would a piece robot `i` releases now be fouled when it goes in?
    pub(super) fn release_fouls(&self, i: usize) -> Vec<bool> {
        let rules = self.season.rules.as_deref().unwrap_or_default();
        let d = &self.drivers[i];
        let pose = *self.world.bodies[d.body].position();
        (0..self.season.targets.len())
            .map(|j| {
                let side = self.season.targets[j].side;
                let piece = d.inventory.front().copied();
                let mut ctx = self.context(Trigger::Entry, side, Some(i), piece, Some(j), None);
                ctx.pos = Some(pose.translation.vector.into());
                ctx.footprint = Some((pose, self.season.robots[i].profile.size));
                let own = side == self.season.robots[i].side;
                rules.iter().any(|r| {
                    own && r.on == Trigger::Entry
                        && r.effects
                            .iter()
                            .any(|e| matches!(e, Effect::Penalty(_) | Effect::OpponentAward(_)))
                        && r.when.test(&ctx)
                })
            })
            .collect()
    }
    /// True when a field structure or the perimeter backs robot `j`. Ramps carry robots, so
    /// resting on one does not count.
    fn backed(&self, j: usize, contacts: &Contacts) -> bool {
        let pose = self.world.bodies[self.drivers[j].body].position();
        let [l, w, _] = self.season.robots[j].profile.size;
        let (x, y) = (pose.rotation * Vector::x(), pose.rotation * Vector::y());
        let reach = [0, 1].map(|k| x[k].abs() * l / 2. + y[k].abs() * w / 2. + 0.03);
        let at = pose.translation.vector;
        contacts.blocks.iter().any(|&k| {
            let b = &self.season.blocks[k];
            b.pitch == 0. && b.hinge.is_none() && b.slide.is_none() && b.part_of.is_none()
        }) || (0..2).any(|k| at[k] < reach[k] || at[k] > self.season.field[k] - reach[k])
    }
    /// Counts pins and dispatches `Trigger::Pin` each time a count reaches another full period.
    pub(super) fn observe_pins(&mut self, contacts: &[Contacts]) {
        let Some(rule) = self.season.pinning.clone() else {
            return;
        };
        if self.season.phases[self.phase].control == Control::Coast {
            self.pins.clear();
            return;
        }
        let n = self.drivers.len();
        let at: Vec<_> = (0..n)
            .map(|i| *self.world.bodies[self.drivers[i].body].translation())
            .collect();
        let backed: Vec<_> = (0..n).map(|i| self.backed(i, &contacts[i])).collect();
        let holds = |a: usize, b: usize| {
            self.season.robots[a].side != self.season.robots[b].side
                && contacts[a].robots.contains(&self.drivers[b].body)
                && backed[b]
                && !backed[a]
                && self.world.bodies[self.drivers[b].body].linvel().xy().norm() < HELD_SPEED
        };
        let held: Vec<(usize, usize)> = (0..n)
            .flat_map(|a| (0..n).map(move |b| (a, b)))
            .filter(|&(a, b)| holds(a, b))
            .collect();
        for &(a, b) in &held {
            self.pins.entry((a, b)).or_insert(Pin {
                origin: [at[a], at[b]],
                notice: 0,
                count: 0,
                free: 0,
            });
        }
        let mut due = vec![];
        self.pins.retain(|&(a, b), pin| {
            if pin.notice < NOTICE {
                pin.notice += 1;
                return held.contains(&(a, b));
            }
            // The count ends when the pinning robot is pinned itself.
            if held.iter().any(|&(_, x)| x == a) {
                return false;
            }
            let far = |v: Vector<f32>| v.xy().norm() >= rule.distance;
            if far(at[a] - at[b]) || far(at[a] - pin.origin[0]) || far(at[b] - pin.origin[1]) {
                pin.free += 1;
                return pin.free <= rule.ticks;
            }
            pin.free = 0;
            pin.count += 1;
            if pin.count.is_multiple_of(rule.ticks) {
                due.push((a, b, pin.count / rule.ticks));
            }
            true
        });
        for (a, b, periods) in due {
            self.pin_periods = periods;
            let side = self.season.robots[a].side;
            self.dispatch_event(
                Trigger::Pin,
                side,
                Some(a),
                None,
                None,
                Some((b, &contacts[b])),
            );
        }
    }
    /// Where a bot that is being counted for a pin backs off to: straight away from the robot
    /// it holds, past the release distance.
    pub(super) fn unpin(&self, i: usize) -> Option<Vector<f32>> {
        let rule = self.season.pinning.as_ref()?;
        self.season.robots[i].bot.as_ref()?;
        let b = self
            .pins
            .iter()
            .find(|((a, _), p)| *a == i && p.notice >= NOTICE && p.count >= rule.ticks / 3)?
            .0
             .1;
        let at = |j: usize| flat((*self.world.bodies[self.drivers[j].body].translation()).into());
        let away = (at(i) - at(b)).try_normalize(0.001)?;
        let [l, w] = self.season.field;
        let goal = at(b) + away * (rule.distance + 0.5);
        Some(vector![
            goal.x.clamp(0.6, l - 0.6),
            goal.y.clamp(0.6, w - 0.6),
            0.
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn season(edit: impl FnOnce(&mut serde_json::Value)) -> Season {
        let mut v: serde_json::Value =
            serde_json::from_str(include_str!("../../seasons/range.json")).unwrap();
        v["coverage"].as_array_mut().unwrap().push(
            json!({"source":"Test","status":"Approximate","impact":"Synthetic.","required":false}),
        );
        edit(&mut v);
        serde_json::from_value(v).unwrap()
    }
    fn fouls(g: &Game) -> Vec<(u32, &str)> {
        g.ledger
            .iter()
            .filter(|e| e.kind.contains("OpponentAward"))
            .map(|e| (e.tick, e.kind.as_str()))
            .collect()
    }

    /// B1 drives into an opponent parked against the far wall and keeps pushing.
    fn pin_game(bot: bool) -> Game {
        let s = season(|v| {
            let w = v["field"][1].as_f64().unwrap();
            v["blocks"] = json!([]);
            v["pinning"] = json!({"ticks":300,"distance":1.83});
            v["rules"] = json!([
                {"id":"first","source":"Test","on":"Pin","when":{"Not":{"PinPeriodsAtLeast":2}},"effects":[{"OpponentAward":5}]},
                {"id":"held","source":"Test","on":"Pin","when":{"PinPeriodsAtLeast":2},"effects":[{"OpponentAward":15}]}
            ]);
            let mut a = v["robots"][0].clone();
            a["route"] = json!([]);
            a["preload"] = json!(0);
            let mut b = a.clone();
            b["id"] = json!("R9");
            b["side"] = json!(1 - a["side"].as_u64().unwrap());
            b["start"] = json!([2.5, w - 0.6, 0.]);
            b["equipment"] = json!({"intake":false,"shooter":false,"place":false,"climb":false,"intake_edge":"Front","transfer_ticks":0,"elevation_spread":0.});
            a["start"] = json!([2.5, w - 1.5, 0.]);
            if bot {
                a["bot"] = json!({"role":"Defender","speed_scale":1.,"reaction_ticks":1,"steering_noise":0.});
            }
            v["robots"] = json!([a, b]);
        });
        Game::new(s, 1, (!bot).then_some(0)).unwrap()
    }

    #[test]
    fn a_held_pin_costs_a_minor_then_majors_every_period() {
        let mut g = pin_game(false);
        g.practice(None).unwrap();
        // Field-relative forward is +Y, toward the wall.
        let push = Input {
            y: 1.,
            ..Default::default()
        };
        for _ in 0..1100 {
            g.step(push);
        }
        let seen = fouls(&g);
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert!(seen[0].1.contains("first") && seen[0].0 >= 300 + NOTICE);
        assert!(seen[1..].iter().all(|(_, k)| k.contains("held")));
        assert_eq!(seen[2].0 - seen[1].0, 300);
        assert_eq!(g.score[1], 35);
    }

    #[test]
    fn a_counted_pin_ends_after_the_robots_separate() {
        let mut g = pin_game(false);
        g.practice(None).unwrap();
        for t in 0..1400 {
            g.step(Input {
                y: if t < 250 {
                    1.
                } else if t < 450 {
                    -1.
                } else {
                    0.
                },
                ..Default::default()
            });
        }
        assert!(fouls(&g).is_empty(), "{:?}", fouls(&g));
        assert!(g.pins.is_empty());
    }

    #[test]
    fn a_bot_backs_off_before_the_count_runs_out() {
        let mut g = pin_game(true);
        g.practice(None).unwrap();
        let at = |g: &Game, i: usize| *g.world.bodies[g.drivers[i].body].translation();
        g.pins.insert(
            (0, 1),
            Pin {
                origin: [at(&g, 0), at(&g, 1)],
                notice: NOTICE,
                count: 100,
                free: 0,
            },
        );
        for _ in 0..200 {
            g.step(Input::default());
        }
        assert!((at(&g, 0) - at(&g, 1)).xy().norm() >= 1.83);
        assert!(fouls(&g).is_empty());
    }

    #[test]
    fn a_piece_is_fresh_from_a_target_only_until_it_lands() {
        let s = season(|v| {
            v["rules"] = json!([{"id":"catch","source":"Test","on":"Catch","when":"Always","effects":[{"OpponentAward":5}]}]);
        });
        let mut g = Game::new(s, 1, Some(0)).unwrap();
        g.practice(None).unwrap();
        g.spawn([2., 1., 1.]).unwrap();
        let id = g.balls.len() - 1;
        g.balls[id].fresh = true;
        g.step(Input::default());
        assert!(g.balls[id].fresh, "still in the air");
        for _ in 0..100 {
            g.step(Input::default());
        }
        assert!(!g.balls[id].fresh, "on the floor");
        // Pieces taken within the gap are one instance; a later one is another.
        for (tick, expected) in [(0, 1), (50, 1), (300, 2)] {
            g.tick = 1000 + tick;
            g.dispatch(Trigger::Catch, 0, Some(0), Some(id), None);
            assert_eq!(fouls(&g).len(), expected);
        }
    }

    // A piece kept fresh in front of the intake: a driver takes it and is called for the catch,
    // a bot leaves it alone.
    #[test]
    fn a_bot_lets_a_piece_from_a_target_land_where_catching_is_a_foul() {
        for bot in [false, true] {
            let s = season(|v| {
                v["rules"] = json!([{"id":"catch","source":"Test","on":"Catch","when":"Always","effects":[{"OpponentAward":5}]}]);
                v["robots"][0]["route"] = json!([]);
                v["robots"][0]["preload"] = json!(0);
                if bot {
                    v["robots"][0]["bot"] = json!({"role":"Scorer","speed_scale":1.,"reaction_ticks":1,"steering_noise":0.});
                }
            });
            let mut g = Game::new(s, 1, (!bot).then_some(0)).unwrap();
            g.practice(None).unwrap();
            // The range's one staged piece, 1.6 m ahead of the robot.
            let id = 0;
            for _ in 0..300 {
                g.balls[id].fresh = matches!(g.balls[id].life, Life::Free(_));
                g.step(Input {
                    x: 0.5,
                    intake: true,
                    ..Input::default()
                });
            }
            let taken = g
                .ledger
                .iter()
                .any(|e| e.kind == "Pickup" && e.piece == Some(id));
            assert_eq!(
                (taken, fouls(&g).len()),
                (!bot, usize::from(!bot)),
                "bot {bot}"
            );
        }
    }

    #[test]
    fn a_release_foul_is_seen_before_the_shot() {
        let zone = |x: f64| {
            season(|v| {
                v["rules"] = json!([{"id":"zone","source":"Test","on":"Entry",
                    "when":{"Not":{"Overlaps":{"min":[x,0,0],"max":[x + 1.,50,10]}}},
                    "effects":[{"OpponentAward":15}]}]);
            })
        };
        let x = f64::from(zone(0.).robots[0].start[0]);
        let seen = |s: Season| Game::new(s, 1, None).unwrap().release_fouls(0);
        assert!(!seen(zone(x - 0.5))[0], "inside the zone");
        assert!(seen(zone(x + 3.))[0], "outside the zone");
    }
}
