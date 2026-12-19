# Arena: synthetic six-robot match season

Stage `arena-season`, track `fix`, December 15, 2026.

`seasons/arena.json` (id `synthetic-arena`, revision `r1`) is a **synthetic test game invented
for Fieldlab**. It is not an FRC season. There is no manual, no CAD, no AprilTag layout and no
real robot behind any number in it. It exists for two jobs:

1. a full-length, six-robot, bot-only match to compare robot concepts on where official season
   packages are not available;
2. a regression anchor: it uses only pre-extension fields, so its ledgers must not move when the
   fidelity extension lands. `tests/arena_baseline.rs` pins five of them.

All measurements below were taken in this cloud container (linux x86_64, 4 cores shared with
other builds, rustc 1.97.0, glibc 2.39). None is a target-hardware result.

## The game

Field 16.5 x 8 m, point-symmetric about its center (x, y maps to 16.5 - x, 8 - y). Blue is
side 0 at x = 0. Positions below are blue's; red's are the mirror.

| Element | Where | What it does |
|---|---|---|
| Goal | suspended basket at (5.0, 4.0), opening 1.7 m up, 0.4 m radius | A ball descending through it scores for the goal's alliance, whoever shot it. It returns to the floor from two outlets on the midfield side 1.2 s later |
| Keep | x 0 to 3.5 m, full width | Protected zone. Holds the chute, shelves, recycler, hang and both shooting spots |
| Chute | wall outlet at (0.3, 0.6) | 18 balls, one every 2.5 s from the open phase on. Refilled by the recycler |
| Shelves | six seats in front of a rack on the side wall, x 1.9 to 3.1 | Single-use placements, three low and three high |
| Recycler | (1.4, 6.4) | Placement that can be repeated; the ball goes back into the alliance chute |
| Hang | under an overhead beam at (1.1, 5.6) | Low rung (0.25 m lift) and high rung (0.6 m lift), one robot each |
| Pillar | (6.8, 2.2), 0.5 m square | The only floor obstacle away from the walls, one per half |
| Balls | 134 of one type | 60 in five midfield clusters, 6 staged per alliance, 13 preloaded per alliance, 18 per chute |

Robots drive under the baskets and the hang beams. The racks stand against the side walls.

### Phases (100 ticks per second)

| Phase | Length | Control | Goals that count |
|---|---|---|---|
| `auto` | 15 s | bot policy (no routes) | both |
| `open` | 25 s | Drive | both |
| `shift1`, `shift3` | 20 s each | Drive | the auto trailer's only |
| `shift2`, `shift4` | 20 s each | Drive | the auto leader's only |
| `endgame` | 30 s | Drive | both; hang opens |
| `settle` | 3 s | Coast | hang assessment |

Auto, teleop (open plus four shifts, 105 s) and endgame total 15,000 ticks; with `settle` a match
is 15,300 ticks. The leader is the alliance with more credited goal entries in auto; a tie is
broken by the seed. A goal that is closed still swallows and returns balls, with 1.5 s of grace
after it closes.

### Points

| Action | Points |
|---|---|
| Goal entry | 2, plus 2 more in auto |
| Shelf seat, low / high | 4 / 6 (7 / 9 in auto) |
| Recycler placement | 1 |
| Hang, low / high rung | 6 / 16, if still attached and off the floor when `settle` ends |
| Midfield hold | 5 per robot whose chassis overlaps x 6.0 to 10.5 m at the end of `open` and of each shift |
| Keep foul | 5 to the owner each time an opposing chassis enters a keep |

### Ranking points

| Rule | Condition | RP |
|---|---|---|
| `rp_win` / `rp_tie` | higher score / equal score | 3 / 1 |
| `rp_auto` | at least 16 credited goal entries in auto | 1 |
| `rp_volume` | at least 100 credited goal entries in the match | 1 |
| `rp_builder` | six shelved balls and a credited hang | 1 |

Counters reported by `smoke`: `auto_goals`, `shelved`, `recycled`, `hung`, `contacts`
(start of each opposing chassis contact, no points).

## The six robots

Every robot has a bot policy and an empty route, so the bot policy drives auto too. The
numbers are illustrative, chosen to make the archetypes differ. They are not measurements.

| Robot | Archetype | Drive | Key numbers | Role | Why it is there |
|---|---|---|---|---|---|
| B1, R1 | Hopper | Differential | 58 kg, 3.4 m/s, capacity 12, 3 lanes, pickup batch 3, elevation spread 0.12 rad | Scorer | Volume. Stockpiles to 12 while its goal is closed and dumps them when it opens. Slow to line up because a tank drive cannot sidestep |
| B2, R2 | Sprinter | Swerve | 42 kg, 4.6 m/s, capacity 3, single lane, spread 0.05 rad | B2 Scorer, R2 Hybrid | Fast single-ball cycles. R2 defends whenever red's goal is closed |
| B3 | Lifter (stacker) | Swerve | 55 kg, 3.2 m/s, capacity 2, no shooter, arm lift 0.3 m | Scorer | Fills the shelves, then recycles balls into the chute for the rest of the match, then takes the low rung |
| R3 | Lifter (climber) | Swerve | as B3 but arm lift 0.7 m | Defender | Shelves its preload and what it collects in auto, shadows blue robots from midfield through teleop, then takes the high rung |

The two alliances are deliberately not mirrored in role: blue fields three scorers, red trades
its lifter's teleop scoring and half of its sprinter's for defense, midfield hold points and the
high hang. Point values were tuned so that this trade is close to even (see results). For a
mirrored control, set `R2.bot.role` and `R3.bot.role` to `Scorer` and `R3.arm.lift` to 0.3.

What separates the archetypes in this engine:

- A bot shoots as soon as it holds one ball and its goal is open, so `capacity` matters in
  the shifts (stockpile, then dump) and through `pickup_batch` on clustered balls, not in
  every cycle.
- `Hybrid` equals `Scorer` except while the alliance's goal is closed.
- A `Defender` never collects in Drive phases. It scores only what it holds, and hangs.

## Running it

```sh
target/release/frc-sim validate-season --definition seasons/arena.json
target/release/frc-sim smoke --definition seasons/arena.json --seed 1 --events /tmp/arena-1.json
cargo test --release --locked -p frc-sim --test arena_baseline
cargo test --release --locked -p frc-sim --test arena_baseline -- --ignored --nocapture arena_health
```

`smoke` prints score, ranking, counters, entries, ledger hash and tick timing; `--events`
writes the ledger. The last command prints a per-robot report for seeds 1 to 10 and fails if a
robot stops contributing. The season is not in the desktop app's bundled list; it is a CLI and
test fixture.

## Pinned legacy ledgers

Recorded with the pre-extension engine binary
`/tmp/claude-0/s/559892131132/scratchpad/baseline/frc-sim-812fab1` (commit 812fab1) by
`frc-sim-812fab1 smoke --definition seasons/arena.json --seed N`, on this container.
`seasons/arena.json` SHA-256 at the time:
`ec4cbfe276abde05dcbcd8e7a88fb1d23000554a307956eb1a837879ef8374ec`. Configuration hash reported
by both binaries: `cc86758a9fd4…`.

| Seed | Ledger SHA-256 | Score B-R | Events | Entries B-R | Ranking B-R |
|---|---|---|---|---|---|
| 1 | `2602cb4527283e0ca8bf1160dc93162cbbcfee31d24eb10ec93b0c44b960af6b` | 322-309 | 1240 | 109-94 | 6-1 |
| 2 | `714efeeb47197adb2a7038ee711ede9fcf4c4dd6161f96e1f4f553b5abf1ae92` | 305-299 | 1176 | 101-89 | 6-1 |
| 3 | `a8a760ad48a714846ad0f6927dc106ec3cc66cad0201de9481211a2367b5d059` | 294-307 | 1167 | 95-93 | 2-4 |
| 42 | `ca40bc1760d4f0aa7a0578912c8034179b31514a163488e877c23d0dcc1620df` | 302-297 | 1162 | 100-88 | 6-1 |
| 43 | `dcd9495245a0e432129e8e2aee3976c83b9bed8575cbb3682b4a62ce111fe9d6` | 292-311 | 1178 | 94-96 | 2-3 |

The binary built from this worktree (567d36f plus this stage) gave the same ledger hash, score,
event count, entries, rule state and configuration hash for all five seeds, and byte-identical
`--events` files.

### Re-recorded December 19, 2026

The table above is the historical record; `tests/arena_baseline.rs` no longer holds it. The
owner chose to re-record the pins after two bot corrections that move every bot's routes: the
navigation grid is centred on the field (it favoured one alliance), and a climber stands where
its chassis fits. Recorded with the corrected engine by
`frc-sim smoke --definition seasons/arena.json --seed N` on macOS 27.0.1 arm64, rustc 1.99.1,
same season SHA-256. The test compares on macOS arm64 and is ignored elsewhere.

| Seed | Ledger SHA-256 | Score B-R | Events |
|---|---|---|---|
| 1 | `103a3695c2ad2fc54a6d4b70130f23efca1d2c15160a6999bc443ae649607993` | 299-285 | 1135 |
| 2 | `3617b4673153bd7cbcb449fca13f8d845ea462526146f4c99965ac884e3956d4` | 294-297 | 1142 |
| 3 | `4739924273da9a6b6b9badabff9b4d048091896ded79b365eb8f63562d2f5986` | 306-310 | 1193 |
| 42 | `e833c05d5d53727ebdc4ed4c694cd5184d274665be9321255ee0b29b7e8d5b24` | 296-303 | 1160 |
| 43 | `53f488e6f98aa5fd2faf6631c1cb020ba904434e12640de6593345a64a63bbc7` | 311-303 | 1200 |

The old values could not be checked first. In an emulated linux x86_64 container (rustc 1.99)
the 812fab1 binary gave 293-310 at seed 1, not 322-309, and the last commit before the
corrections gave 289-297: the container does not reproduce the recording machine, and the
engine had already moved from 812fab1 there. No Linux pins exist for the corrected engine.

Do not re-pin to make an engine change pass. A mismatch means the engine changed how a season
without fidelity fields replays: fix the engine, or have the owner accept the change.

## What was built

| File | Content |
|---|---|
| `seasons/arena.json` | The season. Version 1, no `drivetrain`, `reliability`, `driver`, `calibration`, `surface_grip`, damping or `spinup_ticks` keys, no `evidence` block |
| `tests/arena_baseline.rs` | Six tests, below |
| `docs/fidelity/arena-season.md` | This file |

Tests in `tests/arena_baseline.rs`:

| Test | Runs | Checks |
|---|---|---|
| `arena_is_a_labeled_synthetic_legacy_season_driven_only_by_bots` | always | validates; synthetic label; no extension key in the file or in its round trip through the current model; six robots, three per side, each with a bot policy and no route; a Defender, a Hybrid, a swerve and a differential drive; phase lengths; 134 balls |
| `arena_declares_the_scoring_elements_an_experiment_needs` | always | read from the JSON itself: synthetic label, no `evidence`, 105 s teleop plus 30 s endgame of Drive and a Coast tail; per alliance one returning goal, one stocked source, a `shelf` placement group, endgame-only climbs, the three archetypes (3-lane batch shooter, faster single-lane shooter with less capacity, non-shooting arm robot that places and climbs), a RobotEnter foul against the opponent with a matching `bot_avoid` entry; a Finish rule with a `Rank` effect on a counted threshold; every counter a ranking rule reads is written |
| `arena_field_and_hardware_are_point_symmetric` | always | every blue block, goal, chute, station and keep zone has a red twin turned half a turn about the field center with equal sizes, points, phases and timing (15 pairs); spawns map onto themselves; mirrored robots have equal profile, equipment and preload; the lifters' arms differ in `lift` (0.3 / 0.7) only |
| `arena_ledgers_match_the_recorded_engine` | macOS arm64, ignored elsewhere | first that `seasons/arena.json` still has the SHA-256 the pins were recorded for, so a season edit is not mistaken for engine drift; then seeds 1, 2, 3, 42, 43 to completion, conservation every 50 ticks and at the end, no fault, then ledger hash, score and event count against the pins |
| `arena_replays_identically_and_seeds_differ` | always | seed 7 twice gives one ledger, seed 8 a different one, both alliances score |
| `arena_health_report_for_seeds_1_to_10` | on demand (`--ignored`) | the per-robot report below; fails if a robot travels under 40 m, sits idle for 1500 ticks, a shooter has under 10 pickups or releases or under 5 actions in the last third, a lifter places under 3, the Defender shadows under 5000 ticks or at a mean gap over 6 m, a keep foul is recorded, no hang is credited in ten matches, or two seeds share a ledger |

No public interface was added. Nothing outside the three owned files was touched.

## Measured results

### Seeds 1 to 10, `frc-sim smoke --definition seasons/arena.json --seed N --events <file>`

| Seed | Score B-R | Ranking B-R | Entries B-R | Events | Ledger | Seconds | p50 µs | p99 µs | Ticks over 10 ms |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 322-309 | 6-1 | 109-94 | 1240 | 2602cb452728 | 2.00 | 122 | 237 | 0 |
| 2 | 305-299 | 6-1 | 101-89 | 1176 | 714efeeb4719 | 1.87 | 115 | 218 | 0 |
| 3 | 294-307 | 2-4 | 95-93 | 1167 | a8a760ad48a7 | 2.02 | 124 | 235 | 0 |
| 4 | 303-303 | 3-2 | 102-91 | 1181 | a9ca22f7cb21 | 1.86 | 114 | 211 | 0 |
| 5 | 298-301 | 2-4 | 97-90 | 1163 | 559348f4522f | 1.87 | 116 | 212 | 0 |
| 6 | 304-299 | 6-0 | 100-90 | 1179 | cd03ab05d80c | 1.87 | 112 | 228 | 0 |
| 7 | 302-303 | 3-4 | 100-91 | 1176 | 07aa00cb40c3 | 1.92 | 119 | 224 | 0 |
| 8 | 302-300 | 5-0 | 100-88 | 1167 | 5fdc3bca8120 | 1.95 | 121 | 247 | 0 |
| 9 | 301-295 | 5-0 | 99-88 | 1154 | c0d00943a7f3 | 1.96 | 119 | 307 | 0 |
| 10 | 291-309 | 2-3 | 93-95 | 1170 | 2b849595e5f0 | 1.93 | 113 | 247 | 0 |

Every run completed 15,300 ticks with `conserved` true and no fault. Ten different ledgers.
Blue won 5, red 4, one tie.

### Per robot, range over seeds 1 to 10 (health report)

| Robot | Pickups | Releases | Placements | Hangs | Points | Actions in last third | Travel m | Longest idle, ticks | Defending, ticks | Mean gap to nearest opponent while defending, m |
|---|---|---|---|---|---|---|---|---|---|---|
| B1 hopper | 43-54 | 50-62 | 0 | 0 | 118-144 | 20-39 | 92-131 | 232-541 | 0 | |
| B2 sprinter | 39-45 | 41-47 | 0 | 0 | 94-106 | 20-32 | 167-188 | 87-255 | 0 | |
| B3 lifter | 26-29 | 0 | 28-31 | 1 | 70-73 | 7-11 | 131-151 | 97-144 | 0 | |
| R1 hopper | 45-50 | 52-57 | 0 | 0 | 122-133 | 19-36 | 121-137 | 238-567 | 0 | |
| R2 sprinter | 32-37 | 34-40 | 0 | 0 | 88-100 | 18-32 | 228-259 | 88-220 | 4000 | 4.1-4.6 |
| R3 lifter | 3 | 0 | 5 | 1 | 79 | 0 | 133-173 | 90-105 | 10,220-10,356 | 3.8-4.2 |

"Longest idle" is the longest stretch within 0.5 m with no change in held pieces, excluding
staging at a closed goal, defending, a station task and Coast. "Actions in last third" counts
pickups, releases and placements after tick 10,200. R3's zero there is by design: it is
defending and then hanging. B3's count is low because it hangs from the start of the endgame.

Over the ten matches: 1927 releases, 1905 credited goal entries (98.9 % of releases), 346
placements (110 shelf, 236 recycler), 20 hangs latched and credited, 71 midfield hold awards,
no keep foul, no contact count, no detached or unqualified hang, no ball out of the field.

### 42 seeds (1 to 40, 42, 43), same command

All 42 completed with conservation true, no fault and no tick over 10 ms. Blue won 23, red 18,
one tie; mean margin -0.26 points, standard deviation 9.8 (population; 9.9 sample). Scores 281 to 322. p99 tick time 202
to 356 µs. 42 different ledgers and 13 different ranking pairs. Both alliances hung in every
match. The contact count fired 6 times in total and the keep foul never.

A control without `bot_avoid` (seeds 1 to 3) also recorded no keep foul, with different scores
(303-301, 302-301, 291-303). So the declaration changes bot navigation, but in this layout
opponents rarely have a reason to enter a keep. The keep rule is present and validated, not
exercised by the bots.

### Test runtime

`cargo test --release --locked -p frc-sim --test arena_baseline`: 5 passed, 1 ignored, 9.9 s
(five pinned seeds plus three replay matches, run in parallel; the two structural tests added
in review run no match). Well under the 60 s budget, so
all five pins are in the default run. The health report takes 19.7 s.

## Commands run for verification

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --release --locked -p frc-sim --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test --release --locked -p frc-sim` | exit 0: lib 8 passed; arena_baseline 5 passed, 1 ignored; engine 60 passed; fidelity_contract 6 passed; reefscape and reference 0 (feature-gated) |
| `target/release/frc-sim schema \| cmp - kit/season.schema.json` | identical |
| `target/release/frc-sim validate-season --definition seasons/arena.json` | valid, playable; review status "Legacy · evidence missing" |
| `frc-sim-812fab1 validate-season --definition seasons/arena.json` | valid |
| `cargo test … --test arena_baseline -- --ignored --nocapture arena_health` | 1 passed |

Desktop and web were not built or run for this stage.

## Design decisions

The layout went through about fifteen revisions. Each change below answers a failure seen in a
run, not a preference.

- **Shifts instead of one 105 s teleop phase.** With goals always open, `Hybrid` behaves exactly
  like `Scorer` and capacity never matters, because a bot shoots as soon as it holds one ball.
  The four alternating shifts give both a meaning.
- **Hopper on tank drive, lifters on swerve.** The station approach steers the chassis heading at
  the station while translating toward a waypoint. A differential lifter stopped for the rest
  of a match (no event after tick 7330) facing a station it had to reach sideways. The aiming
  code handles a differential chassis, so the hopper carries it.
- **Nothing on the floor near a wall.** A hang pole 0.9 m from two walls made a patch of
  navigation cells with no open neighbor. With `bot_avoid` declared, a blocked route means hold,
  and a lifter froze there for the rest of the match. The hang is now an overhead beam.
- **Goals are suspended baskets.** With a floor tower, a hopper that picked up a returned ball
  behind its own tower cycled between aiming and stuck-recovery for 16 s without getting round
  it. Robots now drive under the goal.
- **Stations at least 1.3 m from a wall.** A lifter that arrived flush against a wall next to
  the recycler could not rotate to face it (14 to 21 s lost). Shooting spots are also at least
  2.3 m from the alliance wall: at 1.35 m the stuck-recovery move backed a sprinter into the wall,
  where it pushed two balls into a corner and stayed for 97 s.
- **Lifter stations away from the shooting spots.** A scorer staging at its spot through a
  closed shift is a stationary obstacle. Shooters work south of the goal line, the lifter north.
- **Only red defends.** A blue Hybrid and a red Defender shadow each other; the fixed point of
  the two 72 % rules sits near x 6.9 and 9.6 m, and each ended up parked on a teammate there.
- **Midfield hold.** The Defender bot shadows at about 4 m and almost never touches anyone, so
  defense had no effect on the score. The hold award gives the role a measurable value without
  claiming it blocks anything.
- **Balance by points, last.** Rule effects do not feed back into bot decisions, so hang (6 / 16)
  and hold (5) values and the ranking thresholds were tuned on fixed trajectories. Checked on
  seed 1: a copy with different hang, recycler and hold points logged the same events at the
  same ticks.

## Deviations from the brief

- Teleop is `open` (25 s) plus four 20 s shifts, not a single Drive phase. Total 105 s.
- A 3 s Coast `settle` phase follows the endgame for the hang assessment, so a match is 15,300
  ticks, not 15,000.
- The hash pins are compared on linux x86_64 only and reported as *ignored* elsewhere. PRD.md
  states that cross-platform bitwise determinism is not a V1 promise, the engine calls the
  platform libm outside Rapier, and the pins come from a linux binary. A 150 s six-robot match
  would very likely diverge on another OS without any engine change. This was not tested on
  another platform.
- Blue has no Defender or Hybrid. The match has one of each, both red.
- The arm robot is not the differential one (see design decisions).

No deviation from docs/FIDELITY_SPEC.md: the season uses none of its fields.

## Known limitations

- Ranking points are not symmetric between the alliances. In the 42 seeds blue's ranking ran
  from 1 to 6 and red's from 0 to 4: red never earned `rp_volume` (83 to 96 entries against a
  threshold of 100; blue reached it in 18 of 42) and never `rp_builder` (its Defender lifter
  shelved 4 or 5 of the six seats; blue shelved six every time). Red's ranking varies only
  through win, tie and `rp_auto` (23 of 42; blue 32 of 42). Compare ranking points between
  concepts on the same alliance, or use the mirrored control, not blue against red.
- R3 contributed exactly 79 points in each of seeds 1 to 10; its score does not vary with the
  seed there.

- Synthetic. Not any FRC game, field or robot. Scores from it say nothing about a real season.
- Robot numbers are illustrative, not measured. Shot accuracy is about 99 %; the only scatter is
  `elevation_spread`.
- Bot-only evidence. No human drove it, and it was never opened in the desktop app, so staging
  and clearances were not checked in the 3D view.
- The pins hold on the platform they were recorded on. On another platform, verify by building
  812fab1 there and comparing, not by re-pinning.
- The keep foul and the contact counter are lightly exercised: zero fouls and six contacts in 42
  seeds.
- The Defender's contribution is the midfield hold award and the high hang. It does not
  measurably slow the opposing alliance.
- Hoppers spend up to about 5.7 s (seeds 1 to 10) hunting for alignment at their spot. Bot
  traps of the kinds listed above were designed out for the seeds checked, not proven absent:
  a ball resting in a corner can still hold a bot there on some other seed. The idle and
  per-robot figures were checked on seeds 1 to 10; the 42-seed run checked completion,
  conservation, timing, scores and events only. A 42-seed idle check on the same layout before
  the final point tuning (points do not change trajectories) found a maximum of 748 ticks.
- No `evidence` block: there is no manual to hash. `validate-season` therefore reports three
  coverage rows (field, supply, robots) as unmapped.
- Timing was measured on a shared 4-core container while other builds ran.

## Review record (adversarial review of 31893cc)

Re-run in this container by the reviewer, not taken from the implementer's report:

- 812fab1 binary against the worktree binary, seeds 1, 2, 3, 42, 43: every `smoke` field equal
  except the three timing fields; `--events` files byte-identical; values equal the pins.
- `seasons/arena.json` SHA-256 is `ec4cbfe2…74ec`; the file was not changed by the review.
- 42 seeds (1 to 40, 42, 43): all completed and conserved, no overrun, 42 ledgers, 13 ranking
  pairs, blue 23 / red 18 / 1 tie, scores 281 to 322, p99 201 to 341 µs, 6 contacts, no keep
  foul, both alliances credited a hang in all 42.
- Health report: 1 passed in 19.8 s, per-robot figures as tabulated above.
- fmt, clippy (`-p frc-sim --all-targets -D warnings`), `cargo test -p frc-sim` and the schema
  comparison: results in the reviewer's hand-off.

Changes made: two structural tests (requirements and point symmetry) that read the JSON
directly; a season-file hash guard at the top of the pin test; the health report's idle limit
cut from half a match to 1500 ticks and a credited-hang assertion added; the ranking asymmetry
and R3's constant score added to the limitations above. No pin, season value or existing test
was changed.

Left open: the pin test is ignored outside linux x86_64, so on the owner's macOS machine this
anchor only checks replay determinism and structure, not equality with the pre-extension
engine. Closing that needs 812fab1 built and recorded on macOS.
