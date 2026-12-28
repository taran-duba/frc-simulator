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
