# Reading a Fieldlab experiment

This guide is for students and mentors who use Fieldlab to ask a strategic question ("does a
faster intake help us more than a second shooter lane?") and want to know what the answer can
and cannot tell them. The engine, the record format and the statistics are specified in
docs/FIDELITY_SPEC.md section 6 and described in detail in docs/fidelity/experiment-engine.md.

## 1. What an experiment is

An experiment runs the same simulated match twice per seed: once with the baseline
configuration (A) and once with the variant (B). The seed fixes every random draw in the engine,
so A and B face the same small disturbances in the same order. The difference B minus A for one
seed is a **paired difference**. Fieldlab summarizes the paired differences over all seeds.

Pairing matters. Two configurations compared on different seeds mix the effect you care about
with seed-to-seed noise. Paired on the same seeds, much of that noise cancels.

## 2. The four kinds of comparison

| Kind | What changes | What it can answer | What it cannot answer |
|---|---|---|---|
| One setting (`SingleVariable`) | Exactly one parameter of one robot, written through the shared parameter definition | "Within this model, does this one setting move the result?" | Whether the setting is achievable on the real robot, or what else would change with it |
| Robot archetype (`Archetype`) | Any set of fields of one robot (a different design) | "Does design X do better than design Y in this match setup?" | Which of the changed fields caused the difference. Many things change at once |
| Alliance (`Alliance`) | Robots in several slots of the focus robot's alliance | "Does this alliance composition do better?" | The cause, for the same reason. The focus robot stays on its alliance |
| Sensitivity sweep (`Sensitivity`) | One parameter over 2 to 9 values on matched seeds | "How does the result change as this setting grows? Where do the gains flatten?" | Interactions with other settings that the sweep holds fixed |

Every record lists **every changed field** (`changes`, as JSON pointers with old and new values)
and **what was held constant** (`held_constant`). Read both before reading the numbers. If the
change list is longer than you expected, the comparison is not the one you think it is.

## 3. Reading the result

### The verdict

Each summarized metric gets one of four verdicts. The rule is fixed and documented in
`src/stats.rs`:

| Verdict | When |
|---|---|
| `FavorsVariant` / `FavorsBaseline` | At least 5 seeds finished in both arms, and the 95% interval of the mean paired difference excludes zero |
| `NoDifference` | At least 2 seeds, and every paired difference is exactly zero |
| `Inconclusive` | Everything else, including any run with fewer than 5 seeds |

**Inconclusive is a valid answer.** It means: in this model, with these inputs and this many
seeds, the difference is not distinguishable from seed-to-seed variation. Possible next steps:

- run more seeds (10, then 30);
- accept that the change does not matter much for this match setup;
- check the change list: if the setting cannot matter (for example a shooter change on a robot
  that rarely shoots), no number of seeds will help.

A direction found with 5 or 10 seeds is provisional. During development a 10-seed run on the
synthetic arena season favored the baseline and the 30-seed run of the same question was
inconclusive. Confirm a direction with 30 seeds before acting on it.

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

### Simulated rates are not real probabilities

Every rate, share or count in a record comes from simulated matches. A simulated frequency is
not the probability of a real match outcome. Real matches include opponents, referees, driver
stress, wear and field differences the model does not have.

## 4. Nominal and uncertain inputs

New experiments are **nominal** unless a robot has reliability or driver settings:

- **Nominal**: mechanisms never fail and drivers do not vary. Seeds differ only through the
  engine's small built-in draws (bot steering noise, launch and feeder spread, outlet choice,
  recovery direction and tie-breaks). The spread therefore understates real variability, and
  intervals look tighter than they would on a real field.
- **Uncertain**: at least one robot has reliability (intake misses, jams, placement and climb
  failures, shot scatter) or a driver profile. The spread is wider and more realistic in shape,
  but only as good as the numbers entered. Uncalibrated values are illustrative.

Each record lists, per robot, whether its inputs are nominal or uncertain and its calibration
status (`Uncalibrated`, `Estimated`, `Partial`, `Calibrated`, plus `synthetic` when the profile
came from synthetic data). Treat a conclusion as no stronger than its weakest robot.

## 5. Sensitivity sweeps

A sweep runs one parameter at several values on the same seeds. The first value is the
reference; every other value is compared against it.

- **Gains** are differences of matched means between neighboring values, also per unit.
- **Diminishing returns** is flagged only when the swept range has a detectable effect (best
  versus worst value gives a direction by the verdict rule) and the last improving step is less
  than half the best step. Without a detectable effect the flag stays off and a note says why.
- **Reversal** is flagged when the paired difference against the reference changes sign across
  values, or when one value's interval excludes zero and another's does not. The note says when
  this may be seed-to-seed noise. A reference in the middle of the range usually triggers the
  sign rule.
- **Best** is the value with the best mean. It carries no significance claim on its own.

## 6. Incomplete runs

A cancelled run, or one where some trials failed, is saved with status `Cancelled` or
`Partial`. Its limitations start with "Incomplete: the statistics cover k of the n requested
seeds". Failed trials are listed with their seed and error. Dropping failed trials can bias a
comparison (if the variant fails more often in hard seeds, the survivors look better), so read
an incomplete record as a preview.

## 7. Older records

Version 1 comparison records (one seed, one parameter key) still open. They are labeled legacy.
In version 1 the shot rate was entered per lane; the viewer shows the true total rate from the
stored configuration.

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
