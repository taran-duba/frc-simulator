# Stage notes: docs-finish

Track `fix`, branch `fidelity/fix`. Final deliverables of the engineering fidelity extension and
the final regression. Written December 16, 2026.

## Resume state

The worktree was clean when this stage resumed (`git status --short` printed nothing). An earlier
writer on this stage had committed eb6f5c5, 910cd2c and f438a6c: the `experiment parameters
--all` flag and help text, FIDELITY_SPEC section 12 with the corrections to sections 1 to 7,
EXPERIMENT_GUIDE, README, READINESS, the kit/MECHANICS.md clause and the stage-note fix markers.
Checked here:

- `--all` help text: the default listing is `PARAMETERS` (19 rows, `capacity` to `aim_error`),
  `--all` prints `parameters::list_all` (35 rows, `brake_decel` to `reaction_jitter` added).
  Matches `src/experiment/parameters.rs`; test `parameters_lists_the_original_rows_and_all_with_the_flag`.
- Section 12 constants spot-checked against the code: `REAIM` 300, `NUDGE` 0.5, `LAUNCH_CEILING`
  30, `LOOP_LAG` 0.5, `TRAFFIC` 1.5, `ft/s²` accepted as a unit, 19 + 16 parameters.
- kit/MECHANICS.md clause against `free_stand` in `src/sim.rs` and the tests
  `a_profiled_bot_shoots_from_a_free_pose_when_its_stand_off_is_in_a_zone` and
  `a_profiled_bot_skips_a_target_with_no_free_firing_pose`.
- EXPERIMENT_GUIDE section 1 ratios recomputed from `web/fixtures/*.json` (sd of B − A divided by
  √(sd A² + sd B²), every metric but time to first credit): archetype focus direct points 1.36,
  alliance match margin 1.26 (correct). The old text named 0.55 and 0.60 as "the lowest values";
  the archetype record's opponent score is 0.56, so the sentence now gives the full range (0.55 to
  1.37 over the five records with a difference) and all three low values, and says a ratio of 1 is
  what independent runs give and that five-seed ratios are rough. Workspace wording checked against
  `web/experiments.ts` (`headline`, "anywhere from … worse to … better", provisional below 30
  seeds, "no single best mean").

## What this stage added

| File | Change |
|---|---|
| docs/FIDELITY_REPORT.md (new) | Implementation and verification report |
| STATUS.md | New top entry; title date; one older statement about the single saved comparison marked superseded |
| ACCEPTANCE.md | New section "Engineering fidelity extension · acceptance criteria" (F01 to F22), inserted after the V1 gate table; the V1 table is unchanged (`git diff --numstat` 31 added, 0 removed) |
| docs/EXPERIMENT_GUIDE.md | Section 1 ratio sentence corrected (above) |
| docs/FIDELITY_SPEC.md | Section 12.5 link to these notes (was `docs.md`) |
| docs/fidelity/docs-finish.md | These notes |
| evidence/fidelity/final/*.log | Final regression logs |

No code changed in this stage beyond what eb6f5c5 and 910cd2c already committed.

## Final regression

Machine (machine.log): Intel Xeon Processor @ 2.30 GHz, x86_64, 4 logical cores shared with
other engineers, 15 GiB, Linux 6.18.44, rustc 1.97.0, node 22.23.5. First run on f438a6c (this
stage's documentation edits uncommitted; no code, test or schema file modified), logs in
evidence/fidelity/final/first-run/. The table below is that first run.

| Command | Real result | Log |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0 | fmt.log |
| `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings` | exit 0, 19.4 s | clippy.log |
| `cargo test --release --locked --workspace -j 3` | exit 0; 342 passed, 0 failed, 3 ignored (desktop 42, lib 20, main 5, arena_baseline 5 + 1 ignored, calibration 34, engine 60, experiment 45, fidelity_contract 6, fidelity_driver 24, fidelity_physics 33, fidelity_polish 11 + 2 ignored, fidelity_reliability 25, fidelity_review 8, stats 10, telemetry 14; reefscape, reference and doc tests 0) | test.log |
| `cargo test --release --locked -p frc-sim -j 3 --features reference,reefscape --no-run` | exit 0, compile only; the assets these suites read under `work/` are absent | features-no-run.log |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical | schema.log |
| `npm run build` | exit 0 | npm-build.log |
| `npx vitest run web` | 24 files, 500 tests passed, none skipped | vitest.log |
| `sh tests/cli.sh` | exit 1 at `mktemp` (no `work/`); rerun with an empty `work/`: schema, validate, smoke events and bad-version checks passed, then exit 1 at `import-season --definition work/rebuilt.json` (file absent). `work/` removed afterwards | cli.log |
| `frc-sim smoke --definition seasons/<name>.json --seed 42`, six seasons | all complete and conserved; all six ledger hashes equal the 812fab1 pins; arena 302–297, 1,162 events, 1.60 s wall | smoke.log |
| `frc-sim experiment compare --definition seasons/arena.json --slot 0 --parameter speed --value 3.8 --seeds 5` | 6.10 s wall, Complete, 5 pairs, Inconclusive (−3.2, −13.53 to +7.13); `verify` valid; `verify --rerun` reproduced, 5.77 s | experiment-compare.log |

The scripts that produced these logs were kept outside the repository (scratch); each log starts
with the exact command, date, commit and load average and ends with exit code and wall time.

### Repeat after the last documentation edit

Rerun of both scripts on d417f20 (report, STATUS and ACCEPTANCE committed; only these notes
uncommitted), logs in evidence/fidelity/final/: fmt exit 0; clippy exit 0 (2.4 s, incremental);
`cargo test` 342 passed, 0 failed, 3 ignored (same per-target counts); features `--no-run` exit 0;
schema identical; `npm run build` exit 0; vitest 24 files, 500 passed; `tests/cli.sh` stopped at
the same two points; the six smoke ledgers equal the pins (arena 1.46 s wall, p99 179 µs); the
5-seed compare took 6.09 s with the same results hash 03fcf4c4… and `verify --rerun` reproduced
it in 5.64 s. After this repeat only the report's section 6 wording, two figures in STATUS and
ACCEPTANCE (6.1 s, 6.09 s) and these notes changed.

## Decisions

- The review counts (42 findings, 39 confirmed, 3 refuted) come from the review summary given to
  this stage; the finding list is not in the repository. The report says so and lists the 36 ids
  the fix notes record, plus docs-3 and docs-4 handled here.
- ACCEPTANCE criteria are strict: anything checked only by render tests is "PASS (automated) ·
  desktop walkthrough pending"; telemetry is PARTIAL (no real export); backward compatibility is
  PASS only for the bundled seasons and BLOCKED for the official ledgers here.
- `tools/bench_fidelity.sh` was read, not changed (outside ownership): `date +%s.%N` is a GNU
  extension; the report tells the owner how to check it on the Mac.

## Known limitations

- Nothing was run on macOS or in the desktop app. The official-asset suites and the rest of
  `tests/cli.sh` were not run.
- `src/calibration.rs` line 48 still says "truncated at two standard deviations" in a doc
  comment (the engine clamps). Outside this stage's ownership; listed in the report.
- Counts of the final review cannot be re-derived from the repository.

## Deviations from the contract

None. Sections 1 to 7 of FIDELITY_SPEC were not edited in this stage (the earlier writer's
corrections are listed in 12.3).
