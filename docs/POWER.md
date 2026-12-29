# Battery, drive motors and the driving view

A robot can carry an optional `power` block: its battery, its drive motors and the motors of its mechanisms. With it, a robot speeds up as its motors, gearing, weight, tyres and battery allow, and everything it does pulls the same battery down. Without it, or with `power.off`, a match runs exactly as before, tick for tick.

In the app: Setup, Battery and motors. The numbers are under Build, Drive. A CAD import fills in the drive when it finds the motors and the wheels. Everything else starts as a typical value, and the app names each one that is a guess.

## What it models

| Part | How | Code |
|---|---|---|
| Battery | Two connected charge wells, open circuit voltage by the charge left, a further loss when the well in use falls behind, a series resistance that grows as the battery empties, and two recovery parts with time constants of 1.2 s and 8.8 s | src/sim/battery.rs |
| Drive | Four driven wheels, each with its own speed, the motor's own curve, stator and supply limits, and a friction circle that speeding up, turning and holding a line share. Weight shifts with acceleration, so a wheel can lift and a robot can tip | src/sim/wheels.rs |
| Mechanisms | The shooter is a flywheel that loses speed with each piece. Intake, feeder and arm slow down on a low bus. The climber lifts the robot's weight | src/sim/electrics.rs |
| Brownout | The motors go off 0.08 s after the bus falls below 6.75 V and come back 0.08 s after it is above 7.5 V again. `brownout` changes the first voltage | src/sim/electrics.rs |

Swerve steers its wheels at a limited rate and drives any way. Tank wheels point ahead and have to scrub sideways to turn: 130 A against 37 A for the same turn in the test robot.

## Where the numbers come from

| Number | Value | Source |
|---|---|---|
| Capacity | 18 Ah | [MK ES17-12 data sheet](https://baterias.com/fichastecnicas/data-sheet-battery-mk-es17-12-18ah-12v-en.pdf) |
| Resistance, full battery | 13 mΩ | Fitted to three logs of one robot, see below. The data sheet says 12, FRC 2619 measured 13.8 |
| Rested voltage, full and empty | 12.9 V, 11.65 V | [FRC 2619, 16 batteries measured](https://www.chiefdelphi.com/uploads/default/original/3X/a/e/aebc0ed871745fcaf78df8f6a2bc12366c5f6dea.pdf) |
| Voltage recovery, times | 1.2 s and 8.8 s | [SAE 2017-01-1211](https://19january2021snapshot.epa.gov/sites/static/files/2017-06/documents/sae-2017-01-1211-modeling-validation-of-12v-lead-acid-battery-for-stop-start-technology.pdf). Estimate: carried over from a larger AGM battery |
| Voltage recovery, sizes | 0.13 and 0.125 of the resistance | The same three logs |
| Growth of the resistance, full to empty | 2.28 times | The same three logs. FRC 2619 measured 1.8 times on batteries that were not quite empty |
| Charge wells: share ready to use, levelling, further loss | 0.46, 0.4 per hour, 0.16 V | The same three logs and the data sheet's capacities up to 18 A |
| Brownout | off below 6.75 V, on above 7.5 V | [WPILib](https://docs.wpilib.org/en/latest/docs/software/systemcore-info/systemcore-brownouts.html) |
| Time from low voltage to motors off, and from recovery to motors on | 0.08 s and 0.08 s | Medians of 43 brownouts in the same logs. The middle half took 0.070 to 0.094 s and 0.060 to 0.097 s. WPILib gives no times. It says that the controller sends a stop order, that the enable signal goes out every 20 ms and that a device stops by itself 100 ms after the last one ([CAN addressing](https://docs.wpilib.org/en/latest/docs/software/can-devices/can-addressing.html)) |
| Steering current of a swerve drive | 35 A at full steering speed, with the square root of the speed | The first of the logs: 14, 22 and 33 A at 3.9, 8.4 and 16.4 rad/s |
| Feeder current | 20 A per motor | The same log: 40 A for two motors |
| Stator limit, and supply limit of shooter and climber | 120 A, 70 A | Motor controller defaults, [CTRE Phoenix 6, 2025](https://v6.docs.ctr-electronics.com/en/2025/docs/yearly-changes/yearly-changelog.html) |
| Supply limit of a drive whose own is not known | 40 A | Estimate, see below |
| Intake current | 20 A | [CTRE's worked example](https://v6.docs.ctr-electronics.com/en/2025/docs/hardware-reference/talonfx/improving-performance-with-current-limits.html) |
| Motor curves | per motor | data/parts.json, each with its own link |

**Estimates**, each with its reason next to the constant in the code: drivetrain efficiency 0.9, rolling drag, wiring 3 mΩ, electronics 3 A (the log shows 2.2 A), swerve steering rate, wheel inset, the shooter's inertia and its 2% ready band, arm 20 A, the 40 A drive limit, and what Used and Tired mean (15% taken out; 0.58 of the capacity at 18 mΩ).

## Checked against closed form and data sheets

tests/power.rs holds all of these.

| Check | Expected | Simulated |
|---|---|---|
| Push at a standstill, 40 A and 80 A limits | 284.5 N, 616.2 N | 284.4 N, 615.9 N |
| Energy at the tyres while speeding up | 784.9 J | 784.9 J |
| Capacity at 3.06, 18 and 54 A | 15.3, 9.6, 6.3 Ah | 15.5, 9.8, 8.3 Ah (see below) |
| 50 A down to 10.5 V, fresh, used, tired | 1.3 to 12 min across 2619's batteries | 9.3, 7.5, 4.6 min |

After 200 A for a while the bus reads 9.33 V. With the load gone it reads 12.55 V, then 12.79 V and 12.89 V as it rests.

The bus voltage is where the battery's voltage under load meets what the motors draw at that voltage. Motors at their supply limit draw more current as the voltage falls, so that can be true at more than one voltage. The solver takes the highest, which a robot reaches when the load comes on. A test compares it with a scan of every voltage over 6,000 ticks of hard driving; 46 of them had more than one answer. In 49,800 robot ticks of three matches it was one.

## Compared with three match logs

The logs are three matches of one 2026 swerve robot, from two events: voltage, the current of each channel, wheel speeds and brownouts. The drivers took 4.8, 4.8 and 5.7 Ah while driving, at 123 to 147 A on average.

The earlier model was fitted to half of the first match and fell apart in the third. Its available charge ran out after 5.8 Ah, and the voltage then went to -309 V. The real battery still read 11.7 V without load. So the form changed:

- The sudden drop at an empty available well is gone. The voltage falls with the charge left in both wells, and loses more the further the available well falls behind the whole.
- The resistance grows with the charge used. In all three logs it rises by about 1 mΩ per Ah.
- The bus voltage stays between 0 and 16 V whatever the load. tests/power.rs runs loads of up to 2,000 A for five hours.

### How the fit is judged

Written before the fit. The constants are fitted to two matches and judged on the third, once for each log.

- **Aligning.** The current readings come 0.06 s after the voltage in all three logs. That is the shift at which the fast changes of the two match best.
- **Smoothing.** Voltage and current are both averaged over the same 0.2 s around each moment, because the current is only read every 0.08 s.
- **Starting charge.** From the voltage in the quiet time before the match, not fitted.
- **Reported on the match left out**, over the teleop part: bias, rms error, time under 8 V and lowest voltage.

The quiet voltage was 12.85, 12.77 and 12.68 V. It can mean missing charge or a battery that simply rests lower. Read as missing charge, the errors on the match left out are 0.38, 0.37 and 0.65 V. Read as a full battery that rests lower, they are 0.34, 0.35 and 0.37 V, so the tables use the second. That choice, and the choice between four forms, was made after seeing all three matches.

### Result

| Match left out | Bias | Rms error | Under 8 V, model and log | Lowest, model and log | Bias at rest after |
|---|---|---|---|---|---|
| First | -0.03 V | 0.34 V | 3.6 s, 3.8 s | 7.4 V, 7.1 V | +0.07 V |
| Second | +0.11 V | 0.35 V | 3.1 s, 7.7 s | 7.5 V, 7.3 V | +0.19 V |
| Third | -0.10 V | 0.37 V | 23.2 s, 17.9 s | 6.8 V, 7.0 V | -0.45 V |

The constants in the app use all three:

| Match | Bias | Rms error | Under 8 V, model and log | Lowest, model and log | The earlier model: bias, rms, under 8 V |
|---|---|---|---|---|---|
| First | -0.02 V | 0.34 V | 3.5 s, 3.8 s | 7.4 V, 7.1 V | 0.12 V, 0.37 V, 0.7 s |
| Second | +0.08 V | 0.34 V | 4.2 s, 7.7 s | 7.5 V, 7.3 V | 0.11 V, 0.36 V, 1.2 s |
| Third | -0.04 V | 0.35 V | 19.7 s, 17.9 s | 6.9 V, 7.0 V | -54 V, 112 V, 52 s |

**No unseen log is left.** All three were used to choose the form and the constants. A new log, best from another robot, is the next real test.

A fresh battery in the app rests at 12.9 V. The second and third battery rested lower, so against those two matches the app's battery reads about 0.16 V high.

### What the logs can tell apart

- **Time under 8 V was too short mostly because the resistance did not grow enough.** The deep dips late in a match were 0.3 to 0.5 V deeper than in the earlier model.
- **Timing explains little of it.** Currents read every 0.08 s blur the peaks. A model that is exactly right would lose 4 to 13% of its time under 8 V that way.
- **The second match is still 3.5 s short.** That battery may have had a little more resistance than the others. The log cannot show it.
- **Series resistance and the fast recovery part trade places.** 12, 13 and 13.8 mΩ fit almost equally well.
- **So do resistance and the current readings.** Their accuracy is not known. If they were 10% off either way, 11.5 or 14.6 mΩ would fit as well as 13 does now.
- **Age and capacity cannot be told apart.** The logs do not say which battery was in the robot or how old it was.

**The logs and the data sheet disagree at high current.** The sheet gives 6.3 Ah at 54 A, down to 9.6 V. The third match took 6.4 Ah in all, most of it at 147 A, and the battery was far from empty. The model keeps the sheet's capacities up to 18 A and gives 8.3 Ah at 54 A.

### What is still off

- **The drive draws too little.** With the logged motion of the first match the model needs 46 A on average and the robot took 77 A. The log cannot tell rolling drag, scrubbing, contact and pieces apart, so drag and efficiency were left alone.
- **A simulated copy of that robot draws in peaks.** On the 2026 field it averages 76 to 91 A in four matches and peaks at up to 390 A. The real one averaged 123 to 147 A and never passed 300 A. The copy is out for 1.0 to 9.2 s in a match. The real one was out for 0.3, 0.1 and 4.6 s.

## The drive's current limit is a guess

A CAD file shows the motors, not the limits set in code. An unknown drive gets 40 A of supply current per motor. The app names it as a guess until you set your own under Build, Drive.

Six typical robots with the same limit, fresh batteries, bots, seeds 1 to 8. Scores are the mean of blue and red:

| Limit per motor | 2026 field: score | Lowest V | Arena: score | Lowest V |
|---|---|---|---|---|
| 30 A | 452, 443 | 7.2 | 506, 532 | 8.8 |
| 40 A | 428, 452 | 7.2 | 522, 538 | 7.3 |
| 50 A | 461, 453 | 7.3 | 517, 546 | 8.0 |
| 60 A | 471, 466 | 6.7 | 511, 551 | 7.4 |
| 70 A, 40 A after a second | 443, 467 | 6.0 | 500, 542 | 6.9 |

An earlier version of this page said that the motor controller's own 70 A cost 4 to 28 s of a match in brownouts and about 20% of the score. That came from a battery that sagged too much and a brownout that switched the motors every tick. Now such robots brown out for 1.0 s at most on the 2026 field, 0.1 s on average, and never in arena. The scores differ by less than they do between seeds. So **these matches no longer give a reason for 40 A over the controller's default.** It stays as the careful choice: the comparison above shows that the simulated drive draws less on average than a real one.

**If your code sets no limit, the robot still has one.** A Talon FX (Kraken, Falcon) has used the 120 A stator, 70 A supply and 40 A after a second defaults since the 2025 release of Phoenix 6, and a SPARK MAX ships at 80 A. The button "My code sets no limits" under Build, Drive fills in those of the drive motor, so the robot drives with the limits it really has. The SPARK figure is taken as motor current, and as an estimate for SPARK Flex too.

## A full match

`frc-sim smoke --definition SEASON.json --seed 1 --runs out.json` writes voltage, current and speed every quarter second for every robot that has the block. This is a 42 kg swerve robot with typical parts and a fresh battery, driven by a bot in the synthetic arena season, seed 1. Each point is the lowest voltage in its quarter second. In the two quiet stretches, 1:05 to 1:20 and 1:43 to 2:00, the bot waits for its goal to open.

| From | Median V | Lowest V | Mean A | Peak A | Mean m/s | Top m/s |
|---|---|---|---|---|---|---|
| 0:00 | 10.7 | 9.7 | 63 | 173 | 2.1 | 4.4 |
| 0:15 | 10.7 | 9.7 | 58 | 157 | 1.4 | 4.4 |
| 0:30 | 10.6 | 9.6 | 62 | 167 | 1.5 | 4.1 |
| 0:45 | 10.5 | 9.6 | 63 | 156 | 1.4 | 3.8 |
| 1:00 | 12.7 | 9.6 | 22 | 155 | 0.6 | 4.4 |
| 1:15 | 11.7 | 9.4 | 42 | 155 | 1.0 | 3.8 |
| 1:30 | 10.6 | 9.4 | 62 | 155 | 1.6 | 4.4 |
| 1:45 | 12.7 | 12.5 | 3 | 7 | 0.0 | 0.0 |
| 2:00 | 10.1 | 9.3 | 70 | 159 | 1.6 | 4.0 |
| 2:15 | 10.3 | 9.2 | 61 | 168 | 1.6 | 4.3 |
| 2:30 | 12.5 | 12.0 | 3 | 5 | 0.0 | 0.0 |

It used 2.1 Ah. FRC 2619 logged a real match (Figure 2 of the study above):

| | 2619's log | This robot |
|---|---|---|
| Voltage before the match | about 12.7 V | 12.9 V |
| Dips | about 9 V | 9.2 to 9.7 V |
| Voltage after the match | about 12.3 V | 12.5 V |

Read this as a sanity check, not as proof. The logged robot is years old with other motors, and its current was cut off at 74 A by its sensor, so currents cannot be compared.

## What it does to a match

Mean of seeds 1 to 8, bots only. "Before" is the build before the fixes of December 29, with the same robots. "Slow at high current" is time below 0.6 m/s while drawing more than 90 A. Scores are blue and red.

**One 61 kg swerve robot among five typical ones.** Its parts: four 6.2:1 drive motors at 70 A, 40 A after a second, three shooter motors at 26 A, two intake and two feeder motors. It drives with driver rules 2. On the two bundled seasons it has the season's own mechanisms and piece handling with this mass, drive and power block.

| Season | | Browned out, s (range) | Slow at high current, s (most) | Lowest V | Its pieces | Score |
|---|---|---|---|---|---|---|
| 2026 field | before | 37.1 (30.3 to 44.3) | 73.5 (88) | 2.3 | 145 | 415, 418 |
| | now | 6.3 (1.0 to 9.2) | 19.2 (23) | 4.9 | 216 | 517, 467 |
| arena | before | 40.7 (35.5 to 47.9) | 63.6 (73) | 2.2 | 86 | 447, 510 |
| | now | 1.8 (1.0 to 3.8) | 8.0 (12) | 5.5 | 135 | 552, 543 |
| sorting | before | 0 | 1.0 (3) | 7.0 | 0.9 | 38, 22 |
| | now | 0 | 1.1 (3) | 7.1 | 1.8 | 39, 20 |
| relay | before | 0.1 (0 to 0.7) | 3.8 (6) | 6.5 | 0 | 10, 23 |
| | now | 0 | 1.6 (4) | 7.4 | 0 | 10, 28 |

It still browns out on the 2026 field and in arena, and more than with the first battery fit (1.9 s and 0.4 s), because the resistance now grows as it does in the logs. Nothing was tuned to remove that.

**Six typical robots**, 40 A per drive motor:

| Season | | Browned out, most of any robot | Slow at high current, mean s | Lowest V | Score | Without `power` |
|---|---|---|---|---|---|---|
| 2026 field | before | 1.4 s | 11.7 | 6.3 | 412, 403 | 434, 428 |
| | now | 0 | 6.5 | 7.2 | 428, 452 | the same |
| arena | before | 0 | 5.0 | 7.6 | 495, 512 | 515, 525 |
| | now | 0 | 3.2 | 7.3 | 522, 538 | the same |
| sorting | before | 0 | 1.4 | 8.7 | 48, 22 | 35, 15 |
| | now | 0 | 0.6 | 8.8 | 58, 25 | the same |
| relay | before | 0 | 0.6 | 8.7 | 10, 21 | 10, 28 |
| | now | 0 | 0.1 | 9.1 | 10, 38 | the same |

The bundled sorting and relay seasons have little randomness: eight seeds give one or two different matches, so their scores say little.

**A robot can tip over.** On the 2026 field that happened to 1 of 72 typical robots both before and now (seeds 1 to 12). In the case looked at, a robot was pushing on the bump next to another one when it rolled over. It stays down for the rest of the match.

One step of six robots takes 213 µs on average in arena with the block and 144 µs without it. On the 2026 field it is 979 and 830 µs (medians of five runs on a shared Linux machine with other work running; before the fixes 228 and 976 with the block). A step has 10,000 µs.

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
- Intake and shooter motors are not read from CAD. The import proposes the drive only.
