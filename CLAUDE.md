# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

Fieldlab FRC: a local-first macOS desktop FRC robot/match simulator. Rust core (Rapier3D) + Tauri desktop shell + React/TS/Three.js frontend. Season games are data (JSON + converted STEP geometry), not code. Read STATUS.md (newest section first) for current state before changing behaviour; it is the running handoff log and should get a dated entry for meaningful changes.

## Commands

```sh
npm ci && npm run cad                 # deps; `cad` creates work/venv with the STEP converter's Python deps
npm run build                         # tsc --noEmit + vite build (frontend into dist/)
npm test                              # vitest (all web/*.test.ts[x])
npx vitest run web/presets.test.ts    # one frontend test file (add -t "name" for one test)
cargo build --release --locked --workspace
cargo test --release -p frc-sim       # source-independent Rust suite
cargo test --release -p frc-sim --test engine some_test_name   # one test (tests/*.rs are separate test targets)
npm run desktop                       # build frontend, run the Tauri app
npm run bundle                        # .app at target/release/bundle/macos/ (pyinstaller converter + CLI + kit)
```

Full regression (as in README / STATUS entries):

```sh
npm run build && npm test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release --features reference -- -D warnings
cargo test --workspace --release --features reference,reefscape
work/venv/bin/python tests/cube.py
work/venv/bin/python tests/robot_step.py
sh tests/cli.sh
```

- Always use `--release`; dev profile has no debug info and tests/benchmarks are written for release speed.
- `--features reference` / `reefscape` gate tests (tests/reference.rs, tests/reefscape.rs) that need locally prepared `work/draftN` fixtures from `sh kit/fetch.sh && sh kit/reference.sh`. Missing fixtures are not a pass.
- `web/engine-parity.test.ts` shells out to `target/release/frc-sim`; it reports *skipped* (not passed) if that binary is missing or older than src/model.rs. Rebuild the CLI before trusting it.
- `kit/season.schema.json` is generated: after changing doc comments or types in src/model.rs, run `target/release/frc-sim schema > kit/season.schema.json`. tests/cli.sh and tests/fidelity_review.rs compare against it.
- Pinned seed ledgers (tests/fidelity_contract.rs, tests/arena_baseline.rs) catch engine behaviour drift. Re-recording pins is an owner decision; don't regenerate them to make tests pass.
- GUI walkthrough: `cargo build --release -p desktop --features walkthrough && python3 tests/walkthrough.py`. Robot CAD, bench and soft pieces: `cargo build --release -p desktop -p frc-sim --features desktop/walkthrough && python3 tests/cad_walkthrough.py`. That binary is overwritten by `npm run bundle` (see memory).

## Architecture

**One engine, three front ends.** `src/` is the `frc-sim` library and CLI (`src/main.rs`, clap subcommands: `validate-season`, `install-season`, `import-season`, `smoke`, `seeds`, `experiment run|compare|sweep|verify`, `calibration`, `schema`, ...). `desktop/` is the Tauri crate depending on it. The frontend never simulates; it calls Rust through a small IPC surface in `desktop/src/main.rs`: `command(op, data)` (a JSON op dispatcher, `operation()`), `frame` (snapshot polling for rendering), `mesh`, `ingest` (STEP import), `cancel`, `save_kit`. Never add a second physics or scoring implementation in TS. The Prototype workspace is the same: `bench_*` ops stream frames solved in Rust.

**Core modules.**
- `model.rs`: the versioned season/robot data contract (serde + schemars). `Season` is the root; the JSON schema and kit docs derive from it.
- `sim.rs` + `sim/`: `Game` runs fixed-step (`DT = 0.01` in lib.rs) with seeded randomness; produces `Snapshot` and `Event`s. `sim/` holds bots (`bot.rs`, `driver.rs`, `navigation.rs`), drivetrain, climbing, stations, sources, fouls, reliability.
- `physics.rs`: the only Rapier wrapper. `rules.rs`: declarative rule/scoring vocabulary (no year-specific code). `validation.rs` / `limits.rs`: season and robot checks with stable error codes (e.g. `E_PROFILE`).
- `package.rs` / `registration.rs`: installed season packages (hashed manifests, revisions are immutable) and CAD-to-field registration.
- `experiment.rs` + `experiment/`: paired-seed A/B comparisons and sweeps with `stats.rs` (95% intervals, verdicts). `calibration.rs` + `telemetry.rs`: calibration profiles and fitting against measured data.

**Robot CAD and the bench** (contract: docs/PROTOTYPING_SPEC.md).
- `cad.rs` + `cad/`: one `Assembly` format from three importers (`import.rs` STEP through `tools/robot.py`, `onshape.rs` REST client, the SolidWorks exporter in `tools/solidworks`), the parts catalog (`parts.rs`, `data/parts.json`), rigid groups and joints (`links.rs`) and `derive.rs`, which writes `Robot.cad` plus findings with their basis. A match reads only `Robot.cad`, never the CAD folder.
- `soft.rs`: the only deformable-body solver. `bench.rs` + `bench/` test one mechanism with it (`solve.rs`, `report.rs`, `materials.rs`, `from_cad.rs`); matches use it for squeezed pieces when `season.soft_pieces` is on.
- `tools/convert.py` is hashed into installed packages: do not edit it for robot work. `tools/cad.py` is the packaged entry point for both converters.

**Seasons.** `seasons/*.json` are bundled synthetic seasons (not official). Official REBUILT data is generated, never hand-written: `kit/rebuilt.py --draftN` builds from fetched FIRST assets; `tools/convert.py` (Python, packaged by pyinstaller as `field-converter`) converts STEP to meshes. `kit/` (AGENT_PROMPT.md, MECHANICS.md, schema) ships inside the app for external agents authoring new seasons. User data lives in `~/.fieldlab-frc` (projects, experiments, installed seasons).

**Frontend (`web/`).** Flat directory, entry `web/main.tsx` (root `index.html`, vite defaults, no config file). React components are PascalCase `.tsx`; logic is plain `.ts` with colocated `.test.ts`. `robots.ts` (presets, `applied`/`fromSpec`), `fidelity.ts` (builder mirror of engine ranges, kept in parity with model.rs), `controls.ts` (bindings), `Field.tsx` (2D canvas / Three.js 3D).

## Working notes

- `work/` is the gitignored scratch area (venv, draft fixtures, review runs); prefer it over /tmp, which gets wiped.
- Owner edits the tree concurrently: don't `git stash`; build comparison baselines in a worktree.
- Windows builds in CI (`.github/workflows/windows.yml`) but is unverified on hardware.
