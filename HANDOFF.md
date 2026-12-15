> Superseded on December 15, 2026. Current state, evidence and next steps are in STATUS.md and ACCEPTANCE.md (PRD review remediation). The text below is the December 14 handoff, kept for history.

# Claude Opus 5.5 handoff · Fieldlab FRC · December 14, 2026

**Resume in the existing working tree at `/Users/tduba/dev/frc-simulator`. Preserve the uncommitted implementation.** The owner paused development to request this handoff. Their active goal is a genuinely playable REEFSCAPE season and completion of the kickoff readiness review. Keep all new mechanics season independent, with Rust/Rapier authoritative across CLI and desktop. The owner chose scoring throughput after one setting change as the guided experiment. Target V1 is December 20.

## Start here

1. Run `git status -sb` and `git diff --stat`. Local main is ahead of origin/main by a55ce25 and 7e96a45. All gameplay changes below are **uncommitted**. The new generator and integration tests are untracked. Preserve them. Leave the preexisting untracked pnpm-lock.yaml alone. Do not reset, clean, publish, or overwrite installed revisions.
2. Read AGENTS.md, PRD.md, SEASON_KIT_SPEC.md, STATUS.md, ACCEPTANCE.md and `/Users/tduba/Downloads/fieldlab-kickoff-readiness-review.md` in full. See docs/READINESS.md and docs/KICKOFF.md for prior evidence. Earlier statements that 2025 is field-only describe the committed baseline. Impeccable was used for the earlier audit. Check applicable local tool instructions.
3. **Test the latest changes first.** The final Rust CLI and package exist. Desktop distribution and embedded kit are stale. The last edits added referee removal, changed the field and updated the net trajectory. They need fresh regression, release packaging and native verification. No 2025 installation was performed in the owner's HOME.

```sh
cargo fmt --all -- --check
cargo clippy --release --locked --workspace --all-features --all-targets -- -D warnings
cargo test --release --locked --workspace --features reference,reefscape
npm test && npm run build
node tests/registration.mjs && python3 tests/registration.py
sh tests/cli.sh && work/venv/bin/python tests/cube.py
python3 tests/reef_registration.py
target/release/frc-sim validate-season --package work/reef/study1
```

The reference tests consume existing ignored local drafts. The reefscape feature requires work/reef/study1. Do not weaken failures. Run scripts located **inside work/** with python3 -P because work/types.py shadows stdlib. Disk space was about 7 GB free. Avoid redundant full STEP copies.

## What is in the working tree

- tools/reefscape.py generates the source-specific study from local inputs. It declares six robots, 126 CORAL and 18 ALGAE, feeds, both processors, opposing human returns, nets, all four levels on six faces per side, six cages, leave, park, qualification points and coop thresholds. Default is all deep. Use --shallow B1 R3 and a fresh --revision for another configuration. The CAD depiction of cage heights is fixed. Latest geometry adds the center upright and four diagonal loading walls. No year or game ID belongs in runtime logic.
- src/model.rs, physics.rs, rules.rs and sim/ implement typed hollow tubes with twelve compound walls, yawed blocks, typed placement sockets with obstruction/clearance, phase values and groups, elevated pickup, rectangular descending sensors, identity-preserving station-to-source transfer, bot phase restrictions, end-of-phase robot predicates and opposing counters. src/sim.rs owns piece transforms and previews. Bots reserve separate approaches and avoid catching their own rising shots. Keep old optional fields absent on serialization for legacy config hashes. Regenerate kit/season.schema.json with the release CLI after schema edits.
- web/Field.tsx renders tube geometry and rotations, pegs, obstacles and net outlines. web/main.tsx adds Projects → Refresh seasons, placement levels, ready actions, inventory, counters and paused removal. In Simulate choose Drive B1 now. WASD, J/L, left Shift intake, hold P to place, K/Space shoot, C climb, V supply dump. Driver input begins in Drive. Inspecting a slot and assigning the driver are different. tests/walkthrough.js and .py include an isolated 2025 path.
- Latest addition spans src/sim/station.rs, src/sim.rs, src/model.rs, src/rules.rs, desktop/src/main.rs and web/main.tsx. Manual dislodge while paused should return the same ID to Rapier, remove one credit, decrement the level counter and allow replacement. Restore::Slot retains branch credit. Restore::Group debits lowest occupied credit and restores in reverse order within the side/type/group. This path **has not been exercised** by bot smoke. Add direct tests for auto placement → drive removal → replacement by another piece, mixed-value pooled troughs, duplicate removal, occupied release clearance, stale IPC epochs, preservation of AUTO RP and inventory. Verify counters, ledger, display and conservation. Check the native form with an actual seated piece.
- Important remaining fidelity limits include fixed two-position troughs per face, no automatic knock-off, dynamic stacking or net bounce, simplified timed seating and processor transfer, estimated material/launcher/robot values, simplified cage contact and no comprehensive referee automation. Do not downgrade unsupported mandatory mechanics to gain acceptance. Review CAD branch positions, projected bore fit, pickup and collision extents, park/leave boundaries, cage clearance and real human play. Check the UI for level selection while paused and after resetting. Confirm possible launch of a non-shootable piece is intentional. Add placement selection to autos if required. All changes must preserve REBUILT.

## Evidence and exact fixture

- Latest ignored work/reef/study1/season.json SHA-256 is 4037842189cad653f6518771787e42ea7f813989e58f503b700f2cabbd90169d. Release CLI import from prepared cache succeeded. [Three current headless matches](evidence/reef-study1.jsonl) via `python3 tests/matches.py work/reef/study1` reached 15,600 ticks, six robots and 144 pieces. Seed 42 scored 287–320 twice with 548 events and ledger 04a806dd79a6beffb0baa6e707ac4b149f17f4cbdf01973a25556ec95547afaa. Seed 43 scored 291–286. These are functional smoke checks only.
- **Earlier iteration only** in work/reef/intermediate-fixed. work/reef/tests2 records the hollow-bore physics unit and six source tests passing, including independent event values/ranking, obstruction, four levels, identity and return. work/reef/walk records the native sandbox, L3 selection, 2D/3D tag pixel toggles, cameras and STEP pixel toggle. work/walk14 records the edited REBUILT native run and CLI ledger replay (182–195, 1,546 events). These predate final changes. The old 289–288 result is obsolete. Do not reuse as current proof.
- Inputs stay local. See evidence/reef13.log for source hashes and recovery. work/reef/input holds 2025GameManual.pdf, REEFSCAPE FIELD (FE-2025).step and the AndyMark layout. work/reef/manual.txt is extracted text. The matching work/reef/welded.json is WPILib v2026.2.2 welded. work/reef/prepared holds 1,749 parts and 1,619,918 triangles. tests/reef_registration.py reproduces welded-alignment.json, checks 22 tags, rejects the wrong variant and verifies hidden dynamic counts. Never ship the official source assets or local caches.
- To regenerate after changing the generator, use a fresh revision and output folder. Keep study1 intact. Update the test paths if advancing the reference. The generator writes work/reef/season.json. The native import test must use the definition matching the intended package.

```sh
cargo build --release --locked -p frc-sim
target/release/frc-sim schema > kit/season.schema.json
python3 tests/reef_registration.py
python3 tools/reefscape.py --revision study2
target/release/frc-sim import-season --definition work/reef/season.json --tags work/reef/welded.json --prepared work/reef/prepared --out work/reef/study2
```

## Finish this checkpoint

Update kit/MECHANICS.md (currently excludes non-spheres), kit/AGENT_PROMPT.md, docs/READINESS.md, docs/KICKOFF.md (refresh now exists), README.md and create docs/REEFSCAPE.md with setup, controls, sources and approximations. Then rebuild and test. Run the two native walkthroughs sequentially. They use an isolated HOME.

```sh
npm run build && cargo build --release --locked -p desktop --features walkthrough
caffeinate -di python3 tests/walkthrough.py --reefscape
caffeinate -di python3 tests/walkthrough.py
npm run bundle
cli="target/release/bundle/macos/Fieldlab FRC.app/Contents/Resources/frc-sim"
caffeinate -di python3 tests/desktop_run.py --step 'work/reef/input/REEFSCAPE FIELD (FE-2025).step' --definition work/reef/study1/season.json --tags work/reef/welded.json
python3 tests/matches.py work/reef/study1 --cli "$cli"
python3 tests/matches.py work/draft13 --cli "$cli"
```

Compare REBUILT against evidence/matches13.jsonl. Prior unedited seed 42 was 204–184, seed 43 was 180–196. Investigate any drift. Verify bundled schema equality, install validated study with `"$cli" install-season --package work/reef/study1` if absent and confirm Projects → Refresh seasons → reefscape-study@study1 opens. Preserve draft13. Update STATUS.md and ACCEPTANCE.md with actual commands, results and blockers. After a clean source checkpoint run `work/venv/bin/python tests/kickoff.py` (checks source against HEAD). Keep evidence small and omit user assets.

**Release remains open.** G06 physical controller, G13 sustained foreground benchmark and G15 real native picker/user workflow lack passing evidence. Earlier foreground test stopped at 10.5 s. Headless timing cannot pass G13. K01 requires a fresh external-agent rehearsal with only the source inputs and documented kit, elapsed time, transcript and untouched source. This development exercise changed the engine and used a hand-authored generator. Keep it separate from that rehearsal. K02–K06 still require follow-up per ACCEPTANCE.md. No full-game certification or V1 release claim.
