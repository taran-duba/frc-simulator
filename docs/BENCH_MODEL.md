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
last impulse. Two pieces push each other at a point of one and the nearest spot on the skin of the
other, along that face.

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

**Crushed corners.** Where a hard corner or edge is squeezed into a roller, one element can be crushed
for a few milliseconds, and `Run::energy` then reads high: for the largest boxes by up to 0.5 J of
16 J, for a 0.3 kg box once as double. It goes back down and moves nothing faster: after 50 ms no test
has kept any of it.

**Direction.** A ball rated 60 N takes 53.6 to 60 N at 10 % squash depending on which way it is
turned. A cone varies more, from 81 to 107 N for 100 N.

**Step size.** Compared with steps half and a quarter as long:

- Feed time and exit speed agree within 2 % for the indexer and shooter examples.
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
- The pull of a roller on the arm that carries it, beyond the contact force: spinning it up does not
  turn the arm.
- Rollers with gaps between wheels: a roller grips over its whole `span`.
- Motion of the robot apart from a floor that moves at a constant speed.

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
| Same, 150 N, 300 N, 600 N | 15.6, 27.9, 43.3 % | 16.6, 26.4, 41.9 % (`squash^1.5`) |
| Push of the ball back on the plate | within 3 % | the plate's weight |
| Two robots crushing a ball in the air | momentum off by under 0.0001 m/s of the whole | 0 |
| Their energy while they do | never above 100.1 % of the start | at most 100 % |
| 52 kg robot into a ball on the wall at 1, 3, 5 m/s | squash 51, 59, 58 %, back at 0.80, 0.72, 0.37 m/s | no more than it came with |
| Same into rows of 1 to 4 pieces, five kinds, at 3 and 5.3 m/s | squash at most 63 %, none through the wall, no energy gained | the same |
| Same into 72 balls stacked against the wall, at 3 to 5 m/s | none through the wall, squash at most 52 % | the same |
| Same into a ball, cube or algae on a 1 cm plate, at 1 to 5 m/s | none through the plate | the same |
| Robot standing on four balls | 126 mm up | 128 mm |
| Cube and note kept soft for a whole drop | rest within 20 mm and 1 mm of the rigid one | same place |

A ball kept soft through a drop comes to rest at the same height but rolls off by up to half a metre
first, because its mesh is not quite round. In a match a dropped ball stays rigid.

**What is not modelled, or only roughly:**

- The light ball takes 61 to 88 N at 10 % for a declared 70 N, depending on which way it is turned.
- A piece too hard for its weight stays rigid. Of the pieces on file that is the 2025 coral.
- A piece that would squash 10 % under less than four times its own weight stays rigid: it could not
  hold its shape on the floor.
- Beyond 55 % squash nothing gives. A real piece might be damaged there; `max_squash` is ignored.
- Robots, bumpers, field and mechanisms stay rigid. Bumper foam does not add its own give.
- A robot's intake takes a piece as it did before. Rollers do not grip or squash it here; that is what
  the bench is for.
- Other forces on a pushed body, such as wheel grip, are taken from the last step during the substeps.
- A sliding field block that leaves a piece less room than it has when solid, about half its size,
  wins: the piece is pushed out through something, as a rigid one is.
- Energy can still grow in rare crashes of several pieces, for example when two rings thread each other
  and spring apart. In a random search of about 2,600 crashes with invented masses, stiffnesses and
  damping, 8 gave a robot and its pieces more than 2 % extra energy, up to 43 %, and 2 lost a piece
  through the wall or floor while it was soft. None of those 10 was a real piece as listed.
- The rigid engine now and then lets a flying piece fall through the floor, with the switch on or off.
  Soft pieces that have turned rigid again can be lost that way too, and are not in the count above.
- Energy is judged by what moves. The solver's own figure for the energy stored in a piece reads up to
  four times the work done on it at a hard squash, so it is not used for that.
- The picture shows one stretch and turn for the whole piece, so flattened ends look less flat than
  they are.

**Speed.** One core of a shared 2.1 GHz cloud machine, seed 1, with other work running on the other
cores. Each match was played three times and each step counted at its fastest. A step has to take
under 10 ms for real time. The 400-piece season is synthetic: the arena with its floor covered.

| Match of 153 s | Pieces | Whole match | Mean step | 99 % of steps under | Worst step | Steps over 10 ms | Soft pieces, mean and most |
|---|---|---|---|---|---|---|---|
| Arena, rigid | 72 and those in reserve | 2.0 s | 0.13 ms | 0.24 ms | 0.46 ms | 0 | 0 |
| Arena, soft | same | 2.5 s | 0.16 ms | 0.65 ms | 1.9 ms | 0 | 0.06, 4 |
| Synthetic, rigid | 400 and those in reserve | 6.8 s | 0.45 ms | 0.81 ms | 1.9 ms | 0 | 0 |
| Synthetic, soft | same | 13.1 s | 0.86 ms | 3.7 ms | 6.6 ms | 0 | 0.56, 17 |

Both run faster than real time throughout. They are not the worst case. A robot ramming a stack of 72
or 96 balls against the wall at up to 5 m/s, which was timed apart from these matches, makes 24 pieces
soft that all touch each other. Then a step takes up to 28 ms, and 5 to 10 % of the steps with
something soft go over 10 ms, so such a moment runs slower than real time. Four cubes crushed together
have reached 15 ms. What limits it is the number of soft pieces touching each other. Run the matches
again with
`cargo test --release --locked -p frc-sim --test soft_match -- --ignored --nocapture bench_`.
