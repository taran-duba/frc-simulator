# Mechanisms library

Every mechanism in the builder library, generated from `web/mechanisms.json` (the researched entries) and `web/library.ts` (the "No ..." choices).

Total: **76 researched mechanisms** plus **4 "none" choices**.

| System | Count |
|---|---|
| Drive | 16 |
| Intake | 13 |
| Storage | 8 |
| Shooter | 13 |
| Arm | 15 |
| Endgame | 11 |

Columns: **ID** is the stable key used in code; **Since** is the first season the design was common, when a source says so (— means no source states it); **Confidence** is the research confidence in the entry; **Sim settings** are the robot spec values the part sets in the simulator (estimates in SI units, per `web/library.ts`).

## Drive (16)

| ID | Name | Since | Confidence | Summary | Sim settings |
|---|---|---|---|---|---|
| `swerve-drive` | Swerve drive (coaxial, 4 modules) | 2022 | medium | Each of the four wheels sits in its own module that can spin to point any direction, so the robot can drive any way while facing any way. | `drive="Swerve"`, `speed=3.78`, `accel=10.79`, `yaw_rate=8.762`, `grip=1.1` |
| `swerve-sds-mk4-family` | SDS MK4 / MK4i / MK4n swerve modules | 2022 | high | The most widely sold family of off-the-shelf swerve modules, using a 4 in wheel and steel gears, offered in several speed ratios. | `drive="Swerve"`, `speed=3.78`, `accel=10.79`, `yaw_rate=8.762`, `grip=1.1` |
| `swerve-sds-mk5` | SDS MK5n / MK5i swerve modules | 2026 | high | Swerve Drive Specialties' newest module, with gear-driven steering and drive ratios changed by swapping one motor pinion. | `drive="Swerve"`, `speed=4.237`, `accel=10.79`, `yaw_rate=9.826`, `grip=1.1` |
| `swerve-rev-maxswerve` | REV 3in MAXSwerve module | 2023 | high | REV's small, light swerve module with a 3 in wheel, popular with teams already using REV NEO motors. | `drive="Swerve"`, `speed=3.84`, `accel=8.637`, `yaw_rate=8.901`, `grip=1.1` |
| `swerve-wcp-x2` | WCP Swerve X2 / X2i / X2t modules | 2025 | high | WestCoast Products' 4 in wheel swerve module family, sold in standard (X2), inverted-motor (X2i) and other layouts with many gear ratios. | `drive="Swerve"`, `speed=4.115`, `accel=10.79`, `yaw_rate=9.547`, `grip=1.1` |
| `kop-tank-am14u` | Kit-of-parts tank chassis (AndyMark AM14U) | — | medium | The free drivetrain kit FIRST ships to teams: a six-wheel tank chassis that turns by spinning its left and right sides at different speeds. | `drive="Differential"`, `speed=3.871`, `accel=9.327`, `yaw_rate=5.236`, `grip=0.95` |
| `west-coast-drive-6wd` | West Coast Drive (6WD drop center) | — | medium | A six-wheel tank drive with wheels mounted on the outside of the frame rails, the middle pair slightly lower so the robot can turn easily. | `drive="Differential"`, `speed=4.145`, `accel=10.79`, `yaw_rate=5.236`, `grip=1.1` |
| `tank-8wd` | 8-wheel tank drive | — | low | A tank drive with four wheels per side, used when a robot needs to roll over bumps, ramps or obstacles without rocking. | `drive="Differential"`, `speed=4.877`, `accel=10.207`, `yaw_rate=3.84`, `grip=1.3` |
| `tank-two-speed-shifting` | Two-speed shifting tank drive | — | medium | A tank drive whose gearboxes can switch between a fast gear for crossing the field and a strong slow gear for pushing. | `drive="Differential"`, `speed=4.389`, `accel=8.637`, `yaw_rate=5.236`, `grip=1.1` |
| `mecanum-drive` | Mecanum drive | 2006 | medium | Four special wheels covered in angled rollers let a tank-shaped robot slide sideways by spinning the wheels in different directions. | `drive="Swerve"`, `speed=2.56`, `accel=6.858`, `yaw_rate=5.236`, `grip=0.7` |
| `omni-holonomic-kiwi` | Omni-wheel holonomic drive (X-drive / kiwi) | — | low | Omni wheels, which roll freely sideways, are angled around the robot so it can drive and spin in any direction. | `drive="Swerve"`, `speed=2.926`, `accel=4.711`, `yaw_rate=6.981`, `grip=0.6` |
| `h-drive-slide` | H-drive (slide drive) | — | low | A tank drive built entirely with omni wheels plus one extra sideways wheel in the middle so the robot can slide left and right. | `drive="Swerve"`, `speed=2.926`, `accel=6.281`, `yaw_rate=6.283`, `grip=0.8` |
| `butterfly-octocanum` | Butterfly / octocanum drive | — | low | A drive that uses air cylinders to swap between grippy traction wheels for pushing and omni or mecanum wheels for agility. | `drive="Differential"`, `speed=3.658`, `accel=7.852`, `yaw_rate=5.236`, `grip=1.0` |
| `tank-treads` | Tank treads (tracked drive) | — | low | Like a bulldozer, each side drives a continuous rubber belt instead of separate wheels, which helps climb over obstacles. | `drive="Differential"`, `speed=2.195`, `accel=10.992`, `yaw_rate=2.618`, `grip=1.4` |
| `crab-drive` | Crab drive | — | low | An early form of swerve where all wheels steer together, so the robot can drive any direction but turns by skidding. | `drive="Differential"`, `speed=3.048`, `accel=8.637`, `yaw_rate=5.236`, `grip=1.1` |
| `two-wheel-caster` | Two-wheel drive + caster (casterbot) | — | low | The simplest robot base: two powered wheels steer by speed difference, and an unpowered caster wheel holds up the rest. | `drive="Differential"`, `speed=2.743`, `accel=7.066`, `yaw_rate=6.981`, `grip=0.9` |

## Intake (13)

| ID | Name | Since | Confidence | Summary | Sim settings |
|---|---|---|---|---|---|
| `full-width-otb-roller` | Full-width over-the-bumper roller intake | 2017 | high | A bar of spinning rollers as wide as the robot flips out over the bumper and pulls game pieces off the floor into the robot. | `intake=true`, `intake_edge="Front"`, `intake_width=null`, `intake_height=null`, `reach=0.254`, `pickup_ticks=12` |
| `linear-deploy-otb` | Linear (rack-and-pinion) deploying over-the-bumper intake | 2023 | high | Instead of flipping out on a hinge, the whole intake slides straight out past the bumper on a track, like a drawer. | `intake=true`, `intake_edge="Front"`, `intake_width=null`, `intake_height=null`, `reach=0.254`, `pickup_ticks=12` |
| `narrow-end-effector-intake` | Narrow center intake on an arm (end-effector intake) | 2019 | medium | A small intake about one game piece wide sits on the end of an arm, so the robot has to line up with each piece but can carry it to any scoring height. | `intake=true`, `intake_edge="Front"`, `intake_width=0.356`, `intake_height=null`, `reach=0.102`, `pickup_ticks=12` |
| `under-the-bumper` | Under-the-bumper / fixed in-frame roller intake | 2024 | medium | Rollers sit inside the frame, just behind a gap under the bumper, and pull flat game pieces in as the robot drives over them. | `intake=true`, `intake_edge="Front"`, `intake_width=null`, `intake_height=null`, `reach=0`, `pickup_ticks=12` |
| `rear-side-intake` | Side or rear intake | 2024 | low | The intake is on the side or back of the robot instead of the front, or on more than one side, so the robot can pick up without turning around. | `intake=true`, `intake_edge="Left"`, `intake_width=null`, `intake_height=null`, `reach=0.102`, `pickup_ticks=12` |
| `dual-intake` | Dual intakes (front and back) | 2022 | medium | The robot has an intake on both ends, so it can grab game pieces whichever way it is facing. | `intake=true`, `intake_edge="Front"`, `intake_width=0.762`, `intake_height=null`, `reach=0.254`, `pickup_ticks=12` |
| `ground-roller-claw` | Ground claw / roller claw (pincher) | 2018 | high | Two arms with spinning wheels squeeze a game piece from the sides and pull it in, and running the wheels backward spits it out. | `intake=true`, `intake_edge="Front"`, `intake_width=0.356`, `intake_height=null`, `reach=0.102`, `pickup_ticks=35` |
| `suction-vacuum` | Suction / vacuum gripper | 2019 | medium | A suction cup and vacuum pump grab a game piece by its surface instead of squeezing it with wheels. | `intake=true`, `intake_edge="Front"`, `intake_width=0.356`, `intake_height=null`, `reach=0.102`, `pickup_ticks=35` |
| `station-funnel-chute` | Human-player station funnel / chute | 2024 | medium | A passive funnel or ramp lines up with the human player station, so a human drops or slides the game piece straight into the robot. | `intake=true`, `intake_edge="Rear"`, `intake_width=null`, `intake_height=1.016`, `reach=0.305`, `pickup_ticks=20` |
| `mecanum-vectoring-centering` | Mecanum / omni (vectoring) centering intake | 2020 | high | Small angled-roller wheels on the intake shaft push game pieces toward the middle while pulling them in, so the robot can grab pieces off to the side. | `intake=true`, `intake_edge="Front"`, `intake_width=0.356`, `intake_height=null`, `reach=0.102`, `pickup_ticks=12` |
| `compliant-flex-wheel-roller` | Compliant-wheel or flex-wheel roller | 2018 | high | Instead of a solid tube, the roller is a shaft lined with squishy rubber-like wheels that grip and squeeze around game pieces. | `intake=true`, `intake_edge="Front"`, `intake_width=null`, `intake_height=null`, `reach=0.102`, `pickup_ticks=12` |
| `tube-roller-tubing` | Tube roller wrapped in silicone or surgical tubing | 2017 | high | A light aluminum or plastic tube covered in grippy rubber tubing makes a full-length roller with no gaps. | `intake=true`, `intake_edge="Front"`, `intake_width=null`, `intake_height=null`, `reach=0.102`, `pickup_ticks=12` |
| `polycord-belt-intake` | Polycord / round-belt intake | 2017 | medium | Loops of stretchy plastic cord run between grooved pulleys to pull game pieces in, like a set of skinny conveyor belts. | `intake=true`, `intake_edge="Front"`, `intake_width=null`, `intake_height=null`, `reach=0.102`, `pickup_ticks=12` |

## Storage (8)

| ID | Name | Since | Confidence | Summary | Sim settings |
|---|---|---|---|---|---|
| `single-piece-holder` | Single-piece holder (end effector with sensor) | 2018 | high | The robot holds just one game piece, usually in the same wheels that picked it up, and a sensor tells the code it has it. | `capacity=1`, `transfer_ticks=50` |
| `two-piece-serializer-2022` | Two-piece serializer with color sorting (2022 style) | 2022 | high | A short channel holds two balls in a line, checks their color, and either keeps them for the shooter or throws out the wrong-colored ones. | `capacity=2`, `transfer_ticks=15` |
| `five-ball-belt-tower-2020` | Five-ball belt tower / vertical indexer (2020 style) | 2020 | medium | Balls go up a narrow channel in a single-file line between belts, so the robot can carry five and feed them one after another to the shooter. | `capacity=5`, `transfer_ticks=15` |
| `spindexer` | Spindexer (rotating drum or floor) | 2020 | high | Balls sit in a round tub, and a spinning center drum or floor swirls them around until they drop one at a time into the feeder. | `capacity=5`, `transfer_ticks=15` |
| `large-hopper-roller-floor` | Large hopper with powered roller floor (2017 fuel) | 2017 | high | Most of the robot is a big open bin for balls, and rows of spinning rollers in the floor push them toward the shooter. | `capacity=64`, `transfer_ticks=5` |
| `expanding-net-hopper-2026` | Expanding / net hopper (2026 Rebuilt) | 2026 | high | A short hopper that fits under low field parts grows bigger once the match starts, using sliding walls or a stretchy net on top, so it can hold lots of balls. | `capacity=64`, `transfer_ticks=5` |
| `big-dumper` | Big dumper (bulk hopper that empties all at once) | 2026 | medium | The robot fills a big bin and then fires or dumps everything as fast as possible, instead of aiming one piece at a time. | `capacity=54`, `transfer_ticks=5` |
| `beam-break-conveyor-indexer` | Sensor-tracked conveyor indexer (beam breaks + encoder) | 2020 | high | A belt or roller conveyor moves game pieces through the robot while light-beam sensors count them and tell the motors exactly when to start and stop. | `capacity=5`, `transfer_ticks=15` |

## Shooter (13)

| ID | Name | Since | Confidence | Summary | Sim settings |
|---|---|---|---|---|---|
| `single-flywheel-fixed-hood` | Single flywheel with fixed hood | 2012 | medium | One fast-spinning wheel squeezes the ball against a curved fixed plate (the hood) and rolls it out, like flicking a marble between your thumb and a table. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.4`, `rps=59.92`, `elevation=0.9599`, `fire_ticks=25`, `elevation_spread=0.0349` |
| `single-flywheel-adjustable-hood` | Single flywheel with adjustable hood | 2012 | medium | Same idea as a hooded flywheel, but a motor moves the hood so the robot can change its shot angle for near and far shots. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.4`, `rps=59.92`, `elevation=0.7854`, `fire_ticks=33`, `elevation_spread=0.0262` |
| `flywheel-with-hood-rollers` | Flywheel with driven hood/back rollers (backspin wheels) | 2021 | medium | Instead of a dead hood, a second set of smaller powered wheels on the other side of the ball pushes too, so the ball gets more speed and you can choose how much spin it has. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.57`, `rps=54.95`, `elevation=0.8727`, `fire_ticks=20`, `elevation_spread=0.0262` |
| `dual-counter-rotating-wheels` | Dual counter-rotating wheels (matched speed) | 2006 | medium | Two wheels spinning toward each other pinch the ball and fling it out, like a pitching machine, so the ball can leave almost as fast as the wheel surfaces. | `shooter=true`, `wheel_d=0.1524`, `transfer=0.65`, `rps=24.98`, `elevation=0.7854`, `fire_ticks=33`, `elevation_spread=0.0349` |
| `differential-top-bottom-wheels` | Stacked top/bottom wheels at different speeds (spin control) | 2012 | medium | Two wheels pinch the game piece but one spins faster, so the piece gets launched and also spins, which can make it fly flatter or curve less. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.55`, `rps=80.04`, `elevation=0.6981`, `fire_ticks=50`, `elevation_spread=0.0262` |
| `turreted-shooter` | Turreted shooter | 2016 | medium | The whole shooter sits on a lazy-Susan that rotates, so the robot can aim at the goal without turning its wheels. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.4`, `rps=59.92`, `elevation=0.7854`, `fire_ticks=33`, `elevation_spread=0.0262`, `shoot_on_move=true` |
| `wide-drum-multilane` | Wide drum / multi-lane shooter (2026 Rebuilt) | 2026 | medium | A long spinning roller lined with many wheels shoots several balls at once in side-by-side lanes, like a ball machine on fast-forward. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.45`, `rps=64.94`, `elevation=0.9599`, `fire_ticks=12`, `elevation_spread=0.0524`, `lanes=3` |
| `linear-disc-shooter` | Linear disc (frisbee) shooter | 2013 | medium | A spinning wheel or belt drags the frisbee along a straight rail, so it leaves both fast and spinning, which keeps it flying flat. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.4`, `rps=95.02`, `elevation=0.4363`, `fire_ticks=33`, `elevation_spread=0.0262` |
| `catapult` | Catapult | 2012 | low | An arm swings up fast and throws the ball out of a cup, powered by springs, rubber tubing, air cylinders or motors. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.5`, `rps=47.75`, `elevation=0.8727`, `fire_ticks=333`, `elevation_spread=0.0524` |
| `linear-puncher` | Linear puncher / kicker | 2014 | low | A plate slams straight forward into the ball, like a punch or a soccer kick, using a stretched spring or an air cylinder. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.5`, `rps=42.02`, `elevation=0.7854`, `fire_ticks=333`, `elevation_spread=0.0524` |
| `pneumatic-launcher` | Pneumatic launcher (cylinder-fired catapult or punch) | 2014 | low | Compressed air shoves a piston out very fast to fling or punch the ball; it's simple but the air tank limits how many shots you get. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.5`, `rps=42.02`, `elevation=0.8727`, `fire_ticks=333`, `elevation_spread=0.0611` |
| `low-goal-roller-spitter` | Low-goal roller 'spitter' (reversed roller intake) | 2016 | low | The intake rollers just run backward to spit the game piece a short distance into a low goal; no aiming or flywheel needed. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.65`, `rps=14.69`, `elevation=0.1745`, `fire_ticks=33`, `elevation_spread=0.1047` |
| `pivoting-note-shooter` | Pivoting shooter body (2024 Note shooter) | 2024 | medium | The whole shooter tilts up and down like a cannon barrel, so the robot sets the launch angle for each distance and fires the ring with spinning wheels. | `shooter=true`, `wheel_d=0.1016`, `transfer=0.45`, `rps=99.95`, `elevation=0.6109`, `fire_ticks=100`, `elevation_spread=0.0175` |

## Arm (15)

| ID | Name | Since | Confidence | Summary | Sim settings |
|---|---|---|---|---|---|
| `elevator-single-stage` | Single-stage elevator | — | medium | A carriage slides up one fixed pair of rails, pulled by a chain or belt, to lift the scoring mechanism straight up. | `arm=true`, `place=true`, `arm_reach=0.552`, `arm_height=0.969`, `arm_ticks=60` |
| `elevator-continuous` | Continuous-rigged multi-stage elevator | — | high | A lift with nested stages where one rope or belt runs through all of them, so the carriage rides up first and then the inner stages follow. | `arm=true`, `place=true`, `arm_reach=0.502`, `arm_height=1.579`, `arm_ticks=30` |
| `elevator-cascade` | Cascade-rigged multi-stage elevator | — | medium | A lift with nested stages where every stage slides out the same amount at once, so the top moves faster the more stages there are. | `arm=true`, `place=true`, `arm_reach=0.502`, `arm_height=1.579`, `arm_ticks=80` |
| `elevator-tilted` | Tilted (slanted) elevator | 2023 | medium | An elevator leaned forward so that going up also moves the game piece outward toward the goal. | `arm=true`, `place=true`, `arm_reach=0.908`, `arm_height=0.918`, `arm_ticks=100` |
| `elevator-wrist` | Elevator with wrist | 2018 | high | An elevator lifts a pivoting end effector, so the robot can choose both the height and the angle of the game piece. | `arm=true`, `place=true`, `arm_reach=0.705`, `arm_height=1.579`, `arm_ticks=50` |
| `laterator` | Laterator (horizontal elevator) | 2023 | medium | An elevator laid nearly flat so it slides the game piece straight out toward far-away goals. | `arm=true`, `place=true`, `arm_reach=1.314`, `arm_height=0.918`, `arm_ticks=80` |
| `elevator-arm` | Elevator with arm | 2019 | high | An elevator carries a swinging arm, so the lift gives height and the arm gives reach and angle. | `arm=true`, `place=true`, `arm_reach=0.908`, `arm_height=1.884`, `arm_ticks=100` |
| `pivot-arm` | Single-jointed pivot arm | — | medium | One motor swings a rigid arm around a single pivot to raise the game piece in an arc. | `arm=true`, `place=true`, `arm_reach=1.01`, `arm_height=1.579`, `arm_ticks=100` |
| `double-jointed-arm` | Double-jointed arm | 2023 | medium | An arm with a shoulder and an elbow, like a human arm, that can reach around obstacles to many targets. | `arm=true`, `place=true`, `arm_reach=1.416`, `arm_height=0.918`, `arm_ticks=150` |
| `telescoping-arm` | Telescoping arm (incl. 233 'pink arm' and '2910 arm') | 2004 | medium | A pivoting arm made of nested tubes that slide out, so the robot can set the arm's angle and length separately. | `arm=true`, `place=true`, `arm_reach=1.416`, `arm_height=0.918`, `arm_ticks=100` |
| `four-six-bar-linkage` | Four-bar and six-bar linkages | — | low | Arms made of linked bars that keep the game piece level (or at a set angle) as it lifts. | `arm=true`, `place=true`, `arm_reach=0.705`, `arm_height=0.664`, `arm_ticks=50` |
| `roller-claw` | Roller claw | 2011 | medium | A claw with spinning wheels or rollers that sucks a game piece in and spits it out instead of pinching it. | `arm=true`, `place=true`, `arm_reach=0.502`, `arm_height=0.512`, `arm_ticks=30` |
| `pneumatic-claw` | Pneumatic claw / gripper | 2011 | low | A claw that air cylinders snap open and shut to pinch and hold a game piece. | `arm=true`, `place=true`, `arm_reach=0.502`, `arm_height=0.512`, `arm_ticks=20` |
| `hatch-panel-2019` | Hatch panel mechanisms (2019) | 2019 | high | Grabbers built for 2019's flat plastic discs: wheels or pistons through the center hole, suction cups, or pistons that push the disc onto Velcro. | `arm=true`, `place=true`, `arm_reach=0.502`, `arm_height=1.655`, `arm_ticks=30` |
| `coral-algae-end-effector-2025` | Coral and algae end effectors (2025) | 2025 | high | Wheel-driven holders that grab a PVC-tube coral and drop it onto a reef branch, often with a second wheel for the big algae ball. | `arm=true`, `place=true`, `arm_reach=0.502`, `arm_height=1.579`, `arm_ticks=30` |

## Endgame (11)

| ID | Name | Since | Confidence | Summary | Sim settings |
|---|---|---|---|---|---|
| `rope-climber-ratchet-winch` | Rope climber (spool winch) | 2017 | high | A spinning drum on the robot catches a hanging rope and winds it in, hauling the robot up until it presses a touchpad. | `climb=true`, `lift=0.572` |
| `telescoping-hook-climber` | Telescoping hook climber | 2020 | medium | Nested tubes slide out like a telescope to lift a hook above a bar, then a winch pulls them back in so the robot hangs. | `climb=true`, `lift=0.508` |
| `traversal-rung-climber` | Rung-to-rung traversal climber | 2022 | high | A climber that hangs on one bar, then reaches up or swings to grab the next higher bar, repeating rung to rung. | `climb=true`, `lift=1.524`, `stroke=0.5` |
| `hab-stilts-lift` | Stilt lift (climbing legs) | 2019 | medium | Legs push down from the robot's frame to jack the whole robot up to a raised platform, then small wheels roll it on. | `climb=true`, `lift=0.559` |
| `elevator-driven-hab-lift` | Elevator-powered lift | 2019 | medium | The robot locks a climbing foot to its scoring elevator, then runs the elevator 'down' so it pushes the whole robot up onto a platform. | `climb=true`, `lift=0.559` |
| `buddy-climb-forks` | Buddy-climb forks, ramps, or bar | 2018 | medium | One climbing robot drops forks or ramps, or adds a bar, so its alliance partners get lifted or can hang alongside it. | `climb=true`, `lift=0.394` |
| `chain-hook-climber-trap` | Chain hook climber with Trap scorer | 2024 | high | Hooks reach over a sagging chain and a winch pulls them down so the robot hangs, often high enough to drop a note into the Trap above. | `climb=true`, `lift=0.406` |
| `cage-claw-climber` | Cage claw climber (deep and shallow cage) | 2025 | high | A claw grabs a hanging metal cage and a winch swings it to drag the robot up off the floor; the deep cage hangs almost to the carpet, so the robot must lift further. | `climb=true`, `lift=0.254` |
| `drive-on-balance-platform` | Drive-on balance platform | 2012 | medium | The robot drives up onto a see-saw platform and stops where it sits level; skilled driving or gyro code does the work, not a lifting mechanism. | `climb=false` |
| `pyramid-ladder-climber` | Pyramid ladder climber | 2013 | medium | The robot climbs the slanted corner of a steel pyramid rung by rung, like a ladder, for up to 30 points at the top level. | `climb=true`, `lift=1.524`, `stroke=0.5` |
| `tower-rung-climber` | Tower rung climber | 2026 | medium | The robot hooks the rungs of a short ladder built into its alliance wall; just getting off the floor scores, and climbing higher scores more. | `climb=true`, `lift=1.3`, `stroke=0.5` |

## "None" choices (not researched)

These come from `web/library.ts` and let a system be left out.

| ID | Name | System | Summary | Limit |
|---|---|---|---|---|
| `no-intake` | No intake | Intake | Starts with its preload only. | Cannot collect |
| `no-shooter` | No shooter | Shooter | Scores by placing or not at all. | Cannot score from range |
| `no-arm` | No arm | Arm | No placement mechanism. | Cannot place at height |
| `no-climb` | No endgame | Endgame | Stays on the carpet and keeps scoring. | No endgame points |
