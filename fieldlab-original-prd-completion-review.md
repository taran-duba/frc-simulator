# Fieldlab FRC — Original PRD completion and release audit

**Date:** 2026-12-14  
**Scope:** Original uploaded PRD revision 1.0 (2026-12-13), current `main` of `taran-duba/frc-simulator` at `a13a7c8546e1f77a5ddb3fcf47c176e55321f81e` (23:30:05 UTC).  
**Target:** Functional macOS V1 by December 20; separate pre-2027-kickoff qualification.  
**Verdict:** Functional pre-release; **12/15 (80%) documented V1 acceptance gates pass; not release-approved.**

## 1. Executive decision

The product has advanced beyond a prototype: real full-field STEP conversion, two historical game studies, a single deterministic Rust/Rapier simulation, physical robot motion, configurable archetypes, visual routes, six-robot matches, rule/event attribution, native persistence, and a guided comparison workflow all exist. A small number of mandatory gates now dominate release readiness. Freeze optional scope and focus on owner interaction, foreground performance, and evidence tied to the current executable. The separate kickoff rehearsal remains unproven.

**Evidence boundary:** This is a read-only static audit of the uploaded PRD, the pinned GitHub tree, selected source files, repository acceptance records and logs. It is not a fresh local build, full line-by-line review, physical gamepad session, official manual audit, or M4 benchmark. The repository is private and was accessed via the GitHub connector. Local `work/` assets and the owner's installed application are not available here. No push workflow runs were returned for the reviewed HEAD. Earlier logs are historical evidence, not proof that the latest executable is identical. No repo files were changed. Scores and maturity estimates below are not real-world robot forecasts or test-coverage percentages.

The acceptance document is authoritative for the formal count, as requested by the original PRD. Where newer STATUS entries supersede old handoffs, use the most recent entry and preserve historical provenance. A gate with no evidence cannot be silently promoted.

### Recent commit context

- `a13a7c8`: pnpm lockfile and CLAUDE.md.
- `67db9c8`: always-on pick-and-place driver assist, HTTP(S) source links.
- `84cf55f`: redesign finishing pass, controls/results layout, keyboard navigation and responsive styling.
- `27808ff`: Drive / Build robot / Compare redesign, mechanism library, named archetypes, units, famous-robot presets, default shooter assist.
- `91c4791`: preceding checkpoint.
- `7e96a45` and `a55ce25`: draft13, registration, evidence, guided experimentation.

Several native logs predate the latest redesign and assist behavior. STATUS reports the latest suite as 42 engine + 9 REEFSCAPE + 19 reference + 5 desktop + 1 unit = 76 Rust tests, 24 frontend tests, format, strict Clippy, build and CLI checks passed. No native walkthrough or hands-on gamepad rerun after auto-align is reported. G14's older acceptance row lists 65 Rust/14 frontend; reconcile it with newer status rather than treating these as conflicting executions. HANDOFF/older STATUS lines describing changes as uncommitted are historical, not the current remote tree. Confirm actual local status before modifying anything.

## 2. All 15 mandatory release gates

| Gate | Recorded status | Supporting evidence | Remaining sign-off or concern |
|---|---|---|---|
| G01 Apple Silicon desktop build and launch | PASS | arm64 bundle, physical Mac native test window | Rebuild current commit, cold start and production package smoke; unsigned local build only |
| G02 official REBUILT STEP import | PASS | desktop-import13.log; cold/warm full official fixture, restart | Actual chooser/cancel flows still part of G15; latest bundle parity |
| G03 tags and field alignment | PASS | 32 REBUILT landmarks, renderer/native overlay checks, rejection of 100 mm edit | Independent drawing and semantic collider review still needed; registration is not rules validation |
| G04 supported season import without code change | PASS (limited) | kickoff13.log synthetic supported mechanics, unchanged source | No actual external agent transcript for independently generated historical game; confirm literal external-agent portion separately from scripted exercise; K01 open |
| G05 persistence of season/robot/auto | PASS | isolated subprocess restart, quick-save and named copies, portable import tests | Native picker, overwrites, corrupt saves, dirty edit flows on latest UI |
| G06 configurable robots and physical drive | BLOCKED | keyboard/simulated input tests, two drive types in engine | Real gamepad, both profiles, mapping, focus/disconnect/reconnect, assists |
| G07 synchronized 2D/3D | PASS | shared Rust snapshot, transforms, overlay pixel toggles, switching and camera tests | Latest visual regression and sustained FPS separate |
| G08 full six-robot REBUILT match | PASS | draft13 six active slots, 504 pieces, 16,600 ticks; all slots participate | Preserve exact fixture and ledger across latest rebuild; not official certification |
| G09 scoring/phase timing/activation | PASS | pinned regional/district cases, hub activation, grace, boundary, ranking and climb tests | Manual audit of objective vs subjective calls and chosen event profile; approximation caveats |
| G10 physics-driven autos | PASS | route authored in native harness, tick 105 completion, zero misses, event replay | Verify new editor after redesign; placement level selection, timing and interruption UX |
| G11 adaptive bots | PASS | seeds 42/43, all-slot participation, active-state goals, stuck recovery | Diversity, crowding and calibration; no optimizer or professional strategy prediction |
| G12 unsupported rules disclosed | PASS | coverage view, shared validation report, mandatory unsupported rule rejection | Human source completeness review; coverage is only as good as authored inventory |
| G13 target hardware performance | FAIL | historical foreground/background render sample failures | Full valid 30-minute visible test, full CAD, no missing samples; optimize only measured bottlenecks |
| G14 automated regressions | PASS | historical logs + latest STATUS-reported 76 Rust and 24 frontend | Run final full suite on exact SHA and package; no mandatory missing fixtures |
| G15 complete functional user workflows | BLOCKED | automated native WebView walkthrough (paths injected) | Real file dialogs, cancellations, controls, current redesign, novice use, error recovery |

Totals: 12 PASS, 2 BLOCKED, 1 FAIL. 80% formal acceptance, not 80% of engineering effort. One hard failure is enough to block release. G04's synthetic pass follows the recorded ledger; its stronger literal interpretation is not independently verified in this audit.

## 3. PRD traceability and implementation maturity

Estimates are subjective engineering maturity indicators; do not average or interpret as formal acceptance. Original PRD non-goals and post-V1 requirements remain unchanged.

| PRD section | Estimated maturity | Assessment |
|---|---:|---|
| 1 Product definition | 85% | Feasibility studies work; actual kickoff workflow not proven, meaningful human review pending |
| 2 / 2.1 Architecture and runtime | 95% | Shared Rust state, fixed ticks, epochs, seeds, locks, local files; mutex/polling simplification and overload behavior need profiling/documentation |
| 3.1 Overview and storage | 90% | Active season, named projects, duplicate, portable folder, immutable hashes; confirmation and native dialogs pending |
| 3.2 Season workflow | 85–92% | Real converter, tag registration, structured edit and JSON, coverage; full staged wizard/progress, transactional cancel sign-off incomplete |
| 3.3 Robot builder | 88% | Swerve/differential, parameter profiles, six systems, part presets, estimates and SI/imperial UI; audit actual behavior mapping and real controls |
| 3.4 Autonomous editor | 85% | Visual authored route, normal physics commands, reports and replay; placement selection and latest editor walkthrough |
| 3.5 Simulation modes | 85% | Sandbox/practice/match, driver/bots, cameras, timer, manual scores; physical input and assisted controls pending |
| 3.6 Results / comparison | 80% | Actual ledger, per-robot credits, matched pairs and export; attribution semantics, user understanding, native export and historical negative credit interpretation |
| 4.1 Physics | 85–90% | Real constrained rigid bodies, ramp/clearance/tipping tests, documented estimates; independent calibration |
| 4.2 Piece lifecycle | 90% | Identity conservation, held/release, timed pickup and transfer, placement/removal, climb; study approximations need review |
| 4.3 Rules | 90% (supported cases) | Typed generic rules, source coverage, event attribution; no complete official officiating or proof of unknown mechanics |
| 4.4 Bots | 85% | Stateful navigation, phase response, multi-seed participation; no generalizable competitive forecasts |
| 5 CAD import / registration | 92% | Real fields, conversion caching, hash checks, alignment; review semantics, native import and resource bounds |
| 6 Reference games | REBUILT 90%, REEFSCAPE 80% | Two playable studies; independent source-only second-season rehearsal still absent |
| 7 Performance | 50% verification | CAD speed excellent, headless promising; sustained desktop rendering explicitly fails |
| 8 Security / reliability | 75–85% | Local permissions, validation, file caps, hashes, no arbitrary season execution; adversarial recovery and runtime memory bounds still need evidence |
| 9 Delivery | V1 gate count 80% | Release still open; Windows/independent rehearsal/calibration after V1 |

### 3.1 Core runtime

Rust owns physics, scores, rules, bots, controllers and ledger; React/Canvas/Three.js render snapshots. CLI and desktop call the same implementation. This satisfies the most important architectural boundary. Rust workspace is small, lockfiles exist, Tauri 2 and Rapier 0.23 enhanced determinism are declared. The PRD's sample folder names, suggested Tailwind/shadcn styling and initial converter technology were illustrative; these deviations alone are not blockers.

Concrete source: [desktop/src/main.rs:54–153](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/desktop/src/main.rs#L54-L153). Worker uses `Arc<Mutex<Session>>`; sleep 2 ms; fixed 10 ms steps; debt capped at 80 ms, overload count incremented; `frame` also acquires same lock and serializes snapshot. Frontend awaits a frame then sets 38 ms timeout ([web/main.tsx:235–294](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/main.tsx#L235-L294)). This is a deliberate simpler architecture than bounded channels and exclusively owned worker. It retains one authority, but may couple physics, serialization and frontend polling. Do not assume it causes the FPS issue. Measure lock wait, hold, JSON bytes/serialization time, poll rate and render cost. Debt cap discards excess wall-clock catch-up time, not simulation tick IDs; document real-time slowdown and expose overload clearly. Input freshness expires after 200 ms, a good safety measure; test physical controls and repeated focus transitions. Only refactor to immutable snapshots or a bounded latest-state channel if measurement warrants it.

### 3.2 CAD and registration

Native Open CASCADE via Python/PyInstaller replaces initially suggested WASM, a valid design decision. Converter is invoked by Rust CLI and desktop, and packaged executable works with no per-import external conversion. Binary mesh cache, explicit transforms, per-part metadata, hashes, source layout variant and landmark registration are real. Reference evidence:

| Metric | REBUILT draft13 | REEFSCAPE study1 |
|---|---:|---:|
| Cold desktop import (wall time) | 23.579 s | 20.102 s |
| Restart | 1.269 s | 0.901 s |
| Warm import (wall time) | 3.031 s | 1.285 s |
| Landmark count | 32 | 22 |
| Max reported center error | 0.2654 mm | 2.7795 mm |

REEFSCAPE conversion: 1,749 parts, 1,619,918 triangles, 24 recovered faces. Wrong AndyMark layout rejected; welded accepted. Warm REBUILT missed 3 s aspirational target by 31 ms, below 10 s V1 max. Cold timings comfortably below 5-minute target / 10-minute max. Compare wall-clock times consistently, not just internal import duration. Native tag overlay and registration tests do not independently prove semantic geometry, hole clearances, branch positions, scoring volumes or manual rules.

Concrete implementation: [src/package.rs:75–229](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/src/package.rs#L75-L229). Converter settings hash, 512 MiB STEP cap, 192 MB binary cap, finite mesh checks, 600 s timeout and atomic output. Legacy converter hash intentionally accepted. Treat immutable old packages as compatibility, but distinguish fresh conversion cache identity. Existing source is hashed in memory; memory cap/peak under pathological STEP inputs has not been demonstrated here. Conversion stderr is not a full in-app staged log. Verify cancellation around each picker, preparation, cache and final install. Folder install currently has a direct `install` return path; cancel is checked before and after STEP preparation, not throughout final import publication ([desktop/src/main.rs:527–615](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/desktop/src/main.rs#L527-L615)). Define commit point; after commit report installed (not falsely cancelled). Retaining a valid cache on cancellation is acceptable if explicitly documented. Do not silently drop an old revision.

### 3.3 REBUILT reference quality

Draft13 bundled headless runs: seed 42 204–184, seed 43 180–196, repeated seed 42 204–184 with identical ledger. All six robots participated at full 504-piece load; 16,600 ticks (166 simulated seconds at 100 Hz). Seed 42 ledger `7c2517001252d0dc2fa5a8279f1d47d0ae6122c8176ba97c9cc782f882d2b69b`. Later REEFSCAPE development regression reproduces draft13. Native walkthrough 182–195 with 1,546 events; CLI replay matched, route completed tick 105 with no missed actions. Different walkthrough configuration is not a contradiction to baseline scores. These are modeled outcomes only. Validate auto fuel vs total points, phase transitions, active/inactive hub and grace, scoring/return conservation, climb eligibility, objective penalties, thresholds and event profile against pinned manual/updates. Do not claim comprehensive officiating.

### 3.4 REEFSCAPE reference quality

`tools/reefscape.py` hand-authored study1 creates 126 CORAL + 18 ALGAE (144 total), six slots, typed hollow tubes, oriented sockets, obstruction, levels, opposing human-source transfer preserving identity, processor/net, cages, qualification and cooperation conditions. Three bundled CLI runs: 15,600 ticks (156 simulated seconds), seeds 42/43/42 scores 287–320, 291–286, 287–320. Seed 42 ledger `04a806dd79a6beffb0baa6e707ac4b149f17f4cbdf01973a25556ec95547afaa`; 548 events. Native sandbox exercised 2D/3D, cameras, STEP toggle, level selection, Controls and removal of seated piece; REBUILT replay unchanged. Current code includes removal tests for branch refill, pooled trough, blocked release, plus latest auto-align test. Newer STATUS reports physical controller and native verification of auto-align pending.

Gaps explicitly recorded by study: fixed two-position trough per face, no automatic knock-off/dynamic stacking/net bounce, simplified timed seating and processor transfer, estimated friction/launch/material/timing, simplified cages, no Section 7 comprehensive fouls/cards/protected zones; ability to shoot CORAL without net credit. Human review branch positions, bore fit, pickup envelope, collision clearances, leave/park and cage checks. These limitations should be visible where decisions are made, not only in docs. Do not promise exact official field scoring fidelity or realistic prediction. No new season hardcoded into core; generator is separate. Crucially: engine changed while this study was built and its definition was hand-authored. This proves second-game capability, not clean external-agent generation.

### 3.5 Robot builder and assist

Latest redesign makes system-level settings approachable: drivetrain, intake, storage, shooter, arm and endgame, SI/imperial switch, labeled controls, estimated part profiles, 17 famous-robot presets with source references, saved archetypes. Inspect [web/Builder.tsx](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/Builder.tsx), [web/robots.ts](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/robots.ts), [web/Pickers.tsx](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/Pickers.tsx), [web/units.ts](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/units.ts). These are optional product improvements, not prerequisites for V1. Presets are inspirations, not verified team performance; architecture sourced, rates are library estimates. Audit every UI knob for actual Rust effect, no hidden clamping/rounding, unit round trip, disable behavior, and save/reload. Estimates for theoretical travel/shooter reach must say idealized, not guaranteed actual scoring. No new catalog expansion until after sign-off.

Concrete documentation mismatch: README says auto aim on shoot is off by default, while [src/sim.rs:804–858](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/src/sim.rs#L804-L858) enables unless `Some(false)`, consistent with redesign commit. Verify builder defaults and old deserialized profiles; reconcile README/HUD/help and explicitly expose assist state. Pick-and-place assist is standard/always on per latest STATUS; it supplies translation and turn commands while holding place and may override manual travel, while normal physical placement checks remain. [station.rs:141–217](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/src/sim/station.rs#L141-L217). This is convenience, but alters manual performance interpretation. Add explicit manual-only option or clearly documented persisted setting; test manual override/release, differential and swerve, blocked slot, wrong piece, outside reach, neutral focus/disconnect. Bot runs do not exercise human assist and should not be presented as proof. Replays/auto should retain prior behavior. Keep these physical simulations distinct from real robot control.

### 3.6 Autonomous editor and bots

Editor authors physical waypoint route, heading, actions/waits, reports miss/timeout/stall; native run and CLI event replay demonstrate shared controller. No PathPlanner import/export required; explicitly original non-goal. Avoid implementing it as a gate unless owner changes PRD. Test a curved or obstructed route, phase cancellation, duplicate/delete/reorder/export/import, route edits on new UI, mechanism eligibility and specific placement-level choices where needed. Bots use finite-state goals, navigation and same actuators; full participation under two seeds plus synthetic recovery is good engineering smoke. More seeds/scenarios can improve calibration but do not make bots expert competitive strategists. Do not turn into coordinated strategy optimizer in V1.

### 3.7 Results, experiments and actual product value

`desktop/src/experiment.rs` snapshots applied project, forces fresh timed bots, clones and changes one allowed field (capacity/speed/accel/fire_ticks/pickup_ticks), validates both worlds, runs full simulation, checks conservation each tick, saves actual event/ledger/config/build hashes. One saved pair, 32 MiB bound, no live driver/manual corrections inherited. `web/Experiment.tsx` explains single-run results, direct positive score and points/min, attempts, inventory, route results and alliance total. Good scientific design for a simple paired experiment. Same seed controls initial random setup but changed robot behavior affects the whole match. A paired comparison is not independent of interacting opponents.

Concrete historical example B1 speed 4 -> 3 m/s, draft13 seed 42, direct score 61 -> 62, throughput 22.05 -> 22.41/min, blue/red 204/184 -> 205/179. One extra point is not evidence that slower robots are generally better. Compare multiple seeds, identify phase/cycle differences and review congestion. Throughput measures whole-clock positive direct credit, not all potential points or net credit. With REEFSCAPE dislodgement/restoration, ensure user can tell gross scoring from net retained credit; signed corrections and attribution cannot be silently collapsed. See [web/metrics.ts](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/metrics.ts). If gross is intentional, label it and show debits separately. A shot attempt is not a make; avoid claiming accuracy by dividing unrelated releases/credits. UI should show one decision/question at a time, baseline/variant, difference, source assumptions, relevant events and next experiment. Manual exports require G15. Multiple saved pairs/batch optimizer are not V1 requirements.

### 3.8 UI/UX and onboarding

New task-based navigation replaces the older dense workspaces. Original PRD asked for six sidebar workspaces; semantic capabilities remain, so changing navigation is justified by user confusion rather than a reason to recreate an old sidebar. Home/start page, isolated 11-step lesson (move, turn, collect, release, credit, reset, comparison, route, match, results), separated inspector and driver, score bar, source-linked catalog, controls, cameras, layered CAD and results tables. Real source implementation, not merely mockups. Historical screenshots are captured/replayed Chromium renders; not evidence of live latest WebKit UX. Latest redesign commits are newer than much of the walkthrough evidence. Do not declare visual polish verified without running normal app.

Prioritize task completion rather than adding controls: first launch show a clear next action; one-button sandbox, visible driver vs inspected robot, active goal and held pieces; visible draft limitations; route/compare steps; undo/discard/apply and reset implications. Test first-time team member with no README. K03 time goals: first scoring <=5 min and first understood comparison <=10 min, excluding import and full match runtime; observe confusion without coaching. Use smaller screen, keyboard traversal, modal focus, source link behavior, gamepad mapping, all tabs. Ensure no stale labels/instructions from old layout. `web/main.tsx` ~1,694 lines: extract workflow components after V1 only if needed for maintainability, not a rewrite. Dirty tracking appears oriented around builder/route; audit edits across season/auto/bindings/reset/navigation/window close and preserve changes on invalid apply.

### 3.9 Security, storage and portability

Positive: fixed filenames, checked hashes, validated schemas, file-size limits, symlink/regular-file checks, atomic publication, immutable revisions, scoped HTTP(S) source open, no cloud account or runtime LLM, no arbitrary executable rule imports. Portable folders preserve processed assets and manifest; don't include source STEP/manual. Audit actual path containment and nested symlinks, malformed/huge mesh, duplicate IDs and revisions, invalid numbers, rule dispatch bounds, interrupted save, converter resource usage, temp cleanup, disk full, native chooser Unicode/space paths, offline installation/use. Resource caps do not automatically guarantee memory use. Tauri config includes CSP; independently check allowed commands, external link boundaries and no remote web content with bridge. No claim of exhaustive security testing. Asset notices/redistribution verification remains explicit. `open_url` uses macOS `open`, dev conversion paths are compiled from workspace and production resources use macOS layout; Windows deferred intentionally. Latest pnpm lock coexists with package-lock; choose/document canonical package manager and avoid accidental diverging resolution. Current README npm path is established; no unrequested migration.

## 4. Performance: the critical technical blocker

Original thresholds: 3D target 60/min 30 FPS; 2D target/min 60 FPS; 100 Hz fixed target (tested fixed 60 Hz fallback), six robots, full official REBUILT load, cold STEP <5 min target/<10 min V1, warm <3 s target/<10 s V1, gameplay RSS <2 GB target/<4 GB V1, 30 min continuous stability. Measure frame distributions, tick duration/overload, actual mesh visibility, process RSS, separate conversion peak and time.

| Metric | Recorded evidence | Interpretation |
|---|---|---|
| Cold STEP | REBUILT 23.579 s; REEFSCAPE 20.102 s | Passes import timing target for these pinned inputs |
| Cached field | 3.031 s REBUILT, 1.285 s REEFSCAPE | V1 min satisfied; REBUILT target missed narrowly |
| Headless full match | draft13 bundled ~4.4–4.8 s for 166 sim s, zero overruns in logged runs | Promising core throughput, not GUI performance |
| Historical desktop run | 1,978.93 s, 8 matches, peak 973,088 KiB, 302 steps >10 ms | Rendering missing later, first match 2.86 mean FPS; invalid/fail |
| New foreground attempt | aborted at 10.5 s | No sustained evidence, focus lost |
| 2D/3D sustained | no valid result | FAIL remains |

Sources: [ACCEPTANCE](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/ACCEPTANCE.md), [foreground13.log](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/evidence/foreground13.log), [desktop-benchmark.log](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/evidence/desktop-benchmark.log), [tests/performance.py](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/tests/performance.py).

**P0 procedure:** Rebuild normal production app from pinned clean revision; use full draft13 and foreground app, not walkthrough build; no concurrent build, sleep, or focus switch. Run:

```sh
npm run bundle
caffeinate -di python3 tests/desktop_run.py --benchmark-package work/draft13 > work/benchmark-final.log 2>&1
python3 tests/performance.py work/benchmark-final.log
```

Check app is frontmost before first ten-second test. The runner alternates views and includes actual elapsed time, all 504 pieces and six robots, no sample loss, 3D STEP draws, consistent ledger/config and seed, peak RSS and >=30 min. Keep full asset hash and record device/OS/RAM/refresh and graphics preset. On a nominal 60 Hz display strict measured 60 FPS can be difficult due to refresh/timing overhead; record actual display rate and consult owner before any acceptance threshold change. Never weaken the checker for a green result. Fixed 60 Hz fallback requires consistent timing/schema changes and full rules regression, not merely reducing tick frequency while keeping 100 Hz assumptions.

If invalid due to lost focus, rerun with environment corrected. If valid but slow, instrument simulation lock and serialization, IPC bytes and poll rate, JS commit frequency, GPU draw/triangle count, WebGL resolution and actual draw intervals; do short isolated profiling runs. `web/Field.tsx:378` caps DPR at 2; CAD is one large double-sided flat-shaded mesh, piece transforms instanced, and hidden loops need profiling. Lower quality preset (resolution/details, not removing required mesh/pieces) and reduced unnecessary React re-renders are reasonable first changes if measured. Separate immutable snapshot publication from simulation lock if needed. Verify dynamic mesh capacity against model bounds. Never replace full field with synthetic range for acceptance. Preserve exact scores and conservation.

## 5. Kickoff readiness (separate from V1)

| Check | Current recorded state | Exit criteria |
|---|---|---|
| K01 independent REEFSCAPE | BLOCKED | Clean external-agent run with only pinned official source set, published kit, no generator or core edits; transcript, timings, validation, physical case outcomes, matched seeds, native installed draft |
| K02 field registration review | PARTIAL | Independently selected landmarks and drawing audit, geometry, source/manual revision, correct variant, full semantic zones |
| K03 first-time lesson | PARTIAL | Real novice timing, score and understand comparison, skip/reset/resume/restore |
| K04 controlled experiment | PARTIAL | Owner interpretation and native export, more than one seed for decision confidence, gross vs net credits |
| K05 interaction | PARTIAL | Physical controller and production native dialogs, small window and assist UI |
| K06 kickoff runbook | DOCUMENTED, NOT REHEARSED | Actual intended agent, permissions and source staging; minimal active setup, no routine prompts, recoverable failed attempts |

PRD goal: <5 min active setup and 30–60 min unattended first playable review draft, measured from locally available assets. No guaranteed unknown mechanics; stop on unsupported required mechanics. `tests/kickoff.py` synthetic scripted check ~7.55 s is not a substitute for this. REEFSCAPE `tools/reefscape.py` is a hand-authored study, and engine was changed to implement its primitives. Existing study proves feasibility, not independent generalization. Use fresh workspace, official manual/update PDF, full matching STEP and layout, only bundle CLI/schema/MECHANICS/AGENT_PROMPT. Do not let the agent read generator or preauthored season. Record exact repo SHA and tracked/untracked state before/after, package/build/source hashes, time active vs elapsed, agent transcript, approvals, retries, independently derived scoring cases, conservation, repeated seed ledger, installed draft and human sign-off. Hold unsupported mechanics as blocked. Rerun REBUILT after generalizing any new primitive. Rehearse with intended coding agent while owner can monitor access prompts initially; do not promise unattended completion.

Windows, calibrations, repeat offline/backup tests and source-specific rule review are pre-kickoff follow-up. macOS V1 does not require Windows, actual robot CAD, WPILib/PhotonVision, PathPlanner export/import, replay, cloud, online multiplayer, Meta Lab integration, batch optimizer or official officiating. Do not expand scope to implement these now. Keep versioned data boundaries for future interoperability only.

## 6. Owner-only release sign-off checklist

Use normal production application, not test harness; record date, build SHA, executable hash, fixture, actual observations, screenshots/logs, PASS/FAIL/BLOCKED. Re-test after changes. Never use real robot hardware; all controls here are simulated.

### G06 physical controller

- [ ] Plug in actual team controller; map axes/buttons, observe live pad input, deadzone and neutral initial state.
- [ ] Create, save and drive a swerve and differential profile; verify distinct actual motion and no differential strafe.
- [ ] Test keyboard + gamepad movement frames and rotation; intake, storage, scoring, placement, climb where supported; camera independent of driver.
- [ ] Verify assist state and manual behavior; auto-aim enabled/disabled, pick-and-place hold and release, blocked/unreachable targets, disabled components; no unrequested motion.
- [ ] Disconnect while driving, lose focus, reconnect holding stick, release to neutral and resume; physics deceleration expected, no persistent drive command.
- [ ] Remap/save/restart; focused input/modals don't accidentally drive; compare settings and movement behavior.

### G13 performance

- [ ] Production arm64 package current SHA, correct full draft13, M4 device/16 GiB confirmed or record actual, display refresh and quality settings.
- [ ] Run documented foreground 30-minute benchmark and checker; retain full output.
- [ ] Both view rates, full STEP visibility, no missing polling, late ticks/overloads, no crash, RSS <4 GB; report distribution and separate cold/cached import times.
- [ ] Fix measured failure and rerun without reducing fixture or weakening thresholds.

### G15 user workflow

- [ ] Clean/isolated normal app launch, default range/reference choice, create/open project; draft label visible.
- [ ] Native STEP/definition/tag picker select and cancel at each stage, actual conversion cancellation, retry, duplicate/corrupt/wrong-layout input; previous working package intact; spaces/Unicode path.
- [ ] Inspect tag overlay and colliders in both views, cameras and editing; apply/save/reopen actual changes, preserve invalid edits or show exact error, confirm resets.
- [ ] Build two robots, change every required system's representative controls; validate units, apply, duplicate/delete, invalid values, disabled components.
- [ ] Author route with waypoint reorder/delete/actions/heading; save/import/export, physics run and phase handoff; reopen and inspect report.
- [ ] Sandbox/practice/timed 3v3, human/bot selection, pause/step/reset, speed/timer, neutral input, manual score reason, final results and exports.
- [ ] Named projects/portable folders/season revisions/import/export/validation/report/results/comparison; actual native paths, overwrite protection, restart equality.
- [ ] Lesson and comparison, restoration of original project, skip and resume, clear limits, small window, keyboard traversal, modal focus and source URLs. Have a teammate follow first-time workflow uncoached.

## 7. Prioritized agent handoff

**P0 / before V1:**

1. Freeze at reviewed or newer explicitly selected commit, preserve owner data and local fixture directories. Read original PRD, ACCEPTANCE, STATUS, kit specification. Inspect Git status and logs. Update stale handoff/readme descriptions without rewriting evidence history. Choose package manager explicitly; use existing tested npm workflow unless owner wants migration.
2. Rebuild and rerun latest full regression, including both native walkthroughs; tie all evidence to exact commit and bundled executable/hash. Run synthetic unchanged-source kickoff smoke again. Reconcile test counts. No test weakened/skipped to obtain green.
3. Fix concrete auto-aim documentation discrepancy and clarify pick/place assist. Add manual-only or override path if appropriate; test human controls and preserve bot/auto determinism. Audit unit mappings and source-estimate distinction.
4. Run owner foreground benchmark, profile and fix only proven bottleneck; 30-minute full visible benchmark passes with logs. Agent cannot supply physical device evidence on owner's behalf.
5. Execute native chooser/persistence/cancel/error walkthrough and current UI regression with owner; handle late cancellation truthfully, preserve previous revisions and uncommitted edits. No fake placeholder, missing action, or false success.
6. Owner physical gamepad and two profiles; owner signs G06/G15 from observed evidence. Record actual outcome and update gates. Only label V1 complete after all 15 pass.

**P1 / before kickoff:**

- Independent external-agent REEFSCAPE exercise without access to preauthored solution, engine source edits or routine manual intervention. Record setup/elapsed/transcript and source hashes, compare independent cases, both season regressions, human review. K01 is not satisfied by study1.
- Calibrate representative speed/acceleration/turn, intake/transfer/shot/placement/climb timing against team observations; review model limits and rule coverage. Quantitative results always carry assumptions and seed.
- Complete first-time teammate trial, source-linked review and signed checklist; update kickoff recovery instructions. Validate offline use and portable backups.
- Windows build/packaging/controller/STEP parity after stable macOS V1. Document unsupported platforms and any gaps.

**P2 / defer:** expanding mechanism catalog, famous presets, multi-seed automation, richer results charts, architecture decomposition absent measured pain, PathPlanner integration, WPILib/sensors, Meta Lab, new historical games, full officiating, networking, actual CAD imports. Protect current schedule.

### Regression commands (requires local pinned fixtures and deps)

```sh
cargo fmt --all -- --check
cargo clippy --release --locked --workspace --all-features --all-targets -- -D warnings
cargo test --release --locked --workspace --features reference,reefscape
npm test && npm run build
node tests/registration.mjs
python3 tests/registration.py
sh tests/cli.sh
work/venv/bin/python tests/cube.py
python3 tests/reef_registration.py
target/release/frc-sim validate-season --package work/reef/study1
cargo build --release --locked -p desktop --features walkthrough
caffeinate -di python3 tests/walkthrough.py --reefscape
caffeinate -di python3 tests/walkthrough.py
npm run bundle
python3 tests/matches.py work/draft13 --cli 'target/release/bundle/macos/Fieldlab FRC.app/Contents/Resources/frc-sim'
python3 tests/matches.py work/reef/study1 --cli 'target/release/bundle/macos/Fieldlab FRC.app/Contents/Resources/frc-sim'
work/venv/bin/python tests/kickoff.py
```

Prepare missing reference fixtures per README and docs/REEFSCAPE.md, do not delete owner data or count missing fixtures as pass. Rebuild CLI/schema with current source as applicable; compare bundled schema to kit; run packaged desktop STEP cold/warm tests separately. Walkthrough uses isolated test mode, not G15 real native picker evidence or G13 benchmark. Commands above are a proposed rerun list, not tests executed by this audit. Keep clean-checkout smoke separate from in-progress edits. Preserve old ledger as a reference, investigate drift, do not assume intentional changes must maintain identical output unless configuration is unchanged.

## 8. Product evaluation and useful workflow

Fieldlab's differentiator is reducing uncertainty early in the design process, not replicating competition scores. The core question: given a feasible hypothetical robot profile and a reviewed season, what constraints most affect cycles, path completion and match contribution? Use sandbox first to see if it can traverse field, acquire and score. Build a baseline. Change one parameter. Run matched comparison. Inspect event/phase breakdown. Repeat another seed and review assumptions. Take findings back to YETI as questions for physical prototyping, not definitive robot specs. The latest redesign around tasks is justified, but adding more controls before beginner validation would recreate the prior problem. A usable 2D field and readable comparison are more useful than an impressive but unverified 3D viewport.

The December 20 target is plausible only if the remaining manual gates can be completed and the performance defect is environmental or tractable; no guarantee, no exact hours or model usage prediction. Current code already supports meaningful constrained experiments. The remaining release risk is that the newest user workflows are insufficiently tested and real-time rendering still has no valid sustained result. If either remains open, ship only explicitly labeled development preview, not completed V1. Prioritize the separate source-only agent rehearsal for actual kickoff readiness.

## 9. Source index

All GitHub links below point to the reviewed commit unless explicitly stated. Original source is the user's uploaded `PRD(2).md` (175 lines). Repository `PRD.md` has the same reported byte size, but the upload is the baseline; no byte-for-byte comparison was performed.

- [Original repository PRD](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/PRD.md)
- [Acceptance](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/ACCEPTANCE.md), [STATUS](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/STATUS.md), [README](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/README.md), [HANDOFF](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/HANDOFF.md)
- [Readiness](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/docs/READINESS.md), [Kickoff runbook](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/docs/KICKOFF.md), [REEFSCAPE study](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/docs/REEFSCAPE.md)
- [REEFSCAPE and REBUILT bundled checkpoint](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/evidence/reef14.log), [draft13 matrix](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/evidence/matrix13.log), [draft13 match records](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/evidence/matches13.jsonl), [full native walkthrough](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/evidence/full-walkthrough13.log)
- [Desktop experiments](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/desktop/src/experiment.rs), [frontend experiment](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/Experiment.tsx), [lesson](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/Lesson.tsx), [renderer](https://github.com/taran-duba/frc-simulator/blob/a13a7c8546e1f77a5ddb3fcf47c176e55321f81e/web/Field.tsx)

**Final release instruction:** Do not mistake automated passing tests, a successful headless match, a pretty UI, or a hand-authored second historical game for V1 sign-off or an independent kickoff rehearsal. Finish the three mandatory gates and then the separate kickoff checks; stop expanding scope.
