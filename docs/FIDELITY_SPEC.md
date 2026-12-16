# Engineering fidelity extension · contract specification

Status: contract revision 1, December 15, 2026. This document is the shared data contract for the
fidelity and experimentation extension. It extends PRD.md and SEASON_KIT_SPEC.md; it does not
replace them. Section 12 records what is actually implemented and verified. Nothing here is a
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
| `accel_curve` | [[m/s, m/s²]] | 2–16 points, speeds strictly ascending from 0, accel ≥ 0 | Fitted net acceleration versus speed at `reference_mass`. Replaces the force line. Linear interpolation, clamped at the ends |
| `reference_mass` | kg | 1–200 | Mass the curve was measured at. Required with `accel_curve`, rejected without it |
| `brake_decel` | m/s² | 0.1–30 | Peak deceleration when the command opposes the current velocity. Absent: the drive acceleration available at standstill |
| `yaw_accel` | rad/s² | 0.5–100 | Peak yaw acceleration. Absent: 12 (the legacy constant) |
| `response_ticks` | ticks | 0–50 | Pure delay between a translation command and the drivetrain acting on it |
| `yaw_response_ticks` | ticks | 0–50 | Same for the turn command |

Semantics when `drivetrain` is present:

- Available acceleration along the commanded change is `a(v) = F(v) / mass`, or
  `curve(v) × reference_mass / mass`, where `v` is the current planar speed.
- The traction cap is `grip × surface_grip × 9.81` (section 2.5). The applied limit is
  `min(a(v), traction)` when speeding up and `min(brake_decel or a(0), traction)` when the
  commanded velocity change opposes the current velocity.
- `profile.speed` stays the commanded top speed and `profile.yaw_rate` the yaw rate cap.
  `profile.accel` is ignored by this model (it is still validated).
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

Ledger events for failures have `delta` 0 and the robot and piece attached:
`Intake miss`, `Feed jam`, `Placement failed`, `Climb slip`. None of them matches the credit
patterns `Entry …`, `Place …` or `Climb …`. Piece conservation (`Game::conserved`) holds on every
tick.

`equipment.spinup_ticks` (0–600, optional) is a nominal, non-random delay: once fire is
commanded from idle the first release waits this long. The shooter counts as idle again after
`spinup_ticks` ticks without a fire command.

A robot with any `reliability` or `driver` field is **uncertain**; a robot with neither is
**nominal**. Experiment records state which.

### 2.3 `Robot.driver: DriverProfile` — driver behavior for bot-controlled robots

Requires `bot`. The existing `bot` fields keep their meaning (`role`, `speed_scale`,
`reaction_ticks`, `steering_noise`).

| Field | Unit | Range | Meaning |
|---|---|---|---|
| `label` | text ≤ 64 | | Display name such as a preset. No effect on behavior |
| `reaction_jitter` | ticks | 0–50 | Uniform extra ticks added to `bot.reaction_ticks` per decision |
| `throttle_variation` | fraction | 0–0.5 | Per decision the speed scale is multiplied by `1 − U(0, x)` |
| `aim_error` | rad | 0–0.2 | Heading error drawn per aim or alignment attempt and held until that attempt ends |
| `align_delay` | `Variation`, ticks | 0–300 | Dwell after the robot is aligned before the driver triggers a shot or placement |
| `execution` | probability | 0.05–1 | Chance per decision that a ready mechanism action is actually triggered |
| `reconsider_ticks` | ticks | 0–1000 | Minimum time a chosen objective is kept unless it becomes unavailable |
| `abandon_ticks` | ticks | 50–3000 | Time without progress before the objective is abandoned for an alternative |
| `recovery_ticks` | ticks | 0–600 | Hesitation after a missed or failed action |
| `congestion_awareness` | 0–1 | | 0 ignores traffic. Higher values prefer objectives away from other robots and yield earlier |
| `risk` | 0–1 | | 0 conservative, 1 aggressive: scales how much misalignment and range error the driver accepts before triggering |

Driver fields change controller commands only. They never touch scoring. Robots without `driver`
keep the exact legacy bot behavior.

Presets live in `data/driver-presets.json` (Developing, Experienced, Elite) and are labeled
uncalibrated. They are illustrative, not measured.

### 2.4 `Robot.calibration: CalibrationRef`

`{ id, hash, status, measured, fitted, estimated, defaults, fingerprint }`. Written when a
calibration profile is applied (section 4). `status` is computed, never typed in:
`Uncalibrated` (all applied quantities Default), `Estimated` (none Measured or Fitted, at least
one Estimated), `Partial` (some but not all Measured or Fitted), `Calibrated` (all Measured or
Fitted). `fingerprint` is the hash of the robot's calibrated fields at apply time; if the robot
is edited afterwards the fingerprint no longer matches and records say "modified since
calibration". A robot without the field is "Uncalibrated · builder values".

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

Accepted alternate units are converted on load and reported: `lb`, `ft/s`, `ft/s^2`, `in`, `ft`,
`deg`, `deg/s`, `ms`, `%`.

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
  files differ from the files it was fitted on. Tolerances are the prospective targets in
  docs/CALIBRATION_GUIDE.md.

## 6. Experiments (`src/experiment.rs`, `src/stats.rs`)

An experiment record (version 2) holds:

- `spec`: `kind` (`SingleVariable` | `Archetype` | `Alliance` | `Sensitivity`), `name`,
  `question`, focus `slot`, the complete `baseline` and `variant` seasons, the `seeds` list, and
  for single-variable runs the parameter id with entered and effective values.
- `engine`: crate version and executable hash.
- `trials`: one entry per seed and arm with status, config hash, ledger hash, ticks, scores,
  ranking points, per-robot metrics and alliance metrics.
- `summary`: per metric, descriptive statistics for A and B and the paired difference
  (n, mean, median, min, max, percentiles, standard deviation, 95% t interval, wins, ties,
  losses) and a verdict (`FavorsBaseline` | `FavorsVariant` | `NoDifference` | `Inconclusive`).
- `provenance`: calibration reference and nominal or uncertain label per robot.
- `hashes`: spec, both configurations and results. `checksum` covers the whole record.
- `status`: `Complete`, `Cancelled` or `Partial`, with every failed trial listed.

Version 1 records (one seed, one parameter key) stay readable. Their `fire_ticks` value was
entered per lane; the viewer shows the true total rate from the stored configuration and labels
the record legacy.

Seed presets are 5, 10 and 30. Worker threads are bounded (default: available cores minus one,
at most 4). Cancellation is checked between ticks; completed pairs are kept.

Simulated frequencies are never presented as probabilities of real match outcomes.

## 7. Desktop commands

`experiment_start`, `experiment_status`, `experiment_cancel`, `experiment_list`,
`experiment_open`, `experiment_rename`, `experiment_delete`, `experiment_export`,
`experiment_import`, `calibration_import`, `calibration_apply`, `calibration_export`,
`calibration_template`, `model_validate`. Exact payloads are in section 12 once implemented.

## 12. Implementation record

Filled in as each part lands. See docs/FIDELITY_REPORT.md for commands and results.
