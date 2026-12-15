# Review draft report: reefscape-2025-review-draft@r3 (UNOFFICIAL, not certified)

Outcome: draft installed. One season definition was rejected (r1), r2 and r3 validated. Five of nine registered physical cases passed, one mismatched because of my fixture, three could not be run. Smoke seeds 42/43/42 completed, conserved, and the two seed-42 ledgers are byte-identical.

## Times (UTC, 2026-12-15)
Start 04:28:24, last command 04:49:38, about 21 min of tool time before this report.

| Stage | Start | Elapsed | Exit |
|---|---|---|---|
| 0 Frozen check (14 files OK) | 04:28:24 | ~20 s | 0 |
| 1 prepare-field (1749 parts, 1,619,918 triangles, unit m) | 04:28:44 | 8 s | 0 |
| 2 inspect-field | 04:29:05 | <1 s | 0 |
| 3 check-registration --alignment | 04:29:28 | <1 s | 0 |
| Manual and CAD reading, authoring the generator | 04:29:28 | ~13 min | - |
| 4 validate r1 / r2 / r3 | 04:42:29 / 04:42:38 / 04:45:59 | <1 s each | 1 / 0 / 0 |
| 5 check-registration --definition (r2, r3) | 04:42:46, 04:48:58 | <1 s | 0 |
| 6 Exploratory smoke on r2 | 04:42:46 | 5 s | 0 |
| 7 Physical cases | 04:46:06 | ~3 min | mixed, see below |
| 8 import-season + validate-season --package | 04:48:58 | <1 s | 0 |
| 9 Smoke 42 / 43 / 42 + audits | 04:49:07 | 5 s / 4 s / ~4 s | 0 |
| 10 install-season | 04:49:34 | <1 s | 0 |
| 11 Frozen check again (14 files OK) | 04:49:38 | <1 s | 0 |

## Versions and hashes (SHA-256)
- frc-sim 0.1.0 `7fad3b47aa5eb6615ed9f162ce70a719963178d800ed2f150d75291c59668a78`; field-converter `d47206aa07bb77ba5c78989b4e9d642442ce21b96f6df9a6ea5acb8ca0a7e15a`; converter id in cache `cb75f1fe29d6d38fba08d74e59ed7df4c8aed14ed68c1736d189b0b2c091d762`; backend cadquery-ocp-novtk 7.9.3.1.1, deflection 3 mm.
- work/schema.json equals kit/season.schema.json (cmp).
- Manual PDF `dc6aa9ddbeba25c679c58bae746bde14dba2af79a61a65d8c5f575ca6cdfd523`; manual.txt `2dd4dddc82f97e67fd06951365b8dca0b3aaeede6d8a0bbdaff0dca841582501`; field.step `91d026df043dc8b0f016f538a16e809b14eba26750ead709fea78a224cfd96e4`; tags.json `82d7cbd386faadca3a7de04b5cf36e98685ca4602b44c95f8138761fd730fe89`.
- Prepared geometry.json `58bc2a9e...7b35`, positions.bin `f09662db...56b4`, indices.bin `325a93ef...629c`.
- Final definition: `/tmp/fieldlab.Yi79KRuk/work/season_r3.json` = `0fea5a4322c9a6979b6eb671586bc7c787c28d2bee47d30d306b914d9836aa97` (identical to draft_r3/season.json). Package manifest `8bc01c55...9375`, validation.json `466c05f2...9c2e`.
- Installed draft: `reefscape-2025-review-draft@r3` at `/tmp/fieldlab.Yi79KRuk/home/.fieldlab-frc/reefscape-2025-review-draft@r3`; package source `/tmp/fieldlab.Yi79KRuk/work/draft_r3`.

## Registration
cad_offset [8.774, 4.026, 0], rotation 0, variant `2025-reefscape-welded`. All 22 tags matched to their `FE-00083_IDn` front sheets using the back-sheet convention. State aligned, max 3.20 mm (processor tags 3 and 16, a 3 mm height difference), RMS 1.06 mm, max 0.27 degrees, no unmatched tags, no issues. Hidden props: `CORAL (GE-25500)` 126 matches, `ALGAE (GE-25501)` 18 matches. recovered_faces: GE-25228 20, fence 2, fence 2x6 2.

## Rejected attempts
Season definition: 1 rejection, limit of 3 not reached.
1. r1: `E_ID duplicate or invalid blue_cage_0`. A block and a Climb station shared an id. Renamed in r2.

r2 validated. r3 is a design change, not a validation retry: rigid deep-cage blocks left 0.9 m lanes that sealed the barge against 0.9 m robots, so cages lost their colliders.

Case fixtures (derived test files, not the season) were rejected three times:
- all 8 as `.r3`: `E_ORDER /phases/2` (Auto control after a Coast phase)
- case1 as `.r3b`: `E_ORDER /phases/1` (a second Auto phase)
- 5 as `.r3c`: `E_ROUTE /robots/N/route` (idle wait 30000)
- case4 as `.r3d`: `E_ROUTE /robots/2/route` (Intake waypoint with a wait, or a stop 0.56 m from the wall; I changed both, so the cause is not isolated)

## Physical cases (expectations written from the manual before each run; work/cases)
| Case | Manual expectation | Result |
|---|---|---|
| case1_auto_l4 | L4 AUTO 7 + LEAVE 3 = 10, win 3 RP, no AUTO RP (two robots stay on line) | pass, [10, 0] |
| case2_teleop_l4 | same coral placed after the boundary: 5 + 3 = 8 | pass, [8, 0] |
| case3_algae_block | no L2 score on the face holding low algae; L2 AUTO 4 on the face with high algae | pass (blocked robot used L1 instead) |
| case4_processor | 7 + 3 + processor 6 = 16; piece passes to red human player; no throw in AUTO | pass, [16, 4]; throw at tick 1800, net entry at 1890 |
| case6c_g403_g427_auto | one push in AUTO on a robot in its reef zone: G403 6 + G427 6 + 10 = 22; red LEAVE 3 | pass, [22, 3] |
| case6b_g403_auto | as 6c | MISMATCH, got [16, 9]. My scripted red path hit B3 parked on the blue line first. The ledger (G427 to red at 593, G403 to blue at 686) is what the manual gives for that trajectory, but the registered expectation failed. |
| case5a_barge14, case5b_barge16, case6a_g427_teleop | BARGE RP at 14 vs 16; teleop contact without G403 | NOT RUN. Routes can only script the first phase. |

The BARGE RP threshold, PARK and CAGE values are covered only by the ledger audit below (seed 43 red: 2 cages + 1 park = 26; r2 exploration blue: 14 points, no RP). Loss of support and delayed expiry do not apply: the draft uses no `supported_by` and no timed transitions. Removal and restore (Dislodged) is desktop-only and was not exercised.

## Smoke on the package
| Run | Score blue-red | RP | Events | Ledger hash (smoke) | Ledger file SHA-256 |
|---|---|---|---|---|---|
| seed 42 | 295-287 | 6-3 | 525 | 2c72fe9676c6a2fc49e1ed534d7c588bfd95b11983042a81fc81a9bf6c054efa | 60690fea...d9c1 |
| seed 43 | 287-273 | 6-3 | 520 | 128b543ef50393ddf141e1eae8fb0d52edf4838c634dacfee50868c0068b0560 | 3aaf8732...df11 |
| seed 42 | 295-287 | 6-3 | 525 | 2c72fe96...4efa | 60690fea...d9c1 |

- Repeat seed: full ledgers byte-identical (cmp). Seed 43 differs.
- All runs completed at tick 15600, conserved true, 144 pieces. Ledger accounting: coral 126 = 96 seated + 30 fed but not seated + 0 in reserve; algae 18 = 18 net entries (seed 42: 11 via processor and human throw, 7 shot).
- Participation (Place/Pickup/Release/Climb), seed 42: B1 17/20/3/1, B2 16/17/1/1, B3 20/20/0/1, R1 16/18/2/1, R2 15/16/1/1, R3 23/23/0/1. Seed 43: 15/18/3/1, 19/20/1/1, 19/19/0/1, 16/20/4/1, 17/18/1/0 (R2 parked), 19/19/0/1. Every slot acts in every run.
- Independent audit (work/scripts/audit.py, Table 6-2 values typed from the manual): score, RP, per-event deltas, piece types, seat reuse and throw timing all agree in all three runs, no anomalies.
- Both seeds contain one `g418_red` foul (6 to blue plus blue BARGE RP): a red bot drove through a blue cage footprint in teleop. Cages have no collider and bots do not avoid them, so this foul is a bot artefact that changes score and RP.
- Bots fill all 48 seats per reef every run, so CORAL RP is always earned; that is bot strength, not a rule result.

## Coverage marks
Unsupported (optional): shallow CAGE selection (6.3.5, 6 points). No per-match station choice exists, so all cages are deep (12). This is a judgement call: if you consider shallow mandatory, the draft should be treated as blocked.

Approximate:
- Staging: reef algae rest on flat shelf blocks, not branch pairs; algae mass 0.68 kg, friction and bounce are unsourced.
- Coral stations: timed feed every 4 s, no on-demand feed, no chute.
- L2-L4: `blocked_by` tests the seated axis, narrower than the manual's any-contact test; L4 seat height 1.75 m estimated.
- L1: 12 fixed seats per reef; free orientation, criterion B and capacity beyond 12 not simulated.
- Net: plane crossing at rail height instead of final-rest criteria.
- Human player: scripted throw, estimated outlet and velocity; every throw scored in smoke.
- CAGE: latch does not adjudicate one-cage-only, ANCHOR or carpet contacts beyond 3 cm clearance; climbing only in the last 20 s.
- AUTO RP: bypassed robots not modelled.
- G403, G405, G418, G412, G427, G428: zone boxes under-approximate the hexagonal reef zone; cage contact is a footprint overlap; G427 and G428 can both fire for one contact.
- G409: capacity 1 in total, so one coral plus one algae together is not possible.

Manual: G421, G425, robot conduct fouls (G406-G408, G410, G411, G413-G417, G419, G420, G422-G424, G426), human rules, cards/DISABLED/DISQUALIFIED/BYPASSED, pre/post-match rules, Section 8 robot rules, G407.

Driver actions with no declaration: choosing shallow or deep cage; holding coral and algae together and choosing which to release; knocking algae off the reef without taking it; on-demand coral feed and choosing the station; moving coral stock between stations.

## Kit documentation problems
1. Ids are global across blocks, stations, sources and targets. MECHANICS.md says this only under transitions; it cost the one rejection.
2. `Auto` control is accepted only for the first phase (E_ORDER). Undocumented, and it means routes cannot script teleop or endgame, so climb, park and teleop-contact cases cannot be given exact expectations.
3. Route limits (maximum wait, what makes a waypoint invalid) are undocumented; E_ROUTE names only the robot.
4. Diagnostics are a code plus a pointer with no cause (E_ROUTE, E_ORDER).
5. Climb `station.lift`, `arm.lift`, `arm.height` and `tolerance` semantics and units are not described; my values (0.15 / 0.3 / 1.9 / 0.5) are guesses that happened to validate.
6. Not stated: whether bots avoid non-collider zones, whether Place emits Release (it does not), that event kinds for contact rules carry a ` vs <robot>` suffix, that zero-valued counters are absent from smoke output, whether `event:` checks may be 0 (they may).
7. Block pitch sign convention is not given; I avoided pitched blocks.
8. `bore` is not stated to be a radius.
9. AGENT_PROMPT mentions `rebuilt.py`, which is not in the kit.
10. `field-converter --help` crashes with a Python IndexError.
11. smoke exposes no piece or robot poses, so staging stability and clearances cannot be checked from the CLI.

## Remaining human review
1. Barge ownership: I took blue = high-y half (cages and net) from manual 6.1 and the processor position. The figures could not be opened (no PDF renderer), so confirm against Figures 5-4, 5-9 and 6-4.
2. Confirm reef algae face pattern, coral mark staging and that staged algae stay put, in the 3D view.
3. Check seat positions for L1-L4 against the drawings; L3 tip is 1.2127 m in CAD vs 1.2097 m in the manual.
4. Exercise Dislodged removal and restore in the desktop app (Slot on branches, Group on L1).
5. Decide the shallow cage question above.
6. Decide whether opposing cages should be colliders or whether bots must avoid them; the g418 foul in every smoke run depends on it.
7. Tune human throw, feed interval, robot profile, rest thresholds, perimeter height (0.51 m everywhere; alliance wall not modelled).
8. Re-run cases 5a, 5b and 6a by hand in the app.
9. Redistribution rights for the manual, CAD and layout were not verified; keep local. No Team Updates were supplied; manual footers read ARENA V4, Game Details V13, Game Rules V11.
10. Coverage completeness against the full manual.

## Workspace boundary
All files I read or wrote are inside /tmp/fieldlab.Yi79KRuk; `HOME` was set to the workspace home for every command; no network, memory tools or subagents. Disclosures:
- I ran `strings` on resources/frc-sim to list diagnostic codes (logged in the transcript).
- The agent harness stored the output of one backgrounded command (prepare-field) in its own task file outside the workspace; I did not read it.
- System python3, shasum and coreutils were executed from their system locations.
- cases.py and gen_season.py were edited in place between runs; generated JSON for every attempt is preserved, generator snapshots exist for r2 and r3 only.
