# Stage fix-experiments: final-review findings on experiments

Track `lab`, branch `fidelity/lab`. Fixes the confirmed findings of the final adversarial review
that fall in the experiment files. Per-finding summary: docs/fidelity/final-review-fixes.md,
section `fix-experiments`. All test data added here is SYNTHETIC (built in code from
seasons/range.json, seasons/stack.json or the synthetic arena, or hand-written numbers) and
labelled so in the tests.

## What was built

1. **Version 1 comparisons written with shared parameters read back** (legacy-1, legacy-2,
   experiment-1, files-1). `src/experiment/legacy.rs` now tells the two version 1 layouts
   apart by the `changes` member. Records without it (written before the form shared the
   builder's parameters) read exactly as before, with the per-lane and seconds notes. Records
   with it are described by the form's setting: `parameter` when present, otherwise inferred
   from the changed keys (lanes before cycle, interval before batch). All 12 settings the form
   offers are mapped (`FORM_SETTINGS`): capacity, speed, accel, yaw_rate, grip, mass,
   shot_rate (total rate), lanes (lanes and cycle; a note gives the kept total rate),
   intake_rate, pickup_batch (no core parameter: read as a count, id `pickup_batch`), handoff
   (core `transfer_time`) and arm_time. A `changes` key the setting does not write, or an
   unknown `parameter`, is refused.
2. **Zero-point entries** (legacy-3). The stored count keeps its meaning (either alliance's
   target): it is hashed into every version 2 record and recomputed from retained events, so
   changing it would break stored records. The doc comment no longer claims an exact port of
   web/metrics.ts, and the experiment metric table shows `metricNotes`: what the row counts, and
   that time to first credit and route time cover only the seeds that produced them.
3. **Sweeps** (`src/experiment/sweep.rs`).
   - experiment-3: a new sweep refuses a metric a finished match can lack
     (`Metric::optional`: `focus.first_credit_s`, `focus.auto_completed_s`) with `E_METRIC`.
     The web form never offered them. A stored sweep over one still verifies, and its
     limitations now say per value how many finished seeds lacked the metric instead of "No
     seed finished in both arms"; the incomplete sentence counts seeds every value finished.
     The no-spread sentence (src/stats.rs) is about "this metric", not the seeds.
   - experiment-7: a tie for the best mean. `analysis.best` keeps its rule (first tied value in
     ascending order) because the desktop test `sensitivity_job_saves_a_verified_sweep` pins a
     number for a real tie and stored records must verify. New: a limitation says the values
     share the best mean; `sweep::unique_best` (absent on a tie) is what the views show
     (`bestOf` in web/experiments.ts, the list row's new `best_shared` flag: "no single best
     mean").
   - experiment-2: when a driver parameter is swept on a bot without a behavioural profile and
     the values mix unprofiled and profiled runs, the limitations and analysis notes name them.
4. **Experiments** (`src/experiment.rs`).
   - experiment-2: a one-setting record whose parameter has a caveat on the focus robot starts
     its limitations with it.
   - experiment-5: the uncalibrated-robot sentence states that it counts each arm's robots and
     gives each arm's share ("Counting the robots of A and B separately, 2 of 2 robots ... (1 of
     1 in A, 1 of 1 in B)"). The distinct count was not used because the existing test
     `provenance_states_calibration_inputs_driver_and_role` pins "6 of 8 robots use
     uncalibrated".
   - experiment-6: `arm_time` has a `useful` rule (the arm must place or climb), so `parameters`
     lists it unavailable with the reason and `single_variable` and new sweeps refuse it.
     `run`/`run_with` check `available` for a new hand-written single-variable spec
     (`check_new`); `reproduce` reruns through `execute` without that check, so stored records
     reproduce as before.
   - web-1 and docs-2: `RobotProvenance.modified` (`calibration::apply::modified`), present for
     calibrated robots, absent otherwise and in older records. `verify` and `verify_sweep` check
     it when present. `calibration_label` keeps its wording because the existing provenance test
     pins it for a calibration reference whose fingerprint does not match.
5. **CLI files** (`src/main.rs`).
   - files-3: `new_path` (used by every command with `--out`, experiments and calibration
     alike) requires the folder to exist and take a new file (a probe temp file, removed again)
     before anything runs. Every `save_new` failure is `E_WRITE`.
   - files-4: `write_new` falls back to an exclusive create when the no-clobber link fails with
     anything but AlreadyExists, as desktop/src/experiment/store.rs does. Duplicated rather than
     shared: the CLI binary cannot use desktop code, and moving it to src/package.rs is outside
     this stage's files.
   - files-5: `build_hash` hashes the canonicalized executable path; if that still fails, the
     record has no build hash and stderr says why.
6. **Web** (`web/experiments.ts`, `web/ExperimentWorkspace.tsx`).
   - experiment-4: the inconclusive headline says what the interval allows ("consistent with B
     anywhere from 12.6 points worse to 2.97 points better than A per match") and no longer says
     "Treat A and B as equivalent". With 30 seeds it says A and B can be treated as alike only if
     a difference that large would not matter to the team. The two sentences the existing tests
     pin are kept and followed by the qualification.
   - web-5: the Nominal label no longer says drivers do not vary; the Rust sentence in
     src/stats.rs was reworded the same way.
   - web-1: `valuesSource` appends ", modified since calibration"; the Provenance table therefore
     shows A and B separately when only B was edited.
   - web-2: `keptBlocks` names what a rebuilt robot keeps from the slot (force-limited drivetrain,
     so the build's acceleration is not used; reliability; driver profile; calibration
     reference; shooter spin-up). `rebuild` adds these to its notices, so `check` shows them,
     and the Archetype form note lists them.

## Public interfaces added or changed

- `frc_sim::experiment::metrics::Metric::optional(&self) -> bool`
- `frc_sim::experiment::sweep::unique_best(&SweepRecord) -> Option<f64>`
- `frc_sim::experiment::sweep::assemble(..)` is now `pub` and `#[doc(hidden)]` (tests build a
  record a current run would refuse, as older builds wrote them).
- `frc_sim::experiment::RobotProvenance.modified: Option<bool>` (serde default, skipped when
  absent).
- Desktop `Entry.best_shared: bool` (serde default, skipped when false).
- Web: `metricNotes`, `bestOf`, `keptBlocks`, `RobotProvenance.modified?`, `Row.best_shared?`.
- CLI: `E_WRITE` before the run for a missing or unwritable `--out` folder; `E_METRIC` for a
  sweep over an optional metric.

## Commands and results (run in this worktree)

- `cargo fmt --all -- --check`: clean.
- `cargo clippy --release --locked --workspace --all-targets -- -D warnings` (with `-j 3`):
  clean (exit 0).
- `cargo test --release --locked --workspace` (with `-j 3`): exit 0. desktop 42 passed;
  frc-sim lib 19, bin 4, arena_baseline 5 (1 ignored, unchanged), calibration 23, engine 60,
  experiment 43, fidelity_contract 6, fidelity_driver 24, fidelity_physics 33,
  fidelity_polish 11 (2 ignored, unchanged), fidelity_reliability 25, stats 10, telemetry 11.
- `target/release/frc-sim schema | cmp - kit/season.schema.json`: identical (no model types
  changed).
- `npm run build`: built. `npx vitest run web`: 24 files, 495 tests passed.
- Regression checks against the previous code: the new core tests
  `version_1_records_of_every_shared_form_setting_read_as_entered`,
  `arm_time_is_refused_when_the_arm_neither_places_nor_climbs`,
  `records_name_the_profiled_behaviour_a_first_driver_field_switches_on`,
  `uncalibrated_robots_are_counted_per_arm_and_say_so`,
  `a_constant_difference_is_described_as_this_metric_not_the_seeds` and the web
  `metricNotes` test were run against the previous code and failed; the tests for
  experiment-3, experiment-7 and web-1 call interfaces added here, so on the previous code they
  do not compile (the reviewer's recorded runs show the previous behaviour).
- CLI spot checks (synthetic seasons, 2 seeds): `experiment compare ... --out missing-dir/rec.json`
  exits with `E_WRITE ... the folder ... does not exist` before any trial; a compare started
  through a symbolic link to the binary writes a record with a build hash; a sweep over
  `focus.first_credit_s` is refused with `E_METRIC`; a `risk` sweep 0.5, 0.9, 0.1 on arena B1
  names the unprofiled 0.5 in its limitations and verifies.

## Known limitations and deviations

- legacy-3 is fixed by disclosure, not by changing the count: the stored meaning is kept for
  record compatibility. The experiment views and the match view still show different numbers
  for an entry into the opponent's inactive target, now with a note saying why.
- experiment-7: the record field `best` still names the first tied value; only the views,
  the list row (new rows; a row cached before this stage shows its old text until it is
  rebuilt) and a limitation say there is no single best.
- experiment-5: the sentence keeps the per-arm total for the existing test; it says so.
- web-1/docs-2: the record flag is structured (`modified`), the label text is unchanged; records
  written before this stage carry no flag and are not checked for it.
- files-4 was not exercised on a real FAT/exFAT volume (Linux container); the fallback is
  tested by injecting an Unsupported link error. files-5 was not exercised on macOS; the test
  hashes through a symbolic link on Linux.
- The CLI `--out` probe creates and removes a temporary file in the target folder before the
  run.

## Adversarial review (second engineer)

The implementer's commits bd2ceb4..7bd09e5 were read in full and the checks re-run in this
worktree. Every finding is addressed as the table in final-review-fixes.md says; the
deviations above (legacy-3 by disclosure, experiment-7 keeping the record's `best` rule,
experiment-5 keeping the per-arm total, the unchanged `calibration_label` text, experiment-4
keeping the two sentences existing tests pin) were checked against the code and tests that
force them (`verify` recomputes metrics from retained events and recomputes `best`; the desktop
test `sensitivity_job_saves_a_verified_sweep`; `provenance_states_calibration_inputs_driver_and_role`
pins "6 of 8 robots use uncalibrated" and a label for a mismatched fingerprint;
web/experiments.test.ts pins the two inconclusive sentences). No existing test was changed.

Corrections made in review:

- The lane-change note on version 1 records said the form kept the total shot rate "as close as
  whole ticks allow". The form also clamps the cycle to its allowed range, so the note now says
  "as far as whole ticks and the allowed cycle range permit"; it still states the stored totals.
- The sweep's driver-profile note said "Robot X has no driver profile" also for a driver block
  with only a label, which the caveat rule (no behavioural field) covers. It now says "has no
  behavioural driver profile". New test `a_label_only_driver_block_counts_as_unprofiled_in_a_sweep`.
- `Metric::optional` is a hard-coded key list. New test
  `optional_metrics_are_exactly_those_a_finished_match_can_lack` derives the answer from the
  metric functions (a real arena match with the first credit and route completion removed), so
  a metric added later that can be absent fails the test instead of being silently matched away.
- A misleading comment in `summarize` (it said both arms are no longer counted, while the
  sentence deliberately counts each arm) was corrected.
- docs/CALIBRATION_GUIDE.md section 7.3 still said experiment records do not carry the
  "modified" flag, contradicting the fix for docs-2. One sentence was corrected. This file is
  outside this stage's ownership list; the change is the smallest that removes the contradiction.

Review commands (this worktree, after the corrections):

- `cargo fmt --all -- --check`: clean.
- `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings`: clean.
- `cargo test --release --locked --workspace -j 3`: all pass; desktop 42, lib 19, bin 4,
  arena_baseline 5 (1 ignored, pre-existing), calibration 23, engine 60, experiment 45,
  fidelity_contract 6, fidelity_driver 24, fidelity_physics 33, fidelity_polish 11 (2 ignored,
  pre-existing), fidelity_reliability 25, stats 10, telemetry 11.
- `target/release/frc-sim schema | cmp - kit/season.schema.json`: identical.
- `npm run build`: built; `npx vitest run web`: 24 files, 495 tests passed (run before the
  review corrections, which touched no web file).
- CLI: `experiment compare ... --out <scratch>/missing/rec.json` exits with `E_WRITE ... the
  folder ... does not exist` before any trial; `experiment sweep ... --metric
  focus.first_credit_s` exits with `E_METRIC`.

Remaining limitations found in review (not fixed):

- A version 1 record written in the short development window between commits 7807250 (web form
  switched to total-rate entry) and 8701f9e (desktop started writing `changes`) would have no
  `changes` and would be read with the original per-lane semantics. No release was made in that
  window, so no such record is expected.
- The desktop's own version 1 `compare()` still hashes `current_exe()` without resolving a
  symbolic link (files-5 was about the CLI); the macOS app bundle does not start through one.
