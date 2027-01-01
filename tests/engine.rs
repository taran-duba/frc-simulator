use frc_sim::{model::*, package::*, sim::*};
fn range() -> Season {
    serde_json::from_str(include_str!("../seasons/range.json")).unwrap()
}
fn run(g: &mut Game, ticks: usize, cmd: Input) {
    for _ in 0..ticks {
        g.step(cmd);
        assert!(g.conserved())
    }
}
#[test]
fn bot_cycle_is_repeatable() {
    let mut a = Game::new(range(), 42, None).unwrap();
    let mut b = Game::new(range(), 42, None).unwrap();
    for g in [&mut a, &mut b] {
        run(g, 1001, Input::default());
        assert!(g.done());
        assert_eq!(g.tick, 1000);
        assert_eq!(g.snapshot().score, [3, 0]);
        assert_eq!(
            g.ledger.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            ["Pickup", "Release", "Entry basket"]
        );
        assert!(g.ledger.iter().all(|e| e.piece == Some(0)))
    }
    assert_eq!(a.ledger, b.ledger)
}
#[test]
fn a_ring_scores_in_a_target_like_a_ball() {
    let mut s = range();
    s.piece.tube = Some(Tube {
        length: 0.05,
        bore: s.piece.radius * 0.7,
    });
    s.piece.color = Some("#F26B1D".into());
    let mut g = Game::new(s.clone(), 42, None).unwrap();
    run(&mut g, 1001, Input::default());
    assert_eq!(g.snapshot().score, [3, 0]);
    assert!(g.ledger.iter().any(|e| e.kind == "Entry basket"));
    s.piece.color = Some("orange".into());
    assert!(s
        .validate()
        .unwrap_err()
        .to_string()
        .contains("E_RANGE /piece"));
}
#[test]
fn a_delayed_counter_change_is_a_timer() {
    // The window opens at the start; a basket inside it earns the bonus, one after it closes does not.
    let score = |close: u32| {
        let mut s = range();
        s.rules = Some(
            serde_json::from_value(serde_json::json!([
                {"id":"open","source":"t","on":"PhaseStart","when":{"Side":0},"effects":[
                    {"Transition":{"after":0,"change":{"Counter":{"key":"window","value":1}}}},
                    {"Transition":{"after":close,"change":{"Counter":{"key":"window","value":0}}}}]},
                {"id":"bonus","source":"t","on":"Entry","when":{"CounterAtLeast":{"key":"window","value":1}},"effects":[{"Award":5}]}
            ]))
            .unwrap(),
        );
        s.coverage =
            serde_json::from_value(serde_json::json!([{"source":"t","status":"Approximate","required":false,"impact":"test"}]))
                .unwrap();
        let mut g = Game::new(s, 42, None).unwrap();
        run(&mut g, 1001, Input::default());
        g.snapshot().score[0]
    };
    assert_eq!(score(60000), 8);
    assert_eq!(score(1), 3);
}
#[test]
fn driver_controls_follow_mechanisms_and_objectives() {
    let mut s = range();
    assert_eq!(
        s.driver_controls()[0].1,
        ["Intake", "Shoot", "Drive to shoot"]
    );
    // No goal for this alliance: nothing to shoot at, so no shoot control.
    s.targets[0].side = 1;
    assert_eq!(s.driver_controls()[0].1, ["Intake"]);
    let climb = station_fixture(Task::Climb);
    assert!(climb.driver_controls()[0].1.contains(&"Climb"));
    assert!(!climb.driver_controls()[0].1.contains(&"Place"));
}
#[test]
fn drive_limits() {
    for drive in [Drive::Differential, Drive::Swerve] {
        let mut s = range();
        s.robots[0].profile.drive = drive;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        let cmd = Input {
            y: 1.,
            ..Default::default()
        };
        run(&mut g, 10, cmd);
        assert!(g.snapshot().robots[0].pose.vel[1] <= 0.61);
        run(&mut g, 50, cmd);
        let y = g.snapshot().robots[0].pose.pos[1];
        if drive == Drive::Differential {
            assert!((y - 2.5).abs() < 0.01)
        } else {
            assert!(y > 3.)
        }
    }
}
#[test]
fn descending_only() {
    let t = &range().targets[0];
    let a = [7., 2.5, 2.];
    let b = [7., 2.5, 0.];
    assert!(crossed(a, b, t));
    assert!(!crossed(b, a, t));
    assert!(!crossed(b, b, t));
    assert!(!crossed([9., 2.5, 2.], b, t))
}
fn phase(id: &str, n: u32, active: Active) -> Phase {
    Phase {
        assess_at_rest: None,
        id: id.into(),
        label: None,
        ticks: n,
        control: Control::Coast,
        active,
        count_entries: false,
    }
}
#[test]
fn count_precedes_shift_and_corrections_are_separate() {
    let mut s = range();
    s.piece.spawns = vec![[7., 2.5, 1.1]];
    s.phases = vec![
        Phase {
            count_entries: true,
            ..phase("count", 100, Active::Both)
        },
        phase("off", 50, Active::Trailer),
        phase("on", 50, Active::Leader),
    ];
    let mut g = Game::new(s, 1, None).unwrap();
    g.adjust(1, 9, "review").unwrap();
    run(&mut g, 99, Input::default());
    assert_eq!(g.active(), [true, true]);
    g.step(Input::default());
    assert_eq!(g.active(), [false, true]);
    run(&mut g, 50, Input::default());
    assert_eq!(g.active(), [true, false]);
    assert_eq!(g.snapshot().score, [3, 9]);
    assert_eq!(g.snapshot().entries, [1, 0]);
}
#[test]
fn tie_and_inactive_return() {
    let mut s = range();
    s.piece.spawns = vec![[7., 2.5, 1.1]];
    s.targets[0].return_to = Some([5., 3., 0.5]);
    s.targets[0].delay = 20;
    s.phases = vec![phase("tie", 50, Active::Leader)];
    let mut g = Game::new(s.clone(), 1, None).unwrap();
    assert_ne!(g.active(), Game::new(s, 2, None).unwrap().active());
    run(&mut g, 50, Input::default());
    assert_eq!(g.snapshot().score, [0, 0]);
    assert_eq!(g.ledger.len(), 2);
    assert_eq!(g.ledger[1].kind, "Return");
    assert_eq!(g.ledger[1].tick, g.ledger[0].tick + 20)
}
#[test]
fn auto_meets_wall_then_hands_off() {
    let mut s = range();
    s.robots[0].start = [1., 1., 0.];
    s.robots[0].route.push(Waypoint {
        x: 7.,
        y: 1.,
        heading: 0.,
        speed: 3.,
        wait: 0,
        action: Action::Idle,
    });
    s.phases.insert(
        0,
        Phase {
            control: Control::Auto,
            ..phase("auto", 300, Active::Both)
        },
    );
    let mut g = Game::new(s, 1, Some(0)).unwrap();
    run(&mut g, 300, Input::default());
    let x = g.snapshot().robots[0].pose.pos[0];
    assert!((4.0..4.6).contains(&x));
    let snap = g.snapshot();
    assert!(snap.robots[0].auto.timeout);
    assert!(snap.robots[0].auto.completed.is_none());
    run(
        &mut g,
        100,
        Input {
            x: -1.,
            ..Default::default()
        },
    );
    assert!(g.snapshot().robots[0].pose.pos[0] < x - 1.);
}
#[test]
fn removed_piece_contact_with_second_robot() {
    let mut s = range();
    let mut other = s.robots[0].clone();
    other.id = "B2".into();
    other.start = [3.065, 2.5, std::f32::consts::PI];
    s.robots[0].start = [2.135, 2.5, 0.];
    s.robots.push(other);
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(
        &mut g,
        100,
        Input {
            intake: true,
            ..Default::default()
        },
    );
    assert_eq!(g.ledger.iter().filter(|e| e.kind == "Pickup").count(), 1);
    assert_eq!(g.ledger[0].robot, Some(0))
}
#[test]
fn malformed_data() {
    for (from, to) in [
        ("Swerve", "Hover"),
        ("Drive", "Script"),
        ("Both", "Always"),
        ("range", "../bad"),
    ] {
        let r = include_str!("../seasons/range.json").replace(from, to);
        assert!(serde_json::from_str::<Season>(&r).map_or(true, |s| s.validate().is_err()))
    }
    let mut s = range();
    s.version = 2;
    assert!(s.validate().is_err());
    s = range();
    s.piece.spawns.push(s.piece.spawns[0]);
    assert!(s.validate().is_err());
    s = range();
    s.robots[0].profile.mass = 0.;
    assert!(s.validate().is_err());
    s = range();
    s.coverage[0].status = Status::Unsupported;
    assert!(s.validate().is_err())
}
#[test]
fn tags_and_storage() {
    let mut l = Layout {
        field: Dimensions {
            length: 10.,
            width: 5.,
        },
        tags: vec![Tag {
            ID: 1,
            pose: Pose {
                translation: Translation {
                    x: 1.,
                    y: 2.,
                    z: 0.5,
                },
                rotation: Rotation {
                    quaternion: Quaternion {
                        W: 1.,
                        X: 0.,
                        Y: 0.,
                        Z: 0.,
                    },
                },
            },
        }],
        provisional: None,
    };
    let s = range();
    s.check_tags(&l).unwrap();
    l.tags.push(l.tags[0].clone());
    assert!(s.check_tags(&l).is_err());
    l.tags.pop();
    l.tags[0].pose.rotation.quaternion.W = 2.;
    assert!(s.check_tags(&l).is_err());
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("test é.json");
    save(&f, &s).unwrap();
    let a: Season = load(&f).unwrap();
    assert_eq!(a.id, s.id);
    assert!(read(&f, 5).is_err());
    #[cfg(unix)]
    {
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&f, &link).unwrap();
        assert!(read(&link, LIMIT).is_err());
    }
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
#[test]
fn a_latched_robot_places_in_a_station_reached_from_its_climb() {
    let mut s = station_fixture(Task::Climb);
    let mut trap = s.stations.as_ref().unwrap()[0].clone();
    trap.id = "trap".into();
    trap.kind = Task::Place;
    trap.lift = 0.;
    trap.points = 5;
    trap.from_climb = Some(vec!["slot".into()]);
    s.stations.as_mut().unwrap().push(trap);
    s.robots[0].preload = 1;
    let place = Input {
        place: true,
        ..Default::default()
    };
    // From the floor the station is out of reach, however long the driver holds Place.
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(&mut g, 300, place);
    assert_eq!(g.snapshot().score, [0, 0]);
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    let climb = Input {
        climb: true,
        ..Default::default()
    };
    run(&mut g, 210, climb);
    assert_eq!(g.snapshot().score, [9, 0]);
    run(&mut g, 59, place);
    assert_eq!(g.snapshot().score, [9, 0], "one arm travel first");
    run(&mut g, 5, place);
    assert_eq!(g.snapshot().score, [14, 0]);
    assert!(g.ledger.iter().any(|e| e.kind == "Place trap"));
    s.stations.as_mut().unwrap()[1].from_climb = Some(vec!["nope".into()]);
    assert!(s.validate().is_err());
}
#[test]
fn a_reserved_source_piece_is_left_to_its_alliance() {
    for (reserved, picked) in [(None, true), (Some(true), false)] {
        let mut s = range();
        s.piece.spawns.clear();
        s.sources = Some(vec![Source {
            label: None,
            piece_type: None,
            throw: None,
            reserved,
            id: "supply".into(),
            side: 1,
            stock: 1,
            outlet: [3., 1., 0.3],
            velocity: [0.; 3],
            interval: 30,
            phases: vec!["practice".into()],
            open: true,
        }]);
        let mut g = Game::new(s, 42, None).unwrap();
        run(&mut g, 1000, Input::default());
        assert_eq!(g.ledger.iter().any(|e| e.kind == "Pickup"), picked);
    }
}
#[test]
fn a_driver_holding_shoot_scores_while_strafing() {
    let mut s = range();
    s.piece.spawns.clear();
    s.targets[0].radius = 0.3;
    s.robots[0].start = [4.4, 0.8, 0.];
    s.robots[0].preload = 3;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    let mut moving = 0;
    for _ in 0..400 {
        let before = g.ledger.len();
        g.step(Input {
            movement: Movement::Field,
            y: 0.5,
            fire: true,
            ..Default::default()
        });
        let speed = g.snapshot().robots[0].pose.vel[1];
        moving += g.ledger[before..]
            .iter()
            .filter(|e| e.kind == "Release" && speed > 1.)
            .count();
    }
    let entries = g.ledger.iter().filter(|e| e.kind == "Entry basket").count();
    assert!(moving >= 2, "shots must leave a moving robot: {moving}");
    assert!(
        entries >= moving,
        "{entries} of {moving} moving shots scored"
    );
}
#[test]
fn placement_uses_time_and_single_slot() {
    let mut s = station_fixture(Task::Place);
    s.robots[0].preload = 2;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    let cmd = Input {
        place: true,
        ..Default::default()
    };
    run(&mut g, 55, cmd);
    assert_eq!(g.snapshot().score, [0, 0]);
    run(&mut g, 200, cmd);
    let snap = g.snapshot();
    assert_eq!(snap.score, [9, 0]);
    assert_eq!(snap.robots[0].inventory.len(), 1);
    assert_eq!(snap.pieces[1], Some([1.5, 2.5, 0.8]));
}
#[test]
fn a_driver_holding_place_is_steered_in_from_afar_and_teammate_bots_clear_the_station() {
    let mut s = station_fixture(Task::Place);
    s.piece.spawns.clear();
    s.robots[0].preload = 1;
    s.robots[0].start = [4.3, 2.5, 0.];
    // A teammate bot parked between the driver and the station.
    let mut mate = s.robots[0].clone();
    mate.id = "mate".into();
    mate.preload = 0;
    mate.start = [2.4, 2.5, 0.];
    mate.bot = Some(policy(Role::Scorer));
    s.robots.push(mate);
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(
        &mut g,
        600,
        Input {
            place: true,
            ..Default::default()
        },
    );
    let snap = g.snapshot();
    assert_eq!(snap.score, [9, 0], "{:?}", snap.robots[0].pose.pos);
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind == "Place slot" && e.robot == Some(0)));
}
#[test]
fn a_placement_takes_place_ticks_when_the_arm_declares_them() {
    let mut s = station_fixture(Task::Place);
    s.robots[0].preload = 1;
    s.robots[0].arm.as_mut().unwrap().place_ticks = Some(20);
    let cmd = Input {
        place: true,
        ..Default::default()
    };
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(&mut g, 30, cmd);
    assert_eq!(g.snapshot().score, [9, 0], "20 ticks, not the arm's 60");
    s.robots[0].arm.as_mut().unwrap().place_ticks = Some(0);
    assert!(s.validate().is_err());
}
fn button_season() -> Season {
    let mut s = range();
    s.piece.spawns.clear();
    s.buttons = serde_json::from_value(serde_json::json!([
        {"id":"boost","side":0,"label":"Boost"}
    ]))
    .unwrap();
    s.rules = Some(
        serde_json::from_value(serde_json::json!([
            {"id":"boost","on":"Button","source":"Exercise 1",
             "when":{"All":[{"Button":"boost"},{"Not":{"CounterAtLeast":{"key":"used","value":1}}}]},
             "effects":[{"Award":4},{"Set":{"key":"used","value":1}}]}
        ]))
        .unwrap(),
    );
    s
}
#[test]
fn a_season_button_is_pressed_by_the_game_or_left_to_the_human_player() {
    // Nobody took the button over: the game presses it as soon as a press does something.
    let mut g = Game::new(button_season(), 42, None).unwrap();
    assert_eq!(
        g.snapshot().buttons,
        [ButtonState {
            auto: true,
            ready: true
        }]
    );
    run(&mut g, 3, Input::default());
    assert_eq!(g.snapshot().score, [4, 0], "once, not every tick");
    assert!(!g.snapshot().buttons[0].ready);
    // Left to the human player, nothing happens until the press.
    let mut g = Game::new(button_season(), 42, None).unwrap();
    g.button_mode(0, false).unwrap();
    run(&mut g, 50, Input::default());
    assert_eq!(g.snapshot().score, [0, 0]);
    g.press(0).unwrap();
    assert_eq!(g.snapshot().score, [4, 0]);
    // A press that does nothing is still on the record, and awards nothing.
    g.press(0).unwrap();
    assert_eq!(g.snapshot().score, [4, 0]);
    assert_eq!(
        g.ledger.iter().filter(|e| e.kind == "Press boost").count(),
        2
    );
    assert!(g.press(1).is_err());
    // A button needs a rule, and a Button condition needs a declared button and a Button rule.
    let mut s = button_season();
    s.rules = None;
    assert!(s.validate().is_err());
    let mut s = button_season();
    s.buttons = None;
    assert!(s.validate().is_err());
    // A season without buttons reports none.
    assert!(Game::new(range(), 42, None)
        .unwrap()
        .snapshot()
        .buttons
        .is_empty());
}
#[test]
fn holding_place_auto_aligns_from_out_of_reach() {
    let mut s = station_fixture(Task::Place);
    s.robots[0].preload = 1;
    // Facing away and 1.1 m off: out of reach and facing, but inside the align range.
    s.robots[0].start = [0.6, 3.2, std::f32::consts::PI];
    let cmd = Input {
        place: true,
        ..Default::default()
    };
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(&mut g, 400, cmd);
    assert_eq!(g.snapshot().score, [9, 0]);
    // Switched off, holding place does not move the robot onto the slot.
    let mut off = s.clone();
    off.robots[0].auto_align = Some(false);
    let mut g = Game::new(off, 42, Some(0)).unwrap();
    run(&mut g, 400, cmd);
    assert_eq!(g.snapshot().score, [0, 0]);
    let pos = g.snapshot().robots[0].pose.pos;
    assert!(
        (pos[0] - 0.6).abs() < 0.02 && (pos[1] - 3.2).abs() < 0.02,
        "{pos:?}"
    );
    // Without a held piece there is nothing to align for, so the robot stays put.
    s.robots[0].preload = 0;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 100, cmd);
    let pos = g.snapshot().robots[0].pose.pos;
    assert!(
        (pos[0] - 0.6).abs() < 0.02 && (pos[1] - 3.2).abs() < 0.02,
        "{pos:?}"
    );
}
#[test]
fn climb_requires_physical_lift_and_reach() {
    let mut s = station_fixture(Task::Climb);
    let cmd = Input {
        climb: true,
        ..Default::default()
    };
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(&mut g, 30, cmd);
    assert_eq!(g.snapshot().score, [0, 0]);
    run(&mut g, 180, cmd);
    assert_eq!(g.snapshot().score, [9, 0]);
    assert!(g.snapshot().robots[0].pose.pos[2] > 0.63);
    s.robots[0].arm.as_mut().unwrap().reach = 0.25;
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 150, cmd);
    assert_eq!(g.snapshot().score, [0, 0])
}
#[test]
fn bounded_data_rules_and_audit() {
    let mut s = range();
    s.rules=Some(serde_json::from_value(serde_json::json!([
 {"id":"pickup","source":"Exercise 1","on":"Pickup","when":{"All":[{"HeldAtLeast":1},{"Phase":"practice"}]},"effects":[{"Set":{"key":"loaded","value":1}}]},
 {"id":"credit","source":"Exercise 1","on":"Entry","when":{"All":["Active",{"Objective":"basket"},{"CounterAtLeast":{"key":"loaded","value":1}}]},"effects":[{"OpponentAward":5}]},
 {"id":"bonus","source":"Exercise 1","on":"Finish","when":"Winning","effects":[{"Rank":3}]}
 ])).unwrap());
    let mut game = Game::new(s.clone(), 42, None).unwrap();
    run(&mut game, 1000, Input::default());
    assert_eq!(game.snapshot().score, [3, 5]);
    assert_eq!(game.snapshot().rules[1].ranking, 3);
    assert!(game.ledger.iter().any(|e| e.kind.contains("credit")));
    s.rules.as_mut().unwrap()[0].source = "missing".into();
    assert!(s.validate().is_err());
    assert!(serde_json::from_str::<frc_sim::rules::Effect>(r#"{"Exec":"untrusted"}"#).is_err())
}
#[test]
fn actual_ramp_and_clearance() {
    for (z, limit) in [(0.45, true), (0.75, false)] {
        let mut s = range();
        s.piece.spawns.clear();
        s.robots[0].profile.size[2] = z;
        s.robots[0].profile.outlet[2] = 0.55;
        s.blocks = vec![Block {
            slide: None,
            yaw: None,
            hinge: None,
            part_of: None,
            side: None,
            id: "bridge".into(),
            center: [3., 2.5, 0.8],
            size: [0.2, 2., 0.46],
            pitch: 0.,
        }];
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(
            &mut g,
            165,
            Input {
                x: 1.,
                ..Default::default()
            },
        );
        assert_eq!(g.snapshot().robots[0].pose.pos[0] > 3.5, limit)
    }
    let mut s = range();
    s.piece.spawns.clear();
    s.blocks = vec![];
    for sign in [-1., 1.] {
        s.blocks.push(Block {
            slide: None,
            yaw: None,
            hinge: None,
            part_of: None,
            side: None,
            id: if sign < 0. {
                "up".into()
            } else {
                "down".into()
            },
            center: [3. + sign * 0.28, 2.5, 0.07],
            size: [0.585, 1.854, 0.032],
            pitch: sign * std::f32::consts::PI / 12.,
        })
    }
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    let mut high = 0f32;
    for _ in 0..230 {
        g.step(Input {
            x: 1.,
            ..Default::default()
        });
        high = high.max(g.snapshot().robots[0].pose.pos[2])
    }
    assert!(high > 0.35);
    assert!(g.snapshot().robots[0].pose.pos[0] > 4.);
}
#[test]
fn sandbox_obstruction_and_time() {
    let mut g = Game::new(range(), 42, Some(0)).unwrap();
    assert!(g.spawn([4., 3., 1.]).is_err());
    g.sandbox().unwrap();
    assert!(g.spawn([1., 2.5, 0.2]).is_err());
    assert!(g.spawn([5., 1., 0.2]).is_err());
    g.spawn([4., 3., 1.]).unwrap();
    run(&mut g, 1200, Input::default());
    assert_eq!(g.snapshot().pieces.len(), 2);
    assert!(!g.done())
}

#[test]
fn timed_source_respects_phase_and_stock() {
    let mut s = range();
    let mut countdown = s.phases[0].clone();
    countdown.control = Control::Coast;
    countdown.id = "wait".into();
    countdown.ticks = 5;
    s.phases.insert(0, countdown);
    s.sources = Some(vec![Source {
        label: None,
        piece_type: None,
        throw: None,
        reserved: None,
        id: "supply".into(),
        side: 0,
        stock: 2,
        outlet: [3., 1., 1.],
        velocity: [0., 2., 0.],
        interval: 30,
        phases: vec!["practice".into()],
        open: true,
    }]);
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    assert!(!g.snapshot().sources[0].enabled);
    run(&mut g, 5, Input::default());
    assert_eq!(g.snapshot().sources[0].remaining, 2);
    run(&mut g, 31, Input::default());
    assert_eq!(g.snapshot().sources[0].remaining, 0);
    let ticks: Vec<_> = g
        .ledger
        .iter()
        .filter(|e| e.kind == "Feed supply")
        .map(|e| e.tick)
        .collect();
    assert_eq!(ticks, [5, 35]);
    s.sources.as_mut().unwrap()[0].outlet = s.blocks[0].center;
    assert!(s.validate().is_err());
}

#[test]
fn forward_input_uses_selected_frame() {
    for (movement, side, dx, dy) in [
        (Movement::Field, 1, 0., 1.),
        (Movement::Alliance, 0, 1., 0.),
        (Movement::Alliance, 1, -1., 0.),
        (Movement::Robot, 0, 0., -1.),
    ] {
        let mut s = range();
        s.robots[0].side = side;
        s.robots[0].start[2] = -std::f32::consts::FRAC_PI_2;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(
            &mut g,
            25,
            Input {
                movement,
                y: 1.,
                ..Input::default()
            },
        );
        let [vx, vy, _] = g.snapshot().robots[0].pose.vel;
        assert!(vx * dx + vy * dy > 0.5);
    }
}

#[test]
fn validation_distinguishes_limitations_and_blockers() {
    let mut s = range();
    s.coverage[0].required = false;
    for (status, severity) in [
        (Status::Automatic, "info"),
        (Status::Approximate, "estimate"),
        (Status::Manual, "warning"),
        (Status::Unsupported, "warning"),
    ] {
        s.coverage[0].status = status;
        let report = frc_sim::validation::report(&s);
        assert_eq!(report["valid"], true);
        assert_eq!(report["coverage"][0]["severity"], severity);
        assert_eq!(report["coverage"][0]["review"], status != Status::Automatic);
    }
    s.coverage[0].required = true;
    let report = frc_sim::validation::report(&s);
    assert_eq!(report["valid"], false);
    assert_eq!(report["coverage"][0]["severity"], "blocker");
    assert!(report["error"].as_str().unwrap().contains("/coverage/0"));
    assert!(Game::new(s, 42, None).is_err());
}

#[test]
fn deferred_sensor_and_grace_are_tick_exact() {
    let mut s = range();
    s.piece.spawns = vec![[7., 2.5, 1.1]];
    s.targets[0].sensor_ticks = Some(40);
    s.targets[0].return_to = Some([4., 2.5, 0.3]);
    s.targets[0].delay = 20;
    let mut base = Game::new(s.clone(), 1, Some(0)).unwrap();
    run(&mut base, 100, Input::default());
    let cross = base.ledger[0].tick;
    assert_eq!(base.ledger[0].kind, "Cross basket");
    assert_eq!(base.ledger[1].tick, cross + 40);
    assert_eq!(base.ledger[2].tick, cross + 60);
    for (grace, expected) in [(39, 0), (40, 3), (41, 3)] {
        s.targets[0].grace_ticks = Some(grace);
        s.phases = vec![
            phase("on", cross, Active::Both),
            phase("off", 100, Active::None),
        ];
        let mut game = Game::new(s.clone(), 1, Some(0)).unwrap();
        run(&mut game, cross as usize, Input::default());
        let start = game.snapshot();
        assert_eq!(start.active, [false, false]);
        assert_eq!(start.grace_remaining, vec![grace]);
        assert_eq!(start.processing, 1);
        run(&mut game, 39, Input::default());
        assert_eq!(game.snapshot().score, [0, 0]);
        run(&mut game, 1, Input::default());
        assert_eq!(game.snapshot().score, [expected, 0]);
        assert_eq!(game.snapshot().queued, 1);
        run(&mut game, 20, Input::default());
        assert_eq!(game.snapshot().free, 1);
        assert_eq!(
            game.ledger
                .iter()
                .filter(|e| e.kind == "Entry basket")
                .count(),
            1
        );
    }
    s.phases = vec![phase("final", cross + 39, Active::Both)];
    let mut game = Game::new(s, 1, Some(0)).unwrap();
    run(&mut game, 200, Input::default());
    assert!(game.done());
    assert_eq!(game.snapshot().entries, [0, 0]);
}
#[test]
fn regular_target_uses_center_clearance_at_edges_and_vertices() {
    let mut s = range();
    let t = &mut s.targets[0];
    t.sides = Some(6);
    let r = t.radius;
    let inside = |x, y| crossed([7. + x, 2.5 + y, 2.], [7. + x, 2.5 + y, 0.], t);
    assert!(inside(r * 1.1, 0.));
    assert!(!inside(0., r * 1.01));
    assert!(!inside(r * 1.16, 0.));
    s.targets[0].sides = Some(2);
    assert!(s.validate().is_err());
}
#[test]
fn assessment_holds_latch_across_coast_and_checks_clearance() {
    let mut s = station_fixture(Task::Climb);
    s.phases[0].ticks = 200;
    s.phases.push(phase("assess", 80, Active::Both));
    s.stations.as_mut().unwrap()[0].assessment = Some(Assessment {
        phase: "assess".into(),
        slots: 1,
        clearance: 0.35,
    });
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(
        &mut g,
        200,
        Input {
            climb: true,
            ..Input::default()
        },
    );
    assert_eq!(g.snapshot().score, [0, 0]);
    assert!(g.ledger.iter().any(|e| e.kind == "Latch slot"));
    run(&mut g, 79, Input::default());
    assert_eq!(g.snapshot().score, [0, 0]);
    run(&mut g, 2, Input::default());
    assert_eq!(g.snapshot().score, [9, 0]);
    assert_eq!(g.ledger.last().unwrap().tick, 280);
    s.stations.as_mut().unwrap()[0]
        .assessment
        .as_mut()
        .unwrap()
        .phase = "unknown".into();
    assert!(s.validate().is_err());
}
#[test]
fn zone_penalty_checks_oriented_robot_at_release() {
    let mut s = range();
    s.piece.spawns.clear();
    s.robots[0].preload = 1;
    s.robots[0].start = [2., 2.5, 0.];
    s.robots[0].auto_aim = Some(true);
    s.robots[0].profile.launch = 8.;
    for (limit, expected) in [(1.7, 0), (1.5, 15)] {
        s.rules=Some(serde_json::from_value(serde_json::json!([
        {"id":"boundary","source":"Exercise 1","on":"Entry","when":{"All":[{"RobotSide":0},{"Not":{"Overlaps":{"min":[0.,0.,0.],"max":[limit,5.,3.]}}}]},"effects":[{"OpponentAward":15}]}
        ])).unwrap());
        let mut g = Game::new(s.clone(), 1, Some(0)).unwrap();
        run(
            &mut g,
            1,
            Input {
                fire: true,
                ..Input::default()
            },
        );
        run(
            &mut g,
            230,
            Input {
                x: 1.,
                ..Input::default()
            },
        );
        assert_eq!(g.snapshot().entries[0], 1);
        assert_eq!(g.snapshot().score[1], expected);
    }
}

fn policy(role: Role) -> Bot {
    Bot {
        role,
        speed_scale: 0.85,
        reaction_ticks: 7,
        steering_noise: 0.01,
    }
}
#[test]
fn policy_validation_and_synthetic_cycle() {
    let mut s = range();
    s.robots[0].bot = Some(policy(Role::Scorer));
    let mut g = Game::new(s.clone(), 12, None).unwrap();
    run(&mut g, 1000, Input::default());
    assert_eq!(g.snapshot().score, [3, 0]);
    s.robots[0].bot.as_mut().unwrap().reaction_ticks = 0;
    assert!(Game::new(s.clone(), 12, None).is_err());
    let mut value = serde_json::to_value(&s).unwrap();
    value["robots"][0]["bot"]["role"] = serde_json::json!("Unknown");
    assert!(serde_json::from_value::<Season>(value).is_err());
}
#[test]
fn hybrid_reacts_at_phase_boundary_even_during_reaction_delay() {
    let mut s = range();
    s.robots[0].bot = Some(policy(Role::Hybrid));
    let mut other = s.robots[0].clone();
    other.side = 1;
    other.id = "guest".into();
    other.start = [8., 3., 0.];
    other.bot = None;
    s.robots.push(other);
    let mut first = phase("closed", 12, Active::None);
    first.control = Control::Drive;
    s.phases.insert(0, first);
    let mut g = Game::new(s, 1, None).unwrap();
    run(&mut g, 12, Input::default());
    assert_eq!(g.snapshot().robots[0].controller, "Defend");
    run(&mut g, 1, Input::default());
    assert_eq!(g.snapshot().robots[0].controller, "Collect");
}

#[test]
fn blocked_bot_backs_out_and_acquires_another_piece() {
    let mut s = range();
    s.robots[0].bot = Some(policy(Role::Scorer));
    s.blocks[0].center = [1.65, 2.5, 0.5];
    s.blocks[0].size = [0.2, 5., 1.];
    s.piece.spawns = vec![[1.95, 2.5, 0.091], [0.9, 0.75, 0.091]];
    let mut g = Game::new(s, 42, None).unwrap();
    let mut recovered = false;
    for _ in 0..1000 {
        g.step(Input::default());
        recovered |= g.snapshot().robots[0].controller == "Recover";
        assert!(g.conserved());
    }
    assert!(recovered);
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind == "Pickup" && e.piece == Some(1)));
    assert!(!g.ledger.iter().any(|e| e.piece == Some(0)));
}

fn sorting() -> Season {
    serde_json::from_str(include_str!("../seasons/sorting.json")).unwrap()
}

#[test]
fn mixed_piece_selection_bonus_and_return() {
    let mut g = Game::new(sorting(), 42, None).unwrap();
    run(&mut g, 1000, Input::default());
    let snap = g.snapshot();
    assert_eq!(snap.piece_types, Some(vec![0, 1]));
    // Each cycle is entry 3 + sort bonus 2; the returned pearl may be rescored.
    assert!(snap.score[0] >= 5 && snap.score[0] % 5 == 0 && snap.score[1] == 0);
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind == "Return" && e.piece == Some(1)));
    assert!(!g.ledger.iter().any(|e| e.piece == Some(0)));
}

#[test]
fn mixed_spawn_and_reference_validation() {
    let mut s = sorting();
    s.piece.spawns[0] = [2.6, 2.5, 0.091];
    assert!(s.validate().is_err());
    let mut s = sorting();
    s.robots[0].preload = 1;
    assert!(s.validate().is_err());
    s.robots[0].preload_type = Some("pearl".into());
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    g.practice(None).unwrap();
    assert!(g.spawn_type([4., 3., 0.2], Some("missing")).is_err());
    g.spawn_type([4., 3., 0.2], Some("pearl")).unwrap();
    assert_eq!(g.snapshot().piece_types, Some(vec![0, 1, 1, 1]));
    s.targets[0].piece_type = Some("missing".into());
    assert!(s.validate().is_err());
    s.targets[0].piece_type = None;
    s.robots[0].allowed_pieces = Some(vec!["pearl".into(), "pearl".into()]);
    assert!(s.validate().is_err());
}
#[test]
fn wrong_type_does_not_trigger_slot_or_entry() {
    let mut s = station_fixture(Task::Place);
    s.extra_pieces = sorting().extra_pieces;
    s.extra_pieces.as_mut().unwrap()[0].spawns.clear();
    s.robots[0].preload = 1;
    s.stations.as_mut().unwrap()[0].piece_type = Some("pearl".into());
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(
        &mut g,
        200,
        Input {
            place: true,
            ..Default::default()
        },
    );
    assert_eq!(g.snapshot().robots[0].inventory.len(), 1);
    let mut s = sorting();
    s.robots = range().robots;
    s.extra_pieces.as_mut().unwrap()[0].spawns.clear();
    s.piece.spawns = vec![[7., 2.5, 1.5]];
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    run(&mut g, 100, Input::default());
    assert!(g.ledger.is_empty());
    assert!(g.snapshot().pieces[0].unwrap()[2] < 1.);
}

fn side_intake() -> Season {
    let mut s = range();
    s.piece.spawns[0] = [1., 3.1, 0.091];
    s.robots[0].equipment = Some(Equipment {
        intake_height: None,
        intake: true,
        shooter: true,
        place: false,
        climb: false,
        intake_edge: Edge::Left,
        intake_width: Some(0.3),
        transfer_ticks: 25,
        elevation_spread: 0.03,
        shoot_on_move: None,
        spinup_ticks: None,
    });
    // These tests time manual shots; auto aim would hold fire until aligned.
    s.robots[0].auto_aim = Some(false);
    s
}
#[test]
fn side_pickup_transfer_and_seeded_shot() {
    let shoot = Input {
        fire: true,
        intake: true,
        ..Default::default()
    };
    let trial = |seed| {
        let mut g = Game::new(side_intake(), seed, Some(0)).unwrap();
        run(&mut g, 1, shoot);
        assert_eq!(g.snapshot().robots[0].transfer_remaining, 24);
        run(&mut g, 24, shoot);
        assert_eq!(g.snapshot().robots[0].inventory.len(), 1);
        run(&mut g, 3, shoot);
        assert_eq!(g.ledger[1].tick, 25);
        assert!(g.snapshot().robots[0].fire_remaining > 0);
        g.snapshot().pieces[0].unwrap()
    };
    assert_eq!(trial(77), trial(77));
    assert_ne!(trial(77), trial(78));
}
#[test]
fn disabled_equipment_blocks_inputs_and_conflicting_routes() {
    let mut s = side_intake();
    s.robots[0].equipment.as_mut().unwrap().intake = false;
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(
        &mut g,
        50,
        Input {
            intake: true,
            ..Default::default()
        },
    );
    assert!(g.ledger.is_empty());
    s.robots[0].equipment.as_mut().unwrap().shooter = false;
    s.robots[0].preload = 1;
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(
        &mut g,
        30,
        Input {
            fire: true,
            ..Default::default()
        },
    );
    assert_eq!(g.snapshot().robots[0].inventory.len(), 1);
    s.robots[0].auto_aim = Some(true);
    assert!(s.validate().is_err());
    s.robots[0].auto_aim = None;
    s.robots[0].route.push(Waypoint {
        x: 2.,
        y: 2.,
        heading: 0.,
        speed: 1.,
        wait: 0,
        action: Action::Fire,
    });
    assert!(s.validate().is_err());
    s.robots[0].route.clear();
    s.robots[0].equipment.as_mut().unwrap().intake_width = Some(1.5);
    assert!(s.validate().is_err());
}

#[test]
fn zone_trigger_rearms_only_after_leaving() {
    let mut s = range();
    s.piece.spawns.clear();
    s.rules=Some(serde_json::from_value(serde_json::json!([
        {"id":"outside","on":"RobotEnter","source":"Exercise 1","when":{"Not":{"Overlaps":{"min":[0,0,0],"max":[2,5,4]}}},"effects":[{"OpponentAward":7}]}
    ])).unwrap());
    let mut g = Game::new(s, 42, Some(0)).unwrap();
    let drive = |x| Input {
        x,
        ..Default::default()
    };
    run(&mut g, 110, drive(1.));
    assert_eq!(g.snapshot().score, [0, 7]);
    run(&mut g, 200, drive(-1.));
    assert_eq!(g.snapshot().score, [0, 7]);
    run(&mut g, 160, drive(1.));
    assert_eq!(g.snapshot().score, [0, 14]);
}
#[test]
fn opponent_interaction_requires_matching_structure() {
    let mut s = range();
    s.piece.spawns.clear();
    let mut guest = s.robots[0].clone();
    guest.start = [3., 2.5, 0.];
    guest.id = "visitor".into();
    guest.side = 1;
    s.robots.push(guest);
    s.blocks[0].center = [3.6, 2.5, 0.3];
    s.rules=Some(serde_json::from_value(serde_json::json!([
        {"id":"direct","on":"OpponentContact","source":"Exercise 1","when":{"Side":0},"effects":[{"OpponentAward":3}]},
        {"id":"protected","on":"OpponentInteraction","source":"Exercise 1","when":{"All":[{"Side":0},{"OpponentTouching":["rail"]}]},"effects":[{"OpponentAward":7}]}
    ])).unwrap());
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(
        &mut g,
        180,
        Input {
            x: 1.,
            ..Default::default()
        },
    );
    assert!(g.ledger.iter().any(|e| e.kind.starts_with("Rule direct")));
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind.starts_with("Rule protected")));
    assert!(g.ledger.iter().all(|e| e.robot == Some(0) && e.side == 1));
    s.blocks.clear();
    assert!(s.validate().is_err());
}

#[test]
fn protected_climb_is_assessed_once_instead_of_stacking() {
    let mut s = station_fixture(Task::Climb);
    s.piece.spawns.clear();
    s.phases[0].ticks = 250;
    let low = &mut s.stations.as_mut().unwrap()[0];
    low.center = [0.88, 2.5, 0.8];
    low.lift = 0.2;
    low.assessment = Some(Assessment {
        phase: "practice".into(),
        clearance: 0.1,
        slots: 1,
    });
    let mut high = low.clone();
    high.id = "upper".into();
    high.lift = 0.9;
    high.points = 23;
    s.stations.as_mut().unwrap().push(high);
    s.robots[0].start = [1.4, 2.5, std::f32::consts::PI];
    let mut opponent = s.robots[0].clone();
    opponent.start = [2.25, 2.5, 0.];
    opponent.id = "guest".into();
    opponent.side = 1;
    opponent.arm = None;
    s.robots.push(opponent);
    s.rules=Some(serde_json::from_value(serde_json::json!([
        {"id":"protect","source":"Exercise 1","on":"OpponentInteraction","when":{"All":[{"OpponentAttached":["slot"]},{"OpponentAbove":0.01}]},"effects":[{"CreditOpponentClimb":"upper"}]},
        {"id":"count","source":"Exercise 1","on":"Climb","when":{"Objective":"upper"},"effects":[{"Add":{"key":"credits","value":1}}]}
    ])).unwrap());
    // A contact during the lift can occur before the attachment is qualified.
    let mut g = Game::new(s, 42, Some(1)).unwrap();
    run(
        &mut g,
        75,
        Input {
            x: -1.,
            ..Default::default()
        },
    );
    let latch = g.ledger.iter().find(|e| e.kind == "Latch slot").unwrap();
    let protect = g
        .ledger
        .iter()
        .find(|e| e.kind.starts_with("Rule protect "))
        .unwrap();
    assert!(protect.tick >= latch.tick);
    run(&mut g, 174, Input::default());
    assert_eq!(g.snapshot().score, [0, 0]);
    run(&mut g, 1, Input::default());
    assert_eq!(g.snapshot().score, [23, 0]);
    assert_eq!(g.snapshot().rules[0].counters["credits"], 1);
}

#[test]
fn oversized_project_and_linked_inputs_are_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("large.json");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(LIMIT + 1)
        .unwrap();
    let err = load::<Season>(&path).unwrap_err();
    assert!(err.to_string().contains("E_FILE"));
    #[cfg(unix)]
    {
        let link = folder.path().join("linked.json");
        std::os::unix::fs::symlink(std::fs::canonicalize("seasons/range.json").unwrap(), &link)
            .unwrap();
        assert!(load::<Season>(&link)
            .unwrap_err()
            .to_string()
            .contains("E_FILE"));
    }
}

#[test]
fn simultaneous_entries_precede_phase_change_in_piece_order() {
    let mut s = range();
    s.piece.spawns = vec![[6.8, 2.5, 1.1], [7.2, 2.5, 1.1]];
    let mut trial = Game::new(s.clone(), 7, None).unwrap();
    run(&mut trial, 50, Input::default());
    let crossing = trial.ledger[0].tick;
    s.phases = vec![
        Phase {
            count_entries: true,
            ..phase("open", crossing, Active::Both)
        },
        phase("closed", 100, Active::Trailer),
    ];
    let mut g = Game::new(s, 7, None).unwrap();
    run(&mut g, crossing as usize - 1, Input::default());
    assert_eq!(g.snapshot().score, [0, 0]);
    g.step(Input::default());
    assert_eq!(g.active(), [false, true]);
    assert_eq!(g.ledger.len(), 2);
    for (i, e) in g.ledger.iter().enumerate() {
        assert_eq!(
            (e.tick, e.phase, e.piece, e.delta),
            (crossing, 0, Some(i), 3)
        );
    }
    run(&mut g, 100, Input::default());
    assert_eq!(g.snapshot().score, [6, 0]);
}

#[test]
fn traction_limits_acceleration_and_speed_is_bounded() {
    for grip in [0.2, 1.] {
        let mut s = range();
        s.piece.spawns.clear();
        s.robots[0].profile.grip = grip;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        let cmd = Input {
            x: 1.,
            ..Default::default()
        };
        run(&mut g, 40, cmd);
        let v = g.snapshot().robots[0].pose.vel[0];
        if grip < 1. {
            assert!((0.3..0.8).contains(&v), "{v}");
        } else {
            assert!((1.9..2.41).contains(&v), "{v}");
            run(&mut g, 65, cmd);
            let v = g.snapshot().robots[0].pose.vel[0];
            assert!((3.45..3.51).contains(&v), "{v}");
        }
    }
}

#[test]
fn high_center_of_mass_can_tip_over_a_low_obstacle() {
    for com in [-0.55, 0.55] {
        let mut s = range();
        s.piece.spawns.clear();
        s.robots[0].start = [1., 1., 0.];
        let p = &mut s.robots[0].profile;
        p.size = [0.55, 0.7, 1.4];
        p.com = Some([0., 0., com]);
        p.outlet[2] = 0.9;
        s.blocks[0].size[2] = 0.24;
        s.blocks[0].center[2] = 0.12;
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        run(
            &mut g,
            300,
            Input {
                x: 1.,
                ..Default::default()
            },
        );
        let [x, y, _, _] = g.snapshot().robots[0].pose.rotation;
        let up = 1. - 2. * (x * x + y * y);
        assert_eq!(up < 0.55, com > 0., "com={com}, up={up}");
    }
}

#[test]
fn full_hopper_blocks_pickup_until_release_and_flight_obeys_gravity() {
    let mut s = range();
    s.robots[0].profile.capacity = 1;
    s.piece.spawns = vec![[1.55, 2.35, 0.091], [1.55, 2.65, 0.091]];
    s.robots[0].auto_aim = Some(false);
    let mut g = Game::new(s, 11, Some(0)).unwrap();
    let collect = Input {
        intake: true,
        ..Default::default()
    };
    run(&mut g, 80, collect);
    let before = g.snapshot();
    assert_eq!(before.free, 1);
    assert_eq!(before.robots[0].inventory.len(), 1);
    let first = before.robots[0].inventory[0];
    run(
        &mut g,
        1,
        Input {
            fire: true,
            ..Default::default()
        },
    );
    let height = |g: &Game| g.snapshot().pieces[first].unwrap()[2];
    let start = height(&g);
    run(&mut g, 20, collect);
    let mid = height(&g);
    run(&mut g, 20, collect);
    let end = height(&g);
    assert!(start < mid && mid < end);
    // The second difference over two equal flight intervals is g * dt².
    assert!((end - 2. * mid + start + 9.81 * 0.2 * 0.2).abs() < 0.005);
    assert_eq!(g.snapshot().robots[0].inventory, vec![1 - first]);
    assert_eq!(
        g.ledger.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["Pickup", "Release", "Pickup"]
    );
}

#[test]
fn rest_assessment_freezes_only_station_credit_and_respects_deadline() {
    let mut s = station_fixture(Task::Climb);
    s.phases[0].ticks = 200;
    let mut coast = phase("evaluate", 80, Active::Both);
    coast.assess_at_rest = Some(RestAssessment {
        linear_mps: 0.02,
        angular_rad_s: 0.05,
        ticks: 5,
    });
    s.phases.push(coast);
    s.stations.as_mut().unwrap()[0].assessment = Some(Assessment {
        phase: "evaluate".into(),
        slots: 1,
        clearance: 0.35,
    });
    for deadline in [false, true] {
        let mut fixture = s.clone();
        if deadline {
            let mut other = fixture.robots[0].clone();
            other.id = "second".into();
            // A second robot chasing a distant piece coasts past the deadline.
            other.start = [1., 4., 0.];
            other.profile.speed = 2.;
            other.arm = None;
            fixture.robots.push(other);
            fixture.piece.spawns = vec![[9., 4., 0.091]];
        }
        let mut g = Game::new(fixture, 1, Some(0)).unwrap();
        run(
            &mut g,
            200,
            Input {
                climb: true,
                ..Input::default()
            },
        );
        run(&mut g, 4, Input::default());
        assert_eq!(g.snapshot().score, [0, 0]);
        run(&mut g, 75, Input::default());
        assert_eq!(g.snapshot().score, if deadline { [0, 0] } else { [9, 0] });
        assert!(!g.done());
        run(&mut g, 2, Input::default());
        assert_eq!(g.tick, 280);
        assert_eq!(g.snapshot().score, [9, 0]);
        assert_eq!(
            g.ledger.iter().filter(|e| e.kind == "Climb slot").count(),
            1
        );
    }
    s.phases[1].assess_at_rest.as_mut().unwrap().ticks = 81;
    assert!(s.validate().is_err());
    s.phases[1].assess_at_rest.as_mut().unwrap().ticks = 5;
    s.phases[1].control = Control::Drive;
    assert!(s.validate().is_err());
}

#[test]
fn route_rotates_before_firing_and_rejects_unknown_actions() {
    let mut s = range();
    s.robots[0].preload = 1;
    // Aim is on by default and would override the waypoint heading; see the auto-aim test.
    s.robots[0].auto_aim = Some(false);
    s.phases[0].control = Control::Auto;
    s.robots[0].route.push(Waypoint {
        x: 1.,
        y: 2.5,
        heading: std::f32::consts::FRAC_PI_2,
        speed: 1.,
        wait: 2,
        action: Action::Fire,
    });
    let mut malformed = serde_json::to_value(&s).unwrap();
    malformed["robots"][0]["route"][0]["action"] = serde_json::json!("unknown");
    assert!(serde_json::from_value::<Season>(malformed).is_err());
    let mut game = Game::new(s, 3, Some(0)).unwrap();
    for _ in 0..200 {
        game.step(Input::default());
        let snap = game.snapshot();
        if snap.robots[0].inventory.is_empty() {
            assert!((snap.robots[0].pose.heading - std::f32::consts::FRAC_PI_2).abs() < 0.12);
            assert!(snap.tick > 30);
            break;
        }
    }
    assert_eq!(game.ledger[0].kind, "Release");
    run(&mut game, 5, Input::default());
    assert_eq!(game.snapshot().robots[0].auto.missed, 0);
    assert!(game.snapshot().robots[0].auto.completed.is_some());
}

#[test]
fn rules_require_matching_trigger_context() {
    for (on, when) in [
        ("PhaseStart", serde_json::json!({"Not":{"HeldAtLeast":1}})),
        ("Release", serde_json::json!({"Objective":"basket"})),
        ("Climb", serde_json::json!({"PieceType":"ball"})),
        ("Pickup", serde_json::json!("Credited")),
        ("Placement", serde_json::json!({"Objective":"basket"})),
    ] {
        let mut s = range();
        s.rules=Some(serde_json::from_value(serde_json::json!([{"id":"invalid","source":"Exercise 1","on":on,"when":when,"effects":[{"Award":1}]}])).unwrap());
        assert!(s.validate().is_err(), "{on}");
    }
}
#[test]
fn entries_have_distinct_activation_eligibility_and_attribution() {
    let mut s = range();
    s.piece.spawns = vec![[7., 2.5, 1.1]];
    s.targets[0].sensor_ticks = Some(40);
    let mut duplicate = s.targets[0].clone();
    duplicate.id = "second".into();
    duplicate.points = 99;
    s.targets.push(duplicate);
    s.rules=Some(serde_json::from_value(serde_json::json!([
        {"id":"credited","source":"Exercise 1","on":"Entry","when":"Credited","effects":[{"Award":1}]},
        {"id":"active","source":"Exercise 1","on":"Entry","when":"Active","effects":[{"Award":2}]},
        {"id":"unknown","source":"Exercise 1","on":"Entry","when":{"Not":{"RobotSide":1}},"effects":[{"Award":100}]}
    ])).unwrap());
    for (active, grace, score) in [
        (Active::None, 0, 0),
        (Active::None, 100, 4),
        (Active::Both, 0, 6),
    ] {
        s.phases = vec![phase("start", 20, Active::Both), phase("next", 100, active)];
        s.targets[0].grace_ticks = Some(grace);
        let mut g = Game::new(s.clone(), 1, Some(0)).unwrap();
        run(&mut g, 110, Input::default());
        assert_eq!(g.snapshot().score, [score, 0]);
        assert_eq!(
            g.ledger
                .iter()
                .filter(|e| e.kind.starts_with("Entry "))
                .count(),
            1
        );
        assert!(g.ledger.iter().any(|e| e.kind == "Entry basket"));
    }
}

#[test]
fn drum_lanes_stream_side_by_side_at_the_volley_rate() {
    let mut s = range();
    s.robots[0].preload = 4;
    s.robots[0].profile.lanes = Some(3);
    // Raw volley mechanics; auto aim would hold fire while out of range.
    s.robots[0].auto_aim = Some(false);
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    let fire = Input {
        fire: true,
        ..Default::default()
    };
    let mut ys = Vec::new();
    for _ in 0..300 {
        run(&mut game, 1, fire);
        let snap = game.snapshot();
        for e in game
            .ledger
            .iter()
            .filter(|e| e.kind == "Release")
            .skip(ys.len())
        {
            ys.push(snap.pieces[e.piece.unwrap()].unwrap()[1]);
        }
        if ys.len() == 4 {
            break;
        }
    }
    let ticks: Vec<_> = game
        .ledger
        .iter()
        .filter(|e| e.kind == "Release")
        .map(|e| e.tick - game.ledger[0].tick)
        .collect();
    // fire_ticks 25 over 3 lanes: one ball every 8, 8, 9 ticks, then the cycle repeats.
    assert_eq!(ticks, [0, 8, 16, 25]);
    // Consecutive balls leave from different lanes; the fourth reuses the first lane.
    assert!((ys[0] - ys[1]).abs() > 0.1 && (ys[1] - ys[2]).abs() > 0.1);
    assert!((ys[0] - ys[3]).abs() < 0.05, "{ys:?}");
}

fn turret() -> Equipment {
    Equipment {
        intake_height: None,
        intake: true,
        shooter: true,
        place: false,
        climb: false,
        intake_edge: Edge::Front,
        intake_width: None,
        transfer_ticks: 0,
        elevation_spread: 0.,
        shoot_on_move: Some(true),
        spinup_ticks: None,
    }
}

#[test]
fn turret_scores_while_driving_without_stopping() {
    let mut s = range();
    s.robots[0].preload = 1;
    s.robots[0].equipment = Some(turret());
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    let cmd = Input {
        x: 1.,
        fire: true,
        ..Default::default()
    };
    let mut speed_at_release = None;
    for _ in 0..400 {
        run(&mut game, 1, cmd);
        if speed_at_release.is_none() && game.ledger.iter().any(|e| e.kind == "Release") {
            let v = game.snapshot().robots[0].pose.vel;
            speed_at_release = Some(v[0].hypot(v[1]));
        }
    }
    assert!(speed_at_release.unwrap() > 1., "{speed_at_release:?}");
    assert!(
        game.ledger.iter().any(|e| e.kind == "Entry basket"),
        "{:?}",
        game.ledger
    );
}

#[test]
fn shuttle_requires_an_explicit_policy_at_any_field_position() {
    // Midfield-or-farther goals (the stock range basket) never shuttle.
    let mut s = range();
    s.robots[0].preload = 1;
    s.robots[0].start = [8., 2.5, 0.];
    let mut far = Game::new(s.clone(), 42, Some(0)).unwrap();
    let fire = Input {
        fire: true,
        ..Default::default()
    };
    run(&mut far, 300, fire);
    // It shoots at the basket instead; nothing comes back toward the wall.
    let shot = far.ledger.iter().find(|e| e.kind == "Release").unwrap();
    assert!(far.snapshot().pieces[shot.piece.unwrap()].is_none_or(|p| p[0] > 5.));
    s.targets[0].shuttle = Some(Shuttle {
        margin: 0.5,
        landing_fraction: 0.5,
    });
    let mut declared = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(&mut declared, 1, fire);
    assert_eq!(declared.snapshot().robots[0].controller, "Shuttle");
    s.targets[0].id = "moved".into();
    s.targets[0].center[0] = 3.;
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    run(&mut game, 600, fire);
    let release = game.ledger.iter().find(|e| e.kind == "Release").unwrap();
    let x = game.snapshot().pieces[release.piece.unwrap()].unwrap()[0];
    assert!(x < 4., "landed at {x}");
}

#[test]
fn wide_intake_takes_a_batch_in_one_pickup() {
    let mut s = range();
    s.robots[0].profile.pickup_batch = Some(3);
    s.robots[0].profile.pickup_ticks = 50;
    s.piece.spawns = vec![[1.5, 2.3, 0.12], [1.5, 2.5, 0.12], [1.5, 2.7, 0.12]];
    let mut game = Game::new(s, 42, Some(0)).unwrap();
    let cmd = Input {
        x: 0.4,
        intake: true,
        ..Default::default()
    };
    for _ in 0..200 {
        run(&mut game, 1, cmd);
        if game.ledger.iter().any(|e| e.kind == "Pickup") {
            break;
        }
    }
    let ticks: Vec<_> = game
        .ledger
        .iter()
        .filter(|e| e.kind == "Pickup")
        .map(|e| e.tick)
        .collect();
    assert!(
        ticks.len() >= 2 && ticks.iter().all(|t| *t == ticks[0]),
        "{ticks:?}"
    );
}

#[test]
fn direct_support_and_pooled_settlement_preserve_identity() {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/stack.json")).unwrap();
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    let place = Input {
        place: true,
        ..Default::default()
    };
    run(&mut g, 90, place);
    assert_eq!(g.snapshot().score, [14, 0]);
    assert_eq!(
        g.ledger.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["Place shelf", "Place upper"]
    );
    g.dislodge(0).unwrap();
    assert_eq!(g.snapshot().score, [7, 0]);
    assert_eq!(g.snapshot().pieces[1], Some([4.5, 2., 0.42]));
    assert!(g.dislodge(1).is_err());
    assert!(g.conserved());
    assert_eq!(g.ledger.last().unwrap().piece, Some(1));
    for id in ["missing", "upper"] {
        s.stations.as_mut().unwrap()[1]
            .socket
            .as_mut()
            .unwrap()
            .supported_by = Some(id.into());
        assert!(s.validate().unwrap_err().to_string().contains("E_SUPPORT"));
    }
}

#[test]
fn relay_transitions_freeze_credit_and_expire_in_order_across_phases() {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/relay.json")).unwrap();
    let mut first = s.phases[0].clone();
    first.id = "start".into();
    first.ticks = 30;
    s.phases.insert(0, first);
    let mut g = Game::new(s.clone(), 42, Some(0)).unwrap();
    run(&mut g, 1, Input::default());
    assert_eq!(g.snapshot().target_active, [true, false]);
    run(&mut g, 24, Input::default());
    assert_eq!(g.snapshot().target_active, [false, true]);
    let mut reset = Game::new(s, 42, Some(0)).unwrap();
    assert_eq!(reset.snapshot().target_active, [true, true]);
    run(&mut g, 75, Input::default());
    run(&mut reset, 100, Input::default());
    assert_eq!(reset.ledger, g.ledger);
    assert_eq!(g.snapshot().target_active, [false, false]);
    let entries: Vec<_> = g
        .ledger
        .iter()
        .filter(|e| e.kind.starts_with("Entry "))
        .collect();
    assert_eq!(
        entries.iter().map(|e| e.delta).collect::<Vec<_>>(),
        [3, 7, 0]
    );
    let due: Vec<_> = g
        .ledger
        .iter()
        .filter(|e| e.kind.starts_with("Due "))
        .collect();
    assert_eq!(due.len(), 2);
    assert_eq!(due[0].tick, entries[0].tick + 30);
    assert_eq!(due[0].tick, due[1].tick);
    assert!(due[0].kind.contains("reserve") && due[1].kind.contains("bonus"));
    assert_eq!(due[0].phase, 1);
    assert_eq!(
        g.ledger
            .iter()
            .filter(|e| e.kind == "Feed reserve")
            .map(|e| e.piece)
            .collect::<Vec<_>>(),
        [Some(3)]
    );
}
#[test]
fn invalid_transitions_and_excess_pending_work_fail_closed() {
    use frc_sim::rules::{Change, Effect, Trigger};
    let mut s: Season = serde_json::from_str(include_str!("../seasons/relay.json")).unwrap();
    for (after, id) in [(60001, "bonus"), (1, "missing")] {
        s.rules.as_mut().unwrap()[0].effects = vec![Effect::Transition {
            after,
            change: Change::Target {
                id: id.into(),
                enabled: true,
            },
        }];
        assert!(s.validate().is_err());
    }
    let mut rule = s.rules.take().unwrap().remove(0);
    rule.effects = vec![
        Effect::Transition {
            after: 1000,
            change: Change::Source {
                id: "reserve".into(),
                open: true
            }
        };
        8
    ];
    rule.on = Trigger::Finish;
    s.rules = Some(vec![rule.clone()]);
    assert!(s.validate().unwrap_err().to_string().contains("E_FINISH"));
    rule.on = Trigger::PhaseStart;
    rule.when = frc_sim::rules::Condition::Always;
    s.rules = Some(
        (0..65)
            .map(|i| {
                rule.id = format!("flood{i}");
                rule.clone()
            })
            .collect(),
    );
    let mut g = Game::new(s, 42, None).unwrap();
    g.step(Input::default());
    assert!(g.done() && g.snapshot().fault.unwrap().contains("Pending transition"));
}

#[test]
fn draft_diagnostics_identify_conflicting_objects_and_rule_context() {
    let mut s = range();
    s.piece.spawns[0] = s.blocks[0].center;
    let err = s.validate().unwrap_err().to_string();
    assert!(err.contains("/piece/spawns/0") && err.contains("/blocks/0 (rail)"));
    let mut s: Season = serde_json::from_str(include_str!("../seasons/relay.json")).unwrap();
    s.rules.as_mut().unwrap()[1].when = frc_sim::rules::Condition::Inside {
        min: [-0.1, 0., 0.],
        max: [1.; 3],
    };
    let err = s.validate().unwrap_err().to_string();
    assert!(err.contains("E_ZONE") && err.contains("/rules/1/when (count)"));
}

#[test]
fn configured_acceleration_caps_drive_across_masses() {
    for accel in [2., 4.] {
        let mut velocities = vec![];
        for mass in [35., 65.] {
            let mut s = range();
            s.piece.spawns.clear();
            let profile = &mut s.robots[0].profile;
            profile.mass = mass;
            profile.grip = 1.;
            profile.accel = accel;
            let mut g = Game::new(s, 42, Some(0)).unwrap();
            // Let the chassis settle onto the floor so every tick is supported.
            run(&mut g, 50, Input::default());
            let v0 = g.snapshot().robots[0].pose.vel[0];
            run(
                &mut g,
                40,
                Input {
                    x: 1.,
                    ..Default::default()
                },
            );
            let v = g.snapshot().robots[0].pose.vel[0] - v0;
            println!("{mass} kg at {accel} m/s² gained {v} m/s in 400 ms from {v0}");
            // Measured, not assumed: the cap applies to the drive impulse and the
            // chassis skid (friction 0.06) takes a constant 0.06 g back.
            assert!((v - (accel - 0.06 * 9.81) * 0.4).abs() < 0.02, "{v}");
            velocities.push(v);
        }
        // Mass does not change a capped acceleration.
        assert!((velocities[0] - velocities[1]).abs() < 0.001);
    }
}

#[test]
fn seats_that_share_tube_wall_are_rejected_and_touching_stacks_pass() {
    let mut s: Season = serde_json::from_str(include_str!("../seasons/stack.json")).unwrap();
    s.validate().unwrap();
    let stations = s.stations.as_mut().unwrap();
    // An independent second seat sunk 5 cm into the first.
    stations[1].socket.as_mut().unwrap().supported_by = None;
    stations[1].center[2] -= 0.05;
    let err = s.validate().unwrap_err().to_string();
    assert!(
        err.contains("E_OVERLAP /stations/0/socket") && err.contains("/stations/1 (upper)"),
        "{err}"
    );
    // The same seat tipped across the first one a full length away still clears.
    let stations = s.stations.as_mut().unwrap();
    stations[1].center = [4.5, 2.4, 0.42];
    stations[1].socket.as_mut().unwrap().tilt = 1.2;
    s.validate().unwrap();
}

#[test]
fn route_diagnostics_name_the_waypoint_and_cause() {
    let mut s = range();
    let ok = Waypoint {
        x: 2.,
        y: 2.,
        heading: 0.,
        speed: 1.,
        wait: 0,
        action: Action::Idle,
    };
    s.robots[0].route = vec![
        ok.clone(),
        Waypoint {
            wait: 6001,
            ..ok.clone()
        },
    ];
    let err = s.validate().unwrap_err().to_string();
    assert!(
        err.contains("E_ROUTE /robots/0/route/1") && err.contains("6000"),
        "{err}"
    );
    s.robots[0].route[1] = ok;
    s.validate().unwrap();
}

// Bot avoidance: a declared penalty zone is closed to bot navigation only.
fn zone_season(zone: [f32; 4], avoid: serde_json::Value) -> Season {
    let mut s = range();
    s.robots[0].bot = Some(policy(Role::Scorer));
    s.piece.spawns = vec![[8., 2.5, 0.091]];
    let [x0, y0, x1, y1] = zone;
    s.rules = Some(
        serde_json::from_value(serde_json::json!([
            {"id":"foul","on":"RobotEnter","source":"Exercise 1","when":{"All":[{"Side":0},
                {"Overlaps":{"min":[x0,y0,0],"max":[x1,y1,3]}}]},"effects":[{"OpponentAward":5}]}
        ]))
        .unwrap(),
    );
    s.bot_avoid = serde_json::from_value(avoid).unwrap();
    s
}
fn declare(side: usize) -> serde_json::Value {
    serde_json::json!([{"rule":"foul","side":side}])
}
fn fouls(g: &Game) -> usize {
    g.ledger
        .iter()
        .filter(|e| e.kind.starts_with("Rule foul"))
        .count()
}
// Runs the bot and returns (ticks with the chassis center inside the box, foul count).
fn trespass(mut g: Game, zone: [f32; 4], ticks: usize) -> (usize, usize, Game) {
    let mut inside = 0;
    for _ in 0..ticks {
        g.step(Input::default());
        let [x, y, _] = g.snapshot().robots[0].pose.pos;
        inside += ((zone[0]..=zone[2]).contains(&x) && (zone[1]..=zone[3]).contains(&y)) as usize;
    }
    let n = fouls(&g);
    (inside, n, g)
}
const MID: [f32; 4] = [4., 1.5, 5., 3.5];
#[test]
fn a_rearm_delay_counts_one_foul_for_a_robot_that_bobs_across_a_line() {
    let count = |rearm: Option<u32>| {
        let mut s = zone_season(MID, serde_json::json!(null));
        s.robots[0].bot = None;
        let [x, y, _] = s.robots[0].start;
        let lo = x + 0.9;
        s.rules = Some(
            serde_json::from_value(serde_json::json!([
                {"id":"foul","on":"RobotEnter","source":"Exercise 1","rearm":rearm,
                 "when":{"Inside":{"min":[lo,y-1.0,0],"max":[lo+3.0,y+1.0,3]}},
                 "effects":[{"OpponentAward":5}]}
            ]))
            .unwrap(),
        );
        let mut g = Game::new(s, 42, Some(0)).unwrap();
        let mut crossings = 0;
        let mut inside = false;
        let mut forward = 1.;
        for _ in 0..900 {
            let at = g.snapshot().robots[0].pose.pos[0];
            let now = at >= lo;
            crossings += (now && !inside) as usize;
            inside = now;
            // Drive in until well past the line, then back out, again and again.
            if at > lo + 0.3 {
                forward = -1.;
            } else if at < lo - 0.3 {
                forward = 1.;
            }
            g.step(Input {
                movement: Movement::Field,
                x: forward,
                ..Default::default()
            });
        }
        (crossings, fouls(&g))
    };
    let (crossings, plain) = count(None);
    assert!(
        crossings >= 3,
        "the drive must cross more than once: {crossings}"
    );
    assert_eq!(plain, crossings);
    assert_eq!(count(Some(2000)).1, 1);
    let mut s = zone_season(MID, serde_json::json!(null));
    s.rules.as_mut().unwrap()[0].rearm = Some(0);
    assert!(s.validate().is_err());
}
#[test]
fn bot_routes_around_a_barred_zone_and_still_scores() {
    let open = zone_season(MID, serde_json::json!(null));
    let (inside, n, _) = trespass(Game::new(open, 42, None).unwrap(), MID, 1000);
    assert!(inside > 0 && n > 0, "control run must trespass");
    let (inside, n, g) = trespass(
        Game::new(zone_season(MID, declare(0)), 42, None).unwrap(),
        MID,
        1000,
    );
    assert_eq!((inside, n), (0, 0));
    assert!(g.snapshot().score[0] > 0);
}
#[test]
fn zone_is_free_for_the_permitted_alliance_or_phase() {
    let (inside, n, _) = trespass(
        Game::new(zone_season(MID, declare(1)), 42, None).unwrap(),
        MID,
        1000,
    );
    assert!(inside > 0 && n > 0);
    let mut s = zone_season(
        MID,
        serde_json::json!([{"rule":"foul","side":0,"phases":["later"]}]),
    );
    s.phases.push(phase("later", 10, Active::Both));
    let (inside, n, _) = trespass(Game::new(s, 42, None).unwrap(), MID, 1000);
    assert!(inside > 0 && n > 0);
}
#[test]
fn sealed_or_enclosed_goals_are_held_or_retargeted() {
    let wall = [1.7, 0., 2.1, 5.];
    let mut s = zone_season(wall, declare(0));
    s.piece.spawns = vec![[2.9, 2.5, 0.091], [0.5, 0.5, 0.091]];
    let (inside, n, g) = trespass(Game::new(s, 42, None).unwrap(), wall, 1000);
    assert_eq!((inside, n), (0, 0));
    assert!(g
        .ledger
        .iter()
        .any(|e| e.kind == "Pickup" && e.piece == Some(1)));
    // Only a sealed-off piece and one inside the zone: hold, finish, never trespass.
    for spawn in [[2.9, 2.5, 0.091], [1.9, 2.5, 0.091]] {
        let mut s = zone_season(wall, declare(0));
        s.piece.spawns = vec![spawn];
        let (inside, n, g) = trespass(Game::new(s, 42, None).unwrap(), wall, 1001);
        assert_eq!((inside, n), (0, 0));
        assert!(g.done());
    }
}
#[test]
fn bot_inside_a_barred_zone_leaves_it() {
    let mut s = zone_season(MID, declare(0));
    s.robots[0].start = [4.5, 2.5, 0.];
    let mut g = Game::new(s, 42, None).unwrap();
    let mut left = None;
    for t in 0..1000 {
        g.step(Input::default());
        let [x, y, _] = g.snapshot().robots[0].pose.pos;
        let inside = (MID[0]..=MID[2]).contains(&x) && (MID[1]..=MID[3]).contains(&y);
        match left {
            None if !inside => left = Some(t),
            Some(_) => assert!(!inside, "re-entered at {t}"),
            _ => {}
        }
    }
    assert!(left.is_some_and(|t| t < 300));
}
#[test]
fn humans_and_authored_routes_still_take_the_penalty() {
    let mut g = Game::new(zone_season(MID, declare(0)), 42, Some(0)).unwrap();
    run(
        &mut g,
        400,
        Input {
            x: 1.,
            ..Default::default()
        },
    );
    assert_eq!(fouls(&g), 1);
    let mut s = zone_season(MID, declare(0));
    s.robots[0].bot = None;
    s.phases[0].control = Control::Auto;
    s.robots[0].route = vec![Waypoint {
        x: 8.,
        y: 2.5,
        heading: 0.,
        speed: 3.,
        wait: 0,
        action: Action::Idle,
    }];
    let mut g = Game::new(s, 42, None).unwrap();
    run(&mut g, 400, Input::default());
    assert_eq!(fouls(&g), 1);
}
#[test]
fn avoidance_declarations_are_validated() {
    for bad in [
        serde_json::json!([{"rule":"nope","side":0}]),
        serde_json::json!([{"rule":"foul","side":2}]),
        serde_json::json!([{"rule":"foul","side":0,"phases":["missing"]}]),
        serde_json::json!([{"rule":"foul","side":0,"extra":1}]),
    ] {
        let mut s = zone_season(MID, serde_json::json!(null));
        match serde_json::from_value::<Option<Vec<Avoid>>>(bad) {
            Ok(a) => s.bot_avoid = a,
            Err(_) => continue,
        }
        assert!(s.validate().is_err());
    }
    let mut s = zone_season(MID, declare(0));
    assert!(s.validate().is_ok());
    // A rule that is not an entry penalty is not a region to avoid.
    s.rules.as_mut().unwrap()[0].on = frc_sim::rules::Trigger::Pickup;
    assert!(s.validate().is_err());
    // A contact foul inside a zone is one too.
    s.rules.as_mut().unwrap()[0].on = frc_sim::rules::Trigger::OpponentContact;
    assert!(s.validate().is_ok());
}
// Zone edges at every offset against the 0.24 m grid: the footprint, not just the center, stays out.
#[test]
fn bot_footprint_never_grazes_a_barred_zone_at_any_grid_offset() {
    let (mut bad, mut scored) = (vec![], 0);
    for k in 0..24 {
        let dx = k as f32 * 0.02;
        for (y0, y1) in [
            (1.5 + dx, 3.5 + dx),
            (0., 2.9 + dx / 2.),
            (2.1 + dx / 2., 5.),
        ] {
            for py in [2.5f32, 0.6, 4.4] {
                let zone = [4. + dx, y0, 5. + dx, y1];
                let mut s = zone_season(zone, declare(0));
                s.piece.spawns = vec![[8., py, 0.091]];
                let (inside, n, g) = trespass(Game::new(s, 42, None).unwrap(), zone, 1000);
                scored += (y0 == 0. && py == 2.5 && g.snapshot().score[0] > 0) as usize;
                if n > 0 || inside > 0 {
                    bad.push((zone, py, inside, n));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} fouled: {bad:?}", bad.len());
    // The zone against the y=0 wall leaves an open lane on the far side at every offset.
    assert_eq!(scored, 24, "bots must still route around and score");
}

/// A season may declare a starting line per alliance: bumpers must overlap it, and an alliance
/// without one starts anywhere.
#[test]
fn robots_start_over_their_starting_line() {
    let at = |x: f32, heading: f32, side: usize| {
        let mut s = range();
        let y = s.field[1] / 2.;
        s.blocks.clear();
        s.piece.spawns.clear();
        s.robots.truncate(1);
        s.robots[0].start = [x, y, heading];
        s.robots[0].profile.size = [0.8, 0.6, 0.4];
        s.start_zones = serde_json::from_value(serde_json::json!([
            {"side": side, "source": "G1", "min": [3., 0., 0.], "max": [3.05, s.field[1], 2.]}
        ]))
        .unwrap();
        s.validate().map_err(|e| format!("{e:#}"))
    };
    let side = range().robots[0].side;
    for x in [2.61, 3., 3.44] {
        assert_eq!(at(x, 0., side), Ok(()), "{x}");
    }
    for x in [2.59, 3.46] {
        let e = at(x, 0., side).unwrap_err();
        assert!(
            e.starts_with("E_START /robots/0") && e.contains("(G1)"),
            "{e}"
        );
    }
    // Turned sideways the chassis reaches less far.
    assert!(at(2.61, std::f32::consts::FRAC_PI_2, side).is_err());
    assert_eq!(at(1.5, 0., 1 - side), Ok(()));
}

#[test]
fn route_fire_waypoint_auto_aims_unless_opted_out() {
    let heading_at_release = |auto_aim: Option<bool>| {
        let mut s = range();
        s.robots[0].preload = 1;
        s.robots[0].auto_aim = auto_aim;
        s.phases[0].control = Control::Auto;
        s.robots[0].route.push(Waypoint {
            x: 1.,
            y: 2.5,
            heading: std::f32::consts::FRAC_PI_2,
            speed: 1.,
            wait: 2,
            action: Action::Fire,
        });
        let mut game = Game::new(s, 3, Some(0)).unwrap();
        for _ in 0..400 {
            game.step(Input::default());
            let snap = game.snapshot();
            if snap.robots[0].inventory.is_empty() {
                return snap.robots[0].pose.heading;
            }
        }
        panic!("never fired")
    };
    // The goal is straight ahead, so aiming turns the robot away from the waypoint heading.
    assert!(heading_at_release(None).abs() < 0.12);
    assert!((heading_at_release(Some(false)) - std::f32::consts::FRAC_PI_2).abs() < 0.12);
}

// A shoot-on-the-move turret bot fills its hopper like any bot instead of collecting one piece,
// shooting it and going back, then empties it while still driving.
#[test]
fn turret_bot_fills_then_shoots_on_the_move() {
    let mut s = range();
    s.phases[0].ticks = 4000;
    s.robots[0].bot = Some(policy(Role::Scorer));
    s.robots[0].equipment = Some(turret());
    s.robots[0].profile.capacity = 20;
    s.robots[0].profile.launch = 9.;
    s.piece.spawns = (0..16)
        .map(|k| [2.2 + 0.5 * (k % 4) as f32, 1.0 + (k / 4) as f32, 0.091])
        .collect();
    let mut g = Game::new(s, 42, None).unwrap();
    let (mut held, mut most, mut fastest) = (0i32, 0, 0f32);
    let mut releases = 0;
    while !g.done() {
        let seen = g.ledger.len();
        run(&mut g, 1, Input::default());
        for e in g.ledger[seen..].iter().filter(|e| e.robot == Some(0)) {
            match e.kind.as_str() {
                "Pickup" => {
                    held += 1;
                    most = most.max(held);
                }
                "Release" => {
                    held -= 1;
                    releases += 1;
                    let v = g.snapshot().robots[0].pose.vel;
                    fastest = fastest.max(v[0].hypot(v[1]));
                }
                _ => {}
            }
        }
    }
    let entries = g.ledger.iter().filter(|e| e.kind == "Entry basket").count();
    println!("most held {most}, releases {releases}, fastest release {fastest}, entries {entries}");
    assert!(most >= 10, "most held {most}");
    assert!(
        fastest > 0.5,
        "it shoots on the move: fastest release {fastest} m/s"
    );
    assert!(entries > 8, "{entries}");
}

// Sweeping: a bot with room heads for a pile of pieces rather than the lone nearest one.
#[test]
fn bot_with_room_sweeps_a_pile_before_a_lone_piece() {
    let first = |capacity: usize| {
        let mut s = range();
        s.robots[0].bot = Some(policy(Role::Scorer));
        s.robots[0].profile.capacity = capacity;
        s.blocks.clear();
        // A lone piece 1.5 m ahead-left; eight in a tight pile 4 m ahead-right.
        let mut spawns = vec![[2.0, 3.6, 0.091]];
        spawns.extend((0..8).map(|k| {
            [
                5.0 + 0.2 * (k % 4) as f32,
                1.2 + 0.2 * (k / 4) as f32,
                0.091,
            ]
        }));
        s.piece.spawns = spawns;
        let mut g = Game::new(s, 42, None).unwrap();
        run(&mut g, 1500, Input::default());
        g.ledger
            .iter()
            .find(|e| e.kind == "Pickup")
            .and_then(|e| e.piece)
            .unwrap_or_else(|| panic!("{:?} {:?}", g.ledger, g.snapshot().robots[0].pose.pos))
    };
    assert_ne!(first(10), 0, "with room it sweeps the pile first");
    // With room for one piece there is nothing to sweep: the nearest piece wins.
    assert_eq!(first(1), 0);
}

// A multi-lane hopper empties in a fraction of capacity × fire_ticks: a bot keeps topping up
// while it can still fetch, drive back and fire what it would hold, instead of giving up on
// filling because a full hopper fired one ball at a time would not fit in the phase.
#[test]
fn multi_lane_bot_keeps_filling_in_a_short_window() {
    let mut s = range();
    s.blocks.clear();
    s.phases[0].ticks = 1500;
    s.robots[0].bot = Some(policy(Role::Scorer));
    s.robots[0].preload = 1;
    let p = &mut s.robots[0].profile;
    (p.capacity, p.fire_ticks, p.lanes, p.pickup_ticks) = (80, 15, Some(4), 5);
    s.piece.spawns = (0..30)
        .map(|k| {
            [
                2.0 + 0.35 * (k % 6) as f32,
                1.2 + 0.6 * (k / 6) as f32,
                0.091,
            ]
        })
        .collect();
    let mut g = Game::new(s, 42, None).unwrap();
    run(&mut g, 1500, Input::default());
    let (mut held, mut biggest, mut last) = (1i32, 0, "");
    for e in g.ledger.iter().filter(|e| e.robot == Some(0)) {
        match e.kind.as_str() {
            "Pickup" => held += 1,
            "Release" => {
                if last != "Release" {
                    biggest = biggest.max(held);
                }
                held -= 1;
            }
            _ => {}
        }
        last = e.kind.as_str();
    }
    assert!(biggest >= 15, "largest load fired {biggest}");
}

// A bot shuttles as a stockpiling tactic: only while its alliance cannot score, and only a full
// hopper, never one piece at a time. While its goal is active it scores directly.
#[test]
fn bot_shuttles_a_full_hopper_only_while_its_goal_is_off() {
    let mut s = range();
    s.blocks.clear();
    let mut off = s.phases[0].clone();
    (off.id, off.ticks, off.active) = ("off".into(), 2500, Active::None);
    let mut on = s.phases[0].clone();
    (on.id, on.ticks) = ("on".into(), 1500);
    s.phases = vec![off, on];
    s.robots[0].bot = Some(policy(Role::Scorer));
    s.robots[0].profile.capacity = 4;
    s.targets[0].shuttle = Some(Shuttle {
        margin: 0.5,
        landing_fraction: 0.5,
    });
    // Pieces beyond the goal, where a declared shuttle applies.
    s.piece.spawns = (0..12)
        .map(|k| {
            [
                8.0 + 0.4 * (k % 4) as f32,
                1.2 + 1.0 * (k / 4) as f32,
                0.091,
            ]
        })
        .collect();
    let mut g = Game::new(s, 42, None).unwrap();
    let (mut held, mut last, mut shuttled) = (0usize, String::new(), vec![]);
    let mut modes = vec![];
    while !g.done() {
        let seen = g.ledger.len();
        run(&mut g, 1, Input::default());
        let snap = g.snapshot();
        modes.push((snap.phase, snap.robots[0].controller.clone()));
        for e in g.ledger[seen..].iter().filter(|e| e.robot == Some(0)) {
            match e.kind.as_str() {
                "Pickup" => held += 1,
                "Release" => {
                    if last != "Release" && e.phase == 0 {
                        shuttled.push(held);
                    }
                    held -= 1;
                }
                _ => {}
            }
            last = e.kind.clone();
        }
    }
    assert!(!shuttled.is_empty(), "it shuttles while its goal is off");
    assert!(
        shuttled.iter().all(|&n| n == 4),
        "only full hoppers: {shuttled:?}"
    );
    assert!(
        !modes.iter().any(|(phase, m)| *phase == 1 && m == "Shuttle"),
        "no shuttling while it can score"
    );
}
