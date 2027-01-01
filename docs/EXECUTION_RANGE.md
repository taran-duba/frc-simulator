# From as designed to as played

A Fieldlab match credits a robot with working as it was designed: no missed pickups, no jams, a
driver who never hesitates. The first check against real robots ([REAL_ROBOT_CHECK.md](REAL_ROBOT_CHECK.md))
put three robots in the right order but was 13 % low, 52 % high and 223 % high on their points. So a
kickoff comparison should not show one number per design. It should show a range, and say whether
one design stays ahead of the other over the whole range.

This page has two parts. The first is a figure from real events for how far a typical robot is from
a strong one, with the rule for checking it written down before the check was run. The second is what
the simulator reports (`frc-sim experiment range`).

Nothing here was fitted to the three robots of the real robot check. That check keeps its published
result.

## 1. How far is a typical robot from a strong one? Written before any 2026 figure was computed

**Question.** At a real event, what share of a strong robot's points does a typical robot
contribute, and is that share about the same from game to game? If it is, it can be shown beside a
kickoff comparison of any new game as a reminder of how much lies between a design and its points.

**Data.** The Blue Alliance publishes each team's OPR (its least-squares contribution to its
alliances' scores) on every event page. An event counts if its page has an OPR for at least 24
teams.

**Events.** The same list of event codes for each year, written here before any page of the list
was read for its numbers. Codes that do not exist in a year, or have fewer than 24 teams, drop out:

`casj cada azva flor ilch ilpe mndu mndu2 nyro nytr okok utwv wila tnkn lake ohcl paca casd cafr
mimil miket ncash ncwak vagle njfla pahat onosh gadal inmis orore`

**Figure.** For each event, the median OPR divided by the 90th percentile of OPR (linear
interpolation between ranked teams). Also the 25th percentile over the 90th. A year's figure is the
mean over its events.

**Years used to set the expectation:** 2023, 2024 and 2025, three different games.
**Year held back:** 2026. One 2026 page (2026dal) was downloaded to see whether the site could be
read, and one 2025 page (2025casj) to learn the page format. No OPR of 2026 was looked at.

**Pass rule.** Take the lowest and highest of the three yearly figures for 2023 to 2025 and widen
that band by 0.05 on each side. The share holds across games if the 2026 figure is inside the band.
If it is outside, the figure is reported as specific to each game and is not shown for new games.

**What the figure is not.** It mixes design and execution: a typical team has a weaker design as
well as weaker execution. It cannot say how many points one particular design loses. It is context
for the range in part 2, not a correction factor, and no simulated number is multiplied by it.

### Result: the share does not hold across games

Run on December 28, after the section above was committed (cd1176d). 111 of the 120 pages existed;
110 had an OPR for 24 teams or more.

| Year | Events | Median over 90th percentile | Lowest and highest event | 25th percentile over 90th |
|---|---|---|---|---|
| 2023 | 29 | 0.54 | 0.42 to 0.68 | 0.36 |
| 2024 | 30 | 0.50 | 0.31 to 0.61 | 0.28 |
| 2025 | 28 | 0.47 | 0.29 to 0.66 | 0.29 |
| 2026 | 23 | 0.30 | 0.17 to 0.44 | 0.15 |

The band from 2023 to 2025 is 0.47 to 0.54, widened to 0.42 to 0.59. **2026 is 0.30, outside it. The
check fails.** In the 2026 game a typical robot contributed under a third of a strong robot's points,
against about half in the three games before. So, by the rule above, no typical-to-strong share is
shown for a new game and no simulated number is scaled by one. The share depends on the game: it
would have to be measured again in each season, and on kickoff day there is nothing to measure.

What can be said for any game: in all four seasons the median robot was far below the strong one,
by a factor of about two to three and a half, and a quarter of the robots contributed less than 40 % of it. A design
comparison that assumes working mechanisms describes the top of that spread.

Source: The Blue Alliance event pages `https://www.thebluealliance.com/event/<year><code>`, read on
December 28, 2026. The numbers are in the `coprs` table of each page under OPR. The events used and the yearly
figures are in [execution-range-events.json](execution-range-events.json); [execution-range-events.py](execution-range-events.py) computes them from saved pages.

## 2. What the simulator reports

`frc-sim experiment range --definition GAME.json --slot N --seeds 10 --out FILE` plays one robot at
every execution level on the same seeds. With `--variant OTHER.json` it plays two designs and
compares them at each level.

**Levels.** "As designed" is the robot as it is. The others are the driver presets of
`data/driver-presets.json` (Elite, Experienced, Developing). Those presets are **not measured**; their
file says so and so does every level's label. A level changes only how the focus robot is driven
(pace, reactions, line-up, hesitation). The design, its own reliability settings, its partners and
its opponents stay the same, and both designs always get the same level.

**What comes out.**

- The focus robot's own points at each level, with a 95 % interval over the seeds.
- A range for each design: its points as designed and the lowest and highest level.
- For two designs, one of: the order holds at every level; it holds wherever a level shows a
  difference; **it depends on execution**; or no level shows a difference. "Depends on execution"
  means the runs do not say which design is better.

**How to read it.** The range is a sensitivity range. It says how much of a design's score rests on
being driven well, and whether a choice between two designs survives worse driving. It does not
predict points. The real robot check found real robots from 13 % below to 223 % above the simulated
figure of a competent driver, and the weakest of them below every level here.

**No level for mechanisms that fail.** Robots take reliability settings (missed pickups, jams, shot
scatter, failed placements and climbs) and the range keeps whatever the robot has. No preset for
them is offered, because no public source gives per-attempt success rates for typical robots and
inventing them would look like knowledge. Put in your own numbers from last season's robot if you
have them.

Shown on two games: the bundled arena (seeds 1 to 8, slot 0: 275 as designed, 262, 191 and 95 at
the three presets) and the bundled sorting season with a bot on its robot (21, 14, 12 and 9).
Tests: tests/execution_range.rs.

### Driver rules 2

Building the range showed that the presets had been stalling bots for reasons that have nothing to
do with skill. With the Elite preset the arena's first robot scored 154 against 275 without any
preset, and in one match collected nothing between 20 s and 120 s. Two faults:

- **The dodge.** A profiled bot adds a push away from nearby robots to its command, larger with
  `congestion_awareness`. The sum was not limited, so a bot creeping onto its shooting spot was sent
  past it at full speed whenever a teammate stood within about 2 m.
- **Waiting counted as a stall.** A bot standing on its spot while its goal was closed made no
  "progress", so after `abandon_ticks` it gave the goal up and kept it banned after it opened.

Both are corrected under `driver.rules: 2`: the dodge turns the bot and never speeds it up, and
fades as the bot slows; waiting for a closed goal or lining up within 0.75 m of the spot is not a
stall. A profile without `rules` plays exactly as before, so saved robots and records replay. The
range command always uses rules 2, and since December 28 so do the driver presets (owner decision):
a robot saved with a preset before then takes them when it is opened in the builder, and a
comparison rerun after that gives other numbers than its old record.

Arena, slot 0, seeds 1 to 8, points of the robot:

| Level | Rules 1 | Rules 2 |
|---|---|---|
| No preset | 275 | 275 |
| Elite | 154 | 262 |
| Experienced | 118 | 191 |
| Developing | 33 (idle in the last third) | 95 |

**What it does to the real robot check.** The check used the Experienced preset under rules 1. Its
page keeps its results. Under rules 2 the same locked robots, seeds 1 to 12 on draft18, fuel per match:

| Robot | Real | Rules 1 | Rules 2 | Rules 2, Elite (8 seeds) | Rules 2, Developing (8 seeds) |
|---|---|---|---|---|---|
| 4414 | 423 | 375 | 378 | 408 | 341 |
| 3506 | 108 | 164 | 197 | 259 | 96 |
| 900 | 43 | 138 | 177 | 249 | 72 |

So the stalls had been hiding part of the gap: with them gone the two weaker robots come out
further above their real figures at the Experienced preset (82 % and 312 % high). Nothing was
changed to move these numbers. The order of the three is the same at every level.

Owner decisions that follow are listed in STATUS.md.

## In the app

Compare, New experiment, **Driver range**. Pick robot A, and robot B if you want two. The result is saved with the other experiments. The app's bots pace the match in every comparison, so its "As designed" figure can differ from the command line's.
