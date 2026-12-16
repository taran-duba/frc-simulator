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
