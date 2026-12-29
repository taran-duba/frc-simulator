# Experiment record fixtures (synthetic)

Every JSON file here was written by the real CLI (`target/release/frc-sim experiment compare`,
`experiment run --spec`, `experiment sweep`, `experiment range` and `experiment verify`) with `generate.sh` on
`seasons/arena.json`, the **synthetic** Arena game invented for Fieldlab. It is not an FRC
season. The calibration reference and driver label on robot B2 in `alliance.json` are synthetic
too (the calibration is marked `synthetic: true`). These are simulated runs for testing how the
workspace renders records, not measurements and not predictions of any real match.

| File | What it is |
|---|---|
| `single-favors-baseline.json` | One setting: B1 shot rate 12.5 to 1 pieces/s, 5 seeds. Verdict FavorsBaseline |
| `single-favors-variant.json` | One setting: B1 capacity 12 to 30, 5 seeds. FavorsVariant |
| `single-inconclusive.json` | One setting: B1 top speed 3.4 to 3.0 m/s, 5 seeds. Inconclusive |
| `single-no-difference.json` | One setting: B1 traction 1 to 2 (the legacy acceleration cap stays above B1's acceleration), 5 seeds. NoDifference |
| `archetype.json` | Robot archetype: B1 rebuilt faster, two lanes, larger hopper. Headline score margin |
| `alliance.json` | Alliance: B2 to defense, B3 faster; B2 carries a synthetic partial calibration, reliability and a driver label, so inputs are Uncertain |
| `sweep-capacity.json` | Sweep of B1 capacity 12, 8, 20, 40. The core flags a reversal |
| `sweep-shot-rate.json` | Sweep of B1 shot rate 12.5, 6, 25. The core flags nothing and explains why |
| `range-one.json` | Execution range of B1: as designed and at each driver preset |
| `range-two.json` | Execution range of B1 and `B1-big` (capacity 30, faster feed) |
| `legacy-open.json` | `tests/fixtures/comparison_v1_three_lane.json` as `experiment_open` returns it: the core's converted version 1 record plus the original |

All but `legacy-open.json` pass `frc-sim experiment verify --record <file>`. The verdicts are
whatever the engine produced on seeds 1 to 5; regenerating on a changed engine may move them,
and the tests that name a verdict would then fail and need a look, not a re-pin.
