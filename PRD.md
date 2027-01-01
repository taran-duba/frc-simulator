# FRC Game Simulator — V1 Product Requirements Document

**Revision:** 1.0 · December 13, 2026  
**Release target:** December 20, 2026 (functional macOS V1)  
**Kickoff target:** 2027 season readiness after a dedicated testing and refinement period  
**Primary user:** YETI Robotics and other FRC teams evaluating hypothetical robots and new games  
**Implementation budget:** Five five-hour usage windows across two existing Plus plans, approximately ten substantial coding runs by the owner's estimate. This is an allocation constraint, not a guarantee of model throughput.  
**Status:** Approved product decisions; see STATUS.md for what is built. The owner amended sections 1.3 and 3.3 on December 27, 2026: robot CAD import and the mechanism bench (section 3.6) are now in scope.

Read `AGENTS.md` for build order, `ACCEPTANCE.md` for release gates, `STATUS.md` for the handoff ledger, and `SEASON_KIT_SPEC.md` for the import contract. Those files are part of this specification. The acceptance gates take precedence over optional enhancements.

## 1. Product definition

Build a local-first desktop FRC gameplay simulator with one authoritative Rust 3D physics engine, two synchronized visual representations, configurable hypothetical robot archetypes, and a season package system. The tool must answer whether a robot concept, mechanism configuration or autonomous idea is feasible within a modeled game. It is not a substitute for engineering-grade controls simulation or official officiating.

The defining workflow is a mock kickoff: given an official game manual PDF, Onshape STEP export and official AprilTag layout, a local coding agent uses the bundled generation kit and CLI to prepare a first playable draft while the owner is at lunch. Human review remains mandatory before results inform decisions. The user should not have to manually convert CAD or supervise routine import operations. No application-integrated LLM or paid API is necessary.

The first reference game is 2026 REBUILT. Before 2027 kickoff, validate 2025 REEFSCAPE independently against the same engine. REBUILT is a fixture and validation target, never a reason to hardcode rules into the core.

### 1.1 Success measures

- Functional V1 on the owner's M4 MacBook Air (10-core CPU/GPU) by December 20; Windows compatibility planned, packaging and verification after V1.
- At kickoff, under five minutes of active setup and a 30–60 minute unattended first-draft import target, measured from locally available source assets. Downloads and agent availability are separately recorded. No claim of guaranteed success for unknown mechanics or untested file sizes.
- A six-robot REBUILT match completes with valid scoring, timing, autonomous execution and adaptive bots, including the official field's game-piece population.
- All 15 confirmed release gates pass, with actual evidence. A useful partial build is not a release-ready V1.

### 1.2 Fallback order (owner-approved)

1. Season ingestion and future game compatibility.
2. Physics accuracy and robot interactions.
3. Robot configuration and experimentation.
4. Full 3v3 matches and AI opponents.
5. Autonomous routine editor.
6. UI/UX and visual polish.

Simplify implementation depth from the bottom up; do not silently delete a confirmed release gate. A missed gate means the release is incomplete. Keep the build runnable and report the exact gap.

### 1.3 Explicit non-goals

No WPILib code integration, PhotonVision camera/sensor simulation, AdvantageScope replacement, MapleSim replacement, deployable PathPlanner trajectory generation or PathPlanner import in V1. No finite-element stress analysis, individual swerve modules, full articulated robots in matches, cloud accounts, multiplayer networking, integrated AI chat, paid APIs, live tournament systems, comprehensive official officiating, replay system, batch strategy optimization, advanced analytics, plugin marketplace, or Meta Lab integration. No Windows-specific packaging work until macOS V1 is stable. Future integration with `taran-duba/frc-meta-lab` is a boundary/interface goal only; no changes to that repository.

Amended by the owner on December 27, 2026. Robot CAD import and motor modelling left this list: a robot can be imported from Onshape, SolidWorks or STEP and driven, and one mechanism at a time can be tested with pieces and wheels that deform (section 3.6). What stays out, on purpose: robot code generation, tuning dashboards, a code editor and running robot code in the simulator. Teams already use MapleSim to test code and AdvantageScope to see what it does. Fieldlab answers a different question: does this mechanism work, does this robot fit, and does it win more matches.

## 2. Architecture and stack

Use Tauri 2, Rust, Rapier3D, React/TypeScript/Vite, Three.js (React Three Fiber if helpful), Canvas 2D, and a restrained Tailwind/shadcn UI. Use Serde and JSON Schema tooling for contracts, Vitest for frontend units, Cargo tests for Rust, and a practical frontend integration/smoke harness. Pin working versions and commit lockfiles; do not force particular unverified version numbers. Store projects as versioned local files; SQLite is optional and not required unless justified by a measured need. Prefer simple atomic file saves over a database migration project.

Keep a small workspace, e.g. `crates/sim-core`, `crates/sim-cli`, `apps/desktop`, `tools/cad`, `seasons`, `tests`, `docs`. Internal modules are preferable to many microcrates. The core must build/test without Tauri or a renderer. All physics, gameplay, command handling, bot decisions and score state live in Rust. Frontend never maintains a competing physics or score state. Renderer consumes snapshots and interpolates visuals only. CLI and desktop must call the same core functions; avoid a separate headless game implementation.

```text
Local STEP + tag layout + agent-generated draft
           |                         |
  shared CAD converter        validated season package
           |                         |
           +----- asset cache -------+
                         |
         Rust simulation + rules + robot controllers
                 |               |
             CLI runner       typed Tauri IPC
                                  |
                       React 2D / Three.js 3D
```

### 2.1 Runtime contract

- Physics uses fixed dt, default 1/100 s; a tested 1/60 s preset is acceptable. No frame-dependent gameplay. Advance by integer ticks, maintain bounded wall-clock catch-up, report overload, and do not skip gameplay ticks silently. Pause stops sim time, reset reconstructs initial state, step advances one tick when paused. Time scale changes wall-clock pacing, not physics dt.
- Single simulation worker owns mutable world; typed commands are validated and applied at tick boundaries in a stable order. Use bounded snapshot/event channels; never send meshes per tick. Snapshot stream ~20–30 Hz with interpolation; authoritative tick, match phase, transforms, scores, game-piece state, robot/mechanism state and diagnostics included. Provide initial full snapshot on attach/reset and a monotonic world epoch to reject stale frames.
- Stable IDs and seeded RNG; sorted iteration/order for gameplay effects and bot tie breaks; no wall-clock randomness. Same build/config/input/seed on the same machine must reproduce rule outcomes. Cross-platform bitwise determinism is not a V1 promise. Record seeds and configuration hashes with results.
- Explicit coordinate conversions at boundaries: meters, seconds, kilograms, radians; right-handed WPILib field convention (+X toward red, +Y left when looking along +X, +Z up), blue-wall origin per official layout. Three.js uses Y-up: map `(x,y,z)` to `(x,z,-y)` with corresponding rotations; test transform and inverse. 2D uses one documented field-to-screen mapping and correct hit testing. Never change world origin on alliance selection; mirrored starting poses are authored or derived from a declared transform, not assumed for all seasons.
- Persist only inputs and durable results, not Rapier object handles. Atomic temp-write/rename, schema versions, migration or clear unsupported-version rejection. Cache invalidation by source hash, converter version and conversion settings. Do not execute arbitrary code from imported packages.

## 3. User workflows and workspace

Six straightforward sidebar workspaces share the same field renderer and inspector: Overview, Season, Robots, Autos, Simulator, Results. Dark engineering-tool visual style. Standard controls and responsive layouts; no docking framework, animated dashboard, or fake data. A single switch selects 2D or 3D; side-by-side is optional. Provide orbit/pan/zoom in 3D, zoom/pan in 2D, reset camera, layer toggles for colliders, zones and AprilTags, and clear selected robot/field object highlighting. All editing controls must change actual saved configuration. Disable edits during active matches unless explicitly supported (manual officiating is supported).

### 3.1 Overview and storage

Create/open project; list installed seasons and recent local projects; select active season. Ship a real playable reference package or documented local build/import process using official assets where redistribution is permitted. Never claim included assets if not actually shipped. Projects reference immutable season revisions, robot profiles, autos and match setups. Export/import portable bundles with manifest and hashes. Support duplicate/edit/delete with confirmation; prevent broken references or report them. Persist after restart. Draft season versions and validated versions visibly distinct. Never overwrite an existing verified revision silently.

### 3.2 Season import/editor

Accept `.step`/`.stp`, WPILib-style tag JSON, and generated season JSON directly; source PDF is consumed by the external agent and stored as provenance if supplied. Drag/drop or native file selection. Wizard steps: select files, process CAD, inspect scale/orientation and field alignment, verify geometry/semantic objects and rules, validate, save revision. Show progress/cancel/error logs, warnings and supported/unsupported rule coverage. Recoverable imports retain drafts and do not corrupt previous working packages.

Basic forms and 2D position editing for field object colliders, scoring volumes, spawn locations, starting poses, tag overlay and configuration values. Support numeric transform editing, list selection and preview in 3D. No visual scripting/node editor. Rule editing may use structured forms plus a validated JSON editor for complex conditions. A user should be able to correct an AI-produced supported configuration without changing source code.

### 3.3 Robot builder

Parameter-based profiles, or a robot imported from CAD (section 3.6), which fills the same settings. Without CAD: procedural meshes with alliance color, footprint, bumpers, heading marker and simple visible mechanism state. Robot is a chassis plus supported functional components; no CAD assembly editor. Required drivetrain profiles: swerve (holonomic) and differential (nonholonomic). Validate dimensions, mass, center of mass, speed, acceleration, angular limits, clearance and traction; defaults clearly labeled as estimates. Support editing component location and orientation numerically, not custom 3D joint assemblies.

Minimum components: intake, storage/hopper, shooter, placement/elevator, climber. Components can coexist and expose a common action interface. Configure intake region, acquisition interval, allowed piece types, capacity; storage and transfer timing; shooter outlet pose, launch speed/angle, fire interval and optional seeded variation; placement target height/reach and cycle time; climb reach, eligibility and duration. Permit disabling components. Reject invalid combinations and impossible values rather than silently coercing them. Generic mechanisms support future games; no hardcoded fuel-only logic. Default REBUILT robot templates use actual modeled capabilities, not arbitrary instant scoring.

### 3.4 Autonomous editor

Visual 2D editor: select season/robot, set start pose, place/drag/reorder/delete waypoints, specify heading, speed constraints, wait and mechanism actions. Save/duplicate/import/export. Use simple polyline/interpolated following with speed/acceleration constraints. Optional simultaneous drive and intake via a per-segment action flag; no arbitrary parallel graph, dynamic replanning or deployable path export. Execution is a controller emitting normal drive/mechanism commands, not direct pose mutation. Report completion time, missed actions, collision/stall and timeout. Match phase transition cancels auto and clears pending commands; teleop controls take over cleanly. Estimated time clearly labeled approximation; actual time from ticks.

### 3.5 Simulation modes and controls

Shared world/engine for sandbox (no enforced match clock; spawn/reset/test components), practice (one robot or selected routine, optional others), match (3v3, configured starts/robots/controllers). Human keyboard fallback plus physical gamepad (test a real controller on macOS); normalized axes, deadzones, configurable bindings, alliance-relative or field-relative control, safe neutral command on disconnect/focus loss. Human controls simulated robots only, never hardware. Every slot selectable human/bot/auto or disabled where mode allows; a full match has six active robots. In V1 one human-controlled slot at a time is sufficient; remaining slots use bots. Start/pause/reset and speed presets; scoreboard and phase/timer; per-robot inspector for position, velocity, heading, possession, mechanism state and controller. Manual penalties/score correction logged with reason and phase, no hidden mutations.

### 3.6 Results

Display final alliance scores, scoring/penalty breakdown, phase totals, robot acquisition/scoring counts and climb outcomes where attribution is known. Track seed and season revision. Use actual events, not estimated/fabricated stats. Export results JSON (CSV optional). No replay or strategic prediction dashboard.

### 3.6 Robot CAD and the mechanism bench

Added December 27, 2026. The contract is docs/PROTOTYPING_SPEC.md.

- **Import** an assembly from an Onshape link, a SolidWorks exporter file, a SolidWorks Pack and Go zip (converted through the user's own Onshape account) or a STEP file. Onshape and the exporter keep mates and masses. STEP and Pack and Go do not, so the user marks what moves.
- **Recognize parts** from a catalog of FRC motors, wheels, modules, gearboxes and electronics with vendor figures and sources. Anything not recognized gets a mass from its material, or a labelled guess.
- **Drive it.** The match uses a collision shape simplified from the CAD, its mass, centre of mass and inertia. The CAD is drawn on the field. Every number taken from the CAD shows where it came from and can be left out.
- **Sketch a mechanism in 2D** (rollers, belts, plates, sprung arms), or take one from the CAD, then run it with a piece and wheels that really deform and motors that really stall. Results are counts over many trials with intervals, and can be sent to a robot as its reliability and timing settings.
- **Deforming pieces in matches** is a switch, off by default. Only pieces being squeezed deform.
- Everything runs locally. The one exception is a request the user starts to their own Onshape account, with their own key, kept in the system keychain. Uploading a Pack and Go zip needs a separate yes.
- Piece and wheel stiffness are estimates until a team measures them. The interface says so beside every result. Use the bench to compare designs, not to predict an exact time.

## 4. Physics and gameplay

Balanced physical approximation, not engineering-grade digital twin. Use real 3D rigid bodies and contacts. Floor, perimeter, ramps/bumps, overhead clearance structures and scoring geometry have simplified colliders. Field visual meshes are not dynamic physics bodies and need not match every screw. Support boxes, spheres, capsules, convex hulls and small static triangle meshes when justified; prefer compound primitives for performance. Do not make an entire high-detail field mesh a single default collision shape. Game pieces are real bodies with mass, friction, restitution, gravity and continuous collision detection where needed for fast travel. Sleep inactive pieces; reuse/instance visual meshes. No invisible blanket barriers that block legitimate traversal.

### 4.1 Drive dynamics

Apply forces/impulses or equivalent physically constrained velocity control to chassis rigid bodies, with mass-aware acceleration, angular constraints and traction caps. Ground support/contact must permit ramps and bumps, pitch/roll and tipping; no locking robot Z, pitch or roll in the name of stability. A simple multi-point suspension/contact approximation is acceptable if benchmarked. Differential drive cannot strafe. Swerve commands respect acceleration, top speed and yaw limits. No teleportation or per-frame transform overrides in gameplay. Explicit reset/spawn operations are exempt and logged. Model configurable COM and bumper/footprint colliders; document simplified traction, stability and mechanisms. Verify robot can cross REBUILT bump if profile has adequate clearance, and cannot pass under overhead obstacles if it is too tall. Do not advertise precise real-world tipping or scoring probabilities without calibration.

### 4.2 Piece lifecycle and mechanisms

One identity per game piece; explicit states free, held, in transit, scored/placed or queued for respawn. Atomic transitions, no duplication or simultaneous ownership. Intake requires correct piece, reach/region, capacity and time; resolve contested pickup deterministically. Held objects may be represented in inventory rather than active colliders, retaining IDs and count. Shooting removes one held piece, spawns/releases at actual outlet pose with robot velocity contribution and configured launch velocity; trajectory and collisions determine entry. Placement requires reachable target, correct type, orientation/tolerance and free slot as specified; consumes time and attaches object to target. Climb can use a simplified timed physical attachment/constraint rather than articulated mechanism, but reach, clearance, level and phase requirements must be checked; no unconditional score action. Scoring volumes use directional crossing or explicit placement events, not mere proximity. Prevent repeated credit through overlap or bounced objects; distinguish recycling from scored count, process new valid entry only after lifecycle reset. Human-player replenishment may be an explicitly modeled timed source/return queue with documented approximation. Maintain conservation ledger and event provenance.

### 4.3 Rules engine

Versioned declarative data using a bounded typed event/condition/effect vocabulary, not arbitrary scripts, eval or season-specific `if year == ...` in core. Support match phases and subphases, phase transitions, alliance-specific state, numeric counters/flags, scoring zones and slots, timed spawn/return, possession and climb constraints, scoring values, objective penalties, ranking thresholds and manually officiated adjustments. Conditions: boolean combinations, comparisons against state, phase/alliance, possession, occupancy and spatial events. Effects: award score/counter, set state, activate/deactivate targets, enqueue piece or timed event, register penalty. Explicit evaluation order and event IDs; stable ties; prevent loops through bounded dispatch; rules produce auditable ledger entries. Unknown mechanic/action/predicate is an error unless explicitly marked unsupported and excluded from execution in draft mode. A small typed Rust extension trait is sufficient for novel mechanics; compile-time registered trusted implementations only, no runtime executable plugins. Require no core edits for supported mechanics.

Rule coverage includes automatically enforced, approximated, manually officiated, unsupported; cite manual section/rule ID and revision for each, with reason and impact. Construction/inspection/tournament administration are out of scope. Do not label approximations fully automatic official fidelity. Required core mechanics must validate before a season is called playable; optional unsupported mechanics clearly visible in draft mode. Unsupported rules never silently disappear from result context. Penalty and score correction controls must not double award or retroactively change earlier decision state without explicit logged correction semantics.

### 4.4 Behavior bots

Deterministic finite-state controllers: choose objective, move, acquire, deliver/shoot, climb or reposition/defend. Configurable roles scorer/defender/hybrid, conservative speed/skill/reaction delay and seeded noise. Use a simple navigation grid/waypoint graph derived from collision/clearance and semantic goals; A* or similar on low-rate replans with local collision avoidance and stuck timeout/recovery. No reinforcement learning, LLM calls or coordinated strategy optimizer. Bots obey same actuator, capacity, movement and scoring constraints as human/auto. Choose goals based on target activation and phase, inventory, available pieces and climb opportunity; no oracle knowledge of future RNG. Prioritize simple reliable cycles. Test that inactive hub transitions affect objective selection and that bots resume progress after obstruction. Avoid indefinitely stalled bots.

## 5. Field import and season ingestion

See `SEASON_KIT_SPEC.md` for concrete contract. Direct STEP import is a hard requirement; internal conversion must be unattended and shared between CLI and desktop. Spike official full-field REBUILT STEP immediately, not a tiny cube only. First candidate: occt-import-js (Open CASCADE WASM) invoked from a local Node converter that runs outside UI; use the same worker/command for both paths. Alternative: an existing native Open CASCADE converter such as Mayo if benchmark/package constraints demand it. Choose one proven path; do not implement both unless fallback is actually needed. Bundle conversion runtime/assets or provide a one-time documented installation during development; packaged V1 must not demand manual conversion or per-import dependencies. No downloading code at import time. Check licensing and redistribution; include notices. Isolate converter, bound memory/runtime, capture stderr, support cancel/timeout, cache atomically, reject corrupt outputs. Verify macOS arm64 compatibility and record Windows portability blockers.

Output render-ready GLB or equivalent binary mesh bundle, part names/IDs, bounds and transforms plus compact geometry metadata. Use this metadata to assist an external agent in generating semantically appropriate collision shapes, scoring volumes and spawn points. CAD is not semantic game logic. Do not infer all mechanics or blindly generate colliders from visual parts. Require explicit source-to-world transform, unit scale and alignment checks against field dimensions and landmarks/tag locations. If CAD is missing a semantic element, author it using documented manual/field references; flag uncertainty. Import tags with ID, full pose quaternion, field dimensions and variant provenance; validate duplicates, finite values, normalization and field bounds with reasonable mounting tolerance. Tag markers render in 2D/3D with heading; no camera simulation. Test actual tag-to-field alignment, not just JSON parse.

## 6. Reference games and verification strategy

2026 REBUILT is first. Implement generic mechanics on small test fixtures, then configure the real field and rules from a pinned official manual revision and layout variant. Required reference behaviors: initial piece distribution/preloads/returns, multi-piece possession, fuel launch and directional hub entry, active/inactive scoring, phase-dependent hub status determined by AUTO fuel outcome and seeded tie case, climbing by valid phase and level, objective penalties and ranking thresholds for a chosen documented event profile, obstacles including traversable bumps and overhead trenches, six distinct robot slots. Pin exact phase durations, scoring values, tie logic, event-specific thresholds, field setup counts and end-of-period scoring semantics to official references, not this PRD's paraphrase. Explicitly test boundary ticks and actual complete match length. Preserve separate score and fuel counters so AUTO climbing does not alter hub selection. Document any approximation (including field return/human-player behavior). Verify full field fuel load, not a quiet reduced-count fixture presented as equivalent. No requirement to perfectly automate subjective calls.

Before kickoff, independently generate a REEFSCAPE package using the kit, with no core edits for supported mechanics. Exercise new piece types, placement slots/heights, occupancy, climb and rule conditions. Any unsupported mechanic is an explicit gap, not silently patched into core. If a new primitive is needed, generalize and test it; rerun REBUILT regression before claiming readiness. CRESCENDO optional only after both pass. Run a timed mock kickoff with assets and external agent; record active setup time, processing time, first playable draft time, validation warnings, manual corrections and source changes (if any).

## 7. Performance, target hardware and quality

Reference: M4 MacBook Air 10 CPU/10 GPU, fanless; RAM unconfirmed, provisional 16 GB baseline. Owner verifies actual hardware and physical gamepad. Aim to support ordinary laptops without discrete GPU. All targets below are unmeasured requirements, not claimed results. Record OS, RAM, build type, fixture hash, seed, rendering settings, piece count and measurement method.

| Metric | Target | Minimum V1 |
|---|---:|---:|
| 3D sustained | 60 FPS | 60 FPS (owner-approved amendment 2026-12-15: was 30; 2D and 3D each pass if mean FPS >= min(60, 0.99 x measured display refresh)) |
| 2D sustained | 60 FPS | 60 FPS |
| Physics | 100 fixed Hz | 60 fixed Hz |
| Robots | 6 | 6 |
| Pieces | Full official REBUILT load | Same |
| Cold STEP processing | <5 min | <10 min |
| Cached field loading | <3 s | <10 s |
| Gameplay process memory | <2 GB | <4 GB |
| Continuous gameplay | 30 min without significant degradation | No crash/instability |

Measure gameplay process tree RSS with a documented method and separately report peak conversion memory; no swapping the fixture to hit the numbers. Report render FPS distribution and physics tick duration/overload, not just a single instantaneous FPS. Run repeat full matches for 30 minutes, including a sustained crowded scene. If 100 Hz cannot hold, use tested fixed 60 Hz preset, document difference and rerun timing tests. Basic graphics settings (shadows/detail), instanced pieces, culling and sleep are sufficient; no new custom engine. UI stays responsive during import, progress/cancel visible. Offline gameplay and local import work once dependencies/assets are installed. No outbound service calls required.

## 8. Security, reliability and portability

Treat all assets, AI-generated JSON and archives as untrusted. Reject traversal, absolute paths in bundles, unsafe symlinks, duplicate IDs, malformed numeric values, oversized files or excessive object/event counts with clear bounds and configurable reasonable caps. No shell interpolation of uploaded filenames; no arbitrary execution from season content. Tauri permissions limited to necessary commands and local paths; no remote web content with native bridge. Save and import transactional; keep originals and clean temporary artifacts. Log reproducible failures without secrets. Avoid absolute machine-specific paths. Test spaces and Unicode in paths. Dependency licenses and official asset redistribution must be checked. Do not introduce a cloud account or telemetry. Keep OS-specific adapter small; document deferred Windows work.

## 9. Delivery boundaries

V1 includes all required functionality and acceptance evidence, with simple UI. Before kickoff: Windows builds/tests, second-season import, mock kickoff, calibration, robustness and documented known limitations. Future: external robot code controller adapter, Meta Lab data interoperability, advanced mechanics and analytics; no implementation now. Future APIs should be data-oriented and versioned: season/robot/auto packages, match setup, score ledger, event/summary export and independent core. Avoid speculative abstractions.

The source references below are technical starting points; the implementer must obtain exact official assets and verify revision/variant. No assets or code implementation are included in this planning handoff.

## 10. Reference links

- FIRST official 2026 manual (HTML): https://firstfrc.blob.core.windows.net/frc2026/Manual/HTML/2026GameManual.htm
- FIRST field assets: https://www.firstinspires.org/resources/library/frc/playing-field
- FIRST archived seasons: https://www.firstinspires.org/resources/library/frc/archived-games
- FIRST season materials / updates: https://www.firstinspires.org/resources/library/frc/season-materials
- WPILib coordinate conventions: https://docs.wpilib.org/en/stable/docs/software/advanced-controls/geometry/coordinate-systems.html
- WPILib AprilTag layout: https://github.wpilib.org/allwpilib/docs/release/java/edu/wpi/first/apriltag/AprilTagFieldLayout.html
- occt-import-js: https://github.com/kovacsv/occt-import-js
- Mayo alternative: https://github.com/fougue/mayo
- Tauri sidecars: https://v2.tauri.app/develop/sidecar/
- Rapier determinism: https://rapier.rs/docs/user_guides/templates/determinism/
