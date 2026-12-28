# Real robot check

Does Fieldlab rank three real 2026 robots the way their season did? The robots are 4414 (HighTide), 3506 (YETI Robotics) and 900 (The Zebracorns).

**Result: the order is right, the sizes are not.** Fieldlab put the three robots in the right order. It was 13 % low for 4414, 52 % high for 3506 and 223 % high for 900. It could not separate 3506 and 900 at the events they shared, where the real gap was large. Use it to compare designs, not to predict points.

| Test | Result |
|---|---|
| 1. Order | **Pass** |
| 2. Size of the gaps | **Fail**, both ratios |
| 3. Level | **Fail**: 4414 passes, 3506 and 900 do not |

## Written before any run

This section was committed before any of the three robots was simulated.

**Already known at that point.** The owner picked the teams from strongest season to weakest. While choosing sources, the author saw their win-loss records (112-4, 77-26, 22-21) and a few match scores. The per-robot scoring data had been collected by a separate agent and was not opened. The agents that collected specifications were told not to look at results.

**Setup.** Game: the official 2026 field, `kit/rebuilt.py --draft18`. Each robot takes slot B1 with the five stock robots, and also plays alone. Robots were built with the app's own builder code and are in [real-robots/robots.json](real-robots/robots.json).

| Input | 4414 (Championship) | 3506 (Championship) | 900 (Elon) | 3506 in March |
|---|---|---|---|---|
| Frame, in | 25 x 29.9 (really 25 x 32 with cut corners) | 27 x 27 (derived) | 27 x 27 (CAD) | 27 x 27 |
| Capacity, fuel | 85 (team) | 40 (counted on video) | 45 (team, hand-filled) | 40 (assumed) |
| Fire rate, fuel/s | 10.5 (counted on video) | 12.3 (counted on video) | **7 (assumed, range 4 to 10)** | **7 (assumed)** |
| Lanes | 1 | 3 | 1 | 1 |
| Turret in use | yes | no | no | no |
| Intake width, in | **26 (assumed)** | 22 (from a photo) | 22 (CAD) | 22 |
| Longest shot, m | 6.0 (shot map) | 3.9 (tuned table) | 5.1 (code) | 4.46 (code) |
| Lowest hood angle, deg | 52.9 (screenshot) | **52.9 (assumed)** | 47 (code) | **52.9 (assumed)** |
| Drive ratio and wheel, in | 7.67, **4 (assumed)** | 6.2, 4.33 (code) | 6.027, 4 (code) | 6.2, 4.33 |
| Top speed, m/s | 3.5 | 4.6 | 4.1 (code limit) | 4.6 |
| Climb | none | none | none | none |

The same for all, because nobody published them: 61 kg, 22 in tall, intake rate 0.5 fuel/s per inch of width (from one count of 3506), Kraken X60 drive, 0.3 s spin-up, the Experienced driver preset, and mechanisms that never fail. Top speeds of 4414 and 3506 are 85 % of the theoretical free speed.

**What counts as a pass.** Points are the robot's own points per match, 24 seeds in the full match. The real figure is each robot's contribution to alliance fuel (component OPR) at the event of the version built: Daly for 4414, Hopper for 3506, Elon for 900.

1. **Order.** 4414 above 3506 above 900, and the 95 % interval of each neighbouring difference excludes zero. By luck alone the order is right one time in six.
2. **Size.** Each simulated ratio (4414 to 3506, 3506 to 900) is within a factor of 1.5 of the real one.
3. **Level.** Each robot's points are within 30 % of the real figure.

**Also reported, whatever comes out.** The order over the ranges of the uncertain inputs (8 seeds each: fire rate, capacity, intake rate, turret or not, driver preset); 3506 in March against 900, who met at the same events; and 900 with no autonomous scoring, which its code suggests.

No input is changed after the first run. If the check fails, the failure is the result.

## Results

Run on December 28 on the locked robots. Nothing in them was changed. After the first runs, two things changed around them. The points column of `frc-sim seeds` counted fouls a robot committed as its own points, so all matches were run again with event logs and only fuel was counted. That bug is fixed. In the section above, one sentence about how the teams were picked was reworded.

Fuel per match, with 95 % intervals. Real figures are least-squares component OPRs from The Blue Alliance's match pages, qualification matches only.

| Robot | Simulated, full match | Simulated, alone | Real | Simulated against real |
|---|---|---|---|---|
| 4414 | 369 [358, 381] | 389 [374, 404] | 423 [358, 489] at Daly | -13 % |
| 3506 | 165 [152, 178] | 192 [181, 202] | 108 [34, 182] at Hopper | +52 % |
| 900 | 140 [128, 151] | 158 [146, 171] | 43 [19, 70] at Elon | +223 % |

| Comparison, full match | Simulated gap | Simulated ratio | Real ratio | Off by a factor of |
|---|---|---|---|---|
| 4414 and 3506 | 204 [188, 221] | 2.24 | 3.91 | 1.74 |
| 3506 and 900 | 25 [7, 43] | 1.18 | 2.50 | 2.12 |

**At the shared events.** 3506 as it was in March beat 900 by 8 fuel in the simulator [-5, 22], which is no clear difference. In reality it was 69 [47, 92], averaged over Cabarrus and Elon. With no autonomous scoring for 900 the simulated gap grows to 34 [21, 47], still half the real one. Both fire rates here are the same assumed number.

**Autonomous.** 4414 scored 68 simulated and 69 real, 3506 34 and 26, 900 28 and 5.

### If the assumed inputs are wrong

Mean fuel over seeds 1 to 8. The locked robots score 379, 178 and 134 on those seeds.

| Change | 4414 | 3506 | 900 |
|---|---|---|---|
| Developing driver | 330 | 89 | 67 |
| Elite driver | 374 | 234 | 228 |
| Slower fire | 333 (8/s) | 151 (10/s) | 91 (4/s) |
| Faster fire | | 183 (15/s) | 169 (10/s) |
| Capacity | 310 (65) | 203 (55) | 128 (30) |
| Intake of 8 fuel/s | 303 | 168 | |
| No turret | 198 | | |

- 4414 stays first in every version except the one without its turret. There, three versions of the others pass it: both with an elite driver, and 3506 with a capacity of 55.
- 3506 stays above 900 when only one input changes on one robot, unless the change is the driver. Over all 42 pairs of these versions, 900 comes out level or ahead in 12, and 10 of those give the two robots different drivers. The other two pair 900 at 10 fuel/s with a 3506 that fires at 10 fuel/s or takes in 8.
- For the two robots without a turret, the driver preset moves the result more than any design input tested.

## What this means

- **A big design difference shows.** A large hopper, a turret and a fast feed came out far ahead, as they did in the season.
- **Execution does not.** The simulated 900 has a working autonomous, accurate shots and no breakdowns. Its public code and commit messages suggest that it did not have all of those at its events. A kickoff comparison answers what a design does if it is built well and works.
- **Give both robots the same driver.** A different preset can reverse a comparison.

## Limits

- Three robots and one right order are weak evidence: chance gives it one time in six, and the author knew the order beforehand.
- Several inputs are assumptions. The most important is the fire rate of 900, which nobody published.
- 4414's close match may be partly luck. Without its turret the simulated robot loses about half its points, because the simulated turret also shoots while driving. A forum user [reported](https://www.chiefdelphi.com/t/518325/40) the team saying that shooting on the move did not raise its score.
- Component OPR is an estimate too. The real 3506 figure at Hopper has a very wide interval. At its other events it was 86 to 118.
- The other five robots are stock ones, not the opponents these teams met.

## Found on the way

- **Fixed:** `frc-sim seeds` counted a robot's fouls as its own points. The app's comparisons use a different figure and were right.
- **Fixed in draft19:** these robots crossed the centre line in autonomous when played by a bot, which gave the opponent 15 points in 17 to 22 of 24 matches. The 2026 season never told bots to stay on their half. Now it does, and none crossed in the same 24 matches each from blue and 8 from red. The results above are from draft18 and stay as they are.

## Sources

- 4414: [2026 technical binder](https://2026.team4414.com/), [build questions](https://www.chiefdelphi.com/t/519602), [practice clip](https://www.chiefdelphi.com/t/518974/1) used for the fire count.
- 3506: [2026 code](https://github.com/yeti-robotics/rebuilt-2026), [build thread](https://www.chiefdelphi.com/t/511666), [reveal video](https://www.youtube.com/watch?v=yXUytCaf808) used for the capacity, fire and intake counts.
- 900: [2026 code and CAD export](https://github.com/FRC900/2026RobotCode), [build thread](https://www.chiefdelphi.com/t/511177).
- Results: The Blue Alliance event pages [2026dal](https://www.thebluealliance.com/event/2026dal), [2026hop](https://www.thebluealliance.com/event/2026hop), [2026nccab](https://www.thebluealliance.com/event/2026nccab) and [2026ncelo](https://www.thebluealliance.com/event/2026ncelo).
