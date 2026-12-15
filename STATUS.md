# Implementation handoff · December 15, 2026

## Release candidate closure · December 15 afternoon

Evidence and commands are in [ACCEPTANCE.md](ACCEPTANCE.md) under "release candidate closure", logs in evidence/final/. Candidate source 51f5529, bundle desktop 806d3066.

- **Gate count.** 14 of 15 recorded as passing. G13 passes on the owner's statement of an unlogged run on the December 14 build, plus a 332 s partial on the candidate. There is no logged 30-minute run. G15 is still blocked on hands-on checks.
- **Bots.** Optional `bot_avoid` season entries make bots route around a declared RobotEnter penalty zone (src/sim/navigation.rs, src/rules.rs, E_AVOID). Seasons without it keep their ledgers exactly. On the rehearsal 5 REEFSCAPE definition cage fouls went from 2 to 0 on seeds 42 and 43. Hard exclusion only. The installed independent draft is unchanged; adding the declaration makes a new revision with new scores.
- **Performance checker.** 60 FPS in both views, refresh relative (59.40 on this 60 Hz panel). Disk preflight and mid-run guard in tests/desktop_run.py. Earlier disk exhaustion was not reproduced: free space stayed flat for the six minutes that ran. Swap was at 5.5 of 7 GB before the run, which is the likeliest earlier cause but is not proven.
- **Native workflows.** File drop import on the Season page, file-level route and comparison round-trip tests. Not yet tried by hand in the packaged app.
- **Windows.** Portable paths, opener, icon, tools/bundle.ps1 and CI workflow. The runner builds and passes the asset-free tests. CI run 49644435055 also passed the CLI smoke and installed the pinned converter wheels on win_amd64 Python 3.13. **Blocker:** tools/convert.py imports the unix-only `resource` module (line 5), so every STEP conversion fails on Windows and the installer job is skipped. The owner chose on December 15 to leave it, because editing convert.py changes the converter identity and invalidates every cache and installed season. Fix it first in the Windows work, then rebuild, re-import and rerun the matrix. Installer, controller, GPU performance and real STEP import are unverified.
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
- The desktop parks the original session during the lesson. Progress stores the step, not the temporary world on quit. Test a robot runs an isolated timed pair with identical seed, route and bots and one changed setting. Saved comparison v1 has one local slot, explicit replacement/export/deletion and a 32 MiB cap. Results separate positive direct credits from attempts and alliance totals. No batch optimization or hardware prediction.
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
