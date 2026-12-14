#!/bin/sh
set -eu
cli=${CLI:-target/release/frc-sim}
"$cli" prepare-field --step work/field.step --out work/prepared
python3 kit/rebuilt.py
if [ ! -e work/draft4 ]; then
 "$cli" import-season --definition work/rebuilt.json --prepared work/prepared --tags work/tags.json --out work/draft4
fi
cmp work/draft4/season.json work/rebuilt.json
"$cli" validate-season --package work/draft4
"$cli" smoke --package work/draft4 --seed 42
