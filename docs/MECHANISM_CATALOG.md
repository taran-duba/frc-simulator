# Mechanism catalog

The builder's mechanism library (`web/mechanisms.json`) uses the catalog schema in `web/mechanism.ts`. Search runs through `web/search.ts`, and the combobox is `web/MechanismSearch.tsx`, which appears on the Build tab and in each part picker.

## How the data is built

`python3 tools/mechanisms/catalog.py` rewrites `web/mechanisms.json`. Running it again gives the same file.

- **Existing entries.** Each gets a level, a parent, keywords and aliases from the table in the script. The script never changes an entry's text or simulator values (`set`).
- **Seasons and game pieces** come from the entry's cited examples.
- **Status** is set by the script only when a one-season game element decides it (for example the 2019 HAB). Any other status comes from a research batch, with a source.
- **Research batches.** Every `tools/mechanisms/research-*.json` is merged in. A new id is appended. An id that already exists only gains search fields, examples, specs, COTS rows and sources, renumbered to follow the entry's own.
- **New entries carry `sim` values, not `set`.** Each `sim` value records where it came from, and unknown values stay null. `fit: "inherit"` fits the parent's settings with the known values on top. `fit: "reference"` shows the entry for reading only.
- `web/catalog.test.ts` checks:
  - links between entries
  - cited sources
  - keywords
  - rule references
  - the search results for the report's example queries

## Research batch 2026-12

This batch is the owner's deep research run from December 2026. It proposed 114 ids: the 76 existing ids plus 38 new ones. It returned full objects for only 6 of them. Before the batch was imported:

- The broken Unicode lookalikes in its URLs were fixed.
- The claims were spot-checked against the pages.

What the spot check changed:

| Claim | Result | What changed |
|---|---|---|
| 254 2026: MK5n, drum shooter with hood for shooting and passing, 70+ Fuel net hopper, linear intake | Confirmed on team254.com | none |
| Spectrum: MK5n 5 × 7.5 in, 4 in wheel, X60/X44, R1 about 14.4 ft/s with FOC | Confirmed | none |
| 1574 stopped a differential swerve after the rule change | Confirmed (March 2024 post) | The link to the four-motor rule rests on the rest of the thread, and the note says so |
| 2383 "6 falcons of power behind 3 swerve modules" | Wrong attribution: a commenter's general description | Removed |
| 254 2019: suction climber | Pad and over-center linkage confirmed. "Stinger" and "kickstand" are not on the page. | Moved to notes as unchecked; confidence set to medium |
| 3161 2025 MK4i, L2, 16 ft/s | Page behind a bot check | Example removed |
| SDS MK4i: steering 150/7:1, 6.0 lb with NEO | Confirmed | none |
| MK4i L1/L2/L3 ratios | Shown only in an image on the SDS page | Kept, cited to AndyMark, not checked |
| FIRST 2024 motor blog: "four motors that enable the robot to move around the field" | Confirmed (URL now redirects to firstinspires.org) | URL updated |

Simulator values were left as they were. In particular, `tower-rung-climber` keeps its existing lift. The report derives 1.143 m from rung heights taken from a team repository, not the manual.

## Backlog from the report (not yet in the catalog)

These ids come from the report's taxonomy. For each one, the report gave only a table row, not a full object, so they need their own sourced research run before they are added. The report recommends one run per system. Its source numbers are in the report, not here.

- **Drive:**
  - `swerve-sds-mk4i`, `-mk4n`, `-mk4c`, `-mk5i` (announced only)
  - `swerve-wcp-x2i`, `-x2t`, `-x2s`, `swerve-wcp-swerve-x` (availability unverified), `-swerve-xs`
  - `tank-drive` (new family root), `tank-omni-traction-mix`, `tank-pneumatic-wheel-8wd-2016`
- **Intake:** `note-under-bumper-2024`, `cube-ground-roller-2023`, `gear-floor-intake-2017`, `can-grabber-2015`
- **Storage:** `net-hopper-pivot-floor-2026`, `agitator-hopper-2017`
- **Shooter:** `dual-turret-shooter`
- **Arm:**
  - `elevator` (new family root), `elevator-continuous-belt-internal`, `elevator-cots-wcp-greyt`, `elevator-cots-thrifty`
  - `pivoting-elevator`, `amp-trap-elevator-2024`, `tote-forklift-2015`, `sideways-elevator-arm`
  - `stronghold-utility-arm-2016`, `gear-placer-garage-door-2017`
- **Endgame:** `rope-climber-velcro-spool`, `windmill-traversal-climber-2022`, `truss-reaction-traversal-2022`, `stinger-climber-2019`, `charge-station-hanger-forks-2023`, `cage-barb-climber-2025`

The report also proposed:

- **New systems:** turret, end effector or wrist, indexer, and frame extension.
- **Optional `simExt` fields** for things the engine cannot model yet:
  - extension and height caps per season
  - color sorting
  - hood and turret ranges
  - spin-up time
  - setpoints
  - multi-level climbs

None of these is implemented. Season caps such as maximum extension and height are best added to a season's `robot_limits` rather than to parts.
