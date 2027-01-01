# Reading a Fieldlab experiment

This guide is for students and mentors who use Fieldlab to ask a strategic question ("does a
faster intake help us more than a second shooter lane?") and want to know what the answer can
and cannot tell them. The engine, the record format and the statistics are specified in
docs/FIDELITY_SPEC.md section 6 and described in detail in docs/fidelity/experiment-engine.md.

## 1. What an experiment is

An experiment runs the same simulated match twice per seed: once with the baseline
configuration (A) and once with the variant (B). The difference B minus A for one seed is a
**paired difference**. Fieldlab summarizes the paired differences over all seeds.

What pairing shares, and what it does not. Each robot's mechanism and driver draws come from
its own seeded streams, so the k-th intake attempt (jam, shot, driver decision) of a robot gets
the same random number in A and B. The engine's older draws (bot steering noise, launch spread,
outlet choice) depend on the tick and the piece instead. As soon as B's robot does something
different, the two matches diverge, usually within seconds: robots meet in different places,
pieces land elsewhere, and A and B no longer see the same disturbances.

So pairing on the same seeds often removes little seed-to-seed noise in this simulation. In the
project's own synthetic example records (five seeds each, web/fixtures), the spread of the
paired differences was often about as large as, or larger than, what two independent runs would
give: the standard deviation of B − A divided by √(sd A² + sd B²) was 1.36 for the archetype
record's focus direct points and 1.26 for the alliance record's match margin. Over the five
records that have a difference (the no-difference record has none) and every metric except time
to first credit, the ratio ranged from 0.55 to 1.37; the lowest values were 0.55 and 0.60
(alliance credited entries and alliance score in the inconclusive single-setting record) and 0.56
(opponent score in the archetype record). A ratio of 1 is what independent runs would give, and
with five seeds each ratio is itself rough. Pairing removes much of the noise only when the change rarely alters the
match: changing a driver's execution from 0.9 to 0.75 gave identical direct points in 22 of 30
seeds. Either way the interval is computed from the paired differences, so it already shows how
much pairing helped. More seeds, not pairing, is what narrows it.

## 2. The four kinds of comparison

| Kind | What changes | What it can answer | What it cannot answer |
|---|---|---|---|
| One setting (`SingleVariable`) | Exactly one parameter of one robot, written through the shared parameter definition. The picker groups the settings as Robot, Drivetrain response, Mechanism reliability and Bot and driver; a setting the robot cannot use stays listed, switched off, with the reason | "Within this model, does this one setting move the result?" | Whether the setting is achievable on the real robot, or what else would change with it |
| Two robots (`Archetype`) | Any set of fields of one robot (a different design) | "Does design X do better than design Y in this match setup?" | Which of the changed fields caused the difference. Many things change at once |
| Alliance (`Alliance`) | Robots in several slots of the focus robot's alliance | "Does this alliance composition do better?" | The cause, for the same reason. The focus robot stays on its alliance |
| Sensitivity sweep (`Sensitivity`) | One parameter over 2 to 9 values on matched seeds | "How does the result change as this setting grows? Where do the gains flatten?" | Interactions with other settings that the sweep holds fixed |

Every record lists **every changed field** (`changes`, as JSON pointers with old and new values)
and **what was held constant** (`held_constant`). Read both before reading the numbers. If the
change list is longer than you expected, the comparison is not the one you think it is.

## 3. Reading the result

### The verdict

Each summarized metric gets one of four verdicts. The rule is fixed and documented in
`src/stats.rs`. The workspace shows the label in the second column; records store the name in
the first.

| Verdict (record) | Shown as | When |
|---|---|---|
| `FavorsVariant` / `FavorsBaseline` | "Favors B" / "Favors A" | At least 5 seeds finished in both arms, and the 95% interval of the mean paired difference excludes zero |
| `NoDifference` | "No difference" | At least 2 seeds, and every paired difference is exactly zero |
| `Inconclusive` | "Inconclusive" | Everything else, including any run with fewer than 5 seeds |

The headline answers the question with the primary metric only (focus direct points for one
setting, match margin for an archetype or alliance comparison). A direction is always printed
with its interval and seed count, and below 30 seeds it says it is provisional. An inconclusive
headline is shown just as prominently.

**Inconclusive is a valid answer.** It means: in this model, with these inputs and this many
seeds, the difference is not distinguishable from seed-to-seed variation. Possible next steps:

- run more seeds (10, then 30);
- read the interval: it is not evidence that A and B are alike. The headline says B could be
  "anywhere from X worse to Y better" than A per match; only if a difference that large would
  not matter to the team can the change be treated as unimportant for this match setup;
- check the change list: if the setting cannot matter (for example a shooter change on a robot
  that rarely shoots), no number of seeds will help.

A direction found with 5 or 10 seeds is provisional. During development a 10-seed run on a
synthetic six-bot season used for timing runs (`arena-long`, not `seasons/arena.json`) favored the
baseline and the 30-seed run of the same question was inconclusive
(docs/fidelity/experiment-engine.md). Confirm a direction with 30 seeds before acting on it.

### The numbers

For each metric the summary gives, for A and B separately: mean, median, minimum, maximum, the
10th, 25th, 75th and 90th percentiles and the standard deviation; and for the paired difference
(B minus A): mean, median, range, standard deviation, the 95% t interval, and how many seeds B
did better, equal or worse.

- **The interval** describes seed-to-seed variation inside the model. It does not include error
  in the model itself or in the inputs (a guessed intake time stays guessed however many seeds
  you run).
- **The interval assumes roughly normal paired differences.** About 1 in 20 such intervals
  misses the true simulated mean by chance. When you look at 20 metrics, expect about one of
  them to show a "direction" by chance.
- **Wins, ties, losses** count seeds, not real matches. "B won 7 of 10 seeds" is not "B wins 70%
  of real matches".

### Mechanism failures

When any trial had a failure, an experiment shows a "Mechanism failures per match" table: for
every robot, the mean intake misses, feed jams, failed placements and climb slips in A and in B
over the trials each arm finished. Sweeps show the focus robot's failures at each value. When no
trial had one, a single line says so. Read it to check that a reliability setting actually
reached the simulation: more misses with no change in points usually means the robot was not
limited by that mechanism in this setup. Failed trials (a run that stopped with an error) are a
different thing and are listed separately, with seed and error.

### Simulated rates are not real probabilities

Every rate, share or count in a record comes from simulated matches. A simulated frequency is
not the probability of a real match outcome. Real matches include opponents, referees, driver
stress, wear and field differences the model does not have.

## 4. Nominal and uncertain inputs

New experiments are **nominal** unless a robot has reliability or driver settings:

- **Nominal**: no robot has mechanism reliability or a driver profile, so mechanisms never fail.
  Bot drivers still steer with their policy's steering noise. Seeds differ only through the
  engine's small built-in draws (bot steering noise, launch and feeder spread, outlet choice,
  recovery direction and tie-breaks). The spread therefore understates real variability, and
  intervals look tighter than they would on a real field.
- **Uncertain**: at least one robot has reliability (intake misses, jams, placement and climb
  failures, shot scatter) or a driver profile. The spread is wider because it now includes
  mechanism and driver variation, but it is only as good as the numbers entered; whether it
  resembles a real field has not been measured. Uncalibrated values are illustrative.

Each record lists, per robot, whether its inputs are nominal or uncertain and its calibration
status (`Uncalibrated`, `Estimated`, `Partial`, `Calibrated`, plus `synthetic` when the profile
came from synthetic data). A calibrated robot whose calibrated fields were edited after its
profile was applied (including B's robot in a change to a calibrated field) is marked
`modified since calibration` (`"modified": true` in the record; records written before this
release do not say). Treat a conclusion as no stronger than its weakest robot.

## 5. Sensitivity sweeps

A sweep runs one parameter at several values on the same seeds. The first value is the
reference; every other value is compared against it.

- **Gains** are differences of matched means between neighboring values, also per unit.
- **Diminishing returns** is flagged only with at least three values, when the swept range has a
  detectable effect (best versus worst value gives a direction by the verdict rule) and, walking
  the values in the direction that improves the metric, the last step's gain per unit is less
  than half the best step's. Without a detectable effect the flag stays off and a note says why.
- **Reversal** is flagged when the paired difference against the reference changes sign across
  values, or when one value's interval excludes zero and another's does not. The note says when
  this may be seed-to-seed noise. A reference in the middle of the range usually triggers the
  sign rule.
- **Best** is the value with the best mean. It carries no significance claim on its own. When
  several values share the best mean no value is best: the views say "no single best mean" and
  the record's limitations say so (its `best` field then names the first of them by convention).
- The metric of a new sweep must be one every finished match has. Time to first credit and
  route time are absent in a match where the robot never scored or never finished its route,
  and a sweep over them would compare only the seeds where every value produced them, leaving
  out the matches where they mattered most. Read them in a one-setting comparison instead.
- A driver parameter on a bot without a driver profile: a value equal to what the robot runs
  now leaves it unprofiled, while every other value also switches on the profiled behaviour.
  The record says so; apply a driver preset first to sweep the setting alone.

### A range instead of one value

`frc-sim experiment range --definition GAME --slot N --seeds 10 --out FILE` plays the robot as it
is and at each driver preset, on the same seeds. Add `--variant OTHER.json` to compare two designs
at every level. Use it before a kickoff decision: if the result says the order depends on
execution, the runs do not say which design is better. The levels are uncalibrated, so read the
range as how much the result rests on the driver, not as a forecast
([EXECUTION_RANGE.md](EXECUTION_RANGE.md)). A comparison whose two arms have different drivers now
says so in the first line of its limitations.

## 6. Incomplete runs

A cancelled run, or one where some trials failed, is saved with status `Cancelled` or
`Partial`. Its limitations start with "Incomplete: the statistics cover k of the n requested
seeds". Failed trials are listed with their seed and error. Dropping failed trials can bias a
comparison (if the variant fails more often in hard seeds, the survivors look better), so read
an incomplete record as a preview.

## 7. Older records

Version 1 comparison records (one seed) still open. They are labeled legacy. Records written
before the form shared the builder's settings name one parameter key; in them the shot rate was
entered per lane, and the viewer shows the true total rate from the stored configuration.
Records the lesson's comparison form writes now name the setting that changed (any of the
twelve it offers, such as turn rate, traction, shooter lanes or arm travel time) and were
entered with the builder's units, so they carry no per-lane note.

## 8. A worked checklist

Before trusting an answer, check in this order:

1. The question in the record says what you meant to ask.
2. The change list contains only what you meant to change.
3. The status is `Complete`.
4. Enough seeds: at least 10 for a first look, 30 before a decision.
5. The verdict and the interval of the headline metric, not only the means.
6. Whether the inputs are nominal or uncertain, and their calibration status.
7. The limitations the record states, read in full.
8. Whether the effect is large compared with things the model does not capture.

If any step fails, the honest summary is "we do not know yet", and that is a useful result.
