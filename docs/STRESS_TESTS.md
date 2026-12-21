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

### Still open

- Bots still go idle late in a match once the nodes left for their piece type are ones they cannot reach. Not chased further.
- Blue now outscores red in 7 of 10 seeds of both Charged Up probes (red won 7 of 10 before the robot starts moved). The probe's mirroring is rough and the cause was not looked for.
