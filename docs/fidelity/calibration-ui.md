# Calibration UI, validation report and mechanism failures in the match view

Stage `calibration-ui`, track `web`, branch `fidelity/web`. Written December 16, 2026. Frontend
only: no Rust, desktop, kit or season file was changed. The worktree was clean at the start (no
draft from an earlier engineer).

**No real team data is used anywhere in this stage.** Every fixture is the real CLI's output on
the SYNTHETIC profiles and datasets of `tests/fixtures/calibration/` applied to the synthetic
`seasons/range.json`. Nothing here is a claim that any profile, robot or simulation is accurate.

## 1. What was built

1. **Calibration panel** in the robot builder, a collapsed `<details>` directly under the bumper
   band (same vocabulary as the reliability groups), summary line = the stored status, plus
   "· modified since calibration" when the engine says so. Shown only when the builder has the
   desktop command channel (the desktop app); tests and a plain browser get the builder as before.
   - **Import profile…** → `calibration_import {}` (file dialog). Shows id, name, robot, created,
     hash prefix, counts by provenance, notes, a sources table (id, kind, date, samples, whether a
     file hash is recorded, synthetic or as recorded), the unit conversions to SI and the report's
     summary. Warnings: synthetic sources; a telemetry, event-log or video source without a file
     hash (the holdout rule then cannot prove independence); every quantity Default. An invalid
     profile shows the engine's error text, which starts with its `E_CAL_` code.
   - **Preview on B1** → `calibration_apply {slot, profile}`. Table: quantity, entered value and
     unit, SI value, engine field, effective value after rounding (ticks named, then the SI value
     in brackets; distributions described in seconds; "rounded" when `quantized`), provenance,
     source, how the uncertainty was used; the engine's per-quantity note on a row of its own.
     Then every skipped quantity with its reason ("Not applied (n)"), derived fields with value
     and reason, the report's notes, its summary, the status the robot would store and the
     engine's label. The session is not changed by a preview.
   - **Apply profile to B1** only after a `confirm()` dialog, by sending the existing `apply` op
     with the returned `project` (restarts the match). Disabled while the builder holds unapplied
     edits (the preview was computed for the robot as last applied, and applying would drop the
     edits), while locked, and when nothing in the profile applies.
   - **Export B1 as a profile…** → `calibration_export {slot, origin, save: true}`. `origin` is the
     imported profile only when its hash equals the robot's `calibration.hash`; the line under the
     buttons says which case applies (otherwise every value exports as Default).
   - **Save empty template…** → `calibration_template {save: true}`, with one line on how to fill
     it (taken from the template's own `notes`).
   - **Model validation**: "Simulate with" B1 with the imported profile applied first, or B1 as
     applied with no profile (labeled "never a holdout validation"); **Choose dataset and
     validate…** → `model_validate {slot, profile?}` (file dialog). The report shows: the kind of
     comparison ("Holdout validation" only when `validated`, "Holdout comparison" when `holdout`
     but not `validated`, else "Calibration-fit check"), a SYNTHETIC DATA tag when `synthetic`,
     `conclusion` verbatim, a verdict line ("Verdict: validated against holdout data on the
     simulated metrics" only when `validated`; "Verdict: NOT validated"; "Verdict: not a holdout
     validation"), dataset and role, "Independent data: yes/no" with `independence` verbatim,
     profile, robot and its engine label, engine version, counts, scenario, and per metric:
     id and what it measures, measured, simulated, error (relative %, or percentage points for
     rates), tolerance target / limit with its basis, verdict in words ("within target", "within
     limit, outside target", "outside limit", "not simulated"), then the detail and run count.
     A metric that was not simulated reads "not simulated" in the simulated and verdict columns.
   - A cancelled dialog shows "Cancelled. Nothing changed."; other errors show verbatim.
2. **Band provenance**: the stored `CalibrationRef` status with counts and "SYNTHETIC" as before;
   new: "· MODIFIED SINCE CALIBRATION" when the engine's label for the applied robot says so.
   The builder asks the engine for that label with `calibration_export {slot}` (no `save`, so no
   dialog and no file) whenever the robot has a `calibration`. Nothing upgrades a status.
3. **Snapshot types** (`web/types.ts`): `spinup_remaining?`, `jam_remaining?`,
   `recovery_remaining?`, `driver?: DriverReport` on snapshot robots, matching `RobotState` in
   `src/sim.rs` (all `skip_serializing_if = None` there); `DriverReport` mirrors
   `src/sim/driver.rs`.
4. **Match view** (`web/main.tsx`): the Robot line appends "Jammed 0.8 s", "Arm recovering 0.4 s",
   "Spinning up 0.25 s" while those timers run, nothing when the field is absent or zero
   ("Spinning up" only while `spinup_remaining` is below the robot's `equipment.spinup_ticks`:
   an idle shooter reports its whole spin-up time, see section 8). The
   telemetry details add "spin-up wait n · jam n · arm recovery n" (ticks, only fields present) and a
   driver line ("Driver after Target hub · lining up 0.2 s · aim off by 2.0° · gave up on …")
   when the snapshot has a driver report. The event list marks `Intake miss`, `Feed jam`,
   `Placement failed` and `Climb slip` (delta 0) with class `failure` and "failed · 0" in the
   points column. The per-robot results table gets a "Mechanism failures" row (total, by kind in
   the tooltip) when the ledger holds any failure.
5. **Metrics** (`web/metrics.ts`): `FAILURES`, `isFailure`, `failures(events, slot)`. No existing
   function changed: credits already require `delta > 0`, so failures were never counted; a new
   test proves it with the engine's own kind strings, including that `Climb slip` is not a climb.
6. **Copy corrected** to what the engine now does (docs/fidelity/reliability.md, driver-bots.md):
   intake miss (piece left loose with a small push, "Intake miss" logged), jam (nothing released,
   piece kept, every lane blocked, "Feed jam"), failed placement (piece dropped loose at the seat,
   no points, "Placement failed"), climb slip (robot comes back down, no points, "Climb slip";
   it said before that the robot "stays on the floor"), recovery time (intake, shooter feed, or
   the arm for placing and climbing). The reliability group says the engine applies the fields
   whoever drives, from the robot's own seeded stream, and that a value is an assumption unless a
   calibration profile with measured data set it. The Driver tab says when the engine uses a
   profile (only while the bot drives; in auto only without a route; a label alone changes
   nothing). No copy in `web/` said the engine did not simulate these yet; the stale statement is
   in docs/fidelity/builder-fidelity-ui.md "Known limitations" (not this stage's file, left as is).

## 2. Files and interfaces

| File | Status | Interface |
|---|---|---|
| `web/calibration.ts` | new | Types `Profile`, `Source`, `Checked`, `Imported`, `Applied`, `Skipped`, `Derived`, `ApplyReport`, `ApplyResult`, `Exported`, `MetricKind`, `MetricResult`, `Verdict`, `ValidationReport`; `fmt`, `value`, `effective`, `sourceKind`, `previewRows`, `importWarnings`, `previewStatus`, `modifiedSince`, `originFor`, `verdicts`, `verdictText`, `describeKind`, `measure`, `errorText`, `toleranceText`, `comparison`, `verdictLine`, `countsText`, `TEMPLATE_HELP` |
| `web/CalibrationPanel.tsx` | new | `ImportSummary`, `PreviewTable`, `ValidationView`, `ApplyControls`, `applyBlocked`, `accept`, `CalibrationPanel` (optional `labelError`), `type Command` |
| `web/CalibrationPanel.test.tsx` | new | 19 tests (fixtures, import summary, preview, labels, validation wording, panel, builder mount, copy) |
| `web/failures.test.ts` | new | 7 tests (failure kinds from engine source, credit exclusion, counts, snapshot fields) |
| `web/fixtures/calibration/` | new | `generate.sh`, `README.md`, 8 JSON fixtures (synthetic; `apply-nothing.json` added in review) |
| `web/Builder.tsx` | edited | optional props `command?: Command`, `load?: (p: Project) => void`; engine label effect; panel mount; `modified` to `Provenance` |
| `web/FidelityControls.tsx` | edited | `Provenance` takes optional `modified`; two notes (reliability group, Driver tab) |
| `web/fidelity.ts` | edited | five explain lines; `mechanismState(state, spinupTicks?)`, `driverState(report, tick)` |
| `web/types.ts` | edited | optional snapshot robot fields, `DriverReport` |
| `web/metrics.ts` | edited | `FAILURES`, `isFailure`, `failures` (additions only) |
| `web/builder.css` | edited | `.calibration`, `.calib-*`, `.results.calib`, verdict colours, `.events li.failure` |
| `web/main.tsx` | edited, small | listed below |

`web/main.tsx` edits (all small): two import lines after `import { merge } from "./robots"`;
`command={call}` and `load={(project) => void op("apply", project)}` on `<Builder>`; one
expression appended to the Robot line (`mechanismState`); one expression and one line in the
telemetry details (optional timers, `driverState`); one conditional "Mechanism failures" row in
the per-robot results table; the event list `<li>` gets `className` and the failure marker.

Not touched: `src/`, `desktop/`, `kit/`, `seasons/`, `tools/`, `web/Experiment*.tsx`,
`web/parameters.ts`, `web/fixtures/README.md` and `web/fixtures/generate.sh` (owned by the
experiment track; the calibration fixtures live in their own subfolder to avoid conflicts).

## 3. Commands and results

All in `/home/user/fieldlab-tracks/web`, December 16, 2026.

| Command | Result |
|---|---|
| `cargo build --release --locked -p frc-sim -j3` | finished in 1m 37s (the release binary was older than `src/`; rebuilt for the fixtures and for `engine-parity.test.ts`) |
| `sh web/fixtures/calibration/generate.sh` | "fixtures written to web/fixtures/calibration"; run twice, `diff -r` of the two outputs: identical |
| `npx tsc --noEmit -p .` | no output, exit 0 |
| `npm run build` | `tsc --noEmit && vite build`: built in 698 ms; only the existing Radix "use client" directive warnings |
| `npx vitest run web` | 20 files, 395 tests passed, 0 failed, 0 skipped (before this stage: 18 files; the two new files add 26 tests, the rest are unchanged and pass) |
| `cargo fmt --all -- --check` | clean (no Rust changed) |

Not run: `cargo clippy`, `cargo test`, and the schema comparison: no Rust, desktop or model file
changed in this stage. The desktop ops used are covered by the existing tests in
`desktop/src/calibration.rs` (run by the calibration stage).

Facts the fixtures pin (engine output, synthetic data): the example profile applies 14 of 14
quantities (Partial: 1 measured, 8 fitted, 4 estimated, 1 default); the fitted profile on range B1
skips 5 (jam chance without a jam time; placement and climb on a robot with no arm) and derives
`max_force` 327 N and `reference_mass` 55 kg; model validation reproduces docs/fidelity/calibration.md:
fitted profile + holdout → holdout and validated, 7 of 7 within target; + calibration dataset →
calibration-fit check, 7 of 7; fitted profile without top speed and curve + holdout → independent,
NOT validated, 3 within target, 3 outside, 1 not simulated; edited calibrated robot (mass 55 → 60 kg)
with no profile → label "Partial · profile example-synthetic · synthetic data · modified since
calibration", calibration-fit check.

## 4. Tests

- **Preview from a real report**: entered/SI/field/effective/provenance/source/uncertainty for
  mass (lb, rounded), response delay (ms → 6 ticks), shot rate (20 ticks), jam time (Range →
  Uniform, midpoint note), the curve (8 points); all skipped quantities with their exact reasons;
  derived fields; notes; resulting status and label.
- **Status labels**: stored Partial with counts and SYNTHETIC; no `CALIBRATED` word unless stored;
  absent calibration stays "UNCALIBRATED · BUILDER VALUES" even if a label says modified.
- **Modified since calibration**: the engine label from the edited-robot fixture → `modifiedSince`
  true → band and panel summary show it; the unedited label does not.
- **Verdict wording**: holdout validated; calibration-fit check never contains "Verdict:
  validated", "Validated against holdout" or "Holdout validation"; holdout with failures reads
  "NOT validated" with "not simulated" in the simulated and verdict cells and no "pass" anywhere;
  no-profile report; each verdict word; absolute error in points.
- **Panel**: only the five existing ops are offered (import, apply via preview, export, template,
  validate); no Apply before a preview; export origin only for the matching hash; the builder
  mounts the panel only with a command channel and keeps the same tab count.
- **Snapshot fields**: absent → nothing; present → only while running; an idle shooter's whole
  spin-up time is not shown as spinning up; a 4-tick remainder reads 0.04 s; driver report text,
  expired abandonments left out.
- **Failure events**: the four kinds are read from `src/sim.rs`, `src/sim/reliability.rs` and
  `src/sim/station.rs` with their `delta` argument 0, and checked against the list in
  `src/sim/driver.rs`; `metrics` and `attribution` give identical results with and without them;
  `unattributed` stays empty; `Climb slip` is not a climb; `Climb slip` vs a station named `slip`
  with points is told apart by delta.
- **Copy**: the corrected reliability and driver lines render.

## 5. Design decisions

- **Panel under the band, not an eighth tab.** The tabs are the robot's systems and an existing
  test pins seven of them; calibration acts on the applied robot, not on the builder's draft.
- **The engine decides "modified".** The fingerprint is SHA-256 over a fixed set of f32 fields in
  canonical JSON; recomputing it in TypeScript would be a second implementation that can drift.
  The builder reads the label from `calibration_export` without `save`, which only reads.
- **Apply needs a clean builder.** Accepting loads the returned project and remounts the builder,
  which would silently drop unapplied edits; the button says why it is disabled.
- **Imported profile kept per season and robot in memory** (a module-level map in
  `CalibrationPanel.tsx`) so it survives the remount after applying and can still be the export
  origin and the validation profile. Not persisted.
- **No unit toggle in the tables**: the preview shows the profile's own units and SI exactly as
  the engine reported them; converting again in the browser would add a second conversion.
- **File names**: `CalibrationPanel.tsx` next to `calibration.ts` rather than
  `Calibration.tsx`, so the two never resolve to each other on a case-insensitive file system
  (macOS default). The existing `Fidelity.tsx` / `fidelity.ts` pair had that shape; the lead
  renamed the component file to `FidelityControls.tsx` after this stage (see below).

## 6. Known limitations

- Not exercised in the running desktop app in this session: there is no display here. Checked by
  type checks, the production build and server-side render tests with real CLI output. The desktop
  ops themselves are covered by `desktop/src/calibration.rs` tests.
- `calibration_import` returns no separate warnings list; the panel's warnings are derived from
  the profile and check report (synthetic flag, unhashed file sources, all Default) and say so.
- The preview reflects the robot as last applied; with unapplied builder edits Apply is disabled
  rather than merging the two.
- Model validation shows SI values as the report gives them (m, s, %), not the builder's
  imperial/metric choice.
- The "Mechanism failures" row and event marking read the ledger kinds; a season whose station id
  is literally `slip` produces `Climb slip` credits with points, which `isFailure` correctly does
  not treat as failures (delta > 0), but they read alike in the event list (reliability.md 4.1).
- The driver line in the telemetry details shows abandoned objectives still in force at the
  current tick only.

## 7. Deviations from the contract

None in data or ops. UI-side: the panel is a collapsible section under the bumper band rather
than a tab; "warnings" for an imported profile are derived in the browser as listed above.

## 8. Adversarial review (same stage, second engineer)

Reviewed `dc09ec9..251f244` in full against the stage requirements, the desktop ops in
`desktop/src/calibration.rs`, the Rust types in `src/calibration/{apply,check}.rs`,
`RobotState` in `src/sim.rs` and `Spinup` in `src/sim/drivetrain.rs`. The worktree was clean.
Types match the serialized Rust structs; op payloads match section 9 of calibration.md; the
fixtures regenerate byte-identically (`sh web/fixtures/calibration/generate.sh`, then
`git status`: no change to the seven committed files). Findings and fixes:

1. **Idle shooter shown as "Spinning up" (fixed).** `spinup_remaining` is "ticks a fire command
   issued now would wait" (`Spinup::remaining`): an idle shooter reports its whole `spinup_ticks`.
   The robot line therefore said "Spinning up 0.5 s" permanently for any robot with a spin-up,
   even when it never fired. `mechanismState(state, spinupTicks?)` now shows "Spinning up" only
   while `0 < spinup_remaining < equipment.spinup_ticks` (a spin-up actually counting down), and
   claims nothing without the configured value; main.tsx passes `r.equipment?.spinup_ticks`. The
   telemetry details label it "spin-up wait". The unused `all` parameter (dead in production)
   was removed.
2. **Short timers rounded to "0.0 s" (fixed).** `toFixed(1)` showed a 4-tick jam as "Jammed 0.0 s".
   Seconds are now exact to the tick ("0.04 s", "0.8 s").
3. **Edit check failure was silent (fixed).** The builder asks the engine for the label with
   `calibration_export {slot}`; an error was swallowed, so a robot edited after calibration would
   show its stored status with no "modified" mark and no hint that the check did not run. The
   panel now says "· edits since calibration not checked" and shows the error.
4. **Apply guard untested (fixed).** The confirmation and disabled rules lived inline in the
   panel. Extracted `applyBlocked`, `accept` (asks, loads only on yes, loads the previewed project
   unchanged) and `ApplyControls`, each tested; the "nothing applies" case uses a new real-CLI
   fixture `apply-nothing.json` (B1 has no arm, so all 4 placement and climb quantities are
   skipped and `calibration` is null). The blocked reason is now shown for "nothing applies" and
   "match running", not only for unapplied edits. The confirm text said "N quantities change"
   although applied quantities may equal the current values; it now says "writes N quantities".
5. **Empty profile mislabeled (fixed).** A valid profile with 0 quantities was warned "Every
   quantity is Default"; it now says it has no quantities.
6. **Copy (fixed).** A failed placement "earns nothing" was too broad (the dropped piece keeps
   ordinary entry handling, reliability.md 3.5): now "the placement earns nothing". The Driver tab
   note omitted that the profile is not used in a Coast phase (driver-bots.md); added.
   "the same seed repeats the same match" now says "the same seed and settings".

Tests added: 5 (apply guard ×2, edit-check failure, empty/all-Default warnings, idle spin-up);
`failures.test.ts` snapshot tests rewritten for the new signature. No pre-existing test file was
changed. Commands (this worktree, December 16, 2026):

| Command | Result |
|---|---|
| `cargo build --release --locked -p frc-sim -j3` | finished (binary already current) |
| `sh web/fixtures/calibration/generate.sh` | fixtures written; the 7 committed files unchanged, `apply-nothing.json` new |
| `npm run build` | tsc clean, `vite build` built in 502 ms (only the existing Radix directive warnings) |
| `npx vitest run web` | 20 files, 400 tests passed, 0 failed, 0 skipped |
| `cargo fmt --all -- --check` | clean |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical |

Not run: `cargo clippy`, `cargo test` (no Rust, desktop or model file changed in this stage).

Open (not fixed here):

- **Case-insensitive module resolution: resolved by the lead after this stage.** The component
  file was `web/Fidelity.tsx` next to `web/fidelity.ts`, imported as `./Fidelity` and
  `./fidelity`. On a case-insensitive file system (macOS default) the extension probe for
  `./Fidelity` (`.ts` before `.tsx`) can find `fidelity.ts`. The component and its test were
  renamed to `FidelityControls.tsx` / `FidelityControls.test.tsx` and the imports updated. Still
  not built on macOS here.
- Not exercised in the running desktop app in this session: there is no display here. Checked by
  type checks, the production build and server-side render tests with real CLI output. The desktop
  ops themselves are covered by `desktop/src/calibration.rs` tests.
- `calibration_import` returns no separate warnings list; the panel's warnings are derived from
  the profile and check report (synthetic flag, unhashed file sources, all Default) and say so.
- The preview reflects the robot as last applied; with unapplied builder edits Apply is disabled
  rather than merging the two.
- Model validation shows SI values as the report gives them (m, s, %), not the builder's
  imperial/metric choice.
- The "Mechanism failures" row and event marking read the ledger kinds; a season whose station id
  is literally `slip` produces `Climb slip` credits with points, which `isFailure` correctly does
  not treat as failures (delta > 0), but they read alike in the event list (reliability.md 4.1).
- The driver line in the telemetry details shows abandoned objectives still in force at the
  current tick only.

## 7. Deviations from the contract

None in data or ops. UI-side: the panel is a collapsible section under the bumper band rather
than a tab; "warnings" for an imported profile are derived in the browser as listed above.

## 8. Adversarial review (same stage, second engineer)

Reviewed `dc09ec9..251f244` in full against the stage requirements, the desktop ops in
`desktop/src/calibration.rs`, the Rust types in `src/calibration/{apply,check}.rs`,
`RobotState` in `src/sim.rs` and `Spinup` in `src/sim/drivetrain.rs`. The worktree was clean.
Types match the serialized Rust structs; op payloads match section 9 of calibration.md; the
fixtures regenerate byte-identically (`sh web/fixtures/calibration/generate.sh`, then
`git status`: no change to the seven committed files). Findings and fixes:

1. **Idle shooter shown as "Spinning up" (fixed).** `spinup_remaining` is "ticks a fire command
   issued now would wait" (`Spinup::remaining`): an idle shooter reports its whole `spinup_ticks`.
   The robot line therefore said "Spinning up 0.5 s" permanently for any robot with a spin-up,
   even when it never fired. `mechanismState(state, spinupTicks?)` now shows "Spinning up" only
   while `0 < spinup_remaining < equipment.spinup_ticks` (a spin-up actually counting down), and
   claims nothing without the configured value; main.tsx passes `r.equipment?.spinup_ticks`. The
   telemetry details label it "spin-up wait". The unused `all` parameter (dead in production)
   was removed.
2. **Short timers rounded to "0.0 s" (fixed).** `toFixed(1)` showed a 4-tick jam as "Jammed 0.0 s".
   Seconds are now exact to the tick ("0.04 s", "0.8 s").
3. **Edit check failure was silent (fixed).** The builder asks the engine for the label with
   `calibration_export {slot}`; an error was swallowed, so a robot edited after calibration would
   show its stored status with no "modified" mark and no hint that the check did not run. The
   panel now says "· edits since calibration not checked" and shows the error.
4. **Apply guard untested (fixed).** The confirmation and disabled rules lived inline in the
   panel. Extracted `applyBlocked`, `accept` (asks, loads only on yes, loads the previewed project
   unchanged) and `ApplyControls`, each tested; the "nothing applies" case uses a new real-CLI
   fixture `apply-nothing.json` (B1 has no arm, so all 4 placement and climb quantities are
   skipped and `calibration` is null). The blocked reason is now shown for "nothing applies" and
   "match running", not only for unapplied edits. The confirm text said "N quantities change"
   although applied quantities may equal the current values; it now says "writes N quantities".
5. **Empty profile mislabeled (fixed).** A valid profile with 0 quantities was warned "Every
   quantity is Default"; it now says it has no quantities.
6. **Copy (fixed).** A failed placement "earns nothing" was too broad (the dropped piece keeps
   ordinary entry handling, reliability.md 3.5): now "the placement earns nothing". The Driver tab
   note omitted that the profile is not used in a Coast phase (driver-bots.md); added.
   "the same seed repeats the same match" now says "the same seed and settings".

Tests added: 5 (apply guard ×2, edit-check failure, empty/all-Default warnings, idle spin-up);
`failures.test.ts` snapshot tests rewritten for the new signature. No pre-existing test file was
changed. Commands (this worktree, December 16, 2026):

| Command | Result |
|---|---|
| `cargo build --release --locked -p frc-sim -j3` | finished (binary already current) |
| `sh web/fixtures/calibration/generate.sh` | fixtures written; the 7 committed files unchanged, `apply-nothing.json` new |
| `npm run build` | tsc clean, `vite build` built in 502 ms (only the existing Radix directive warnings) |
| `npx vitest run web` | 20 files, 400 tests passed, 0 failed, 0 skipped |
| `cargo fmt --all -- --check` | clean |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical |

Not run: `cargo clippy`, `cargo test` (no Rust, desktop or model file changed in this stage).

Open (not fixed here):

- **Case-insensitive module resolution (pre-existing, unverified).** `web/FidelityControls.tsx` and
  `web/fidelity.ts` (and `FidelityControls.test.tsx` / `fidelity.test.ts`) are imported as `./Fidelity`
  and `./fidelity`. On a case-insensitive file system (macOS default) the extension probe for
  `./Fidelity` may find `fidelity.ts` first. Not reproducible on this Linux host. Renaming would
  require editing pre-existing test files, which this stage may not do; the lead should verify
  `npm run build` on macOS.
- Not exercised in the running desktop app (no display here).
