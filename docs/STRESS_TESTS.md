# Stress probes on unseen games · December 21, 2026

The engine was shaped around REBUILT and the REEFSCAPE rehearsals. To see how it does on games it was not built for, two synthetic probes were written by hand from public descriptions of FRC 2022 Rapid React and 2023 Charged Up. They are **not** official seasons: no CAD, no tag layout, no manual hash, rough dimensions unchecked against drawings. They test the vocabulary and the bots, never the real games.

- Generators: `tools/stress/rapid_react.py`, `tools/stress/charged_up.py --strict | --sandbox`
- Fixtures: `tests/fixtures/stress/*.json`
- Regression tests: `tests/stress.rs`

Reproduce the numbers below with `frc-sim seeds --definition tests/fixtures/stress/<file>.json --seeds 1-10`.

## Rapid React shape (2022)

Expressed: two cargo colours credited by colour (one target per alliance at the same hub, each taking its own `piece_type`), upper and lower hub, auto bonuses through Entry rules, taxi as a RobotEnter rule, four hangar rungs with real heights climbed bar by bar, terminals as sources, cargo and hangar ranking points through counters.

Result: validates first time, plays, repeats seed 42 identically, no idle robots.

Gaps found on the first pass, and what became of them:

- **Staggered rungs: fixed.** Rung-by-rung climbing (`arm.stroke`) used to work up one vertical stack only (bars within 0.1 m in plan). Climb stations now take a `ladder` id: bars sharing one may stand apart, each next bar strictly higher, within one stroke up and within `arm.reach` across. The probe's rungs are 0.6 m apart at the real heights and bots reach the traversal rung every match. Test: `a_rapid_react_shaped_probe_validates_scores_both_hubs_and_climbs_its_staggered_ladder` (no traversal climb without the change).
- **Uncalibrated bots overscore: knob added, calibration still needs data.** Idealised bots scored 335 and 341 an alliance (seeds 1-10, with the ladder). A season can now set `bot_driver`, a driver profile for every bot (a bot's own driver fields win, field by field). The probe uses the uncalibrated Developing preset: 225 and 230. That is still high, because the probe robots are idealised (fast cycles, accurate shots); bringing totals to real 2022 numbers needs a profile fitted from match data (`frc-sim calibration`). Test: `a_season_bot_driver_slows_every_bot_without_editing_robots`.
- **One climber per alliance.** The second climber still yields the shared hangar. Not changed.
- **Lower hub ring.** A target is a disc or polygon, so the lower hub's four openings are one ring-shaped approximation.
- **Authoring trap.** In the first draft of the probe the hub body's top sat 4 cm under the upper opening, less than a cargo radius, so every shot stopped on the roof without crossing the opening: 307 shots, 0 upper entries, no error. A block top must sit at least one piece radius below a target plane.

## Charged Up shape (2023)

Expressed: 27 nodes per grid as Place stations with auto and teleop values, cones and cubes as two piece types, substations as sources, mobility as a RobotEnter rule. In `--strict` the cone is a `Frustum` (0.33 m tall on a 0.21 m base) and the cube a 0.24 m `Box`; `--sandbox` keeps the older tube and sphere.

The first pass could not express the charge station or links, so `--strict` declared them required Unsupported and validation refused it. Both are now built from general pieces, nothing Charged Up specific in the engine, and `--strict` validates and plays:

- **Tilting charge station.** The deck is a hinged block (`hinge`: 15 degrees each way, 30 kg, damped) with a ramp flap pinned to each edge (`hinge.to`) that rests on the carpet. Robots tip it by driving on. Docked is the rule condition `OnBlock` (resting on the deck, off the carpet), engaged is `OnBlock` plus `Level` (within 2.5 degrees of horizontal), judged per robot with RobotPhaseEnd at the end of auto and after the settle period; a counter lets only one robot score in auto. Bots go there through `Park` stations (one spot in auto, two at the end), enter from the end that is down and lean toward the end that is up to balance it.
- **Links.** The `Runs` effect counts runs of three neighbouring filled nodes along each grid row and sets a `links` counter; the sustainability ranking point reads it at Finish. Activation reads a `charge` counter.

Seeds 1-10 with shaped cones and cubes: scores 96 and 88 on average; bots placed 163 cones and 144 cubes (307; 319 with the old tube and sphere); the auto robot docks in 15 of 20 alliance-autos (12 engaged); 9 robots engaged at the end; 64 links. Engagement at the end swings with the seed: over seeds 1-30 the shaped and the old pieces gave 41 and 51 engaged robots, and seeds 21-30 alone 22 and 19. No robot tipped over across seeds 1-3. Test: `a_charged_up_shaped_probe_with_a_tilting_station_and_links_validates_and_plays` (also checks both shapes get placed), plus `a_hinged_deck_tips_to_its_limit_under_a_load_and_carries_its_flap` and `hinges_and_parks_are_checked` in src/physics.rs.

Two findings along the way, now in kit/MECHANICS.md: the probe robots first had their centre of mass at mid-height of a 0.9 m box and went over backwards on every ramp (the probe now sets `com` 0.25 m low, as real robots are), and a 3 cm thick flap's end was a step no chassis could climb (flaps are 1.2 cm).

Still approximations, labeled in the probe's coverage:

- **Cones and cubes** are rigid: the real cube is soft. An intake takes a tipped cone as easily as an upright one.
- **Hybrid nodes** take any piece in the game, a station takes one type.
- **Engagement** does not check that every robot touching the station is docked.
- **Disabled robots have no brake**, so a deck left tipped at the buzzer sheds them during the settle period.

`--sandbox` stays as the plan B example ([KICKOFF_REVIEW.md](KICKOFF_REVIEW.md)): links and bonuses Manual, station held level and labeled LIMITED SANDBOX. It validates and plays.

### Bug found and fixed: bots froze on set-back nodes

Charged Up's nodes sit over the grid's base. A bot works a station from half its length plus 0.14 m, which put the stand point inside that base, so the bot drove at it all match holding its piece. Seeds 1-10 before the fix: exactly 4 placements per alliance in every match (preloads and the first pickups), scores 23 and 26, all six robots idle from about 20 s.

Fix (`src/sim.rs`, Place stations without a socket): when the usual stand point does not fit the chassis, the bot stands farther out, up to 95% of its arm's reach, on the nearest bearing where the chassis fits inside the field. Stations that had room are untouched: the pinned ledgers of the five bundled seasons and the full Rust suite are unchanged. Test: `bots_work_nodes_set_back_behind_a_low_base` (fails without the fix with "side 0 placed 12 over seeds 1-3"; the floor is summed over three seeds because Windows and Linux runs differ).

After the fix, seeds 1-10: 7 to 27 placements per alliance, scores 51.5 and 65.6 on average. (The sandbox later got the same robot starts and low centre of mass as the strict probe: 5 to 23 placements, 72 and 58.)

### On FIRST's official 2023 field CAD

The probes above are hand-written boxes. To check the real kickoff path, the official 2023 field STEP (FIRST's CHARGEDUP2023Field-STEP.zip, sha256 2f244009...d39331f; the STEP inside 379254a8...) and WPILib's 2023-chargedup.json tag layout (v2023.4.3, sha256 97691088...59d66162) went through the same commands kickoff uses. Neither file is in the repository.

- `prepare-field`: 44 s, 11,216 parts, 10.4 M triangles, no unmeshed faces (3 mm deflection). The CAD is y-up and centred: `cad_rotation` [π/2, π, 0], `cad_offset` half the field.
- `check-registration` with the tag vinyls of tags 1-8 as landmarks: aligned, RMS 1.45 mm, worst 1.52 mm. `provisional-layout` on the same STEP reproduces the official tag positions within 1.5 mm.
- `tools/stress/charged_up_cad.py` puts the strict probe's rules on geometry measured from the CAD parts (charge station, grid base, barrier, substations; manual 2023-04-11 copy for the station's 15 degree limit and the point table) and adds PARK. The result is `tests/fixtures/stress/charged-up-cad.json`. `validate-season`, `check-registration --definition` and `import-season` all pass; the desktop app shows the real field mesh under the play (screenshots from tests/look.py with tests/look-match.js).

What the real geometry broke, all fixed in the engine, nothing Charged Up specific:

- **Thin walls.** The 2 cm barrier is thinner than a nav cell. The short last stretch to a target went straight through it, and a bot whose cell was closed got no route at all. Now the last stretch checks the blocks between (`Grid::crosses_solid`) and a bot in a closed cell backs out to the nearest open one (`Grid::escape`).
- **Gaps narrower than a robot.** The barrier meets the grid's base with a 1 cm gap. A bot pressed into that corner planned its way out through the gap and pushed into the wall all match. The way out now keeps the chassis' centre at least most of its narrower half from any block.
- **Head-on jams.** The lane between the charge station and the barrier is about one robot wide. Bots carrying a piece never checked for a stall, so two meeting head on waited for each other all match. A bot that stands still for 1.6 s short of its station now backs out and plans round the robots near it for 4 s (`Grid::detour`). Bots that stall while collecting do the same.
- **Heavy ramps** (25 kg) held the deck tipped; the CAD season uses 7 kg, which balances in auto.

Seeds 1-10 on the CAD season, before and after: scores 52.0/43.5 then 111.3/98.9, placements 162 then 376, every robot idle in the last third then none. The hand-written strict probe also gained: 96/88 then 132/142, 307 then 447 placements, 9 then 21 robots engaged at the end. Tests: `bots_keep_working_on_the_official_charged_up_field_geometry` (old code: 25 and 16 placements over seeds 1-3; now 59 and 55) and `a_bot_in_a_corner_does_not_leave_through_a_gap_narrower_than_itself`. The 2D view also drew 27 node names over each other; a name that would overlap one already drawn is now left out (web/labels.ts).

End of the match on the CAD station (30 seeds, 60 alliance endgames): robots used to slide off during the settle period, because disabled legacy robots coast (a pinned fidelity contract), so only 17 robots scored docked or engaged (12 and 5). The CAD season's robots now have force-model drivetrains (330 N), which brake when disabled: 110 stay on, but only 2 of them engaged. Fixed on the way in src/physics.rs: a hinge with damping 0 got a motor with zero gains, which made it creep down at 0.16 rad/s instead of falling (test `an_undamped_hinge_swings_freely_and_a_damped_one_at_its_rate`).

Leveling it: only 2 of those 110 were engaged, and the cause was the model, not the bots. The raised end's ramp propped the deck up, because the 0.5 friction every hinged block had locks a steep ramp's foot; and the deck was a plain seesaw. The 2023 manual (5.4) says the ramps pivot and slide and that the station "will naturally return to the middle of the LEVEL range". Hinges now take `friction` and `stiffness` (a spring to the declared pose), general settings that default to the old behaviour. A follow-up review of the ramp angles found a second error: the ramps' 0.7 rad hinge limit stopped the raised one at 59 degrees with its foot 5 cm in the air, where the manual says about 71.5. The ramp hinges now sit where the manual's three angles (11, 34.25, 71.5) put them, 0.58 m from the deck's axis, with a 1.0 rad limit: the model gives 10 and 73 degrees with both feet on the carpet. The deck block ends at those hinges, 3 cm short of the real edge a side, so no step stands proud of the ramp.

On that geometry over 30 seeds, 109 robots are on the station at the end: 70 engaged with ramp friction 0.2 and a 300 N·m/rad spring, against 0 of 104 with neither setting. Auto: 28 engaged and 8 docked, against 23 and 30. (The first version of this fix, on the wrong ramp geometry, gave 77 of 105 and, in auto, 44 and 5.) Both values are estimates, since the manual gives neither: friction 0.3 gives 65 of 110 but no longer levels the empty deck, and springs of 200 and 500 N·m/rad give 66 of 98 and 81 of 101. The spring was picked by what levels the empty deck in a few seconds, not by the match count. Test: `a_tipped_deck_returns_to_level_on_springs_and_sliding_ramps`, which also checks the ramp angles and feet. The hand-written probes keep their plain seesaw.

Staged pieces: the season first had cones and cubes in each other's places and left the CAD's own pieces visible, so both were drawn. Cones are now at y 2.14 and 3.36, cubes at 0.92 and 4.58, as the CAD has them, and `hidden_parts` hides the CAD's (GE-23700, GE-23701). The hand-written probes keep their rough positions. With both changes seeds 1-10 average 127.3/123.5.

## Odd mechanics (invented game)

`tools/stress/odd_mechanics.py` writes a made-up game that uses the mechanics no other probe covers. It is **synthetic**: not a prediction of any real game, every dimension and point value is invented.

Expressed, all with general vocabulary (kit/MECHANICS.md): egg-shaped pieces (`Ellipsoid`), a three-piece carry limit (`robot_limits.pieces`), a trunk that rises 0.9 m once 8 seeds are in and then unlocks its climb (`slide`, Transition Block and Station), a gate that lifts at teleop, a point every 5 s to the leader (`Interval`, `CounterLeads`), a seeded pick of the bonus pod (`Draw`), one crossing award per robot (`RobotCounterAtLeast`), assists (`HandledByAtLeast`) and a point per loose piece on the far end (`PiecesIn`).

Seeds 1-10: 410.6 and 400.3 on average, five wins each, no idle robots, seed 42 repeats identically. The totals mean nothing, since the point values are invented. Tests: tests/mechanics.rs (one per mechanic, plus `the_odd_mechanics_probe_plays_every_mechanic`).

**Bug found and fixed: bots stuck behind a goal near a wall.** A bot shoots from a set distance on the line from the goal to itself. Behind a goal 1 m from the wall that point is outside the field, so a loaded bot pushed into the corner for the rest of the match. Three robots went idle over seeds 1-10. A bot that has stalled now goes round to the nearest shooting spot that fits (src/sim.rs `off_field`). Test: `a_bot_caught_behind_a_goal_near_a_wall_goes_round_to_shoot`. Arena is unchanged: 200 matches (seeds 1-40, as shipped and with four altered bot settings) gave the same ledgers as the build before.

Not covered, and still to be marked Approximate or Unsupported in a season:

- Soft pieces are rigid. Discs have no aerodynamic lift.
- Goals, stations and sources do not ride on a moving block, and goals cannot be carried by a robot.
- A block that moves sideways carries a robot standing on it only in a game that sets `engine_rules: 2`. Cause: the drive held the robot's speed against the field instead of against the block. On a plate sent 2 m in 4 s a standing robot was left 2 m behind; with rules 2 it ends within 0.1 m, with and without a `power` block (tests/mechanics.rs).
- Free-form stacking is limited to the fixed two-layer seats.
- Bots do not pass on purpose, so assists are mostly luck in bot matches.

### Still open

- Bots went idle late in the strict probe. Cause: each bot holds one piece, and several picked up a cube just before the last cube node was taken, so each stood holding a cube it could not place while cone nodes stayed empty. In a game with `engine_rules: 2` a bot sets such a piece down beside itself (`Put down` in the ledger) and its intake leaves that type alone. Seeds 1 to 10: 457 placements and 145.0 to 141.7 before, 533 and 166.5 to 162.4 with rules 2. The six robots are still listed idle in the last third, because by then the grids are full.

### Blue ahead of red on the CAD season

With openings varied (60 of them, 2 seeds each, starts moved up to 10 cm alike on both ends) blue led by 10.4 ± 1.6 points and 1.9 ± 0.2 placements. Reflecting the field across its long axis handed the lead to red, so something had a favourite hand. Single bots played alike on both ends; two teammates did not, and most of the gap went with the community barrier. Cause: a bot without a driver profile dodged every robot to the same rotational side, so on a mirrored field red's outgoing bots were pushed at the barrier and blue's away from it. Bots with a profile got this fix in v1.0.2 (`swerve` in src/sim/driver.rs); bots without one now use the same rule. After, on the same openings: -1.0 ± 1.9 points, -0.1 ± 0.2 placements. A larger run shows a small red edge is left: -3.9 ± 1.0 over 200 other varied openings (about 3% of the score), and at the shipped starts, where every seed shares one opening, -6.9 ± 2.5 on seeds 101-160 and -3.6 ± 1.6 on seeds 301-440 (14.2 ± 2.1 before the fix on 101-160). Also mirroring the bots' other one-sided choices (search order, back-out side, bearing order) only takes it to -2.4 ± 1.0, so its cause is open. Over seeds 1-30, 83 robots are engaged and 22 docked at the end (70 and 39 before), and in auto 24 and 24 (28 and 8 before). Test: `bots_without_a_profile_dodge_alike_on_both_ends_of_a_mirrored_field`.

Arena scores red about 27 points ahead (60 varied openings) by design: blue fields three scorers, red a hybrid and a defender (docs/fidelity/arena-season.md). With that document's mirrored control, the same roles on both ends, blue minus red is -3.7 ± 1.6 with blue listed first and -1.8 ± 2.0 with red listed first (240 openings, 2 seeds each, about 500 points a side).
