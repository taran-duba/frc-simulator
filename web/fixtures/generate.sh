#!/bin/sh
# Regenerates the experiment record fixtures the web tests read, with the real CLI.
#
# SYNTHETIC. Every record here is a simulated run of seasons/arena.json, the synthetic Arena
# game invented for Fieldlab (not an FRC season). The calibration reference and driver label
# added to robot B2 for the provenance fixture are synthetic too (the calibration says so with
# `synthetic: true`). None of these numbers is a measurement or a prediction of a real match.
#
# Usage, from the repository root after `cargo build --release -p frc-sim`:
#   sh web/fixtures/generate.sh
# Existing files are never overwritten (the CLI refuses with E_EXISTS); delete them first.
set -eu
B=target/release/frc-sim
S=seasons/arena.json
O=web/fixtures
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

compare() { # name parameter value
  "$B" experiment compare --definition "$S" --slot 0 --parameter "$2" --value "$3" --seeds 5 \
    --threads 3 --out "$O/$1.json" \
    --question "Synthetic fixture: does $2 $3 on B1 change what B1 scores in the Arena game?" >/dev/null
}
# Four verdicts on the focus robot's direct points, all from real engine runs.
compare single-favors-baseline shot_rate 1
compare single-inconclusive speed 3.0
compare single-no-difference grip 2
compare single-favors-variant capacity 30

# Archetype and Alliance specs are written as whole seasons, then run by the CLI.
python3 - "$S" "$W" <<'PY'
import copy, json, sys
season = json.load(open(sys.argv[1]))
out = sys.argv[2]
def spec(kind, name, question, baseline, variant, labels):
    return {"version": 2, "kind": kind, "name": name, "question": question, "slot": 0,
            "baseline": {"label": labels[0], "season": baseline},
            "variant": {"label": labels[1], "season": variant},
            "seeds": [1, 2, 3, 4, 5], "parameter": None}
# Archetype: B1 rebuilt as a two-lane, faster, larger-hopper robot.
b = copy.deepcopy(season)
b["robots"][0]["profile"].update({"speed": 4.0, "capacity": 20, "lanes": 2, "fire_ticks": 16})
json.dump(spec("Archetype", "Synthetic fixture: B1 rebuilt",
               "Synthetic fixture: would a faster two-lane B1 with a bigger hopper help the alliance margin?",
               season, b, ["A: arena B1", "B: rebuilt B1"]), open(out + "/archetype.json", "w"))
# Alliance: a partner with an uncertain, synthetic calibration in both arms, then B2's role
# and B3's speed changed in the variant.
a = copy.deepcopy(season)
a["robots"][1]["reliability"] = {"intake_success": 0.9}
a["robots"][1]["driver"] = {"label": "Experienced (uncalibrated)", "aim_error": 0.03}
a["robots"][1]["calibration"] = {"id": "synthetic-b2", "hash": "a" * 64, "status": "Partial",
                                 "measured": 2, "fitted": 1, "estimated": 1, "defaults": 3,
                                 "synthetic": True, "fingerprint": "b" * 64}
v = copy.deepcopy(a)
v["robots"][1]["bot"]["role"] = "Defender"
v["robots"][2]["profile"]["speed"] = 3.8
json.dump(spec("Alliance", "Synthetic fixture: partner roles",
               "Synthetic fixture: does moving B2 to defense and speeding up B3 change our margin?",
               a, v, ["A: current partners", "B: B2 defends, faster B3"]), open(out + "/alliance.json", "w"))
# Execution range: B1 against a B1 with a bigger hopper and a faster feed, under another id.
c = copy.deepcopy(season)
c["robots"][0]["id"] = "B1-big"
c["robots"][0]["profile"].update({"capacity": 30, "fire_ticks": 6})
json.dump(c, open(out + "/bigger.json", "w"))
PY
"$B" experiment run --spec "$W/archetype.json" --threads 3 --out "$O/archetype.json" >/dev/null
"$B" experiment run --spec "$W/alliance.json" --threads 3 --out "$O/alliance.json" >/dev/null

# Two sweeps. On these seeds the core flags a reversal for capacity (reference inside the
# range) and flags nothing for shot rate, where it explains why no trend is reported.
"$B" experiment sweep --definition "$S" --slot 0 --parameter shot_rate --values 12.5,6,25 --seeds 5 \
  --threads 3 --out "$O/sweep-shot-rate.json" >/dev/null
"$B" experiment sweep --definition "$S" --slot 0 --parameter capacity --values 12,8,20,40 --seeds 5 \
  --threads 3 --out "$O/sweep-capacity.json" >/dev/null

# Execution ranges: one design alone, then two designs at every level.
"$B" experiment range --definition "$S" --slot 0 --seeds 5 --threads 3 --name "Synthetic fixture: B1 range" \
  --out "$O/range-one.json" >/dev/null
"$B" experiment range --definition "$S" --variant "$W/bigger.json" --slot 0 --seeds 5 --threads 3 \
  --name "Synthetic fixture: two ranges" --out "$O/range-two.json" >/dev/null

# A version 1 record as experiment_open returns it: the converted record and the original.
python3 - "$B" <<'PY'
import json, subprocess, sys
src = "tests/fixtures/comparison_v1_three_lane.json"
converted = json.loads(subprocess.check_output([sys.argv[1], "experiment", "verify", "--record", src]))
reply = {"id": "20261216-000000-000-00000000", "name": "Legacy comparison: shot rate on B1",
         "format": "comparison-v1", "kind": "SingleVariable", "legacy": True, "verified": True,
         "record": converted["record"], "original": json.load(open(src))}
out = "web/fixtures/legacy-open.json"
with open(out, "x") as f:
    json.dump(reply, f, indent=1)
PY

chmod 644 "$O"/*.json
for f in "$O"/*.json; do "$B" experiment verify --record "$f" >/dev/null 2>&1 || case "$f" in *legacy-open.json) ;; *) echo "verify failed: $f"; exit 1;; esac; done
echo "fixtures written to $O"
