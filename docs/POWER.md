# Battery, drive motors and the driving view

A robot can carry an optional `power` block: its battery, its drive motors and the motors of its mechanisms. With it, a robot speeds up as its motors, gearing, weight, tyres and battery allow, and everything it does pulls the same battery down. Without it, or with `power.off`, a match runs exactly as before, tick for tick.

In the app: Setup, Battery and motors. The numbers are under Build, Drive. A CAD import fills in the drive when it finds the motors and the wheels. Everything else starts as a typical value, and the app names each one that is a guess.

## What it models

| Part | How | Code |
|---|---|---|
| Battery | Two connected charge wells, open circuit voltage by fill, series resistance, and two recovery parts with time constants of 1.2 s and 8.8 s | src/sim/battery.rs |
| Drive | Four driven wheels, each with its own speed, the motor's own curve, stator and supply limits, and a friction circle that speeding up, turning and holding a line share. Weight shifts with acceleration, so a wheel can lift and a robot can tip | src/sim/wheels.rs |
| Mechanisms | The shooter is a flywheel that loses speed with each piece. Intake, feeder and arm slow down on a low bus. The climber lifts the robot's weight | src/sim/electrics.rs |
| Brownout | Motors go off below 6.75 V and come back above 7.5 V. `brownout` changes the first number | src/sim/electrics.rs |

Swerve steers its wheels at a limited rate and drives any way. Tank wheels point ahead and have to scrub sideways to turn: 135 A against 37 A for the same turn in the test robot.

## Where the numbers come from

| Number | Value | Source |
|---|---|---|
| Capacity and resistance | 18 Ah, 12 mΩ | [MK ES17-12 data sheet](https://baterias.com/fichastecnicas/data-sheet-battery-mk-es17-12-18ah-12v-en.pdf) |
| Rested voltage, full and empty, growth of resistance | 12.9 V, 11.65 V, 13.8 to 24.8 mΩ | [FRC 2619, 16 batteries measured](https://www.chiefdelphi.com/uploads/default/original/3X/a/e/aebc0ed871745fcaf78df8f6a2bc12366c5f6dea.pdf) |
| Voltage recovery | shares 0.39 and 0.26 of the resistance, 1.2 s and 8.8 s | [SAE 2017-01-1211](https://19january2021snapshot.epa.gov/sites/static/files/2017-06/documents/sae-2017-01-1211-modeling-validation-of-12v-lead-acid-battery-for-stop-start-technology.pdf). Estimate: carried over from a larger AGM battery |
| Brownout | off below 6.75 V, on above 7.5 V | [WPILib](https://docs.wpilib.org/en/latest/docs/software/systemcore-info/systemcore-brownouts.html) |
| Stator limit, and supply limit of shooter and climber | 120 A, 70 A | Motor controller defaults, [CTRE Phoenix 6, 2025](https://v6.docs.ctr-electronics.com/en/2025/docs/yearly-changes/yearly-changelog.html) |
| Supply limit of a drive whose own is not known | 40 A | Estimate, see below |
| Intake current | 20 A | [CTRE's worked example](https://v6.docs.ctr-electronics.com/en/2025/docs/hardware-reference/talonfx/improving-performance-with-current-limits.html) |
| Motor curves | per motor | data/parts.json, each with its own link |

**Estimates**, each with its reason next to the constant in the code: drivetrain efficiency 0.9, rolling drag, wiring 3 mΩ, electronics 3 A, steering 20 A, swerve steering rate, wheel inset, the shooter's inertia and its 2% ready band, feeder 15 A, arm 20 A, the 40 A drive limit, and what Used and Tired mean (15% taken out; 0.58 of the capacity at 18 mΩ).

## Checked against closed form and data sheets

tests/power.rs holds all of these.

| Check | Expected | Simulated |
|---|---|---|
| Push at a standstill, 40 A and 80 A limits | 284.5 N, 616.2 N | 284.4 N, 615.9 N |
| Energy at the tyres while speeding up | 784.9 J | 784.9 J |
| Capacity at 3.06, 18 and 54 A | 15.3, 9.6, 6.3 Ah | 16.8, 9.9, 6.35 Ah |
| 50 A down to 10.5 V, fresh, used, tired | 1.3 to 12 min across 2619's batteries | 5.5, 4.1, 1.6 min |

After 200 A for a while the bus reads 8.94 V. With the load gone it reads 12.00 V, then 12.63 V and 12.87 V as it rests.

## The drive's current limit is a guess, and it matters

A CAD file shows the motors, not the limits set in code. The motor controller's own default is 70 A of supply current, falling to 40 A after a second. With that on all four drive motors, six typical robots on fresh batteries spent 4 to 28 s of a 166 s match browned out (2026 field, seeds 1 to 3) and scored about 20% less. Teams tune until that stops, so an unknown drive gets 40 A. With 40 A none of these six robots browned out in those matches. The app names the limit as a guess until you set your own under Build, Drive.

**If your code sets no limit, the robot still has one.** A Talon FX (Kraken, Falcon) has used the 120 A stator, 70 A supply and 40 A after a second defaults since the 2025 release of Phoenix 6, and a SPARK MAX ships at 80 A. The button "My code sets no limits" under Build, Drive fills in those of the drive motor, so the simulated robot browns out as often as such a robot would in this model. The SPARK figure is taken as motor current, and as an estimate for SPARK Flex too.

## A full match

`frc-sim smoke --definition SEASON.json --seed 1 --runs out.json` writes voltage, current and speed every quarter second for every robot that has the block. This is a 42 kg swerve robot with typical parts and a fresh battery, driven by a bot in the synthetic arena season, seed 1. Each point is the lowest voltage in its quarter second. In the two quiet stretches, 1:06 to 1:21 and 1:45 to 2:01, the bot waits for its goal to open.

| From | Median V | Lowest V | Mean A | Peak A | Mean m/s | Top m/s |
|---|---|---|---|---|---|---|
| 0:00 | 10.9 | 9.3 | 53 | 162 | 1.7 | 4.4 |
| 0:15 | 10.2 | 9.0 | 58 | 144 | 1.6 | 4.4 |
| 0:30 | 9.9 | 8.8 | 62 | 143 | 1.5 | 4.2 |
| 0:45 | 10.0 | 8.7 | 51 | 131 | 1.4 | 3.6 |
| 1:00 | 12.4 | 8.7 | 24 | 172 | 0.5 | 3.3 |
| 1:15 | 11.1 | 8.6 | 42 | 139 | 0.8 | 3.2 |
| 1:30 | 9.8 | 8.4 | 53 | 145 | 1.4 | 3.3 |
| 1:45 | 12.4 | 12.1 | 3 | 11 | 0.0 | 0.0 |
| 2:00 | 9.6 | 8.4 | 65 | 166 | 1.6 | 4.1 |
| 2:15 | 9.4 | 8.2 | 64 | 165 | 1.6 | 4.3 |
| 2:30 | 12.1 | 11.3 | 0 | 5 | 0.2 | 1.8 |

It used 2.0 Ah. FRC 2619 logged a real match (Figure 2 of the study above):

| | 2619's log | This robot |
|---|---|---|
| Voltage before the match | about 12.7 V | 12.9 V |
| Dips | about 9 V | 8.2 to 9.3 V |
| Voltage after the match | about 12.3 V | 12.2 V |

Read this as a sanity check, not as proof. The 40 A limit was chosen knowing that real robots seldom brown out, so the depth of the dips is not an independent result. The logged robot is years old with other motors, and its current was cut off at 74 A by its sensor, so currents cannot be compared. **No current robot has been compared yet.** To do it, set the block to a real robot's parts and put its logged voltage beside a run's.

## What it does to a match

Six robots with typical parts and fresh batteries, bots only, seeds 1 to 3, blue and red score:

| Season | Without | With | Lowest V of any robot |
|---|---|---|---|
| arena (balls) | 498-533, 519-492, 564-565 | 486-540, 501-537, 466-523 | 7.9 |
| sorting (two kinds of piece, six copies of its robot) | 15-15, 55-15, 15-15 | 60-25, 50-20, 60-25 | 8.6 |
| 2026 field (draft18) | 437-427, 389-405, 439-422 | 451-410, 372-414, 424-401 | 7.0 |

Every match finished and no robot tipped over. Three seeds are too few to call a difference in score. In sorting, robots that stood in each other's way for up to 35 s without the block came loose with it.

One step of six robots took 163 µs on average in arena with the block, 103 µs without it and 104 µs before this change (medians of seven runs on a shared 2.3 GHz Linux machine, other work running). On the 2026 field it was 816, 763 and 733 µs, with single runs from 617 to 1007. A step has 10,000 µs.

## The driving view

Setup, Driver view fills the window with the field. The cameras are your own station (behind the wall, eyes at 1.65 m), a camera that follows the robot, the whole field from above, and the robot's own view. Every entry in the strip comes from the season and the robot, worked out in src/sim/view.rs:

- A season's goals are named by their shared `label`, periods by theirs. "May close" or "may open" means it hangs on which alliance leads, and that can still change.
- A cycle runs from one scoring visit to the next. Releases less than 2 s apart are one visit (estimate).
- Sensors are the ones the engine has: a piece at the intake and a piece loaded.

Controls has a dead zone, fine control near the middle, easing in and a slow mode. All but the dead zone and the slow button start off, so the stick answers as before. If a gamepad is unplugged or the window loses focus, the robot stops and the view says so.

## Not modelled

- Motors do not heat up and breakers do not trip, so a robot can push for longer than a real one.
- The two wheels on one side of a tank drive are driven alike, not linked by one gearbox.
- Pieces on board add weight but do not move the balance point.
- A controller that restarts below 4.5 V. The motors cut out, the robot does not reboot.
- The time a controller takes to enable its outputs again after a brownout.
- Intake and shooter motors are not read from CAD. The import proposes the drive only.
