# Final review fixes

Fixes for the findings that the final independent adversarial review of the whole extension (diff 812fab1..HEAD) confirmed. Each section was written by the engineer who fixed that group and checked by a separate reviewer.

## fix-builder

Frontend only (`web/fidelity.ts`, `web/fidelity.test.ts`, docs). No engine, record, schema or
ledger change. Every regression test below was run on the unfixed code first and failed with the
scenario's own output, then passed after the fix. The implementer's commit (9d4b89e) was then
reviewed adversarially; the review found more wrong causes in the same note and an imprecise tail
share, fixed in the follow-up commit.

| id | What was wrong | Fix | Test |
|---|---|---|---|
| web-3 | `toForceModel` stores peak force to 0.01 N; `migrationEffect` compared F ÷ m with the setting at 1e-6 m/s², so any mass that is not a round number (120 lb = 54.43 kg, calibrated masses) produced "but this season's surface grip (×1) moves the traction limit, so standstill acceleration becomes 19.7 ft/s² instead of today's 19.7 ft/s²". The same note also blamed a held force for what the surface did (30 m/s² × 200 kg, grip 1, surface 0.8: "held to the 5000 N limit, so … 7.8 instead of 9.8", where traction caps both models and the hold changes nothing), and printed a surface grip of 1.0001 or 0.9999 as "×1" / "×1.00" while saying it moved the limit. | Root cause: the cause was inferred by elimination. Each cause is now measured on its own: the hold compares today's value with the force model on a neutral surface; the surface compares that with the season's surface. Differences within 0.01 N ÷ m (twice the worst rounding) count as the same acceleration; with surface 1 and an unheld force the values can never differ by more (min is 1-Lipschitz), so a larger difference really is the surface's. A difference too small to show is reported as kept, never as two equal numbers. A surface grip that is not exactly 1 is never printed as 1. This is better than the suggested "only when surface ≠ 1" because it also attributes the held branch correctly. | `web/fidelity.test.ts` › drivetrain response model › `rounding peak force to 0.01 N is not blamed on the season's surface grip (final review web-3)`, `a held force is not blamed for what the season's surface grip does (final review web-3, review)`, `a surface grip near 1 is never printed as ×1 when the note says it moved something (final review web-3, review)` |
| web-4 | The aim error row said "lines up to within about X", a bound, while the engine draws `aim_error × N(0, 1)` per attempt (`src/sim/driver.rs` `aim`, `random::normal`): about a third of attempts are off by more. | Hint "per attempt, standard deviation" (same pattern as the scatter rows); explanation "heading error is typically within ±X (one standard deviation); about 33% of attempts are off by more and about 4% by more than ±2X. Each attempt holds its error, redrawn every 3 s while the attempt lasts". The shares are the exact tails of `random::normal` (Irwin–Hall sum of six uniforms × √2 after centring: 32.58% beyond 1 sd, 4.35% beyond 2 sd), computed analytically in the test; the test also pins the six-uniform construction in `src/sim/random.rs`. The 3 s is the exported `REAIM_TICKS` (300), pinned to `pub const REAIM: u32 = 300;` in `src/sim/driver.rs`. | `web/fidelity.test.ts` › bot policy and driver presets › `aim error is labelled a standard deviation, not a bound (final review web-4)`, `the stated aim error tail shares are those of the engine's normal draw (final review web-4, review)` |

Also corrected in docs/fidelity/builder-fidelity-ui.md: the Known limitations no longer say the
engine behaviour is being implemented elsewhere (it is merged: drivetrain-physics.md,
reliability.md, driver-bots.md), and the stale "calibration.rs is a stub" line now names the
engine fingerprint check the builder already shows.

## fix-calibration

Fixes for the confirmed calibration findings of the final adversarial review (diff 812fab1..HEAD).
Every regression test below was written first, run against the unchanged code and seen to fail
(the failure is quoted), then the fix made it pass. All profiles, datasets and logs used are
SYNTHETIC fixtures or test-built data; the "real-mass" profile in the tests only stands in for a
profile whose source is not marked synthetic. No existing test, fixture value or legacy ledger
changed; `tests/fixtures/calibration/*` are byte-identical (`fixtures_match_the_generator`
passes). Files: `src/calibration/{apply,check,units}.rs`, `src/telemetry.rs`,
`tests/calibration.rs`, `tests/telemetry.rs`, `web/fixtures/calibration/apply-example.json`
(regenerated, one wording change), `docs/CALIBRATION_GUIDE.md`, `docs/fidelity/calibration.md`.

| Id | What was wrong | Fix | Regression test (before the fix) |
|---|---|---|---|
| calibration-1 | `validate` checked holdout independence only for the profile passed in, never for a calibration the robot already carried, nor when that profile applied nothing. A robot fitted on the holdout files was reported "Validated against holdout". | `apply` now reports an `earlier` reference when the new reference keeps an earlier calibration (calibration-4). `validate` refuses holdout status when the profile applied nothing or the apply report has an `earlier` reference, with the reason in `independence` (the earlier profile id and hash). A robot calibrated only with the given profile (re-applied) stays a holdout comparison. Chosen over "reset to builder values" (option c): a builder reset is not available from a robot, and over checking earlier profiles' sources (option b): a `CalibrationRef` does not carry them. | `holdout_needs_a_robot_calibrated_only_by_the_given_profile` (failed: `holdout dataset: none of its 2 source file hash(es) is among the 0 hashed source(s) of profile real-mass`) |
| calibration-2 | The engine `ShotInterval` kept spacings that span a `Feed jam`; the measured definition (`fit::shot_gaps`) drops them, so a robot with jams read high (0.280 s against 0.2018 s, Outside). | `shots()` collects the robot's `Feed jam` ticks and leaves out any release pair with a jam between (inclusive, as `shot_gaps` resets on a jam at the same time); the detail counts them. `Spinup` likewise leaves out runs where a jam came before the first release (a jam is not spin-up). Kind docs and the guide updated. | `shot_spacing_leaves_out_spacings_that_span_a_feed_jam` (failed: simulated 0.2800000000000001, Outside) |
| calibration-4 | A second profile replaced `robot.calibration` with a reference built only from itself: a robot holding mostly synthetic-fit values was labeled "Calibrated" with no synthetic mark; `validate` ignored the robot's own synthetic flag. | `apply` merges with the robot's earlier reference: same profile hash → elementwise max of counts (idempotent); another profile → elementwise sum; each count capped at 64 (valid total ≤ 256); synthetic is OR-ed. The status (computed from the counts by the spec rule) therefore keeps every provenance either had. Notes, summary and `ApplyReport.earlier` name the earlier reference. `validate` ORs `robot.calibration.synthetic` into `synthetic`. | `a_second_profile_keeps_the_earlier_calibration_in_status_and_synthetic_flag` (failed: "the earlier synthetic values are still in the robot") |
| calibration-5 | `export(robot, None)` on a calibrated robot labeled synthetic-fit values "builder values", with no sources: applying the export elsewhere dropped the synthetic label. | When the robot carries a reference the origin does not account for (no origin, a non-matching origin, an edited robot, or a merged reference), the notes say the values may come from that calibration (not builder defaults, not measurements) and a `robot-calibration` source (kind Other) describes it and carries its synthetic mark. The same source is added whenever a synthetic reference would otherwise export with no synthetic source. A robot with no reference exports exactly as before. | `export_without_its_origin_keeps_the_synthetic_label` (failed: notes "Every value is a builder value (provenance Default), not a measurement.") |
| calibration-7, files-2 (one defect) | `split()` built a `String` per comma before the 1024-column or row-width check, and every comment line was kept in an unbounded, cloned `Vec<String>`: a 60 MiB comma line cost about 1.5 GB, 64 MiB of `#a` lines about 2.5 GB. | `split(line, max)` stops with an error as soon as a line would exceed `MAX_COLUMNS` (header) or the header width (data rows), and trims cells in place. Comment lines are all scanned for `SYNTHETIC` but only the first `MAX_COMMENTS` = 64 are kept, each cut to `MAX_COMMENT_BYTES` = 256 at a character boundary; the rest are counted in the new `comments_omitted` field; the list is moved, not cloned. | `a_wide_line_or_many_comments_stay_within_bounded_memory` (Linux, `ulimit -v 524288` in a child shell; the pre-fix binary aborted on the comma file even at `ulimit -v 1000000`, exit 134) and `comment_lines_are_bounded_and_still_scanned_for_synthetic` (did not compile before: new constants and field) |
| calibration-8 | An `Sd` spread clamped unevenly (lower bound raised to 0 or 1 tick) has an engine mean above the stated mean, but `effective_si` reported the stated mean, `quantized` false, no note. | New `apply::engine_mean(&Variation)`: for a `Normal` whose bounds are not symmetric about its mean, the mean of the clamped draw integrated over the engine's own six-uniform (Irwin-Hall) normal; otherwise the stated mean exactly. Used for `effective_si` of transfer, jam, placement and climb times; a note states the clamp and the engine mean beyond 0.05 tick. Reporting was chosen over shifting the mean: it leaves every distribution apply already writes unchanged (no applied robot or fixture moves) and states the bias openly; shifting would also change the spread the team stated. | `an_sd_clamped_unevenly_reports_the_engine_mean` (failed: `10 vs 10.785175`, effective against the mean of 200,000 engine draws). After: 0.1076 s for 0.1 s with sd 0.1 s |
| calibration-9 | `ticks()` rounded `seconds × 100` in binary, so a decimal half tick such as 0.145 s (14.499999999999998) rounded down. | A value within 1e-9 tick of a half tick rounds away from zero; otherwise ordinary rounding. | `a_decimal_half_tick_rounds_up` (failed: 145 ms gave 14) and unit test `decimal_half_ticks_round_away_from_zero` |
| calibration-10 | The engine blocks a jam for `jam_ticks + recovery_ticks`; the guide told teams to time the jam until the next shot was possible (already including recovery), and apply gave no note. | When the applied robot has both a jam time and a recovery time above 0, the `shooter.jam_time` and `recovery.time` entries note the total block and ask to subtract recovery time from a jam timed until the next shot. Guide section 3.6 now defines `jam_time` as the measured time minus `recovery.time` when both are listed. No automatic subtraction: apply cannot know how a team timed it. | `a_jam_time_with_a_recovery_time_is_noted` (failed: empty note) |
| calibration-11 | Stage notes still said reliability was not in the engine; the `IntakeSuccess` detail suggested the engine might not model misses whenever a run drew none. | Detail now gives pickups, misses, attempts, the simulated rate and the binomial standard error of a rate over that many attempts (at the robot's `intake_success` when set). Limitation 1 of docs/fidelity/calibration.md rewritten; guide caution updated. | `intake_success_reports_attempts_and_standard_error` (failed: "…if this engine build does not model intake misses, this value is not evidence") |

Not fixed: none. Known limitations kept (documented in docs/fidelity/calibration.md limitation 10):
a `CalibrationRef` holds counts, not the fields they cover, so merged counts may overstate (never
understate); the label names only the last profile (the apply report's `earlier` and notes name
the one before). Changing that needs a model field, outside this stage's ownership and the fixed
spec sections. Records: no record format or hashed field changed; a robot's `calibration` keeps
the spec meaning (id and hash of the applied profile; status computed from the counts by the spec
rule). Only robots calibrated by two different profiles in turn get different counts than before,
and stored records are never re-derived.

Commands (real results, this worktree, 4-core machine shared, `-j 3`):

- `cargo test --release --locked -p frc-sim --test calibration` before the fixes: 23 passed, 8
  failed (the eight tests above); after: 31 passed.
- `cargo test --release --locked -p frc-sim --test telemetry` after: 13 passed.
- `cargo test --release --locked -p frc-sim`: exit 0. lib 20, main 1, arena_baseline 5 (1
  ignored, pre-existing), calibration 31, engine 60, experiment 35, fidelity_contract 6,
  fidelity_driver 24, fidelity_physics 33, fidelity_polish 11 (2 ignored, pre-existing),
  fidelity_reliability 25, stats 9, telemetry 13; no failures.
- `cargo test --release --locked -p desktop` (desktop not edited; its calibration tests use the
  changed core): 41 passed.
- `cargo fmt --all -- --check`: clean. `cargo clippy --release --locked -p frc-sim --all-targets
  -- -D warnings`: clean. `target/release/frc-sim schema | cmp - kit/season.schema.json`:
  identical.
- `sh web/fixtures/calibration/generate.sh`: one changed line ("truncated" → "clamped" in the Sd
  uncertainty text). `npm run build`: built. `npx vitest run web`: 24 files, 488 tests passed.
- Peak RSS of `frc-sim calibration fit --drive FILE --id t` (python getrusage wrapper), after
  the fix: 60 MiB comma header → exit 1 `E_TEL_HEADER at most 1024 columns`, 65.4 MB; header plus
  one 60 MiB comma row → exit 1 `E_TEL_CSV line 3: more than 2 cells for 2 columns`, 66.0 MB;
  64 MiB of `#a` lines plus the synthetic drive fixture → exit 0, 69.9 MB; the plain fixture
  13.0 MB. (The reviewer measured 1504.9 MB and 2455.9 MB before.)
- Reviewer scenarios re-run with the CLI: fit on the holdout files, apply, then `model validate
  --profile real-mass.json --dataset validation-holdout.json` → holdout false, validated false,
  independence "robot B1 already carries calibration from profile fit-on-holdout …". Fitted then
  real-mass → "Partial · profile real-mass · synthetic data". The jam profile (jam_chance 0.3,
  jam_time 0.4 s) → shot-spacing simulated 0.2 s, WithinTarget, "3 spacing(s) with a feed jam
  between the releases left out", validated. `transfer.delay` 0.1 s sd 0.1 s → effective_si
  0.10763 s with the clamp note; 145 ms → 15 ticks; jam 0.5 s + recovery 0.5 s → "about 1 s in
  all" on both entries.

### fix-calibration: adversarial review of the fixes above

An independent reviewer re-read the commit, re-ran the checks and the reviewer scenarios, and
found one gap and two misleading messages, all fixed in a follow-up commit:

- **calibration-1 hole through the calibration-5 fix (fixed).** Export a robot fitted on the
  holdout files without `--origin`, apply the export to a robot with builder values, then validate
  with the export as `--profile`: the export's only trace of the fit is its `robot-calibration`
  source (kind Other, no file hash), which no independence rule looked at, so the comparison was
  "Validated against holdout" (the same path existed before the stage, with no source at all).
  `check::independence` now refuses a profile with that source
  (`apply::stands_for_calibration`, `apply::ROBOT_CALIBRATION`). This is conservative: an export
  that gets the source only because its origin's synthetic sources were dropped is also refused.
  Test `an_export_of_a_robot_fitted_on_the_holdout_is_not_a_holdout_profile` (failed before:
  independence true).
- **Spinup and ShotInterval errors (fixed).** When every run jammed before its first release, or
  every spacing spanned a jam, the metric reported "the robot released fewer pieces than needed",
  which is false; each now says why. The "left out" count of `Spinup` counted runs with no release
  as jammed; it now counts only jam-first runs.
- **Coverage added:** `spinup_leaves_out_runs_that_jam_before_the_first_release` (with jam chance
  0.5 the simulated spin-up equals the jam-free robot's exactly, and the detail reports the runs
  left out), `merged_counts_are_capped_and_stay_valid` (ten different profiles in turn: every
  reference valid, fitted capped at 64, the last profile re-applied changes nothing), and
  `the_bounded_split_keeps_the_exact_column_and_row_limits` in tests/telemetry.rs (exactly 1024
  columns read, 1025 refused; a row one cell wide or short reports its line; quoted commas do not
  count; quote errors; a 400 × "é" comment is cut to 255 or 256 bytes at a character boundary).

Reviewed and kept: the merge rule (conservative: a robot once calibrated from a synthetic profile
stays marked synthetic until a profile is applied to a robot with builder values, which the guide
says), `engine_mean` (checked by the test against 200,000 engine draws), the half-tick rounding,
the jam and recovery notes, the bounded comment list. Results of the re-run are in the stage
result.

## fix-sim

Track `sim`, branch `fidelity/sim`. Findings sim-1 to sim-5 of the final adversarial review. Each
regression test is in `tests/fidelity_review.rs` (synthetic fixtures only). I ran each test against
the unfixed code first and saw it fail with the reviewer's numbers, then fixed the code and saw it
pass. Legacy robots and seasons take none of the new code paths: every change sits behind
`reliability.place_success`, `reliability.climb_success` or `drivetrain`. `tests/engine.rs`,
`tests/fidelity_contract.rs` (legacy ledgers) and all other existing tests pass unmodified.

| id | What was wrong | Fix | Test |
|---|---|---|---|
| sim-1 | A failed placement at a seat at floor level never dropped the piece. The release spot was `z = max(seat z, extent)`, which is a sphere exactly touching the carpet. `Physics::clear` counts touching as overlap, so all four spots were rejected and the piece stayed in the gripper. Each failure became a time-only retry. First failing run: "seat z 0: the piece stayed in the gripper". | `Game::fumble` (`src/sim/reliability.rs`) lifts the spot to at least `extent + LIFT` with `LIFT` = 1 mm. `Physics::clear` is unchanged, because legacy paths use it. Corrected the two statements in reliability.md (sections 3.5 and 6). | `a_failed_placement_at_a_floor_level_seat_drops_the_piece_on_the_carpet` (seat centre z = 0, r/2, r) |
| sim-2 | A force-model robot crept down any slope whatever its brake: 0.13 m in 10 s on an 11.5° ramp. The zero command cancelled only the horizontal velocity, and the frictionless contact let gravity add `g sin θ DT` along the slope every tick. | `Physics::drive` (force branch only) adds the change that cancels the in-plane part of gravity. It shares the same per-tick limit (`drivetrain::step`, traction cap included). The cancelling part is applied as a force through the step (`add_force`, reset after every step), not as an impulse. An impulse first made the robot slide uphill at 7 mm/s: Rapier integrates gravity per solver substep (4), so the start-of-step impulse led gravity on the early substeps. The support normal comes from the fixed floor-facing contacts (`Physics::slope_gravity`). On level ground (normal within about 0.06° of vertical) the term is exactly zero. The model now holds when standstill drive force and traction exceed `g sin θ`. While the robot still moves, the hold shares the brake limit: sliding downhill it sheds speed at about `brake_decel − g sin θ`, so with `brake_decel` below `g sin θ` it cannot stop on the slope and speeds up downhill (as before the fix). A robot already at rest holds on its standstill force even with such a brake. drivetrain-physics.md section 3.3 and the traction row document this. | `a_force_model_robot_holds_on_a_slope_within_its_force_and_traction` (five drivetrains hold, < 2 mm in 10 s; a 1 m/s² drive slides back down); `a_force_model_robot_sliding_downhill_needs_a_brake_above_g_sin_theta_to_stop` (added in review) |
| sim-3 | The contract, the `Variation::Normal` doc comment and the schema said "truncated to [min, max]", but the engine clamps (censors). | Wording only. FIDELITY_SPEC 2.2 (the `Variation` paragraph), the doc comment and the regenerated `kit/season.schema.json` now say clamped and explain the point mass and the mean shift. I did not change the sampling. Real truncation would move every recorded uncertain draw, and with one-sided bounds it biases the mean further, as the skeptic noted. Not done here because it is outside my ownership: the calibration report should give the effective mean of an `Sd` entry whose bounds are asymmetric (`src/calibration/apply.rs`). `docs/CALIBRATION_GUIDE.md:515`, `src/calibration.rs:48` and `src/calibration/apply.rs:124,188` still say "truncated at two standard deviations". That is a follow-up for the calibration owner. | `normal_variation_is_documented_as_clamped_and_draws_land_on_the_bounds` |
| sim-4 | After a climb slip with `recovery_ticks` 0, the next attempt started on the next tick with its goal at rest height. The climb controller then pulled the robot down at 37.8 m/s² (3.8 g). The contract also said a failed climb "stays on the floor", but the engine draws the outcome after the lift. | `Mechanism.slipped`, set on a slip and cleared when a new arm attempt starts. While it is set and the robot is not on a fixed floor-facing surface (`Physics::supported`, factored out of the drive gate unchanged), `candidates` starts nothing. So the fall is gravity alone, and the next lift starts from where the robot landed. I kept the draw at the top of the lift: moving it would change every existing climb-reliability replay and break the existing test `a_climb_that_always_slips_never_latches_and_the_robot_comes_back_down`. FIDELITY_SPEC 2.2 (the `climb_success` row) now states the intended behavior: the hook lets go at the top, the robot falls under gravity and retries once it is back on the floor. reliability.md sections 3.6 and 4 are updated. | `a_slipped_climb_falls_under_gravity_and_retries_only_from_the_floor` |
| sim-5 | The `LOOP_LAG` doc claimed the gain × lag bound covers the yaw acceleration limit. It does not. With no delay, a 1.5 rad turn at `yaw_accel` 0.5 peaked at 2.442 rad, and at 2 it peaked at 2.000. | `driver::turn` replaces the four heading-loop turn expressions in `Game::plan`. For a force-model robot it also caps the commanded rate at `sqrt(2 α e)`, where `e` is the error less one tick of the current yaw rate: the rate it can still brake from. Legacy robots (`alpha` None) keep the exact legacy arithmetic. Corrected the comment and driver-bots.md, and recorded the figures in drivetrain-physics.md. Why not the reviewer's gain cap `K ≤ c α / yaw_rate`: it would change the default-`yaw_accel` loops, and at low α it makes them very slow. Why the error is not also reduced by `ω × loop lag`: that removed the remaining delayed overshoot on fixed turns. But it assumes a fixed target heading, and with a 25-tick delay it stalled a bot that tracks a moving heading. The existing `heading_converges_without_sustained_oscillation_at_any_validated_delay` then saw 1 release instead of ≥ 3, so I removed it. Remaining limitation: with a turn response delay at low α, some overshoot remains. Measured peaks: 1.583 / 1.720 rad at α 0.5 with 10 / 25 ticks of delay (before: 2.645 / 2.420), and 1.669 / 1.910 at α 2 (before: 2.333 / 1.910). The default-`yaw_accel` figures of `measure_controller_delay_figures` are unchanged (1.500, 1.597, 1.565, 1.567, 1.566, 1.565). Whole matches of force-model robots at the default `yaw_accel` 12 do change wherever the cap binds (`K e > sqrt(24 e)` with the rate still under `yaw_rate`, for example aim gain 5 at `yaw_rate` 6 for errors of 0.96 to 1.5 rad) or its one-tick look-ahead binds near the target. | `heading_loop_does_not_overshoot_at_low_yaw_acceleration` (no delay: peak 1.5000 for α 0.5 to 12); added in review: `turn_is_bitwise_legacy_without_a_limit_and_never_exceeds_the_braking_rate_with_one`, `a_large_turn_at_the_default_yaw_acceleration_does_not_overshoot` |

Records: `verify` does not rerun the engine, so existing version 2 experiment records still
verify. A record that used one of the affected opt-in features no longer reproduces exactly:
floor-level fumbles, force-model robots on slopes, climb slips, and force-model heading loops at
large errors. `reproduce` reports this as a core build difference. Legacy ledgers do not move.

Commands (this worktree, release build):

- `cargo test --release --locked -j 3 --test fidelity_review`. Before the fixes: 0 passed, 5
  failed (creep 0.1299 m, peak 2.442 rad, -37.81 m/s², piece kept, schema wording). After: 5
  passed.
- `cargo fmt --all -- --check`: clean.
- `cargo clippy --release --locked -p frc-sim --all-targets -- -D warnings`: clean.
- `cargo test --release --locked -p frc-sim`: all passed. The ignored tests are the existing
  on-demand benchmark and diagnostic tests.
- `target/release/frc-sim schema | cmp - kit/season.schema.json`: identical after regeneration.

### Adversarial review of fix-sim (base 47e7262, implementer HEAD 1a22e80)

Re-ran everything on this worktree and checked the fixes against a scratch build of the base
commit (`git archive 47e7262`, separate target directory, nothing written to the repository).

- All five regression tests fail on the base build (piece kept in the gripper; creep
  0.1299 m; schema wording; the slip test's gravity bound; peak 2.4421 rad) and pass on HEAD.
- Legacy behavior: no existing test was modified (the diff adds only `tests/fidelity_review.rs`).
  `driver::turn` with `alpha` None is bit-identical to the legacy expression (new test above).
- Slope hold on level ground: with sim-5 compiled out of a scratch copy, `smoke --seed 42` event
  ledgers of the six bundled (level, synthetic) seasons with every robot on one of three force
  models were byte-identical to the base engine. With all fixes, five of the six seasons stayed
  byte-identical at `max_force` 312; the arena (bots with large heading errors) changed, from
  score 296-291 to 312-301, which comes from the sim-5 heading cap alone. At `yaw_accel` 2 the
  arena went from 186-179 to 229-247 and the sorting ledger also changed. These are synthetic
  single-seed runs, reported only to show which change moves which replay.
- A probe of a force-model robot stopped against low steps (1 to 8 cm) showed no spurious motion
  from the mean-normal support estimate (drift at most 3 mm in 10 s, 9 mm before the fix).
- Corrected: the stage notes said a robot sliding downhill with `brake_decel` below `g sin θ`
  "keeps sliding until it stops". It cannot stop on the slope and speeds up downhill at about
  `g sin θ − brake_decel` (measured 0.99 m/s², analytic 0.97, same before the fix). Notes in
  drivetrain-physics.md 3.3 and this table are fixed, and the new test pins it.
- Corrected: "default-`yaw_accel` figures are unchanged" was true of the 1.5 rad measurement but
  not of whole matches; stated above.
- Pre-fix delayed figures re-measured on the base build: `yaw_accel` 0.5 with a 10-tick turn
  delay peaked at 2.6450 rad and had not settled after 15 s (heading 1.1503 rad at the end).


## fix-experiments

Details, interfaces and commands: docs/fidelity/fix-experiments.md. Tests named here are in
tests/experiment.rs unless another file is given.

| Id | What was wrong | Fix | Test |
|---|---|---|---|
| legacy-1, legacy-2, experiment-1, files-1 (one defect) | The version 1 reader knew only the five original keys and ignored `changes`/`parameter`, so comparisons the current form writes for 6 of its 12 settings could not be imported or verified, a lanes change read as a 25 -> 25 shot-rate change, and new records got false per-lane and seconds notes. | `read_legacy` treats a record with `changes` as written with shared parameters: the setting comes from `parameter` (or is inferred from the changed keys), all 12 form settings are mapped, values use the shared conversions, and the per-lane and seconds notes apply only to records without `changes`. | `version_1_records_of_every_shared_form_setting_read_as_entered`; desktop `experiment::every_offered_setting_writes_a_comparison_the_library_reads` (real `compare()` for each setting, read through the import reader) |
| legacy-3 | The Rust zero-point count includes entries into the opponent's target; the match view counts those as own goals, under the same label. | Not changed: the count is hashed into version 2 records and recomputed from retained events by `verify`, so a new meaning would break stored records. The doc comment no longer claims an exact port, and the experiment metric table explains the row (`metricNotes`). | `zero_point_entries_count_either_alliance_target`; web/experiments.test.ts "say which entries zero-point entries count" |
| experiment-2 | Sweeps and one-setting records over a driver parameter on an unprofiled bot carried no note that some runs also switch on the profiled behaviour. | One-setting records start their limitations with the parameter's caveat; sweeps whose values mix unprofiled and profiled runs name them in limitations and analysis notes. | `records_name_the_profiled_behaviour_a_first_driver_field_switches_on` |
| experiment-3 | A sweep over an optional metric dropped every seed where any value lacked it and then said no seed finished; the no-spread sentence blamed the seeds. | New sweeps refuse `focus.first_credit_s` and `focus.auto_completed_s` (`E_METRIC`); stored ones still verify and now say per value how many finished seeds lacked the metric; the incomplete sentence counts finished seeds; the no-spread sentence is about the metric. The derivation of stored statistics is unchanged. | `sweeps_refuse_optional_metrics_and_explain_missing_ones`; tests/stats.rs `a_constant_difference_is_described_as_this_metric_not_the_seeds` |
| experiment-4 | An inconclusive result was presented as equivalence ("Treat A and B as equivalent"). | The headline states the range the interval allows in the metric's direction and says equivalence holds only if a difference that large would not matter to the team. The two sentences existing tests pin are kept and qualified. | web/experiments.test.ts "an inconclusive interval is not called equivalence" |
| experiment-5 | The uncalibrated-robot sentence counted both arms' lists as robots ("2 of 2 robots" for one robot). | The sentence now says it counts each arm's robots and gives each arm's share. A distinct count was not used because the existing provenance test pins "6 of 8 robots use uncalibrated". | `uncalibrated_robots_are_counted_per_arm_and_say_so` |
| experiment-6 | `arm_time` was offered and run on an arm that neither places nor climbs; a hand-written spec skipped the usefulness check. | `arm_time` has a `useful` rule; `run`/`run_with` check `available` for new single-variable specs; `reproduce` does not, so stored records reproduce. | `arm_time_is_refused_when_the_arm_neither_places_nor_climbs` |
| experiment-7 | A sweep named an arbitrary value best when values tied for the best mean. | The record field keeps its rule (the desktop test `sensitivity_job_saves_a_verified_sweep` pins a number for a real tie, and stored records must verify); a limitation says no value is best, `sweep::unique_best`/`bestOf` return none on a tie and every view uses them, and the list row shows "no single best mean" (`best_shared`). | `a_tie_for_the_best_mean_names_no_best_value`; web/experiments.test.ts "a tie for the best mean"; web/ExperimentWorkspace.test.tsx "a sweep whose best mean is shared" |
| web-1, docs-2 | Experiment provenance never said "modified since calibration", so an edited B looked the same as A. | `RobotProvenance.modified` from `calibration::apply::modified`, checked by `verify`/`verify_sweep` when present; the web appends "modified since calibration". The label text is unchanged (an existing test pins it). Older records carry no flag. | `provenance_says_modified_since_calibration`; web/experiments.test.ts "a robot edited since calibration" |
| web-2 | A rebuilt Archetype/Alliance robot silently kept A's force-limited drivetrain (so the build's acceleration never ran), reliability, driver and calibration. | `keptBlocks` notices for each kept block, shown by `check`; the form note lists them. | web/experiments.test.ts "a rebuilt robot names the blocks it keeps" |
| web-5 | "Nominal: ... drivers do not vary" was false for bots with steering noise. | Reworded in the web label and the Rust limitation. | web/experiments.test.ts "nominal inputs do not claim" |
| files-3 | A missing `--out` folder was found only after every trial, with a raw error. | `new_path` requires the folder to exist and take a new file before the run; every write failure is `E_WRITE`. | src/main.rs `new_paths_need_a_folder_that_takes_a_new_file` |
| files-4 | The CLI had no fallback when a no-clobber link is unsupported (FAT/exFAT on macOS). | `write_new` falls back to an exclusive create, as the desktop library does. Not exercised on a real FAT volume. | src/main.rs `an_unsupported_no_clobber_link_falls_back_to_an_exclusive_create` |
| files-5 | Experiment commands failed when the binary was started through a symbolic link on macOS. | The executable path is canonicalized; if hashing still fails the record has no build hash and stderr says why. Not exercised on macOS. | src/main.rs `the_build_hash_follows_a_link_to_the_executable` |

Review corrections (second engineer): the lane-change note no longer claims the total rate is
always kept (the cycle range can clamp it); the sweep's driver note says "no behavioural driver
profile" (a label-only block counts), tested by `a_label_only_driver_block_counts_as_unprofiled_in_a_sweep`;
`optional_metrics_are_exactly_those_a_finished_match_can_lack` checks `Metric::optional` against
the metric functions; docs/CALIBRATION_GUIDE.md 7.3 no longer says experiment records omit the
modified flag (docs-2; outside the ownership list, one sentence).
