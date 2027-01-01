# PR 13 physics review

## Reference inputs

The REBUILT checks below use the April 22 HTML manual, welded STEP and WPILib v2026.2.2 layout pinned in `kit/rebuilt.py`. The manual declares Macintosh encoding. Reading it as UTF-8 fails. The event profile is regional or district. These are acceptance examples for the shared engine. None of these dimensions or rules belong in the engine itself.

| Check | Independent calculation | Bundled definition |
|---|---|---|
| Layout | 32 tags, 16.541 × 8.069 m | Same field dimensions |
| FUEL, §5 | 5.91 × 0.0254 / 2 = 0.075057 m radius. Weight range 0.448–0.500 lb gives 0.20321–0.22680 kg | 0.075 m, 0.215 kg |
| HUB, §5 | 72 in = 1.8288 m. Assuming the 41.7 in dimension spans flats, sphere centre clearance is (41.7 − 5.91) × 0.0254 / 2 = 0.454533 m | 1.83 m, apothem 0.455 m. A plane crossing approximates passage through the rim and sensor |
| Starting inventory, §6.3.4 | 360 neutral + 48 depot + 48 chute + 48 preload = 504 | 408 on floor, 48 reserve, 48 held. Fixed staging misses real variation |
| Clock, §§6.4–6.5 | 20 + 10 + 4 × 25 + 30 = 160 s of play. Two 3 s assessment windows bring simulation time to 166 s | 16,600 ticks at 100 Hz. The 30-tick sensor delay is estimated |
| Bonus RP, table 6-5 | 100 and 360 active FUEL, 50 TOWER points | Finish conditions agree. Championship thresholds differ |
| R103 and R408 | 115 and 135 lb × 0.45359237 | 52.16312 and 61.23497 kg, with different bumper inclusions |
| R104–107, R403 | 110, 30, 12 and 4 in × 0.0254 | 2.794 m perimeter, 0.762 m height, 0.3048 m one-side extension, 0.1016 m bumper |

## Motor cross-check

[WPILib v2026.2.2 DCMotor.h](https://github.com/wpilibsuite/allwpilib/blob/v2026.2.2/wpimath/src/main/native/include/frc/system/plant/DCMotor.h) gives the NEO at 12 V, 2.6 N m, 105 A stall, 1.8 A free and 5676 rpm. Conversion gives 594.39 rad/s, 0.114286 Ω and 0.024762 N m/A. Its linear curve has a peak of 386.35 W. At 90% gearing efficiency a 60 kg robot asking to climb at 0.5 m/s needs 327 W at the shaft. A 5 A supply limit at 12 V allows only 60 W and cannot even hold the load with the inferred gearing. The regression checks this case as well as partial and full speed.

The catalog uses different sources for different motors. For example, the CTRE dyno values recorded for the trapezoidal Kraken X60 give 374.4 A at stall and 635.13 rad/s free. The pinned WPILib header uses 366 A and 6000 rpm (628.32 rad/s). Preserve the source and control mode when comparing a real motor. The vendor dyno endpoint could not be re-fetched during this review.

## What still needs measurement

See [the power model](POWER.md) for the launch equations and existing battery fit. The mechanism bench has no hardware validation. Measure timing, wheel speed before and after feeding, exit speed, spin, loaded voltage and current on a robot excluded from the fit. Measure carpet traction and piece compression, rebound and damping independently. Compare repeated tests across battery condition and piece wear. Log residuals before tuning. A repeatable match alone cannot establish physical accuracy.

Prior stress runs reported pieces forced through walls and occasional tipping over a deployed intake. This review does not establish that those cases are eliminated. The simulator still approximates contacts, climber engagement, driver behavior and referee judgment.

## Local verification on Linux x86-64

The three user-supplied files matched the input hashes. The converter produced 6,186 parts, 3,968,606 vertices and 3,884,174 triangles with no unmeshed faces. Its bounds in metres were (−11.278, −4.572, −0.005) to (11.278, 6.248, 3.058), including geometry outside the playable floor. Registration matched all 32 tags with 0.1875 mm RMS, 0.2654 mm maximum translation error and zero reported angular error. Registration measures the selected CAD landmarks. It cannot establish contact accuracy.

The reference script validated ten revisions in 4 min 35 s including conversion and a seed 42 draft13 match. The match completed 16,600 ticks with 504 pieces conserved, scoring 436–432. In that run the simulation took 22.497 s, with median 1.092 ms, p99 4.844 ms and 68 ticks over 10 ms. Other jobs were running on the same two CPUs. These timings do not establish desktop frame rate or target hardware performance. The separately bundled sample is draft19, scoring 452–395 on the same seed.

| Artifact | SHA-256 |
|---|---|
| STEP | `2ad90e42f2c2db0fab5b22bb65aa0851089e414d568d4ebd127624fa230c7671` |
| Manual | `3e96b803b56fe88c6698ba1d2fc2ff2e253857071552a2f0446e753f0a46250a` |
| Layout | `315f71b1cfd7291a656f99fb4a8762d4fe4a31019a9784ec674119c0ea727f5a` |
| Converted geometry.json | `3af1b2a8b5fac2d4e37fdac01dda4c883919004c6b528912cbcf483aaf702815` |
| Generated draft13 season.json | `2003a39028da28525e7da26d4e73e338369acca59b678c5cfc44ab3aa27226a4` |
| Draft13 seed 42 ledger reported by CLI | `a30221e3819f8614a18e579039aee12ebe7d1125a0a438ef27bfe8e6230f6db2` |
| Bundled sample season.json | `cbc5ec706c889cb2f8bc996c5f713e99709957ff22d30f6013c80d73c04b82ae` |

An additional ZIP round trip validated the extracted top-level `rebuilt-fuel-study@draft13` folder. For both `--definition` and `--package`, `smoke --seed 42 --expect` checked completion, conservation, 16,600 ticks, six robots and 504 pieces. The two event files matched byte for byte and reproduced the ledger hash above. Under concurrent compilation these runs took 75.00 and 84.53 s with 1,351 and 1,390 ticks over 10 ms. The variable wall time makes a dedicated target-hardware run important.
