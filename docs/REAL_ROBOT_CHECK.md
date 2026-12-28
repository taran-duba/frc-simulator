# Real robot check

Does Fieldlab rank three real 2026 robots the way their season did? The robots are 4414 (HighTide), 3506 (YETI Robotics) and 900 (The Zebracorns).

## Written before any run

This section was committed before any of the three robots was simulated.

**Already known at that point.** The owner named the teams as great, mid and struggled. While choosing sources, the author saw their win-loss records (112-4, 77-26, 22-21) and a few match scores. The per-robot scoring data had been collected by a separate agent and was not opened. The agents that collected specifications were told not to look at results.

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
