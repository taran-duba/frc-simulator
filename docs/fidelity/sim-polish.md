# Sim-polish stage · notes

Stage `sim-polish`, branch `fidelity/sim`, on top of dc09ec9. It closes the multi-lane handoff
gap found in review, re-checks the open items of the three simulator stages
(drivetrain-physics, reliability, driver-bots), re-measures the controller-delay figures,
measures simulation speed on this machine, and adds determinism tests for the full-fidelity
arena. Everything new is opt-in; no legacy ledger moves. Every fixture is SYNTHETIC (labeled so
in `tests/fidelity_polish.rs`); nothing here is a claim of real-world accuracy, and the speed
numbers are from this Linux container, not from the M4 MacBook Air target.

The worktree was clean at the start (no draft from an earlier engineer).

Commits: e34a091 (engine fixes and tests), fe6e389 (benchmark script and stage-note updates),
and the commit that adds these notes.

## 1. Multi-lane handoff (review finding)

**Problem.** When `fire_ticks < lanes`, one shot attempt releases several pieces on the same tick
(lane gaps 0, 0, …, 1). The feed only checked the handoff timer of the first piece
(`transfer_remaining` reads the inventory front). With `reliability.transfer_delay` each piece
draws its own handoff, so a later piece of the burst could leave before its drawn handoff ended.

**Fix** (`Game::actuate`, `src/sim.rs`). For a robot whose reliability block has
`transfer_delay`, the burst loop peeks at the next piece and stops when that piece (not the
first of the burst) is still `Held` past this tick. `d.fire` is already this tick (the previous
lane's gap was 0) and the lane counter has advanced, so the waiting piece leaves on the tick its
own handoff ends, from the next lane in turn. Consequences, all opt-in:

- that later release is a new shot attempt, so with `jam_chance` it draws from the JAM stream
  (one draw per attempt, as section 3.4 of reliability.md defines an attempt);
- spin-up is unaffected (the fire command is still held; the wheel stays spun);
- the check is keyed on the presence of `transfer_delay`, not on a nonzero draw: a robot with
  `transfer_delay` `{"Fixed":{"value":0}}` also waits for each piece's own
  `equipment.transfer_ticks`, which the same robot without the field does not (design choice,
  pinned by `a_zero_transfer_delay_still_opts_into_the_per_piece_handoff`). A robot that uses
  the field at all gets the per-piece handoff the contract describes; the legacy shortcut stays
  only where no ledger can have relied on the new field.

Robots without `transfer_delay` (with or without other reliability fields) run the exact legacy
loop: `inventory.front()` then `pop_front()` is the same sequence as the old `pop_front()`, and
the new check is skipped.

**Proof that legacy is unchanged.**

- `tests/fidelity_contract.rs`, `tests/arena_baseline.rs` and `tests/engine.rs` unmodified and
  passing. None of their seasons has a same-tick burst (arena's three-lane robots use
  `fire_ticks` 24), so a dedicated pin was added:
- `a_legacy_multi_lane_burst_is_unchanged`: a three-lane robot with `fire_ticks` 1 and
  `transfer_ticks` 40 takes nine pieces on consecutive ticks and then fires. Its release ticks
  equal a closed-form model of the legacy rule (only the first piece of a burst checked), some
  pieces leave before their own handoff (the legacy gap is still there), and the ledger hash
  `9a4f6e76bd768bdbca68da0eeae4105b4728711b5eb669903972a6d1e907228f` was recorded by running this
  test against the pre-fix source (src/sim.rs from dc09ec9 restored into the worktree, test run,
  fixed source put back). A robot with every other reliability field gives the same ledger.
- `an_opt_in_multi_lane_burst_honours_every_pieces_handoff`: with `transfer_delay`
  Uniform 0..30 (seeds 42, 7, 2026; with no equipment block, `transfer_ticks` 10 and 0) every
  release tick is at or after `pickup + transfer_ticks + draw_k` (the k-th TRANSFER draw computed
  by the test) and equals the closed-form model with the per-piece check; the legacy model gives
  different ticks on at least two of the seeds, so the fixture exercises the gap. On the pre-fix
  source this test failed with `seed 42: piece 1 released at 59, handoff ends 67`.
- `a_split_burst_takes_one_jam_draw_per_attempt` (added in review): with `transfer_delay`,
  `jam_chance` 0.3 and `jam_ticks` Fixed 15 on three seeds, the release ticks and the number of
  `Feed jam` events equal a closed-form feed model driven by the documented draws
  `random::chance(0.3, seed, JAM, 0, n)` for the n-th attempt, and the split bursts make more
  attempts than unsplit bursts would.

## 2. Open items of the three stages, re-checked

| Item (stage notes) | Status | Evidence |
|---|---|---|
| Multi-lane burst checks only the first handoff (reliability 6, 7) | Fixed for `transfer_delay` robots; legacy kept | Section 1 |
| `climb_fallback` ignores teammates' climb assignments (driver-bots 9) | Fixed. The fallback now skips any site within a chassis width of a site a teammate bot is assigned to (`climb_choice`, unless that teammate abandoned it) or committed to (a profiled teammate's current climb objective). With no free site it returns none and the bot does something else | `climb_fallback_skips_the_site_a_teammate_is_assigned_to`: robot 1 abandons its walled-in site; it never heads for robot 0's site (on the old code its objectives alternated `Y, X, Y, X…`); with a free third site it climbs there |
| Kept socket taken by a teammate has no dedicated test (driver-bots 9, 10) | Test added, no code change | `a_kept_socket_is_released_when_a_teammate_heads_for_it`: robot 0 keeps socket A (reconsider 1000) while a human holds robot 1 still; once robot 1 is a bot and commits to A, robot 0 switches to B within two decisions. Removing `!occupied(t)` from the kept rule makes it fail |
| bot_avoid: target stand-offs of profiled bots (driver-bots 3, 9) | Fixed for profiled bots. When the stand-off on the bearing lies in a closed cell, the bot uses the nearest free pose at the same range (`Grid::approach`, which already served targets with authored approach headings); a target with no free pose is not chosen. Also applied to the `Stage` wait point. Targets with authored `approach` headings keep their own search | `a_profiled_bot_shoots_from_a_free_pose_when_its_stand_off_is_in_a_zone`: legacy bot and old profiled bot never shoot (hold at the boundary); now 3 releases, 3 entries, no foul. Undeclared, the same profile fouls. `a_profiled_bot_skips_a_target_with_no_free_firing_pose` (added in review, fails on dc09ec9): the nearer goal has no free pose at its stand-off range, so the profiled bot shoots at the farther one (3 releases, no foul, never inside the band) while the legacy bot holds at the boundary and never shoots; with no workable goal at all the profiled bot does not shoot and does not foul |
| bot_avoid: Defend goals of profiled bots (driver-bots 3, 9) | Checked, no change. Grid steering already stops at the reachable cell nearest a barred goal. A tried change (move the goal to the nearest free cell) gave the same outcome (no foul, end x 4.44 vs 4.33 m) and was reverted | `a_defender_holds_outside_a_declared_zone` (legacy and profiled) |
| Controller instability at `yaw_response_ticks` 40–50 (drivetrain 7, 8) | Already fixed by the driver-bots gain limit; re-measured | Section 3 |
| drivetrain-physics section 6 release-tick figures predate the gain cap (driver-bots 4) | Re-measured and replaced | Section 3 |
| Feature-gated official suites never compiled here | Compiled | Section 6 |

Left as they are, with the reason:

- Legacy bot gaps (separation push ignores `bot_avoid`, stations without stall detection,
  unreachable nearest target retried forever, idle wiggle): baked into pinned ledgers; fixed only
  for profiled bots, as the driver stage decided.
- The climb latch pull and contact pushes can still carry a bot into a zone: physics, not a
  controller choice; the bot then leaves.
- Preloaded pieces draw no `transfer_delay`: a preload is already staged in the robot at the
  start, so no handoff is modeled. Changing it would be a modeling decision, not a fix.
- Bots keep commanding fire through a jam; the driver profile's `recovery_ticks` already models
  the reaction for profiled bots.
- `A Fire waypoint needs wait ≥ spinup_ticks` (drivetrain 7): a short wait is reported as a missed
  action at run time. A validation rule would reject projects that desktop builds may already
  have written with spin-up; `src/model.rs` was not changed.
- Deviations 2 and 3 of the drivetrain stage (speed along the change, reachable-speed cap) still
  need recording in FIDELITY_SPEC section 12 by the lead; this stage does not edit the spec.
- Model scope items (no current limit or voltage sag, no friction circle, no pitch moment from
  drive force, perfect field knowledge, heuristic missed-shot detection, uncalibrated presets and
  traffic weights) are design limits, not defects.

## 3. Controller-delay figures (drivetrain-physics section 6, replaced)

Command: `cargo test --release --locked -p frc-sim --test fidelity_polish -- --ignored
--nocapture measure_controller_delay_figures` (fixture: the range robot with a force-model
drivetrain, `max_force` 312 N, both delays equal; route turn of 1.5 rad on the spot; a legacy bot
with reaction 10 and speed scale 0.9, which reproduces the stage's 0-delay figure).

| Delay (ticks) | Peak heading (rad) | Settled within 0.02 rad (tick) | Bot first release (tick) | Before the gain limit |
|---|---|---|---|---|
| 0 | 1.500 | 125 | 200 | 1.500, release 200 |
| 10 | 1.597 | 108 | | 1.60 |
| 20 | 1.565 | 146 | | 2.07 |
| 30 | 1.567 | 204 | 240 | 2.57, release 300 |
| 40 | 1.566 | 266 | | unstable |
| 50 | 1.565 | 329 | 340 | unstable, release 660 |

Every run settled (max error after 6.5 s at most 0.0001 rad); each bot run scored its ball.

## 4. Performance

Measured here: Intel Xeon Processor @ 2.30 GHz (`/proc/cpuinfo` model name), 4 logical cores
(`nproc`), Linux 6.18 x86_64, rustc 1.97.0, release build, commit fe6e389. The cores are shared
with other engineers' builds: load average 3.53 before and 4.75 after the recorded run, so the
multi-thread numbers in particular are pessimistic and noisy. Not measured on the M4 MacBook Air
target.

Command: `tools/bench_fidelity.sh 7`. Engine speed is whole unattended matches (`Game::step`
with no input until `done`), seed 42, one thread, median of 7 runs of the same match.

| Season, seed 42 | Ticks | Median ticks/s | Min | Max | Simulated s per wall s | Mean free pieces |
|---|---|---|---|---|---|---|
| range (legacy) | 1000 | 155694 | 150651 | 156520 | 1556.9 | 0.1 |
| relay (legacy) | 1000 | 159298 | 157920 | 164193 | 1593.0 | 0.3 |
| slots (legacy) | 1000 | 166337 | 164446 | 166830 | 1663.4 | 0.1 |
| sorting (legacy) | 1000 | 126477 | 125516 | 126971 | 1264.8 | 1.4 |
| stack (legacy) | 1000 | 170970 | 170421 | 172405 | 1709.7 | 0.0 |
| arena (legacy) | 15300 | 10721 | 10651 | 10759 | 107.2 | 101.4 |
| arena + certain reliability (legacy match) | 15300 | 10616 | 10509 | 10816 | 106.2 | 101.4 |
| arena + drivetrain | 15300 | 11391 | 11364 | 11494 | 113.9 | 102.0 |
| arena + reliability | 15300 | 11061 | 11023 | 11159 | 110.6 | 106.3 |
| arena + driver presets | 15300 | 11224 | 11164 | 11432 | 112.2 | 95.2 |
| arena full fidelity | 15300 | 13591 | 13564 | 13641 | 135.9 | 97.0 |

The variants are SYNTHETIC (built by `arena_variant` in `tests/fidelity_polish.rs`):
`seasons/arena.json` with, on every robot, a force-model drivetrain migrated from its profile
(`max_force = accel × mass`, `free_speed` 1.3 × speed, `brake_decel` 1.5 × accel, `yaw_accel` 10,
both delays 2 ticks), a 20-tick shooter spin-up, `surface_grip` 0.95 and piece damping; every
reliability field (high failure rates, so every failure path runs); and the bundled uncalibrated
driver presets (robot k gets preset k mod 3).

Experiment throughput, `frc-sim experiment compare --definition D --slot 0 --parameter speed
--value 3.8 --seeds 10 --threads T` (20 matches), median wall time of 3 runs:

| Definition | Threads | Median wall s | Matches/s | Simulated s per wall s |
|---|---|---|---|---|
| arena (legacy) | 1 | 28.36 | 0.71 | 108 |
| arena (legacy) | 3 | 15.00 | 1.33 | 204 |
| arena full fidelity (synthetic) | 1 | 25.66 | 0.78 | 119 |
| arena full fidelity (synthetic) | 3 | 12.94 | 1.55 | 237 |

An earlier run of the same script (commit e34a091, load 0.45 before, 2.13 after) gave 28.65 s and
10.02 s for the legacy arena at 1 and 3 threads (2.9× speed-up) and 24.64 s and 8.78 s for the
full-fidelity variant. The 3-thread figures depend on what else runs on the shared cores.

Reading:

- **No fidelity overhead above the 25% threshold**, so no optimization was done and
  `src/physics.rs` was not touched. Every fidelity variant ran faster than the legacy arena,
  not slower. Those rows change the match itself (different motion, contacts and resting
  pieces), so their differences are not the cost of the hooks alone. The one behaviour-neutral
  row, every reliability field at its cannot-fail value (the benchmark asserts its ledger equals
  the legacy one), costs nothing measurable: 10,616 against 10,721 ticks/s in this run and
  10,774 against 10,701 in another, inside the run-to-run spread.
- No profiler was available (`perf` is not installed), and none was needed for the threshold.
  The mean number of free pieces (about 100 in every arena row) does not explain the speed-up of
  the full variant; the cause was not investigated further.
- One full 153 s arena match takes about 1.4 s of one core here (about 1.1 s full fidelity).

**Re-measured in review** (commit 60e89db, same machine, `tools/bench_fidelity.sh 5`, load
average 0.91 before and 1.82 after, so less contended than the run above). Two rows were added
to separate the season-level fields the drivetrain variant sets (`surface_grip` 0.95, piece
`linear_damping` 0.05 and `angular_damping` 1.5) from the per-robot fields:

| Season, seed 42 | Ticks | Median ticks/s | Min | Max | Simulated s per wall s | Mean free pieces |
|---|---|---|---|---|---|---|
| range (legacy) | 1000 | 153423 | 150103 | 154120 | 1534.2 | 0.1 |
| relay (legacy) | 1000 | 158339 | 157206 | 158893 | 1583.4 | 0.3 |
| slots (legacy) | 1000 | 166279 | 165435 | 166984 | 1662.8 | 0.1 |
| sorting (legacy) | 1000 | 125837 | 125440 | 125960 | 1258.4 | 1.4 |
| stack (legacy) | 1000 | 169258 | 168032 | 169908 | 1692.6 | 0.0 |
| arena (legacy) | 15300 | 10645 | 10364 | 10759 | 106.5 | 101.4 |
| arena + certain reliability (legacy match) | 15300 | 10690 | 10650 | 10743 | 106.9 | 101.4 |
| arena + drivetrain | 15300 | 11203 | 11123 | 11385 | 112.0 | 102.0 |
| arena + reliability | 15300 | 11005 | 10962 | 11054 | 110.1 | 106.3 |
| arena + driver presets | 15300 | 11139 | 11105 | 11246 | 111.4 | 95.2 |
| arena full fidelity | 15300 | 13250 | 12788 | 13339 | 132.5 | 97.0 |
| arena + surface grip and piece damping only | 15300 | 11498 | 11379 | 11547 | 115.0 | 101.0 |
| arena full fidelity without surface grip and piece damping | 15300 | 11833 | 11707 | 11842 | 118.3 | 100.1 |

| Definition | Threads | Median wall s | Matches/s | Simulated s per wall s |
|---|---|---|---|---|
| arena (legacy) | 1 | 28.14 | 0.71 | 109 |
| arena (legacy) | 3 | 9.93 | 2.01 | 308 |
| arena full fidelity (synthetic) | 1 | 24.71 | 0.81 | 124 |
| arena full fidelity (synthetic) | 3 | 8.80 | 2.27 | 348 |

The engine rows agree with the first run within about 3%. The added rows show that the
season-level damping alone runs about 8% faster than legacy, and the full variant without it
about 11% faster, so part of the full variant's speed-up comes from the damped pieces and the
rest from the changed matches; why damped pieces are cheaper (fewer awake bodies is the obvious
candidate) was not measured, since `Snapshot.free` counts free bodies, not awake ones. None of
this changes the conclusion: no fidelity row is slower than legacy, and the one
behaviour-neutral row (certain reliability) is within noise of it. The 3-thread compare speed-up
was 2.8× legacy and 2.8× full fidelity in this run.

## 5. Determinism hardening

- `the_full_fidelity_arena_replays_byte_for_byte_in_sequence_and_in_parallel`: the full-fidelity
  arena at seed 42, run twice in sequence and twice concurrently on two scoped threads: ledger
  JSON and final snapshot JSON byte-identical in all four; seed 43 differs. Printed: ledger
  56,870 bytes, SHA-256 `0c657cb1…8f5355` at commit e34a091 (not pinned: it is expected to move
  with opt-in behaviour changes).
- `the_full_fidelity_arena_conserves_pieces_on_every_tick_over_five_seeds`: seeds 1–5, every tick
  checks `Game::conserved()`; every match runs all 15,300 ticks without fault, keeps its piece
  count, scores only through credit events, has a driver report for every robot and at least one
  entry. Failure paths are exercised: 256 intake misses, 84 feed jams, 112 placement failures and
  10 climb slips over the five matches.

The engine keeps no global or thread-local state on the simulation path (`Game` owns its world;
all draws are `random::draw(seed, stream, actor, n)`), which is what the parallel test checks
end to end.

## 6. Feature-gated suites

`cargo test --release --locked -p frc-sim -j 3 --features reference,reefscape --no-run` compiles
every test target, including `tests/reference.rs` and `tests/reefscape.rs`, with no warnings.
They were not run: the official assets they read under `work/` are not on this machine.

## 7. Files and interfaces

| File | Change |
|---|---|
| `src/sim.rs` | Per-piece handoff check in the burst loop (opt-in); `free_stand` firing pose for profiled bots in the aim branch and the `Stage` wait |
| `src/sim/bot.rs` | `climb_fallback` skips teammates' sites |
| `tests/fidelity_polish.rs` (new) | 11 tests (8 by the implementer, 3 added in review), plus 2 ignored on-demand ones (benchmark, controller-delay measurement) |
| `tools/bench_fidelity.sh` (new) | Benchmark script |
| `docs/fidelity/drivetrain-physics.md`, `reliability.md`, `driver-bots.md` | Re-measured figures, updated open items |
| `README.md` | bot_avoid paragraph: profiled bots shoot from a free pose |

No public type, field or schema change; `src/model.rs`, `src/physics.rs`, `src/sim/navigation.rs`
and `src/sim/random.rs` are unchanged. No new dependency.

## 8. Commands and results (this machine, release build)

```
cargo fmt --all -- --check                                                     → clean
cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings  → no warnings
cargo test --release --locked --workspace -j 3
  desktop unit 39, frc_sim lib 19, frc_sim bin 1, arena_baseline 5 (+1 ignored, pre-existing
  diagnostic), calibration 23, engine 60, experiment 29, fidelity_contract 6, fidelity_driver 24,
  fidelity_physics 33, fidelity_polish 8 (+2 ignored, on demand; 11 after the review), fidelity_reliability 25,
  stats 9, telemetry 11 passed; reefscape and reference 0 (feature-gated); 0 failures
target/release/frc-sim schema | cmp - kit/season.schema.json                    → identical
cargo test --release --locked -p frc-sim -j 3 --features reference,reefscape --no-run → compiles, 0 warnings
tools/bench_fidelity.sh 7                                                       → section 4 tables
cargo test ... --test fidelity_polish -- --ignored --nocapture measure_controller_delay_figures → section 3
```

`tests/engine.rs`, `tests/fidelity_contract.rs` and `tests/arena_baseline.rs` are unmodified.
The workspace commands need the web build output `dist/`, which is not in this worktree (it is
git-ignored): a one-line placeholder `dist/index.html` was created for clippy and the tests and
deleted afterwards, as earlier stages did. The web was not touched, so `npm run build` and
vitest were not run.

## 9. Deviations and limitations

- No deviation from FIDELITY_SPEC sections 1–7. The burst fix makes `transfer_delay` behave as
  2.2 states ("extra handoff time per acquired piece") for wide shooters too.
- The opt-in burst splits into more shot attempts than before; with `jam_chance` that is one more
  JAM draw per split. Documented above; no pinned ledger uses it.
- The free firing pose search uses `Grid::approach` with 48 headings at the stand-off range; it
  does not search other ranges. The pose is re-evaluated every decision from the current
  bearing, so the bot may slide along the zone boundary before settling.
- Speed numbers come from a shared, loaded 4-core Linux container. They show relative cost on
  this machine only; the M4 MacBook Air needs its own run of `tools/bench_fidelity.sh`.

## 10. Adversarial review

An independent review of e34a091..764891c re-read every changed line, re-ran every command
above and checked the claims against the pre-fix engine by building a scratch copy of the tree
with `src/sim.rs` and `src/sim/bot.rs` from dc09ec9 (outside the worktree; nothing in the
worktree was reverted).

Confirmed:

- The legacy burst pin is genuine: on the dc09ec9 engine `a_legacy_multi_lane_burst_is_unchanged`
  passes with hash `9a4f6e76…228f`. On that engine `an_opt_in_multi_lane_burst_honours_every_pieces_handoff`,
  `climb_fallback_skips_the_site_a_teammate_is_assigned_to` and
  `a_profiled_bot_shoots_from_a_free_pose_when_its_stand_off_is_in_a_zone` fail, and with
  `!occupied(t)` removed from the kept-station rule `a_kept_socket_is_released_when_a_teammate_heads_for_it`
  fails, as the notes say.
- Every new path is gated: the burst check on `transfer_delay`, `free_stand` on a driver
  profile (and only does anything where a declared zone closes the bearing stand-off),
  `climb_fallback` is only called for profiled bots. `tests/engine.rs`,
  `tests/fidelity_contract.rs` and `tests/arena_baseline.rs` are unmodified and pass. No
  HashMap, wall-clock or unseeded randomness on the simulation path; the split-burst JAM draw
  uses the robot's own JAM counter.
- `climb_fallback` treating sites within a chassis width as one attachment matches
  `climb_choice`, which also gives a shared attachment to one bot only.
- The controller-delay figures (section 3) and the engine-speed figures (section 4) reproduce on
  this machine.

Added in review (commit 60e89db; each passes here):

- `a_profiled_bot_skips_a_target_with_no_free_firing_pose`: the "a target with no free pose is
  not chosen" branch had no test. Fails on dc09ec9 (the profiled bot never releases).
- `a_split_burst_takes_one_jam_draw_per_attempt`: the claim that a split release is a new shot
  attempt with its own JAM draw had no test.
- `a_zero_transfer_delay_still_opts_into_the_per_piece_handoff`: pins and documents (section 1)
  that `transfer_delay` Fixed 0 is not the same as an absent field for wide shooters.
- Two benchmark rows separating the season-level damping from the robot fields (section 4), and
  `FIELDLAB_BENCH_RUNS=0` no longer panics (clamped to 1).

Commands run in review (release build, this machine; `dist/index.html` placeholder created for
the workspace commands and deleted afterwards):

```
cargo fmt --all -- --check                                                     → clean
cargo clippy --release --locked --workspace --all-targets -j 3 -- -D warnings  → no warnings
cargo test --release --locked --workspace -j 3                                 → 0 failures;
  fidelity_polish 11 passed, 2 ignored; all other counts as in section 8
target/release/frc-sim schema | cmp - kit/season.schema.json                    → identical
cargo test --release --locked -p frc-sim -j 3 --features reference,reefscape --no-run → compiles, no warnings (not run: assets absent)
cargo test ... --test fidelity_polish -- --ignored --nocapture measure_controller_delay_figures → identical to section 3
tools/bench_fidelity.sh 5                                                       → section 4, review tables
```

Left for the lead: `kit/MECHANICS.md` (not owned by this stage) still describes the `bot_avoid`
behaviour without the profiled-bot free firing pose; README.md has it. `docs/READINESS.md` makes
no statement about it, so it was not changed. **Fixed in stage docs-finish:** kit/MECHANICS.md now states it,
checked against `free_stand` in src/sim.rs.
