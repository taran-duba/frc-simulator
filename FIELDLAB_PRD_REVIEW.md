# Fieldlab FRC: PRD Compliance Review and Remediation Handoff

**Date:** December 14, 2026  
**Repository:** https://github.com/taran-duba/frc-simulator  
**Audience:** Astra / implementation agent  
**Objective:** Close the original V1 PRD gaps while preserving game-agnostic architecture and existing gameplay quality.

## 1. Executive assessment

Fieldlab is substantially beyond a prototype. It has a reusable Rust/Rapier runtime, synchronized views, configurable robots, autonomous routines, full six-robot matches, native STEP ingestion, and two reference games. It is closer to functional macOS V1 than to the original agnostic kickoff-readiness goal.

The distinction is between **runtime agnosticism** (different games run on shared mechanics) and **ingestion agnosticism** (an independent agent can construct an unfamiliar season using a frozen engine and documented contract). The former is substantially demonstrated; the latter is not yet proven.

The acceptance ledger records 12 of 15 original gates passing, one failing and two blocked. The owner confirms long-run stability and physical controller support are now good. Treat these as owner-tested functionality, not as newly measured numerical performance evidence. Do not redesign these systems without a demonstrated regression. K01, independent kickoff rehearsal, remains the principal unresolved architectural gate.

**Do not rewrite the engine.** Freeze a baseline, run an independent season-authoring rehearsal, and generalize only primitives that demonstrably block supported mechanics or violate explicit PRD requirements. The goal is not another polished REBUILT feature; it is a platform that survives future kickoff without annual rewrites.

## 2. Instructions to Astra

1. Read the original PRD, `STATUS.md`, `ACCEPTANCE.md`, `HANDOFF.md`, `docs/READINESS.md`, `docs/KICKOFF.md`, `docs/REEFSCAPE.md`, `SEASON_KIT_SPEC.md`, and the current season kit before editing.
2. Inspect current Git status, branch, commit, and uncommitted owner changes. Preserve them. This review is a dated snapshot, not a substitute for inspecting HEAD.
3. Reconcile each finding below with current code. Mark already-resolved items with evidence instead of implementing them again.
4. Establish a baseline test matrix and record results before changes. Separate behavioral reference expectations from invariants.
5. Work in small, independently testable changes. Preserve compatibility with existing season packages, projects, routes, and controller settings wherever possible.
6. Do not introduce year-specific runtime branches, arbitrary executable season scripts, speculative physics complexity, or cosmetic scope expansion.
7. Never weaken validators, downgrade mandatory rules, silently change expected results, or mark acceptance gates PASS without evidence.
8. Report blockers and unsupported mechanics explicitly. If a required change cannot be verified, leave the corresponding gate open.

## 3. PRD compliance scorecard

| Area | Assessment | Remaining concern |
|---|---|---|
| Authoritative Rust core | Strong | Preserve shared CLI/desktop behavior |
| 3D physics | Strong, approximate | Calibration, shape and field geometry vocabulary |
| Synchronized 2D/3D | Strong | Final native verification |
| Robot builder | Substantial | Capability semantics, preset equivalence |
| Human controls | Owner-confirmed functional | Record physical device evidence |
| Full 3v3 matches | Demonstrated | Reproduce on final bundle |
| Autonomous editor | Demonstrated | Native drag/save/reload checks |
| Bot opponents | Functional, limited | Objective semantics, congestion, recovery |
| REBUILT rules | Substantial | Cross-season and updated behavior regressions |
| Generic rules engine | Partial | Dynamic state effects and scheduling |
| STEP/CAD import | Strong | Semantic alignment and authoring verification |
| Season authoring | Partial | Full semantic editing and review workflow |
| REEFSCAPE validation | Substantial | Independent generation not established |
| Mock kickoff | Not proven | K01 frozen-engine rehearsal |
| Results/experiments | Strong | Calibration and multi-seed interpretation |
| Release verification | Incomplete | G06/G13 evidence and G15 walkthrough |

## 4. P0: Prove the kickoff contract

### 4.1 Independent season generation (K01)

The hand-authored `tools/reefscape.py` is a useful reference study, not proof of independent ingestion. It contains pinned manual hashes, field layouts, scoring definitions and station positions. Its location outside the runtime is correct. Do not move it into the engine or give it to the independent authoring agent as a solution.

Run a clean rehearsal with a separate agent, fresh workspace, frozen engine and read-only bundled kit. Supply the pinned official manual and updates, STEP assembly, WPILib layout, schema, mechanics catalog, CLI help and generic examples. Do not supply the existing REEFSCAPE solution. Follow `kit/AGENT_PROMPT.md` and the PRD's timing and acceptance requirements.

Prohibit edits to `src/model.rs`, `src/rules.rs`, `src/physics.rs`, `src/sim.rs`, `src/sim/`, and desktop runtime integration during the rehearsal. Allow season definitions, generated assets and test fixtures. Verify source hashes and engine immutability before and after. Preserve failed attempts, commands, elapsed times, exit statuses, checksums and logs.

Required checks:

- Correct source revisions, event profile, CAD scale/orientation and tagged landmarks.
- Both piece types can be acquired and scored using correct mechanisms.
- Placement, grouped occupancy, scoring heights, removal and return flows behave meaningfully.
- Autonomous and endgame scoring are phase-correct.
- Six-robot full matches finish with meaningful per-slot participation, conserved identities and auditable ledgers.
- Repeat seeds 42, 43 and 42, comparing full ledgers for the repeated seed.
- Every mandatory unsupported mechanic is explicitly identified; no silent downgrade.
- REBUILT regressions remain intact.
- No engine changes are required during the qualifying run.

A match finishing the clock or a schema-valid JSON file is not sufficient. If the rehearsal fails, classify each failure as missing primitive, missing rule vocabulary, bot policy gap, CAD/registration issue, documentation issue, or agent authoring error. Fix the smallest general issue, freeze again and repeat. Do not claim K01 PASS for a failed or assisted rehearsal.

## 5. P0/P1: Rules and state-transition architecture

**Files:** `src/rules.rs`, `src/model.rs`, `src/sim.rs`, `kit/MECHANICS.md`, `kit/season.schema.json`.

The typed conditions, boolean composition, counters, spatial checks, phase predicates, piece types, opponent interactions, scoring and ranking effects are strong foundations. Preserve them. The reviewed `Effect` vocabulary is narrower than the PRD: general target activation/deactivation, scheduled events and dynamic spawning are not exposed as general rule effects. Dedicated source and phase configuration covers existing reference games but may not cover unfamiliar event-driven games.

Evaluate the exact PRD requirements and rehearsal failures. Where needed, introduce a bounded typed state-transition vocabulary, not a general scripting language. Candidate capabilities include target activation/deactivation, bounded delayed events and controlled piece/source operations. Names and schema are design proposals, not existing APIs. Prefer explicit state ownership, deterministic ordering, validation of references and bounded queues. Define how phase changes, resets and simultaneous events interact with scheduled effects. Preserve piece identity and prevent duplicate credits.

Add generic fixtures, independent of REBUILT and REEFSCAPE, for a target activated by a score, a counter-gated objective, timed expiry, and a state-dependent legal action where supported by the chosen contract. Test malformed references, invalid contexts, scheduling bounds, deterministic event ordering, reset behavior and backwards compatibility. Update schema, mechanics catalog, examples and agent instructions together. Unsupported mandatory behavior must still block approval.

## 6. P1: Remove implicit game semantics from runtime and controls

### 6.1 Bot objective policies and shuttling

**Files:** `src/sim.rs` (notably `shuttle()` and `plan()`), `src/sim/bot.rs`, `src/sim/navigation.rs`.

The reviewed `shuttle()` helper infers a REBUILT-style delivery tactic from a goal's position in its alliance half, excluding midfield REEFSCAPE nets and synthetic baskets. There is no explicit year branch, but geometry is being used to infer game meaning. Move semantic intent into season data where appropriate. Preserve existing REBUILT behavior via explicit configuration, not a year check.

Consider a typed objective descriptor covering required action, accepted piece type, approach pose/range, required mechanism, current availability, and optional intermediate delivery policy. Keep the existing deterministic finite-state planner; do not build an elaborate strategic AI. An illustrative approach policy might specify preferred standoff and whether intermediate delivery is permitted. This is a proposal, not current schema.

Test that equivalent geometry with different declared policies produces different intended tactics, and that renamed or relocated targets retain their declared behavior. Audit other target-specific heuristics, scoring location assumptions, bot claims, congestion and recovery. Preserve collision-aware movement and shared actuation for bots, humans and autonomous routes.

### 6.2 Controller restrictions must not define season validity

The December 14 status records `E_CONTROLS` rejecting more than four socket levels per side because the D-pad and keys 1–4 select levels. A physical input device's layout should not constrain the generic season schema. Where consistent with the PRD, move this limitation into the UI/input layer and offer a context-sensitive selector or cycling mechanism. Preserve existing bindings and owner-confirmed gamepad behavior. Test a hypothetical fifth level, keyboard and standard-layout gamepad selection, and legacy settings migration.

### 6.3 Robot presets versus mechanism capabilities

**Files:** `web/Builder.tsx`, `web/robots.ts`, `web/library.ts`, `src/model.rs`.

Part presets should be bundles of parameters, never privileged behavior. Generic custom robots with equivalent parameters must have equivalent physical capabilities. Add a preset-equivalence regression. Audit climb-only UI visibility and capability-driven controls so they derive from supported actions rather than game names. Keep useful existing turret, lane, intake batch and auto-alignment features.

## 7. P1: Physics and geometry boundaries

**Files:** `src/physics.rs`, `src/model.rs`, `src/sim/navigation.rs`.

Rapier rigid bodies, contact handling, CCD, physical launch, drive constraints and hollow tubes are appropriate V1 approximations. Do not implement detailed suspension, individual motor/module simulation or a digital twin. Distinguish physical consistency from real-world calibration.

Current constraints include an implicit rectangular floor, fixed-height perimeter, box-based obstacles, sphere/tube piece shapes, simplified traction, and a fixed 0.24 m navigation grid. These are reasonable defaults but not universally valid. Compare with the PRD and actual rehearsal needs. Make floor/perimeter and additional geometry configurable where required, preserving legacy defaults. Add shapes only when justified by required mechanics. Keep navigation separate from authoritative collision resolution.

Calibration fixtures should cover ramp traversal, overhead clearance, acceleration under different configured traction/acceleration/mass assumptions, tipping and action eligibility, launch trajectories, and collision/placement obstruction. Do not assume mass alone must change acceleration when the configured model explicitly caps acceleration. Document approximation limits and measured versus modeled behavior.

## 8. P1: Season authoring and semantic validation

**Files:** `web/FieldEditor.tsx`, `web/fieldEdit.ts`, `src/package.rs`, `src/registration.rs`, `src/main.rs`, `kit/`.

The direct STEP pipeline is strong. Recorded historical evidence includes roughly 3.88M REBUILT triangles, 1.62M REEFSCAPE triangles, draft13 cold import 23.58 s and cached load 3.03 s. These are historical observations, not new benchmarks.

The current editor supports numerical edits and previews of existing field objects, with read-only tags. It is not a full semantic authoring interface. Prioritize PRD-required operations and the external-agent workflow over building a comprehensive visual scripting editor. Provide safe creation/editing of required semantic objects and rules, validation diagnostics, source-linked coverage, and explicit review/sign-off. Preserve immutable revisions and reject invalid drafts without damaging installed packages.

Add semantic smoke cases checking scoring volumes against physical openings, collision-free approach poses, mechanism reach, required piece types, complete scoring cycles, phase-specific credit, and manual provenance. Structural validity alone does not prove manual fidelity. Human review must remain explicit.

## 9. P1: Regression integrity and experimental credibility

Recent December 14 changes include ballistic aim adjustments, turret shooting on the move, pickup batches, staggered drum lanes, placement auto-alignment, and REEFSCAPE elevator presentation. Most are reusable improvements. The shooting changes altered historical reference outcomes; some bundled/native tests were not rerun in the recorded status.

Maintain two classes of tests:

- **Invariants:** piece conservation, no double scoring, correct attribution, legal phase transitions, bounded actuator behavior, valid occupancy, deterministic event ordering, no illegal teleportation, and score-ledger reconciliation.
- **Behavioral references:** expected results for a pinned physical/controller model. Changes may legitimately alter outcomes, but document the reason and review the new expectations rather than simply repinning to green.

Run both reference games plus synthetic fixtures. Reproduce CLI and desktop results from the final bundle. Verify auto-align remains physically constrained and does not change unrelated bot/replay behavior. Test turret, drum and pickup changes across applicable seasons. Keep visuals separate from authoritative mechanics.

For robot comparisons, use matched seeds and identical conditions except the changed setting. Where useful, run multiple seeds and report variability. Do not claim precise real-world match prediction or meaningful superiority from a tiny single-seed difference.

## 10. P1: Release verification and owner-tested features

### G06: Controller support

Ledger status: BLOCKED in reviewed snapshot. Owner confirms physical controller support works. Do not redesign it. Record actual device, OS, build commit, tested actions, remapping, neutralization and disconnect behavior as required by the PRD. Ask the owner only for evidence that cannot be collected independently.

### G13: Sustained performance

Ledger status: FAIL in reviewed snapshot; prior foreground trial was interrupted. Owner confirms long runs are good. Do not perform speculative optimization. Capture the PRD's actual performance metrics on a representative final build: full piece load, six robots, render FPS/frame percentiles, physics ticks, real-time factor, memory, visibility/focus and duration. Use the original thresholds, not invented substitutes. Record hardware, graphics settings, commit and seed. If thresholds fail, profile the measured bottleneck before changing code.

### G15: Native interactive walkthrough

Ledger status: BLOCKED. Automated WebView walkthroughs are valuable but do not replace all real-app interactions. Verify native pickers, import cancellation, invalid inputs, project creation, persistence, route editing, field editing, controller controls, result export, restart/reopen, and relevant unsaved-change handling. Verify the normal installed app can open both reference seasons. Check the PRD's beginner workflow and remaining UX criteria. Report platform limitations, unsigned/notarization status and redistribution issues separately; do not silently expand scope to Windows if deferred by the PRD.

### K02–K06

Read the exact additional kickoff criteria in `ACCEPTANCE.md` and the PRD. Reconcile their current dispositions and evidence individually. Do not infer completion from K01 or a successful match. Recorded examples include partial registration and controlled robot-comparison evidence; these require their own acceptance checks.

## 11. Recommended execution order

1. Inspect current state, preserve owner work, freeze baseline and run tests.
2. Perform independent frozen-engine REEFSCAPE rehearsal before speculative generalization.
3. Fix proven missing generic primitives and explicit PRD gaps; remove implicit game semantics and input-driven schema restrictions.
4. Update the schema, documentation, validation and generic fixtures together; rerun independent rehearsal against a new frozen baseline.
5. Complete semantic authoring and release verification requirements without unnecessary UI expansion.
6. Rebuild final bundle, run cross-season regression and native walkthrough, record owner-tested controller/performance evidence.
7. Update `STATUS.md`, `ACCEPTANCE.md`, `HANDOFF.md` and readiness documentation with actual results and remaining blockers.

The reviewed PRD target was December 20, 2026. Prioritize ingestion, then physics, then UI per the PRD fallback order. A date does not waive release gates.

## 12. Definition of done and final report

Astra should return a concise but auditable report containing:

- Baseline and final commit IDs, preserved local changes, files changed and rationale.
- A PRD requirement-to-evidence matrix, including all original and kickoff gates.
- Independent rehearsal transcript, source hashes, elapsed times, rejected attempts, final package and proof of zero core edits during the qualifying run.
- Test commands and actual outcomes, including both reference seasons, generic fixtures, CLI/desktop parity and final native verification.
- Explicit unsupported mechanics, approximations, unverified owner gates and blockers.
- Any compatibility changes or decisions requiring owner approval.

Do not mark the work complete merely because compilation and unit tests pass. The decisive outcome is an independently generated playable season using the frozen documented contract, with supported mechanics behaving correctly and unsupported requirements transparently reported.

## 13. Review sources and limitations

Repository: https://github.com/taran-duba/frc-simulator

Key reviewed sources: `ACCEPTANCE.md`, `STATUS.md`, `docs/READINESS.md`, `docs/REEFSCAPE.md`, `SEASON_KIT_SPEC.md`, `HANDOFF.md`, `kit/MECHANICS.md`, `kit/AGENT_PROMPT.md`, `src/rules.rs`, `src/model.rs`, `src/sim.rs`, `src/sim/bot.rs`, `src/sim/navigation.rs`, `src/physics.rs`, `src/main.rs`, `web/Builder.tsx`, `web/FieldEditor.tsx`, `tools/reefscape.py`, and `tests/reefscape.rs`.

This is a handoff derived from the December 14 PRD/code review, not a newly executed audit. The reviewer inspected committed source and recorded evidence but did not run the application or inspect uncommitted local changes. Some status entries describe provisional local work. Proposed APIs, fixtures and implementation ordering are recommendations, not claims about existing code or verbatim PRD requirements. Verify them against current HEAD and the original PRD before implementing. The owner explicitly confirmed long-run stability and controller support.
