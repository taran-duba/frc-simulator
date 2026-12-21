# Kickoff day: reviewing a draft, and plan B

Read with [KICKOFF.md](KICKOFF.md). That file gets an agent to a draft. This one is for the person who has to decide whether the draft is good enough to use, and for what to do when the agent stops.

A draft that validates, imports and plays is not a reviewed season. Rehearsal 5 passed every automated check and still had one foul rule firing in every match, three foul stand-ins that never fired, and an author who could not read the manual's figures (ACCEPTANCE.md, K01). Every item below exists because something like that happened or could.

## Before you open the draft

- [ ] The agent's report names the manual file, its SHA-256, the team updates applied and the event profile. Open `season.json` → `evidence` and check they match the files you gave it.
- [ ] `work/manual-audit.csv` exists. Count its rows by status (Automatic, Approximate, Manual, Unsupported) and compare with the report. Search the manual for rule numbers (`G2`, `G3`…) yourself and spot-check five that are not in the file.
- [ ] Registration says `aligned`. If it says `provisional`, the tag layout came from the CAD (see "No tag layout yet" below) and nothing about alignment has been checked.
- [ ] The seeds summary (`frc-sim seeds`) shows `repeats_identical: true`, no `idle_robots`, and every robot with pickups and points.

## Read the figures yourself

The agent reads text. In rehearsals it could not read drawings, so anything that only a figure says is a guess until you check it.

- [ ] Field size, and each goal's or station's position and height against the field drawings.
- [ ] Scoring openings: radius or rectangle, height, and which way a piece must travel to count.
- [ ] Climb or endgame structures: bar or platform heights, and how many robots fit.
- [ ] Game piece size, shape and mass. Anything that is not a ball or a tube should use `shape` (Box, Frustum, Ellipsoid or Hull) with its real dimensions, not a sphere. A soft or squishy piece is still rigid in the sim; read what the coverage entry says that changes.
- [ ] Starting zones and robot construction limits, if declared.

## Fouls, the usual weak spot

- [ ] For each foul rule, the seeds summary shows how often it fired. A rule that fires in **every** match usually means bots cannot see the zone (no `bot_avoid` entry for it) or the zone box is wrong. Rehearsal 5's cage foul was the first kind.
- [ ] A foul rule that **never** fired is unproven. Ask the agent for the small case that makes it fire, or build one: drive a robot into the zone in practice and watch the ledger.
- [ ] Contact fouls (pinning, catching, opponent zones) are stand-ins. Read their `impact` text and decide whether they matter for the question you want to answer.

## Scoring and endgame

- [ ] Play one full match in the app at 1× with Structures on. Pieces enter goals where you expect, returns come out of the right exits, nothing piles up behind a wall.
- [ ] Look at one seed's ledger: scoring events per phase add up to the totals, auto bonuses only in auto, endgame points only at the end.
- [ ] Ranking points fire at the thresholds the manual gives for the event profile you chose (district and regional thresholds differ).
- [ ] Robots climb, park or dock at a rate that looks plausible. Zero climbs in every match is a modelling problem, not a strategy finding.

## Bots and realism

Bots are uncalibrated. In the stress probes (docs/STRESS_TESTS.md) a Rapid React-shaped game scored about 330 points an alliance because bots almost never miss. Use drafts to compare designs against each other, not to predict real scores.

- [ ] Per-robot points in the seeds summary are in the same range for similar robots. One robot far below the others usually means it cannot reach its stations or pieces.
- [ ] No robot stops acting for the last third of the match (`idle_robots`). If one does, watch that seed: a robot holding a piece next to a structure usually cannot find a place to stand.

## Record it

- [ ] In the app, Edit season → Record human review, with your name and what you checked. Only an `aligned` draft can be recorded.
- [ ] Keep the agent transcript, `work/` and your review export together.

## Plan B: the agent stopped on Unsupported

The kit tells the agent to stop when a required mechanic cannot be expressed, and validation refuses such a draft (`E_UNSUPPORTED … blocker`). That is the right outcome, not a failure of the day. What to do next, in order:

1. **Read the blocker.** The report names the coverage entry. Decide whether it really decides how the game is played (a scoring mechanic, an endgame that is most of the points) or is a detail.
2. **Practise on what exists.** The interface, controls and Compare work the same on the bundled synthetic range and on last season's reference. Use them for driver practice and to learn the workflow while the season is blocked. Do not draw new-game conclusions from a different game.
3. **Build a limited sandbox, clearly labeled.** Copy the refused definition to a new revision, for example `sandbox1`, and for each blocker choose one:
   - **Manual**: the engine does not score it and a referee adds points by hand with Fix the score. Keep `required: true`. Use this for things a person can judge while watching (links of adjacent pieces, a bonus that depends on several conditions).
   - **Approximate**: model a simpler version and say exactly what it changes in `impact`. Use this only when the simpler version still plays the same way (a tilting platform held level, so docking works and balance is ignored).
   - Then put `LIMITED SANDBOX:` at the start of `manual` and of each changed `impact`, so every screen that shows the season says so.

   `tests/fixtures/stress/charged-up-sandbox.json` is a worked example: it marks links Manual and the charge station Approximate (held level). Before you reach for plan B, check kit/MECHANICS.md "Moving structures, parking and adjacency": tilting platforms (`hinge`), docked and balanced conditions (`OnBlock`, `Level`), parking bots (`Park`) and adjacency scoring (`Runs`) are now expressible, and `charged-up-strict.json` models the same game strictly with them.
4. **Never** downgrade a required Unsupported entry to optional, or delete it, to make validation pass. A sandbox says what it leaves out.
5. **Write down what would fix it.** If a mechanic keeps coming up (non-round pieces, say), that is the next engine feature, built generically, never as a season special case. Tilting platforms, staggered rungs and adjacency went that way.

## No tag layout yet

Registration needs FIRST's AprilTag layout JSON. If the field STEP is out and the layout is not, there is now a fallback:

```sh
"$cli" provisional-layout --alignment work/alignment.json --prepared work/prepared --out work/tags.provisional.json
# put the printed layout_sha256 into registration.layout_sha256, then
"$cli" check-registration --alignment work/alignment.json --prepared work/prepared --tags work/tags.provisional.json --allow-provisional
```

The landmarks still have to name each tag's CAD part and facing from the field drawings. The layout is computed from them, so registration against it always looks perfect and proves nothing. Drafts built on it show **CAD provisional** everywhere and cannot be recorded as reviewed. When FIRST publishes the layout, run check-registration again with the official file and import a new revision.

## Still needs a person on kickoff hardware

These cannot be done from a script or a Linux container:

- K06: run the [KICKOFF.md](KICKOFF.md) workflow with your actual agent, permissions and a fresh install on the kickoff laptop.
- The 30-minute benchmark from the README, in the foreground, on that laptop.
- Windows: install and run a match on real Windows hardware. Builds are unsigned on both platforms, so expect Gatekeeper and SmartScreen prompts.
- Native file dialogs: experiment export and import, calibration profile import and export, template save, dataset validation. `python3 tests/clickthrough.py` clicks through everything else in Compare, the builder and the calibration panel.
- Cancel on a long Compare run. On the synthetic range the run finished before the click could land.
