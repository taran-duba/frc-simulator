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
`[0.1 × launch, max(30, launch)]`. The generator's N is at most 3√2 ≈ 4.243 in magnitude, so with
sd ≤ 0.2 the factor stays within 1 ± 0.849 and the lower clamp never binds. The 30 m/s ceiling can
bind for any command above 30 / 1.849 ≈ 16.2 m/s at the widest setting, and it matters in
practice near the top of the range: at a 25 m/s command and sd 0.2 every shot with N > 1 (about
16%) is clamped to 30 m/s, which lowers and narrows the speed distribution there. Commanded speeds
never exceed `profile.launch` ≤ 30 (the bot's `arc`/`ballistic` cap at it), so `max(30, launch)`
is 30 in practice. Direction: the exit velocity is turned
about the vertical by `shot_yaw_sd × N`; elevation is unchanged. Both are applied before the
robot's own velocity is added. A non-positive or non-finite commanded speed is left as is. The
legacy `elevation_spread` draw keeps its formula and is unaffected.

### 3.5 Arm: placement

A placement attempt starts when the station task starts (or switches station). It draws
`arm_delay` once, and the arm travel is `arm.ticks + drawn`. An attempt abandoned before it
completes (command released, robot moved out of pose) has consumed its draw. When travel is over
and the placement would seat, `place_success` draws once. On failure:

- the piece leaves the gripper as a free dynamic body at rest at the seat (`station.center`, height
  at least one piece extent plus 1 mm) and falls under gravity. The 1 mm matters for a seat at
  floor level (centre at one piece radius, the natural way to author a piece resting on the
  carpet): the clearance test counts a sphere that only touches the carpet as overlapping it, so
  before the final-review fix sim-1 every spot of such a seat was rejected and the piece stayed in
  the gripper, turning each failure into a time-only retry. A socketed station releases it in the pose it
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
stop and the robot comes back down under gravity alone through Rapier; no pose is written.
`Climb slip` is logged and the arm may start a new attempt after `recovery_ticks` and once the
robot is back on a fixed surface facing up (`Physics::supported`, the drive's own support test).
So the next attempt lifts from where the robot landed. Before the final-review fix sim-4, with
`recovery_ticks` 0 the next attempt started on the next tick with its goal at chassis rest height,
and the climb controller pulled the robot down at about 0.38 m/s per tick (3.8 g, faster than free
fall). A slip never latches, so it never reaches `Latch …` or `Climb …` credit. Placement and climb
share one arm and one recovery timer. `recovery_remaining` in the snapshot shows the timer only,
not the wait for landing.

## 4. Deviations from and additions to the contract

1. **`Climb slip` starts with `Climb `.** FIDELITY_SPEC 2.2 names the event `Climb slip` and also
   says no failure event matches the credit pattern `Climb …`. Read literally those conflict. I
   kept the contract's name. Credit events are `Climb <station id>`, logged with the station's
   points; a consumer must match credit by the full `Climb <station id>` or by delta, never by the
   bare prefix `Climb ` alone. Two consumers in this repository do match by that prefix or first
   word, and both are safe only because they first require `delta > 0`: `web/metrics.ts`
   (`credit` regex, `Climbs`, `Rule-assigned climbs`) and the `split_whitespace` test helper in
   `desktop/src/experiment.rs`. `Climb slip` always has delta 0, so neither counts it. (The
   earlier version of this note said nothing matched by the prefix; that was wrong, corrected in
   review.) A season with a station whose id is literally `slip` would be ambiguous; no validation
   was added because that would change validation for existing seasons.
2. **The intake nudge** (0.5 m/s) is not in the contract; the task allowed it. It is bounded and
   documented above.
3. **Recovery after an intake miss** is shown through `pickup_remaining`, not
   `recovery_remaining`. `recovery_remaining` is the arm's timer only.
4. **A climb slips at the top of the lift.** The `climb_success` draw is made when the existing
   latch conditions are met, after the lift, so a slipping robot is lifted and then falls. The
   contract table said "the robot stays on the floor"; FIDELITY_SPEC 2.2 now states the intended
   behavior (final-review fix sim-4). Drawing at the start of the attempt instead would have
   changed every existing climb-reliability replay and the existing slip test.
5. **`Normal` variations are clamped, not truncated** (final-review fix sim-3, wording only): a
   draw beyond a bound returns that bound, so bounds within about two sd of the mean put a share
   of draws exactly on the bound, and asymmetric bounds shift the mean drawn (Normal{10, 10, 0, 30}:
   16% of draws at 0, mean 10.69). FIDELITY_SPEC 2.2, the `Variation` doc comment and the schema
   now say clamped. The sampling itself is unchanged so every recorded draw replays.
6. **Jam duration with `jam_ticks` absent** cannot happen (validation requires it whenever
   `jam_chance > 0`); the code falls back to 1 tick rather than panicking.

## 5. Tests

`tests/fidelity_reliability.rs`, 25 tests (21 from the implementation, 4 added in review), every
fixture synthetic and labeled so. Every tick of every test that steps the engine asserts
`Game::conserved()`, and every such test ends with an audit: the sum of ledger deltas per side
equals the final score, no failure event has a non-zero delta, and no fault. (The validation test
never steps the engine.)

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
| (a) failure-only fields with no failure chance replay the 5 bundled seasons (review) | `failure_only_settings_without_a_failure_chance_change_nothing` |
| (f) k-th placement outcome is the k-th PLACE draw; exact attempt ticks (review) | `placement_attempts_follow_the_place_stream` |
| (g) k-th climb outcome is the k-th CLIMB draw; arm_delay and recovery spacing (review) | `climb_attempts_follow_the_climb_stream_and_arm_delay_slows_the_lift` |
| (g) assessed climb: slip never latches or is credited; p = 1 legacy (review) | `an_assessed_climb_that_slips_is_never_latched_or_credited` |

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
  tests/fidelity_reliability.rs 21 passed (25 after review, see section 7)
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
  a solid object filling the seat and the three spots behind it, or a spot outside the field.
  (Before the final-review fix sim-1 a seat at floor level also did, see section 3.5.)
- A dropped piece can land on the robot's own chassis (tested) and is then carried until it falls.
- The intake nudge is a fixed speed, not a property of a particular intake.
- Changing one robot's reliability still changes later events through physics and bot decisions
  (FIDELITY_SPEC 3); the separation only holds for the draws themselves. Legacy couplings listed
  in the bot/determinism audit (R2 decision-clock reset, R3 piece-id allocation) are unchanged.
- All tests use synthetic fixtures and a closed-form or statistical expectation; nothing has been
  compared with a real mechanism.
- Preloaded pieces are not acquired by an intake attempt, so they draw no `transfer_delay`.
- Pre-existing (legacy, unchanged): when `fire_ticks < lanes`, several pieces leave on one tick
  and only the first one's handoff timer is checked. With `transfer_delay` the pieces behind it
  could have later ready ticks than the first, so such a burst could release a piece whose own
  drawn handoff was not over. **Fixed by the sim-polish stage for robots with
  `transfer_delay` only** (docs/fidelity/sim-polish.md section 1): the burst stops at the first
  piece still in its handoff, which then leaves on the tick its handoff ends (a new shot attempt,
  so with `jam_chance` it draws again). Robots without `transfer_delay` keep the legacy burst,
  pinned with the pre-fix engine in `tests/fidelity_polish.rs`.

## 7. Adversarial review

An independent review of commits b91b74f and 607c60d re-read every changed line against FIDELITY_SPEC
2.2 and 3 and the stage requirements, and re-ran the verification commands. Findings:

- Engine: no correctness, determinism or legacy-behavior defect found. Absent fields draw
  nothing; the legacy arithmetic paths are unchanged (`travel = arm.ticks + 0`, the exit velocity
  `drift + aim * v` with the unchanged `launch`); no existing test was modified (`git diff
  864a1a1..HEAD --stat` touches only the six files listed in section 2). Each draw uses its own
  stream, and the second number of an attempt (`n | 1 << 31`) is independent of the first, also
  through `random::normal`'s sub-streams (`stream ^ (k << 16)`).
- Docs corrected: the ceiling statement in 3.4 (it can bind above about 16.2 m/s, not 25), the
  `Climb ` prefix claim in 4.1 (two consumers do match by it, both gated on a positive delta).
- Coverage added (4 tests, section 5): failure-only settings with no chance configured change
  nothing; the k-th placement and climb outcomes follow the PLACE and CLIMB streams with exact or
  bounded attempt timing; an assessed climb that slips is never latched or credited.
- Limitations added in 6: preloads draw no handoff delay; the legacy same-tick multi-lane burst
  checks only the first piece's handoff (since fixed for `transfer_delay` robots, see 6).

Commands run in review (release build, this machine):

```
cargo fmt --all -- --check                                              → clean
cargo clippy --release --locked -p frc-sim --all-targets -j 3 -- -D warnings → no warnings
cargo test --release --locked -p frc-sim -j 3
  unittests src/lib.rs 16, engine 60, fidelity_contract 6, fidelity_physics 33,
  fidelity_reliability 25 passed; reefscape and reference 0 (feature-gated); 0 failures
target/release/frc-sim schema | cmp - kit/season.schema.json            → identical
cargo test ... --test fidelity_reliability -- --nocapture               → printed values in
  section 5 reproduced exactly (147/146/157; 0.99883/0.05054; -0.00060/0.02986; 0.0085;
  [50, 19, 5, 21])
```

`web/attribution.test.ts` reads the engine source with regexes for `Pickup`, `Release`,
`Place {}`, `Climb {}` and `Latch {}`; all still match. vitest was not run (web/ untouched, no
node_modules in this worktree).
