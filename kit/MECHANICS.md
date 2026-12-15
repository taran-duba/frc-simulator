# Version 1 draft catalog

Generate the authoritative JSON Schema with `frc-sim schema`. The core validates references and numerical limits after deserialization. All commands print JSON on success and exit nonzero on failure. Run from a directory with a writable work subdirectory. Supply local paths. No network is used for import or simulation.

```sh
frc-sim prepare-field --step input/field.step --out work/prepared
frc-sim inspect-field --prepared work/prepared > work/parts.json
frc-sim validate-season --definition work/season.json
frc-sim import-season --definition work/season.json --tags input/tags.json --prepared work/prepared --out work/draft
frc-sim validate-season --package work/draft
frc-sim smoke --package work/draft --seed 42 --events work/ledger.json
frc-sim install-season --package work/draft
```

The package directory contains manifest.json with SHA-256 checksums, season.json (including coverage), apriltags.json and assets. The assets include cache.json, geometry.json, positions.bin (little endian XYZ float32 meters) and indices.bin (little endian u32 triangles). Part boxes and triangle offsets are in flattened assembly coordinates. OCCT resolves source units and transforms. Set cad_rotation to intrinsic XYZ Euler radians, followed by cad_offset in meters. Use hidden_parts for exact CAD labels of props replaced by simulated bodies. Explicitly name the layout variant. Layout quaternion keys use capital W,X,Y,Z. Never derive the playing area from total mesh bounds alone.

- Canonical field axes run from the blue wall toward red, left and up. Distances use meters, mass kg, angles radians, time 100 ticks per second. The plan maps north up. Three.js maps (x,y,z) to (x,z,-y). Side 0 is blue. Side 1 is red.
- A rectangular floor at zero and 0.6 m perimeter are implicit. Optional perimeter_height (0.05–5 m) and floor_friction (0–2, default 0.5) configure Rapier contacts. Drive traction remains profile-controlled. Blocks are full-size boxes rotated by pitch about Y, then optional yaw about Z. Up to 16 piece types per season, spherical unless tube is set. Spawns are centers. Check every spawn and source outlet against all rotated blocks. Clearance uses a bounding sphere, radius hypot(radius, length/2) for a tube. Leave a small gap at staged supports. Block rotations are about their centers. Each robot start is x,y,yaw. Profile size is length,width,height. COM and outlet are local offsets from chassis center. Speed and acceleration use SI units. Intake extends along positive local X. Hopper ownership is exclusive. Launch inherits chassis velocity. Downward plane crossings within target radius award points to the target side once. A return requires delay and a clear return_to center. Optional return_velocity uses world axes. Optional approach lists desired firing headings by slot modulo list length.
- An optional block side gives alliance coloring. Optional sources model human-player reserves. Each source supplies a unique id, side, stock, world outlet and velocity, interval in ticks, allowed non-Coast phase IDs and initial open flag. Stock gets stable piece IDs after preloads. At each eligible tick before robot actions, an open gate with stock and expired cooldown releases one piece if its outlet is clear. Obstruction preserves stock. The next release is at least interval ticks later. If throw is present, an initially open source starts in Auto. Auto uses the throw outlet, velocity, interval and seeded horizontal spread in radians, attempting a new throw at the start of each eligible active phase. Hold pauses supply. Dump uses the normal outlet even during inactive shifts if the phase is allowed. Both consume the same reserve. Mode changes, Feed and Throw are logged. No infinite supply or automatic refill. Total spawns plus stock may not exceed 1024.
- Auto runs the assigned waypoint list, or bot fallback for unassigned nonhuman robots. Waypoints use speed caps, heading, wait ticks and one action. Intake runs along the segment. Fire attempts once at arrival. Place or Climb must be held through the arm cycle using wait. Drive accepts human commands or bots. Coast removes drive and mechanism commands while physics continues. Sandbox defaults to the first Drive phase and allows selection of another Drive phase before running. A station requires side, eligible phases, reach, height, angle tolerance and exclusive occupancy. Place consumes one held piece. Climb applies a timed lift impulse controller and latches until phase end. No joint or final referee semantics.
- Both, None, Leader and Trailer select active scoring alliances. Leading phases with count_entries accumulate active entries only. Ties select a side from the seed. The last tick of a phase processes its crossings before PhaseEnd. The next phase starts at that boundary. PhaseStart, PhaseEnd and Finish dispatch per side in order. Robot actions use slot order. Crossings use stable piece order. Target sensor_ticks delays assessment.
- Rules in array order match a trigger and condition. Use an enum string for a unit condition or an object with one enum key and its value. Inside tests release center for Entry, current robot center otherwise. Objective names a target or station. Counters start at zero. Conditions read previous effects. Award adds to the event side, Penalty subtracts, OpponentAward credits the opposite side. Finish accepts only Rank, and Rank requires Finish. For a final counter change, use PhaseEnd with a Phase condition naming the last phase. Zones require 0 ≤ min < max < 100 on each axis, including Z. Set and Add change alliance counters. Rule effects never emit further triggers. Caps include 128 rules, 64 predicate nodes per rule, depth 8, 8 effects and 100000 ledger entries. Manual adjustments change points only. Corrections close at Finish.
- Every rule source must match an Automatic or Approximate coverage entry. Required Unsupported blocks validation. Manual and optional Unsupported entries remain in reports. Coverage completeness needs human review. No arbitrary scripts, custom runtime extensions, shapes other than spheres and hollow tubes, automatic knock-off, arbitrary stacking, general contact events, free-form timers or nested scheduling. Preserve unsupported drafts separately.


Optional robot auto_aim defaults off. It affects human shooting only. The controller adjusts chassis yaw and solves for a high launch angle at fixed speed with no lead compensation. Optional driver_station_y gives two rows of three lateral camera positions in meters, blue then red, ordered from the drivers’ left to right. Unspecified rows default to evenly spaced stations. Eye height and wall inset are presentation choices.

New packages use manifest version 3 with validation.json. Season definitions remain version 1. The report includes source hashes, units, field and CAD transform, variant, manual, declared rule coverage, linked rule IDs, review flags and severity. Info identifies automatic handling, estimate marks approximations, warning calls for manual review and blocker rejects required unsupported mechanics. A missing or stale report rejects a version 2 or 3 package. Version 1 packages still load and can regenerate reports using validate-season. A valid draft always requires human review for missing or incorrectly declared rules. Validation of a readable but semantically invalid definition also prints a JSON report and exits nonzero.

Targets accept optional sides (3–32, regular polygon, first vertex on +X, radius measured to a flat), sensor_ticks and grace_ticks. A crossing enters processing for sensor_ticks, then issues Entry using the activation state at assessment or the inclusive grace interval since deactivation. Processing past the final boundary earns nothing. Return delay starts at assessment. Use either return_to or outlets, a list of world position/velocity pairs with seeded selection. A blocked exit waits and tries another every ten ticks. Overlaps tests the rotated robot envelope at release for Entry and the current pose otherwise. RobotSide tests the acting robot rather than target ownership.

Climb stations may define assessment with a phase ID, minimum bottom clearance in meters and simultaneous slots. A successful lift latches through the assessment phase and receives credit at phase end if reach and clearance still hold. In sandbox credit is immediate after stable attachment because there is no timed phase boundary. Latch models hook contact and does not adjudicate every physical contact.

Optional robot.bot has role Scorer, Hybrid or Defender, speed_scale 0.1–1, reaction_ticks 1–50 and steering_noise 0–0.25. Speed scales normalized drive commands. Noise perturbs turn input deterministically. Hybrid switches to defense during inactive Drive windows. Eligible climbs and placements take priority. Teammates yield shared climb approaches to the highest point capability, with slot order breaking ties. Basic collection remains available by omitting bot. None of these settings grant scores, move a chassis directly or override a human or authored route.


### Piece types

Keep piece as the primary definition and add extra_pieces as an array of the same shape. Each has a unique id, radius, mass, friction, bounce and spawns. Omitted type references use the primary piece. A source, target or placement station selects one piece_type. A robot has allowed_pieces (nonempty list of unique type IDs, default primary only) and preload_type. Its outlet must clear its largest accepted piece. The hopper is FIFO. Wrong-type entries pass through without credit. PieceType matches an event's type ID. Instance IDs follow all spawn groups in declaration order, robot preloads, then source reserves. Returns retain ID and type. A snapshot with extra types carries piece_types parallel to pieces, with zero for primary and 1 onward for extras. See seasons/sorting.json for a synthetic example.

### Mechanisms

Optional robot.equipment configures intake, shooter, place and climb flags. Placement and climbing also require arm. An enabled shooter needs outlet clearance for all accepted types. An installed intake covers intake_width meters centered on intake_edge (Front, Left, Rear or Right) and extends profile.intake meters. Null width uses the entire selected edge. transfer_ticks delays release and placement after pickup without changing possession. Preloads are ready immediately. elevation_spread is the maximum signed angle variation in radians derived from seed, release tick and piece ID. Disabled route actions fail validation. Omitted equipment retains front intake, immediate transfer, zero spread, shooter and any installed arm capabilities. Optional `profile.lanes` (1–8, default 1) gives a wide drum shooter that many side-by-side lanes. Each lane fires once per `fire_ticks`, staggered so pieces stream out one after another across the lanes at `lanes / fire_ticks` per tick; `profile.capacity` is 1–200.

RobotEnter evaluates its condition per robot after physics each tick. OpponentContact tests direct opposing chassis contact. OpponentInteraction also includes both robots touching a common free piece. Use OpponentTouching with a list of block IDs on either contact trigger to require the other robot to touch at least one named block. All three triggers fire on the first matching tick, then require a nonmatching tick before rearming. Tracking is per rule, actor and opposing slot. Both contact directions are considered, so use Side for directional rules. Conditions match the acting chassis unless explicitly named otherwise. No contact smoothing. The same actors may separate and contact again.

OpponentAttached matches an opponent using a listed climb station, including the timed lift. OpponentAbove compares the lowest point of its rotated chassis box with an absolute height in meters. Both are valid only for opponent contact or interaction triggers. CreditOpponentClimb names an assessed station on that opponent's side. In an eligible match phase the opponent receives the highest such assigned level once at its assessment instead of any ordinary latch at that boundary. This dispatches the station's normal Climb event and counter effects. Practice does not award deferred overrides.

A Coast phase can specify `assess_at_rest` for stations assessed in that phase. For example, `{"linear_mps":0.02,"angular_rad_s":0.05,"ticks":5}` freezes station credit once every chassis stays within both limits for five consecutive physics ticks. Motion is measured by the translation and rotation between successive Rapier poses. Any moving robot resets the count. The scheduled phase boundary is the deadline and is the default when the property is absent. Other scoring and processing continue through that boundary. Limits are 0–0.5 m/s, 0–1 rad/s and 1 through the phase duration in ticks. Treat thresholds as calibration estimates.

## Evidence and physical registration

New drafts should include `evidence`. Supply the exact local manual reference or URL, SHA-256 of the original bytes, applied update list, event profile and a `builtins` object mapping coverage source strings to Phases, Supply, Entry, Placement or Climb. Automatic coverage must map to an available built-in or a rule with that source. A link cannot verify the interpretation. Keep assumptions and deviations in coverage impact. Existing definitions without this block are legacy review drafts.

Run `check-registration --definition work/season.json --prepared work/prepared --tags input/tags.json` before import. Before authoring gameplay, substitute `--alignment work/alignment.json` for the definition. This smaller object has field, variant, cad_offset, cad_rotation, optional hidden_parts and registration. Copy registration into evidence.registration for the final definition. Use the same field, transform and variant. No game rules are inferred.

Registration contains variant, step_sha256 (cache.json source), geometry_sha256 (files[0]), layout_sha256 (exact input bytes) and landmarks. Each landmark contains part (zero-based inspect-field ID), name (exact part label), tag (layout ID) and either normal (CAD direction) or back (index of the back sheet, center toward front). Optional point in CAD meters defaults to the part bounding box center. Verify the front face convention against the drawings. Do not select faces by proximity alone. The transform rotates by intrinsic XYZ radians then translates in meters. Tag +X is the expected normal. Use all available IDs and inspect unmatched tags. At least three distinct correspondences must span the field. The local review limits are 20 mm and 2 degrees. They are not official tolerances. Check hidden label counts and recovered_faces in inspect-field. Missing evidence cannot qualify as aligned. Failed evidence blocks import. Keep old packages intact and generate a fresh revision and prepared directory if source files or converter settings change.

## Easy to miss

Reported by independent authors working only from this kit.

- One ID namespace covers blocks, targets, stations, sources, robots, phases and piece types. A cage block and its climb station need different IDs (`E_ID duplicate or invalid NAME`).
- `Auto` control and counted entries are only accepted before the first phase that stops counting entries, in practice the opening phase. Routes therefore script the opening phase only. Teleop, endgame and climb behaviour comes from bots or a human, so derive those expectations from full-match ledgers or check them by hand in the app.
- A route holds at most 256 waypoints. Each needs a position at least the chassis radius inside the perimeter, heading within ±7 rad, speed above 0 and at most the profile speed, wait at most 6000 ticks and an action the robot's equipment allows. `E_ROUTE /robots/I/route/J` names the waypoint and the cause.
- `tube.bore` is the radius of the hole, below the outer `radius`.
- Block `pitch` turns about +Y by the right-hand rule, so positive pitch lowers the +X end. Yaw is applied after it.
- Arm values: `reach` is the largest horizontal distance in meters from chassis center to station center, `height` the largest vertical difference between them, `lift` the highest climb `station.lift` the arm can pull and `ticks` the cycle time. A station's `tolerance` is the allowed heading error in radians. Climb `station.lift` (0.05–3 m) is how far the chassis rises; Place stations use 0.
- Ledger kinds: a placement logs `Place ID` and no Release. Contact rules log the rule with ` vs ROBOT` appended. Counters that are still zero are absent from smoke output, and an `event:` expectation may be 0.
- Bots steer around colliders only. A zone or station footprint with no block is not avoided, so a penalty rule on such a zone will fire on bot traffic. Either give the structure a collider that leaves real lanes open or report the rule as bot-sensitive.
- `field-converter` takes no options or help flag. Run it through `frc-sim prepare-field`.
- Smoke reports events, counters and scores, not poses. Check staging stability and clearances in the desktop 3D view.

## Rule context and expected cases

Objective matches a target on Entry and a matching station kind on Placement or Climb. PieceType requires Pickup, Release, Entry, Placement or Dislodged. Objective and Group also accept Dislodged. Phase boundaries and Finish have no robot. Opponent predicates require a contact or interaction. OpponentAttached requires a completed latch. Entry is physical assessment even for zero points. Active means currently active. Credited is only valid on Entry and includes eligible grace periods. RobotSide, HeldAtLeast and release pose predicates may have no attribution on Entry. Unknown stays unknown under Not and cannot on its own trigger an award. If a piece crosses multiple matching target planes in one tick the first declared matching target wins. Use disjoint volumes wherever possible.

Use `smoke --expect path.json` with a flat object containing 1–64 exact checks. Keys are JSON pointers into smoke output or event: followed by an exact event kind. For the synthetic range only, `{"/score/0":3,"event:Pickup":1,"event:Entry basket":1,"/conserved":true}` checks the default bots. Derive your own expected cases from source rules before testing. Mismatch exits nonzero with failed_checks. Smoke still checks completion and conservation without an expectation file.

### Driver controls come from the data

The app has no per-season control code. Every driver action is derived from what the season declares, so model each scoring path with these declarations or it cannot be played:

| Driver action | Appears when the season has | Default keys / standard gamepad |
|---|---|---|
| Intake | any robot with an intake | Shift / LT |
| Shoot (auto-aim) | `targets` for the robot's side | K or Space / RT |
| Drive to shoot | `targets` and a shooter | R / LB |
| Pick scoring level | socket stations; levels are distinct `group`s (or ids) per side, lowest center first | 1-4 / D-pad down, left, right, up |
| Place (auto-align) | `Place` stations and a robot with an arm | P / RB |
| Climb | `Climb` stations and a robot with an arm | C / Y |
| Human player dump | a nonempty source currently in Hold | V / X |

Group sockets by level. For more than four levels, press and release the fourth binding repeatedly to cycle 4 through the last level, or select any level directly in the inspector. An open source feeds on its own interval and shows no dump control. If the manual gives drivers an action none of these rows can express, mark that mechanic required and Unsupported rather than approximating it silently.

### Hollow tubes, sockets and removal

A piece with `tube: {"length", "bore"}` is a hollow cylinder of outer `radius`. Twelve tangent wall boxes form the collider, so the bore stays open and mass matches the declared value. The long axis is local Z and spawns stand upright. Targets reject tube types because plane sensors assume spheres. A shooter can still launch an accepted tube, so restrict `allowed_pieces` or leave it unequipped when the manual forbids it. Snapshots with any tube type carry `piece_rotations` (XYZW quaternions, null for spheres and for pieces held or in reserve).

A placement station may add `socket`. `yaw` is the outward normal in the floor plane. The robot must face inward within `tolerance`. `tilt` raises the seated axis from vertical. A nonzero `peg_radius` (below the bore) rejects approaches whose heading error would push the tube wall into the peg. `blocked_by` names a piece type whose free instances intersecting the seated axis prevent placement. A seated piece is fixed at the station center with the socket rotation until removed. Only one piece per socket. Seated pieces are not colliders, so validation rejects any two tube sockets whose seated walls would intersect (`E_OVERLAP /stations/I/socket seated piece intersects /stations/J`), whatever their side, group or level. Derive each center and tilt from the real seat geometry so neighbours clear by at least the tube wall; a supported upper seat exactly one length above its base touches without intersecting and passes. The check samples the walls, so also review tight seats by hand.

`phase_points` maps phase IDs to the value credited for placements in that phase, otherwise `points`. `group` labels related stations. A robot command may set `placement` to a station index; the robot then places only at that station or another in its group. Without it, the highest eligible value wins. `bot_phases` limits bots to a subset of `phases`. `transfer_to` (no socket) moves the same piece identity into a named source of the same type instead of seating it, for example a processor feeding an opposing human player. `intake_height` lets an intake collect pieces up to that height above the floor.

`socket.restore` allows paused manual removal, `Slot` or `Group`. Desktop **Simulate → Dislodged piece** and `Game::dislodge` return the same piece ID to physics just outside the socket. The space must be clear and the match open. Slot removal debits that piece's credit and a later placement at the same station restores it. Group removal debits the lowest credit among occupied stations with the same side, group and piece type and later placements restore credits in reverse order. The ledger records `Dislodged ID` with the negative delta and dispatches `Dislodged`, which has no robot. Use it with Group or Objective to decrement counters. Counters that record past achievements, such as Auto bonus pieces, are unaffected unless a rule changes them. No automatic knock-off or contact descoring.

`RobotPhaseEnd` fires once per robot at every phase end after latch assessment, before `PhaseEnd`. Its conditions see that robot, for example Side, Overlaps and `Climbed` (credited climb this match). `OpponentCounterAtLeast {key, value}` reads the other alliance's counter, for shared bonuses. Targets may use `rectangle: [x_width, y_length]` instead of a circular or polygonal opening.

### Supported placements and delivery

See seasons/stack.json. An upper socket may declare `"supported_by":"shelf"` to require a seated lower piece. Both are upright, unpegged tube sockets with the same XY, side, group, piece_type and Group restoration. Set the upper center exactly one tube length higher (within 1 mm). At most one upper per lower, no chains. They share a driver selection. The upper cannot be placed first. Removing the base debits one pooled credit and the surviving upper settles into the base with its own ID and a zero-point Settle event. This is a fixed two-layer approximation. Partial offsets, tipping stacks and spontaneous support loss are unsupported.

For an intermediate lob instead of a direct shot, add `"shuttle":{"margin":1,"landing_fraction":0.5}` on a target. Beyond that goal by more than margin meters measured from the alliance X wall, a policy bot or human auto-aim lobs toward the given fraction of the wall-to-goal distance at current Y (1 m edge inset). The nearest enabled compatible goal controls the tactic. Omission means direct delivery anywhere. Explicit routes still control their own shots.

### Rule transitions

See seasons/relay.json. Example effects:

```json
[
  {"Transition":{"after":0,"change":{"Target":{"id":"bonus","enabled":true}}}},
  {"Transition":{"after":30,"change":{"Target":{"id":"bonus","enabled":false}}}},
  {"Transition":{"after":30,"change":{"Source":{"id":"reserve","open":true}}}}
]
```

IDs are global. Scope side-dispatched events with Side to avoid duplicate work. TargetEnabled takes a target ID and reads the rule switch only (initially true). Active reads the phase side. A closed switch overrides phase grace, excludes bot and auto-aim selection and still processes crossings with zero credit and ordinary recycling. Credited is frozen for each assessment. An open source uses Auto if throw is present, otherwise Dump. Closing sets Hold. Supply is still subject to phase, obstruction, interval and finite stock. Operators can subsequently change mode.

After zero runs inline. Delays 1–60000 ticks run after physics advances to the due tick, before contacts, crossings and phase end, ordered by scheduling ledger ID. Due events reference that ID. The next feed uses the resulting gate. No nested dispatch, no transitions on Finish. Up to 1024 pending changes, overflow faults the run. Changes persist across phases, pending work past Finish never runs and reset starts fresh.
