# Builder fidelity controls

Stage `builder-fidelity-ui`, track `web`, branch `fidelity/web`. Written December 16, 2026.

The robot builder can now set every opt-in field of docs/FIDELITY_SPEC.md sections 2.1 to 2.3,
plus the bot policy, and shows whether the inspected robot is nominal or uncertain and where its
numbers came from. Frontend only; no Rust, desktop, kit or season file was touched.

I resumed an interrupted colleague's uncommitted draft that already held most of this stage
(`web/fidelity.ts`, `web/FidelityControls.tsx`, the builder wiring, `web/parameters.ts` additions and
three test files). I read all of it, checked each range and rule against `src/model.rs`,
`src/sim/bot.rs` and the bot audit (finding O1), kept it, and fixed or added what is listed under
"Changes in this session".

## What was built

1. **Types** (`web/types.ts`). Exact mirrors of `Variation` (three tagged shapes), `Drivetrain`,
   `Reliability`, `DriverProfile`, `CalibrationRef` with `CalibrationStatus`, `Bot`,
   `equipment.spinup_ticks`, `Piece.angular_damping` / `linear_damping` and `Season.surface_grip`.
   All new fields are optional and are omitted, never written as `null` or as an
   undefined-valued key.
2. **Drive tab: response model.** "Simple cap (legacy)" or "Force limited (mass aware)".
   Choosing force limited prefills `max_force = accel × mass` (held to 10–5000 N) and says that
   this reproduces today's standstill acceleration setting and that from then on weight changes
   acceleration. When it does not reproduce it (peak force held at either end of its range, or a
   season `surface_grip` that moves the traction limit) the note says so and gives both values
   (`migrationEffect` in `web/fidelity.ts`). Rows: peak force (explain line gives
   `min(F/m, grip × surface_grip × 9.81)` and time to top speed on open floor), optional free
   speed, braking, yaw acceleration, response delay and turn response delay (seconds in the box,
   whole ticks stored). The Acceleration row is shown disabled with "not used: the force-limited
   model takes acceleration from peak force and weight". A fitted `accel_curve` is shown read-only
   as a table with its reference mass and "came from a calibration profile". Switching back asks
   for confirmation naming every value discarded, then removes `drivetrain`.
3. **Reliability and variability** group, collapsed by default, on each mechanism tab with only
   that tab's fields: Intake (pickup success, retry delay), Storage (extra handoff time as a
   Variation, recovery time, set once here and pointed to from the other tabs), Shooter
   (spin-up time, jam chance, jam duration as a Variation, exit speed scatter, direction scatter),
   Arm (placement success, extra arm time as a Variation), Endgame (climb success; also the extra
   arm time whenever the Arm tab shows no placing arm: in climb-only seasons, where the Arm tab is
   hidden, and for a robot whose arm only climbs; `armTabCarries`). An untouched group writes
   nothing; clearing every field removes `robot.reliability`.
4. **Variation editor.** Distribution picker (not set / Fixed / Uniform / Normal), each named
   number in seconds stored as whole ticks, the nominal value stated, and the `Variation::within`
   rule plus the field's range checked in place with the reason.
5. **Driver tab** (seventh tab; four columns when seven tabs show, three otherwise). Bot policy
   on/off, role with what the engine does for it (from `shadow()` and audit O1), speed scale,
   reaction time and steering noise. Driver profile picker fed by `data/driver-presets.json`
   (labels and the file's own provenance and note shown verbatim), filling both the bot numbers
   and the driver fields; every driver field editable afterwards; the label is kept and gets
   " · edited" while values differ from the preset; "No driver profile (nominal)" removes
   `robot.driver`. Without a bot policy the profile picker is disabled with the reason
   (E_DRIVER); switching the policy off asks before also removing the profile. The tab says these
   settings change how the bot drives and decides, never the score directly.
6. **Provenance in the bumper band**: "NOMINAL" or "UNCERTAIN · MECHANISM RELIABILITY, DRIVER
   PROFILE" (what is on), and the stored calibration status with measured / fitted / estimated /
   default counts and "SYNTHETIC" when flagged, or "UNCALIBRATED · BUILDER VALUES" when the robot
   has no `calibration`. An unknown status string is shown as Uncalibrated; nothing upgrades a
   status. No import button: calibration import is a later stage.
7. **Shared parameters** (`web/parameters.ts`): 23 fidelity parameters with read, write, bounds,
   availability with reasons, effective value and plan, in the same shape as the existing
   parameters. `accel` reports unavailable on a force-model robot; `max_force` on a legacy robot
   or when a fitted curve replaces it.
8. **Validation parity.** `problems(draft)` mirrors E_BOT, `Drivetrain::valid`,
   `Reliability::valid`, E_DRIVER with `DriverProfile::valid`, and the spin-up clause of
   E_EQUIPMENT. Its reasons block Apply in the builder's review box.

## Files and public interfaces

| File | Status | Interface |
|---|---|---|
| `web/types.ts` | edited | `Variation`, `Bot`, `Drivetrain`, `Reliability`, `DriverProfile`, `CalibrationStatus`, `CalibrationRef`; new optional fields on `Robot`, `Piece`, `Season` |
| `web/fidelity.ts` | new | Variation helpers (`variationKind`, `variationNumbers`, `nominal`, `spread`, `ticksOf`, `secondsOf`, `variationProblem`, `reshape`, `withSeconds`, `describeVariation`); field tables (`fields`, `variations`, `fieldOf`, `rowsOf`, `countSet`, `toShown`, `fromShown`, `shownRange`); the draft (`Draft`, `readDraft`, `settled`, `setField`, `setBot`, `fidelityPatch`, `changedPaths`, `touched`); validation (`accepts`, `problems`); `toForceModel`, `discarded`; presets (`driverPresets`, `presetNote`, `presetProvenance`, `roles`, `plainBot`, `EDITED`, `presetState`, `relabel`, `withPreset`); labels (`certainty`, `certaintyText`, `calibrationText`) |
| `web/FidelityControls.tsx` | new | `OptionalRow`, `VariationRow`, `ReliabilityGroup`, `ResponseModel`, `DriverPanel`, `Provenance`, `responseModels`, `profileChoices` |
| `web/parameters.ts` | edited | `FIDELITY_RANGE`, `FIDELITY_TICKS`, `DEFAULT_JAM_TICKS`, `tractionCap`, `curveAt`, `driveAccel`, `standstillAccel`, `timeToSpeed`, `FidelityId`, `FidelityParameter`, `fidelityParameters`, `fidelityParameter`, `settings` (engine and fidelity parameters together), `planFidelity`; new kinds `force` and `spin`; `displayBounds` now accepts any `{bounds, kind, noun}` and no longer returns `-0` |
| `web/robots.ts` | edited | `applied(r, spec, specChanged, draft)`: what Apply writes for the spec sheet plus the draft; `merge(r, patch)`: applies a patch and drops keys set to `undefined` (top level and inside `equipment`) |
| `web/units.ts` | edited | `Context.force` (drivetrain and surface grip); Top speed, Acceleration, Traction and Weight explain lines describe the force model when it is on |
| `web/Builder.tsx` | edited | Driver tab, response model, reliability groups, provenance lines, fidelity problems block Apply, change count includes fidelity fields |
| `web/builder.css` | edited | `.steps.four`, `.upper`/`.lower` tab rows, `.fidelity` group, `.numbers`, `.curve` |
| `web/main.tsx` | edited (pass-through) | `changeRobot(patch: Partial<Robot>)` now uses `merge` from robots.ts, so a removed optional block is omitted rather than written as `undefined`. Two lines plus an import. |
| `web/fidelity.cases.ts` | new, test support | Range table with the `src/model.rs` function and code snippet for each range; `draftWith`, `cases` |
| `web/engine-parity.node.d.ts` | new, test support | Minimal Node built-in declarations for the parity test (the repo has no `@types/node`) |

Not touched: `web/Experiment.tsx`, `web/metrics.ts`, `web/Lesson.tsx`, `web/library.ts`,
`web/Fields.tsx`, `src/`, `desktop/`, `kit/`, `seasons/`.

## Commands run and results

All run in `/home/user/fieldlab-tracks/web` on December 16, 2026.

| Command | Result |
|---|---|
| `npx tsc --noEmit -p .` | no output, exit 0 |
| `npm run build` | `tsc --noEmit && vite build`: built in 876 ms; only the existing Radix "use client" directive warnings |
| `npx vitest run web` | 15 files, 326 tests passed, 0 failed, 0 skipped |

Per file (verbose run): `fidelity.test.ts` 97, `engine-parity.test.ts` 46,
`fidelity-parameters.test.ts` 42, `FidelityControls.test.tsx` 21; existing files unchanged and passing
(`parameters.test.ts` 49, `builder-rules.test.ts` 23, `Experiment.test.tsx` 10,
`library.test.ts` 10, `attribution.test.ts` 8, `geometry.test.ts` 7, `controls.test.ts` 5,
`fieldEdit.test.ts` 5, `Builder.test.tsx` 1, `Select.test.tsx` 1, `metrics.test.ts` 1).

After the adversarial review fixes (same day, same worktree):

| Command | Result |
|---|---|
| `npm run build` | exit 0 (`tsc --noEmit` clean, vite built in 371 ms; only the Radix "use client" warnings) |
| `npx vitest run web` | 15 files, 329 tests passed, 0 failed, 0 skipped: `fidelity.test.ts` 99, `FidelityControls.test.tsx` 22, `fidelity-parameters.test.ts` 42 (one more assertion block in an existing case), `engine-parity.test.ts` 46 (ran against the same release binary, not skipped); all other files unchanged |

When I resumed, the draft had one failing test: `displayBounds` returned `-0` for a zero lower
bound (`Math.ceil(-1e-9)`). Fixed in `displayBounds` and in `shownRange` by adding `0`.

Cargo was not run: this stage changed no Rust, desktop, kit or season file, so
`cargo fmt/clippy/test` and the schema comparison do not apply.

`engine-parity.test.ts` runs `target/release/frc-sim validate-season` on every case. It ran
(not skipped) against the release binary in this worktree, built Dec 15 22:23 UTC, after the last
change to `src/` (commit 567d36f, 22:10 UTC). If that binary is missing or older than
`src/model.rs`, the group is reported as skipped, which is not a pass.

### Tests

- **Legacy round trip** (`fidelity.test.ts`): every robot of the five bundled seasons
  (`range`, `relay`, `slots`, `sorting`, `stack`) goes through `applied` + `merge` with an
  unchanged spec and draft; the robot and the whole season compare equal with `JSON.stringify`.
  Also with `null` for every unset option (as the engine serializes), and with every opt-in block
  set in a non-engine key order.
- **Migration**: prefill 7 × 54 = 378 N, held values, back to legacy restores the robot byte for
  byte, the confirmation lists every discarded value.
- **Reliability groups**: each tab's rows, each writes exactly its keys, untouched writes
  nothing, clearing all removes the block, spin-up on a robot with no equipment block, jam chance
  needs a jam duration.
- **Variation editor**: seconds to ticks and back for 0–1000 ticks, per-number edits keep the
  shape, nominal values, stated text, reshape between kinds, 24 `Variation::within` cases.
- **Presets**: each preset from the JSON yields `bot` and `driver` equal to the file (role kept),
  "edited" marking and clearing, no profile removes `driver`, E_DRIVER.
- **Labels**: Nominal / Uncertain, all four statuses, synthetic, absent, and no upgrade of a
  lower stored status.
- **Validation parity** (requirement 7): `fidelity.cases.ts` lists 32 ranges, each with the
  `src/model.rs` function and the exact code it comes from. The test checks that each snippet is
  still in `src/model.rs` (whitespace-insensitive), that `FIDELITY_RANGE` equals the table, and
  feeds both ends, the middle, just above, just below, and (for tick fields) a fractional value
  through `problems`. `engine-parity.test.ts` sends the same cases plus the cross-field rules,
  all three presets and every field at its shown limits through the real validator and asserts
  the same decision.
- **Parameters** (`fidelity-parameters.test.ts`): read, write, bounds, availability and reasons,
  display units (percent, seconds), planning, and the force-model arithmetic.
- **Render** (`FidelityControls.test.tsx`, server-side render as in `Builder.test.tsx`): response model
  legacy / fresh migration / surface grip / delays / read-only curve; reliability groups
  collapsed, per-tab rows, explain lines, variation text and in-place refusal; Driver tab copy,
  roles, no-bot refusal, presets, custom and edited profiles; band provenance; the full Builder
  with seven tabs, the disabled Acceleration row on a force-model robot and an uncertain robot.

## Changes in this session (on top of the draft)

- Fixed the `-0` lower bound (above).
- Corrected the `plainBot` comment and the Driver tab's bot-on line: switching a bot policy on is
  not identical to the plain autopilot. With a policy the robot prefers pieces no teammate is
  after, keeps collecting while its goal is inactive, and climbs only its assigned station
  (audit O1, `plan` in `src/sim.rs`). The UI now says so.
- "was X" notes under fidelity rows now carry the unit.
- The response model and driver profile option lists are exported (`responseModels`,
  `profileChoices`) so their labels can be tested without a DOM; Radix renders options only in
  the browser.
- Added `web/FidelityControls.test.tsx` (21 render tests) and this file.

## Adversarial review (second engineer, same stage)

I re-read every change in `c7f8c80..b066fdf` against `src/model.rs`, `src/sim/bot.rs`,
`src/sim.rs`, audit O1 and docs/FIDELITY_SPEC.md, re-ran the commands, and probed the helpers
with throwaway tests. Problems found and fixed:

- **Wrong direction in the migration note.** A held peak force always said "standstill
  acceleration is lower than before". Acceleration 0.5 m/s² × 10 kg = 5 N is held *up* to 10 N,
  which doubles standstill acceleration. The note also claimed the migration reproduces today's
  acceleration on a season whose `surface_grip` moves the traction limit, where it does not
  (legacy cap: `min(accel, grip × 9.81)`; force model: `min(F ÷ m, grip × surface × 9.81)`).
  Now computed by `migrationEffect`, which states both values whenever they differ. Tests: seven
  analytical cases in `fidelity.test.ts` and a render test for the 10 N floor.
- **Extra arm time unreachable for a climb-only arm in a placing season.** The Arm tab shows
  "None" when the arm does not place (`present.arm = arm && place`), so its group, the only
  place `arm_delay` was offered, was hidden, while the endgame tab offered it only in climb-only
  seasons. `arm_delay` is per placement *or climb* attempt. The Endgame tab now carries it
  whenever the Arm tab shows no placing arm (`armTabCarries`), and edits mark that tab.
- **Shared driver parameters could write an engine-invalid robot.** `write` for a driver field on
  a robot without a bot policy created `robot.driver`, which `validate()` rejects (E_DRIVER).
  `planFidelity` checked availability first, but `write` is public for sweeps. It now leaves such
  a robot unchanged, like the bot fields. Test added.
- **Game-specific word in copy.** The bot-on explanation said the bot "climbs only the rung it is
  assigned"; it is a station (`climb == Some(j)` in `plan`). Changed.

Checked and found sound: every range and the whole-tick set against the Rust validators (the
tests read them out of `src/model.rs`), `Variation::within` parity, key order of written blocks
(engine struct order), preset numbers read from the JSON only, the role and bot explanations
against `shadow()`, `control()` and O1, the force-model arithmetic (tests compare with closed
forms: `v ÷ a`, `v ÷ (grip × 9.81)`, `(vf ÷ a0) ln(vf ÷ (vf − v))`), the round trip of all five
bundled seasons, and that no existing test file was modified.

Noted, not changed: `fromSpec(r, toSpec(r))` is not byte-identical for the bundled robots (the
spec sheet re-quantizes the profile). This predates the stage. The builder only writes the spec
when it differs from the stored one (`specChanged`), which is what the round-trip test exercises,
and an unchanged spec therefore writes nothing.

## Final review fixes (stage fix-builder)

- **web-3.** `toForceModel` stores peak force to 0.01 N, so on a mass that is not a round number
  (any imperial weight, any calibrated mass) F ÷ m differs from the setting by up to 0.005 N ÷ m.
  `migrationEffect` compared with 1e-6 m/s² and blamed the season's surface grip "(×1)", printing
  the same number twice. It now measures each cause on its own: the hold compares today's value
  with the force model on a neutral surface, the surface compares that with the season's surface.
  Differences within 0.01 N ÷ m count as the same acceleration (on a neutral surface an unheld
  force never differs by more, so any larger difference really is the surface's), and a
  difference too small to show is reported as kept, not as a change.
  Test: `rounding peak force to 0.01 N is not blamed on the season's surface grip (final review web-3)`.
- **web-3, found in review of the fix.** Two more wrong causes in the same note, both fixed:
  a held force was blamed for what the surface did (30 m/s² × 200 kg held to 5000 N with grip 1
  and surface 0.8 said "held to the 5000 N limit, so … 7.8 instead of 9.8", but traction caps
  both models and only the surface moved it; now "held to the 5000 N limit, but this season's
  surface grip (×0.80) moves the traction limit, so …", and "…, and this season's …" when both
  act). A surface grip such as 1.0001 was printed "×1" or "×1.00" while the note said it moved
  the limit; it is now printed in full. Tests: `a held force is not blamed for what the season's
  surface grip does (final review web-3, review)` and `a surface grip near 1 is never printed as
  ×1 when the note says it moved something (final review web-3, review)`.
- **web-4.** Aim error is a standard deviation (the engine draws `aim_error × N(0, 1)` per
  attempt), but the row read "lines up to within about X". The hint is now "per attempt, standard
  deviation" and the explanation says "typically within ±X (one standard deviation); about 33% of
  attempts are off by more and about 4% by more than ±2X. Each attempt holds its error, redrawn
  every 3 s while the attempt lasts" (`REAIM_TICKS`, pinned to `driver::REAIM`; the engine redraws
  each time `REAIM` ticks pass on the same attempt). The shares are the exact tails of the
  engine's `random::normal` (Irwin–Hall sum of six uniforms rescaled to sd 1: 32.58% beyond 1 sd,
  4.35% beyond 2 sd), computed analytically in the test from the Irwin–Hall CDF, not sampled.
  Tests: `aim error is labelled a standard deviation, not a bound (final review web-4)` and
  `the stated aim error tail shares are those of the engine's normal draw (final review web-4, review)`.

## Design decisions

- **One draft beside the spec sheet.** The builder keeps the spec (existing) and a `Draft` of
  the five opt-in places (`bot`, `drivetrain`, `reliability`, `driver`, `equipment.spinup_ticks`).
  Apply writes only blocks that differ from the stored robot, in the engine's key order, and an
  unchanged spec writes none of its fields. That is what makes the legacy round trip exact.
- **Removal is `undefined` in the patch, dropped by `merge`.** Keeps `null` out of the opt-in
  fields while leaving existing `null`s (for example `arm: null`) as they were.
- **Plain bot policy** when switched on: Scorer, speed 100%, reaction 0.01 s (1 tick), no noise.
  This is the autopilot's pace; the explanation lists the choices that still differ.
- **Presets** are imported from `data/driver-presets.json`; no preset number is in code. The
  label stays in `driver.label` (display only, no effect on behavior) with " · edited" appended
  when the values differ from the file.
- **Jam chance without a duration** is blocked with the reason rather than silently filled in
  the builder. The shared parameter `jam_chance` (for sweeps) does add the stated default of
  1 s (`DEFAULT_JAM_TICKS`) because a sweep has no one to ask.
- **Seven tabs** use four columns so there are still two rows; climb-only seasons keep 3 × 2.
  DESIGN.md says "3×2 tab grid"; this is the one visual change to the existing pattern.

## Known limitations

- The engine behavior of these fields is merged on this branch: force-limited drive
  (docs/fidelity/drivetrain-physics.md), failures (docs/fidelity/reliability.md) and the driver
  profile (docs/fidelity/driver-bots.md). The explanations were written against the contract in
  docs/FIDELITY_SPEC.md and checked against that engine code where named (aim error, re-aim time);
  the builder's own tests do not run a match, so they do not observe the behavior directly.
- Validation parity is exact for the ranges the builder can produce. The client check is
  stricter in one corner the UI cannot reach: a typed value a hair outside a limit that rounds to
  the limit as an `f32` is accepted by Rust and refused here.
- The calibration line shows the stored status; "MODIFIED SINCE CALIBRATION" comes from the
  engine's own fingerprint check (`modifiedSince` in `web/calibration.ts`, wired in
  `web/Builder.tsx` by the calibration stage), never from the builder.
- Time to top speed is a numeric integral of the contract's model on open floor; it is not a
  measurement and not checked against the engine yet.
- `window.confirm` is used for the two destructive switches, as elsewhere in the app.
- Re-picking the same preset after editing it does nothing (the picker only reports a change of
  choice). To restore a preset's values, pick "No driver profile" and then the preset again.
- The bumper-band lines describe the robot as edited in the builder (the draft), so an
  unapplied change already shows there; the CHANGES tag says it is not applied yet.
- `risk` has no stated absent value in the contract, so the shared `risk` parameter reads `NaN`
  on a robot without it. The comparison form is not wired to the fidelity parameters yet; when it
  is, it must show that as "not set" rather than print the number. **Fixed in stage
  experiment-fidelity:** the workspace offers the fidelity parameters and shows an absent `risk`
  as not set, run by the engine as 0.5, with the reason; nothing reads NaN.
- Not checked visually in the desktop app in this session; checked by type checks, the
  production build and server-side render tests only.

## Deviations from the contract

None in data. Two UI-side choices to note: the driver preset label is kept in `driver.label` with
" · edited" appended after edits (the contract says the label has no effect on behavior), and a
driver field left unset is shown as "Not set" because the contract gives no value for an absent
driver field.
