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

No code changed in this stage beyond what eb6f5c5 and 910cd2c already committed (the review below added one test and corrected one doc comment).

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
uncommitted), logs now in evidence/fidelity/final/second-run/ (moved there by the review, whose
own run is the top-level set): fmt exit 0; clippy exit 0 (2.4 s, incremental);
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

## Adversarial review (second engineer)

Base 6b9349e, implementer HEAD 53f5b9a. Every commit of the stage was read in full and the claims
were checked against the code, the tests and git, not the implementer's report.

Checked and found accurate: `git diff 812fab1 -- tests/engine.rs` (two `spinup_ticks: None,`
lines); `git diff --stat 812fab1` over every file under `tests/` at 812fab1 (only
`tests/engine.rs`); no `#[test]` or assertion line removed from `src/` or `desktop/src/`; the one
changed web expectation (`web/library.test.ts`); the legacy pins in `tests/fidelity_contract.rs`
and `tests/arena_baseline.rs` never changed after the commits that added them; `Cargo.toml`,
`Cargo.lock`, `desktop/Cargo.toml`, `package.json`, `package-lock.json`, `tools/convert.py` and
`web/controls.ts` unchanged since 812fab1; 103 commits in `812fab1..f438a6c`; schema and kit
document hash changes (875f645c to 0dd84fa1, 378bd278 to 50c317f8, 6131d0c2 to 69581cb4) and the
515 added schema lines; every public interface named in FIDELITY_SPEC 12.1 exists; the
`accel_curve` bounds, verdict thresholds, cancellation interval (64), default thread rule and
the 12.4 op payloads against the code; the performance and calibration figures against their
stage notes; the EXPERIMENT_GUIDE pairing ratios, recomputed independently from
`web/fixtures/*.json` (0.551 to 1.367, lowest 0.551, 0.560, 0.599, excluding time to first credit
and the no-difference record); the test names cited in ACCEPTANCE.

Found and fixed (commits ac21ac4 and the one after it):

1. **One confirmed review finding is untraced.** The fix notes record 36 ids and this stage two
   more, 38 of the 39 confirmed; the report implied full coverage. It now says one confirmed
   finding is not recorded by id anywhere (calibration-3, calibration-6 and docs-1 appear in no
   note) and that the report cannot say what it was. *Resolved by the lead after this stage:* the
   lead stored the review's full finding list in evidence/fidelity/final-review-findings.json. The
   39th confirmed id is docs-1 (the missing deliverables), which the documentation stages handled;
   calibration-3, calibration-6 and docs-6 are the three refuted findings. The report says so.
2. **Stale doc comment fixed instead of listed.** `src/calibration.rs` (`Uncertainty`) said `Sd`
   is "truncated at two standard deviations"; the engine clamps. Changed the word (comment only,
   outside the stage's ownership: the smallest possible change; no generated schema contains
   it). Removed it from the report's open items and P2 list.
3. **Help text had no drift guard.** The `experiment parameters` help hard-codes 19, 35 and
   "capacity to aim_error". Added `parameters_help_text_matches_the_parameter_tables`
   (src/main.rs), which reads the clap help and requires the counts and the first and last ids
   to follow `PARAMETERS` and `parameters::all()`. Checked it is not vacuous: it reads the
   generated help, not a copy of the string.
4. **Report evidence for "existing tests unchanged" was weak** ("`--numstat` has no deletions"
   does not show a file is unchanged). Replaced with the `--stat` over the 812fab1 test files and
   the in-source check above.
5. **EXPERIMENT_GUIDE.** "The spread is wider and more realistic in shape" for uncertain inputs
   was an unmeasured claim; now "wider because it includes mechanism and driver variation ...
   whether it resembles a real field has not been measured". The 10-seed/30-seed example was
   attributed to "the synthetic arena season"; it was the scratch `arena-long` timing season
   (experiment-engine.md), not `seasons/arena.json`. The diminishing-returns rule now says "per
   unit" and "at least three values", as `sweep::analyze` does.
6. **ACCEPTANCE F08, F11, F12** were plain PASS although their builder controls are only
   render-tested; each now adds "desktop walkthrough pending". The V1 gate table is unchanged.
7. **FIDELITY_SPEC 12.4** `experiment_start` omitted the `E_BENCHMARK` and `E_STALE` refusals in
   `desktop/src/experiment/ops.rs`; added. The "Fixed in stage docs" markers and D42 now name
   the stage `docs-finish` (there is no `docs.md` notes file).
8. **Report detail.** `tests/cli.sh`'s "bad-version rejection" passes because `{"version":7}`
   lacks `id` (serde error), not because of its version; the report now says so (the script is
   not owned here). `tools/bench_fidelity.sh` on macOS: `uptime` prints "load averages:", which
   the script's `sed` does not strip (cosmetic); added to the Mac checklist. Its `/proc/cpuinfo`
   line does fall back to `sysctl` on macOS because the script sets `pipefail`.

Final regression, rerun by the reviewer on ac21ac4 with a clean tree (logs in
evidence/fidelity/final/, the writer's repeat moved to second-run/): fmt exit 0; clippy exit 0;
`cargo test --release --locked --workspace -j 3` exit 0, **343 passed, 0 failed, 3 ignored**
(main 6 with the new test; every other target as before); feature suites compiled only (assets
absent); schema identical; `npm run build` exit 0; vitest 24 files, 500 passed; `tests/cli.sh`
stopped at `mktemp` without `work/` and at `import-season` with an empty `work/`; all six smoke
ledgers equal their 812fab1 pins (arena 302 to 297, 1,162 events, 1.46 s wall); 5-seed arena
compare 5.8 s, Inconclusive, results hash 03fcf4c4…, `verify` valid, `verify --rerun`
reproduced in 5.7 s. Machine as above, load average 0.9 to 3.0.

Not fixed (cannot be fixed from this repository): the final review's finding list itself is not
stored, so its counts (42, 39, 3) remain as given to the stage.

Deviations recorded by the review: `src/calibration.rs` is outside this stage's ownership list;
the change is one word of a doc comment. The new `src/main.rs` test covers the `experiment
parameters` help text, which the ownership list allows. No contract deviation.
