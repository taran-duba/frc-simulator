# Stage notes: experiment-engine

Track `lab`, branch `fidelity/lab`. Implements docs/FIDELITY_SPEC.md section 6 in the core crate
so the CLI, the desktop app and the tests share one engine. Written December 15, 2026.

Nothing here is a claim of real-world accuracy. Every number below is either a test result or a
wall-clock measurement on the machine named in "Measured wall-clock", and every season used for
them is synthetic.

## What was built

| File | Contents |
|---|---|
| `src/stats.rs` | Descriptive statistics, paired differences, exact Student t 95% interval (df 1 to 99), verdict rule, plain-language limitations |
| `src/experiment.rs` | Spec types and validation, typed configuration diff, held-constant list, provenance, bounded-thread runner, record assembly, hashes, `verify`, `reproduce` |
| `src/experiment/parameters.rs` | Parameter vocabulary (19 parameters) with availability, get, quantizing set |
| `src/experiment/metrics.rs` | Trial metrics from ledger + final snapshot (port and extension of `web/metrics.ts`), the summarized metric table |
| `src/experiment/sweep.rs` | Sensitivity sweeps and their analysis |
| `src/experiment/legacy.rs` | `read_record`: version 1 comparisons, version 2 experiments and sweeps |
| `src/main.rs` | `experiment run / compare / sweep / verify / parameters` subcommands. Existing commands untouched |
| `tests/stats.rs` (8 tests), `tests/experiment.rs` (20 tests) | See "Tests" |
| `tools/stats_fixture.py`, `tests/fixtures/stats.json` | Independent statistics reference (synthetic arithmetic vectors) |
| `tests/fixtures/comparison_v1_single_lane.json`, `comparison_v1_three_lane.json` | Real version 1 records, see "Legacy fixtures" |

`src/experiment/` is a new directory of submodules of `src/experiment.rs`. No file outside the
ownership list was changed. `src/model.rs`, `src/sim*`, `src/physics.rs`, `desktop/`, `web/`,
`tools/convert.py` and `tests/fixtures/parameters.json` are untouched, and
`kit/season.schema.json` is unchanged (`frc-sim schema | cmp - kit/season.schema.json` passes).
No dependency was added: threads are `std::thread::scope`, hashing is the existing
`package::hash`.

## Public interfaces

### Rust (`frc_sim::experiment`, `frc_sim::stats`)

```rust
// Spec
pub const VERSION: u32 = 2;
pub enum Kind { SingleVariable, Archetype, Alliance, Sensitivity }
pub struct ExperimentSpec { version, kind, name, question, slot, baseline: Arm, variant: Arm,
                            seeds: Vec<u32>, parameter: Option<ParameterChange> }
pub struct Arm { label: String, season: Season }
pub struct ParameterChange { id, entered: f64, baseline_effective: f64, variant_effective: f64, unit }
impl ExperimentSpec { pub fn validate(&self) -> Result<Vec<Change>> }
pub fn single_variable(season, slot, parameter_id, value, seeds, name: Option<String>,
                       question: Option<String>) -> Result<ExperimentSpec>
pub fn diff(baseline: &Season, variant: &Season) -> Result<Vec<Change>>   // Change { path, baseline, variant }
pub fn held_constant(spec, changes, engine) -> Vec<Constant>              // Constant { key, text }
pub fn robot_provenance(season) -> Vec<RobotProvenance>
pub const SEED_PRESETS: [u32; 3] = [5, 10, 30];  pub fn first_seeds(count) -> Vec<u32>

// Run
pub struct Options<'a> { threads: Option<usize>, cancel: &'a AtomicBool,
                         progress: Option<&'a (dyn Fn(Progress) + Sync)>,
                         keep_events: Option<u32>, build: Option<String>, created: Option<String> }
impl Options { pub fn new(cancel: &AtomicBool) -> Self }
pub fn default_threads() -> usize                       // min(cores - 1, 4), at least 1
pub fn run(spec: &ExperimentSpec, options: &Options) -> Result<ExperimentRecord>
pub fn simulate(season, seed, slot, cancel, keep) -> Result<Run, Stop>   // one headless trial
pub fn verify(record: &ExperimentRecord) -> Result<()>
pub fn reproduce(record, options) -> Result<ExperimentRecord>            // rerun, same results hash
pub fn summarize(spec, trials, provenance) -> Summary

// Parameters
parameters::PARAMETERS: &[Parameter]; parameters::parameter(id) -> Result<&'static Parameter>
impl Parameter { available(&Robot) -> Result<(), String>; get(&Robot) -> Result<f64>;
                 set(&mut Robot, f64) -> Result<f64>; quantize(&Robot, f64) -> Result<(Robot, f64)>;
                 owns(path) -> bool }
parameters::list(&Robot) -> Vec<ParameterInfo>
parameters::shot_setting(lanes, rate) -> Result<(fire_ticks, effective)>
parameters::intake_setting(rate) -> Result<(pickup_batch, pickup_ticks, effective)>

// Sweeps
sweep::SweepSpec { version, name, question, season, slot, parameter, values, seeds, metric }
sweep::run_sweep(spec, options) -> Result<SweepRecord>;  sweep::verify_sweep(record) -> Result<()>
sweep::analyze(metric, higher_is_better, effective: &[f64], samples: &[Vec<f64>]) -> (Vec<PointStats>, Analysis)

// Reading any stored record
legacy::read_record(bytes) -> Result<Record>   // Record::{Legacy, Experiment, Sweep}; verifies

// Statistics
stats::describe(&[f64]) -> Option<Describe>;  stats::paired(baseline, variant, higher_is_better) -> Option<Paired>
stats::t_critical_95(df) -> Option<f64>;  stats::quantile(sorted, p) -> Option<f64>
stats::limitations(Caveats) -> Vec<String>;  stats::Verdict; stats::MIN_DIRECTION_N = 5
```

All record types are serde structs with `deny_unknown_fields`.

### Record JSON (version 2)

Experiment record, `format: "fieldlab-experiment"`:

```
format, version (2), status (Complete | Cancelled | Partial), created, engine {version, build},
spec {version, kind, name, question, slot, baseline {label, season}, variant {label, season},
      seeds, parameter {id, entered, baseline_effective, variant_effective, unit} | null},
changes [{path (JSON pointer), baseline, variant}],
held_constant [{key, text}],
provenance {inputs (Nominal | Uncertain), baseline [robot], variant [robot]}
  robot = {index, id, side, inputs, calibration (CalibrationRef | null), calibration_label,
           driver (label | null), role (bot role | null), control}
trials [{seed, arm (Baseline | Variant), config, error | null, metrics | null}]   // seed, then arm
  metrics = {ledger, ticks, events, score, ranking, margin, result (Win | Tie | Loss),
             robots [{id, side, direct_points, points_per_minute, first_credit_s, pickups, releases,
                      credited_entries, zero_point_entries, placements, climbs,
                      failures {intake_miss, feed_jam, placement_failed, climb_slip},
                      final_inventory, auto {completed_tick, missed_actions, stalled, timeout},
                      points_by_phase}],
             alliances [2 x {side, score, ranking_points, credited_entries, direct_points, debits,
                             awards_from_opponent, other_points, points_by_phase}]}
failures [{seed, arm, error}],
summary {requested, pairs, seeds, primary, verdict, baseline_results {wins, ties, losses},
         variant_results, limitations [text],
         metrics [{key, label, unit, higher_is_better, baseline (Describe | null),
                   variant (Describe | null), paired (Paired | null)}]},
events {seed, baseline [event], variant [event]} | null,
hashes {spec, baseline, variant, results}, checksum
```

`Describe` = `{n, mean, median, min, max, p10, p25, p75, p90, sd | null}`.
`Paired` = `{n, mean, median, min, max, sd | null, t_critical | null, ci95 [low, high] | null,
better, equal, worse, verdict}`. Differences are variant minus baseline.

Sweep record, `format: "fieldlab-sweep"`, `kind: "Sensitivity"`:

```
format, version, kind, status, created, engine, spec (SweepSpec),
parameter {id, label, kind, unit, note, robot, current}, inputs, provenance [robot],
points [{entered, effective, config, trials [{seed, error, metrics}], stats, paired}],   // first = reference
analysis {metric, higher_is_better, matched, gains [{from, to, change, per_unit}], best,
          diminishing_returns, reversal, notes}, failures [{entered, seed, error}],
limitations, hashes {spec, season, results}, checksum
```

Summarized metric keys: `focus.direct_points`, `focus.points_per_minute`, `focus.first_credit_s`,
`focus.pickups`, `focus.releases`, `focus.credited_entries`, `focus.zero_point_entries`,
`focus.placements`, `focus.climbs`, `focus.failures`, `focus.final_inventory`,
`focus.auto_completed_s`, `focus.auto_missed`, `alliance.score`, `alliance.ranking_points`,
`alliance.credited_entries`, `alliance.debits`, `alliance.awards_to_opponent`, `opponent.score`,
`match.margin`. The headline (`summary.primary`) is `focus.direct_points` for SingleVariable and
`match.margin` for Archetype and Alliance.

### Parameter vocabulary

`id` (unit) and owned robot fields. Durations are entered in seconds and stored as ticks.

| id | unit | owns | available when |
|---|---|---|---|
| `capacity` | count | `/profile/capacity` | always; not below preload |
| `speed` | m/s | `/profile/speed`, `/route/*/speed` | always |
| `accel` | m/s^2 | `/profile/accel` | no `drivetrain` block (legacy model) |
| `max_force` | N | `/drivetrain/max_force` | `drivetrain` present |
| `mass` | kg | `/profile/mass` | always |
| `yaw_rate` | rad/s | `/profile/yaw_rate` | always |
| `grip` | 1 | `/profile/grip` | always |
| `shot_rate` | pieces/s | `/profile/fire_ticks` | can Fire |
| `lanes` | count | `/profile/lanes` | can Fire |
| `intake_rate` | pieces/s | `/profile/pickup_ticks`, `/profile/pickup_batch` | can Intake |
| `launch_speed` | m/s | `/profile/launch` | can Fire |
| `transfer_time` | s | `/equipment/transfer_ticks` | can Intake and has an `equipment` block |
| `arm_time` | s | `/arm/ticks` | has an arm |
| `intake_success` | probability | `/reliability/intake_success` | can Intake |
| `place_success` | probability | `/reliability/place_success` | can Place |
| `climb_success` | probability | `/reliability/climb_success` | can Climb |
| `jam_chance` | probability | `/reliability/jam_chance`, `/reliability/jam_ticks` | can Fire |
| `reaction_time` | s | `/bot/reaction_ticks` | has a bot policy |
| `aim_error` | rad | `/driver/aim_error` | has a bot policy |

- `shot_rate` is the TOTAL rate across lanes: `fire_ticks = max(1, round(100 * lanes / rate))`,
  effective `100 * lanes / fire_ticks`.
- `intake_rate` follows the revised rule in `tests/fixtures/parameters.json` (commit 568e9f5,
  which landed on this branch while this stage was in progress): the first batch 1 to 8 whose
  rate is within 2% of the request, otherwise the closest.
- `set` rejects a value the engine would simulate like the current one (`E_NOCHANGE`), a value
  out of the validated range (`E_PARAMETER`) and an unavailable parameter (`E_UNAVAILABLE`), each
  with the robot id and the reason. A rejected value leaves the robot untouched.
- `speed`: waypoints faster than a lowered top speed are clamped to it and shown in the diff.
  Raising top speed does not speed up authored waypoints.
- `lanes` holds the volley interval, so total shot rate scales with the lane count.
- `jam_chance`: when the robot has no `jam_ticks`, a fixed 100 tick (1 s) default is written
  with it (model validation requires a jam duration) and appears in the diff. It is a stated
  default, not a measurement.

### CLI

All successful commands print one JSON document to stdout. Progress (`trial k/n`) goes to stderr.

```
frc-sim experiment run        --spec <file> --out <file> [--threads N] [--keep-events <seed>]
frc-sim experiment compare    --definition <season.json> | --package <dir>  --slot <i>
                              --parameter <id> --value <x> --seeds <n | a,b,c> --out <file>
                              [--threads N] [--keep-events <seed>] [--name ..] [--question ..]
frc-sim experiment sweep      --definition .. --slot <i> --parameter <id> --values a,b,c
                              --seeds <n | list> [--metric focus.direct_points] --out <file>
frc-sim experiment verify     --record <file> [--rerun] [--threads N]
frc-sim experiment parameters --definition .. --slot <i>
```

- `--seeds 10` means seeds 1 to 10. A comma list is explicit seeds; one explicit seed is `42,`.
- `--out` is never overwritten (`E_EXISTS`), checked before the run and again before saving.
- A Partial or Cancelled run still writes the record and prints the JSON, then exits non-zero
  (`E_INCOMPLETE`), the same pattern `smoke --expect` uses.
- `verify` accepts a version 1 comparison and prints its converted summary with `legacy: true`.
- `--rerun` reruns an experiment record and requires the same results hash.
- The CLI has no Ctrl-C handler (that needs a signal crate). Cancellation is for hosts that own
  an `AtomicBool`, such as the desktop app.

## Design decisions

1. **One engine.** A trial is `Game::new(season, seed, None)`, `step(Input::default())` for the
   season's duration, `conserved()` on every tick, then `snapshot()` and `ledger`. A fault, a
   conservation failure, an incomplete run, a ledger whose deltas do not sum to the score, or a
   panic (`catch_unwind`) becomes that trial's `error`. Cross-checked: for seasons/range.json the
   record's `hashes.baseline` equals the `config` and the seed 42 trial's `ledger` equals the
   `ledger` that `frc-sim smoke` prints (27b33d88… and f7cad422…, the latter being the legacy pin
   in tests/fidelity_contract.rs).
2. **Deterministic records.** Jobs are ordered by seed then arm and results are stored by job
   index, so scheduling cannot change the output. Seeds are sorted ascending in the record.
   Tested byte-identical with 1 and 3 threads.
3. **Platform-independent statistics.** `stats.rs` uses only `+ - * /` and `sqrt`, which IEEE 754
   defines exactly, and a constant table for the t critical values instead of calling `ln`, `exp`
   or `pow`. A summary therefore re-derives to the same bits on another machine, which `verify`
   relies on. The table was generated with mpmath (30 digit root finding,
   `tools/stats_fixture.py --rust-table`).
4. **Verdict rule** (documented on `stats::Verdict`): `NoDifference` only with at least two pairs
   and every paired difference exactly zero; a direction only with at least 5 pairs and a 95%
   interval that excludes zero; otherwise `Inconclusive`. One pair is always `Inconclusive`.
5. **Quantiles** use linear interpolation between closest ranks, `h = (n - 1) p` (Hyndman and Fan
   type 7, the numpy default and Python `statistics.quantiles(method="inclusive")`).
6. **Hashes.** `spec`, `baseline`, `variant` are SHA-256 of the typed serialization (so the arm
   hashes equal today's `config`), `results` covers status, trials and summary. `checksum` covers
   the whole record with the checksum field empty. `created` and `engine.build` are supplied by
   the caller and enter only the checksum.
7. **What `verify` proves.** Checksum; a valid spec; trial layout (ordered baseline/variant pairs
   of requested seeds, right configuration hash); each trial's own arithmetic (margin and result
   from the score, alliance score decomposition, phase sums, points per minute); status against
   the trials; every hash; and that changes, provenance facts, failure list and summary
   statistics are exactly what the spec and trials give. Retained events must hash to the trial's
   ledger and reproduce its metrics. **It does not rerun the simulation.** A forgery that changes
   an unconstrained count (for example `pickups`) and recomputes the summary, hash and checksum
   passes `verify`; only `reproduce` / `verify --rerun` catches it. The test suite demonstrates
   exactly this boundary.
8. **Wording is not re-derived.** Labels, limitation sentences and held-constant sentences are
   covered by the checksum only, so rewording them in a later release does not invalidate old
   records. Numbers and decisions are re-derived.
9. **JSON values in diffs** are produced through text so a 32-bit field reads `2.2`, not
   `2.200000047683716`, and object keys are sorted so the bytes do not depend on whether
   serde_json is built with `preserve_order`.
10. **Version 1 checksum** is verified over the file's own member order with whitespace and the
    top-level `checksum` member removed, again independent of the serde_json map type.
11. **Sweeps use matched seeds only**: the seeds for which every value produced the metric. The
    marginal gains are differences of those matched means in ascending value order.
    `diminishing_returns`: at least three values, and walking the values in the direction that
    improves the metric overall, the last step's improvement per unit is less than half the best
    step's. `reversal`: the mean paired difference against the reference is positive for one
    value and negative for another, or one 95% interval contains zero while another excludes it.
    A reference in the middle of the swept range usually triggers the sign rule; the note says so.
12. **Polarity.** Each metric states `higher_is_better`. Where that is a convention it is
    documented in `metrics.rs`: more pickups and releases count as better, fewer pieces left in
    the robot count as better.
13. **Seam for failure tests.** `run_with` / `run_sweep_with` (doc-hidden) take the per-trial
    function so a test can make one chosen trial fail or panic. Production callers use `run`.

## Limits (enforced, with clear errors)

- Experiment: 1 to 100 unique seeds. Sweep: 2 to 9 values distinct after quantization, 1 to 30
  unique seeds (at most 270 trials).
- Total work: trials x match duration at most 4,000,000 simulated ticks (`MAX_TRIAL_TICKS`), for
  example 100 seeds of a 200 s match in both arms. Error code `E_WORK`.
- Worker threads: default `min(available_parallelism - 1, 4)`, at least 1; an explicit request is
  clamped to 1 to 16.
- Cancellation is checked every 64 ticks inside a trial and before each new trial.
- CLI reads spec and record files up to 64 MiB.

## Tests

`tests/stats.rs`: agreement with the independent fixture for 23 synthetic cases (describe both
arms, paired statistics, interval, counts, verdict) to a relative 1e-10; all 99 t critical values
against the fixture to 1e-12; a second check that integrates the t density by Simpson's rule
inside the test and requires 95% central mass for every df (to 1e-9); quantile definition; the
verdict rule; n = 1, zero variance, NaN, infinity, overflow and length mismatch; no NaN in JSON;
limitation strings.

`tests/experiment.rs` (the four-robot `arena` season is synthetic, built in code from
seasons/range.json):

- every case in `tests/fixtures/parameters.json` (75 shot, 22 intake) through both the pure
  functions and the parameter on a robot with that lane count;
- every parameter changes only fields it owns, the recorded effective values equal the variant
  season, quantization (0.254 s to 25 ticks, 6.5 pieces/s to 15 ticks), three-lane total rate;
- unavailable parameters, no-op values, out-of-range values, unknown ids, clear messages;
- spec validation: seeds, controlled fields, identical arms, the three kind rules, work cap;
- diff and held-constant text;
- byte-identical records with 1 and 3 threads, same seeds in both arms, config hashes, each
  trial equal to a direct engine run with conservation asserted on every tick;
- timestamps and build hash only in the checksum;
- metrics against an independent recount of retained events, and against hand-written synthetic
  ledger lines for penalties, opponent awards, dislodged pieces, corrections and the four failure
  kinds;
- cancellation (complete pairs only, equal to an uninterrupted run's trials, empty record when
  cancelled before start);
- injected failure and panic give Partial with seed, arm and error; a real engine fault (pending
  transition overflow on a modified relay season) is reported per trial;
- `verify` rejects edited scores, trials, summaries, status, spec, changes, provenance, hashes,
  truncated and malformed trials (as errors, not panics), and the forgery boundary above;
- provenance labels; both version 1 fixtures; sweep run, limits, cancellation, failure;
  sweep analysis flags on constructed synthetic numbers; the CLI end to end including refusal to
  overwrite.

The existing tests were not modified. `tests/engine.rs` (60) and `tests/fidelity_contract.rs`
(6, including the legacy ledger pins) pass unchanged.

## Commands run and real results

Final state of the branch, on the machine described below:

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | clean (exit 0) |
| `cargo clippy --release --locked -p frc-sim --all-targets -- -D warnings` | clean (exit 0) |
| `cargo test --release --locked -p frc-sim` | lib 8, engine 60, experiment 20, fidelity_contract 6, stats 8 passed; 0 failed; reefscape and reference are feature-gated and run 0 tests by default, as before |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical |
| `cargo test --release --locked --workspace` | additionally desktop 8 passed. See the note below |
| `python tools/stats_fixture.py` (Python 3.13.18, scipy 1.18.1) | rewrites `tests/fixtures/stats.json` with zero diff |
| two cancellation tests repeated 25 times | 0 failures |

Note on the workspace run: building the desktop test binary needs the frontend bundle
(`../dist`), which this worktree does not have. For that one run and for generating the version 1
fixtures I created an untracked, git-ignored placeholder `dist/index.html`, then deleted it. No
frontend build was run and nothing under `web/` or `desktop/` is changed in this branch. I did
not touch `desktop/`, so the `-p frc-sim` commands are the applicable ones.

One failure occurred during development and was a test bug, not an engine bug: the first version
of the sweep cancellation test cancelled after 4 finished trials and assumed at least one whole
seed (3 trials) was complete, which depends on thread timing. It failed once. The threshold is
now 7 with two workers, for which at least one whole seed is guaranteed; the reasoning is in the
test comment.

### Measured wall-clock

Machine: shared 4-core cloud container, Intel Xeon 2.10 GHz, Linux. **Not Apple Silicon.** Other
engineers were compiling on the same cores (load average about 3.9 to 4.4 throughout), so these
are noisy upper bounds, single runs, release build. Both seasons are synthetic and nominal.

| Season | Run | Threads | Wall-clock | Record size |
|---|---|---|---|---|
| arena: 4 bots, 18 pieces, 15 s match | 30 seeds x 2 arms = 60 trials | 1 | 4.15 s | 310 kB |
| same | same | 3 | 2.24 s | 310 kB |
| arena-long: 6 bots, 60 recirculating pieces, 150 s match | 10 seeds x 2 arms = 20 trials | 1 | 28.0 s | 182 kB |
| same | same | 3 | 9.2 s | 182 kB |
| same | 30 seeds x 2 arms = 60 trials | 3 | 34.2 s | 424 kB |
| arena-long sweep, 4 values x 10 seeds = 40 trials | | 3 | 21.8 s | 296 kB |
| arena, `verify --rerun` of the 60-trial record | | 3 | 2.4 s | |

The 1-thread and 3-thread records were identical apart from `created` and `checksum` (same
results hash). No full-field official season is available in this worktree, so there is no
measurement for one.

### An honest observation from those runs

On arena-long, changing shot rate from 4 to 2 pieces/s gave **FavorsBaseline with 10 seeds**
(mean difference −54.3 direct points, 95% interval −96.5 to −12.1) and **Inconclusive with 30
seeds** (−3.3, interval −36.8 to 30.2). The first ten seeds happened to lean one way and
understated the spread (sd 59 versus 90 over all thirty). This is ordinary sampling error in a
chaotic simulation, where a changed robot diverges from its baseline within seconds and pairing
by seed removes little variance. It is why the limitation list now always says that a direction
from few seeds is provisional and that about 1 in 20 such intervals misses by chance. The UI
should not present a 10-seed verdict as settled.

## Statistics fixture independence

`tools/stats_fixture.py` computes descriptive values with Python's `statistics` module (exact
rational arithmetic) and t critical values with `scipy.stats.t.ppf` (scipy 1.18.1, installed in
a scratch virtualenv; the file records the source it used and falls back to mpmath, then to a
pure-Python integration). The Rust table came from mpmath, a different implementation; the two
agree to about 1e-15. The data sets are synthetic arithmetic vectors and are labeled so in the
script, in the JSON `note` and in the test. scipy is needed only to regenerate the fixture, not
to build or test.

## Legacy fixtures

`tests/fixtures/comparison_v1_single_lane.json` and `comparison_v1_three_lane.json` are real
version 1 records. They were produced by temporarily appending a throwaway test to
`desktop/src/experiment.rs` that called the existing, unmodified `compare()` on
seasons/range.json (`fire_ticks` 25 to 50, seed 42), once as shipped and once with the robot's
`lanes` set to 3, added the checksum exactly as `experiment_run` does and wrote the file with
`save()`. The desktop file was then restored with `git checkout`; `git status` shows no change
under `desktop/`. Reading them:

- single lane: shot rate 4 to 2 pieces/s, no per-lane note;
- three lanes: version 1 showed 4 and 2 pieces/s; the stored configurations fire 12 and 6 in
  total, and the record carries a note saying so;
- both: `legacy: true`, one pair, verdict Inconclusive, metrics recomputed from the stored events
  (3 direct points, 1 pickup, 1 release), configuration and ledger hashes checked against the
  stored season and events.

## Deviations from the contract

1. **Sensitivity is a separate record type.** Section 6 lists `Sensitivity` as a spec `kind`.
   Here `Kind::Sensitivity` exists in the enum, but a sweep has its own `SweepSpec` and
   `SweepRecord` (`format: "fieldlab-sweep"`, `kind: "Sensitivity"`), because it has N values
   rather than two arms. `ExperimentSpec` rejects that kind with `E_KIND`.
2. **A `format` field** (`fieldlab-experiment`, `fieldlab-sweep`) was added to version 2 records
   so `read_record` can tell them apart; version 1 records have none.
3. **`engine.build` is optional.** The core cannot hash its host executable; the caller supplies
   it (the CLI does). The desktop integration should pass its own executable hash.
4. **Calibration label text** is "Uncalibrated, builder values" (the stage brief's wording;
   section 2.4 writes it with a middle dot).
5. **Intake rule** follows the revised shared fixture rather than the earlier "closest batch"
   wording in the stage brief.

## Known limitations

- **Reliability and driver parameters are data only in this branch.** `intake_success`,
  `place_success`, `climb_success`, `jam_chance` and `aim_error` write the contract fields, and
  the failure event kinds are counted, but the engine in this worktree does not implement them
  yet (another track owns `src/sim*`). Until that lands, such an experiment will report
  NoDifference. The parameter notes say so.
- **"Modified since calibration" is not detected.** Provenance copies `robot.calibration` and its
  status; comparing the fingerprint needs `src/calibration.rs`, which is another track's stub.
- **`transfer_time` needs an `equipment` block.** A hand-written robot without one (for example
  seasons/range.json) reports the parameter as unavailable with that reason. Robots saved by the
  builder always have the block.
- **`verify` is a consistency proof, not a re-simulation**, as described under design decision 7.
- **Metric set and wording are tied to this version.** Adding a summarized metric later changes
  what `verify` re-derives for old records; that needs a record version bump or a compatibility
  path.
- **Intervals are per comparison.** Sweep intervals are not adjusted for comparing several
  values, and all 20 summarized metrics get their own verdict without a multiple-comparison
  correction. Only the primary metric drives the headline.
- **The t interval assumes roughly normal paired differences.** Match scores in a chaotic
  simulation can be skewed or clustered; see the observation above.
- **Pairing shares the seed, not the luck.** With the legacy engine the seeded draws depend on
  tick and piece id, so once a changed robot diverges, the two arms see different noise. The
  per-actor streams of section 3 apply only to the opt-in variability another track is adding.
- **No desktop or web integration here.** `desktop/src/experiment.rs` and `web/Experiment.tsx`
  still use the version 1 single-seed flow; wiring them to this engine (section 7 commands) is
  the desktop and web tracks' work. Recommended: build single-variable specs with
  `experiment::single_variable` rather than in TypeScript, so the recorded effective values are
  the engine's own.
- **No Ctrl-C handling in the CLI.**
- **No JSON Schema is emitted for record types.** The shapes above and the serde structs are the
  contract.
- **No measurement on Apple Silicon or with an official full-field season.**
