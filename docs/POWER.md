# Battery, drive motors and the driving view

A robot can carry an optional `power` block: its battery, its drive motors and the motors of its mechanisms. With it, a robot speeds up as its motors, gearing, weight, tyres and battery allow, and everything it does pulls the same battery down. Without it, or with `power.off`, a match runs exactly as before, tick for tick.

In the app: Setup, Battery and motors. The numbers are under Build, Drive. A CAD import fills in the drive when it finds the motors and the wheels. Everything else starts as a typical value, and the app names each one that is a guess.

## What it models

| Part | How | Code |
|---|---|---|
| Battery | Two connected charge wells, open circuit voltage by the charge left, a series resistance that grows as the battery empties, a further one that grows as the well in use empties, and two recovery parts with time constants of 1.2 s and 8.8 s | src/sim/battery.rs |
| Drive | Four driven wheels, each with its own speed, the motor's own curve, stator and supply limits, and a friction circle that speeding up, turning and holding a line share. Weight shifts with acceleration, so a wheel can lift and a robot can tip | src/sim/wheels.rs |
| Mechanisms | The shooter is a flywheel that loses speed with each piece. Intake, feeder and arm slow down on a low bus. The climber lifts the robot's weight | src/sim/electrics.rs |
| Brownout | The motors go off 0.08 s after the bus falls below 6.75 V and come back 0.08 s after it is above 7.5 V again. `brownout` changes the first voltage | src/sim/electrics.rs |

Swerve steers its wheels at a limited rate and drives any way. Tank wheels point ahead and have to scrub sideways to turn: 130 A against 37 A for the same turn in the test robot.

## Where the numbers come from

| Number | Value | Source |
|---|---|---|
| Capacity | 18 Ah | [MK ES17-12 data sheet](https://baterias.com/fichastecnicas/data-sheet-battery-mk-es17-12-18ah-12v-en.pdf) |
| Resistance, full battery | 12.2 mΩ | Fitted to three logs of one robot, see below. The data sheet says 12, FRC 2619 measured 13.8 |
| Rested voltage, full and empty | 12.9 V, 11.65 V | [FRC 2619, 16 batteries measured](https://www.chiefdelphi.com/uploads/default/original/3X/a/e/aebc0ed871745fcaf78df8f6a2bc12366c5f6dea.pdf) |
| Voltage recovery, times | 1.2 s and 8.8 s | [SAE 2017-01-1211](https://19january2021snapshot.epa.gov/sites/static/files/2017-06/documents/sae-2017-01-1211-modeling-validation-of-12v-lead-acid-battery-for-stop-start-technology.pdf). Estimate: carried over from a larger AGM battery |
| Voltage recovery, sizes | 0.13 and 0.217 of the resistance | The slow one from the same three logs. The fast one is an estimate, because the logs cannot tell it from the resistance |
| Growth of the resistance, full to empty | 2.34 times | The same three logs. FRC 2619 measured 1.8 times on batteries that were not quite empty |
| Charge wells: share ready to use, levelling, further resistance | 0.426, 0.434 per hour, 0.025 of the resistance times (1 / level - 1) | The same three logs and the data sheet's capacities up to 18 A |
| Brownout | off below 6.75 V, on above 7.5 V | [WPILib](https://docs.wpilib.org/en/latest/docs/software/systemcore-info/systemcore-brownouts.html) |
| Time from low voltage to motors off, and from recovery to motors on | 0.08 s and 0.08 s | Medians of 43 brownouts in the same logs. The middle half took 0.070 to 0.094 s and 0.060 to 0.097 s. WPILib gives no times. It says that the controller sends a stop order, that the enable signal goes out every 20 ms and that a device stops by itself 100 ms after the last one ([CAN addressing](https://docs.wpilib.org/en/latest/docs/software/can-devices/can-addressing.html)) |
| Steering current of a swerve drive | 35 A at full steering speed, with the square root of the speed | The first of the logs: 14, 22 and 33 A at 3.9, 8.4 and 16.4 rad/s |
| Feeder current | 20 A per motor | The same log: 40 A for two motors |
| Stator limit, and supply limit of shooter and climber | 120 A, 70 A | Motor controller defaults, [CTRE Phoenix 6, 2025](https://v6.docs.ctr-electronics.com/en/2025/docs/yearly-changes/yearly-changelog.html) |
| Supply limit of a drive whose own is not known | 40 A | Estimate, see below |
| Intake current | 20 A | [CTRE's worked example](https://v6.docs.ctr-electronics.com/en/2025/docs/hardware-reference/talonfx/improving-performance-with-current-limits.html) |
| Motor curves | per motor | data/parts.json, each with its own link |

**Estimates**, each with its reason next to the constant in the code: drivetrain efficiency 0.9, rolling drag, wiring 3 mΩ, electronics 3 A (the log shows 2.2 A), swerve steering rate, wheel inset, the shooter's inertia and its 2% ready band, arm 20 A, the 40 A drive limit, and what Tired means (0.58 of the capacity at 18 mΩ).

**Used** is a battery that has played one hard match and was not charged again. The three logged matches below took 4.8, 5.1 and 6.4 Ah with the time before the start. Used takes out their average, 5.4 of 18 Ah. It rests at 12.5 V.

## Powered mechanisms and their limits

The shooter solves drag, back EMF and current limits together at the end of each 10 ms step (backward Euler). This avoids overshoot on light wheels. For wheel radius r, combined inertia J including reflected rotors, and piece mass m, the launch model uses

    ω_before = v / k + a m v r / J
    ω_after  = ω_before − a m v r / J

Opposing wheels use k = r and a = 1. A fixed upper hood uses k = r/2 and a = 0.7 for a rolling solid sphere. The controller requests the pre-contact speed for the first piece, subject to the available bus voltage. Each lane then uses the remaining wheel speed. Launch scatter cannot spend more energy or angular momentum than the wheel has. For example, with J = 0.001 kg m², r = 0.05 m, m = 0.25 kg and ω_before = 500 rad/s, opposing wheels give 15.38 m/s and 307.69 rad/s after contact. A second identical piece without recovery leaves at 9.47 m/s.

The launch inherits the velocity of the outlet, including rotation about the centre of mass. Hooded spheres receive backspin. This assumes instantaneous contact, no motor work during contact and no slip at nominal release. Non-spherical pieces use the same approximate speed law without sphere spin. Aerodynamic lift, feed speed, recoil and real wheel compression require further modelling or calibration.

The climber infers gearing from the requested lift power at 12 V and holds that ratio as voltage changes. It pays winding losses before any available power lifts the robot. A ratchet is assumed when torque is insufficient. Intake, feeder and arm loads draw at most the available stall current. These calculations describe the optional robot power block in every season. The logged match results below predate these changes.

## Checked against closed form and data sheets

tests/power.rs holds all of these.

| Check | Expected | Simulated |
|---|---|---|
| Push at a standstill, 40 A and 80 A limits | 284.5 N, 616.2 N | 284.4 N, 615.9 N |
| Energy at the tyres while speeding up | 784.9 J | 784.9 J |
| Capacity at 3.06, 18 and 54 A | 15.3, 9.6, 6.3 Ah | 15.6, 9.6, 8.1 Ah (see below) |
| 50 A down to 10.5 V, fresh, used, tired | 1.3 to 12 min across 2619's batteries | 9.7, 6.1, 4.7 min |

After 200 A for a while the bus reads 9.46 V. With the load gone it reads 12.53 V, then 12.76 V and 12.89 V as it rests.

The bus voltage is where the battery's voltage under load meets what the motors draw at that voltage. Motors at their supply limit draw more current as the voltage falls, so that can be true at more than one voltage. The solver takes the highest, which a robot reaches when the load comes on. A test compares it with a scan of every voltage over 6,000 ticks of hard driving; 46 of them had more than one answer. In 49,800 robot ticks of three matches it was one.

## Compared with three match logs

The logs are three matches of one 2026 swerve robot, from two events: voltage, the current of each channel, wheel speeds and brownouts. The drivers took 4.8, 4.8 and 5.7 Ah while driving, at 123 to 147 A on average.

The earlier model was fitted to half of the first match and fell apart in the third. Its available charge ran out after 5.8 Ah, and the voltage then went to -309 V. The real battery still read 11.7 V without load. So the form changed:

- The voltage without load follows the charge left in both wells. A battery at rest comes back to that within a minute or two, also after a very hard match.
- What an emptying well costs is a resistance, so it is there under load only.
- The main resistance grows with the charge used. In all three logs it rises by about 1 mΩ per Ah.
- The bus voltage stays between 0 and 16 V whatever the load, and an empty battery stays empty. tests/power.rs runs loads of up to 2,000 A for five hours and up to 300 A for twelve.

A first version of this form lost voltage at rest too. A tired battery then read 7 to 9 V for minutes after a hard match. The fit was repeated for the present one.

### How the fit is judged

Written before the fit. The constants are fitted to two matches and judged on the third, once for each log.

- **Aligning.** The current readings come 0.06 s after the voltage in all three logs. That is the shift at which the fast changes of the two match best.
- **Smoothing.** Voltage and current are both averaged over the same 0.2 s around each moment, because the current is only read every 0.08 s.
- **Starting charge.** From the voltage in the quiet time before the match, not fitted.
- **One reading left out.** The first log has a single current reading of 487 A between two ordinary ones, and the voltage did not dip there. It is replaced by the average of its neighbours. With it the model would fall to about 5 V for that moment. The rule is: a single reading more than 150 A above both neighbours. No other one meets it.
- **Brownouts.** The fit skips 0.3 s before to 0.4 s after each one, where readings 0.08 s apart miss the motors going off and on. The errors below include them.
- **Reported on the match left out**, over the teleop part: bias, rms error, time under 8 V and lowest voltage.

The quiet voltage was 12.85, 12.77 and 12.68 V. It can mean missing charge or a battery that simply rests lower. Read as missing charge, the errors on the match left out are 0.38, 0.38 and 1.16 V. Read as a full battery that rests lower, they are 0.34, 0.35 and 0.40 V, so the tables use the second. That choice, and the choice between nine forms, was made after seeing all three matches.

### Result

| Match left out | Bias | Rms error | Under 8 V, model and log | Lowest, model and log | Bias at rest after |
|---|---|---|---|---|---|
| First | -0.04 V | 0.34 V | 3.0 s, 3.8 s | 7.5 V, 7.1 V | +0.15 V |
| Second | +0.11 V | 0.35 V | 2.5 s, 7.7 s | 7.5 V, 7.3 V | +0.25 V |
| Third | -0.15 V | 0.40 V | 26.1 s, 17.9 s | 6.5 V, 7.0 V | +0.10 V |

The constants in the app use all three:

| Match | Bias | Rms error | Under 8 V, model and log | Lowest, model and log | The earlier model: bias, rms, under 8 V |
|---|---|---|---|---|---|
| First | -0.02 V | 0.34 V | 3.0 s, 3.8 s | 7.5 V, 7.1 V | 0.12 V, 0.37 V, 0.7 s |
| Second | +0.08 V | 0.34 V | 3.5 s, 7.7 s | 7.5 V, 7.3 V | 0.11 V, 0.36 V, 1.2 s |
| Third | -0.05 V | 0.35 V | 19.3 s, 17.9 s | 6.9 V, 7.0 V | -54 V, 112 V, 52 s |

After the match the model rests 0.1 to 0.25 V higher than the real battery did.

**No unseen log is left.** All three were used to choose the form and the constants. A new log, best from another robot, is the next real test.

A fresh battery in the app rests at 12.9 V. The second and third battery rested lower, so against those two matches the app's battery reads about 0.15 V high.

### What the logs can tell apart

- **Time under 8 V was too short mostly because the resistance did not grow enough.** The deep dips late in a match were 0.3 to 0.5 V deeper than in the earlier model.
- **Timing explains little of it.** Currents read every 0.08 s blur the peaks. A model that is exactly right would lose 4 to 13% of its time under 8 V that way.
- **The second match is still 4.2 s short.** That battery may have had a little more resistance than the others. The log cannot show it.
- **Series resistance and the fast recovery part trade places.** 11.5, 12.2 and 13.8 mΩ fit almost equally well.
- **So do resistance and the current readings.** Their accuracy is not known. If they were 10% off either way, 11.0 or 13.7 mΩ would fit about as well as 12.2 does now.
- **Age and capacity cannot be told apart.** The logs do not say which battery was in the robot or how old it was.

**The logs and the data sheet disagree at high current.** The sheet gives 6.3 Ah at 54 A, down to 9.6 V. The third match took 6.4 Ah in all, most of it at 147 A, and the battery was far from empty. The model keeps the sheet's capacities up to 18 A and gives 8.1 Ah at 54 A.

### What is still off

- **The drive draws too little.** With the logged motion the model needs 56 to 64 A while moving and the robot took 90 to 107 A. The next section says what the logs show about it.
- **A simulated copy of that robot draws less on average.** On the 2026 field it averages 86 to 90 A in four matches. The real one averaged 123 to 147 A. Peaks are alike: 358 A in the one match looked at, and 300, 358 and 273 A in the three logs (without the 487 A reading). The copy is out for 2.1 to 8.3 s in a match. The real one was out for 0.3, 0.1 and 4.6 s. About half of the missing current is how bots drive: they stand still much more.

### A loss that grows with speed does not explain the missing current

The other half goes missing while the robot moves. The tyre force follows from the logged drive currents and wheel speeds, less what speeding up takes. What is left, as a share of the robot's weight, for the stretches at a nearly steady speed (acceleration below 2 m/s²):

| Speed | First log | Second | Third |
|---|---|---|---|
| 1.5 to 2.5 m/s | 0.26 | 0.54 | 0.62 |
| 2.5 to 3.5 m/s | 0.44 | 0.26 | 0.40 |
| 3.5 to 4.2 m/s | 0.33 | 0.20 | 0.19 |
| above 4.2 m/s | 0.15 | 0.18 | 0.12 |

Drag would grow with speed or stay level. This falls, and it is far from the same at one speed. A model with a share that grows with speed was fitted to two logs and tried on the third. It gets the average current right, and is wrong where it matters: above 3.5 m/s it asks for 119, 159 and 118 A where the logs show 91, 88 and 83 A. The best straight line falls with speed, from 0.44 to 0.57 of the weight at a standstill, which no drag does. In the second log the robot rolled at about 1 m/s on 8 A.

So nothing was added. The likely causes are pushing pieces and other robots, and scrubbing wheels, and the logs have no signal that tells them apart. There are only 8 to 10 s of steady driving in each log. At full speed the share is 0.12 to 0.18, where the model has 0.08 of rolling drag. A few straight runs at constant speed on an empty carpet would settle that number.

### Braking gives nothing back

An ideal motor returns current when it brakes. Without a limit that lifted the bus to 14 to 16 V. In the three logs the bus stays below 12.9 V but for a few samples (highest 13.6 V), and the drive still takes 65 to 94 A in the hardest braking. In the 1.6 s of braking with the drive under 10 A, the voltage hints at 4 to 31 A of returned current. The current readings themselves never go below zero, so they cannot settle it. In the model braking motors feed the other drive motors, and what is left over ends as heat. That was 44 J of 607 J of motion in one arena match.

## The drive's current limit is a guess

A CAD file shows the motors, not the limits set in code. An unknown drive gets 40 A of supply current per motor. The app names it as a guess until you set your own under Build, Drive.

Six typical robots with the same limit, fresh batteries, bots, seeds 1 to 8. Scores are the mean of blue and red:

| Limit per motor | 2026 field: score | Lowest V | Arena: score | Lowest V |
|---|---|---|---|---|
| 30 A | 462, 442 | 7.5 | 523, 546 | 8.3 |
| 40 A | 467, 457 | 7.5 | 508, 553 | 7.8 |
| 50 A | 452, 451 | 7.0 | 525, 555 | 6.5 |
| 60 A | 472, 460 | 6.7 | 519, 545 | 7.4 |
| 70 A, 40 A after a second | 452, 473 | 6.3 | 535, 552 | 6.9 |

An earlier version of this page said that the motor controller's own 70 A cost 4 to 28 s of a match in brownouts and about 20% of the score. That came from a battery that sagged too much and a brownout that switched the motors every tick. Now such robots brown out for 0.6 s at most on the 2026 field, 0.1 s on average, and never in arena. The scores differ by less than they do between seeds. So **these matches no longer give a reason for 40 A over the controller's default.** It stays as the careful choice: the comparison above shows that the simulated drive draws less on average than a real one.

**If your code sets no limit, the robot still has one.** A Talon FX (Kraken, Falcon) has used the 120 A stator, 70 A supply and 40 A after a second defaults since the 2025 release of Phoenix 6, and a SPARK MAX ships at 80 A. The button "My code sets no limits" under Build, Drive fills in those of the drive motor, so the robot drives with the limits it really has. The SPARK figure is taken as motor current, and as an estimate for SPARK Flex too.

## A full match

`frc-sim smoke --definition SEASON.json --seed 1 --runs out.json` writes voltage, current and speed every quarter second for every robot that has the block. This is a 42 kg swerve robot with typical parts and a fresh battery, driven by a bot in the synthetic arena season, seed 1. Each point is the lowest voltage in its quarter second. In the two quiet stretches, 1:05 to 1:20 and 1:43 to 2:00, the bot waits for its goal to open.

| From | Median V | Lowest V | Mean A | Peak A | Mean m/s | Top m/s |
|---|---|---|---|---|---|---|
| 0:00 | 10.7 | 9.8 | 72 | 159 | 2.0 | 4.4 |
| 0:15 | 10.4 | 9.7 | 73 | 168 | 1.9 | 4.4 |
| 0:30 | 10.5 | 9.6 | 66 | 159 | 1.6 | 4.4 |
| 0:45 | 10.4 | 9.7 | 69 | 158 | 1.7 | 4.4 |
| 1:00 | 12.6 | 9.5 | 18 | 137 | 0.3 | 3.2 |
| 1:15 | 10.9 | 9.7 | 61 | 153 | 0.6 | 2.8 |
| 1:30 | 11.0 | 9.6 | 59 | 141 | 1.4 | 4.4 |
| 1:45 | 12.6 | 12.4 | 3 | 7 | 0.0 | 0.0 |
| 2:00 | 10.3 | 9.4 | 74 | 157 | 1.4 | 3.0 |
| 2:15 | 10.2 | 9.2 | 70 | 171 | 1.6 | 4.4 |
| 2:30 | 12.5 | 11.9 | 3 | 6 | 0.0 | 0.0 |

It used 2.4 Ah. FRC 2619 logged a real match (Figure 2 of the study above):

| | 2619's log | This robot |
|---|---|---|
| Voltage before the match | about 12.7 V | 12.9 V |
| Dips | about 9 V | 9.2 to 9.8 V |
| Voltage after the match | about 12.3 V | 12.5 V |

Read this as a sanity check, not as proof. The logged robot is years old with other motors, and its current was cut off at 74 A by its sensor, so currents cannot be compared.

## What it does to a match

Mean of seeds 1 to 8, bots only. "Before" is the build before the fixes of December 29, with the same robots. "Slow at high current" is time below 0.6 m/s while drawing more than 90 A. Scores are blue and red.

**One 61 kg swerve robot among five typical ones.** Its parts: four 6.2:1 drive motors at 70 A, 40 A after a second, three shooter motors at 26 A, two intake and two feeder motors. It drives with driver rules 2. On the two bundled seasons it has the season's own mechanisms and piece handling with this mass, drive and power block.

| Season | | Browned out, s (range) | Slow at high current, s (most) | Lowest V | Its pieces | Score |
|---|---|---|---|---|---|---|
| 2026 field | before | 37.1 (30.3 to 44.3) | 73.5 (88) | 2.3 | 145 | 415, 418 |
| | now | 5.3 (2.1 to 8.3) | 18.6 (23) | 5.1 | 221 | 512, 463 |
| arena | before | 40.7 (35.5 to 47.9) | 63.6 (73) | 2.2 | 86 | 447, 510 |
| | now | 1.5 (0.5 to 3.0) | 8.1 (10) | 5.7 | 130 | 535, 546 |
| sorting | before | 0 | 1.0 (3) | 7.0 | 0.9 | 38, 22 |
| | now | 0 | 2.0 (7) | 7.8 | 2.0 | 51, 19 |
| relay | before | 0.1 (0 to 0.7) | 3.8 (6) | 6.5 | 0 | 10, 23 |
| | now | 0 | 1.5 (5) | 7.5 | 0 | 10, 28 |

It still browns out on the 2026 field and in arena, and more than with the first battery fit (1.9 s and 0.4 s), because the resistance now grows as it does in the logs. Nothing was tuned to remove that.

**Six typical robots**, 40 A per drive motor:

| Season | | Browned out, most of any robot | Slow at high current, mean s | Lowest V | Score | Without `power` |
|---|---|---|---|---|---|---|
| 2026 field | before | 1.4 s | 11.7 | 6.3 | 412, 403 | 434, 428 |
| | now | 0 | 6.3 | 7.5 | 467, 457 | the same |
| arena | before | 0 | 5.0 | 7.6 | 495, 512 | 515, 525 |
| | now | 0 | 3.3 | 7.8 | 508, 553 | the same |
| sorting | before | 0 | 1.4 | 8.7 | 48, 22 | 35, 15 |
| | now | 0 | 0.9 | 9.1 | 48, 25 | the same |
| relay | before | 0 | 0.6 | 8.7 | 10, 21 | 10, 28 |
| | now | 0 | 0.3 | 9.5 | 10, 38 | the same |

The bundled sorting and relay seasons have little randomness: eight seeds give one or two different matches, so their scores say little.

**A robot can tip over.** On the 2026 field that happened to 1 of 72 typical robots before and to none now (seeds 1 to 12). It stays down for the rest of the match.

Tall tank drives used to tip in turns, because a bot's guard watched only the speeding up. It now also keeps speed times turn rate below what tips the robot. Six tank robots of 58 kg in arena, seeds 1 to 6:

| Robot | Tipped before, of 36 | Now | Without `power` |
|---|---|---|---|
| 0.9 m tall, balance point at 0.40 m | 8 | 0 | 0 |
| 0.9 m, 0.45 m | 7 | 2 | 0 |
| 1.2 m, 0.50 m | 21 | 15 | 8 |
| 1.2 m, 0.50 m, 80 A per motor | 30 | 19 | 8 |

The guard knows nothing of walls, pieces and other robots, and it cannot save a robot that top heavy. The guard only drives bots. A driver can still tip a robot.

One step of six robots takes 243 µs on average in arena with the block and 144 µs without it. On the 2026 field it is 908 and 1007 µs (medians of five runs on a shared Linux machine with other work running, so differences of 100 µs mean nothing). A step has 10,000 µs.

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
