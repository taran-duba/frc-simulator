# Battery, drive motors and the driving view

A robot can carry an optional `power` block: its battery, its drive motors and the motors of its mechanisms. With it, a robot speeds up as its motors, gearing, weight, tyres and battery allow, and everything it does pulls the same battery down. Without it, or with `power.off`, a match runs exactly as before, tick for tick.

In the app: Setup, Battery and motors. The numbers are under Build, Drive. A CAD import fills in the drive when it finds the motors and the wheels. Everything else starts as a typical value, and the app names each one that is a guess.

## What it models

| Part | How | Code |
|---|---|---|
| Battery | Two connected charge wells, open circuit voltage by fill, series resistance, and two recovery parts with time constants of 1.2 s and 8.8 s | src/sim/battery.rs |
| Drive | Four driven wheels, each with its own speed, the motor's own curve, stator and supply limits, and a friction circle that speeding up, turning and holding a line share. Weight shifts with acceleration, so a wheel can lift and a robot can tip | src/sim/wheels.rs |
| Mechanisms | The shooter is a flywheel that loses speed with each piece. Intake, feeder and arm slow down on a low bus. The climber lifts the robot's weight | src/sim/electrics.rs |
| Brownout | The motors go off 0.07 s after the bus falls below 6.75 V and come back 0.09 s after it is above 7.5 V again. `brownout` changes the first voltage | src/sim/electrics.rs |

Swerve steers its wheels at a limited rate and drives any way. Tank wheels point ahead and have to scrub sideways to turn: 130 A against 37 A for the same turn in the test robot.

## Where the numbers come from

| Number | Value | Source |
|---|---|---|
| Capacity and resistance | 18 Ah, 12 mΩ | [MK ES17-12 data sheet](https://baterias.com/fichastecnicas/data-sheet-battery-mk-es17-12-18ah-12v-en.pdf) |
| Rested voltage, full and empty, growth of resistance | 12.9 V, 11.65 V, 13.8 to 24.8 mΩ | [FRC 2619, 16 batteries measured](https://www.chiefdelphi.com/uploads/default/original/3X/a/e/aebc0ed871745fcaf78df8f6a2bc12366c5f6dea.pdf) |
| Voltage recovery, times | 1.2 s and 8.8 s | [SAE 2017-01-1211](https://19january2021snapshot.epa.gov/sites/static/files/2017-06/documents/sae-2017-01-1211-modeling-validation-of-12v-lead-acid-battery-for-stop-start-technology.pdf). Estimate: carried over from a larger AGM battery |
| Voltage recovery, sizes | 0.20 and 0.13 of the resistance | Fitted to one robot's log, see below |
| Rested voltage while the battery empties | 0.76 by the whole charge, the rest by the part that is ready to use | Fitted to the same log |
| Brownout | off below 6.75 V, on above 7.5 V | [WPILib](https://docs.wpilib.org/en/latest/docs/software/systemcore-info/systemcore-brownouts.html) |
| Time from low voltage to motors off, and from recovery to motors on | 0.07 s and 0.09 s | Two brownouts in the same log: 0.069 to 0.078 s and 0.082 to 0.109 s. WPILib gives no times. It says that the controller sends a stop order, that the enable signal goes out every 20 ms and that a device stops by itself 100 ms after the last one ([CAN addressing](https://docs.wpilib.org/en/latest/docs/software/can-devices/can-addressing.html)) |
| Steering current of a swerve drive | 35 A at full steering speed, with the square root of the speed | The same log: 14, 22 and 33 A at 3.9, 8.4 and 16.4 rad/s |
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
| Capacity at 3.06, 18 and 54 A | 15.3, 9.6, 6.3 Ah | 16.8, 10.1, 6.6 Ah |
| 50 A down to 10.5 V, fresh, used, tired | 1.3 to 12 min across 2619's batteries | 8.0, 6.5, 4.2 min |

After 200 A for a while the bus reads 9.42 V. With the load gone it reads 12.44 V, then 12.76 V and 12.89 V as it rests.

The bus voltage is where the battery's voltage under load meets what the motors draw at that voltage. Motors at their supply limit draw more current as the voltage falls, so that can be true at more than one voltage. The solver takes the highest, which a robot reaches when the load comes on. A test compares it with a scan of every voltage over 6,000 ticks of hard driving; 46 of them had more than one answer. In 49,800 robot ticks of three matches it was one.

## Compared with one robot's log

The log is one match of one 2026 swerve robot with one battery: voltage, the current of each channel, wheel speeds and brownouts. Three battery numbers were fitted to its first minute and to the 90 s of rest after it. The second minute was held out. The resistance stayed at the data sheet's 12 mΩ.

| Difference from the log | Before, bias and typical error | Now, bias and typical error |
|---|---|---|
| First minute (fitted) | -0.84 V, 0.95 V | 0.01 V, 0.32 V |
| Second minute (held out) | -1.57 V, 1.66 V | 0.16 V, 0.44 V |
| At rest after the match (fitted) | -0.49 V | 0.00 V, 0.03 V |

**This is a fit, not a validation.** It is one battery and one match. The accuracy of the power distribution's current readings is not known, and neither is how full the battery was: 0.65 Ah already used was fitted too. The held out half was looked at while choosing the form of the model, so its error is a little flattering. At the lowest voltages the model now sags slightly too little: 1.4 to 2.5 s below 8 V, against 5.7 s in the log.

The old recovery sizes came from a larger battery and disagree with the log, which won because it is the battery this model is about. The new numbers stay within 10% of the data sheet at 3, 18 and 54 A, and the 50 A times stay inside 2619's range.

The log also shows what is still off:

- **The drive draws too little.** With the logged motion the model needs 46 A on average and the robot took 77 A. The log cannot tell rolling drag, scrubbing, contact and pieces apart, so drag and efficiency were left alone.
- **A simulated copy of that robot draws in peaks.** In a match on the 2026 field it averages about 80 A and the real one 137 A, but it is below 6.75 V more often: 0.8 to 5.3 s out in a match, against two brownouts of about 0.1 s each.

### How the next fit is judged

Written before the fit. There are three match logs of the same robot. The constants are fitted to two and judged on the third, once for each log.

- **Aligning.** The current readings come 0.06 s after the voltage in all three logs. That is the shift at which the fast changes of the two match best.
- **Smoothing.** Voltage and current are both averaged over the same 0.2 s around each moment, because the current is only read every 0.08 s.
- **Starting charge.** From the voltage in the quiet time before the match, not fitted.
- **Reported on the match left out**, over the teleop part: bias, rms error, time under 8 V and lowest voltage.

## The drive's current limit is a guess

A CAD file shows the motors, not the limits set in code. An unknown drive gets 40 A of supply current per motor. The app names it as a guess until you set your own under Build, Drive.

Six typical robots with the same limit, fresh batteries, bots, seeds 1 to 8. Scores are the mean of blue and red:

| Limit per motor | 2026 field: score | Lowest V | Arena: score | Lowest V |
|---|---|---|---|---|
| 30 A | 435, 437 | 7.6 | 510, 532 | 9.4 |
| 40 A | 449, 439 | 7.9 | 513, 535 | 8.4 |
| 50 A | 467, 457 | 7.0 | 504, 547 | 7.4 |
| 60 A | 462, 443 | 7.2 | 511, 545 | 8.1 |
| 70 A, 40 A after a second | 465, 457 | 6.3 | 517, 554 | 7.3 |

An earlier version of this page said that the motor controller's own 70 A cost 4 to 28 s of a match in brownouts and about 20% of the score. That came from a battery that sagged too much and a brownout that switched the motors every tick. Now such robots brown out for 0.1 s at most, and the scores differ by less than they do between seeds. So **these matches no longer give a reason for 40 A over the controller's default.** It stays as the careful choice: the comparison above shows that the simulated drive draws less than a real one.

**If your code sets no limit, the robot still has one.** A Talon FX (Kraken, Falcon) has used the 120 A stator, 70 A supply and 40 A after a second defaults since the 2025 release of Phoenix 6, and a SPARK MAX ships at 80 A. The button "My code sets no limits" under Build, Drive fills in those of the drive motor, so the robot drives with the limits it really has. The SPARK figure is taken as motor current, and as an estimate for SPARK Flex too.

## A full match

`frc-sim smoke --definition SEASON.json --seed 1 --runs out.json` writes voltage, current and speed every quarter second for every robot that has the block. This is a 42 kg swerve robot with typical parts and a fresh battery, driven by a bot in the synthetic arena season, seed 1. Each point is the lowest voltage in its quarter second. In the two quiet stretches, 1:05 to 1:20 and 1:43 to 2:00, the bot waits for its goal to open.

| From | Median V | Lowest V | Mean A | Peak A | Mean m/s | Top m/s |
|---|---|---|---|---|---|---|
| 0:00 | 10.7 | 9.9 | 63 | 173 | 2.1 | 4.4 |
| 0:15 | 10.3 | 9.7 | 73 | 163 | 1.7 | 4.4 |
| 0:30 | 10.7 | 9.3 | 65 | 158 | 1.5 | 4.3 |
| 0:45 | 10.6 | 9.8 | 66 | 155 | 1.5 | 4.4 |
| 1:00 | 12.6 | 9.5 | 21 | 157 | 0.6 | 3.8 |
| 1:15 | 11.5 | 9.8 | 45 | 153 | 0.8 | 3.0 |
| 1:30 | 10.7 | 9.5 | 56 | 159 | 1.4 | 3.8 |
| 1:45 | 12.6 | 12.6 | 3 | 3 | 0.0 | 0.0 |
| 2:00 | 10.3 | 9.4 | 71 | 156 | 1.5 | 4.1 |
| 2:15 | 10.2 | 9.4 | 70 | 171 | 1.7 | 3.9 |
| 2:30 | 12.5 | 11.8 | 4 | 9 | 0.0 | 0.0 |

It used 2.2 Ah. FRC 2619 logged a real match (Figure 2 of the study above):

| | 2619's log | This robot |
|---|---|---|
| Voltage before the match | about 12.7 V | 12.9 V |
| Dips | about 9 V | 9.3 to 9.9 V |
| Voltage after the match | about 12.3 V | 12.5 V |

Read this as a sanity check, not as proof. The logged robot is years old with other motors, and its current was cut off at 74 A by its sensor, so currents cannot be compared.

## What it does to a match

Mean of seeds 1 to 8, bots only. "Before" is the build before the fixes of December 29, with the same robots. "Slow at high current" is time below 0.6 m/s while drawing more than 90 A. Scores are blue and red.

**One 61 kg swerve robot among five typical ones.** Its parts: four 6.2:1 drive motors at 70 A, 40 A after a second, three shooter motors at 26 A, two intake and two feeder motors. It drives with driver rules 2. On the two bundled seasons it has the season's own mechanisms and piece handling with this mass, drive and power block.

| Season | | Browned out, s (range) | Slow at high current, s (most) | Lowest V | Its pieces | Score |
|---|---|---|---|---|---|---|
| 2026 field | before | 37.1 (30.3 to 44.3) | 73.5 (88) | 2.3 | 145 | 415, 418 |
| | now | 1.9 (0.1 to 3.7) | 15.7 (23) | 5.9 | 211 | 505, 455 |
| arena | before | 40.7 (35.5 to 47.9) | 63.6 (73) | 2.2 | 86 | 447, 510 |
| | now | 0.4 (0.1 to 1.4) | 7.2 (11) | 6.3 | 143 | 569, 540 |
| sorting | before | 0 | 1.0 (3) | 7.0 | 0.9 | 38, 22 |
| | now | 0 | 0.8 (3) | 7.8 | 1.6 | 37, 24 |
| relay | before | 0.1 (0 to 0.7) | 3.8 (6) | 6.5 | 0 | 10, 23 |
| | now | 0 | 1.9 (4) | 7.8 | 0 | 10, 28 |

It still browns out on the 2026 field and in arena. Nothing was tuned to remove that.

**Six typical robots**, 40 A per drive motor:

| Season | | Browned out, most of any robot | Slow at high current, mean s | Lowest V | Score | Without `power` |
|---|---|---|---|---|---|---|
| 2026 field | before | 1.4 s | 11.7 | 6.3 | 412, 403 | 434, 428 |
| | now | 0 | 6.5 | 7.9 | 449, 439 | the same |
| arena | before | 0 | 5.0 | 7.6 | 495, 512 | 515, 525 |
| | now | 0 | 3.2 | 8.4 | 513, 535 | the same |
| sorting | before | 0 | 1.4 | 8.7 | 48, 22 | 35, 15 |
| | now | 0 | 1.4 | 9.3 | 68, 18 | the same |
| relay | before | 0 | 0.6 | 8.7 | 10, 21 | 10, 28 |
| | now | 0 | 0.1 | 9.6 | 10, 38 | the same |

The bundled sorting and relay seasons have little randomness: eight seeds give one or two different matches, so their scores say little.

**A robot can tip over.** On the 2026 field that happened to 1 of 72 typical robots before and 2 of 72 now (seeds 1 to 12). In the case looked at, a robot was pushing on the bump next to another one when it rolled over. It stays down for the rest of the match.

One step of six robots takes 208 µs on average in arena with the block and 154 µs without it. On the 2026 field it is 997 and 911 µs (medians of five runs on a shared Linux machine with other work running; before the fixes 228 and 976 with the block). A step has 10,000 µs.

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
