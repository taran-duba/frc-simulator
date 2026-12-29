# Fieldlab FRC

Local macOS development build. Use the synthetic exercise or a limited REBUILT study. All results require engineering and rules review. See STATUS.md and ACCEPTANCE.md before relying on them.

## Install

Get the newest build from the [releases page](https://github.com/taran-duba/frc-simulator/releases/latest). The app is not notarized by Apple or signed for Windows yet, so both systems warn once, the first time you open it.

- **Mac with Apple Silicon (M1 or newer) and macOS 13.3 or later.** Open the .dmg and drag Fieldlab FRC onto Applications. Open it from Applications, not from the disk image, or it cannot update itself. When macOS says it could not verify the app, choose Done, then System Settings → Privacy & Security → Open Anyway. Intel Macs are not supported.
- **Windows 10 or 11, 64-bit.** Run the setup file. If SmartScreen appears, choose More info → Run anyway.
- **If a Mac says the app is damaged** (version 1.1.0 and earlier), install a newer version.

## Build on Apple Silicon

Use Xcode Command Line Tools, Rust, Node 24 with npm and Python 3.13. From the repository root run the following.

```sh
npm ci
npm run cad
npm run build
cargo build --release --locked --workspace
npm run desktop
```

For the local app with native STEP helper, CLI and kit, use `npm run bundle` and open `target/release/bundle/macos/Fieldlab FRC.app`. The packaged CLI is under Contents/Resources/frc-sim. Build dependencies require network access. Local play and import work offline once installed; only importing a robot from Onshape needs the internet. Development CLI and desktop use the workspace virtual environment. The bundle has an ad hoc signature only and is not notarized. To notarize, use a Developer ID certificate and set `hardenedRuntime` to true in tools/resources.json. See NOTICES.md.

## Start with a task

Home shows the active season and its review status. **Learn the simulator** opens an isolated copy with a short offline exercise. Exit returns to your parked session. Progress saves the lesson step locally. **Run a full match** resets to the applied setup with all bots. **Compare one change** opens the experiment workspace: ask a question, change one setting, a whole robot build or an alliance, or sweep one setting over several values, and run 5, 10 or 30 paired seeds in the background. Each result states a verdict (Favors A, Favors B, No difference or Inconclusive) with its 95% interval, the full list of changed fields and what was held constant. Every run is saved as its own verified record in ~/.fieldlab-frc/experiments, where it can be renamed, exported, imported or deleted. The lesson keeps the earlier one-seed comparison; a pair saved by earlier builds in ~/.fieldlab-frc/comparison.json can be imported into the library. Results estimate simulated performance under the current assumptions, not real match odds. Read [docs/EXPERIMENT_GUIDE.md](docs/EXPERIMENT_GUIDE.md) before acting on one.

Robots can opt in to engineering fidelity in the builder: a mass-aware force-limited drivetrain, seeded mechanism reliability (misses, jams, failed placements and climbs) and bot driver profiles with uncalibrated presets. The **Calibration and model validation** panel imports, applies and exports calibration profiles and compares a robot with measured datasets; see [docs/CALIBRATION_GUIDE.md](docs/CALIBRATION_GUIDE.md). Robots and seasons without these fields behave exactly as before. The contract is [docs/FIDELITY_SPEC.md](docs/FIDELITY_SPEC.md) and the implementation and verification report [docs/FIDELITY_REPORT.md](docs/FIDELITY_REPORT.md). No calibration has been made with real robot data yet.

See [Kickoff instructions](docs/KICKOFF.md) for the external agent prompt, direct STEP workflow, recovery and human review. A hand-authored REEFSCAPE scoring study (2025) exercises the tube, placement and removal primitives; see [REEFSCAPE study](docs/REEFSCAPE.md). It is not the independent kickoff rehearsal.

### First steps and usage counts

Home lists four first steps, then keeps the question you picked for next time together with the robots and game it was asked about. **Copy for team chat** copies it as text.

**Usage** on Home shows counts kept on this laptop. Nothing is sent. To compare testers, ask each one for **Copy as spreadsheet row** and paste one row per person. The columns are: counting since, days used, scored once, saved a build, finished a comparison, picked a next question, came back and ran a saved question, comparisons finished, questions saved, saved questions run. "Day 1" is the first day counted.

## Your own robot, and testing a mechanism

**Build → From CAD** imports the robot your team is drawing. It accepts a STEP file, an Onshape link, a file from the SolidWorks exporter in [tools/solidworks](tools/solidworks), or a SolidWorks Pack and Go zip. Onshape and SolidWorks exporter files keep mates and masses. A zip is converted in your own Onshape account and loses its mates. STEP carries shapes and names only. Check the front, joints, motors and weight, then put the CAD on any robot. It collides with its real shape, and each number is labelled From the CAD, Parts catalog, Material or Guess. See [Onshape](docs/ROBOT_CAD_ONSHAPE.md) and [SolidWorks](docs/ROBOT_CAD_SOLIDWORKS.md). Nobody has yet run the Onshape import against a live account or the exporter inside SolidWorks.

Set materials in your CAD, or weigh the robot and type the weight in. Otherwise most of its mass is a guess, and the app says so.

**Prototype** tests one mechanism from the side: sketch rollers, belts, plates and pivots, or start from an example or your CAD. Pieces and soft wheels squash, slip, stall and jam. Run repeated tries, compare two versions, and send the result to a robot. Use it to compare designs, not to predict exact times: wheel and piece properties are estimates until you measure them. How it works and how far to trust it: [docs/BENCH_MODEL.md](docs/BENCH_MODEL.md).

**Squishy pieces** in match setup lets squeezed pieces deform in matches. It is off by default.

The same work from the command line:

```sh
target/release/frc-sim robot import --step ROBOT.step --out work/robot
target/release/frc-sim robot apply --cad work/robot --definition seasons/arena.json --slot 0 --out work/mine.json
target/release/frc-sim bench examples --out work/bench
```

`robot import` also takes `--bundle`, `--onshape` and `--pack`. The CLI reads Onshape keys from `ONSHAPE_ACCESS_KEY` and `ONSHAPE_SECRET_KEY`; the app keeps them in the system keychain. If you share a project or results file, it includes the CAD robot's name, simplified shape and joint names, but no mesh and no keys.

## Controller check

In Simulate, open **Live gamepad inputs** under Controls and gamepad. Press a controller button, release it and center the sticks. Check the reported axes and button numbers against the **Controls** menu before driving. A newly detected controller or a window regaining focus requires a neutral sample before accepting pad input. The keyboard remains usable independently. Changing the physical controller or losing focus during play should stop the command, with the robot decelerating under simulation physics.

## First drive

The app tries the most recently installed season at startup and falls back to the synthetic range. Open **rebuilt-fuel-study@draft14** in Projects if needed. Older drafts and saved projects keep their original geometry.

1. Choose Simulate and **Drive B1 now** at tick zero for immediate sandbox control. Choose **Run bots** for a timed match. Use the robot picker to inspect or configure any slot. The separate Driver selector controls who drives in timed play.
2. Both human players start in **Auto shoot**. They attempt a throw when an active phase starts and every four seconds during active play, including AUTO, transition and endgame. **Hold** saves stock. **V** switches your alliance to **Dump**, feeding the remaining stock down the chute at four per second. With all bots, V follows the inspected slot. Choose Hold or Auto shoot to interrupt. Each alliance shares 24 pieces across both methods. Reset restores the initial stock and mode.
3. To practice climbing, pause, choose Sandbox and select **endgame** as the practice phase. Choose a single robot for less traffic. Drive toward the alliance-colored frame with Colliders enabled, face the center of the rungs within 0.64 m and hold C for at least 2.5 seconds. The plate, wall, rails, uprights, feet and rungs are simplified physical boxes visible without STEP. Goals toggles the human-player markers and station indicators.

| Action | Keyboard | Gamepad (Xbox / PlayStation) |
|---|---|---|
| Move | WASD | Left stick |
| Rotate left / right | J / L | Right stick |
| Shoot | K or Space | RT / R2 |
| Intake | Hold left Shift | LT / L2 |
| Place | P | RB / R1 |
| Climb | C | Y / Triangle |
| Pick scoring level 1-4 (lowest first) | 1-4 | D-pad down, left, right, up |
| Human player dump | V | X / Square |
| Drive to shoot | Hold R with cargo | LB / L1 |
| Slow mode | Hold X | Press the left stick |

The bar under the field lists only the controls the current season and robot can use: no shoot without targets, no levels without socketed stations, no dump when the human player feeds on their own. With a gamepad connected it shows button names instead of keys.

**Driver view** (under the field) fills the window for practice: the view from your station, following the robot, from above or on the robot, with battery, speed, pieces, cycles and the goal's clock below it. Esc leaves it. **Battery and motors** in Setup makes the drive and the mechanisms run on motor curves and a battery that sags; a robot whose motors were read from CAD starts with it on when you drive it. After a run, Setup shows cycles, lowest voltage and where the energy went. Sources, checks and limits: [docs/POWER.md](docs/POWER.md).

**Auto aim** is always on for any robot with a shooter: hold shoot to turn toward the nearest allied target and select a high arc at the configured speed. Translation stays manual and moving shots can miss. **Auto align** is always on for pick-and-place arms: holding place near an open slot lines the robot up and seats the piece. Neither is a setting. R separately requests automated positioning toward a shot and takes priority over auto aim.

In **3D**, choose Free orbit, Follow or First person for any robot, or one of six driver stations. Follow tracks translation from the robot’s alliance end and keeps the far side in view through turns. Driving matches the camera by default: Follow and driver-station views are alliance relative (W drives away from your wall), First person is robot relative, and Free orbit and 2D are field relative. The **Drive** menu in the view toolbar pins one frame instead. Changing the camera leaves the driver assignment alone. Orbit with drag, pan with right drag and zoom with scroll. Recenter restores free orbit. STEP displays the imported mesh. The sandbox **Spawn a piece** panel takes field coordinates in meters while paused.

Applying a project resets simulation. Apply your edits before saving. **Quick save** writes one local input snapshot at ~/.fieldlab-frc/project.json; reopen it from Projects as **Last quick save**. **Projects → Move to another computer → Project file** exports settings that reference an installed revision. Practice with one robot removes other slots from that working copy. Reopen the installed draft for the original setup. Results exports the active ledger, configuration and final or current snapshot. Imported packages are immutable directories at ~/.fieldlab-frc/ID@revision.

## Prepare the reference study

The acquisition step downloads [FIRST field assets](https://www.firstinspires.org/resources/library/frc/playing-field), the [FIRST manual](https://firstfrc.blob.core.windows.net/frc2026/Manual/HTML/2026GameManual.htm) and the [WPILib welded layout](https://github.com/wpilibsuite/allwpilib/blob/v2026.2.2/apriltag/src/main/native/resources/edu/wpi/first/apriltag/2026-rebuilt-welded.json). The generator checks pinned hashes, registers landmarks and produces a limited regional/district exercise. No official assets are committed.

```sh
sh kit/fetch.sh
sh kit/reference.sh
target/release/frc-sim install-season --package work/draft14
```

Skip install when that revision already exists. For the desktop import path on a clean library choose Projects → Seasons → Import from CAD, then work/field.step, work/delivery.json and work/tags.json. A changed source requires review and a new revision. See kit/MECHANICS.md for the schema and CLI.

Draft14 declares intermediate delivery on both targets. Previous packages and saved projects still open. Omitted shuttle policy now means direct delivery even for a goal in its own half. To preserve the previous tactic on a customized reference setup, add `"shuttle":{"margin":1,"landing_fraction":0.5}` to each applicable target under **Edit as JSON**, validate and save a new project copy. Keep the original for comparison. Draft13 remains reproducible as work/rebuilt.json.

In **Projects → Edit season**, select an existing collider, target, station, supply or spawn. Edit coordinates, then use **Add a copy** for a new instance. Use a unique ID for named objects. **Edit as JSON** also accepts new object types supported by the schema, rules and coverage links. After applying, check the registration and scoring cases. With an aligned imported draft, **Record human review** exports the reviewer, timestamp, scope and limitations alongside the configuration hash and coverage. This record never certifies or modifies the installed season.

## Regression

```sh
npm run build
npm test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release --features reference -- -D warnings
cargo test --workspace --release --features reference,reefscape
work/venv/bin/python tests/cube.py
work/venv/bin/python tests/robot_step.py
sh tests/cli.sh
```

Reference tests require the locally prepared work/draft4, work/draft5, work/draft7, work/draft8, work/draft9, work/draft10, work/draft11, work/draft12 and work/draft13 from kit/reference.sh. Use cargo test --release -p frc-sim for the source-independent suite. Missing reference data is never evidence of a passing reference run.

After building the app, run `work/venv/bin/python tests/kickoff.py` from a clean committed simulator checkout for a synthetic floor, tag and placement exercise using the bundled CLI. The test checks the engine Git diff before and after and uses an isolated temporary installation.

## Desktop diagnostics

From the repository root after bundling, run `python3 tests/desktop_run.py` to test actual desktop STEP import, a process restart and cache reuse in a temporary home. Add `--sustain` for 30 minutes of repeated full matches with alternating 2D and 3D views. Keep the window visible and leave the controls untouched during measurement. To measure just the installed draft from an existing package, run `caffeinate -di python3 tests/desktop_run.py --benchmark-package work/draft13 > work/benchmark13.log 2>&1`. Review the recorded run with `python3 tests/performance.py work/benchmark13.log`. The checker divides frame counts and tick counts by the full elapsed time in each view, including stalls. It errors on absent samples, missing matches, inconsistent ledgers, below-minimum sustained rates or excessive peak memory. Both views need a mean of at least min(60, 0.99 × display refresh) FPS (owner amendment of December 15; the harness records `refresh_hz=`, and a log without it is judged at a strict 60). The harness refuses to start a benchmark with under 6 GiB free and stops if free space falls under 1.5 GiB. `python3 tests/test_performance.py` tests the checker itself. Verify the fixture size, graphics settings, device and visibility separately. Override the input paths with `--step`, `--definition` and `--tags`. These runs require a GUI session. The launcher terminates only its own child processes and deletes the isolated test library on exit.

For normal use the app executable under Contents/MacOS accepts `--import-step FIELD.step SEASON.json TAGS.json` as an alternative to file selection. It installs a new revision in the current home and opens it. Existing revisions are protected.


In **Edit season**, select a collider, scoring volume, spawn, robot start, station, source or CAD registration. Click the plan for X and Y or enter numeric values. A green ring marks the proposed position in either view. Validate and reset to apply to the project, then save. **Edit as JSON** supports adding and removing objects. Tag landmarks are read-only.

In **Robots → Driver**, turn the bot policy on, choose Scorer, Defender or Hybrid and adjust speed fraction, steering error and reaction time. Hybrid defends in inactive scoring periods. Without a bot policy the built-in autopilot drives the robot as before. A driver profile (Developing, Experienced or Elite, all uncalibrated and illustrative, or your own values) adds reaction jitter, aim error, execution misses and objective choice to that bot; with no profile the bot drives exactly as before. These choices apply to bot-controlled play. Applying resets the simulation.

**Controls** in the left navigation (also Simulate → Controls and gamepad → Keyboard & gamepad…) opens the binding menu. Choose a key and press the replacement; Esc keeps the current key. Gamepad buttons are named by position in the W3C standard layout, which browsers apply to Xbox and PlayStation controllers alike (RT / R2, D-pad up, and so on). A controller the browser does not recognize reports a non-standard layout, and the live input readout then shows raw button numbers. Edit while paused. Each control has one action and conflicts are marked. Save controls stores the settings on this device independently of season and project. Restore defaults then Save controls returns to the original bindings. Bindings saved before named buttons existed are replaced by the new defaults once.

**Projects → Move to another computer → Export folder** writes a new directory containing the working project and, for imported seasons, the verified base definition, processed mesh and tag layout. Copy the entire directory. **Open folder** validates the hashes, driver, practice phase and edits before installing any missing base. It reuses an identical installation and refuses conflicting revisions. Existing files are never replaced by the portable export. The original STEP and manual are not copied. Respect the applicable asset redistribution terms.

**Projects** stores named copies of applied setups in ~/.fieldlab-frc/projects. Save under a fresh name to duplicate a project. Existing local copies require a separate confirmation to replace or delete. The top Quick save button uses its own separate slot. With a season installed, **Edit season → Save as a new season revision** validates the applied definition with a new revision, copies the original processed assets and opens the new draft. Existing revisions are never replaced.

To run the automated WebView walkthrough, prepare the reference fixtures, then run `npm run build`, `cargo build --release -p desktop --features walkthrough` and `python3 tests/walkthrough.py`. The test configures six robots, plays a complete match, reopens the setup and compares every exported event with a CLI replay. Allow several minutes. It launches a separate instance in a temporary home, redirects file selection for routine, project, portable folder and report operations to local test paths and keeps that test WebView active in the background. It does not measure sustained performance. Use the normal packaged build for benchmarking.

`tests/cad_walkthrough.py` does the same for robot CAD, the bench and squishy pieces. It uses only made-up data and a private home and takes about three minutes. Build it with `cargo build --release -p desktop -p frc-sim --features desktop/walkthrough` after `npm run cad` and `npm run build`. On Linux it needs Xvfb.

## Drag and drop, bot avoidance and Windows

On the Season page you can drop one STEP file, one season JSON and one tag layout JSON together (or one season package folder) onto the window. It runs the same import as the file pickers. Anything else is refused with a message.

A season may declare `bot_avoid` entries naming an existing RobotEnter penalty rule, the side that must stay out and optional phases. Robots with a bot policy then route around that zone, hold rather than cross it, and leave if pushed in; a push by contact still takes the penalty first. Robots without a bot policy, human drivers and authored autos are not restricted and still take the penalty. Bots with a driver profile also drop any separation push toward the zone and, when the shooting stand-off on their bearing lies inside it, shoot from the nearest free pose at the same range. Seasons without the field behave exactly as before. See kit/MECHANICS.md for the limits (positive boxes only, a height cut-off, at most 32 entries) and kit/AGENT_PROMPT.md for how to check a declaration.

Windows x64 builds in CI but is not verified on hardware. `npm run bundle:win` (tools/bundle.ps1) builds an NSIS installer on a Windows machine with Rust, Node, Python 3.13 and a venv at work\venv (`python -m venv work\venv` then `work\venv\Scripts\python.exe -m pip install -r tools/requirements.txt`). `.github/workflows/windows.yml` runs on pushes to main and on pull requests: it builds, runs the asset-free tests, a CLI smoke and a STEP cube conversion, then builds the installer and checks the frozen converter. `.github/workflows/release.yml` publishes the macOS zip and the Windows installer together when the version in desktop/tauri.conf.json changes.
