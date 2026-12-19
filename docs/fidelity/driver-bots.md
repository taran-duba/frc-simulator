# Driver-bots stage · notes

Stage `driver-bots`, branch `fidelity/sim`, on top of the reliability stage (369777d). It
implements FIDELITY_SPEC 2.3 (`Robot.driver`) on the DRIVER_* streams of section 3, adds
strategic bot behaviour for profiled robots, makes the built-in heading and position controllers
stable under drivetrain response delays, and fixes the season-kit guidance for `bot_avoid`.
Everything is opt-in. Nothing here is a claim of real-world accuracy: every fixture is
synthetic, the presets are labeled uncalibrated in `data/driver-presets.json`, and every number
below is a simulation measurement on synthetic data.

The worktree was clean at the start (no draft from an earlier engineer).

Commits: 70f3a41 (engine and tests), 8435d36 (kit and docs), fc11464 (two more tests and unit
tests), 63a8d61 (these notes), then the adversarial review: f27e923 (fixes and four regression
tests) and the commit that updates these notes. Section 10 lists what the review changed.

## 1. Activation

A robot's profile is **active** on a tick when both hold:

- its bot policy drives it on that tick (the existing test in `Game::control`: not the human's
  slot, not a Coast phase, and in Auto only without an authored route), and
- `robot.driver` sets at least one behavioural field (`driver::behavioural`: anything but
  `label`).

Otherwise every hook is skipped and the legacy code runs: robots without `driver`, with
`"driver": {}` or with only a `label` replay every bundled season byte for byte (ledger and
snapshot, test 1). A human driving a profiled robot, with or without the shoot assist, is never
affected (test 17); the hooks are keyed on "policy active", not on `driver.is_some()` (audit X2
hazard 1).

The strategic behaviour of part 2 is enabled by any behavioural field. Each driver field then adds
its own effect. This is how "a profile with every field absent equals legacy" and "part 2 only for
robots with a driver" are both met (see deviation 1).

## 2. What each field does

All draws use `random::{unit, normal, ticks, chance}(seed, STREAM, robot index, n)` with `n` this
robot's own counter for the stream, held in `driver::State.attempts`. That state lives on the
per-robot `Driver`, not in the bot `Memory` that is wiped at each phase boundary, so draws never
repeat across phases (test 18, audit X2 hazard 2). An absent field draws nothing.

| Field | Effect | Where | Stream |
|---|---|---|---|
| `reaction_jitter` j | Hold of decision k = `reaction_ticks + min(floor(U_k (j+1)), j)` | `Game::decide` | DRIVER_REACTION |
| `throttle_variation` x | Speed cap of the decision = `speed_scale × (1 − x U)` (the legacy cap, multiplied) | `decide`, applied in `control` | DRIVER_THROTTLE |
| `aim_error` σ | Offset `σ N` drawn when an aim or alignment attempt starts, added to the heading the bot lines up on (fixed-shooter aim, turret yaw, shuttle lob, socket and stand-off placement, climb approach). Held until the attempt ends | `State::aim` | DRIVER_AIM |
| `align_delay` | When a decision first finds the trigger ready, a dwell is drawn; fire/place/climb are withheld until it ends. The driver decides again exactly at its end. Restarts if the conditions break | `Game::settle` | DRIVER_ALIGN |
| `execution` p | Each decision that finds the trigger ready (after any dwell) issues it with probability p, else withholds and retries at the next decision | `settle` | DRIVER_EXECUTION |
| `reconsider_ticks` | The committed target, station or piece is kept for this long while it is still in the eligible set (target enabled, compatible, not abandoned, reachable; station not occupied, not obstructed, in phase; piece free and collectable) | selection sites in `plan`, `collect` | none |
| `abandon_ticks` n | No progress for n ticks abandons the objective; it is blacklisted for 2n ticks (at most 16 entries) and the next best is chosen | `decide` | none |
| `recovery_ticks` | After a failure of this robot the driver pauses (zero command, no trigger) for this long, unless a station task is in progress | `decide`, `settle` | none |
| `congestion_awareness` c | Traffic cost on targets, stations and pieces (teammates and opponents) and an earlier, stronger separation push. c = 0 is the legacy push and no cost | `plan`, `collect`, `Game::separate` | none |
| `risk` r | Every trigger tolerance × `2^(2(r − 0.5))`: 0 halves, 1 doubles, 0.5 (and absent) is exactly the legacy threshold | `plan` | none |
| `pacing` | While its goal is open and will stay open long enough to empty a full hopper, a bot holding pieces collects another when one is no more than 2 m farther than the goal (`tops_up`); once it shoots it empties the hopper. It leaves for its climb when the time left in the station's phases is at most 2 × (drive there + pulls) + 10 s, plus 5 s for each teammate that also climbs (`climb_due`). The 2 m, the factor 2 and the seconds are heuristics, not measurements; with all six draft17 robots pacing, alliance scores stayed between 381 and 406 over 30 seeds for 1 to 4 m, factors 1.5 to 3 and 3 to 15 s. The seconds were set on crescendo-2024@r6, where the way under the stage is far slower than the straight line: alone, a bot finished 1 climb in 20 matches with 8 s and 20 in 20 with 10 s; with three bots sharing the stage 5 s more each was needed to match bots that leave as the endgame opens. A profile that sets only `pacing` leaves the robot's inputs labelled nominal. The desktop app sets `pacing` true on every bot in a comparison that does not set it (`paced` in desktop/src/experiment/request.rs); the engine, the CLI and matches use what the robot says. Turrets are not topped up | `plan`, `bot.rs` | none |

Details:

- **Attempts.** An aim attempt is keyed by (objective, pieces held): a release, a placement, a
  dropped piece or a new objective starts a new one. An offset is also redrawn if its attempt
  has not ended 300 ticks after the draw (`driver::REAIM`), so a driver whose offset exceeds a
  station's tolerance (posed() can then never pass) re-adjusts instead of holding forever. A
  trigger attempt (dwell and execution) is the line-up on one target for shots, and lasts
  through a volley while the conditions hold; for stations it is one piece or one climb at one
  station.
- **Station triggers.** Place and climb flags reach the station logic every tick of a held
  command. With `align_delay` or `execution`, a decision that is not posed (the same
  `candidates()` test `station()` uses) withholds them, so a station cannot start mid-hold before
  the dwell or the draw. Once a station task is running nothing is withheld or drawn (audit X2
  hazard 4: dropping the flag would cancel it).
- **Progress** for `abandon_ticks`: what is left of the objective improving by 5 cm on its
  best, the trigger being ready (a dwell counts), a station task running, a recovery pause, or the
  number of held pieces changing. What is left is the distance to the piece, or for a target or
  station the distance to the line-up pose plus 0.5 m per radian of heading error to the line-up
  heading (`driver::remaining`), so turning into line at the stand-off is progress. Progress is
  observed at decisions only; an objective is abandoned when more than `abandon_ticks` have
  passed since the last progress and the two previous decisions saw none (`STALE`), so a hold
  near or above `abandon_ticks` does not abandon an objective the bot is still closing on. A
  Recover back-out keeps the objective and its clock (otherwise the legacy stall wiggle would
  reset it forever). Covered: targets (including "nearest target unreachable", audit O3), stations
  (audit O2, no stall detection before), pieces (audit O5: a 16-entry blacklist instead of one
  slot). Defend, Stage and Hold have no objective and are not abandoned.
- **What counts as a failure** for `recovery_ticks`: ledger events of this robot `Intake miss`,
  `Feed jam`, `Placement failed`, `Climb slip` and `Out`; and a missed shot, detected cheaply:
  a piece this robot released that, more than 20 ticks later and within 800, is a free body
  resting low (centre below two piece extents + 5 cm, speed below 0.3 m/s) with no `Entry`
  for it. Followed only when `recovery_ticks` is set. An entry with zero points (inactive or
  closed goal) is not a miss. Events logged while the profile was not driving the robot (a human,
  an authored route, a Coast phase) are skipped, and pieces released then are not followed.
- **Traffic.** `driver::traffic`: every other robot within the radius of the objective that is
  closer to it than this robot (ties go to the lower index) adds `1 − d/radius`. Radius 1.5 m
  for pieces and stations, stand-off range + 1.5 m for targets. Cost per unit: c × 3 m for
  targets (distance becomes linear), c × 3 points for stations, c × 4 m² for pieces (whose cost
  is squared distance). Counting only robots ahead breaks the symmetry, so the robot behind
  moves on and the one ahead keeps its objective (test 10).
- **Separation.** Radius `1.05 (1 + c)`, gain `(1 + c)`; with c absent or 0 the formula is the
  legacy one literally. The push still bypasses `speed_scale` and the throttle, as in legacy.
- **Risk** applies to the fixed-shooter gate (stand-off error, range error, heading error,
  residual speed), the shuttle heading gate and the socket placement trigger distance. The
  turret fires without a threshold (unchanged), and climb and plain placement are gated
  physically by `station()`.

## 3. Strategic behaviour for profiled bots (part 2)

All of this runs only for active profiles; legacy ledgers do not move.

- **Availability changes.** Targets, stations and pieces are re-filtered every decision; a
  committed objective that leaves the eligible set is dropped at once even inside
  `reconsider_ticks` (test 13a). The existing transition reset of every bot's decision clock
  (audit R2) is unchanged and applies to profiled bots too.
- **No open goal** (audit O6). Holding pieces with every compatible goal closed, abandoned or out
  of reach: with room in the hopper the bot collects; when full it waits at the stand-off of the
  nearest compatible goal of its alliance (mode `Stage`). The legacy bot stands still (test 13b).
- **Inaccessible objectives.** Targets with no ballistic solution from the robot (`disc < 0`) and
  stations whose working pose lies in a closed `bot_avoid` cell are not chosen. Unreachable ones
  that pass those cheap tests are abandoned (`abandon_ticks`) and the next best is taken. A
  blacklisted climb assignment falls back to the best other climb site of the phase
  (`Game::climb_fallback`).
- **Stall detector** (audit O4, X2 hazard 3): a profiled bot is only "stalled" while it has an
  objective it is not lined up on, so idling, a dwell and a hesitation do not trigger the 65-tick
  back-out.
- **bot_avoid** (audit A2). Profiled bots obey the bars in grid steering, piece choice, approach
  search and recover (as legacy bots do) and also in the separation push, which is dropped
  whenever its 1 m look-ahead enters a closed cell (test 12), and in station choice (above).
  Still not covered: the climb latch pull and contact pushes (physics), and objective choice for
  targets and Defend goals (a stand-off in a zone is handled by steering, which holds at the
  boundary, and then by `abandon_ticks`). Update (sim-polish stage): a profiled bot whose
  bearing stand-off lies in a closed cell now shoots from the nearest free pose at the same
  range and skips a target with none; Defend goals were checked and need no change (steering
  stops at the reachable cell nearest the goal). See docs/fidelity/sim-polish.md section 2.
- Roles keep their meaning: Scorer, Defender and Hybrid select modes exactly as before; the
  profile only changes timing, objective choice within a mode and the triggers.

No reinforcement learning, no external calls and no global multi-agent optimizer.

## 4. Controller stability under delay (part 3)

The heading loops (route steer and bots 4/s, aim assist 5/s, placement align 4/s) and the
position loop (2/s) are proportional controllers on an integrator. With a pure delay T the loop
`K e^{−sT}/s` crosses over at ω = K with phase `−π/2 − KT`, so it is stable for `K T < π/2`.
`driver::gain(k, lag)` returns k when `k × lag ≤ 0.5` and `0.5 / lag` otherwise
(`driver::LOOP_LAG` = 0.5 rad, a phase margin of about 61°). The bound depends on the lag only.
It does not cover the yaw acceleration limit, as this note and the `LOOP_LAG` doc comment used to
claim: with no delay the gain stays 4 or 5 whatever `yaw_accel` is, and at `yaw_accel` 0.5 a
1.5 rad turn peaked at 2.442 rad. Final-review fix sim-5 adds `driver::turn`: for a force-model
robot every heading loop also caps the commanded rate at `sqrt(2 yaw_accel e)`, the rate it can
still brake from within the remaining error (see drivetrain-physics.md, controller row of the
approximations table, for the measured figures and the overshoot that remains with long delays
at a low `yaw_accel`). The lag is:

- `yaw_response_ticks × DT` (heading) and `response_ticks × DT` (position) from the drivetrain;
- plus half the decision hold (the sample-and-hold lag) on a bot decision, when the robot has a
  drivetrain delay or a driver profile is driving it. Pure hold alone gives `K h ≤ 1`, the
  deadbeat bound of a sampled integrator.

A robot with no delay (absent or 0) that no profile drives gets lag 0 and the legacy gains
exactly. Small lags are unchanged too: the heading gain 4 is first limited above 12.5 ticks of
lag (a hold above 25 ticks), the position gain above 25 ticks of lag (a hold above 50).

Measured on an authored 1.5 rad turn in place (`turn_trace` in the test, both delays equal):

| Delay (ticks) | Before (unlimited gains) | After |
|---|---|---|
| 0 | overshoot 0, settled at tick 125 | same (unchanged arithmetic) |
| 10 | overshoot 0.097 rad, settled 108 | same (gain not limited) |
| 25 | overshoot 0.816 rad, settled 425 | overshoot 0.067 rad, settled 175 |
| 40 | sustained oscillation, amplitude 1.68 rad | overshoot 0.066 rad, settled 266 |
| 50 | sustained oscillation, amplitude 2.31 rad | overshoot 0.065 rad, settled 329 |

"Before" was measured once by temporarily setting `LOOP_LAG` to 1000 in this tree and running the
same probe; the constant was restored and the probe deleted. "Settled" is the last tick with
|error| > 0.02 rad. A bot with 25 or 50 ticks of delay and `reaction_jitter` 20 still lines up:
every release within 0.049 rad of the bearing (test 11). At 50 ticks it released 3 of 4 balls in
40 s (4 of 4 at 25).

This changes the behaviour of opt-in drivetrain robots with delays above those thresholds
(and of bots with any drivetrain delay whose hold makes the lag large). All tests of the
drivetrain stage pass unmodified; the release-tick figures quoted in
docs/fidelity/drivetrain-physics.md section 6 for 30/30 and 50/50 delays predate this change.

## 5. Season-kit documentation (part 4)

- `kit/MECHANICS.md`: the bot_avoid paragraph now states who obeys (robots with a bot policy
  while it drives; a human using the shoot assist on such a robot is steered by the same map;
  robots without `bot`, manual driving and alignment, and routes are not restricted), how the
  region is derived (union of every non-negated Overlaps/Inside box under All and Any; other
  conditions do not narrow it), that only X and Y are used and a box with minimum Z at or above
  robot height is ignored, the growth band (half the chassis diagonal + 0.12 m, from
  `navigation.rs`), sealed lanes, empty `phases` meaning all, the 32-entry limit, `E_AVOID
  /bot_avoid/I` and `E_LIMIT /bot_avoid`, and that legacy bots can still be carried in by the
  separation push while profiled bots drop it. The "Easy to miss" bullet that said bots avoid
  colliders only and told authors to add a collider was replaced. The ledger bullet documents
  the `Rule ID EFFECT` kind. `speed_scale` is described as a cap (audit P2). One sentence
  mentions `robot.driver` (season drafts normally omit it).
- `kit/AGENT_PROMPT.md`: a paragraph on when to declare `bot_avoid`, the exact fields, where the
  limits are, the error codes and the check: `validate-season --definition`, then
  `smoke --definition DEF --seed S --events work/ledger-S.json` for seeds 42, 43 and 42 again,
  no `Rule ID EFFECT` event of that rule with a robot of the declared side, optional
  `--expect` with `"event:Rule ID EFFECT": 0`, the side still scores, and the two seed-42
  ledgers are identical.
- `README.md` (bot avoidance paragraph) and `docs/READINESS.md` (rehearsal paragraph): the stale
  "bots only avoid colliders" wording and the missing limits were corrected.

The procedure was run once on a synthetic definition (range + a bot + an `OpponentAward` zone,
files in the session scratchpad, not committed): a bad side gave exit 1 with `E_AVOID
/bot_avoid/0 needs side 0 or 1, a RobotEnter penalty rule with a zone, and known phases`;
undeclared, smoke with the expect file exited 1 with one `Rule foul OpponentAward(5)` event by
robot 0 at seeds 42 and 43; declared, it exited 0 with none, the side still scored 3, and two
seed-42 ledgers were byte-identical (`cmp`).

**Frozen kit hash.** Editing `kit/MECHANICS.md` and `kit/AGENT_PROMPT.md` changes the files that
`tests/frozen_kit.sh` stages and hashes (`work/build.txt`). SHA-256 prefixes: MECHANICS.md
378bd2786180aae3 → 711cd30b37270c95; AGENT_PROMPT.md 6131d0c245839aa3 → 69581cb4b4c36a7d (the
old AGENT_PROMPT hash is the one the audit ties to the K01 rehearsal 5 freeze). The script was
not edited. `kit/season.schema.json` is unchanged.

## 6. Files and public interfaces

| File | Change |
|---|---|
| `src/sim/driver.rs` (new) | Activation, per-robot `State`, draws, `decide`, `settle`, `separate`, `gain`, `tolerance`, `traffic`, `DriverReport` |
| `src/sim/bot.rs` | `control()` draws hold and cap, calls `decide`/`settle`, early wake; `collect()` blacklist, traffic and commitment; `climb_fallback` |
| `src/sim.rs` | `pub mod driver`; `Driver.drive`; `RobotState.driver`; `plan()` hooks (station, aim, shuttle, stall, recover, O6 fallback), lag-limited gains in `plan()`; `step()` uses `separate` for profiled robots |
| `tests/fidelity_driver.rs` (new) | 24 integration tests (4 added in review), synthetic fixtures |
| `kit/MECHANICS.md`, `kit/AGENT_PROMPT.md`, `README.md`, `docs/READINESS.md` | Part 4 |

No change to `src/model.rs` (the contract's validation of `driver` was already complete), so
`frc-sim schema` is byte-identical to `kit/season.schema.json`. No change to `src/physics.rs`,
`src/sim/station.rs`, `src/sim/navigation.rs`, `src/sim/random.rs`, `tools/`, `desktop/` or
`web/`. No new dependency.

Public:

```rust
// frc_sim::sim::driver
pub const LOOP_LAG: f32 = 0.5;   // bound on gain × loop lag, rad
pub const REAIM: u32 = 300;      // ticks before an unfinished aim attempt is redrawn
pub const TRAFFIC: f32 = 1.5;    // m, traffic radius (targets add their stand-off)
pub fn behavioural(p: &DriverProfile) -> bool;
pub fn gain(k: f32, lag: f32) -> f32;
// Added by final-review fix sim-5: heading-loop turn command, capped at sqrt(2 alpha e) when
// alpha (a force-model robot's yaw_accel) is Some; exactly the legacy arithmetic when None.
pub fn turn(error: f32, k: f32, yaw_rate: f32, alpha: Option<f32>, omega: f32) -> f32;
pub fn tolerance(risk: Option<f32>) -> f32;
#[derive(Serialize, Clone, Debug, Default)]
pub struct DriverReport {        // also re-exported as frc_sim::sim::DriverReport
    pub decided: u32,            // tick of the latest decision
    pub next: u32,               // tick of the next decision
    pub objective: Option<String>, // "Target ID", "Station ID" or "Piece N"
    pub dwell_remaining: u32,
    pub hesitation_remaining: u32,
    pub abandoned: Vec<(String, u32)>, // objective, tick it may be chosen again
    pub aim_offset: Option<f32>, // rad, current attempt
}
// frc_sim::sim::RobotState, skipped when None:
pub driver: Option<DriverReport>, // Some only for a robot with a behavioural driver field
```

The web types were not changed (not this stage's files); a UI can read `driver` as optional.

## 7. Tests

`tests/fidelity_driver.rs`, 24 tests (20 by the implementer, 19–22 added in review); every fixture synthetic and labeled so. Every tick of
every match checks `Game::conserved()`, and every match ends with an audit: no fault, the score
of each side is the sum of its ledger deltas, and every non-zero delta comes from an `Entry`,
`Place`, `Climb` or `Rule` event.

| # | Requirement | Test |
|---|---|---|
| 1 | absent, `{}` and label-only equal legacy on the 5 bundled seasons (bots on every robot) | `absent_empty_and_label_only_profiles_replay_the_bundled_seasons_exactly` |
| 2 | reaction jitter: every hold equals the k-th draw, within [10, 16] | `reaction_jitter_spaces_decisions_by_the_drawn_hold` |
| 3 | throttle lowers the speed cap | `throttle_variation_caps_travel_speed_per_decision` |
| 4 | aim error: heading scatter at release with the configured spread; each release is lined up on its attempt's offset; fewer entries per release | `aim_error_scatters_the_heading_at_release` |
| 5 | align delay: first shot exactly legacy + drawn dwell (Fixed and Uniform, 3 seeds) | `align_delay_holds_the_first_trigger_for_the_drawn_dwell` |
| 6 | execution: first shot exactly legacy + 10 ticks × failed draws; execution 1 is legacy; lower trigger rate | `execution_below_one_retries_the_trigger_at_later_decisions` |
| 7 | risk 0.5 equals the profile without risk (ledger and snapshot); 0 and 1 bracket legacy | `risk_half_is_the_legacy_gate_and_scales_tolerance_either_way` |
| 8 | reconsider keeps a committed piece; a short window does not | `reconsider_keeps_the_committed_piece_when_a_nearer_one_appears` |
| 9a | abandon frees a bot from an unreachable nearest target; it scores elsewhere; legacy never shoots | `abandon_frees_a_bot_from_an_unreachable_nearest_target` |
| 9b | abandon frees a bot from an unreachable station; it places elsewhere; legacy never places | `abandon_frees_a_bot_from_an_unreachable_station` |
| 10 | congestion splits two bots between equal goals (multi-robot); 0 equals no field | `congestion_awareness_splits_two_bots_between_equal_goals` |
| 11 | heading convergence at 0, 10, 25, 50 ticks; no-delay drivetrain bit-identical; delayed bot lines up | `heading_converges_without_sustained_oscillation_at_any_validated_delay` |
| 12 | bot_avoid: undeclared the separation push carries the bot in, declared never (two robots) | `a_profiled_bot_is_never_pushed_into_a_declared_zone` |
| 13a | a closed committed goal is dropped | `a_closed_goal_is_dropped_even_while_committed` |
| 13b | no open goal: collect, then stage (legacy idles) | `with_no_open_goal_a_profiled_bot_collects_then_stages` |
| 14 | recovery after reliability failures and after missed shots | `recovery_ticks_pause_the_driver_after_a_failure` |
| 15 | the three presets on the same robot of a six-robot match, seeds 42–44: complete, conserve, differ from each other and legacy; determinism on repeat | `the_bundled_presets_complete_conserve_and_differ` |
| 16 | driver streams independent of reliability streams | `driver_and_reliability_streams_are_independent` |
| 17 | a human on a profiled robot (with and without assist) is unaffected | `a_human_on_a_profiled_robot_drives_exactly_as_before` |
| 18 | driver counters continue across phases | `driver_draws_continue_across_phases` |
| 19 | a recovery pause longer than abandon_ticks abandons nothing; same match as without abandon | `a_recovery_pause_never_counts_as_a_stalled_objective` |
| 20 | a hold as long as abandon_ticks does not abandon reachable objectives; same match as without abandon | `a_hold_longer_than_abandon_ticks_does_not_abandon_reachable_objectives` |
| 21 | `reaction_jitter: 0` is the same match as no jitter (also the gains); 10 differs | `zero_reaction_jitter_is_the_same_as_none` |
| 22 | failures while a human drives do not start a pause when the profile takes over; its own do | `failures_before_the_profile_drives_do_not_start_a_pause` |

Plus 2 unit tests in `sim::driver` (gain bound, traffic). Scores change only through credit
events: the audit in every match test, and no driver path logs an event.

### Commands and results (this machine, release build, December 16, 2026)

```
cargo fmt --all -- --check                                              → clean
cargo clippy --release --locked -p frc-sim --all-targets -j 3 -- -D warnings → no warnings
cargo test --release --locked -p frc-sim -j 3
  unittests src/lib.rs           18 passed (16 before + 2 new)
  tests/engine.rs                60 passed (unmodified)
  tests/fidelity_contract.rs      6 passed (unmodified; legacy ledger pins)
  tests/fidelity_driver.rs       24 passed (new; 20 + 4 from review)
  tests/fidelity_physics.rs      33 passed (unmodified)
  tests/fidelity_reliability.rs  25 passed (unmodified)
  reefscape.rs, reference.rs      0 tests (feature-gated, assets absent)
target/release/frc-sim schema | cmp - kit/season.schema.json            → identical
cargo check --release --locked --workspace --all-targets -j 3          → see below
```

The workspace check first failed in `desktop` because `frontendDist` `../dist` does not exist in
this worktree (no web build; unrelated to this stage). With a placeholder `dist/index.html`
created for the check and deleted afterwards it finished without errors. Clippy and tests were
run with `-p frc-sim` (desktop not touched). `web/` was not touched; `npm run build` and vitest
were not run.

Measured values printed by the tests (seeded, so they repeat exactly):

- Release heading error sd over seeds 42–44: legacy 0.0143 rad (39 releases), `aim_error` 0.12:
  0.1301 rad (41 releases); entries 39 of 39 and 32 of 41.
- Execution 0.15: 6 releases in 2000 ticks against 8 for the legacy bot.
- Split: legacy robots both shot 3 into the left goal; with `congestion_awareness` 0.8 robot 0
  shot 3 left and robot 1 shot 3 right.
- Separation into a band: undeclared 1 foul, highest centre y 3.553 m; declared 0 fouls,
  highest y 2.551 m (band at 3.3, footprint half-width 0.36).
- Recovery 90 after intake misses: gaps from a miss to the next attempt 93–291 ticks (legacy
  15–22). With `aim_error` 0.2 and `recovery_ticks` 120 and no reliability: 3 missed shots,
  348 ticks paused.
- Presets on robot 0 of the six-robot synthetic match (robot 0 entries, alliance score):
  seed 42 legacy 5 [36, 36], Developing 2 [27, 39], Experienced 3 [36, 36], Elite 5 [36, 36];
  seed 43 legacy 5 [39, 30], Developing 3 [39, 33], Experienced 3 [33, 39], Elite 5 [42, 30];
  seed 44 legacy 5 [36, 36], Developing 2 [36, 36], Experienced 4 [36, 36], Elite 5 [36, 33]
  (after the review fixes; before them Experienced was 3 [33, 36] on seed 44, the rest equal).
  Observation on this synthetic fixture only: robot 0's entries were ordered Developing ≤
  Experienced ≤ Elite = legacy on all three seeds; the alliance scores do not follow that order.
  This is not a claim about real drivers.
- No-goal fallback: legacy picked up 1 ball after the goal closed and idled holding it; the
  profiled bot picked up all 4 and waited in `Stage`.

## 8. Deviations from and additions to the contract

1. **Activation by any behavioural field.** Part 2 (strategic behaviour) has no field of its own
   in section 2.3. It is enabled by any behavioural field, so `{}` and `{label}` stay legacy as
   required. Consequence: adding, say, only `risk: 0.5` to a legacy bot is not a ledger no-op
   (the strategic layer comes on); `risk: 0.5` is a no-op relative to the same profile without
   it (test 7), and likewise `congestion_awareness: 0` (test 10).
2. **Dwell and pause timing.** Decisions are quantized to the hold, but the end of a dwell or a
   hesitation schedules a decision at that exact tick, so the delay is exact rather than rounded
   up to the next decision (test 5). This shifts later decision ticks (and the legacy
   tick-keyed steering noise) for profiled bots only.
3. **Re-aim after 300 ticks** (`REAIM`) is not in the contract; without it an offset beyond a
   station's tolerance would hold the attempt forever.
4. **Snapshot addition.** `RobotState.driver` (optional, skipped when None) is new; it is present
   only for robots with a behavioural profile, so legacy snapshots are unchanged.
5. **Loop lag includes the hold** for bots with a drivetrain delay and for every profiled bot
   (section 4). The task asked for delay-based scaling and to leave robots without delay fields
   untouched; this extends the limit to the sample-and-hold of profiled bots, so a profiled bot
   without a delay whose hold exceeds 25 ticks turns with a lower heading gain than the same
   legacy bot. Reason, measured in review on the one-robot synthetic cycle (8 balls, seed 42,
   4000 ticks): with the limit applied only to delayed robots, a bot with reaction 50 and
   `reaction_jitter` 50 (hold up to 100 ticks, K h up to 4) never lined up and released 0 balls;
   with the limit it released 8. The implementer first keyed the limit on `reaction_jitter` being
   present, which made `reaction_jitter: 0` change the gains; keying it on the profile makes 0
   the same as absent (test 21).
6. `throttle_variation` multiplies the existing cap (`speed_scale` is a cap on translation, audit
   P2), so commands already below the cap are unchanged.

## 9. Known limitations

- Legacy bots (no driver) keep every legacy gap: the separation push ignores `bot_avoid`, station
  objectives have no stall detection, an unreachable nearest target is retried forever, idle bots
  wiggle. These are baked into pinned ledgers and are only fixed for profiled bots.
- The climb latch pull and contact pushes can still put any bot inside a declared zone (it then
  leaves). Target stand-offs of profiled bots are moved out of the zone since the sim-polish
  stage; legacy bots and Defend goals rely on steering, which holds at the boundary.
- `reconsider_ticks` keeps an objective within its kind. The legacy priority between kinds
  (stations, then defend, shuttle, aim, collect) is unchanged, so a placement or climb that
  becomes eligible still pre-empts a committed shot.
- Bots still have perfect field knowledge (audit P5); a profile changes timing, accuracy and
  choice, not perception. A target transition still resets every bot's decision clock (R2).
- Missed-shot detection is a heuristic (rest low without entry within 800 ticks); a ball caught
  on a structure is never counted, and a ball that bounces out of a goal after a sensor delay is
  counted only if no `Entry` was logged.
- The traffic weights (3 m, 3 points, 4 m², radius 1.5 m) and the 2 × `abandon_ticks` blacklist are
  design choices, not calibrated.
- Gains are limited by a fixed rule; at 50 ticks of delay a turn settles in about 3.3 s and a bot
  cycle is slower (3 of 4 balls in 40 s in the test).
- `abandon_ticks` validates from 50; a profile with a shorter abandon than its own dwell is not
  a problem (a dwell counts as progress), but a long travel that improves by less than 5 cm per
  decision for two decisions in a row would be abandoned. Short `abandon_ticks` with a long hold
  still abandons more than a human would: a held command overshoots, and two decisions without a
  5 cm improvement end the objective. With `abandon_ticks` 50 and reaction 50 the review saw the
  remaining abandonments only where the bot was genuinely stuck (pinned against the field edge).
- `climb_fallback` picked the best other climb site of the phase without checking teammates'
  climb assignments. Fixed in the sim-polish stage: it skips sites a teammate bot is assigned to
  or committed to, and returns none when no other site is free.
- The review's "kept socket taken by a teammate is not kept" rule (section 10) now has a
  dedicated test (`a_kept_socket_is_released_when_a_teammate_heads_for_it` in
  `tests/fidelity_polish.rs`, which fails if the rule is removed).
- Presets are illustrative and uncalibrated (data/driver-presets.json says so); the ordering
  above is one synthetic observation.
- The official REBUILT and REEFSCAPE suites (`--features reference,reefscape`) were not run here
  (assets absent).

## 10. Adversarial review

An independent review re-read every change from 369777d to 63a8d61, re-ran the verification
commands and probed the behaviour with throw-away tests (deleted afterwards). Confirmed sound: the
legacy path (every hook is skipped for robots no behavioural profile drives; the pinned ledgers,
engine and earlier fidelity tests pass unmodified), the per-robot per-stream counters on
`driver::State`, no HashMap or wall-clock use, bounded state (16 bans, an 800-tick flight list),
the gain bound derivation, and the kit and README wording against `src/rules.rs` and
`src/sim/navigation.rs` (32 entries, `E_LIMIT /bot_avoid`, `E_AVOID /bot_avoid/I`, growth of half
the diagonal plus `CELL / 2` = 0.12 m, `lo[2] < height`, `Rule ID EFFECT` ledger kind).

Problems found and fixed in f27e923 (each new test fails on 63a8d61 and passes after the fix):

1. **Abandonment between decisions.** Progress was observed only at decisions but the abandon
   test compared ticks, so a hold near or above `abandon_ticks` (allowed: hold up to 100, abandon
   from 50) abandoned objectives the bot was still closing on, and turning into line at the
   stand-off never counted as progress. Fixed with the `STALE` rule and the heading term of
   `driver::remaining` (section 2). Test 20.
2. **A recovery pause counted as a stall.** With `recovery_ticks` above `abandon_ticks`, every
   pause abandoned and blacklisted the current objective (16 abandonments in one 40 s probe
   match on an open floor). A pause is now progress. Test 19.
3. **Failures from before the profile drove the robot** (human, route or Coast phase) were read
   at the first profiled decision and started a pause (299 ticks in the probe). Events are now
   skipped while the profile is not driving. Test 22.
4. **`reaction_jitter: 0` changed the controller gains** (the hold limit was keyed on the field
   being present). It is now keyed on the profile; deviation 5 is rewritten. Test 21.
5. **A kept socket was kept after a teammate started heading for it.** The requirement lists
   "station occupied" as making an objective unavailable; a kept socket now has to be free of
   teammates' reservations (the same test the legacy priority uses for its 8-point penalty).

Verification after the review fixes (this machine, release build):

```
cargo fmt --all -- --check                                              → clean
cargo clippy --release --locked -p frc-sim --all-targets -j 3 -- -D warnings → no warnings
cargo test --release --locked -p frc-sim -j 3
  unittests 18, engine 60, fidelity_contract 6, fidelity_driver 24, fidelity_physics 33,
  fidelity_reliability 25 passed; reefscape and reference 0 (feature-gated, assets absent)
target/release/frc-sim schema | cmp - kit/season.schema.json            → identical
```

Not re-run in review: the workspace-wide clippy and tests (desktop untouched; the web build
output `dist/` is absent in this worktree), the web build and vitest (web untouched), the
feature-gated official suites (assets absent), and the bot_avoid CLI procedure on a synthetic
definition (the implementer's run is described in section 5; its files were not committed).
