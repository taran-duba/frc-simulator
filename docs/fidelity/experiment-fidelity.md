# Stage notes: experiment-fidelity

Track `lab`, branch `fidelity/lab`. One parameter vocabulary for experiments that covers the
reliability, driver and drivetrain fields the engine now simulates; workspace robustness; an
end-to-end check on the synthetic Arena season. Written December 16, 2026.

The worktree was clean when this stage started (`git status --short` printed nothing); there
was no earlier draft to resume.

Nothing here is a claim of real-world accuracy. Every fixture robot and every record below is
**synthetic** (the Arena season is a game invented for Fieldlab), and every number in
"End-to-end check" is a simulation output under uncalibrated inputs.

## What was built

| File | Change |
|---|---|
| `src/experiment/parameters.rs` | `FIDELITY_PARAMETERS` (16 new parameters), `all()`, `list_all()`; per-parameter `range`, `useful` (would a change reach the simulation) and `caveat`; two `UnitKind`s (`Spin` = `rad/s^2`, `Fraction` = `fraction`); `peak force` refused on a robot whose fitted curve replaces it; outdated "takes effect only in an engine build that implements …" notes removed |
| `src/experiment/sweep.rs` | `run_sweep_with` refuses a parameter that is unavailable for a new sweep (`E_UNAVAILABLE`) |
| `tests/fixtures/parameters.json` | New section `vocabulary` (synthetic robots, 24 parameters, availability, caveats, baselines, 54 quantization cases). `note`, `shot` and `intake` are byte-identical; the only changed byte outside the new section is the comma after `intake`'s closing bracket |
| `tests/experiment.rs` | 4 tests (vocabulary metadata, availability/caveat/baseline matrix, quantization through `single_variable`, sweep refusal) |
| `desktop/src/experiment/ops.rs`, `jobs.rs` | Export conflict keeps the chosen destination; `{"id","replace":true}` writes there without a second dialog |
| `desktop/src/experiment/request.rs` | Sensitivity plans check availability (same rule as `run_sweep`) |
| `desktop/src/experiment/tests.rs` | 1 test (replace flow) |
| `web/parameters.ts` | Core units per fidelity parameter; `baseline` (never NaN; absent risk = 0.5) and `caveat`; durations rounded as `round(seconds × 100)` like the core; `launchSpeed`; `engineLanes` (lane count as the engine varies it); `behavioural`, `profileCaveat`, `toTicks` |
| `web/experiments.ts` | `offered()` now has every core parameter once (35); `Setting`, `setting`, `coreIdOf`, `forCore`, `planFor`, `baselineOf`, `caveatOf`, `movedFields`, `groupOf`, `parameterOptions`, `armLabels`, `failureRows`, `anyFailures`, `nextPoll`, `pickUp`; export replace flow; restored Uncertain wording |
| `web/ExperimentWorkspace.tsx` | Grouped picker with reasons; caveat line; previews for fidelity parameters; `FailureTable`, `SweepFailures`; arm labels in the viewer's units; polling with backoff and a visible error; pick-up on open and on `E_BUSY` |
| `web/vocabulary.test.ts`, `web/workspace-fidelity.test.ts`, `web/WorkspaceFidelity.test.tsx` | New tests (63 + 14 + 10) |

Not touched: `src/sim*`, `src/physics.rs`, `src/model.rs`, `src/calibration*`, `src/telemetry*`,
`src/main.rs`, `tools/convert.py`, `web/Builder.tsx`, `web/Fidelity.tsx`, `web/fidelity.ts`,
`web/types.ts`, `web/main.tsx`, `web/Lesson.tsx`, every existing test file except the additions
above (no existing test line changed), `kit/season.schema.json`. No dependency added.

## The vocabulary

The core now knows all 23 web fidelity parameters plus `launch_speed`, with the same id, unit,
range, owned fields, availability and quantization on both sides:

| id | core unit | range | owns | available when | absent reads as |
|---|---|---|---|---|---|
| `max_force` | N | 10–5000 | `/drivetrain/max_force` | drivetrain block, no fitted curve | (required field) |
| `brake_decel` | m/s^2 | 0.1–30 | `/drivetrain/brake_decel` | drivetrain block | standstill drive acceleration of the empty robot: `max_force / mass`, or `curve(0) × reference_mass / mass` |
| `yaw_accel` | rad/s^2 | 0.5–100 | `/drivetrain/yaw_accel` | drivetrain block | 12 |
| `response_delay` | s | 0–0.5 | `/drivetrain/response_ticks` | drivetrain block | 0 |
| `spinup` | s | 0–6 | `/equipment/spinup_ticks` | shooter, equipment block | 0 |
| `intake_success` | probability | 0–1 | `/reliability/intake_success` | intake | 1 |
| `intake_retry` | s | 0–6 | `/reliability/intake_retry_ticks` | intake, and intake success below 1 | 0 |
| `jam_chance` | probability | 0–0.5 | `/reliability/jam_chance`, `/reliability/jam_ticks` | shooter | 0 |
| `shot_speed_sd` | fraction | 0–0.2 | `/reliability/shot_speed_sd` | shooter | 0 |
| `shot_yaw_sd` | rad | 0–0.2 | `/reliability/shot_yaw_sd` | shooter | 0 |
| `place_success` | probability | 0–1 | `/reliability/place_success` | arm with placing on | 1 |
| `climb_success` | probability | 0–1 | `/reliability/climb_success` | arm with climbing on | 1 |
| `recovery_time` | s | 0–10 | `/reliability/recovery_ticks` | something can fail (a success below 1 or a jam chance) | 0 |
| `reaction_time` | s | 0.01–0.5 | `/bot/reaction_ticks` | bot policy | (required field) |
| `speed_scale` | fraction | 0.1–1 | `/bot/speed_scale` | bot policy | (required field) |
| `steering_noise` | 1 | 0–0.25 | `/bot/steering_noise` | bot policy | (required field) |
| `aim_error` | rad | 0–0.2 | `/driver/aim_error` | bot policy | 0 |
| `execution` | probability | 0.05–1 | `/driver/execution` | bot policy | 1 |
| `reconsider_time` | s | 0–10 | `/driver/reconsider_ticks` | bot policy | 0 |
| `congestion_awareness` | 1 | 0–1 | `/driver/congestion_awareness` | bot policy | 0 |
| `risk` | 1 | 0–1 | `/driver/risk` | bot policy | **0.5**: the engine's legacy thresholds are exactly those of risk 0.5 (`src/sim/driver.rs` `tolerance`) |
| `throttle_variation` | fraction | 0–0.5 | `/driver/throttle_variation` | bot policy | 0 |
| `reaction_jitter` | s | 0–0.5 | `/driver/reaction_jitter` | bot policy | 0 |
| `launch_speed` | m/s | 0.1–30 | `/profile/launch` | shooter | (required field) |

Rules both sides follow:

- **Quantization.** Durations are stored as `round(seconds × 100)` ticks (half away from zero).
  The web used `x ÷ 0.01`, which rounds 0.235 s to 23 ticks where the core gives 24; it now uses
  `toTicks` (also for the builder-list handoff and arm times, `duration()`). Probabilities and
  fractions are stored as entered (the core as `f32`).
- **No-op.** A value the engine would run exactly as A (including writing the absent default,
  e.g. risk 0.5 or intake success 1) is refused (`E_NOCHANGE` / "which is what A already runs").
- **Two levels of availability in the core.** `Parameter::available` (what the UI, `list`,
  `set` and new sweeps use) = where the value is stored **and** `useful`. `Parameter::get`, and
  so `ExperimentSpec::validate` and `verify`, only checks where it is stored (`stored_in`). The
  only `useful` rules on existing parameters are peak force on a fitted-curve robot and (since
  fix-experiments) arm travel time on a robot whose arm neither places nor climbs; keeping them
  out of `get` means a record made before these rules still verifies. A new hand-written
  single-variable spec is checked against `available` by `run`/`run_with`; `reproduce` is not.
- **Caveat.** On a bot whose driver profile has no behavioural field (none, or only a label),
  any driver field also switches on the profiled behaviour of docs/fidelity/driver-bots.md
  section 3. Both sides return a caveat; the form shows it, the core lists it (`ParameterInfo.caveat`),
  and the sweep form notes that a value equal to A's leaves the robot unprofiled while the others
  are profiled. Since fix-experiments the records say so too: a one-setting record's limitations
  start with the caveat, and a sweep whose values mix unprofiled and profiled runs names them in
  its limitations and analysis notes. The rule is not made stricter because `tests/experiment.rs` pins `aim_error` on an
  unprofiled bot.
- **Lanes in the workspace** use `engineLanes`: the volley interval is held, as the core does.
  The builder's `lanes` (keeps total rate) is unchanged; before this stage the workspace preview
  showed the builder's rule while the engine ran the core's.

The shared fixture is the contract. `tests/experiment.rs` runs it through `single_variable`
(the path the desktop uses), `web/vocabulary.test.ts` through `planFor`/`check` (the path the
form uses) and `write`. Each side compares every changed leaf of the robot (JSON pointer and
stored value), the effective value, availability (a keyword the reason must contain), caveats
and baselines. Mutating one expected tick count or one baseline in the fixture makes the Rust
test fail (checked by hand, then reverted).

## Workspace changes

- **Parameters offered** in One setting and Sensitivity sweep: grouped Robot / Drivetrain
  response / Mechanism reliability / Bot and driver, each with its unit; unavailable ones stay
  listed, switched off, with the reason. Previews show what A runs (an absent field says "not
  set on this robot, which the engine runs as this value"; risk says why 0.5) and every stored
  field B changes (a first jam chance names the 1 s default duration it writes).
- **Uncertain inputs** now reads: "Uncertain: at least one robot carries reliability or driver
  settings. The engine simulates them as seeded mechanism failures, shot scatter and driver
  variation, so results vary from seed to seed beyond the nominal model. They are only as good
  as their source: uncalibrated values are illustrative, not measurements." (The first sentence
  is the old wording, which an existing test pins.)
- **Failure counts.** Experiments show a "Mechanism failures per match" table (every robot,
  intake misses / feed jams / failed placements / climb slips, A and B means over the trials
  each arm finished) when any trial had one, and one line saying there were none otherwise.
  Sweeps show the focus robot's failures per value when any trial had one.
- **Polling.** `nextPoll`: 400 ms while it answers; on an error the delay doubles to at most
  5 s and polling continues; after 3 failures in a row a visible alert names the count and the
  error; one success clears it. `pickUp` checks for a running job on open with the same
  schedule (3 tries) and shows an error if the desktop never answers. A start refused with
  `E_BUSY` now follows the job that is running and says so.
- **Export.** The desktop keeps the destination of an export that found a file there and says
  so (`E_EXISTS … [E_REPLACE_READY]`); a confirmed `{"id","replace":true}` writes to that
  destination without opening the dialog again, once, for that record only; a new export or a
  cancelled dialog forgets it. No-clobber stays the default (`export_never_clobbers_without_the_overwrite_flag`
  passes unchanged). An `E_EXISTS` without the marker keeps the old two-dialog flow and its
  wording.
- **Arm labels** are rebuilt from `spec.parameter` (`baseline_effective`, `variant_effective`)
  in the viewer's units ("A: 11.2 ft/s"); labels the core did not write from the parameter are
  kept; the record is untouched.

## Public interfaces

```rust
// frc_sim::experiment::parameters
pub const FIDELITY_PARAMETERS: &[Parameter];          // 16, after PARAMETERS (19, unchanged ids)
pub fn all() -> impl Iterator<Item = &'static Parameter>;
pub fn parameter(id) -> Result<&'static Parameter>;   // searches all 35
pub fn list(&Robot) -> Vec<ParameterInfo>;            // 19 rows, as before
pub fn list_all(&Robot) -> Vec<ParameterInfo>;        // 35 rows
impl Parameter { pub range: Option<(f64, f64)>; fn available (stored + useful); fn stored_in; fn caveat -> Option<String> }
pub struct ParameterInfo { …, min: Option<f64>, max: Option<f64>, caveat: Option<String> }  // new fields skipped when None
pub enum UnitKind { …, Spin /* "rad/s^2" */, Fraction /* "fraction" */ }
```

Desktop: `experiment_export {id, replace: true}` → `{id, path}` or `E_EXPORT` when nothing is
waiting for that record. The refusal of a plain export over an existing file contains
`E_EXISTS` and `[E_REPLACE_READY]`.

```ts
// web/parameters.ts
toTicks(seconds); engineLanes; launchSpeed; behavioural(r); profileCaveat(r)
FidelityParameter.unit (core unit), .baseline(r), .caveat(r)
// web/experiments.ts
type Setting; offered(); setting(webId); coreIdOf(p); forCore(coreId); planFor(p, r, entered, u)
baselineOf(p, r); caveatOf(p, r); movedFields(p, r, base); groupOf(p); parameterOptions(r, u)
armLabels(spec | plan, u); failureRows(trials); anyFailures(rows); FAILURE_KINDS; failureLabels
nextPoll(poll, outcome); firstPoll; pickUp(call, tries?, wait?); POLL_MS, POLL_MAX_MS, POLL_WARN_AFTER
REPLACE_READY; exportRecord(call, id, confirm)
// web/ExperimentWorkspace.tsx
<FailureTable rows labels>, <SweepFailures …>, <JobPanel status cancel units? trouble?>
```

## Commands run and results

Shared 4-core cloud container (Linux, Intel Xeon 2.30 GHz, `nproc` 4), other engineers
building at the same time (load average 1.5 to 6 during the runs). **Not Apple Silicon.**

| Command | Result |
|---|---|
| `git status --short && git diff --stat` at start | clean |
| `cargo test --release --locked -p frc-sim --test experiment vocabulary` | 3 passed (sweep test added afterwards, see full run) |
| same, with one fixture tick count and one baseline mutated by hand | failed as expected (reverted; fixture restored byte for byte) |
| `cargo test --release --locked -p desktop -j 3 experiment` | 31 passed, 9 filtered out (includes the new replace test) |
| `npx vitest run web` before any web change | 18 files, 369 passed |
| `npx vitest run web` after | 21 files, 456 passed (369 existing unchanged + 87 new) |
| `npm run build` | passed (tsc clean, vite build; only the existing "use client" notices) |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings` | clean |
| `cargo test --release --locked --workspace -j 3` | all passed, see "Full test run" |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical |

### Full test run

`cargo test --release --locked --workspace -j 3` (after fmt and clippy), every binary passed:
desktop 40, frc-sim lib 19, frc-sim main 1, arena_baseline 5 (1 ignored, pre-existing), calibration 23,
engine 60, experiment 33 (29 existing + 4 new), fidelity_contract 6, fidelity_driver 24,
fidelity_physics 33, fidelity_reliability 25, reefscape 0, reference 0, stats 9, telemetry 11,
doc-tests 0. No failure. `target/release/frc-sim schema | cmp - kit/season.schema.json`:
identical (no model type changed).

## End-to-end check on the synthetic Arena season

`seasons/arena.json` is synthetic. All runs used the release CLI with `--threads 3`. Records
were written to a scratch folder and not committed; each verified with `frc-sim experiment
verify --record` (7 of 7 valid), and `verify --rerun --threads 3` of the 10-seed intake record
reproduced it (14.6 s wall-clock). Wall-clock includes process start.

Commands (`B=target/release/frc-sim`, `E` = scratch folder):

```sh
$B experiment compare --definition seasons/arena.json --slot 0 --parameter intake_success \
  --value 0.8 --seeds 10 --threads 3 --out $E/intake-10.out.json --question "…"     # and --seeds 30
$B experiment run --spec $E/preset-10.json --threads 3 --out $E/preset-10.out.json  # and preset-30
$B experiment compare --definition $E/arena-b1-experienced.json --slot 0 --parameter execution \
  --value 0.75 --seeds 10 --threads 3 --out $E/execution-10.out.json --question "…" # and --seeds 30
$B experiment sweep --definition seasons/arena.json --slot 0 --parameter intake_success \
  --values 1,0.9,0.8,0.6,0.4 --seeds 10 --threads 3 --out $E/sweep-intake.out.json --question "…"
```

`arena-b1-experienced.json` is the Arena season with B1's `bot` and `driver` set from the
Experienced preset of `data/driver-presets.json` (uncalibrated). The preset change is not one
parameter (it changes 15 fields), so it is an Archetype spec: A = B1 Experienced, B = B1
Developing, every other robot unchanged. As a single driver parameter, `execution` 0.9 → 0.75
was run on B1 with the Experienced preset in both arms (so no profile is switched on by B).

| Run | Trials | Wall-clock | Headline (B1 direct points, B − A, 95% interval) | Verdict |
|---|---|---|---|---|
| intake_success 1.0 → 0.8, 10 seeds | 20 | 10.6 s | +0.2, −6.25 to +6.65 (3 better, 3 same, 4 worse) | Inconclusive |
| same, 30 seeds | 60 | 31.5 s | +1.0, −1.95 to +3.95 (13 / 5 / 12) | Inconclusive |
| preset Experienced → Developing, 10 seeds | 20 | 12.6 s | −8.4, −23.19 to +6.39 (3 / 0 / 7) | Inconclusive |
| same, 30 seeds | 60 | 32.8 s | −1.27, −9.06 to +6.53 (14 / 2 / 14) | Inconclusive |
| execution 0.9 → 0.75 (Experienced B1), 10 seeds | 20 | 9.6 s | −0.4, −7.63 to +6.83 (2 / 7 / 1) | Inconclusive |
| same, 30 seeds | 60 | 40.6 s (load average near 6) | +1.2, −1.61 to +4.01 (6 / 22 / 2) | Inconclusive |
| sweep intake_success 1, 0.9, 0.8, 0.6, 0.4; 10 seeds | 50 | 39.9 s | each value vs 1.0: −1.2, +0.2, −4.0, −1.4; every interval includes 0 | all Inconclusive; reversal flagged with the core's "may be seed-to-seed noise" note; no diminishing returns |

Observations on synthetic data (not claims about real robots):

- The reliability field reaches the simulation: B1's intake misses rose from 0 to 11.9 per match
  at 0.8 (`focus.failures` +11.9, interval 10.07 to 13.73, 10 of 10 seeds; +12.9 over 30 seeds)
  and to 75.6 per match at 0.4, while its pickups stayed near 48 to 50 per match and its direct
  points did not move detectably. A likely reading, not verified here: B1 is not limited by its
  intake in this synthetic setup, and with no `intake_retry_ticks` a miss only costs one pickup
  interval (docs/fidelity/reliability.md: the cooldown after a miss is `pickup_ticks +
  intake_retry_ticks + recovery_ticks`) while pieces are still within reach.
- The preset swap and the execution change were both inconclusive at 30 seeds. With execution
  0.75, 22 of 30 seeds gave identical direct points in A and B.
- B1 with the Experienced preset scored about 32 to 35 direct points per match against about
  111 without a driver profile (different arms of different runs, so not a paired comparison).
  The preset changes 15 fields (bot speed scale and reaction time among them), so this gap is
  not evidence about switching on a profile alone. The review measured that separately (see
  "Adversarial review"): a profile holding only `risk: 0.5` changed B1's direct points in 4 of
  10 seeds, Inconclusive.

## Design decisions

1. **Second list, not a longer `PARAMETERS`.** `tests/experiment.rs` pins `PARAMETERS.len()` to
   the 19 cases it exercises and to the length of `list()` and of the CLI listing, so the new
   parameters live in `FIDELITY_PARAMETERS`; `parameter()` and `list_all()` see both.
2. **`read` stays NaN for an absent risk; `baseline` is the engine value.** The existing web
   test pins `read` = NaN ("the contract states no value"); everything the workspace shows or
   compares now uses `baseline` (0.5, with the reason), so nothing reads NaN.
3. **Useful vs stored.** New refusals (peak force on a curve robot) apply to new experiments
   and sweeps, never to verifying a stored record.
4. **Caveat rather than refusal** for driver fields on an unprofiled bot (see above).
5. **Replace without a second dialog by remembering the destination in the desktop**, not by
   letting the web send a path: the web can only replace the file the user just picked.
6. **Failure means per match from stored trials**, not new core metrics: the core already
   stores `failures` per robot per trial.

## Deviations from the brief and contract

1. `frc-sim experiment parameters` (src/main.rs, not owned) still lists the original 19; the
   35-row listing is `parameters::list_all`. `compare`/`sweep`/`run` accept all 35 ids. Its
   help text still says "every experiment parameter". **Fixed in stage docs-finish:** the help text says
   it lists the original 19 by default, and `--all` prints all 35 (test
   `parameters_lists_the_original_rows_and_all_with_the_flag` in src/main.rs). Its rows gain the optional `min`, `max`
   and `caveat` fields (omitted when absent), and `max_force` on a fitted-curve robot now lists
   as unavailable; no test pins the old row shape.
2. `max_force` availability in the core now also requires "no fitted curve" (web rule), applied
   at creation only; stored records verify as before.
3. Fixture expectations were written by hand in a scratch generator (the file says "do not edit
   by hand"; there is no generator in the repository for the existing sections either). Existing
   sections are unchanged.
4. Engine-field parameters (`grip` and others of the builder list) keep their web-only "A and B
   would run the same" refusals (for example traction above the acceleration cap). The core
   accepts those values and would report NoDifference. Only fidelity parameters, launch speed and
   a few engine-field quantization cases are in the shared fixture.
5. No committed record fixture with failures: the render tests add failures to a copy of an
   existing synthetic record, and say so in the test.

## Known limitations

- The workspace hooks (polling timer, pick-up, `E_BUSY` follow) are tested through their pure
  functions (`nextPoll`, `pickUp`) and rendered states, not in a running desktop app: the
  container has no display.
- `brake_decel`'s absent value is computed for the empty robot; the engine uses the loaded mass,
  so a robot carrying pieces brakes slightly less than the shown baseline.
- Float parity is to `f32` precision: the web previews the double it will send, the core stores
  the nearest `f32` (both shown alike at display precision).
- No measurement on Apple Silicon or on an official season.

## Adversarial review

Reviewed after commit `8fc96f0` (base `dc09ec9`). I read every changed file and re-ran every
check. The implementer's results reproduced. The 10-seed intake run on the synthetic Arena
season gave +0.2 (−6.25 to +6.65), Inconclusive, the same as reported. It took 12.6 s
wall-clock on the shared container, against the 10.6 s reported; the difference is machine
load. No legacy test was edited, re-pinned or skipped.

### Findings and fixes

1. **Documented baselines were not checked against the engine.** Both test suites compared the
   vocabulary with typed expectations, so nothing showed that an absent field actually runs as
   the documented value. Fixed with a new test,
   `documented_baselines_of_absent_fields_are_what_the_engine_runs` (tests/experiment.rs). It
   covers 15 parameters on the synthetic `full` fixture robot, which has a driver profile. For
   each one, it writes the documented value explicitly (for example yaw_accel 12, risk 0.5,
   response delay 0 and the other zero delays) and requires identical metrics and event lists
   for seeds 1 and 2. It also checks that the vocabulary reports that value. `brake_decel` is
   left out on purpose: its absent value uses the loaded mass (see Known limitations). A
   mutation check (risk 0.7 written in place of 0.5) made the engine comparison fail.
2. **A misleading no-change refusal.** Writing the absent value of a driver field (for example
   risk 0.5) on a bot with no driver profile is refused with `E_NOCHANGE`, because both arms
   would read 0.5. In fact the write would still switch on the profiled behaviour. The refusal
   itself is kept, since otherwise the record would claim 0.5 → 0.5. The core message
   (`Parameter::set`) and the workspace message (`planFor`) now say that the write would only
   switch on the profiled behaviour and point to an Archetype experiment.
   `a_first_driver_field_on_an_unprofiled_bot_changes_more_than_that_field` checks this on the
   synthetic seasons/arena.json, where seed 1 differs. On the range-derived test arena, seeds
   1 to 3 did not differ (observed while writing the test), so the caveat means "may change the
   match", not "will".
3. **The desktop sweep availability check was untested.** Added
   `fidelity_parameters_plan_and_unusable_ones_are_refused_with_the_reason`
   (desktop/src/experiment/tests.rs). It checks that an intake-success sweep plans, and that an
   intake-retry sweep or single setting on a robot that never misses is refused with the reason
   by both `experiment_plan` and `experiment_start`, with no job started.
4. **Dead code.** `DRIVER_KEYS` in web/parameters.ts was unused, and the web `behavioural`
   counted any non-label key. It now uses that list, matching `src/sim/driver.rs`
   `behavioural`. Tests were added for an unknown key and for `align_delay`.
5. **A misplaced doc comment.** The `LegacyResult` doc comment had ended up above
   `SweepFailures` in web/ExperimentWorkspace.tsx. It is back above `LegacyResult`.
6. **An overclaim in these notes.** The Experienced-preset paragraph implied that switching on
   a profile explained a drop from about 111 to about 33 points. Reworded (see above).

### Measurement (synthetic data, observation only)

A profile holding only `risk: 0.5` on B1 of seasons/arena.json, run as an Archetype spec with
A = no driver block and B = `driver: {"risk": 0.5}` over seeds 1 to 10:

```sh
target/release/frc-sim experiment run --spec $E/profile-only.json --threads 3 --out $E/profile-only.out.json
```

The run took 10.5 s wall-clock on the shared 4-core container (not Apple Silicon). B1's direct
points went from 111.8 to 110.2, a difference of −1.6 (95% interval −7.15 to +3.95),
Inconclusive. 6 of 10 seeds were equal, and seeds 1, 2, 4 and 10 differed. The record verified
with `experiment verify --record` and was not committed.

### Commands after the fixes (real output)

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings` | clean |
| `cargo test --release --locked --workspace -j 3` | all passed: desktop 41, lib 19, main 1, arena_baseline 5 (1 ignored, pre-existing), calibration 23, engine 60, experiment 35, fidelity_contract 6, fidelity_driver 24, fidelity_physics 33, fidelity_reliability 25, stats 9, telemetry 11 |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical |
| `npm run build` | passed (tsc clean) |
| `npx vitest run web` | 21 files, 456 passed (the new assertions extend existing tests) |

### Left open

- The workspace hooks (the polling timer, picking up a running job, following a job on
  `E_BUSY`) are still checked only through pure functions and static renders. No display is
  available here.
- `groupOf` puts shooter spin-up under "Mechanism reliability". This only affects how the
  picker is grouped.
- docs/fidelity/experiment-workspace.md (not owned) still lists the items this stage fixed as
  open. **Fixed in stage docs-finish:** those items are now marked fixed there, with this stage's name.
