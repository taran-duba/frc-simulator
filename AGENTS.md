# Coding agent operating instructions

Read PRD.md, SEASON_KIT_SPEC.md, ACCEPTANCE.md and STATUS.md before implementation. This is an aggressive one-week project. Owner expects an ambitious first build, then targeted corrections within five 5-hour usage windows across two plans (roughly ten runs, owner estimate). Treat the initial run as implementation, not merely planning. Do not assume a fixed number of tokens, wall-clock time or successful runs.

## First run objective

Build as much of the complete required V1 as possible, in dependency order, with the earliest runnable vertical slice. Do not stop after a plan, scaffold or UI mock. Do not split into parallel agents unless the environment supports it and contracts are already stable. Use small cohesive modules, mature libraries and minimal dependencies. If parallelizing, avoid concurrent edits to shared interfaces and run integration tests after merging. Never introduce a second physics implementation or special REBUILT-only core. The soft-body solver in src/soft.rs is part of the one engine: Rapier does rigid bodies, it does what deforms, and nothing else may do either.

## Execution order and checkpoints

| Checkpoint | Deliverable | Exit evidence |
|---|---|---|
| 0: Feasibility | Locate official assets or owner-provided files; pin manual/layout revision; build tiny Tauri+Rust+Rapier integration; spike full official REBUILT STEP converter on actual assembly | Build command, actual asset hashes, converter output bounds/mesh stats/time; disclose if unavailable or untested |
| 1: Vertical slice | Fixed-step world, one robot, simple field and piece, drive + intake + launch + score, one authoritative snapshot, 2D/3D switch, CLI smoke | Tests for physics lifecycle, coordinates, score event; app/CLI demonstrably run |
| 2: Season contract | Shared STEP conversion, cached assets, tag import, schema, validation, semantic field/rule data, local storage, minimal editor and generation kit | Valid import, bad input rejection, independent synthetic season fixture loaded without code changes |
| 3: Robot and match | Profiles, mechanisms, six robots, phase engine, deterministic scoring, bots, gamepad/keyboard, sandbox/practice/match | Complete fixture match; action, ownership, phase and bot tests |
| 4: REBUILT | Configure official geometry and rules using schema; full field piece count; hub shifts, climbing, penalties and results | Official asset match and rule tests, representative full-load benchmark |
| 5: Autos and polish | Waypoint editor/execution, persistence, results, improve usability and performance | Collision-aware autonomous routine, save/reopen, full user workflow |
| 6: Release | macOS package, full regression, recorded target-hardware tests where accessible | Acceptance ledger, exact commands/results, known limitations and reproducible instructions |

The ordering can overlap if a dependency is already proven; do not hide uncompleted gates. Real full-size STEP import is the first technical risk. If blocked, record evidence and try one credible existing converter alternative; continue vertical slice with clearly labeled synthetic geometry if needed, without claiming gate 2. No manual conversion as the final user workflow. If official assets need an Onshape account/export the agent cannot access, request the exact missing files once, proceed with available work, and mark reference import pending. Never fabricate official assets or benchmark results.

## Implementation constraints

- Local-first Tauri desktop, Rust core, Rapier3D, React/TS, Three.js, 2D canvas. No paid AI API, server, login, cloud storage, unrelated feature or platform migration. The one outside service is the user's own Onshape account, only when they start an import (docs/PROTOTYPING_SPEC.md section 2).
- Shared core across CLI/desktop; versioned data contracts; fixed dt and reproducible seeds; no frame-dependent scoring or teleporting robots. Use the owner-approved fallback priority in PRD if constrained. Simplify low-priority implementations, not their correctness.
- Prefer a single well-tested declarative rule vocabulary and explicit data over a general scripting language. No executable season imports, no year-specific rules in core, no hidden hardcoded score paths. Keep extension interface minimal and trusted.
- Tests accompany implementation. Run cargo fmt/clippy/test, frontend typecheck/test/build, integration smoke and validator checks. Establish exact repository scripts early, use release-mode benchmarks. A skipped test is not a pass. Fix failing tests or explain and mark blocked; do not weaken tests to manufacture green results.
- No placeholders, decorative controls, fake stats, invented official field details or misleading fidelity claims. Synthetic test data is legitimate only when labeled and never shipped as official data. Hide optional unfinished controls; incomplete mandatory ones must be reported.
- Maintain clean git state and meaningful changes. Do not touch unrelated repos, deploy or publish without explicit instruction. Keep dependency locks and notices. Avoid secrets and external side effects.

## Resource management and handoffs

Update STATUS.md after every checkpoint with implemented files/interfaces, exact commands and results, fixture hashes, decisions, risks, unfinished gates, and next highest-value task. Update ACCEPTANCE.md evidence as work progresses. Keep docs concise and current. Preserve verified architecture unless a specific failure warrants change. If unable to finish all work, leave a runnable partial build and honest checklist; do not spend remaining capacity inventing polish or a new architecture. Subsequent sessions start from the current code, tests, and ledger rather than assuming previous claims are correct.

Suggested runs, not quotas or promises:
1. Initial implementation through as many checkpoints as possible; prove STEP early.
2. Independent audit and critical corrections, then complete the highest-priority missing vertical slice.
3. Physics and gameplay gaps, rule validation and bots.
4. Ingestion/editor/CLI and extensibility gaps; real assets and acceptance workflow.
5. Release candidate, autonomous/editor gaps, persistence, tests, performance and packaging.
6–10. Contingency: remaining confirmed gates, regression repairs, independent verification; only use surplus on pre-kickoff work after V1 is complete.

## Final response to owner

Report what was actually built, commands/tests and real measured results, pending release gates and evidence, known fidelity compromises, and the next recommended task. Never declare V1 complete until all 15 gates and minimum performance requirements pass on the applicable environment. Owner hardware/gamepad evidence may remain pending if inaccessible. Windows and second-season verification are explicitly pre-kickoff milestones, not reasons to block macOS V1.
