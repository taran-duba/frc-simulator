# Reliability stage · notes

Stage `reliability`, branch `fidelity/sim`, on top of the drivetrain-physics stage (merge
864a1a1). It implements FIDELITY_SPEC 2.2 (`Robot.reliability`) on the random streams of
section 3. Everything is opt-in. Nothing here is a claim of real-world accuracy: every fixture is
synthetic and every number below is a simulation measurement against an expectation derived in
the test.

Resumed work: an earlier engineer left an uncommitted draft (engine hooks, `sim::reliability`,
`Robot::uncertain`, 20 integration tests). I reviewed it against the contract and the code and
kept it. Changes in this pass: the shot-speed scatter now leaves a non-positive or non-finite
command untouched (before, a NaN command would have reached `f32::clamp` and panicked); one test
was added for a partly blocked seat (section 3.5); these notes were written.

## 1. What was built

For a robot with `robot.reliability`, every field of FIDELITY_SPEC 2.2 now has an effect:

| Field | Effect | Stream | Ledger |
|---|---|---|---|
| `intake_success` | One draw per pickup attempt; a miss leaves the piece free and nudged | `INTAKE` | `Intake miss` |
| `intake_retry_ticks` | Added to the cooldown after a miss | none | |
| `transfer_delay` | Extra handoff ticks per acquired piece | `TRANSFER` | |
| `jam_chance`, `jam_ticks` | One draw per shot attempt; a jam releases nothing and blocks every lane | `JAM` | `Feed jam` |
| `shot_speed_sd`, `shot_yaw_sd` | Per released piece: speed × (1 + sd·N), heading turned by sd·N | `SHOT` | |
| `arm_delay` | Extra arm travel per placement or climb attempt | `ARM` | |
| `place_success` | One draw when a placement would seat; a failure drops the piece as a free body | `PLACE` | `Placement failed` |
| `climb_success` | One draw when a climb would latch; a slip lets the robot come back down | `CLIMB` | `Climb slip` |
| `recovery_ticks` | Added after any failed attempt to the mechanism that failed | none | |

All failure events have `delta` 0 and carry the robot (and the piece where there is one). No
score is ever multiplied, adjusted or awarded by a draw. No piece is deleted or created by a
failure, and no robot pose is written.

`Robot::uncertain()` (in `src/model.rs`) returns true when `reliability` or `driver` is present.

## 2. Files and public interfaces

| File | Change |
|---|---|
| `src/sim/reliability.rs` (new) | `Mechanism` (per-robot counters and timers), draws, `recovery`, `Game::fumble` |
| `src/sim.rs` | `Driver.mech`; `RobotState.jam_remaining` and `recovery_remaining`; jam, scatter, intake miss and transfer delay in `actuate()`; route fire command kept through a jam |
| `src/sim/station.rs` | Arm recovery in `candidates()`; arm delay, climb slip and placement failure in `station()` |
| `src/model.rs` | `impl Robot { pub fn uncertain(&self) -> bool }`. No type or validation change |
| `tests/fidelity_reliability.rs` (new) | 21 integration tests, synthetic fixtures |

No change to model types, so `frc-sim schema` is byte-identical to `kit/season.schema.json`. No
change to `src/physics.rs`, `src/sim/bot.rs`, `src/sim/navigation.rs`, `src/sim/random.rs`,
`tools/convert.py`, `desktop/` or `web/`. No new dependency.

Public (`frc_sim::sim::reliability`):

```rust
pub const NUDGE: f32 = 0.5;          // m/s given to a missed piece, away from the intake edge
pub const LAUNCH_CEILING: f32 = 30.; // m/s, the validated maximum of profile.launch
```

Snapshot (`frc_sim::sim::RobotState`), both skipped when `None`:

```rust
pub jam_remaining: Option<u32>,      // Some only when reliability.jam_chance is present
pub recovery_remaining: Option<u32>, // Some only when place_success or climb_success is present
```

Intake cooldown after a miss is visible through the existing `pickup_remaining`, the handoff
through the existing `transfer_remaining`. The web types are not changed (not this stage's files):
a UI that wants the two new fields can add them as optional.

## 3. Model and decisions

### 3.1 Draws and attempt counters

Each robot's `Mechanism` holds `attempts: [u32; random::STREAMS]`. A draw for stream `s` uses
`random::{chance, ticks, normal}(seed, s, robot index, attempts[s])` and then increments that
counter. So the k-th intake attempt of robot 2 gets the same number whatever its shooter, its arm
or any other robot did.

- **An absent field draws nothing** and does not advance any counter: the action succeeds on time
  through the exact legacy arithmetic (no `+ 0.` on floats; integer `+ 0` only). This is why a
  robot with `"reliability": {}` replays every bundled season byte for byte, ledger and snapshot.
- **A present field draws once per attempt**, even at a probability of exactly 1 or a deviation of
  0. The outcome is then the legacy one (1 always succeeds, sd 0 multiplies by exactly 1 and turns
  by 0), and the counter only feeds that same stream, so nothing else moves. Tests (a), (e), (f)
  and (g) check that these settings replay the legacy ledger.
- Adding one field never changes the draws of another: each field has its own stream.
- Where one attempt needs two numbers (jam: whether and how long; shot: speed and yaw) the second
  uses the same counter with the top bit set (`n | 1 << 31`), so it is a separate number of the
  same attempt. Counters never reach 2^31 in a match.

### 3.2 Intake

One **attempt** is one piece that passes the existing intake-zone test while the intake is ready.
Pieces are tried in piece-id order, as before. With `pickup_batch > 1` each piece in the zone is
its own attempt and takes one place of the batch whether it is acquired or not. A success follows
the legacy path (body removed, `Pickup` logged and dispatched, cooldown `pickup_ticks`). A miss:

- leaves the piece a free dynamic body and gives it one impulse of `NUDGE × mass` (0.5 m/s) in the
  floor plane, along the outward normal of the intake edge, so it is not retried in the identical
  pose. The bound is tested: ten ticks later it has moved forward by more than 2 cm and no more
  than 0.5 m/s × 0.1 s;
- sets the cooldown to `pickup_ticks + intake_retry_ticks + recovery_ticks`. If any piece of a
  batch is missed the whole intake takes this longer cooldown;
- logs `Intake miss` with the robot and piece, `delta` 0. No rule trigger is dispatched.

### 3.3 Transfer

Each acquired piece draws `transfer_delay` ticks, added to `equipment.transfer_ticks`. A robot
without an equipment block has a legacy transfer of 0, so the drawn delay is the whole handoff.
`transfer_remaining` counts it down.

### 3.4 Feed jams and shot scatter

One **shot attempt** is one tick on which the legacy feed would release (handoff over, spun up,
fire commanded, cooldown over, a piece held). With `jam_chance` it draws once; on a jam nothing is
released, the piece at the feed stays first in the inventory, and the feed is blocked for
`jam_ticks` (drawn, at least 1) `+ recovery_ticks`. Every lane is blocked: the whole release is
skipped. Lane rotation continues across a jam (the next release leaves from the lane that would
have been next). When `fire_ticks < lanes` several pieces can leave on one tick; that is still
one attempt and one jam draw.

Spin-up: a fire command held through a jam keeps the wheel spun, so the retry comes on the tick
the jam clears. Letting go for longer than `spinup_ticks` means spinning up again, and the release
waits for both. An authored route issues its fire command once on arrival; as with spin-up, a jam
keeps that command alive until the feed clears, so the shot leaves late rather than being lost. If
the waypoint's `wait` ends first, the action is reported missed and the piece stays on board.

Scatter is per released piece. Speed: `launch × (1 + shot_speed_sd × N)`, clamped to
`[0.1 × launch, max(30, launch)]`; with sd ≤ 0.2 and N bounded to ±4.25 the factor stays in
1 ± 0.85, so only the 30 m/s ceiling can bind (for commands above about 25 m/s at the widest
setting, which then piles a little probability at 30). Direction: the exit velocity is turned
about the vertical by `shot_yaw_sd × N`; elevation is unchanged. Both are applied before the
robot's own velocity is added. A non-positive or non-finite commanded speed is left as is. The
legacy `elevation_spread` draw keeps its formula and is unaffected.

### 3.5 Arm: placement

A placement attempt starts when the station task starts (or switches station). It draws
`arm_delay` once, and the arm travel is `arm.ticks + drawn`. An attempt abandoned before it
completes (command released, robot moved out of pose) has consumed its draw. When travel is over
and the placement would seat, `place_success` draws once. On failure:

- the piece leaves the gripper as a free dynamic body at rest at the seat (`station.center`, height
  at least one piece extent) and falls under gravity. A socketed station releases it in the pose it
  was presented in (socket tilt and yaw);
- if the seat is not clear the spot steps back by one piece extent at a time, up to three steps,
  toward the robot (for a socketed station, along the socket's yaw direction). If none of the four spots is clear and
  inside the field, the piece stays in the gripper. In every case it exists exactly once;
- no `Place …` event, no credit, no `Placement` trigger; a `transfer_to` station does not stock
  its source; `Placement failed` is logged with robot and piece;
- the arm is unavailable for `recovery_ticks` (no new placement or climb starts), then may retry.

The dropped piece keeps `last` = the robot and `release` = the robot pose, as a released shot does.
If it falls through a target it gets that target's ordinary `Entry` handling, exactly as any free
piece does; there is no special path.

### 3.6 Arm: climb

Climb travel also uses `arm.ticks + arm_delay`, which slows the lift ramp. When the existing latch
conditions are met, `climb_success` draws once. On a slip the task ends, so the lifting impulses
stop and the robot comes back down under gravity through Rapier; no pose is written. `Climb slip`
is logged and the arm may start a new attempt after `recovery_ticks`. With `recovery_ticks` 0 it
restarts on the next tick; the new attempt starts its lift ramp from the chassis rest height, so
the robot is drawn down before being lifted again. A slip never latches, so it never reaches
`Latch …` or `Climb …` credit. Placement and climb share one arm and one recovery timer.

## 4. Deviations from and additions to the contract

1. **`Climb slip` starts with `Climb `.** FIDELITY_SPEC 2.2 names the event `Climb slip` and also
   says no failure event matches the credit pattern `Climb …`. Read literally those conflict. I
   kept the contract's name. Credit events are `Climb <station id>`, logged with the station's
   points; a consumer must match credit by the full `Climb <station id>` or by delta, never by the
   bare prefix `Climb `. Nothing in this repository
   matches by that prefix today (checked with grep over `src/`, `web/src`, `desktop/src`). A
   season with a station whose id is literally `slip` would be ambiguous; no validation was added
   because that would change validation for existing seasons.
2. **The intake nudge** (0.5 m/s) is not in the contract; the task allowed it. It is bounded and
   documented above.
3. **Recovery after an intake miss** is shown through `pickup_remaining`, not
   `recovery_remaining`. `recovery_remaining` is the arm's timer only.
4. **Jam duration with `jam_ticks` absent** cannot happen (validation requires it whenever
   `jam_chance > 0`); the code falls back to 1 tick rather than panicking.

## 5. Tests

`tests/fidelity_reliability.rs`, 21 tests, every fixture synthetic and labeled so. Every tick of
every test asserts `Game::conserved()`, and every test ends with an audit: the sum of ledger
deltas per side equals the final score, no failure event has a non-zero delta, and no fault.

| Requirement | Test |
|---|---|
| (a) absent, `{}` and every-field-certain replay the 5 bundled seasons | `absent_empty_and_certain_reliability_replay_the_bundled_seasons_exactly` |
| (b) p = 0 never acquires, piece free and nudged | `an_intake_that_always_misses_acquires_nothing_and_leaves_the_piece_free` |
| (b) p = 1 is legacy; p = 0.5 matches its stream and a binomial 99.9% interval | `intake_success_follows_its_stream_and_the_configured_rate` |
| (b) one attempt per piece of a batch | `a_wide_intake_makes_one_attempt_per_piece_of_its_batch` |
| (c) Fixed is exact, with and without equipment; Uniform bounded and equal to the stream | `transfer_delay_shifts_readiness_by_exactly_the_drawn_ticks` |
| (d) jam timeline, inventory, lanes (1 and 3) | `a_jam_blocks_every_lane_for_the_drawn_time_and_keeps_the_piece` |
| (d) jam durations | `jam_durations_follow_their_distribution` |
| (d) spin-up interaction | `spinup_is_kept_through_a_jam_while_fire_is_held_and_paid_again_after_letting_go` |
| (d) route fire command | `a_route_shot_waits_out_a_jam_or_is_missed_when_the_waypoint_moves_on` |
| (e) scatter moments, sd 0 nominal, each field alone | `shot_scatter_matches_the_configured_deviations_and_zero_is_nominal` |
| (f) p = 0 drop, fall, retry | `a_failed_placement_drops_the_piece_at_the_seat_and_the_arm_retries_after_recovery` |
| (f) p = 1 legacy, arm delay | `certain_placement_is_legacy_and_arm_delay_extends_travel_by_the_draw` |
| (f) blocked seat | `a_failed_placement_into_a_blocked_seat_keeps_the_piece_in_the_gripper` |
| (f) partly blocked seat | `a_failed_placement_into_a_partly_blocked_seat_drops_the_piece_beside_it` |
| (f) socketed tube station | `a_failed_socket_placement_frees_the_tube_and_never_credits` |
| (f) `transfer_to` station | `a_failed_handoff_station_does_not_stock_its_source` |
| (g) climb p = 0 and p = 1 | `a_climb_that_always_slips_never_latches_and_the_robot_comes_back_down` |
| (h), (k) six-robot match, every field on every robot | `a_full_uncertain_match_completes_conserves_and_is_deterministic` |
| (i) within one robot | `other_mechanisms_do_not_change_which_intake_attempts_miss` |
| (i) between robots | `another_robots_reliability_does_not_change_this_robots_draws` |
| validation | `invalid_reliability_is_rejected_before_the_engine_runs` |

Plus 3 unit tests in `sim::reliability` (absent fields draw nothing; zero scatter is nominal and
wide scatter is bounded; jam duration is a separate number from the jam decision).

### Commands and results (this machine, release build, December 16, 2026)

```
cargo fmt --all -- --check                                        → clean
cargo clippy --release --locked -p frc-sim --all-targets -- -D warnings → no warnings
cargo test --release --locked -p frc-sim
  unittests src/lib.rs        16 passed
  tests/engine.rs             60 passed (unmodified)
  tests/fidelity_contract.rs   6 passed (unmodified; legacy ledger pins)
  tests/fidelity_physics.rs   33 passed (unmodified)
  tests/fidelity_reliability.rs 21 passed
  reefscape.rs, reference.rs   0 tests (feature-gated, not run here)
target/release/frc-sim schema | cmp - kit/season.schema.json      → identical
```

Desktop and web were not touched, so the workspace build, `npm run build` and vitest were not run
for this stage.

Measured values printed by the tests (seeded, so they repeat exactly):

- Intake at p = 0.5, 300 attempts each: 147 (seed 1), 146 (seed 42), 157 (seed 2026) acquired;
  the derived 99.9% interval is 150 ± 28.5.
- Shot scatter at speed sd 0.05 and yaw sd 0.03 over 1000 shots: speed factor mean 0.99883,
  sd 0.05054; yaw mean −0.00060 rad, sd 0.02986 rad; speed/yaw correlation 0.0085 (bound 0.104).
- Six-robot match, every field on every robot, seeds 42 to 45: 50 intake misses, 19 feed jams,
  5 placement failures, 21 climb slips in total; every match ran to tick 3300 with no fault.

## 6. Known limitations

- Bots are not aware of mechanism state: a bot keeps commanding fire through a jam and may wait at
  a station during arm recovery. That is consistent (the commands simply have no effect until the
  mechanism is ready) but not a modeled driver reaction; driver behavior is the driver stage.
- The arm draw is per started attempt; abandoned attempts consume a draw, so the k-th arm draw is
  the k-th started attempt, not the k-th completed one.
- A dropped piece that cannot be placed anywhere clear stays in the gripper. In practice this needs
  a solid object filling the seat and the three spots behind it.
- A dropped piece can land on the robot's own chassis (tested) and is then carried until it falls.
- The intake nudge is a fixed speed, not a property of a particular intake.
- Changing one robot's reliability still changes later events through physics and bot decisions
  (FIDELITY_SPEC 3); the separation only holds for the draws themselves. Legacy couplings listed
  in the bot/determinism audit (R2 decision-clock reset, R3 piece-id allocation) are unchanged.
- All tests use synthetic fixtures and a closed-form or statistical expectation; nothing has been
  compared with a real mechanism.
