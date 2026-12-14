# Fieldlab FRC

Local macOS development build. Use the synthetic exercise or a limited REBUILT study. All results require engineering and rules review. See STATUS.md and ACCEPTANCE.md before relying on them.

## Build on Apple Silicon

Use Xcode Command Line Tools, Rust, Node 24 with npm and Python 3.13. From the repository root run the following.

```sh
npm ci
npm run cad
npm run build
cargo build --release --locked --workspace
npm run desktop
```

For the local app with native STEP helper, CLI and kit, use `npm run bundle` and open `target/release/bundle/macos/Fieldlab FRC.app`. The packaged CLI is under Contents/Resources/frc-sim. Build dependencies require network access. Local play and import work offline once installed. Development CLI and desktop use the workspace virtual environment. The local bundle is unsigned for distribution. See NOTICES.md.

## First drive

The app tries the most recently installed season at startup and falls back to the synthetic range. Open **rebuilt-fuel-study@draft5** in Overview if needed. Older drafts and saved projects keep their original geometry.

1. Choose Simulator. At tick zero click **Drive B1 now** to enter sandbox immediately with the other slots on bots. Hold **R** with cargo for assisted positioning. Add **F** to fire once aligned with an active target. Release R for direct control. Use **Run bots** on the freshly opened study for a timed match instead.
2. Under **Human players**, close either chute before starting to save its 24 pieces. Open it to feed automatically. Gates start open and can empty in six seconds. Reset restores the initial stock and gate settings. These are live controls, outside the saved starting configuration.
3. To practice climbing, pause, choose Sandbox and select **endgame** as the practice phase. Choose a single robot for less traffic. Drive toward the alliance-colored frame with Colliders enabled, face the center of the rungs within 0.78 m and hold C for at least 2.5 seconds. The plate, wall, rails, uprights, feet and rungs are simplified physical boxes visible without STEP. Goals toggles the human-player markers and station indicators.

WASD drives in field coordinates, Q/E turns, I collects, F fires, P places and C climbs. Gamepad left stick moves, right stick X turns and A/B/X/Y trigger mechanisms in the same order. Select All bots while paused to watch the range cycle. Reset before another run. Use Overview to open installed drafts. Switch to 3D and enable STEP for imported geometry. Drag to orbit, right drag to pan and scroll to zoom. Use the Season panel to inspect limitations.

Edits reset simulation. Apply your edits before saving. Save project writes one local input snapshot at ~/.fieldlab-frc/project.json. Load from Overview, or use Save a copy and Open project file for named projects referencing installed revisions. Practice with one robot removes other slots from that working copy. Reopen the installed draft for the original setup. Results exports the active ledger, configuration and final or current snapshot. Imported packages are immutable directories at ~/.fieldlab-frc/ID@revision.

## Prepare the reference study

The acquisition step downloads [FIRST field assets](https://www.firstinspires.org/resources/library/frc/playing-field), the [FIRST manual](https://firstfrc.blob.core.windows.net/frc2026/Manual/HTML/2026GameManual.htm) and the [WPILib welded layout](https://github.com/wpilibsuite/allwpilib/blob/v2026.2.2/apriltag/src/main/native/resources/edu/wpi/first/apriltag/2026-rebuilt-welded.json). The generator checks pinned hashes, registers landmarks and produces a limited regional/district exercise. No official assets are committed.

```sh
sh kit/fetch.sh
sh kit/reference.sh
target/release/frc-sim install-season --package work/draft5
```

Skip install when that revision already exists. For the desktop import path on a clean library choose Season → STEP + definition + tags, then work/field.step, work/rebuilt.json and work/tags.json. A changed source requires review and a new revision. See kit/MECHANICS.md for the schema and CLI.

## Regression

```sh
npm run build
npm test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release --features reference -- -D warnings
cargo test --workspace --release --features reference
work/venv/bin/python tests/cube.py
sh tests/cli.sh
```

Reference tests require the locally prepared work/draft4 and work/draft5 from kit/reference.sh. Use cargo test --release -p frc-sim for the source-independent suite. Missing reference data is never evidence of a passing reference run.

After building the app, run `work/venv/bin/python tests/kickoff.py` from a clean committed simulator checkout for a synthetic floor, tag and placement exercise using the bundled CLI. The test checks the engine Git diff before and after and uses an isolated temporary installation.
