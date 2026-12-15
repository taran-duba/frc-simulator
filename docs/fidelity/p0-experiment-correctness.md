# P0 · comparison and builder correctness

Stage `p0-experiment-correctness`, track `web`, branch `fidelity/web`. Written December 15, 2026.

This stage corrects the existing one-seed comparison and the robot builder. It does not add the
multi-seed workspace; that stage is meant to reuse `web/parameters.ts` from here.

I resumed an interrupted colleague's uncommitted draft (`web/parameters.ts` and edits to
`units.ts`, `robots.ts`, `library.ts`, `Fields.tsx`, `types.ts`). I read it in full, checked its
conversions against the engine source and the shared fixture, kept it, and finished the rest:
the builder wiring, the comparison form, attribution, the backend and all tests.

## What was built

1. **One definition per robot parameter** (`web/parameters.ts`). Units, engine ranges,
   capability tests, tick conversions, effective values and engine caps live there. The builder
   rows and the comparison form both call it. `web/Experiment.tsx` has no conversion formula left.
2. **Comparison form.** Shot rate is the total across lanes. Intake is pieces/s with its batch.
   The form shows what A runs, the allowed range (with the reason when preload or a waypoint
   tightens it), what B will really run after tick quantization, and why Run is disabled.
   Settings the robot cannot use are listed switched off with the reason.
3. **Saved comparison.** The header, tick detail, cap notes and the list of differing engine
   fields are computed from the two stored configurations only. A version 1 `fire_ticks` record
   on a multi-lane robot shows the true total rates and a legacy note.
4. **Backend** (`desktop/src/experiment.rs`). Accepts the original `{slot, key, value}` and the
   new `{slot, parameter, changes}`. Refuses changes to mechanisms the robot lacks. Records the
   applied changes. Records stay version 1.
5. **Attribution** (`web/metrics.ts`). New rows for rule awards, rule penalties, points conceded
   by rule, own-goal entries and points, and rule-assigned climbs.
6. **Builder corrections** from the audit (table below).

## Files and public interfaces

### `web/parameters.ts` (new, the durable part)

| Export | Purpose |
|---|---|
| `parameters: Parameter[]`, `parameter(id)` | The list and lookup. Ids: `capacity`, `speed`, `accel`, `yaw_rate`, `grip`, `mass`, `shot_rate`, `lanes`, `intake_rate`, `pickup_batch`, `handoff`, `arm_time` |
| `Parameter.available(robot)` | `{ok: true}` or `{ok: false, reason}`: no shooter, no intake, no arm, no equipment block (handoff), force-limited drivetrain (accel) |
| `Parameter.bounds(robot, units)` | Inclusive limits in the base unit from `Season::validate`, tightened by cross-field limits with `minReason` / `maxReason` (capacity ≥ preload, top speed ≥ fastest waypoint) |
| `Parameter.read(robot)` | Current value in the base unit (SI; rates in pieces/s; durations in seconds) |
| `Parameter.write(robot, value)` | New robot with only the fields the parameter owns changed, quantized as the engine stores them |
| `Parameter.changes(robot, value)` | The owned engine fields that would change. This is what the backend receives |
| `Parameter.effective(robot, units)` | `{value, simulated, detail, notes}`: value after quantization, value after engine caps, tick/lane/batch detail, reasons |
| `Parameter.preview(robot, value, units)` | `effective` of the robot `write` would produce |
| `Parameter.fields` | Engine fields the parameter owns (`intake_rate` owns `pickup_batch` and `pickup_ticks`; `lanes` owns `lanes` and `fire_ticks`) |
| `plan(parameter, robot, entered, units)` | Validates one typed value in display units. Returns `{ok, value, robot, changes, effective}` or `{ok: false, reason}` |
| `describe(a, b, units, {parameter?, key?})` | Describes a stored pair of robots: label, A and B text that never print alike, details, cap notes, differing fields, legacy note |
| `displayBounds`, `distinct`, `text`, `phrase`, `unitLabel` | Display helpers |
| `shotRate`, `shotTicks`, `intakeRate`, `intakeTiming`, `emptyTicks`, `halfTurn`, `usefulYawRate` | The conversions themselves |
| `values`, `withValues`, `quantize`, `changedFields`, `RANGE`, `can`, `on` | Engine field access for the builder |
| `unit`, `show`, `num`, `Kind`, `UnitSystem`, `TICK`, `G`, `LEGACY_YAW_ACCEL` | Units (moved here from `units.ts`, which re-exports them) |

### Other frontend files

- `web/units.ts`: builder rows now call `on("shot_rate")` and friends. New `standoff`,
  `launchSpeed`, `mountParams`. `Context` gained `outletX`, `yawAccel`, `botScale`; `outletZ` is
  now height above the carpet.
- `web/robots.ts`: `toSpec` / `fromSpec` go through `values` / `withValues`. New `review(robot,
  spec, units)` returning `{blocks, notices}`, `fitWidth`, `intakeEdge`, `latching`.
- `web/library.ts`: `fit` keeps existing arm geometry; `guess` compares unnamed keys with their
  fitted defaults.
- `web/Fields.tsx`: new `settle(edited, text, min, max)`; `NumberBox` writes only after typing.
- `web/metrics.ts`: `metrics()` keeps its ten keys. New `attribution(events, slot, side, id?)`
  and `unattributed(events, slot, side)`.
- `web/Experiment.tsx`: exports `Outcome` and the `Pair` type.
- `web/types.ts`: optional `drivetrain`, `reliability`, `driver`, `calibration`,
  `equipment.spinup_ticks` on `Robot`, and `lift` on stations.

### Backend request and record (`desktop/src/experiment.rs`)

Request for `experiment_run`:

```json
{"epoch": 3, "slot": 0, "replace": false,
 "parameter": "intake_rate",
 "changes": {"pickup_batch": 3, "pickup_ticks": 10}}
```

- `changes` keys allowed: `capacity`, `speed`, `accel`, `yaw_rate`, `grip`, `mass`, `fire_ticks`,
  `lanes`, `pickup_ticks`, `pickup_batch` (profile), `transfer_ticks` (equipment), `arm_ticks`
  (`arm.ticks`). Anything else: `Unknown setting <key>`.
- The original `{slot, key, value}` request is treated as `changes: {key: value}`.
- `parameter` is optional, at most 32 lowercase letters or underscores, stored as a label.
- Refusals: `B1 has no shooter, so changing fire_ticks would not change its run` (also for
  `lanes`); the same for an intake (`pickup_ticks`, `pickup_batch`, `transfer_ticks`); no
  equipment block; no arm; `accel` on a robot with `drivetrain`.

Record (still `"version": 1`): the old fields plus `changes` (always) and `parameter` (when
sent). `key` is kept: one of the five original keys when the changes include one, otherwise the
first changed field. `verified()` is unchanged, so records without `changes` load as before.

The viewer treats a record **without `parameter`** as made before shared parameters. That is the
legacy marker, not the absence of `changes`, because the new backend records `changes` for
original-style requests too.

## Commands run and results

All in `/home/user/fieldlab-tracks/web`, at the final commit of this stage.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings` | exit 0, no warnings |
| `cargo test --release --locked --workspace -j 3` | exit 0. desktop 12 passed (8 before, 4 new); frc-sim lib 8; `tests/engine.rs` 60; `tests/fidelity_contract.rs` 6; reefscape and reference 0 (feature-gated, not run). 0 failed, 0 ignored |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | exit 0 (no model change) |
| `npm run build` | `tsc --noEmit` clean, vite build succeeded |
| `npx vitest run web` | 11 files, 103 tests passed (6 files and 29 tests before) |

Not done: the desktop window was not launched in this session. The form, the saved comparison
and the builder were checked by type checking, unit tests and server-side render tests, not by
clicking through the running app.

### Tests added

- `web/parameters.test.ts` (39): every shot case (75) and intake case (22) of
  `tests/fixtures/parameters.json`; single-lane and multi-lane round trips; batch intake; unit
  factors in both systems including the tick, seconds and degree kinds; a sweep proving the
  previewed value equals the value written and that `changes` rebuilds the same robot;
  no-op, out-of-range, preload and waypoint refusals; traction and bot-scale caps; gating for
  no shooter, no intake, no arm, no equipment block, force-limited drivetrain; legacy record
  description.
- `web/builder-rules.test.ts` (21): `settle`; rows sharing the conversions; every row bound
  inside engine ranges; stand-off, turn time, spread and emptying text; `fromSpec` and `review`
  for width, preload, auto aim and routes; mount geometry and `latching`; part matching.
- `web/attribution.test.ts` (8): ledger kinds are **read out of `src/sim.rs`,
  `src/sim/station.rs` and `src/rules.rs`** with patterns on the `format!` and `log` calls, then
  fed through `metrics()` and `attribution()`. A renamed kind fails the pattern.
- `web/Experiment.test.tsx` (5): rendered saved comparison for a three-lane version 1 record,
  a current record, engine caps in imperial units, attribution rows and the form's live hints.
- `web/Builder.test.tsx` (1): render check.
- `desktop/src/experiment.rs` (4 new Rust tests): multi-lane shot-rate change, batch intake
  change, missing-mechanism refusals, original request plus an older record without `changes`.

All fixtures in these tests are synthetic and say so in the file. None is a measurement.

### Existing test changed

`web/library.test.ts`, test "intake rate picks an exact batch and interval": the third
expectation, `intakeTiming(35)`, changed from `{pickup_batch: 7, pickup_ticks: 20}` to
`{pickup_batch: 6, pickup_ticks: 17}`. It encoded the old closest-batch rule; the new value is
what the fixture's rule gives (batch 5 misses 2% by 0.04 points, batch 6 is within it). The
other 28 existing frontend tests are unmodified and pass. No Rust test was modified.

## Audit findings

| Id | Verdict | What was done |
|---|---|---|
| EXP-01 | Confirmed, fixed | Shot rate reads and writes `100 × lanes ÷ fire_ticks` from the same robot, in the form and in the saved header |
| EXP-02 | Confirmed, fixed | Unavailable settings are disabled with a reason; the backend refuses them too |
| EXP-03 | Confirmed, fixed | Inputs are bounded to `validate()` ranges; capacity by preload and top speed by the fastest waypoint, each with a reason. No silent clamp |
| EXP-04 | Confirmed, fixed | Live "B will run …" with tick detail; `distinct()` prints A and B with enough digits |
| EXP-05 | Confirmed, fixed | No-op test is on stored engine fields after quantization (f32 for continuous fields), plus a shown-precision test so typing A's displayed imperial value is refused with the reason |
| EXP-06 | Confirmed, fixed | Traction cap and bot `speed_scale` shown as the simulated value with the reason; notes say route legs use waypoint speeds and a Fire waypoint releases once |
| EXP-07 | Confirmed, fixed | Intake is pieces/s with "N at a time every T ticks"; batch and interval change together; batch alone is its own setting |
| CAP-01 | Confirmed, fixed | Comparison: minimum is the preload. Builder: preload shown on Storage; a notice when Apply lowers it |
| BLD-01 | Confirmed, fixed | Smallest adequate batch (fixture rule); the row states the single-file rate when the batch is above one |
| BLD-02 | Confirmed, fixed | An untouched box writes nothing on blur and is not clamped |
| BLD-03 | Confirmed, fixed | Width is held to the chassis edge on Apply with a visible note; the width box's maximum is the edge. `mechanisms.json` unchanged (0.762 m is the researched width) |
| BLD-04 | Confirmed, partly fixed | See "Known limitations" |
| BLD-05 | Confirmed, fixed | Outlet height is half the chassis height plus the offset; the row reports the bot stand-off the engine uses, says when a fixed hood cannot reach, and treats turret bots separately |
| BLD-06 | Confirmed, fixed | Half-turn time uses the yaw acceleration (12 rad/s², or `drivetrain.yaw_accel`) and says where a higher rate stops helping |
| BLD-07 | Confirmed, fixed | Apply is disabled and the waypoint is named when the build would break a route (speed or missing mechanism). Routes are never edited silently |
| BLD-08 | Confirmed, fixed | An explicit `auto_aim: false` survives Apply and is stated on the Shooter tab |
| MET-01 | Confirmed, fixed | "Conceded by rule" row; paragraph reworded |
| MET-02 | Confirmed, fixed | "Rule awards" and "Rule penalties" rows, kept out of direct points |
| MET-03 | Confirmed, fixed in the viewer | Side test on zero-point entries; own-goal entries and points; rule-assigned climbs flagged by matching the rule event. Last-launcher credit is stated in the paragraph; it is engine behavior |
| MET-04 | Confirmed (no defect) | The recommended guard exists now: the test reads kinds from the engine source |
| LIB-01 | Confirmed | Side effect 1 fixed (`no-arm` on a climbing robot keeps its geometry). Side effect 2 (arm time shared with climb time) is engine design and the row already says so |
| LIB-02 | Confirmed, mostly fixed | Items 1, 2, 3 and 5 fixed. Item 4 (two swerve parts with identical settings) cannot be told apart from settings; the first still wins |
| NOTE-01 | Confirmed | Fixed: 2 (emptying time), 3 (spread distance unit), 4 (`pieces/s` in the builder and comparison), 5 (comment), 7 (mode and ledger hash shown). Deferred: 1 and 6, see below |

No finding was refuted.

## Design decisions

- **`metrics()` keeps its shape.** The existing test compares its result with `toEqual`, so new
  rows would have changed an existing test. They live in `attribution()` and the comparison
  table shows both. `unattributed()` reports any scoring event linked to the robot that fits no
  row, so a future kind is visible instead of dropped.
- **Shown-precision no-op rule.** For continuous settings a B value that prints the same as A
  at the normal precision is refused. This is what stops "13.1 ft/s → 13.1 ft/s". It also
  refuses changes smaller than the display resolution (about 1%), which a single-seed
  comparison could not resolve anyway.
- **Intake rate re-derives the batch.** Writing an intake rate applies the fixture rule from
  scratch, so on a robot with a hand-set batch the comparison may change the batch as well as
  the interval. The preview states the exact batch and interval B will run.
- **Handoff needs an equipment block.** The engine reads handoff time only from
  `equipment.transfer_ticks`. Creating a block for a robot without one would mean inventing
  its other flags, so the setting is unavailable there with the reason.
- **Backend no-op test** stays exact on the serialized robot. The tolerance lives in the form.

## Known limitations

- **BLD-04, default climbing mount.** A climber fitted to a robot that has **no arm at all**
  still gets the short mount (reach 0.35 m, height 0.5 m, 2.5 s). On a 0.75 m chassis bots stop
  0.515 m from a structure, beyond that reach. Not changed because `fit()` knows neither the
  chassis nor the season, and I could not verify a derived mount by running a match here. What
  changed: a robot that already has an arm keeps its geometry; in climb-only seasons the
  Endgame tab shows hook reach, hook height and climb time; and it lists, per climbing
  structure of the alliance, whether the mount can latch it and exactly what falls short
  (`latching()` mirrors the three engine tests). The lift row is reworded. `latching()` was
  checked against the engine source by reading, not by simulation.
- **NOTE-01 (1), `travel()`.** The short branch includes stopping and the long branch does not.
  Both are pinned by the existing test "travel and range physics", so it is unchanged.
- **NOTE-01 (6), Autos page units** are hard-coded in `web/main.tsx`, outside this stage's files.
- **`web/Pickers.tsx`** (outside this stage's files) still computes the part-list rates inline
  with the correct `100 × lanes ÷ fire_ticks` formula and still says `balls/s`.
- **Turn time** is a half turn from rest at the yaw acceleration limit. The controllers
  approach headings proportionally, so real turns are slower again.
- **Turret range** in the flywheel row is the vacuum best-angle envelope, labelled "at most".
- **Rule-assigned climbs** are recognised by matching `Rule … CreditOpponentClimb("station") vs
  robot` to a later `Climb station`. The engine logs both as plain climbs; a distinct kind
  would be a core change.
- Entry credit follows the last launcher (engine behavior), stated in the table's paragraph.

## Deviations from the contract

None to sections 1 to 7 of `docs/FIDELITY_SPEC.md`. Two points for the lead:

- Version 1 records gain two optional fields, `changes` and `parameter`. The spec does not list
  them; readers of older records are unaffected.
- The `rate` unit label changed from `balls/s` to `pieces/s` in the builder and comparison.

## For the next stage

- Reuse `plan()` for input validation and `describe()` for record headers. `Parameter.changes()`
  is the payload; `effective()` gives the entered-versus-effective pair the version 2 record
  needs.
- `altered()` in `desktop/src/experiment.rs` holds the allowlist and capability checks and
  returns the changed project without running a trial.
