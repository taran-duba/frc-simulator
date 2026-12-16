## fix-builder

Frontend only (`web/fidelity.ts`, `web/fidelity.test.ts`, docs). No engine, record or ledger
change. Both regression tests were run on the unfixed code first and failed with the scenario's
own output, then passed after the fix.

| id | What was wrong | Fix | Test |
|---|---|---|---|
| web-3 | `toForceModel` stores peak force to 0.01 N; `migrationEffect` compared F ÷ m with the setting at 1e-6 m/s², so any mass that is not a round number (120 lb = 54.43 kg, calibrated masses) produced "but this season's surface grip (×1) moves the traction limit, so standstill acceleration becomes 19.7 ft/s² instead of today's 19.7 ft/s²". | Differences within 0.01 N ÷ m (twice the worst rounding, 0.005 N ÷ m) count as the same acceleration. With surface grip 1 and an unheld force the two values can never differ by more, so a remaining difference really is the surface's. A difference too small to show is reported as kept, never as two equal numbers. I chose the tolerance over "only when surface ≠ 1" because it also covers the held branch and the traction-binding case without a second rule. | `web/fidelity.test.ts` › drivetrain response model › `rounding peak force to 0.01 N is not blamed on the season's surface grip (final review web-3)` (the reviewer's two cases, a metric case, a real surface change on the same odd mass, a held case, and a sweep that no output prints the same number twice) |
| web-4 | The aim error row said "lines up to within about X", a bound, while the engine draws `aim_error × N(0, 1)` per attempt (`src/sim/driver.rs` `aim`, `random::normal`): about a third of attempts are off by more. | Hint "per attempt, standard deviation" (same pattern as the scatter rows); explanation "heading error is typically within ±X (one standard deviation); about 1 attempt in 3 is off by more and about 1 in 25 by more than ±2X. Each attempt holds its error, redrawn if the attempt runs past 3 s". The shares come from a 2,000,000-sample simulation of the engine's six-uniform normal: 32.6% beyond 1σ, 4.4% beyond 2σ. The 3 s is the new exported `REAIM_TICKS` (300), pinned by the test to `pub const REAIM: u32 = 300;` in `src/sim/driver.rs`. | `web/fidelity.test.ts` › bot policy and driver presets › `aim error is labelled a standard deviation, not a bound (final review web-4)` |

Also corrected in docs/fidelity/builder-fidelity-ui.md: the Known limitations no longer say the
engine behaviour is being implemented elsewhere (it is merged: drivetrain-physics.md,
reliability.md, driver-bots.md), and the stale "calibration.rs is a stub" line now names the
engine fingerprint check the builder already shows.
