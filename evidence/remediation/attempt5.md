# REEFSCAPE 2025 review draft: author report (rehearsal 5)

Not an official or certified season. Human review is required before use.

## Outcome
- Installed draft: `reefscape-2025-draft@draft-r1b` at `/tmp/fieldlab.mvEXkV86/home/.fieldlab-frc/reefscape-2025-draft@draft-r1b`
- Package: `/tmp/fieldlab.mvEXkV86/work/draft_r1b` (manifest v3, validation.json present)
- Final definition: `/tmp/fieldlab.mvEXkV86/work/season_v1b.json`
  SHA-256 `4eb14ff387705c5ca4fcb4c4fdc39e7677dd26369b5ff2e8611f964f7753c5aa` (identical to the packaged season.json)
- Season definition validation: accepted on attempt 1, 0 rejected attempts.
- Workspace: every command ran inside /tmp/fieldlab.mvEXkV86 with HOME=/tmp/fieldlab.mvEXkV86/home. No network, no memory tools, no subagents, no binary inspection. Frozen hashes OK at start and end.

## Timeline (UTC, 2026-12-15)
| Stage | Start | Elapsed |
|---|---|---|
| 0 frozen verify, kit/CLI/schema read | 05:03:18 | ~10 s |
| 1 prepare-field (full STEP) | 05:03:28 | 10 s |
| 2 inspect-field, manual and CAD study | 05:04:03 | ~8 min |
| 3 alignment + check-registration --alignment | 05:12:05 | <1 s |
| 4 generator, self-checks, validate-season --definition | 05:12-05:16:31 | ~4.5 min |
| 5 check-registration --definition | 05:16:59 | <1 s |
| 6 physical cases (9 fixtures, 3 fixture reruns) | 05:16:59-05:17:31 | ~35 s |
| 7-8 import-season, validate-season --package | 05:17:42 | <1 s |
| 9 smoke 42/43/42 | 05:17:42 | 3 s, 3 s, 4 s |
| 10-12 ledger audit, install, final frozen verify | 05:18:35 | <5 s |
| Total | 05:03:18-05:18:35 | 15 min 17 s |

## Versions and hashes
- frc-sim 0.1.0 `57491986f1fe9f1fd11b19b5480a4342ade9dd216bc2dd7334b3ea823508b4fc`; field-converter `1db2ac47...b461`, converter id in cache `cb75f1fe...d762`, backend cadquery-ocp-novtk 7.9.3.1.1, deflection 3 mm
- schema: work/schema.json equals kit/season.schema.json (`e4857810...6031`)
- manual PDF `dc6aa9dd...d523`, manual.txt `2dd4dddc...1501`, field.step `91d026df...96e4`, tags.json `82d7cbd3...fe89`
- prepared geometry.json `58bc2a9e...7b35`, positions.bin `f09662db...6b4`, indices.bin `325a93ef...629c`; 1749 parts, 1,619,918 triangles, unit m, no unmeshed faces, recovered faces GE-25228 20, fence 2, fence 2x6 2
- generators: gen_v1.py `b0c40443...`, gen_v1b.py `9842d78e...` (final definition), gen_v1c/d/e.py (case fixtures only)
- manifest `e67e4e71...44a5`, validation.json `25e8eb61...0c7c`

## Registration
cad_rotation [0,0,0], cad_offset [8.774, 4.026, 0], variant welded, field 17.548 x 8.052. All 22 tags used (front sheet chosen from the mounting structure, not from the layout). Result with --alignment and again with --definition: state aligned, 22/22, max 3.20 mm (tags 3 and 16), rms 1.06 mm, max 0.27 degrees (tag 1), no unmatched tags, no issues. Hidden props: CORAL (GE-25500) 126 matches, ALGAE (GE-25501) 18 matches.

## Rejections
- Season definition: none.
- Case fixtures (my own test variants, not the season): 2 diagnostics, both corrected in new files.
  1. l3_clear / l3_blocked: `E_CONTEXT Group needs a placement group at /rules/2/when (auto_coral)`. I had pruned stations but left rules naming the removed groups.
  2. processor: `E_ROUTE /robots/0/route/0 is closer to the perimeter than the chassis radius`. Waypoint moved to 0.62 m from the wall.

## Physical cases (expectations from Table 6-2 and section 6.5, seed 42, all pass)
| Case | Expectation from the manual | Result |
|---|---|---|
| auto (six robots, routes) | 2 x L4 AUTO (7) + 3 LEAVE (3) = 23 each, tie 1 RP + AUTO RP = 2 | 23-23, RP 2/2 |
| l3_clear_b | L3 AUTO 6 + LEAVE 3 = 9 | 9-0 |
| l3_blocked_b (low ALGAE staged) | CORAL touching ALGAE not scored: 3 | 3-0, no Place |
| only_f0_L2 (L2 under low ALGAE) | 3 | 3-0 |
| only_f1_L3 (L3 at high ALGAE) | 3 | 3-0 |
| only_f1_L2 (L2 below high ALGAE, clear) | 4 + 3 = 7 | 7-0 |
| late (waits on the line past AUTO) | no LEAVE, no CORAL, 0-0, tie | 0-0, RP 1/1 |
| processor_b | PROCESSOR 6 + LEAVE 3 = 9; no throw in AUTO (G404); opposing HP nets it in TELEOP for 4 | 9-4, Throw at tick 1800 |
| net | NET 4 + LEAVE 3 = 7 | 7-0 |

## Smoke (package work/draft_r1b)
| Seed | Score blue-red | RP | Events | Ledger hash (smoke) | Ledger file SHA-256 |
|---|---|---|---|---|---|
| 42 | 245-277 | 3 / 6 | 468 | e07cad07...3c3f59 | 410ae24c...34cd |
| 43 | 289-265 | 6 / 3 | 495 | 177cc2a2...b319e | e74a6767...d124 |
| 42 (repeat) | 245-277 | 3 / 6 | 468 | e07cad07...3c3f59 | 410ae24c...34cd |

- Repeat of seed 42: ledger files byte identical, all 468 entries equal.
- Conservation: conserved true in all runs, 144 pieces (126 CORAL + 18 ALGAE), completed at tick 15600, 0 overruns.
- Independent audit (work/tools/audit_b.py recomputes every delta from the manual tables): recomputed totals equal reported totals for all three runs, 0 delta mismatches, no BRANCH scored twice, no placement in the Coast phases, no HP throw before TELEOP.
- Per-slot participation, seed 42: slot 0 17 Place/16 Pickup/climb; slot 1 18/18, park; slot 2 6 PROCESSOR, 3 NET shots, climb; slot 3 21/20, climb; slot 4 23/22, park; slot 5 6 PROCESSOR, 3 NET, climb. Seed 43: all six place or shoot and all six climb.
- Fouls seen: the ALGAE bot of one alliance came within 30 mm of an opposing CAGE twice per match (G418, 12 points and the BARGE RP to the opponent). This is bot traffic, see review checks.

## Coverage status
Approximate (all required):
- Staging 6.3.4: CORAL STATION feeds one upright CORAL on the carpet and waits until it is taken; REEF ALGAE rest on a 35 degree slab; mark ALGAE spawn 24 mm high.
- CORAL on BRANCH: contact with ALGAE tested at placement only; robot contact not assessed.
- Trough L1: 12 fixed seats per REEF, no free stacking.
- PROCESSOR: placement at the opening plus transfer; NET: rim-plane crossing over a flat floor.
- LEAVE, PARK: chassis box against tape zones. CAGE: rigid post and latch, CAD staging (middle shallow).
- Coopertition: counter only. Ranking Points: no BYPASSED robots assumed.
- G403, G405/G418, G427, G428: geometric stand-ins, bot sensitive. G403, G427 and G428 never fired in any run, so they are untested.
- G409: capacity 1 and one piece type per robot (stricter than the rule). G412: CORAL robots have no launcher.

Manual (required, referee or setup): CAGE height selection 6.3.5; removal of scored CORAL and G410; human conduct G401, G402, G429-G435; G406-G408, G411; G413-G417, G419, G420; G421, G425, G426 (need free timers); G422-G424; cards and DISABLED; 10.5.3 sort order.

Unsupported (optional): carrying one CORAL and one ALGAE together. Capacity is not per type, so the only choices were this or allowing two CORAL.

No required mechanic was marked Unsupported. Automatic: match phases, G404.

## Kit documentation problems
1. `blocked_by` is documented as free pieces "intersecting the seated axis". With CAD geometry the staged ALGAE centre is 0.226 m from the L2 axis, more than its 0.206 m radius, yet placement is blocked. The real test is wider than documented.
2. Not stated whether spawns are checked against each other. I raised ALGAE on staged CORAL defensively.
3. "Chassis radius" for route waypoints is evidently the half diagonal (0.608 m for a 0.86 m square), so a route cannot bring a robot against a wall.
4. A `Group` condition must name a group that exists on a station (E_CONTEXT). Not documented.
5. `OpponentAward` ledger rows carry the receiving side with the offender's robot index. Not documented; it broke my first audit.
6. Ledger kinds `Feed`, `Throw`, `Latch`, `Climb ID` are not listed under "Ledger kinds".
7. Waypoints have no station or level selector, so AUTO routes always take the highest-value socket in reach. Negative cases needed station-pruned fixtures.
8. Undocumented limits and semantics: maximum blocks and stations, tolerance range, whether `arm.height` is measured from the chassis centre, whether Coast phases may appear in station `phases`, whether `phase_points` keys must be in `phases`, whether stock 0 is valid (it is), tilt direction relative to yaw, and that `Rank` adds ranking points.
9. AGENT_PROMPT mentions rebuilt.py; the kit has none.
10. Smoke reports no poses, so staging stability and throw arcs can only be inferred from events.

## Remaining human review checks
1. Barge ownership: I could not render the PDF figures (no pdftoppm). Blue CAGES/NET on the +Y half is inferred from PROCESSOR adjacency in 5.5 and 6.1. Confirm against Figures 5-4 and 6-4.
2. In the 3D view: REEF ALGAE settle on the slabs, mark ALGAE stay on the CORAL, seated CORAL poses on L2-L4, HP throw arc into the NET, robots pass under the truss and shallow CAGE.
3. Dislodge a seated AUTO CORAL and re-place it (Slot restore) and trough removal order (Group restore). Not reachable from the CLI.
4. L4 seat height (centre 1.75 m) and L2/L3 seat centres were derived from sparse pipe mesh vertices. Check against the drawings.
5. Decide whether the 30 mm CAGE margin for G405/G418 is acceptable given two bot fouls per match.
6. Exercise G403, G427 and G428 by hand; they have no evidence yet.
7. Robot profile is an assumption (0.86 m square, 60 kg, 3.5 m/s, arm reach 0.75 m). ALGAE mass 0.6 kg is assumed; the manual gives none.
8. Perimeter height is 2.0 m everywhere; the real guardrail is 0.51 m.
9. Event profile: Regional/District thresholds (CORAL RP 7 per level, BARGE RP 16). No separate team updates were supplied; the manual pages carry their own version stamps.
10. Redistribution: the manual, CAD and tag layout belong to FIRST/WPILib. Keep this draft local.
11. Coverage completeness against the full manual.
