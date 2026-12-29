# How the mechanism bench works

What the bench computes, what it leaves out, and how close it comes to results that can be worked
out by hand. The code is `src/soft.rs` (one deformable piece), `src/bench/solve.rs` (the mechanism),
`src/bench/report.rs` (many trials) and `data/materials.json` (treads and game pieces).

The bench has not been compared with a real mechanism. Every accuracy figure below is against a
formula or a finer run of the same model. Use it to compare designs and to find ones that clearly
work or clearly do not, then build the part.

## 1. The game piece

A piece is a coarse mesh of tetrahedra carrying a finer skin of surface points. A ball has 125
nodes and 362 skin points. All contact happens at the skin: at its points, and for rollers, pulleys
and the ends of walls also along the line where they meet a triangle between its points. The thinnest
piece allowed is 5 mm.

Each tetrahedron is a neo-Hookean solid stepped with extended position-based dynamics (Macklin,
Müller and Chentanez, 2016; the stable neo-Hookean form after Macklin and Müller, 2021):

- Shape energy per volume: `G/2 (|F|² - 3)`, with F the deformation and G the shear modulus.
- Volume energy per volume: `2 G (ln J + g/J)` up to a constant, with `J = det F` and `g = 1.5`.
  It acts like a Poisson ratio of about 0.375 and stiffens as the material is crushed. Below 10 %
  of the original volume it stops stiffening, so an absurd squeeze stays finite.
- One pass per substep over all elements, taken in both orders and averaged.
- Each step gives back the linear and angular momentum that the solve would otherwise lose.
- `damping` is a fraction of critical damping for the main squash mode, applied along edges so
  that it cannot change momentum. The step already damps a little by itself, and only the rest is
  added. For a stiff, light piece that can be nothing, so such a piece may be damped slightly more
  than declared.

`squash` is the force between two frictionless flat plates at 10 % squash, across the smallest size
of the piece. G is found by squashing the finished mesh when the piece is built. A piece too stiff
for its weight cannot be followed at this step; it is run softer and the report says so.

Hollow balls (kickballs, inflated cubes) are treated as solid ones of the same mass. They squash
with the right force at 10 %, but roll with slightly too little inertia. Real foam also stiffens
differently at large squash.

## 2. The mechanism

A step is 0.01 s, made of 40 substeps of 0.25 ms. X is along the mechanism, Z is up, Y is across.
Turning counter-clockwise in the side view is positive.

**Rollers and belts.** Each turning shaft is one body with one speed. A follower is locked to its
parent by the gear ratio r, so its inertia J counts as `r² J` and a torque T on it as `r T`. A
motor's rotor counts by its own ratio squared.

**Motor.** The current is what the voltage and back-EMF allow, then clipped to the stator limit.
Torque is proportional to current less friction loss. Efficiency (0.9 when not given, an estimate)
always works against the direction power flows. If the catalog gives no rotor inertia, 6e-5 kg m² is
used, also an estimate.

**Tread.** An elastic foundation: a surface point squashed into the tread by d feels
`stiffness × d × area`, until the tread is flat against its hub. Piece and tread therefore share the
squash by their stiffness. Area is shared out between points and lines so that a roller sunk by d
into a flat face of length L feels close to `stiffness × L × 4/3 × d × √(2 d R)`.
While surfaces part faster than 0.05 m/s the tread returns 25 % less
force than it took (an estimate; wheel elastomers return 70 to 85 % of the energy). Dents are kept
in 64 cells around the rim and 8 across, turn with the roller, and fade with a time constant of
4 ms (an estimate). The surface moves at ω times the full radius however far it is squashed, like
a belt or skin that does not stretch.

**Friction.** Coulomb friction against the moving surface, at each contact, so parts of one
contact can stick while others slip. The coefficient between two materials is the square root of the
product of theirs. There is no separate static coefficient.

**Pivots.** One angle each, with inertia, weight (`gravity × cos(angle)`), a spring, a preload,
damping and hard limits. They carry rollers, belts and walls.

**Walls, side plates and floor** are rigid. The floor may move, which stands for driving.

**Contact solve.** Three passes over all contacts per substep. Each contact starts from 95 % of its
last impulse. What is already inside something solid is moved out at 1 m/s at most, so a corner buried
in a piece cannot throw it. Two pieces push each other at a point of one and the nearest spot on the
skin of the other, along that face.

**Feed.** Each piece starts at the feed point with an offset across, an offset along and a tilt
drawn from the seed and piece number. The same bench and seed always give the same trial. The start
may overlap a part by at most 0.1 mm anywhere in the spread along the path. A later piece waits while
another piece, or an arm that has swung there, is in the way.

## 3. How a trial is judged

| Outcome | Meaning |
|---|---|
| Fed | The centre of the piece crossed the goal line. |
| Stalled | It is held against a driven roller or belt that averaged under 10 % of its free speed over the last 0.25 s, or was pushed backward. |
| Jammed | It is held, or time ran out, while it was still touching something in the mechanism. |
| Lost | It touched a roller or belt and then left without crossing the goal, or lies free on the floor. |
| Missed | It never touched a roller or belt, or could not enter before the time limit because its turn came too late or something blocked the way. |

Held means it stayed within 8 mm for 0.5 s. A piece is out of the mechanism 0.3 m beyond its edge. A
trial ends when every piece is settled and no arm is still swinging, or at the time limit.
A piece that is still moving when time
runs out counts as jammed, so give slow mechanisms enough time.

Feed time runs from first roller or belt contact to the goal line. A piece that gets there without
touching either is fed, but has no feed time.

## 4. Reports

The success rate is per piece. Its 95 % interval is Wilson's, with Student's t, and counts trials
instead of pieces, because pieces in one trial affect each other. Twenty perfect trials give 82 to
100 %, not 100 to 100 %.

A robot can be set from 10 trials or more:

| Stage | Robot field | Taken from |
|---|---|---|
| Intake | `reliability.intake_success` | success rate |
| | `profile.pickup_ticks` | median feed time |
| Feed | `equipment.transfer_ticks` | fastest feed time, when the robot has equipment |
| | `reliability.transfer_delay` | the rest: mean, spread, least and most |
| | `reliability.jam_chance` | share not fed, at most 0.5 |
| | `reliability.jam_ticks` | 1 s, marked as an assumption, only if the robot has none |
| Shooter | `profile.launch`, `profile.elevation` | mean exit speed and angle |
| | `reliability.shot_speed_sd` | spread of exit speed over its mean, at most 0.2 |

**Does it change a match the right way?** A better and a worse mechanism of each kind were run on the
bench, written into the first robot of the arena season, and compared over 32 paired seeds with
`frc-sim experiment run`. Points are that robot's own.

| Pair | What the bench found | Points, better to worse | Change, 95 % interval |
|---|---|---|---|
| Intake example, and one with little grip and little time | 95 and 40 % taken in | 227 to 197 | -40 to -20 |
| Indexer example, and one at 15 % of the voltage | 0.8 and about 5 s to feed | 242 to 232 | -19 to -2 |
| Shooter with a short hood, and one at 60 % of the voltage | 7.7 and 4.1 m/s | 211 to 0 | -218 to -204 |

The slow indexer costs little because this robot mostly waits for pieces. The shooter example as it
comes shoots at 30 degrees, which is too flat for the arena's goal, so a robot set from it never
shoots there: a robot needs a shooter that fits its goal. The indexer that stalls feeds nothing and
cannot be written into a robot; the bench refuses with `E_BENCH_NONE`.

## 5. Accuracy

Measured in release mode. `tests/bench.rs` checks each row with a tolerance; for a roller on a flat
face that is 35 %.

| Check | Bench | Expected |
|---|---|---|
| Force at 10 % squash, 60 N ball | 59.4 N | 60 N |
| Same: cone, ellipsoid, box | 96.4, 80.5, 149.9 N | 100, 80, 150 N |
| Same: long tube, flat ring | 1984, 100.3 N | 2000, 100 N |
| Tread sinking under a weight | 2.00 mm | 1.96 mm |
| Roller pressed into a flat face, three treads | 1.05, 3.36, 0.175 mm | 1.35, 3.56, 0.189 mm |
| Box sliding over rollers after friction | 0.320, 0.321 m/s | 0.323 m/s |
| Sliding block after friction | 0.822 m/s | 0.823 m/s |
| Sliding ball once it rolls | 2.063 m/s | 2.143 m/s (5/7 of the start) |
| Current of a roller that cannot turn, 1 V | 8.71 A | 8.75 A |
| Same with a 6 A limit | 6.00 A | 6 A |
| Geared roller holding a load, four gearings | 5.70 to 5.71 A | equal to each other |
| Box on a belt | 1.487 m/s | 1.486 m/s |
| Ball rolling under a lid on that belt | 0.744 m/s | 0.743 m/s |
| Ball squeezed 29 % between belt and roof | 0.505 to 0.506 of the belt | 0.5 |
| Shot from two wheels at 7.43 m/s | 7.81 m/s | about 7.43 m/s |
| Shot from one wheel and a wall | 3.50 m/s | about 3.71 m/s |
| Free spin at 67 rad/s for 1 s | angular momentum off by 0.02 % | unchanged |
| Bouncing with no motor | energy never rises by more than 0.5 mJ | 0 (a ball carries 630 mJ) |

The two-wheel shot leaves faster than the wheels because the squashed ball springs forward as it is
let go. Part of that is lost to the step, so the default is a few percent low here.

More checks against results worked out by hand, also in `tests/bench.rs`:

| Check | Bench | Expected |
|---|---|---|
| Belt under a load, 0.8 and 0.95 of the voltage that just carries it | 0.00, 0.28 rad/s | 0, it stalls |
| Same at 1.25 and 2 times that voltage | 6.60, 26.7 rad/s | 6.73, 26.9 rad/s |
| Boxes fed as fast as the way in clears, belt at 0.59, 1.19, 2.38 m/s | 4.35, 8.33, 16.7 a second | in proportion, and below 5.9, 11.9, 23.8 nose to tail |
| 1 kg block gripped with 9.81 N, friction 0.25, 0.4, 0.47 | falls at 5.02, 2.11, 0.78 m/s² | 4.91, 1.96, 0.59 m/s² |
| Same with friction 0.53 and 0.7 | creeps at 7.6 and 1.1 mm/s | 0, it holds from 0.5 up |
| Shot from two wheels with 0.21, 0.45, 1.25 and 8.05 kg of inertia at the rim, no motor to speak of | 5.89, 7.38, 8.38, 8.80 m/s | 5.29, 6.07, 6.82, 7.32 m/s if the ball left at the speed of the rims; at most 7.57, 9.15, 10.6, 11.7 m/s by energy |
| Each example and its mirror image, 16 seeds | same count of pieces fed within one; feed time and speed within their spread | the same |

So friction is low by 1 to 2 % of the weight, and a grip that only just holds creeps. With a very
grippy tread the ball springs off up to a quarter faster than the speed it would share with the rims,
inside what energy allows. That has not
been compared with a real shooter.

**Odd sketches.** A test makes 300 random mechanisms of every kind of part and piece, over most of the
allowed ranges, of which 246 are valid, and plays each. All end, every number stays finite, and what
moves never has more energy than the motors, the floor and the pieces brought in. Another 1,472 valid
ones were played once with the same result. Before the 1 m/s limit above, 3 of the first 246 broke the
energy rule. The worst was a cone forced over the end of a wall, which left at 20 m/s with 131 J from
nowhere.

**Stored energy.** The solver's own figure for the energy in a squashed piece (`Body::elastic`) is too
high. A substep lets a light, stiff element give more than the material law says, and the calibration
makes up for that with a stiffer law. Compared with the work of two plates pressing, the figure is on
the bench's mesh 1.0 to 1.3 times the work at 20 % squash and up to 1.8 times at half. On the light
mesh of a match it is 1.1 to 2.3 times at 20 %, 7 times for a cone, and without meaning beyond that.
Forces, squash, currents, times and speeds do not come from it. It was used in one place, to decide when
a piece that touches nothing has settled and may fly on as a rigid one. That now goes by how strained the
material is. All five examples gave the same report over 40 seeds after that change, except for the
seventh digit of two figures. `Run::energy` still adds it up, but only tests read that. The check above
uses the energy of what moves instead.

**Direction.** A ball rated 60 N takes 53.6 to 60 N at 10 % squash depending on which way it is
turned. A cone varies more, from 81 to 107 N for 100 N.

**Step size.** Compared with steps half and a quarter as long:

- Every example keeps its verdict: with 8 seeds, the same number of pieces is fed, within one, at half
  the step, at a quarter, and at a quarter with every element cut in eight. The indexer with the low
  roof stalls every time in all of them.
- Feed time agrees within 2 % for the indexer and shooter examples, exit speed within 1 % for the shooter
  and 5 % for the indexer, finer mesh included.
- Feed times of the intakes move by less than their seed-to-seed spread. Their exit speeds are not
  settled: 3.4 m/s against 3.6 for the two-roller intake and 2.8 against 2.5 for the sprung one, an
  error of up to 15 %. No robot field uses intake exit speed.
- Drag on a ball in a tight gap is 0 to 12 % low for squashes of 29 to 48 %, and a fifth low at 58 %.
- The roof height at which a low-roof indexer stops stalling is about 0.7 mm lower than with half the
  step. Seeds hardly differ there, so within that millimetre half the step turns nearly every fed
  piece into a stalled one.

So counts of fed and stuck pieces change by less than the seed-to-seed spread where seeds differ, as
in an intake cut off just as pieces arrive, but not close to stalling.
Within about 10 % of the stall point,
or with a time limit that falls just as pieces arrive, a finer step can change the result for many
seeds. Read a bench that close to the edge as undecided, and give the design more margin.

## 6. Speed

One core of a shared cloud machine:

| Bench | Times faster than real time |
|---|---|
| Three balls, six rollers, always touching | 3.0 |
| Two-roller intake example | 6.3 |
| Indexer example, three balls on a belt | 3.7 |
| Shooter example | 5.9 |
| Sprung intake example | 11.5 |

Building a ball takes 64 ms, once per report. Trials run in parallel, one per core.

## 7. What is not modelled

- Air drag, and spin lift after a shot. The exit speed is right at the wheel, not at the target.
- Belt slip on pulleys, belt sag, chain slack, bent shafts and plates.
- Heating of motors and battery sag. Set the voltage you expect under load.
- Wear, dust, damage and permanent set of pieces and treads.
- Flaps, brushes, strings, and wheels whose webs fold over. A webbed wheel is a softer solid tread.
- A motor on the frame that drives a roller on an arm through a belt or chain. A motor that rides
  on the arm is modelled when the sketch says so (below); one on the frame pulls the arm through
  the belt, by an amount that depends on where the pulleys are, and that is left out.
- A roller's own inertia turning its arm when it speeds up or slows down, apart from the motor's
  torque.
- Motion of the robot apart from a floor that moves at a constant speed.

Two things that were on this list are modelled since December 28, 2026, because they change answers
about stalls and compression:

- **Wheels with gaps.** A shaft with separate wheels is one roller for each wheel, each with its
  own part of the width (`span`), geared one to one (`bench::wheels`, "Separate wheels" on a
  roller's panel). A bench made from CAD does this by itself when the wheels cover less than 60 %
  of their shaft. A piece that meets a gap touches no wheel. On the flywheel example, two 40 mm
  wheels at the ends of the 300 mm shaft shoot 0 of 18 balls where the full roller shoots 18 of 18
  (`tests/bench_sweep.rs`).
- **A motor that rides on its arm** (`Motor.on_arm`, "Motor sits on" for a roller that is on a
  pivot). The torque the motor puts on its roller comes back on the arm the other way round. On
  the sprung arm example the arm rides 6 % higher on average with it (0.0219 against 0.0206 rad,
  6 seeds, the same way in every one) and all 20 pieces still feed. It is off unless the sketch
  says so, so saved sketches run as before. The motor's speed is taken against the frame, not the
  arm, which is right to within the arm's own slow swing.

## 7a. Sweeps

`src/bench/sweep.rs` tries one setting of one part at 2 to 15 values: its place along or up, its
radius, or the voltage, gear ratio or current limit of its motor. Every value is a full report
over the same seeds.

- A value **feeds** with at least 90 % of pieces through. With half or fewer it is named after
  what most pieces did: stalls, jams, falls out, never reaches. In between it feeds "only some of
  the time". A value at which the sketch cannot be built is a point with its reason, not an error.
- **The range that works** is the run of values that feed which holds the sketch as it is, or the longest when none does, first to last as tried. Other runs are named. It never
  reaches between two values. An end where the sweep stopped while it still fed is called not
  known.
- **Room to spare** is how far the sketch is from the nearer end where a value was seen to fail, as
  a share of the range. Under 10 % counts as none, because within a tenth of a stall point a finer
  step can change the result (section 5).
- **Only luck.** The best and the worst value are compared try by try on the same seeds with the
  exact sign test. If chance alone would do as much one time in 20 or more, the sweep says that
  the values cannot be told apart with this many tries. Ten tries cannot separate 20 of 20 from 16
  of 20; it says so and still shows the range.
- A voltage is how hard the motor is driven, 0 to 12. The direction stays as the sketch has it.

**What a result is tied to (`src/bench/cut.rs`).** A test or sweep is kept with a stamp: a hash
of the whole sketch that ran, the CAD revision, a hash of what that revision and its setup draw
for the chosen parts (motor, ratio, catalog tread, parts left out, pose), a hash of the parts
beside the mechanism, the piece and the number of tries. The cut list counts a result only while
all of that is unchanged. Otherwise it is out of date and the list is not ready. A sweep counts
as a shown margin only with at least 10 tries, the sketch among the values tried, a range of more
than one value, and 10 % of room to a value that failed, with the best and worst value told
apart. A sweep in which every value fed found no edge: it is a note, not a margin, and blocks
nothing. A new sweep of a setting replaces an earlier one only when it covers the values that one
tried. A value within 2 µm (or 0.0001 V, A or ratio) of the sketch's
own is run as the sketch itself.

A joint of the setup counts as tested only when all of this holds (`cut::checklist`, `drove`):
its own roller or belt is an element of the sketch; the setup states a motor and a ratio for the
joint, and the bench ran that element with that motor, that number of motors and that ratio, its
own or through the roller it is geared to; the motor was powered; and the recorded trials show
that a piece pressed into it (`Report.loads`, the deepest squash of its tread), not merely that
the drawn path passes it. A roller of the sketch with no joint, a test that drove no joint, and a
start or goal line moved from what the CAD gives keep the mechanism open. Gearing and a shared
shaft line never make another joint tested.

Every other joint is named in one of five lists and never passed over. A bare shaft, with only
gears, pulleys, bearings or a motor on it, no role of its own, the same motor and a ratio that
agrees with the CAD's gearing, goes along with the tested joint it drives. A roller with no motor
in the setup holds nothing back when nothing in the CAD gears it to one; the bench then lets it
turn freely too. Wheels, the forks they steer on and shafts
geared to them are the drive, which the bench does not test. A role the bench cannot test, such
as a climber, an arm or an elevator, stays untested, so such a robot is never called ready as a
whole: the list then says which mechanisms passed and which the bench cannot speak for.
Everything else is simply not tested. Every list says that a pass is a simulation result with a
range, not a guarantee.

On the team robot of `tests/workflow.rs` with the arena's ball the intake feeds 16 of 20 as drawn,
20 of 20 with its front roller 10 to 30 mm lower, and loses pieces again at 40 mm. With the stack
game's ring, which is stiff, every value stalls the motor at its 40 A limit, and the sweep says
that no value got a piece through.

## 8. Materials

`data/materials.json` holds the numbers and says for each what was measured and what is guessed.

Tread stiffness comes from hardness. Gent's relation gives the modulus,
`E = 0.0981 (56 + 7.62336 S) / (0.137505 (254 - 2.54 S))` MPa for Shore A hardness S. The foundation
stiffness is `(4/3) E × fill / depth`, where fill is the share of the tread that is rubber.
**All tread frictions and fills are estimates.**

Sizes and most masses of the game pieces come from the official game manuals. The masses of the
2025 algae, 2019 cargo and 2016 boulder are estimates. **Every squash force is an estimate**, with
its reasoning in the file. The best supported is the 2026 fuel, from a FIRST and AndyMark inspection
report whose chart gives a spring rate without a unit; it was read as pounds force per inch.

To replace an estimate, press the piece between two boards on a scale until it is 10 % thinner and
enter that force in newtons as `squash`. For friction, tilt a board covered in the tread until the
piece slides without rolling; the tangent of that angle is the coefficient for the pair.

## 9. In matches

With `soft_pieces` on, a match uses the same soft body for pieces that are being squeezed
(`src/physics/soften.rs`). This has not been compared with a real robot either. With the switch off,
matches are the same to the bit as before it existed.

**When a piece turns soft.** Two sides have to push against each other through it. The load that
counts is the one that would squash it by 3 %, going by its own force curve, and at least four times
its weight. It has to last two steps, or be clearly on its way: something that would be stopped by
the piece in this step, at twice that load. That looks one step ahead, before a fast robot touches the
piece, and through a row of up to six others, whether those can deform or not. A bounce, a rolling
piece and a small heap stay rigid.
The piece turns rigid again after five steps with less than 40 % of that load and hardly any squash
or wobble left. At most 24 are soft at once, the hardest squeezed first, then by order of creation.
Counts decide, never the clock, so a seed gives the same match on any number of threads.

**How it is coupled.** Before each step of the rigid engine, the soft pieces take 10 substeps of 1 ms
(20 of 0.5 ms, and at most 12 pieces, if a piece of the season needs it). Their skin is pushed out of
the real colliders of robots, field, blocks and other pieces, which move and give way during those
substeps. Whatever a piece gives a body it gets back with the opposite sign, and the body receives
the sum as a force over the step. The rigid engine leaves a soft piece's contacts alone but still
reports them, and its rigid body follows the soft one, so sensors, scoring and possession do not
notice. The mesh is lighter than the bench's: 33 nodes for a ball.

**The hard limit.** At 55 % squash the piece counts as a solid puck, and the two things on either side
stop closing on each other. Without this, a 52 kg robot at 5 m/s would push the mesh inside out. The
same limit holds along a row of soft pieces, for whatever stands at its two ends, and around the solid
middle of each piece, so two pieces cannot be pressed into one. A tube has no solid middle: there the
limit is on the thickness of its wall. A corner or a hard ball can dent a piece somewhat further in one
place. The substeps also know what the robots and pieces around a soft one rest against, up to three
contacts further on, or a light piece would be pushed through the wall behind it. Parts thinner than
12 cm, such as a 1 cm plate, get an extra check that a fast piece stays on its own side.

Measured in release mode; the tests beside the code check each with a tolerance:

| Check | Match | Expected |
|---|---|---|
| Fuel ball under a 70 N plate | 8.5 % squash | 10 % |
| Same, 150 N, 300 N, 600 N | 15.6, 29.0, 42.1 % | 16.6, 26.4, 41.9 % (`squash^1.5`) |
| Push of the ball back on the plate | within 3 % | the plate's weight |
| Two robots crushing a ball in the air | momentum off by under 0.0001 m/s of the whole | 0 |
| Their energy while they do | never above 100.1 % of the start | at most 100 % |
| 52 kg robot into a ball on the wall at 1, 3, 5 m/s | squash 51, 59, 58 %, back at 0.80, 0.72, 0.41 m/s | no more than it came with |
| Same into rows of 1 to 4 pieces, five kinds, at 3 and 5.3 m/s | squash at most 63 %, none through the wall, no energy gained | the same |
| Same into 72 balls stacked against the wall, at 3 to 5 m/s | none through the wall, squash at most 52 % | the same |
| Same into a ball, cube or algae on a 1 cm plate, at 1 to 5 m/s | none through the plate | the same |
| Robot standing on four balls | 126 mm up | 128 mm |
| Cube and note kept soft for a whole drop | rest within 20 mm and 1 mm of the rigid one | same place |

A ball kept soft through a drop comes to rest at the same height but rolls off by up to half a metre
first, because its mesh is not quite round. In a match a dropped ball stays rigid.

**What is not modelled, or only roughly:**

- The light ball takes 58 to 84 N at 10 % for a declared 70 N, depending on which way it is turned, and
  67 N on average.
- A piece too hard for its weight stays rigid. Of the pieces on file that is the 2025 coral.
- A piece that would squash 10 % under less than four times its own weight stays rigid: it could not
  hold its shape on the floor.
- Beyond 55 % squash nothing gives. A real piece might be damaged there. In a game with `engine_rules: 2` a piece squashed past its `max_squash` is written to the ledger as `Crushed`; otherwise `max_squash` is ignored in matches.
- Robots, bumpers, field and mechanisms stay rigid. Bumper foam does not add its own give.
- A robot's intake takes a piece as it did before. Rollers do not grip or squash it here; that is what
  the bench is for.
- Other forces on a pushed body, such as wheel grip, are taken from the last step during the substeps.
- A sliding field block that leaves a piece less room than it has when solid, about half its size,
  wins: the piece is pushed out through something, as a rigid one is.
- Energy can still grow in rare crashes of several pieces, for example when two rings thread each other
  and spring apart. In a random search of about 2,600 crashes with invented masses, stiffnesses and
  damping, 8 gave a robot and its pieces more than 2 % extra energy, up to 43 %, and 2 lost a piece
  through the wall or floor while it was soft. None of those 10 was a real piece as listed. That search
  was made before the last change to the light ball's solver and has not been repeated.
- The rigid engine now and then lets a flying piece fall through the floor, with the switch on or off.
  The floor is a 0.2 m slab, and a piece pressed past its middle is pushed out underneath. A game that sets
  `engine_rules: 2` gets a 2 m floor, which pushes such a piece back up (test in src/physics.rs). The
  crowded search that counted the losses has not been repeated with it.
  Soft pieces that have turned rigid again can be lost that way too, and are not in the count above.
- Energy is judged by what moves. The solver's own figure for the energy stored in a piece is far too
  high on this mesh (section 5), so nothing is decided by it.
- The picture shows one stretch and turn for the whole piece, so flattened ends look less flat than
  they are.

**Speed.** In ordinary play on the official 2026 field, six box robots with soft pieces run in real time
on one core of the machine below. Six robots with the CAD of real robots nearly do: a match has a few
dozen slow steps and can fall up to 0.06 s behind. Ramming a big heap of balls into a wall is slower than
real time.

A step has to take under 10 ms for real time. These are times of the engine alone, without drawing, on
one core of a shared 2.1 GHz cloud machine with other work on the other cores. A Mac has not been timed.
Each match was played three times and each step counted at its fastest. The 2026 rows are three seeds
of a 166 s match with six bot robots, so 49,800 steps. In the first two CAD rows every robot has the CAD
of a small made-up robot from the tests, and each match was played twice. The two rows after those are
five public CAD files of real robots (FRC 299, 2930, 3737 and 6036 and the WCP 2026 concept). Each was
put on all six robots for one match of seed 1, so 83,000 steps. The collision shapes of one such robot
are 34 to 48 solids with 1,000 to 1,300 corners. The 400-piece season is synthetic: the arena with its
floor covered, one seed of 153 s.

| Season | Pieces | All matches | Mean step | 99 % of steps under | Worst step | Steps over 10 ms | Soft pieces, mean and most |
|---|---|---|---|---|---|---|---|
| Official 2026, rigid | 408 | 38.0 s | 0.76 ms | 1.4 ms | 2.6 ms | 0 | 0 |
| Official 2026, soft | same | 59.8 s | 1.20 ms | 4.8 ms | 9.1 ms | 0 | 0.91, 24 |
| Same with a made-up CAD robot, rigid | same | 37.7 s | 0.76 ms | 1.5 ms | 2.6 ms | 0 | 0 |
| Same with a made-up CAD robot, soft | same | 60.3 s | 1.21 ms | 4.5 ms | 12.3 ms | 15 | 0.87, 24 |
| Same with real robots' CAD, rigid | same | 112.8 s | 1.36 ms | 3.8 to 5.3 ms | 9.6 ms | 0 | 0 |
| Same with real robots' CAD, soft | same | 152.0 s | 1.83 ms | 6.5 to 8.0 ms | 14.4 ms | 133 | 1.34, 24 |
| Arena, rigid | 72 and those in reserve | 1.8 s | 0.12 ms | 0.21 ms | 0.38 ms | 0 | 0 |
| Arena, soft | same | 2.2 s | 0.15 ms | 0.39 ms | 1.4 ms | 0 | 0.04, 5 |
| Synthetic, rigid | 400 and those in reserve | 6.2 s | 0.41 ms | 0.73 ms | 1.8 ms | 0 | 0 |
| Synthetic, soft | same | 10.3 s | 0.68 ms | 3.1 ms | 6.5 ms | 0 | 0.42, 24 |

The 15 slow steps with the made-up CAD robot put the match 8 ms behind a steady clock at most, less than
a frame of a 60 Hz screen. With the real robots' CAD a match had 9 to 50 slow steps and was at most 5 to
12 ms behind, but 63 ms with the WCP robot. On the official field a step takes 0.9 ms on average with nothing soft, 1.3 ms with
one soft piece, 2.4 ms with 4 to 6, 3.5 ms with 7 to 12 and 7.2 ms with 19 to 24.

These matches are not the worst case. A robot ramming 72 or 96 balls stacked against the wall at 3 to
5 m/s makes 24 pieces soft that all touch each other. About a fifth of the steps with something soft
then go over 10 ms, the worst takes 28 ms with 72 balls and 50 ms with 96, and the match falls up to
65 and 108 ms behind. So such a moment stutters. In a match without a clock, as in an experiment, it only
takes longer. Four cubes crushed together have reached 15 ms. The time goes into finding and holding
the contacts between soft pieces, so it grows with the number of soft pieces that touch each other.
Tried on the same heaps, a limit of 12 soft pieces instead of 24 took that to 2 and 9 % of the steps, a
worst step of 13 and 21 ms, and at most 5 and 17 ms behind. It was not adopted, because the other
squeezed balls would then stay hard.

Run the matches again with
`cargo test --release --locked -p frc-sim --test soft_match -- --ignored --nocapture bench_`. To time
another season, set `SOFT_SEASON` to the folder of an installed season, `SOFT_SEEDS` to the number of
seeds and `SOFT_RUNS` to the number of times each is played. It also takes a season file, such as one that
`frc-sim robot apply` wrote. The heap is timed by
`cargo test --release --locked -p frc-sim --lib -- --ignored --nocapture bench_a_heap`.
