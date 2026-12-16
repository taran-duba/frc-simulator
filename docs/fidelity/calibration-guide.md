# Stage notes: calibration-guide

Track `fix`, branch `fidelity/fix`. Written December 16, 2026.

## What was built

`docs/CALIBRATION_GUIDE.md`: a calibration guide for YETI Robotics (AdvantageKit and
AdvantageScope users with no measured Fieldlab data yet). Sections: what calibration is and is
not, provenance and status rules, synthetic labeling; equipment and setup; test protocols per
quantity group matching the estimators in `src/telemetry/fit.rs`; getting data out of
AdvantageKit (neutral CSV columns, column maps, sparse exports, event CSV); fitting; building a
profile by hand (units, `Range` versus `Sd`); applying (CLI, desktop status, "modified since
calibration"); validating (dataset format, independence rule, tolerance table with simulated
versus `NotSimulated` per kind, what to do when outside tolerance); keeping it honest; a worked
example on the shipped SYNTHETIC fixtures only.

The guide embeds two small helper scripts (Python 3, standard library only) as code blocks, not as
files in the repository: `bool_events.py` (logged booleans to an event CSV, one event per rising
edge) and `measure_drive.py` (AccelTime, Traversal and StoppingDistance metrics with the
definitions `frc-sim model validate` uses, optional column map). No code, test, fixture or other
doc was changed.

Files: `docs/CALIBRATION_GUIDE.md` (new), `docs/fidelity/calibration-guide.md` (this file).
No public interfaces were added.

## How the guide was checked

Every statement was written against the source: `src/calibration.rs`, `src/calibration/units.rs`,
`src/calibration/apply.rs`, `src/calibration/check.rs`, `src/telemetry.rs`,
`src/telemetry/fit.rs`, `src/main.rs` (CLI), `desktop/src/calibration.rs`, `web/Fidelity.tsx`,
`web/fidelity.ts`, `src/experiment.rs` (calibration label), and docs/fidelity/calibration.md,
drivetrain-physics.md, reliability.md, driver-bots.md, data/driver-presets.json.

Facts found in the code that differ from or go beyond docs/fidelity/calibration.md, reflected in
the guide:

- The reliability stage is merged on this branch: `IntakeSuccess` is simulated with real
  `Intake miss` events (calibration.md limitation 1 predates the merge). Measured: 15 pickups and
  1 miss over 5 seeds for robot B1 with the fitted profile.
- The web UI never calls the desktop calibration operations (`grep` of `web/*.ts*` for
  `calibration_` and `model_validate` finds only types); the builder shows the status line and a
  read-only fitted-curve table. The guide says there is no in-app import/apply step yet.
- "modified since calibration" appears only through `apply::label` (CLI `calibration apply`
  `label`, `model validate` `calibration`, desktop `calibration_export`); the builder status line
  (`calibrationText`) and experiment records (`calibration_label`) do not show it.
- With a drive column map only mapped columns are read and `timestamp_s` must be mapped; for an
  event map `timestamp_s` must be mapped but `event` and `value` fall back to their names.
- The event `value` column is read but used by no estimator.
- There is no CLI command that builds a validation dataset or measures the drive metrics; the
  library functions `telemetry::fit::accel_time`, `traversal`, `stopping_distance` are not exposed.
  The guide supplies `measure_drive.py` for that and says it is a helper outside `frc-sim`.

## Commands run and real results

All on this machine with the release binary rebuilt from this branch
(`cargo build --release --locked -p frc-sim -j 3`, finished in 51.39 s, exit 0). Guide commands
were run from a scratch directory containing symlinks `tests` and `seasons` to this worktree (so
the relative paths are exactly those in the guide), with `target/release` on `PATH` and outputs in
`work/`.

- `frc-sim --help`, `frc-sim calibration --help` and each subcommand's `--help`,
  `frc-sim model validate --help`: options match the guide.
- `frc-sim calibration fit --drive tests/fixtures/calibration/calibration-drive.csv --events
  tests/fixtures/calibration/calibration-events.csv --id synthetic-fitted --mass 55 --out
  work/fit.json` → exit 0; 16 quantities, 15 fitted, 1 estimated, hash 5c6d929b…d96f; no refusals,
  0 dropped rows. Values identical to `tests/fixtures/calibration/fitted-profile.json` (that file
  differs only in `name` and a `created` date).
- Same with the example export and map → 7 quantities, `max_speed` 4.001076716384695.
- Sparse export test (scratch copy of `export-style-drive.csv` with one velocity column blanked
  on every other row) → `dropped_rows.drive` 512, fit still ran, `response_delay` 0.048 s.
- Refusal checks: first 20 lines of the event log (shooter.rate refused: "0 shot spacings inside
  bursts"), a rest-only drive log (every drive quantity refused, exit 0), a map without command
  columns (both response delays refused), `--out` onto an existing file (`E_EXISTS`, exit 1),
  `calibration validate` on the template (`E_CAL_EMPTY` plus 34 more, exit 1), a broken profile
  (`E_CAL_SOURCE`, `E_CAL_UNIT`, `E_CAL_UNCERTAINTY` in one message).
- `calibration validate --profile tests/fixtures/calibration/example-profile.json` → valid, 5
  conversions (lb, ft/s, deg/s, ms, %).
- `calibration apply --definition seasons/range.json --slot 0 --profile work/fit.json --out
  work/range-calibrated.json` → "11 of 16 quantities applied to B1 (Partial: 0 measured, 10 fitted,
  1 estimated, 0 default)", 5 skipped, derived max_force 327 N and reference_mass 55 kg. Applying
  the same profile again to the output left the season byte-identical in content.
- Example profile and a hand-combined profile applied (jam time Range → `Uniform{30, 80}` ticks
  with the midpoint note; transfer delay without equipment → `reliability.transfer_delay`
  `Fixed{12}`; status Partial with 1 measured, 11 fitted, 2 estimated).
- `calibration export --origin` on the calibrated and on an edited season (edited → all 15
  Default); `model validate` without `--profile` on the edited season → label ends "· modified
  since calibration".
- `model validate ... --profile work/fit.json --dataset validation-holdout.json` → holdout true,
  validated true, 7 of 7 within target (+0.92%, −1.00%, −0.56%, −0.38%, −0.96%, −0.89%, −0.79%).
  With `validation-calibration.json` → holdout false, 7 of 7 within target. Without `--profile`
  → holdout false, 1 within target, 5 outside, 1 not simulated. Overlapping hash, dataset source
  without hash, profile telemetry source without hash → holdout false with the documented reasons.
- A scratch dataset with every other metric kind → IntakeSuccess simulated (0.9375), Spinup
  simulated as 0 s (Outside), the other six kinds NotSimulated with the documented reasons.
- `measure_drive.py` on `holdout-drive.csv` and on `export-style-drive.csv` with `column-map.json`
  → metric entries identical (measured, sd, samples, kind) to the drive metrics of
  `validation-holdout.json` and `validation-calibration.json`.
- `calibration fit --events holdout-events.csv` read-out → acquire 0.2520416666666659 s (n 48),
  rate 4.954472415640062 (1 ÷ rate 0.20184), success 0.8 (n 60): matches the shipped dataset's
  ShotInterval and IntakeAcquire.
- A hand-built holdout dataset (shipped metrics plus IntakeSuccess 0.8) → holdout true,
  validated false: IntakeSuccess simulated 0.9375, error +13.75 points (Outside). Kept in the
  guide as the sample-size example.
- `bool_events.py` on a made-up SYNTHETIC boolean export (not shipped) → fit gave acquire 0.254 s
  (n 10), success 0.8333 (n 12, 2 misses inferred), rate 4.1667 pieces/s.
- Python hash one-liner on `holdout-drive.csv` → 8908d177…e382, equal to the fixture's hash.
- Final pass: both scripts extracted from the finished guide text and every concrete command in
  the guide re-run in a fresh directory: all exit 0 (the template validation exits 1 as
  documented); `work/fit.json`, `work/range-calibrated.json`, `work/drive-metrics.json`, the
  boolean events and the hand-built holdout report byte-identical to the previous run.
- `cargo test --release --locked -p frc-sim -j 3 --test calibration --test telemetry` →
  calibration 23 passed, telemetry 11 passed.

Not run: `cargo fmt`, `cargo clippy`, the full workspace test suite, `frc-sim schema | cmp`, and
the web build. No Rust, schema or web file was touched.

## Decisions

- The guide tells teams plainly that the AdvantageScope export steps and the example map's
  column names are unverified, and hedges the AdvantageScope menu location.
- Suggested repetition counts come from the standard error of a proportion (arithmetic shown in
  the guide) and the fitter minimums; they are advice, not tested on a robot.
- Helper scripts live inside the guide (file ownership allowed only the guide) and are labeled as
  helpers outside `frc-sim`.
- The worked example shows one passing holdout validation and one honest failure (IntakeSuccess),
  so the guide does not suggest that passing is the expected outcome.

## Known limitations of the guide

- Nothing was tested on a real robot, a real WPILOG file or a real AdvantageScope CSV export.
- The step from a calibrated season definition into the desktop app (import-season and
  install-season) is referenced, not tested.
- `measure_drive.py` uses simpler "at rest" and "at top speed" tests than the fitter (99th
  percentile, 95% of it at the stop command); it reproduced the shipped datasets exactly but could
  pick different runs on messy real logs. Since the review it searches each run only up to the next
  standing start and accepts logs without `y_m`, `vy_mps` or `cmd_vy_mps` (see the review below).
- `bool_events.py` infers a missed intake attempt only when the next attempt starts; one intake
  activation must mean one attempt.

## Deviations from the contract

None. Sections 1 to 7 of docs/FIDELITY_SPEC.md were not edited. The spec (section 5) refers to
"the prospective targets in docs/CALIBRATION_GUIDE.md"; the guide's tolerance table is copied
from the values fixed in `src/calibration/check.rs` (`Kind::tolerance`), not a new definition.

## Adversarial review (same stage, second engineer)

Reviewed commit c33d0d3 against the stage brief and the code, re-ran the guide's commands with
the release binary (built from this branch, newer than every file in `src/`), and fixed what was
found. Only `docs/CALIBRATION_GUIDE.md` and this file were changed.

Verified as correct against the code (by reading it and by running): provenance and status rule
(`calibration::status`), synthetic marking, unit table (`calibration/units.rs`), CSV limits and
dropping rule (`telemetry.rs`), map rules for drive and event logs, every fitter threshold and
refusal in sections 3 and 5 (`telemetry/fit.rs`), apply rounding, skips, derived force and the
Range/Sd split (`calibration/apply.rs`), dataset limits, independence rule, tolerances, scenario
limits and NotSimulated kinds (`calibration/check.rs`), the "modified since calibration" label
paths, and every number in section 10 (fit values, apply report, combined profile, all model
validate runs, hashes, sparse-export test, refusal on a rest-only log).

Findings and fixes:

1. **`measure_drive.py` failed on logs without `vy_mps`/`cmd_vy_mps` (fixed).** Its header said
   those columns were optional, but without a map it demanded all seven neutral columns and
   exited ("columns not in this file: ['vy_mps', 'cmd_vy_mps']") on a copy of `holdout-drive.csv`
   with only `timestamp_s,x_m,y_m,vx_mps,cmd_vx_mps`. Now `timestamp_s`, `x_m`, `vx_mps` and
   `cmd_vx_mps` are required and `y_m`, `vy_mps`, `cmd_vy_mps` are used when present.
2. **`measure_drive.py` borrowed the next run's crossing (fixed).** `reach()` searched to the end
   of the log, so a standing start that never reached a speed or distance took its time from a
   later run. On a made-up SYNTHETIC test log (constant 5 m/s² to 4 m/s, sampled at 0.02 s, the
   first run released at 1.5 m/s) the old script reported `accel-to-2` 0.9 s (sd 0.87, 3 runs);
   the analytical value is 2 ÷ 5 = 0.4 s. The fixed script stops each search at the next standing
   start and reports 0.4 s from the 2 complete runs (`accel-to-3` 0.6 s = 3 ÷ 5). A metric with no
   usable run is now left out with a message instead of stopping the whole script; rows with
   non-finite values are skipped like empty ones. On the shipped logs the output is byte-identical
   to before (both datasets).
3. **ShotInterval advice for multi-lane shooters was wrong (fixed).** The guide said to measure
   "pieces per volley ÷ rate" for volleys logged at one timestamp. The engine streams lanes across
   the fire interval (`src/sim.rs`, gap = fire_ticks ÷ lanes), so its spacing is about 1 ÷ rate:
   following the advice would give a guaranteed mismatch by a factor of the lane count
   (calibration.md limitation 8). The guide now says to leave ShotInterval out for multi-lane
   shooters.
4. **IntakeSuccess noise understated (fixed in the guide; code limitation remains).** The
   engine's IntakeSuccess rests on 5 seeds × at most 4 pieces (16 attempts for B1). Its standard
   error at p = 0.85 is about 0.09, so with 50 attempts in each robot session the difference for a
   correct, unchanged rate has a standard deviation of about 0.11 and lands `Outside` the
   10-point tolerance about 38% of the time (normal approximation, arithmetic only). The guide
   had called this "several percentage points" and presented more robot attempts as the remedy.
   Sections 2, 8.4 and 10.4 now give the arithmetic, say robot attempts cannot reduce the engine
   part, and suggest a direct two-session comparison with standard errors (1.9 for the synthetic
   example).
5. **"Entering a guess as Default adds nothing" was wrong (fixed).** Apply writes Default values
   to the robot like any other (checked: a profile with `max_speed` 3.0 Default applied 3.0 to
   B1) and a Default quantity keeps the status below Calibrated. The guide now says to label
   guesses Estimated.
6. Smaller corrections: the drivetrain has a traction cap (the guide said only "no wheel slip
   model"); the pickup_batch note from calibration.md was missing; the turn-in-place fitter
   minimum now names the 25-sample and 20%-80% requirements; `bool_events.py` timing on sparse
   exports (an edge is seen only at the next row with a value) is stated; the desktop hand-off via
   `import-season` now says it needs the season's prepared field and tags.

Review commands and real results:

- Every command of section 10 re-run in a fresh scratch directory (symlinks `tests`, `seasons`),
  scripts extracted from the edited guide: fit hash 5c6d929b…d96f, 16 quantities, 0 refused,
  0 dropped; apply "11 of 16 … Partial: 0 measured, 10 fitted, 1 estimated, 0 default", 5 skips
  and derived 327 N / 55 kg as stated; holdout validation 7 of 7 within target, holdout true;
  calibration dataset holdout false; no profile 1 within, 5 outside, 1 not simulated with the
  quoted errors; edited mass → "· modified since calibration"; hand-built holdout with
  IntakeSuccess → 0.9375 vs 0.8, Outside; every other kind → Spinup 0 s Outside, six
  NotSimulated; sparse export → 512 dropped, response_delay 0.04797 s; `work/fit.json` and
  `work/drive-metrics.json` byte-identical between the original and the edited guide.
- `bool_events.py` on a new made-up SYNTHETIC boolean export (12 attempts, 2 misses, 8 shots
  0.24 s apart, every third intake-running cell empty) → success 0.8333 (12), rate 4.1667 (7
  spacings), acquire 0.22 s from a designed 0.24 s: the 0.02 s difference is the sparse-cell
  edge delay, now documented.
- `cargo fmt --all -- --check` → exit 0. `target/release/frc-sim schema | cmp - kit/season.schema.json`
  → exit 0. `cargo test --release --locked -p frc-sim -j 3 --test calibration --test telemetry` →
  23 passed, 11 passed. Clippy, the full workspace suite and the web build were not run: no Rust,
  schema or web file was touched.

Left for the lead (outside this stage's file ownership): the IntakeSuccess scenario in
`src/calibration/check.rs` simulates too few attempts for a 10-point tolerance; more seeds or
more pieces per seed would be needed for a meaningful verdict. The desktop has no screen that
calls the calibration operations, and the guide's hand-off path into the app is untested (the
desktop also has a `read_project` operation that loads a project JSON, not described in the
guide because it was not tested).
