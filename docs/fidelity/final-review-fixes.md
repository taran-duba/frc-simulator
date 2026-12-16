## fix-sim

Track `sim`, branch `fidelity/sim`. Findings sim-1 to sim-5 of the final adversarial review. Each
regression test is in `tests/fidelity_review.rs` (synthetic fixtures only). I ran each test against
the unfixed code first and saw it fail with the reviewer's numbers, then fixed the code and saw it
pass. Legacy robots and seasons take none of the new code paths: every change sits behind
`reliability.place_success`, `reliability.climb_success` or `drivetrain`. `tests/engine.rs`,
`tests/fidelity_contract.rs` (legacy ledgers) and all other existing tests pass unmodified.

| id | What was wrong | Fix | Test |
|---|---|---|---|
| sim-1 | A failed placement at a seat at floor level never dropped the piece. The release spot was `z = max(seat z, extent)`, which is a sphere exactly touching the carpet. `Physics::clear` counts touching as overlap, so all four spots were rejected and the piece stayed in the gripper. Each failure became a time-only retry. First failing run: "seat z 0: the piece stayed in the gripper". | `Game::fumble` (`src/sim/reliability.rs`) lifts the spot to at least `extent + LIFT` with `LIFT` = 1 mm. `Physics::clear` is unchanged, because legacy paths use it. Corrected the two statements in reliability.md (sections 3.5 and 6). | `a_failed_placement_at_a_floor_level_seat_drops_the_piece_on_the_carpet` (seat centre z = 0, r/2, r) |
| sim-2 | A force-model robot crept down any slope whatever its brake: 0.13 m in 10 s on an 11.5° ramp. The zero command cancelled only the horizontal velocity, and the frictionless contact let gravity add `g sin θ DT` along the slope every tick. | `Physics::drive` (force branch only) adds the change that cancels the in-plane part of gravity. It shares the same per-tick limit (`drivetrain::step`, traction cap included). The cancelling part is applied as a force through the step (`add_force`, reset after every step), not as an impulse. An impulse first made the robot slide uphill at 7 mm/s: Rapier integrates gravity per solver substep (4), so the start-of-step impulse led gravity on the early substeps. The support normal comes from the fixed floor-facing contacts (`Physics::slope_gravity`). On level ground (normal within about 0.06° of vertical) the term is exactly zero. The model now holds when standstill drive force and traction exceed `g sin θ`. While the robot still moves, the hold shares the brake limit: sliding downhill it sheds speed at about `brake_decel − g sin θ`, so with `brake_decel` below `g sin θ` it cannot stop on the slope and speeds up downhill (as before the fix). A robot already at rest holds on its standstill force even with such a brake. drivetrain-physics.md section 3.3 and the traction row document this. | `a_force_model_robot_holds_on_a_slope_within_its_force_and_traction` (five drivetrains hold, < 2 mm in 10 s; a 1 m/s² drive slides back down); `a_force_model_robot_sliding_downhill_needs_a_brake_above_g_sin_theta_to_stop` (added in review) |
| sim-3 | The contract, the `Variation::Normal` doc comment and the schema said "truncated to [min, max]", but the engine clamps (censors). | Wording only. FIDELITY_SPEC 2.2 (the `Variation` paragraph), the doc comment and the regenerated `kit/season.schema.json` now say clamped and explain the point mass and the mean shift. I did not change the sampling. Real truncation would move every recorded uncertain draw, and with one-sided bounds it biases the mean further, as the skeptic noted. Not done here because it is outside my ownership: the calibration report should give the effective mean of an `Sd` entry whose bounds are asymmetric (`src/calibration/apply.rs`). `docs/CALIBRATION_GUIDE.md:515`, `src/calibration.rs:48` and `src/calibration/apply.rs:124,188` still say "truncated at two standard deviations". That is a follow-up for the calibration owner. | `normal_variation_is_documented_as_clamped_and_draws_land_on_the_bounds` |
| sim-4 | After a climb slip with `recovery_ticks` 0, the next attempt started on the next tick with its goal at rest height. The climb controller then pulled the robot down at 37.8 m/s² (3.8 g). The contract also said a failed climb "stays on the floor", but the engine draws the outcome after the lift. | `Mechanism.slipped`, set on a slip and cleared when a new arm attempt starts. While it is set and the robot is not on a fixed floor-facing surface (`Physics::supported`, factored out of the drive gate unchanged), `candidates` starts nothing. So the fall is gravity alone, and the next lift starts from where the robot landed. I kept the draw at the top of the lift: moving it would change every existing climb-reliability replay and break the existing test `a_climb_that_always_slips_never_latches_and_the_robot_comes_back_down`. FIDELITY_SPEC 2.2 (the `climb_success` row) now states the intended behavior: the hook lets go at the top, the robot falls under gravity and retries once it is back on the floor. reliability.md sections 3.6 and 4 are updated. | `a_slipped_climb_falls_under_gravity_and_retries_only_from_the_floor` |
| sim-5 | The `LOOP_LAG` doc claimed the gain × lag bound covers the yaw acceleration limit. It does not. With no delay, a 1.5 rad turn at `yaw_accel` 0.5 peaked at 2.442 rad, and at 2 it peaked at 2.000. | `driver::turn` replaces the four heading-loop turn expressions in `Game::plan`. For a force-model robot it also caps the commanded rate at `sqrt(2 α e)`, where `e` is the error less one tick of the current yaw rate: the rate it can still brake from. Legacy robots (`alpha` None) keep the exact legacy arithmetic. Corrected the comment and driver-bots.md, and recorded the figures in drivetrain-physics.md. Why not the reviewer's gain cap `K ≤ c α / yaw_rate`: it would change the default-`yaw_accel` loops, and at low α it makes them very slow. Why the error is not also reduced by `ω × loop lag`: that removed the remaining delayed overshoot on fixed turns. But it assumes a fixed target heading, and with a 25-tick delay it stalled a bot that tracks a moving heading. The existing `heading_converges_without_sustained_oscillation_at_any_validated_delay` then saw 1 release instead of ≥ 3, so I removed it. Remaining limitation: with a turn response delay at low α, some overshoot remains. Measured peaks: 1.583 / 1.720 rad at α 0.5 with 10 / 25 ticks of delay (before: 2.645 / 2.420), and 1.669 / 1.910 at α 2 (before: 2.333 / 1.910). The default-`yaw_accel` figures of `measure_controller_delay_figures` are unchanged (1.500, 1.597, 1.565, 1.567, 1.566, 1.565). Whole matches of force-model robots at the default `yaw_accel` 12 do change wherever the cap binds (`K e > sqrt(24 e)` with the rate still under `yaw_rate`, for example aim gain 5 at `yaw_rate` 6 for errors of 0.96 to 1.5 rad) or its one-tick look-ahead binds near the target. | `heading_loop_does_not_overshoot_at_low_yaw_acceleration` (no delay: peak 1.5000 for α 0.5 to 12); added in review: `turn_is_bitwise_legacy_without_a_limit_and_never_exceeds_the_braking_rate_with_one`, `a_large_turn_at_the_default_yaw_acceleration_does_not_overshoot` |

Records: `verify` does not rerun the engine, so existing version 2 experiment records still
verify. A record that used one of the affected opt-in features no longer reproduces exactly:
floor-level fumbles, force-model robots on slopes, climb slips, and force-model heading loops at
large errors. `reproduce` reports this as a core build difference. Legacy ledgers do not move.

Commands (this worktree, release build):

- `cargo test --release --locked -j 3 --test fidelity_review`. Before the fixes: 0 passed, 5
  failed (creep 0.1299 m, peak 2.442 rad, -37.81 m/s², piece kept, schema wording). After: 5
  passed.
- `cargo fmt --all -- --check`: clean.
- `cargo clippy --release --locked -p frc-sim --all-targets -- -D warnings`: clean.
- `cargo test --release --locked -p frc-sim`: all passed. The ignored tests are the existing
  on-demand benchmark and diagnostic tests.
- `target/release/frc-sim schema | cmp - kit/season.schema.json`: identical after regeneration.

### Adversarial review of fix-sim (base 47e7262, implementer HEAD 1a22e80)

Re-ran everything on this worktree and checked the fixes against a scratch build of the base
commit (`git archive 47e7262`, separate target directory, nothing written to the repository).

- All five regression tests fail on the base build (piece kept in the gripper; creep
  0.1299 m; schema wording; the slip test's gravity bound; peak 2.4421 rad) and pass on HEAD.
- Legacy behavior: no existing test was modified (the diff adds only `tests/fidelity_review.rs`).
  `driver::turn` with `alpha` None is bit-identical to the legacy expression (new test above).
- Slope hold on level ground: with sim-5 compiled out of a scratch copy, `smoke --seed 42` event
  ledgers of the six bundled (level, synthetic) seasons with every robot on one of three force
  models were byte-identical to the base engine. With all fixes, five of the six seasons stayed
  byte-identical at `max_force` 312; the arena (bots with large heading errors) changed, from
  score 296-291 to 312-301, which comes from the sim-5 heading cap alone. At `yaw_accel` 2 the
  arena went from 186-179 to 229-247 and the sorting ledger also changed. These are synthetic
  single-seed runs, reported only to show which change moves which replay.
- A probe of a force-model robot stopped against low steps (1 to 8 cm) showed no spurious motion
  from the mean-normal support estimate (drift at most 3 mm in 10 s, 9 mm before the fix).
- Corrected: the stage notes said a robot sliding downhill with `brake_decel` below `g sin θ`
  "keeps sliding until it stops". It cannot stop on the slope and speeds up downhill at about
  `g sin θ − brake_decel` (measured 0.99 m/s², analytic 0.97, same before the fix). Notes in
  drivetrain-physics.md 3.3 and this table are fixed, and the new test pins it.
- Corrected: "default-`yaw_accel` figures are unchanged" was true of the 1.5 rad measurement but
  not of whole matches; stated above.
- Pre-fix delayed figures re-measured on the base build: `yaw_accel` 0.5 with a 10-tick turn
  delay peaked at 2.6450 rad and had not settled after 15 s (heading 1.1503 rad at the end).

