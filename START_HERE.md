# FRC Simulator implementation handoff

This package contains the final planning documents, not the simulator code. Place all files at the root of the new standalone repository (or keep PRD/SEASON_KIT_SPEC/ACCEPTANCE/STATUS in docs and update references; keep AGENTS.md at repo root). No actual 2026 assets are included. Use official FIRST resources or owner-exported field STEP, manual and layout. The product name is provisional; avoid spending development time branding.

## Initial Astra prompt (copy/paste)

Read `PRD.md`, `AGENTS.md`, `SEASON_KIT_SPEC.md`, `ACCEPTANCE.md`, and `STATUS.md` in full. You are the implementation agent for a new standalone FRC simulator. Build the complete required V1 to the fullest extent possible in this session, not merely a plan or mock. Follow the dependency-ordered checkpoints in AGENTS.md, starting with an actual full-sized official REBUILT STEP import feasibility test and a runnable core/desktop slice. Reuse mature libraries, do not overengineer, and preserve one authoritative Rust physics/rule state. Use no integrated AI service, no manual CAD conversion, and do not modify FRC Meta Lab or duplicate existing team controls tooling. The target is a real macOS V1 by December 20; the owner's usage budget is limited. Simplify lower-priority features while respecting all 15 mandatory release gates and the confirmed fallback priorities. If required assets are missing, record the blocker, obtain public official resources where available, or request the exact needed owner export and continue other runnable work. Do not invent official assets, passing tests, benchmarks or completion. Implement and test incrementally, keep the project runnable after each checkpoint, and maintain STATUS.md and ACCEPTANCE.md with concrete evidence. If you reach session limits, leave a coherent working implementation and exact next steps. In your final response, report what actually works, test commands/results, blockers, incomplete gates and the highest-value next action. Begin implementation now.

## Follow-up audit prompt

Read the specification, STATUS.md and ACCEPTANCE.md, then independently inspect the current codebase and run the relevant tests. Verify prior completion claims against real behavior; prioritize ingestion/STEP, season independence, physical interactions and confirmed gates. Fix critical gaps and regressions rather than rewriting sound architecture. Continue implementation in dependency order, update evidence and handoff files, and report what remains. Never declare a gate passed without a reproducible test or observation; physical Mac/controller checks must be marked pending if inaccessible.

## Files

- PRD.md: product scope, architecture, workflows, gameplay, performance and references.
- AGENTS.md: implementation rules, checkpoints, run allocation and handoff expectations.
- SEASON_KIT_SPEC.md: season data contract, CLI requirements, external AI workflow and prompt template.
- ACCEPTANCE.md: all 15 confirmed release gates and regression matrix.
- STATUS.md: initial status and reusable session ledger.
