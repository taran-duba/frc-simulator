# Implementation handoff · December 16, 2026

## December 31 · Describe a mechanism to your own coding agent

- Prototype start page, "Describe it…" (web/BenchDescribe.tsx): the user writes what they want, saves the season kit, copies a prompt for their own agent and pastes its answer back. The app calls no model. web/benchPrompt.ts builds the prompt from `bench_presets` (pieces, treads, motors, one example) and reads the JSON out of the answer; `bench_check` decides. A sketch the bench refuses still opens, with the reason shown; anything that is not a bench is refused in the dialog.
- `Copy` moved from web/StartPanel.tsx to web/ui.tsx, and the kit button became `SaveKit` in web/GameLibrary.tsx. No engine, schema or kit changes.
- Rehearsed once with a separate agent (Claude Sonnet) given only the prompt and a kit folder: a floor intake over the bumper fed 60 of 60 on seeds 1-20 and 120 of 120 on 21-60, rerun here with the same counts. It set the feed velocity on top of the floor speed, which the prompt did not explain; the prompt now does, and the design with that put right also fed 120 of 120. The reworded prompt has not been rehearsed again.
- Checks: `npm run build`, `npm test` (843 passed), and the dialog driven in headless Chrome at 1366, 1440 and 1920 wide with a faked backend, light and dark. Not run: the native window (clipboard, folder picker), Rust tests (no Rust changes), an agent that cannot run programs.

## December 30 · Research page

- A season can carry a top-level `research` block (src/model.rs `Research`): summary, rewards, strategies and mechanism ideas (kept or dropped, with numbers, earlier game and sources). It changes nothing in a match. Limits and links are checked with `E_RESEARCH` / `E_LIMIT`; a kept idea's `bench` must name a `bench_examples` entry. kit/MECHANICS.md ("Research notes") and kit/AGENT_PROMPT.md (and the copy in web/agentPrompt.ts) tell an authoring agent to write it, and now allow web search for design experience while still forbidding a finished season or simulator file. `kit/season.schema.json` regenerated.
- web/Research.tsx and web/research.css add a Research page (nav item, standalone like Prototype): rewards as bars, strategies with the chosen one marked, one lane per action with kept notes and dropped ones folded away. "Try it on the bench" opens the named bench on the Prototype page after the usual discard prompt. Source links reuse `Source` (now exported from web/Pickers.tsx). A season without research shows an empty state.
- desktop/src/bench.rs: the Prototype Examples shelf now shows the season's `bench_examples` when it has any, else the built-in ones.
- Checks: `npm run build` ok; `npm test` 839 passed, 0 skipped (engine-parity ran against a fresh CLI); `cargo fmt --check` and `cargo clippy --workspace --all-targets --release -- -D warnings` clean; `cargo test --release -p frc-sim` all pass, including three `research_tests` in src/model.rs (bad link, unknown or dropped-idea bench, over-limit counts, a kept idea naming a real bench); `sh tests/cli.sh` passed; schema matches `frc-sim schema`. Looked at in headless Chrome with a made-up research block at 1366 and 1440, light and dark: no horizontal overflow.
- Not run: `--features reference,reefscape` tests, tests/cube.py, tests/robot_step.py, the native window. The visual check used a synthetic research block; no real authored season carries `research` yet, so the page is untested against an agent's own text.

- `web/Field.tsx` uses `web/blockRobot.ts` for non-CAD robots: one merged mesh from the profile and Builder parts, with separate moving placement lift. Visual approximations only; no engine changes.
- `npm run build && npm test`: 997 passed, including `web/blockRobot.test.ts` bounds, shooter and intake checks. Checked in the native window on draft17 and reefscape-study@study3 (field and follow cameras).
- Render cost on an M4, draft17 full match, 1440x864, old boxes against new models: 60.0 FPS both; one draw with a forced GPU finish 11.7 ms against 11.9 ms (one unlocked 40 s run each; timer resolution 1 ms), 103 against 91 draw calls, about 9,000 more triangles in 3.86 million. Not a G13 run.
- kit/AGENT_PROMPT.md (the copied prompt) and kit/MECHANICS.md say which season fields decide a robot's look.

## December 29 · UI consistency pass

- Drive no longer gets the wide inspector: `main:has(.wide)` also matched the Match/Sandbox toggle, so the field changed width between Drive and Build. It is now `main:has(> aside.wide)`, Compare only, as DESIGN.md says (web/style.css).
- `Versus` and `Bars` rows share one grid (subgrid), so a long label no longer shortens its own bar (web/ui.css).
- On the 2D field the held-piece dot sits on the rear bumper over the id; it used to peek out from behind the name as "(B1" (web/Field.tsx).
- Library section labels are sentence case, per DESIGN.md. Cards and dialogs use one 6px radius, now in DESIGN.md.
- Checked: `npm run build`, `npm test` (993 passed), and headless Chrome captures of every workspace at 1366x768, 1440x900 and 1920x1080 with no horizontal overflow; `tests/walkthrough.py` passed in the native WebView. `tests/cad_walkthrough.py` passes its 13 steps and fails the last check on macOS ("half an import is left", after a step it marks Linux-only); not compared against the old code. Phones and tablets are out of scope.

## PR 13 review on Linux x86-64

- Shared engine changes in `src/sim/electrics.rs`, `src/sim.rs` and `src/sim/station.rs`. Powered shots now use loaded wheel speed, angular impulse, outlet rotation and hood spin. Each lane spends the remaining wheel energy. Voltage constrains stalled loads and the climber pays copper losses before lifting. A replay of the tall differential bots showed robot 4 tipping near climbing robot 5 at tick 14,422 of seed 3. Powered bots now make space for a climbing teammate. No changes to season-specific rules, schema or asset files.
- Read [the calculations, input hashes, limits and measurements](docs/PR13_PHYSICS.md) and [power equations](docs/POWER.md). The exact Linux x86-64 triangle count in `tests/reference.rs` was confirmed by a fresh conversion. The test also pins the source hash and checks the filtered mesh against the total. The original Mac count remains.
- Updated `kit/AGENT_PROMPT.md`, `kit/MECHANICS.md`, `web/agentPrompt.ts` and the prompt test. Re-export the kit and copy the new prompt together. It calls for a physics audit, centre clearance, justified soft material data, controlled positive and negative cases, comparison of definition and package, and validation after extracting the ZIP. No separate agent has rehearsed a new game with this prompt yet.
- `npm ci`, `npm run cad`, `npm test` (832 passed with release CLI), `npm run build`, `cargo fmt --all --check`, `cargo clippy --locked -p frc-sim --all-targets --features reference -- -D warnings`, `work/venv/bin/python tests/robot_step.py`, `work/venv/bin/python tests/cube.py`, `sh kit/reference.sh` and `sh tests/cli.sh` passed. Schema matched. `target/release/frc-sim validate-season --definition FILE` and `smoke --definition FILE --seed 42` passed on all six bundled synthetic seasons and samples/rebuilt/season.json. `seeds --definition seasons/slots.json` repeated 42 identically. Full-field and frontend checks used the standard release CLI before the bot clearance adjustment, which only affects powered bots.
- Further checks found three failures. In `src/physics/soften.rs` a contact discovered deep in an overlap could convert the whole depth into velocity in one substep. Both kinds of soft contact now keep the full stopping impulse and take up residual overlap at the existing 4 m/s limit. Crate-yard seed 4 with swinging panels had two pieces out, both above the perimeter. After the change there was one, also above the perimeter. This does not prove all wall contacts safe. The other failures were test assumptions. Draft8 seed 42 scored 95–77 (75–77 fuel plus 20–0 tower). The ranking test checks the credits, outcome and no-bonus conditions instead of assuming red wins. In the strict placement probe the old bots filled 53 of 54 nodes. The prior four-node improvement demanded 57. The test now requires all 54 distinct nodes, improvement and no put-down while a compatible node remains open.
- Rust core on Linux, `cargo test --locked --release --features reference --no-fail-fast` gave 783 passed, 3 failed and 8 ignored. A temporary local RUSTC_WORKSPACE_WRAPPER used `-C opt-level=1` for the core and CLI, `-C opt-level=0` for integration test drivers, `-C codegen-units=128 -C lto=off` for both, and default release dependencies. No build flags changed in the repo. With the same settings and feature, reruns of `--test moving_checks` (17), `--test reference` (19), `--test stress` (8), `--test kit_season` (7) and `--lib --test moving_parts --test moving_stress --test soft_match` (140, two ignored) all passed their active cases. Together with the added deep-contact regression this covers 787 passing cases across runs, not one clean full run. Eight ignored cases include benchmarks, diagnostics, a Mac-only ledger and external part names. After the bot fix CLI integration and the draft13 ledger passed again. Final formatting and strict Clippy passed.
- Pending hardware measurements and live workflows remain as listed below. The desktop workspace requires WebKitGTK 4.1 development files unavailable here. Next verify real robot shots, lift current and crowded contact behavior independently of the tuning data.

## December 29 (merge): battery, moving parts, revisions, driver range

Branches agent/driving, agent/workflow, agent/engine-fix and agent/range-ui are merged. Their entries follow below.

- **Fixed in the merge:** a joint's folded position (`stowed`) now moves with its travel when a setup goes to a new CAD revision, and is dropped by name when the CAD's own travel changed (src/cad/revise.rs, `the_folded_position_goes_with_the_travel`).
- **Checks on the merged state (Linux):** fmt, clippy with the reference feature, schema equality, web build, 832 web tests, the exporter tests, tests/cli.sh, cube.py, robot_step.py, tests/walkthrough.py and tests/cad_walkthrough.py pass. Rust: 865 passed, 8 ignored, 1 failed, which is the known triangle count in `source_match_and_boundaries` (Linux 3,884,174, Mac 3,883,038). Seeds 1 to 3 of the six bundled seasons give the same event files as the released engine.
- **Checked by its author only:** the second round on readiness and revisions, the second round on moving parts and its last change to `give_way`, the last fixes to the battery and drives, and the driver range in the app. A third independent check was stopped to save usage.
- **Not verified:** macOS and Windows by hand, the exporter inside SolidWorks, a live Onshape account, a new game written from the kit by a coding agent, and the battery against a log it was not fitted to.

## December 29, second round (engine agent): moving parts after the second check

Branch agent/engine-fix, from 8d08d72. The list is work/agents/engine-check-3.md. Robots without moving parts play as before.

**Tipping over the own intake** (src/physics.rs `give_way`)

- A part that had stopped was as rigid as the chassis, so a robot that drove on climbed over its own swing-down intake. A part on a hinge now gives way when the load against its joint passes the force it moves with (60 N for an intake, 150 N for an arm: estimates, as before). Load through the hinge, such as a push on the flat end of a level panel, is still rigid.
- Crate yard, six bots with the checker's 1.5 rad panel, seeds 1 to 170, rigid and soft, all robots free or each kept to one piece type: 680 matches before and after.

| | before (456c94a) | after | no moving parts |
|---|---|---|---|
| a robot past 56 degrees, rigid | 3 of 340 | 1 of 340 | 0 of 136 |
| the same, soft | 5 of 340 | 0 of 340 | 0 of 540 |
| a robot past 17 degrees, rigid | 22 of 340 | 3 of 340 | 0 of 136 |
| the same, soft | 37 of 340 | 14 of 340 | 3 of 540 |

- Total score changes by +1.3 on 809, 95 % interval -3.6 to +6.2: no effect shown. Matches with these robots took 4 to 14 % more processor time in a sample of ten.
- Left: rigid pieces, each robot kept to one type, seed 76. Robot 0 tips at tick 10,867 with its panel stopped half way out and no other robot near, and stays down. The cause was not traced. Matches are chaotic, so other seeds can still tip.
- At full speed against a step a robot nods by up to 0.11 rad when the end of its intake hits, and comes back down. Before it stayed up at 0.29 rad.
- Tried and left out: counting the load of soft pieces, and bots folding the intake in front of another robot. Neither made a difference that could be told from chance.
- Parts that slide stay rigid, because the existing test `an_extended_intake_meets_the_wall_before_the_chassis_does` requires that a sliding intake stops the robot at a wall. With one, 0 of 136 rigid and 2 of 340 soft matches had a robot past 56 degrees, from the same cause: a neighbour's intake under a robot on a soft ball. On seeds 1 to 68 that was 2 of 272 now and 0 of 272 both at 456c94a and in a trial where slides gave way too: too few to tell them apart.

**Also changed in this round**

- A hinged arm or climber is stowed at the end inside the frame and over the floor. When both ends are, or neither, the drawing decides and a note says so. The setup screen has no control for `stowed` yet; it is set in the setup file.
- A part that cannot be a moving part is measured and collides as drawn.
- A bot parked for an award that is judged in a Coast phase right after the running one stays parked.
- The intake reach of a bot is worked out once. `moving_extent` is within 4 cm for a link on three hinges (14 cm before), and a refusal says how much too large the figure may be.
- A part pushes at its own speed, not at 1 m/s, but at no more than 3 m/s (estimate). Commit e1b4b70 had no such cap: a panel then threw pieces at 5.7 m/s and `a_swinging_intake_does_not_throw_pieces` failed.

**Known, not fixed**

- A piece the robot does not take can be pressed through a wall. The base engine does it too: driving at two balls by the wall, 23 of 1388 random runs lost one without moving parts. With swing-down intakes an earlier build of the new rule lost more (46 of 2771) than with the rule switched off (17 of 2771), so the rule probably makes it more common. The final build was not measured.
- A robot takes a piece through a wall up to about 2 cm thick (10 cm without moving parts): pickup never looks for a wall.

**Tests:** in tests/moving_checks.rs `a_stopped_intake_gives_way_to_more_than_its_force`, `an_intake_that_is_out_holds_against_a_light_piece`, `a_robot_does_not_climb_over_its_own_intake` and `no_robot_ends_on_its_side_in_the_matches_where_one_did`. All but the second, which guards the other direction, were seen failing on the physics of 456c94a. tests/moving_stress.rs now plays arena, sorting and the crate yard, ten seeds each, with and without parts. A piece passed the speed limit 7 times with parts and 7 without; the bound is three times the square root of the sum, which chance passes about once in 700 times. It takes about 95 s of processor time, spread over up to four cores.

Checks: see the merge; on this branch the last full run was on 6892988, before the last change to `give_way`.

## December 29 (engine agent): moving parts after the independent check

Branch agent/engine-fix, from 5c2ab84. The check (work/agents/engine-check.md) found 17 faults in moving parts, four of them high. All 17 are changed and replayed in tests. Robots without the list play as before: seeds 1 to 3 of the six bundled seasons match the fb30692 ledgers, and CAD robots without the list match 5c2ab84 over ten seeds on arena, crate yard (soft pieces) and the strict Charged Up probe.

**Shared causes**

- **A part was placed, not driven.** Each tick it appeared at its next pose, and the contact solver threw out whatever was there: soft pieces at up to 31 m/s, its own robot onto its side. Now its way is tested in stretches of 1 cm and it stops at the last pose that does not press it more than 3 mm deeper into anything. What can move gets an impulse of at most the part's force over one tick, the robot the opposite one (src/physics.rs `move_parts`). The forces are estimates: 60 N for an intake, 150 N for an elevator or arm, the robot's weight for a climber.
- **The stowed end came from the drawing.** It now comes from the role: lowest top for an elevator, arm or climber, least reach past the frame for an intake. A joint's new optional `stowed` in the setup says it outright. The robot is measured with its moving parts stowed, and a moving part leaves the chassis solids (src/cad/moving.rs `plan` and `finish`, src/cad/derive.rs).
- **Limits were sampled.** `cad::moving_extent` is exact over a part's own travel and never short over the joints it rides on.
- **One bad joint failed the import.** Travel under the floor is shortened to the floor, travel beyond a turn or 3 m is cut, and what still cannot be right stays stowed with a note that names the joint.

**Second list of the check** (work/agents/engine-check-2.md)

- A bot that already earns what the end of the phase gives a robot no longer backs out to reach its own spot. Crate yard seeds 253 and 329 lost a parking award that way; both now park six.
- Under rules 2 a bot clears an outlet only if something its alliance can still score comes out there, and never the other alliance's feeders. Strict Charged Up probe with rules 2, seeds 1 to 12: 566 pieces put down before, 39 now, all 648 placements, 342.3 points a match against 337.8.
- **Correction to the entry below.** "Nobody idle" on that probe was true only because of that loop. Measured now, seeds 1 to 12, after tick 10200: 15 of 72 robot-matches do nothing and 10 only pick up and put down. The grids are full by then; there is nothing left to place.
- **Correction to the entry below.** The loss with a moving intake came mainly from its solid filling the mouth: the slab's front knocked the next piece away while the first was taken in. A real intake is open there, so the pieces a robot takes now pass into its intake. Ten seeds, made-up robots, total score without the list, before and after: arena 1045.0, 1017.4, 1020.2; crate yard 1019.0, 917.8, 962.8. What is left (2.4 and 5.5 percent) is the intake having to come out first.

**Tests:** tests/kit_season.rs and tests/stress.rs (one more each), tests/moving_checks.rs (11), four more in tests/robot_derive.rs, one more in web/cadMesh.test.ts, and tests/moving_stress.rs: random valid robots on the crate yard, ten seeds, half with soft pieces. (Corrected: this entry said three games, but arena and sorting were not in the file. They are now, see above.)

**Found by the stress test, not fixed, not from moving parts:** the engine itself sometimes sends a piece faster than any shot of the game. A piece pinched between two robots left at 12 to 15 m/s with rigid pieces, and the soft solver alone reached 17 m/s, both with empty lists. The counts given here for 30 games did not come from the test as committed; the entry above has them measured.

**Still open:** the soft solver does not know a part's own speed; a part only stops at a piece. The forces are estimates and no real robot was measured. No real CAD was imported. The 3D view and the builder text were built and type checked, not looked at.

**Checks (Linux, shared machine, load about 10 on 4 cores)**

- Passed: `cargo fmt --all -- --check`; clippy on the workspace with the reference feature; `npm run build`; `npx vitest run web` (756 tests in 53 files); `sh tests/cli.sh`; seeds 1 to 3 of the six bundled seasons identical to the fb30692 ledgers; CAD robots without the list identical to 5c2ab84 over ten seeds on arena and the strict Charged Up probe. Crate yard differs from 5c2ab84, as it must: it runs under rules 2, which the parking and outlet fixes change.
- `cargo test --workspace --release --features reference --no-fail-fast`, run once: 729 passed, 4 failed, 8 ignored. `source_match_and_boundaries` fails as before (3,884,174 triangles on Linux against the pinned 3,883,038). The other three, `imported_project_restart` (counted twice, it runs itself as a child) and `cancelled_conversion_does_not_publish_an_incomplete_cache`, failed because this worktree's fixtures were links and the code refuses links (`E_PATH expected directory`). With the fixtures copied, `--test reference` gives 18 passed and the one known failure. `imported_project_restart` passes on its own.
- Not run: the two GUI walkthroughs, tests/cube.py and tests/robot_step.py, anything on macOS.

## December 28, third pass (engine agent): parking, moving parts, soft heaps

Branch agent/engine. Matches without the new data or `engine_rules: 2` are unchanged: seeds 1 to 3 of the six bundled seasons give the same ledgers as the build at fb30692.

**1. Crate yard: the robot that no longer parked, and a starved match** (both under `engine_rules: 2`)

- Seed 6: the third blue bot came to rest behind two parked teammates and pushed against one to the end. The planning grid knows no robots. A bot that stands still short of its parking spot now backs out once and plans round the robots near it (src/sim.rs, Park).
- Found on the way, seed 26: a crate with no dock left lay on the red goal's return outlet. The goal held back every ball that went in, and both alliances stopped at about 170 points. A bot now takes a piece with nowhere to score off an outlet, and sets pieces down clear of outlets, stations and parking spots (src/sim/reliability.rs, src/sim/bot.rs).
- 40 seeds: parking awards 236 of 240 before and 240 after, mean score 491.6 to 500.1 before and 505.0 to 501.3 after, one starved match before and none after. Before commit 4cd0010 it was 479.7 to 488.7. Strict Charged Up probe with rules 2, seeds 1 to 10: 540 placements and 169.3 to 168.8 (533 and 166.5 to 162.4 before), nobody idle.
- Still true: a piece pushed onto a return outlet by a robot blocks that goal in any game without rules 2, and for any robot that may not take that piece.
- tests/kit_season.rs: two new tests.

**2. Moving parts collide where they are** (docs/PROTOTYPING_SPEC.md 3.4)

- `Robot.cad.moving`, optional, at most 8: joint kind, axis, origin, `stowed`, `extended`, role and convex solids. Each part is a further collider on the robot's body and is put where its joint stands every tick (src/physics.rs `move_parts`, src/sim/parts.rs).
- An intake goes out while the robot collects, an elevator or arm while it places or climbs, a climber while it climbs. Travel time: `pickup_ticks` for an intake, half the arm's placing or climbing time for the others, slower on a low battery.
- A part on its way out stops at floor, walls and blocks, and pushes pieces and robots. The intake collects where its front is, from half way out.
- The validator holds the list to `profile.size` when stowed and to the season's `robot_limits.extension` and `height` when out; without them to 2 m past the box and 4 m above the floor.
- The CAD import makes the list from joints with travel limits (src/cad/moving.rs). A joint without limits stays stowed and a note says so.
- Bots keep the intake in until a piece is near, and under a structure only the stowed robot fits under.
- The snapshot carries the joint positions and the 3D view draws the parts there (web/cadRobot.ts).
- Ten seeds with made-up robots, without and with the list: arena 520.2 to 524.8 and 500.7 to 532.9; crate yard 511.2 to 507.8 and 469.8 to 466.4. No robot idle in either. Strict Charged Up probe: 133.0 to 132.5 and 138.4 to 130.6, all six idle in the last third either way.
- tests/moving_parts.rs (range and slots, bots on the arena), tests/robot_derive.rs `an_imported_robot_gets_its_moving_parts`, a grid test in src/sim/navigation.rs.
- Limits: the parts have no mass, so the centre of mass does not move with an arm; a rigid mast driven into a rigid bar at full speed tips the robot over, at walking pace it stops and leans; zone rules still judge the robot by its box; the solids of a moving part fill its hollows; no real CAD was imported, only made-up robots; the 3D drawing was built and type checked, not looked at.

**3. Soft heaps** (src/physics/soften.rs)

- Profile of the worst steps, 72 balls, 24 soft, about 110 touching pairs: searching the pairs for points that could meet about 40 % of a step, contacts between pieces 22 %, the contact solver 15 %, contacts with rigid bodies 9 %, moving the pieces 6 %.
- The pairs are now searched on up to four threads. Same result to the bit on one thread or four (new test); crate yard and arena ledgers with soft pieces unchanged.
- Back to back, load 4 to 6 on 4 cores, two runs each: 72 balls worst step 23.6 and 23.5 ms before, 20.3 and 19.0 ms after, steps over 10 ms 74 and 65 before, 59 and 55 after; 96 balls 41.5 and 41.1 before, 31.6 and 35.2 after.
- **The aim of 10 ms at 72 balls is not reached.** What is left is spread over the search, the contacts and a solver that works one contact after the other. On a machine with free cores the search should gain more than it did here; that was not measured.

**Checks, on the final commit (Linux, shared machine)**

- Passed: `cargo fmt --all -- --check`; clippy on the workspace with the reference feature; `npm run build`; `npx vitest run web` (755 tests in 53 files); `sh tests/cli.sh`; seeds 1 to 3 of the six bundled seasons identical to the fb30692 binary.
- `cargo test --workspace --release --features reference --no-fail-fast`: 717 passed, 1 failed, 8 ignored. The failure is `source_match_and_boundaries` (3,884,174 triangles on Linux against the pinned 3,883,038), as before.
- Not run: the two GUI walkthroughs, tests/cube.py and tests/robot_step.py, anything on macOS.

**Owner decisions**

- A robot whose CAD has moving parts scores less with bots than the same robot as a box (crate yard 8 % less over ten seeds), because the intake must come out first and pieces are taken at its front. Keep, or let the import leave the list out until asked?
- Travel times are taken from `pickup_ticks` and half the arm's time. Should a moving part get its own time in the data?
- Should zone rules (parking, protected zones) judge a robot by its extended shape? They use the box today.
- Soft heaps: accept about 20 ms worst steps in a 72 ball heap, or allow an approximation behind an opt-in (fewer soft pieces at once, or a coarser search)?

## December 29 (range-ui): the driver range and advice on a game, in the app

Branch agent/range-ui, on top of agent/integration c93ccc7.

- **Driver range in Compare.** A fifth kind in the New experiment wizard: one or two robots, as designed and at each driver preset (`run_range_with`, the same job, progress, cancel and history as other experiments). The page shows the engine's figures, intervals and order; it computes none (web/RangeResult.tsx).
- **Range records are version 2** (src/experiment/range.rs): they carry their spec, status and checksum, and `experiment verify` reads them. Version 1 files are refused with "Run the range again". A cancelled range keeps the seeds finished at every level.
- **Advice on a game** in the Library and on the Rules page (`info.validation.advice`; `season_advice` for a game that is not open). After a comparison or a range with both alliances on the field, `advice::matches` reads the matches of robot A that were played anyway. It is kept in the list sidecar, not in the record, so an export or import loses it.
- As designed, the app's bots pace the match and the CLI's do not, so the app and `experiment range` can differ at that level.

## December 29 (workflow, second check): rules that fail safe

Branch agent/workflow. The second independent check (work/agents/workflow-check-2.md) found ways
round the inference in readiness and in revisions. Both are now short rules that say "not known"
instead of guessing. docs/BENCH_MODEL.md and docs/ROBOT_CAD_SOLIDWORKS.md describe them.

- **Tested.** `cut::checklist` decides it, not the bench maker. A joint is tested only when its own
  roller or belt is in the sketch, ran with the motor, count and ratio the setup states, was
  powered, and `Report.loads` shows a piece pressed into it. Gearing never makes another joint
  tested. Every other joint is named: bare shafts that go along (`along`), rollers with no motor
  (`idlers`, only when the CAD gears nothing with a motor to them; the bench then draws them free
  instead of guessing a drive), the drive with its steering (`drive`), roles the bench cannot test (`beyond`), and
  plainly untested. A roller without a joint, a pass that drove no joint, and a moved start or goal
  line are open items. The idle-from-path rule and the goal-line geometry rule are deleted.
- **Revisions.** `revise::pairing` undoes the one rigid motion of the whole robot, then pairs a
  copy only when it is where one was, or when one reading of the copies that moved is clearly the
  best (`Unsure.carried`, named under Check). With a copy added or deleted while others moved,
  nothing is paired and the joints and masses are listed with the parts they may belong to.
  Travel is shifted only when the joint's motion against its parent was measured (`went`);
  otherwise the number stays and the joint is named. The CAD's own travel follows the new CAD.
  A joint whose mate is on another copy in the new CAD is named, which is the only sign when a row
  moved by just its spacing. Shared-shift voting, nearest-first pairing and the pair limit are deleted.
- **Randomized tests.** `tests/revision_random.rs`: 2,800 revisions with known pairing on each of
  four seeds, 0 wrong without a word; the user is asked in 12 to 13% and told of a carried pairing
  in 26 to 27% more. `tests/ready_random.rs`: 48 random robots on each of three seeds, every joint
  sorted as a separate oracle says. `RANDOM_SEED=<number>` gives other cases.
- **Undo trials.** Each rule was switched off in a copy and a test failed, for 44 rules of
  revisions, 39 of readiness, 13 of the web page and 13 of the exporter. The one exception is the
  answer for a roller that is no longer in the sketch, which the CAD comparison blocks first.
- **Older tests changed with their rule.** The geared roller without a motor is untested, not ready
  (tests/cut_list.rs, tests/ready_random.rs). The hinge travel test sets its pivot by hand and lists
  the child first. The window walkthrough expects the elevator under "The bench cannot test", and
  the revision choice to stand after a refused import and to be used up by one that worked.
- **Exporter.** The settings journal is one file for each SolidWorks process, holds what the user
  had and what the exporter set, is applied only while each setting is still one of those two
  (also when an earlier restore was refused in part),
  never when damaged, and stays when a restore is refused. Read at the start of every run. A
  cancelled run that could not put the settings back ends with code 8, and the app says so.
- **App.** Sweeps on file survive a sweep of an edited design. The bring button refuses while
  Prototype holds any unsaved work. The revision choice is used up only by an import that worked.
  `bench_follow` with a named revision fails when a record on the way is missing.
  A sketch that is kept takes the start of the pieces and the goal line of the new CAD, and says so.

**Owner decisions taken, to confirm:** a deleted or added copy with the others nudged is asked
about, not followed (a STEP file gives no way to tell it from the other reading). A row that moved
is followed and named unless a shift at most half as large pairs all but one copy. A part that is
the only one of its name is itself even when its shape changed. A roller without a motor that
nothing in the CAD gears to one counts as an idler and does not hold the list back.

**Not verified:** the journal against a real SolidWorks (tests use the stand-in); whether the
SolidWorks exporter's instance names reach the part paths, which would make copies certain.

**Checks.** fmt, clippy, build, 791 web tests, 77 exporter tests, tests/cli.sh, cube.py, robot_step.py,
the schema and both window walkthroughs pass. `cargo test --workspace --features reference`: 790
passed, 8 ignored, 1 failed (`source_match_and_boundaries`, whose triangle count differs on Linux).


## December 29 (driving): brownouts, the bus, and bots that turned on the spot

Branch agent/driving, on top of agent/integration e99344d. A robot with `power` could stand still at full current for most of a match. Details, sources and tables: [docs/POWER.md](docs/POWER.md).

- **Battery sagged too much** (src/sim/battery.rs). The first fit, to one match, failed two others: its charge ran out and the voltage fell to -309 V. The model has a new form and never leaves 0 to 16 V. It is fitted to three match logs of one 2026 swerve robot and to the data sheet. On the match left out: bias -0.04, +0.11, -0.15 V, rms 0.34, 0.35, 0.40 V, time under 8 V 3.0, 2.5, 26.1 s against 3.8, 7.7, 17.9 s. A battery at rest comes back to the charge it has left, an empty one stays empty, and Used now stands for what a logged match took (5.4 of 18 Ah). No unseen log is left, so a new one is the next real test. Steering takes 35 A, a feeder motor 20 A, both from the same log.
- **Motors went off and on every tick** (src/sim/electrics.rs `switch`). They now stop 80 ms after the bus falls below 6.75 V and return 80 ms after it is above 7.5 V, the medians of 43 brownouts in the logs.
- **The bus equation can have several solutions** (`balance`). The solver could land on a low one or stop too early. It takes the highest, tested against a scan of every voltage.
- **Turning on the spot, not a flipping goal.** The guard against tipping held back a swerve robot's speed but not its turn, so it stood until it had turned (src/sim/wheels.rs `aim`). And a bot turned to face a waypoint one cell away, then back (src/sim/navigation.rs `steer`, `facing`). A bot now also takes a firing spot where it fits, and one without a `bot` block tries another spot when it is stuck. The bot changes apply to robots with `power` only.
- **Result**, 2026 field, seeds 1 to 8, a 61 kg swerve robot at 70 A, 40 A after a second, among typical ones: 37.1 s browned out before, 5.3 s now; 73.5 s slow at high current before, 18.6 s now. Arena: 40.7 and 1.5 s, 63.6 and 8.1 s. The real robot was out for 0.1 to 4.6 s in its matches.
- **After two independent checks:** the guard of a tank drive counts the sideways pull of a turn, a tank with `max_accel` gets going while it turns (0.56 m in 2 s before, 4.1 m now), bots pass a waypoint only as fast as the wall behind it allows, and braking no longer lifts the bus above the battery.
- **Robots without `power` play as before, under rules 2 as well.** Tried under rules 2: two tests that count on single seeds failed (tests/execution_range.rs, tests/kit_season.rs), so it was taken back. Over more seeds nothing got clearly worse: crate yard, 40 seeds, 992 points before and 1013 with it, all six robots parked in 36 and 37 matches; 2026 field, 8 seeds, 424 and 421 before, 449 and 458 with it.

**Open:** the simulated drive draws less than the logged one on average. Half of that is how bots drive. For the other half a loss that grows with speed was tried on the logs and does not fit, so none was added (docs/POWER.md). Bots taller than about 1 m with a high balance point still tip.

**Owner decision:** the 40 A guess for an unknown drive has little behind it. In matches it scores like the controller's own 70 A, 40 A after a second. Keep 40 A, or use the controller's default? And should the bot fixes also apply to robots without `power` under rules 2? The two tests would then need other seeds or more of them.


## December 28 (integration): a STEP file is the first way in

Owner decision. Build, From CAD opens with one button, **Choose a STEP file**, and says what a STEP file
leaves to the user. The SolidWorks exporter and the Onshape link follow as the ways that keep mates and
masses, then the Pack and Go zip. Nothing about the imports themselves changed. `web/CadGet.tsx`,
`docs/ROBOT_CAD_SOLIDWORKS.md`.

## December 28 (integration): two owner decisions

Branch agent/integration, on top of agent/engine c603abd.

- **The driver presets use `driver.rules: 2`** (data/driver-presets.json; owner decision). Arena, Experienced preset: 118 before, 191 after. A robot saved from a preset before this takes the new rules when it is opened in the builder and is not marked as edited (`current` in web/fidelity.ts). Saved matches and records keep the profile they hold; a comparison rerun with a preset gives new numbers.
- **"My code sets no limits"** under Build, Drive (web/Battery.tsx, `controllerLimits` in web/driving.ts): a drive whose code sets no current limit gets those its motor controller has by itself, 120 A stator, 70 A supply and 40 A after a second on a Kraken or Falcon, 80 A on a NEO. The guess for an unknown drive stays 40 A.


## December 28 (engine agent): a range instead of one number, advice for new games, engine rules 2

Branch agent/engine. Every change to match behaviour is behind a new optional field. Seeds 1 to 3 of the six bundled seasons give the same ledgers as the build at fb30692.

**1. As designed to as played** ([docs/EXECUTION_RANGE.md](docs/EXECUTION_RANGE.md))

- `frc-sim experiment range --definition GAME --slot N --seeds 10 --out FILE [--variant OTHER]` (src/experiment/range.rs) plays one design, or two, as designed and at each driver preset on the same seeds. It reports a range per design and whether the order of two designs holds at every level, holds where a level is clear, or **depends on execution**. Arena slot 0: 275 as designed, then 262, 191, 95. Bundled sorting season with a bot: 21, 14, 12, 9.
- The presets stay uncalibrated and every level says so. No preset for failing mechanisms was added: no source gives per-attempt rates for typical robots.
- **A figure from real events failed its own check.** The rule was committed first (cd1176d): median OPR over the 90th percentile at 30 listed events a year, 2023 to 2025 setting a band, 2026 held back. Result 0.54, 0.50, 0.47, then 0.30 for 2026, outside the band. So no typical-to-strong share is shown for a new game and nothing is scaled by one.
- **Driver rules 2** (`driver.rules`, src/sim/driver.rs, src/sim.rs). The presets stalled bots: the dodge push was unbounded and sent a bot past its shooting spot, and waiting for a closed goal counted as a stall that banned the goal. Arena with the Elite preset: 154 before, 262 with rules 2 (275 with no preset). Absent means the first rules, so saved robots replay.
- Nothing was fitted to the three real robots. Under rules 2 they come out further above their real figures at the Experienced preset: 4414 378 (real 423), 3506 197 (108), 900 177 (43); before 375, 164, 138. The check's page is unchanged.

**2. A comparison says when its arms have different drivers** (src/experiment.rs `driver_differences`). First line of the record's limitations. Older records still verify.

**3. Kit**

- `validate-season --definition` and the `seeds` summary print `advice` (src/advice.rs): mistakes a valid season can still hold, each with what to add. On draft18 it names the centre line foul missing from `bot_avoid` and that it has only a negated box; on draft19 it does not. Codes are listed in kit/MECHANICS.md, "Advice".
- tests/fixtures/kit/crate-yard.json: a synthetic two-piece game written from the kit text alone. It validated at once and then did not play. Four holes, each now named by advice or an error and replayed in tests/kit_season.rs: `allowed_pieces` left out means the primary piece only (A_PIECE); dock bays deeper than the arm (A_REACH); `E_PROFILE` did not say which of three checks failed (it does now); bots filled up with crates that had no bay left and stood idle from 20 s on (engine rules 2). Final draft: 476 to 473 over six seeds, three wins each, nobody idle, no fouls.
- **`engine_rules: 2`** for new games (src/model.rs): bots leave pieces that have nowhere open to score and put down one they are stuck with, and the floor is 2 m deep. Absent keeps the first rules.
- Season, robot, phase, station, target, source and rule fields now have descriptions in the schema. Evidence, registration, calibration and CAD records still have gaps.
- kit/AGENT_PROMPT.md, kit/MECHANICS.md and the schema changed: save the kit again.

**4. The two failing reference tests**

- `protected_off_ground_robot_receives_one_top_level_credit`: since 621ac99 (December 19) every bot paces and leaves for the climb only when the time left requires it, so the opponent's contact in the first second met a robot on the floor. The test now gives its climber `pacing: false`; its assertions are unchanged and it passes.
- `source_match_and_boundaries`: still fails here. The mesher gives 3,884,174 triangles on Linux x86_64 and 3,883,038 on the Mac that pinned it (evidence/cold.log), from the same STEP hash and converter. With the Linux count put in by hand the rest of the test passes. The pin was not changed.

**5. Floor.** Not reproduced in matches: 0 pieces under the floor inside the field in 44 matches on five games. The 28 "Out" events in 155 matches on the 2026 field were all balls that left over the wall. A piece pressed 0.12 m into the 0.2 m slab does drop out underneath (src/physics.rs test); the 2 m floor of engine rules 2 pushes it back. A deeper floor by default moves the arena ledgers, so it is behind the switch. The crowded stress search (10 of 3,600) was not rerun.

**8. Shooting on the move.** A turret leads with the exact chassis velocity: the 4414 build hits 98 % while driving, a tank drive on the arena 81 % against 98 % standing, with 2.3 times the shots. New optional `reliability.aim_latency_ticks` leads with an older velocity: at 20 ticks the arena turret hits 27 %, the 4414 build 93 %. No typical value is known. Advice A_LEAD asks for one.

**Second pass (items 5, 6, 7, 9), all behind `engine_rules: 2`**

- **9, sideways block: fixed.** The drive held a robot's speed against the field, so one standing on a sliding plate braked itself off it. A plate sent 2 m in 4 s left the robot 2 m behind; now it ends within 0.1 m, with the legacy drive and with a `power` block (src/physics.rs `ground_velocity`, tests/mechanics.rs).
- **9, strict Charged Up probe idle: cause found and fixed.** Each bot holds one piece, and several held a cube after the last cube node was taken. A bot with an arm now sets such a piece down beside itself (`Put down`) and its intake leaves that type alone. Seeds 1 to 10: 457 placements and 145.0 to 141.7 before, 533 and 166.5 to 162.4 after. The robots are still listed idle in the last third because the grids are full by then. tests/stress.rs.
- **7, `max_squash` in matches: done.** With soft pieces, a piece squashed past its `max_squash` is written to the ledger as `Crushed ID`, once per squeeze. Checked on the arena; on the sorting season the test only shows the setting is accepted, because nothing is squeezed there.
- **7, speed: measured, not reproduced.** No real robot CAD is on this machine. With made-up CAD on all six robots of the 2026 field, rigid pieces, seed 1, each match twice (load average about 1): boxes 0.59 ms a step (worst 2.3), 8 solids of 8 points 0.63, 48 solids of 8 points 0.68, 48 solids of 32 points 0.67 (worst 2.4). So the number of solids and corners costs about 14 %, not 1.5 to 6 times. The slow cases reported for real robots must come from what those shapes do to pieces (pieces resting among many overlapping solids), which needs the real files to measure.
- **7, parts outside the footprint, extended intakes and arms, bots planning with the outer box: not done.** A match has no joint positions: `Robot.cad.solids` is the stowed shape and must lie inside `profile.size`, and the arm is a reach and a height. Colliding where an extended part really is needs joint state in the match plus moving solids from the import (src/cad, the workflow agent's).
- **6, soft heaps: not done.** Only the existing benchmark was run once, under a load average of 7 on 4 cores: 72 balls worst step 23.0 ms and 64 steps over 10 ms; 96 balls worst 40.3 ms and 69 over. No profile, no change.
- **5, floor: rerun, nothing found.** The search that counted 10 of 3,600 is not in the repository, so it could not be repeated. A substitute, the arena with 400 pieces and six bots, rigid pieces: 100 matches with and 100 without engine rules 2, no piece under the floor inside the field in either. The 2 m floor is still shown only by the unit test.

**Checks, on the final commit (Linux, shared machine)**

- Passed: `cargo fmt --all -- --check`; clippy on the workspace with the reference feature; `npm run build`; `npx vitest run web` (754 tests in 53 files); `sh tests/cli.sh`; seeds 1 to 3 of the six bundled seasons identical to the fb30692 binary.
- `cargo test --workspace --release --features reference --no-fail-fast`: 704 passed, 1 failed, 8 ignored. The failure is `source_match_and_boundaries` (the triangle count above).

**Not done**

- Item 6 (soft heap speed): stopped before profiling.
- Item 7: collisions of extended parts and bot planning with the real shape (see above); speed with real CAD not measured.
- No app control was built. The range, the advice list and the new settings are reachable from the CLI and from JSON only.
- Not verified: macOS, the desktop app, the copied prompt with a real coding agent.

**Owner decisions**

- Make engine rules 2 the default? Arena seeds 1 to 3 change in the last digits of the arithmetic (total score within 5 %); games where a piece type runs out of stations change a lot.
- tests/reference.rs pins a triangle count that only the Mac's mesher gives. Keep it Mac only, or accept both counts?
- Should the app show advice next to the validation result, and the range in Compare?
## December 29 (workflow, after the independent check): what counts as tested

Independent checkers went over 8de8930: 34 of 43 review findings held, 9 were partly fixed, and they found new defects, two of them high. All are fixed here; none was disputed. This replaces what the section below says about readiness, pairing and catalog comments.

- **Tested means driven (owner's decision).** A joint counts only when a current passing test drove it: its roller or belt was a moving element of the sketch with the motor and ratio the setup gives the joint, directly or through the CAD's gearing. `from_cad::made` reports those joints. A part that was merely chosen, held still, drawn as a plate, out of the piece's way or run with a guessed motor leaves its joint untested, and the list says which were chosen and not driven. A roller the CAD gears to another while its own joint names another motor or ratio is not counted, and the bench says it does not use them. A motor shaft geared to a driven roller counts with it.
- **More that keeps a list honest.** The stamp holds the joints of the chosen parts, so a change in step 2 that the drawing does not show makes the test out of date. A goal line moved in front of a driven roller is open. A mechanism saved before its surroundings were recorded is open. A sweep that fed everywhere is a note, not a margin, and a narrower sweep does not replace one that found an edge. A list with nothing tested is headed NOT READY TO CUT.
- **Other robots do not hold a robot back.** Mechanisms of other robots and of later revisions are passed over, as before the review. Only mechanisms of earlier revisions are listed, with a button that brings them to the revision the list is of, whichever other revisions exist.
- **Pairing parts between revisions is one rule.** Parts are put in families (place in the tree without copy numbers, then part number, then name). In a family: a copy in place is itself; copies that moved by the same amount moved together, the most common shift first and the smallest of equals; the rest pair nearest first, and the family is then named under Check, because that is a guess. Deleted, inserted, nudged and far-moved copies go through the same three steps. 12,002 parts pair in about 25 ms here; the pass it replaces took 10 s.
- **Kept travel is measured from the parts**, against what the joint rides on, not from where the axis is put. A hand-made pivot stays when its arm swung about it. A hub on the pivot does not stop the travel from following. A flipped axis keeps its direction only for travel the user set; a joint nobody set is what a fresh setup gives.
- **Catalog.** A line that starts with # is a comment again, always. One that looks like a row is named when the file is loaded. A part the user put back after a row left it out stays in (`PartSetup.team_in`). Applying fills a joint without a motor with the team motor the CAD gears it to, and names a joint whose motor differs.
- **App.** The sweep boxes keep four decimals. Back at the saved sketch, the file's own test is remembered. "This is a new revision of X" is for one import. `robot follow` says to go revision by revision.
- **Exporter.** Nested moving joints count for the unmated-part note. Notes in the robot file keep part names. An `--out` that is a folder or has no folder is refused first. A selection that will not clear is said. STEP settings are written down before they are changed and put back by the next run when a run was ended from outside. Parts without a part number are no longer a note on every export.

**Proof:** `tests/cut_list.rs` (18), `tests/revision.rs` (17), `tests/team_catalog.rs` (11), desktop `a_mechanism_goes_through_revisions_to_the_cut_list`, 68 exporter tests, 787 web tests, and the window walkthrough with a tenth step for the revision choice. Lists are asserted ready again where every joint was driven: after the retest on revision B in `tests/cut_list.rs`, and in the desktop test.

**Not verified:** as below, and: Ctrl+C and the settings journal on Windows (the journal is tested against the stand-in); the "Bring it to this revision" button with an unsaved sketch open in Prototype (the refusal text is not tested).

**Owner decisions**

- A motor shaft that the CAD gears to a driven roller counts as tested with that roller. A joint without a motor in the setup never counts, because the bench then guesses one.
- A copy of a repeated part that is alone in not fitting any shared shift is taken to be the nearest one left, however far, and named under Check. The alternative is to call it gone and new and lose what was set on it.
- A sweep in which nothing failed no longer shows as a margin. It blocks nothing.

## December 28 (workflow, after review): results that have to be proven

Independent reviewers found 41 defects in the workflow work below (some twice, in two areas). All were confirmed and fixed at the cause. None was disputed. What follows replaces the parts of the section below that say otherwise.

**The cut list**

- A test or sweep is kept with a stamp of what it ran on: the whole sketch, the CAD revision, what that revision and its setup draw for the chosen parts, the parts beside the mechanism, the piece, the tries (`cut::Stamp`). The list counts a result only while all of that is unchanged; otherwise it is out of date and open. The engine writes the stamp when the test runs; the page only carries it.
- A test never moves to another revision. A mechanism brought to a new revision keeps its sketch when the CAD draws it, and has to be tested again. A mechanism from any earlier revision stays on the new revision's list, open, until brought over or deleted. Bringing over goes through every revision on file and takes the newest of several.
- Every moving joint of the setup without a current passing test is named. The headline is "Only part of the robot was tested" with what was and was not, and never "ready" for a part. `ready` is true only when every moving joint is covered, which the bench cannot do for an elevator, an arm or a climber. Every list says a pass is a simulation result with a range, not a guarantee.
- Every field of a sketch is compared (gearing between rollers, belts, plate thickness, grip, pivots, a motor on its arm). Directions are named by the side of the robot, following the view. A pivot added on the bench is a note, not a CAD change.
- A sweep is green only with 10 tries or more, the sketch among the values, a range of more than one value, and room to a value that failed that the tries can tell from the best.
- The piece is named, and a piece that is not the open game's as the game defines it does not count.
- `bench run --record` and `bench sweep --record` need `--cad`, and keep the sweeps on file.

**Revisions and the team catalog**

- Parts that did not change are paired first, by place and shape. A numbered copy is only itself near where it was. An axis that flips sign does not reverse a joint. Travel the user set is shifted when the arm is drawn elsewhere, and listed. Team catalog motors and ratios follow the new CAD. New parts go where the mates put them, and a joint the new CAD has between old parts, a motor it no longer shows, a part newly left out and a mass that no longer fits its shape are listed under Check.
- The catalog reads tab, comma and semicolon files without shifting cells, takes `#10 spacer` as a row, refuses cells it would not use, and always keeps a motor row the built-in motor. Applying is repeatable, and a row that goes takes back what it set, a left-out mark included (`PartSetup.team_out`).

**The app**

- A test or sweep run after saving is an unsaved change. What is brought to a new revision is unsaved from the start. A refusal shows with no sketch open. Number boxes keep typed decimals. Edits made while a setup is carried over or a catalog applied are not taken, and nothing older is saved over what was just read. "This is a new revision of X" goes with a dropped file and is carried out or refused with the reason, never skipped.

**The exporter**

- Its notes are written into the robot file, come onto the robot and are shown open in step 2. The app keeps the log after every run. A cancel is asked for through a file, so the exporter ends by itself and puts STEP settings, selection and lightweight parts back. The selection is cleared for the save and made again. The STEP header in the robot file loses author, organization, authorization and the folder of its name. Unmated parts in a rigid subassembly that moves are named. The one-button route takes the team's part-number property names.

**Proof**

- `tests/cut_list.rs` (10), `tests/revision.rs` (12), `tests/team_catalog.rs` (9), `tests/bench_sweep.rs` (8), `tests/workflow.rs` (2, `--features reference`), desktop `cad_tests` (4 new or extended), 67 exporter tests (7 new), 782 web tests.
- The new tests use the changed interfaces, so they cannot be built against f79011e to watch them fail there. Each asserts the opposite of what the reviewers reproduced on f79011e.
- `python3 tests/cad_walkthrough.py SHOTS --only workflow`: 22 screens. The cut list ends at "Only part of the robot was tested", with the intake named as tested and the shooter, feeder, elevator and drive motors as not.

**Not verified**

- Everything the exporter does inside a real SolidWorks, as before. New calls: IModelDoc2.ClearSelection2 and SelectionManager, ISelectionMgr.GetSelectedObjectCount2 and GetSelectedObject6, IModelDocExtension.MultiSelect2. Names from memory of the public API help; each is guarded and logged when refused. Whether a silent STEP save honours a selection, and what SolidWorks writes into the STEP header, could not be checked here.
- The cancel path on Windows. The wait-then-end logic is tested with a stand-in process on Linux.
- The held-back edit during a carry-over (review finding on CadWorkspace) has no test: the project has no DOM test environment, and the fix is a guard in an effect-driven component.

**Owner decisions**

- A moving joint counts as tested when a current passing test includes any part of its group. Drive wheels are not listed; drive motors and everything else are. So a whole robot is never "ready" today. If that is too strict, the rule is one filter in `cut::checklist`.
- A copy of a repeated part that moved more than 10 cm between revisions counts as gone and new, and its joint is reported lost. Looser pairs the wrong copies after a deletion.
- A sweep whose best and worst value the tries cannot tell apart shows no margin. With 10 tries that needs a value that plainly fails.
- Saved mechanisms from before this change have no stamp, so their tests are out of date until run again.

## December 28 (workflow): from SolidWorks to the cut

The path a team that draws in SolidWorks takes: finish the CAD with its own parts, import with every part mapped, find stalls and dial in compression, cut the proven revision once, practice on the robot before it is built. Record: [docs/PROTOTYPING_SPEC.md](docs/PROTOTYPING_SPEC.md) section 9. No season field was added, and matches are untouched.

**What stopped the path, and what closes it**

- **Every CAD edit cost the whole setup.** A later revision now takes the setup of the earlier import: directions, joints, motors, ratios, masses, catalog choices, parts left out (src/cad/revise.rs). The app offers it when a new import shares half its parts with a robot that is set up, and shows what was kept, changed, new and lost. A value the user never touched follows the new CAD; one they set stays. Saved mechanisms follow too.
- **A team's own part numbers meant nothing.** A team catalog in CSV or JSON maps them to a built-in part or to their own mass, material, ratio, wheel size and hardness (src/cad/team.rs, docs/PARTS_CATALOG.md). Loaded once in the app, used for every import. On the made-up team robot 20.7 kg of guessed mass becomes 0. The exporter reads the part number from a property the team names.
- **The bench could compare two designs but not find a range.** A sweep tries one setting at several values and says where it feeds, where it stalls, jams or loses pieces, how much room the sketch has, and when the differences are only luck (src/bench/sweep.rs, docs/BENCH_MODEL.md 7a).
- **Nothing led from the bench to the cut.** A fourth step under From CAD lists what was tested on this revision, what passed, which dimensions to change in CAD with numbers, what is still a guess (battery and motor figures included) and whether the CAD changed since the test (src/bench/cut.rs).
- **The bench only knew pieces of past games.** It now offers the open game's own pieces first.
- **The exporter was a separate download nobody mentioned.** The app carries it when the bundle is built with the .NET SDK, starts it on Windows, and on a Mac says what to do and saves it for the PC. It writes a log without folder or user names.
- **Bench model:** separate wheels on a shaft, and a motor that rides on its arm. Measured effects in docs/BENCH_MODEL.md 7.
- **Smaller:** joints are named after what moves when SolidWorks only numbered the mates; a material can be picked for a part; the guessed parts can be saved as a list to fill in.

**Proof**

- `tests/workflow.rs` (needs `--features reference`): a made-up team robot in two revisions goes through the real exporter against the stand-in for SolidWorks, is imported with a made-up team catalog, has its intake swept with the arena's ball (16 of 20 as drawn, 20 of 20 with the front roller 20 mm lower), gets revision B with the setup kept (55 parts unchanged, 1 moved, 1 new), passes the list for the cut, stalls on the stack game's ring and says so, keeps a current limit set in `power` across the revision, and drives in arena and stack. A second test takes the same path with the CLI.
- `python3 tests/cad_walkthrough.py SHOTS --only workflow` drives the same path through the real window under Xvfb, 17 screens. Without `--only` it runs the older walkthrough first.
- 60 exporter tests, 13 new.

**Not verified**

- The exporter inside SolidWorks. Still never run. The API calls it adds (ICustomPropertyManager.Get6, Get5, Get4; IConfiguration.UseAlternateNameInBOM and AlternateName; IModelDoc2.IsOpenedViewOnly and GetConfigurationByName; IModelDocExtension.ToolboxPartType) are named as the public help names them. Get6 and the two IConfiguration members were found there by search on December 28; the help pages themselves would not load here, and the other three names are from memory. Each is called so that a missing one is passed over and written to the log.
- "Read the open assembly" on Windows, and the exporter inside a packaged Mac or Windows app. tools/bundle.sh and bundle.ps1 were changed and not run.
- The bench against a real mechanism, as before. A sweep's edges are the bench's, not the robot's.

**Owner decisions**

- A drawing counts as the tested sketch when every roller, belt, plate and pivot is within 1 mm (`cut::CLOSE`). Tighter makes hand-typed inch dimensions fail; looser hides a real change.
- `Motor.on_arm` is off unless the sketch says so, so saved sketches keep their results. Most intake motors do ride on the arm. A bench made from CAD never sets it, because it makes no pivots.
- With 10 tries the sign test cannot tell 20 of 20 from 16 of 20. The sweep says so and still shows the range. Twenty tries by default would settle more and take twice as long.

**Open**

- A team catalog row cannot make a whole subassembly one product.
- A sketch that was changed and then followed to a revision that changed differently loses pivots the user added. It says so.
- A belt from a motor on the frame to a roller on an arm pulls on the arm. Not modelled.

## December 28 (driving): battery, motors and a driver's view

Model, sources, checks and limits: [docs/POWER.md](docs/POWER.md). An optional `power` block on a robot. Robots without it, all bundled seasons and all pinned ledgers are byte-identical to fb30692.

- **Engine** (src/power.rs, src/sim/battery.rs, wheels.rs, electrics.rs): voltage sag and recovery, motor curves, current limits, tyre grip shared between driving and turning, weight transfer, tipping, coast and brake, brownout at 6.75 V. The shooter, intake, feeder, arm and climber pull on the same battery and slow down with it.
- **App**: Battery and motors in Setup (fresh, used, tired) and under Build, Drive, with every guessed value named. Driver view with four cameras and a strip built from the season and the robot (src/sim/view.rs). A run summary with cycles, lowest voltage, brownouts and energy. Slow mode, fine control near the middle and easing in under Controls.
- **CAD import** proposes the drive's motors, gearing and wheels. Such a robot drives on its battery everywhere, matches and comparisons included. Compare says so when only one side has the block.
- **Input**: from a key press to the first frame that shows movement, 105 and 100 ms before, 64 and 57 ms after (two runs of 20 presses, software rendering on a shared Linux machine).
- **CLI**: `smoke --runs FILE` writes cycles, voltage, current and speed. `validate-season` lists `missing_names`, the goals and periods without a name for people.
- **New season field**: a phase may have a `label`. kit/MECHANICS.md and kit/AGENT_PROMPT.md ask for it, and the validator checks it.

**Checked:** tests/walkthrough.py and tests/cad_walkthrough.py pass on Linux. The 3D camera menu has 20 entries now, so walkthrough.js counts 20 and visits the view from above. Two tests in tests/reference.rs (`source_match_and_boundaries`, `protected_off_ground_robot_receives_one_top_level_credit`) fail as they did at fb30692.

**Open:** the gamepad was tested with a simulated pad only, and nothing was run on a Mac. Motor heat and breakers are not modelled. The 40 A drive limit for a drive whose own is not known is a guess.

## December 28 (night): a STEP file is the first way in

Build, From CAD now starts with one button, **Choose a STEP file**. The SolidWorks exporter, the Onshape link and the Pack and Go zip follow under Other ways in, each with what it keeps. A dropped SolidWorks file is answered with how to save a STEP file. The owner asked for this order.

**Checked:** type check, web build, 759 web tests, and the page itself in a browser on its own: the STEP and SolidWorks buttons start the right import and the Onshape form opens. Not looked at inside the desktop app. No Rust changed.

## December 28 (later): main merged in

Main at 4294707 (first steps, usage counts, pre-launch fixes) is merged into the robot CAD branch. Decided by hand:

- `src/package.rs`: the converter still starts through `cad.py`. Main's fixes, ending the packaged converter's child process and opening no console window on Windows, moved into `run_converter`, so robot imports get them too. Neither was run on Windows.
- `web/main.tsx`: a robot saved from Build goes through main's check for unsaved edits.
- `tests/reference.rs`: both sides had added the same four fields; main's version is kept.

**Checked on Linux:** web build, 759 web tests, clippy with `reference`, `tests/cli.sh`, `tests/cube.py`, `tests/robot_step.py`, schema identical. Rust with `reference,reefscape`: 673 passed, 12 failed, 8 ignored. Ten failures are all of tests/reefscape.rs, whose fixture `work/reef/study1` is not on this machine. The other two are the known ones in tests/reference.rs that v1.1.0 fails too.

## December 28 (later): first check against real robots

[docs/REAL_ROBOT_CHECK.md](docs/REAL_ROBOT_CHECK.md): 4414, 3506 and 900 built from public specs, with the pass rules committed before the first run (30a505e). 24 seeds each on draft18.

- **Order right, sizes wrong.** Fuel per match simulated and real: 4414 369 and 423, 3506 165 and 108, 900 140 and 43. The simulator credits a design with working as intended, so weaker seasons come out far too high.
- **The driver preset matters as much as the design** for robots without a turret, and different presets can reverse a comparison.
- **Fixed:** `frc-sim seeds` added the points of a robot's fouls to its own. Matches are unchanged; tests/cli.sh covers it.
- **Fixed:** bots of these faster robots crossed the centre line in autonomous (G403, 15 points to the opponent) in 17 to 22 of 24 matches. `kit/rebuilt.py --draft19` adds `bot_avoid` for that rule, and samples/rebuilt is now draft19. None crossed in 24 matches each from blue and 8 from red. The engine and the older drafts are unchanged.

**Next:** a trial kickoff with teammates on a game they have not loaded.

## December 28: robot CAD, a mechanism bench and squishy pieces

Contract and implementation record: [docs/PROTOTYPING_SPEC.md](docs/PROTOTYPING_SPEC.md). Scope change approved by the owner on December 27: PRD.md, PRODUCT.md, AGENTS.md. All new season and robot fields are optional, and matches without them are byte-identical to before.

**Built**

- **Robot CAD import** (src/cad/, tools/robot.py, tools/cad.py, tools/solidworks): STEP, an Onshape link, the SolidWorks exporter's file, or a SolidWorks Pack and Go zip converted in the user's own Onshape account. tools/convert.py is unchanged, so installed field packages keep their identity.
- **Parts catalog** (data/parts.json, docs/PARTS_CATALOG.md): recognizes FRC parts by name, size and volume, with a source for every vendor number.
- **CAD robots in matches** (src/cad/derive.rs, `Robot.cad`): one compound collider with the drawn mesh. A robot too big for its start moves up to 0.5 m and says so, or ends in `E_PLACE`.
- **Mechanism bench** (src/soft.rs, src/bench/, the Prototype page): 2D sketching, deforming pieces and treads, motors that stall, repeated tries, A against B, results sent to a robot.
- **Squishy pieces in matches** (src/physics/soften.rs, `season.soft_pieces`, off by default).

**Findings from trying it on real things**

- Six public FRC CAD files (five full robots, one swerve chassis, 105 to 317 MB) import and play. At first two lay on their side and weights reached 151 kg, from solid-drawn bumpers, products counted twice and false catalog matches. Fixed. Most weights in those files are still guesses, because they carry no materials.
- A hostile STEP file could make the converter open any path. It now reads only the file it is given.
- Cancelling an import left converter processes and about 300 MB behind. Fixed, shown on Linux only.
- Bots chased pieces lying in a CAD robot's open top. Fixed for robots with CAD only (src/sim/bot.rs).
- Opening a second robot in From CAD often showed bare floor instead of the model, because the new drawing was never told where to look (web/CadView.tsx). Fixed; the walkthrough now looks at the picture. It failed 5 of 8 runs before the fix and none of 8 after.
- A buried corner on the bench could throw a piece with energy from nowhere. Fixed.
- `E_OVERLAP` stopped every full-size robot on draft14, and Compare failed with `E_CAD` when only one build had CAD. Fixed.

**Speed** (engine only, one core of a shared 2.1 GHz Linux cloud machine; no Mac has been timed)

| draft14, soft pieces on | Mean step | Worst step | Steps over 10 ms |
|---|---|---|---|
| Six box robots, 3 seeds | 1.2 ms | 8.6 ms | 0 of 49,800 |
| Six real CAD robots, 5 designs, 1 seed each | 1.8 ms | 14.4 ms | 133 of 83,000, at most 63 ms behind |

A robot ramming 72 to 96 balls stacked against a wall is slower than real time for a moment: worst step 29 to 48 ms, 62 to 101 ms behind.

**Checks on the merged code (Linux)**

- Passed: fmt; clippy on the workspace with the reference feature; schema equality; seeds 1-12 and 42 of the six bundled seasons identical to v1.1.0; `npm run build`; 738 frontend tests.
- `cargo test --workspace --release --features reference --no-fail-fast`: 662 passed, 2 failed, 8 ignored.
- Passed: tests/cube.py, tests/robot_step.py, tests/cli.sh and tests/cad_walkthrough.py, which drives the real window under Xvfb.
- The 2 failures are in tests/reference.rs (`source_match_and_boundaries`, `protected_off_ground_robot_receives_one_top_level_credit`). v1.1.0 fails both with the same values on this machine. Cause not found.
- Rust 1.101 (December 22) added a lint that main already failed in src/sim.rs; fixed here, clippy clean on 1.100.1 and 1.101.0.
- Not run: tests/reefscape.rs, whose input work/reef/study1 is not here.

**Not verified**

- The Onshape import against a live account, and the exporter inside SolidWorks. Neither has ever been run for real.
- macOS and Windows by hand: keychain, file pickers, packaged import, cancelling, 3D drawing speed.
- The bench against a real mechanism, wheel or measured game piece. Compare designs with it; do not quote its times.

**Owner decisions**

- A limit of 12 soft pieces instead of 24 cuts the wall pile-up lag to 5 to 17 ms but leaves more squeezed balls rigid. Left at 24.
- `results.json` and projects contain a CAD robot's name, simplified collision solids and joint names, with no mesh and no keys. No document forbids it. Say so if it should be left out.
- With squishy pieces off, a flying piece sometimes falls through the floor in crowded stress runs (10 of 3,600). This is older than this work, and a fix would move the pinned ledgers.

**Next:** import one real robot through Onshape and one through the SolidWorks exporter, then measure one wheel and one game piece for the bench.
## December 27: first steps, a saved question and local usage counts

- **Home opens with four steps** (web/start.ts, web/StartPanel.tsx): score once, save a build, finish a comparison, pick the next question. Any order, can be hidden. Any verdict finishes step three; the lesson, cancelled runs and imported files do not count.
- **The next question is kept with its whole setup.** The app opens the default setup at launch, so **Set it up** applies the saved project (robots and game) before opening the Compare wizard. It asks first when the current setup has unsaved changes. A value typed in other units is asked for again.
- **Usage counts stay on the laptop.** The PRD rules out telemetry, so nothing is sent: Home → Usage shows days and counts, and a person copies a summary or a spreadsheet row to share them. No names, questions or results are included.
- All of it is one localStorage record, `fieldlab-start-v1`. No season change.
- **A result is matched by its run.** `experiment_start` now returns `run`, an id unique across launches, and the saved record's list row carries it (sidecar only; the record file is unchanged). An older or imported comparison with the same question no longer counts. Older rows have no `run` and still list and open.
- Checked in the real app on Linux with tests/getting_started.py (two launches with the same HOME; the saved day is moved back one day by the script). Not checked: macOS, clipboard in the desktop window, or whether new teams do come back.

## December 27: pre-launch audit of v1.1.0

App, engine, experiments, REBUILT data and the shipped downloads were audited before a wide release. Do not promote the v1.1.0 downloads: the fixes below are only in this branch and need a new version.

- **The REBUILT sample could not be imported by following the app.** The Onshape button gives a file with a new timestamp, and the sample is bound to FIRST's own file, so every export was refused after a minute of conversion. The button now opens FIRST's file, and another STEP is refused before converting. Browsers show that file as text (FIRST serves it as text/plain), so the button says to save the page and a .txt name is accepted.
- **Registration no longer compares `geometry_sha256`** (src/registration.rs). The same STEP converts to other mesh bytes on each platform, so the sample, made on arm64 macOS, was refused on x86-64 Linux with all 32 tags within 0.27 mm. Windows should behave the same but was not run. The STEP hash, landmark names, residuals and the package's own mesh hash still bind it.
- **App:** page changes no longer blank the window on Chromium 150+ (WebView2); Reset, Apply and Save ask before dropping unapplied edits (an import lists the new game first, so keeping the edits never hides it: web/imported.ts); negative numbers can be typed; updates ask before restarting and report failures; cancelling an import ends the converter; no console window on Windows; an error screen instead of an empty window; 2D when WebGL is missing.
- **macOS bundle:** signed ad hoc, with an icon. The `mac package` CI job builds it and checks the signature. Not notarized: that needs an Apple Developer ID.
- **Engine:** return, feed and dislodge spots on the floor work; a station that closed mid-placement takes nothing; no panic on fields barely wider than a robot; time running out on a ladder scores the rung held (src/sim/climb.rs `hang`). Tests: tests/release_audit.rs.
- **Calibration:** model validation no longer measures nothing on games with a start line or buttons.
- **Ledgers, v1.1.0 against this branch:** 148 matches (arena seeds 1-40, 1-12 of the other bundled seasons and four stress fixtures). One differs: Rapid React probe seed 12, where blue now keeps its 10-point climb.
- **Measured against closed form or an independent recount:** trajectories, top speed, acceleration, stopping distance, scores, phase times, piece counts and repeat determinism all agree. The REBUILT sample's timings, points and thresholds match the manual.

Owner decisions, each reproduced and not changed because it moves ledgers or season data:
1. An unfinished climb or placement is cut at a phase boundary even when the next phase allows it (src/sim.rs, the `hang` call and task filter). About 1.5 restarted placements per arena match.
2. Bots count piles with `floor()` cells (src/sim/bot.rs), so mirrored robots choose differently: the odd-mechanics probe favours red by 18.1 ± 3.4 over 240 seeds.
3. REBUILT bots that fill up close to the hub wait about 20 s of an inactive shift; only one bot per alliance climbs; one climb in 50 wedged on the tower post; fuel knocked out of the field is not returned. The coverage text mentions none of these.
4. A sandbox climber cannot come down without Reset. A shooter outlet past the chassis edge fires through a wall it touches. One rule event above 10,000 points fails every experiment trial (`MAX_DELTA`).

Tests that still fail, before and after this work: `source_match_and_boundaries` in tests/reference.rs pins a triangle count that differs on Linux, and `protected_off_ground_robot_receives_one_top_level_credit` expects a collision the bot's route no longer has (the G420 rule itself works when the climber is pushed). tests/reference.rs did not compile before. tests/reefscape.rs needs work/reef, which is only on the owner's Mac.

Checks (Linux): fmt, clippy 1.101 with all features, 613 web tests, npm run build, tests/cli.sh, tests/registration.py and tests/cube.py pass; every Rust test passes except the two above and the REEFSCAPE ones. The Mac bundle signature and icon were verified on a macOS runner, and the Windows build has no console subsystem.

Not run: opening the downloaded app through Gatekeeper, the Windows installer and window, a full update, the macOS arena pins. kit/MECHANICS.md changed: refreeze the kit.

## December 22: the copied agent prompt works on its own

- The prompt from Add a game → Make a new game with a coding agent (web/agentPrompt.ts) told the agent to ask for missing team updates and a missing tag layout, which would stop it on kickoff day before either exists. It now carries on without updates, uses the kit's provisional layout when there is no tag file, defaults to district event values when no level is named, looks for its files in the current folder and does not search the computer for a finished version of the game.
- docs/KICKOFF.md now starts with the app flow; tests/frozen_kit.sh stays as the audited way. Kit files are unchanged.
- Not done: a full run of the new prompt with a coding agent.

## December 20: over-the-air updates

- **The desktop app checks for a newer release at launch** (desktop/src/update.rs, `tauri-plugin-updater`). It reads `releases/latest/download/latest.json` from the GitHub repo, asks Yes/No in a native dialog, then downloads, verifies the minisign signature against `plugins.updater.pubkey` in desktop/tauri.conf.json, installs and restarts. Failures (offline, no feed) only log to stderr. Disabled in `walkthrough` builds so GUI automation is never interrupted.
- **Release CI signs and publishes the feed.** tools/bundle.sh and bundle.ps1 add tools/updater.json (`createUpdaterArtifacts`) only when `TAURI_SIGNING_PRIVATE_KEY` is set, so local bundles are unchanged. release.yml now ships the Mac app as `fieldlab-v<v>-macos.dmg` (hdiutil, app beside an Applications link; replaces the .zip) and uploads `fieldlab-v<v>-macos.app.tar.gz` as the updater payload, which the updater requires on macOS (darwin-aarch64 only, macos-latest is arm64) and writes `latest.json` from the macOS and NSIS signatures. Needs repo secrets `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; the key lives in the owner's `~/.tauri/fieldlab.key`. Losing it means shipped apps can never accept another update.
- Verified: signed local `npm run bundle` produced `Fieldlab FRC.app.tar.gz` + `.sig`; jq feed step dry-run; desktop clippy (with and without `walkthrough`) and tests pass. Not verified: a real install-and-restart cycle (needs two published releases; v1.0.2 and earlier have no updater, so users must install the first OTA-enabled release by hand), Windows NSIS signing.

## December 23: updating the app no longer locks installed games

After an update, the owner's installed REBUILT, REEFSCAPE and Crescendo packages were refused with `E_REPORT stale validation.json`.

- **Cause.** Opening a package rebuilt its report and required an exact match with the saved validation.json. PR 3 added a `provisional` field to the report, so every version 3 package written before it was refused. Reproduced with a package written by the v1.0.2 CLI; that field was the only difference.
- **Fix (src/package.rs).** The saved report must name the same id, revision and input hashes. The rest is a record of what the installing version found; the app and CLI always show a fresh report. Season, tag and mesh hashes are checked as before.
- **Second lockout, same kind.** Three of those packages were written by an earlier converter and were already refused with `E_STALE converter`, also by v1.0.2. The converter identity now matters only when `prepare-field` reuses a cached conversion; an installed mesh is bound by its hash.
- Checked on copies of all 18 installed REBUILT, REEFSCAPE and Crescendo packages (manifest versions 1 to 3): main before this change refused 11, now all 18 open. Nothing on the owner's Mac was changed.
- tests/packages.rs opens tests/fixtures/package-v1.0.2 (synthetic, written by v1.0.2; never regenerate it) and checks that edited files and foreign reports are still refused. A season rule tightened in `Season::validate` can still refuse an old game; this fixture only covers what the range uses.

## December 22: gaps from the owner's Charged Up practice run

The owner ran the kickoff flow with their own agent on the 2023 files (draft frc2023-charged-up@r3, not in the repository). It validated, and its report listed stuck and idle bots. Replayed here over seeds 1-64 and 101-164:

- **Bots pinned in a `bot_avoid` zone.** Square against a barrier, a bot had no way out (`Grid::exit` searched open cells only) and stood there while opponents drew a foul at every touch. It now backs off on its own side of the wall. Most fouls in a match: 36 before, 14 after; matches with 20 or more: 6 before, 0 after.
- **"Stalled" bots had tipped over** on the edge of the charge station ramps. Routes now leave turning room beside hinged blocks when another way exists (`Grid::brink`). Falls: 13 before (3 got up), 3 after. Placements 5413 before, 5403 after.
- **`seeds` reports falls**: `tipped_tick` per robot and `tipped_robots` in the summary.
- **Kit:** size limits, no Coast phases on stations, spring and ramp grip guidance, which end a flap hinges at, audit file before the first season.json. MECHANICS.md and AGENT_PROMPT.md changed: save the kit again.
- **Left to the draft:** docking rate (follows its deck spring and ramp friction estimates), no MOBILITY for its two auto-docking robots (its authored routes).
- Season ledgers: 256 arena matches (as shipped and three altered bot settings) and 12 seeds of the other bundled seasons unchanged. Only seasons with hinged blocks, or a bot pinned in an avoided zone, play differently.
- Checks (Linux): fmt and clippy clean, 423 Rust tests passed with 4 ignored, 608 web tests passed.

## December 21 (second follow-up PR): one dodge rule for every bot

- A bot without a driver profile dodged other robots to the same rotational side whatever side they were on, which favours one alliance on a mirrored field. It now uses the profiled bots' `swerve` (src/sim.rs, src/sim/driver.rs). Real-CAD Charged Up: blue ahead by 10.4 ± 1.6 points before; after, red by 3.9 ± 1.0 over 200 varied openings (cause open). Details: docs/STRESS_TESTS.md.
- This moves the arena matches (means over seeds 1-60 from 499/528 to 509/533). The owner accepted the new results on December 21; the five PINS in tests/arena_baseline.rs were re-recorded on the owner's Mac (macOS 27.3.1 arm64, rustc 1.99.1) at c8280c2, each seed run twice with identical ledgers. The old pins still passed there on main at f01182d, so earlier PRs moved nothing. Until then CI only ran on Windows, which skips that test; .github/workflows/mac.yml now runs it on macOS arm64 for every pull request. Arena's red lead is by design (its roles differ).
- Two tests in tests/experiment.rs hung on a few arena seeds. `identical_spec_gives_identical_bytes_whatever_the_thread_count` now slows the robot to 1 m/s instead of its reactions to 0.5 s (six sets of six seeds all favour the baseline); `a_first_driver_field_on_an_unprofiled_bot_changes_more_than_that_field` looks at seeds 1-20 instead of only 4, which failed on Windows CI.
- Checks: on Linux with main merged in, clippy clean and 420 Rust tests passed with 4 ignored. On macOS at c8280c2, before the new pins, the root crate gave 372 passed, 3 ignored and only the pin test failing. Not run: desktop click-through.

## December 21 (stacked PR): vocabulary for unusual mechanics

General declarations for mechanics past games have used and the engine could not express. All are optional; nothing names a season.

- **Moving blocks**: `Block.slide` with a Transition `Block` change (src/physics.rs `slider`, `move_slides`, `blocked`; src/sim/navigation.rs `survey` rebuilds bot paths). `part_of` may name a sliding block.
- **Rules** (src/rules.rs): triggers `Interval` and `RobotInterval` (`every`), conditions `CounterLeads`, `RobotCounterAtLeast`, `HandledByAtLeast`, effects `RobotSet`, `RobotAdd`, `Draw`, `PiecesIn`, and the Transition `Station` change.
- **Pieces and robots**: `Ellipsoid` shape, `robot_limits.pieces` (carry limit, checked in the engine and the robot builder).
- **Bot fix**: a bot stalled behind a goal near a wall goes round to a spot that fits (`off_field`).
- **Evidence**: `cargo test --release --locked --workspace --no-fail-fast` 419 passed, 0 failed, 4 ignored (Linux); clippy clean; `npx vitest run` 608 passed; `npm run build` ok. Ledgers against the PR 4 build: 12 seeds each of the bundled seasons and older probes, and 200 arena matches (seeds 1-40, as shipped and with four altered bot settings), none changed. The arena pin test itself only runs on macOS arm64 and was not run here. `tests/cli.sh` stops at the import step here because work/rebuilt.json is not in the repository; the steps before it pass.
- kit/MECHANICS.md, kit/AGENT_PROMPT.md and the schema changed: refreeze the kit.
- Known gaps: docs/STRESS_TESTS.md, "Odd mechanics".

## December 21 (follow-up PR): tilting decks that level

- Hinges take `stiffness` (N·m/rad, a spring to the declared pose) and `friction` (left out: 0.5 averaged with the other surface; declared: the lower of the two): src/model.rs, src/physics.rs, kit schema and MECHANICS.md, so the kit needs a refreeze. No bot change, and seasons without the fields play as before.
- The CAD season uses both, as the 2023 manual describes its station, and its ramp hinges now give the manual's 11 and 71.5 degree ramp angles (within 2) with both feet on the carpet; before, a short hinge limit held the raised foot 5 cm up. Robots engaged at the end over 30 seeds: 70 of 109, against 0 of 104 without the two settings; both values are estimates. Checks: clippy clean, 404 Rust tests passed with 4 ignored, 605 web tests passed. Not run: desktop click-through, macOS arena pins. Numbers and caveats: docs/STRESS_TESTS.md.

## December 21 (late night): the real Charged Up field CAD

- Ran FIRST's official 2023 field STEP and WPILib's 2023 tag layout through `prepare-field`, `check-registration` (RMS 1.45 mm), `provisional-layout`, `validate-season` and `import-season`. Details, hashes and numbers: docs/STRESS_TESTS.md, "On FIRST's official 2023 field CAD". The files stay out of git (work/ is ignored).
- New `tools/stress/charged_up_cad.py` and fixture `tests/fixtures/stress/charged-up-cad.json`: the strict probe's rules on CAD-measured geometry, plus PARK.
- Navigation (src/sim/navigation.rs): `crosses_solid` (thin walls on the last stretch), `escape` (out of a closed cell, never through a gap narrower than the chassis: `room`, `narrow`), `detour` (plan round nearby robots for 400 ticks after a stall).
- Bots (src/sim.rs): a bot carrying a piece that stands still 160 ticks short of its station backs out and detours (`Memory::jam`, `JAM_TICKS`, `back_out`). Collect stalls also detour.
- 2D view: overlapping station names are culled (web/labels.ts, test web/labels.test.ts).
- Results: CAD season seeds 1-10 from 52.0/43.5 to 111.3/98.9, idle robots 6 to 0; strict probe 96/88 to 132/142. Commands: `cargo test --release --locked --workspace --no-fail-fast` 402 passed, 0 failed, 4 ignored; clippy clean; `npx vitest run` 37 files, 605 passed; `npm run build` ok. tests/fidelity_contract.rs pins unchanged. The five pinned matches in tests/arena_baseline.rs did move (found by the second review on Linux; the pin test only runs on macOS arm64). Owner decision, December 21: accept the new results and keep the bot fixes for every season; the pins were re-recorded on the owner's Mac (macOS 27.3.1 arm64, rustc 1.99.1) at 29784ae, each seed run twice with identical ledgers.
- Then the end of the match: robots slid off the tipped station during settle because disabled legacy robots coast (pinned by `disabled_force_model_robot_brakes_and_legacy_robot_still_slides`, left alone). The CAD season's robots now have force-model drivetrains and brake: on the station at the end 17 to 110 over 30 seeds (2 engaged). Its staged cones and cubes now sit where the CAD has them, and the CAD's own pieces are hidden. Fixed in src/physics.rs: a hinge with damping 0 was a stiff joint (zero-gain motor). kit/MECHANICS.md notes both, so the kit needs a refreeze.
- Open: blue/red imbalance on the CAD season.

## December 21 (night): fixes from the second review of PR 3

- **Compare with `bot_driver`.** A bot's own driver fields now sit over the season's `bot_driver` field by field (`DriverProfile::over`, `Season::driver_for`; Game keeps each robot's profile in `Driver.profile`). Experiments compare and change robots as played: `Season::resolved` writes the season profile into each bot and clears it, in `single_variable`, `ExperimentSpec::validate`, `SweepSpec::plan`, `robot_provenance`, `frc-sim experiment parameters` and the desktop request plan (before pacing). web/parameters.ts `playedRobots` does the same for the Compare workspace. Before, one driver field created an otherwise empty profile that replaced the season's: B1 aim_error 0.06 (its current value) moved blue 224.7 to 267.3. Test: `one_driver_setting_on_a_bot_keeps_the_rest_of_the_season_driver`, web/playedRobots.test.ts.
- **Flat hull parts** are refused: each part must be at least 5 mm thick (volume over half its surface area).
- **Spawn overlap** uses each piece's reach below and above its origin (`Piece::height_top`), so tall shapes whose origin sits low cannot be spawned inside each other.
- **`OnBlock` on a part** (`part_of`) now matches it; a robot on a part is on the part and on its owner (src/sim.rs `resting_on`).
- **2D view** draws each Hull part's outline, so non-convex pieces keep their notches. Held pieces are still a dot in 2D.

## December 21 (evening): odd-shaped game pieces

Taran asked how the sim handles a game piece that is not a ball or a tube. It now has general solid shapes; nothing names a season.

- **`Piece.shape`** (src/model.rs `PieceShape`): `Box {size}`, `Frustum {height, top_radius}` (a cone standing on its base, base radius `radius`) and `Hull {parts}` (1 to 8 convex point sets, so non-convex pieces are compounds). `E_SHAPE` checks sizes, that hull points enclose a volume, that `radius` is no larger than the shape, and not together with `tube`. `extent`, `height_radius` and the new `plan_radius` read the shape, so spawns, clearance and outlet checks use the real size.
- **Physics** (src/physics.rs `ball`): cuboid, convex hull or compound collider with the declared mass. Snapshots carry `piece_rotations` for shaped pieces.
- **Bots** use the existing intake, hold and place paths, which work from `radius`; no change was needed beyond sizes.
- **Web**: web/pieceShape.ts (shape points, mesh, top-down footprint, volume). web/Field.tsx draws the real shape in 3D (instanced, also when held) and its rotated outline in 2D; web/frame.ts sizes hoppers by the shape's volume.
- **Not modelled**: deformation (soft pieces are rigid; low bounce and higher friction approximate them) and orientation-dependent pickup. Documented in kit/MECHANICS.md "Shaped pieces" and kit/AGENT_PROMPT.md.
- **Probe**: charged-up-strict now uses a Frustum cone and a Box cube (revision strict3). Seeds 1-10: 96 and 88 on average, 163 cones and 144 cubes placed. docs/STRESS_TESTS.md has the numbers.
- **Tests**: src/physics.rs `a_box_slides_to_a_stop_where_a_sphere_rolls_on`, `a_cone_stands_on_its_base_and_a_two_part_hull_keeps_its_mass`, `bad_piece_shapes_are_refused`; tests/stress.rs strict probe asserts both shapes are placed; web/pieceShape.test.ts (4). Schema regenerated (additive): refreeze the kit.

## December 21 (later): the probe gaps, built generically

Taran asked for the Rapid React and Charged Up probe gaps to be fixed season-agnostically. Nothing in the engine names either game.

- **Staggered ladders.** `Station.ladder`: Climb stations sharing an id are one structure whose bars may stand apart; each next bar strictly higher, within `arm.stroke` up and `arm.reach` across (src/sim/climb.rs `bars`, `entry`). Bots approach the first bar and keep a ladder climb going between bars (src/sim/station.rs).
- **Hinged bodies.** `Block.hinge {limit, mass, damping, pivot, to}` and `Block.part_of`: a dynamic body on a revolute joint about the block's local Y, pinned to the field or to another hinged block (src/physics.rs `hinge`). Hinged colliders carry a MOVING flag so contacts, support and the frictionless drive hook treat them as field structure. Navigation routes around them. `Snapshot.blocks` carries live poses; web/Field.tsx draws them in 2D and 3D and web/interpolate.ts blends them.
- **Conditions.** `OnBlock(id)` (resting on the block or a part, off the carpet) and `Level {block, within}` (top within that of horizontal), src/rules.rs.
- **Park stations.** `Task::Park` with `spots`, points 0: bots fill spots in robot order in the station's bot phases (src/sim/bot.rs `park_choice`, `park_due`, `park_route`), entering a hinged deck from its low end and leaning to level it. Web code that took "not Climb" to mean Place now tests Place.
- **Runs effect.** Counts runs of neighbouring filled Place stations per row, awards and sets a counter (src/rules.rs, src/sim.rs); the ledger shows `Runs(n runs of k)`.
- **bot_driver.** Season-level driver profile for bots without their own (src/sim/driver.rs `driver_of`). The season is never mutated.
- **Probes.** charged-up-strict now validates and plays: seeds 1-10 average 111 and 98, auto docks in 14 of 20 alliance-autos, 22 engaged robots at the end, 75 links, no tipped robots (seeds 1-4). Rapid React probe with staggered rungs and the Developing bot driver: 225 and 230 (335 and 341 without it); calibrating to real scores needs data. docs/STRESS_TESTS.md has the details.
- **Tests.** tests/stress.rs (4, each fails without its change), src/physics.rs (hinge tips to its limit and carries its flap; hinge, Park and condition validation), web/geometry.test.ts (block pose blending). Schema regenerated: kit/season.schema.json. kit/MECHANICS.md has a new "Moving structures, parking and adjacency" section: refreeze the kit.
- **Pinned ledgers.** tests/fidelity_contract.rs unchanged and passing; tests/arena_baseline.rs is macOS-only and was not run here.

## December 21: kickoff hardening

- **No tag layout yet.** `frc-sim provisional-layout --alignment A --prepared P --out F` derives a tag layout from the registration landmarks and the CAD transform, marked `provisional` with the CAD hashes (`registration::provisional_layout`, `Layout.provisional`). Registration against it reports `provisional`, never `aligned`; `check-registration` needs `--allow-provisional`; import accepts it; the app shows CAD provisional with a note and still refuses Record human review. Tests: three in src/registration.rs, one in web/Registration.test.tsx. kit/MECHANICS.md and kit/AGENT_PROMPT.md describe it: refreeze the kit.
- **Stress probes on unseen games.** Synthetic Rapid React and Charged Up shapes (tools/stress, tests/fixtures/stress, tests/stress.rs). Findings and numbers: docs/STRESS_TESTS.md. First findings: staggered rungs had to be stacked, and Charged Up's tilting station and links were refused as required Unsupported (both fixed later the same day, above).
- **Bot fix: set-back placement stations.** A bot whose usual stand point for a Place station (no socket) is inside a fixed part now stands farther out, up to 95% of its reach, where the chassis fits on the field. Before: Charged Up probe bots froze after 4 placements an alliance. Bundled seasons' pinned ledgers unchanged.
- **Review checklist and plan B.** docs/KICKOFF_REVIEW.md: what to check in a draft by hand, what to do when the agent stops on Unsupported (practise on range or reference, then a Manual/Approximate sandbox labeled LIMITED SANDBOX), the tag fallback and the checks left for the owner's hardware.
- **Native click-through.** tests/clickthrough.js and tests/clickthrough.py drive Compare, the builder and the calibration panel in the walkthrough build. Passed on Linux under Xvfb (webkit2gtk 4.1). Native dialogs and Cancel on a long run remain by hand.
- **Regression.** See the PR for the exact commands and results.
- **Not done, needs the owner.** K06 with the real agent, a fresh install on the kickoff laptop, the 30-minute benchmark, Windows hardware, code signing.

## December 19 (later): every bot paces by default

- **Bots fill their hopper before shooting everywhere.** `paces` in src/sim/driver.rs is now true for every bot-driven robot unless `driver.pacing` is false, so the engine, the CLI, practice and matches behave like comparisons. A paced bot keeps collecting until its hopper is full, and shoots a partial load only when no piece is left, the goal would close before it could fetch one, drive back and empty a full hopper, or it has to leave to climb. The 2 m detour limit (`FILL_DETOUR`) is gone. samples/rebuilt, seeds 1 to 3: before, 132 to 136 of about 146 shooting bursts were a single ball and alliances scored 171 to 185; now about 80% of bursts are a full 12 and alliances score 365 to 396. Owner approved re-pinning tests/arena_baseline.rs. `paced` in desktop/src/experiment/request.rs is now redundant but left in place.
- **Shoot-on-the-move turrets fire while collecting.** Turrets were left out of filling on the assumption that they shot while collecting, but no code did that, so a turret bot picked up one ball, drove to shoot it and came back. A turret now fills like any bot, and while collecting it fires at its nearest open goal whenever the shot exists and draws no release foul (`fire_while_collecting` in src/sim/bot.rs; test `turret_bot_collects_more_while_it_fires`). The owner's "Hightide 2026" (115 capacity, 14 balls/s, 50 balls/s intake) as B2 in rebuilt-fuel-study@draft17, seeds 1 and 2: 61 to 80 pickups and 69 to 88 shots a match before, about 390 and 400 after, filling to 115 three times while its hub is inactive. Shooting on the move still needs auto-aim on; draft17's B2 has `auto_aim: false`.
- **254 Overload and 4414 Ripcurrent (2026) use the owner's figures.** A preset can carry `spec` (web/robots.ts), applied over the parts estimate before the season's limits trim it. Those two take the owner's saved builds (sizes, speeds, capacity, fire and pickup rates, shooter): 80 and 115 pieces. Mass stays estimated. Pickers tags them "Owner figures". web/limits.test.ts now uses 1678-2026 for its no-limits rebuild, because the owner frame resizes 254.
- **Famous robots arrive automated; REBUILT robots default to automation on.** Picking a preset turns the builder's Automation switch on. kit/rebuilt.py no longer writes `auto_aim: false`, and samples/rebuilt has those six entries removed. Saved drafts in ~/.fieldlab-frc are unchanged (hashed manifests).
- **Bots play like drivers, in every season.** src/sim/bot.rs and src/sim.rs. (1) Refill: the top-up budget is the drive to the next piece and back plus firing one more than held across `lanes`, plus 2 s; the old full-hopper single-lane budget (12 s for an 80-ball 4-lane robot) stopped topping up after the first dump of a shift. (2) Sweeping: `collect` prices a piece at distance over √(1 + pieces within about a robot width) when the bot has room for more than one. (3) Stealing: while its alliance cannot score, pieces on the opponents' half cost half. (4) Turrets fill, then shoot on the move while driving to score; fire-while-collecting is removed (it shot one ball at a time). (5) Shuttle: a bot lobs only a full hopper, only while its goal is inactive, only if the inactive time left covers lobbing plus twice a full refill (`shuttle_pays`), and lobs everything once started (`memory.shuttling`); every landing in line with the goal moves sideways out of it (radius + 0.6 m), which removed zone0 fouls from lobs through the hub. Tests: `turret_bot_fills_then_shoots_on_the_move`, `bot_with_room_sweeps_a_pile_before_a_lone_piece`, `multi_lane_bot_keeps_filling_in_a_short_window`, `bot_shuttles_a_full_hopper_only_while_its_goal_is_off`; each fails without its change. Test (19) in fidelity_driver.rs now allows an abandon only right after a real stall (`Recover`), like (20). Owner approved re-pinning arena_baseline. 254/4414/1678 on blue in the REBUILT sample: blue 998 → 1350 (seed 1), every dump a full hopper. Shuttling costs about 8% with these big hoppers; the owner chose to declare it anyway.
- **REBUILT draft18.** `kit/rebuilt.py --draft18` = draft17 + `shuttle` (margin 1, landing 0.5) on both hubs, robots without `auto_aim`, and a G407 coverage note. samples/rebuilt is now draft18 (draft17 output matched the old sample exactly). Draft7's `auto_aim: false` is restored so historical revisions reproduce.
- **Kit prompt.** kit/MECHANICS.md says how bots play (nothing to declare) and when and how to declare `shuttle`; kit/AGENT_PROMPT.md tells authors to declare it for zone-only scoring or alternating goals, to give real mechanisms and roles, leave automation on, and check ledgers for long Release runs, wall stalls and shuttling.
- **A resize keeps the start on the field.** `fromSpec`/`applied` take the field size and move a resized robot's start to the nearest one the engine accepts (`onField`, now in web/robots.ts). A start moved against a wall followed by a bigger frame (owner 254) gave E_PROFILE.

## December 19: comparisons pace every bot; climbs, catches and seed advice

- **Every bot in an app comparison paces.** `paced` in desktop/src/experiment/request.rs sets `driver.pacing` true on each bot that does not say either way, in both arms and for the game's own robots. The builder's Driver tab has a "Match pacing" switch that stores on or off; off is kept. The engine, the CLI and practice or full matches still use only what the robot says. With all six draft17 robots pacing an alliance scores 388 (30 seeds); unpaced, 180. A profile that sets only `pacing` leaves a robot's inputs labelled Nominal (`DriverProfile::only_paces`, `certainty` in web/fidelity.ts).
- **Climb margin.** A pacing bot leaves for its climb at 2 × (drive + pulls) + 10 s, plus 5 s for each teammate that also has a climb site. Set on crescendo-2024@r6: alone, 1 climb in 20 matches with 8 s of slack and 20 in 20 with 10 s; three bots sharing the stage needed the extra 5 s each. Across detour 1 to 4 m, factor 1.5 to 3 and 3 to 15 s, draft17 alliance scores stayed within 381 to 406.
- **A bot climbs only where it chose.** Any bot facing any open climb site used to start climbing there, so a teammate driving past took the site another robot was assigned (reefscape-study@study3: the focus robot finished 7 climbs in 10). A bot now starts a climb only at its chosen site or the other end of that site's group; a climb under way continues.
- **Stand point needs headroom.** The chassis-fit check for a climb stand point (`World::fits`) now covers the lift as well. In crescendo the chosen spot was under the stage core, where the robot could not rise. Crescendo full match, 30 seeds: 1.83 climbs an alliance against 0.73 before these two changes.
- **A short hook stays on the bar.** A latched robot was held half its length plus 12 cm from the bar. 254 Vortex's arm reaches 0.552 m against 0.5575 m, so the hold put it out of its own reach and the climb never finished, in the saved runs too. The hold is now capped at 95% of the reach (`station` in src/sim/station.rs). Alone it climbs 20 of 20, with and without pacing.
- **No catching from the hub.** Where a season has a Catch rule, a bot's intake leaves a piece a goal just released until it has touched something. Draft17 catch fouls went from 0.6 an alliance a match (1.5 to 1.7 with pacing) to 0 in 60 matches. A human driver's intake is unchanged.
- **Saved robots.** A driver profile saved from a preset before presets set `pacing` reads as its preset does now (`current` in web/fidelity.ts), so it is not shown as edited.
- **How precise a run was.** An undecided comparison now says how large a gap its matches could have shown (half the 95% interval). The seed note recommends 30 seeds for a full match and reading the robot's own points first.
- **Owner's comparisons rerun** (10 seeds, records in ~/.fieldlab-frc/experiments untouched; reruns in work/review-dec19). 1323 against 2910, full match: 2910 now scores more itself, 83.2 against 72.5 (saved: 55.4 against 79.4); alone, unchanged at 90 against 89. Code Orange 2024 against 254 Vortex: 254 scores more itself, 35.9 against 27.3 alone and 28.4 against 17.7 in a full match (saved: 24.0 against 27.8, and 20.0 against 19.2), and now climbs in 10 of 10 matches alone and 8 of 10 in a full match (saved: none). Code Orange climbs 10 of 10 alone and 3 of 10 in a full match. The saved runs predate today's bot corrections and the stand-off change below; which change moved each result was not separated.
- **Solo draft17, elite driver, 10 seeds, final engine.** Capacity 8 / 12 / 30 / 60: 106 / 129 / 170 / 195. Shot rate 1 / 2 / 5 / 10: 65 / 87 / 129 / 140. Speed 1.5 / 2.5 / 4 / 6: 108 / 118 / 129 / 128. Without pacing 60 at 4 m/s and 55 at 1.5. Climbs 100 of 100. No fouls in 6 solo matches.
- **Balance, final engine, draft17.** Blue minus red: -0.7 ± 1.0 over 200 stock matches (93 wins to 105); with all six pacing -4.5 ± 2.7 over 100 (45 to 55), not distinguishable from zero at that count.
- **Not done.** Pacing timings are still not fitted to real drivers; the sweep above only shows results do not hinge on them. Practice and full matches do not pace a bot until its switch has been set. A pacing bot can end a match holding pieces (5 to 8 for the hybrid and the climber on draft17). The native app was not opened: checks are the test suites below.
- **Scratch files.** The disk filled during the session (98% used); the scratch folder, `target/` and most of `work/review-dec19/` were emptied along the way. The final reruns of the owner's comparisons are in `work/review-dec19/`.
- **Regression.** fmt and strict clippy clean; `cargo test --release --locked --workspace` 381 passed, 0 failed, 3 ignored; schema identical; `tsc` clean, vitest 754 passed, `npm run build` passed; `tests/cli.sh` passed. Arena's macOS pins did not move. New tests: `a_bot_lets_a_piece_from_a_target_land_where_catching_is_a_foul`, `a_bot_passing_a_teammates_climb_site_does_not_take_it`, `a_short_reach_climber_stays_on_the_bar_it_took`, the pacing assertions in `a_head_to_head_request_sets_both_builds_and_the_field`, one each in web/fidelity.test.ts, web/FidelityControls.test.tsx and web/CompareSummary.test.tsx. kit/MECHANICS.md gained one sentence: refreeze the kit.

## December 19: blue and red now score alike

- **Cause.** The bots' navigation grid (src/sim/navigation.rs) put its first cell at the field corner. A field that is not a whole number of 0.24 m cells then closes different cells at each end, so mirrored robots take different routes. On draft17 blue's first two robots each collected about half a piece less in auto than their red mirrors; red won the auto fuel count 115 times to 48 in 200 seeds and so got the better shift order, worth about 11 points to whoever gets it. Not the cause: the order robots are listed in, and the centre pile (it is a left-right mirror while the field is a half turn; making it a half turn changed nothing measurable).
- **Fix.** The grid is centred on the field. Seeds 101 to 300, stock draft17: auto fuel count 85 blue, 88 red, 27 tied (was 48, 115, 37); score margin blue minus red +0.2 ± 1.2 (was -5.1 ± 1.6).
- **Climbers no longer wedge against a post.** A bot stood off a climb site along whatever bearing it arrived on; beside draft17's tower that point is behind a post, out of the arm's reach, and the bot pushed there all endgame. It now stands on the nearest bearing where its chassis touches no fixed part (`World::fits` in src/physics.rs). Stock climbers finished 80 of 80 climbs over 40 matches; before, 59 of 100 for each alliance's climber. Mean alliance score rose from 173 to 184.
- **Tests.** Two new: `open_cells_are_the_same_from_both_ends_of_the_field` and `a_climber_arriving_beside_the_posts_stands_where_its_chassis_fits`; each fails with its fix removed. One fixture changed: in `climb_fallback_skips_the_site_a_teammate_is_assigned_to` site Z moved from (11, 1.2) to (9, 2). The bot reached the old spot as the 300-tick abandonment of Y ran out, and the new routes arrive 50 ticks later; no assertion changed.
- **Pins.** The five bundled seasons' seed-42 ledgers in tests/fidelity_contract.rs are unchanged. Arena's pins were re-recorded on the owner's decision (tests/arena_baseline.rs, now `arena_ledgers_match_the_recorded_engine`): taken with the corrected engine on macOS arm64, where the test now runs, and ignored elsewhere. The old Linux pins could not be checked first: in an emulated Linux x86_64 container 812fab1 itself gave 293-310 at seed 1 against the pinned 322-309, and the last commit gave 289-297, so the engine had already moved from 812fab1 there. No Linux pins exist for the corrected engine. Record: docs/fidelity/arena-season.md.
- **Later the same day.** Stock robots pace in app comparisons and the solo results were rerun: see the section above.
- **Regression.** fmt and strict clippy clean; `cargo test --release --locked --workspace` 378 passed, 0 failed, 3 ignored; schema identical; `tests/cli.sh` passed. No web file changed since the vitest and build run above.

## December 19: comparison review and driver pacing

- **Review of Compare.** The statistics hold: a 4.00 against 4.01 m/s near-null run over 100 seeds on draft17 was Inconclusive, and 2 of 20 five-seed blocks and 0 of 10 ten-seed blocks called a direction. Pairing by seed buys little in a full match (A and B correlate 0.07 to 0.19), so the score margin is good to about ±10 points at 30 seeds and ±20 at 10; the focus robot's own points to ±1.4 at 30.
- **Cause of capacity-only results.** With its goal open a bot shot each piece as it picked it up, and it left for the climb when the endgame opened. A solo stock scorer made 50 / 57 / 91 / 148 points at capacity 8 / 12 / 30 / 60, but 52 to 57 across 1.5 to 6 m/s and 51 to 58 across 1 to 10 shots a second.
- **`driver.pacing`.** New optional driver field (`tops_up`, `climb_due` in src/sim/bot.rs). True: the bot tops up its hopper while the goal stays open, empties it once it starts, and leaves for a climb at twice the drive and pulls plus 5 s. The 2 m detour, the factor and the 5 s are heuristics. Turrets are not topped up. The three driver presets now set it. Robots without it, and every bundled and frozen ledger, are unchanged.
- **Measured, solo elite driver on draft17, 5 seeds.** Without pacing 57 points; with it 133. With pacing: capacity 8 / 12 / 30 / 60 gives 107 / 133 / 176 / 217, shot rate 1 / 2 / 5 / 10 gives 68 / 94 / 133 / 154, speed 1.5 / 2.5 / 4 / 6 gives 109 / 133 / 133 / 132. Climbs finished in 28 of 30 matches at 10 seeds a speed.
- **Not done.** Blue averaged 170.5 against red's 175.8 over 100 stock matches (39 wins, 57 losses), cause not found. A solo robot drew a catch-rule award in auto (tick 385, seed 1). Robots saved with a preset before this change lack `pacing` until the preset is picked again; the builder has no switch for it. Installed games' stock robots have no driver profile, so partners and opponents filled in from the game keep the old cycle. A pacing bot still waits about 3 s after its goal opens before the first shot. Not rerun: the owner's own builds, a full match with pacing, the native app.
- **Regression.** fmt and strict clippy clean; `cargo test --release --locked --workspace` 375 passed, 0 failed, 4 ignored (two new in tests/fidelity_driver.rs); schema regenerated and identical to `frc-sim schema`; `tsc`, vitest 752 passed, `npm run build` passed. Kit schema hash changed (additive): refreeze the kit before a rehearsal.

## December 19: bot stand-off and the automation switch

- **Cause of a close 254 vs 1678 (2024) result.** A bot stood half its length plus 0.14 m from a station, but placing needs the arm within reach. 254's library elevator reaches 0.552 m, so it parked out of reach and held its note through auto and the first 45 s of teleop (the Amp's bot phases). Bots now stand within 95% of their reach (`stand_off`, src/sim.rs). On seeds 1-8 every bundled season and the installed 2026 game are identical; Crescendo r6 changes (placements 154 to 163, climbs 33 to 38).
- **Automation switch.** Builder → Driver tab, one switch per robot, written as `auto_aim` and `auto_align`. Off: a turret no longer fires on the move (the bot stops and faces the goal like a fixed shooter), and a profiled bot lines each station up by hand before its usual dwell, drawn from its driver's `align_delay` or, without one, 15-50 ticks (the Experienced preset, uncalibrated; stream DRIVER_LINE_UP). On is unchanged: every bundled and installed season gives identical ledgers. The app no longer switches a human-driven robot's assists back on. 254 (2024) with automation off: 40.2 to 38.6 points a match over 10 seeds.
- **Limits.** Bots without a driver profile take no line-up dwell. Famous robots still share library rates, so 254 and 1678 stay close; 254 never climbs because its single arm reach (0.552 m) is a library estimate too short for the chain.
- **Regression.** fmt, strict clippy clean; `cargo test --release --locked --workspace` 373 passed, 0 failed; vitest 752 passed; `npm run build` passed. Not checked: the switch in the running app (no rebuild).

## December 19: mechanism catalog and search

- **Schema.** `web/mechanism.ts` adds catalog fields to every part: level, parent, related ids, keywords, aliases, tags, status with rule references, how it works, COTS rows, and sourced `sim` values (`SimValue`, which records provenance and leaves unknowns null). Older entries keep `set`. A new entry is fitted as its parent's settings with its known values on top (`fit: "inherit"`), or not at all (`fit: "reference"`). `fittable` and `guess` skip reference entries.
- **Data.** `python3 tools/mechanisms/catalog.py` (idempotent) migrated the 76 entries and merged `tools/mechanisms/research-2026-12.json`. Of the 79 entries, 3 are new: SDS MK5n, differential swerve (reference only, restricted under R502) and 254's 2019 suction climber. The MK4 family, the wide drum and the tower climber gained examples, specs and sources. No existing text or simulator value changed. Before import, the research claims were spot-checked against the source pages and fixed; see docs/MECHANISM_CATALOG.md, which also lists the 38-id backlog.
- **Search.** `web/search.ts` ranks names, aliases, keywords, products, seasons and game pieces, and handles synonym groups, misspellings and one-letter typos. `web/MechanismSearch.tsx` is an ARIA combobox (arrows, Enter, Escape). It sits in the Build band (opens the right picker at the part) and at the top of each part picker (scoped to that system). Checked in Chromium on a harness page: typing, keyboard pick, scroll to the part, and a reference entry with no Fit button.
- **Weights.** `web/weights.json` gives the two new fittable parts the estimate of their family (MK5) or closest relative (elevator-powered lift), labeled as such.
- **Regression.** `npm run build` passed; `npx vitest run`: 30 files passed, 1 skipped; 540 tests passed, 46 skipped. This includes the new `web/catalog.test.ts`, which tests the report's example queries. No Rust changed, so cargo was not run. Not run: the native app.
- **Next.** Research runs per system for the backlog in docs/MECHANISM_CATALOG.md, then parent family roots `tank-drive` and `elevator`.

## December 17: building a new game with a coding agent, from the app

- **No clone needed.** Add a game → "Make a new game with a coding agent…" walks through four steps. Save kit folder writes the bundled `frc-sim`, `field-converter`, `kit/`, `seasons/` and `NOTICES.md` into a new "Fieldlab season kit" folder (`save_kit`, `write_kit` in `desktop/src/main.rs`). Copy prompt puts `web/agentPrompt.ts` on the clipboard: a short preamble plus `kit/AGENT_PROMPT.md`, so the kit file stays the one source. The agent exports `<id>@<revision>/` and a `.zip` instead of installing.
- **Zip install.** "Install game .zip…", or drop a .zip on the window. It unpacks with the system `tar` (bsdtar on macOS and Windows 10+, which refuses `..` and absolute entries) into a temp dir and installs the single season folder through the existing `install`. There is no cap on unpacked size.
- **CLI fix.** `prepare-field` now uses a `field-converter` sitting next to the CLI on every OS, not only Windows, so the saved kit converts STEP on macOS.
- **Regression.** fmt and clippy clean; `npm run build` passed; vitest 714 passed. `cargo test --workspace` (debug): every suite passes except `a_first_driver_field_on_an_unprofiled_bot_changes_more_than_that_field` in tests/experiment.rs. That test checks exact simulation results, and src/sim.rs had uncommitted changes from before this work; not confirmed against a clean sim.rs. reefscape and reference run 0 tests without their features.
- **Tests.** `season_kit_copies_cli_converter_kit_and_seasons`, `zip_without_a_season_folder_is_refused`, and a vitest check on the prompt. Checked by hand: work/draft9 zipped with the folder at the top unpacks and installs in an isolated HOME. Not run: the native app and the release bundle on this change. docs/KICKOFF.md still describes the older clone-based rehearsal.

## December 17: comparison accuracy, manual fouls and the Compare result page

- **Cause of the negative numbers.** The owner's saved run (10 seeds, B1 alone) led with score margin, and the turret build gave the opponent 105 to 420 points a match. Replayed seeds 1 and 3 attribute every one to G407: the bot's shoot-on-move branch never checked the zone. A bot now holds fire while an Entry foul rule matches its pose (`src/sim/fouls.rs`). No season or year is named in the engine.
- **Stuck bots.** Seed 24 wedged in a corner for a whole match. A repeated stall now shuns the spot for 5 s, and one piece chased for 6.4 s counts as a stall. Frozen ledgers are unchanged.
- **New generic rules.** `pinning` with Trigger Pin and PinPeriodsAtLeast, and Trigger Catch. `kit/rebuilt.py --draft15` uses them for G418 and G408 and stages the neutral zone in the 5.23 m by 1.83 m box of 6.3.4.1. Draft13 output is byte-identical.
- **Compare.** Two robots can be chosen as A and B, alone, in a full match (empty places filled from the installed game), or both in turn. Results take the full page and lead with points scored, then fouls, key stats and reasons; statistics are folded below. The record format and the stored headline metric are unchanged.
- **Owner's builds, 30 seeds, draft15.** Alone 190 against 276 direct points; full match 197 against 263. Simulated, uncalibrated.
- **Audit against manual sections 5 to 7.** Matching: periods, hub shifts and 3 s grace, FUEL and TOWER values, RP thresholds (regional), G403, G407, G420. Still approximate or absent: cards and disqualification; rules judging intent, damage or safety (G404 to G406, G409 to G417, G419); drive team conduct; corral and lower outpost opening; random staging count; FUEL of absent robots moved to the neutral zone; R104 to R107 size limits; district championship thresholds; net, rim and depot lips.
- **Starting spots.** The comparison wizard places both builds by dragging or typing (`web/StartPicker.tsx`). Seasons may declare `start_zones`; validation refuses a robot whose box misses its alliance's zones (E_START). `kit/rebuilt.py --draft16` is draft15 plus G303's starting line (156.6 to 158.6 in from the wall); seed 42 scores the same as draft15. Earlier drafts and REEFSCAPE declare none, so they are not checked.
- **Robot limits.** Seasons may declare `robot_limits`; the engine (`src/limits.rs`) and app (`web/limits.ts`) measure robots the same way, checked by shared cases in `tests/fixtures/limits.json`. Build blocks Apply and names the rule; comparisons refuse illegal robots; library parts are shortened to the limit with a note. Values: `kit/rebuilt.py --draft17` and `tools/reefscape.py --limits`. Not checked: one side at a time (R106), materials, motors, inspection.
- **Frame tab.** Weight is estimated from `web/weights.json`, whose subsystem figures are mostly engineering estimates, not measurements. `web/frame.ts` scores every whole-inch frame on geometry and estimated weight and offers three. It does not simulate them.
- **Rung climbing.** `arm.stroke` climbs bar by bar (`src/sim/climb.rs`); robots without it behave as before.
- **Not run.** The native app and its walkthrough on this change.

## Library, sheets and Build fixes · December 16

On `claude/upbeat-brahmagupta-4o65ty`, after 816ff62. Owner feedback round on the visual pass.

- **Bug: Auto path tab refused with unsaved robot edits.** Two causes. The guard used `window.confirm`, which the WebView can answer "no" without a dialog, and the side panel was keyed by page, so even an allowed switch threw the draft away. Every confirmation is now an in-app sheet (`web/confirm.tsx`), the Build tabs share one panel with the builder kept mounted, and the Robot tab shows a dot while edits are pending. Leaving Build, switching robots or applying another change asks first. Checked in the app: an edited top speed survives Robot → Auto path → Robot, and leaving Build opens the sheet.
- **Tips.** Open tips render into the page body at fixed coordinates, clamped to the window, so the scrolling sidebar no longer clips them.
- **Sidebar.** One 16 px rhythm for the robot sheet; labels left with the tip after the last word; number boxes, switches and checkboxes right-aligned on the slider values' edge. Certainty and calibration are two small tags in the robot band. Shoot on the move is a switch.
- **Sheets.** Field state is a piece-flow bar, alliance cards, and the driven robot's minimap, heading, timers and auto-path dots (`web/Sheets.tsx`). Referee tools are three tabs (Return a piece, Fix the score with a stepper, Add a piece). Run settings has a random-seed button. Results' robot stats are per-robot cards with relative bars; the event log opens with a score-over-time chart and a colored timeline.
- **Library.** Games and saves replace Projects and Seasons (`web/GameLibrary.tsx`). The desktop `info` now lists each named save with its package, season id and time (`library::entries`, unit test `summary_names_the_game_and_survives_unreadable_files`) plus the quick save. Home's lesson card has a Practice field / real game picker instead of "the lesson on … instead of the range". Notices read "Saved as …", "Deleted …", "Quick saved".
- **Famous robots.** Picking one also sets a force-limited drivetrain estimated from four vendor-spec motors (Falcon 500 before 2024, Kraken X60 from 2024; SDS L2 6.75:1, 4 in wheels, 60 A limit, 90 % efficiency: 524 N and 5.03 m/s, or 556 N and 4.73 m/s), the bot policy with the elite driver profile (uncalibrated), and auto aim and auto align stored as on where the applied robot can use them. Tags in the picker name these; shoot on the move stays with the turreted shooter part, since no other source describes it. Compare's library sources keep their documented rule (the slot's own fidelity blocks stay). The response model options read "Simple cap" and "Force limited".
- **Regression (Linux container).** fmt clean; strict clippy clean; `cargo test --release --locked --workspace` 344 passed, 0 failed, 3 ignored; `npm run build` passed; `npx vitest run` 27 files, 514 passed (new `web/presets.test.ts`, `web/library-page.test.tsx`). `tests/walkthrough.js` updated for the confirmation sheet, referee tabs and Library (`openGame`), not run: it needs the official packages.
- **Next.** On the Mac with official assets: both walkthroughs, then the Library with several installed revisions and the lesson field picker on REEFSCAPE.

## Visual interface pass and driver assists · December 16

On `claude/upbeat-brahmagupta-4o65ty`, after e376fd7.

- **Restored.** Auto aim had an engine field and a desktop `aim` command but no control since an earlier redesign; auto align had no off switch at all. Added `auto_align` (optional, absent means on, rejected as true without a placing arm) to the robot model, the schema, the sim and a desktop `align` command. Both assists are switches over the field and in Setup for the driven robot, and saved per robot from the Shooter and Arm tabs. Engine test: switched off, holding place no longer steers onto the slot. Desktop test: `align` refuses true without a placing arm and stores false.
- **Interface.** Shared pieces in `web/ui.tsx` (modal sheet, info tip, line icons, switch, key caps, bar charts). Home is four illustrated cards plus the lesson. Setup groups who drives, mode, assists and the robot; seed, field state and referee tools are sheets. Results lead with the score, points by phase and direct points per robot; the full table and event log are sheets. Compare is a four-step wizard with History in a sheet, and results lead with the verdict and an A against B chart. Robot settings keep a label and value with the explanation in a tip. Calibration from match logs and rule coverage open in sheets. DESIGN.md records the new rules.
- **Labels.** Nav reads Drive (Setup, Results), Build (Robot, Auto path), Compare and Project; old names fixed in lesson text and builder notices. "1 rules", "1 bots" and the "Checked" coverage label (rules without a review flag) corrected.
- **Regression (Linux container).** fmt clean; `cargo clippy --release --locked --workspace --all-targets -- -D warnings` clean; `cargo test --release --locked --workspace` 343 passed, 0 failed, 3 ignored; `npm run build` passed; `npx vitest run` 506 passed (6 new in `web/ui.test.tsx`). `sh tests/cli.sh` passed the schema compare, validation and smoke steps and stopped at `import-season`, which needs the official `work/rebuilt.json` that is not in this container.
- **In-app check.** The release desktop app was run under Xvfb and driven with xdotool: Home, Setup, assist switch round trip to the engine, field state sheet, a bot run and Results, the Compare wizard through a real 20-trial run to its result, Build tabs, calibration sheet, Auto path, Projects and Edit season. Not run: the native walkthroughs (they need the official REBUILT and REEFSCAPE packages; `tests/walkthrough.js` was updated for the new labels and sheets), a gamepad, macOS.
- **Next.** On the Mac with official assets: run both walkthroughs, then try the assist switches with a gamepad on a REEFSCAPE placing robot.

## Engineering fidelity extension · December 16

Built from 812fab1 on `claude/upbeat-brahmagupta-4o65ty` (stage tracks merged), recorded on `fidelity/fix`. Report: [docs/FIDELITY_REPORT.md](docs/FIDELITY_REPORT.md). Contract and implementation record: [docs/FIDELITY_SPEC.md](docs/FIDELITY_SPEC.md) section 12. Acceptance criteria: [ACCEPTANCE.md](ACCEPTANCE.md), "Engineering fidelity extension". Logs in evidence/fidelity/final/. **The V1 gate statuses are unchanged; G13 and G15 stand as recorded.**

- **Landed (all opt-in).** Mass-aware force-limited drivetrain with response delays, traction and slope hold; piece damping, shooter spin-up, per-piece handoff; seeded mechanism reliability with physical consequences (misses, jams, scatter, dropped placements, climb slips); bot driver profiles with three uncalibrated presets; profiled-bot bot_avoid fixes. Multi-seed paired experiments (5/10/30 seeds), archetype and alliance comparisons with the full changed-field list, sensitivity sweeps, version 2 records with `verify` and `verify --rerun`, 35 shared parameters. Desktop background jobs and a saved-experiment library; the Compare page is the experiment workspace; lesson steps 12 to 15. Calibration profiles (template, apply, export, provenance, synthetic mark), CSV telemetry fitting through a column map, model validation with calibration-fit versus holdout. Guides: docs/CALIBRATION_GUIDE.md, docs/EXPERIMENT_GUIDE.md.
- **Regression (Linux x86_64 container, 4 shared cores, not Apple Silicon).** fmt clean; strict clippy clean; `cargo test --release --locked --workspace` 343 passed, 0 failed, 3 ignored (on-demand benchmark and diagnostics); feature suites `reference,reefscape` compiled only (assets absent); schema identical; `npm run build` passed; vitest 24 files, 500 tests. Smoke at seed 42 on all six bundled seasons: every ledger equals its 812fab1 pin. 5-seed arena compare 5.8 to 6.1 s wall over three runs, same results hash each time, `verify --rerun` reproduced it. `tests/cli.sh` stops at `import-season` (official inputs absent in `work/`); its asset-free part passed. Baseline at 812fab1 was 73 Rust and 29 frontend tests.
- **Compatibility.** Legacy pins (five bundled seasons and the synthetic arena at five seeds) pass unmodified. `tests/engine.rs` changed only by two `spinup_ticks: None,` literals; one builder expectation (`intakeTiming(35)`) changed with the shared conversion rule. Kit document and schema hashes changed (additive schema; refreeze the kit before a rehearsal). Version 1 comparison records still open and import.
- **Decisions.** Opt-in fields only; one seeded-stream scheme per robot and attempt; inconclusive stated as an answer, a direction under 30 seeds called provisional; stored record meanings kept and disclosed rather than changed (zero-point count, sweep `best` on a tie); one desktop job at a time.
- **Risks.** Nothing calibrated with real data: all fixtures are synthetic, presets uncalibrated. Pairing removes little noise in this chaotic simulation (paired spread 0.55 to 1.37 of independent runs in the synthetic records). No new UI was run in the desktop app; render tests only. Official REBUILT and REEFSCAPE ledgers not replayed after the extension. No measurement on the M4. `tools/bench_fidelity.sh` was made portable (Perl timer, macOS `sysctl` and `uptime` forms) but has not been run on macOS.
- **Final independent review.** 42 findings, 39 confirmed, 3 refuted, per the review summary (the finding list itself is not in the repository; 38 confirmed ids are traced in the notes, one is not); the fixes and what was left by design are in docs/fidelity/final-review-fixes.md and the report section 9.
- **Unfinished.** Desktop walkthrough of builder fidelity controls, calibration panel, experiment workspace (jobs, polling, cancel, import/export incl. FAT/exFAT) and lesson; Mac regression with official assets, `tests/cli.sh` and walkthroughs; first real calibration; bench on the M4.
- **Next.** On the Mac: `npm run build`, `cargo test --release --locked --workspace --features reference,reefscape`, `sh tests/cli.sh` and `sh work/night/regress.sh` to confirm the draft14 and study1 ledgers, then walk the experiment workspace and calibration panel once (report section 11).

## Release candidate closure · December 15 afternoon

Evidence and commands are in [ACCEPTANCE.md](ACCEPTANCE.md) under "release candidate closure", logs in evidence/final/. Candidate source 51f5529, bundle desktop 806d3066.

- **Gate count.** 14 of 15 recorded as passing. G13 passes on the owner's statement of an unlogged run on the December 14 build, plus a 332 s partial on the candidate. There is no logged 30-minute run. G15 is still blocked on hands-on checks.
- **Bots.** Optional `bot_avoid` season entries make bots route around a declared RobotEnter penalty zone (src/sim/navigation.rs, src/rules.rs, E_AVOID). Seasons without it keep their ledgers exactly. On the rehearsal 5 REEFSCAPE definition cage fouls went from 2 to 0 on seeds 42 and 43. Hard exclusion only. The installed independent draft is unchanged; adding the declaration makes a new revision with new scores.
- **Performance checker.** 60 FPS in both views, refresh relative (59.40 on this 60 Hz panel). Disk preflight and mid-run guard in tests/desktop_run.py. Earlier disk exhaustion was not reproduced: free space stayed flat for the six minutes that ran. Swap was at 5.5 of 7 GB before the run, which is the likeliest earlier cause but is not proven.
- **Native workflows.** File drop import on the Season page, file-level route and comparison round-trip tests. Not yet tried by hand in the packaged app.
- **Windows.** Portable paths, opener, icon, tools/bundle.ps1 and CI. December 19: tools/convert.py now skips the unix-only `resource` CPU limit on Windows (the caller's 600 s wall-clock kill still applies), and `verify` also accepts the previous converter hash 16fa2061 because mesh output is unchanged, so existing caches and installed seasons stay valid. tools/bundle.ps1 calls npm.cmd (npm.ps1 failed inside the helper in release run 50538826300). Newer clippy (rustc 1.100.1) `needless_range_loop` fixes in five tests; the zip-refusal test writes its zip in-process because GNU tar cannot. windows.yml now also runs on pull requests; release.yml's Windows job runs the frozen-converter cube check and publishes `fieldlab-v<version>-windows-x64-setup.exe`. Installer on real hardware, controller, GPU performance and full REBUILT STEP import on Windows are unverified.
- **Bot firing poses and wall pieces (December 19–20).** Windows CI exposed that the long-delay heading test passed only on a lucky seed. Two profiled-bot fixes, legacy bots unchanged (arena health report for seeds 1–10 identical): (1) a firing pose too close to a field wall to turn in (`Grid::cramped`: half-diagonal + 0.04 m + 0.2 m overshoot room) gives way to the nearest roomy pose at the same range (`approach_where`, `free_stand` in src/sim.rs); (2) a profiled swerve bot collects a piece within turning distance of a wall straight in from the wall: it turns at a roomy stage, squares up on the piece's line, then drives in (`Grid::wall_approach`, `Game::collect` in src/sim/bot.rs). Synthetic 4-ball cycle, seeds 0–199, four-ball runs at delay 25/50: before any fix about 24/40 and 5/40 on seeds 0–39; firing poses only 190 and 180 of 200; both 200 and 197 of 200, every run at least three. Median last release at delay 25 rose from 1832 to 2028 ticks (the stage costs about a second on a direct wall pickup); at delay 50 it fell from 2917 to 2608. A direct run first, or direct only for steep runs, was tried and scored fewer pieces at delay 50 (139 and 146 of 200). Worst release heading error 0.065 to under 0.05 rad. The test now covers seeds 42, 84 and 0–39 and fails on the previous commit (seed 32).
- **Regression.** 104 Rust, 29 frontend and 6 checker tests, strict clippy, MATRIX_OK, both walkthroughs (REBUILT passed on the second attempt after the known flaky Fire menu step).
- **Next.** Owner: drop STEP + season + tags on the packaged app, export a route and a comparison through the native panels, open the normal library, run a first-time user through the lesson. Then a full `caffeinate -di python3 tests/desktop_run.py --benchmark-package work/draft14` if a measured G13 is wanted. Then the Windows installer on a real machine.
- **Disk.** Three merged worktrees under .claude/worktrees hold 4.2 GB of build output and can be removed by the owner.

## PRD review remediation · December 14–15

Evidence, commands and gate dispositions are in [ACCEPTANCE.md](ACCEPTANCE.md) under "PRD review remediation". Logs in evidence/remediation/. V1 is still not complete: G13 and G15 are open.

- **Where the previous session stopped.** It had run three frozen-kit REEFSCAPE rehearsals, added `supported_by`, relay transitions, declared shuttling, field properties, the fifth-level control path and preset equivalence (6255afa, 6ec426a), and was checking tube overlap in the third rehearsal's draft. Left uncommitted: a failing acceleration test, a flaky walkthrough menu step, the rehearsal tooling and no ledger updates.
- **Kickoff contract.** Rehearsal 3 was not qualifying: 43 seated tubes intersected and validation accepted them. Validation now rejects seats whose tube walls intersect (src/model.rs, `E_OVERLAP … seated piece intersects`). Rehearsal 4 on that frozen bundle installed a draft after one E_ID rejection in 21 minutes. Its documentation complaints went into kit/MECHANICS.md ("Easy to miss") and E_ROUTE/E_ORDER now state the cause. Rehearsal 5 on the final bundle was accepted on the first attempt in 15 minutes with zero engine edits. Both were verified independently (hashes, repeat ledgers, participation, clearance, removal). K01 is recorded as passed with owner review of the draft still required.
- **Rehearsal workspaces** are /tmp/fieldlab.Yi79KRuk (4) and /tmp/fieldlab.mvEXkV86 (5), archived without meshes under ignored work/night/run4-archive and run5-archive. /tmp does not survive a reboot. Nothing was installed in the owner's library.
- **Regression.** 90 Rust and 29 frontend tests, strict clippy, the cross-season matrix and both native walkthroughs pass on the final bundle. draft14 and study1 ledgers are unchanged. Legacy draft13 differs by the documented shuttle migration.
- **Tests corrected, not weakened.** The acceleration test now asserts the measured model (cap minus 0.06 g skid, mass independent) instead of an assumed cap × time. The fifth-level fixture moved its extra seat 0.165 m sideways because the old position overlapped the L1 seat and the new validation correctly rejected it. The assertion is unchanged.
- **Not changed on purpose.** tools/convert.py: any edit changes the converter identity and invalidates every cached field and installed package (E_STALE converter). `field-converter --help` still fails; the kit says to use prepare-field.
- **Open.** G13 numeric run, G15 remaining native panels and first-time-user pass, K03–K05 owner items, owner review of the independent draft, signing and notarization, Windows.
- **Next.** Owner reviews reefscape-2025-draft@draft-r1b against the manual figures (barge side, seat heights, cage foul margin), then decides whether bots should avoid non-collider penalty zones, which is the one bot policy gap both accepted rehearsals hit.

## December 14 entries

## REBUILT shooting pass · December 14

- Aim: auto-aim, turrets and shuttles keep the hood angle and dial exit speed down (`arc`, `ballistic` in src/sim.rs), tilting steeper close in, so the ball drops in at 15° or steeper. The full-speed lob is a fallback only. Bots stand off at most 2.6 m and fire with the same dialed speed. Measured on draft13 with an Overload-spec drum (9.3 m/s, ±3° spread, 3 lanes): 2.6 m from the hub 15/30 → 30/30, 3.0 m 30/30, 1.6 m 23/30.
- Turret shoot on the move: optional `equipment.shoot_on_move`. The turret aims independently and leads for robot velocity (damped flight-time solve). Builder checkbox for turret parts, on by default for the turret part. Human and bot turrets fire while driving.
- Shuttling: when a side's goal sits back in its own half (REBUILT hubs; not REEFSCAPE nets or the synthetic baskets), a robot more than 1 m past it lobs toward mid alliance zone instead. Human: hold shoot. Bots: whenever past the line with pieces.
- Intake rate: optional `profile.pickup_batch` (1–8). The builder "Intake rate" (up to 60/s) picks batch × interval exactly (60 = 3 every 0.05 s). Replaces the pickup time slider.
- REBUILT builder: Arm tab hidden in climb-only seasons, and applying keeps an arm only when a climber is fitted. No lift drawn in climb-only seasons.
- Simulate panel regrouped: Run setup, Robot (with scoring level card), Human players, Controller, Tools (telemetry, spawn, dislodge, correction).
- Drum lanes now stream instead of firing a volley: lanes take turns across each `fire_ticks` interval (25 ticks over 3 lanes → 8, 8, 9), same total rate. Single-lane timing unchanged.
- Re-pinned reference values after the aim change: draft4 Auto entries 20/20 → 31/30 (shift order follows), draft8 ranking [3,0] → [0,3], draft12 phase-ledger test seed 42 → 43 (42 now ties Auto). Sorting test accepts whole 5-point cycles. REBUILT and REEFSCAPE match evidence logs (matches13.jsonl, reef-study1.jsonl) predate this and will differ.
- Results: cargo fmt, strict clippy, full workspace tests (46 engine, 10 reefscape, 19 reference, 5 desktop, 1 unit), npm test 26, npm run build and tests/cli.sh passed. Not run: native walkthroughs, bundle, bundled-CLI match reproduction, in-app look.

## Owner feedback pass · December 14

- Gamepad: buttons are named by W3C standard-layout position (RT / R2, D-pad up…), shared by Xbox and PlayStation pads. New defaults RT shoot, LT intake, RB place, Y climb, LB drive-to-shoot, X dump, D-pad levels. Storage key moved to `fieldlab.controls.v2`, so old numeric maps reset once. Non-standard pads show raw numbers with a note.
- Driving frame matches the camera by default (Follow and stations alliance relative, First person robot relative, orbit/2D field relative), with a **Drive** menu in the view toolbar. The old Movement select was hidden inside a collapsed panel.
- Control bar and placement prompts are derived from season data and the driven robot (shoot needs targets, levels need socket groups, dump needs a held-closed source), showing pad names when a pad is ready. Keys 1–4 / D-pad pick socket levels, lowest first. Validation adds `E_CONTROLS` (more than 4 socket levels per side). kit/MECHANICS.md and AGENT_PROMPT.md tell the kickoff agent how actions map to controls.
- Drum shooters: optional `profile.lanes` (1–8) fires that many pieces side by side per volley. Builder shows Width for multi-lane parts (wide drum defaults to 3). Shot rate is total balls/s up to 35. Ticks are 0.01 s, so a 1-lane shooter snaps to 33.3 or 50. Capacity is now 1–200 in UI and validator. Unset lanes serialize exactly as before.
- REEFSCAPE visuals: arm robots with place get an elevator (outer stage, extending inner stage, carriage) that rises at the arm's travel speed to the engaged station or the driver's chosen level and carries the held piece. Presentation only.
- Auto editor: drag the robot ghost to set the start pose, click to add points, drag to move them. One compact row per point (x, y, heading °, m/s, wait s, action). Apply saves route and start together.
- Review follow-ups: README auto-aim text corrected (always on, no toggle, per owner decision; the review's manual-only option was not added). Results add **Alliance debits** so gross direct points and removals or penalties are separate. Import commit point documented in desktop/src/main.rs.
- Results: cargo fmt, strict clippy, `cargo test --release --locked --workspace --features reference,reefscape` (43 engine, 10 reefscape, 19 reference, 5 desktop, 1 unit), npm test 25, npm run build and tests/cli.sh passed. Not rerun: native walkthroughs, bundle, hands-on gamepad, 3D elevator look and auto drag in the real app. G06, G13 and G15 remain owner gates.

## Auto align and source links · December 14

- Auto align for pick-and-place: a human driver holding place with a piece is driven and turned onto the chosen slot, or the nearest open slot it pools with, within arm reach + 1 m (`station::align` in src/sim/station.rs). It never moves a robot whose pose is already on a station (shared `posed()` check, also used by `candidates()`), so a robot waiting for a slot to clear or a handoff to finish stays put. Placement itself still goes through the unchanged reach, facing, peg and obstruction checks. Always on, no toggle. HUD mode reads "Aligning". Bots and replays are unaffected.
- Source links open in the default browser through the `open_url` desktop command (http/https only, macOS `open`). If opening fails, such as in a plain browser dev build, the link is copied as before.
- New test `holding_place_auto_aligns_from_out_of_reach`. The pooled-trough removal test now releases place once both slots are filled, because holding it with a third piece would now align to the next open slot. Its assertions are unchanged.
- Results: cargo fmt, strict clippy, `cargo test --release --locked --workspace --features reference,reefscape` (42 engine, 9 reefscape, 19 reference, 5 desktop, 1 unit), npm test 24, npm run build and tests/cli.sh passed. Native walkthroughs and a hands-on gamepad check of auto align were not rerun.

## REEFSCAPE gameplay checkpoint · uncommitted, verified December 14

Working tree on 7e96a45. See [HANDOFF.md](HANDOFF.md) for the change inventory and [REEFSCAPE study](docs/REEFSCAPE.md) for setup, controls and approximations. Evidence in [evidence/reef14.log](evidence/reef14.log). Not committed; `tests/kickoff.py` therefore not rerun.

- Generic engine additions: hollow tubes, oriented sockets with per-phase values and groups, obstruction, elevated pickup, same-identity transfer to a source, rectangular openings, yawed blocks, RobotPhaseEnd, Dislodged, Climbed, Group and OpponentCounterAtLeast, and paused removal following manual 6.5.1 (branch credit restored on refill, trough lowest-first and reverse restore, Auto RP retained). No year checks in runtime code. kit/MECHANICS.md documents them.
- New tests: three removal cases in tests/reefscape.rs (pooled trough, blocked release, Auto branch removal across 10 slots with Teleop refill at the Auto value) and the desktop pause/stale-epoch guard. The native REEFSCAPE walkthrough now dislodges a real seated piece through the form.
- Controls menu: key and gamepad bindings moved from Simulate's inspector into a top-level **Controls** dialog with press-to-assign keys, readable names, conflict marking and discard. Verified by the REEFSCAPE walkthrough. Gamepad buttons still use number pickers.
- The hand-authored generator moved to tools/reefscape.py so the bundled kit does not contain a REEFSCAPE solution. It still reproduces study1 byte for byte.
- Results: cargo fmt, strict clippy, `cargo test --release --locked --workspace --features reference,reefscape` (41 engine, 9 reefscape, 19 reference, 5 desktop, 1 unit), npm test 15, npm run build, registration.mjs/.py, tests/cli.sh, tests/cube.py, tests/reef_registration.py (welded 22 aligned, AndyMark rejected) and validate-season on study1 all passed. Both native walkthroughs passed; REBUILT 182–195, 1,546 events, CLI replay matched. Packaged STEP import 18.5 s cold, 0.375 s cached. Bundled-CLI matches reproduce evidence/matches13.jsonl and evidence/reef-study1.jsonl exactly. Bundled schema equals kit/season.schema.json. reefscape-study@study1 is installed in ~/.fieldlab-frc.
- Still open: owner check that Projects → Refresh seasons → reefscape-study@study1 opens in the normal app (proven only in the isolated walkthrough), G06, G13, G15, K01 independent rehearsal and K02–K06 follow-ups.

The draft13 notes below describe the previous baseline.

**Runnable development build. V1 remains incomplete.** See README.md for setup and ACCEPTANCE.md for release decisions. The source directory initially contained five specifications and START_HERE.md, without Git history. This run initialized a local repository. No publish or deployment.

## Current release status · draft13

**12 of 15 original gates retain passing evidence.** G06 physical controller and G15 real picker and user walkthrough remain blocked. G13 failed previously and the new foreground attempt stopped at 10.5 s. The additional kickoff criteria remain separate. See [acceptance evidence](ACCEPTANCE.md), [readiness and remaining work](docs/READINESS.md) and the [kickoff runbook](docs/KICKOFF.md). Prior entries below are historical.

- Built the unsigned local app and installed rebuilt-fuel-study@draft13 beside prior revisions. Start from Home. Projects opens older revisions. Draft13 adds source evidence and alignment. The REBUILT reference ledgers at seeds 42, 43 and 42 match draft12.
- src/registration.rs and src/package.rs now share CAD/tag checks for field-only files, definitions, import, installation and edited desktop projects. Manifest v3 checks the expanded report and retains legacy readers. CLI smoke accepts exact event counts and outcome checks. No automatic engineering approval. Playability is a validation preflight, not proof of participation or manual completeness.
- tools/convert.py recovered the previously failing 24 REEFSCAPE faces. The welded layout fits, AndyMark fails. Field-only registration is proven for these files. Gameplay and the clean independent rehearsal remain blocked on oriented hollow pieces and physical placement/removal. Preserve work/reef locally. No downloaded assets in Git.
- Rust now separates Credited from Active, rejects impossible rule contexts, preserves unknown attribution through negation, requires a latch for attachment and identifies dynamic pieces explicitly. Overlapping targets resolve in declaration order. Remaining work includes navigation cache/claim tests, collision calibration and event-specific review.
- The desktop parks the original session during the lesson. Progress stores the step, not the temporary world on quit. Test a robot runs an isolated timed pair with identical seed, route and bots and one changed setting. Saved comparison v1 has one local slot, explicit replacement/export/deletion and a 32 MiB cap. Results separate positive direct credits from attempts and alliance totals. No batch optimization or hardware prediction. *(Superseded December 16 outside the lesson: Compare is now the multi-seed experiment workspace with a library of saved records; the one-slot pair remains only in the lesson. See the top entry.)*
- Remaining UX work includes real beginner timing, end-to-end scoring lessons with a user, compact-window keyboard review, broader unsaved-change protection, a consolidated manual sign-off workflow and source-linked smoke history. Advanced editors still share web/main.tsx. The renderer and authoritative Rust game remain shared.
- Benchmark diagnostics now count actual mesh draws, visibility/focus loss, dropped intervals, frame percentiles, max IPC and poll latency and per-match real-time factor. Finish foreground profiling, lower-quality preset, live speed feedback, payload/lock timing and process memory review before considering optimizations. Existing performance thresholds remain in force.
- Next priorities are the physical and native checklists, a dedicated uninterrupted foreground trial, then the unsupported second-season mechanics and an independent external-agent run. Budget and date do not waive release gates.

## Checkpoint ledger

| Checkpoint | Status and implementation | Evidence and remaining work |
|---|---|---|
| 0 Feasibility | Demonstrated. Tauri 2, Rust/Rapier 0.23.1, native Open CASCADE through tools/convert.py, bundled with PyInstaller. | Actual full field converted by development and app-bundled CLI. Tauri window launched on Apple Silicon. Desktop file chooser cold path still needs a walkthrough. |
| 1 Vertical slice | Demonstrated. src/physics.rs, sim.rs, main.rs, desktop/src/main.rs and web/Field.tsx. 100 Hz, stable slots, shared snapshots, pause, step, reset, launch and score. | Range bot scored 3 through a single pickup/release/entry. Native UI stepped to tick 1, ran and paused. Fixed stale Rapier contact after another slot removed a piece. |
| 2 Season contract | Partial. src/model.rs, package.rs and rules.rs. Versioned schema, WPILib layout, immutable hashed directories, shared preparation, cache and draft library. Kit includes prompt, catalog, examples and reference generator. | CLI integration and rejection cases passed. Spherical pieces only, fixed floor/perimeter, box obstacles and limited event vocabulary. Missing arbitrary timers, full semantic editor, review workflow and provenance. |
| 3 Robot and match | Partial. Physics impulses, simplified traction, COM, swerve/differential, timed intake, inventory, inherited launch velocity, placement, impulse climb. Six bots with clearance grid and local avoidance. Human, practice, sandbox, phase clocks, manual point corrections and event export. | Tests include real ramp traversal and clearance, contested pickup, climb reach, occupancy and rule audit. Transfer ticks and local driver remapping are implemented. No calibrated suspension or physical gamepad evidence. Bots can stall or crowd occupied stations. |
| 4 REBUILT | Partial. kit/rebuilt.py generates **rebuilt-fuel-study@draft13** using source hashes, 32 landmarks, regional/district thresholds, timed shifts and assessment, approximate climb and G407, full 504 IDs. | Draft12 adds tape width and early assessment at rest. Draft11 adds G403 and G420 contact checks and assessed climb credits to draft9 bots. Draft7 adds phase-aware over-wall throws to the draft5 tower and chute setup. Draft4 remains available for the frozen shift regression. Earlier draft1 and draft2 and a draft1 restart-test save remain local. |
| 5 Auto and results | Partial. Plan waypoint edit/drag/reorder, physical tracking, action flags, stall/timeout diagnostics, project and route files, score breakdown. | Wall and handoff regression passed. Visual edit, save, run, export and reload passed in the test WebView. Portable folders include assets. Named dialogs, full revision management and some lifecycle details remain. |
| 6 Release | Partial. arm64 .app, local CLI and converter resources, locks, notices and tests. | Sustained render test lost WebView samples. Regression matrix, notarization and redistribution clearance remain incomplete. Windows, REEFSCAPE and timed kickoff deferred per PRD. |

## Reproduction and measurement

MacBook environment reports Apple M4, 16 GiB, macOS 27.0.1 build 26A434, arm64. Rust 1.99.1, Node 24.18.0, Python 3.13, cadquery-ocp-novtk 7.9.3.1.1. Development artifacts under ignored work/, dist/ and target/. Use npm ci, npm run cad, npm run build, cargo build --release --locked --workspace and npm run bundle. The package is target/release/bundle/macos/Fieldlab FRC.app. The CLI and converter are in Contents/Resources. A Vite large-chunk warning remains.

- sh kit/fetch.sh reproduces source acquisition. FIRST AP242 export timestamp 2026-01-07T21:47:03Z. STEP SHA-256 2ad90e42f2c2db0fab5b22bb65aa0851089e414d568d4ebd127624fa230c7671. FIRST HTML last modified 2026-04-22 00:08:20 UTC, SHA-256 3e96b803b56fe88c6698ba1d2fc2ff2e253857071552a2f0446e753f0a46250a. WPILib v2026.2.2 welded SHA-256 315f71b1cfd7291a656f99fb4a8762d4fe4a31019a9784ec674119c0ea727f5a. Definition, cache and mesh hashes in evidence/manifest.json. Synthetic range SHA-256 28609b406dc6a57de2f9336f9d76d84082fa6243e2aebb4c55b8c9107571de26.
- occt-import-js 0.0.23 stopped at 369.20 s without output. Native STEPControl feasibility read and mesh 6.75 s excluding export. XCAF needed a finer retry for REV-21-2246. Final export reported zero missing faces. No second converter maintained.
- Development CLI prepare-field --step work/field.step --out work/prepared measured by /usr/bin/time -l took 14.98 s cold and 0.25 s warm. Bundled CLI with --out work/bundle-field took 19.50 s cold, 2,077,065,216 bytes reported maximum RSS, 0.25 s warm. Cache JSON compared byte-identical. Warm time includes source/output verification, excludes GPU upload. 6,186 parts, 3,968,042 vertices, 3,883,038 triangles. Bounds in meters (-11.2776, -4.572, -0.00502) to (11.2776, 6.2484, 3.05816) include areas outside the perimeter.
- sh kit/reference.sh verified registration using a half turn around Z and translation (8.2705, 4.0345, 0). Maximum nearest matching CAD vinyl centroid error 0.26533 mm for 32 tag IDs. This measures center registration only. Bundled CLI install-season --package work/draft4 succeeded.
- /usr/bin/time -l "$cli" smoke --package work/draft4 --events work/final-events.json with cli set to the bundled executable, seed 42. Six bots, 504 pieces, 16,600 ticks including two assessment periods. 3.07535 s simulation, tick p50 220 µs, p99 342 µs, zero ticks over 10 ms, process peak RSS 64,946,176 bytes. Draft score 73–46, 378 ledger entries. Seed 43 scored 47–47. A separate concurrent-build run had 13 overruns (evidence/reference.log). All are short headless runs. evidence/load.log is historical draft1, not current performance.
- The native development window loaded draft1, stepped, ran to tick 309 at 12–12, saved, quit and reloaded. A blank paused 3D view was fixed by redraw on resize/mesh completion and buffer preservation. Rechecked the full CAD and tags visually. Static CAD props were then filtered with exact part labels. The final UI additions and draft4 have CLI and automated coverage only.
- See README regression commands and evidence/*.log. Run the source-dependent tests explicitly with --features reference. A mistaken non-tie assumption in the reference test was replaced by asserting the observed 20–20 AUTO tie and exercising independent blue and red leader cases.

## Next work

Verify draft11 on a visible M4 window with a real controller. Repeat the sustained run with no concurrent work. Check camera visibility, sidebar resets, keyboard focus, shift changes and supply overrides. Then verify the bundled native file-selection path against a clean library, including failure, cancellation, cache refresh, alignment and repeated switching. Then improve the generic season contract and collision/scoring fidelity. Prioritize additional piece shapes, actual bumper and clearance geometry, sensor processing windows, return congestion, final climb assessment and automated/manual penalty separation. Test each against independent fixtures before updating the reference draft. Rerun the full matrix, gamepad checks and 30-minute target benchmark before considering release.

## Earlier verification

Implementation baseline b94849f. Final bundle SHA-256 values in evidence/arm64.log. cargo fmt --all -- --check, cargo clippy --release --workspace --features reference --all-targets -- -D warnings, cargo test --workspace --release --features reference (17 passed), npm test (4 passed), npm run bundle (typecheck, Vite and native build), sh tests/cli.sh and work/venv/bin/python tests/cube.py succeeded. App-bundled CLI rerun matched the seed 42 ledger and configuration. The agent then created seasons/slots.json and ran work/venv/bin/python tests/kickoff.py with no engine edits. Pickup at tick 59, scored 7 at tick 230, matching installed ledger. CLI fixture hash and commit evidence in evidence/arm64.log and kickoff.log. This additional exercise lives in the repository. Included in the subsequent draft5 rebuild.

Current limitations also include one quick-save slot plus project copies referencing installed assets, no complete revision CRUD, no continuous integration or sustained profiling harness. The final bundle was launched. Native automation became unavailable after the earlier window checks. Verify the final build visually before promoting it. Only G01 and G04 have passing evidence for their scoped criteria.

## Draft5 follow-up · checkpoints 2–4 and 6

Installed rebuilt-fuel-study@draft5 and launched a fresh 80.12 MiB arm64 app instance. Prior installations and project.json remain untouched. The app attempts the newest installation by directory modification time, falling back to the synthetic range on failure. See README for Drive now, assisted firing, practice phases and gate controls. New source state lives in src/sim/source.rs and is consumed by both renderers and the CLI. Geometry uses simplified GE-265xx and GE-260xx measurements from the pinned assembly. Human-player figures are visual markers. G402 and G425 chute entry is modeled with estimated velocity and 25-tick intervals. No corral, lower return, throwing, storage enforcement, articulated gate or precise tower gussets. Manual adjudication still needed.

Ran sh kit/reference.sh, target/release/frc-sim install-season --package work/draft5, sh tests/cli.sh, cargo fmt --all -- --check, cargo test --release --workspace --features reference, cargo clippy --workspace --release --all-targets --features reference -- -D warnings, npm test and npm run bundle. All succeeded. Vite still flags chunk size. Definition SHA-256 5d8ce9d4de987a1474287204c68c6f08ee6ba2b71780d74cc2576ba9f2dddba9. Bundled frc-sim smoke --package ~/.fieldlab-frc/rebuilt-fuel-study@draft5 --seed 42 --events work/final5-events.json reproduced the development ledger. See evidence/draft5.json and draft5.log. Native visual checks are still pending. No additional release gates closed.

## Draft7 follow-up · checkpoints 2–4 and 6

Built on the in-progress local Rust supply and aim work. Installed rebuilt-fuel-study@draft7 and launched the rebuilt 80.25 MiB macOS bundle. The new definition uses all six FE-00012 acrylic centers from the pinned STEP for driver station lateral positions. Draft4 and draft5 remain reproducible. The uninstalled draft6 experiment remains in work/. Definition SHA-256 4ff81a94d8f1c45bbe7039b3d78c23d786a1d7dd3fcfa150a90337e1df145ff3.

- Rust owns phase-aware throws, stock, mode changes, aim and field/alliance/robot input transforms. The updated keyboard mapping and live controls are in README. Optional auto_aim is saved per robot and applies to human shooting. No moving-target lead. Throws are estimated with seeded spread and a four-second cadence. A dump consumes the same reserve. No lower exchange or replenishment yet.
- web/camera.ts and Field.tsx use the displayed snapshot for first person, follow and six driver views. Eye height, inset and framing are approximate. Follow now tracks from a fixed alliance direction with eased translation. Field structures can still obscure the robot. The spawn and seed forms had duplicate sibling keys. They now use separate keys and the spawn panel defaults closed.
- Passed sh kit/reference.sh, cargo fmt --all -- --check, cargo test --workspace --features reference --release, cargo clippy --workspace --all-targets --features reference --release -- -D warnings, npm test, sh tests/cli.sh and npm run bundle. Vite large chunk warning remains. Bundled frc-sim install-season --package work/draft7 and smoke --package ~/.fieldlab-frc/rebuilt-fuel-study@draft7 --seed 42 --events work/installed7-events.json succeeded. See evidence/draft7.json and draft7.log. No change in release gates.

## Follow camera adjustment

Reviewed the supplied recording. Updated web/camera.ts and web/Field.tsx to keep the downfield heading stable through turns, aim slightly ahead of the robot, damp motion over bumps and cut away the near wall. Framing is estimated from the recording. No simulation or season changes. npm test passed seven tests and npm run bundle built the arm64 app. Launched a fresh instance. Verify sight lines near towers and the net during the native walkthrough.

## Overnight checkpoints 0, 2 and 6

Packaged WebView now supports startup import through --import-step FIELD.step SEASON.json TAGS.json. Native dialog and supplied paths use the same Rust import worker. npm run bundle and tests/desktop_run.py with isolated HOME completed cold import, session poll, restart and cache reuse. See evidence/desktop-import.log and G02. Three gates now have passing evidence (G01, G02, G04). The --benchmark ID@revision desktop mode uses normal input polling and actual render callbacks. Tests issue no gameplay inputs. Record each run independently of later code edits.

## Validation and alignment

Added src/validation.rs, package manifest v2 with verified validation.json and v1 read compatibility, shared CLI/desktop report, Season export and result coverage. Both views consume one normalized tag pose. tests/registration.mjs checks actual numbered CAD sheets with the pinned welded layout. Ran node tests/registration.mjs, cargo build --release, sh tests/cli.sh, npm run build, npm test, cargo test --workspace --release --features reference and strict workspace release Clippy. All passed (25 Rust and seven frontend tests). Native final export and overlay walkthrough outstanding.

## Draft8 scoring and load checks

Work/draft8 uses new optional generic mechanics for sensor transit, activation grace, regular polygon targets, seeded outlets, oriented release overlaps, and deferred station assessment. Reference calibration uses manual 5.4, 6.5, G407 and CAD GE-26318/26404. The 30-tick sensor delay, outlet velocity, net plane and chassis/attachment proxy require review. cargo test --workspace --release --features reference passed 30 tests, npm test seven, strict Clippy, build, CLI and registration passed. The stronger tests/matches.py audit showed no actions from the second robot on either side for seed 42 (evidence/participation8-failure.jsonl). Investigate clearance before claiming G08. Earlier desktop benchmark attempts failed to transition via the WebView. The new benchmark uses the Rust worker to restart and counts only actual WebView intervals.


## Checkpoints 2–5 · draft9

- Generated using sh kit/reference.sh. Definition SHA-256 7ea52ef0c3b80b0cbabad0769e68b1b31ebadf4dbcf9659b68d9fd2eca1a44ea. Older regression packages remain immutable. src/sim/bot.rs adds opt-in roles, seeded steering error, reaction timing, speed caps, alternative firing poses and teammate coordination. Station attachments now resist swing with bounded torque. The synthetic blocked-piece case verifies recovery to a different pickup. Draft9 results are simulations with the documented draft8 approximations.
- cargo fmt --check --all, cargo clippy --workspace --release --all-targets --features reference -- -D warnings, cargo test --release --workspace --features reference (34 tests including subprocess restart), sh tests/cli.sh and node tests/registration.mjs passed. python3 tests/matches.py work/draft9 produced evidence/matches9.jsonl. Both alliances climbed and all slots acquired and scored on seeds 42 and 43. Repeated 42 ledger matched.
- Restart testing exposed last-digit drift when decoding JSON comparison values. Enabled serde_json float_roundtrip. A separate desktop test process now reopens the complete edited project, compares tags and config, checks one live tick and tests failed loads in isolation. Single-step also neutralizes stale input.
- Robot setup exposes the optional policy. Season edits use web/FieldEditor.tsx, web/fieldEdit.ts and both renderers. Choose an object, edit numeric values or click in 2D, preview a marker and validate through Rust. Installed tags remain read-only. Existing objects only, use JSON for additions. npm test (9) and npm run build passed. Native walkthrough remains pending.


## Checkpoint 2 · multiple piece types

Added extra_pieces, allowed_pieces, preload_type, source/target/placement piece_type and PieceType rule condition. One Rust lifecycle covers all spherical types with distinct material and size. Mixed type snapshots drive instanced 3D and canvas, sandbox spawning and field edits. Synthetic seasons/sorting.json SHA-256 bb1d825b26596b0c9f810e1f92a68bda2a677dbd2689aeaaf9945eb3550c2876 scores five through a typed pickup, release, entry, bonus and return. cargo test --release --workspace --features reference (37), strict Clippy, npm run build, sh tests/cli.sh passed. No non-spherical interactions yet.

## Checkpoint 3 · driver bindings

web/controls.ts and BindingsEditor.tsx support persisted keys, buttons, axes and deadzone with duplicate detection. Input clears on blur, hidden document or disconnect. Requested default keys remain. npm test (11) and npm run build passed. No physical gamepad was used.

## Checkpoint 3 · configurable mechanisms

Robot equipment, per-piece transfer timing, deterministic spread, intake edges and width, enabled actions and telemetry are implemented in src/model.rs, sim.rs, station.rs and both views. No second simulation. Controller availability and conflicting routes are validated. cargo test --workspace --release --features reference passed 39 tests. npm test passed 11, production build, strict Clippy and CLI integration passed.


## Checkpoint 6 · native integration

Draft8 sustained run ended after eight identical matches. Render callbacks and eventually WebView polls stopped, so G13 failed. See evidence/desktop-benchmark.log. The desktop walkthrough build exercises React controls and real Rust state under a temporary HOME. Corrected quick-save numeric serialization to match result exports. Run npm run build, cargo build --release -p desktop --features walkthrough, then python3 tests/walkthrough.py. Production builds omit the harness.

## Checkpoints 2 and 5 · portable projects

desktop/src/portable.rs adds versioned folder export and import, using fixed filenames and the shared package checker. Synthetic and installed projects round-trip. npm run build, cargo test --release -p desktop --features reference (3 tests), cargo clippy --release --workspace --all-targets --all-features -- -D warnings passed. Native folder picker not manually tested.

## Checkpoint 4 · draft10

Generic post-step RobotEnter, OpponentContact and OpponentInteraction triggers and OpponentTouching predicate. Reference package SHA-256 of season.json fbb71a5b7baa218f67f0e05ef53dac7745d96738587561fa06a5e9e97209ee8f. sh kit/reference.sh, cargo test --release --test engine (31 tests), cargo test --release --features reference --test reference contact (2), strict workspace Clippy and python3 tests/matches.py work/draft10 passed. G403 midplane and G420 structure proximity use actual collision geometry, with documented limitations on tape, bumper representation and contact interruptions. G420 off-ground credit pending.


## Checkpoint 4 · draft11

Reference season.json SHA-256 0c7f4308fbb267ed6b643b3d72b232c5e426b399c2a00b216fd3e471468a82f3. Added contact-triggered deferred climb credit using named station data, rotated chassis height and active attachments. A synthetic protected lift and an isolated interaction on reference geometry each credit the assigned level once. G420 uses a 10 mm clearance tolerance. sh kit/reference.sh, python3 tests/matches.py work/draft11, sh tests/cli.sh and node tests/registration.mjs passed. See evidence/matches11.jsonl.

## Checkpoints 2 and 5 · named setups

desktop/src/library.rs and web/ProjectShelf.tsx support newest-first local project copies, confirmed replacement and deletion, and an immutable new revision from applied edits. cargo test --release -p desktop --features reference passed all three top-level tests including subprocess create, duplicate rejection, revision creation, load, replace and delete in an isolated library. npm run build passed.

## Checkpoint 6 · draft11 release checks

Installed rebuilt-fuel-study@draft11 from the new 81.01 MiB macOS arm64 application. The packaged CLI produced the seed 42 ledger in evidence/packaged11.log (8.11 s during concurrent compilation, 15 ticks above 10 ms). The 2D animation loop now persists across snapshots. 3D visibility changes preserve the WebGL scene, orbit and lazily loaded mesh. View changes redraw on demand. The walkthrough stalled in background WebViews. The isolated walkthrough feature now disables WebKit background throttling for its own window. No such override in production or performance measurement. Rerun passed, see evidence/walkthrough11.log.

cargo fmt --all -- --check, cargo clippy --workspace --release --all-targets --all-features -- -D warnings, cargo test --release --workspace --features reference (46 top-level tests), npm test (11), work/venv/bin/python tests/cube.py, sh tests/cli.sh, node tests/registration.mjs and npm run bundle passed. Selected command output in evidence/regression11.log. Vite chunk-size warning persists. Production bundle was built before the test-only throttling change. G06, G09, G13, G14 and G15 remain open.

## Packaged import recovery · December 14

Explicit --import-step launches now keep WebKit active so the result opens after native conversion even if the window backgrounds. Normal play and benchmark mode retain platform defaults. tests/desktop_run.py now catches a missing acknowledgement after 30 seconds. npm run bundle and caffeinate -di python3 tests/desktop_run.py passed on M4. evidence/desktop-import11.log shows 24.244 s cold (2,194,464 KiB peak), 0.925 s restart, 2.863 s cached. evidence/final-arm64.log records hashes and the installed draft11 bundled CLI smoke --seed 42, 4.457 s and zero overruns. cargo test --locked --release --workspace --features reference, cargo clippy --release --locked --workspace --all-features --all-targets -- -D warnings and npm test passed (evidence/verify11.log). Next priorities are the remaining rule and workflow tests and sustained visible rendering.

## Regression matrix · December 14

- work/venv/bin/python tests/kickoff.py passed in 6.726 s against the bundled CLI. The synthetic slots season picked up at tick 59 and placed at tick 230 for 7 points. The source tree was unchanged before and after (evidence/kickoff11.log).
- tests/engine.rs adds paired high/low center-of-mass impacts, grip-limited acceleration and speed, simultaneous descending entries on a phase boundary, and a full hopper test that checks second differences during free flight. Same locked release test and lint commands as above, plus cargo fmt --all -- --check and npm run build. All 53 Rust tests and 11 frontend tests passed, see evidence/matrix11.log. Production JS chunk size warning remains.
- tests/desktop_run.py now checks sustained elapsed-time rates and peak RSS via tests/performance.py. Running python3 tests/performance.py evidence/desktop-benchmark.log correctly exits nonzero on the saved draft8 run, with missing samples in both views. The 30-minute visible test is still required.

Draft11 ranking threshold regression in tests/reference.rs checks the pinned Regional / District Events profile (section 6.5.3) at 99, 100, 359 and 360 entries and 49 and 50 tower points. The final matrix run also passed node tests/registration.mjs, sh tests/cli.sh and work/venv/bin/python tests/cube.py.

## Full desktop match and replay · December 14

cargo build --release -p desktop --features walkthrough followed by caffeinate -di python3 tests/walkthrough.py passed. The isolated WebView edited six masses (53–58 kg), saved a route, ran the complete draft11 match and exported results. It reopened an identical project, exercised named save/delete, both overlays and live cameras, and reset. The first long run reached final but the test matched CSS-transformed text incorrectly. The corrected test checks the actual heading and logs progress. evidence/full-walkthrough11.log records Fire at tick 105, final at tick 16,600, 180–200 and all 1,562 events identical to the independent CLI replay. The 2× request ran slowly while backgrounded. This is functional evidence only. Normal packaged app unchanged since the import recovery build.

10 of 15 gates passed. Next focus on the visible sustained rendering run and physical controller, then early end-of-match tower assessment when all robots rest, rule fidelity, native picker workflows and remaining regression coverage.

## Draft12 implementation · December 14

- src/model.rs, src/sim.rs and kit/season.schema.json add optional Coast-phase assess_at_rest. Net Rapier translation and angular travel avoid interpreting support impulse jitter as motion. Five consecutive ticks under 0.02 m/s and 0.05 rad/s are estimates chosen in kit/rebuilt.py. Sensors and phase time continue after early station credit. The generator includes the far edge of the 2-inch tape. kit/reference.sh reproduces draft11 byte-for-byte before importing draft12. SHA-256 dd2c4d3c35a67c01d6e0289a2f084ba30a1d4eec001f35d9a1cc7e2d828db683.
- A new physical test found autonomous lifts could pull a robot outside its waypoint tolerance before completing. An engaged climb now holds through the programmed wait, with reach, latch and phase rules enforced as before. The failing test now earns 15 at tick 2,000 and verifies the opposing fuel entry controls shift activation.
- web/controls.ts and web/main.tsx show gamepad detection, raw axes, pressed buttons and missing mappings. Reconnect and focus return require neutral controls. The simulated disconnect tests passed. tests/walkthrough.js and desktop/src/main.rs now cover project files, portable folders and route files in the isolated UI run.
- See ACCEPTANCE.md draft12 for exact commands and evidence. The final packaged desktop c0a6d6b2 bundled CLI installed draft12 alongside immutable prior season revisions. The current local package is unsigned. The JS chunk-size warning remains. Next run the visible performance test in README.md, test a physical controller and walk through native file selection, cancellation, editing and input focus with both drive types.

G04/G14 · work/venv/bin/python tests/kickoff.py passed on commit 8f82c08 in 6.887 s using the final bundled CLI. The independent synthetic season scored seven via pickup and placement with unchanged sources. See evidence/kickoff12.log.

## Season generation repair · December 18

Cause: an outside agent's CRESCENDO draft (crescendo-2024@draft-r10) had sphere NOTES, 107 static CAD NOTES left on the field, a gray unnamed mesh, dummy targets used as timers, robots missing mechanisms, and a 2024 famous robot shown over the weight limit.

- tools/convert.py keeps occurrence names when an export names every product `0` (Onshape) and records each part's color. The Crescendo STEP gives 254 names (`Note` 101, `High Note` 6) instead of `0` for all 3017 parts. The 3D view tints the mesh by part, opens imported fields with CAD on and ghosts the colliders (src/package.rs `mesh_tints`, web/Field.tsx `cadColors`).
- Targets accept tube pieces; a ring is a short tube. Pieces take `color`. Targets, stations and sources take `label`, shown instead of ids. `Transition` takes a `Counter` change, a delayed counter set, so timers need no dummy objects. Schema regenerated.
- `smoke` prints `controls` (driver actions per default robot) and `final` (where each robot ended). Block, profile, station, source, target and events-file errors now say what the limit is.
- Weight: an estimated weight and the limit check use the same bumper and battery masses, a famous robot is held to the limit of the season it played, and the builder header shows weight without bumpers and battery.
- A CLI or app run from the checkout uses the live kit and tools/convert.py; target/release kept a stale kit and converter from the last bundle. The saved season kit holds only AGENT_PROMPT.md, MECHANICS.md and season.schema.json.
- kit/AGENT_PROMPT.md and kit/MECHANICS.md require real piece shapes and colors, hiding every CAD piece by name with a count, colliders from named parts, labels, counter timers, and every default robot able to do every ordinary scoring action.
- tests/look.py with tests/look.js or tests/look-match.js captures the 2D and 3D field of any package in the isolated walkthrough window (works with the screen locked). tests/walkthrough.js was stale against the Frame tab weight field and the removed tick readout and is repaired.

Verification. Two Opus agents given only the saved kit and official files produced work/night/runs/crescendo/export/crescendo-2024@r7 (ring NOTES #E87108, `Note` and `High Note` hidden, 12 counter transitions, no dummy targets, all six robots Intake/Shoot/Place/Climb; 12 seeds blue 40–75, red 39–69) and work/night/runs/rebuilt/export/rebuilt-2026-draft@r4 (456 CAD FUEL hidden, 32 tags at 0.265 mm, 296–371 per alliance). Both predate `label`. Their friction logs drove the error text and MECHANICS additions. cargo fmt --check, strict clippy, cargo test --release --locked --workspace --features reference --no-fail-fast (23 binaries ok), npm test (716), npm run build, sh tests/cli.sh, node tests/registration.mjs and python3 tests/walkthrough.py (WALK PASS, CLI replay matched) passed. tests/experiment.rs `a_first_driver_field…` moved from seed 1 to seed 4: it already failed before this work, since auto routes aim themselves.

Open: TRAP is credited to any robot that climbs holding a NOTE (no per-robot condition or counter); bots send one END GAME climber per alliance on REBUILT; zones are axis-aligned boxes; the blue block and tape in the Crescendo CAD are one unnamed compound and cannot be hidden separately. Captures were made headless; nobody has looked at the result on a visible screen yet.

Final run from the finished kit: work/night/runs/final/export/crescendo-2024@draft-r9, installed as ~/.fieldlab-frc/crescendo-2024@draft-r9 beside the earlier draft-r10 (r9 is the newer one). Ring NOTES, both CAD piece names hidden, every target, station and source labeled, 15 counter transitions, all six robots Intake/Shoot/Place/Climb; 14 seeds blue 36–93, red 44–95. Its author worked around three things now documented or fixed: 30 single-use AMP stations per alliance (a collect-only `transfer_to` source may now have no phases), per-alliance NOTE types because either alliance can take an open source's pieces, and a 5 s contact-foul debounce. Its G424 contact foul fires 26 times in 14 seeds and grants ENSEMBLE, so bot-match ranking points for that season are not reliable. TRAP is Unsupported and not required.

## Engine gaps and alliance bias · December 18 (later)

- Stations take `from_climb` (a Place station only a robot latched on a listed Climb station can use: TRAP), sources take `reserved` (only their alliance collects a released piece), `bot_avoid` accepts OpponentContact and OpponentInteraction penalty rules with a zone, and `smoke` prints `fouls`, the count per penalty rule. Tests in tests/engine.rs; kit docs and schema updated.
- Auto aim and Auto align have no switches in the app; both are on with their mechanism, and a robot saved with one off gets it back when driven or applied.
- Alliance bias. A fresh Opus run (work/night/runs/gaps/export/crescendo-2024@r2, valid, uses `from_climb`, one reusable AMP per alliance and six `bot_avoid` entries; 48 minutes) reported blue winning 9 of 10. Measured on that exactly mirrored season: blue ahead by 4.5 ± 2.1 points over 80 seeds, and by 7.8 ± 1.7 with red listed first, so not list order. Level without driver profiles and level without `congestion_awareness`. Cause: the profiled bots' separation push always turned the same rotational way. It now turns away from the side the other robot is on (`swerve` in src/sim/driver.rs, unit test for the mirror property). After: 80 seeds −2.8 ± 1.6, a further 160 seeds −0.5 ± 1.0 (blue 75 wins, red 80), mean scores unchanged at about 53. No existing test moved.
- Open from that run's report, not yet addressed: contact rules re-arm after one tick apart (the agent built its own 3 s debounce); a pushed bot still takes zone fouls (g423 43 and g424b 37 times in 160 matches); a bot holding at a sealed lane is not reported; several validation errors list every constraint instead of the failed one; `Out` events are always logged for side 0; the non-profiled separation push keeps the fixed turn; `reserved` was not used by the agent. The agent's own explanation of the bias (robot list order) was wrong.
- Fouls. Rules take `rearm` (ticks the condition must stay false before the same robot can trigger a RobotEnter or opponent-contact rule again; default 1), so a season no longer builds a debounce from counters. A bot's final drive command is clipped by `Grid::keep_out` so it does not steer from outside a `bot_avoid` zone into it (authored routes exempt). On the gaps r2 season over seeds 301 to 460: g423 43 to 38, g424b 37 to 31, scores and balance unchanged (−0.8 ± 1.0). A probe of 40 seeds classed the 21 remaining fouls: 17 entered the band within 1.3 m of another robot (contact or a contested piece at the zone edge), 2 entered alone while driving to a climb, 1 was inside before the zone closed, 1 other. So what is left is mostly jostling at the edge, about one zone foul every two matches, and `smoke` now shows it in `fouls`.
- Generation speed. `frc-sim seeds` plays up to 64 seeds in parallel with a summary (13 matches in 25 s, about 100 s serially); `validate-season --definition` reports `robot_limits` measurements; the prompt no longer asks for illegal-robot proofs or a fire and no-fire case for every foul. A clean run given only the app's prompt text and the file locations (work/night/runs/clean/export/crescendo-2024@r4, valid) took 44 minutes against 45 before: no gain. CLI calls fell from 121 to 33, so the time is the model reading the manual (15 minutes before its first registration check) and writing the audit, not the tools. Unprompted, that run used `from_climb` (six TRAP stations), `reserved` on both sources, `rearm` on every foul rule, six `bot_avoid` entries, one reusable AMP per alliance, ring NOTES with color, labels on all 20 stations and driver profiles on all robots. Its open items: G420 pin never fired in two hand-built cases (unverified whether engine or setup), one bot drew 6 stage fouls in 13 matches leaving the zone as endgame starts, tags 11 to 16 excluded from registration (24 to 27 mm, 9 degrees off). Earlier runs today were given report questions naming the new features, so only this run shows what the kit prompt alone produces.

## Driving, shooting and bots · December 18 (night)

Owner report on the original crescendo-2024@draft-r10: driven shots miss, bots sit, jam and wander, controls are generic. Measured on the clean run's r4 with scripted human input and bot-only matches, then fixed in the engine:
- Driven auto aim now leads for chassis velocity (`ballistic` with drift) and feeds the bearing sweep into the turn command, so it fires while the robot drives past a goal. Strafing shots that fired scored about 40% before and nearly all after (36 spots, 6 seeds each). Test `a_driver_holding_shoot_scores_while_strafing` fails on the old code.
- Auto align engages within arm reach + 3 m (was + 1 m), approaches a station within reach of a field wall square to that wall (`station::approach`), keeps a human placement going through a nudge of 0.15 m, and teammate bots neither take the station nor stand within 2 m of it while the driver holds place. Amp placement with five bots on the field: 30 to 40% of attempts within 6 s before, 97% after.
- Bots: `arm.place_ticks` separates placement time from climb time; a socketless Place station is claimed by the nearest teammate and others that can shoot do so; bots use the same wall-square approach. On r4 with `place_ticks` 50: time standing in Place mode fell from about 30% of teleop to about 1%, mean alliance score rose from 51 to 79, 64 seeds balanced (−0.1 ± 1.8), no idle robots.
- The control hints are named from the season's labels (web/controlNames.ts): "shoot at Speaker", "place in Amp, or Trap while climbing".
- Human player figures are drawn outside the nearest wall (web/Field.tsx `humanPlayerStand`); a source without a feed direction had put one on the carpet.
- Installed ~/.fieldlab-frc/crescendo-2024@r5: the clean run's r4 with `place_ticks` 50 on every robot, re-imported with the CLI (a hand correction of one field, not a fresh generation). App bundle rebuilt after `python3 tests/walkthrough.py` passed (CLI replay matched). Headless captures in work/night/look-r5.
- Not done: season-declared driver or human-player actions (Amplify, Co-op, High Note throw are automatic rules in r5); bindings editor still shows generic action names; nothing viewed on a visible screen; draft-r10 and draft-r9 are still installed beside r5.
- Season buttons. `buttons` (id, side, label) with `Trigger::Button` and `Condition::Button`: a human-player action a rule acts on. The game presses a button whenever a press would do something unless a person takes it over (`Game::press`, `Game::button_mode`; desktop ops `press`, `button_mode`; Human players panel). Snapshot `buttons` gives `auto` and `ready`. Engine test `a_season_button_is_pressed_by_the_game_or_left_to_the_human_player`; kit and schema updated. No keyboard or gamepad binding yet.
- Installed ~/.fieldlab-frc/crescendo-2024@r6: r5 with Amplify and Co-op as buttons per alliance (hand conversion of the automatic rules; `coop_*` and `amplify_*` now `on: Button`). 32 seeds: 79.8 to 80.5, Co-op pressed once and Amplify about 2.2 times per alliance per match, no idle robots, repeat identical. Walkthrough passed and the bundle was rebuilt after these changes; the panel shows both buttons in a headless capture (work/night/look-r6).
