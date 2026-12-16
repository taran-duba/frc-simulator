# Drivetrain physics stage · notes

Stage `drivetrain-physics`, branch `fidelity/sim`, on top of contract commit 567d36f.
Everything here is opt-in. Nothing in this document is a claim of real-world accuracy: every
fixture is synthetic and every number is a simulation measurement against a closed form.

Resumed work: an earlier engineer left an uncommitted draft (force model, contact hook, delay
lines, spin-up, damping and most tests). It was reviewed and kept, with four changes described in
section 4: the friction compensation was made lag-free, the available force now depends on the
speed along the commanded change, commands are capped at the speed the drivetrain can reach, and
one wrong test expectation was corrected.

Review pass: an adversarial review of commit 5eb7ae0 re-ran everything and found three defects
and one validation gap, all fixed here and listed in section 8. Where this document describes
behavior, it describes the code after those fixes.

## 1. What was built

1. **Force-limited drivetrain** for robots with `robot.drivetrain` (FIDELITY_SPEC 2.1): force
   line or fitted curve, traction cap, brake limit, yaw acceleration, command delays, mass and
   payload awareness, and removal of the chassis skid friction so the net response equals the
   model.
2. **Piece damping** (2.5): `piece.angular_damping` and `piece.linear_damping`, applied where
   piece bodies are created.
3. **Shooter spin-up** (2.2): `equipment.spinup_ticks`, with the remaining wait in the snapshot.
4. **Analytical tests** in `tests/fidelity_physics.rs` (33 tests) and 5 unit tests in
   `sim::drivetrain`.
5. **An audit of the approximations that remain** (section 6), each checked against the code and,
   where practical, pinned by a characterization test.

Robots, pieces and seasons without the new fields execute the unchanged legacy arithmetic and the
unchanged Rapier pipeline call with no hooks. `tests/engine.rs` (60 tests) and
`tests/fidelity_contract.rs` (6 tests, legacy ledger pins) pass unmodified.

## 2. Files and public interfaces

| File | Change |
|---|---|
| `src/sim/drivetrain.rs` (new) | The response model as pure functions, the spin-up state, and three small `Game` helpers |
| `src/physics.rs` | `Traction` state per force-model robot, `Frictionless` contact hook, force branch in `Physics::drive`, piece damping in `Physics::ball`, delay bookkeeping in `Physics::step` |
| `src/sim.rs` | `Driver.spin`; `RobotState.spinup_remaining`; spin-up gate in `actuate()`; two lines in the step loop (`load_drivetrain`, `coast`); one line in the route controller (see 3.6) |
| `src/model.rs` | One validation rule in `Drivetrain::valid` (section 4, item 6). No type change |
| `tests/fidelity_physics.rs` (new) | Analytical and characterization tests |

No change to the model types, the schema (`frc-sim schema` is byte-identical to
`kit/season.schema.json`), `tools/convert.py`, `desktop/` or `web/`. No new dependency.

Public (`frc_sim::sim::drivetrain`):

```rust
pub const GRAVITY: f32 = 9.81;
pub const LEGACY_YAW_ACCEL: f32 = 12.;
pub fn curve(points: &[[f32; 2]], speed: f32) -> f32;            // interpolate, clamp at ends
pub fn drive_accel(d: &Drivetrain, speed: f32, mass: f32) -> f32; // F(v)/m or curve × ref/m
pub fn reachable_speed(d: &Drivetrain) -> Option<f32>;            // where force runs out
pub fn brake_accel(d: &Drivetrain, mass: f32) -> f32;             // brake_decel or a(0)
pub fn traction_accel(grip: f32, surface_grip: f32) -> f32;       // grip × surface_grip × g
pub fn limit(d: &Drivetrain, grip: f32, surface_grip: f32, speed: f32, mass: f32,
             braking: bool) -> f32;                               // the applied limit, m/s²
pub fn step(d: &Drivetrain, grip: f32, surface_grip: f32, along: f32, mass: f32,
            dt: f32) -> f32;                                      // velocity change per tick, m/s
pub fn yaw_accel(d: &Drivetrain) -> f32;                          // yaw_accel or 12
```

`Game::drive_mass(i) -> f32`: chassis mass plus held pieces, kg.
`RobotState.spinup_remaining: Option<u32>`: ticks a fire command issued now would wait. It is
`None` and not serialized for robots without `spinup_ticks`, so existing snapshots are unchanged.
`Physics::drive` keeps its signature. Crate-internal: `Physics::set_payload`, `Physics::halt`
(disable: drop delayed commands, zero command), `Game::load_drivetrain`, `Game::coast`,
`Driver.spin` (`drivetrain::Spinup` with `command`, `remaining`, `waiting`). Added by the
final-review fixes: `Physics::supported` (the drive's floor-support test, factored out so the
climb-slip landing check uses the same rule) and the private `Physics::slope_gravity`
(section 3.3).

## 3. Model

### 3.1 Per tick, for a force-model robot

The existing gate is kept: the drive acts only when a fixed surface with normal z > 0.5 was in
contact after the previous step and the chassis up vector is at least 0.55. Then:

1. The translation command (field-frame velocity) and the turn command leave their FIFO delay
   lines.
2. The commanded velocity is capped at `min(profile.speed, reachable_speed)`.
3. `dv = target − v` (planar). Let `u` be the robot's planar speed along `dv`.
   - `u ≥ 0`: limit = `min(a(u), grip × surface_grip × 9.81)`, with `a(u) = F(u)/m` or
     `curve(u) × reference_mass/m`.
   - `u < 0` (the change opposes the motion): limit = `min(brake_decel or a(0), traction)`,
     for as long as it takes to shed `|u|`. If that is less than the tick, the rest of the tick
     speeds up from rest at `min(a(0), traction)`. The brake limit therefore never accelerates
     the robot (`drivetrain::step`).
   - `dv` is capped at that velocity step and applied as an impulse.
4. The yaw rate slews toward the clamped command at `yaw_accel` (default 12 rad/s²).

`m` is `profile.mass` plus the mass of every held piece. `profile.accel` is not read.
Humans, authored routes, bots, placement braking and disabled robots all reach this through the
single `Physics::drive` call.

### 3.2 Friction compensation

The chassis collider keeps friction 0.06 with the Min rule, as before. For a force-model robot
the collider is flagged `MODIFY_SOLVER_CONTACTS` and a `PhysicsHooks` implementation
(`physics::Frictionless`) sets the friction of its solver contacts to zero when the contact is
with a fixed surface whose normal z > 0.5 and the chassis is upright (up z ≥ 0.55). That is the
drive gate's own test. Contacts with walls, pieces and other robots keep their friction.

Why it is exact: Rapier computes the contacts a step will solve at the end of the previous step,
from the poses and manifolds that `Physics::drive` reads before that step. The hook and the gate
therefore decide on identical data, and the friction is absent on exactly the ticks the drive can
act. The drivetrain servo is then the only horizontal force between the robot and the floor, for
translation and for yaw (Rapier applies friction per contact point, which is what cost legacy
robots about 2.5 rad/s² of yaw acceleration).

The draft keyed the hook on "the drive acted this tick". Measured, that lagged one tick because
of the contact timing above: the first driven tick after an undriven one still paid friction
(0.0118 m/s was lost on the landing tick of a match start). The gate-based test removed the lag:
from a match start the realized speed is `a (n − 1) DT` to five digits.

Legacy worlds (no robot with `drivetrain`) pass `&()` as hooks, exactly as before, and no
collider carries the hook flag.

Proof: `constant_force_gives_linear_velocity_time_to_speed_and_distance` (v within 0.01% of
`a t`), `yaw_acceleration_time_and_angle` (rate within 0.01% of `α t`),
`legacy_acceleration_is_unchanged_and_migration_removes_the_skid_deficit` (legacy 4 − 0.589,
migrated 4.000 m/s²), `approximation_legacy_braking_and_yaw_include_the_chassis_skid` (legacy net
yaw 9.47 rad/s², force model 12.00).

### 3.3 Zero command and coasting (decision)

Because its floor contact has no friction, a force-model robot is always under servo control:

- A zero command is an active stop at the brake limit (brake mode). Stopping distance is
  `v²/(2a)`. It then holds position with no creep, on level ground and on a slope (final-review
  fix sim-2): on a support whose normal is tilted, the drive also supplies, within the same
  per-tick limit, the change that cancels the in-plane part of gravity during the step. That
  part is applied as a force through the step (integrated with gravity in each solver substep,
  `Physics::slope_gravity`); an impulse at the start of the step moved the robot uphill on the
  substeps before gravity caught up. A robot holds a slope when its standstill drive force and
  traction exceed `g sin θ`. While the robot still moves, the hold shares the brake limit: a
  robot sliding downhill sheds speed at about `brake_decel − g sin θ`, so with `brake_decel`
  below `g sin θ` it cannot stop on the slope and speeds up downhill at about
  `g sin θ − brake_decel` until it leaves it (measured on the synthetic 0.2 rad ramp with
  `brake_decel` 0.97 m/s²: 0.99 m/s², analytic 0.97; the same before the fix). A robot that is
  at rest (for example one that coasted to a stop going uphill) holds on its standstill force
  even with such a weak brake (the brake-then-drive split inside one tick in
  `drivetrain::step`). Driving up or down a slope changes the net acceleration by `g sin θ`, as
  it did before the fix. On level ground (support normal within about 0.06° of vertical) the
  term is exactly zero and nothing changes: the six bundled synthetic seasons (all level), with
  every robot given one of three force models (`max_force` 312; 312 with `yaw_accel` 2; 400
  with `brake_decel` 8 and 5-tick delays), gave `smoke --seed 42` event ledgers byte-identical
  to the pre-fix engine once the heading-loop fix sim-5 was compiled out of a scratch copy. Before the fix a robot on an 11.5° ramp crept 0.13 m in 10 s whatever its
  brake. Tests: `a_force_model_robot_holds_on_a_slope_within_its_force_and_traction` and
  `a_force_model_robot_sliding_downhill_needs_a_brake_above_g_sin_theta_to_stop`
  (tests/fidelity_review.rs).
- In `Coast` phases a force-model robot that is not latched to a climb receives a zero command
  through the same drive call (`Game::coast`, `Physics::halt`), so a disabled robot stops at its
  brake limit: 1.21 m from 3.5 m/s at 5 m/s². Commands still inside its response delay are
  dropped, so the stop starts on the first disabled tick. There is no separate coast-mode
  parameter in the contract; a robot that should roll further when disabled needs a lower
  `brake_decel`, which also changes its commanded braking.
- Legacy robots are untouched: in a `Coast` phase they still slide on the 0.06 skid, 10.37 m from
  3.49 m/s (`disabled_force_model_robot_brakes_and_legacy_robot_still_slides`).
- Ticks with no drive call (a climb in progress) feed a zero into the delay lines, so the delay
  stays a delay in time. The climb controller applies its own servo on those ticks.

### 3.4 Response delays

`response_ticks` and `yaw_response_ticks` are independent pure FIFO delays of the commanded
field-frame velocity and of the turn command. They are per robot, hold zeros before the match
(a fresh `Physics` per `Game`), contain no randomness, and age on every tick whether or not the
wheels have support. Releasing the stick is delayed as well.

One exception, added in review: disabling a robot (a `Coast` phase) empties both lines. A
disabled robot does not act on what it was told before the buzzer. When it is enabled again the
delay is the full `response_ticks` again
(`a_disabled_robot_drops_commands_still_in_its_response_delay`).

### 3.5 Piece damping

`Physics::ball` now sets `angular_damping(p.angular_damping.unwrap_or(1.2))` and
`linear_damping(p.linear_damping.unwrap_or(0.))`. Every piece creation path (field spawn, launch,
source feed, target return, station removal) goes through this function, and multi-type seasons get their own
values per type. Rapier 0.23 applies damping once per step as `v ← v / (1 + c DT)`
(`RigidBodyVelocity::apply_damping` in `VelocitySolver::writeback_bodies`). Linear damping acts
on all three axes, including the fall.

### 3.6 Shooter spin-up

`equipment.spinup_ticks = N` (absent or 0: today's behavior). A fire command is a tick on which
`actuate()` receives `cmd.fire` for a robot that can fire.

- From idle, a command on tick `t` makes the first release possible on tick `t + N`. Releases
  after that keep the `fire_ticks` cadence.
- The shooter is idle before its first command and again once more than `N` ticks have passed
  since the last one. A pause of `N` ticks or fewer costs nothing.
- The count runs from the first command even if the command flickers inside that window.
- An authored `Fire` waypoint issues one command on arrival. With spin-up it keeps commanding
  until the spin-up completes, so the shot leaves `N` ticks later, once. The waypoint `wait`
  must be at least `N` or the route moves on and records a miss. The hold expires with the
  spin-up it belongs to (`Spinup::waiting`), so an abandoned spin-up cannot trigger a later
  waypoint.
- Aim assist withholds the fire command while it turns the robot, so for assisted humans and for
  bots the spin-up starts once aligned. A robot that pre-spins its shooter in reality should be
  given a small or zero `spinup_ticks`. Turret bots command fire continuously while holding
  pieces, so they pay it once per burst.

## 4. Deviations from and additions to the contract

Sections 1–7 of the spec were not edited. The lead should decide whether to fold these into
section 12.

1. **Payload-aware mass (addition, requested by the stage brief).** `m` in `a = F/m` is
   `profile.mass` plus the mass of held pieces. The rigid body keeps the chassis mass, so held
   pieces change acceleration only (see section 6).
2. **Speed along the commanded change (deviation).** The contract says `v` in `a(v)` is the
   current planar speed. The engine uses the robot's speed along the commanded velocity change,
   floored at zero. On a straight line the two are identical, so every closed form in the
   contract holds unchanged. They differ when the command steers. With total speed, a robot near
   its free speed has almost no force left to change direction, although turning the velocity
   vector at constant speed needs tyre grip rather than motor power, and the authority jumps to
   the full brake limit as soon as the change opposes the motion by any amount. Measured case in
   `steering_keeps_authority_at_free_speed_and_never_exceeds_it`: at 90% of free speed a steering
   demand gets 4.1 m/s² where the total-speed reading leaves 0.5 m/s².
   Remaining simplification: lateral authority is `a(u)`, not the traction limit a real swerve
   module would reach.
3. **Commands capped at the reachable speed (addition).** If `profile.speed` exceeds
   `free_speed`, or the speed where a fitted curve reaches zero and stays there, the command is
   capped at that speed. Straight-line behavior is unchanged (the robot could not exceed it
   anyway). Without the cap, deviation 2 would let a diagonal command hold a speed above the
   free speed.
4. **Disabled force-model robots brake** (decision asked for by the brief, section 3.3).
5. **`max_force` with `accel_curve`.** The contract requires `max_force` always; when a curve is
   present it is not read. Not changed, only noted.
6. **One validation rule added (contract rule was missing).** `Drivetrain::valid` now rejects
   an `accel_curve` whose first point (standstill) has zero acceleration. The contract only says
   `accel ≥ 0`; such a curve describes a robot that can never start and, with `brake_decel`
   absent, never stop on its frictionless floor contact. Zero acceleration at any later point
   stays valid. Test: `a_curve_without_standstill_acceleration_is_rejected`. No schema change.
7. **Braking ends at zero speed (clarification).** The contract gives one limit per tick. Applied
   literally, the tick in which a braking change passes through zero speed, and any start from a
   standstill whose residual velocity points against the command, would move the robot at
   `brake_decel`. The engine splits that tick (section 3.1). Straight-line closed forms are
   unchanged.
8. **Disabling empties the delay lines (addition).** See 3.4. The contract calls the delay pure;
   this is the one place a queued command is discarded.

Draft test fix: in `spinup_delays_the_first_release_only_and_reapplies_after_idling` the draft
expected the no-spin-up releases at `[0, 25, 80, …]`. With fire held through tick 59 and a
25-tick interval the third release is at 50. The expectation was wrong, not the engine; it is now
`[0, 25, 50, 80, 105, 137]`, derived in the comment.

Touches outside the nominal ownership of `src/sim.rs` (Driver, `actuate`, `Game::new`, helpers),
each minimal: the `RobotState.spinup_remaining` field and its line in `snapshot()`; two lines in
the step loop; one condition in the route controller (`cmd.fire = … || d.spin.waiting`).

## 5. Tests

`tests/fidelity_physics.rs`. Scenario: a synthetic 40 m × 20 m empty floor derived from
`seasons/range.json` (obstacle and pieces removed), one human-driven robot, constant `Input`,
50 ticks of settling first. Expectations are closed forms written in the comments.

Tolerances and why. The engine is semi-implicit Euler at DT = 0.01 s: under constant
acceleration velocity is exact and distance leads the continuous form by `a t DT/2`. So
velocities and rates are held to 0.5%, tick counts to ±1, distances and angles to 2% (3% for
braking) against the continuous form and to 0.5% once the stated `DT/2` term is included.
Exponential approaches are held to 2% (Euler replaces `exp(−t/τ)` by `(1 − DT/τ)^n`).

| Brief | Test | Closed form | Measured |
|---|---|---|---|
| a | `constant_force_gives_linear_velocity_time_to_speed_and_distance` | `v = (F/m) t`; reach `v` at `v/a` after `v²/(2a)` | v(1.00) 2.99997 vs 3; distance 2.0708 vs 2.0533 m (+0.85%, the Euler lead); top speed 3.50000 |
| b | `linear_force_drop_follows_the_exponential_approach` | `v = v_f (1 − e^(−t/τ))`, `τ = m v_f/F` | v(0.5) 2.065 vs 2.055 (+0.5%); asymptote 3.99999 vs 4 |
| c | `mass_halves_acceleration_until_traction_binds` | `a = F/m`; cap `grip × surface_grip × g` | 5.0001 and 2.4999 m/s², ratio 2.0001; cap 7.84796 vs 7.848 at 50 and 100 kg |
| d | `fitted_curve_is_reproduced_and_scaled_by_reference_mass`, `a_curve_that_reaches_zero_caps_the_top_speed` | piecewise exponential solution of `dv/dt = s·curve(v)`; `v_100(2t) = v_50(t)` | within 0.6% in every segment and the clamped tail |
| e | `stopping_distance_follows_brake_decel_and_traction` | `v²/(2a)` in `v/a`; `a` = brake_decel, F/m, or the traction cap | 1.5138 vs 1.5313 m at 4 m/s² (−1.1%; 1.5138 with the `v DT/2` term); same for 5.0, 0.5 g and 0.6 g |
| e | `braking_stops_at_zero_and_never_accelerates_the_robot` | brake 25 m/s², drive 2 m/s²: first tick from rest gains `(F/m) DT` in 8 directions; reversal `v0 − b t` then `−(F/m)(t − v0/b)` | 0.0200 m/s in every direction (was 0.25 toward +X before the fix); reversal within 2 mm/s on all 60 ticks |
| f | `held_pieces_slow_acceleration` | `F/(m + N m_piece)` | 4.0001, 3.4667, 3.0588 m/s² for 0, 2, 4 pieces of 4 kg; restored after emptying |
| g | `response_delays_shift_onset_by_exactly_their_ticks` | same trace shifted by N | onset at ticks 7 and 4 exactly; shifted traces equal within 1e-4 |
| g | `a_disabled_robot_drops_commands_still_in_its_response_delay` | 50-tick delay, disabled at 2 m/s: no speed gain, stop in `v²/(2a)`; re-enabled motion after exactly 50 ticks | 0.4900 m vs 0.5000 (0.4900 with the `v DT/2` term); before the fix the robot kept accelerating to 3.5 m/s and travelled 3 m |
| h | `yaw_acceleration_time_and_angle` | rate `α t`, reach at `ω/α`, angle `ω²/(2α)` | rates exact to 1e-5; angle 3.150 vs 3.125 rad (+0.8%, the Euler lead) |
| i | `legacy_acceleration_is_unchanged_and_migration_removes_the_skid_deficit` | legacy `accel − 0.06 g`, mass-independent; migrated `accel` | legacy unchanged and equal across 35/65 kg; migrated 4.0001; legacy ignores `surface_grip` bit for bit |
| i | `a_legacy_robot_is_bit_identical_beside_a_force_model_robot` | a legacy robot's pose trace does not depend on the model of a robot 20 m away | 600 ticks of position, velocity and rotation equal bit for bit |
| j | `a_wall_stops_a_force_model_robot`, `the_robot_that_can_push_harder_wins_a_head_on_push` | direction only | stops at the perimeter without tipping or creeping; heavier wins at the traction limit, stronger wins below it |
| k | `piece_linear_damping_decays_free_flight_speed_as_rapier_predicts`, `piece_angular_damping_shortens_roll_out_monotonically`, `rolling_speed_decays_at_two_sevenths_of_the_angular_damping`, `piece_damping_defaults_are_identical_to_legacy` | per tick `q = 1/(1 + c DT)`; rolling `dv/dt = −(2/7) c v` | decay 0.88277 vs 0.88277; rolling 0.7097 vs 0.7097 per second at c = 1.2; stating 1.2 and 0 reproduces the legacy ledger exactly |
| l | `spinup_delays_the_first_release_only_and_reapplies_after_idling`, `route_fire_waits_for_spinup_and_releases_once` | first release at `t + N` | `[30, 55, 80, 105, 167, 192]` against `[0, 25, 50, 80, 105, 137]` |
| l | `spinup_is_idle_after_exactly_spinup_ticks_without_a_command` | N = 30: 29 ticks without a command keep it spinning, 30 make it idle | resumed at 70: `[30, 70, 95, 120]`; resumed at 71: `[30, 101, 126]` |
| m | `force_model_matches_are_deterministic_and_conserve_pieces` | identical ledger and snapshot | one-robot range and a synthetic 2 v 2 with four different drivetrains: equal on repeat for seeds 42 and 7, different between seeds, `conserved()` on every tick |
| n | `bot_with_force_model_completes_a_cycle_on_the_range` | functional | Pickup 63, Release 240, Entry 312, score 3–0 with delays, damping and a 30-tick spin-up |

Additional: `differential_force_model_drives_only_along_its_heading`,
`steering_keeps_authority_at_free_speed_and_never_exceeds_it`,
`force_model_robot_places_and_climbs_like_a_legacy_robot`,
`disabled_force_model_robot_brakes_and_legacy_robot_still_slides`,
`a_curve_without_standstill_acceleration_is_rejected`, and four `approximation_*`
characterization tests (section 6).

Residuals with a physical explanation:

- Distances lead by `a t DT/2` and braking trails by `v DT/2` (integrator order).
- The first commanded tick of a match is lost to the support gate
  (`approximation_first_tick_of_a_match_has_no_floor_support`): `v_n = a (n − 1) DT`.
- Rolling decay at c = 3 is 1.3% slow: Rapier's implicit factor `1/(1 + c DT)` is `e^(−c DT)`
  only to first order.

### Commands and results (this machine, release build)

```
cargo fmt --all -- --check                                              ok
cargo clippy --release --locked -p frc-sim --all-targets -- -D warnings ok, no warnings
cargo test --release --locked -p frc-sim
  unit (lib)            13 passed (5 in sim::drivetrain)
  tests/engine.rs       60 passed, file unmodified
  tests/fidelity_contract.rs  6 passed, file unmodified
  tests/fidelity_physics.rs  33 passed
  tests/reefscape.rs, tests/reference.rs  0 run
target/release/frc-sim schema | cmp - kit/season.schema.json            identical
target/release/frc-sim validate-season / smoke on seasons/range.json    Pickup 63, Release 215, Entry 290, 3 points (unchanged)
```

Not run: `tests/reference.rs` and `tests/reefscape.rs` are gated behind the `reference` and
`reefscape` features and need the official packages under `work/`, which are not on this
machine. `tests/cli.sh` needs the same files; its schema, validate and range smoke steps were run
by hand. The desktop crate was not built or tested (no file under `desktop/` changed). In review
it was type-checked only: `cargo check --release --locked -p desktop` passes when an empty
placeholder `dist/` stands in for the frontend build, which is not on this machine. Legacy
REBUILT and REEFSCAPE replays therefore rest on the code path argument above and on the pinned
synthetic ledgers, not on a rerun.

All commands in the block above were re-run in the review pass on the fixed code, with the
results shown.

Step rate, synthetic 2 v 2, 20 matches of 1500 ticks, one thread, two alternating runs:
28,479 and 28,210 ticks/s with legacy robots, 27,052 and 28,992 with force-model robots. No
difference outside run-to-run noise. This is not the release benchmark.

## 6. Approximations that remain

Checked against the code at this commit. "Test" names a characterization test in
`tests/fidelity_physics.rs` that pins the stated behavior.

| What | Where | Effect on engineering decisions | Calibratable now? |
|---|---|---|---|
| Piece restitution and friction are combined with a hardcoded partner. Rapier's default Average rule against the floor's restitution 0 makes the effective coefficient `bounce/2`: rebound is `(bounce/2)²` of the drop (0.0257 m measured vs 0.0256 for bounce 0.3 dropped 1.14 m). Piece on piece uses the full value. Piece on robot friction is `min(0.06, friction)` | `Physics::ball`, `Physics::block`, `Physics::robot` | Bounce-outs and rebounds off the floor are a quarter of what the number suggests. Pieces slide off a chassis easily | Indirectly: set `bounce` to twice the measured floor coefficient (up to 1.0, so at most 0.5 effective). Left alone because a per-piece combine rule also changes robot, wall and block contacts. Test: `approximation_piece_rebound_uses_half_the_configured_bounce` |
| Launch is an instantaneous velocity assignment: no spin, no drag by default, no recoil, no dependence on piece mass | `Game::actuate` | Range and arc are ideal ballistics. Backspin lift and drag losses are absent | Partly: `piece.linear_damping` is a lumped drag (also damps the fall). Shot scatter and jams belong to the reliability stage. Spin is not modeled |
| Shooter spin-up is a fixed wait, not a wheel-speed state: no speed sag between shots, no partial-speed shot | `drivetrain::Spinup` | First-shot latency is represented, shot-to-shot recovery is not (it is inside `fire_ticks`) | Yes: `equipment.spinup_ticks` |
| Intake is an instantaneous capture volume: a free piece inside the box in front of the intake edge is taken on that tick whatever its speed, and its momentum disappears | `Game::actuate` (intake branch) | Intake success at speed and bounce-outs are not represented | Timing only (`pickup_ticks`, `transfer_ticks`). Success probability belongs to the reliability stage |
| The drive impulse acts at the centre of mass: no pitch or roll moment from accelerating or braking. Measured: a robot with its centre of mass 1.25 m high on a 0.55 m base accelerates at 20 m/s² with up z = 1.000000, where the static limit is 2.2 m/s² | `Physics::drive` | Tip risk from hard acceleration or braking with a high centre of mass is not shown. Tipping still happens through contacts | No. Left alone: applying the force at the floor changes legacy-like behavior broadly and needs a wheelbase model. Test: `approximation_drive_force_produces_no_pitch_moment` |
| Yaw is a kinematic slew of the angular velocity: independent of inertia, mass, grip and of how much traction translation is using | `Physics::drive` | Turning never costs acceleration, and a heavy or wide robot turns as fast as a light one unless told otherwise | Yes for the rate of change: `drivetrain.yaw_accel`. Legacy robots keep 12 rad/s² minus a footprint-dependent friction loss (9.47 measured on the range robot). Test: `approximation_legacy_braking_and_yaw_include_the_chassis_skid` |
| Traction is one acceleration cap `grip × surface_grip × g`: independent of normal load, weight transfer and slope (on a slope the cap is not reduced by `cos θ`, and it also covers the gravity hold of section 3.3), shared by drive and brake, not shared with yaw | `drivetrain::limit` | Friction-circle effects in combined turning and braking are absent | Yes for the level: `profile.grip`, `season.surface_grip` |
| Steering authority follows the same two limits as a straight line, applied along the velocity change: the brake limit while the change sheds speed (its sideways component included), `a(u)` while it adds speed. Neither is a tyre-grip model beyond the shared traction cap | `Physics::drive`, `drivetrain::step` | With `brake_decel` well above `F/m`, the first half of a sharp turn redirects the velocity faster than the drive force alone could; with it absent, direction changes at speed are somewhat slower than a traction-limited swerve | Follows `brake_decel`, `max_force`/curve and the traction cap. See deviation 2 |
| The chassis is one rounded box of the full profile size: no wheels, suspension, ground clearance or bumper compliance | `Physics::robot` | Bump and ramp crossing depends on the box edge radius (35 mm), not on wheel size | No. Left alone (a compound chassis breaks the single-collider assumption in the drive gate and contact rules) |
| Held pieces affect acceleration only. They add no inertia against collisions, no normal load for traction, and do not move the centre of mass | `Game::drive_mass`, `Physics::set_payload` | A full hopper accelerates slower, but is not harder to push and does not change tip behavior. In a stalled push the force is `F·m/(m + payload)` | Acceleration: automatic from `piece.mass`. The rest: no |
| Legacy robots in `Coast` phases slide on the 0.06 skid: 10.37 m from 3.49 m/s | step loop, chassis friction | End-of-phase positions of legacy robots drift far | Opt in to `drivetrain`: a disabled force-model robot stops at its brake limit. Test: `disabled_force_model_robot_brakes_and_legacy_robot_still_slides` |
| Legacy braking is the acceleration cap plus 0.06 g and legacy cruise sits 0.006 m/s under the commanded speed | `Physics::drive`, chassis friction | Legacy stopping distances are about 9% short of `v²/(2·accel)` at accel 6 | Opt in to `drivetrain` (`brake_decel`). Same test as the yaw row |
| The climb controller applies its own impulses: a horizontal pull toward the station and a lift, each up to 0.28 m/s per tick (28 m/s²) scaled by mass, with no reference to drivetrain limits, traction or floor support | `sim/station.rs` (not owned by this stage) | Climb time is `arm.ticks`, independent of mass and drivetrain. The approach to a climb can exceed what the drivetrain could do | Timing only (`arm.ticks`, reliability `arm_delay`). `force_model_robot_places_and_climbs_like_a_legacy_robot` confirms a force-model robot still climbs |
| Placement holds the robot with a zero drive command for the whole arm cycle and the arm timer does not wait for the robot to stop | `sim/station.rs` | Legacy: braking at cap + 0.06 g. Force model: braking at the brake limit, after `response_ticks`. A robot arriving fast keeps moving while the timer runs | Through `brake_decel` and `response_ticks` |
| The first drive command of a match is dropped: support is read from the previous step | `Physics::drive` | One tick (10 ms) of dead time at tick 0 for every robot | No, and negligible. Test: `approximation_first_tick_of_a_match_has_no_floor_support` |
| Route, assist and bot steering are fixed-gain proportional controllers, not retuned for the drivetrain | `Game::control` (not owned by this stage) | With a weak `brake_decel` they overshoot. With command delay the gains are now limited so that gain × lag ≤ 0.5 rad (`driver::gain`, added by the driver-bots stage; see docs/fidelity/driver-bots.md section 4), so the loops are stable at every validated delay but slower. Re-measured by the sim-polish stage on the current code (authored heading change of 1.5 rad on the spot, both delays equal): peak 1.597 rad at 10 ticks (settled within 0.02 rad at tick 108), 1.565 at 20 (146), 1.567 at 30 (204), 1.566 at 40 (266), 1.565 at 50 (329); 0 ticks: no overshoot, settled at 125 (these figures use the default `yaw_accel` 12, and are unchanged by the final-review fix sim-5; whole matches of force-model robots at the default can still change where the cap or its one-tick look-ahead binds, see final-review-fixes.md). At a low `yaw_accel` the fixed gains overshot badly before that fix (no delay: peak 2.442 rad at `yaw_accel` 0.5, 2.000 at 2). Heading loops of force-model robots now also cap the commanded rate at `sqrt(2 yaw_accel e)` (`driver::turn`), so with no delay every validated `yaw_accel` peaks at 1.500. With a turn response delay at a low `yaw_accel` some overshoot remains, because the lag is handled by the gain bound only: peak 1.583 / 1.720 rad at `yaw_accel` 0.5 with 10 / 25 ticks, 1.669 / 1.910 at 2 (before the fix 2.645 / 2.420 and 2.333 / 1.910; test `heading_loop_does_not_overshoot_at_low_yaw_acceleration` in tests/fidelity_review.rs). A legacy bot (reaction 10, speed scale 0.9) on the range exercise releases its ball at tick 200 with no delay, 240 at 30/30 and 340 at 50/50, and scores each time. Command: `cargo test --release --locked -p frc-sim --test fidelity_polish -- --ignored --nocapture measure_controller_delay_figures`. The figures this row quoted before the gain limit were peak 1.60 / 2.07 / 2.57 rad at 10 / 20 / 30 ticks, unstable at 40 and 50, and releases at 200 / 300 / 660 | The delay is real behavior of the model, the gains are not calibratable. Large delays make the built-in controllers slow (a 1.5 rad turn takes about 3.3 s to settle at 50/50) rather than unstable |
| Everything is denominated in ticks of a compile-time DT = 0.01 s | `src/lib.rs` | None today | n/a |

Not re-verified here and taken from the audit only: tube pieces always spawn axis-vertical
(PHY-10); aiming assumes an ideal continuously variable hood and exit speed (PHY-12).

No year-specific logic was added, and no legacy behavior was changed. The legacy findings above
are documented, with the fix available only through the opt-in fields.

## 7. Known limitations

- The force model has no separate coast mode, no current limit, no voltage sag and no
  motor-speed-dependent braking. `brake_decel` is one number.
- `free_speed` and `accel_curve` describe straight-line behavior. Combined translation and
  rotation does not share force.
- With `response_ticks`, a placement's braking is delayed as well (a disabled robot's stop is
  not, section 3.4).
- `yaw_response_ticks` validates up to 50. When this stage was written the built-in heading
  controllers were unstable from about 40 (peak 1.60 / 2.07 / 2.57 rad at 10 / 20 / 30 ticks,
  never settling at 40 and 50). The driver-bots stage limited the loop gains with the delay; the
  sim-polish stage re-measured them stable at every validated delay, settling more slowly (section
  6, controller row).
- A `Fire` waypoint needs `wait ≥ spinup_ticks`.
- Mixed worlds (legacy and force-model robots together) run with the hook installed. Legacy
  robots in them keep their friction and arithmetic, but such a season is new by definition and
  has no pinned ledger.
- The official REBUILT and REEFSCAPE regression suites were not rerun here (assets absent).

## 8. Review pass

An adversarial review of commit 5eb7ae0 read the full diff against 567d36f, re-ran the
verification commands and probed the model with throwaway tests (deleted, not committed).

Defects found and fixed:

1. **`brake_decel` could accelerate the robot.** The draft chose the brake limit for the whole
   tick whenever the robot's speed along the commanded change was negative. A resting chassis
   carries solver noise of about 1e-6 m/s; when that noise pointed against a new command the
   first tick used the brake limit. Measured with `brake_decel` 25 and `F/m` 2 m/s²: 0.25 m/s
   gained on the first tick toward +X instead of 0.02. The same error applied on the tick a
   reversal passes through zero. Fixed with `drivetrain::step` (section 3.1); test
   `braking_stops_at_zero_and_never_accelerates_the_robot` fails on the old code.
2. **A disabled robot kept driving on delayed commands.** With `response_ticks` 50 a robot
   disabled at 2 m/s kept accelerating to 3.5 m/s for half a second and travelled 3 m into the
   `Coast` phase, where the model says it brakes within 0.5 m. Fixed with `Physics::halt`; test
   `a_disabled_robot_drops_commands_still_in_its_response_delay` fails on the old code.
3. **A stale spin-up hold.** `Spinup.waiting` was a flag set by the last held command and never
   cleared if that spin-up was abandoned, so a later `Fire` waypoint could have kept commanding
   on a stale flag. It is now a function of time (`Spinup::waiting(tick)`), unit-tested.
4. **Validation gap** closed (section 4, item 6).

Coverage added: the exact spin-up idle threshold, a legacy robot beside a force-model robot
(bit-identical), and the three regression tests above.

Checked and found sound: the legacy path (no hooks, same arithmetic; `tests/engine.rs` and
`tests/fidelity_contract.rs` unmodified and passing, no diff under `kit/`, `seasons/` or
`tools/`); the claim that Rapier 0.23.1 detects the contacts a step solves at the end of the
previous step (`PhysicsPipeline::step`) and damps as `v / (1 + c dt)`
(`RigidBodyVelocity::apply_damping`); the measured values in section 5 (reproduced from
`cargo test -- --nocapture`); the controller-delay and step-rate numbers in sections 5 and 6
(reproduced with a rebuilt probe: 27,967 and 27,264 ticks/s legacy, 29,084 and 28,599
force-model; bot release at ticks 200, 300 and 660 for delays 0, 30 and 50, at that commit; the
controller figures were later changed by the gain limit and are re-measured in section 6).

Left for the lead:

- `yaw_response_ticks` between about 40 and 50 validates but makes the built-in heading
  controllers unstable. The fix belongs to the controller code (`Game::control`, `sim/bot.rs`),
  which this stage does not own: scale the heading gain down with the configured delay, or
  narrow the contract range. (Done by the driver-bots stage, `driver::gain`; re-measured in
  docs/fidelity/sim-polish.md.)
- The speed-along-the-change reading of `a(v)` (deviation 2) and the reachable-speed cap
  (deviation 3) are the implementer's choices. They are documented, tested and leave every
  straight-line closed form intact, but they are a change to the wording of contract section 2.1
  and should be recorded in section 12.

