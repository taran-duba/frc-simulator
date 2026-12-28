# Stage notes: experiment-jobs

Track `lab`, branch `fidelity/lab`. Desktop experiment jobs and saved experiments on the core
multi-seed engine (docs/FIDELITY_SPEC.md sections 6 and 7). Written December 16, 2026.

The worktree was clean when this stage started; there was no earlier draft to resume.

Nothing here is a claim of real-world accuracy. Every season used by the tests is synthetic
(built in code from the synthetic `seasons/range.json`, and labelled so in the test file), and
the only timings quoted are test-suite wall-clock on a shared cloud container.

## What was built

| File | Contents |
|---|---|
| `desktop/src/experiment/ops.rs` (new) | The version 2 commands, their routing, the app's library location and file dialogs |
| `desktop/src/experiment/request.rs` (new) | `experiment_start` / `experiment_plan` payload parsing and validation, building the core spec (single-variable, archetype, alliance) or `SweepSpec` from the current project |
| `desktop/src/experiment/jobs.rs` (new) | Job table and background runner on core `run_with` / `run_sweep_with`, progress, partial summary, cancellation, panic handling, one-job policy |
| `desktop/src/experiment/store.rs` (new) | Saved experiments: ids, atomic no-clobber writes, sidecar names, list, open (verify), rename, delete, export, import |
| `desktop/src/experiment/tests.rs` (new) | 22 tests (see "Tests"); 2 more unit tests sit in `store.rs` |
| `desktop/src/experiment.rs` | 10 added lines: the four `mod` lines, `mod tests`, and the routing hook at the top of `operation` (below) |

The new modules are children of `desktop/src/experiment.rs` (a `desktop/src/experiment/`
directory) rather than siblings in `desktop/src/`, so `desktop/src/main.rs` did not need a
single change. **`desktop/src/main.rs` is untouched**: its existing line
`if op.starts_with("experiment_") { return experiment::operation(shared, op, data); }` already
sends every experiment command to `experiment.rs`, which now does this first:

```rust
// Version 2 jobs and saved experiments. They never take the comparison lock below.
if ops::handles(op, &data) {
    return ops::operation(shared, op, &data);
}
```

`desktop/Cargo.toml` is unchanged: no dependency was added (threads are `std::thread`, ids and
hashes use `frc_sim::package::hash`, atomic writes use the existing `tempfile`). `src/`, `web/`,
`seasons/`, `kit/` and `tools/` are untouched, so `kit/season.schema.json` is unaffected.

### Version 1 commands are unchanged

`experiment_run`, `experiment_load`, `experiment_delete` with payload `true` and
`experiment_export` with payload `null` behave exactly as before (the version 1 code below the
hook is not modified, and its existing tests pass unchanged). `experiment_delete` and
`experiment_export` reach the version 2 code **only when the payload is a JSON object** (it
carries an `id`); the current `web/Experiment.tsx` sends `true` and `null`. Tested by
`export_never_clobbers_without_the_overwrite_flag`.

## Commands (for the UI)

All are `invoke("command", {op, data})`; errors are rejected promises whose text starts with an
`E_` code and says what to do. Every reply below is the JSON value returned.

| op | data | reply |
|---|---|---|
| `experiment_plan` | same as `experiment_start` | the plan without running: see "Plan" below, plus `threads` (what a start would use) and `threads_max` (`experiment::default_threads()`) |
| `experiment_start` | see "Start request" | the new job's **status** (below), state `queued` or `running`, plus `plan`. Returns immediately |
| `experiment_status` | `{job: "job-3"}`, or `null` / `{}` for the newest job of this session | status, or `null` when no job has run in this session. `E_JOB` for an unknown id |
| `experiment_cancel` | `{job}`, or `null` for the newest job | status after setting the core cancel flag (`cancel_requested: true`). Idempotent; a finished job is returned unchanged |
| `experiment_list` | `null` | array of list rows (below), newest saved first |
| `experiment_open` | `{id}` | `{id, name, format, kind, legacy, verified: true, record}`; version 1 adds `original` (the stored comparison as written). `E_VERIFY ... E_CHECKSUM` etc. when the file was edited or damaged |
| `experiment_rename` | `{id, name}` | the updated list row. `name` is trimmed, 1 to 120 characters, no control characters (`E_NAME`) |
| `experiment_delete` | `{id, confirmed: true}` | `null`. `E_CONFIRM` without `confirmed`, `E_ID` for anything that is not a library id, `E_MISSING` when it does not exist |
| `experiment_export` | `{id, overwrite?: bool}` | `{id, path}`. Opens a save dialog (default name `experiment-<id>.json`). An existing file is refused with `E_EXISTS` unless `overwrite: true`. `Cancelled` when the dialog is dismissed (not an error to show) |
| `experiment_import` | `{}` (file dialog) or `{comparison: true}` (copy the version 1 viewer's saved `comparison.json` into the library) | `{entry, duplicate_of}`: the new list row, and ids of saved records with byte-identical files |

### Start request

```json
{"kind": "SingleVariable" | "Archetype" | "Alliance" | "Sensitivity",
 "slot": 0,                         // focus robot
 "seeds": 10,                       // preset 5, 10 or 30 (seeds 1..n), or a list: [3, 7, 11]
 "threads": 2,                      // optional; default and maximum experiment::default_threads()
 "epoch": 4,                        // optional; refused with E_STALE if the project changed
 "name": "...", "question": "...",  // optional, see per kind

 // SingleVariable: one parameter on the focus robot, through core single_variable()
 "parameter": "shot_rate", "value": 2.0,

 // Archetype (focus robot only) and Alliance (any robots): explicit robot changes
 "robots": [{"slot": 0, "robot": { ...a complete Robot... }}],
 "edits":  [{"slot": 2, "path": "/profile/speed", "value": 3.0}],
 "labels": ["A: current project", "B: variant"],   // optional

 // Sensitivity: a core SweepSpec over the current project
 "parameter": "speed", "values": [3.5, 2.0, 1.0],  // first value is the reference
 "metric": "focus.direct_points"                    // optional, this default
}
```

- Unknown fields, and fields of another kind, are refused (`E_REQUEST`), so a UI bug cannot be
  silently ignored.
- `seeds`: a number must be one of `experiment::SEED_PRESETS` (5, 10, 30); a list is passed to
  the core, which requires 1 to 100 unique seeds (1 to 30 for a sweep). `E_SEEDS`.
- `threads`: `0` is refused (`E_THREADS`); anything above `default_threads()` is lowered to it.
  The reply's `threads` is what the job uses.
- SingleVariable: `parameter` and `value` required (`E_PARAMETER`, `E_VALUE`); default name and
  question come from the core. The variant is whatever the core parameter writes for `value`
  (quantized, with its owned secondary fields), never something built in the UI.
- Archetype and Alliance: at least one replacement or edit (`E_REQUEST`) and a `question`
  (`E_QUESTION`; no default, because only the team knows what it is asking). `robots` are
  applied first, then `edits`. An edit `path` is a JSON pointer relative to the robot; it may
  set an existing field or add a member to an existing object (for example `/reliability` on a
  robot without one), not create intermediate objects. Each replaced or edited robot must
  deserialize as a `Robot` (`E_ROBOT`, `E_EDIT`), and the variant season must validate
  (`E_SEASON`). Archetype may touch only the focus slot (`E_ARCHETYPE`). Nothing changed:
  `E_IDENTICAL`. Then the core validates the spec (`E_ALLIANCE` when the focus robot changes
  alliance, `E_CONTROL`, `E_WORK`, ...). Default names: `"<id> archetype variant"`,
  `"Alliance variant: <ids>"`.
- Sensitivity: `parameter` and `values` required; the season is the current project's. Default
  name `"<id> <parameter> sweep"` and question `"How does <metric> change as <parameter> on
  <id> varies?"`. The core plans it (`E_VALUES` for 1 or more than 9 values or two values that
  quantize alike, `E_METRIC`, `E_WORK`).
- The project must not be in a lesson (`E_LESSON`) or a performance run (`E_BENCHMARK`).
  Otherwise the live match may be running, paused or finished; the job copies the season
  under the project lock and releases it before planning.

### Plan

Experiments: `{kind, name, question, slot, seeds, trials, labels, parameter, changes,
held_constant, primary}`, where `changes` is core `diff(baseline, variant)` (`[{path, baseline,
variant}]`, JSON pointers from the season root such as `/robots/0/profile/speed`),
`held_constant` is core `held_constant()` (`[{key, text}]`), `primary` is the headline metric
(`focus.direct_points` for SingleVariable, `match.margin` for Archetype and Alliance) and
`parameter` the core `ParameterChange` (entered, baseline and variant effective values, unit) or
null.

Sweeps: `{kind: "Sensitivity", name, question, slot, seeds, trials, parameter, values,
effective, primary}`, where `effective` lists what the engine will simulate for each value.

### Status

```json
{"job": "job-3", "run": "20261216-152958-101-0f3a9c27", "state": "queued" | "running" | "complete" | "cancelled" | "failed",
 "kind": "SingleVariable", "name": "...", "completed": 12, "total": 60, "threads": 3,
 "elapsed_s": 1.84, "cancel_requested": false,
 "failures": [{"seed": 7, "arm": "Variant" | "Baseline" | null, "error": "Engine panic: ..."}],
 "partial": { ...core Summary over the seeds finished in both arms... } | null,
 "record": { ...list row of the saved record... } | null,
 "record_status": "Complete" | "Partial" | "Cancelled" | null,
 "message": "..." | null}
```

- `job` names the job in this session only and starts over at the next launch. `run` is unique
  across launches and is kept in the list row of the record the job saves, so a page can find
  its own result later.
- `completed` counts finished trials, failed ones included (core `Progress`).
- `partial` (experiments only, until the record is saved): core `summarize()` over the seeds
  that finished in both arms so far, with `pairs` and `requested`; its limitations start with
  "Incomplete: the statistics cover k of the n requested seeds". Null for sweeps and before the
  first pair finishes.
- `failures`: every trial that failed or panicked so far, with its seed (and arm for
  experiments; sweeps report the seed only).
- Final states:
  - `complete` + `record_status: "Complete"`: every trial finished.
  - `complete` + `record_status: "Partial"`: every trial ran but some failed (a fault, a
    conservation failure or a **panic in a worker**); the record is saved with the failures
    listed and the statistics leave those seeds out; `message` says how many failed.
  - `cancelled` + `record_status: "Cancelled"`: stopped by `experiment_cancel`; the seeds that
    finished in both arms are saved, nothing else.
  - `cancelled` with `record: null`: cancelled before any seed finished; nothing was saved
    (`message` says so).
  - `failed`: no record could be produced or saved, with an actionable `message` (for example
    `E_WRITE ... Check free disk space and folder permissions`, or `E_INTERNAL` when the job
    thread itself panicked outside a trial). The project is unaffected.

### List row

```json
{"id": "20261216-153012-345-ab12cd34", "name": "B1 Top speed: 3.5 to 2 m/s",
 "format": "fieldlab-experiment" | "fieldlab-sweep" | "comparison-v1",
 "kind": "SingleVariable" | "Archetype" | "Alliance" | "Sensitivity", "legacy": false,
 "question": "...", "created": "2026-12-16T15:29:58Z" | null, "saved": "2026-12-16T15:30:12.345Z",
 "status": "Complete" | "Partial" | "Cancelled", "seeds": 10, "covered": 10,
 "primary": "focus.direct_points",
 "verdict": "FavorsBaseline" | "FavorsVariant" | "NoDifference" | "Inconclusive" | null,
 "best": 2.0 | null, "inputs": "Nominal" | "Uncertain" | null,
 "run": "20261216-152958-101-0f3a9c27", "sha256": "...", "bytes": 310510}
```

- `seeds` requested, `covered` the seeds the statistics use (complete pairs, or a sweep's
  matched seeds). Show "covers k of n seeds" whenever they differ.
- `verdict` is the core verdict on `primary`; sweeps have none and give `best` (the value with
  the best mean, no significance claim).
- `created` is when the job started running (the core takes it in `Options` before the trials
  run); `saved` is when this copy entered the library (from the id).
- `run` is the job's `run`. It is kept in the sidecar and is absent for imports, records saved
  before it existed and rows rebuilt without a sidecar.
- `inputs` is null for version 1 records, which do not record it. Version 1 rows have
  `legacy: true`, `format: "comparison-v1"`, kind SingleVariable, one seed.
- A record file that cannot be read or verified and has no sidecar is listed as
  `{id, damaged: true, saved, bytes, error}` so it can be deleted.

## Design decisions

1. **Where things are saved.** `~/.fieldlab-frc/experiments/` (the app data directory used by
   `package::home()`), one record per file: `<id>.json` holds the record bytes exactly as the
   core serialized them (pretty JSON), and is never rewritten. `<id>.meta.json` is a sidecar
   `{format: "fieldlab-experiment-meta", version: 1, entry}` holding the list row.
2. **Rename without breaking verify.** The core checksum covers the whole record, `spec.name`
   included (`checksum()` hashes the record with only `checksum` emptied). Editing the name in
   the record would make `verify` fail, and re-sealing it would defeat the checksum. So the
   display name lives only in the sidecar; `experiment_open` returns it as `name` next to the
   untouched `record.spec.name`. Tested: after a rename the record file is byte-identical and
   still verifies. Export copies the record only, so an exported file carries the name it was
   run with, not a display name (see limitations).
3. **Ids** are `YYYYMMDD-HHMMSS-mmm-xxxxxxxx`: UTC save time to the millisecond, then the first
   8 hex digits of SHA-256 over the record bytes, the clock in nanoseconds, a process counter and
   the process id. Sorting ids descending is "newest saved first". A record is written to a
   temporary file in the folder, synced, then linked into place with `persist_noclobber`; on the
   (practically impossible) collision a new id is drawn, so an existing record is never
   replaced. The sidecar is replaced atomically the same way. Where the file system supports
   neither an exclusive rename nor hard links (FAT and exFAT drives, some network shares;
   macOS answers `ENOTSUP`), a no-clobber write falls back to creating the file with
   `create_new` and writing it: still never replacing an existing file, but not atomic (a crash
   mid-write can leave a partial file, which import then rejects). This matters mostly for
   export to a USB drive. The fallback path itself is unit-tested on Linux; the FAT/exFAT case
   was not exercised (no such file system in the test container). Tested: 20 imports of one file in
   a row give 20 distinct ids.
4. **Paths cannot escape the library.** Every command that names a record checks the id
   against the exact pattern above before building a path (digits, dashes and lowercase hex
   only, fixed length), so `../x`, absolute paths and embedded separators are refused with
   `E_ID`. A file under a valid id name that is a link or a folder is refused and left alone.
   Export refuses a destination inside the library folder. Reading uses `package::read`, which
   refuses links and files above the size limit (64 MiB).
5. **Open and import verify; list does not.** `experiment_open`, `experiment_export` and
   `experiment_import` read through core `legacy::read_record`, which runs core `verify` /
   `verify_sweep` on version 2 records and the version 1 checksum and hash checks on old ones.
   `experiment_list` reads only sidecars (cheap for a long list); a row without a usable
   sidecar is rebuilt from the verified record and the sidecar rewritten, which also resets its
   display name to the record's name. A sidecar whose recorded file size differs from the
   record file's is treated as stale: the row is rebuilt from the verified record (keeping the
   display name), so a record replaced or edited to a different size lists as damaged instead
   of with its old verdict.
6. **Jobs.** `experiment_start` copies the project's season under the project lock, releases it,
   builds and validates the plan, then spawns one named coordinator thread and returns. The
   coordinator calls core `run_with` (or `run_sweep_with`) with `Options {threads, cancel,
   progress, keep_events: None, build, created}`; the core runs trials on its own bounded scoped
   pool. The per-trial function is `experiment::simulate` wrapped to record each finished
   trial's metrics (for the partial summary) and each failure or panic (for `failures`) before
   handing the outcome, or re-raising the panic, to the core pool, which records it in the
   record exactly as it would without the wrapper. The arm of a trial is identified by pointer
   identity with the spec's baseline season, which is the reference the core passes.
7. **One job at a time; a second is refused, not queued** (`E_BUSY`, naming the running job and
   its progress). A queued job would run a copy of a project the user may have changed by the
   time it starts, and a refusal is visible where a queue is not. The table keeps the 16 most
   recent finished jobs for `experiment_status`; jobs live for the app session only (the
   records are what persists).
8. **Threads.** Default `experiment::default_threads()` (cores minus one, at most 4); a request
   is lowered to that, never raised, so the live match always has a core. Plus the one
   coordinator thread, which only waits.
9. **No stored events.** Desktop jobs never pass `keep_events`, so records hold per-trial
   metrics and ledger hashes only (docs/fidelity/experiment-engine.md measured 310 kB for 60
   trials of its synthetic arena; not re-measured here).
10. **Progress is polled, not pushed.** No Tauri events are emitted, so there is nothing to
    throttle; the UI polls `experiment_status`. Each poll is one mutex and, while running, one
    core `summarize` over at most 100 pairs. Polling 2 to 4 times a second is plenty.
11. **Cancellation** sets the job's core cancel flag. The core checks it every 64 ticks inside a
    trial and before each new trial, so a running trial stops within 64 ticks of simulation.
    Only seeds that finished in both arms are kept (the core's rule); the record is saved with
    status `Cancelled` if at least one trial was kept, otherwise nothing is saved.
12. **Panics.** A panic inside a trial is caught by the core pool and becomes that trial's error
    (`Engine panic: <message>`); the job finishes with a `Partial` record and the seed in
    `failures`. A panic anywhere else in the job thread is caught too and reported as `failed`
    with `E_INTERNAL`. Neither reaches the Tauri thread or the live match.
13. **Record provenance.** `engine.build` is the SHA-256 of the running desktop executable
    (computed once, when the library is first used) and `created` is the UTC time the job
    started running, both passed to the core through `Options`; they enter only the checksum.

## Tests

`cargo test -p desktop` runs 36 tests: the 12 that existed (unchanged), 22 new ones in
`desktop/src/experiment/tests.rs` and 2 in `desktop/src/experiment/store.rs` (19 by the
implementer, 5 added in the adversarial review, marked "review" below). Each new test uses its own temporary library folder and job
table, so they run in parallel without touching `~/.fieldlab-frc/experiments`. The season is a
synthetic four-robot, two-alliance arena (6 s match, 18 pieces, bot policies) built in the
test file from `seasons/range.json`. Failures, panics and "a trial that waits until cancelled"
are injected through the same per-trial seam the core offers (`run_with`).

| Test | What it shows |
|---|---|
| `job_runs_in_background_saves_and_lists_its_record` | start returns at once (queued or running); status progresses monotonically to complete 6 of 6; record saved, listed with its file size, opens verified; its trials and summary equal a direct core `run` of the same spec; the live project is unchanged; a newer record lists first |
| `cancel_keeps_only_finished_pairs_and_saves_a_cancelled_record` | partial summary while running (2 of 6 pairs); cancel finishes within 5 s; record status Cancelled with exactly seeds 1 and 2; cancelling again is harmless |
| `cancel_of_a_real_engine_run_is_prompt` | real engine, 30 seeds, one worker: cancel completes in under 2 s and keeps 1 to 29 seeds |
| `cancel_before_any_seed_finishes_saves_nothing` | state cancelled, no record, message says nothing was saved |
| `a_second_job_is_refused_while_one_runs_and_the_project_stays_live` | `E_BUSY` naming the running job; while the job runs the project lock is free (`try_lock` succeeds 20 times) and the live game steps 20 ticks, runs and pauses; after cancel a new job starts; status without an id names the newest job; unknown job `E_JOB` |
| `a_panicking_trial_is_reported_with_its_seed_and_the_app_survives` | injected panic on seed 2: job complete, record Partial, both seed 2 trials in `failures` with "Engine panic", record opens, session still steps |
| `a_job_that_cannot_save_fails_with_a_message` | library folder replaced by a file: state failed, `E_WRITE` message |
| `open_verifies_and_rejects_a_tampered_record` | one score edited in the file: open fails with `E_VERIFY` and `E_CHECKSUM`, export refuses it, list still shows it; without its sidecar it lists as damaged; delete removes it |
| `rename_changes_the_display_name_and_keeps_verify_passing` | record bytes unchanged, open shows the new name and the original `spec.name`, core `read_record` still verifies; bad names `E_NAME`; unknown id `E_MISSING` |
| `delete_accepts_only_library_ids` | nine traversal and malformed ids refused with `E_ID`, the outside file survives; a link named like an id is neither followed nor removed; unconfirmed delete refused; a real delete removes record and sidecar |
| `export_never_clobbers_without_the_overwrite_flag` | exact stored bytes exported; existing file kept (`E_EXISTS`) unless `overwrite`; no export into the library or over a folder; version 1 payloads route to the version 1 code |
| `import_stores_a_new_copy_and_rejects_invalid_records` | import gets a new id, reports the duplicate, never touches the original; invalid JSON, `{}`, unknown version, a tampered summary, a missing file and a folder are refused with `E_IMPORT` and add nothing; 20 repeated imports never collide |
| `version_one_records_open_through_the_legacy_path` | both version 1 fixtures in `tests/fixtures/` import and open with `legacy: true`, the converted summary, the original record and (three-lane) the lane note |
| `archetype_and_alliance_requests_are_validated_and_diffed` | archetype replacement and the equivalent edits give the same core diff; 23 refusals each with its code (question, empty, other slot, identical, invalid robot, bad path, bad value type, invalid season, bad slot, duplicate slot, wrong-kind fields, bad seeds, unknown field, unknown kind, single-variable misuse, no change, unknown parameter); alliance edits on two robots diff on both; focus robot switching alliance `E_ALLIANCE` |
| `alliance_job_runs_with_the_margin_headline` | stale epoch `E_STALE`; an alliance job completes with primary `match.margin` and the right change |
| `sensitivity_job_saves_a_verified_sweep` | plan shows effective values; the sweep job saves a verified `fieldlab-sweep` with `best` and no verdict; core sweep limits surface as `E_VALUES`, `E_SEEDS`, `E_METRIC` |
| `worker_threads_never_exceed_the_core_default` | `threads` defaults to and is capped at `default_threads()`, 0 refused, a request of 64 runs with the cap |
| `lessons_are_refused` | `E_LESSON` during a lesson, accepted after it ends |
| `record_ids_are_strict` | the id pattern |
| `trials_running_at_once_never_exceed_the_thread_cap` (review) | an instrumented trial function counts trials running at the same moment: with `threads: 64` the peak is at most `default_threads()`, with `threads: 1` it is exactly 1; status reports the cap |
| `cancelled_sweep_keeps_whole_seeds_and_verifies` (review) | a sweep cancelled after seed 1: state cancelled, record Cancelled, `covered` 1 of 3, every point holds exactly seed 1, record opens verified |
| `list_rebuilds_a_stale_row_and_keeps_the_display_name` (review) | a record rewritten compactly (same content, new size) lists with the new size and hash and keeps its display name; a record edited to another size lists as damaged with `E_CHECKSUM` instead of its cached verdict |
| `store::tests::civil_dates_match_known_utc_times` (review) | the id/`created` date algorithm against six UTC times taken from `date -u` (epoch, 2000-02-29, 2024-02-29, 2100-02-28/03-01 non-leap century) |
| `store::tests::exclusive_fallback_write_never_replaces` (review) | the `create_new` fallback and the normal no-clobber write both refuse an existing file and keep its bytes; `replace` overwrites; no temporary file is left |

## Commands run and real results

Implementer's run, on the code as of commit `a718474` (before the review; the review's own run
on the final code is at the end of this file), machine: shared 4-core cloud container (Intel Xeon, Linux), other engineers
compiling on the same cores. Release profile, `-j 3`.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | clean (exit 0) |
| `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings` | clean (exit 0) |
| `cargo test --release --locked -p desktop -j 3` | 31 passed, 0 failed (finished in about 0.5 s of test time) |
| `cargo test --release --locked --workspace -j 3` | exit 0, 1 min 5 s wall-clock including the build. desktop 31 passed; frc-sim lib 13, main 1, `tests/arena_baseline.rs` 5 passed and 1 ignored (an ignored test that was already in the branch, not added or changed here), `tests/engine.rs` 60, `tests/experiment.rs` 29, `tests/fidelity_contract.rs` 6, `tests/fidelity_physics.rs` 33, `tests/stats.rs` 9; reefscape and reference run 0 (feature-gated, as before). 0 failed |
| the 19 new tests run 15 times in a row; then the 25 `experiment::` tests (the 19 new and 6 version 1 tests) run 15 more times, three processes at a time (CPU contention) | 30 of 30 runs passed, 0 failures |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical (exit 0); no model type changed |

Building the desktop crate needs the frontend bundle `../dist`, which this worktree does not
have. As in the earlier stages, an untracked, git-ignored placeholder `dist/index.html` was
created for the builds and deleted afterwards. No frontend build was run and `npm` was not used
(nothing under `web/` changed), so these results say the desktop crate compiles and its tests
pass; they say nothing about the web frontend.

## Deviations from the contract and the brief

1. **Module location.** New modules are `desktop/src/experiment/*.rs` (children of
   `experiment.rs`) instead of `desktop/src/*.rs`, so `desktop/src/main.rs` needed no change at
   all (the calibration engineer edits its dispatch in parallel).
2. **Partial is a record status, not a job state.** The job states are the five in the brief;
   a run in which some trials failed or panicked ends `complete` with `record_status: "Partial"`
   and the failures listed, because a record was produced and saved. `failed` is reserved for
   jobs that produced or saved nothing.
3. **Extra command `experiment_plan`** (validation and the explicit diff without running), and
   **`experiment_import {comparison: true}`** to copy the version 1 viewer's saved comparison into
   the library. Both are small and optional for the UI.
4. **Export and import paths come from a native dialog**, not from the payload, following the
   existing `write_project` / `read_project` pattern (the webview never names a filesystem
   path). The overwrite decision is the payload's `overwrite` flag.
5. **Sensitivity requests do not carry a season.** The brief says "a core SweepSpec"; the request
   carries the SweepSpec fields except `season` and `version`, which come from the current
   project and the core, so a sweep always runs the project the user sees.

## Known limitations

- **Exported files carry the record's own name**, not a display name given by rename, because
  the name is outside the checksummed record. An import shows the record's name.
- **Jobs do not survive an app restart.** A job running when the app quits is lost (its threads
  end with the process); nothing partial is written. Saved records are unaffected.
- **No queue.** A second start while one runs is refused.
- **Sweeps have no partial summary** while running, and their running `failures` carry the seed
  but not the value (the record lists both).
- **`experiment_list` trusts sidecars whose size matches.** A record edited after saving without
  changing its byte length still lists with its cached row until it is opened, which fails
  verification with a clear message. (An edit that changes the size is caught by the list.)
- **The `experiment_import {comparison: true}` path and the dialogs are not exercised by the
  tests**; the import, export and store functions they call are. Since fix-experiments a desktop
  test writes a comparison of each of the 12 settings the version 1 form offers with the real
  `compare()` and reads it through the core reader the import uses.
- **Verification is consistency, not re-simulation** (core design decision 7): `open` runs core
  `verify`, which does not rerun trials. There is no desktop command for core `reproduce` yet.
- **No measurements on Apple Silicon or with an official full-field season.** The UI to drive
  these commands (`web/`) is another stage.

## Adversarial review (second engineer)

Reviewed commits `bb9263a` and `a718474` against base `06b13ee`: read every new file in full,
checked the core calls against `src/experiment.rs` and `src/experiment/sweep.rs`, and re-ran the
checks. No legacy test was changed; `src/`, `web/`, `seasons/`, `kit/`, `tools/`,
`desktop/src/main.rs` and `desktop/Cargo.toml` remain untouched.

Confirmed sound: arm identification by pointer identity (the core passes `&spec.baseline.season`
from the same allocation; a wrong arm would leave the partial summary with zero pairs, which the
cancel test would catch); no lock is held across a trial except the job's own small mutex; no
`HashMap` iteration, wall-clock or unseeded randomness reaches a record except `created` and
`engine.build`, which the core excludes from every hash but the checksum; the job's trials and
summary equal a direct core `run` of the saved spec (existing test); the release profile unwinds
(no `panic = "abort"`), so the `catch_unwind` guards are effective; `command` runs on Tauri's
blocking pool, so no new command blocks the main thread.

Fixed:

1. **Export could fail on FAT/exFAT drives** (a no-clobber persist needs an exclusive rename or
   hard links, which those file systems lack). Added the `create_new` fallback described in
   design decision 3.
2. **Docs said `created` is the finish time**; it is taken when the job starts (the core takes it
   in `Options` before running). Docs and the `Entry` comment corrected.
3. **A record replaced or edited to a different size kept its cached list row** (verdict
   included). The list now rebuilds a row whose sidecar size disagrees with the file, keeping the
   display name.
4. **Missing coverage** for the actual number of concurrent trials (the original thread test
   only checked the reported number), for cancelling a sweep, for the date algorithm behind ids
   and `created`, and for the stale-sidecar path: five tests added (table above).

Review commands and real results (same shared 4-core container, `-j 3`, placeholder
`dist/index.html` created for the build and removed afterwards):

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | clean (exit 0) |
| `cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings` | clean (exit 0) |
| `cargo test --release --locked -p desktop -j 3` | 36 passed, 0 failed |
| `cargo test --release --locked --workspace -j 3` | exit 0: desktop 36; frc-sim lib 13, main 1; arena_baseline 5 + 1 ignored (pre-existing); engine 60; experiment 29; fidelity_contract 6; fidelity_physics 33; stats 9; reefscape and reference 0 (feature-gated) |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical (exit 0) |
| the 30 `experiment::` desktop tests, 8 runs in a row, then 12 more runs three processes at a time | 20 of 20 runs passed |
