# Stress probes on unseen games · December 21, 2026

The engine was shaped around REBUILT and the REEFSCAPE rehearsals. To see how it does on games it was not built for, two synthetic probes were written by hand from public descriptions of FRC 2022 Rapid React and 2023 Charged Up. They are **not** official seasons: no CAD, no tag layout, no manual hash, rough dimensions unchecked against drawings. They test the vocabulary and the bots, never the real games.

- Generators: `tools/stress/rapid_react.py`, `tools/stress/charged_up.py --strict | --sandbox`
- Fixtures: `tests/fixtures/stress/*.json`
- Regression tests: `tests/stress.rs`

Reproduce the numbers below with `frc-sim seeds --definition tests/fixtures/stress/<file>.json --seeds 1-10`.

## Rapid React shape (2022)

Expressed: two cargo colours credited by colour (one target per alliance at the same hub, each taking its own `piece_type`), upper and lower hub, auto bonuses through Entry rules, taxi as a RobotEnter rule, four hangar rungs with real heights climbed bar by bar, terminals as sources, cargo and hangar ranking points through counters.

Result: validates first time, plays, repeats seed 42 identically, no idle robots. Seeds 1-10: alliance scores 332 and 338 on average, one climb per alliance per match.

Gaps found:

- **Staggered rungs.** Rung-by-rung climbing (`arm.stroke`) only works up one vertical stack: `src/sim/climb.rs` treats bars within 0.1 m in plan as one site. Rapid React's rungs are about 0.6 m apart and robots swing between them. The probe stacks them at one spot; a real draft would have to do the same and say so.
- **One climber per stack.** Both climbers on an alliance target the same stacked site and only one climbs.
- **Lower hub ring.** A target is a disc or polygon, so the lower hub's four openings around the body are one ring-shaped approximation.
- **Uncalibrated bots overscore.** About 45 shots a robot with almost every one scoring. Real elite alliances scored far less. Results compare designs; they do not predict scores.
- **Authoring trap.** In the first draft of the probe the hub body's top sat 4 cm under the upper opening, less than a cargo radius, so every shot stopped on the roof without crossing the opening: 307 shots, 0 upper entries, no error. A block top must sit at least one piece radius below a target plane. Worth adding to the kit's "Easy to miss".

## Charged Up shape (2023)

Expressed: 27 nodes per grid as Place stations with auto and teleop values, cones and cubes as two piece types, substations as sources, mobility as a RobotEnter rule, the charge station as a level deck with ramps and a Climb station.

Not expressible, so `--strict` declares them required Unsupported and validation refuses the draft with `E_UNSUPPORTED … Charge station`, which is what the kit tells an agent to do:

- **Tilting charge station.** No hinged or tilting bodies; engaged (level with all robots on it) cannot be judged.
- **Links.** Three adjacent scored nodes in a row: rules count entries, not adjacency.
- **Cones.** No cone shape; a hollow tube is the closest primitive and rolls like a pipe.
- **Hybrid nodes** take any piece in the game, a station takes one type.
- **Climb stations have no `phase_points`** (Place only), so auto and end-of-match docking are two stations at one spot.

`--sandbox` is plan B ([KICKOFF_REVIEW.md](KICKOFF_REVIEW.md)): links and bonuses Manual, station held level and labeled LIMITED SANDBOX. It validates and plays.

### Bug found and fixed: bots froze on set-back nodes

Charged Up's nodes sit over the grid's base. A bot works a station from half its length plus 0.14 m, which put the stand point inside that base, so the bot drove at it all match holding its piece. Seeds 1-10 before the fix: exactly 4 placements per alliance in every match (preloads and the first pickups), scores 23 and 26, all six robots idle from about 20 s.

Fix (`src/sim.rs`, Place stations without a socket): when the usual stand point does not fit the chassis, the bot stands farther out, up to 95% of its arm's reach, on the nearest bearing where the chassis fits inside the field. Stations that had room are untouched: the pinned ledgers of the five bundled seasons and the full Rust suite are unchanged. Test: `bots_work_nodes_set_back_behind_a_low_base` (fails without the fix with "side 0 placed 12 over seeds 1-3"; the floor is summed over three seeds because Windows and Linux runs differ).

After the fix, seeds 1-10: 7 to 27 placements per alliance, scores 51.5 and 65.6 on average.

### Still open

- Bots still go idle late in a match once the nodes left for their piece type are ones they cannot reach. Not chased further.
- Charge station climbs are rare (0 or 1 a match).
- Red outscored blue in 7 of 10 seeds. The probe's mirroring is rough and the cause was not looked for.
