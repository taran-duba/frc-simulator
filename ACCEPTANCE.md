# V1 release acceptance — 15 confirmed gates

All gates below were explicitly confirmed by the owner. Partial runs documented below. NOT RUN means full acceptance has not been attempted. Replace status with PASS, FAIL or BLOCKED plus actual command, fixture/build/OS details and artifact/log location. A test written but never run is not evidence. Record physical hardware tests separately where an agent cannot access the device. Do not waive gates without the owner's explicit decision.

| ID | Confirmed gate | Required evidence | Status |
|---|---|---|---|
| G01 | Desktop application builds and launches on Apple Silicon. | Release macOS arm64 build/package, launch and functional UI smoke on physical Mac | PASS · arm64 build and window smoke |
| G02 | Official REBUILT STEP assembly imports without external conversion. | Actual unmodified official STEP hash/revision; cold import through app, cached reload; real output and timings | PASS · packaged WebView import, cold and warm, restart |
| G03 | AprilTag positions and field geometry are correctly aligned. | Official layout variant; dimension/landmark checks; tag ID/pose overlay in both views and transform tests | PASS · 32 landmarks and native overlays |
| G04 | A season can be imported through external AI and CLI without source code changes for supported mechanics. | Local agent workflow transcript/commands, package and validation/smoke evidence, before/after git diff showing no engine changes | PASS · synthetic supported mechanics |
| G05 | Imported seasons, robots and autonomous routines persist across application restarts. | Save, quit, relaunch, reload; values/reference equality and corrupted-input behavior | PASS · isolated desktop command processes and packaged season restart |
| G06 | Users can create and physically drive configurable robot archetypes. | Two different profiles (swerve/differential), keyboard and real gamepad tests, actual physics movement and input neutralization | BLOCKED · physical gamepad |
| G07 | Both 2D and 3D views accurately represent the same simulation state. | Shared snapshot/tick tests, pose/tag/score consistency, switching view while running and after reset | PASS · shared snapshots and live view switching |
| G08 | Six robots can complete an entire REBUILT match. | Official field and full piece load, six active slots, full match timing, results and no crash | PASS · draft9 full match participation, rules assessed separately under G09 |
| G09 | Scoring, hub activation and match timing pass rule validation tests. | Version-pinned official rule cases, active/inactive goals, AUTO fuel tie/non-tie, all shift boundaries and final scoring, climb/penalties | FAIL · assessment and penalty gaps |
| G10 | Autonomous routines execute through physics rather than teleportation. | Visual waypoint author/save/run, constrained motion, mechanism actions, collision interruption, phase cancellation | PASS · native editor and constrained Rust execution |
| G11 | Bots acquire pieces, score and respond to changing match states. | Multiple deterministic seeds, acquisition/score events, active/inactive objective changes and stuck recovery | PASS · two full seeds and synthetic recovery |
| G12 | Unsupported game rules are explicitly reported. | Coverage view and exported report with source refs, severity and limitations; unsupported mandatory mechanics block verified play | PASS · native coverage and isolated export |
| G13 | Performance benchmarks recorded on target hardware. | M4 Air release build, full fixture, OS/RAM, 30-min repeated match run, render/tick/memory and cold/warm CAD metrics; minimum thresholds from PRD | FAIL · sustained run lost render samples |
| G14 | Automated regression tests pass. | Exact commands, versions, counts and logs for Rust/frontend/integration/reference rule tests; no skipped mandatory tests | FAIL · required suite incomplete |
| G15 | No nonfunctional buttons, fake data or placeholder implementations. | UI walkthrough each required workflow, controls backed by real state, no fake official assets/statistics, known limitations explicitly marked | BLOCKED · walkthrough pending |

## Minimum regression matrix

- Unit/schema: malformed JSON, unknown actions, bad references/IDs, invalid dimensions/units, quaternion, unsupported version, unsafe bundle path, stale cache, invalid role and invalid robot configuration.
- Geometry: known cube conversion plus actual full field, CAD scale/orientation, WPILib-to-renderer pose/rotation round-trip, tag alignment, zone direction, collider debug overlay, ramp traversal and low-clearance rejection.
- Physics: acceleration and top speed, nonholonomic differential, traction approximation, robot/game-piece collisions, gravity/launch flight, tipping/COM, no gameplay transform overrides; intake contention and capacity, piece conservation/return, double-score prevention, placement occupancy and climb eligibility.
- Rules: fixed ticks independent of FPS; pause/step/reset; phase boundary, simultaneous entry and ordering; both alliances' AUTO fuel outcome and tie seeds; active/inactive score, correct counters independent of climb, end-of-period official scoring semantics, ranking event profile, manual adjustment audit.
- Controllers: keyboard/gamepad neutralization, auto follow/headings/actions/timeout/collision/phase transition, bot recovery and dynamic goal selection; all use same actuator interface.
- Persistence/import: restart and reload, source revision and hashes, cancel import, corrupt/oversized file, duplicate revision, invalid draft does not replace working season, CLI and UI use same import implementation. No network during gameplay.
- End-to-end: new project -> season import -> configure six slots -> create auto -> run full match -> results export -> reopen. Synthetic season fixture additionally verifies generic mechanics without changing engine; historical REEFSCAPE full import before kickoff.
- Determinism: same fixture/config/seed/input on same machine reproduces rule ledger and score; document physics tolerance where needed. Record build/fixture hashes. No claim of bitwise Windows/macOS equivalence.

## Performance evidence template

Record hardware, RAM, OS, graphics preset, build commit, converter version, field STEP hash, game piece count, seed, dt, render method, and test duration. Use release builds; report cold import time and peak conversion memory separately from gameplay RSS; cached load; FPS median and low percentile; physics tick distribution and overruns; 30-minute sustained run, resets and crashes. Compare to PRD table. If environment lacks target hardware, mark G13 BLOCKED and provide commands for owner to run. Do not extrapolate a pass from CI or a reduced-size test scene.

## Pre-kickoff gates (after macOS V1)

- Windows build/install, controller and real STEP import; regression parity and documented limitations.
- REEFSCAPE independent import without core changes for supported mechanics, with placement tests; rerun REBUILT.
- Timed mock kickoff with external coding agent, no routine interaction, first playable draft target and documented human review.
- Resolve critical unsupported rules, calibrate representative motion and mechanism estimates, verify offline use and backup/export.

## Evidence · December 13, 2026

Implementation b94849f on Apple M4 arm64 with 16 GiB, macOS 27.0.1. See STATUS.md for source hashes and build details. All paths below are relative to evidence/. PASS applies to the specific test in the table. FAIL includes known missing functionality even when existing tests are green. BLOCKED indicates required evidence was unavailable in this run.

- **G01** · npm run bundle and open "target/release/bundle/macos/Fieldlab FRC.app". Native smoke on the earlier arm64 bundle showed Canvas, tick 0 → 1, imported draft1, run, pause at 309 with both scores 12, step to 310, quit, restart and saved project load. Blank paused 3D viewport corrected and full CAD subsequently observed with tag overlays. Final 79.96 MiB bundle launched with arm64 app, CLI and native converter. See build.log and arm64.log. Full final-build interaction regression pending.
- **G02–03** · bundle-cold.log, bundle-warm.log, manifest.json, reference.log, cube.log. Bundled CLI read the original FIRST STEP in 19.50 s, cache 0.25 s, 6,186 parts, 3,883,038 triangles. work/venv/bin/python tests/cube.py returned 1 m bounds and 12 triangles. Draft4 removes 456 static prop meshes during rendering. XCAF registration matched 32 WPILib vinyl centers within 0.266 mm. Need native dialog cold import, cancel and reload test plus independent tag normal and overlay checks in both views.
- **G04** · After freezing the engine, the coding agent authored seasons/slots.json and ran work/venv/bin/python tests/kickoff.py. The independent synthetic 6 × 4 m STEP, tag, differential drive and placement scenario was prepared, inspected, imported, validated, played and installed in an isolated home. Pickup tick 59 and placement tick 230 scored 7 once. Reopening reproduced the event hash. git diff --exit-code HEAD -- src web desktop tools Cargo.toml Cargo.lock passed before and after. Tree SHA and transcript in kickoff.log. This verifies the supported workflow, with historical kickoff timing still outstanding.
- **G05–07** · Native restart above plus tests/engine.rs, desktop lifecycle and web/geometry.test.ts. Robot and route persisted through a file round trip. Actual profile and routine reload after a native quit, physical gamepad, focus changes and final interpolation/rotation checks remain.
- **G08–11** · match.json, process.log, final-check.json, seed43.json and rust.log. Tests cover 16,600 ticks including assessments, 504 IDs, six active bots, tie and both non-tie cases, every shift boundary, same-seed event equality, active/inactive crossings, and synthetic constrained auto, ramps, overhead, climb and placement. Two bots can still target the same piece or station. Recovery is heuristic. No claim of official results. Missing sensor-processing grace, accurate final climb assessment, complete objective penalties, role selection and end-to-end auto editing evidence.
- **G12** · validation.json and cli.log. Required Unsupported and malformed input rejected. Impact/source/status shown. Incomplete review metadata, severity, per-rule citations and unsupported mechanic coverage.
- **G13** · Headless release seed 42, 100 Hz, 220 µs median and 342 µs p99, zero >10 ms in isolated sample. Concurrent build sample recorded 13 ticks >10 ms. No sustained graphical FPS, full process tree RSS or 30-minute run. Record these with draft4 before release.
- **G14** · cargo fmt --all -- --check and cargo clippy --release --workspace --features reference --all-targets -- -D warnings passed. cargo test --workspace --release --features reference passed 17 tests (14 engine, two source-dependent, one desktop). npm test passed four. npm run build passed typecheck and Vite production build with large chunk warning. sh tests/cli.sh passed including malformed STEP, corrupted cache/package, duplicate destination and stale source rejection. See rust.log, clippy.log, frontend.log, build.log, cli.log. Remaining minimum-matrix cases above still required.
- **G15** · Partial native walkthrough only. Check every control on the final build, including named project/route files, inspector, timed actions, sandbox spawn, desktop import and reports. No public distribution yet.

## Draft5 follow-up evidence · December 13

- G01, G05–11, G15 remain at their prior dispositions. The rebuilt bundle launched. Native visuals and physical input require a walkthrough. Automated checks cover Drive now, assisted B1 entry requiring fire input, timed phase gating, independent chute inventory and blocked outlets, tower plate, upright, rail and rung collision, plus a single 10-point practice climb. See tests/reference.rs and tests/engine.rs.
- G08–11 and G13 have additional headless evidence in evidence/draft5.json. Bundled CLI seed 42 with the installed draft completed 16,600 ticks, six bots and 504 IDs in 3.897 s. Median 252 µs, p99 388 µs, zero overruns. Of 422 events, 24 were Feed Blue, 24 Feed Red and one a level-two endgame climb. Draft score 68–49. Development and bundled ledgers matched. Sustained graphical performance, full tower adjudication and additional human-player exchange methods remain unverified or missing.
- G14 regression in evidence/draft5.log includes 21 Rust tests (15 engine, five reference, one desktop) and four frontend tests. CLI negative checks, schema comparison, format, strict Clippy, frontend build and macOS bundle passed. No release decision changed.

## Draft7 follow-up evidence · December 13

- G01, G05–11 and G15 retain earlier dispositions. Native bundle launched. Tests cover the six station perspectives and twelve robot camera transforms, key mapping, three movement frames, per-robot aim with physical entry, live setting and stale epoch rejection, human-player active phase starts, inactive suppression, hold and shared stock dump. Native camera visibility, sidebar duplication after repeated resets, actual Space and V handling and controller input still need hands-on verification.
- G08–11 and G13 have a new seed 42 reference run in evidence/draft7.json. Installed CLI completed 16,600 ticks with six robots and 504 pieces in 4.530 s, median 324 µs, p99 409 µs and zero overruns. The 438 events included 24 throws for each alliance. Score 57–58. Ledger matched the development run. This short headless test does not establish rendering performance or official fidelity.
- G14 regression in evidence/draft7.log includes 24 Rust tests (16 engine, seven reference, one desktop), six frontend tests and bundle hashes. CLI integration, schema comparison, format, strict Clippy and production builds passed.

Follow camera follow-up for G07 and G15. npm test passed seven frontend tests including fixed downfield framing for both sides through a half turn, smoothing over different frame intervals, stationary settling and switching robots. npm run bundle succeeded. Native visual comparison with the recording and obstruction checks remain pending.

## Overnight desktop import

G02 PASS. See evidence/desktop-import.log for executable and input SHA-256 values. On Mac16,12 Apple M4, 16 GiB, macOS 27.0.1, the packaged Tauri app processed the pinned full STEP in an isolated HOME. python3 tests/desktop_run.py supplies paths through --import-step and the WebView calls the same ingest and open operations as the native dialog. Measured cold conversion plus validation and installation 21.045 s, 22.738 s launch to first imported session poll. Sampled cold peak 2,194,592 KiB including new WebKit services. Fresh process reopened the installed draft in 0.711 s. Second revision using the same STEP hit cache and imported in 0.715 s, 1.952 s end to end. Native chooser interaction and user cancellation remain separate walkthrough items.

G03 and G12 evidence. node tests/registration.mjs used the renderer’s actual tagPose function against the two numbered vinyl sheets per tag. All 32 centers were within 0.266 mm. Front-to-back sheet separation was within 6.0–6.5 mm. Outward normals agreed to the reported precision. Checked upright axes and 2D/3D transforms. See evidence/alignment.log. Native final overlay inspection remains pending. For G12 see evidence/report7.json and evidence/validation-tests.log. Report generation, linked rule IDs, status, impact, manual reference, review flags and severity now share one implementation. Required unsupported imports are rejected with the offending path. New packages require an intact validation report. A manual check of exported files from the native UI remains.

Draft8 G08–11. tests/reference.rs verifies the sensor interval, inventory, climb assessment ticks, ledger sums, ranking and final counts. tests/engine.rs covers inclusive grace and final cutoff, angular footprint overlap, delayed lift assessment and polygon boundaries. 30 Rust tests and seven frontend tests passed. tests/matches.py then failed the stronger per-slot participation test on B2/R2 despite a complete 68–57 match. See evidence/participation8-failure.jsonl. Gate remains open.


### Draft9 participation and persistence

- G05 · cargo test --release -p desktop --features reference. imported_project_restart installs the real package in a fresh temporary HOME. One process edits drive, role tuning, seed, slot and routine, applies and saves. A fresh process loads and compares all project data and 32 tags before stepping. A third checks mismatched revision and corrupt JSON leave the active session intact. Combined with the packaged restart in evidence/desktop-import.log. Native named-file dialogs still need G15 walkthrough.
- G08 and G11 · python3 tests/matches.py work/draft9, evidence/matches9.jsonl. All six slots recorded pickups, releases and entries in all three 16,600-tick, 504-piece matches. One assessed climb each side. Seed 42 scored 204–184 twice with identical ledger. Seed 43 scored 180–196. No headless tick exceeded 10 ms. tests/engine.rs checks inactive hybrid defense, immediate transition to collection, invalid role and policy rejection, and recovery to a reachable piece after a wall blocks the nearest piece. Avoidance and climb selection remain heuristic. G09 stays open.

G04/G14 supplemental. target/release/frc-sim smoke --definition seasons/sorting.json produced evidence/sorting.json. Synthetic test uses two radii and distinct masses. Engine tests verify eligibility, bonus and return, blocked wrong-type placement, ignored wrong-type crossing, invalid type references and overlapping mixed spawns. No historical second-season fidelity claim.

G06 · npm test passed simulated remap, axis scaling, deadzone, invalid settings, keyboard defaults and disconnect neutralization. Physical controller validation remains blocked.

G06/G10 supplementary · tests/engine.rs exercises side pickup, 25-tick transfer, exact release tick, reproducible seeded variation, disabled intake and shooter, and conflicting route and width rejection. No gamepad or calibrated real-world spread implied.


### December 14 · sustained benchmark and native app checks

G13 · caffeinate -di python3 tests/desktop_run.py --benchmark-package work/draft8. See evidence/desktop-benchmark.log for build and input hashes and per-match data. M4, 16 GiB, macOS 27.0.1. Eight matching 16,600-tick ledgers over 1,978.93 s, 504 pieces, six robots, 302 steps over 10 ms, process-tree plus new WebKit services peak 973,088 KiB. Only the first match supplied render intervals (493, 2.86 mean FPS). The last five had zero WebView polls. Cause unconfirmed. The result fails the rendering requirement and does not establish sustained real-time operation. Recheck in the foreground on the final package without concurrent builds. The runner now fails explicitly on absent samples.

G10/G12 · tests/walkthrough.py uses the desktop walkthrough feature in a temporary HOME and directs export files to that library instead of opening native dialogs. Actual WebView controls edited mass, placed a point from a pointer gesture, applied and saved the route and ran it in Rapier. Fire completed at tick 105 with zero misses. Checks include the release event, saved configuration against exported results, all nine coverage rows, validation export, project reopen, live view changes and reset. File chooser interaction still requires manual review.

G03/G07 · node tests/registration.mjs compared all 32 tag centers and directions against paired CAD faces (0.26533 mm maximum center discrepancy, zero normal error). npm test checks shared snapshot interpolation, projection, reset epochs and camera transforms. evidence/walkthrough.log shows paused tag toggles changed the native canvas pixels in both views. During running play, 3D displayed follow, first person, driver station and orbit cameras before switching back to 2D and resetting. No visual calibration beyond these checks.

G05 supplement · desktop portable tests round-trip synthetic data, refuse overwrite, reject altered JSON and damaged geometry, restore an absent imported base with all 32 tags and reuse an identical installation. Tests operate under temporary directories.

Draft10 G08–09 · evidence/matches10.jsonl matches both draft9 ledgers over 16,600 ticks. Reference contact tests drive across the AUTO line in both directions for 15 points plus 15 on opponent contact, then verify contact against actual tower colliders earns 15 only in endgame. A synthetic full re-entry test checks repeated ticks do not repeatedly score. Subjective calls and off-ground protection require further work.

Draft11 G09 · protected_climb_is_assessed_once_instead_of_stacking and protected_off_ground_robot_receives_one_top_level_credit passed. The reference test shortens pre-endgame phases for an isolated physical interaction with a low-level climber. A major and exactly one 30-point credit were applied to the protected side, with the tower ranking counter incremented once. Three complete matches retain both draft9 ledgers in evidence/matches11.jsonl. Contact interruption, exact bumper coverage and end-of-period assessment remain approximations.

G05/G15 additional coverage · imported_project_restart now exercises named copies across processes, path rejection, required deletion confirmation, non-overwrite of project names and duplicate season revisions. Native shelf interaction remains to be walked through.
