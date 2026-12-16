# Calibration guide for YETI Robotics

This guide walks a team through its first real calibration profile and an honest check of it:
measure the robot, log tests with AdvantageKit, export the logs from AdvantageScope, fit
numbers with `frc-sim`, apply them to a robot, and compare the simulator with data it never saw.

It describes the code as it is on this branch (`frc-sim 0.1.0`). Every command shown was run on
the shipped synthetic fixtures before this guide was written, and every output excerpt is copied
from those runs (key by key; long outputs are cut). Nothing here was tested on a real robot or on a real AdvantageScope export,
because no measured data exists yet. Where this guide gives advice about your own robot, logging
code or AdvantageScope, it is advice, not something we checked.

Commands are run from the repository root after `cargo build --release -p frc-sim`, with
`target/release` on your `PATH` (or type `target/release/frc-sim` instead of `frc-sim`). Every
successful command prints JSON; errors print a line starting with `Error:` and an `E_` code.
`--out` always needs a new file name: `frc-sim` refuses to overwrite (`E_EXISTS`).

Contents: 1 What calibration is for · 2 Equipment · 3 Test protocols · 4 Getting data out of
AdvantageKit · 5 Fitting · 6 Building the profile by hand · 7 Applying · 8 Validating ·
9 Keeping it honest · 10 Worked example (synthetic).

## 1. What calibration is for, and what it is not

Fieldlab is a calibratable engineering simulator (Level 2), not a digital twin. Calibration
replaces builder guesses (top speed, acceleration, mechanism times, success rates) with numbers
that came from your robot, and records where each number came from. It does not make the
simulator accurate. The physics stays simplified: one acceleration curve, no battery voltage
dependence, a traction cap but no wheel slip model, launches without spin or (by default) drag, fixed-gain bot
controllers. A calibrated robot can still be wrong about anything you did not measure and check.

### Provenance

Every number in a profile carries one of four labels:

| Provenance | Meaning | Rule |
|---|---|---|
| `Measured` | Read directly from an instrument: scale, tape, stopwatch, video, log | Must name a source |
| `Fitted` | Estimated from logged data by a stated method (`frc-sim calibration fit`) | Must name a source |
| `Estimated` | A considered guess: CAD, a similar robot, a spec sheet | Source optional |
| `Default` | A builder default or placeholder. Not evidence of anything | |

### Status

When a profile is applied to a robot, the robot gets a status computed from the quantities that
were actually applied (skipped ones do not count; the acceleration curve counts as one). You
never type it in.

| Status | When |
|---|---|
| `Calibrated` | Every applied quantity is Measured or Fitted |
| `Partial` | Some, but not all, are Measured or Fitted |
| `Estimated` | None is Measured or Fitted, at least one is Estimated |
| `Uncalibrated` | All applied quantities are Default |

A robot that never had a profile applied shows "Uncalibrated · builder values". A status says
where the numbers came from, not how good the simulation is. The tool says so in every apply
summary.

### Synthetic labeling

Test data that was generated rather than measured is marked synthetic, and the mark travels:

- a CSV comment line (starting with `#`) that contains the word `SYNTHETIC` marks that log as
  synthetic, and so does `frc-sim calibration fit --synthetic`;
- a profile source with `"synthetic": true` makes every summary say "SYNTHETIC";
- a validation dataset or source with `"synthetic": true` makes the conclusion start with
  "SYNTHETIC data."

For real data: never pass `--synthetic`, and make sure no comment line in your CSV files
contains the word SYNTHETIC. Every file in `tests/fixtures/calibration/` is synthetic.

## 2. Equipment and setup

| Item | Use |
|---|---|
| Tape measure (and painter's tape) | Mark a straight lane on carpet with start, distance marks and stop zone; measure the lane |
| Scale (bathroom scale is fine, or two for front and rear) | Robot mass with bumpers and battery, as it drives |
| Robot logging with AdvantageKit | Drive and mechanism data (section 4) |
| Phone video with a known frame rate | Fallback timing for mechanisms, jams and spin-up. Time = frames ÷ frame rate; the resolution is one frame (about 33 ms at 30 frames/s, about 4 ms at 240 frames/s). Check the frame rate in the phone's settings or the file's details |
| A notebook or shared sheet | Date, battery, carpet, configuration, who drove, what went wrong |

**The lane.** Use carpet like the field's, flat and clean, long enough for the robot to reach top
speed, hold it for at least half a second, and stop with room to spare. Find the length with one
careful trial run before the session, then mark the start line, the distance marks you will use
and the stop zone with tape. Nothing in the lane.

**Batteries.** The model has one acceleration curve and no voltage dependence, so the fit
describes the battery state you tested with. Calibrate with the state you care about (usually
fresh, match-like batteries), use the same state for the holdout session, and record it: battery
label, resting voltage before the session, voltage after. If you test used batteries too, keep
them in separate files and sessions; do not mix them into one fit.

**Repetitions, and why.** One run tells you nothing about spread. The fitter reports the spread
between runs, and the validation step needs enough runs that sampling noise is smaller than the
tolerance. The fitter's hard minimums (section 5) are only what it needs to produce a number at
all. Practical targets:

| Test | Per session (suggested) | Fitter minimum |
|---|---|---|
| Standing starts to top speed, then stop | 6 or more, both directions | 15 derivative windows (the synthetic log's 3 standing starts at 50 Hz gave 159) and one stop |
| Turns in place at full rate | 4 or more, both directions | one turn held 0.3 s (25 samples) at top rate, with 5 samples between 20% and 80% of it while speeding up |
| Intake attempts | 50 or more | 5 attempts (success), 3 successes (time) |
| Shots in continuous bursts | 30 or more spacings | 5 spacings |
| Shot attempts for jam chance | 100 or more | 20 |
| Placements, climbs | 20 or more each | 3 finished (time), 5 attempts (success) |

Why 50 for a success rate: the standard error of a rate p measured over n attempts is
√(p(1−p)/n). At p = 0.85 that is 0.08 for n = 20, 0.05 for n = 50 and 0.036 for n = 100. The
validation tolerance for success rates is 10 percentage points, so with fewer than about 50
attempts in each of the calibration and holdout sessions, sampling noise alone can push you
outside it (section 10.4 shows this happening). In this version the simulated rate adds noise of
its own that robot attempts cannot reduce (section 8.4), so 50 attempts make the fitted rate
trustworthy but do not make an `IntakeSuccess` verdict reliable.

## 3. Test protocols

Each protocol matches what the estimator in `src/telemetry/fit.rs` assumes. If a run breaks the
assumption, delete it from the log (or keep it out of the file you fit) and write down why.

### 3.1 Straight-line acceleration and top speed

Gives: `max_speed`, `accel_curve`, `response_delay` (and, together with 3.2, the drive metrics of
section 8).

1. Robot at rest at the start line, pointed down the lane, heading held.
2. Command full speed in one step (full stick, or a button bound to a fixed full-speed command).
   The estimator treats the command as a step: it looks for the command magnitude rising from
   below half to above half of the run's command level.
3. Hold full command until the robot has been at top speed for at least half a second.
4. Stop (section 3.2), wait until the robot is fully at rest for a second, then repeat, alternating
   direction.

What to log, at the robot loop rate (AdvantageKit's usual 50 Hz is fine): time, measured velocity
(`vx`, `vy`), odometry position (`x`, `y`), and the commanded velocity at the moment the code
issued it (`cmd_vx`, `cmd_vy`). Without command columns, `response_delay` is refused.

What `max_speed` means: the speed the robot settles at under full command, which is your code's
commanded top speed if it caps speed below the motors' free speed. The estimator takes the
median speed of samples at or above 0.97 × the 99th percentile of the whole log, and needs 25
such samples and 0.3 s held.

The curve is acceleration against speed, from slopes of speed over 9-sample windows inside each
standing start, in 8 speed bins up to 0.97 × top speed, plus a standstill value from a straight
line through the windows below half of top speed. It is taken as measured at the robot's mass
(section 6), so weigh the robot in the same configuration.

A run is invalid if: the robot did not start from rest (speed must fall below max(0.1 m/s, 5% of
top speed) before the command), the command was ramped or partial, the robot turned, hit
something, lost traction visibly, was nudged, or never settled at top speed. Mixed driving from
matches does not fit this protocol and will mostly be refused; that is intended.

### 3.2 Stops from top speed

Gives: `brake_decel`, and the `StoppingDistance` metric.

At the end of each run of 3.1, release the command (or command zero) in one step while at top
speed, and let the robot stop by itself. Do not drive it back until it is at rest.

The estimator fits a straight line through speed between 80% and 20% of top speed in each stop
and averages the slopes (it assumes constant deceleration). It needs at least 6 samples in that
band per stop. A stop is invalid if the driver steered, braked with a reversed command, or the
robot hit something.

### 3.3 Turn in place

Gives: `max_yaw_rate`, `yaw_accel`, `yaw_response_delay`.

Robot at rest, command full rotation in one step, hold it until the rate has been steady for
at least half a second, release, wait at rest, repeat in the other direction. Log the yaw rate
(`omega`; otherwise the heading is differentiated) and the commanded yaw rate (`cmd_omega`).

The estimator needs a turn held at 0.5 rad/s or more for 25 samples and 0.3 s, and 5 samples
between 20% and 80% of the top rate in at least one turn from rest. It assumes constant yaw
acceleration. A turn is invalid if the robot also translated noticeably.

### 3.4 Intake acquire trials

Gives: `intake.acquire_time`, `intake.success`.

Pick one clear, repeatable definition of the start of an attempt and keep it for every session.
For example: robot stationary, intake running, a student places a piece at a taped mark in front
of the intake, and the attempt starts when the intake first touches the piece (front sensor or
video). The attempt succeeds when the piece is secured (indexer sensor) and fails if the piece is
rejected or not secured.

Log three events (section 4.5): `intake_attempt`, `intake_acquired`, `intake_miss`. An attempt
followed by another `intake_attempt` with no outcome in between also counts as a failure. An
attempt still open at the end of the log is not counted.

What the engine does with it: it uses `intake.acquire_time` as the time the intake is busy per
piece. Throughput matches, but in the engine a piece counts as held earlier than on a robot, by
up to the acquire time. On a robot with `profile.pickup_batch` above 1 the engine's busy time is
per batch, not per piece, and the apply report notes it.

### 3.5 Shot interval

Gives: `shooter.rate`, and the `ShotInterval` metric.

Load the robot fully, hold fire, and log one `shot` event per piece leaving (a beam break at the
exit is ideal). Repeat many times. The estimator takes the spacing between consecutive distinct
shot times that are at most 1 s apart (a continuous burst) with no `jam` in between, and divides
pieces per release time by the mean spacing. A multi-lane shooter that logs pieces of one volley
at the same timestamp gets the right rate (pieces per release time > 1), but see section 8.2
before using its `ShotInterval` metric.

A burst is invalid if the driver paused the fire command, or the robot was moving or aiming. Gaps
over 1 s are ignored automatically.

### 3.6 Jam counting

Gives: `shooter.jam_chance`.

During the shot sessions, log a `jam` event each time the feed jams (a shot attempt that
released nothing and blocked the shooter). The estimator computes jams ÷ (shots + jams) and
needs at least 20 attempts; it refuses a value above 0.5 (the engine's limit).

The time a jam blocks the shooter is not fitted. Measure it by hand (stopwatch or video, from
the jam until the next shot is possible) and enter it as `shooter.jam_time` (section 6). Without
a jam time, apply skips the jam chance. The engine adds `recovery.time` after every failed
attempt, jams included, so it blocks the shooter for jam time plus recovery time. If your profile
also lists `recovery.time`, enter `shooter.jam_time` as the time you measured minus the recovery
time; the apply report notes the total block on both quantities.

### 3.7 Placement and climb timing and success

Gives: `placement.time`, `placement.success`, `climb.time`, `climb.success`.

Log `place_start` when the placement is commanded, then `place_done` (seated) or `place_failed`.
Same for climbs with `climb_start`, `climb_done`, `climb_failed`. The time is measured from start
to done or failed (the arm moves either way). A start followed by another start is an abandoned
attempt: a failure with no duration. Time needs 3 finished attempts; success needs 5.

The engine has one arm time, shared by placements and climbs. If a profile has both, the climb
time is applied only when it equals the placement's nominal time (within half a tick); otherwise
it is skipped with a reason.

### 3.8 Spin-up

`shooter.spinup` is not fitted. Measure the time from the first fire command (from idle) to the
first piece leaving, by log or video, over several tries, and enter it by hand.

## 4. Getting data out of AdvantageKit

`frc-sim` does not read WPILOG files. Export to CSV first, then either rename the columns
yourself or give `frc-sim` a column map.

### 4.1 Export from AdvantageScope

AdvantageScope can export the fields of an open log to a CSV file (in the versions we know of,
through an "Export Data" item in its File menu; check your version's documentation). Export only
the fields you need for one test session. This guide was not tested against a real AdvantageScope
export: check the header row, units and timestamp column of your own file before mapping it.

If the export offers a choice between writing a row only when some field changes and writing
rows at a fixed period, prefer the fixed period at your loop rate (for example 0.02 s). Section
4.4 explains why.

### 4.2 The neutral drive CSV

Header row, one sample per row, units in the names. `timestamp_s` is required; the others are
optional but each estimator needs its own columns.

| Column | Unit | Meaning | Needed for |
|---|---|---|---|
| `timestamp_s` | s | Sample time, strictly increasing | everything |
| `x_m`, `y_m` | m | Field position (odometry) | Traversal and StoppingDistance metrics; speed if no velocity columns |
| `heading_rad` | rad | Heading, counter-clockwise | yaw rate if no `omega_radps` |
| `vx_mps`, `vy_mps` | m/s | Measured velocity | speed (preferred over differentiated positions) |
| `omega_radps` | rad/s | Measured yaw rate | yaw quantities |
| `cmd_vx_mps`, `cmd_vy_mps` | m/s | Commanded velocity, logged when issued | `response_delay`, the drive metrics |
| `cmd_omega_radps` | rad/s | Commanded yaw rate | `yaw_response_delay` |

The estimators use speed and command magnitudes (√(vx² + vy²)), so robot-relative and
field-relative velocities give the same result, as long as measured and commanded values are
each self-consistent.

Other rules: UTF-8 (a byte-order mark is fine), quoted cells allowed, no empty or repeated column
names, the same number of cells in every row, at most 64 MiB, 1,000,000 rows and 1024 columns,
at least 10 usable rows in a drive log. Lines starting with `#` are comments; any of them can
carry the `SYNTHETIC` mark, and the first 64 are kept (each cut to 256 bytes).

### 4.3 Column maps

A column map renames, scales and offsets the columns of your export into the neutral names:
`neutral = raw × scale + offset` (`scale` defaults to 1, `offset` to 0). With a map, only the
drive columns listed in it are read, and `timestamp_s` must be mapped even if it already has that
name. An event map (`--event-map`) can name the event log's `timestamp_s`, `event` and `value`
columns (`timestamp_s` must be mapped; `event` and `value` fall back to those names); the event
names themselves cannot be renamed.

The shipped example `tests/fixtures/calibration/column-map.json` maps the layout of the synthetic
file `export-style-drive.csv` (feet per second, degrees):

```json
{
  "columns": {
    "timestamp_s": { "from": "Timestamp" },
    "vx_mps": { "from": "/RealOutputs/Drive/MeasuredSpeeds/vx_ftps", "scale": 0.3048 },
    "heading_rad": { "from": "/RealOutputs/Odometry/Robot/rotation_deg", "scale": 0.017453292519943295 }
  },
  "format": "fieldlab-column-map",
  "version": 1
}
```

(Three of its ten entries shown.) **These column names are UNVERIFIED examples.** They imitate
AdvantageKit log keys but were never checked against a real AdvantageScope export. Your names
depend on your logging code and your AdvantageKit and AdvantageScope versions. Copy the map,
replace every `from` with a header from your own file, and set `scale` from your units: 0.3048
for ft/s to m/s, 0.0254 for inches to metres, π/180 = 0.017453292519943295 for degrees to
radians, 0.001 if a time column is in milliseconds. Use `offset` only for a shifted zero, never
for units.

### 4.4 Sparse exports: empty cells drop rows

If a row has an empty or non-numeric cell in any column `frc-sim` uses, the whole row is
**dropped, not forward-filled** (never interpolated). The fit output reports how many
(`dropped_rows`). An export that writes a row whenever any one field changes leaves the other
cells empty, so most rows can vanish.

We tested this on a copy of the synthetic export with one velocity column blanked on every other
row: 512 of 1025 rows were dropped, the fit still ran on the remaining half, and the estimates
moved (`response_delay` 0.048 s instead of 0.058 s from the full file). So: export at one fixed
period, or resample and align the columns yourself before fitting, and check `dropped_rows`.

### 4.5 The event CSV

Mechanism timing comes from a separate event log: `timestamp_s,event,value`, one event per row,
timestamps never decreasing (events may share a time).

| Event | Meaning |
|---|---|
| `intake_attempt`, `intake_acquired`, `intake_miss` | Intake attempt started, piece secured, attempt failed |
| `shot`, `jam` | One piece left the shooter; the feed jammed on an attempt |
| `score` | Counted and reported, not fitted |
| `place_start`, `place_done`, `place_failed` | Placement commanded, seated, failed |
| `climb_start`, `climb_done`, `climb_failed` | Climb commanded, latched, failed |

Other event names are counted and ignored (listed in the fit notes). The `value` column is
optional; it is read but no estimator uses it in this version. A row with no timestamp or no
event name is dropped and counted.

**From logged booleans.** If your code logs booleans such as "intake running", "has piece" or
"exit beam broken", each rising edge (false to true) is an event. This short script (Python 3,
standard library only) does that for an exported CSV. Save it as `work/bool_events.py`:

```python
# bool_events.py: turn logged boolean columns into a Fieldlab event CSV, one event per rising
# edge (false to true). Python 3 standard library only.
# Usage: python3 bool_events.py EXPORT.csv TIME_COLUMN COLUMN=event [COLUMN=event ...] > events.csv
# Cells reading true or 1 count as true; empty cells keep the previous value.
import csv, sys

path, time_column, pairs = sys.argv[1], sys.argv[2], [a.split("=", 1) for a in sys.argv[3:]]
lines = [l for l in open(path, encoding="utf-8-sig") if l.strip() and not l.startswith("#")]
last = {column: False for column, _ in pairs}
events = []
for row in csv.DictReader(lines):
    for column, event in pairs:
        cell = row[column].strip().lower()
        if cell == "":
            continue
        now = cell in ("true", "1")
        if now and not last[column]:
            events.append((float(row[time_column]), event))
        last[column] = now
print("timestamp_s,event,value")
for t, event in sorted(events, key=lambda e: e[0]):
    print(f"{t:.3f},{event},")
```

We ran it on a small made-up SYNTHETIC export, not shipped with the repository (12 intake cycles
with 2 misses, then 8 shots 0.24 s apart; column names are examples):

```
python3 work/bool_events.py work/bool-export.csv Timestamp /RealOutputs/Intake/Running=intake_attempt /RealOutputs/Intake/HasPiece=intake_acquired /RealOutputs/Shooter/Beam=shot > work/bool-events.csv
frc-sim calibration fit --events work/bool-events.csv --id bool-test --synthetic
```

The fit found `intake.acquire_time` 0.254 s from 10 successes, `intake.success` 0.8333 from 12
attempts (the 2 misses were inferred because a new attempt started without an acquisition) and
`shooter.rate` 4.1667 pieces/s (1 ÷ 0.24 s). With this approach a missed attempt is only counted
when the next attempt starts, and one press of the intake must mean one attempt. An empty cell
keeps the previous value, so in a sparse export an edge is seen only at the next row that has a
value for that column: export at a fixed period when you need the timing.

**From video notes.** Write the events by hand in a spreadsheet: frame number ÷ frame rate gives
the time, one row per event, saved as CSV with the header `timestamp_s,event,value`. Keep the
video file and use its hash as the source (section 9).

## 5. Fitting

```
frc-sim calibration fit --drive DRIVE.csv [--map MAP.json] [--events EVENTS.csv] [--event-map MAP.json] --id my-robot-2027 [--name "..."] [--mass KG] [--out work/fit.json]
```

`--drive` or `--events` (or both) is required. `--mass` is entered as `Estimated` with a note
(change it to Measured with a source if you weighed the robot, section 6). `--synthetic` marks
the logs as generated test data; never use it on real data.

The output JSON has:

| Key | Contents |
|---|---|
| `profile` | The fitted profile (also written to `--out`) |
| `report` | Its validation: hash, counts by provenance, synthetic flag, summary |
| `drive`, `events` | Every estimate with `value`, `unit`, `sd`, `samples` and `method` (the assumptions), the acceleration curve with its bins, and every `refused` quantity with its reason |
| `refused_in_profile` | Fitted values left out of the profile because they fall outside the engine's range |
| `dropped_rows` | Rows dropped for empty or non-numeric cells, per file |

Each fitted quantity in the profile is `Fitted`, names its source (`drive-log` or `event-log`,
with the file's SHA-256 and row count), and carries `samples`, an `Sd` uncertainty and the
method in `notes`. `sd` is the spread between observations; for success rates it is the standard
error √(p(1−p)/n). `standstill_accel` is reported in the output but is not a profile quantity
(it is the curve's first point).

| Quantity | What it means | Refused when |
|---|---|---|
| `max_speed` | Speed settled at under full command | no velocity or position columns; 99th percentile below 0.3 m/s; fewer than 25 samples or 0.3 s at top speed |
| `accel_curve` | Net acceleration against speed, at the robot's mass | no standing start; fewer than 15 derivative windows; fewer than 8 windows below half of top speed or 2 usable bins; standstill value not positive |
| `brake_decel` | Constant deceleration after the stop command | no stop from top speed with 6 samples between 80% and 20% of top speed |
| `response_delay` | Command step to start of motion | no command columns; curve refused; no command step; motion more than 10 ms before the logged command (command logged late or on another clock) |
| `max_yaw_rate`, `yaw_accel`, `yaw_response_delay` | Same three for turning | no `omega_radps` or `heading_rad`; no turn held at 0.5 rad/s or more for 25 samples and 0.3 s; no rise with 5 samples between 20% and 80%; no `cmd_omega_radps` |
| `intake.acquire_time` | Mean attempt to acquired, over successes | fewer than 3 successes |
| `intake.success` | Successes ÷ attempts | fewer than 5 attempts |
| `shooter.rate` | Pieces per second within a burst | fewer than 5 spacings |
| `shooter.jam_chance` | Jams ÷ (shots + jams) | fewer than 20 attempts (reported only if a jam was logged), or above 0.5 |
| `placement.time`, `climb.time` | Mean start to done or failed | fewer than 3 finished attempts |
| `placement.success`, `climb.success` | Done ÷ all attempts (failed and abandoned count) | fewer than 5 attempts |

The fitter refuses instead of guessing: it never invents a number for thin or wrong-shaped data.
A refusal is not an error; the command still exits 0 and the profile simply lacks that quantity.
Read every refusal reason before you trust the rest. For example, a log that never left rest
gives "the robot never moved faster than 0.3 m/s (99th percentile 0.095 m/s)" for each drive
quantity, and a map without command columns gives "the log has no command columns (cmd_vx_mps,
cmd_vy_mps)" for `response_delay`.

Not fitted at all (enter by hand, section 6): `mass`, `com_x/y/z`, `max_force`, `free_speed`
(the curve replaces them), `traction`, `intake.retry_delay`, `transfer.delay`,
`transfer.delay_sd`, `storage.capacity`, `shooter.exit_speed`, `shooter.elevation`,
`shooter.speed_sd`, `shooter.yaw_sd`, `shooter.elevation_spread`, `shooter.jam_time`,
`shooter.spinup`, `placement.time_sd` (the fit puts the spread in `placement.time`'s
uncertainty instead), `recovery.time`.

## 6. Building the profile by hand

Start from the fitted profile and edit it, or from the empty template:

```
frc-sim calibration template --out work/my-robot.json
```

The template lists every quantity with `"value": null`, its SI unit and the engine field it
writes. It does not validate until you fill in what you have and **delete every quantity you
leave empty**.

A quantity looks like this (from the synthetic `example-profile.json`):

```json
"mass": {
  "provenance": "Measured",
  "source": "scale-1",
  "uncertainty": { "Sd": { "sd": 0.5 } },
  "unit": "lb",
  "value": 121.25
}
```

with a matching entry in `sources`:

```json
{ "id": "scale-1", "kind": "Measurement", "description": "...", "conditions": "...", "date": "...", "samples": 3 }
```

Source `kind` is one of `Telemetry`, `EventLog`, `Measurement`, `Video`, `Document`, `Other`.
Give `Telemetry`, `EventLog` and `Video` sources a `file_sha256` (64 lowercase hex digits): without
it, `model validate` can never treat a later dataset as independent of this profile (section 8).

Rules of thumb:

- Weighed on a scale: `Measured`, with the scale reading as a source. Weigh it as it drives
  (bumpers, battery), and weigh it in the configuration of the drive tests, because the
  acceleration curve is taken as measured at the profile's mass.
- From CAD, a spec sheet or another robot: `Estimated`, with a `notes` line saying from what.
- Unknown: leave it out. The robot keeps its builder value, which is honest about being a
  builder value. Do not enter a guess as `Default`: apply writes it to the robot like any other
  value, and it counts against the status (a robot can never be `Calibrated` with a Default
  quantity applied). Label a considered guess `Estimated` instead.

**Units.** Each quantity accepts its SI spelling and a few alternates, converted on load and
reported by `calibration validate`. Anything else is refused with `E_CAL_UNIT`.

| Kind of quantity | Accepted units |
|---|---|
| mass | `kg`, `lb` |
| length (`com_*`) | `m`, `in`, `ft` |
| speed | `m/s`, `ft/s` |
| acceleration | `m/s^2`, `m/s²`, `ft/s^2`, `ft/s²` |
| angle | `rad`, `deg` |
| yaw rate | `rad/s`, `deg/s` |
| yaw acceleration | `rad/s^2`, `rad/s²` |
| time | `s`, `ms` |
| force | `N` |
| probability, fraction (`*.success`, `jam_chance`, `speed_sd`) | `1`, `%` |
| `traction` | `1` |
| `storage.capacity` | `pieces` (whole number) |
| `shooter.rate` | `pieces/s` |

The curve has its own pair of units, for example `["m/s", "m/s^2"]`. Durations are rounded to
whole engine ticks of 0.01 s on apply, and every range is checked after conversion and rounding
(`E_CAL_RANGE` names the engine range).

**Uncertainty: `Range` versus `Sd`.** Uncertainty is the spread between individual attempts, in
the quantity's own unit: `{"Sd":{"sd":s}}` or `{"Range":{"low":a,"high":b}}` (the range must
contain the value). How apply uses it:

- For `shooter.jam_time`, `transfer.delay` and `placement.time` (and `climb.time`, which shares
  the arm time) the engine field is a per-attempt distribution, so the spread becomes the draw:
  `Range` gives a uniform draw between low and high; `Sd` gives a normal draw clamped at two
  standard deviations. `transfer.delay_sd` and `placement.time_sd`, when given, are used as the
  `Sd` spread in place of the time's own uncertainty.
- A `Range` makes the engine's mean the midpoint of the range. If that differs from your value by
  more than half a tick, the apply report says so (for example "its mean time is the range
  midpoint 0.55 s, not the stated value 0.5 s").
- An `Sd` large next to the time is clamped unevenly: a time cannot go below 0 (1 tick for a jam),
  so the lower bound is raised and every draw below it counts as the bound. The engine's mean is
  then above your value. The report's `effective_si` is the engine's mean and the note says so
  (for example `transfer.delay` 0.1 s with sd 0.1 s is drawn between 0 and 30 ticks around 10, an
  engine mean of 0.1076 s). Decimal durations are rounded to the nearest tick, a half tick
  upward: 145 ms is 15 ticks.
- Everywhere else the uncertainty is recorded and reported ("recorded only: this engine field
  holds a single value"); the engine uses the value alone.

Check a profile before applying it:

```
frc-sim calibration validate --profile work/my-robot.json
```

It lists every problem at once, the first leading. A real run on a deliberately broken copy:

```
Error: E_CAL_SOURCE mass: Measured values must name a source (and 2 more: E_CAL_UNIT max_speed: unit 'mph' is not accepted for this quantity; use m/s, ft/s; E_CAL_UNCERTAINTY shooter.jam_time: range [0.6, 0.8] must be finite and contain the value 0.5)
```

## 7. Applying

### 7.1 From the command line

```
frc-sim calibration apply --definition SEASON.json --slot 0 --profile work/fit.json --out work/season-calibrated.json
```

(or `--package PACKAGE` instead of `--definition`). It applies the profile to the robot in that
slot, validates the season, prints the report, and with `--out` writes the whole season
definition to a new file. Profiles are season-independent: the same profile can be applied to
the robot in any season.

The report (`report` in the output) lists:

| Field | Meaning |
|---|---|
| `applied[]` | Each written quantity: `entered` value and `unit`, `si` and `si_unit`, the engine `field`, `effective` (what the engine holds: a number, ticks, or a distribution in ticks), `effective_si` (back in SI after rounding), `quantized` (rounding changed it), `provenance`, `source`, how the `uncertainty` was used, and a `note` |
| `skipped[]` | Each listed quantity that was not written, with the reason |
| `derived[]` | Fields written because the engine needs them, not because the profile lists them |
| `notes[]` | For example that the robot moved to the force-limited drivetrain |
| `calibration` | The reference written to the robot: profile id and hash, status, counts, synthetic flag, fingerprint |
| `summary` | One sentence; never a claim of accuracy |

Things to read carefully:

- **Rounding.** A fitted `response_delay` of 0.0584588 s becomes 6 ticks, `effective_si` 0.06.
  A shooter rate becomes `fire_ticks` = round(100 × lanes ÷ rate): 4.93692 pieces/s on one lane
  becomes 20 ticks, 5.0 pieces/s.
- **Skips.** A quantity is skipped, with a reason, when the robot cannot use it (no arm, no
  climber, no shooter, no equipment block), when a robot-dependent limit fails (capacity below the
  preload, a route waypoint faster than `max_speed`, centre of mass outside the frame), or when a
  needed partner is missing (a jam chance without a jam time).
- **Force model.** A profile with `max_force` or `accel_curve` moves a robot that had the simple
  model to the force-limited drivetrain; the notes say that `profile.accel` is no longer read.
  With a curve and no `max_force`, apply derives `max_force` as standstill acceleration × mass
  and `reference_mass` from the profile's mass (both under `derived`).
- **Idempotent.** Applying the same profile to its own output changes nothing.
- **A second profile.** A profile writes only the quantities it lists; the robot's other values
  stay as an earlier profile left them. Applying profile B to a robot already calibrated with
  profile A therefore keeps A in the record: the new reference is named B, but its counts add
  A's and it keeps A's synthetic mark, so the status covers every provenance either profile had.
  A Measured mass on top of a synthetic fit stays "Partial · … · synthetic data", not
  "Calibrated". The `notes` and `summary` say so, and the report lists A under `earlier`. To
  calibrate from B alone, apply it to a robot with builder values (for example the robot from
  the original season file). Such a robot is also not a holdout check of B (section 8.3).

`frc-sim calibration export --definition SEASON.json --slot 0 [--origin PROFILE.json]` reads a
robot back as a profile. Every value is `Default` unless `--origin` is the profile the robot was
calibrated with and the robot has not been edited since; then the quantities that profile wrote
keep their provenance. `Default` means builder values only for a robot with no calibration. If
the robot carries a calibration that `--origin` does not account for, the notes say the values
may come from it, and a source `robot-calibration` describes it and carries its synthetic mark,
so an export of a synthetic-calibrated robot stays synthetic wherever it is applied.

### 7.2 In the desktop app

In the robot builder, open the **Calibration** section under the bumper band (it appears in the
desktop app, not in a plain browser):

1. **Import profile…** reads and checks a profile file. You see its id, name, sources (with a
   SYNTHETIC tag where a source is synthetic), counts by provenance and any warnings, for
   example a telemetry source without a file hash (then the holdout rule cannot prove
   independence).
2. **Preview** shows the same report as `calibration apply`: each quantity with the value you
   entered, its SI value, the engine field, the effective value after tick rounding, provenance,
   source and how its uncertainty was used, then every skipped quantity with its reason. A
   preview changes nothing.
3. **Apply profile** asks for confirmation, then writes the robot and restarts the match. It is
   disabled while the builder has unapplied edits, so apply or discard those first.
4. **Export … as a profile** and **Save empty template…** do the same as the CLI commands.
5. **Model validation** runs `model validate` on a dataset file you choose, with the imported
   profile applied first or with the robot as it is, and shows the report described in section 8.

The status line in the bumper band then reads, for example, "Partial · 0 measured, 10 fitted, 1
estimated, 0 default · synthetic". A fitted acceleration curve is shown as a read-only "Fitted
acceleration, from a calibration profile" table. This panel has been checked with the type
checker, the production build and render tests built on real CLI output, but has not yet been
tried by a person in the running app.

### 7.3 "Modified since calibration"

Apply stores a fingerprint of every robot field a profile can write (plus the shooter lane
count). If any of them is edited afterwards, the label gains "· modified since calibration". We
checked this: after changing the calibrated robot's mass, `model validate` without `--profile`
reported `"calibration": "Partial · profile synthetic-fitted · synthetic data · modified since
calibration"`.

The label appears in the `label` field of `calibration apply`, the `calibration` field of a
`model validate` report, the desktop `calibration_export` result and, in the desktop app, the
builder's status line ("· MODIFIED SINCE CALIBRATION"). Experiment and sweep records written
since fix-experiments carry it per robot as `"modified": true` in their provenance, and the
experiment workspace adds "modified since calibration" to that robot's values; their
`calibration_label` text keeps its earlier wording, and older records do not say. If the edit
was intended, the robot no longer matches its profile: measure again rather than trusting the old
status. (Re-applying the profile would undo the edit for every field the profile lists.)

## 8. Validating

Validation asks: does the simulated robot reproduce outcomes measured on the real robot, in data
that was not used to fit it?

### 8.1 Two separate datasets

Plan two sessions from the start:

- a **calibration session**, whose logs you fit;
- a **holdout session** on a different day or at least a separate session, same robot
  configuration and battery state, written to **different files**. You never fit these files and
  never look at them while choosing profile values.

### 8.2 The dataset file

A validation dataset is a small JSON file you write (there is no command that builds one):

```json
{
  "format": "fieldlab-validation",
  "version": 1,
  "id": "yeti-holdout-2027-01-10",
  "role": "holdout",
  "description": "...",
  "sources": [
    { "id": "drive", "description": "holdout drive log ...", "file_sha256": "..." },
    { "id": "events", "description": "holdout event log ...", "file_sha256": "..." }
  ],
  "metrics": [
    { "id": "accel-to-2", "kind": { "AccelTime": { "speed": 2.0 } }, "measured": 0.4814, "sd": 0.0033, "samples": 3, "source": "drive", "unit": "s" }
  ]
}
```

`role` is `calibration` or `holdout`. Limits: 1 to 64 metrics, at most 64 sources, ids of 1 to 64
letters, digits, `-` or `_`. Units: `s` or `ms` for times, `m`, `in` or `ft` for the stopping
distance, `1` or `%` for success rates. The parameters inside `kind` are always SI: `speed` in m/s
(above 0, at most 12) and `distance` in m (above 0, at most 40). Times and distances must be above
0. Unknown keys are refused.

A file hash, from any computer with Python 3:

```
python3 -c "import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" tests/fixtures/calibration/holdout-drive.csv
```

printed `8908d1771a59f3eab8a73bc9d59da7ea542ad14d4d0be44a02578b2ccaade382`, the same hash the
fixture lists. `frc-sim calibration fit` writes the same kind of hash into a profile's sources.

**Measuring the metrics.** The measured value must use the same definition as the simulator:

| Kind | Measured value | How to get it |
|---|---|---|
| `AccelTime {speed}` | Seconds from the full-speed command step at rest until speed first reaches `speed` | `measure_drive.py` below |
| `Traversal {distance}` | Seconds from the command step until the robot is `distance` from its start | `measure_drive.py` |
| `StoppingDistance {speed}` | Metres from the stop command, at steady `speed`, until speed is below max(0.1 m/s, 5% of `speed`) | `measure_drive.py` (it also prints the speed at the stop command) |
| `ShotInterval` | Mean spacing of distinct shot times at most 1 s apart, no jam between (the engine scenario leaves out spacings with a `Feed jam` between the releases the same way) | 1 ÷ `shooter.rate` from a fit of the holdout event log. Single-lane shooters only (see below) |
| `IntakeAcquire` | Mean `intake_attempt` to `intake_acquired` over successes | `intake.acquire_time` from a fit of the holdout event log |
| `IntakeSuccess` | Successes ÷ attempts | `intake.success` from a fit of the holdout event log |
| `Spinup` | First fire command to first release, in attempts with no jam first | by hand (log or video) |
| `PlacementTime`, `ClimbTime`, `CycleTime`, `AutoCompletion`, `ScoringSuccess`, `RuleOutcome` | Your measurement | by hand; reported `NotSimulated` (8.4) |

Leave `ShotInterval` out for a multi-lane shooter in this version. The engine streams the lanes
across the fire interval, so its spacing is about 1 ÷ rate, while a log that writes the pieces of
one volley at one timestamp spaces whole volleys (lanes ÷ rate). The two cannot match
(docs/fidelity/calibration.md, limitation 8). The fitted rate itself is right either way.

Fitting the holdout event log only to read numbers off is fine (run `frc-sim calibration fit
--events HOLDOUT.csv --id holdout-readout` without `--out`). Never apply that output: a profile
fitted on holdout data destroys the holdout.

For the three drive metrics there is no `frc-sim` command in this version. This script computes
them with the simulator's definitions (Python 3, standard library only). Save it as
`work/measure_drive.py`, edit `SPEEDS` and `DISTANCES`, and pass the full command speed in m/s
(the command level of your full-stick runs) and, for an export, your column map:

```python
# measure_drive.py: AccelTime, Traversal and StoppingDistance metrics from one drive log, with
# the definitions frc-sim model validate uses. Python 3 standard library only.
# Usage: python3 measure_drive.py LOG.csv FULL_COMMAND_MPS [COLUMN_MAP.json]
# Needs timestamp_s, x_m, vx_mps and cmd_vx_mps; uses y_m, vy_mps and cmd_vy_mps when present.
import csv, json, math, statistics, sys

SPEEDS = [2.0, 3.0]  # m/s for AccelTime: below your top speed
DISTANCES = [3.0, 6.0]  # m for Traversal: shorter than your test lane

path, full = sys.argv[1], float(sys.argv[2])
names = ["timestamp_s", "x_m", "y_m", "vx_mps", "vy_mps", "cmd_vx_mps", "cmd_vy_mps"]
lines = [l for l in open(path, encoding="utf-8-sig") if l.strip() and not l.lstrip().startswith("#")]
reader = csv.DictReader(lines)
if len(sys.argv) > 3:
    spec = {n: m for n, m in json.load(open(sys.argv[3]))["columns"].items() if n in names}
else:
    spec = {n: {"from": n} for n in names if n in reader.fieldnames}
needed = [n for n in ("timestamp_s", "x_m", "vx_mps", "cmd_vx_mps") if n not in spec]
if needed:
    sys.exit(f"missing columns (add them, or map them in the column map): {needed}")
missing = [m["from"] for m in spec.values() if m["from"] not in reader.fieldnames]
if missing:
    sys.exit(f"columns not in this file: {missing}")
data = {n: [] for n in names}
for row in reader:
    try:
        m = {n: float(row[s["from"]]) * s.get("scale", 1) + s.get("offset", 0) for n, s in spec.items()}
    except (TypeError, ValueError):
        continue  # an empty or non-numeric cell: the row is skipped, never filled in
    if not all(map(math.isfinite, m.values())):
        continue
    for n in names:
        data[n].append(m.get(n, 0.0))
t, x, y = data["timestamp_s"], data["x_m"], data["y_m"]
if len(t) < 10:
    sys.exit(f"only {len(t)} usable rows")
v = [math.hypot(a, b) for a, b in zip(data["vx_mps"], data["vy_mps"])]
c = [math.hypot(a, b) for a, b in zip(data["cmd_vx_mps"], data["cmd_vy_mps"])]
top = sorted(v)[round(0.99 * (len(v) - 1))]
rest, half = max(0.1, 0.05 * top), full / 2
# A standing start: the command crosses half of full command while the robot is at rest.
starts = [i for i in range(1, len(c)) if c[i] >= half > c[i - 1] and v[i] < rest]
# Each run is searched only up to the next standing start, so a run that never reached a
# speed or distance gives no value instead of borrowing the next run's crossing.
bounds = starts[1:] + [len(t)]
# A stop: the command falls below half while the robot is at (95% of) top speed.
stops = [i for i in range(1, len(c)) if c[i] < half <= c[i - 1] and v[i - 1] >= 0.95 * top]


def reach(i, end, f, level):
    """Seconds from sample i until f(k) first reaches level before sample end; None if never."""
    for k in range(i + 1, end):
        if f(k) >= level > f(k - 1):
            return t[k - 1] + (level - f(k - 1)) / (f(k) - f(k - 1)) * (t[k] - t[k - 1]) - t[i]
    return None


def metric(name, kind, values, unit):
    values = [a for a in values if a is not None]
    if not values:
        print(f"{name}: no usable run in this log (check the protocol and the command level)",
              file=sys.stderr)
        return None
    sd = statistics.stdev(values) if len(values) > 1 else 0.0
    return {"id": name, "kind": kind, "measured": round(statistics.mean(values), 4),
            "sd": round(sd, 4), "samples": len(values), "source": "drive", "unit": unit}


out = []
for s in SPEEDS:
    times = [reach(i, e, lambda k: v[k], s) for i, e in zip(starts, bounds)]
    out.append(metric(f"accel-to-{s:g}", {"AccelTime": {"speed": s}}, times, "s"))
for d in DISTANCES:
    times = [reach(i, e, lambda k, i=i: math.hypot(x[k] - x[i], y[k] - y[i]), d)
             for i, e in zip(starts, bounds)]
    out.append(metric(f"cross-{d:g}m", {"Traversal": {"distance": d}}, times, "s"))
ends = [next((k for k in range(i, len(v)) if v[k] < rest), None) for i in stops]
dist = [math.hypot(x[k] - x[i], y[k] - y[i]) for i, k in zip(stops, ends) if k is not None]
speed = round(statistics.mean(v[i - 1] for i in stops), 4) if stops else 0.0
out.append(metric("stop-from-top", {"StoppingDistance": {"speed": speed}}, dist, "m"))
print(f"{len(starts)} standing starts, {len(stops)} stops from top speed", file=sys.stderr)
print(json.dumps([m for m in out if m is not None], indent=1))
```

It prints metric entries ready to paste into the dataset. On the synthetic logs it reproduces the
shipped datasets exactly (section 10.4), both from the neutral holdout log and from the
export-style calibration log through the example column map. It is a helper, not part of
`frc-sim`, and its "at rest" and "at top speed" tests are simpler than the fitter's. A run that
never reaches a speed or distance gives no value for it (the search stops at the next standing
start), and a metric with no usable run is left out with a message rather than guessed. Check
the printed counts of standing starts and stops against your notes: every run counted must be a
valid run of section 3.1.

Choose `AccelTime` speeds clearly below the robot's top speed and `Traversal` distances shorter
than the lane. Give `StoppingDistance` the speed the robot actually had at the stop command.

### 8.3 Running the comparison

```
frc-sim model validate --definition SEASON.json --slot 0 --profile work/fit.json --dataset work/holdout.json --out work/holdout-report.json
```

It applies the profile to the robot, then simulates each metric with the real engine in a
SYNTHETIC empty 50 m × 20 m arena built from the robot's season (its pieces and surface grip, no
obstacles or opponents), driving the robot through the normal input path at full stick. Drive
metrics run once (they have no random draws); mechanism metrics run 5 seeds (seeds 1 to 5).

The independence rule. `holdout` is true only when all of these hold:

1. the dataset's `role` is `holdout`;
2. a profile was given (`--profile`);
3. the dataset lists at least one source, and every dataset source has a `file_sha256`;
4. every `Telemetry`, `EventLog` and `Video` source of the profile has a `file_sha256`;
5. no dataset hash is a hash of a profile source, and the profile has no `robot-calibration`
   source (the source `calibration export` adds for a robot's earlier calibration, whose files
   are not known);
6. the profile applied at least one quantity to the robot;
7. the robot carries no calibration from another profile (and its reference to this profile does
   not also count an earlier one). The rule can check only the given profile's sources: values a
   robot kept from an earlier profile may have been fitted on the holdout files. Validate a robot
   with builder values, with `--profile` set to the profile you want to test.

Otherwise the result is a "Calibration-fit check, not a holdout validation" and `independence`
says why: for example, that a dataset source is also a source of the profile ("the holdout
overlaps the calibration data"), or "profile source drive-log (Telemetry) has no file hash, so
independence from the dataset cannot be checked" (both seen in our runs). The rule can
only compare hashes: it cannot know that two different files came from the same session, so
keeping sessions apart is your job.

### 8.4 Reading the report

Per metric: `measured` (SI), `simulated`, `error` (simulated minus measured), `relative` (error ÷
measured, for relative tolerances), `tolerance`, `verdict`, `trials` and a `detail` sentence.

| Verdict | Meaning |
|---|---|
| `WithinTarget` | Error within the target tolerance |
| `WithinLimit` | Outside the target but within the outer limit |
| `Outside` | Beyond the outer limit |
| `NotSimulated` | No simulated value; `detail` says why. Counted and listed, never passed |

`validated` is true only when `holdout` is true, at least one metric was simulated and no metric
is `Outside`. The `conclusion` then reads "Validated against holdout dataset … on the simulated
metrics". An independent comparison with failures reads "Holdout comparison with dataset …: NOT
validated (n metric(s) outside the outer limit)". `holdout` alone only means the data was
independent; never report it as a pass.

Prospective tolerances (fixed in the code, `src/calibration/check.rs`) and what this version
simulates:

| Metric kind | Target | Outer limit | Simulated in this version? |
|---|---|---|---|
| `AccelTime` (acceleration time) | 10% | 10% | Yes |
| `StoppingDistance` | 10% | 15% | Yes |
| `Traversal` (traversal time) | 10% | 10% | Yes |
| `ShotInterval` (mechanism actuation) | 10% | 15% | Yes |
| `Spinup` (mechanism actuation) | 10% | 15% | Yes |
| `IntakeAcquire` (mechanism actuation) | 10% | 15% | Yes |
| `IntakeSuccess` (success rate) | 10 percentage points | 10 percentage points | Yes |
| `PlacementTime`, `ClimbTime` (mechanism actuation) | 10% | 15% | No: always `NotSimulated` (needs a station scenario) |
| `CycleTime` | 15% | 20% | No: always `NotSimulated` |
| `AutoCompletion` (autonomous completion) | 10% | 15% | No: always `NotSimulated` |
| `ScoringSuccess` (success rate) | 10 percentage points | 10 percentage points | No: always `NotSimulated` |
| `RuleOutcome` (deterministic rules) | exact | exact | No: always `NotSimulated` |

For the four always-not-simulated season metrics the report suggests comparing with a full match
or experiment instead. A simulated kind can still come back `NotSimulated` for a specific reason,
for example: the `AccelTime` speed is not below the robot's commanded top speed; the
`StoppingDistance` speed is more than 2% above it; the robot would reach the end of the 50 m arena
first; the speed or distance is not reached within the scenario's time limit (30 s, or 20 s for a
stop); the robot has no shooter or intake, holds fewer than two pieces, or its intake is too
narrow for two pieces side by side.

Two cautions:

- `IntakeSuccess` in the engine rests on few attempts: 5 seeds with up to 4 pieces each (3 for the
  range robot in section 10, 16 attempts in total). At a rate of 0.85 the simulated rate's own
  standard error is then about √(0.85 × 0.15 ÷ 16) ≈ 0.09, nearly the whole 10-point tolerance.
  Add the noise of the fitted rate and of the measured holdout rate (50 attempts each: about 0.05
  each) and the difference has a standard deviation of about 0.11, so even with a true rate that
  did not change between sessions the verdict is `Outside` roughly 4 times in 10 (normal
  approximation, our arithmetic, not a measurement). More attempts on the robot shrink only the
  measured parts. The metric's `detail` gives the attempt count and that standard error (at the
  robot's own `intake_success` when it has one, so a run with no miss still shows its spread).
  In this version, treat an `IntakeSuccess` verdict as weak evidence either way,
  say so when you report it, and also compare the calibration and holdout rates directly with
  their standard errors (their difference divided by √(se₁² + se₂²); beyond about 2 is worth
  investigating).
- `Spinup` on a robot with no spin-up time simulates as 0 s, which is `Outside` against any
  measured spin-up. Enter `shooter.spinup` before comparing it.

### 8.5 When a metric is outside tolerance

1. **Check the data first.** Wrong units or scale in the column map, a dropped-rows count you did
   not expect, a run that broke the protocol, a command logged late, a different battery state or
   carpet, a mismatch between the dataset's definition and how you measured.
2. **Check the profile.** Read `skipped` and `derived` in the apply report: a skipped value means
   the robot is still using a builder value.
3. **Re-fit only from calibration data.** If the calibration session was too short or noisy,
   collect more calibration data and fit again.
4. **Record a limitation** if the model cannot represent the behavior (for example a strong
   voltage dependence, or a mechanism the engine does not model).
5. **Never tune to the holdout.** Do not change profile values until the holdout passes. Once you
   have looked at a holdout result and changed the profile because of it, that dataset is no longer
   a holdout: collect a new one.

## 9. Keeping it honest

- **Re-calibrate after mechanical changes**: gearing, wheels or tread, mass, intake rollers,
  shooter wheels, software speed caps, controller gains. A profile describes the robot it was
  measured on.
- **Record conditions** in every source (`conditions`, `date`, `description`): carpet, battery
  label and voltage, configuration, software version, who drove.
- **Keep the raw logs** (the WPILOG files, the CSV exports and any video) unchanged, and record
  their SHA-256 hashes. The hash in a profile source is of the exact file `frc-sim` read; if you
  convert or resample, keep both files and say which is which in the description.
- **Version profiles.** Use a new `id` for each new profile (for example
  `yeti-2027-drive-v2`), never edit a profile in place after it was used. `calibration validate`
  prints a canonical hash of the profile; robots and validation reports store it.
- **Profiles are season-independent.** A profile describes the robot, not the game, so it can be
  applied to the robot in any season. Re-check that its quantities still apply (the same intake,
  the same shooter) before reusing one in a new season.
- **Simulated rates are not real probabilities.** A success rate in a profile is a measured
  frequency with sampling error; a rate coming out of simulations is a property of the model run
  with that input. Do not present either as the chance your robot succeeds in a match.
- **Drivers are not calibrated by this pipeline.** The driver presets in
  `data/driver-presets.json` are labeled uncalibrated and illustrative.
- **Synthetic stays synthetic.** Never ship a synthetic profile or dataset as a team's data.

## 10. Worked example (SYNTHETIC)

**Everything in this section uses only the shipped synthetic fixtures in
`tests/fixtures/calibration/`. They were generated by code (`frc_sim::telemetry::synthetic`)
whose ground truth uses the engine's own force model. This example proves only that the pipeline
(fit, apply, simulate, compare) works end to end. It says nothing about the accuracy of the
simulator on a real robot.** The robot is `B1`, slot 0 of `seasons/range.json` (a synthetic
practice season).

All commands below were run exactly as shown from the repository root, with `target/release` on
`PATH` and an empty `work/` folder (`mkdir work`). Outputs are excerpts: selected keys and values
copied verbatim from the printed JSON (other keys left out, nesting and indentation not kept).

### 10.1 Fit the calibration logs

```
frc-sim calibration fit --drive tests/fixtures/calibration/calibration-drive.csv --events tests/fixtures/calibration/calibration-events.csv --id synthetic-fitted --mass 55 --out work/fit.json
```

```json
  "dropped_rows": {
    "drive": 0,
    "events": 0
  },
  "out": "work/fit.json",
  "refused_in_profile": [],
  "report": {
    "conversions": [],
    "defaults": 0,
    "estimated": 1,
    "fitted": 15,
    "hash": "5c6d929bfea5f4d1911998e65f811a37263c073337685e789e5576578f82d96f",
    "id": "synthetic-fitted",
    "measured": 0,
    "name": "synthetic-fitted (fitted)",
    "quantities": 16,
    "summary": "SYNTHETIC test profile synthetic-fitted with 16 quantities: 0 measured, 15 fitted, 1 estimated, 0 default. Its data is generated, not measured on a robot.",
    "synthetic": true
  }
```

The logs were marked synthetic by their `# SYNTHETIC ...` comment lines; `--synthetic` was not
needed. The estimates (sd rounded here), next to the truth the generator used:

| Quantity | Fitted (sd, samples) | Generator truth |
|---|---|---|
| `max_speed` | 4.00108 m/s (0.021, 261) | 4 |
| `standstill_accel` (reported only) | 5.9448 m/s² (0.071, 48) | 6 |
| `brake_decel` | 6.97704 m/s² (0.023, 52) | 7 |
| `response_delay` | 0.0584588 s (0.0011, 3) | 0.06 |
| `max_yaw_rate` | 6.00127 rad/s (0.030, 162) | 6 |
| `yaw_accel` | 14.9687 rad/s² (0.16, 24) | 15 |
| `yaw_response_delay` | 0.0395593 s (0.0005, 2) | 0.04 |
| `intake.acquire_time` | 0.252545 s (0.030, 55) | 0.25 |
| `intake.success` | 0.916667 (0.036, 60) | 0.85 |
| `shooter.rate` | 4.93692 pieces/s (0.25, 36) | 5 |
| `shooter.jam_chance` | 0.0416667 (0.029, 48) | 0.04 |
| `placement.time` / `.success` | 0.822533 s (0.082, 30) / 0.966667 (30) | 0.8 / 0.9 |
| `climb.time` / `.success` | 3.00193 s (0.31, 15) / 0.666667 (15) | 3.0 / 0.8 |

The success rates differ from the truth by about 1.1 to 2.0 standard errors: sampling noise from
15 to 60 attempts, not a fitting error. This is what real data will look like too.

The same drive data in an example export layout, through the example column map, gives the same
drive estimates (`max_speed` 4.001076716384695 instead of 4.001076857309792, from rounding in the
export):

```
frc-sim calibration fit --drive tests/fixtures/calibration/export-style-drive.csv --map tests/fixtures/calibration/column-map.json --id synthetic-export --out work/fit-export.json
```

### 10.2 Check and apply

```
frc-sim calibration validate --profile work/fit.json
frc-sim calibration apply --definition seasons/range.json --slot 0 --profile work/fit.json --out work/range-calibrated.json
```

```json
  "label": "Partial · profile synthetic-fitted · synthetic data",
  "summary": "11 of 16 quantities applied to B1 (Partial: 0 measured, 10 fitted, 1 estimated, 0 default); SYNTHETIC test data, not a real robot. A calibration status describes where the numbers came from, not how accurate the simulation is."
```

`Partial`, because `mass` was entered as Estimated. Two applied entries, showing tick rounding:

```json
{
  "effective": 6.0,
  "effective_si": 0.06,
  "entered": 0.0584588,
  "field": "drivetrain.response_ticks",
  "provenance": "Fitted",
  "quantity": "response_delay",
  "quantized": true,
  "si": 0.0584588,
  "si_unit": "s",
  "source": "drive-log",
  "uncertainty": "recorded only: this engine field holds a single value",
  "unit": "s"
}
{
  "effective": 20,
  "effective_si": 5.0,
  "entered": 4.93692,
  "field": "profile.fire_ticks",
  "note": "1 lane(s) per volley every 20 ticks (100 × lanes ÷ rate, rounded)",
  "provenance": "Fitted",
  "quantity": "shooter.rate",
  "quantized": true,
  "si": 4.93692,
  "si_unit": "pieces/s",
  "source": "event-log",
  "uncertainty": "recorded only: this engine field holds a single value",
  "unit": "pieces/s"
}
```

Five quantities were skipped, each with its reason: `shooter.jam_chance` ("a jam chance above 0
needs a jam time: add shooter.jam_time to the profile"), and the placement and climb quantities
("B1 has no placement arm (equipment switched off or no arm), so the engine would never use this
value", and the same for the climber). Under `derived`: `drivetrain.max_force` 327 N (standstill
acceleration × mass) and `drivetrain.reference_mass` 55 kg. A note says B1 now uses the
force-limited drivetrain and that `profile.accel` is no longer read.

We then added hand-entered values to a copy of the fitted profile (`work/combined.json`, all
synthetic): a scale reading of 121.3 lb as Measured with a `Measurement` source, a jam time of
0.5 s as Estimated with a `Range` of 0.3 to 0.8 s, and a transfer delay of 120 ms as Estimated.
Applying it gave "14 of 18 quantities applied to B1 (Partial: 1 measured, 11 fitted,
2 estimated, 0 default)". The jam chance was now applied, the mass became 55.020756 kg, the
transfer delay `{"Fixed": {"value": 12.0}}` ticks per piece (B1 has no equipment block), and the
jam time `{"Uniform": {"max": 80.0, "min": 30.0}}` ticks, with the note "the engine draws
uniformly over the range, so its mean time is the range midpoint 0.55 s, not the stated value
0.5 s".

### 10.3 Validate against the shipped holdout dataset

```
frc-sim model validate --definition seasons/range.json --slot 0 --profile work/fit.json --dataset tests/fixtures/calibration/validation-holdout.json
```

```json
  "conclusion": "SYNTHETIC data. Validated against holdout dataset synthetic-holdout on the simulated metrics: 7 of 7 simulated metric(s) within the target tolerance, 0 more within the outer limit, 0 outside; 0 not simulated. Tolerances are prospective targets; meeting them on these metrics does not make other behavior accurate.",
  "holdout": true,
  "independence": "holdout dataset: none of its 2 source file hash(es) is among the 2 hashed source(s) of profile synthetic-fitted",
  "validated": true
```

| Metric | Measured | Simulated | Relative error | Verdict |
|---|---|---|---|---|
| `accel-to-2` (AccelTime 2 m/s) | 0.4814 s | 0.4858 s | +0.92% | WithinTarget |
| `accel-to-3` (AccelTime 3 m/s) | 0.8281 s | 0.8198 s | −1.00% | WithinTarget |
| `cross-3m` (Traversal 3 m) | 1.3071 s | 1.2997 s | −0.56% | WithinTarget |
| `cross-6m` (Traversal 6 m) | 2.058 s | 2.0502 s | −0.38% | WithinTarget |
| `stop-from-top` (StoppingDistance 4.0054 m/s) | 1.3794 m | 1.3662 m | −0.96% | WithinTarget |
| `shot-spacing` (ShotInterval) | 0.2018 s | 0.2 s | −0.89% | WithinTarget |
| `intake-acquire` (IntakeAcquire) | 0.252 s | 0.25 s | −0.79% | WithinTarget |

For comparison, real runs of the same command with other inputs:

- **The calibration dataset** (`validation-calibration.json`, role `calibration`): also 7 of 7
  within target, but `holdout: false`, "Calibration-fit check against dataset
  synthetic-calibration, not a holdout validation", because the data is the data the profile was
  fitted on.
- **No `--profile`** (the builder robot): `holdout: false`, 1 of 6 simulated metrics within
  target, 5 outside (for example `accel-to-3` −33.1%, `intake-acquire` −40.5%,
  `shot-spacing` +23.9%) and `stop-from-top` not simulated: "the robot's commanded top speed
  3.5 m/s is below 4.0054 m/s".
- **A dataset that reuses a calibration file's hash**: `holdout: false`, "dataset source drive
  (sha256 c8ea674f650e5efcbe4ed085b9a252c43799e5d54ea6476c79a7dab538acab41) is also a source of
  profile synthetic-fitted: the holdout overlaps the calibration data".

### 10.4 Building a holdout dataset yourself, and a failure

To show the workflow of section 8.2 on the synthetic holdout logs:

```
python3 work/measure_drive.py tests/fixtures/calibration/holdout-drive.csv 4 > work/drive-metrics.json
frc-sim calibration fit --events tests/fixtures/calibration/holdout-events.csv --id holdout-readout
```

The script printed "3 standing starts, 3 stops from top speed" and five metric entries identical
(value, sd and samples) to the drive metrics of `validation-holdout.json`. Run on
`export-style-drive.csv` with `column-map.json`, it reproduced the drive metrics of
`validation-calibration.json` the same way. The read-out fit gave `intake.acquire_time`
0.2520416666666659 s (sd about 0.0335, 48 samples), `shooter.rate` 4.954472415640062 pieces/s
(1 ÷ rate = 0.2018 s) and `intake.success` 0.8 (60 attempts).

We put those into `work/my-holdout.json` (role `holdout`, the two holdout file hashes, marked
synthetic) with one more metric than the shipped dataset, `IntakeSuccess` measured 0.8, and ran:

```
frc-sim model validate --definition seasons/range.json --slot 0 --profile work/fit.json --dataset work/my-holdout.json --out work/my-holdout-report.json
```

```json
  "holdout": true,
  "validated": false,
  "conclusion": "SYNTHETIC data. Holdout comparison with dataset my-holdout: NOT validated (1 metric(s) outside the outer limit): 7 of 8 simulated metric(s) within the target tolerance, 0 more within the outer limit, 1 outside; 0 not simulated. Tolerances are prospective targets; meeting them on these metrics does not make other behavior accurate.",
```

The failing metric: `intake-success`, measured 0.8, simulated 0.9375 ("15 pickups and 1 'Intake
miss' events in 16 attempts over 5 runs: simulated rate 0.938, standard error of a rate over 16
attempts 0.069 at the robot's reliability.intake_success 0.916667"; re-run after the
final-review fixes, which changed only this wording), error +13.75 points against a 10-point
tolerance. Nothing is broken:
the generator's true rate is 0.85, the calibration session happened to show 0.917 (60 attempts),
the holdout session 0.80 (60 attempts), and the engine's estimate rests on 16 attempts. This is
the sample-size problem of sections 2 and 8.4 in action. The direct comparison of the two
sessions gives (0.917 − 0.80) ÷ √(0.036² + 0.052²) ≈ 1.9 standard errors: not alarming. More
robot attempts would shrink the measured noise but not the engine's 16-attempt noise. The wrong
response is editing `intake.success` until the holdout passes.

A scratch dataset with one metric of every other kind (run against the same profile) confirmed
section 8.4: `Spinup` simulated as 0 s (B1 has no spin-up time), and `PlacementTime`, `ClimbTime`,
`CycleTime`, `AutoCompletion`, `ScoringSuccess` and `RuleOutcome` all came back `NotSimulated`
with their reasons.
