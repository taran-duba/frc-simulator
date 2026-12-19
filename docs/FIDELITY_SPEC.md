# Engineering fidelity extension · contract specification

Status: contract revision 1, December 15, 2026; statements in sections 1 to 7 that the merged
code contradicted were corrected on December 16, 2026, each listed in section 12.3. This document
is the shared data contract for the fidelity and experimentation extension. It extends PRD.md and
SEASON_KIT_SPEC.md; it does not replace them. Section 12 records what is actually implemented and
docs/FIDELITY_REPORT.md how it was verified. Nothing here is a
claim of empirical accuracy: every default and preset is uncalibrated until real measurements
are imported.

## 1. Principles

1. **Opt-in and byte-stable.** Every new season or robot field is optional, defaults to the
   existing behavior and is omitted from JSON when absent (`skip_serializing_if`). A season,
   project or package written before this extension loads, validates, hashes and replays exactly
   as before. Validation reports (`validation.json`) for seasons that do not use the new fields
   are unchanged.
2. **One engine.** Rapier3D and `Game::step` stay the single authoritative simulation. Experiments
   run the same engine headless. No year-specific behavior enters the core.
3. **Failures are physical.** Reliability never scales a score or removes a piece. A failed action
   changes mechanism state, leaves the piece somewhere real and writes a ledger event.
4. **Seeded and separable.** All randomness derives from the match seed through named streams
   (section 5). Identical configuration and seed give an identical ledger.
5. **Provenance travels with numbers.** A value is Measured, Fitted, Estimated or Default. Records
   carry that label from the calibration profile through the robot to every experiment export.
6. **Units.** Engine fields keep the existing convention: SI (m, kg, s, rad, N) and ticks of
   0.01 s for durations. Calibration documents carry an explicit unit string per quantity.

## 2. Robot and season additions (`src/model.rs`)

All fields below are `Option` and skipped when `None`.

### 2.1 `Robot.drivetrain: Drivetrain` — force-limited response model

| Field | Unit | Range | Meaning |
|---|---|---|---|
| `max_force` | N | 10–5000 | Peak tractive force at standstill, whole robot |
| `free_speed` | m/s | 0.1–20 | Speed where available force reaches zero. Force falls linearly from `max_force` at 0 to 0 at `free_speed`. Absent: constant force |
| `accel_curve` | [[m/s, m/s²]] | 2–16 points; first speed 0, speeds strictly ascending, each speed 0–20; each accel 0–30, the first (standstill) accel above 0 | Fitted net acceleration versus speed at `reference_mass`. Replaces the force line (`max_force` is still required and validated, but not read). Linear interpolation, clamped at the ends |
| `reference_mass` | kg | 1–200 | Mass the curve was measured at. Required with `accel_curve`, rejected without it |
| `brake_decel` | m/s² | 0.1–30 | Peak deceleration when the command opposes the current velocity. Absent: the drive acceleration available at standstill |
| `yaw_accel` | rad/s² | 0.5–100 | Peak yaw acceleration. Absent: 12 (the legacy constant) |
| `response_ticks` | ticks | 0–50 | Pure delay between a translation command and the drivetrain acting on it |
| `yaw_response_ticks` | ticks | 0–50 | Same for the turn command |

Semantics when `drivetrain` is present:

- Available acceleration along the commanded change is `a(v) = F(v) / mass`, or
  `curve(v) × reference_mass / mass`, where `v` is the robot's speed along the commanded
  velocity change, floored at 0 (on a straight line this is the planar speed) and `mass` is
  `profile.mass` plus the mass of held pieces.
- A commanded speed above the reachable speed (`free_speed`, or the speed where a fitted curve
  reaches zero and stays there) is capped at that speed.
- The traction cap is `grip × surface_grip × 9.81` (section 2.5). The applied limit is
  `min(a(v), traction)` when speeding up and `min(brake_decel or a(0), traction)` when the
  commanded velocity change opposes the current velocity.
- `profile.speed` stays the commanded top speed and `profile.yaw_rate` the yaw rate cap.
  `profile.accel` is ignored by this model (it is still validated).
- A zero command, and a disabled (Coast) phase, brake actively to a stop at the brake limit; on
  a slope the same limit also cancels the in-plane part of gravity, so the robot holds where
  standstill force and traction exceed `g sin θ`. The tick in which braking passes through zero
  speed is split so the robot does not reverse. Disabling empties the response delay lines.
- Heading loops of force-model robots cap the commanded yaw rate at `sqrt(2 × yaw_accel × e)`
  for a heading error `e`, the rate they can still brake from.
- On a flat unobstructed floor the **net** acceleration equals the modeled value: the model
  compensates the chassis-floor friction the legacy model leaves in.
- Mass matters: doubling `profile.mass` halves unobstructed acceleration wherever traction is not
  the binding limit.

When `drivetrain` is absent the legacy model is unchanged: an acceleration cap
`min(profile.accel, grip × 9.81)` applied as a mass-scaled impulse, so unobstructed acceleration
is independent of mass (measured: cap minus about 0.06 g of chassis-floor friction). Existing
ledgers are preserved. Migrating a robot is an explicit action: set
`max_force = profile.accel × profile.mass`.

### 2.2 `Robot.reliability: Reliability` — mechanism variability

| Field | Unit | Range | Meaning |
|---|---|---|---|
| `intake_success` | probability | 0–1 | Chance one pickup attempt acquires a piece that is inside the intake zone. Absent: 1 |
| `intake_retry_ticks` | ticks | 0–600 | Extra wait after a missed attempt before the intake tries again |
| `transfer_delay` | `Variation`, ticks | 0–600 | Extra handoff time per acquired piece, added to `equipment.transfer_ticks` |
| `jam_chance` | probability | 0–0.5 | Chance per shot attempt that the feed jams: nothing is released and the shooter is blocked |
| `jam_ticks` | `Variation`, ticks | 1–1000 | How long a jam blocks the shooter. Required when `jam_chance` > 0 |
| `shot_speed_sd` | fraction | 0–0.2 | Shot-to-shot exit speed scatter, standard deviation as a fraction of the commanded speed |
| `shot_yaw_sd` | rad | 0–0.2 | Shot-to-shot horizontal direction scatter |
| `place_success` | probability | 0–1 | Chance a placement that reaches its seat actually seats. On failure the piece is released as a free body at the seat and falls |
| `arm_delay` | `Variation`, ticks | 0–600 | Extra arm travel time per placement or climb attempt |
| `climb_success` | probability | 0–1 | Chance a climb attempt latches, drawn when the lift completes. On failure the hook lets go: the robot falls back under gravity alone and may retry once it is back on the floor |
| `recovery_ticks` | ticks | 0–1000 | Time the affected mechanism is unavailable after any failed attempt |

`Variation` is one of `{"Fixed":{"value":v}}`, `{"Uniform":{"min":a,"max":b}}` or
`{"Normal":{"mean":m,"sd":s,"min":a,"max":b}}` (clamped to `[min, max]`: a draw beyond a bound
returns that bound, so asymmetric bounds shift the mean drawn). Bounds are validated:
finite, `min ≤ max`, `sd ≥ 0`, mean inside `[min, max]`, all inside the field's range.

Ledger events for failures have `delta` 0 and the robot attached, and the piece where there is
one (`Climb slip` carries none): `Intake miss`, `Feed jam`, `Placement failed`, `Climb slip`.
None of them is a credit: credits are `Entry …`, `Place …` and `Climb <station id>` with the
station's points. `Climb slip` does begin with `Climb `, so a consumer matches climb credit by the
full `Climb <station id>` or by `delta > 0`, never by the bare prefix. Piece conservation
(`Game::conserved`) holds on every tick.

`equipment.spinup_ticks` (0–600, optional) is a nominal, non-random delay: once fire is
commanded from idle the first release waits this long. The shooter counts as idle again after
`spinup_ticks` ticks without a fire command.

A robot with a `reliability` or `driver` block (even one that holds only a driver `label`) is
**uncertain**; a robot with neither is **nominal**. Experiment records state which.

### 2.3 `Robot.driver: DriverProfile` — driver behavior for bot-controlled robots

Requires `bot`. The existing `bot` fields keep their meaning (`role`, `speed_scale`,
`reaction_ticks`, `steering_noise`).

| Field | Unit | Range | Meaning |
|---|---|---|---|
| `label` | text ≤ 64 | | Display name such as a preset. No effect on behavior |
| `reaction_jitter` | ticks | 0–50 | Uniform extra ticks added to `bot.reaction_ticks` per decision |
| `throttle_variation` | fraction | 0–0.5 | Per decision the speed scale is multiplied by `1 − U(0, x)` |
| `aim_error` | rad | 0–0.2 | Standard deviation of a heading error drawn per aim or alignment attempt (`aim_error × N(0, 1)`, so about a third of attempts are off by more), held until that attempt ends or for 300 ticks, then redrawn |
| `align_delay` | `Variation`, ticks | 0–300 | Dwell after the robot is aligned before the driver triggers a shot or placement |
| `execution` | probability | 0.05–1 | Chance per decision that a ready mechanism action is actually triggered |
| `reconsider_ticks` | ticks | 0–1000 | Minimum time a chosen objective is kept unless it becomes unavailable |
| `abandon_ticks` | ticks | 50–3000 | Time without progress before the objective is abandoned for an alternative |
| `recovery_ticks` | ticks | 0–600 | Hesitation after a missed or failed action |
| `congestion_awareness` | 0–1 | | 0 ignores traffic. Higher values prefer objectives away from other robots and yield earlier |
| `risk` | 0–1 | | 0 conservative, 1 aggressive: scales how much misalignment and range error the driver accepts before triggering |
| `pacing` | true/false | | true paces the match: tops up the hopper before shooting while the goal stays open, empties it once it starts, and leaves for a climb only when the time left requires it. Unset is off in the engine; the desktop app turns it on for every bot in a comparison that does not set it |

Driver fields change controller commands only. They never touch scoring. Robots without `driver`,
or whose `driver` holds only `label`, keep the exact legacy bot behavior. Any other driver field
switches on the profiled decision layer (objective choice, abandon, traffic, free firing pose),
so adding a single field such as `risk` to a legacy bot is not a ledger no-op.

Presets live in `data/driver-presets.json` (Developing, Experienced, Elite) and are labeled
uncalibrated. They are illustrative, not measured.

### 2.4 `Robot.calibration: CalibrationRef`

`{ id, hash, status, measured, fitted, estimated, defaults, synthetic, fingerprint }`
(`synthetic` is omitted when false). Written when a calibration profile is applied (section 4).
Applying a second profile merges its counts with the earlier reference (same profile: the larger
count; another profile: the sum, each count capped at 64) and keeps the synthetic mark, so the
status never loses an earlier provenance; `id` and `hash` name the last profile. `status` is computed, never typed in:
`Uncalibrated` (all applied quantities Default), `Estimated` (none Measured or Fitted, at least
one Estimated), `Partial` (some but not all Measured or Fitted), `Calibrated` (all Measured or
Fitted). `fingerprint` is the hash of the robot's calibrated fields at apply time; if the robot
is edited afterwards the fingerprint no longer matches: the builder, the calibration report and
the experiment views say "modified since calibration", and experiment records carry
`"modified": true` in that robot's provenance (records written before that flag existed carry
none). A robot without the field is "Uncalibrated · builder values" (experiment records write
"Uncalibrated, builder values").

### 2.5 Season and piece

- `Season.surface_grip` (0.2–1.5): multiplier on `profile.grip` for robots that use the
  force-limited model. Absent: 1. Represents carpet condition.
- `Piece.angular_damping` (0–10): absent keeps the legacy 1.2.
- `Piece.linear_damping` (0–5): absent keeps 0. A lumped stand-in for air drag and rolling loss.

`radius`, `mass`, `friction` and `bounce` were already configurable per piece.

## 3. Random streams (`src/sim/random.rs`)

`draw(seed, stream, actor, n) -> u32` is a stateless counter-based hash. `stream` is a fixed
constant per subsystem, `actor` is the stable robot index (or piece id), `n` is that actor's own
attempt counter for the stream. Streams: `INTAKE`, `TRANSFER`, `JAM`, `SHOT`, `PLACE`, `CLIMB`,
`ARM`, `DRIVER_REACTION`, `DRIVER_THROTTLE`, `DRIVER_AIM`, `DRIVER_ALIGN`, `DRIVER_EXECUTION`.

Consequences: the k-th intake attempt of robot 2 draws the same number whatever any other
subsystem or robot did, so paired experiments share luck where the behavior is comparable.
Changing a robot still changes later events through physics and decisions; that divergence is
real and documented, not hidden.

The legacy draws (elevation spread, steering noise, outlet choice) keep their existing formulas
so old ledgers do not move.

The approximate normal is arithmetic only (sum of uniforms), so results do not depend on the
platform's math library.

## 4. Calibration profile (`src/calibration.rs`)

A portable JSON document, independent of any season:

```json
{
  "format": "fieldlab-calibration",
  "version": 1,
  "id": "example-swerve",
  "name": "Example swerve",
  "robot": "free text",
  "created": "2026-12-15",
  "notes": "free text",
  "sources": [
    {"id": "log-17", "kind": "Telemetry", "description": "…", "conditions": "practice carpet, fresh battery",
     "date": "2026-11-02", "file_sha256": "…", "samples": 12, "synthetic": false}
  ],
  "drivetrain": { "mass": {"value": 52.0, "unit": "kg", "provenance": "Measured", "source": "scale-1"} },
  "mechanisms": { "shooter": { "rate": {"value": 6.0, "unit": "pieces/s", "provenance": "Estimated"} } }
}
```

Every number is a `Quantity`: `value`, `unit`, `provenance` (`Measured` | `Fitted` | `Estimated`
| `Default`), and optionally `source` (must name an entry in `sources`), `uncertainty`
(`{"Range":{"low":a,"high":b}}` or `{"Sd":{"sd":s}}`), `samples`, `conditions`, `notes`.
Measured and Fitted quantities must name a source. A source marked `synthetic: true` forces the
profile summary to say synthetic.

Drivetrain quantities: `mass` (kg), `com_x`, `com_y`, `com_z` (m), `max_speed` (m/s),
`max_yaw_rate` (rad/s), `max_force` (N), `free_speed` (m/s), `brake_decel` (m/s²),
`traction` (coefficient, unit `1`), `yaw_accel` (rad/s²), `response_delay` (s),
`yaw_response_delay` (s), plus `accel_curve` (`points` of [m/s, m/s²] with one shared
provenance block).

Mechanism quantities: `intake.acquire_time` (s), `intake.success`, `intake.retry_delay` (s),
`transfer.delay` (s), `transfer.delay_sd` (s), `storage.capacity` (pieces),
`shooter.rate` (pieces/s), `shooter.exit_speed` (m/s), `shooter.elevation` (rad),
`shooter.speed_sd` (fraction), `shooter.yaw_sd` (rad), `shooter.elevation_spread` (rad),
`shooter.jam_chance`, `shooter.jam_time` (s), `shooter.spinup` (s), `placement.time` (s),
`placement.time_sd` (s), `placement.success`, `climb.time` (s), `climb.success`,
`recovery.time` (s).

Accepted alternate units are converted on load and reported: `lb`, `ft/s`, `ft/s^2` (or
`ft/s²`), `in`, `ft`, `deg`, `deg/s`, `ms`, `%`.

`apply(profile, robot)` writes the engine fields, quantizes durations to ticks, and returns a
report listing each applied value, its effective (quantized) value, its provenance and anything
skipped with the reason (for example a shooter rate on a robot with no shooter). It sets
`robot.calibration`.

## 5. Telemetry and model validation

- **Neutral telemetry CSV** (`src/telemetry.rs`): header row, one sample per row. Required
  column `timestamp_s`. Optional columns `x_m`, `y_m`, `heading_rad`, `vx_mps`, `vy_mps`,
  `omega_radps`, `cmd_vx_mps`, `cmd_vy_mps`, `cmd_omega_radps`. A column map JSON renames and
  scales exported columns (for example an AdvantageScope CSV export) into these names.
- **Event CSV**: `timestamp_s,event,value` with events such as `intake_attempt`,
  `intake_acquired`, `shot`, `score`, `place_start`, `place_done`, `climb_start`, `climb_done`.
- **Fitting** produces a calibration profile whose quantities are `Fitted`, with sample counts,
  spread and the source file hash.
- **Validation datasets** (`fieldlab-validation`, version 1) declare `role`: `calibration` or
  `holdout`. A profile is only reported as validated against a holdout dataset whose source
  file hashes differ from the hashed files it was fitted on; the robot must carry no earlier
  calibration, the profile must apply something and must not stand for an exported robot
  calibration. Independence is by file identity (SHA-256 of the bytes read), not by content.
  Tolerances are fixed in `src/calibration/check.rs` (`Kind::tolerance`); docs/CALIBRATION_GUIDE.md
  copies them as prospective targets.

## 6. Experiments (`src/experiment.rs`, `src/stats.rs`)

An experiment record (version 2, `format: "fieldlab-experiment"`) holds:

- `spec`: `kind` (`SingleVariable` | `Archetype` | `Alliance`; `Sensitivity` sweeps are a
  separate record type, `format: "fieldlab-sweep"`, with N values instead of two arms), `name`,
  `question`, focus `slot`, the complete `baseline` and `variant` seasons, the `seeds` list, and
  for single-variable runs the parameter id with entered and effective values.
- `engine`: crate version and executable hash (`build`, optional: the caller supplies it).
- `trials`: one entry per seed and arm with config hash and either `metrics` (ledger hash, ticks,
  scores, ranking points, per-robot metrics and alliance metrics) or `error`.
- `summary`: per metric, descriptive statistics for A and B and the paired difference
  (n, mean, median, min, max, percentiles for A and B, standard deviation, 95% t interval, and
  the seeds where B did better, equal or worse, stored as `better`, `equal`, `worse`) and a
  verdict (`FavorsBaseline` | `FavorsVariant` | `NoDifference` | `Inconclusive`). A direction
  needs at least 5 pairs and an interval that excludes zero; `NoDifference` needs at least 2
  pairs, all exactly zero.
- `provenance`: calibration reference, nominal or uncertain label and, since the fix-experiments
  stage, the `modified` flag per robot.
- `hashes`: spec, both configurations and results. `checksum` covers the whole record.
- `status`: `Complete`, `Cancelled` or `Partial`, with every failed trial listed.

Version 1 records (one seed) stay readable and are labeled legacy. Records with one parameter
key and no `changes`: their `fire_ticks` value was entered per lane; the viewer shows the true
total rate from the stored configuration. Records the comparison form writes with `changes` and
`parameter` (any of its 12 settings) read as the setting that changed, with no per-lane note.

Seed presets are 5, 10 and 30. Worker threads are bounded (default: available cores minus one,
at most 4). Cancellation is checked every 64 ticks inside a trial and before each new trial;
completed pairs are kept.

Simulated frequencies are never presented as probabilities of real match outcomes.

## 7. Desktop commands

`experiment_plan`, `experiment_start`, `experiment_status`, `experiment_cancel`,
`experiment_list`, `experiment_open`, `experiment_rename`, `experiment_delete`,
`experiment_export`, `experiment_import`, `calibration_import`, `calibration_apply`,
`calibration_export`, `calibration_template`, `model_validate`. Payloads are summarized in
section 12.4.

## 12. Implementation record

Recorded December 16, 2026 for the extension built from commit 812fab1 (merged on branch
`claude/upbeat-brahmagupta-4o65ty`; this record was written on `fidelity/fix`). How each part was
verified, the final regression and the open items are in docs/FIDELITY_REPORT.md. Every stage
kept notes with its commands and real results in docs/fidelity/ (12.5). Nothing in this section
is a claim of empirical accuracy: every fixture is synthetic and no real team data was imported.

### 12.1 Where each section is implemented

| Section | Files | Public interfaces | Tests |
|---|---|---|---|
| 1, 2 (types, validation) | `src/model.rs`, `kit/season.schema.json` (additive), `web/types.ts` | `Drivetrain`, `Reliability`, `Variation` (`within`), `DriverProfile`, `CalibrationRef`, `CalibrationStatus`, `Robot::uncertain()`, `Equipment.spinup_ticks`, `Piece.angular_damping`/`linear_damping`, `Season.surface_grip`; errors `E_DRIVETRAIN`, `E_RELIABILITY`, `E_DRIVER`, `E_CALIBRATION`, `E_EQUIPMENT`, `E_RANGE` | `tests/fidelity_contract.rs` (round trip, validation, legacy ledger pins) |
| 2.1 drivetrain | `src/sim/drivetrain.rs`, `src/physics.rs` (force branch, frictionless contact hook, slope hold), `src/sim.rs` | `frc_sim::sim::drivetrain::{curve, drive_accel, reachable_speed, brake_accel, traction_accel, limit, step, yaw_accel, GRAVITY, LEGACY_YAW_ACCEL}`, `Game::drive_mass`, `RobotState.spinup_remaining` | `tests/fidelity_physics.rs`, `tests/fidelity_review.rs` (sim-2, sim-5) |
| 2.2 reliability, spin-up | `src/sim/reliability.rs`, `src/sim.rs` (`actuate`), `src/sim/station.rs` | `NUDGE`, `LAUNCH_CEILING`, `RobotState.jam_remaining`, `RobotState.recovery_remaining`; ledger kinds `Intake miss`, `Feed jam`, `Placement failed`, `Climb slip` | `tests/fidelity_reliability.rs`, `tests/fidelity_polish.rs`, `tests/fidelity_review.rs` (sim-1, sim-3, sim-4) |
| 2.3 driver | `src/sim/driver.rs`, `src/sim/bot.rs`, `src/sim.rs` (`plan`, `free_stand`) | `behavioural`, `gain`, `turn`, `tolerance`, `LOOP_LAG`, `REAIM` (300), `TRAFFIC`, `DriverReport` as `RobotState.driver`; presets in `data/driver-presets.json` | `tests/fidelity_driver.rs`, `tests/fidelity_polish.rs` |
| 2.4, 4 calibration | `src/calibration.rs`, `src/calibration/{apply,units,check}.rs` | `calibration::{parse, check, load, canonical_hash, status, QUANTITIES}`, `apply::{apply, export, fingerprint, modified, label, engine_mean, stands_for_calibration}`; CLI `frc-sim calibration template / validate / apply / export / fit` | `tests/calibration.rs`; fixtures `tests/fixtures/calibration/*` (SYNTHETIC) |
| 3 random streams | `src/sim/random.rs` | `draw`, `unit`, `chance`, `normal`, `sample`, `ticks`; streams `INTAKE` … `DRIVER_EXECUTION` | unit tests in `src/sim/random.rs`; stream separation tests in `tests/fidelity_reliability.rs` and `tests/fidelity_driver.rs` |
| 5 telemetry, validation | `src/telemetry.rs`, `src/telemetry/fit.rs`, `src/telemetry/synthetic.rs`, `src/calibration/check.rs` | `telemetry::{read_drive, read_events, ColumnMap}`, `fit::{drive, events, profile}`, `check::{Dataset, validate, independence, Report}`; CLI `frc-sim model validate` | `tests/telemetry.rs`, `tests/calibration.rs` |
| 6 experiments | `src/stats.rs`, `src/experiment.rs`, `src/experiment/{parameters,metrics,sweep,legacy}.rs`, `src/main.rs` | `stats::{describe, paired, limitations, Verdict}`, `experiment::{single_variable, run, run_with, verify, reproduce, default_threads, SEED_PRESETS}`, `sweep::{run_sweep, verify_sweep, unique_best}`, `legacy::read_record`, `parameters::{parameter, list, list_all, all}`; CLI `frc-sim experiment run / compare / sweep / verify [--rerun] / parameters [--all]` | `tests/stats.rs` (with the independent `tests/fixtures/stats.json`), `tests/experiment.rs`, `src/main.rs` unit tests |
| 7 desktop | `desktop/src/experiment.rs` and `desktop/src/experiment/{ops,request,jobs,store}.rs`, `desktop/src/calibration.rs` | the ops in 12.4 | `desktop/src/experiment/tests.rs`, `desktop/src/calibration.rs` tests |
| UI | `web/parameters.ts`, `web/fidelity.ts`, `web/FidelityControls.tsx`, `web/calibration.ts`, `web/CalibrationPanel.tsx`, `web/experiments.ts`, `web/ExperimentWorkspace.tsx`, `web/Lesson.tsx`, `web/metrics.ts` | builder response model, reliability and driver controls; calibration panel; experiment workspace; lesson steps 12 to 15 | vitest suites in `web/*.test.ts(x)` (server-side render, no desktop run) |

### 12.2 Deviations from sections 1 to 7

Each item is taken from the "Deviations" list of the stage note named in the last column, checked
against the code. Items that contradicted the text of sections 1 to 7 are also corrected there
(12.3).

| # | Section | Deviation or addition | Reason | Note |
|---|---|---|---|---|
| D1 | 2.1 | `v` in `a(v)` is the speed along the commanded velocity change, floored at 0, not the total planar speed | Total speed left a robot near free speed almost no steering authority; identical on a straight line | drivetrain-physics 4.2 |
| D2 | 2.1 | Commands are capped at the reachable speed (`free_speed`, or where a fitted curve reaches zero) | Without it a diagonal command could hold a speed above free speed under D1 | drivetrain-physics 4.3 |
| D3 | 2.1 | `mass` is chassis plus held pieces (payload aware); the rigid body keeps the chassis mass | Requested by the stage brief | drivetrain-physics 4.1 |
| D4 | 2.1 | Zero command and disabled phases are an active brake stop; disabling empties the delay lines; braking through zero speed is split inside the tick; a slope hold cancels in-plane gravity within the same limit | The force model's floor contact is frictionless, so the robot is always under servo control | drivetrain-physics 3.3, 4.4, 4.7, 4.8; final-review sim-2 |
| D5 | 2.1 | `max_force` is required even when `accel_curve` replaces it, and not read | Contract shape kept; noted only | drivetrain-physics 4.5 |
| D6 | 2.1 | A curve whose standstill acceleration is 0 is rejected; speeds 0–20, accelerations 0–30 | Such a robot never starts and, without `brake_decel`, never stops | drivetrain-physics 4.6; final-review docs-5 |
| D7 | 2.1, 2.3 | Force-model heading loops cap the commanded rate at `sqrt(2 yaw_accel e)`; legacy robots keep the exact legacy arithmetic | Fixed gains overshot badly at low `yaw_accel` | final-review sim-5 |
| D8 | 2.2 | `Climb slip` begins with `Climb `; credits are matched by `Climb <station id>` or `delta > 0`. A station whose id is literally `slip` would be ambiguous; no validation was added (it would change validation of existing seasons) | Contract name kept | reliability 4.1 |
| D9 | 2.2 | A missed pickup nudges the piece 0.5 m/s away from the intake edge | Otherwise it is retried in the identical pose | reliability 4.2 |
| D10 | 2.2 | Recovery after an intake miss shows in `pickup_remaining`; `recovery_remaining` is the arm only | Reuses the existing intake cooldown | reliability 4.3 |
| D11 | 2.2 | `climb_success` is drawn at the top of the lift; a slip falls under gravity alone and retries only from the floor | Drawing at the start would change every climb-reliability replay | reliability 4.4; final-review sim-4 |
| D12 | 2.2 | Scattered exit speed is clamped to `[0.1 × launch, max(30, launch)]`; the 30 m/s ceiling can bind above about 16.2 m/s at sd 0.2 | Keeps exit speeds inside the validated launch range | reliability 3.4 |
| D13 | 2.2, 3 | A second number of one attempt (jam duration, shot yaw) uses the same counter with the top bit set (`n | 1 << 31`) | Keeps one counter per stream | reliability 3.1 |
| D14 | 2.2 | `jam_ticks` absent with `jam_chance > 0` cannot validate; the engine falls back to 1 tick rather than panic | Defensive only | reliability 4.6 |
| D15 | 2.2 | With `transfer_delay`, a multi-lane burst stops at the first piece still in its handoff (an extra shot attempt, so one more `JAM` draw); robots without `transfer_delay` keep the legacy burst | Makes "extra handoff time per acquired piece" hold for wide shooters without moving legacy ledgers | sim-polish 1 |
| D16 | 2.2 | Arm draws are per started attempt, so abandoned attempts consume a draw | Counter definition | reliability 6 |
| D17 | 2.3 | Any behavioural driver field (not `label`) switches on the profiled decision layer; there is no separate field | `{}` and `{label}` must stay legacy | driver-bots 8.1 |
| D18 | 2.3 | An aim attempt that has not finished after 300 ticks (`REAIM`) is redrawn | Otherwise an offset beyond a station's tolerance holds forever | driver-bots 8.3 |
| D19 | 2.3 | The end of a dwell or hesitation schedules a decision on that exact tick | Exact delay instead of rounding up to the next decision; shifts later decision ticks of profiled bots only | driver-bots 8.2 |
| D20 | 2.3 | Loop lag includes the decision hold for profiled bots and bots with a drivetrain delay (gain × lag ≤ 0.5 rad) | A bot with a long hold never lined up without it | driver-bots 8.5 |
| D21 | 2.3 | `throttle_variation` multiplies the existing `speed_scale` cap, so commands below the cap are unchanged | `speed_scale` is a cap on translation | driver-bots 8.6 |
| D22 | 2.3 | `RobotState.driver` (optional) added to the snapshot for profiled bots | Telemetry of the decision layer | driver-bots 8.4 |
| D23 | 2.3 | Profiled bots whose shooting stand-off lies in a `bot_avoid` zone shoot from the nearest free pose at the same range, and skip a target with none (kit/MECHANICS.md) | Legacy bots hold at the boundary | sim-polish 7 |
| D24 | 2.4 | A second profile merges counts with the earlier reference (max for the same profile, sum otherwise, capped at 64) and ORs `synthetic`; counts may overstate, never understate | The previous behavior labeled synthetic-fit values Calibrated without the mark | final-review calibration-4 |
| D25 | 2.4 | Experiment records write "Uncalibrated, builder values" | Stage brief wording | experiment-engine 4 |
| D26 | 4 | `Quantity.value` is `Option` (null only in the template; refused with `E_CAL_EMPTY`); `Curve.unit` is a pair; `SourceKind` is an enum (`Telemetry, EventLog, Measurement, Video, Document, Other`) | Template needs empty values; units of a curve were prose only | calibration 10.1–10.3 |
| D27 | 4 | Uncertainty feeds a `Variation` clamped at ±2 sd with a fixed-plus-extra split; `apply` reports the engine mean when the clamp is uneven (`engine_mean`) | The engine clamps, it does not truncate | calibration 10.4; final-review calibration-8 |
| D28 | 4 | `transfer.delay` and `placement.time` own both their fixed tick field and the per-attempt extra; `climb.time` and `placement.time` both map to `arm.ticks`; `intake.acquire_time` maps to `profile.pickup_ticks`; the curve's `reference_mass` is the profile mass, else the robot's | The engine has one arm time and an instantaneous capture | calibration 10.5–10.8, 10.13 |
| D29 | 4 | `fingerprint` covers a fixed field set (every field a quantity can write, plus lanes) | Recomputable without the profile | calibration 10.9 |
| D30 | 4 | Durations within 1e-9 tick of a half tick round away from zero | 0.145 s rounded to 14 ticks in binary | final-review calibration-9 |
| D31 | 4 | `export` of a robot whose calibration it cannot account for adds a `robot-calibration` source (kind Other) carrying the synthetic mark | The export otherwise dropped the synthetic label | final-review calibration-5 |
| D32 | 5 | Validation datasets, metric kinds, units and the `WithinTarget`/`WithinLimit` split are this extension's design; tolerances live in `check.rs` | The contract referred to a guide that did not exist yet | calibration 10.10 |
| D33 | 5 | The report has `validated` next to `holdout`; holdout needs hashes on file sources, a robot with no earlier calibration, a profile that applied something and no `robot-calibration` source | Stricter than the brief, never looser | calibration 10.12; final-review calibration-1 |
| D34 | 5 | `calibration fit` takes `--mass` (Estimated) and `--synthetic`; a `# … SYNTHETIC …` comment does the same; comment lines are bounded (64 kept, 256 bytes each) | Mass is not in a drive log; bounded memory | calibration 10.11; final-review calibration-7 |
| D35 | 5 | `ShotInterval` and `Spinup` leave out spacings and runs that span a `Feed jam` | Matches the measured definition | final-review calibration-2 |
| D36 | 6 | Paired counts are `better`, `equal`, `worse`; `wins`, `ties`, `losses` are match results. A trial has `metrics` or `error`, no `status` | Name clash | experiment-engine 0 |
| D37 | 6 | Sensitivity is a separate record (`format: "fieldlab-sweep"`); `ExperimentSpec` refuses that kind (`E_KIND`); records carry `format` | N values, not two arms | experiment-engine 1, 2 |
| D38 | 6 | `engine.build` is optional; the CLI and desktop supply it (the CLI canonicalizes a linked executable; without a hash stderr says why) | The core cannot hash its host | experiment-engine 3; final-review files-5 |
| D39 | 6 | `NoDifference` needs at least two pairs | "n = 1: no interval" | experiment-engine 6 |
| D40 | 6 | `jam_chance` also writes `jam_ticks` (100 ticks) when absent; `speed` also owns `/route/*/speed` | Validation requires both | experiment-engine 7 |
| D41 | 6 | Archetype keeps the replaced robot, Alliance the focus robot, on its alliance; SingleVariable requires the variant to be exactly the parameter's result; `arm_time` is refused on an arm that neither places nor climbs | Metrics are read from the focus side | experiment-engine 8; final-review experiment-6 |
| D42 | 6 | 35 parameters: the original 19 (`PARAMETERS`, the default CLI listing) plus 16 in `FIDELITY_PARAMETERS`; `experiment parameters --all` lists all 35; `max_force` is unavailable on a fitted-curve robot (new experiments only) | Stored records and the CLI listing keep their shape | experiment-fidelity 1, 2; docs-finish |
| D43 | 6 | New sweeps refuse `focus.first_credit_s` and `focus.auto_completed_s`; on a tie for the best mean the record's `best` names the first tied value and the views and limitations say no value is best | Optional metrics dropped whole seeds; stored records must still verify | final-review experiment-3, experiment-7 |
| D44 | 6 | Version 1 records gained optional `changes` and `parameter`; a version 1 record with `changes` reads as the setting that changed | The P0 form writes 12 settings | p0-experiment-correctness; final-review legacy-1 |
| D45 | 6 | The zero-point entry count includes entries into the opponent's target (the match view counts those as own goals) | Hashed into stored records; disclosed instead of changed | final-review legacy-3 |
| D46 | 7 | Extra ops `experiment_plan` and `experiment_import {comparison: true}`; export and import paths come from native dialogs; a Partial run is a record status of a `complete` job; one job at a time (`E_BUSY`), no queue; jobs do not survive an app restart; jobs are refused during the lesson (`E_LESSON`) | Webview never names a path; simple job model | experiment-jobs |
| D47 | 7 | Export replace flow: an export that finds a file returns `E_EXISTS … [E_REPLACE_READY]` and remembers the destination; `{id, replace: true}` then writes there once without a second dialog | Avoids the two-dialog replace | experiment-fidelity (workspace changes) |
| D48 | UI | Driver preset labels get " · edited" after edits; an unset driver field shows "Not set"; the calibration panel is a collapsible section and derives import warnings in the browser; the sweep metric picker offers six metrics | UI choices | builder-fidelity-ui, calibration-ui, experiment-workspace |

### 12.3 Corrections made to sections 1 to 7 on December 16, 2026

1. 2.1 `accel_curve` range: was "accel ≥ 0"; now the enforced bounds (first point's acceleration
   above 0, speeds 0–20, accelerations 0–30) and that `max_force` is not read with a curve
   (final-review docs-5; D5, D6).
2. 2.1 `v` and `mass`: was "the current planar speed"; now the speed along the commanded change
   and chassis plus held pieces (D1, D3). Added the reachable-speed cap (D2), the active brake,
   slope hold and delay-line rules (D4) and the heading-rate cap (D7).
3. 2.2 failure events: was "the robot and piece attached" and "none of them matches … `Climb …`";
   now `Climb slip` has no piece and does start with `Climb `, with the matching rule (docs-5, D8).
4. 2.2 nominal and uncertain: now says a block, even a label-only driver block, makes a robot
   uncertain (`Robot::uncertain`).
5. 2.3 `aim_error`: was a heading error "held until that attempt ends"; now a standard deviation,
   redrawn after 300 ticks (final-review web-4, D18).
6. 2.3 legacy behavior: added that a label-only driver block is legacy and any other field turns
   on the profiled layer (D17).
7. 2.4 `CalibrationRef` field list: added `synthetic` (docs-5); added the merge rule (D24); the
   "modified since calibration" sentence now says where it appears and that records carry a
   `modified` flag (final-review docs-2, web-1); the experiment label wording (D25).
8. 4 units: `ft/s²` is accepted as well as `ft/s^2`.
9. 5 holdout rule: the extra conditions (D33), independence by file bytes, and where the
   tolerances live (D32).
10. 6: Sensitivity is a separate record type (D37); `engine.build` optional (D38); trials have
    `metrics` or `error` (D36); `better`, `equal`, `worse` and the verdict thresholds; the
    `modified` provenance flag; version 1 records with `changes` (D44); cancellation every
    64 ticks.
11. 7: added `experiment_plan`; payloads now point to 12.4.

Already corrected before this record by the stage that changed the behavior: the `Variation`
paragraph in 2.2 says clamped, not truncated (final-review sim-3), and the `climb_success` row
describes the fall from the top of the lift (sim-4).

### 12.4 Desktop commands

All are `invoke("command", {op, data})`; errors reject with text that starts with an `E_` code.
Full payloads and replies: docs/fidelity/experiment-jobs.md "Commands (for the UI)", "Start
request", "Plan", "Status" and "List row", and docs/fidelity/calibration.md section 9.

| op | data | reply |
|---|---|---|
| `experiment_plan` | same as `experiment_start` | the plan (explicit diff, held constant, trial count) without running, plus `threads`, `threads_max` |
| `experiment_start` | `{kind: SingleVariable / Archetype / Alliance / Sensitivity, …}` built from the current project | job status (`queued` or `running`) plus `plan`; returns at once. `E_BUSY` while a job runs, `E_LESSON` in the lesson, `E_BENCHMARK` during a performance run, `E_STALE` when the request's project `epoch` is no longer current (also for `experiment_plan`) |
| `experiment_status` | `{job}` or `null` (newest job) | status with progress and partial summary, or `null` |
| `experiment_cancel` | `{job}` or `null` | status with `cancel_requested: true`; idempotent |
| `experiment_list` | `null` | list rows, newest first |
| `experiment_open` | `{id}` | `{id, name, format, kind, legacy, verified: true, record}` (version 1 adds `original`); `E_VERIFY …` on a damaged file |
| `experiment_rename` | `{id, name}` | the updated row (display name kept outside the checksummed record) |
| `experiment_delete` | `{id, confirmed: true}` | `null` (`E_CONFIRM` without confirmation) |
| `experiment_export` | `{id, overwrite?}` or `{id, replace: true}` | `{id, path}` through a save dialog; `E_EXISTS … [E_REPLACE_READY]` when a file is there (D47) |
| `experiment_import` | `{}` (file dialog) or `{comparison: true}` | `{entry, duplicate_of}` |
| `calibration_template` | `{save?: true}` | `{profile, saved}` |
| `calibration_import` | `{profile}` or `{}` (file dialog) | `{profile, report}` (`E_CAL_…` on an invalid profile) |
| `calibration_apply` | `{slot, profile}` | `{project, report, label, saved: false}`; the session changes only when the UI sends `apply` with `project` |
| `calibration_export` | `{slot, origin?, save?: true}` | `{profile, report, label, saved}` |
| `model_validate` | `{slot, dataset?, profile?}` | the validation report; show `validated` as the verdict, `holdout` only as "independent data" |

The version 1 ops (`experiment_run`, `experiment_load`, `experiment_delete` with `true`,
`experiment_export` with `null`) are unchanged and used only by the lesson's comparison form.

### 12.5 Stage notes

| Area | Notes |
|---|---|
| P0 comparison and builder correctness | [p0-experiment-correctness.md](fidelity/p0-experiment-correctness.md) |
| Statistics and experiment engine | [experiment-engine.md](fidelity/experiment-engine.md) |
| Synthetic arena season and legacy pins | [arena-season.md](fidelity/arena-season.md) |
| Drivetrain, piece damping, spin-up | [drivetrain-physics.md](fidelity/drivetrain-physics.md) |
| Reliability | [reliability.md](fidelity/reliability.md) |
| Driver profiles and bot fixes | [driver-bots.md](fidelity/driver-bots.md) |
| Builder fidelity controls | [builder-fidelity-ui.md](fidelity/builder-fidelity-ui.md) |
| Desktop experiment jobs | [experiment-jobs.md](fidelity/experiment-jobs.md) |
| Experiment workspace and lesson | [experiment-workspace.md](fidelity/experiment-workspace.md) |
| Calibration, telemetry, model validation | [calibration.md](fidelity/calibration.md) |
| Calibration UI | [calibration-ui.md](fidelity/calibration-ui.md) |
| Calibration guide | [calibration-guide.md](fidelity/calibration-guide.md) |
| Every parameter in experiments | [experiment-fidelity.md](fidelity/experiment-fidelity.md) |
| Burst handoff, free firing pose, speed, determinism | [sim-polish.md](fidelity/sim-polish.md) |
| Final independent review and fixes | [final-review-fixes.md](fidelity/final-review-fixes.md), [fix-experiments.md](fidelity/fix-experiments.md) |
| This record, report, ledgers, final regression | [docs-finish.md](fidelity/docs-finish.md), [FIDELITY_REPORT.md](FIDELITY_REPORT.md) |
